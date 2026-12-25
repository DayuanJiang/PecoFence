//! Live wallpapers (Wallpaper Engine, Lively, ...) hide the Windows wallpaper behind their
//! player window, so the backdrops show captures of that window instead (feedback #24). A
//! capture is a still picture: Liquid Glass frosts it (see `MonitorRecipe::show_live`), and it
//! is taken again for a new window, after a wallpaper signal, when the desktop comes to the
//! front, and once a minute while a fence on that monitor can be seen. With 动态壁纸实时渲染
//! on, and where Windows.Graphics.Capture reads the wallpaper's window, Liquid Glass shows its
//! frames as they come instead (`tick_live_streams`); the captures stay what the fences show
//! whenever no frame does.

use super::visuals::{MonitorRecipe, backdrop_signature, monitor_recipes, unreadable_monitors};
use super::*;
use crate::commands::WM_APP_LIVE_WALLPAPER;
use pecofence_platform::{live_capture, live_wallpaper};

/// A visible fence's backdrop catches up with the live wallpaper this often.
pub(super) const LIVE_REFRESH: Duration = Duration::from_secs(60);
/// The desktop came to the front: no new capture if the last one is this recent.
pub(super) const LIVE_FRONT_REFRESH: Duration = Duration::from_secs(2);
/// A new window (every window after a wallpaper signal) is captured again at every check (at
/// most every `LIVE_SETTLE_REFRESH`) for this long: a player that just started can show a black
/// or half-loaded picture for seconds.
const LIVE_SETTLE: Duration = Duration::from_secs(15);
const LIVE_SETTLE_REFRESH: Duration = Duration::from_secs(3);
/// Switching to another wallpaper, a player can close a moment before the next one shows: a
/// monitor goes back to the Windows wallpaper once its window is missing this long.
const LIVE_GONE_AFTER: Duration = Duration::from_secs(2);
/// A capture whose result has not come back after this is given up (see
/// `capture_live_wallpapers`).
const LIVE_CAPTURE_GIVE_UP: Duration = Duration::from_secs(30);
/// Captures are kept this many times smaller than the monitor: Fluent builds its backdrop at
/// that size, and frosted glass shows no more detail.
const CAPTURE_DOWNSCALE: u32 = 4;
/// Wallpaper Engine's clone mode shows one monitor's wallpaper on the others in windows of this
/// class, through a DWM thumbnail of the window it copies (feedback #55).
const CLONE_CLASS: &str = "WPECloneView";
/// A settled window whose captures came back empty this many times in a row draws nothing
/// PrintWindow can read.
const BLIND_AFTER: u32 = 3;

impl LiveWallpaper {
    /// The class of the window that shows it (`WPEDesktopDX11Window`), for feedback reports.
    pub(super) fn class(&self) -> String {
        desktop::class_name(HWND(self.hwnd as *mut core::ffi::c_void))
    }
}

/// The live wallpaper covering one monitor.
#[derive(Clone)]
pub(super) struct LiveWallpaper {
    /// The monitor as the wallpaper snapshot lists it (virtual-screen pixels).
    pub(super) monitor: RECT,
    hwnd: isize,
    /// When `hwnd` first covered the monitor, or a wallpaper signal came: it settles from then
    /// (see `LIVE_SETTLE`).
    since: Instant,
    /// Since when no window covers the monitor.
    missing: Option<Instant>,
    /// The last good capture of the monitor; until one works its backdrop shows the Windows
    /// wallpaper. A new window keeps the previous window's capture until its own.
    pub(super) image: Option<Arc<Image>>,
    /// The window and time of the last capture attempt.
    attempted: Option<(isize, Instant)>,
    /// The window whose empty capture was logged (once per window).
    reported: Option<isize>,
    /// Empty captures of `hwnd` in a row once it settled.
    empty: u32,
    /// `hwnd` cannot be captured (no redirection bitmap, or `BLIND_AFTER` empty captures): the
    /// backdrop shows a neutral colour, not an old capture or the Windows wallpaper under it.
    pub(super) blind: bool,
    /// A real-time stream reads `hwnd`'s picture (`tick_live_streams`): once the window was
    /// captured the way 0.5.1 does, which decides what the fences show whenever no frame
    /// does, its captures wait.
    pub(super) realtime: bool,
}

/// A real-time capture of one live wallpaper window, on the renderer's device. The window is
/// the player's or the top-level window it is in, so the players of several monitors can
/// share one.
pub(super) struct LiveStream {
    /// The window read, and its rectangle when the session started.
    window: isize,
    rect: RECT,
    /// The session. None while it is closed because nothing showed its frames for long: the
    /// newest frame stays, for the moment a fence shows again.
    capturer: Option<live_capture::GpuCapturer>,
    /// The newest frame and its running number (`App::live_serial`). A picture that stands
    /// still brings no new one, and this one stays.
    frame: Option<live_capture::GpuFrame>,
    serial: u64,
    /// When the session started, whether it has given a frame, and when the newest came.
    started: Instant,
    fresh: bool,
    last_frame: Instant,
    /// Since when no fence shows its frames.
    unseen: Option<Instant>,
    /// Rows of the picture for the text colours over it, and when they were last asked for.
    sample: Option<Rc<Image>>,
    sampled: Instant,
}

/// The session of a stream no fence has shown this long is closed (its textures are as big
/// as its window); the next fence to show starts a new one, and shows the last frame until
/// that one's first. Shorter breaks keep it.
const LIVE_UNSEEN_CLOSE: Duration = Duration::from_secs(10);
/// Windows presents a session's first frame at once, also of a picture that stands still: a
/// session without one after this long is closed and tried again later (`retry_wait`).
const LIVE_FIRST_FRAME: Duration = Duration::from_secs(2);
/// The text colours over the picture follow it this often.
const LIVE_SAMPLE_EVERY: Duration = Duration::from_millis(500);
/// `TIMER_LIVE_FRAME` slows down to `LIVE_STILL_MS` when no frame came for this long (a paused
/// player, a picture without motion), and to `LIVE_UNSEEN_MS` while no fence shows a frame.
/// A fence that draws meanwhile brings the next tick at once (`wake_live_streams`).
const LIVE_STILL_AFTER: Duration = Duration::from_secs(1);
const LIVE_STILL_MS: u32 = 100;
const LIVE_UNSEEN_MS: u32 = 250;
/// Which windows cover a monitor is looked up this often at most (`App::covered_monitors`).
const LIVE_COVER_EVERY: Duration = Duration::from_millis(200);
/// What keeps a stream closed is looked up again this often while it stays closed, and told
/// when it is another thing than before (a game that covered, then what covers after it).
const LIVE_KEPT_CLOSED_EVERY: Duration = Duration::from_secs(5);

/// The control window's timer that looks again at what covers the web plugin pages
/// (`App::sync_web_occlusion`), while a fence shows one. A change of the front window is
/// not the only way a fence gets covered or shows again: the window in front is maximised or
/// put back by its title, or dragged away, the fence itself is moved, a Peek brings the
/// fences to the front after the front window changed. A page told "covered" while it shows
/// stood still for the user until the next change of the front window (measured on a test
/// box in each of these ways, 2026-12-14).
pub(super) const TIMER_WEB_COVER: usize = 138;
const WEB_COVER_EVERY_MS: u32 = 1000;

/// Why the streams stand still (bits): the session is locked, the display is off (Windows
/// goes on composing the desktop then and a session goes on giving frames, so the sessions
/// are closed for that time), or the displays are changing (nothing is drawn and no session
/// starts until they are stable, as for the wallpaper check: feedback #59).
static SCREEN_AWAY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub(super) const AWAY_LOCKED: u8 = 1;
pub(super) const AWAY_DARK: u8 = 2;
pub(super) const AWAY_SETTLING: u8 = 4;
/// The timer is slow or waits for a fence: a fence that draws starts it at once.
static LIVE_WAKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The session was locked or unlocked, the display went off or on, the displays began to
/// change or are stable again (`why`: one of the bits).
pub(super) fn screen_away(why: u8, away: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = SCREEN_AWAY.load(Relaxed);
    let now = if away { before | why } else { before & !why };
    if now != before {
        SCREEN_AWAY.store(now, Relaxed);
        tracing::info!(
            session_locked = now & AWAY_LOCKED != 0,
            display_off = now & AWAY_DARK != 0,
            displays_changing = now & AWAY_SETTLING != 0,
            "who can see the screen changed; live wallpaper streams follow"
        );
    }
}

/// Nobody sees the screen: the session is locked or the display is off.
fn nobody_sees() -> bool {
    SCREEN_AWAY.load(std::sync::atomic::Ordering::Relaxed) & (AWAY_LOCKED | AWAY_DARK) != 0
}

