//! Per-monitor wallpaper discovery (`IDesktopWallpaper`) and WIC decoding to a small BGRA buffer.

use crate::bindings::*;
use crate::wide::to_wide;
use std::path::{Path, PathBuf};
use windows_core::{Interface, PCWSTR, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

#[derive(Clone, Debug)]
pub struct MonitorWallpaper {
    /// Device path id used by `IDesktopWallpaper` (`\\?\DISPLAY#...`).
    pub monitor_id: String,
    /// Monitor rectangle in virtual-screen coordinates.
    pub rect: RECT,
    /// Image path, if a picture wallpaper is set for this monitor: Windows' own copy of the
    /// picture when the file it was set from is gone, or when another picture was saved over
    /// that file and Windows was not told.
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct WallpaperSnapshot {
    pub position: Position,
    /// Solid background colour (RGB) shown where the picture does not cover.
    pub background: [u8; 3],
    pub monitors: Vec<MonitorWallpaper>,
}

use crate::shell::take_string;

impl WallpaperSnapshot {
    /// Fingerprint the same snapshot used to build the backdrops, including monitor geometry.
    /// File metadata is re-read so callers can reject a file changed during decoding.
    pub fn signature(&self) -> String {
        let mut sig = format!("{:?}|{:?}", self.position, self.background);
        for m in &self.monitors {
            sig.push('|');
            sig.push_str(&m.monitor_id);
            sig.push_str(&format!(
                "@{},{},{},{}",
                m.rect.left, m.rect.top, m.rect.right, m.rect.bottom
            ));
            if let Some(p) = &m.path {
                sig.push('=');
                sig.push_str(&p.to_string_lossy());
                if let Ok(meta) = std::fs::metadata(p) {
                    use std::os::windows::fs::MetadataExt;
                    sig.push_str(&format!("#{}#{}", meta.file_size(), meta.last_write_time()));
                }
            }
        }
        sig
    }
}

/// Queries a fingerprint of the current wallpaper. Requires COM on this thread.
pub fn signature() -> Option<String> {
    Some(query().ok()?.signature())
}

/// A cheap hint for detecting missed desktop notifications. Never use it as the wallpaper
/// itself: Explorer may publish the new picture slightly after changing this value. Windows 11
/// keeps it in the `VirtualDesktops` key, Windows 10 under the sign-in session's
/// `SessionInfo\<id>\VirtualDesktops` instead; neither has it while there is one desktop.
pub fn desktop_id() -> Option<[u8; 16]> {
    const RRF_RT_REG_BINARY: u32 = 0x08;
    // RegGetValueW opens the current key on each read, so this also survives Explorer
    // replacing a key that a registry watcher had opened.
    let read = |key: &str| {
        registry_value(key, "CurrentVirtualDesktop", RRF_RT_REG_BINARY)
            .and_then(|data| <[u8; 16]>::try_from(data.as_slice()).ok())
    };
    read(DESKTOPS_KEY).or_else(|| {
        read(&format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{}\VirtualDesktops",
            session_id()?
        ))
    })
}

/// The Remote Desktop Services session this process runs in (the key of Windows 10's
/// `SessionInfo`).
fn session_id() -> Option<u32> {
    windows_core::link!("kernel32.dll" "system" fn ProcessIdToSessionId(process: u32, session: *mut u32) -> i32);
    let mut session = 0u32;
    // SAFETY: plain FFI call with a valid out pointer.
    (unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) } != 0).then_some(session)
}

const DESKTOPS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

/// Explorer's own key. Both places of the current virtual desktop are under it: `VirtualDesktops`
/// (Windows 11) and `SessionInfo\<id>\VirtualDesktops` (Windows 10).
const EXPLORER_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";

/// What the follower read last ([`follow_desktops`]): the current virtual desktop, and the
/// desktops in Task View order with their names ([`desktop_id`], [`virtual_desktops`]).
#[derive(Default, PartialEq)]
struct DesktopsKept {
    current: Option<[u8; 16]>,
    listed: Vec<(String, Option<String>)>,
}

impl DesktopsKept {
    /// Keeps a new reading; whether it is another one than the one kept.
    fn take(&mut self, now: DesktopsKept) -> bool {
        let other = *self != now;
        *self = now;
        other
    }
}

static DESKTOPS_KEPT: std::sync::Mutex<DesktopsKept> = std::sync::Mutex::new(DesktopsKept {
    current: None,
    listed: Vec::new(),
});
/// Called by the follower after a reading that is another one ([`on_desktops_read`]).
static DESKTOPS_READ: std::sync::Mutex<Option<Box<dyn Fn() + Send>>> = std::sync::Mutex::new(None);
/// How many polls take the kept values ten times a second ([`desktops_polled`]).
static DESKTOPS_POLLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The reading kept; the first call reads the registry itself and starts the follower.
fn desktops_kept() -> std::sync::MutexGuard<'static, DesktopsKept> {
    follow_desktops();
    DESKTOPS_KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// [`desktop_id`] without a registry read: the follower's last reading. For the UI thread: a
/// registry read there waits for as long as Windows holds the registry's lock, which its own
/// maintenance tasks do for over half a second (2026-12-11: the registry backup and the
/// inventory of the telemetry service, on a test PC a quarter of an hour after its start).
pub fn desktop_id_kept() -> Option<[u8; 16]> {
    desktops_kept().current
}

/// [`virtual_desktops`] without a registry read, like [`desktop_id_kept`].
pub fn virtual_desktops_kept() -> Vec<(String, Option<String>)> {
    desktops_kept().listed.clone()
}

/// `told` is called on the follower's thread after each reading that is another one.
pub fn on_desktops_read(told: impl Fn() + Send + 'static) {
    *DESKTOPS_READ.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(told));
}

/// A poll that takes the kept values every 100 ms starts (`on`) or stops. Only the Store
/// edition's follower needs to know: it reads as often while one runs.
pub fn desktops_polled(on: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if on {
        DESKTOPS_POLLS.fetch_add(1, Relaxed);
    } else {
        DESKTOPS_POLLS.fetch_sub(1, Relaxed);
    }
}

/// One reading on the follower's thread.
fn read_desktops() {
    let now = DesktopsKept {
        current: desktop_id(),
        listed: virtual_desktops(),
    };
    let other = (DESKTOPS_KEPT.lock().unwrap_or_else(|e| e.into_inner())).take(now);
    if other {
        tracing::debug!("virtual desktops: another reading off the UI thread");
        if let Some(told) = (DESKTOPS_READ.lock().unwrap_or_else(|e| e.into_inner())).as_ref() {
            told();
        }
    }
}

