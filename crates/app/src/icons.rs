//! Icon/thumbnail cache. Extraction runs on MTA worker threads; the UI thread gets a
//! `WM_APP_ICON_READY` poke and drains finished results.

use pecofence_core::IconKey;
use pecofence_platform::HWND;
use pecofence_platform::com::OleGuard;
use pecofence_platform::shell;
use pecofence_platform::shell::FilePicture;
use pecofence_platform::window;
use pecofence_render::Image;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const WM_APP_ICON_READY: u32 = pecofence_platform::msg::WM_APP + 4;
const WORKERS: usize = 2;

/// 图标融入背景: how much of its colour a resting icon loses and how much of its opacity it keeps
/// (`Image::fade`). Up to 0.5.1 this was 0.55 and 0.72, and the icons looked disabled.
const CALM_ICON: (f32, f32) = (0.3, 0.9);

/// The calm copy of an icon (图标融入背景), which fences draw while the pointer is elsewhere.
fn calm_copy(img: &Image) -> Image {
    let mut calm = img.clone();
    calm.fade(CALM_ICON.0, CALM_ICON.1);
    calm
}

/// Global icon post-processing (Fences Icon Tint, Windows' shortcut arrows); part of the cache
/// key. 图标融入背景 is no part of it: it changes no cached picture (see `IconCache::set_calm`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconVariant {
    pub tint: Option<[u8; 3]>,
    /// 0..=100 percent.
    pub tint_strength: u8,
    pub shortcut_arrows: bool,
}

impl IconVariant {
    /// Only the parts that change pixels: strength is irrelevant without a tint colour, so
    /// moving the strength slider with tinting off must not flush every icon.
    fn normalized(&self) -> Self {
        Self {
            tint: self.tint,
            tint_strength: if self.tint.is_some() {
                self.tint_strength
            } else {
                0
            },
            shortcut_arrows: self.shortcut_arrows,
        }
    }

    fn suffix(&self) -> String {
        let mut s = match self.tint {
            None => String::new(),
            Some(t) => format!(
                "#t{:02x}{:02x}{:02x}{}",
                t[0], t[1], t[2], self.tint_strength
            ),
        };
        if self.shortcut_arrows {
            s.push_str("#a");
        }
        s
    }

    fn apply(&self, img: &mut Image) {
        if let Some(t) = self.tint {
            img.colorize(t, self.tint_strength as f32 / 100.0);
        }
    }
}

#[derive(Clone)]
struct Request {
    key: String,
    path: PathBuf,
    size_px: u32,
    icon_only: bool,
    variant: IconVariant,
    /// 图标融入背景 is on: the worker makes the calm copy too.
    calm: bool,
    /// Tells a result apart from one of an earlier request for the same key that
    /// `set_variant` or `invalidate` dropped while it was in flight.
    id: u64,
    /// The Recycle Bin: full or empty as its key says (`mtime` 1 or 0), so the picture matches
    /// the key even when the bin changed while the request waited.
    recycle_bin_full: Option<bool>,
    /// Pixel size of the shortcut arrow to draw if the shell says the item has one
    /// (`arrow_px`). Only for per-file keys: a symbolic link to a document would otherwise put
    /// its arrow on every file of the type.
    link_arrow: Option<u32>,
    /// The icon is read out of the file itself (a program, an .ico, a shortcut): while the file
    /// is busy (`shell::file_busy`) the worker reports a failure instead of the generic icon the
    /// shell would hand back, so it is asked again later. Cleared for the last retry, which
    /// takes whatever the shell hands back.
    wait_until_free: bool,
    /// The file has an icon of its own (as `wait_until_free` at first, but it stays): a generic
    /// picture for it is worth a line in the log, and a shortcut is then read by hand.
    own_icon: bool,
    /// A re-check after the shell said that icons changed (`recheck_sources`): the file the
    /// cached picture was read out of, as it was then. The picture is read again, from that
    /// file, only when the file is no longer as it was.
    recheck_source: Option<shell::IconSource>,
}

/// When this run's icon cache was made (a `FILETIME`), which is before its first picture was
/// asked of the shell.
static RUN_STARTED: OnceLock<i64> = OnceLock::new();

/// Whether the worker reads an icon out of the icon file itself instead of asking the shell.
/// `IShellItemImageFactory` answers from this process's copy of the system image list, which is
/// made when the process first asks and keeps the picture it has for an icon file until the
/// process ends, whatever becomes of the file: after a program was installed again with
/// another icon, its shortcut showed the old one, also when the shortcut was written anew, after
/// F5 and after the notice that makes Explorer's desktop read its icons again (feedback #290).
/// So the shell is asked only about an icon file that is as it was before this run started:
/// none of its times is later than `run_started`, and its stamp is the first one seen in this
/// run (a copy carries the times of the file it was copied from). Once a file fails that, or a
/// re-check after a shell notice found it changed (`changed`), its icons are read from the
/// file for the rest of the run.
fn reads_from_file(source: &shell::IconSource, changed: bool, run_started: i64) -> bool {
    static FIRST: OnceLock<Mutex<HashMap<PathBuf, Option<shell::FileStamp>>>> = OnceLock::new();
    let mut first = FIRST
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let key = PathBuf::from(source.file.to_string_lossy().to_lowercase());
    // None: from the file from now on.
    let seen = first.entry(key).or_insert(Some(source.stamp));
    if changed
        || source.stamp.latest() > run_started
        || seen.is_some_and(|stamp| stamp != source.stamp)
    {
        *seen = None;
    }
    seen.is_none()
}

/// Says in the log that an icon came back empty, blank or generic, at info level once per file
/// type and reason (a desktop of shortcuts would say it per file), at debug level after that:
/// the type, where the file is and its attributes, and for a shortcut the same of its target.
/// Never the path. `from_shortcut`: the picture was then read out of the shortcut itself.
/// The info line reads the disk (the shortcut, attributes, whether the target is there): call
/// this on a worker thread, and [`note_dull_from_ui`] on the UI thread.
fn note_dull(path: &Path, reason: &'static str, error: Option<i32>, from_shortcut: bool) {
    if let Some(ext) = dull_first_of_its_kind(path, reason, from_shortcut) {
        describe_dull(path, ext, reason, error, from_shortcut);
    }
}

/// [`note_dull`] for the UI thread: the info line, which reads the disk, is written by a
/// thread of its own. An icon often fails because its disk or share does not answer, and the
/// fences stood still for as long as Windows took to give up on the path.
fn note_dull_from_ui(path: &Path, reason: &'static str, error: Option<i32>) {
    let Some(ext) = dull_first_of_its_kind(path, reason, false) else {
        return;
    };
    let path = path.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("pecofence-icon-log".into())
        .spawn(move || describe_dull(&path, ext, reason, error, false));
}

