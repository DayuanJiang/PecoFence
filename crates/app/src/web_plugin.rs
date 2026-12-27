//! 网页层: a web plugin's own page inside its fence. All web plugins share the app's WebView2
//! environment (the one the settings window uses), each plugin with a profile of its own. The page
//! is drawn into the fence's visual tree (the composition controller), so the fence's glass,
//! rounded clip, roll-up and fades apply to it; the fence forwards the mouse and the cursor, and a
//! press in the page hands it the keyboard (`focus`).
//!
//! The plugin's files come from PecoFence at `pecofence-plugin://<id>/` (`SCHEME`: never the
//! network or a proxy, a secure context with an origin per plugin; a file of a folder the user
//! picked is served at `_files/<n>/<name>` once `pf.folder.url` made that address, see
//! `pecofence_core::web_files`), every response
//! with a fixed Content-Security-Policy whose `connect-src` lists only the plugin's `network`
//! hosts (and the plugin's own files), and a Connection-Allowlist of the same hosts, which the
//! browser applies to every connection (`Plugin::allowlist`). The camera, the microphone, the
//! location, notifications (shown as PecoFence's corner card), the screen picker and WebRTC only
//! for a plugin that declares them (`Asks`, interface 3); other permission requests, other sites,
//! new windows, external protocols (`mailto:`, `ms-settings:`: they start as navigations) and
//! downloads are refused. Inline code runs only as written in the plugin's own HTML file: the CSP
//! of each HTML file lists the hashes of its inline scripts and handlers (`page_csp`). The page calls `pf.*` through `postMessage`; only its own main frame is
//! heard, and the app answers it with the code the light layer uses (`App::web_call`). Events
//! (`show`, `hide`, `resize`, `theme`, `settings`, ...) reach the page as messages too.

use crate::commands::{Command, CommandQueue};
use crate::file_stream;
use pecofence_core::FenceId;
use pecofence_core::web_files::Body;
use pecofence_platform::{HWND, msg, window};
use pecofence_render::ContainerVisual;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use windows_webview::{
    Color, CompositionController, Controller, ControllerOptions, Environment, EventRegistration,
    MemoryUsageTargetLevel, MoveFocusReason, PermissionKind, PermissionState, PreferredColorScheme,
    ProcessFailedKind, WebResourceResponse, WebView,
};

/// The custom scheme of the plugins' pages (registered with the environment,
/// `WebEnvironment::create_async`).
pub const SCHEME: &str = "pecofence-plugin";
/// `WM_TIMER` ids on the fence window. A window with tabs has a page for each web tab that was
/// shown in it, and the ids are the window's: the window serves each timer for all its pages
/// (`fence_window::web::on_timer`), and no page ends a timer another page may wait for.
///
/// This one: a hidden page is suspended (`suspend_if_due`).
pub const TIMER_WEB_SUSPEND: usize = 0x5E0;
/// `WM_TIMER` id on the fence window: the browser is made, the page is set up (`setup`). Not in
/// WebView2's own completion handler: WebView2 delivers no other callback while one runs, and
/// the setup waits for some.
pub const TIMER_WEB_READY: usize = 0x5E1;
/// `WM_TIMER` id on the fence window: looks for the browser's window over the page
/// (`pass_mouse_through`) until it is there.
pub const TIMER_WEB_INPUT: usize = 0x5E2;
/// How long a page stays hidden before it is suspended.
const SUSPEND_AFTER_MS: u32 = 30_000;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
/// `MK_LBUTTON | MK_RBUTTON | MK_MBUTTON | MK_XBUTTON1 | MK_XBUTTON2`.
const MK_BUTTONS: usize = 0x0001 | 0x0002 | 0x0010 | 0x0020 | 0x0040;
/// `pf.open` and the fence's menu need a press in the page this recently.
const PRESS_GRACE: Duration = Duration::from_secs(1);
/// The `pf.*` calls a page has, all answered by the app (`App::web_call`) with a Promise.
const CALLS: &str = "time.now time.format http.get http.post data.read data.write data.list \
    data.remove data.reveal folder.reveal clipboard.text clipboard.files clipboard.image clipboard.setText \
    clipboard.setFiles clipboard.setImage sys.cpu sys.memory sys.drives sys.ip sys.network \
    sys.battery sys.gpu open openSystem run folder.pick folder.list folder.read folder.write folder.mkdir \
    folder.trash folder.writeBytes folder.url folder.pickFile notify launch.list \
    launch.open launch.pick launch.remove media.current media.control apps.running apps.front \
    drop.read drop.text drop.save pointer focus caret mediakeys";

/// A step of a drag over the page (`WebFence::page_drag`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragStep {
    Enter = 0,
    Over = 1,
    Leave = 2,
    Drop = 3,
}

/// An installed web plugin a fence shows.
#[derive(Clone)]
pub struct Plugin {
    pub profile: String,
    pub id: String,
    pub dir: PathBuf,
    pub network: Vec<String>,
    /// `links`: hosts it may open (and a link dragged out of its page may lead to).
    pub links: Vec<String>,
    /// `background`: its page keeps running while the fence is hidden (no low memory, no
    /// suspend).
    pub background: bool,
    /// It may read the clipboard: its page gets the `clipboard` event.
    pub clipboard_read: bool,
    /// It may see the media session (`media` event) and know of programs (`apps` event).
    pub media: bool,
    pub apps: bool,
    /// Interface 3: it may know where the pointer is (`pointer` event) and where the focus and
    /// the caret are (`focus` event).
    pub pointer: bool,
    pub focus: bool,
    /// Interface 3: it may take the keyboard's media keys (`pf.mediakeys`, event `mediakey`).
    pub mediakeys: bool,
    pub asks: Asks,
}

/// What the page may ask the browser for (interface 3); everything else is refused.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asks {
    pub camera: bool,
    pub microphone: bool,
    pub location: bool,
    /// Web notifications, shown as PecoFence's corner card (`notify`, as `pf.notify`).
    pub notify: bool,
    /// The screen picker (`getDisplayMedia`).
    pub screen: bool,
    /// WebRTC: no Connection-Allowlist on its responses and the constructors left in the page.
    pub webrtc: bool,
    /// Sound and video from internet addresses of the page's choice (internet radios): `<audio>`
    /// and `<video>` only; the page's own requests still go to its `network` hosts alone.
    pub streams: bool,
}

/// Why a page stopped (`Command::WebPageFailed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The browser process ended: every page and the settings window went with it.
    BrowserExited,
    /// The page's render process ended (a crash, or ended from outside).
    PageExited,
    /// The page stopped answering.
    PageHung,
}

impl Plugin {
    fn origin(&self) -> String {
        format!("{SCHEME}://{}/", self.id)
    }

    /// The header every response gets; what the plugin writes itself does not count. `inline`:
    /// the inline scripts and handler attributes of the HTML file it goes with, which run (by
    /// their hashes); a script the page makes at run time does not, nor `eval`. Styles may be
    /// inline, pictures, fonts and media may come from `data:` and `blob:` addresses.
    fn csp(&self, inline: &pecofence_core::page_csp::InlineCode) -> String {
        let hosts: Vec<String> = self
            .network
            .iter()
            .map(|h| format!("https://{h} wss://{h}"))
            .collect();
        let connect = if hosts.is_empty() {
            String::new()
        } else {
            format!(" {}", hosts.join(" "))
        };
        let hash = |code: &String| {
            let sum = pecofence_platform::http::sha256(code.as_bytes());
            format!(" 'sha256-{}'", pecofence_core::page_csp::base64(&sum))
        };
        let scripts: String = inline
            .scripts
            .iter()
            .chain(&inline.handlers)
            .map(hash)
            .collect();
        let handlers = if inline.handlers.is_empty() {
            ""
        } else {
            " 'unsafe-hashes'"
        };
        // `streams`: a media element (`<audio>`, `<video>`) may play from any internet address;
        // `connect-src` stays the plugin's hosts, so a script cannot fetch from anywhere.
        let streams = if self.asks.streams {
            " https: http:"
        } else {
            ""
        };
        // 'self': the plugin may fetch its own files (a JSON of its own).
        format!(
            "default-src 'self'; script-src 'self'{scripts}{handlers}; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
             font-src 'self' data: blob:; media-src 'self' data: blob:{streams}; worker-src 'self'; \
             connect-src 'self'{connect}; frame-src 'none'; form-action 'none'"
        )
    }

    /// The Connection-Allowlist header every response gets too (WebView2 152 and later): the
    /// browser refuses each connection of the page, its blank frames and its workers to anything
    /// but the plugin's own files and its `network` hosts, also those the CSP does not cover
    /// (`dns-prefetch`, `preconnect`), and all of WebRTC. Redirects are left to the CSP, which
    /// checks each one.
    fn allowlist(&self) -> String {
        let hosts: String = self
            .network
            .iter()
            .map(|h| format!(" \"https://{h}/*\""))
            .collect();
        // `streams`: its media elements connect to the radios' own servers, which nobody can
        // list ahead, on any port (8000, 8443: most radios have one); what a script may
        // connect to is still held by the CSP's `connect-src`.
        let streams = if self.asks.streams {
            " \"https://*:*/*\" \"http://*:*/*\""
        } else {
            ""
        };
        format!("(response-origin{hosts}{streams}); redirects=allow")
    }
}