/// A fence drew something (the draw hook; the draws of live frames do not count): whether
/// the stream timer should tick at once. Shown again, a Peek, the plate of a fully
/// transparent fence under the pointer: each begins with a draw.
pub(super) fn wake_live_streams() -> bool {
    LIVE_WAKE.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// What a tick does with a stream whose session is open.
#[derive(Clone, Copy, Debug, PartialEq)]
enum StreamStep {
    /// Hand its newest frame to the fences, if one came.
    Take,
    /// No fence shows its frames right now: they are taken at the slow pace and kept.
    Rest,
    /// Close the session and keep the last frame; a new session starts when a fence shows.
    Sleep,
    /// Close the session, it gave no frame: try again later.
    Later,
    /// Forget the stream: its window is gone or has another size.
    Drop,
}

/// `wanted`: its window is still a live wallpaper's and as big as when the session started.
/// `seen`: a fence shows its frames; `near`: a fence is in sight that draws no plate right
/// now (a fully transparent one) and may any moment; `unseen`: for how long no fence has
/// shown a frame. `waiting`: how long the session has run without a first frame, counted
/// after this tick has looked for one (None once one came). How long ago the newest frame
/// came plays no part: no new frame is what a picture that stands still gives.
fn stream_step(
    wanted: bool,
    seen: bool,
    near: bool,
    unseen: Duration,
    waiting: Option<Duration>,
) -> StreamStep {
    match waiting {
        _ if !wanted => StreamStep::Drop,
        Some(_) if !seen => StreamStep::Sleep,
        Some(waiting) if waiting >= LIVE_FIRST_FRAME => StreamStep::Later,
        _ if seen => StreamStep::Take,
        _ if near || unseen < LIVE_UNSEEN_CLOSE => StreamStep::Rest,
        _ => StreamStep::Sleep,
    }
}

/// Whether Windows is asked for a session of a live wallpaper window now. `known`: it has
/// given this window a session before (a window is asked once, seen or not: the card and the
/// settings page say which it is; after that only when a fence shows). `refused`: Windows
/// does not hand the window out, which no later try changes. `open`: a session runs.
/// `there`: the window still exists. `retry_in`: how long a start that failed, or a session
/// that gave no frame, still waits.
fn ask_now(
    seen: bool,
    known: bool,
    refused: bool,
    open: bool,
    there: bool,
    retry_in: Option<Duration>,
) -> bool {
    there && !refused && !open && (seen || !known) && retry_in.is_none_or(|wait| wait.is_zero())
}

/// How long the next try waits after `failures` in a row (a session that could not start, or
/// gave no first frame): 5 seconds, then twice as long each time, 5 minutes at most.
fn retry_wait(failures: u32) -> Duration {
    Duration::from_secs((5u64 << failures.clamp(1, 7).saturating_sub(1)).min(300))
}

/// How long `TIMER_LIVE_FRAME` waits for its next tick, in ms. `quiet`: how long ago the
/// newest frame of a stream that a fence shows came (None: no fence shows one). `pending`: a
/// live wallpaper window is there that Windows has not refused, so a stream starts once a
/// fence shows. None: the timer stops until the wallpaper window, the setting, the look or the
/// graphics device changes.
fn tick_wait(fps: u32, quiet: Option<Duration>, pending: bool) -> Option<u32> {
    match quiet {
        Some(quiet) if quiet < LIVE_STILL_AFTER => Some((1000 / fps.max(1)).max(1)),
        Some(_) => Some(LIVE_STILL_MS),
        None if pending => Some(LIVE_UNSEEN_MS),
        None => None,
    }
}

/// The windows Windows.Graphics.Capture refused stay refused for as long as they are a live
/// wallpaper's: only another window is asked again.
fn keep_refusals(refused: &mut Vec<isize>, live: &[LiveWallpaper]) {
    refused.retain(|hwnd| live.iter().any(|l| l.hwnd == *hwnd));
}

/// What the worker hands back: per monitor the recipe (with its new capture), the window when
/// that capture worked, and the backdrop image built from it; then the windows whose capture
/// came back empty, why, and whether the window a clone copies stood in.
type Built = (
    Vec<(MonitorRecipe, Option<isize>, Image)>,
    Vec<(isize, &'static str, bool)>,
);

/// Captures running on a worker thread, with every monitor's backdrop built from them there:
/// the Windows wallpaper of a monitor without a live one is decoded off the UI thread too.
pub(super) struct LiveCapture {
    /// The backdrops shown and `BackdropCache::generation` when it started: a rebuild since
    /// (theme, wallpaper, monitors) makes its set stale.
    shown: Option<String>,
    generation: u64,
    snapshot: wallpaper::WallpaperSnapshot,
    file_signature: String,
    started: Instant,
    result: Arc<Mutex<Option<std::result::Result<Built, String>>>>,
    thread: std::thread::JoinHandle<()>,
}

/// The window's rectangle and opaque pixels, `CAPTURE_DOWNSCALE` times smaller (see
/// `live_wallpaper::capture`), or why there are none.
fn capture(hwnd: HWND) -> std::result::Result<(RECT, Image), &'static str> {
    let (rect, mut image) = live_wallpaper::capture(hwnd, |bgra, width, height| {
        Image::downscale_pixels(bgra, width, height, CAPTURE_DOWNSCALE)
    })?;
    let mut drawn = false;
    for px in image.bgra.as_chunks_mut::<4>().0 {
        drawn |= px[..3] != [0, 0, 0];
        px[3] = 255;
    }
    if drawn {
        Ok((rect, image))
    } else {
        Err("all black")
    }
}

/// The window a Wallpaper Engine clone copies: a live wallpaper window of the same program that
/// is no clone itself. A DWM thumbnail in a window inside the desktop can be left out of its
/// PrintWindow, so the clone itself comes back black.
fn clone_source(clone: HWND) -> Option<HWND> {
    if desktop::class_name(clone) != CLONE_CLASS {
        return None;
    }
    let pid = desktop::window_pid(clone);
    live_wallpaper::windows()
        .into_iter()
        .map(|(hwnd, _)| hwnd)
        .find(|&h| desktop::window_pid(h) == pid && desktop::class_name(h) != CLONE_CLASS)
}

/// `monitor`'s part of a capture of the window at `window`.
fn monitor_part(window: RECT, shot: &Image, monitor: RECT) -> Image {
    let d = CAPTURE_DOWNSCALE as i32;
    shot.crop(
        (monitor.left - window.left) / d,
        (monitor.top - window.top) / d,
        (monitor.right - monitor.left + d - 1) / d,
        (monitor.bottom - monitor.top + d - 1) / d,
    )
}

/// On the worker: captures each monitor's target window (once per window, which may span
/// monitors) and builds every monitor's backdrop image. A capture that failed or came back
/// black leaves the recipe's previous capture, except for a Wallpaper Engine clone: the whole
/// picture of the window it copies stands in, stretched over its monitor as the clone shows it.
fn capture_and_build(work: Vec<(MonitorRecipe, Option<isize>)>) -> Result<Built> {
    // Per window: its rectangle (none for a clone's stand-in) and picture.
    let mut shots: Vec<(isize, Option<(Option<RECT>, Image)>)> = Vec::new();
    let mut empty = Vec::new();
    let mut built = Vec::new();
    for (mut recipe, target) in work {
        let mut captured = None;
        if let Some(hwnd) = target {
            if !shots.iter().any(|(h, _)| *h == hwnd) {
                let window = HWND(hwnd as *mut core::ffi::c_void);
                let shot = match capture(window) {
                    Ok((rect, image)) => Some((Some(rect), image)),
                    Err(reason) => {
                        let copied = clone_source(window).map(capture);
                        // A clone of a window PrintWindow cannot read is as blind as it.
                        let reason = match copied {
                            Some(Err(live_wallpaper::NOT_REDIRECTED)) => {
                                live_wallpaper::NOT_REDIRECTED
                            }
                            _ => reason,
                        };
                        let copied = copied.and_then(|copied| copied.ok());
                        empty.push((hwnd, reason, copied.is_some()));
                        copied.map(|(_, image)| (None, image))
                    }
                };
                shots.push((hwnd, shot));
            }
            let shot = shots.iter().find(|(h, _)| *h == hwnd);
            if let Some((_, Some((window, image)))) = shot {
                let part = match window {
                    Some(window) => monitor_part(*window, image, recipe.rect()),
                    None => image.clone(),
                };
                recipe.show_live(Arc::new(part));
                captured = Some(hwnd);
            }
        }
        let image = recipe.build_image()?;
        built.push((recipe, captured, image));
    }
    Ok((built, empty))
}

/// What the card and the settings page say about the live wallpaper under Liquid Glass fences.
pub(super) struct LiveNote {
    /// Its picture cannot be read (the fences are see-through panes); else they show a frosted
    /// capture, or with `realtime` the picture as it plays.
    pub(super) unreadable: bool,
    pub(super) realtime: bool,
    /// 动态壁纸实时渲染 is on and no stream runs because Windows does not let this program
    /// leave the screenshot border out (the Store edition, after a No to Windows' question).
    pub(super) border_stays: bool,
    /// 动态壁纸实时渲染 is switched off and would work for this wallpaper: the settings line
    /// says so, for the user to find the switch.
    pub(super) offer: bool,
    /// The player as a user knows it (None: not one of the known ones).
    pub(super) player: Option<&'static str>,
    /// What `notices.json` remembers the player by: that name, else its program file, else
    /// its window class.
    pub(super) key: String,
    monitor: RECT,
}

/// The player's name as a user knows it, from its window class and program file. Wallpaper
/// Engine: its two program files and its `WPE...` window classes. Lively plays videos in mpv
/// and web pages in players of its own, all started from its folder (`Lively Wallpaper`, the
/// Store package's `...LivelyWallpaper_...`): that folder, or one of its own program files
/// (`Lively.exe`, `Lively.Player.CefSharp.exe` and the like, 1.x's `livelywpf.exe`). Anything
/// else has no name: another program called `wallpaper...`, a Windows user called lively.
fn player_name(class: &str, exe: Option<&Path>) -> Option<&'static str> {
    let exe = exe.map(|p| p.to_string_lossy().to_ascii_lowercase());
    let mut parts = exe.as_deref().unwrap_or_default().rsplit('\\');
    let file = parts.next().unwrap_or_default();
    let lively_folder =
        |part: &str| part.contains("livelywallpaper") || part.contains("lively wallpaper");
    if class.starts_with("WPE") || matches!(file, "wallpaper32.exe" | "wallpaper64.exe") {
        Some("Wallpaper Engine")
    } else if matches!(file, "lively.exe" | "livelywpf.exe")
        || file.starts_with("lively.player")
        || lively_folder(file)
        || parts.any(lively_folder)
    {
        Some("Lively Wallpaper")
    } else {
        None
    }
}