/// The debug line of [`note_dull`]; the file's type when this is the first of its type and
/// reason (the info line is due).
fn dull_first_of_its_kind(
    path: &Path,
    reason: &'static str,
    from_shortcut: bool,
) -> Option<String> {
    static SEEN: OnceLock<Mutex<HashSet<(String, &'static str)>>> = OnceLock::new();
    let ext = shell::log_ext(path);
    let first = SEEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((ext.clone(), reason));
    tracing::debug!(path = %path.display(), reason, from_shortcut, first, "icon came back empty, blank or generic");
    first.then_some(ext)
}

/// The info line of [`note_dull`]. Reads the disk.
fn describe_dull(
    path: &Path,
    ext: String,
    reason: &'static str,
    error: Option<i32>,
    from_shortcut: bool,
) {
    let target = (ext == "lnk")
        .then(|| shell::shortcut_target_expanded(path))
        .flatten();
    let target_ext = target.as_deref().map(shell::log_ext);
    let target_place = target.as_deref().map(shell::path_place);
    let missing = target.as_deref().filter(|t| !t.exists()).map(missing_from);
    let error = error.map(|e| format!("{:#010x}", e as u32));
    tracing::info!(
        file_ext = ext.as_str(),
        reason,
        from_shortcut,
        place = shell::path_place(path),
        attrs = shell::file_attributes(path),
        error = error.as_deref(),
        target_ext = target_ext.as_deref(),
        target_place = target_place.as_deref(),
        target_attrs = target.as_deref().map(shell::file_attributes),
        target_there = target.as_deref().map(Path::exists),
        target_error = missing.and_then(|m| m.error),
        target_seen = missing.map(|m| m.seen),
        target_levels = missing.map(|m| m.levels),
        // GitHub #244: where a Store edition on another drive sees its own data instead.
        target_in_package_view = target.as_deref().map(shell::under_package_view_of_appdata),
        "icon is not the file's own picture"
    );
}

/// A shortcut target this process cannot see: the OS error of looking it up (2 or 3: not there,
/// 5: refused), and how many of the path's `levels` (the drive, its folders, the file) it sees,
/// from the drive down. Numbers only, so the shareable log keeps them. GitHub #244: the Store
/// edition saw a target that Explorer and the EXE edition open; where its view of the path ends
/// tells which folder Windows hides from packaged programs.
#[derive(Clone, Copy, Debug)]
struct Missing {
    error: Option<i32>,
    seen: usize,
    levels: usize,
}

fn missing_from(target: &Path) -> Missing {
    let error = std::fs::metadata(target)
        .err()
        .and_then(|e| e.raw_os_error());
    let levels: Vec<&Path> = target.ancestors().collect();
    let seen = levels.iter().filter(|p| p.exists()).count();
    Missing {
        error,
        seen,
        levels: levels.len(),
    }
}

/// An extraction in flight (or waiting for a retry), with how often it has failed so far.
struct InFlight {
    req: Request,
    attempts: u32,
    /// Asked again for an icon already cached (`recheck_after_start`).
    recheck: bool,
}

/// Extraction failures on a file that still exists (or a namespace item such as This PC) are
/// retried: the shell hands back nothing while a file is being moved in (OneDrive materialises
/// it a moment later), while a copy is still writing, or when the icon handler was busy
/// (`E_PENDING`). Explorer's views show the generic icon first and repaint when the extraction
/// eventually succeeds; here the loading tile stays up.
const RETRY_ATTEMPTS: u32 = 3;
const RETRY_DELAYS_MS: [u64; 3] = [400, 1500, 4000];
/// `HRESULT_FROM_WIN32(ERROR_SHARING_VIOLATION)`: the file was busy (`shell::file_busy`).
const ERROR_SHARING_VIOLATION: i32 = 0x8007_0020u32 as i32;

/// A start at sign-in asks the shell while it is still busy: a shortcut can answer "not yet
/// available" (E_PENDING) until after the retries above gave up, and one whose target drive
/// is not mounted yet comes back with the generic program icon. Explorer's desktop shows what
/// its icon cache kept from the last session meanwhile, and repaints. After such a start every
/// icon is asked again at these times (seconds after start); one that comes back different
/// replaces the picture shown.
const RECHECK_AFTER_START_S: [u64; 3] = [30, 120, 600];

struct Ready {
    key: String,
    size_px: u32,
    id: u64,
    image: Option<Image>,
    /// The calm copy of `image`, when the request asked for one.
    calm: Option<Image>,
    /// HRESULT of a failed extraction.
    error: Option<i32>,
    /// After a failure: the file (or namespace item) is still there, so a retry makes sense.
    /// Checked on the worker: a path on an unreachable share blocks for the SMB timeout.
    still_there: bool,
    /// The file the picture was read out of, for an item with an icon of its own
    /// (`shell::icon_source`), as it was when the picture was made.
    source: Option<shell::IconSource>,
    /// A re-check found the picture's file as it was (`Request::recheck_source`): nothing
    /// was read.
    unchanged: bool,
}

/// Extraction outcomes since the last summary line (see `IconCache::drain_results`).
#[derive(Default)]
struct IconStats {
    ok: u32,
    failed: u32,
    retried: u32,
    /// Images the shell handed back smaller than asked for (drawn scaled up).
    smaller: u32,
    /// Re-checks done after a start at sign-in, and how many of them changed the picture.
    rechecked: u32,
    replaced: u32,
    first_error: Option<i32>,
}

pub enum Lookup {
    /// Extraction finished; `None` means it failed (draw the placeholder, do not retry).
    Ready(Option<Rc<Image>>),
    /// Queued or in flight.
    Pending,
}

pub struct IconCache {
    map: HashMap<(String, u32), Option<Rc<Image>>>,
    /// 图标融入背景 is on, and the calm copy of every icon in `map` by its `draw_key`. Made by
    /// the worker that loads the icon (and here for the icons cached when the switch goes
    /// on), so a draw only uploads it, as it does the icon itself.
    calm: bool,
    calm_map: HashMap<String, Rc<Image>>,
    pending: HashMap<(String, u32), InFlight>,
    /// Failed extractions waiting to be re-queued (`due`, key); `flush_retries` sends them.
    retry: Vec<(Instant, (String, u32))>,
    /// Times of the re-check passes still to come (`recheck_after_start`), and the icons to
    /// ask again at the next one (no thumbnails).
    recheck_at: Vec<Instant>,
    recheck: Vec<Request>,
    /// Cache keys whose picture a re-check replaced, for `take_replaced`.
    replaced: Vec<(String, u32)>,
    /// For each cached picture of an item with an icon of its own: the request that made it
    /// and the file it was read out of (`recheck_sources`).
    made: HashMap<(String, u32), (Request, shell::IconSource)>,
    /// For each cached thumbnail and folder preview: the request that made it
    /// (`recheck_previews`).
    previews: HashMap<(String, u32), Request>,
    tx: Sender<Request>,
    rx: Receiver<Ready>,
    /// Ids of the queued requests still wanted. A request dropped from `pending` while it
    /// waited in the channel (an icon size change, a folder left) is skipped by the workers
    /// instead of holding up the icons that are wanted now.
    live: Arc<Mutex<HashSet<u64>>>,
    variant: IconVariant,
    stats: IconStats,
    /// Failed extractions since `take_failures` last asked (for the hourly activity line).
    failures: u32,
    next_id: u64,
}

impl IconCache {
    /// Spawns the worker threads; results wake `notify` with `WM_APP_ICON_READY`.
    pub fn new(notify: HWND) -> Self {
        RUN_STARTED.get_or_init(shell::filetime_now);
        let (tx, work_rx) = channel::<Request>();
        let (done_tx, rx) = channel::<Ready>();
        let work_rx = Arc::new(Mutex::new(work_rx));
        let live: Arc<Mutex<HashSet<u64>>> = Arc::new(Mutex::new(HashSet::new()));
        let notify_raw = notify.0 as isize;
        for i in 0..WORKERS {
            let work_rx = work_rx.clone();
            let done_tx = done_tx.clone();
            let live = live.clone();
            // Default stack: the shell's and third-party icon and thumbnail handlers run on
            // this thread. (Only touched pages are committed.)
            let _ = std::thread::Builder::new()
                .name(format!("pecofence-icons-{i}"))
                .spawn(move || {
                    // Single-threaded apartment on purpose: the shell's icon handlers for
                    // Internet shortcuts (.url → IconFile) hand back the generic document icon
                    // from an MTA thread; Explorer extracts icons on STA threads too.
                    let _sta = OleGuard::init();
                    loop {
                        let req = {
                            let Ok(guard) = work_rx.lock() else { break };
                            guard.recv()
                        };
                        let Ok(req) = req else { break };
                        if !live
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .contains(&req.id)
                        {
                            continue;
                        }
                        let ready = |r: Ready| {
                            let sent = done_tx.send(r).is_ok();
                            if sent {
                                window::post_message(
                                    HWND(notify_raw as *mut core::ffi::c_void),
                                    WM_APP_ICON_READY,
                                    0,
                                    0,
                                );
                            }
                            sent
                        };
                        // A re-check after a shell notice: only a picture whose file changed
                        // is read again.
                        if let Some(was) = &req.recheck_source {
                            let now = shell::file_stamp(&was.file);
                            let changed = now.is_some_and(|stamp| stamp != was.stamp);
                            tracing::debug!(key = %req.key, changed, there = now.is_some(), "icon re-check after a shell notice: has its file changed");
                            if !changed {
                                let unchanged = Ready {
                                    key: req.key,
                                    size_px: req.size_px,
                                    id: req.id,
                                    image: None,
                                    calm: None,
                                    error: None,
                                    still_there: false,
                                    source: None,
                                    unchanged: true,
                                };
                                if !ready(unchanged) {
                                    break;
                                }
                                continue;
                            }
                        }
                        let source = req
                            .own_icon
                            .then(|| shell::icon_source(&req.path))
                            .flatten();
                        let run_started = *RUN_STARTED.get_or_init(shell::filetime_now);
                        let from_file = source
                            .as_ref()
                            .filter(|s| {
                                reads_from_file(s, req.recheck_source.is_some(), run_started)
                            })
                            .and_then(|s| shell::icon_file_image(&s.file, s.index, req.size_px));
                        if req.own_icon {
                            tracing::debug!(key = %req.key, icon_file = source.is_some(), from_file = from_file.is_some(), "icon of an item with an icon of its own: whether it has an icon file here, and whether the picture is read from it");
                        }
                        if from_file.is_some() {
                            let ext = shell::log_ext(&req.path);
                            tracing::info!(
                                file_ext = ext.as_str(),
                                size_px = req.size_px,
                                recheck = req.recheck_source.is_some(),
                                "icon read from its own file: the file is not as it was when this run started"
                            );
                        }
                        // A busy file counts as a failure, so it is asked for again later.
                        let busy = req.wait_until_free && shell::file_busy(&req.path);
                        if busy {
                            tracing::debug!(key = %req.key, "file in use; icon asked for later");
                        }
                        let bin = req
                            .recycle_bin_full
                            .and_then(|full| shell::recycle_bin_image(full, req.size_px));
                        let shown = if busy {
                            Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                                ERROR_SHARING_VIOLATION,
                            )))
                        } else {
                            from_file.or(bin).map_or_else(
                                || shell::shell_image(&req.path, req.size_px, req.icon_only),
                                Ok,
                            )
                        };
                        let (image, error) = match shown {
                            Ok(mut img) => {
                                // The shell hands back a blank or generic picture without an
                                // error when it could not read the icon. For a file with an
                                // icon of its own that is worth a line, and a shortcut is read
                                // by hand: the icon it names, else its target's.
                                let dull = shell::dull_icon(&img)
                                    .filter(|reason| req.own_icon || *reason == "blank");
                                if let Some(reason) = dull {
                                    let lnk = req
                                        .path
                                        .extension()
                                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                                    let own = (lnk && req.icon_only)
                                        .then(|| shell::shortcut_icon(&req.path, req.size_px))
                                        .flatten();
                                    note_dull(&req.path, reason, None, own.is_some());
                                    if let Some(own) = own {
                                        img = own;
                                    }
                                }
                                if let Some(arrow) = req.link_arrow
                                    && shell::is_link(&req.path)
                                {
                                    // An image smaller than asked for is drawn scaled up.
                                    let px = img.width.max(img.height);
                                    shell::add_link_overlay(
                                        &mut img,
                                        arrow * px / req.size_px.max(1),
                                    );
                                }
                                let mut image = Image {
                                    width: img.width,
                                    height: img.height,
                                    bgra: img.bgra,
                                };
                                req.variant.apply(&mut image);
                                (Some(image), None)
                            }
                            Err(e) => (None, Some(e.code().0)),
                        };
                        let calm = image.as_ref().filter(|_| req.calm).map(calm_copy);
                        let still_there = image.is_none()
                            && (req.path.exists() || shell::is_namespace_path(&req.path));
                        let done = Ready {
                            key: req.key,
                            size_px: req.size_px,
                            id: req.id,
                            image,
                            calm,
                            error,
                            still_there,
                            source,
                            unchanged: false,
                        };
                        if !ready(done) {
                            break;
                        }
                    }
                });
        }
        Self {
            map: HashMap::new(),
            calm: false,
            calm_map: HashMap::new(),
            pending: HashMap::new(),
            retry: Vec::new(),
            recheck_at: Vec::new(),
            recheck: Vec::new(),
            replaced: Vec::new(),
            made: HashMap::new(),
            previews: HashMap::new(),
            tx,
            rx,
            live,
            variant: IconVariant::default(),
            stats: IconStats::default(),
            failures: 0,
            next_id: 0,
        }
    }

    /// Changes the global tint / shortcut arrow processing; drops everything cached (callers
    /// must also drop the per-window icon references).
    pub fn set_variant(&mut self, variant: IconVariant) -> bool {
        let variant = variant.normalized();
        if self.variant == variant {
            return false;
        }
        self.variant = variant;
        self.map.clear();
        self.calm_map.clear();
        self.made.clear();
        self.previews.clear();
        self.pending.clear();
        self.live_lock().clear();
        self.retry.clear();
        true
    }

    fn live_lock(&self) -> std::sync::MutexGuard<'_, HashSet<u64>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues `req` for the workers.
    fn send(&self, req: &Request) {
        self.live_lock().insert(req.id);
        let _ = self.tx.send(req.clone());
    }

    /// Drops the pending entries `keep` rejects; the workers skip their queued requests.
    fn drop_pending(&mut self, keep: impl Fn(&(String, u32)) -> bool) {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        self.pending.retain(|k, f| {
            let keep = keep(k);
            if !keep {
                live.remove(&f.req.id);
            }
            keep
        });
    }

    pub fn cache_key(key: &IconKey) -> String {
        match key {
            IconKey::ByExt(e) => format!("ext:{e}"),
            IconKey::ByContent { path, mtime } => format!("file:{path}:{mtime}"),
        }
    }

    /// Cached image, or queues extraction and reports `Pending`. `dpi` is the monitor's, for
    /// the size of the shortcut arrow.
    pub fn get(
        &mut self,
        key: &IconKey,
        path: &Path,
        size_px: u32,
        dpi: u32,
        icon_only: bool,
    ) -> Lookup {
        let k = (
            format!("{}{}", Self::cache_key(key), self.variant.suffix()),
            size_px,
        );
        if let Some(entry) = self.map.get(&k) {
            return Lookup::Ready(entry.clone());
        }
        if !self.pending.contains_key(&k) {
            self.next_id += 1;
            let recycle_bin_full = match key {
                IconKey::ByContent { mtime, .. } if shell::is_recycle_bin_path(path) => {
                    Some(*mtime != 0)
                }
                _ => None,
            };
            let req = Request {
                key: k.0.clone(),
                path: path.to_path_buf(),
                size_px,
                icon_only,
                variant: self.variant,
                calm: self.calm,
                id: self.next_id,
                recycle_bin_full,
                link_arrow: (self.variant.shortcut_arrows
                    && matches!(key, IconKey::ByContent { .. }))
                .then(|| arrow_px(size_px, dpi)),
                // Per-file icons of files (not thumbnails, folder previews or namespace items).
                wait_until_free: icon_only
                    && matches!(key, IconKey::ByContent { .. })
                    && !shell::is_namespace_path(path),
                own_icon: icon_only
                    && matches!(key, IconKey::ByContent { .. })
                    && !shell::is_namespace_path(path),
                recheck_source: None,
            };
            self.send(&req);
            self.pending.insert(
                k,
                InFlight {
                    req,
                    attempts: 0,
                    recheck: false,
                },
            );
        }
        Lookup::Pending
    }

    /// 图标融入背景 is on: fences draw their icons calm unless the pointer is in them.
    pub fn calm(&self) -> bool {
        self.calm
    }

    /// 图标融入背景 switched. The cached icons stay (nothing is extracted again): on makes the
    /// calm copy of each, off drops the copies. Returns how many copies were made or dropped,
    /// `None` when the switch did not change.
    pub fn set_calm(&mut self, on: bool) -> Option<usize> {
        if self.calm == on {
            return None;
        }
        self.calm = on;
        let dropped = self.calm_map.len();
        self.calm_map.clear();
        if !on {
            return Some(dropped);
        }
        for ((k, px), img) in &self.map {
            if let Some(img) = img {
                self.calm_map
                    .insert(format!("{k}@{px}"), Rc::new(calm_copy(img)));
            }
        }
        Some(self.calm_map.len())
    }

    /// The calm copy of the icon with this `draw_key`, while 图标融入背景 is on.
    pub fn calm_image(&self, draw_key: &str) -> Option<Rc<Image>> {
        self.calm_map.get(draw_key).cloned()
    }

    /// Bitmap-cache key for an icon as currently processed (variant suffix included).
    pub fn draw_key(&self, key: &IconKey, size_px: u32) -> String {
        format!(
            "{}{}@{}",
            Self::cache_key(key),
            self.variant.suffix(),
            size_px
        )
    }

    /// Moves finished extractions into the cache. Returns how many arrived.
    pub fn drain_results(&mut self) -> usize {
        let mut n = 0;
        let now = Instant::now();
        while let Ok(mut r) = self.rx.try_recv() {
            self.live_lock().remove(&r.id);
            let k = (r.key, r.size_px);
            let Some(f) = self.pending.get_mut(&k).filter(|f| f.req.id == r.id) else {
                // Dropped while in flight: an old variant, or a file whose icon changed.
                continue;
            };
            if f.recheck {
                let req = f.req.clone();
                self.pending.remove(&k);
                if r.unchanged {
                    continue;
                }
                if let Some(source) = r.source
                    && self.map.contains_key(&k)
                {
                    self.made.insert(k.clone(), (req.clone(), source));
                }
                self.finish_recheck(k, req, r.image);
                continue;
            }
            if let Some(e) = r.error {
                self.stats.first_error.get_or_insert(e);
            }
            if r.image.is_none() && f.attempts < RETRY_ATTEMPTS && r.still_there {
                // Still there but not extractable right now: try again later, and keep the
                // entry pending so the windows keep showing the loading tile instead of the
                // failure placeholder.
                let delay = RETRY_DELAYS_MS[f.attempts as usize % RETRY_DELAYS_MS.len()];
                f.attempts += 1;
                // The last retry takes what the shell hands back, also for a file still busy.
                if f.attempts == RETRY_ATTEMPTS {
                    f.req.wait_until_free = false;
                }
                tracing::debug!(key = %k.0, attempt = f.attempts, delay_ms = delay, error = ?r.error, "icon extraction failed; retrying");
                self.stats.retried += 1;
                self.retry.push((now + Duration::from_millis(delay), k));
                continue;
            }
            match &r.image {
                Some(img) => {
                    self.stats.ok += 1;
                    // Bigger images come back scaled down to the box, smaller ones get drawn
                    // scaled up.
                    if img.width.max(img.height) < k.1 {
                        self.stats.smaller += 1;
                    }
                }
                None => {
                    self.stats.failed += 1;
                    note_dull_from_ui(&f.req.path, "failed", r.error);
                }
            }
            // Thumbnails are not asked again; folders are, though their requests ask for a
            // preview of the contents.
            if (f.req.icon_only || !thumbnail_capable(&f.req.path)) && !self.recheck_at.is_empty() {
                self.recheck.push(f.req.clone());
            }
            match r.source {
                Some(source) => self.made.insert(k.clone(), (f.req.clone(), source)),
                None => self.made.remove(&k),
            };
            if !f.req.icon_only {
                self.previews.insert(k.clone(), f.req.clone());
            }
            self.pending.remove(&k);
            if self.calm
                && let Some(img) = &r.image
            {
                // Asked for before the switch went on: the copy is made here.
                let calm = r.calm.take().unwrap_or_else(|| calm_copy(img));
                self.calm_map
                    .insert(format!("{}@{}", k.0, k.1), Rc::new(calm));
            }
            self.map.insert(k, r.image.map(Rc::new));
            n += 1;
        }
        if self.pending.is_empty() {
            self.log_stats();
        }
        n
    }

    /// A re-check came back: keeps the picture shown unless the shell now hands back a
    /// different one (a failure keeps it too).
    fn finish_recheck(&mut self, k: (String, u32), req: Request, image: Option<Image>) {
        self.stats.rechecked += 1;
        if let Some(img) = image
            && let Some(shown) = self.map.get_mut(&k)
            && shown.as_ref().is_none_or(|s| {
                (s.width, s.height) != (img.width, img.height) || s.bgra != img.bgra
            })
        {
            if self.calm {
                self.calm_map
                    .insert(format!("{}@{}", k.0, k.1), Rc::new(calm_copy(&img)));
            }
            *shown = Some(Rc::new(img));
            self.stats.replaced += 1;
            self.replaced.push(k);
        }
        if !self.recheck_at.is_empty() && req.recheck_source.is_none() {
            self.recheck.push(req);
        }
    }

    /// The shell says that icons changed (`shell_notify::icons_changed`): asks again for the
    /// cached pictures of items with an icon of their own, each one only when the file it was
    /// read out of is no longer as it was when the picture was made. The workers look at the
    /// files; a picture that comes back different replaces the one shown (`take_replaced`).
    /// Returns how many pictures are looked at.
    pub fn recheck_sources(&mut self) -> usize {
        let ask: Vec<((String, u32), Request)> = self
            .made
            .iter()
            .filter(|(k, _)| self.map.contains_key(*k) && !self.pending.contains_key(*k))
            .map(|(k, (req, source))| {
                let req = Request {
                    wait_until_free: false,
                    recheck_source: Some(source.clone()),
                    ..req.clone()
                };
                (k.clone(), req)
            })
            .collect();
        self.ask_again(ask)
    }

    /// Explorer's 「始终显示图标，从不显示缩略图」 switched, and the shell hands out the other kind
    /// of picture from then on: asks again for every cached thumbnail and folder preview. A
    /// picture that comes back different replaces the one shown (`take_replaced`). Returns how
    /// many pictures are asked again.
    pub fn recheck_previews(&mut self) -> usize {
        let ask = self
            .previews
            .iter()
            .filter(|(k, _)| self.map.contains_key(*k))
            .map(|(k, req)| (k.clone(), req.clone()))
            .collect();
        self.ask_again(ask)
    }

    /// Sends `ask` to the workers as re-checks of pictures already cached. A re-check of the
    /// same picture that is still on its way is dropped: its answer may be the old one.
    fn ask_again(&mut self, ask: Vec<((String, u32), Request)>) -> usize {
        let asked = ask.len();
        for (k, req) in ask {
            self.next_id += 1;
            let req = Request {
                id: self.next_id,
                calm: self.calm,
                ..req
            };
            self.send(&req);
            let fresh = InFlight {
                req,
                attempts: RETRY_ATTEMPTS,
                recheck: true,
            };
            if let Some(old) = self.pending.insert(k, fresh) {
                self.live_lock().remove(&old.req.id);
            }
        }
        asked
    }

    /// Asks every icon and folder (not the thumbnails) again at `RECHECK_AFTER_START_S`.
    pub fn recheck_after_start(&mut self) {
        let now = Instant::now();
        self.recheck_at = RECHECK_AFTER_START_S
            .iter()
            .map(|s| now + Duration::from_secs(*s))
            .collect();
    }

    /// Draw keys (see `draw_key`) of the icons re-checks replaced since the last call.
    pub fn take_replaced(&mut self) -> HashSet<String> {
        self.replaced
            .drain(..)
            .map(|(k, px)| format!("{k}@{px}"))
            .collect()
    }

    /// One line per burst of extractions (startup, an icon size change, new files), once
    /// nothing is pending any more; at info only when something went wrong.
    /// Failed extractions since the last call.
    pub fn take_failures(&mut self) -> u32 {
        std::mem::take(&mut self.failures)
    }

    fn log_stats(&mut self) {
        let s = std::mem::take(&mut self.stats);
        self.failures = self.failures.saturating_add(s.failed as u32);
        if s.ok + s.failed + s.rechecked == 0 {
            return;
        }
        // No field at all when nothing failed (an empty value read as a lost one).
        let error = s.first_error.map(|e| format!("{:#010x}", e as u32));
        if s.failed + s.retried + s.smaller + s.replaced > 0 {
            tracing::info!(
                ok = s.ok,
                failed = s.failed,
                retried = s.retried,
                smaller = s.smaller,
                rechecked = s.rechecked,
                replaced = s.replaced,
                error = error.as_deref(),
                "icons extracted"
            );
        } else {
            tracing::debug!(ok = s.ok, rechecked = s.rechecked, "icons extracted");
        }
    }

    /// The workers have something to read: more is asked for than what waits for another try.
    pub fn reading(&self) -> bool {
        self.pending.len() > self.retry.len()
    }

    /// Re-queues the retries and the re-check pass that are due; returns how long until the
    /// next one (None = nothing outstanding), so the caller can arm a timer.
    pub fn flush_retries(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let mut i = 0;
        while i < self.retry.len() {
            if self.retry[i].0 <= now {
                let (_, k) = self.retry.swap_remove(i);
                if let Some(f) = self.pending.get(&k) {
                    self.send(&f.req);
                }
            } else {
                i += 1;
            }
        }
        if self.recheck_at.first().is_some_and(|t| *t <= now) {
            self.recheck_at.remove(0);
            for req in std::mem::take(&mut self.recheck) {
                let k = (req.key.clone(), req.size_px);
                // Dropped since (`invalidate`, `sweep`, `set_variant`) or asked for afresh.
                if !self.map.contains_key(&k) || self.pending.contains_key(&k) {
                    continue;
                }
                self.next_id += 1;
                let req = Request {
                    id: self.next_id,
                    ..req
                };
                self.send(&req);
                self.pending.insert(
                    k,
                    InFlight {
                        req,
                        attempts: RETRY_ATTEMPTS,
                        recheck: true,
                    },
                );
            }
        }
        self.retry
            .iter()
            .map(|(due, _)| due)
            .chain(self.recheck_at.first())
            .map(|due| due.saturating_duration_since(now))
            .min()
    }

    pub fn invalidate(&mut self, key: &IconKey) {
        let prefix = Self::cache_key(key);
        let hit = |k: &str| {
            (k.starts_with(&prefix) && k[prefix.len()..].starts_with(['#'])) || k == prefix
        };
        self.map.retain(|(k, _), _| !hit(k));
        self.made.retain(|(k, _), _| !hit(k));
        self.previews.retain(|(k, _), _| !hit(k));
        self.calm_map
            .retain(|k, _| !hit(k.rsplit_once('@').map_or(k.as_str(), |(k, _)| k)));
        self.drop_pending(|(k, _)| !hit(k));
        self.retry.retain(|(_, (k, _))| !hit(k));
    }

    /// Keeps only the icons in `needed` (`draw_key`s of what the fence windows show or can
    /// switch to, see `App::needed_icons`): other sizes and DPIs, folders a portal has left,
    /// items no fence shows and older versions of changed files go, and so do extractions
    /// nobody waits for any more. A window that asks again gets the icon extracted again.
    /// Returns how many cached icons were dropped.
    pub fn retain_needed(&mut self, needed: &HashSet<String>) -> usize {
        let before = self.map.len();
        self.map
            .retain(|(k, px), _| needed.contains(&format!("{k}@{px}")));
        self.made
            .retain(|(k, px), _| needed.contains(&format!("{k}@{px}")));
        self.previews
            .retain(|(k, px), _| needed.contains(&format!("{k}@{px}")));
        self.calm_map.retain(|k, _| needed.contains(k));
        self.drop_unneeded_requests(needed);
        before - self.map.len()
    }

    /// Drops the extractions nobody waits for any more (`needed` as in [`Self::retain_needed`])
    /// and keeps every cached icon. An icon size change or a portal navigating calls this at
    /// once: the GPU trim prunes the same requests, but only when drawing has gone quiet, and
    /// every icon that arrives meanwhile redraws a fence.
    pub fn drop_unneeded_requests(&mut self, needed: &HashSet<String>) {
        let keep = |(k, px): &(String, u32)| needed.contains(&format!("{k}@{px}"));
        self.drop_pending(keep);
        self.retry.retain(|(_, k)| keep(k));
    }

    /// A `draw_key`: an icon upload in the bitmap cache, which also holds backdrop crops.
    pub fn is_draw_key(key: &str) -> bool {
        key.starts_with("file:") || key.starts_with("ext:")
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }
}