/// Reads the virtual desktops once on the calling thread and from then on off it, for
/// [`desktop_id_kept`] and [`virtual_desktops_kept`]: a thread reads them again whenever a
/// value under Explorer's key changes. The Store edition gets no registry notifications (see
/// [`watch_changes`]): there the thread reads four times a second, as the UI thread's
/// foreground poll did before, and ten times while a poll of the UI thread takes the values
/// that often. Once per process.
fn follow_desktops() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        (DESKTOPS_KEPT.lock().unwrap_or_else(|e| e.into_inner())).take(DesktopsKept {
            current: desktop_id(),
            listed: virtual_desktops(),
        });
        let packaged = crate::process::is_packaged();
        let started = if packaged {
            (std::thread::Builder::new().name("pecofence-desktops".into()))
                .stack_size(64 * 1024)
                .spawn(|| {
                    loop {
                        let polled = DESKTOPS_POLLS.load(std::sync::atomic::Ordering::Relaxed) > 0;
                        let wait = if polled { 100 } else { 250 };
                        std::thread::sleep(std::time::Duration::from_millis(wait));
                        read_desktops();
                    }
                })
                .is_ok()
        } else {
            watch_registry_key(EXPLORER_KEY, true, "pecofence-desktops", read_desktops).is_ok()
        };
        // Not started: the values kept stay those of the start, and a switch of the desktop is
        // seen by the foreground change alone.
        tracing::info!(
            started,
            way = if packaged {
                "a read every 250 ms, every 100 ms while a poll takes the values"
            } else {
                "registry notifications"
            },
            "virtual desktops: read off the UI thread from here on"
        );
    });
}