/// The page's browser once WebView2 has made it.
struct Live {
    comp: CompositionController,
    controller: Controller,
    webview: WebView,
    _events: Vec<EventRegistration>,
}

/// One fence's page.
pub struct WebFence {
    pub plugin: Plugin,
    pub fence: FenceId,
    /// The visual the page is drawn into; the fence puts it into its content panel.
    pub visual: ContainerVisual,
    hwnd: HWND,
    me: Weak<Self>,
    queue: CommandQueue,
    /// What `pf` says about the fence when the page starts (`lang`, `theme`, `settings`,
    /// `fence`); events bring the changes.
    init: serde_json::Value,
    /// Where the page starts (its own address before it loaded anew), else index.html.
    at: Option<String>,
    dark: Cell<bool>,
    /// The WebView2 runtime's version, for the log.
    version: String,
    /// The last press of a mouse button in the page.
    pressed: Cell<Option<Instant>>,
    pub methods_ready: Cell<bool>,
    /// The size last told to the page (`resize`, DIPs).
    told: Cell<(i32, i32)>,
    live: RefCell<Option<Live>>,
    /// The browser WebView2 made, until `setup` takes it.
    made: RefCell<Option<CompositionController>>,
    pub started: std::time::Instant,
    /// The page's place in the window's client area (px) and the fence's scale.
    bounds: Cell<(i32, i32, i32, i32, f64)>,
    shown: Cell<bool>,
    /// When the page was hidden, until it shows again or is suspended (`suspend_if_due`).
    hidden_at: Cell<Option<Instant>>,
    /// Whether the fence is covered by another program's maximised/full-screen window. Only
    /// the transition is sent to the page, which keeps its clock ticking but stops its visual
    /// effects while covered (no catch-up jump when it is uncovered).
    occluded: Cell<bool>,
    /// Looks left for the browser's window over the page (`TIMER_WEB_INPUT`).
    input_tries: Cell<u32>,
    /// The pointer is over the page (it was sent a move and no leave since).
    inside: Cell<bool>,
    /// A button went down in the page: the moves and the release go to it wherever they are.
    captured: Cell<bool>,
    /// The page's own drag is over the page (it was sent DragEnter and no leave since), and
    /// the data object of the drag it let start last, until that drag ends over the fence.
    drag_inside: Cell<bool>,
    drag_data: RefCell<Option<windows_core::IUnknown>>,
    /// The addresses `pf.folder.url` gave this page (they go with it).
    files: Rc<RefCell<pecofence_core::web_files::Files>>,
    post: Post,
}

/// Runs a closure on the UI thread, from any thread (the app's queue of jobs).
pub type Post = std::sync::Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;
type FileAnswer = Box<dyn FnOnce(Option<Vec<u8>>)>;

thread_local! {
    /// The requests for a plugin's file whose bytes are being read on a thread, by a number
    /// each, with what answers the request on this thread (the UI thread).
    static FILE_WAITS: RefCell<(u64, std::collections::HashMap<u64, FileAnswer>)> =
        RefCell::default();
}

/// The bytes of request `id` are in (`None`: no such file): the request is answered. A page
/// that is gone by now has WebView2 refuse the answer, and nothing else happens.
fn file_read(id: u64, body: Option<Vec<u8>>) {
    let answer = FILE_WAITS.with_borrow_mut(|(_, waits)| waits.remove(&id));
    if let Some(answer) = answer {
        answer(body);
    }
}

/// How long each step of `WebFence::ready` took, for the log (and each step of the settings
/// window's page: `SettingsHost::load`).
pub(crate) struct Laps {
    at: std::time::Instant,
    took: Vec<(&'static str, f32)>,
}

impl Laps {
    pub(crate) fn new() -> Self {
        #[cfg(debug_assertions)]
        test_hold_browser("start");
        Self {
            at: std::time::Instant::now(),
            took: Vec::new(),
        }
    }

    /// The step `what` ends now.
    pub(crate) fn lap(&mut self, what: &'static str) {
        let now = std::time::Instant::now();
        self.took
            .push((what, (now - self.at).as_secs_f32() * 1000.0));
        #[cfg(debug_assertions)]
        test_hold_browser(what);
        self.at = std::time::Instant::now();
    }

    pub(crate) fn total(&self) -> u32 {
        self.took.iter().map(|(_, ms)| ms).sum::<f32>().round() as u32
    }