/// Pixel size of the shortcut arrow image Explorer's desktop draws over an icon of `size_px` on
/// a monitor of `dpi` (measured on Windows 11 at 100% and 150%, icons of 16 to 256 DIPs): the
/// 16 DIP arrow on icons under 32 DIPs, the 32 DIP one up to 48 DIPs, and 0.3 DIP more for every
/// DIP above that.
pub fn arrow_px(size_px: u32, dpi: u32) -> u32 {
    let scale = dpi.max(96) as f32 / 96.0;
    let dip = size_px as f32 / scale;
    let arrow = if dip < 32.0 {
        16.0
    } else {
        32.0 + (dip - 48.0).max(0.0) * 0.3
    };
    (arrow * scale).round() as u32
}

/// Decides how an item's icon is cached: per-extension for ordinary documents, per-file for
/// things whose icon depends on content (executables, shortcuts, images, folders with icons or
/// a preview of their contents, types with a thumbnail or icon handler). The flag is true for
/// an icon without a thumbnail.
pub fn icon_key_for(path: &Path, is_folder: bool, mtime: i64) -> (IconKey, bool) {
    // Namespace items have no extension; each one has its own icon, and the Recycle Bin's
    // changes with its contents (encoded in `mtime`).
    if pecofence_platform::shell::is_namespace_path(path) {
        return (
            IconKey::ByContent {
                path: path.to_string_lossy().to_lowercase(),
                mtime,
            },
            true,
        );
    }
    let ext = extension(path);
    let picture = file_picture(&ext);
    let key = if is_folder || picture != FilePicture::TypeIcon {
        IconKey::ByContent {
            path: path.to_string_lossy().to_lowercase(),
            mtime,
        }
    } else {
        IconKey::ByExt(ext)
    };
    // Folders show a preview of their contents as on Windows 11's desktop. With Explorer's
    // 「始终显示图标，从不显示缩略图」 on, the shell hands back the plain icon itself.
    (key, picture != FilePicture::Thumbnail && !is_folder)
}

