//! On-demand WebView2 settings window (plan §9): created when opened, destroyed when closed so
//! the browser processes go away and nothing stays resident. The smart fence editor
//! (智能栅栏编辑器, `HostKind::SmartEditor`) is the same page in a small window of its own that
//! shows only the editor.
//!
//! IPC: the page posts JSON (`{"type": "ready" | "patchSettings" | "setRules" | "action"}`);
//! the host pushes `{"type": "state", ...}` / `{"type": "toast", ...}` with `post_json`.

use crate::commands::{Command, CommandQueue};
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{HWND, RECT, desktop, dwm, hangwatch, monitors, msg, paint};
use pecofence_render::ThemeMode;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows_core::Result;
use windows_webview::{Controller, Environment, EnvironmentOptions, WebView};

pub const SETTINGS_CLASS: &str = "PecoFence.Settings";
pub const SMART_EDITOR_CLASS: &str = "PecoFence.SmartEditor";

/// Which window the host is: the settings, or the smart fence editor. The editor's page
/// messages come as `Command::EditorMessage`, the settings page's as `SettingsMessage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    Settings,
    SmartEditor,
}
const SETTINGS_HTML: &str = include_str!("../../../ui/settings.html");
const I18N_JS: &str = include_str!("../../../ui/i18n.js");

fn profile_name(instance: Option<&str>) -> String {
    use std::hash::{Hash, Hasher};
    let Some(instance) = instance.map(str::trim).filter(|name| !name.is_empty()) else {
        return "default".into();
    };
    // Instance names are not filesystem paths. Hash them to avoid separators,
    // invalid Windows filename characters and collisions from lossy sanitizing.
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    instance.hash(&mut hash);
    format!("instance-{:016x}", hash.finish())
}

/// The WebView2 environment. Kept alive across opens (warm start ≈ 200 ms); the browser
/// processes exit by themselves when no controller is alive.
pub struct WebEnvironment {
    pub(crate) env: Environment,
}

/// Once per run, on a worker thread: Windows reads WebView2's library (loaded with the
/// environment) into memory. The first use of a part of it since Windows started reads that
/// part from the disk on the thread that uses it, the UI thread: a web plugin's first page
/// kept it 97 to 433 ms in 34 of 42 starts of test boxes, in the first minute after their
/// start (the handler of the page's files, `add_WebResourceRequested`). Read ahead, which
/// takes 54 to 116 ms here, the page's setup took 1 to 2 ms in 42 of 42.
fn read_library_ahead() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("webview-read-ahead".into())
            .spawn(|| {
                let started = std::time::Instant::now();
                let bytes =
                    pecofence_platform::process::read_module_ahead("EmbeddedBrowserWebView.dll");
                tracing::debug!(
                    ms = started.elapsed().as_millis() as u64,
                    bytes = bytes.unwrap_or(0),
                    read = bytes.is_some(),
                    "settings: WebView2 library read ahead"
                );
            });
    });
}

/// At the program's start, on a worker thread: Windows reads the file of WebView2's library
/// into memory, before anything asks for a WebView2 environment. The library is loaded for
/// the first environment of a run (the first opening of Settings or of the smart fence
/// editor, the first web plugin fence), and one that Windows has not read since it started
/// is read from the disk right then: 592 to 1,308 ms on test boxes that had not used
/// WebView2 since they were made, 139 to 252 ms on boxes just started that had. That load is
/// on a worker thread too (`load_library`); read ahead, it is short, and the window's page
/// comes that much sooner.
pub fn read_library_file_ahead() {
    /// How long after the start the file is read.
    const AHEAD_AFTER_START: std::time::Duration = std::time::Duration::from_secs(3);
    let _ = std::thread::Builder::new()
        .name("webview-file-ahead".into())
        .spawn(|| {
            // Not during the start: Windows' antivirus looks at the library when it is mapped
            // (half a second and more the first time after the runtime changed), and the
            // start's own file opens waited for that (starts of 576 to 1,061 ms for 216 to 286).
            std::thread::sleep(AHEAD_AFTER_START);
            let started = std::time::Instant::now();
            let file = pecofence_platform::process::webview_library_file();
            let bytes = file
                .as_deref()
                .and_then(pecofence_platform::process::read_image_ahead);
            tracing::debug!(
                ms = started.elapsed().as_millis() as u64,
                file = %file.as_deref().map(|f| f.display().to_string()).unwrap_or_default(),
                bytes = bytes.unwrap_or(0),
                read = bytes.is_some(),
                "settings: WebView2 library file read ahead"
            );
            // Windows loads this library with the first look at the clipboard of a run, on the
            // UI thread and with the clipboard open: that first paste took 816 ms on a test box
            // that had not read it since it was made.
            let started = std::time::Instant::now();
            let read = std::env::var_os("SystemRoot")
                .map(|r| PathBuf::from(r).join(r"System32\edputil.dll"))
                .and_then(|f| pecofence_platform::process::read_image_ahead(&f))
                .is_some();
            tracing::debug!(
                ms = started.elapsed().as_millis() as u64,
                read,
                "clipboard: the library of its first use read ahead"
            );
        });
}

/// On a worker thread, before the first WebView2 environment of a run is asked for: loads
/// WebView2's library into the process. The ask (`WebEnvironment::create_async`) loads it on
/// the asking thread, the UI thread, where it took 94 to 130 ms on test boxes and 624 to 734 ms
/// the first time after a box's start whenever it came before the file was read ahead
/// (`read_library_file_ahead`: Settings opened in the first 3 s of a run, a web plugin fence
/// there at the start). With the library in the process the ask only finds it.
pub fn load_library() {
    wait_for_last_browser();
    let started = std::time::Instant::now();
    let file = pecofence_platform::process::webview_library_file();
    // Beside the load, another thread has Windows read every page of the file: the ask runs
    // the library's code on the UI thread, and a page not read yet comes from the disk right
    // there (the ask still took 60 to 66 ms after the load alone on test boxes just started).
    // The load does not wait for that read: on a slow disk the whole file took 312 ms once
    // where the load takes 54 to 65, and the window's page would come that much later.
    if let Some(file) = file.clone() {
        let _ = std::thread::Builder::new()
            .name("webview-file-read".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let bytes = pecofence_platform::process::read_image_ahead(&file);
                tracing::debug!(
                    ms = started.elapsed().as_millis() as u64,
                    bytes = bytes.unwrap_or(0),
                    "settings: WebView2 library file read beside its load"
                );
            });
    }
    let loaded = file
        .as_deref()
        .is_some_and(pecofence_platform::process::load_library);
    let load_ms = started.elapsed().as_millis() as u64;
    // The browser's program file, three folders up: the library opens it when the environment
    // is made, on the UI thread, and an open that Windows keeps waiting (an antivirus looks
    // at the file, a cold disk) kept that thread as long: 4.0 s with the open held 4 s in a
    // test. Opened and read once here, the wait is this thread's.
    let program = (file.as_deref())
        .and_then(|f| Some(f.parent()?.parent()?.parent()?.join("msedgewebview2.exe")));
    let program_read = program.as_deref().map(|p| {
        use std::io::Read;
        std::fs::File::open(p)
            .and_then(|mut f| f.read(&mut [0u8; 4096]))
            .is_ok()
    });
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        load_ms,
        found = file.is_some(),
        loaded,
        program_read,
        "settings: WebView2 library loaded, and the browser's program file opened once, on a worker thread before the environment is asked for (not found or not loaded: the ask loads it on the UI thread, as before)"
    );
}

/// On a worker thread, before the first WebView2 environment of a run: waits until the browser
/// of the PecoFence that ended before has let go of its data folder. A browser ends about 0.2 s
/// after its program, later on a busy PC, and while it is there WebView2 refuses one with other
/// options (ERROR_INVALID_STATE): right after the update from 0.5.6, which had tracking
/// prevention on, a web plugin's fence and Settings used up their tries at once and stayed
/// without a page. The browser holds the file `lockfile` open for as long as it runs; one that
/// was left by a power cut is held by nobody. A browser that never ends is not waited for
/// longer than `LONGEST`.
fn wait_for_last_browser() {
    const LONGEST: std::time::Duration = std::time::Duration::from_secs(5);
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let lock = user_data_folder().join("EBWebView").join("lockfile");
    let held = || {
        let opened = std::fs::OpenOptions::new().write(true).open(&lock);
        opened.is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
    };
    if !held() {
        return;
    }
    let started = std::time::Instant::now();
    let mut there = true;
    while there && started.elapsed() < LONGEST {
        std::thread::sleep(std::time::Duration::from_millis(20));
        there = held();
    }
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        there,
        "settings: the browser of the PecoFence before was still there; waited for its end before a new one is asked for (there: it stayed, a new one is asked for all the same)"
    );
}

/// WebView2's user data folder of this instance (the web plugins' profiles are in it too).
/// In the temporary folder only when Windows names no local application data folder at all:
/// the browser cannot start without one, and it builds a lost profile again.
pub fn user_data_folder() -> PathBuf {
    pecofence_platform::shell::local_app_data()
        .map_or_else(|_| std::env::temp_dir(), |(dir, _)| dir)
        .join("PecoFence")
        // Keep independent instances from sharing incompatible controller options.
        .join("WebView2Profiles")
        .join(profile_name(
            pecofence_core::brand::var("PECOFENCE_INSTANCE")
                .ok()
                .as_deref(),
        ))
}

impl WebEnvironment {
    /// Made without a wait: `done` gets it from the message loop, so the command that needs
    /// it (the settings window, the smart fence editor, a web plugin's page) returns at once.
    pub fn create_async(done: impl FnOnce(Result<Self>) + 'static) -> Result<()> {
        let options = Self::options();
        let started = std::time::Instant::now();
        let asked = Environment::with_options_async(&options, move |env| {
            tracing::debug!(ok = env.is_ok(), "settings: WebView2 environment ready");
            done(env.map(|env| Self { env }))
        });
        // The call finds WebView2's library in the process (`load_library` ran on a worker
        // thread before it); without that it loaded the library on this thread, the UI thread.
        tracing::debug!(
            ms = started.elapsed().as_millis() as u64,
            ok = asked.is_ok(),
            "settings: WebView2 environment asked for"
        );
        asked?;
        // WebView2's library is loaded by now; the browser is still being started.
        read_library_ahead();
        Ok(())
    }