/// A fence with this opacity setting (`AppearanceOverride::opacity`, None: 默认) shows the
/// see-through pane over a live wallpaper that cannot be read: not the fence arranged like the
/// desktop (it has no plate), not a fully transparent one (no plate until the pointer is over
/// it), not a 更厚实 one (its plate stays opaque: `material_opacity`).
fn shows_pane(opacity: Option<f32>, desktop_arranged: bool) -> bool {
    let opacity = opacity.unwrap_or(1.0);
    !desktop_arranged && opacity > 0.0 && opacity <= 1.0
}

/// Why the live wallpaper card no longer says what the user sees (None: it still does): the
/// look is not Liquid Glass, no player is left (one that is missing for a moment,
/// `LIVE_GONE_AFTER`, still counts), or no monitor's live wallpaper is `unreadable` any more
/// (`App::live_unreadable`).
fn live_card_outdated(liquid_glass: bool, players: bool, unreadable: bool) -> Option<&'static str> {
    if !liquid_glass {
        Some("the look is Fluent")
    } else if !players {
        Some("the player ended")
    } else if !unreadable {
        Some("the wallpaper can be read")
    } else {
        None
    }
}

/// The foreground window's rectangle when it belongs to another program than Explorer and this
/// one. The fences sit under other programs' windows: it hides the fences inside it, and a
/// maximized or full-screen window every fence on its monitor.
fn foreground_rect() -> Option<RECT> {
    let root = desktop::root_ancestor(desktop::foreground_window());
    let pid = desktop::window_pid(root);
    let other = !root.0.is_null()
        && pid != std::process::id()
        && pid != desktop::window_pid(desktop::shell_window());
    other.then(|| window::window_rect(root))
}

/// What `monitor`'s backdrops make of a live wallpaper, for `status`'s `liveWallpapers` (see
/// `LiveWallpaperDto`).
fn live_wallpaper_state(live: &[LiveWallpaper], monitor: RECT) -> &'static str {
    match live.iter().find(|l| l.monitor == monitor) {
        None => "none",
        Some(l) if l.image.is_some() => "captured",
        Some(l) if l.blind => "notCapturable",
        Some(_) => "pending",
    }
}

impl App {
    /// `status.get`'s `liveWallpapers`: one entry per connected monitor.
    pub(super) fn live_wallpaper_dtos(&self) -> Vec<pecofence_ipc::LiveWallpaperDto> {
        self.state
            .work_areas
            .iter()
            .map(|w| {
                let monitor = RECT {
                    left: w.mon_left,
                    top: w.mon_top,
                    right: w.mon_right,
                    bottom: w.mon_bottom,
                };
                // A wallpaper a real-time stream can read counts as captured, also while its
                // stream rests because no fence shows: the settings page says the same.
                let streamed = (self.live.iter())
                    .any(|l| l.monitor == monitor && self.live_streamable(l.hwnd));
                let state = if streamed {
                    "captured"
                } else {
                    live_wallpaper_state(&self.live, monitor)
                };
                pecofence_ipc::LiveWallpaperDto {
                    monitor: w.device_path.clone(),
                    state: state.to_string(),
                }
            })
            .collect()
    }

    /// The live wallpaper the Liquid Glass fences are over: one whose picture cannot be read
    /// first, else one they show a frosted capture of. None in Fluent, which has its plate
    /// either way, and for a player whose window is gone (its monitor keeps its backdrop for
    /// `LIVE_GONE_AFTER`: there is nobody to name).
    pub(super) fn live_wallpaper_note(&self) -> Option<LiveNote> {
        if !self.ctx.theme.borrow().liquid_glass {
            return None;
        }
        let mut here = self.live.iter().filter(|l| l.missing.is_none());
        let live = (here.clone().find(|l| self.live_unreadable(l)))
            .or_else(|| here.find(|l| l.image.is_some() || self.live_streamable(l.hwnd)))?;
        let hwnd = HWND(live.hwnd as *mut core::ffi::c_void);
        let class = desktop::class_name(hwnd);
        let exe = pecofence_platform::process::image_path(desktop::window_pid(hwnd));
        let player = player_name(&class, exe.as_deref());
        let file = exe.as_deref().and_then(|p| p.file_name());
        let key = match (player, file) {
            (Some(name), _) => name.to_string(),
            (None, Some(file)) => file.to_string_lossy().to_ascii_lowercase(),
            (None, None) => class.clone(),
        };
        // The settings page's line points to the switch where it would work. With the switch
        // off that line is all Windows.Graphics.Capture is asked for: only while the page is
        // open and a graphics card draws the fences (0.5.2 asked at every start, which ended
        // the program on Windows 10, feedback #265). Asked once per window: Windows' answer
        // for a window does not change.
        let offer = self.settings.is_some()
            && !self.state.config.settings.live_wallpaper.realtime
            && !self.ctx.stack.software()
            && match self.live_offer.get() {
                Some((asked, offered)) if asked == live.hwnd => offered,
                _ => {
                    let asked = live_capture::asked_here();
                    let offered = asked && live_capture::offered(hwnd);
                    tracing::info!(
                        %class,
                        asked,
                        offered,
                        "real-time live wallpaper: whether Windows hands the player's window out, for the settings page's line"
                    );
                    self.live_offer.set(Some((live.hwnd, offered)));
                    offered
                }
            };
        Some(LiveNote {
            unreadable: self.live_unreadable(live),
            realtime: self.live_streamable(live.hwnd),
            border_stays: self.live_realtime_wanted() && live_capture::border_stays(),
            offer,
            player,
            key,
            monitor: live.monitor,
        })
    }

    /// After a wallpaper check or a capture: the settings page's line under 主题风格 follows
    /// the live wallpaper's state, and the card that says why is offered.
    pub(super) fn tell_live_wallpaper(&mut self) {
        let note = self.live_wallpaper_note();
        let now =
            (note.as_ref()).map(|n| (n.unreadable, n.realtime, n.offer, n.player, n.border_stays));
        if now != self.live_told_page {
            tracing::debug!(
                ?now,
                "live wallpaper under Liquid Glass changed; the settings page follows"
            );
            self.live_told_page = now;
            self.push_settings_state();
        }
        self.retire_live_wallpaper_card();
        if let Some(note) = note.filter(|n| n.unreadable) {
            self.offer_live_wallpaper_card(note);
        }
    }

    /// The card on screen says the fences are see-through panes and offers Fluent. Once that
    /// no longer holds (the look is Fluent, the player ended, its picture can be read) it
    /// leaves; it was not answered, so nothing is kept in `notices.json`. Called after every
    /// wallpaper check and when the look changes.
    pub(super) fn retire_live_wallpaper_card(&mut self) {
        if !matches!(
            self.welcome,
            Some((_, welcome::Welcome::LiveWallpaper { .. }))
        ) {
            return;
        }
        let Some(reason) = self.live_card_outdated() else {
            return;
        };
        tracing::info!(
            reason,
            "live wallpaper card leaves: what it says no longer holds; not kept as answered"
        );
        if let Some((notice, _)) = self.welcome.take() {
            notice.leave();
        }
    }