/// [`icon_key_for`] for a file with the attributes `attrs`. A cloud file that is only online
/// has a key of its own: the shell hands back the icon of its type without reading the file,
/// and once Windows has downloaded it (its modified time stays the same) the file's own
/// picture is asked for.
pub fn icon_key_for_entry(path: &Path, is_folder: bool, mtime: i64, attrs: u32) -> (IconKey, bool) {
    let (key, icon_only) = icon_key_for(path, is_folder, mtime);
    let key = match key {
        IconKey::ByContent { path, mtime } if shell::attrs_online_only(attrs) => {
            IconKey::ByContent {
                path,
                mtime: !mtime,
            }
        }
        other => other,
    };
    (key, icon_only)
}

/// `.pdf` for `a.PDF`, empty without an extension.
fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

/// What Explorer shows for the files of type `ext`.
fn file_picture(ext: &str) -> FilePicture {
    match ext {
        "" => FilePicture::TypeIcon,
        ".exe" | ".lnk" | ".url" | ".website" | ".ico" | ".cur" | ".appref-ms" | ".scr" => {
            FilePicture::OwnIcon
        }
        ".png" | ".jpg" | ".jpeg" | ".gif" | ".bmp" | ".webp" | ".heic" | ".tif" | ".tiff"
        | ".mp4" | ".mkv" | ".mov" | ".avi" => FilePicture::Thumbnail,
        // Other types as the shell has them registered (a PDF reader's thumbnails, an icon
        // handler), asked once per type: a handler installed while PecoFence runs counts from
        // the next start.
        _ => {
            static TYPES: OnceLock<Mutex<HashMap<String, FilePicture>>> = OnceLock::new();
            let mut types = TYPES
                .get_or_init(Default::default)
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *types
                .entry(ext.to_string())
                .or_insert_with(|| shell::file_picture(ext))
        }
    }
}