    fn options() -> EnvironmentOptions {
        let user_data = user_data_folder();
        let _ = std::fs::create_dir_all(&user_data);
        crate::web_plugin::delete_left_profiles(&user_data);
        // The web plugins' pages share this environment: WebRTC only for a plugin that declares
        // `webrtc` (every other page has a Connection-Allowlist and no WebRTC constructors, see
        // `web_plugin`), and for every page only through the network adapter of the default
        // route (no VPN or other adapter's address in a candidate; an undeclared page reaches no
        // STUN host through its Connection-Allowlist, so in an isolated world Windows 10 shows it
        // at most a host candidate under an mDNS name, no address), UDP stays, so a
        // declared page reaches peers through its STUN and TURN hosts; Local Network Access on
        // (off in WebView2 by default): a
        // request to a declared host that resolves to this computer or the local network is not
        // sent; no File System Access pickers (a file picked there is read or written without
        // `folders`); no media keys (they would reach a plugin page that plays: the pages share
        // one browser, so the keys cannot be given to some plugins only).
        let mut args = String::from(
            "--force-webrtc-ip-handling-policy=default_public_interface_only \
             --enable-features=LocalNetworkAccessChecks,msWebViewAllowLocalNetworkAccessChecks \
             --disable-features=HardwareMediaKeyHandling \
             --disable-blink-features=FileSystemAccessLocal",
        );
        // Debug builds: `PECOFENCE_WEBVIEW_ARGS=--remote-debugging-port=9352` lets a test drive
        // the page (the options always pass browser arguments, so WebView2's own
        // WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS is not honoured).
        if cfg!(debug_assertions)
            && let Ok(more) = pecofence_core::brand::var("PECOFENCE_WEBVIEW_ARGS")
        {
            args = format!("{args} {more}");
        }
        // The web plugins' pages (`web_plugin::SCHEME`): a scheme of the app's own never goes to
        // the network, so a system proxy does not hear which plugins the user has.
        //
        // No tracking prevention: every page is PecoFence's own or a web plugin's, which frames
        // no site and reaches only the hosts it declares (`web_plugin`'s CSP). With it the
        // browser waits for Edge's lists of trackers while it makes a plugin's profile, on its
        // main thread; in 24 of 190 starts (WebView2 158) nothing read them, and it gave no
        // answer for the 5 s that wait may take (`hangwatch::watch_browser`).
        let options = EnvironmentOptions::new()
            .user_data_folder(user_data.to_string_lossy().to_string())
            .additional_browser_arguments(args)
            .without_tracking_prevention()
            .custom_scheme(
                crate::web_plugin::SCHEME,
                &[&format!("{}://*", crate::web_plugin::SCHEME)],
            );
        tracing::debug!("settings: creating WebView2 environment");
        // Debug builds: `PECOFENCE_TEST_SLOW_WEBVIEW_MS` keeps this thread that long before the
        // environment is made (the kit's showdesk-settings-cold): a stall of the UI thread
        // while Settings opens, as a WebView2 whose files Windows had not read made one
        // before the library was loaded on a worker thread (`load_library`).
        #[cfg(debug_assertions)]
        if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_WEBVIEW_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
        {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        options
    }
}
struct HostState {
    controller: Option<Controller>,
    webview: Option<WebView>,
    /// Where the window stood when it closed and its scale there (`SettingsHost::closed_at`).
    closed_at: Option<(RECT, f32)>,
    /// The colour mode the title bar shows.
    mode: ThemeMode,
    /// A colour mode (and whether Mica is on) the title bar takes when the page says it draws
    /// it (`SettingsHost::theme_drawn`), or after `THEME_FALLBACK_MS`.
    pending_theme: Option<(ThemeMode, bool)>,
    /// The browser's window stands beside the client area, out of sight, until the page has
    /// drawn (`SettingsHost::reveal`).
    parked: bool,
    /// What a close of the window waits for (`Closing`).
    closing: Closing,
    /// `load` is handing the page to the browser (`SettingUp`): a `WM_CLOSE` waits for its end.
    setting_up: bool,
    /// WebView2 was asked for the controller and has not answered yet (`load`): a close
    /// meanwhile hides the window, and it goes when the page is in it (`Closing::Loading`).
    creating: bool,
}

// `WM_NCHITTEST` answers for the three title bar buttons.
const HTMINBUTTON: usize = 8;
const HTMAXBUTTON: usize = 9;
const HTCLOSE: usize = 20;
/// How often `TitlePress` looks whether the button is up while Windows' loop still runs.
const TITLE_PRESS_CHECK: std::time::Duration = std::time::Duration::from_millis(30);

/// Lives while Windows follows a pressed title bar button (its own loop inside
/// `DefWindowProc`, which ends at the button's release). The browser is another process
/// whose window is a child of this one, so both share one input queue; a release that came
/// while the browser took the keyboard (`controller.move_focus` and some tens of
/// milliseconds after it) stayed in that queue: Windows' loop was not given it until the
/// pointer really moved, the window stayed and no fence answered (real clicks of 40 ms with
/// a pointer that keeps still, the hand-over at load whatever the pointer is on: 61 of 531;
/// presses handled later than 63 ms after the hand-over: none). A message sent to the
/// window, input that moves the pointer by nothing and a release sent only once the window
/// had the mouse did not bring it; setting the pointer to where it is does (`SetCursorPos`:
/// nothing moves, Windows looks at the queue again): 0 of 177, the loop over within 125 ms.
/// A thread of its own does that every 30 ms while the button is up and the loop still
/// runs. Windows' loop then decides as always: the window closes when the release was on
/// the button.
struct TitlePress(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl TitlePress {
    fn begin(kind: HostKind, button: usize) -> Self {
        use std::sync::atomic::Ordering;
        let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = over.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-title-press".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let mut set = 0u32;
                // A button held for minutes is the user's; the thread does not outlive it
                // by more than the check.
                while !seen.load(Ordering::Acquire) {
                    std::thread::sleep(TITLE_PRESS_CHECK);
                    if seen.load(Ordering::Acquire) {
                        break;
                    }
                    if !window::primary_button_down_async() && window::set_cursor_where_it_is() {
                        set += 1;
                    }
                }
                let ms = started.elapsed().as_millis() as u64;
                // One check can fall between the release and the loop's end; with more of
                // them the loop still ran 30 ms and more after the release.
                if set > 1 {
                    tracing::info!(
                        ?kind,
                        button,
                        ms,
                        set,
                        "settings: Windows' loop for a pressed title bar button went on after the release; the pointer was set to where it is until the loop ended"
                    );
                } else {
                    tracing::debug!(?kind, button, ms, set, "settings: title bar button followed");
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "settings: no thread to follow the title bar button's press");
        }
        Self(over)
    }
}

impl Drop for TitlePress {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// While it lives, a close of the host window is put off (`HostState::setting_up`).
struct SettingUp(Rc<RefCell<HostState>>);
impl Drop for SettingUp {
    fn drop(&mut self) {
        self.0.borrow_mut().setting_up = false;
    }
}

/// What a window that was asked to close waits for before it goes. Whether it goes at the
/// wait's end is not kept here: the person may open the window again meanwhile and close it
/// once more, and each of these is recorded as it comes (`SettingsHost::open`, the window
/// procedure's `WM_CLOSE` and `WM_WINDOWPOSCHANGED`); the wait's end acts on the last one. Read
/// from whether the window was visible at the wait's end, a window opened again and closed
/// again stayed on screen: the second close found a wait under way and did nothing, and the
/// wait's end took the visible window for one that is wanted (10 of 10 with a close 40 ms
/// after the window showed, the next open at once and a click on the close box).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    /// No wait.
    No,
    /// The page was told to finish an edit in progress and `CLOSE_TIMER` runs.
    Asked,
    /// The wait is over and the window is not wanted: the next `WM_CLOSE` destroys it.
    Now,
    /// The close came while the page was loading (`parked`): the wait ends when the page is
    /// in the window (`reveal`), since a browser closed during its load ended PecoFence.
    Loading,
}

/// `WM_TIMER` id of the host window: brings in the browser of a page that never said `drawn`.
const REVEAL_TIMER: usize = 1;
/// How long after the page was asked for its browser comes in anyway (a script error must not
/// leave the window empty).
const REVEAL_FALLBACK_MS: u32 = 3000;

/// `WM_TIMER` id of the host window: the title bar takes a colour mode whose page never said
/// `modeDrawn`.
const THEME_TIMER: usize = 2;
/// `WM_TIMER` id of the host window: a settings window asked to close is destroyed.
const CLOSE_TIMER: usize = 3;
/// How long the hidden window waits at most for the page to say it has finished (`closed`,
/// after what a name typed into a box sends when the box loses the keyboard). The page
/// answers in a few milliseconds; a fixed 150 ms without an answer lost the name when the
/// page was busy.
const CLOSE_AFTER_MS: u32 = 1000;
/// How long the title bar waits for the page before it changes anyway.
const THEME_FALLBACK_MS: u32 = 250;
/// `WM_TIMER` id of the host window: a close that came while the state was in use is asked
/// again. A call to the browser (bounds, focus, a posted message) lets messages sent by other
/// programs in while a handler holds the state, a `WM_CLOSE` among them.
const CLOSE_AGAIN_TIMER: usize = 4;
const CLOSE_AGAIN_MS: u32 = 15;
/// `WM_TIMER` id of the host window: the same for the minimize box (`put_off`).
const MINIMIZE_AGAIN_TIMER: usize = 5;
const SC_MINIMIZE: usize = 0xF020;

/// Whether a close or a minimize (`timer` is its `WM_TIMER` id) has to wait because the browser
/// gives no answer. Hiding, minimizing and destroying the window take the keyboard from the
/// browser, and Windows waits for its thread there without a limit; so does every click on a
/// fence. Once a finger was used in the session, Windows' touch keyboard has that thread look up
/// the box with the keyboard, and now and then that takes it 2 s. The window goes out of sight
/// at once, the next click on a fence is freed from the browser (`part_at_press`), and the timer
/// asks again. What a click took apart is joined again only for a window that is used again:
/// joined right before the close it was a new keyboard for the touch keyboard to look up, and
/// the close waited after all (5 of 44).
fn put_off(hwnd: HWND, kind: HostKind, away: &Cell<bool>, timer: usize) -> bool {
    if hangwatch::browser_answers(hwnd, 20) {
        hangwatch::press_hook_off();
        return false;
    }
    if !away.replace(true) {
        let _ = desktop::set_cloak(hwnd, true);
        hangwatch::part_at_press(hwnd);
        tracing::info!(
            ?kind,
            minimize = timer == MINIMIZE_AGAIN_TIMER,
            "settings: closed or minimized while the browser gives no answer, out of sight and asked again"
        );
    }
    window::set_timer(hwnd, timer, 100);
    true
}

pub struct SettingsHost {
    window: Window,
    state: Rc<RefCell<HostState>>,
    /// DWM Mica is active behind a transparent page.
    mica: bool,
    /// The page reported `ready`: messages posted from now on reach its script.
    pub ready: bool,
    /// The page reported `drawn` once: what it was sent is on screen.
    pub drawn: bool,
    /// When `open` started: the page's load time goes to the log.
    pub opened: std::time::Instant,
    kind: HostKind,
    queue: CommandQueue,
    /// WebView2 was asked for the window's controller (`load`), and its answer once it is in.
    asked: bool,
    created: Rc<Cell<Option<Result<Controller>>>>,
    /// What the person last asked for: the window open, or closed (`Closing`).
    open: Rc<Cell<bool>>,
    /// Closed or minimized while the browser gave no answer, and not used again since
    /// (`put_off`).
    away: Rc<Cell<bool>>,
    /// The browser gave no controller once, and a new one was asked (`load`).
    again: bool,
    /// Caption icons (small/big); destroyed with the host.
    icons: Vec<pecofence_platform::tray::OwnedIcon>,
    _registrations: Vec<windows_webview::EventRegistration>,
}

impl SettingsHost {
    pub fn register_class(kind: HostKind) -> Result<WindowClass> {
        let name = match kind {
            HostKind::Settings => SETTINGS_CLASS,
            HostKind::SmartEditor => SMART_EDITOR_CLASS,
        };
        WindowClass::register(name, ClassOptions::default())
    }