    /// The live wallpaper card's button would switch a look the card no longer describes (see
    /// `retire_live_wallpaper_card`: it leaves at the next check).
    pub(super) fn live_card_outdated(&self) -> Option<&'static str> {
        live_card_outdated(
            self.ctx.theme.borrow().liquid_glass,
            !self.live.is_empty(),
            self.live.iter().any(|l| self.live_unreadable(l)),
        )
    }

    /// Liquid Glass fences on a monitor whose live wallpaper cannot be read are frosted panes:
    /// one card says why and offers Fluent, once per player (`notices.json` keeps the players
    /// it was answered for). It waits while another card is up or no fence shows the pane on
    /// that monitor right then (see `shows_pane`; none does during a Peek, when the glass is
    /// opaque), and comes at a later check.
    fn offer_live_wallpaper_card(&mut self, note: LiveNote) {
        if !self.notices {
            return;
        }
        if self.live_card_told.is_none() {
            self.live_card_told = Some(self.load_live_card_told());
        }
        if (self.live_card_told.iter().flatten()).any(|key| *key == note.key) {
            return;
        }
        let m = note.monitor;
        // By the fence's centre, as the pane itself (`over_unreadable_wallpaper`).
        let shown = self.fences.iter().any(|(id, w)| {
            let h = w.hwnd();
            let f = window::window_rect(h);
            let (cx, cy) = ((f.left + f.right) / 2, (f.top + f.bottom) / 2);
            desktop::is_visible(h)
                && !desktop::is_cloaked(h)
                && cx >= m.left
                && cx < m.right
                && cy >= m.top
                && cy < m.bottom
                && self.state.fence(*id).is_some_and(|f| {
                    shows_pane(
                        f.appearance.as_ref().and_then(|a| a.opacity),
                        w.is_desktop_arranged(),
                    )
                })
        });
        let waits = if self.ctx.behavior.floating.get() {
            "the fences are up in a Peek, their glass opaque"
        } else if !shown {
            "no fence shows the pane on that monitor"
        } else if self.notice_showing() {
            "another card is up"
        } else {
            ""
        };
        if waits != self.live_card_waits {
            self.live_card_waits = waits;
            // `reason`: the shareable log keeps that field's fixed words.
            let reason = waits;
            tracing::info!(player = ?note.player, key = %note.key, reason, "live wallpaper card due");
        }
        if !waits.is_empty() {
            return;
        }
        self.show_welcome(welcome::Welcome::LiveWallpaper {
            player: note.player,
            key: note.key.clone(),
        });
        if self.welcome.is_none() {
            // The card could not be made (the log says why): not at every check of this run.
            tracing::debug!(key = %note.key, "live wallpaper card not shown; not tried again in this run");
            self.live_card_told.get_or_insert_default().push(note.key);
        }
    }

    /// Follows which monitors a live wallpaper covers (`live_wallpaper::windows`, ~30 us). A
    /// monitor without one goes back to the Windows wallpaper.
    pub(super) fn detect_live_wallpapers(&mut self, snapshot: &wallpaper::WallpaperSnapshot) {
        let windows = live_wallpaper::windows();
        let mut gone = std::mem::take(&mut self.live);
        for m in &snapshot.monitors {
            let known = gone.iter().position(|l| l.monitor == m.rect);
            let known = known.map(|i| gone.swap_remove(i));
            match (live_wallpaper::covering(&windows, m.rect), known) {
                (Some((hwnd, _)), known) => {
                    let entry = known.unwrap_or_else(|| {
                        let class = desktop::class_name(hwnd);
                        // The log says once whether this Windows is asked for a real-time
                        // stream at all (the build decides; nothing is asked here).
                        live_capture::asked_here();
                        tracing::info!(
                            monitor = ?m.rect,
                            class = %class,
                            // Where the player stands: under a window that covers it nobody
                            // sees it, although it is there (feedback #393).
                            layers = %desktop::describe_desktop_windows(),
                            "live wallpaper found; backdrops follow it"
                        );
                        LiveWallpaper {
                            monitor: m.rect,
                            hwnd: 0,
                            since: Instant::now(),
                            missing: None,
                            image: None,
                            attempted: None,
                            reported: None,
                            empty: 0,
                            blind: false,
                            realtime: false,
                        }
                    });
                    let hwnd = hwnd.0 as isize;
                    // A new window keeps the previous one's picture (or `blind`) until its own
                    // capture.
                    let same = hwnd == entry.hwnd;
                    self.live.push(LiveWallpaper {
                        hwnd,
                        since: if same { entry.since } else { Instant::now() },
                        missing: None,
                        empty: if same { entry.empty } else { 0 },
                        ..entry
                    });
                }
                (None, Some(mut entry)) => {
                    let since = *entry.missing.get_or_insert_with(Instant::now);
                    if since.elapsed() < LIVE_GONE_AFTER {
                        self.live.push(entry);
                    } else {
                        gone.push(entry);
                    }
                }
                (None, None) => {}
            }
        }
        for l in gone {
            tracing::info!(
                monitor = ?l.monitor,
                "live wallpaper gone; backdrops follow the Windows wallpaper"
            );
        }
    }

    /// A wallpaper signal: the live wallpapers may have changed along with the Windows
    /// wallpaper, and the backdrops may just have been rebuilt from their old captures. They
    /// settle again like a new window: captured at the next check and then at every check for
    /// `LIVE_SETTLE` (feedback #45).
    pub(super) fn resettle_live_wallpapers(&mut self) {
        let now = Instant::now();
        for live in &mut self.live {
            live.since = now;
        }
    }

    /// Starts a worker capturing the live wallpapers that are due: a new window, or no attempt
    /// for `min_age` (shorter while the window settles), on a monitor where a fence is shown
    /// and not hidden behind the foreground window.
    pub(super) fn capture_live_wallpapers(&mut self, min_age: Duration) {
        // First the streams: a window that has one needs no more than its first capture.
        self.tick_live_streams();
        let due = |l: &LiveWallpaper| {
            if l.realtime && l.attempted.is_some_and(|(hwnd, _)| hwnd == l.hwnd) {
                return false;
            }
            let min_age = if l.since.elapsed() < LIVE_SETTLE {
                min_age.min(LIVE_SETTLE_REFRESH)
            } else {
                min_age
            };
            l.attempted
                .is_none_or(|(hwnd, at)| hwnd != l.hwnd || at.elapsed() >= min_age)
        };
        // A job whose result has not come back is given up, so it cannot stop every later
        // capture. Its worker may still wait in PrintWindow for the player's thread, with a
        // full-size bitmap: while one given-up worker still waits, the next job is kept.
        let abandoned_waits = self
            .live_abandoned
            .as_ref()
            .is_some_and(|thread| !thread.is_finished());
        if let Some(job) = self.live_capture.take_if(|job| {
            job.started.elapsed() >= LIVE_CAPTURE_GIVE_UP
                && (job.thread.is_finished() || !abandoned_waits)
        }) {
            tracing::warn!("live wallpaper capture brought no result; starting again");
            if !job.thread.is_finished() {
                self.live_abandoned = Some(job.thread);
            }
        }
        if self.live_capture.is_some()
            || !self.live.iter().any(due)
            || pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some()
        {
            return;
        }
        // (Inside the foreground window of another program a fence counts as hidden here.)
        let foreground = foreground_rect();
        let fences = self.visible_fences();
        let fences = fences.iter().filter(|(_, f, _)| {
            !foreground.is_some_and(|g| {
                g.left <= f.left && g.top <= f.top && g.right >= f.right && g.bottom >= f.bottom
            })
        });
        let fences: Vec<&(HWND, RECT, bool)> = fences.collect();
        let now = Instant::now();
        let mut targets = Vec::new();
        for l in self.live.iter_mut().filter(|l| due(l)) {
            let m = l.monitor;
            if fences.iter().any(|(_, f, _)| overlap(f, &m)) {
                l.attempted = Some((l.hwnd, now));
                targets.push((m, l.hwnd));
            }
        }
        if targets.is_empty() {
            return;
        }
        // The last check's read (asking Explorer here would wait on it on the UI thread): its
        // monitors and the pictures beside the live wallpapers.
        let Some(snapshot) = self.last_wallpaper.clone() else {
            return;
        };
        let theme = *self.ctx.theme.borrow();
        let work: Vec<_> = monitor_recipes(&theme, &snapshot, &self.live)
            .into_iter()
            .map(|recipe| {
                let target = targets.iter().find(|(m, _)| *m == recipe.rect());
                (recipe, target.map(|(_, hwnd)| *hwnd))
            })
            .collect();
        let result = Arc::new(Mutex::new(None));
        let spawned = {
            let result = result.clone();
            let control = self.control.hwnd().0 as isize;
            std::thread::Builder::new()
                .name("pecofence-live-wallpaper".into())
                .spawn(move || {
                    let built = pecofence_platform::com::MtaGuard::init()
                        .and_then(|_com| capture_and_build(work))
                        .map_err(|error| error.to_string());
                    if let Ok(mut slot) = result.lock() {
                        *slot = Some(built);
                    }
                    window::post_message(
                        HWND(control as *mut core::ffi::c_void),
                        WM_APP_LIVE_WALLPAPER,
                        0,
                        0,
                    );
                })
        };
        let thread = match spawned {
            Ok(thread) => thread,
            Err(error) => {
                tracing::warn!(%error, "live wallpaper capture thread failed to start");
                return;
            }
        };
        self.live_capture = Some(LiveCapture {
            shown: self.wallpaper_sig.clone(),
            generation: self.wallpaper_cache.generation(),
            file_signature: snapshot.signature(),
            snapshot,
            started: now,
            result,
            thread,
        });
    }

    /// The worker finished: keep the captures that worked and show the backdrops built from
    /// them. Without a new capture the current backdrop stays; after a rebuild meanwhile the
    /// backdrops are built again with them.
    pub(super) fn finish_live_capture(&mut self) {
        let Some(job) = self.live_capture.take() else {
            return;
        };
        let Some(result) = job.result.lock().ok().and_then(|mut slot| slot.take()) else {
            self.live_capture = Some(job);
            return;
        };
        let (built, empty) = match result {
            Ok(built) => built,
            Err(error) => {
                tracing::debug!(%error, "live wallpaper backdrop failed");
                return;
            }
        };
        // A window without a redirection bitmap never shows PrintWindow anything: its monitors
        // go blind at once, others after BLIND_AFTER empty captures, not before the window
        // settled (a player that just started can be black). Logged once per window once it
        // settled, and when it goes blind.
        let mut blinded = false;
        for (hwnd, reason, copied) in empty {
            let never = reason == live_wallpaper::NOT_REDIRECTED;
            let mut report = None;
            for live in self.live.iter_mut().filter(|l| l.hwnd == hwnd) {
                let settled = never || live.since.elapsed() >= LIVE_SETTLE;
                let mut now_blind = false;
                if !copied {
                    live.empty += 1;
                    now_blind = !live.blind && settled && (never || live.empty >= BLIND_AFTER);
                }
                if !settled {
                    continue;
                }
                if now_blind {
                    live.blind = true;
                    live.image = None;
                    blinded = true;
                }
                if live.reported != Some(hwnd) || now_blind {
                    live.reported = Some(hwnd);
                    report = Some((live.monitor, live.blind));
                }
            }
            let Some((monitor, blind)) = report else {
                continue;
            };
            let class = desktop::class_name(HWND(hwnd as *mut core::ffi::c_void));
            if copied {
                tracing::info!(?monitor, %class, reason, "live wallpaper capture came back empty; showing the window it clones");
            } else if blind {
                tracing::info!(?monitor, %class, reason, "live wallpaper cannot be captured; its backdrop shows a neutral colour");
            } else {
                tracing::info!(?monitor, %class, reason, "live wallpaper capture came back empty; the backdrop keeps its last picture");
            }
        }
        let mut captured = 0;
        for (recipe, hwnd, _) in &built {
            if let Some(hwnd) = *hwnd
                && let Some(live) = self
                    .live
                    .iter_mut()
                    .find(|l| l.monitor == recipe.rect() && l.hwnd == hwnd)
            {
                live.image = recipe.live.clone();
                live.empty = 0;
                live.blind = false;
                captured += 1;
            }
        }
        tracing::debug!(
            captured,
            blinded,
            elapsed_ms = job.started.elapsed().as_millis(),
            "live wallpaper captured"
        );
        if captured == 0 && !blinded {
            return;
        }
        // The worker built these monitors from their old captures: build again.
        if blinded
            || self.wallpaper_sig != job.shown
            || self.wallpaper_cache.generation() != job.generation
            || job.snapshot.signature() != job.file_signature
        {
            self.wallpaper_sig = None;
            self.check_wallpaper("live wallpaper");
            return;
        }
        let liquid_glass = self.ctx.theme.borrow().liquid_glass;
        let set: Vec<MonitorBackdrop> = built
            .into_iter()
            .map(|(recipe, _, image)| recipe.finish(image, liquid_glass))
            .collect();
        let backdrops = Rc::new(BackdropSets {
            acrylic: Rc::new(set),
            unreadable: unreadable_monitors(&self.live),
        });
        self.wallpaper_sig = Some(backdrop_signature(&job.snapshot, &self.live));
        *self.ctx.backdrops.borrow_mut() = backdrops.clone();
        for window in self.fences.values() {
            window.set_backdrops(backdrops.clone());
        }
        self.tell_live_wallpaper();
    }

    /// Whether Liquid Glass should show live frames: the setting is on, the look is Liquid
    /// Glass, a player is there, a graphics card draws the fences (without one every frame
    /// would be copied and blurred by the processor), and the fences are not the solid look.
    fn live_realtime_wanted(&self) -> bool {
        self.state.config.settings.live_wallpaper.realtime
            && self.ctx.theme.borrow().liquid_glass
            && !self.live.is_empty()
            // For the tests: a virtual machine draws in software, and the stream is the
            // only way to see there what Windows does with a session (its border).
            && (!self.ctx.stack.software()
                || pecofence_core::brand::var_os("PECOFENCE_LIVE_SOFTWARE").is_some())
            && pecofence_core::brand::var_os("PECOFENCE_SOLID").is_none()
    }

    /// Whether `hwnd`'s picture can come from a real-time stream: wanted, and Windows has
    /// handed the window out (`tick_live_streams` asks once for every window).
    fn live_streamable(&self, hwnd: isize) -> bool {
        self.live_realtime_wanted()
            && self.live_streamed.contains(&hwnd)
            && !self.live_refused.contains(&hwnd)
    }

    /// The fences on `live`'s monitor are see-through panes and stay so: the captures cannot
    /// read its picture and no stream can either.
    fn live_unreadable(&self, live: &LiveWallpaper) -> bool {
        live.blind && !self.live_streamable(live.hwnd)
    }

    /// A window of another program covers a fence when its rectangle holds the fence's whole
    /// rectangle (a maximised or full-screen one, or a smaller one that lies over all of it).
    /// `windows_above` already filters to windows above all fences that are visible, not
    /// iconic, not cloaked, not click-through. Two windows that cover it together do not count.
    fn fence_is_covered(fence: &RECT, above: &[RECT]) -> bool {
        above.iter().any(|c| {
            c.left <= fence.left
                && c.top <= fence.top
                && c.right >= fence.right
                && c.bottom >= fence.bottom
        })
    }

    /// Tells each web plugin page whether the fence showing it is covered by another program's
    /// window. A covered page keeps its clock running but stops its visual effects, so nothing
    /// has to catch up when it is uncovered. Called on foreground changes, when a page is
    /// shown or hidden, when the session is locked or the display goes off, and once a second
    /// while a fence has a page (`TIMER_WEB_COVER`; never every frame): only real transitions
    /// are sent to the page (`WebFence::set_occluded` de-duplicates).
    pub(super) fn sync_web_occlusion(&self) {
        // Fences that draw a page, with their window and rectangle.
        let pages: Vec<(HWND, RECT)> = (self.fences.values())
            .filter_map(|w| {
                w.web()?;
                let hwnd = w.hwnd();
                let rect = window::window_rect(hwnd);
                Some((hwnd, rect))
            })
            .collect();
        if pages.is_empty() {
            window::kill_timer(self.control.hwnd(), TIMER_WEB_COVER);
            return;
        }
        window::set_timer(self.control.hwnd(), TIMER_WEB_COVER, WEB_COVER_EVERY_MS);
        // Behind the lock screen and on a display that is off nobody sees a page.
        let away = nobody_sees();
        let fence_hwnds: Vec<HWND> = pages.iter().map(|p| p.0).collect();
        let above = if away {
            Vec::new()
        } else {
            desktop::windows_above(&fence_hwnds)
        };
        for w in self.fences.values() {
            let Some(web) = w.web() else { continue };
            let hwnd = w.hwnd();
            let visible = desktop::is_visible(hwnd) && !desktop::is_cloaked(hwnd);
            let rect = window::window_rect(hwnd);
            let covered = away || !visible || Self::fence_is_covered(&rect, &above);
            web.set_occluded(covered);
        }
    }

    /// The fence windows that are shown and on this virtual desktop, with each its rectangle
    /// and whether it draws its plate (`FenceWindow::shows_plate`).
    fn visible_fences(&self) -> Vec<(HWND, RECT, bool)> {
        (self.fences.values())
            .filter(|w| desktop::is_visible(w.hwnd()) && !desktop::is_cloaked(w.hwnd()))
            .map(|w| (w.hwnd(), window::window_rect(w.hwnd()), w.shows_plate()))
            .collect()
    }

    /// The work areas of the monitors another program's window covers whole (maximised or
    /// full screen), whichever window has the foreground: no fence can be seen there. Looked
    /// up every `LIVE_COVER_EVERY` at most.
    fn covered_monitors(&mut self, fences: &[(HWND, RECT, bool)]) -> Vec<RECT> {
        if fences.is_empty() {
            return Vec::new();
        }
        if self
            .live_covers
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= LIVE_COVER_EVERY)
        {
            let fences: Vec<HWND> = fences.iter().map(|f| f.0).collect();
            let windows = desktop::windows_above(&fences);
            let covered = (self.state.work_areas.iter())
                .map(|w| RECT {
                    left: w.left,
                    top: w.top,
                    right: w.right,
                    bottom: w.bottom,
                })
                .filter(|m| {
                    windows.iter().any(|c| {
                        c.left <= m.left
                            && c.top <= m.top
                            && c.right >= m.right
                            && c.bottom >= m.bottom
                    })
                })
                .collect();
            self.live_covers = Some((Instant::now(), covered));
        }
        self.live_covers
            .as_ref()
            .map(|(_, covered)| covered.clone())
            .unwrap_or_default()
    }

    /// A look at the streams right away: the wallpaper window, the setting, the look or the
    /// graphics device changed.
    pub(super) fn arm_live_frame_timer(&mut self) {
        window::set_timer(self.control.hwnd(), TIMER_LIVE_FRAME, 1);
    }

    /// Stops every real-time stream; the fences show the captures again, or the pane.
    /// `ask_again`: what Windows refused is asked again afterwards (the setting was switched,
    /// or the device is a new one).
    pub(super) fn stop_live_streams(&mut self, ask_again: bool) {
        if ask_again {
            self.live_refused.clear();
            self.live_streamed.clear();
            self.live_retry.clear();
        }
        if self.live_streams.is_empty() {
            return;
        }
        tracing::info!(
            streams = self.live_streams.len(),
            "live wallpaper streams stopped"
        );
        self.live_streams.clear();
        for live in &mut self.live {
            live.realtime = false;
        }
        self.show_live_frames(&[], &[]);
        self.live_streams_changed();
    }

    /// A session started or ended. Its textures are GPU memory: the idle check must not take
    /// them for growth, and those of a session that ended go back to Windows with the next
    /// GPU trim (the draws of live frames ask for none, see `FenceWindow::set_live_frames`).
    fn live_streams_changed(&mut self) {
        self.ctx.bitmaps.borrow_mut().forget_live_wallpapers();
        self.gpu_baseline = None;
        arm_gpu_trim(self.control.hwnd(), GPU_TRIM_IDLE_MS);
    }

    /// Hands the streams' newest frames to the fences, per monitor of `players` (see
    /// `tick_live_streams`); `shown`: the fences that draw them now.
    fn show_live_frames(&self, players: &[Player], shown: &[HWND]) {
        let monitors = players.iter().filter_map(|p| {
            let stream = self.live_streams.iter().find(|s| s.reads(p))?;
            let frame = stream.frame.as_ref()?;
            Some(crate::fence_window::LiveFrame {
                monitor: p.monitor,
                serial: stream.serial,
                texture: pecofence_render::LiveTexture {
                    texture: frame.texture_ptr() as usize,
                    left: stream.rect.left,
                    top: stream.rect.top,
                    width: frame.width,
                    height: frame.height,
                },
                sample: stream.sample.clone(),
                _keep: frame.clone(),
            })
        });
        let frames = Rc::new(crate::fence_window::LiveFrames {
            monitors: monitors.collect(),
        });
        *self.ctx.live_frames.borrow_mut() = frames.clone();
        for window in self.fences.values() {
            window.set_live_frames(frames.clone(), shown.contains(&window.hwnd()));
        }
    }

    /// A session for `hwnd` could not start, or gave no first frame: the next try waits, each
    /// time longer (`retry_wait`).
    fn retry_live_later(&mut self, hwnd: isize, now: Instant) {
        let failures = match self.live_retry.iter().position(|r| r.0 == hwnd) {
            Some(index) => self.live_retry.swap_remove(index).2 + 1,
            None => 1,
        };
        let wait = retry_wait(failures);
        tracing::info!(
            failures,
            wait_s = wait.as_secs(),
            "live wallpaper stream tried again later"
        );
        self.live_retry.push((hwnd, now + wait, failures));
    }

    /// `TIMER_LIVE_FRAME`, and whenever the live wallpapers are looked at: starts a session
    /// for each live wallpaper window a Liquid Glass fence shows on, takes the newest frame
    /// of each for the fences over it, and closes the ones nothing needs. It sets the timer
    /// for its next look itself (`tick_wait`).
    pub(super) fn tick_live_streams(&mut self) {
        let away = SCREEN_AWAY.load(std::sync::atomic::Ordering::Relaxed);
        // The displays are changing: nothing is drawn and no session starts until they are
        // stable (`screen_away` starts the timer again then).
        if away & AWAY_SETTLING != 0 {
            return;
        }
        if !self.live_realtime_wanted() {
            self.stop_live_streams(true);
            return;
        }
        keep_refusals(&mut self.live_refused, &self.live);
        keep_refusals(&mut self.live_streamed, &self.live);
        self.live_retry
            .retain(|r| self.live.iter().any(|l| l.hwnd == r.0));
        let now = Instant::now();
        // Behind the lock screen and on a display that is off nobody sees a fence: every
        // session closes, and the timer stops until `screen_away` hears of the unlock or the
        // display.
        let away = away != 0;
        let fences = if away {
            Vec::new()
        } else {
            self.visible_fences()
        };
        let covered = self.covered_monitors(&fences);
        let covered = &covered;
        let hidden = |r: &RECT| covered.iter().any(|m| overlap(r, m));
        let players: Vec<Player> = (self.live.iter())
            .filter(|l| l.missing.is_none())
            .map(|l| {
                let root = desktop::root_ancestor(HWND(l.hwnd as *mut core::ffi::c_void));
                let on = |plate: bool| {
                    !hidden(&l.monitor)
                        && (fences.iter()).any(|(_, f, p)| (*p || !plate) && overlap(f, &l.monitor))
                };
                Player {
                    monitor: l.monitor,
                    hwnd: l.hwnd,
                    root: root.0 as isize,
                    seen: on(true),
                    near: on(false),
                }
            })
            .collect();
        // The fences that draw a frame now. One that was not among them last time gets the
        // frames again, also when no new one came (a picture that stands still).
        let shown: Vec<HWND> = (fences.iter())
            .filter(|(_, f, plate)| *plate && !hidden(f))
            .map(|(hwnd, _, _)| *hwnd)
            .collect();
        let shown_ids: Vec<isize> = shown.iter().map(|h| h.0 as isize).collect();
        // A frame, rows for the text colours or a stream that went: the fences get a new set.
        // `moved`: a session started or ended, or a window was refused.
        let mut changed = shown_ids.iter().any(|h| !self.live_shown.contains(h));
        self.live_shown = shown_ids;
        let mut moved = false;
        let mut quiet: Option<Duration> = None;
        let (mut resumed, mut lost) = (false, false);
        let mut index = 0;
        while index < self.live_streams.len() {
            let stream = &mut self.live_streams[index];
            let window = stream.window;
            let mine = move |p: &&Player| window == p.hwnd || window == p.root;
            let wanted = players.iter().any(|p| mine(&p))
                && window::window_rect(HWND(window as *mut core::ffi::c_void)) == stream.rect;
            let seen = players.iter().filter(mine).any(|p| p.seen);
            let near = players.iter().filter(mine).any(|p| p.near);
            let unseen = if seen {
                // (Frames that waited while it rested are old: the next tick comes soon.)
                resumed |= stream.unseen.take().is_some();
                Duration::ZERO
            } else if away {
                LIVE_UNSEEN_CLOSE
            } else {
                stream.unseen.get_or_insert(now).elapsed()
            };
            let Some(capturer) = stream.capturer.as_mut() else {
                // Asleep: it keeps its last frame for as long as its window is there.
                if wanted {
                    index += 1;
                } else {
                    self.live_streams.remove(index);
                    (changed, moved) = (true, true);
                }
                continue;
            };
            // First a look for a frame, then the verdict: a tick that came late (a menu was
            // open, the thread was busy) must not take a session for one without frames. A
            // session that rests is asked too, at the slow pace of its ticks and without a
            // redraw: Windows gives no frame for a picture that has not changed since, so
            // the frame a fence finds when it shows again must be the newest there was.
            if wanted && let Some(frame) = capturer.next_frame() {
                self.live_serial += 1;
                (stream.frame, stream.serial) = (Some(frame), self.live_serial);
                (stream.fresh, stream.last_frame) = (true, now);
                self.live_retry
                    .retain(|r| !players.iter().any(|p| p.hwnd == r.0 && mine(&p)));
                changed |= seen;
            }
            let waiting = (!stream.fresh).then(|| stream.started.elapsed());
            let step = stream_step(wanted, seen, near, unseen, waiting);
            match step {
                StreamStep::Take => {
                    // Rows are asked for twice a second (at once while there are none) and
                    // taken as soon as the card has them.
                    let ask =
                        stream.sample.is_none() || stream.sampled.elapsed() >= LIVE_SAMPLE_EVERY;
                    if ask || capturer.sampling() {
                        if !capturer.sampling() {
                            stream.sampled = now;
                        }
                        if let Some((bgra, width)) = capturer.sample() {
                            stream.sample = Some(Rc::new(Image {
                                width,
                                height: live_capture::SAMPLE_ROWS,
                                bgra,
                            }));
                            changed = true;
                        }
                    }
                    let age = stream.last_frame.elapsed();
                    // No frame for a while may be a device that is gone: a draw finds out.
                    lost |= ask && age >= LIVE_STILL_AFTER && capturer.device_lost();
                    quiet = Some(quiet.map_or(age, |other| other.min(age)));
                }
                StreamStep::Rest => {}
                StreamStep::Sleep | StreamStep::Later | StreamStep::Drop => {
                    let class = desktop::class_name(HWND(window as *mut core::ffi::c_void));
                    let reason = match step {
                        StreamStep::Later => "no first frame came",
                        StreamStep::Drop => "its window went or has another size",
                        _ => "no fence has shown it for a while",
                    };
                    // What hides the fences there, when another program's window does: a
                    // stream that stays closed with the desktop in sight names its cover.
                    let cover = (players.iter().filter(mine))
                        .filter(|p| hidden(&p.monitor))
                        .find_map(|p| cover_of(&self.state.work_areas, &fences, &p.monitor));
                    let (by, module, _) = cover.unwrap_or_default();
                    tracing::info!(
                        %class,
                        reason,
                        shown = seen,
                        frames = stream.frame.is_some(),
                        covered = !by.is_empty(),
                        by = %by,
                        %module,
                        "live wallpaper stream closed (by, module: the window of another program that covers the monitor)"
                    );
                    stream.capturer = None;
                    moved = true;
                }
            }
            match step {
                StreamStep::Later => {
                    // Without a frame of its own the fences show what they do without a stream.
                    (stream.frame, stream.sample) = (None, None);
                    let served: Vec<isize> =
                        (players.iter().filter(mine).map(|p| p.hwnd)).collect();
                    served
                        .into_iter()
                        .for_each(|hwnd| self.retry_live_later(hwnd, now));
                    changed = true;
                    index += 1;
                }
                StreamStep::Drop => {
                    self.live_streams.remove(index);
                    changed = true;
                }
                _ => index += 1,
            }
        }
        for player in &players {
            let &Player { hwnd, seen, .. } = player;
            let entry = self.live_streams.iter().position(|s| s.reads(player));
            let open = entry.is_some_and(|i| self.live_streams[i].capturer.is_some());
            let known = self.live_streamed.contains(&hwnd);
            let retry = self.live_retry.iter().find(|r| r.0 == hwnd);
            let retry_in = retry.map(|r| r.1.saturating_duration_since(now));
            let refused = self.live_refused.contains(&hwnd);
            // Windows hands the window out, the player is there, and no session runs because
            // no fence shows a plate over it: the log says once what hides the fences.
            if known && !refused && !open && !seen && player.root != 0 {
                let due = (self.live_kept_closed.as_ref())
                    .is_none_or(|(h, at, _)| *h != hwnd || at.elapsed() >= LIVE_KEPT_CLOSED_EVERY);
                if due {
                    let plates = (fences.iter())
                        .filter(|(_, f, p)| *p && overlap(f, &player.monitor))
                        .count();
                    let cover = hidden(&player.monitor)
                        .then(|| cover_of(&self.state.work_areas, &fences, &player.monitor))
                        .flatten();
                    let (by, module, rect) = cover.unwrap_or_default();
                    let state = format!("{away} {plates} {by} {module} {rect:?}");
                    let news = kept_closed_news(self.live_kept_closed.as_ref(), hwnd, &state);
                    self.live_kept_closed = Some((hwnd, now, state));
                    if news {
                        tracing::info!(
                            away,
                            fences = fences.len(),
                            plates,
                            covered = !by.is_empty(),
                            by = %by,
                            %module,
                            ?rect,
                            "live wallpaper stream stays closed: no fence shows a plate over its player (away: locked or the display off; plates: fences that draw one there; by, module, rect: the window of another program that covers the monitor)"
                        );
                    }
                }
            } else if self.live_kept_closed.as_ref().is_some_and(|k| k.0 == hwnd) {
                self.live_kept_closed = None;
            }
            if !ask_now(seen, known, refused, open, player.root != 0, retry_in) {
                continue;
            }
            let window = HWND(hwnd as *mut core::ffi::c_void);
            let class = desktop::class_name(window);
            match live_capture::GpuCapturer::new(self.ctx.stack.d3d_device_ptr(), window) {
                Ok(capturer) => {
                    tracing::info!(
                        %class,
                        read = %desktop::class_name(capturer.window()),
                        rect = ?capturer.rect(),
                        shown = seen,
                        "live wallpaper stream started; Liquid Glass shows its frames"
                    );
                    if !known {
                        self.live_streamed.push(hwnd);
                    }
                    // Only asked while no fence shows: the session ends here.
                    if seen {
                        let (window, rect) = (capturer.window().0 as isize, capturer.rect());
                        let stream = LiveStream {
                            window,
                            rect,
                            capturer: Some(capturer),
                            frame: None,
                            serial: 0,
                            started: now,
                            fresh: false,
                            last_frame: now,
                            unseen: None,
                            sample: None,
                            sampled: now,
                        };
                        match entry {
                            // It slept: its last frame stays until the new session's first.
                            Some(index) => {
                                let old = &mut self.live_streams[index];
                                let (frame, serial, sample) =
                                    (old.frame.take(), old.serial, old.sample.take());
                                *old = LiveStream {
                                    frame,
                                    serial,
                                    sample,
                                    ..stream
                                };
                            }
                            None => self.live_streams.push(stream),
                        }
                        quiet = Some(Duration::ZERO);
                    }
                    moved = true;
                }
                Err(reason @ (live_capture::REFUSED | live_capture::BORDER_STAYS)) => {
                    tracing::info!(
                        %class,
                        reason,
                        "no real-time live wallpaper for this window; not asked again"
                    );
                    self.live_refused.push(hwnd);
                    moved = true;
                }
                // Windows' own question about the screenshot border is on the screen (the
                // Store edition, once): the next tick asks again, and the answer starts the
                // stream or refuses it.
                Err(live_capture::ASKING) => {}
                Err(reason) => {
                    tracing::info!(%class, reason, "live wallpaper stream did not start");
                    self.retry_live_later(hwnd, now);
                }
            }
        }
        for live in &mut self.live {
            let reads = |p: &Player| {
                p.monitor == live.monitor && self.live_streams.iter().any(|s| s.reads(p))
            };
            live.realtime = players.iter().any(reads);
            // A window that shares another one's stream can be streamed as well.
            if live.realtime && !self.live_streamed.contains(&live.hwnd) {
                self.live_streamed.push(live.hwnd);
            }
        }
        if changed {
            self.show_live_frames(&players, &shown);
        }
        if moved {
            self.live_streams_changed();
            self.tell_live_wallpaper();
        }
        if lost && let Some(fence) = self.fences.values().next() {
            pecofence_render::stack::quiet_draws(|| fence.redraw());
        }
        let pending = !away && players.iter().any(|p| !self.live_refused.contains(&p.hwnd));
        let fps = self.state.config.settings.live_wallpaper.fps();
        let wait = tick_wait(fps, quiet, pending).map(|ms| if resumed { ms.min(16) } else { ms });
        // While the timer is slow, a fence that draws starts it at once.
        let slow = wait.is_some_and(|ms| ms >= LIVE_STILL_MS);
        LIVE_WAKE.store(slow, std::sync::atomic::Ordering::Relaxed);
        if let Some(ms) = wait {
            window::set_timer(self.control.hwnd(), TIMER_LIVE_FRAME, ms);
        }
    }
}