/// Reads a registry value of `kind` (RRF_RT_*) into a byte buffer.
fn registry_value(key: &str, value: &str, kind: u32) -> Option<Vec<u8>> {
    let key = to_wide(key);
    let value = to_wide(value);
    let mut size = 0u32;
    // SAFETY: size query, then a read into a buffer of that size; strings outlive the calls.
    unsafe {
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            kind,
            None,
            None,
            Some(&mut size),
        );
        if status.0 != 0 || size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            kind,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        );
        (status.0 == 0).then(|| {
            data.truncate(size as usize);
            data
        })
    }
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` for a GUID stored in its binary layout.
fn guid_string(id: &[u8; 16]) -> String {
    let d1 = u32::from_le_bytes([id[0], id[1], id[2], id[3]]);
    let d2 = u16::from_le_bytes([id[4], id[5]]);
    let d3 = u16::from_le_bytes([id[6], id[7]]);
    let tail: String = id[8..].iter().map(|b| format!("{b:02X}")).collect();
    format!(
        "{{{d1:08X}-{d2:04X}-{d3:04X}-{}-{}}}",
        &tail[..4],
        &tail[4..]
    )
}

/// Every virtual desktop in task-view order with the picture Explorer keeps for it (`None`
/// when the desktop has no picture of its own). Like [`desktop_id`], an Explorer detail: a
/// hint for preparing backdrops, never what is displayed.
pub fn desktop_wallpapers() -> Vec<([u8; 16], Option<PathBuf>)> {
    const RRF_RT_REG_SZ: u32 = 0x02;
    const RRF_RT_REG_BINARY: u32 = 0x08;
    let Some(ids) = registry_value(DESKTOPS_KEY, "VirtualDesktopIDs", RRF_RT_REG_BINARY) else {
        return Vec::new();
    };
    ids.as_chunks::<16>()
        .0
        .iter()
        .map(|chunk| {
            let id = *chunk;
            let key = format!(r"{DESKTOPS_KEY}\Desktops\{}", guid_string(&id));
            let path =
                registry_value(&key, "Wallpaper", RRF_RT_REG_SZ).and_then(|data| utf16_path(&data));
            (id, path)
        })
        .collect()
}

/// The registry name of a virtual desktop id (`{GUID}`, the key under `Desktops`): what a
/// fence keeps to say which desktops it shows on.
pub fn desktop_key(id: &[u8; 16]) -> String {
    guid_string(id)
}

/// The virtual desktops' [`desktop_key`]s in Task View order. Empty while there is only one
/// desktop: Explorer writes the list with the second one. An Explorer detail like
/// [`desktop_id`]; one registry read.
fn virtual_desktop_keys() -> Vec<String> {
    const RRF_RT_REG_BINARY: u32 = 0x08;
    registry_value(DESKTOPS_KEY, "VirtualDesktopIDs", RRF_RT_REG_BINARY)
        .map(|ids| ids.as_chunks::<16>().0.iter().map(guid_string).collect())
        .unwrap_or_default()
}

/// [`virtual_desktop_keys`] with the name each desktop was given in Task View (`None` until it
/// is renamed: Task View calls it 桌面 N by position).
pub fn virtual_desktops() -> Vec<(String, Option<String>)> {
    const RRF_RT_REG_SZ: u32 = 0x02;
    virtual_desktop_keys()
        .into_iter()
        .map(|key| {
            let name = registry_value(
                &format!(r"{DESKTOPS_KEY}\Desktops\{key}"),
                "Name",
                RRF_RT_REG_SZ,
            )
            .and_then(|data| utf16_text(&data));
            (key, name)
        })
        .collect()
}

/// The NUL-terminated UTF-16LE text at the start of `data`, `None` when it is empty.
fn utf16_text(data: &[u8]) -> Option<String> {
    let wide: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    (!wide.is_empty()).then(|| String::from_utf16_lossy(&wide))
}

/// The NUL-terminated UTF-16LE path at the start of `data`, `None` when it is empty.
fn utf16_path(data: &[u8]) -> Option<PathBuf> {
    utf16_text(data).map(PathBuf::from)
}

/// The copy Windows made of the picture `path` when it was set as the wallpaper, for a
/// picture deleted or moved since (a wallpaper app that set it from a temporary file): the
/// desktop keeps showing that copy. `Themes\TranscodedWallpaper` is the picture of all
/// monitors, `Themes\Transcoded_000`, `_001` … one per monitor when they show different
/// pictures; `Control Panel\Desktop\TranscodedImageCache` (`_000` …) records each copy's
/// source: the file's size from byte 4, the time it was last written from byte 16, its path
/// in UTF-16 from byte 24 (`CTranscodedImage::Init` in shell32.dll writes them). With the
/// copy: whether `path` is still the file Windows copied, by that size and time.
fn windows_copy(path: &Path) -> Option<(PathBuf, bool)> {
    use std::os::windows::fs::MetadataExt;
    const RRF_RT_REG_BINARY: u32 = 0x08;
    let themes = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes");
    let wanted = path.to_string_lossy();
    std::fs::read_dir(themes).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        let value = match name.strip_prefix("Transcoded_") {
            Some(index) => format!("TranscodedImageCache_{index}"),
            None if name == "TranscodedWallpaper" => "TranscodedImageCache".into(),
            None => return None,
        };
        let data = registry_value(r"Control Panel\Desktop", &value, RRF_RT_REG_BINARY)?;
        let source = utf16_path(data.get(24..)?)?;
        if !source.to_string_lossy().eq_ignore_ascii_case(&wanted) {
            return None;
        }
        let copied = (
            u32::from_le_bytes(data[4..8].try_into().ok()?),
            u64::from_le_bytes(data[16..24].try_into().ok()?),
        );
        let same = std::fs::metadata(path)
            .is_ok_and(|meta| (meta.file_size() as u32, meta.last_write_time()) == copied);
        Some((entry.path(), same))
    })
}

/// The file the desktop shows for the picture `path`, and whether that is Windows' copy
/// because another picture was saved over `path` since. Windows shows the copy it made when
/// the picture was set and reads the file again only when a program sets the wallpaper again
/// (`CTranscodedImage::Init` compares the file's size and time with its record then; at
/// Explorer's start the same path is enough for it to keep the copy). So a file that is
/// gone, or that was replaced in place without Windows being told (saved over, written anew
/// by a program that makes the picture, synchronised from another PC), leaves the desktop on
/// the copy: the fences got the new file's picture over a desktop that showed the old one
/// (feedback #313's log fits: white fences, `backdrops ready` and no warning; measured on
/// builds 17763 at a start and 26100 at the 5 s check).
///
/// Windows' own pictures under `%SystemRoot%\Web` are left as they are: for its default
/// picture Windows copies the file made for the screen's size (`img0_1920x1200.jpg`), so the
/// record has that file's size and time, and nobody saves over those.
fn shown_file(path: PathBuf) -> (PathBuf, bool) {
    let windows_own = std::env::var_os("SystemRoot").is_some_and(|root| {
        let web = PathBuf::from(root)
            .join("Web")
            .to_string_lossy()
            .to_lowercase();
        path.to_string_lossy().to_lowercase().starts_with(&web)
    });
    match windows_copy(&path) {
        Some((copy, _)) if !path.is_file() => (copy, false),
        Some((copy, false)) if !windows_own && is_picture(&copy) => (copy, true),
        _ => (path, false),
    }
}

/// The virtual desktop `hwnd` is on, `None` when Explorer does not say (the desktop itself,
/// windows shown on every desktop, a failed call). Requires COM on this thread.
pub fn window_desktop(hwnd: HWND) -> Option<u128> {
    use std::mem::ManuallyDrop;
    // Never released at exit: thread-local destructors run inside ExitProcess, where releasing
    // Explorer's object waits for an RPC reply that never comes. The process then hangs for
    // good, holding the single-instance mutex, and PecoFence cannot start again.
    thread_local! {
        static MANAGER: std::cell::RefCell<Option<ManuallyDrop<IVirtualDesktopManager>>> =
            const { std::cell::RefCell::new(None) };
    }
    // The call goes to Explorer, and while it waits a message another thread or program sends
    // can come in and ask again from a window procedure (GitHub #166): no borrow is held
    // across it, only a reference of our own.
    let manager = MANAGER.with_borrow_mut(|manager| {
        if manager.is_none() {
            // SAFETY: standard COM activation.
            *manager = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL as u32) }
                .ok()
                .map(ManuallyDrop::new);
        }
        manager.as_ref().map(|m| IVirtualDesktopManager::clone(m))
    })?;
    // SAFETY: COM call on a live interface.
    match unsafe { manager.GetWindowDesktopId(hwnd) } {
        Ok(id) => Some(id.to_u128()).filter(|&id| id != 0),
        Err(_) => {
            // Explorer restarted, perhaps: ask a new object next time. Released outside the
            // borrow too: the last release of a proxy calls Explorer as well.
            let failed = MANAGER.with_borrow_mut(|slot| {
                let same = slot
                    .as_ref()
                    .is_some_and(|m| m.as_raw() == manager.as_raw());
                if same { slot.take() } else { None }
            });
            drop(failed.map(ManuallyDrop::into_inner));
            None
        }
    }
}

/// Whether a virtual-desktop switch can change the picture: more than one desktop, and they
/// do not all keep the same one (one without a picture of its own differs from one with;
/// Windows 10 keeps none per desktop). A hint like [`desktop_wallpapers`].
pub fn desktops_differ() -> bool {
    let desktops = desktop_wallpapers();
    desktops.len() > 1 && desktops.iter().any(|(_, path)| *path != desktops[0].1)
}

/// Watch the wallpaper settings, Explorer's virtual-desktop state and the folder of Explorer's
/// copies of the picture. The last two are only opportunistic triggers (Explorer
/// implementation details); callers must keep a poll fallback and re-query IDesktopWallpaper
/// before displaying anything.
pub fn watch_changes(on_change: impl Fn() + Send + 'static) -> Result<()> {
    // The watcher threads serialize access to a callback that need only be Send.
    let on_change = std::sync::Arc::new(std::sync::Mutex::new(on_change));
    let mut result = Err(windows_core::Error::from_hresult(E_FAIL));
    for (path, subtree, name) in [
        (r"Control Panel\Desktop", false, "pecofence-wallpaper-watch"),
        (
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops",
            true,
            "pecofence-desktop-watch",
        ),
    ] {
        let callback = on_change.clone();
        match watch_registry_key(path, subtree, name, move || {
            note_signal(if subtree {
                Signal::DesktopsKey
            } else {
                Signal::DesktopKey
            });
            if let Ok(callback) = callback.lock() {
                callback();
            }
        }) {
            Ok(()) => result = Ok(()),
            Err(error) => tracing::warn!(path, %error, "wallpaper change source unavailable"),
        }
    }
    // The Store edition gets no registry notification: MSIX merges HKCU with the package's own
    // hive, and RegNotifyChangeKeyValue there reports only the package's writes. Explorer
    // writes its copy of every new picture (a slideshow step too) to this folder, and its
    // change notifications reach a packaged process as well.
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let themes = PathBuf::from(appdata).join(r"Microsoft\Windows\Themes");
        let callback = on_change.clone();
        match crate::watcher::DirWatcher::start(&themes, move |_| {
            note_signal(Signal::ThemesFolder);
            if let Ok(callback) = callback.lock() {
                callback();
            }
        }) {
            Ok(watcher) => {
                // Watches for the life of the process, like the registry watchers.
                std::mem::forget(watcher);
                result = Ok(());
            }
            Err(error) => tracing::warn!(%error, "wallpaper change source unavailable"),
        }
    }
    result
}

/// A source of wallpaper change signals, for the log: whether a signal arrived before a refresh
/// (a packaged process may not get them all).
#[derive(Clone, Copy)]
pub enum Signal {
    /// WM_SETTINGCHANGE with SPI_SETDESKWALLPAPER.
    SettingChange,
    /// The watch on `Control Panel\Desktop`.
    DesktopKey,
    /// The watch on Explorer's `VirtualDesktops` key.
    DesktopsKey,
    /// The watch on the folder of Explorer's copies of the picture (`Themes`).
    ThemesFolder,
}

/// Per [`Signal`]: when it last came, in ms after [`SIGNAL_EPOCH`] plus one (0: not yet).
static LAST_SIGNAL: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];
static SIGNAL_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn signal_clock() -> u64 {
    SIGNAL_EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1
}

/// Notes that `signal` arrived now.
pub fn note_signal(signal: Signal) {
    LAST_SIGNAL[signal as usize].store(signal_clock(), std::sync::atomic::Ordering::Relaxed);
}

/// Per [`Signal`] (in its order): how many ms ago it last came, `None` when it has not this run.
pub fn signal_ages_ms() -> [Option<u64>; 4] {
    let now = signal_clock();
    LAST_SIGNAL.each_ref().map(|at| {
        let at = at.load(std::sync::atomic::Ordering::Relaxed);
        (at != 0).then(|| now.saturating_sub(at))
    })
}

/// What `RegNotifyChangeKeyValue` returns once the watched key was deleted.
const ERROR_KEY_DELETED: i32 = 1018;

fn open_notify_key(path: &[u16]) -> Option<HKEY> {
    let mut key = HKEY::default();
    // SAFETY: out-pointer references a local; the string outlives the call.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            None,
            ACCESS_MASK(KEY_NOTIFY as u32),
            &mut key,
        )
    };
    (status.0 == 0).then_some(key)
}

fn watch_registry_key(
    path: &str,
    subtree: bool,
    name: &str,
    on_change: impl Fn() + Send + 'static,
) -> Result<()> {
    let key_path = to_wide(path);
    let Some(key) = open_notify_key(&key_path) else {
        return Err(windows_core::Error::from_hresult(E_FAIL));
    };
    let raw = key.0 as isize;
    let thread = std::thread::Builder::new()
        .name(name.into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let mut key = HKEY(raw as *mut core::ffi::c_void);
            tracing::debug!(?key, subtree, "wallpaper registry watcher started");
            loop {
                // SAFETY: synchronous wait on a key we opened; returns when a value changes.
                let st = unsafe {
                    RegNotifyChangeKeyValue(
                        key,
                        subtree,
                        REG_NOTIFY_CHANGE_LAST_SET as u32,
                        None,
                        false,
                    )
                };
                if st.0 == 0 {
                    tracing::trace!(?key, "registry change received");
                    on_change();
                    continue;
                }
                // SAFETY: closing the key we opened.
                unsafe {
                    let _ = RegCloseKey(key);
                }
                if st.0 != ERROR_KEY_DELETED {
                    tracing::warn!(status = st.0, ?key, "wallpaper registry watcher stopped");
                    break;
                }
                // Explorer replaced the key: watch the one that is there now, and report the
                // changes missed meanwhile.
                key = loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    if let Some(key) = open_notify_key(&key_path) {
                        break key;
                    }
                };
                tracing::info!(?key, "wallpaper registry watcher reopened its key");
                on_change();
            }
        });
    if thread.is_err() {
        // No thread took ownership of the key when spawning failed.
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    thread
        .map(|_| ())
        .map_err(|_| windows_core::Error::from_hresult(E_FAIL))
}

/// The file the desktop's picture was set from, as Windows tells every program that asks with
/// `SPI_GETDESKWALLPAPER` (`Control Panel\Desktop\WallPaper`); `None` for a solid colour.
/// Asking this way leaves Explorer as it is, which asking `IDesktopWallpaper` does not when
/// that file is gone (see [`query`]).
fn picture_setting() -> Option<PathBuf> {
    const SPI_GETDESKWALLPAPER: u32 = 0x0073;
    let mut buffer = [0u16; 520];
    // SAFETY: the buffer's length in characters is passed with it.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buffer.len() as u32,
            buffer.as_mut_ptr().cast(),
            0,
        )
    };
    let path = crate::wide::from_wide(&buffer);
    (ok.as_bool() && !path.is_empty()).then(|| PathBuf::from(path))
}

/// How the picture is laid out, from the values Windows keeps beside the picture's path.
fn position_setting() -> Position {
    const RRF_RT_REG_SZ: u32 = 0x02;
    let text = |name: &str| {
        registry_value(r"Control Panel\Desktop", name, RRF_RT_REG_SZ)
            .and_then(|data| utf16_text(&data))
            .unwrap_or_default()
    };
    match text("WallpaperStyle").trim() {
        "2" => Position::Stretch,
        "6" => Position::Fit,
        "22" => Position::Span,
        "0" if text("TileWallpaper").trim() == "1" => Position::Tile,
        "0" => Position::Center,
        _ => Position::Fill,
    }
}

/// The desktop's solid colour (RGB), as every program can ask for it.
fn background_setting() -> [u8; 3] {
    const COLOR_DESKTOP: i32 = 1;
    // SAFETY: plain FFI call.
    let color = unsafe { GetSysColor(COLOR_DESKTOP) };
    [color as u8, (color >> 8) as u8, (color >> 16) as u8]
}

/// The picture Windows shows for `set_from`: the file itself, or Windows' own copy of it once
/// the file is gone or is no picture any more (the copy whose record names the file, else the
/// copy of the one picture all monitors share; a copy that is itself no picture is left out),
/// or once another picture was saved over the file ([`shown_file`], which the flag says).
/// None when Windows has no picture to show either: the desktop is then its solid colour. A
/// program can name a file Windows cannot show (`SystemParametersInfo` takes a WebP, HEIC or
/// AVIF picture on a Windows without that codec, and Windows' copy is then empty); 0.5.6
/// tried to decode that file at every check and left the fences in the theme's solid fill.
fn shown_picture(set_from: &Path) -> Option<(PathBuf, bool)> {
    if is_picture(set_from) {
        return Some(shown_file(set_from.to_path_buf()));
    }
    windows_copy(set_from)
        .map(|(copy, _)| copy)
        .filter(|copy| is_picture(copy))
        .or_else(|| {
            let shared = PathBuf::from(std::env::var_os("APPDATA")?)
                .join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
            is_picture(&shared).then_some(shared)
        })
        .map(|copy| (copy, false))
}

/// Explorer's record of the picture, put back on once in a run while the picture's file is gone
/// (see [`query`]): an earlier version's reads, or another program's, may have left it off, and
/// the desktop then shows the solid colour from the next time Explorer draws it. Every
/// `IDesktopWallpaper` object turns the record over, and the object's answer tells how it left it:
/// the picture's path when the record is on again. So at most two objects are made, until one
/// answers with a path. Returns how many were made and whether the last one named a picture.
/// An object `kept` from the reads before is asked first, which turns nothing over: when it
/// names a picture the record is on and no object is made.
fn put_picture_record_back(kept: Option<&IDesktopWallpaper>) -> (u32, bool) {
    // SAFETY: a call on the live interface.
    if let Some(dw) = kept
        && unsafe { dw.GetWallpaper(PCWSTR::null()) }
            .is_ok_and(|path| !take_string(path).is_empty())
    {
        return (0, true);
    }
    for made in 1..=2 {
        // SAFETY: standard COM activation and a call on the live interface.
        let named = unsafe {
            CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL as u32)
                .and_then(|dw| dw.GetWallpaper(PCWSTR::null()))
                .map(|path| !take_string(path).is_empty())
        };
        match named {
            Ok(true) => return (made, true),
            Ok(false) => {}
            Err(_) => return (made, false),
        }
    }
    (2, false)
}

/// When Explorer's record of the picture was found off in this run and put back on.
static RECORD_WAS_OFF: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// How long until Explorer has the picture again after its record was put back on in this
/// run; `None` when the record was not off, or that time is over. A desktop that Explorer
/// drew while the record was off shows the solid colour, and it draws the picture again the
/// next time it draws the desktop once it has loaded it: measured on build 26100, a redraw
/// 1 s and 2 s after the record came back still left the solid colour, one 4 s after brought
/// the picture. PecoFence makes Explorer draw the desktop when it hides Windows' icons at its
/// start, 0.3 s in: too early, so that hiding waits for this.
pub fn picture_back_in() -> Option<std::time::Duration> {
    const LOADED_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
    LOADED_AFTER.checked_sub(RECORD_WAS_OFF.get()?.elapsed())
}

/// One entry per monitor Windows shows a desktop on, each with the one picture of the setting:
/// the wallpaper without Explorer's word on the monitors. With them: how many show Windows'
/// copy because another picture was saved over the setting's file ([`shown_file`]).
fn monitors_of_windows(set_from: Option<&Path>) -> (Vec<MonitorWallpaper>, u32) {
    let (picture, replaced) = set_from.and_then(shown_picture).unzip();
    let monitors: Vec<MonitorWallpaper> = crate::monitors::enumerate()
        .into_iter()
        .map(|monitor| MonitorWallpaper {
            monitor_id: monitor.device_name,
            rect: monitor.bounds,
            path: picture.clone(),
        })
        .collect();
    let replaced = if replaced == Some(true) {
        monitors.len() as u32
    } else {
        0
    };
    (monitors, replaced)
}

/// What a read was built from: one log line whenever it is not what the read before was built
/// from. A report of fences in the wrong colour needs it (feedback #313, #317: the log said
/// only that backdrops were ready, or that they were not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReadFacts {
    /// Explorer was asked (`IDesktopWallpaper`); false when the picture's file is gone.
    asked_explorer: bool,
    /// The monitors Explorer listed, and those of them it gave a rectangle for.
    listed: u32,
    with_rectangle: u32,
    /// The first error of a rectangle, 0 for none.
    rect_error: i32,
    /// The monitors of the snapshot, those with a picture, the pictures that are Windows'
    /// copies (of a file that is gone, or that another picture was saved over), and of those
    /// the second kind ([`shown_file`]).
    monitors: u32,
    pictures: u32,
    windows_copies: u32,
    replaced: u32,
}

fn note_read(snapshot: &WallpaperSnapshot, facts: ReadFacts) {
    static LAST: std::sync::Mutex<Option<(ReadFacts, Position, [u8; 3])>> =
        std::sync::Mutex::new(None);
    let now = Some((facts, snapshot.position, snapshot.background));
    let Ok(mut last) = LAST.lock() else { return };
    if *last == now {
        return;
    }
    *last = now;
    tracing::info!(
        asked_explorer = facts.asked_explorer,
        listed = facts.listed,
        with_rectangle = facts.with_rectangle,
        rect_error = format_args!("0x{:08X}", facts.rect_error),
        monitors = facts.monitors,
        pictures = facts.pictures,
        windows_copies = facts.windows_copies,
        replaced = facts.replaced,
        background = ?snapshot.background,
        position = ?snapshot.position,
        "wallpaper read: what it was built from (logged when it changes)"
    );
}

/// How many of `monitors` have a picture, and how many of those pictures lie in Windows'
/// folder of copies.
fn count_pictures(monitors: &[MonitorWallpaper]) -> (u32, u32) {
    let themes = std::env::var_os("APPDATA")
        .map(|appdata| PathBuf::from(appdata).join(r"Microsoft\Windows\Themes"));
    let pictures = monitors.iter().filter_map(|m| m.path.as_deref());
    let copies = pictures
        .clone()
        .filter(|p| themes.as_deref().is_some_and(|t| p.starts_with(t)))
        .count();
    (pictures.count() as u32, copies as u32)
}

/// The wallpaper as the desktop shows it. Requires COM on this thread.
///
/// Two cases are answered without Explorer's list of monitors, from the setting every program
/// can read and the monitors Windows lists:
///
/// - The file the picture was set from is gone (deleted, moved, on a drive that is away; a
///   wallpaper program that set it from a temporary file). The desktop keeps showing Windows'
///   copy. Explorer keeps a flag from its start, and while it is set every new
///   `IDesktopWallpaper` object makes Explorer read its pictures again
///   (`CDesktopWallpaper::CreateInstance` calls `CWallpaperRenderer::InitializeImages`); with
///   the file gone that read turns Explorer's own record of the picture over, off and on
///   again. Windows 11 24H2 (build 26100) never clears the flag. Windows 10 clears it at the
///   first paint on a single monitor and keeps it with two or more monitors: measured on
///   builds 17763 and 19045 with two monitors (a guest of build 19045 with one monitor
///   answers the same every time); feedback #315 is build 19045 with two monitors. Every
///   second read said "no picture" (the fences changed between the picture and the solid
///   colour at every check), and when Explorer drew the desktop again after a read that left
///   the record off (PecoFence hides Windows' icons at its start), the picture was gone from
///   the desktop itself (builds 26100 and 19045). So Explorer is not asked while that file
///   is gone. A file that is there and is no picture any more (overwritten in place) is
///   worse: Explorer cannot load it either, and for a new object it reads the file again and
///   gives up its own copy of the picture too. On build 26100 the three objects made at a
///   start (the startup read, its check, the reading thread's) left the desktop plain at
///   every start. Explorer is not asked in that state either, and no object is made to put
///   the record back.
/// - Explorer lists no monitor with a rectangle (feedback #317: every read for 21 hours, on a
///   PC with one monitor). There was nothing to build a backdrop from, and the fences stood in
///   the theme's solid colour.
///
/// And whoever names the picture, the file the fences get is the one the desktop shows:
/// Windows' copy when the file was replaced in place since Windows copied it ([`shown_file`]).
pub fn query() -> Result<WallpaperSnapshot> {
    ExplorerObject::default().query()
}

/// Explorer's wallpaper object (`IDesktopWallpaper`), kept by the thread that reads the
/// wallpaper for all its reads. The object lives in Explorer, one for all programs, and for
/// every new client object Explorer reads its pictures again while a flag from its start is set
/// (`CDesktopWallpaper::CreateInstance`, see [`query`]: always on Windows 11 24H2, on Windows 10
/// when Explorer started with two or more monitors). A new object at every check, every five
/// seconds, made Explorer do that work for as long as PecoFence ran. A kept object answers
/// what a new one answers after every change (picture, position, colour, a slideshow's step,
/// a picture per monitor, a monitor removed and added: measured on builds 17763 and 26100).
/// When Explorer ended or was started again its calls fail (0x800706BA): a new object is made
/// once and the read is tried again.
///
/// Declare it after the thread's COM guard, so that it is released before COM is left.
#[derive(Default)]
pub struct ExplorerObject {
    kept: Option<IDesktopWallpaper>,
}

impl ExplorerObject {
    /// [`query`], with this object kept for the next read.
    pub fn query(&mut self) -> Result<WallpaperSnapshot> {
        let set_from = picture_setting();
        // A file that is gone, or that is there and is no picture any more (overwritten in
        // place): Explorer cannot load either, and that is when a new object turns its record
        // over. A file that is another picture than the one Windows copied ([`shown_file`])
        // is not asked about either: for a new object build 26100 reads the file, and the
        // desktop then changes its picture the next time Explorer draws it, at some later
        // moment, because PecoFence started.
        let as_set = |picture: &Path| is_picture(picture) && !shown_file(picture.into()).1;
        if let Some(gone) = set_from.as_deref().filter(|picture| !as_set(picture)) {
            if is_picture(gone) {
                // Replaced: the read's log line says so.
            } else if gone.is_file() {
                // No object at all here, not even to put the record back: for a new object
                // Explorer reads the file again, finds no picture in it and gives up its own
                // copy too (build 26100: two objects at a start, and the desktop was plain
                // from the next time it was drawn, at every start).
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| {
                    tracing::info!(
                        "wallpaper: the file the picture was set from is no picture any more; Explorer is not asked while it is, Windows' copy of the picture goes behind the fences"
                    );
                });
            } else {
                static RECORD_PUT_BACK: std::sync::Once = std::sync::Once::new();
                RECORD_PUT_BACK.call_once(|| {
                    let (asked, picture_named) = put_picture_record_back(self.kept.as_ref());
                    if asked == 1 && picture_named {
                        // The first object found the record off: the desktop may be drawn
                        // without its picture (see `picture_back_in`).
                        let _ = RECORD_WAS_OFF.set(std::time::Instant::now());
                    }
                    tracing::info!(
                        asked,
                        picture_named,
                        "wallpaper: the file the picture was set from is gone; Explorer's record of the picture was put back on, and Explorer is not asked again while the file is gone"
                    );
                });
            }
            let (monitors, replaced) = monitors_of_windows(Some(gone));
            let snapshot = WallpaperSnapshot {
                position: position_setting(),
                background: background_setting(),
                monitors,
            };
            let (pictures, windows_copies) = count_pictures(&snapshot.monitors);
            note_read(
                &snapshot,
                ReadFacts {
                    asked_explorer: false,
                    listed: 0,
                    with_rectangle: 0,
                    rect_error: 0,
                    monitors: snapshot.monitors.len() as u32,
                    pictures,
                    windows_copies,
                    replaced,
                },
            );
            return Ok(snapshot);
        }
        let from_before = self.kept.is_some();
        let dw = self.object()?;
        match read_explorer(&dw, set_from.as_deref()) {
            Ok(snapshot) => Ok(snapshot),
            Err(error) => {
                // Whatever failed, the next read starts with a new object, as every read did
                // before the object was kept.
                self.kept = None;
                if !from_before {
                    return Err(error);
                }
                tracing::info!(
                    %error,
                    "wallpaper: the Explorer object kept from the reads before did not answer (Explorer ended or was started again); a new one is asked"
                );
                let dw = self.object()?;
                read_explorer(&dw, set_from.as_deref()).inspect_err(|_| self.kept = None)
            }
        }
    }

    fn object(&mut self) -> Result<IDesktopWallpaper> {
        if let Some(dw) = &self.kept {
            return Ok(dw.clone());
        }
        // SAFETY: standard COM activation.
        let dw: IDesktopWallpaper =
            unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL as u32)? };
        self.kept = Some(dw.clone());
        Ok(dw)
    }
}

/// One read of what Explorer says: position, background colour, and each monitor with its
/// rectangle and picture.
fn read_explorer(dw: &IDesktopWallpaper, set_from: Option<&Path>) -> Result<WallpaperSnapshot> {
    // SAFETY: COM calls on a live interface.
    unsafe {
        let position = match dw.GetPosition()? {
            DWPOS_CENTER => Position::Center,
            DWPOS_TILE => Position::Tile,
            DWPOS_STRETCH => Position::Stretch,
            DWPOS_FIT => Position::Fit,
            DWPOS_SPAN => Position::Span,
            _ => Position::Fill,
        };
        let bg = dw.GetBackgroundColor()?.0;
        let background = [
            (bg & 0xff) as u8,
            ((bg >> 8) & 0xff) as u8,
            ((bg >> 16) & 0xff) as u8,
        ];

        let count = dw.GetMonitorDevicePathCount()?;
        let mut monitors = Vec::with_capacity(count as usize);
        let (mut with_rectangle, mut rect_error, mut replaced) = (0u32, 0i32, 0u32);
        // For the desktop tests: the read goes as if Explorer gave no monitor a rectangle,
        // the state of feedback #317, which no test box could be brought into.
        let no_rectangle = std::env::var_os("PECOFENCE_TEST_NO_MONITOR_RECT").is_some();
        for i in 0..count {
            let id = take_string(dw.GetMonitorDevicePathAt(i)?);
            let id_w = to_wide(&id);
            // Explorer retains disconnected outputs and returns E_FAIL for their rectangle.
            // They are not part of the visible wallpaper and must not fail the whole read.
            let rect = dw
                .GetMonitorRECT(PCWSTR(id_w.as_ptr()))
                .and_then(|rect| match no_rectangle {
                    true => Err(windows_core::Error::from_hresult(E_FAIL)),
                    false => Ok(rect),
                })
                .unwrap_or_else(|error| {
                    if rect_error == 0 {
                        rect_error = error.code().0;
                    }
                    RECT::default()
                });
            // A failed query on a live monitor is not a solid-colour wallpaper. Preserve
            // that distinction so a switch-in-progress cannot replace good pixels with black.
            let path = if rect.right > rect.left && rect.bottom > rect.top {
                with_rectangle += 1;
                let path = take_string(dw.GetWallpaper(PCWSTR(id_w.as_ptr()))?);
                (!path.is_empty()).then(|| {
                    let (shown, other) = shown_file(PathBuf::from(path));
                    replaced += other as u32;
                    shown
                })
            } else {
                None
            };
            monitors.push(MonitorWallpaper {
                monitor_id: id,
                rect,
                path,
            });
        }
        if with_rectangle == 0 {
            // The monitors Windows lists, with the picture of the setting (the same on every
            // monitor: which picture goes where is Explorer's word too).
            (monitors, replaced) = monitors_of_windows(set_from);
        }
        let snapshot = WallpaperSnapshot {
            position,
            background,
            monitors,
        };
        let (pictures, windows_copies) = count_pictures(&snapshot.monitors);
        note_read(
            &snapshot,
            ReadFacts {
                asked_explorer: true,
                listed: count,
                with_rectangle,
                rect_error,
                monitors: snapshot.monitors.len() as u32,
                pictures,
                windows_copies,
                replaced,
            },
        );
        Ok(snapshot)
    }
}

/// Decoded opaque BGRA pixels.
#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Decodes `path` and scales it (preserving aspect ratio) so it fits within
/// `max_width` x `max_height`. The scaler is attached directly to the frame so the full-size
/// bitmap is never materialized.
pub fn decode_scaled(path: &Path, max_width: u32, max_height: u32) -> Result<DecodedImage> {
    decode(path, |w, h| {
        let scale = (max_width as f32 / w as f32)
            .min(max_height as f32 / h as f32)
            .min(1.0);
        let dst_w = ((w as f32 * scale).round() as u32).max(1);
        let dst_h = ((h as f32 * scale).round() as u32).max(1);
        ((dst_w, dst_h), [0, 0, dst_w, dst_h])
    })
}

/// [`decode_scaled`] for a picture of at most `limit` pixels on a side (a plugin's): a larger
/// one is not scaled and gives an error.
pub fn decode_scaled_within(
    path: &Path,
    max_width: u32,
    max_height: u32,
    limit: u32,
) -> Result<DecodedImage> {
    let mut big = false;
    let image = decode(path, |w, h| {
        big = w > limit || h > limit;
        if big {
            return ((1, 1), [0, 0, 1, 1]);
        }
        let scale = (max_width as f32 / w as f32)
            .min(max_height as f32 / h as f32)
            .min(1.0);
        let dst_w = ((w as f32 * scale).round() as u32).max(1);
        let dst_h = ((h as f32 * scale).round() as u32).max(1);
        ((dst_w, dst_h), [0, 0, dst_w, dst_h])
    })?;
    if big {
        return Err(windows_core::Error::from_hresult(E_FAIL));
    }
    Ok(image)
}

/// Decodes `path` at its own size and keeps at most `max_width` x `max_height` pixels of it:
/// the middle when `centered`, else the top-left corner. That is all a monitor of that size
/// shows of a centred or a tiled picture.
pub fn decode_native(
    path: &Path,
    max_width: u32,
    max_height: u32,
    centered: bool,
) -> Result<DecodedImage> {
    decode(path, |w, h| {
        let (cw, ch) = (w.min(max_width.max(1)), h.min(max_height.max(1)));
        let (x, y) = if centered {
            ((w - cw) / 2, (h - ch) / 2)
        } else {
            (0, 0)
        };
        ((w, h), [x, y, cw, ch])
    })
}

/// The WIC pipeline of both: `size` maps the picture's size to the size it is scaled to and
/// the part of the scaled picture (x, y, width, height) that is copied out.
/// Opens `path` as a picture: the WIC factory, the first frame and its size. Fails for a file
/// that is no picture.
///
/// # Safety
/// COM must be initialized on this thread.
unsafe fn open_picture(path: &Path) -> Result<(IWICImagingFactory, IWICBitmapSource, u32, u32)> {
    let wide: Vec<u16> = path.as_os_str().encode_wide_nul();
    // SAFETY: standard WIC calls; the caller has COM initialized.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            PCWSTR(wide.as_ptr()),
            core::ptr::null(),
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let frame_src: IWICBitmapSource = frame.cast()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame_src.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return Err(windows_core::Error::from_hresult(E_FAIL));
        }
        Ok((factory, frame_src, w, h))
    }
}

/// Whether the file `path` is a picture Windows can show (it opens as one). Asked at every
/// read of the wallpaper, so the answer is kept for as long as the file's size and time stay.
/// Requires COM on this thread.
fn is_picture(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    // The file of the setting and Windows' copies of it: a handful at most.
    static CHECKED: std::sync::Mutex<Vec<(PathBuf, u64, u64, bool)>> =
        std::sync::Mutex::new(Vec::new());
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let stamp = (meta.file_size(), meta.last_write_time());
    if let Ok(checked) = CHECKED.lock()
        && let Some((.., picture)) = checked
            .iter()
            .find(|(of, size, time, _)| of == path && (*size, *time) == stamp)
    {
        return *picture;
    }
    // SAFETY: the callers read the wallpaper with COM initialized.
    let picture = stamp.0 > 0 && unsafe { open_picture(path) }.is_ok();
    if let Ok(mut checked) = CHECKED.lock() {
        checked.retain(|(of, ..)| of != path);
        if checked.len() >= 8 {
            checked.remove(0);
        }
        checked.push((path.to_path_buf(), stamp.0, stamp.1, picture));
    }
    picture
}

fn decode(
    path: &Path,
    size: impl FnOnce(u32, u32) -> ((u32, u32), [u32; 4]),
) -> Result<DecodedImage> {
    // SAFETY: standard WIC pipeline; every interface is owned for the duration of the call.
    unsafe {
        let (factory, frame_src, w, h) = open_picture(path)?;
        let ((dst_w, dst_h), [x, y, out_w, out_h]) = size(w, h);

        let scaler = factory.CreateBitmapScaler()?;
        scaler
            .Initialize(&frame_src, dst_w, dst_h, WICBitmapInterpolationModeFant)
            .ok()?;
        let converter = factory.CreateFormatConverter()?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let source: IWICBitmapSource = converter.cast()?;
        let stride = out_w * 4;
        let mut bgra = vec![0u8; (stride * out_h) as usize];
        let rect = WICRect {
            X: x as i32,
            Y: y as i32,
            Width: out_w as i32,
            Height: out_h as i32,
        };
        // The generated wrapper mis-projects CopyPixels' buffer as a return value; call the
        // vtable slot directly.
        (Interface::vtable(&source).CopyPixels)(
            Interface::as_raw(&source),
            &rect,
            stride,
            bgra.len() as u32,
            bgra.as_mut_ptr(),
        )
        .ok()?;
        Ok(DecodedImage {
            width: out_w,
            height: out_h,
            bgra,
        })
    }
}

trait EncodeWideNul {
    fn encode_wide_nul(&self) -> Vec<u16>;
}

impl EncodeWideNul for std::ffi::OsStr {
    fn encode_wide_nul(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(std::iter::once(0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_scaled_reads_a_png_and_keeps_its_ratio() {
        // 4 x 2 pixels: red, green, blue, white over a black row.
        const PNG: [u8; 75] = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2,
            8, 2, 0, 0, 0, 240, 202, 234, 52, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207,
            192, 192, 0, 198, 64, 192, 128, 12, 0, 107, 174, 5, 251, 35, 11, 8, 247, 0, 0, 0, 0,
            73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let _com = crate::com::StaGuard::init().unwrap();
        let path = std::env::temp_dir().join(format!("pf-decode-{}.png", std::process::id()));
        std::fs::write(&path, PNG).unwrap();
        let whole = decode_scaled(&path, 64, 64).unwrap();
        assert_eq!((whole.width, whole.height), (4, 2));
        // Opaque BGRA: the first pixel is red.
        assert_eq!(&whole.bgra[..4], &[0, 0, 255, 255]);
        // Never enlarged, scaled down within the box with the same ratio.
        let small = decode_scaled(&path, 2, 2).unwrap();
        assert_eq!((small.width, small.height), (2, 1));
        assert!(
            decode_scaled(
                std::path::Path::new(
                    r"C:
o\such.png"
                ),
                8,
                8
            )
            .is_err()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn registry_watcher_delivers_a_real_value_change() {
        use std::{sync::mpsc, time::Duration};
        use windows_sys::Win32::System::Registry as registry;
        let path = format!(
            r"Software\PecoFenceWallpaperWatchTest-{}",
            std::process::id()
        );
        let wide_path = to_wide(&path);
        let value = to_wide("change");
        let mut key = core::ptr::null_mut();
        unsafe {
            assert_eq!(
                registry::RegCreateKeyW(registry::HKEY_CURRENT_USER, wide_path.as_ptr(), &mut key,),
                0
            );
        }
        let (send, receive) = mpsc::channel();
        watch_registry_key(&path, false, "wallpaper-test", move || {
            let _ = send.send(());
        })
        .unwrap();
        let mut delivered = false;
        for version in 0..20u32 {
            unsafe {
                assert_eq!(
                    registry::RegSetValueExW(
                        key,
                        value.as_ptr(),
                        0,
                        registry::REG_DWORD,
                        version.to_le_bytes().as_ptr(),
                        4,
                    ),
                    0
                );
            }
            if receive.recv_timeout(Duration::from_millis(50)).is_ok() {
                delivered = true;
                break;
            }
        }
        unsafe {
            registry::RegCloseKey(key);
            registry::RegDeleteTreeW(registry::HKEY_CURRENT_USER, wide_path.as_ptr());
        }
        assert!(
            delivered,
            "real registry writes did not wake the wallpaper watcher"
        );
    }

    #[test]
    fn the_desktops_kept_tell_another_reading_once() {
        let reading = |current: Option<u8>, names: &[Option<&str>]| DesktopsKept {
            current: current.map(|b| [b; 16]),
            listed: (names.iter().enumerate())
                .map(|(i, n)| (format!("{{{i}}}"), n.map(str::to_string)))
                .collect(),
        };
        let mut kept = DesktopsKept::default();
        // One desktop: Windows names no current one and lists none.
        assert!(!kept.take(reading(None, &[])));
        // The second desktop is made.
        assert!(kept.take(reading(Some(1), &[None, None])));
        // Other values of Explorer's key change: the same reading is no news.
        assert!(!kept.take(reading(Some(1), &[None, None])));
        // A switch, a rename, a third desktop, back to one: each is told once.
        assert!(kept.take(reading(Some(2), &[None, None])));
        assert!(kept.take(reading(Some(2), &[None, Some("Work")])));
        assert!(!kept.take(reading(Some(2), &[None, Some("Work")])));
        assert!(kept.take(reading(Some(2), &[None, Some("Work"), None])));
        assert!(kept.take(reading(None, &[])));
        assert!(kept.current.is_none() && kept.listed.is_empty());
    }

    #[test]
    fn a_watch_on_a_key_hears_a_value_three_keys_below() {
        use std::{sync::mpsc, time::Duration};
        use windows_sys::Win32::System::Registry as registry;
        // As the current desktop of Windows 10 lies below Explorer's key:
        // SessionInfo\<id>\VirtualDesktops, value CurrentVirtualDesktop.
        let path = format!(r"Software\PecoFenceDesktopIdTest-{}", std::process::id());
        let below = to_wide(&format!(r"{path}\SessionInfo\1\VirtualDesktops"));
        let value = to_wide("CurrentVirtualDesktop");
        let mut key = core::ptr::null_mut();
        unsafe {
            assert_eq!(
                registry::RegCreateKeyW(registry::HKEY_CURRENT_USER, below.as_ptr(), &mut key),
                0
            );
        }
        let (send, receive) = mpsc::channel();
        watch_registry_key(&path, true, "desktop-id-test", move || {
            let _ = send.send(());
        })
        .unwrap();
        let mut delivered = false;
        for version in 0..20u8 {
            unsafe {
                assert_eq!(
                    registry::RegSetValueExW(
                        key,
                        value.as_ptr(),
                        0,
                        registry::REG_BINARY,
                        [version; 16].as_ptr(),
                        16,
                    ),
                    0
                );
            }
            if receive.recv_timeout(Duration::from_millis(50)).is_ok() {
                delivered = true;
                break;
            }
        }
        unsafe {
            registry::RegCloseKey(key);
            registry::RegDeleteTreeW(registry::HKEY_CURRENT_USER, to_wide(&path).as_ptr());
        }
        assert!(delivered, "a write three keys below did not wake the watch");
    }

    #[test]
    fn a_picture_copy_rewritten_in_place_is_reported() {
        use std::{sync::mpsc, time::Duration};
        // Explorer rewrites Themes\TranscodedWallpaper for every new picture: the folder watch
        // `watch_changes` relies on must report a rewrite of a file that already exists.
        let dir = std::env::temp_dir().join(format!(
            "pecofence-wallpaper-folder-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("TranscodedWallpaper");
        std::fs::write(&copy, b"old picture").unwrap();
        let (send, receive) = mpsc::channel();
        let watcher = crate::watcher::DirWatcher::start(&dir, move |_| {
            let _ = send.send(());
        })
        .unwrap();
        // The watch starts on its own thread: rewrite until it reports.
        let mut delivered = false;
        for version in 0..20 {
            std::fs::write(&copy, format!("new picture {version}")).unwrap();
            if receive.recv_timeout(Duration::from_millis(250)).is_ok() {
                delivered = true;
                break;
            }
        }
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            delivered,
            "a rewritten picture copy did not wake the folder watch"
        );
    }

    #[test]
    fn desktop_ids_format_as_their_registry_key_names() {
        let id = [
            0x39, 0xF8, 0x5B, 0xB3, 0x0F, 0xB5, 0xC7, 0x40, 0xAB, 0x31, 0xB2, 0xF7, 0xDB, 0xD5,
            0x5B, 0x32,
        ];
        assert_eq!(guid_string(&id), "{B35BF839-B50F-40C7-AB31-B2F7DBD55B32}");
    }

    #[test]
    fn cached_wallpaper_tracks_monitor_placement_and_size() {
        let mut snapshot = WallpaperSnapshot {
            position: Position::Fill,
            background: [20, 30, 40],
            monitors: vec![MonitorWallpaper {
                monitor_id: "display-a".into(),
                rect: RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                },
                path: None,
            }],
        };
        let initial = snapshot.signature();
        assert_eq!(initial, snapshot.clone().signature());
        snapshot.monitors[0].rect.left = -1920;
        snapshot.monitors[0].rect.right = 0;
        assert_ne!(initial, snapshot.signature());
        let moved = snapshot.signature();
        snapshot.monitors[0].rect.bottom = 1200;
        assert_ne!(moved, snapshot.signature());
    }

    #[test]
    fn fit_and_solid_colour_changes_invalidate_cached_pixels() {
        let mut snapshot = WallpaperSnapshot {
            position: Position::Fill,
            background: [0, 0, 0],
            monitors: Vec::new(),
        };
        let initial = snapshot.signature();
        snapshot.position = Position::Fit;
        assert_ne!(initial, snapshot.signature());
        let fit = snapshot.signature();
        snapshot.background = [255, 255, 255];
        assert_ne!(fit, snapshot.signature());
    }
}