    /// Creates the window, still hidden and without its page: `show_frame` puts it on screen
    /// and `load` brings the page. The settings open on the primary monitor, the editor on
    /// the monitor of `near` (the point its menu opened at), centred on its work area. `last`:
    /// where this run's last settings window was closed (its rectangle and scale); the window
    /// opens there again.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        class: &WindowClass,
        mode: ThemeMode,
        _liquid_glass: bool,
        queue: CommandQueue,
        kind: HostKind,
        title: &str,
        near: Option<(i32, i32)>,
        last: Option<(RECT, f32)>,
    ) -> Result<Self> {
        let opened = std::time::Instant::now();
        let state = Rc::new(RefCell::new(HostState {
            controller: None,
            webview: None,
            closed_at: None,
            mode,
            pending_theme: None,
            parked: true,
            closing: Closing::No,
            setting_up: false,
            creating: false,
        }));

        let mons = monitors::enumerate();
        let primary = mons.iter().find(|m| m.primary).or(mons.first());
        let last_centre = last.map(|(r, _)| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
        let monitor = near
            .or(last_centre)
            .and_then(|(x, y)| {
                mons.iter().find(|m| {
                    let r = m.work_area;
                    x >= r.left && x < r.right && y >= r.top && y < r.bottom
                })
            })
            .or(primary);
        let scale = monitor.map(|m| m.scale()).unwrap_or(1.0);
        let place_on = move |work: RECT, scale: f32| match kind {
            HostKind::Settings => placement(work, scale),
            HostKind::SmartEditor => editor_placement(work, scale),
        };
        let place = monitor.map(|m| {
            let p = place_on(m.work_area, scale);
            match last {
                Some((rect, last_scale)) => {
                    let to = p.reopened(rect, last_scale, m.work_area, scale);
                    tracing::debug!(
                        ?rect,
                        last_scale,
                        work = ?m.work_area,
                        scale,
                        ?to,
                        "settings: window reopens where it was closed"
                    );
                    to
                }
                None => p,
            }
        });
        let (min_w, min_h) = place
            .map(|p| (p.min_w, p.min_h))
            .unwrap_or(((560.0 * scale) as i32, (420.0 * scale) as i32));

        // A transparent page needs the WebView2 *composition* controller (HWND children cannot be
        // per-pixel transparent); windows-webview 0.100 only wraps the HWND controller, so the
        // Mica sheet stays behind an experiment flag and the page paints the theme's base colour.
        let mica_asked = pecofence_core::brand::var_os("PECOFENCE_SETTINGS_MICA").is_some();
        // What the person last asked for: the window open (true) or closed.
        let open = Rc::new(Cell::new(true));
        let wanted = open.clone();
        let out_of_sight = Rc::new(Cell::new(false));
        let away = out_of_sight.clone();
        let handler: MessageHandler = {
            let state = state.clone();
            let queue = queue.clone();
            Box::new(
                move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
                    match message {
                        msg::WM_SIZE => {
                            let w = msg::lo_i16(lparam);
                            let h = msg::hi_i16(lparam);
                            let s = state.borrow();
                            if let Some(c) = s.controller.as_ref() {
                                // (left, top, right, bottom)
                                let left = if s.parked { w } else { 0 };
                                let _ = c.set_bounds(left, 0, left + w, h);
                                let _ = c.set_visible(w > 0 && h > 0);
                            }
                            Some(0)
                        }
                        msg::WM_MOVE => {
                            if let Some(c) = state.borrow().controller.as_ref() {
                                let _ = c.notify_parent_window_position_changed();
                            }
                            Some(0)
                        }
                        // The client area has the page's background colour until the page
                        // covers it (the frame that shows before the page, a strip a resize
                        // uncovers). Over DWM's Mica it is never painted: Mica shows through.
                        msg::WM_ERASEBKGND => {
                            if let (false, Ok(s)) = (mica_asked, state.try_borrow()) {
                                paint::erase_background(hwnd, wparam, sheet_colorref(s.mode));
                            }
                            Some(1)
                        }
                        msg::WM_GETMINMAXINFO => {
                            // For the monitor the window is on now, which may have another
                            // scale than the one it opened on.
                            let (min_w, min_h) =
                                monitors::query(monitors::monitor_from_window(hwnd))
                                    .map(|m| place_on(m.work_area, m.scale()))
                                    .map_or((min_w, min_h), |p| (p.min_w, p.min_h));
                            // SAFETY: lParam is the MINMAXINFO for this message.
                            unsafe { window::minmaxinfo_set_min_track(lparam, min_w, min_h) };
                            Some(0)
                        }
                        msg::WM_DPICHANGED => {
                            // A per-monitor aware window resizes itself: take the size Windows
                            // suggests for the new scale.
                            // SAFETY: lParam points to the suggested RECT for the duration of
                            // the message.
                            let r = unsafe { *(lparam as *const RECT) };
                            let _ = window::set_window_bounds(
                                hwnd,
                                r.left,
                                r.top,
                                r.right - r.left,
                                r.bottom - r.top,
                            );
                            Some(0)
                        }
                        msg::WM_SETFOCUS => {
                            // Minimized while the browser gave no answer (`put_off`), and now
                            // used again.
                            if away.get() {
                                if desktop::is_cloaked(hwnd) {
                                    return Some(0);
                                }
                                away.set(false);
                                hangwatch::join_again(hwnd, hwnd);
                            }
                            // Keyboard focus belongs to the page, not the host window. A page
                            // that still loads gets it at `reveal`.
                            let s = state.borrow();
                            if let Some(c) = s.controller.as_ref().filter(|_| !s.parked) {
                                let _ =
                                    c.move_focus(windows_webview::MoveFocusReason::Programmatic);
                            }
                            Some(0)
                        }
                        // Windows follows the pressed button in a loop of its own; the
                        // release reaches it for sure (`TitlePress`).
                        msg::WM_NCLBUTTONDOWN
                            if [HTMINBUTTON, HTMAXBUTTON, HTCLOSE].contains(&wparam) =>
                        {
                            let press = TitlePress::begin(kind, wparam);
                            let result = window::def_window_proc(hwnd, message, wparam, lparam);
                            drop(press);
                            Some(result)
                        }
                        msg::WM_TIMER if wparam == REVEAL_TIMER => {
                            tracing::warn!(
                                ?kind,
                                "settings: the page did not say it has drawn, shown anyway"
                            );
                            reveal(hwnd, &state, &wanted);
                            Some(0)
                        }
                        // The window is shown again (the tray icon, a menu, the command
                        // line) after a close was asked: open is what is asked for now.
                        msg::WM_WINDOWPOSCHANGED => {
                            // SAFETY: lParam is the WINDOWPOS of this message.
                            if unsafe { window::windowpos_shown(lparam) } && !wanted.replace(true) {
                                let waits = state.try_borrow().map(|s| s.closing).ok();
                                tracing::info!(
                                    ?kind,
                                    ?waits,
                                    "settings: shown again after a close was asked; the window is wanted open"
                                );
                            }
                            None
                        }
                        msg::WM_TIMER if wparam == THEME_TIMER => {
                            // The state in use by a message being handled: the timer comes
                            // again.
                            let Ok(mut s) = state.try_borrow_mut() else {
                                return Some(0);
                            };
                            window::kill_timer(hwnd, THEME_TIMER);
                            let pending = s.pending_theme.take();
                            drop(s);
                            if let Some((mode, mica)) = pending {
                                tracing::debug!(
                                    ?kind,
                                    ?mode,
                                    "settings: the page did not say it draws the new colour mode, title bar changed anyway"
                                );
                                apply_theme(hwnd, &state, mode, mica);
                            }
                            Some(0)
                        }
                        msg::WM_CLOSE if put_off(hwnd, kind, &away, CLOSE_AGAIN_TIMER) => {
                            wanted.set(false);
                            Some(0)
                        }
                        msg::WM_SYSCOMMAND
                            if wparam & 0xFFF0 == SC_MINIMIZE
                                && put_off(hwnd, kind, &away, MINIMIZE_AGAIN_TIMER) =>
                        {
                            Some(0)
                        }
                        msg::WM_TIMER if wparam == MINIMIZE_AGAIN_TIMER => {
                            window::kill_timer(hwnd, MINIMIZE_AGAIN_TIMER);
                            // Else it was opened again meanwhile.
                            if away.get() && !put_off(hwnd, kind, &away, MINIMIZE_AGAIN_TIMER) {
                                desktop::minimize_window(hwnd);
                                let _ = desktop::set_cloak(hwnd, false);
                            }
                            Some(0)
                        }
                        // A close that arrives inside the calls that hand the page to the
                        // browser (`load`; WebView2 lets messages in there, in the focus call
                        // above all) is asked again when they have returned. Handled inside
                        // that call it destroyed the window under it, and the call then kept
                        // the UI thread 0.8 to 1.0 s (7 of 59 closes a third of a second after
                        // the window showed).
                        msg::WM_CLOSE if state.try_borrow().is_ok_and(|s| s.setting_up) => {
                            wanted.set(false);
                            window::set_timer(hwnd, CLOSE_AGAIN_TIMER, CLOSE_AGAIN_MS);
                            tracing::info!(
                                ?kind,
                                "settings: close asked while the page is handed to the browser, asked again in a moment"
                            );
                            Some(0)
                        }
                        // A wait is under way (`Closing::Loading`, `Closing::Asked`) and the
                        // window is closed again, after it was opened again: closed is what
                        // is asked for now. The window hides, and the wait's end takes it.
                        msg::WM_CLOSE
                            if state.try_borrow().is_ok_and(|s| {
                                matches!(s.closing, Closing::Loading | Closing::Asked)
                            }) =>
                        {
                            let again = wanted.replace(false);
                            if desktop::is_visible(hwnd) {
                                desktop::hide_window(hwnd);
                            }
                            // Opened again and closed again while the page finishes its
                            // edit: the page is told once more, and the wait starts anew.
                            let told = again
                                && state.try_borrow().is_ok_and(|s| {
                                    s.closing == Closing::Asked
                                        && s.webview.as_ref().is_some_and(|w| {
                                            w.post_web_message_as_json(r#"{"type":"closing"}"#)
                                                .is_ok()
                                        })
                                });
                            if told {
                                window::set_timer(hwnd, CLOSE_TIMER, CLOSE_AFTER_MS);
                            }
                            tracing::info!(
                                ?kind,
                                again,
                                told,
                                "settings: close asked while an earlier close waits; hidden, the wait's end takes the window"
                            );
                            Some(0)
                        }
                        // A close while the page loads. The browser closed 0.15 to 0.2 s after
                        // the page was handed to it ended PecoFence a few tenths of a second
                        // later, inside WebView2, when the page's load came to its end there
                        // (0xc0000005 at EmbeddedBrowserWebView.dll+0x5964a, runtime
                        // 158.0.4370.45; about 5 of 100 closes sent 0.25 to 0.5 s after the window
                        // showed, since 0.4.0 shows the frame before the page). The window hides at once; it is
                        // destroyed, and the browser closed, when the page is in the window
                        // (`reveal`: the page says it has drawn, or `REVEAL_TIMER`).
                        // The same while WebView2 still makes the controller (`creating`):
                        // a window destroyed then kept the UI thread 1.2 to 5.9 s inside
                        // WebView2's own window procedure, 10 ms after it was gone, on test
                        // boxes whose disk the browser's start kept busy (28 of 36 closes
                        // 1.3 s after the first opening; none of 5 that came once the
                        // controller was there and went this way).
                        msg::WM_CLOSE
                            if state.try_borrow().is_ok_and(|s| {
                                s.parked
                                    && (s.controller.is_some() || s.creating)
                                    && s.closing != Closing::Now
                            }) =>
                        {
                            wanted.set(false);
                            match state.try_borrow_mut() {
                                Ok(mut s) => {
                                    s.closing = Closing::Loading;
                                    drop(s);
                                    desktop::hide_window(hwnd);
                                    tracing::info!(
                                        ?kind,
                                        "settings: close asked while the page loads; hidden, the window goes once the page is in it"
                                    );
                                }
                                // In use by a message being handled: asked again in a moment.
                                Err(_) => {
                                    window::set_timer(hwnd, CLOSE_AGAIN_TIMER, CLOSE_AGAIN_MS);
                                }
                            }
                            Some(0)
                        }
                        // A name typed on the page (栅栏名称) is saved when its box loses the
                        // keyboard, and a close took the window with the name unsaved. The
                        // page is told to finish its edit, the window hides at once and goes
                        // when the page's answer had time to arrive.
                        msg::WM_CLOSE if kind == HostKind::Settings => {
                            wanted.set(false);
                            // A close sent by another program can arrive inside a call to
                            // the browser that a handler makes with the state in hand (a
                            // resize, the focus): taking the state here ended PecoFence
                            // ("already borrowed"). It is asked again once that call is over.
                            let Ok(mut s) = state.try_borrow_mut() else {
                                window::set_timer(hwnd, CLOSE_AGAIN_TIMER, CLOSE_AGAIN_MS);
                                tracing::info!(
                                    "settings: close asked inside a call to the browser, asked again in a moment"
                                );
                                return Some(0);
                            };
                            // A page that is not in the window yet (`parked`) has no edit to
                            // finish: the window goes at once.
                            let page = match s.closing {
                                Closing::No if !s.parked => s.webview.take(),
                                _ => None,
                            };
                            let closing = s.closing;
                            drop(s);
                            match (closing, page) {
                                // The wait's end: Windows destroys the window.
                                (Closing::Now, _) => None,
                                // A wait under way has an arm of its own above.
                                (Closing::Asked | Closing::Loading, _) => Some(0),
                                // No page yet, or none on screen: nothing to wait for.
                                (Closing::No, None) => None,
                                (Closing::No, Some(page)) => {
                                    let _ = page.post_web_message_as_json(r#"{"type":"closing"}"#);
                                    {
                                        let mut s = state.borrow_mut();
                                        s.webview.get_or_insert(page);
                                        s.closing = Closing::Asked;
                                    }
                                    desktop::hide_window(hwnd);
                                    window::set_timer(hwnd, CLOSE_TIMER, CLOSE_AFTER_MS);
                                    tracing::info!(
                                        wait_ms = CLOSE_AFTER_MS,
                                        "settings: close asked; hidden while the page finishes its edit"
                                    );
                                    Some(0)
                                }
                            }
                        }
                        msg::WM_TIMER if wparam == CLOSE_AGAIN_TIMER => {
                            window::kill_timer(hwnd, CLOSE_AGAIN_TIMER);
                            // Opened again in the meantime: the close that was put off is
                            // no longer what is asked for.
                            if wanted.get() {
                                tracing::info!(
                                    ?kind,
                                    "settings: the close that was put off is dropped, the window was opened again"
                                );
                            } else {
                                window::send_message(hwnd, msg::WM_CLOSE, 0, 0);
                            }
                            Some(0)
                        }
                        msg::WM_TIMER if wparam == CLOSE_TIMER => {
                            // The state in use by a message being handled: the timer comes
                            // again.
                            let Ok(mut s) = state.try_borrow_mut() else {
                                return Some(0);
                            };
                            window::kill_timer(hwnd, CLOSE_TIMER);
                            // The browser ended meanwhile: that ended the wait.
                            if s.closing != Closing::Asked {
                                return Some(0);
                            }
                            // Opened again meanwhile (the tray icon, a menu) and not closed
                            // again: it stays.
                            let reopened = wanted.get();
                            s.closing = if reopened { Closing::No } else { Closing::Now };
                            drop(s);
                            tracing::info!(reopened, "settings: the wait for the page is over");
                            if !reopened {
                                window::send_message(hwnd, msg::WM_CLOSE, 0, 0);
                            }
                            Some(0)
                        }
                        msg::WM_ACTIVATE if wparam & 0xffff != 0 && kind == HostKind::Settings => {
                            queue.push(Command::SettingsActivated);
                            None
                        }
                        msg::WM_DESTROY => {
                            pecofence_platform::hangwatch::browser_host(hwnd, false);
                            crate::double_ctrl::watch_close_key(hwnd, false);
                            // Where the window stood, for the next open. A maximized or
                            // minimized window has no place of its own to keep.
                            const WS_MAXIMIZE: u32 = 0x0100_0000;
                            const WS_MINIMIZE: u32 = 0x2000_0000;
                            let normal = desktop::style(hwnd) & (WS_MAXIMIZE | WS_MINIMIZE) == 0;
                            let closed_at = normal.then(|| {
                                let scale = monitors::dpi_for_window(hwnd).max(96) as f32 / 96.0;
                                (window::window_rect(hwnd), scale)
                            });
                            // Taken out of the state first: closing the browser may let a
                            // message sent by another thread in, whose handling reads the
                            // state (GitHub #166).
                            // The window can go inside a call to the browser that holds the
                            // state (such a call lets sent messages in): the browser then
                            // goes with the host, when the App hears `WindowGone`.
                            let taken = state.try_borrow_mut().ok().map(|mut s| {
                                s.closed_at = closed_at;
                                (s.webview.take(), s.controller.take())
                            });
                            match taken {
                                Some((webview, controller)) => {
                                    drop(webview);
                                    if let Some(c) = controller {
                                        let _ = c.close();
                                    }
                                }
                                None => tracing::warn!(
                                    ?kind,
                                    "settings: window destroyed inside a call to its browser; the browser goes with the host"
                                ),
                            }
                            queue.push(Command::WindowGone(hwnd));
                            Some(0)
                        }
                        _ => None,
                    }
                },
            )
        };

        let (x, y, w, h) = place.map(|p| (p.x, p.y, p.w, p.h)).unwrap_or((
            100,
            100,
            (960.0 * scale) as i32,
            (660.0 * scale) as i32,
        ));

        let window = WindowBuilder::new(class)
            .title(title)
            .style(style::OVERLAPPEDWINDOW | style::CLIPCHILDREN)
            .bounds(x, y, w, h)
            .create(handler)?;
        let hwnd = window.hwnd();
        tracing::debug!(?hwnd, "settings: host window created");
        let _ = dwm::set_immersive_dark_mode(hwnd, matches!(mode, ThemeMode::Dark));
        apply_caption(hwnd, mode, false);
        let mica =
            mica_asked && dwm::set_system_backdrop(hwnd, dwm::SystemBackdrop::MainWindow).is_ok();
        apply_caption(hwnd, mode, mica);
        Ok(Self {
            window,
            state,
            mica,
            ready: false,
            drawn: false,
            opened,
            kind,
            queue,
            asked: false,
            created: Rc::default(),
            open,
            away: out_of_sight,
            again: false,
            icons: Vec::new(),
            _registrations: Vec::new(),
        })
    }

    /// The browser process ended (a crash, or `hangwatch::watch_browser` ended one that gave
    /// no answer): the window stays, and `load` asks a new browser for the page as at the
    /// window's opening. What was typed into a field of the page and not yet taken is lost.
    pub fn browser_gone(&mut self) {
        // (Its input is joined with the next browser's when that has a window in here.)
        hangwatch::join_again(self.window.hwnd(), self.window.hwnd());
        {
            let mut s = self.state.borrow_mut();
            // Dropped, not closed: there is no browser left to close them in.
            (s.webview, s.controller) = (None, None);
            (s.parked, s.creating) = (true, false);
            // Closed meanwhile (it waited for its page or for the browser's answer), the window
            // goes now; open, or opened again, it stays and loads its page again.
            s.closing = if self.open.get() {
                Closing::No
            } else {
                Closing::Now
            };
        }
        // Sent, not posted: no open can come between the wait's end and the window's.
        if self.state.borrow().closing == Closing::Now {
            window::send_message(self.window.hwnd(), msg::WM_CLOSE, 0, 0);
        }
        self._registrations.clear();
        self.created.set(None);
        (self.asked, self.ready, self.drawn) = (false, false, false);
        window::kill_timer(self.window.hwnd(), REVEAL_TIMER);
        tracing::warn!(kind = ?self.kind, "settings: the browser process ended; the page is loaded again in this window");
    }

    /// Puts the window on screen before its page exists: the frame with the title, and the
    /// client area in the page's background colour (`WM_ERASEBKGND`). The browser needs 0.4 s
    /// and more for the page, and until then a click on 「设置…」 or 「新建智能栅栏…」 showed
    /// nothing at all. The page keeps what it holds invisible until it has the state, so what
    /// follows the plain colour is the finished page.
    pub fn show_frame(&self) {
        let hwnd = self.window.hwnd();
        window::show_normal(hwnd);
        // Also when the command line asked for it while another program is in front.
        let front = window::claim_foreground(hwnd);
        paint::update_now(hwnd);
        // About 0.2 s from now WebView2 gives the keyboard to its own window, and only once
        // its controller is ready, about 0.1 s later, a key pressed there comes to this
        // window. Alt+F4 pressed in that time closed nothing, about every second time
        // (stress round marquee-17).
        // Until the page is in, Alt+F4 is read from the keyboard's raw input.
        crate::double_ctrl::watch_close_key(hwnd, true);
        let ms = self.opened.elapsed().as_millis() as u64;
        tracing::info!(kind = ?self.kind, ms, front, "settings: window frame shown, the page follows");
    }

    /// Creates the WebView2 controller in the window and loads the page, a step at each call.
    /// The first call asks WebView2 for the controller and returns: the browser needs 0.3 s
    /// to start, 2.6 s the first time, and a command that waited for it kept every other
    /// command waiting. WebView2 answers from the message loop (`Command::BrowserStep`), and
    /// the call after that loads the page; any other call does nothing. Page messages are
    /// forwarded to the command queue as `Command::SettingsMessage` (the editor's as
    /// `Command::EditorMessage`). False when the user closed the window meanwhile.
    pub fn load(&mut self, env: &WebEnvironment) -> Result<bool> {
        let (hwnd, kind, mica) = (self.window.hwnd(), self.kind, self.mica);
        let created = self.created.take();
        if created.is_some() {
            self.state.borrow_mut().creating = false;
        }
        if self.asked && created.is_none() {
            // The browser is still starting, or the page is in already.
            return Ok(true);
        }
        if !desktop::is_window(hwnd) {
            tracing::info!(?kind, "settings: window closed before the browser started");
            return Ok(false);
        }
        let mode = self.state.borrow().mode;
        let Some(created) = created else {
            self.asked = true;
            // No background colour for the whole process here (the variable
            // WEBVIEW2_DEFAULT_BACKGROUND_COLOR): WebView2 gives it to every controller made
            // afterwards, over the controller's own options, and a web plugin's fence made
            // after this window had the page's grey behind it and hid the fence's glass (pull
            // request #311). The browser stands beside the client area until its page has
            // drawn (`reveal`), and its background is set below, before the page is loaded.
            self.state.borrow_mut().creating = true;
            // The browser's window becomes this window's child: a browser that gives no
            // answer from here on is ended (`hangwatch::watch_browser`), and the page is
            // loaded again (`browser_gone`).
            pecofence_platform::hangwatch::browser_host(hwnd, true);
            let (answer, queue) = (self.created.clone(), self.queue.clone());
            // SAFETY: `hwnd` is a live window owned by this thread. A controller that comes
            // for a window that is gone by then is closed here; one that is in its window is
            // closed in WM_DESTROY.
            unsafe {
                env.env.create_controller_async(
                    pecofence_platform::hwnd_ptr(hwnd),
                    move |created| {
                        if let (false, Ok(c)) = (desktop::is_window(hwnd), &created) {
                            let _ = c.close();
                        }
                        answer.set(Some(created));
                        queue.push(Command::BrowserStep);
                    },
                )?;
            }
            return Ok(true);
        };
        let controller = match created {
            Ok(c) => c,
            // WebView2 gives up with an error when its window goes while it starts.
            Err(e) if !desktop::is_window(hwnd) => {
                tracing::info!(?kind, error = %e, "settings: window closed while the browser started");
                return Ok(false);
            }
            // No browser for a window that was closed meanwhile and waits hidden for its
            // page (`Closing::Loading`): it goes now, and nothing is said of the failure.
            Err(e) if self.state.borrow().closing == Closing::Loading && !self.open.get() => {
                tracing::info!(?kind, error = %e, "settings: no browser for a window closed while it started; the window goes");
                self.state.borrow_mut().closing = Closing::Now;
                window::send_message(hwnd, msg::WM_CLOSE, 0, 0);
                return Ok(false);
            }
            // The browser ended while it made the controller (`hangwatch::watch_browser`, a
            // crash): a new browser is asked for this window, once.
            Err(e) if !std::mem::replace(&mut self.again, true) => {
                tracing::warn!(?kind, error = %e, "settings: the browser gave no controller; a new browser is asked once more");
                self.queue.push(Command::HostBrowserGone(hwnd));
                return Ok(true);
            }
            Err(e) => return Err(e),
        };
        let ms = self.opened.elapsed().as_millis() as u64;
        tracing::debug!(ms, "settings: WebView2 controller ready");
        // Every call from here on goes into the WebView2 library on this thread: which of them
        // took how long, as the web fence says it (`web_plugin::Laps`). A close that arrives
        // inside `visible` or `focus` is handled there, and `close` is the controller's end.
        let mut laps = crate::web_plugin::Laps::new();
        self.state.borrow_mut().setting_up = true;
        let setting_up = SettingUp(self.state.clone());
        let said = |laps: &crate::web_plugin::Laps, closed: bool| {
            tracing::debug!(
                ?kind,
                closed,
                total_ms = laps.total(),
                steps = %laps.text(),
                "settings: page set up, step by step"
            );
        };
        if !desktop::is_window(hwnd) {
            tracing::info!(?kind, "settings: window closed while the browser started");
            let _ = controller.close();
            return Ok(false);
        }
        let webview = controller.webview()?;
        laps.lap("webview");
        // Beside the client area until the page has drawn (`reveal`): the browser's window is
        // black until its first frame, and the page as it loads has built-in values, and its
        // dark colours in light mode for a frame. The host's own background shows meanwhile.
        // It has the client area's size there (`set_bounds` takes left, top, right, bottom): the
        // page is laid out and drawn as it will be seen. With no width, as it first stood
        // there, the page was laid out again when it came in: the place it had scrolled to
        // was lost (207 px became 106) and its first frame could lack the navigation's last row.
        let (cw, ch) = self.window.client_size();
        controller.set_bounds(cw, 0, 2 * cw, ch)?;
        laps.lap("bounds");
        // Transparent page over DWM Mica; opaque theme colour when Mica is unavailable.
        controller.set_default_background_color(page_background(mode, mica))?;
        laps.lap("background");
        if let Ok(settings) = webview.settings() {
            let _ = settings.set_default_context_menus_enabled(false);
            let _ = settings.set_status_bar_enabled(false);
            let _ = settings.set_zoom_control_enabled(false);
            // The browser's own keys are not the window's: F5 reloaded the page (back on 常规,
            // a half-typed rule gone), F12 opened DevTools, F3, F7, Ctrl+J and Ctrl+U opened
            // browser UI. The page still gets every key (Ctrl+F for 查找设置).
            let _ = settings.set_browser_accelerator_keys_enabled(false);
            // DevTools stay for a debug build that a test drives over the debugging port.
            let dev_tools = cfg!(debug_assertions)
                && pecofence_core::brand::var("PECOFENCE_WEBVIEW_ARGS").is_ok();
            let _ = settings.set_dev_tools_enabled(dev_tools);
            tracing::debug!(dev_tools, "settings: browser keys off");
        }
        laps.lap("settings");

        let mut registrations = Vec::new();
        {
            let queue = self.queue.clone();
            registrations.push(webview.on_web_message_received(move |args| {
                let json = args.web_message_as_json();
                queue.push(match kind {
                    HostKind::Settings => Command::SettingsMessage(json),
                    HostKind::SmartEditor => Command::EditorMessage(json),
                });
            })?);
        }
        {
            let queue = self.queue.clone();
            registrations.push(webview.on_process_failed(move |args| {
                if args.kind() == windows_webview::ProcessFailedKind::BrowserProcessExited {
                    queue.push(Command::HostBrowserGone(hwnd));
                }
            })?);
        }
        laps.lap("message handler");
        // Tell the page whether it sits on Mica before it renders (opaque fallback class).
        let payload = pecofence_core::i18n::ui_payload()
            .to_string()
            .replace('<', "\\u003c");
        // The editor's page says what it is: the page shows only the editor, and a test finds
        // it among the browser's pages by its title.
        let editor = match kind {
            HostKind::Settings => "",
            HostKind::SmartEditor => "window.PECOFENCE_MODE='smartEditor';",
        };
        // The icons this Windows' icon fonts lack give way to their stand-ins here, before
        // the browser lays the page out (`icon_stand_ins`), and the page is told so.
        let (document, icons) =
            icon_stand_ins(SETTINGS_HTML, pecofence_platform::fonts::icon_fonts_have);
        tracing::debug!(
            checked = icons,
            "settings: icons the icon fonts lack replaced in the document"
        );
        let icons = if icons {
            "window.PECOFENCE_ICONS=1;"
        } else {
            ""
        };
        let document = document
            .replace(
                "<!-- PECOFENCE_LOCALE -->",
                &format!("<script>window.PECOFENCE_LOCALE={payload};{editor}{icons}</script>"),
            )
            .replace(
                "<script src=\"i18n.js\"></script>",
                &format!("<script>{I18N_JS}</script>"),
            );
        let document = match kind {
            HostKind::Settings => document,
            HostKind::SmartEditor => document.replacen(
                "<title>PecoFence 设置</title>",
                "<title>PecoFence smart fence editor</title>",
                1,
            ),
        };
        // The colour mode too, so that the page's first style pass is already in it (the state
        // brings it again and follows a later switch).
        let mut classes = Vec::new();
        if !mica {
            classes.push("no-mica");
        }
        if mode == ThemeMode::Light {
            classes.push("light");
        }
        let html = document.replacen(
            "<html lang=\"zh-CN\">",
            &format!("<html lang=\"zh-CN\" class=\"{}\">", classes.join(" ")),
            1,
        );
        laps.lap("document");
        webview.navigate_to_string(&html)?;
        laps.lap("navigation");
        let ms = self.opened.elapsed().as_millis() as u64;
        tracing::debug!(ms, "settings: page navigation submitted");

        // The browser's window stays invisible until told. The call lets in messages that
        // other programs send: a WM_CLOSE among them destroys the window, and WM_DESTROY
        // takes the state. Made with the state borrowed, they ended PecoFence with "RefCell
        // already borrowed" (2 of 33 closes about 0.3 s after the window showed), so the
        // state gets the browser after them.
        let _ = controller.set_visible(true);
        laps.lap("visible");
        drop(setting_up);
        if !desktop::is_window(hwnd) {
            tracing::info!(?kind, "settings: window closed while its page was shown");
            let _ = controller.close();
            laps.lap("close");
            said(&laps, true);
            return Ok(false);
        }
        {
            let mut s = self.state.borrow_mut();
            s.controller = Some(controller);
            s.webview = Some(webview);
        }
        self._registrations = registrations;
        window::set_timer(hwnd, REVEAL_TIMER, REVEAL_FALLBACK_MS);
        said(&laps, false);
        Ok(true)
    }

    pub fn hwnd(&self) -> HWND {
        self.window.hwnd()
    }

    /// Shows the open window again. One that was asked to close and waits out of sight for the
    /// browser's answer stays open.
    pub fn show_again(&self) {
        let hwnd = self.hwnd();
        if self.away.replace(false) {
            self.open.set(true);
            // The page was told to finish its edit at that close; the next one tells it again.
            let mut s = self.state.borrow_mut();
            if s.closing == Closing::Now {
                s.closing = Closing::No;
            }
            drop(s);
            let _ = desktop::set_cloak(hwnd, false);
            hangwatch::join_again(hwnd, hwnd);
        }
        window::show_normal(hwnd);
    }

    /// After the window was closed: where it stood (screen px) and the scale of its monitor.
    /// `None` when it was closed maximized or minimized.
    pub fn closed_at(&self) -> Option<(RECT, f32)> {
        self.state.borrow().closed_at
    }

    /// The window's caption (the settings' after a language change, the editor's for the fence
    /// it shows).
    pub fn set_title(&self, title: &str) {
        window::set_title(self.window.hwnd(), title);
    }

    /// The page says it has drawn what it was sent (`drawn`): its browser comes into the
    /// window, over the plain background the frame showed until now.
    pub fn reveal(&self) {
        reveal(self.window.hwnd(), &self.state, &self.open);
    }

    /// 栅栏选项…: moves the window beside `fence` (screen px) on the fence's monitor, on the
    /// side with room for it, so the fence stays in view while its options change. A
    /// maximized window stays as it is.
    pub fn place_beside(&self, fence: RECT) {
        const WS_MAXIMIZE: u32 = 0x0100_0000;
        let hwnd = self.window.hwnd();
        if desktop::style(hwnd) & WS_MAXIMIZE != 0 {
            tracing::info!("settings window maximized: not moved beside the fence");
            return;
        }
        let (cx, cy) = (
            (fence.left + fence.right) / 2,
            (fence.top + fence.bottom) / 2,
        );
        let Some(m) = monitors::query(monitors::monitor_from_point(cx, cy)) else {
            return;
        };
        let scale = m.scale();
        let p = placement(m.work_area, scale);
        let cur = window::window_rect(hwnd);
        let size = (cur.right - cur.left, cur.bottom - cur.top);
        let r = beside(fence, m.work_area, size, p.min_w, (12.0 * scale) as i32);
        tracing::info!(?fence, ?r, work = ?m.work_area, "settings window placed beside the fence");
        let _ = window::set_window_bounds(hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top);
    }

    /// Sets the window's caption icons (`WM_SETICON` small + big) from premultiplied BGRA.
    pub fn set_icons(&mut self, small: (i32, Vec<u8>), big: (i32, Vec<u8>)) {
        const WM_SETICON: u32 = 0x0080;
        let mut icons = Vec::new();
        for (which, (px, bgra)) in [(0usize, small), (1usize, big)] {
            if let Ok(icon) = pecofence_platform::tray::OwnedIcon::from_bgra(px, &bgra) {
                window::send_message(self.window.hwnd(), WM_SETICON, which, icon.raw());
                icons.push(icon);
            }
        }
        self.icons = icons;
    }

    /// Re-themes the caption and the page background after a light/dark switch. The sheet is
    /// the same for both materials: an opaque window has nothing for Liquid Glass to refract.
    /// A window that is showing its page waits with the title bar until the page says it draws
    /// the new colours (`theme_drawn`): set at once, the title bar was a frame or two ahead of
    /// the page, which gets the mode in a message and needs a frame to draw it.
    pub fn set_theme(&self, mode: ThemeMode, _liquid_glass: bool) {
        let hwnd = self.window.hwnd();
        let shown = self.state.borrow().mode;
        if self.ready && shown != mode && desktop::is_visible(hwnd) {
            tracing::debug!(
                ?mode,
                "settings: the title bar waits for the page's new colour mode"
            );
            self.state.borrow_mut().pending_theme = Some((mode, self.mica));
            window::set_timer(hwnd, THEME_TIMER, THEME_FALLBACK_MS);
            return;
        }
        window::kill_timer(hwnd, THEME_TIMER);
        self.state.borrow_mut().pending_theme = None;
        apply_theme(hwnd, &self.state, mode, self.mica);
    }

    /// The page says it draws the colour mode it was sent (`modeDrawn`): the title bar follows.
    pub fn theme_drawn(&self) {
        let hwnd = self.window.hwnd();
        let pending = self.state.borrow_mut().pending_theme.take();
        if let Some((mode, mica)) = pending {
            window::kill_timer(hwnd, THEME_TIMER);
            tracing::debug!(
                ?mode,
                "settings: the page draws the new colour mode, title bar changed"
            );
            apply_theme(hwnd, &self.state, mode, mica);
        }
    }

    /// The page says it has finished what the close asked of it (`closed`): the hidden
    /// window goes now, without the rest of its wait.
    pub fn page_closed(&self) {
        let asked = self
            .state
            .try_borrow()
            .is_ok_and(|s| s.closing == Closing::Asked);
        tracing::debug!(asked, "settings: the page finished its edit");
        if asked {
            window::set_timer(self.window.hwnd(), CLOSE_TIMER, 1);
        }
    }

    pub fn post_json(&self, json: &str) {
        if let Some(w) = self.state.borrow().webview.as_ref() {
            let _ = w.post_web_message_as_json(json);
        }
    }

    /// Closes the browser and destroys the window. The browser is taken out of the state
    /// before it closes: closing it sends the window messages (focus, size) whose handling
    /// reads the state. While the browser gives no answer the window goes as by its close box
    /// (`put_off`), and the host comes back: it is kept until its `WindowGone`.
    #[must_use]
    pub fn close(self) -> Option<Self> {
        if !hangwatch::browser_answers(self.window.hwnd(), 20) {
            window::send_message(self.window.hwnd(), msg::WM_CLOSE, 0, 0);
            return Some(self);
        }
        // The window goes in one frame, hidden before the browser is closed. With the browser
        // gone the client area is blank, and Windows faded that blank window out: the smart
        // fence editor was white for a few frames after 创建 or 取消, in dark mode too.
        let _ = dwm::set_transitions_disabled(self.window.hwnd(), true);
        self.window.hide();
        let (webview, controller) = {
            let mut s = self.state.borrow_mut();
            (s.webview.take(), s.controller.take())
        };
        drop(webview);
        if let Some(c) = controller {
            let _ = c.close();
        }
        drop(self.window);
        None
    }
}

/// The page with the stand-in (`data-alt`) of every icon that the icon fonts lack in the
/// icon's place, and whether `has` (`fonts::icon_fonts_have`) could tell for all of them;
/// when it could not, the page is returned as it is and checks for itself, as it used to:
/// it drew each of these icons, and a code point no font has, on a canvas. For a glyph that
/// no font of the list has, the browser looks through the system's fonts: on a Windows
/// Server 2025 box it set up Segoe MDL2 Assets, Noto Sans SC (12 ms) and Arial in vain, in
/// the page's first layout (one icon of 常规 is missing there) and again for the canvas, 14 ms
/// in every new browser, and the check took 4 to 7 ms more. GDI answers in well under 1 ms.
fn icon_stand_ins(html: &str, has: impl Fn(char) -> Option<bool>) -> (String, bool) {
    // `data-alt="&#x<stand-in>;">&#x<icon>;`
    const ALT: &str = "data-alt=\"&#x";
    const ICON: &str = ";\">&#x";
    let hex = |s: &str| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(ALT) {
        out.push_str(&rest[..at + ALT.len()]);
        rest = &rest[at + ALT.len()..];
        let Some((alt, after)) = rest.split_once(ICON) else {
            continue;
        };
        let Some((icon, _)) = after.split_once(';') else {
            continue;
        };
        if !hex(alt) || !hex(icon) {
            continue;
        }
        let glyph = u32::from_str_radix(icon, 16).ok().and_then(char::from_u32);
        match glyph.map(&has) {
            Some(Some(true)) => {}
            Some(Some(false)) => {
                out.push_str(alt);
                out.push_str(ICON);
                out.push_str(alt);
                rest = &rest[alt.len() + ICON.len() + icon.len()..];
            }
            _ => return (html.to_string(), false),
        }
    }
    out.push_str(rest);
    (out, true)
}

/// Moves the browser's window from beside the client area into it (once).
fn reveal(hwnd: HWND, state: &Rc<RefCell<HostState>>, open: &Cell<bool>) {
    // The state in use by a message being handled: the timer comes again.
    let Ok(mut s) = state.try_borrow_mut() else {
        return;
    };
    window::kill_timer(hwnd, REVEAL_TIMER);
    // From here on the page has the keyboard and WebView2 hands Alt+F4 to the window.
    crate::double_ctrl::watch_close_key(hwnd, false);
    if !s.parked {
        return;
    }
    // Asked to close while the page loaded: the load is over, and what was asked for last
    // decides. Closed: the window goes now. Opened again (the tray icon, a menu, the command
    // line) and not closed again: it stays.
    if s.closing == Closing::Loading {
        let reopened = open.get();
        s.closing = if reopened { Closing::No } else { Closing::Now };
        tracing::info!(
            reopened,
            "settings: the page is loaded; the window asked to close while it loaded goes now unless it was opened again"
        );
        if !reopened {
            drop(s);
            // Sent, not posted: no open can come between the wait's end and the window's.
            window::send_message(hwnd, msg::WM_CLOSE, 0, 0);
            return;
        }
    }
    s.parked = false;
    drop(s);
    let (w, h) = window::client_size_of(hwnd);
    if let Some(c) = state.borrow().controller.as_ref() {
        let _ = c.set_bounds(0, 0, w, h);
    }
    // The keyboard goes to the page now that it is loaded. Handed over while it loaded:
    //  - a press on a title bar button within the next 60 ms lost its release. Windows' own loop
    //    for the pressed button held the mouse until the mouse moved again, so the window stayed
    //    and no fence answered (the close box, a click of 40 ms with a pointer that keeps still:
    //    18 of 1,298; after the load 0 of 354);
    //  - WebView2 shows its window on this thread some 30 ms later and waited 2 s for the
    //    browser, when Windows' touch keyboard kept that busy with the keyboard it had just been
    //    given (opened right after a close, on Windows Server 2022: 6 of 112).
    // A close that arrives inside the call waits for it (`setting_up`).
    if desktop::foreground_window() == hwnd {
        state.borrow_mut().setting_up = true;
        let handing = SettingUp(state.clone());
        if let Some(c) = state.borrow().controller.as_ref() {
            let _ = c.move_focus(windows_webview::MoveFocusReason::Programmatic);
        }
        drop(handing);
    }
}

/// The title bar and the browser's own background take `mode`. The state is not borrowed
/// while the title bar is repainted (that sends the window messages whose handling reads it).
fn apply_theme(hwnd: HWND, state: &Rc<RefCell<HostState>>, mode: ThemeMode, mica: bool) {
    state.borrow_mut().mode = mode;
    let _ = dwm::set_immersive_dark_mode(hwnd, matches!(mode, ThemeMode::Dark));
    dwm::repaint_title_bar(hwnd);
    apply_caption(hwnd, mode, mica);
    if let Some(c) = state.borrow().controller.as_ref() {
        let _ = c.set_default_background_color(page_background(mode, mica));
    }
}

/// Page background: fully transparent over Mica, else the theme's solid base colour.
fn page_background(mode: ThemeMode, mica: bool) -> windows_webview::Color {
    if mica {
        return windows_webview::Color {
            a: 0,
            r: 0,
            g: 0,
            b: 0,
        };
    }
    // Keep these RGB values in sync with --sheet in the embedded settings document.
    let (r, g, b) = match mode {
        ThemeMode::Dark => (0x20, 0x20, 0x20),
        ThemeMode::Light => (0xF3, 0xF3, 0xF3),
    };
    windows_webview::Color { a: 255, r, g, b }
}

/// The page's solid background colour as a COLORREF (0x00BBGGRR).
fn sheet_colorref(mode: ThemeMode) -> u32 {
    let bg = page_background(mode, false);
    u32::from(bg.r) | (u32::from(bg.g) << 8) | (u32::from(bg.b) << 16)
}

/// Match the page sheet so the native caption belongs to the same surface.
fn apply_caption(hwnd: HWND, mode: ThemeMode, mica: bool) {
    if mica {
        return;
    }
    let _ = dwm::set_caption_color(hwnd, sheet_colorref(mode));
}

/// Where the settings window opens on a work area (physical px) at `scale`, and its minimum
/// tracking size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    min_w: i32,
    min_h: i32,
}

impl Placement {
    /// The window as it was closed: `last` is its rectangle then, on a monitor at `last_scale`.
    /// The size follows this monitor's scale and stays between the minimum and the work area.
    /// The place is kept while the rectangle's centre is on this work area (moved inside it);
    /// when the monitor it stood on is gone, the window is centred as on a first open.
    fn reopened(self, last: RECT, last_scale: f32, work: RECT, scale: f32) -> Placement {
        let (area_w, area_h) = (work.right - work.left, work.bottom - work.top);
        let rescaled = |px: i32| (px as f32 * scale / last_scale).round() as i32;
        let w = rescaled(last.right - last.left).clamp(self.min_w, area_w);
        let h = rescaled(last.bottom - last.top).clamp(self.min_h, area_h);
        let (cx, cy) = ((last.left + last.right) / 2, (last.top + last.bottom) / 2);
        let on_work = cx >= work.left && cx < work.right && cy >= work.top && cy < work.bottom;
        let (x, y) = if on_work {
            (
                last.left.clamp(work.left, work.right - w),
                last.top.clamp(work.top, work.bottom - h),
            )
        } else {
            (work.left + (area_w - w) / 2, work.top + (area_h - h) / 2)
        };
        Placement { x, y, w, h, ..self }
    }
}

/// The smart fence editor: 880 x 660 DIP (minimum 560 x 420), centred on the work area, and
/// smaller on a work area that has no room for it. That size holds the template with the most
/// rows (最近一周的截图: five, two of them with the type buttons) and every kind of row on one
/// line in each interface language (`tests/owner-smart-editor.ps1`); 680 x 560 scrolled its list
/// in all of them and pushed 选择… or 取消 and 创建 to a second line in five.
fn editor_placement(work: RECT, scale: f32) -> Placement {
    let (area_w, area_h) = (work.right - work.left, work.bottom - work.top);
    let w = ((880.0 * scale) as i32).min(area_w);
    let h = ((660.0 * scale) as i32).min(area_h);
    Placement {
        x: work.left + (area_w - w) / 2,
        y: work.top + (area_h - h) / 2,
        w,
        h,
        min_w: ((560.0 * scale) as i32).min(w),
        min_h: ((420.0 * scale) as i32).min(h),
    }
}

/// The designed 960 x 660 DIP window (minimum 720 x 480), centred on the work area. Both
/// shrink to fit it: 1366 x 768 at 125 % would otherwise open 825 px tall on a 708 px work
/// area, caption above the screen where it cannot be dragged back.
fn placement(work: RECT, scale: f32) -> Placement {
    let (area_w, area_h) = (work.right - work.left, work.bottom - work.top);
    let w = ((960.0 * scale) as i32).min(area_w);
    let h = ((660.0 * scale) as i32).min(area_h);
    Placement {
        x: work.left + (area_w - w) / 2,
        y: work.top + (area_h - h) / 2,
        w,
        h,
        min_w: ((720.0 * scale) as i32).min(w),
        min_h: ((480.0 * scale) as i32).min(h),
    }
}

/// Where a window of `size` goes beside `fence` in `work` (screen px), `gap` apart: to the
/// right when it fits there, else to the left, else on the side with more room, narrowed to
/// that room but not below `min_w` (then it may cover part of the fence). The top lines up
/// with the fence's; the window stays inside `work`.
fn beside(fence: RECT, work: RECT, size: (i32, i32), min_w: i32, gap: i32) -> RECT {
    let (w, h) = (
        size.0.min(work.right - work.left),
        size.1.min(work.bottom - work.top),
    );
    let right_room = work.right - fence.right - gap;
    let left_room = fence.left - work.left - gap;
    let (on_right, room) = if right_room >= w {
        (true, right_room)
    } else if left_room >= w {
        (false, left_room)
    } else if right_room >= left_room {
        (true, right_room)
    } else {
        (false, left_room)
    };
    let w = w.min(room.max(min_w));
    let x = if on_right {
        fence.right + gap
    } else {
        fence.left - gap - w
    };
    let x = x.clamp(work.left, (work.right - w).max(work.left));
    let y = fence.top.clamp(work.top, (work.bottom - h).max(work.top));
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// 栅栏选项… keeps the fence in view: the window goes to the free side of it.
    #[test]
    fn fence_options_window_goes_beside_the_fence() {
        let work = rect(0, 0, 1600, 852);
        // The first start's right-hand column: the window opens to its left.
        let r = beside(rect(1270, 16, 1584, 262), work, (960, 660), 720, 12);
        assert_eq!((r.left, r.right, r.top), (298, 1258, 16));
        // A fence at the left edge: to its right; a low fence lifts the window into the area.
        let r = beside(rect(20, 600, 320, 840), work, (960, 660), 720, 12);
        assert_eq!((r.left, r.top, r.bottom), (332, 192, 852));
        // In the middle with no room for the full width: the larger side, narrowed.
        let r = beside(rect(600, 100, 900, 400), work, (960, 660), 720, 12);
        assert_eq!((r.left, r.right), (880, 1600));
        let r = beside(rect(700, 100, 1000, 400), work, (960, 660), 600, 12);
        assert_eq!((r.left, r.right), (0, 688));
        // A second monitor to the right keeps the window on the fence's own monitor.
        let work2 = rect(1600, 0, 3520, 1040);
        let r = beside(rect(3200, 40, 3500, 300), work2, (960, 660), 720, 12);
        assert!(r.left >= work2.left && r.right <= 3200 - 12, "{r:?}");
    }

    fn work(w: i32, h: i32) -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        }
    }

    /// 1366 x 768 at 125 % (a 48 DIP taskbar = 60 px): the window must fit, caption on screen.
    #[test]
    fn settings_window_fits_small_high_dpi_screens() {
        for (area, scale) in [
            (work(1366, 708), 1.25),
            (work(1920, 996), 1.75),
            (work(1280, 672), 1.5),
            (work(2560, 1392), 1.0),
        ] {
            let p = placement(area, scale);
            assert!(
                p.y >= area.top && p.x >= area.left,
                "{p:?} off-screen on {area:?}"
            );
            assert!(
                p.y + p.h <= area.bottom && p.x + p.w <= area.right,
                "{p:?} too big"
            );
            assert!(
                p.min_w <= p.w && p.min_h <= p.h,
                "{p:?} minimum above the window"
            );
        }
        // Room to spare: the designed size, centred.
        let p = placement(work(2560, 1392), 1.0);
        assert_eq!((p.w, p.h), (960, 660));
        assert_eq!((p.x, p.y), (800, 366));
    }

    /// Reopening in the same run: the window comes back where it was closed, on the monitors
    /// that exist now.
    #[test]
    fn settings_window_reopens_where_it_was_closed() {
        let area = work(1600, 852);
        let first = placement(area, 1.0);
        // Moved and resized: the same rectangle again.
        let p = first.reopened(rect(60, 40, 1260, 820), 1.0, area, 1.0);
        assert_eq!((p.x, p.y, p.w, p.h), (60, 40, 1200, 780));
        assert_eq!((p.min_w, p.min_h), (first.min_w, first.min_h));
        // Dragged half off the right edge, or closed on a larger screen: back inside the work
        // area, no larger than it.
        let p = first.reopened(rect(1100, 300, 2060, 960), 1.0, area, 1.0);
        assert_eq!((p.x, p.y, p.w, p.h), (640, 192, 960, 660));
        let p = first.reopened(rect(100, 0, 2500, 1300), 1.0, area, 1.0);
        assert_eq!((p.x, p.y, p.w, p.h), (0, 0, 1600, 852));
        // The monitor it stood on is gone: its size, centred like a first open.
        let p = first.reopened(rect(1700, 100, 2700, 800), 1.0, area, 1.0);
        assert_eq!((p.x, p.y, p.w, p.h), (300, 76, 1000, 700));
        // The monitor's scale changed from 100 % to 150 %: the same size in DIP, and never
        // below the minimum of the new scale.
        let big = work(2560, 1392);
        let p = placement(big, 1.5).reopened(rect(200, 100, 1200, 800), 1.0, big, 1.5);
        assert_eq!((p.x, p.y, p.w, p.h), (200, 100, 1500, 1050));
        let p = placement(big, 1.5).reopened(rect(200, 100, 920, 580), 1.0, big, 1.5);
        assert_eq!((p.w, p.h), (1080, 720));
        // A second monitor left of the primary one (negative coordinates) keeps the window.
        let left = rect(-1920, 0, 0, 1040);
        let p = placement(left, 1.0).reopened(rect(-1500, 200, -400, 900), 1.0, left, 1.0);
        assert_eq!((p.x, p.y, p.w, p.h), (-1500, 200, 1100, 700));
    }

    /// The host puts the stand-in of an icon the icon fonts lack into the page, so that the
    /// browser never lays out a glyph no font has.
    #[test]
    fn icons_the_fonts_lack_give_way_to_their_stand_ins_in_the_document() {
        let page = "<span class=\"ic\" data-alt=\"&#xE793;\">&#xE7A1;</span> \
                    <span class=\"ic\" data-alt=\"&#xE8CB;\">&#xE7B1;</span> \
                    querySelectorAll('.ic[data-alt]') <span class=\"ic\">&#xE713;</span>";
        let lacks = |code: u32| move |glyph: char| Some(glyph as u32 != code);
        // One icon is missing: its stand-in twice, the rest as it was.
        let (out, checked) = icon_stand_ins(page, lacks(0xE7B1));
        assert!(checked);
        assert_eq!(
            out,
            page.replace(
                "data-alt=\"&#xE8CB;\">&#xE7B1;",
                "data-alt=\"&#xE8CB;\">&#xE8CB;"
            )
        );
        // Nothing missing: unchanged, and the page need not check.
        assert_eq!(
            icon_stand_ins(page, |_| Some(true)),
            (page.to_string(), true)
        );
        // GDI cannot tell for one icon: unchanged, and the page checks for itself.
        let unsure = |glyph: char| (glyph as u32 != 0xE7B1).then_some(false);
        assert_eq!(icon_stand_ins(page, unsure), (page.to_string(), false));
        // The real page: every icon with a stand-in is found, and all of them can be replaced.
        let (all, checked) = icon_stand_ins(SETTINGS_HTML, |_| Some(false));
        assert!(checked);
        let stand_ins = SETTINGS_HTML.matches("data-alt=\"&#x").count();
        assert!(stand_ins >= 5, "{stand_ins} icons with a stand-in");
        // The page skips its own check when the host has done this: a stand-in written in
        // another form (not `data-alt="&#x…;">&#x…;`, or made by the script) would be missed.
        assert_eq!(
            SETTINGS_HTML.matches("data-alt=").count(),
            stand_ins,
            "a stand-in the host cannot see"
        );
        assert_eq!(all.len(), SETTINGS_HTML.len());
        let same = |s: &str| {
            let (alt, icon) = s.split_once(";\">&#x").unwrap();
            icon.starts_with(alt)
        };
        assert!(
            all.split("data-alt=\"&#x").skip(1).all(same),
            "an icon kept its glyph"
        );
    }

    #[test]
    fn the_smart_fence_editor_is_a_small_window_that_fits() {
        let p = editor_placement(work(1600, 852), 1.0);
        assert_eq!((p.w, p.h, p.x, p.y), (880, 660, 360, 96));
        // 1366 x 768 at 100 % has room for the whole window.
        let p = editor_placement(work(1366, 720), 1.0);
        assert_eq!((p.w, p.h, p.x, p.y), (880, 660, 243, 30));
        // Smaller work areas (1024 x 768 at 150 % among them) get a window no larger than they
        // are; its list scrolls there.
        for (area, scale) in [
            (work(1024, 696), 1.5),
            (work(1366, 708), 1.5),
            (work(1280, 672), 1.75),
        ] {
            let p = editor_placement(area, scale);
            assert!(
                p.x >= 0 && p.y >= 0 && p.x + p.w <= area.right && p.y + p.h <= area.bottom,
                "{p:?} on {area:?}"
            );
            assert!(p.min_w <= p.w && p.min_h <= p.h, "{p:?}");
        }
    }
}