    /// `name=ms` for every step of half a millisecond or more.
    pub(crate) fn text(&self) -> String {
        (self.took.iter())
            .filter(|(_, ms)| *ms >= 0.5)
            .map(|(what, ms)| format!("{what}={ms:.0}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Debug builds, `PECOFENCE_TEST_HOLD_AFTER=<step>:<ms>`: when that step of a page's set-up has
/// ended (`start`: before the first), every process of the browser stands still for so long:
/// the steps after it show in the log which of them wait for the browser.
#[cfg(debug_assertions)]
fn test_hold_browser(step: &str) {
    let Ok(wanted) = pecofence_core::brand::var("PECOFENCE_TEST_HOLD_AFTER") else {
        return;
    };
    let Some((name, ms)) = wanted.split_once(':') else {
        return;
    };
    if name == step {
        let ms = ms.parse().unwrap_or(500);
        let held = pecofence_platform::process::test_hold_descendants(
            "msedgewebview2.exe",
            std::time::Duration::from_millis(ms),
        );
        tracing::debug!(step, ms, held, "test: the browser's processes stand still");
    }
}

impl WebFence {
    /// `pf.folder.url`: the address of `path` (a real path inside a folder the user picked, of a
    /// kind `web_files::type_of_path` knows), which this page's `<audio>`, `<video>` and `fetch`
    /// may read, by `Range` too. It lives as long as the page does.
    pub fn file_url(&self, path: PathBuf) -> String {
        let rel = self.files.borrow_mut().add(path);
        format!("{}{rel}", self.plugin.origin())
    }

    /// Starts the page of `plugin` for the fence window `hwnd`; WebView2 makes its browser in the
    /// background and the page loads when it is ready (`ready`). `init` is what `pf` says about
    /// the fence at first; the page's calls and failures go to the app through `queue`.
    pub fn start(
        env: &Environment,
        stack: &pecofence_render::RenderStack,
        hwnd: HWND,
        fence: FenceId,
        plugin: Plugin,
        queue: CommandQueue,
        init: serde_json::Value,
        at: Option<String>,
        post: Post,
    ) -> Rc<Self> {
        let web = Rc::new_cyclic(|me| Self {
            visual: stack.compositor.create_container_visual(),
            plugin,
            fence,
            hwnd,
            me: me.clone(),
            queue,
            dark: Cell::new(init["theme"] == "dark"),
            methods_ready: Cell::new(false),
            init,
            at,
            version: env.browser_version(),
            pressed: Cell::new(None),
            told: Cell::new((0, 0)),
            live: RefCell::new(None),
            made: RefCell::new(None),
            started: std::time::Instant::now(),
            bounds: Cell::new((0, 0, 1, 1, 1.0)),
            shown: Cell::new(true),
            hidden_at: Cell::new(None),
            occluded: Cell::new(false),
            input_tries: Cell::new(0),
            inside: Cell::new(false),
            captured: Cell::new(false),
            drag_inside: Cell::new(false),
            drag_data: RefCell::new(None),
            files: Rc::default(),
            post,
        });
        // A browser that gives no answer while the page is made or closed is ended
        // (`hangwatch::watch_browser`).
        pecofence_platform::hangwatch::browser_page(true);
        let options = ControllerOptions::new()
            .profile_name(format!("plugin-{}", web.plugin.profile))
            .default_background_color(Color::TRANSPARENT);
        let weak = Rc::downgrade(&web);
        // SAFETY: the fence window outlives its page: the page is closed when the fence's view
        // state (which owns it) goes, before the window is destroyed.
        let begun = unsafe {
            env.create_composition_controller(
                pecofence_platform::hwnd_ptr(hwnd),
                &options,
                move |result| match (weak.upgrade(), result) {
                    (Some(web), Ok(comp)) => {
                        *web.made.borrow_mut() = Some(comp);
                        window::set_timer(web.hwnd, TIMER_WEB_READY, 0);
                    }
                    (Some(web), Err(e)) => {
                        tracing::warn!(plugin = %web.plugin.id, error = %e, "web plugin: browser not made");
                        web.not_made();
                    }
                    (None, Ok(comp)) => {
                        // The fence went while the browser was being made.
                        if let Ok(c) = comp.controller() {
                            let _ = c.close();
                        }
                    }
                    (None, Err(_)) => {}
                },
            )
        };
        if let Err(e) = begun {
            tracing::warn!(plugin = %web.plugin.id, error = %e, "web plugin: browser not started");
        }
        web
    }

    /// `TIMER_WEB_READY`: hangs the browser WebView2 made into the fence and loads the page.
    /// Nothing for a page whose browser is not made yet, or is set up already: the window
    /// calls every page it has (and ends the timer itself).
    pub fn setup(&self) {
        let Some(comp) = self.made.borrow_mut().take() else {
            return;
        };
        let ms = self.started.elapsed().as_millis() as u64;
        let mut laps = Laps::new();
        let made = self.ready(comp, &mut laps);
        // Every call of `ready` goes into the WebView2 library on this thread: which of them
        // took how long (`files` kept the thread 97 to 433 ms at the first page after Windows
        // started, until the library was read ahead: `settings_host::read_library_ahead`).
        tracing::debug!(
            plugin = %self.plugin.id,
            fence = %self.fence,
            total_ms = laps.total(),
            steps = %laps.text(),
            "web plugin: page set up, step by step"
        );
        match made {
            Ok(()) => {
                tracing::info!(plugin = %self.plugin.id, fence = %self.fence, ms, version = self.version, background = self.plugin.background, "web plugin: page loading");
            }
            Err(e) => {
                tracing::warn!(plugin = %self.plugin.id, error = %e, "web plugin: browser setup failed");
                self.not_made();
            }
        }
    }

    /// The browser gave no page (it ended meanwhile): the app makes the page anew or has the
    /// fence show why, as after a failure of a running page (`App::web_page_failed`).
    fn not_made(&self) {
        let page = self.me.clone();
        self.queue.push(Command::WebPageFailed {
            page,
            failure: Failure::BrowserExited,
        });
    }

    fn ready(&self, comp: CompositionController, laps: &mut Laps) -> windows_core::Result<()> {
        let controller = comp.controller()?;
        let webview = controller.webview()?;
        laps.lap("controller");
        comp.set_root_visual_target((&self.visual.as_raw()).into())?;
        laps.lap("visual");
        // The fence gives the scale with the bounds (`set_bounds`).
        controller.set_should_detect_monitor_scale_changes(false)?;
        laps.lap("scale mode");
        if let Ok(s) = webview.settings() {
            let _ = s.set_default_context_menus_enabled(false);
            let _ = s.set_status_bar_enabled(false);
            let _ = s.set_zoom_control_enabled(false);
            let _ = s.set_browser_accelerator_keys_enabled(false);
            let _ = s.set_default_script_dialogs_enabled(false);
            let _ = s.set_host_objects_allowed(false);
            let debug = cfg!(debug_assertions)
                && pecofence_core::brand::var("PECOFENCE_WEBVIEW_ARGS").is_ok();
            let _ = s.set_dev_tools_enabled(debug);
        }
        laps.lap("settings");
        // prefers-color-scheme follows what the fence draws (the profile is the plugin's own).
        if let Ok(profile) = webview.profile() {
            let _ = profile.set_preferred_color_scheme(scheme(self.dark.get()));
        }
        laps.lap("profile");
        let id = self.plugin.id.clone();
        let origin = self.plugin.origin();
        let mut events = Vec::new();
        // The plugin's files, each with the fixed CSP.
        {
            let (plugin, origin, files) = (self.plugin.clone(), origin.clone(), self.files.clone());
            let post = self.post.clone();
            // WebRTC (`webrtc`): its connections go to peers nobody knows ahead, which the
            // allowlist would refuse.
            let allow = (!plugin.asks.webrtc).then(|| plugin.allowlist());
            events.push(
                webview.on_web_resource_requested(&format!("{origin}*"), move |req| {
                    let uri = req.uri();
                    let path = uri
                        .strip_prefix(&origin)?
                        .split(['?', '#'])
                        .next()
                        .unwrap_or("");
                    let path = if path.is_empty() { "index.html" } else { path };
                    // A file of a picked folder the page was given an address for.
                    let file = files.borrow().get(path).map(Path::to_path_buf);
                    if let Some(file) = file {
                        let range = req
                            .headers()
                            .into_iter()
                            .find(|(n, _)| n.eq_ignore_ascii_case("range"))
                            .map(|(_, v)| v);
                        let served = pecofence_core::web_files::serve(&file, range.as_deref());
                        tracing::debug!(
                            path,
                            range = range.as_deref().unwrap_or("none"),
                            status = served.status,
                            bytes = served.length,
                            "web plugin: a file of a picked folder"
                        );
                        let kind = pecofence_core::web_files::type_of_path(&file)
                            .unwrap_or("application/octet-stream");
                        // The browser takes the first answer's length for the file's (the address
                        // is not http): a request that runs to the end of the file gets all of
                        // it, read from the file as the browser takes it (`Body::File`).
                        let length = served.length.to_string();
                        let response = match served.body {
                            Body::Bytes(bytes) => WebResourceResponse::new(bytes),
                            Body::File { start } => match file_stream::open(&file, start) {
                                // SAFETY: a stream `open` just made, which the response owns.
                                Some(stream) => unsafe {
                                    WebResourceResponse::new(Vec::new()).stream(stream)
                                },
                                None => WebResourceResponse::new(Vec::new()),
                            },
                        };
                        let mut response = response
                            .status(served.status, served.reason)
                            .content_type(kind)
                            .header("Content-Length", &length)
                            .header("Accept-Ranges", "bytes")
                            .header("Cache-Control", "no-cache")
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Content-Security-Policy", &plugin.csp(&Default::default()));
                        if let Some(range) = &served.content_range {
                            response = response.header("Content-Range", range);
                        }
                        return Some(match &allow {
                            Some(allow) => response.header("Connection-Allowlist", allow),
                            None => response,
                        });
                    }
                    let plain = path.split('/').all(|p| {
                        !p.is_empty() && p != "." && p != ".." && !p.contains(['\\', ':', '%'])
                    });
                    let (path, dir) = (path.to_string(), plugin.dir.clone());
                    let read = {
                        let path = path.clone();
                        let read = move || crate::app::local_plugin::read_asset(&dir, &path).ok();
                        move || plain.then(read).flatten()
                    };
                    let (plugin, allow, asked) = (plugin.clone(), allow.clone(), Instant::now());
                    let answer = move |body: Option<Vec<u8>>| {
                        let (path, read_ms) = (path.as_str(), asked.elapsed().as_millis() as u64);
                        tracing::debug!(
                            path,
                            found = body.is_some(),
                            read_ms,
                            "web plugin: file asked for"
                        );
                        let inline = match &body {
                            Some(b) if mime(path).starts_with("text/html") => {
                                pecofence_core::page_csp::inline_code(&String::from_utf8_lossy(b))
                            }
                            _ => pecofence_core::page_csp::InlineCode::default(),
                        };
                        let response = match body {
                            Some(b) => WebResourceResponse::new(b).content_type(mime(path)),
                            None => WebResourceResponse::new(Vec::new()).status(404, "Not Found"),
                        };
                        // nosniff: a file runs as a script only when it is one (a picture that
                        // is also valid JavaScript does not).
                        let response = response
                            .header("Content-Security-Policy", &plugin.csp(&inline))
                            .header("X-Content-Type-Options", "nosniff");
                        match &allow {
                            Some(allow) => response.header("Connection-Allowlist", allow),
                            None => response,
                        }
                    };
                    // The file is read on a thread of its own and the request waits for it
                    // (WebView2's deferral): Windows can keep the file's open waiting (an
                    // antivirus reads a file that was just written, a disk is busy), and read
                    // here every fence stood that long (1,005 ms at a page's first file on a
                    // new test PC, 0.5.6 and earlier). The answer is given on this thread
                    // (`file_read`).
                    let Ok(later) = req.later() else {
                        return Some(answer(read()));
                    };
                    let id = FILE_WAITS.with_borrow_mut(|(last, waits)| {
                        *last += 1;
                        let answer = move |body| drop(later.respond(answer(body)));
                        waits.insert(*last, Box::new(answer) as FileAnswer);
                        *last
                    });
                    let post = post.clone();
                    std::thread::spawn(move || {
                        let body = read();
                        post(Box::new(move || file_read(id, body)));
                    });
                    None
                })?,
            );
        }
        laps.lap("files");
        // `streams` opens every http and https address to the page's media elements. One of this
        // computer or the local network is answered here, before the browser connects: WebView2
        // would ask about it in the fence with a prompt of its own, which the manifest cannot
        // answer (it is no PermissionRequested).
        if self.plugin.asks.streams {
            let id = id.clone();
            events.push(webview.on_web_resource_requested("http*", move |req| {
                let uri = req.uri();
                let web = uri.starts_with("http://") || uri.starts_with("https://");
                if !web || pecofence_core::plugins::stream_reaches(&uri) {
                    return None;
                }
                tracing::info!(plugin = %id, uri = %short(&uri), "web plugin: an address of this computer or the local network refused");
                Some(WebResourceResponse::new(Vec::new()).status(403, "Forbidden"))
            })?);
        }
        laps.lap("streams");
        {
            let (id, origin, page, queue) = (
                id.clone(),
                origin.clone(),
                self.me.clone(),
                self.queue.clone(),
            );
            let first = Cell::new(true);
            events.push(webview.on_navigation_starting(move |args| {
                let uri = args.uri();
                if !uri.starts_with(&origin) {
                    let _ = args.set_cancel(true);
                    tracing::info!(plugin = %id, uri = %short(&uri), "web plugin: navigation to another site refused");
                } else if !first.replace(false) {
                    // `location.reload()` or another page of its own: a new page there, so it
                    // gets what `pf` says now and its calls count alone.
                    let _ = args.set_cancel(true);
                    tracing::info!(plugin = %id, uri = %short(&uri), "web plugin: the page loads anew, made again");
                    let page = page.clone();
                    queue.push(Command::WebPageReload { page, uri });
                }
            })?);
        }
        laps.lap("navigation");
        {
            let id = id.clone();
            events.push(webview.on_new_window_requested(move |args| {
                let _ = args.set_handled(true);
                tracing::info!(plugin = %id, uri = %short(&args.uri()), "web plugin: new window refused");
            })?);
        }
        laps.lap("new window");
        {
            let (id, asks) = (id.clone(), self.plugin.asks);
            events.push(webview.on_permission_requested(move |args| {
                let kind = args.kind();
                let allowed = match kind {
                    PermissionKind::Camera => asks.camera,
                    PermissionKind::Microphone => asks.microphone,
                    PermissionKind::Geolocation => asks.location,
                    PermissionKind::Notifications => asks.notify,
                    _ => false,
                };
                // The manifest answers each request: a decision kept in the plugin's profile
                // would answer for a manifest that says otherwise (an update, a version back).
                let _ = args.set_saves_in_profile(false);
                let state = if allowed { PermissionState::Allow } else { PermissionState::Deny };
                let _ = args.set_state(state);
                if allowed {
                    tracing::info!(plugin = %id, ?kind, "web plugin: permission allowed, the manifest declares it");
                } else {
                    tracing::info!(plugin = %id, ?kind, "web plugin: permission refused");
                }
            })?);
        }
        laps.lap("permission");
        // L1: the screen picker shows only for a plugin with `screen`; for any other page the
        // capture is cancelled before it shows (0.5.0 let every page open it).
        {
            let (id, screen) = (id.clone(), self.plugin.asks.screen);
            match webview.on_screen_capture_starting(move |args| {
                if !screen {
                    let _ = args.set_cancel(true);
                    tracing::info!(plugin = %id, "web plugin: screen capture refused, not declared");
                } else {
                    tracing::info!(plugin = %id, "web plugin: screen capture, the picker shows");
                }
            }) {
                Ok(e) => events.push(e),
                Err(e) => {
                    tracing::warn!(plugin = %self.plugin.id, error = %e, "web plugin: no screen capture event, the page is not shown");
                    return Err(e);
                }
            }
        }
        laps.lap("screen capture");
        // Web notifications: PecoFence's corner card (`notify`), never Windows' own.
        {
            let (id, fence, queue, notify) = (
                id.clone(),
                self.fence,
                self.queue.clone(),
                self.plugin.asks.notify,
            );
            match webview.on_notification_received(move |args| {
                let _ = args.set_handled(true);
                if !notify {
                    return tracing::info!(plugin = %id, "web plugin: notification dropped, no notify");
                }
                let (title, body) = args.title_and_body();
                let _ = args.report_shown();
                tracing::info!(plugin = %id, %fence, "web plugin: notification shown as PecoFence's card");
                queue.push(Command::WebNotification { fence, title, body });
            }) {
                Ok(e) => events.push(e),
                Err(e) => tracing::warn!(plugin = %self.plugin.id, error = %e, "web plugin: no notification event, notifications stay refused"),
            }
        }
        laps.lap("notification");
        {
            let id = id.clone();
            events.push(webview.on_download_starting(move |args| {
                let _ = args.set_cancel(true);
                tracing::info!(plugin = %id, "web plugin: download refused");
            })?);
        }
        laps.lap("download");
        // `pf.*`: only the plugin's own main frame is heard; the app answers.
        {
            let (id, origin, page, queue) = (
                id.clone(),
                origin.clone(),
                self.me.clone(),
                self.queue.clone(),
            );
            events.push(webview.on_web_message_received(move |args| {
                let source = args.source();
                if !source.starts_with(&origin) {
                    tracing::info!(plugin = %id, uri = %short(&source), "web plugin: message from another page ignored");
                    return;
                }
                let json = args.web_message_as_json();
                if json.len() > pecofence_plugin_host::MAX_POST {
                    tracing::info!(plugin = %id, bytes = json.len(), "web plugin: a message over 1 MB ignored");
                    return;
                }
                let m: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let call = m["call"].as_str().unwrap_or("").to_string();
                let args = m.get("args").cloned().unwrap_or_else(|| serde_json::json!([]));
                let id = m.get("id").cloned().unwrap_or_default();
                let page = page.clone();
                queue.push(Command::WebCall { page, id, call, args });
            })?);
        }
        laps.lap("message");
        // A crashed or hung page: the app makes it anew, or shows why (`App::web_page_failed`).
        {
            let (id, fence, page, queue) =
                (id.clone(), self.fence, self.me.clone(), self.queue.clone());
            events.push(webview.on_process_failed(move |args| {
                let kind = args.kind();
                let failure = match kind {
                    ProcessFailedKind::BrowserProcessExited => Failure::BrowserExited,
                    ProcessFailedKind::RenderProcessExited => Failure::PageExited,
                    ProcessFailedKind::RenderProcessUnresponsive => Failure::PageHung,
                    _ => {
                        // WebView2 starts a GPU or utility process again by itself.
                        return tracing::info!(plugin = %id, %fence, ?kind, "web plugin: a helper process failed, the page goes on");
                    }
                };
                tracing::warn!(plugin = %id, %fence, ?kind, "web plugin: the page failed");
                let page = page.clone();
                queue.push(Command::WebPageFailed { page, failure });
            })?);
        }
        laps.lap("process failed");
        // What the page drags out passes the allow-list of a row's drag, or does not start
        // (runtime 144 and later; on an older one the bridge stops every drag in the page).
        // Debug builds: `PECOFENCE_TEST_OLD_WEBVIEW` stands in for an older runtime.
        let old = cfg!(debug_assertions)
            && pecofence_core::brand::var("PECOFENCE_TEST_OLD_WEBVIEW").is_ok();
        let drags = if old {
            Err(windows_core::Error::empty())
        } else {
            let (id, origin, page) = (id.clone(), origin.clone(), self.me.clone());
            let hosts = [&self.plugin.network[..], &self.plugin.links[..]].concat();
            comp.on_drag_starting(move |args| {
                let page = page.upgrade();
                let why = page_drag_refusal(args, &hosts, &origin);
                if let Some(page) = &page {
                    let data = if why.is_none() { args.data().ok() } else { None };
                    *page.drag_data.borrow_mut() = data;
                }
                let Some(why) = why else {
                    return;
                };
                tracing::info!(plugin = %id, why, "web plugin: the drag out of the page is refused");
                // Should WebView2 not take the refusal, the drag goes on: no other drag starts in
                // this page from now on.
                if let Err(e) = args.set_handled(true) {
                    tracing::warn!(plugin = %id, error = %e, "web plugin: WebView2 did not take the refusal of a drag; the page drags nothing out from now on");
                    let live = page.as_ref().and_then(|p| p.live.try_borrow().ok());
                    let stop = live.as_ref().and_then(|l| l.as_ref()).map(|l| {
                        l.webview.execute_script(NO_DRAGS, |_| {})
                    });
                    tracing::info!(plugin = %id, stopped = stop.is_some_and(|r| r.is_ok()), "web plugin: drags in the page stopped");
                }
            })
        };
        let drags = match drags {
            Ok(r) => {
                events.push(r);
                true
            }
            Err(e) => {
                tracing::info!(plugin = %id, version = self.version, error = %e, "web plugin: this WebView2 cannot check a drag out of the page, the page drags nothing out");
                false
            }
        };
        laps.lap("drag");
        // The browser takes no drop itself: the fence hands the page what it declared (`drop`).
        let _ = controller.set_allow_external_drop(false);
        laps.lap("external drop");
        {
            let hwnd = self.hwnd;
            let comp2 = comp.clone();
            events.push(comp.on_cursor_changed(move || {
                if pointer_in_client(hwnd) {
                    window::set_cursor_handle(comp2.cursor());
                }
            })?);
        }
        laps.lap("cursor");
        // The page is asked for once WebView2 says that the bridge script is registered, and
        // nothing waits for that here: a wait that read messages went on for ever when the
        // fence was deleted during it (the browser closed, no answer came), and it took the
        // WM_QUIT of the exit for itself, so PecoFence did not end (a fence deleted 0.15 to
        // 0.35 s after it was made).
        let script = bridge_script(&origin, &self.init, drags, self.plugin.asks.webrtc);
        let (me, page) = (self.me.clone(), webview.clone());
        let at = (self.at.clone()).unwrap_or_else(|| format!("{origin}index.html"));
        webview.add_script_to_execute_on_document_created_async(&script, move |added| {
            if let (Some(web), Err(e)) = (me.upgrade(), added.and_then(|_| page.navigate(&at))) {
                tracing::warn!(plugin = %web.plugin.id, error = %e, "web plugin: page not asked for");
            }
        })?;
        laps.lap("bridge script");
        let (x, y, w, h, scale) = self.bounds.get();
        controller.set_rasterization_scale(scale)?;
        laps.lap("scale");
        controller.set_bounds(x, y, x + w, y + h)?;
        laps.lap("bounds");
        controller.set_visible(true)?;
        laps.lap("visible");
        if self.shown.get() {
            self.look_for_browser_window();
        } else {
            // The browser got ready while its page is hidden (its tab is not the one shown, or
            // the fence rolled up meanwhile). It draws, as a page hidden later does, so that
            // it is there in the frame its fence shows it; it goes to low memory now and is
            // suspended when its 30 s are over (the timer comes at once and goes on for the
            // time that is left). `set_shown` looks for the browser's window when it shows.
            let background = self.plugin.background;
            if !background {
                let _ = webview.set_memory_usage_target_level(MemoryUsageTargetLevel::Low);
                window::set_timer(self.hwnd, TIMER_WEB_SUSPEND, 0);
            }
            tracing::info!(plugin = %self.plugin.id, fence = %self.fence, background, "web plugin: the browser got ready while its page is hidden (background: it runs on as it is; else low memory now, suspended when it has been hidden 30 s)");
        }
        laps.lap("browser window");
        *self.live.borrow_mut() = Some(Live {
            comp,
            controller,
            webview,
            _events: events,
        });
        Ok(())
    }

    /// The page's place in the fence window's client area (px) at the fence's `scale`.
    pub fn set_bounds(&self, x: i32, y: i32, w: i32, h: i32, scale: f64) {
        let old = self.bounds.replace((x, y, w.max(1), h.max(1), scale));
        if old == self.bounds.get() {
            return;
        }
        if let Some(live) = self.live.borrow().as_ref() {
            if old.4 != scale {
                tracing::debug!(plugin = %self.plugin.id, scale, "web plugin: page scale follows the fence");
                let _ = live.controller.set_rasterization_scale(scale);
            }
            let _ = live.controller.set_bounds(x, y, x + w.max(1), y + h.max(1));
        }
        let dips = ((f64::from(w) / scale) as i32, (f64::from(h) / scale) as i32);
        if self.told.replace(dips) != dips {
            let size = serde_json::json!({ "width": dips.0, "height": dips.1 });
            self.event("resize", &size);
        }
    }

    /// Event `name` for the page (`pf.on(name)`), when it is there.
    pub fn event(&self, name: &str, data: &serde_json::Value) {
        if let Some(live) = self.live.borrow().as_ref() {
            let m = serde_json::json!({ "event": name, "data": data });
            let ok = live
                .webview
                .post_web_message_as_json(&m.to_string())
                .is_ok();
            tracing::debug!(plugin = %self.plugin.id, fence = %self.fence, name, ok, "web plugin: event to the page");
        }
    }

    /// A method call is on its way to a hidden page: it goes on if it was suspended, and is
    /// suspended again 30 s after the call's time.
    pub fn wake_for(&self, call: Duration) {
        if self.runs() {
            return;
        }
        if let Some(live) = self.live.borrow().as_ref() {
            let _ = live.webview.resume();
        }
        self.hidden_at.set(Some(Instant::now() + call));
        window::set_timer(self.hwnd, TIMER_WEB_SUSPEND, SUSPEND_AFTER_MS);
        tracing::debug!(plugin = %self.plugin.id, fence = %self.fence, "web plugin: a hidden page goes on for a method call");
    }

    pub fn post_method(&self, msg: serde_json::Value) -> bool {
        if !self.methods_ready.get() {
            return false;
        }
        self.live.borrow().as_ref().is_some_and(|live| {
            live.webview
                .post_web_message_as_json(&msg.to_string())
                .is_ok()
        })
    }

    /// The answer to the page's call `id`: its Promise resolves or rejects.
    pub fn reply(&self, id: &serde_json::Value, result: Result<serde_json::Value, String>) {
        let ok = result.is_ok();
        let m = match result {
            Ok(v) => serde_json::json!({ "id": id, "result": v }),
            Err(e) => serde_json::json!({ "id": id, "error": e }),
        };
        if let Some(live) = self.live.borrow().as_ref() {
            let _ = live.webview.post_web_message_as_json(&m.to_string());
        }
        tracing::debug!(plugin = %self.plugin.id, fence = %self.fence, ok, "web plugin: pf call answered");
    }

    /// A mouse button went down in the page within the last second (`pf.open`, the menu): true
    /// once, the press is used up.
    pub fn take_press(&self) -> bool {
        (self.pressed.take()).is_some_and(|t| t.elapsed() < PRESS_GRACE)
    }

    /// The fence's text changed between light and dark (`redraw_content`): `prefers-color-scheme`
    /// and `pf.theme` follow.
    pub fn set_theme(&self, dark: bool) {
        if self.dark.replace(dark) == dark {
            return;
        }
        if let Some(live) = self.live.borrow().as_ref()
            && let Ok(profile) = live.webview.profile()
        {
            let _ = profile.set_preferred_color_scheme(scheme(dark));
        }
        tracing::info!(plugin = %self.plugin.id, fence = %self.fence, dark, "web plugin: the page follows the theme");
        self.event(
            "theme",
            &serde_json::json!(pecofence_core::plugins::theme(dark)),
        );
    }

    /// A mouse message of the fence window: sent on to the page when it is over the page (or a
    /// button went down there). True when the page took it.
    pub fn mouse(&self, message: u32, wparam: usize, lparam: isize) -> bool {
        let live = self.live.borrow();
        let Some(live) = live.as_ref() else {
            return false;
        };
        let (mut px, mut py) = (msg::lo_i16(lparam), msg::hi_i16(lparam));
        if message == WM_MOUSEWHEEL || message == WM_MOUSEHWHEEL {
            let p = window::screen_to_client(self.hwnd, pecofence_platform::POINT { x: px, y: py });
            (px, py) = (p.x, p.y);
        }
        let (x, y, ..) = self.bounds.get();
        let over = self.shown.get() && self.over_page(px, py);
        if message == WM_MOUSELEAVE || (!over && !self.captured.get()) {
            if self.inside.replace(false) {
                let _ = live.comp.send_mouse_input(WM_MOUSELEAVE, 0, 0, 0, 0);
            }
            return false;
        }
        self.inside.set(true);
        let data = match message {
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => (wparam >> 16) as u16 as i16 as i32 as u32,
            0x020B..=0x020D => ((wparam >> 16) & 0xFFFF) as u32,
            _ => 0,
        };
        // A button went down (WM_LBUTTONDOWN, ...): the page keeps the mouse until all are up.
        let down = matches!(message, 0x0201 | 0x0204 | 0x0207 | 0x020B);
        let up = matches!(message, 0x0202 | 0x0205 | 0x0208 | 0x020C);
        if down {
            self.pressed.set(Some(Instant::now()));
        }
        if down && !self.captured.replace(true) {
            window::set_capture(self.hwnd);
        }
        if up && wparam & MK_BUTTONS == 0 && self.captured.replace(false) {
            window::release_capture();
        }
        let keys = (wparam & 0xFFFF) as u32;
        let sent = live
            .comp
            .send_mouse_input(message, keys, data, px - x, py - y);
        if message != 0x0200 {
            tracing::debug!(
                message,
                x = px - x,
                y = py - y,
                ok = sent.is_ok(),
                "web plugin: mouse to the page"
            );
        }
        true
    }

    /// Whether the drag of `data` is one this page started (and PecoFence let start).
    pub fn started_drag(&self, data: &windows_core::IUnknown) -> bool {
        let identity = |u: &windows_core::IUnknown| {
            windows_core::Interface::cast::<windows_core::IUnknown>(u)
                .map(|u| windows_core::Interface::as_raw(&u))
                .ok()
        };
        let own = self.drag_data.borrow();
        own.as_ref()
            .and_then(identity)
            .is_some_and(|o| Some(o) == identity(data))
    }

    /// The page's own drag at screen point (`sx`, `sy`): over the page the page gets it (its
    /// drag and drop inside it works as in a browser), elsewhere on the fence it is told the
    /// drag left. `keys`: the key state and the effects the source allows. The effect the page
    /// takes (`DROPEFFECT_*`).
    pub fn page_drag(
        &self,
        step: DragStep,
        data: &windows_core::IUnknown,
        keys: (u32, u32),
        sx: i32,
        sy: i32,
    ) -> u32 {
        let live = self.live.borrow();
        let Some(live) = live.as_ref() else {
            return 0;
        };
        let p = window::screen_to_client(self.hwnd, pecofence_platform::POINT { x: sx, y: sy });
        let (x, y, ..) = self.bounds.get();
        let over = self.shown.get() && self.over_page(p.x, p.y) && step != DragStep::Leave;
        let (px, py) = (p.x - x, p.y - y);
        let inside = self.drag_inside.get();
        // Dropped: the drag is over. One that left the fence may come back, so it stays the
        // page's own until then (or the page's next drag, or the page goes).
        if step == DragStep::Drop {
            self.drag_data.borrow_mut().take();
        }
        // WebView2 takes a forwarded drag only while it allows external drops; the rest of the
        // time it allows none (the fence hands the page what it declared).
        let comp = &live.comp;
        let mut sent = Ok(0);
        if !over {
            self.drag_inside.set(false);
            if inside {
                sent = comp.drag(DragStep::Leave as u8, None, keys, px, py);
            }
        } else if !inside {
            let _ = live.controller.set_allow_external_drop(true);
            self.drag_inside.set(true);
            sent = comp.drag(DragStep::Enter as u8, Some(data), keys, px, py);
        } else if step == DragStep::Over {
            sent = comp.drag(DragStep::Over as u8, None, keys, px, py);
        }
        if over && step == DragStep::Drop {
            self.drag_inside.set(false);
            sent = comp.drag(DragStep::Drop as u8, Some(data), keys, px, py);
        }
        if !self.drag_inside.get() {
            let _ = live.controller.set_allow_external_drop(false);
        }
        if step != DragStep::Over {
            tracing::debug!(plugin = %self.plugin.id, ?step, over, effect = ?sent, "web plugin: the page's own drag over its page");
        }
        sent.unwrap_or(0)
    }

    /// Point (`px`, `py`) of the fence window's client area is over the page.
    fn over_page(&self, px: i32, py: i32) -> bool {
        let (x, y, w, h, _) = self.bounds.get();
        px >= x && py >= y && px < x + w && py < y + h
    }

    /// Starts `TIMER_WEB_INPUT`: at most 40 looks, 100 ms apart (`pass_mouse_through`).
    fn look_for_browser_window(&self) {
        self.input_tries.set(40);
        window::set_timer(self.hwnd, TIMER_WEB_INPUT, 100);
    }

    /// `TIMER_WEB_INPUT`. The browser lays a window of its own over the page (a top-level
    /// layered window, no activation): it would take the mouse that visual hosting has the
    /// fence send on (`mouse`), so the fence's resize edges, the keyboard hand-over and the wheel
    /// did not work. It gets WS_EX_TRANSPARENT: the mouse goes through it to the fence. Looked
    /// for every 100 ms until it is there (at most 4 s after the page loads or shows again). The
    /// log names the WebView2 version each time, so a runtime that works another way shows.
    pub fn pass_mouse_through(&self) {
        const WS_EX_TRANSPARENT: u32 = 0x20;
        const WS_EX_LAYERED: u32 = 0x8_0000;
        let pid = self
            .live
            .borrow()
            .as_ref()
            .map(|l| l.webview.browser_process_id());
        let (x, y, w, h, _) = self.bounds.get();
        let origin = window::client_to_screen(self.hwnd, pecofence_platform::POINT { x, y });
        let over = pecofence_platform::desktop::windows_of_class("Chrome_WidgetWin_1")
            .into_iter()
            .find(|&win| {
                let r = window::window_rect(win);
                Some(pecofence_platform::desktop::window_pid(win)) == pid
                    && (r.left, r.top, r.right - r.left, r.bottom - r.top)
                        == (origin.x, origin.y, w, h)
            });
        let tries = self.input_tries.get().saturating_sub(1);
        self.input_tries.set(tries);
        if let Some(win) = over {
            let ex = pecofence_platform::desktop::ex_style(win);
            if ex & WS_EX_LAYERED != 0 && ex & WS_EX_TRANSPARENT == 0 {
                // On a thread of its own: the call has the browser's thread change the style
                // and waits for it. With a browser that was slow to answer it kept the fences
                // that long (0.41 to 0.49 s in 4 of 16 starts of a web plugin fence whose
                // browser was held 0.5 s).
                let (win, plugin, version) =
                    (win.0 as usize, self.plugin.id.clone(), self.version.clone());
                let style = move || {
                    let started = Instant::now();
                    pecofence_platform::desktop::set_ex_style(
                        HWND(win as *mut _),
                        ex | WS_EX_TRANSPARENT,
                    );
                    let ms = started.elapsed().as_millis() as u64;
                    tracing::info!(%plugin, ex, version, ms, "web plugin: the mouse goes through the browser's window to the fence");
                };
                let worker = std::thread::Builder::new().name("web-page-style".into());
                if let Err(e) = worker.spawn(style) {
                    tracing::warn!(error = %e, "web plugin: no thread for the style of the browser's window; the mouse over the page goes to the browser");
                }
            }
        } else if tries == 0 && self.shown.get() {
            tracing::info!(plugin = %self.plugin.id, version = self.version, "web plugin: no browser window over the page found, the fence gets the mouse as it is");
        }
        if over.is_some() || tries == 0 {
            window::kill_timer(self.hwnd, TIMER_WEB_INPUT);
        }
    }

    /// The fence window moved: the browser places its windows (popups, the input method's) anew.
    pub fn parent_moved(&self) {
        if let Some(live) = self.live.borrow().as_ref() {
            let _ = live.controller.notify_parent_window_position_changed();
        }
    }

    /// The capture went elsewhere (a menu, another window).
    pub fn capture_lost(&self) {
        self.captured.set(false);
    }

    /// WM_SETCURSOR: the page's cursor when the pointer is over it.
    pub fn set_cursor(&self) -> bool {
        let p = window::screen_to_client(self.hwnd, window::cursor_pos());
        let over = self.over_page(p.x, p.y);
        let live = self.live.borrow();
        match live.as_ref() {
            Some(live) if over && self.shown.get() => {
                window::set_cursor_handle(live.comp.cursor());
                true
            }
            _ => false,
        }
    }

    /// A press in the page: the keyboard and the input method go to it. The fence already has the
    /// foreground (`focus_session`); the page gives the keyboard back when the user clicks
    /// anywhere else, as any window does.
    pub fn focus(&self) {
        if let Some(live) = self.live.borrow().as_ref() {
            let ok = live
                .controller
                .move_focus(MoveFocusReason::Programmatic)
                .is_ok();
            tracing::debug!(plugin = %self.plugin.id, ok, "web plugin: the page has the keyboard");
        }
    }

    /// The page shows, or runs on hidden (`background`): the media session and the programs are
    /// read for it, and it hears of them.
    pub fn runs(&self) -> bool {
        self.shown.get() || self.plugin.background
    }

    /// The fence shows its page: where the pointer and the focus are is told only then.
    pub fn shows(&self) -> bool {
        self.shown.get()
    }

    /// The fence shows its page (false: rolled up, hidden with the desktop). A hidden page goes to
    /// low memory at once; 30 s later it stops drawing and is suspended (`suspend`). It keeps
    /// drawing until then: a fence expanded again within 30 s shows its page in the same frame as
    /// its glass (an invisible browser needs a frame to draw again).
    pub fn set_shown(&self, shown: bool) {
        if self.shown.replace(shown) == shown {
            return;
        }
        self.hidden_at.set((!shown).then(Instant::now));
        self.event(
            if shown { "show" } else { "hide" },
            &serde_json::Value::Null,
        );
        // The media session and the programs are read for it while it runs (`App::sync_media`).
        self.queue.push(Command::ToolShownChanged);
        if !shown && self.plugin.background {
            // A background plugin's page goes on as it is (music keeps playing).
            return tracing::info!(plugin = %self.plugin.id, fence = %self.fence, "web plugin: page hidden, runs on in the background");
        }
        if let Some(live) = self.live.borrow().as_ref() {
            let level = if shown {
                let _ = live.controller.set_visible(true);
                let _ = live.webview.resume();
                MemoryUsageTargetLevel::Normal
            } else {
                MemoryUsageTargetLevel::Low
            };
            let _ = live.webview.set_memory_usage_target_level(level);
        }
        if shown {
            // The suspend timer is left as it is: another page of the window may wait for it,
            // and one that finds no page due ends by itself.
            self.look_for_browser_window();
        } else {
            // The window's one timer: where another hidden page waited for it, that page is
            // suspended this much later, and the timer then goes on for the time each has left.
            window::set_timer(self.hwnd, TIMER_WEB_SUSPEND, SUSPEND_AFTER_MS);
        }
        tracing::info!(plugin = %self.plugin.id, fence = %self.fence, shown, "web plugin: page shown or hidden");
    }

    /// The fence got covered / uncovered by another program's maximised window. The page keeps
    /// its clock ticking but pauses its visual effects while covered, so uncovering shows the
    /// right time at once with no catch-up jump. Only the transition is sent.
    pub fn set_occluded(&self, occluded: bool) {
        // A page that is not there yet is told nothing, and what it was not told is not kept:
        // the next look tells it.
        if self.live.borrow().is_none() || self.occluded.replace(occluded) == occluded {
            return;
        }
        self.event("occluded", &serde_json::json!({ "occluded": occluded }));
        tracing::info!(plugin = %self.plugin.id, fence = %self.fence, occluded, "web plugin: page occlusion changed");
    }

    /// `TIMER_WEB_SUSPEND`, asked of every page of the window: a page that has been hidden for
    /// 30 s stops drawing and is suspended, once. Returns how long a hidden page still has
    /// until then, for the timer's next round; None for a page that shows, runs on in the
    /// background, is suspended already, or has no browser yet (`ready` starts the timer for
    /// that one).
    pub fn suspend_if_due(&self) -> Option<Duration> {
        let hidden_at = self.hidden_at.get()?;
        if self.shown.get() || self.plugin.background {
            return None;
        }
        let after = Duration::from_millis(SUSPEND_AFTER_MS.into());
        let hidden = hidden_at.elapsed();
        if hidden < after {
            return Some(after - hidden);
        }
        let live = self.live.borrow();
        let live = live.as_ref()?;
        self.hidden_at.set(None);
        // WebView2 suspends only an invisible browser.
        let _ = live.controller.set_visible(false);
        let id = self.plugin.id.clone();
        let asked = live.webview.try_suspend(move |r| {
            tracing::info!(plugin = %id, suspended = ?r, "web plugin: hidden page suspended");
        });
        if let Err(e) = asked {
            tracing::warn!(plugin = %self.plugin.id, error = %e, "web plugin: suspend refused");
        }
        None
    }
}

impl Drop for WebFence {
    fn drop(&mut self) {
        if let Some(live) = self.live.get_mut().take() {
            let _ = live.controller.close();
            tracing::info!(plugin = %self.plugin.id, fence = %self.fence, "web plugin: page closed");
        }
        // After the close: the browser's watch is there while the close waits.
        pecofence_platform::hangwatch::browser_page(false);
    }
}

fn scheme(dark: bool) -> PreferredColorScheme {
    if dark {
        PreferredColorScheme::Dark
    } else {
        PreferredColorScheme::Light
    }
}

/// No WebRTC without `webrtc`: it reaches hosts the CSP does not list. Connection-Allowlist
/// blocks it in the browser (WebView2 152 and later); removing it here covers older runtimes. The
/// script runs in every frame, blank ones too.
const NO_WEBRTC: &str = r#"for (const k of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCRtpSender", "RTCRtpReceiver", "RTCIceTransport"]) delete window[k];"#;

/// `pf` for the page, made before its own scripts run (scripts the host adds are not subject
/// to the page's CSP). Every call goes to the app as `{id, call, args}` and comes back as
/// `{id, result}` or `{id, error}`; events come as `{event, data}`. A right-click the page does
/// not take (`preventDefault` on `contextmenu`) asks for the fence's menu; a navigation to another
/// site is cancelled in the page and told to the app (`navigate`, for the log).
fn bridge_script(origin: &str, init: &serde_json::Value, drags: bool, webrtc: bool) -> String {
    let origin = origin.trim_end_matches('/');
    let no_webrtc = if webrtc { "" } else { NO_WEBRTC };
    // A WebView2 that cannot check a drag out of the page (`on_drag_starting`): none starts.
    let no_drags = if drags { "" } else { NO_DRAGS };
    format!(
        r#"(() => {{
  {no_webrtc}
  // No File System Access (the browser has it off too, `--disable-blink-features`): a file picked
  // or dropped there would be read or written without `folders`.
  for (const k of ["showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker"]) delete window[k];
  if (window.DataTransferItem) delete DataTransferItem.prototype.getAsFileSystemHandle;
  {no_drags}
  if (location.origin !== "{origin}" || window.top !== window || !window.chrome || !chrome.webview) return;
  const wv = chrome.webview, waiting = new Map(), handlers = {{}}, state = {init};
  // Ids start anywhere: an answer meant for the page before a reload finds nothing waiting.
  let n = Math.floor(Math.random() * 1e9), errors = 0;
  // An error nobody caught: the first three count as main.js's do after an update.
  const failed = () => {{ if (++errors <= 3) wv.postMessage({{ call: "errored", args: [] }}); }};
  addEventListener("error", failed);
  addEventListener("unhandledrejection", failed);
  // Esc the page has no use for (no `preventDefault`) ends the Peek it is shown in.
  addEventListener("keydown", e => {{
    if (e.key === "Escape" && !e.repeat && !e.isComposing)
      setTimeout(() => {{ if (!e.defaultPrevented) wv.postMessage({{ call: "escaped", args: [] }}); }});
  }}, true);
  const answerHost = (id, answer) => {{
    const msg = {{call: "methods.reply", id, args: answer}};
    if (new TextEncoder().encode(JSON.stringify(msg)).length > {max}) return false;
    wv.postMessage(msg);
    return true;
  }};
  const methods = ({method_registry})(answerHost);
  const now = performance.now.bind(performance);
  addEventListener("DOMContentLoaded", () => wv.postMessage({{call:"methods.ready"}}), {{once:true}});
  wv.addEventListener("message", e => {{
    const m = e.data;
    if (m && m.methodOffer) {{
      wv.postMessage({{call:"methods.take", id:m.methodOffer, args:now()}});
      return;
    }}
    if (m && m.methodCall) {{
      if (now() - m.since >= m.remaining)
        wv.postMessage({{call:"methods.reply", id:m.methodCall, args:'{{"status":"expired"}}'}});
      else if (m.name === "@settings") data.dispatch(m.methodCall, m.args.key);
      else methods.dispatch(m.methodCall, m.name, m.args);
      return;
    }}
    if (m && m.event) {{
      if (m.event === "settings" || m.event === "theme" || m.event === "lang") state[m.event] = m.data;
      if (m.event === "resize") Object.assign(state.fence, m.data);
      for (const fn of handlers[m.event] || []) try {{ fn(m.data); }} catch (err) {{ console.error(err); failed(); }}
      return;
    }}
    const w = m && waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    if ("error" in m) w[1](new Error(m.error)); else w[0](m.result);
  }});
  // A message over 1 MB is refused here: PecoFence drops it unanswered (as JSON in UTF-8, as it
  // measures).
  const call = (name, args) => new Promise((ok, fail) => {{
    const id = ++n, m = {{ id, call: name, args }};
    if (new TextEncoder().encode(JSON.stringify(m)).length > {max}) throw new RangeError(`pf.${{name}}: a message to PecoFence is at most 1 MB`);
    waiting.set(id, [ok, fail]);
    wv.postMessage(m);
  }});
  const pf = {{
    methods: methods.api,
    on(name, fn) {{ (handlers[name] = handlers[name] || []).push(fn); }},
    post: data => call("post", [data === undefined ? null : data]),
  }};
  for (const name of "{calls}".split(" ")) {{
    const [a, b] = name.split("."), f = (...args) => call(name, args);
    if (b) (pf[a] = pf[a] || {{}})[b] = f; else pf[a] = f;
  }}
  const data = ({data_bridge})(call, handlers, answerHost);
  Object.assign(pf.data, data.pictures);
  for (const k of Object.keys(pf)) if (typeof pf[k] === "object") Object.freeze(pf[k]);
  for (const k of ["lang", "theme", "settings", "fence"]) Object.defineProperty(pf, k, {{ get: () => state[k], enumerable: true }});
  Object.defineProperty(window, "pf", {{ value: Object.freeze(pf) }});
  addEventListener("contextmenu", e => setTimeout(() => {{ if (!e.defaultPrevented) wv.postMessage({{ call: "menu", args: [] }}); }}));
  // A link or a script that leads to another site or protocol stops here and the page stays:
  // the browser would block it (Connection-Allowlist) and show its error page in place of this one.
  navigation.addEventListener("navigate", e => {{
    if (!e.cancelable || new URL(e.destination.url).origin === location.origin) return;
    e.preventDefault();
    wv.postMessage({{ call: "navigate", args: [e.destination.url] }});
  }});
}})();"#,
        calls = CALLS,
        method_registry = pecofence_plugin_host::METHOD_REGISTRY,
        data_bridge = pecofence_plugin_host::DATA_BRIDGE,
        max = pecofence_plugin_host::MAX_POST,
        no_drags = no_drags,
    )
}

/// Stops every drag in a page (for a WebView2 that cannot check them).
const NO_DRAGS: &str = "addEventListener(\"dragstart\", e => e.preventDefault(), true);";

/// [`drag_refusal`] of what the drag `args` carries (logged).
fn page_drag_refusal(
    args: &windows_webview::DragStarting,
    hosts: &[String],
    origin: &str,
) -> Option<String> {
    use pecofence_platform::dragdrop as dd;
    let data = args
        .data()
        .and_then(|d| windows_core::Interface::cast::<dd::IDataObject>(&d));
    let data = match data {
        Ok(data) => data,
        Err(e) => return Some(format!("no data ({e})")),
    };
    let formats = dd::format_names(&data);
    let files = dd::file_group_descriptor_names(&data);
    let link = (formats
        .iter()
        .any(|f| f.starts_with("UniformResourceLocator")))
    .then(|| dd::inet_url_text(&data).unwrap_or_default());
    let why = drag_refusal(&formats, link.as_deref(), &files, hosts, origin);
    let shown = link.as_deref().map(short);
    tracing::info!(?formats, ?files, link = shown, refused = why, at = ?args.position(), "web plugin: a drag out of the page");
    why
}

/// Why a drag the page started may not leave it, if it may not: the allow-list of a plugin row's
/// drag (plan v6 change 2). No file of the computer (`CF_HDROP`, a file name, shell items: a
/// page has none of its own, and a download link would write any kind of file); a link (`link`,
/// read from `UniformResourceLocatorW`)
/// only to an http or https host of `hosts`, or to the page's own `origin` with a picture of it;
/// the files the page makes (`files`, a picture dragged) only of the data types, and the
/// link's own Internet Shortcut. Text and HTML go.
fn drag_refusal(
    formats: &[String],
    link: Option<&str>,
    files: &[String],
    hosts: &[String],
    origin: &str,
) -> Option<String> {
    const COMPUTER: [&str; 5] = [
        "#15",
        "FileName",
        "FileNameW",
        "Shell IDList Array",
        "Shell Object Offsets",
    ];
    if let Some(f) = formats.iter().find(|f| COMPUTER.contains(&f.as_str())) {
        return Some(format!("it carries files of the computer ({f})"));
    }
    let data = |n: &String| pecofence_core::folder_write::is_data_file(n);
    let pictures = !files.is_empty() && files.iter().all(data);
    let own = link.is_some_and(|l| l.starts_with(origin)) && pictures;
    let address = link.and_then(pecofence_core::web_address::WebAddress::parse);
    let listed = |h: &str| hosts.iter().any(|x| x.eq_ignore_ascii_case(h));
    match (link, &address) {
        (Some(_), _) if own => {}
        (Some(l), None) => return Some(format!("a link of another kind ({})", short(l))),
        (Some(_), Some(a)) if !listed(&a.host) => {
            return Some(format!("a link to {}, not in links or network", a.host));
        }
        _ => {}
    }
    let shortcut = |n: &String| address.is_some() && n.to_ascii_lowercase().ends_with(".url");
    let other = files.iter().find(|n| !data(n) && !shortcut(n));
    other.map(|n| {
        format!(
            "a file {n} of another type than .txt .md .json .csv .log .ics .png .jpg .gif .webp"
        )
    })
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// An address for the log: no query, at most 80 characters.
pub(crate) fn short(uri: &str) -> String {
    uri.split('?')
        .next()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect()
}

fn pointer_in_client(hwnd: HWND) -> bool {
    let p = window::screen_to_client(hwnd, window::cursor_pos());
    let (w, h) = window::client_size_of(hwnd);
    p.x >= 0 && p.y >= 0 && p.x < w && p.y < h
}

/// The profiles of uninstalled plugins that were in use then, deleted before WebView2 starts.
const LEFT_PROFILES: &str = "profiles-to-delete.txt";

/// Uninstall (`App::uninstall_plugin`): the plugin's WebView2 profile, its cookies and storage,
/// goes with it. A browser that still runs may hold its files: what is left is deleted before the
/// next browser starts (`delete_left_profiles`).
pub fn delete_profile(id: &str) {
    let data = crate::settings_host::user_data_folder();
    match std::fs::remove_dir_all(profile_dir(&data, id)) {
        Ok(()) => tracing::info!(plugin = id, "web plugin: profile deleted"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::info!(plugin = id, "web plugin: no profile to delete")
        }
        Err(e) => {
            use std::io::Write;
            let list = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(data.join(LEFT_PROFILES));
            let kept = list.and_then(|mut f| writeln!(f, "{id}")).is_ok();
            tracing::info!(plugin = id, error = %e, kept, "web plugin: profile in use, deleted before the browser starts next");
        }
    }
}

/// A plugin installed again (`App::switch_plugin`): the deletion its uninstall left for the next
/// start is tried now, and is no longer left, so the next start keeps the new install's data.
pub fn keep_profile(id: &str) {
    let data = crate::settings_host::user_data_folder();
    let list = data.join(LEFT_PROFILES);
    let Ok(text) = std::fs::read_to_string(&list) else {
        return;
    };
    if !text.lines().any(|l| l == id) {
        return;
    }
    let gone = gone_or_missing(&data, id);
    let rest: String = text
        .lines()
        .filter(|l| *l != id)
        .map(|l| format!("{l}\n"))
        .collect();
    let kept = if rest.is_empty() {
        std::fs::remove_file(&list)
    } else {
        std::fs::write(&list, rest)
    };
    tracing::info!(
        plugin = id,
        gone,
        list_ok = kept.is_ok(),
        "web plugin: installed again, its left profile is no longer deleted at the next start"
    );
}

/// Before the browser starts (`WebEnvironment::create_async`): the profiles `delete_profile` left.
pub fn delete_left_profiles(data: &Path) {
    let list = data.join(LEFT_PROFILES);
    let Ok(text) = std::fs::read_to_string(&list) else {
        return;
    };
    let mut remaining = String::new();
    for id in text
        .lines()
        .filter(|id| pecofence_core::plugins::valid_id(id))
    {
        let gone = gone_or_missing(data, id);
        if !gone {
            remaining.push_str(id);
            remaining.push('\n');
        }
        tracing::info!(
            plugin = id,
            ok = gone,
            "web plugin: profile left at the uninstall deleted"
        );
    }
    if remaining.is_empty() {
        let _ = std::fs::remove_file(&list);
    } else {
        let _ = std::fs::write(&list, remaining);
    }
}

fn gone_or_missing(data: &Path, id: &str) -> bool {
    match std::fs::remove_dir_all(profile_dir(data, id)) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Where WebView2 keeps the profile `plugin-<id>` in the user data folder `data`.
fn profile_dir(data: &Path, id: &str) -> PathBuf {
    data.join("EBWebView")
        .join(format!("WV2Profile_plugin-{id}"))
}

#[cfg(test)]
mod tests {
    use super::{Asks, Plugin, drag_refusal};

    fn plugin(streams: bool) -> Plugin {
        Plugin {
            profile: "test".into(),
            id: "demo".into(),
            dir: Default::default(),
            network: vec!["api.example.com".into()],
            links: vec![],
            background: false,
            clipboard_read: false,
            media: false,
            apps: false,
            pointer: false,
            focus: false,
            mediakeys: false,
            asks: Asks {
                streams,
                ..Asks::default()
            },
        }
    }

    #[test]
    fn a_locked_uninstalled_profile_is_retried_without_touching_the_reinstall() {
        use std::fs;
        use std::os::windows::fs::OpenOptionsExt;
        let old = uuid::Uuid::new_v4().to_string();
        let new = uuid::Uuid::new_v4().to_string();
        let root = std::env::temp_dir().join(format!("pf-profiles-{old}"));
        let before = super::profile_dir(&root, &old);
        let after = super::profile_dir(&root, &new);
        fs::create_dir_all(&before).unwrap();
        fs::create_dir_all(&after).unwrap();
        let list = root.join(super::LEFT_PROFILES);
        fs::write(&list, format!("{old}\n")).unwrap();
        let cookies = before.join("Cookies");
        fs::write(&cookies, b"old").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&cookies)
            .unwrap();
        super::delete_left_profiles(&root);
        assert_eq!(fs::read_to_string(&list).unwrap().trim(), old);
        assert!(after.exists());
        drop(held);
        super::delete_left_profiles(&root);
        assert!(!before.exists() && !list.exists() && after.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn streams_let_media_elements_reach_any_address_and_nothing_else() {
        let inline = Default::default();
        let (without, with) = (plugin(false), plugin(true));
        let (a, b) = (without.csp(&inline), with.csp(&inline));
        assert!(a.contains("media-src 'self' data: blob:;"), "{a}");
        assert!(
            b.contains("media-src 'self' data: blob: https: http:;"),
            "{b}"
        );
        // A script's own requests stay the plugin's hosts either way.
        let connect = "connect-src 'self' https://api.example.com wss://api.example.com;";
        assert!(a.contains(connect) && b.contains(connect), "{a} {b}");
        assert_eq!(
            without.allowlist(),
            "(response-origin \"https://api.example.com/*\"); redirects=allow"
        );
        assert_eq!(
            with.allowlist(),
            "(response-origin \"https://api.example.com/*\" \"https://*:*/*\" \"http://*:*/*\"); redirects=allow"
        );
    }

    #[test]
    fn a_wildcard_host_is_listed_as_written_by_the_csp_and_the_allowlist() {
        let mut p = plugin(false);
        p.network = vec!["archive.org".into(), "*.archive.org".into()];
        let csp = p.csp(&Default::default());
        let connect = "connect-src 'self' https://archive.org wss://archive.org https://*.archive.org wss://*.archive.org;";
        assert!(csp.contains(connect), "{csp}");
        assert_eq!(
            p.allowlist(),
            "(response-origin \"https://archive.org/*\" \"https://*.archive.org/*\"); redirects=allow"
        );
    }

    #[test]
    fn a_drag_out_of_a_page_carries_only_what_a_row_may() {
        let f = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let hosts = f(&["example.com"]);
        let origin = "pecofence-plugin://demo/";
        let refused = |formats: &[&str], link: Option<&str>, files: &[&str]| {
            drag_refusal(&f(formats), link, &f(files), &hosts, origin)
        };
        // Text, and a link to a listed host with its Internet Shortcut.
        assert_eq!(refused(&["#13", "HTML Format"], None, &[]), None);
        let link = Some("https://example.com/a");
        assert_eq!(
            refused(&["UniformResourceLocatorW", "#13"], link, &["A.url"]),
            None
        );
        // A picture of the page with its own address goes; that address alone does not.
        let own = Some("pecofence-plugin://demo/a.png");
        assert_eq!(refused(&["UniformResourceLocatorW"], own, &["a.png"]), None);
        assert!(refused(&["UniformResourceLocatorW"], own, &[]).is_some());
        assert!(
            refused(
                &["UniformResourceLocatorW"],
                Some("file:///C:/a.png"),
                &["a.png"]
            )
            .is_some()
        );
        assert!(
            refused(
                &["UniformResourceLocatorW"],
                Some("https://other.org/"),
                &[]
            )
            .is_some()
        );
        // Files of the computer, a file of another type, a shortcut without a link.
        assert!(refused(&["#15"], None, &[]).is_some());
        assert!(refused(&["FileNameW"], None, &[]).is_some());
        assert!(refused(&[], None, &["run.hta"]).is_some());
        assert!(refused(&[], None, &["a.url"]).is_some());
        assert!(refused(&[], link, &["a.png", "b.lnk"]).is_some());
    }
}