/// A live wallpaper as a tick sees it: its monitor, its window, the top-level window that
/// one is in, whether a fence on the monitor draws a plate that can be seen (`seen`), and
/// whether any fence there can be seen at all (`near`).
struct Player {
    monitor: RECT,
    hwnd: isize,
    root: isize,
    seen: bool,
    near: bool,
}

impl LiveStream {
    /// Whether this stream reads `player`'s window: that window itself, or the top-level
    /// window it is in.
    fn reads(&self, player: &Player) -> bool {
        self.window == player.hwnd || self.window == player.root
    }
}

/// Whether what keeps a stream closed is told now: the first time for this player's window, and
/// when it is another thing than was told last (`state`: the reason as one text).
fn kept_closed_news(told: Option<&(isize, Instant, String)>, player: isize, state: &str) -> bool {
    told.is_none_or(|(window, _, before)| *window != player || before != state)
}

/// The window of another program that covers the work area of `monitor` whole, above the
/// fences (`desktop::cover_above`): its class, its program's file name and its rectangle.
fn cover_of(
    work_areas: &[pecofence_core::geometry::WorkArea],
    fences: &[(HWND, RECT, bool)],
    monitor: &RECT,
) -> Option<(String, String, RECT)> {
    let area = (work_areas.iter())
        .map(|w| RECT {
            left: w.left,
            top: w.top,
            right: w.right,
            bottom: w.bottom,
        })
        .find(|w| overlap(w, monitor))?;
    let fence_windows: Vec<HWND> = fences.iter().map(|f| f.0).collect();
    desktop::cover_above(&fence_windows, &area)
}