/// The shell hands back a thumbnail of the file.
fn thumbnail_capable(path: &Path) -> bool {
    file_picture(&extension(path)) == FilePicture::Thumbnail
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub #244: the log says where this process's view of a missing target ends.
    #[test]
    fn missing_target_says_how_far_its_folders_are_seen() {
        let dir =
            std::env::temp_dir().join(format!("pecofence-icons-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("Programs").join("App").join("App.exe");
        let m = missing_from(&target);
        assert_eq!(m.levels, target.ancestors().count());
        assert_eq!(m.seen, m.levels - 3);
        assert!(matches!(m.error, Some(2 | 3)), "{m:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only what a window needs stays: the size it shows now, for the items it shows. Other
    /// sizes, a folder a portal left, an older version of a changed file and extractions
    /// nobody waits for go; backdrop crops in the bitmap cache are not icons.
    #[test]
    fn retain_needed_keeps_only_the_needed_sizes_and_items() {
        let mut cache = IconCache::new(HWND::default());
        cache.set_variant(IconVariant {
            shortcut_arrows: true,
            ..IconVariant::default()
        });
        let file = |path: &str, mtime| IconKey::ByContent {
            path: path.into(),
            mtime,
        };
        let shown = file("c:\\pics\\a.jpg", 2);
        let older = file("c:\\pics\\a.jpg", 1);
        let left = file("c:\\pics\\sub\\b.jpg", 1);
        let txt = IconKey::ByExt(".txt".into());
        let suffix = cache.variant.suffix();
        for (key, px) in [
            (&shown, 48),
            (&shown, 96),
            (&older, 48),
            (&left, 48),
            (&txt, 72),
        ] {
            let k = format!("{}{suffix}", IconCache::cache_key(key));
            cache.map.insert((k, px), None);
        }
        // Still extracting: one icon a window waits for, one nobody needs any more.
        let path = Path::new("c:\\pf-test-missing.jpg");
        assert!(matches!(
            cache.get(&shown, path, 72, 96, false),
            Lookup::Pending
        ));
        assert!(matches!(
            cache.get(&left, path, 96, 96, false),
            Lookup::Pending
        ));
        let needed: HashSet<String> = [
            cache.draw_key(&shown, 48),
            cache.draw_key(&shown, 72),
            cache.draw_key(&txt, 72),
        ]
        .into_iter()
        .collect();
        assert_eq!(cache.retain_needed(&needed), 3);
        let mut kept: Vec<String> = cache
            .map
            .keys()
            .map(|(k, px)| format!("{k}@{px}"))
            .collect();
        kept.sort();
        let mut want = vec![cache.draw_key(&shown, 48), cache.draw_key(&txt, 72)];
        want.sort();
        assert_eq!(kept, want);
        let pending: Vec<u32> = cache.pending.keys().map(|(_, px)| *px).collect();
        assert_eq!(pending, vec![72]);
        assert!(IconCache::is_draw_key(&cache.draw_key(&left, 96)));
        assert!(IconCache::is_draw_key(&cache.draw_key(&txt, 20)));
        assert!(!IconCache::is_draw_key("backdrop:noise"));
        assert!(!IconCache::is_draw_key("backdrop:1a2b3c"));
    }

    /// 图标融入背景 changes no cached picture: switching it extracts nothing again. On makes a
    /// calm copy of every cached icon and of every icon that arrives (the worker's, or one made
    /// here for a request from before the switch); off drops the copies and keeps the icons.
    #[test]
    fn calm_switch_keeps_the_icons_and_makes_or_drops_the_copies() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let path = Path::new("C:\\pf-test.pf-calm");
        let (a, b) = (
            IconKey::ByExt(".pf-calm-a".into()),
            IconKey::ByExt(".pf-calm-b".into()),
        );
        let red = Image::solid(2, 2, [200, 0, 0]);
        cache
            .map
            .insert(("ext:.pf-calm-a".into(), 48), Some(Rc::new(red.clone())));
        assert_eq!(cache.set_calm(true), Some(1));
        assert_eq!(cache.set_calm(true), None);
        assert!(cache.calm());
        // The icon is still there under the same key, and nothing was asked of the workers.
        assert_eq!(cache.draw_key(&a, 48), "ext:.pf-calm-a@48");
        assert!(matches!(
            cache.get(&a, path, 48, 96, true),
            Lookup::Ready(Some(_))
        ));
        assert!(cache.pending.is_empty());
        let calm = cache.calm_image(&cache.draw_key(&a, 48)).unwrap();
        assert_eq!(&calm.bgra[..4], &calm_copy(&red).bgra[..4]);
        assert_ne!(calm.bgra, red.bgra);
        // An icon that arrives while the switch is on: asked for with the copy.
        assert!(matches!(cache.get(&b, path, 48, 96, true), Lookup::Pending));
        let asked = cache.pending.values().next().unwrap().req.clone();
        assert!(asked.calm);
        done.send(Ready {
            key: asked.key,
            size_px: 48,
            id: asked.id,
            image: Some(red.clone()),
            calm: None,
            error: None,
            still_there: false,
            source: None,
            unchanged: false,
        })
        .unwrap();
        assert_eq!(cache.drain_results(), 1);
        assert!(cache.calm_image(&cache.draw_key(&b, 48)).is_some());
        // An icon no window needs any more takes its copy along.
        let needed: HashSet<String> = [cache.draw_key(&a, 48)].into_iter().collect();
        cache.retain_needed(&needed);
        assert!(cache.calm_image(&cache.draw_key(&b, 48)).is_none());
        // Off: the copy goes, the icon stays.
        assert_eq!(cache.set_calm(false), Some(1));
        assert!(cache.calm_image(&cache.draw_key(&a, 48)).is_none());
        assert!(matches!(
            cache.get(&a, path, 48, 96, true),
            Lookup::Ready(Some(_))
        ));
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn results_of_dropped_requests_are_not_cached() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let key = IconKey::ByExt(".pf-test".into());
        let path = Path::new("C:\\pf-test.pf-test");
        let ready = |id, k: &str| Ready {
            key: k.to_string(),
            size_px: 96,
            id,
            image: Some(Image::solid(1, 1, [0; 3])),
            calm: None,
            error: None,
            still_there: false,
            source: None,
            unchanged: false,
        };
        // The first request is dropped in flight and asked again; only the second one counts.
        assert!(matches!(
            cache.get(&key, path, 96, 96, false),
            Lookup::Pending
        ));
        cache.invalidate(&key);
        assert!(matches!(
            cache.get(&key, path, 96, 96, false),
            Lookup::Pending
        ));
        done.send(ready(1, "ext:.pf-test")).unwrap();
        assert_eq!(cache.drain_results(), 0);
        assert!(matches!(
            cache.get(&key, path, 96, 96, false),
            Lookup::Pending
        ));
        done.send(ready(2, "ext:.pf-test")).unwrap();
        assert_eq!(cache.drain_results(), 1);
        assert!(matches!(
            cache.get(&key, path, 96, 96, false),
            Lookup::Ready(Some(_))
        ));
        // A result for a variant that was switched away from stays out of the cache.
        assert!(matches!(
            cache.get(&IconKey::ByExt(".pf-other".into()), path, 96, 96, false),
            Lookup::Pending
        ));
        cache.set_variant(IconVariant {
            shortcut_arrows: true,
            ..IconVariant::default()
        });
        done.send(ready(3, "ext:.pf-other")).unwrap();
        assert_eq!(cache.drain_results(), 0);
        assert_eq!(cache.len(), 0);
    }

    /// Requests dropped while they wait in the channel are no longer wanted: the workers skip
    /// them (see the `live` set), so a new icon size does not queue behind the old one.
    #[test]
    fn dropped_requests_leave_the_live_set() {
        let mut cache = IconCache::new(HWND::default());
        let path = Path::new("C:\\pf-test.pf-test");
        let a = IconKey::ByExt(".pf-live-a".into());
        let b = IconKey::ByExt(".pf-live-b".into());
        assert!(matches!(
            cache.get(&a, path, 48, 96, false),
            Lookup::Pending
        ));
        assert!(matches!(
            cache.get(&a, path, 96, 96, false),
            Lookup::Pending
        ));
        assert!(matches!(
            cache.get(&b, path, 48, 96, false),
            Lookup::Pending
        ));
        let ids: Vec<u64> = cache.pending.values().map(|f| f.req.id).collect();
        assert_eq!(cache.live_lock().len(), 3);
        assert!(ids.iter().all(|id| cache.live_lock().contains(id)));
        // Another size for `a` (what an icon size change drops at once): its two old requests
        // go, `b`'s stays wanted, and a cached icon nobody needs stays too.
        let unneeded = (
            format!("{}{}", IconCache::cache_key(&a), cache.variant.suffix()),
            32,
        );
        cache.map.insert(unneeded.clone(), None);
        let needed: HashSet<String> = [cache.draw_key(&a, 72), cache.draw_key(&b, 48)]
            .into_iter()
            .collect();
        cache.drop_unneeded_requests(&needed);
        assert!(cache.map.contains_key(&unneeded));
        assert_eq!(cache.pending.len(), 1);
        let b_id = cache.pending[&(IconCache::cache_key(&b), 48)].req.id;
        assert_eq!(
            cache.live_lock().iter().copied().collect::<Vec<_>>(),
            vec![b_id]
        );
        cache.invalidate(&b);
        assert!(cache.live_lock().is_empty());
        // The variant switch drops everything queued.
        assert!(matches!(
            cache.get(&a, path, 72, 96, false),
            Lookup::Pending
        ));
        cache.set_variant(IconVariant {
            shortcut_arrows: true,
            ..IconVariant::default()
        });
        assert!(cache.live_lock().is_empty());
    }

    /// A namespace item has no file to check for: a failed extraction (`E_PENDING` from the
    /// shell) is retried instead of leaving the failure glyph for the rest of the session.
    #[test]
    fn failed_namespace_icons_are_retried() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let this_pc = Path::new("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");
        let (key, _) = icon_key_for(this_pc, false, 0);
        assert!(matches!(
            cache.get(&key, this_pc, 48, 96, true),
            Lookup::Pending
        ));
        done.send(Ready {
            key: IconCache::cache_key(&key),
            size_px: 48,
            id: 1,
            image: None,
            calm: None,
            error: Some(0x8000_000Au32 as i32),
            still_there: true,
            source: None,
            unchanged: false,
        })
        .unwrap();
        assert_eq!(cache.drain_results(), 0);
        assert_eq!(cache.retry.len(), 1);
        assert!(matches!(
            cache.get(&key, this_pc, 48, 96, true),
            Lookup::Pending
        ));
    }

    /// A program's icon is asked for again while its file is busy, and the last retry takes the
    /// shell's answer whatever it is; type icons and thumbnails never wait.
    #[test]
    fn busy_files_are_asked_again_until_the_last_retry() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let exe = Path::new("C:\\pf-test-missing\\geek.exe");
        let (key, icon_only) = icon_key_for(exe, false, 1);
        assert!(icon_only);
        assert!(matches!(
            cache.get(&key, exe, 48, 96, icon_only),
            Lookup::Pending
        ));
        let k = (IconCache::cache_key(&key), 48);
        assert!(cache.pending[&k].req.wait_until_free);
        for attempt in 1..=RETRY_ATTEMPTS {
            let id = cache.pending[&k].req.id;
            done.send(Ready {
                key: k.0.clone(),
                size_px: 48,
                id,
                image: None,
                calm: None,
                error: Some(ERROR_SHARING_VIOLATION),
                still_there: true,
                source: None,
                unchanged: false,
            })
            .unwrap();
            assert_eq!(cache.drain_results(), 0);
            assert_eq!(
                cache.pending[&k].req.wait_until_free,
                attempt < RETRY_ATTEMPTS
            );
        }
        let txt = Path::new("C:\\pf-test-missing\\a.txt");
        let (txt_key, txt_icon) = icon_key_for(txt, false, 1);
        cache.get(&txt_key, txt, 48, 96, txt_icon);
        assert!(
            !cache.pending[&(IconCache::cache_key(&txt_key), 48)]
                .req
                .wait_until_free
        );
        let jpg = Path::new("C:\\pf-test-missing\\a.jpg");
        let (jpg_key, jpg_icon) = icon_key_for(jpg, false, 1);
        cache.get(&jpg_key, jpg, 48, 96, jpg_icon);
        assert!(
            !cache.pending[&(IconCache::cache_key(&jpg_key), 48)]
                .req
                .wait_until_free
        );
    }

    #[test]
    fn rechecks_after_start_replace_changed_pictures_only() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        cache.recheck_after_start();
        let path = Path::new("C:\\pf-test-missing.lnk");
        let keys: Vec<String> = (0..3).map(|i| format!("ext:.pf-recheck{i}")).collect();
        let answer = |cache: &mut IconCache, k: &str, image: Option<u8>| {
            let id = cache.pending[&(k.to_string(), 48)].req.id;
            done.send(Ready {
                key: k.to_string(),
                size_px: 48,
                id,
                image: image.map(|v| Image::solid(1, 1, [v; 3])),
                calm: None,
                error: None,
                still_there: false,
                source: None,
                unchanged: false,
            })
            .unwrap();
            cache.drain_results();
        };
        // First answers: a generic picture, a failure (no file, so no quick retry), the real one.
        for (k, first) in keys.iter().zip([Some(1), None, Some(3)]) {
            let key = IconKey::ByExt(k.trim_start_matches("ext:").to_string());
            assert!(matches!(
                cache.get(&key, path, 48, 96, true),
                Lookup::Pending
            ));
            answer(&mut cache, k, first);
        }
        assert!(cache.take_replaced().is_empty());
        assert!(
            cache
                .flush_retries()
                .is_some_and(|d| d > Duration::from_secs(20))
        );
        for pass in 0..RECHECK_AFTER_START_S.len() {
            cache.recheck_at[0] = Instant::now();
            cache.flush_retries();
            assert_eq!(cache.pending.len(), 3);
            // The shell now has the real pictures; the third one did not change.
            for (k, now) in keys.iter().zip([Some(9), Some(9), Some(3)]) {
                answer(&mut cache, k, now);
            }
            let replaced = cache.take_replaced();
            if pass == 0 {
                let want: HashSet<String> = keys[..2].iter().map(|k| format!("{k}@48")).collect();
                assert_eq!(replaced, want);
            } else {
                assert!(replaced.is_empty());
            }
        }
        assert!(cache.map[&(keys[1].clone(), 48)].is_some());
        // Done: nothing left to ask, no timer.
        assert!(cache.flush_retries().is_none() && cache.recheck.is_empty());
    }

    /// Feedback #290: after a shell notice only the pictures read out of an icon file are
    /// asked about; one whose file is as it was keeps its picture without being read, one
    /// that comes back different replaces the picture shown.
    #[test]
    fn rechecks_after_a_shell_notice_ask_about_pictures_with_an_icon_file_only() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let path = Path::new("C:\\pf-test-missing.lnk");
        let source = |n: i64| shell::IconSource {
            file: PathBuf::from("C:\\pf-test-missing.exe"),
            index: 0,
            stamp: shell::FileStamp {
                written: n,
                changed: n,
                created: n,
            },
        };
        let keys: Vec<String> = (0..3).map(|i| format!("ext:.pf-source{i}")).collect();
        let answer = |cache: &mut IconCache,
                      k: &str,
                      image: Option<u8>,
                      source: Option<shell::IconSource>| {
            let id = cache.pending[&(k.to_string(), 48)].req.id;
            done.send(Ready {
                key: k.to_string(),
                size_px: 48,
                id,
                unchanged: image.is_none(),
                image: image.map(|v| Image::solid(1, 1, [v; 3])),
                calm: None,
                error: None,
                still_there: false,
                source,
            })
            .unwrap();
            cache.drain_results();
        };
        // The first two were read out of an icon file, the third has none.
        for (k, src) in keys.iter().zip([Some(source(1)), Some(source(1)), None]) {
            let key = IconKey::ByExt(k.trim_start_matches("ext:").to_string());
            cache.get(&key, path, 48, 96, true);
            answer(&mut cache, k, Some(1), src);
        }
        assert_eq!(cache.recheck_sources(), 2);
        assert!(!cache.pending.contains_key(&(keys[2].clone(), 48)));
        let asked = &cache.pending[&(keys[0].clone(), 48)].req;
        assert_eq!(asked.recheck_source, Some(source(1)));
        // The first one's file is as it was; the second one's changed and has another icon.
        answer(&mut cache, &keys[0], None, None);
        answer(&mut cache, &keys[1], Some(9), Some(source(2)));
        let want: HashSet<String> = [format!("{}@48", keys[1])].into();
        assert_eq!(cache.take_replaced(), want);
        assert!(cache.pending.is_empty());
        assert_eq!(cache.made[&(keys[0].clone(), 48)].1, source(1));
        assert_eq!(cache.made[&(keys[1].clone(), 48)].1, source(2));
        // A picture that is dropped is no longer asked about.
        cache.invalidate(&IconKey::ByExt(".pf-source0".into()));
        assert_eq!(cache.recheck_sources(), 1);
    }

    /// Explorer's 「始终显示图标，从不显示缩略图」 switched: the thumbnails and folder previews are
    /// asked again, the type icons are not; an answer to an earlier ask is not taken.
    #[test]
    fn a_switch_of_icons_only_asks_again_for_thumbnails_and_previews_only() {
        let mut cache = IconCache::new(HWND::default());
        let (done, rx) = channel();
        cache.rx = rx;
        let path = Path::new("C:\\pf-test-missing.png");
        let keys: Vec<String> = (0..3).map(|i| format!("ext:.pf-preview{i}")).collect();
        let answer = |cache: &mut IconCache, k: &str, id: Option<u64>, image: u8| {
            let id = id.unwrap_or_else(|| cache.pending[&(k.to_string(), 48)].req.id);
            done.send(Ready {
                key: k.to_string(),
                size_px: 48,
                id,
                image: Some(Image::solid(1, 1, [image; 3])),
                calm: None,
                error: None,
                still_there: false,
                source: None,
                unchanged: false,
            })
            .unwrap();
            cache.drain_results();
        };
        // Two thumbnails and a type icon.
        for (k, icon_only) in keys.iter().zip([false, false, true]) {
            let key = IconKey::ByExt(k.trim_start_matches("ext:").to_string());
            cache.get(&key, path, 48, 96, icon_only);
            answer(&mut cache, k, None, 1);
        }
        assert_eq!(cache.recheck_previews(), 2);
        assert!(!cache.pending.contains_key(&(keys[2].clone(), 48)));
        // Switched once more before the first answer came: that answer is not taken.
        let early = cache.pending[&(keys[0].clone(), 48)].req.id;
        assert_eq!(cache.recheck_previews(), 2);
        answer(&mut cache, &keys[0], Some(early), 5);
        assert!(cache.take_replaced().is_empty());
        // The shell hands out another picture for the first, the same for the second.
        answer(&mut cache, &keys[0], None, 9);
        answer(&mut cache, &keys[1], None, 1);
        let want: HashSet<String> = [format!("{}@48", keys[0])].into();
        assert_eq!(cache.take_replaced(), want);
        assert!(cache.pending.is_empty());
        // A picture that is dropped is no longer asked about.
        cache.invalidate(&IconKey::ByExt(".pf-preview0".into()));
        assert_eq!(cache.recheck_previews(), 1);
    }

    /// Feedback #290: the shell is asked only about an icon file that is as it was before
    /// this run started; any other is read from the file, from then on.
    #[test]
    fn an_icon_file_that_is_not_as_it_was_at_the_start_is_read_from_the_file() {
        let source = |file: &str, written: i64, changed: i64, created: i64| shell::IconSource {
            file: PathBuf::from(file),
            index: 0,
            stamp: shell::FileStamp {
                written,
                changed,
                created,
            },
        };
        let started = 100;
        // As it was before the start, in any letter case.
        let app = "C:\\pf-test-reads\\App.exe";
        assert!(!reads_from_file(&source(app, 5, 90, 80), false, started));
        assert!(!reads_from_file(
            &source("c:\\PF-TEST-READS\\app.EXE", 5, 90, 80),
            false,
            started
        ));
        // Replaced by a copy that carries old times: another stamp than the first one seen.
        assert!(reads_from_file(&source(app, 4, 70, 80), false, started));
        // From the file from then on, also with the first stamp again.
        assert!(reads_from_file(&source(app, 5, 90, 80), false, started));
        // Installed after the start (written long ago, changed now), copied after the start
        // (created now), built after the start (written now): each at its first sight.
        for (name, (written, changed, created)) in [(5, 101, 80), (5, 90, 101), (101, 90, 80)]
            .into_iter()
            .enumerate()
        {
            let file = format!("C:\\pf-test-reads\\New{name}.exe");
            assert!(reads_from_file(
                &source(&file, written, changed, created),
                false,
                started
            ));
        }
        // A re-check after a shell notice found the file changed.
        let other = "C:\\pf-test-reads\\Other.exe";
        assert!(!reads_from_file(&source(other, 5, 90, 80), false, started));
        assert!(reads_from_file(&source(other, 5, 90, 80), true, started));
        assert!(reads_from_file(&source(other, 5, 90, 80), false, started));
    }

    #[test]
    fn variant_suffix_ignores_strength_without_tint() {
        let off = IconVariant::default();
        let strong = IconVariant {
            tint_strength: 90,
            ..off
        };
        assert_eq!(off.normalized(), strong.normalized());
        assert_eq!(off.suffix(), "");
        let tinted = IconVariant {
            tint: Some([1, 2, 3]),
            tint_strength: 60,
            shortcut_arrows: false,
        };
        assert_eq!(tinted.suffix(), "#t01020360");
        // Turning the shortcut arrows on or off gives every icon another key.
        let arrows = IconVariant {
            shortcut_arrows: true,
            ..off
        };
        assert_ne!(arrows.normalized(), off.normalized());
        assert_eq!(arrows.suffix(), "#a");
    }

    /// Only per-file keys get the arrow: an extension key is shared by every file of the type,
    /// and a symbolic link among them must not put its arrow on the others.
    #[test]
    fn shortcut_arrows_only_on_per_file_keys() {
        let mut cache = IconCache::new(HWND::default());
        cache.set_variant(IconVariant {
            shortcut_arrows: true,
            ..IconVariant::default()
        });
        let lnk = Path::new("C:\\pf-test-missing.lnk");
        let (lnk_key, icon_only) = icon_key_for(lnk, false, 1);
        assert!(icon_only);
        let txt = Path::new("C:\\pf-test-missing.txt");
        let (txt_key, _) = icon_key_for(txt, false, 1);
        cache.get(&lnk_key, lnk, 48, 96, true);
        cache.get(&txt_key, txt, 48, 96, true);
        let arrow = |key: &IconKey| {
            let k = (
                format!("{}{}", IconCache::cache_key(key), cache.variant.suffix()),
                48,
            );
            cache.pending[&k].req.link_arrow
        };
        assert_eq!(arrow(&lnk_key), Some(32));
        assert_eq!(arrow(&txt_key), None);
    }

    /// The arrow sizes Explorer's desktop draws, as measured (the shell's arrow icon covers
    /// about 40% of its own size): 8 px at 16 to 24 px icons, 13 px at 32 to 48 px, 19 px at
    /// 96 px and 38 px at 256 px; 150% scaling multiplies them by 1.5 at the same DIP size.
    #[test]
    fn arrow_sizes_follow_explorer() {
        let sizes = [16, 24, 32, 48, 64, 96, 128, 256].map(|px| arrow_px(px, 96));
        assert_eq!(sizes, [16, 16, 32, 32, 37, 46, 56, 94]);
        let sizes = [24, 48, 72, 144].map(|px| arrow_px(px, 144));
        assert_eq!(sizes, [24, 48, 48, 70]);
    }

    /// Folders ask for the preview of their contents; documents and shortcuts stay icons,
    /// pictures stay thumbnails.
    #[test]
    fn folders_ask_for_previews() {
        // A program that is only online in a cloud folder: another key than once it is on the
        // disk (its time is the same), a text file's key is its type's either way.
        let exe = Path::new("C:\\pf-test\\a.exe");
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        assert_ne!(
            icon_key_for_entry(exe, false, 1, RECALL_ON_DATA_ACCESS).0,
            icon_key_for_entry(exe, false, 1, 0x20).0
        );
        assert_eq!(
            icon_key_for_entry(exe, false, 1, 0x20),
            icon_key_for(exe, false, 1)
        );
        let txt = Path::new("C:\\pf-test\\a.txt");
        assert_eq!(
            icon_key_for_entry(txt, false, 1, RECALL_ON_DATA_ACCESS).0,
            icon_key_for_entry(txt, false, 1, 0x20).0
        );
        assert!(!icon_key_for(Path::new("C:\\pf-test\\Photos"), true, 1).1);
        assert!(icon_key_for(Path::new("C:\\pf-test\\a.txt"), false, 1).1);
        assert!(icon_key_for(Path::new("C:\\pf-test\\a.website"), false, 1).1);
        assert!(!icon_key_for(Path::new("C:\\pf-test\\a.jpg"), false, 1).1);
    }

    /// Types off the built-in lists go by what Windows registers for them: fonts have a
    /// thumbnail handler, animated cursors a DefaultIcon of `%1`, an unknown type neither.
    #[test]
    fn registered_handlers_give_per_file_pictures() {
        let font = icon_key_for(Path::new("C:\\pf-test\\a.ttf"), false, 1);
        assert!(matches!(font.0, IconKey::ByContent { .. }) && !font.1);
        let cursor = icon_key_for(Path::new("C:\\pf-test\\a.ani"), false, 1);
        assert!(matches!(cursor.0, IconKey::ByContent { .. }) && cursor.1);
        let unknown = icon_key_for(Path::new("C:\\pf-test\\a.pf-none"), false, 1);
        assert_eq!(unknown, (IconKey::ByExt(".pf-none".into()), true));
    }
}

#[cfg(test)]
mod namespace_icon_tests {
    use super::*;

    /// Namespace items get a per-item content key (no extension to share) whose `mtime` carries
    /// the Recycle Bin's empty/full state, and they are icons rather than thumbnails.
    #[test]
    fn namespace_items_use_content_keys() {
        let bin = Path::new("::{645FF040-5081-101B-9F08-00AA002F954E}");
        let (empty, icon_only) = icon_key_for(bin, false, 0);
        let (full, _) = icon_key_for(bin, false, 1);
        assert!(icon_only);
        assert!(matches!(&empty, IconKey::ByContent { path, mtime: 0 } if path.starts_with("::{")));
        assert_ne!(empty, full);
    }
}