/// Whether the rectangles `a` and `b` share an area.
fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_is_covered_by_one_window_that_holds_all_of_it() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let fence = r(200, 150, 560, 450);
        // A maximised window (its frame lies outside the screen), and a small one over all of it.
        assert!(App::fence_is_covered(&fence, &[r(-8, -8, 1608, 860)]));
        assert!(App::fence_is_covered(&fence, &[r(150, 100, 650, 520)]));
        assert!(App::fence_is_covered(&fence, &[r(200, 150, 560, 450)]));
        // Beside it, over a part of it, and two windows that cover it only together.
        assert!(!App::fence_is_covered(&fence, &[r(700, 120, 1300, 540)]));
        assert!(!App::fence_is_covered(&fence, &[r(300, 100, 900, 600)]));
        let halves = [r(100, 100, 400, 500), r(400, 100, 700, 500)];
        assert!(!App::fence_is_covered(&fence, &halves));
        assert!(!App::fence_is_covered(&fence, &[]));
    }

    #[test]
    fn what_keeps_a_stream_closed_is_told_once_and_again_when_it_is_another_thing() {
        let at = Instant::now();
        let game =
            "false 3 UnrealWindow game.exe RECT { left: 0, top: 0, right: 3840, bottom: 2160 }";
        let other =
            "false 3 SomeOverlay overlay.exe RECT { left: 0, top: 0, right: 3840, bottom: 2160 }";
        // Nothing told yet: told.
        assert!(kept_closed_news(None, 7, game));
        // The same cover at the next look, five seconds later: no second line.
        let told = (7, at, game.to_string());
        assert!(!kept_closed_news(Some(&told), 7, game));
        // The game is gone and another window covers: told (GitHub #327 needs this line).
        assert!(kept_closed_news(Some(&told), 7, other));
        // No cover any more and no fence that draws a plate: told too.
        assert!(kept_closed_news(
            Some(&told),
            7,
            "false 0   RECT { left: 0, top: 0, right: 0, bottom: 0 }"
        ));
        // Another player's window (the wallpaper program started anew): told.
        assert!(kept_closed_news(Some(&told), 9, game));
    }

    #[test]
    fn status_tells_each_monitor_s_live_wallpaper_state() {
        let monitor = |left| RECT {
            left,
            top: 0,
            right: left + 1920,
            bottom: 1080,
        };
        let entry = |left, image: Option<Arc<Image>>, blind| LiveWallpaper {
            monitor: monitor(left),
            hwnd: 1,
            since: Instant::now(),
            missing: None,
            image,
            attempted: None,
            reported: None,
            empty: 0,
            blind,
            realtime: false,
        };
        let live = [
            entry(0, Some(Arc::new(Image::solid(4, 4, [9, 9, 9]))), false),
            entry(1920, None, true),
            entry(3840, None, false),
        ];
        assert_eq!(live_wallpaper_state(&live, monitor(0)), "captured");
        assert_eq!(live_wallpaper_state(&live, monitor(1920)), "notCapturable");
        assert_eq!(live_wallpaper_state(&live, monitor(3840)), "pending");
        assert_eq!(live_wallpaper_state(&live, monitor(-1920)), "none");
    }

    #[test]
    fn the_card_counts_only_fences_that_show_the_pane() {
        // 默认 and 更透明 show the see-through pane.
        assert!(shows_pane(None, false));
        assert!(shows_pane(Some(1.0), false));
        assert!(shows_pane(Some(0.55), false));
        // 全透明 has no plate, 更厚实 stays opaque, the fence arranged like the desktop has
        // no plate at any opacity.
        assert!(!shows_pane(Some(0.0), false));
        assert!(!shows_pane(Some(1.6), false));
        assert!(!shows_pane(None, true));
        assert!(!shows_pane(Some(0.55), true));
    }

    #[test]
    fn the_card_is_outdated_once_its_reason_is_gone() {
        // Liquid Glass over a player whose picture cannot be read: the card holds.
        assert_eq!(live_card_outdated(true, true, true), None);
        // The user chose Fluent; the player ended; its picture can be read now (by a capture,
        // or by a real-time stream).
        assert_eq!(
            live_card_outdated(false, true, true),
            Some("the look is Fluent")
        );
        assert_eq!(
            live_card_outdated(true, false, false),
            Some("the player ended")
        );
        assert_eq!(
            live_card_outdated(true, true, false),
            Some("the wallpaper can be read")
        );
    }

    #[test]
    fn a_refused_window_is_not_asked_again_until_the_wallpaper_is_another_one() {
        let entry = |hwnd| LiveWallpaper {
            monitor: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            hwnd,
            since: Instant::now(),
            missing: None,
            image: None,
            attempted: None,
            reported: None,
            empty: 0,
            blind: true,
            realtime: false,
        };
        // A new window is asked once, whether or not a fence shows.
        assert!(ask_now(true, false, false, false, true, None));
        assert!(ask_now(false, false, false, false, true, None));
        // Windows refused it: it is not asked again, at whatever tick, seen or not, known
        // from an earlier session or not, with or without a retry that has run out.
        for seen in [false, true] {
            for known in [false, true] {
                for retry in [None, Some(Duration::ZERO)] {
                    assert!(!ask_now(seen, known, true, false, true, retry));
                }
            }
        }
        // The refusal stays for as long as that window is the wallpaper's.
        let mut refused = vec![7];
        for _ in 0..3 {
            keep_refusals(&mut refused, &[entry(7)]);
            assert_eq!(refused, [7]);
        }
        // With nothing else to stream the timer stops, at every frame rate.
        for fps in [15, 30, 60] {
            assert_eq!(tick_wait(fps, None, false), None);
        }
        // Another window is the wallpaper now (a new player, or the same one after it
        // restarted): the old refusal is gone, the new window is asked, and the timer looks
        // for a fence to show.
        keep_refusals(&mut refused, &[entry(8)]);
        assert!(refused.is_empty());
        assert_eq!(tick_wait(30, None, true), Some(LIVE_UNSEEN_MS));
        // A window that is gone, and one whose session runs, are not asked either; a window
        // Windows has handed out before is asked only when a fence shows.
        assert!(!ask_now(true, false, false, false, false, None));
        assert!(!ask_now(true, true, false, true, true, None));
        assert!(!ask_now(false, true, false, false, true, None));
        assert!(ask_now(true, true, false, false, true, None));
    }

    #[test]
    fn no_first_frame_is_not_a_refusal_and_the_next_try_waits_longer_each_time() {
        let seen = |waiting| stream_step(true, true, false, Duration::ZERO, waiting);
        // A session waits two seconds for its first frame; a tick takes what is there first
        // (`waiting` is None as soon as one came, however late the tick).
        assert_eq!(seen(Some(Duration::from_millis(500))), StreamStep::Take);
        assert_eq!(seen(None), StreamStep::Take);
        // None in time: the session closes for a later try. Nothing is remembered as refused.
        assert_eq!(seen(Some(LIVE_FIRST_FRAME)), StreamStep::Later);
        assert_ne!(seen(Some(Duration::from_secs(3600))), StreamStep::Drop);
        // The window is asked again once its wait is over, not before.
        assert!(!ask_now(
            true,
            true,
            false,
            false,
            true,
            Some(Duration::from_secs(3))
        ));
        assert!(ask_now(
            true,
            true,
            false,
            false,
            true,
            Some(Duration::ZERO)
        ));
        // 5 s, then twice as long each time, 5 minutes at most.
        let waits: Vec<u64> = (1..=9).map(|n| retry_wait(n).as_secs()).collect();
        assert_eq!(waits, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
    }

    #[test]
    fn a_wallpaper_that_stands_still_keeps_its_stream_and_its_frame() {
        // A frame came once; none since, for however long: the stream is asked again and
        // nothing else happens to it.
        assert_eq!(
            stream_step(true, true, false, Duration::ZERO, None),
            StreamStep::Take
        );
        // Meanwhile the timer slows down, and comes back to the frame rate with a frame.
        let hour = Duration::from_secs(3600);
        assert_eq!(tick_wait(30, Some(Duration::ZERO), true), Some(33));
        assert_eq!(
            tick_wait(60, Some(Duration::from_millis(900)), true),
            Some(16)
        );
        assert_eq!(
            tick_wait(30, Some(LIVE_STILL_AFTER), true),
            Some(LIVE_STILL_MS)
        );
        assert_eq!(tick_wait(30, Some(hour), true), Some(LIVE_STILL_MS));
    }

    #[test]
    fn a_stream_rests_while_no_fence_shows_it_and_goes_on_when_one_does() {
        let unseen = |secs| stream_step(true, false, false, Duration::from_secs(secs), None);
        // All fences hidden, or a window over the whole monitor: no frame is taken, the
        // timer only looks for a fence twice a second.
        assert_eq!(unseen(0), StreamStep::Rest);
        assert_eq!(unseen(9), StreamStep::Rest);
        assert_eq!(tick_wait(30, None, true), Some(LIVE_UNSEEN_MS));
        // A fence shows again: frames are taken as before.
        assert_eq!(
            stream_step(true, true, false, Duration::ZERO, None),
            StreamStep::Take
        );
        // Unseen for long: the session closes and the last frame stays. A session that has
        // no frame yet closes at once.
        assert_eq!(unseen(10), StreamStep::Sleep);
        assert_eq!(
            stream_step(true, false, false, Duration::ZERO, Some(Duration::ZERO)),
            StreamStep::Sleep
        );
        // A fully transparent fence in sight draws no plate now and may at the next move of
        // the pointer: the session stays open for it, however long.
        assert_eq!(
            stream_step(true, false, true, Duration::from_secs(3600), None),
            StreamStep::Rest
        );
        // The window is no live wallpaper's any more, or has another size: the stream goes,
        // seen or not; a new one starts for the window as it is.
        assert_eq!(
            stream_step(false, true, false, Duration::ZERO, None),
            StreamStep::Drop
        );
    }

    #[test]
    fn the_card_names_the_players_users_know() {
        let exe = |p: &'static str| Some(Path::new(p));
        // Wallpaper Engine: its scene window, a clone window, either program file.
        for (class, path) in [
            (
                "WPEDesktopDX11Window",
                r"C:\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe",
            ),
            (
                "WPECloneView",
                r"C:\Steam\steamapps\common\wallpaper_engine\wallpaper32.exe",
            ),
            ("Other", r"D:\wallpaper_engine\wallpaper64.exe"),
        ] {
            assert_eq!(player_name(class, exe(path)), Some("Wallpaper Engine"));
        }
        assert_eq!(
            player_name("WPEDesktopDX11Window", None),
            Some("Wallpaper Engine")
        );
        // Lively: mpv and its own players run from its folder.
        let lively = r"C:\Program Files\WindowsApps\12030rocksdanister.LivelyWallpaper_2.1\Build\plugins\mpv\mpv.exe";
        assert_eq!(player_name("mpv", exe(lively)), Some("Lively Wallpaper"));
        // Its installer's folder, and its own program files wherever they are.
        for path in [
            r"C:\Program Files\Lively Wallpaper\plugins\mpv\mpv.exe",
            r"C:\Users\me\AppData\Local\Programs\Lively Wallpaper\plugins\cef\Lively.Player.CefSharp.exe",
            r"D:\Portable\lively\plugins\webview2\Lively.Player.WebView2.exe",
            r"D:\Portable\lively\Lively.exe",
            r"D:\Portable\old\livelywpf.exe",
        ] {
            assert_eq!(
                player_name("Other", exe(path)),
                Some("Lively Wallpaper"),
                "{path}"
            );
        }
        // Any other player has no name: the card says 动态壁纸.
        assert_eq!(
            player_name("PfLiveStandIn", exe(r"C:\pf\run\standin.exe")),
            None
        );
        assert_eq!(player_name("mpv", exe(r"C:\Tools\mpv\mpv.exe")), None);
        // Look-alikes: other programs called wallpaper..., a Windows user or a folder called
        // lively, a program whose name only begins like Lively's.
        for path in [
            r"C:\Program Files\WallpaperTool\wallpaper.exe",
            r"C:\Tools\wallpaperchanger.exe",
            r"C:\Tools\wallpaper64helper.exe",
            r"C:\Users\lively\Tools\mpv\mpv.exe",
            r"C:\Users\lively\AppData\Local\Other\player.exe",
            r"D:\lively\mpv.exe",
            r"C:\Tools\livelyhood.exe",
        ] {
            assert_eq!(player_name("Other", exe(path)), None, "{path}");
        }
    }
}
