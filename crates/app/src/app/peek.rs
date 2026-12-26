//! Peek: hotkey registration with fallbacks, the shortcut field on the settings page, toggle /
//! end, and the search across all fences (`peek_search.rs` is its box).

use super::*;
use pecofence_core::hotkey::{FALLBACKS, PRESETS, Problem};

/// The reasons `end_peek` gets when the keyboard or the foreground left the Peek's windows.
/// The reasons of `end_peek` with which the user closed the Peek and opened nothing: the
/// keyboard goes back to the desktop or the fence that had it when the Peek opened.
const PEEK_CLOSED_BY_USER: [&str; 5] = [
    "Esc pressed",
    "Esc pressed in the search box",
    "Ctrl pressed twice",
    "hotkey or tray menu",
    "dimmer clicked",
];
const PEEK_FOCUS_LOST: [&str; 3] = [
    "another window came to the front",
    "dimmer lost the focus",
    "search box lost the focus",
];
/// How long after the Peek began the desktop coming to the front is taken for the late answer
/// to a click before the shortcut (seen 0.65 s after it on Windows 10), not for a move away.
const PEEK_LATE_DESKTOP: Duration = Duration::from_millis(1500);
/// How long after the Peek got the keyboard by closing a window of Windows' shell a window
/// that comes to the front is the one Windows brings there itself
/// (`peek::shell_closed_within`).
const PEEK_SHELL_SETTLE: Duration = Duration::from_millis(500);
/// The one late look of `peek_keyboard_left`: a window of the Peek lost the keyboard and no
/// window had it yet.
const PEEK_FRONT_LATE_MS: u32 = 30;
/// `App::arm_held_retry`: the first pause and the longest one.
const HELD_RETRY_FIRST_MS: u32 = 3_000;
const HELD_RETRY_MAX_MS: u32 = 300_000;
/// Frames between making a covered fence transparent and raising it over the window that hides
/// it: the opacity reaches the compositor only when the message loop has run again, and the
/// fence must not come over the window while it is still opaque on screen.
pub(super) const PEEK_RAISE_FRAMES: u8 = 1;
/// The longest that wait may take (a window timer, so about 63 ms in effect). A compositor
/// clock (Windows 11) gives its two beats 25 to 40 ms after the fences were made transparent,
/// before this, so nothing changes there: the timer finds the fences raised. Windows 10 has
/// no compositor clock: the frame clock waits in `DwmFlush`, and on a PC without a GPU its
/// first two beats after a rest took 127 to 174 ms together, so the covered fences were first
/// seen 232 to 279 ms after the shortcut (60 to 112 ms in 0.3.3, which did not fade). With
/// the limit they are raised 63 to 67 ms after they were made transparent and seen after 149
/// to 186 ms; no opaque fence showed before the fade in the Peeks of the guest's checks.
pub(super) const PEEK_RAISE_LIMIT_MS: u32 = 50;
/// Frames a faded fence stays transparent after the Peek put it back under the windows. A
/// change of the z-order reaches the screen a frame or two after a change of opacity does:
/// made opaque in the same turn, the fence showed for one frame over the window that hides it
/// again (4 of 6 closes on a test box). Nobody sees the wait, the fence is under that window.
const PEEK_REST_FRAMES: u8 = 4;
/// How long after the Peek's start the search box's window is made for its first letter: after
/// the Peek's fade (83 ms) and the raise of covered fences, so the start is not held up.
const PEEK_SEARCH_READY_MS: u32 = 150;

/// A shortcut as the tray menu and messages show it: `Ctrl+Alt+空格`.
pub(super) fn peek_hotkey_label(h: Hotkey) -> String {
    hotkey_keys(h).join("+")
}

/// The key names of `h` in the interface language, one per key cap.
pub(super) fn hotkey_keys(h: Hotkey) -> Vec<String> {
    h.parts()
        .into_iter()
        .map(|part| {
            match part.as_str() {
                "Ctrl" => pecofence_core::i18n::text("键名\x04Ctrl"),
                "Shift" => pecofence_core::i18n::text("键名\x04Shift"),
                "Space" => pecofence_core::i18n::text("空格"),
                "Enter" => pecofence_core::i18n::text("键名\x04Enter"),
                "Esc" => pecofence_core::i18n::text("键名\x04Esc"),
                "Backspace" => pecofence_core::i18n::text("键名\x04Backspace"),
                "Insert" => pecofence_core::i18n::text("键名\x04Insert"),
                "Delete" => pecofence_core::i18n::text("键名\x04Delete"),
                "Home" => pecofence_core::i18n::text("键名\x04Home"),
                "End" => pecofence_core::i18n::text("键名\x04End"),
                "PageUp" => pecofence_core::i18n::text("键名\x04PageUp"),
                "PageDown" => pecofence_core::i18n::text("键名\x04PageDown"),
                "Left" => "←",
                "Up" => "↑",
                "Right" => "→",
                "Down" => "↓",
                // Win, Alt, Tab, letters, digits, F1 to F24, Num0 to Num9.
                _ => return part,
            }
            .to_string()
        })
        .collect()
}

/// Why the settings page cannot use `h`, in the interface language.
pub(super) fn hotkey_problem_text(problem: Problem, h: Hotkey) -> String {
    match problem {
        Problem::Malformed | Problem::UnsupportedKey => {
            pecofence_core::i18n::text("这个键不能用在快捷键里，请换一个").to_string()
        }
        Problem::NoModifier => {
            pecofence_core::i18n::text("快捷键需要包含 Ctrl、Alt 或 Win").to_string()
        }
        Problem::WinAlone => pecofence_core::i18n::text(
            "Windows 保留了 Win 加单个键的组合，请再加上 Ctrl、Alt 或 Shift",
        )
        .to_string(),
        Problem::Reserved => pecofence_core::i18n::format(
            "{0} 是 Windows 常用的快捷键，请换一个",
            &[peek_hotkey_label(h)],
        ),
    }
}

/// A shortcut as the settings page shows it: its codes, key caps and label.
pub(super) fn hotkey_json(h: Hotkey) -> serde_json::Value {
    serde_json::json!({
        "mods": h.mods,
        "vk": h.vk,
        "keys": hotkey_keys(h),
        "label": peek_hotkey_label(h),
    })
}

/// Peek search: how well `query` (lower case) matches the shown name or the file name (with the
/// extension the shown name may hide): the better score, and the highlights in the shown name.
/// Shell namespace items (Recycle Bin, ...) match by their shown name only.
pub(super) fn search_match(
    name: &str,
    path: Option<&str>,
    query: &str,
) -> Option<(u32, Vec<std::ops::Range<usize>>)> {
    let shown = pecofence_core::matcher::match_name(name, query);
    let file = path
        .filter(|p| !shell::is_namespace_path(Path::new(p)))
        .and_then(|p| Path::new(p).file_name())
        .and_then(|n| pecofence_core::matcher::match_name(&n.to_string_lossy(), query));
    let score = shown
        .as_ref()
        .map(|m| m.score)
        .max(file.as_ref().map(|m| m.score))?;
    Some((score, shown.map(|m| m.ranges).unwrap_or_default()))
}

impl App {
    /// Registers / re-registers / drops the Peek hotkey to match the settings.
    pub(super) fn sync_peek_hotkey(&mut self) {
        self.sync_double_ctrl();
        // The settings page is recording a shortcut: `resume_hotkeys` syncs once it ends.
        if self.hotkeys_paused {
            return;
        }
        let peek = &self.state.config.settings.peek;
        // 「双击 Ctrl」 chosen: the combination stays in the settings but is not registered.
        let want = (peek.enabled && !peek.double_ctrl).then(|| peek.chosen_hotkey());
        // While a fallback is registered `want != peek_hotkey`, so every sync (startup, preset,
        // settings apply) retries the preferred combination first and switches back once free.
        if want == self.peek_hotkey {
            // Peek switched off, or to 「双击 Ctrl」, while no shortcut worked.
            self.apply_tray_wanted("peek shortcut");
            return;
        }
        let prev = self.peek_hotkey;
        let choice_changed = want != self.peek_hotkey_wanted;
        self.peek_hotkey_wanted = want;
        let hwnd = self.control.hwnd();
        if self.peek_hotkey.is_some() {
            hotkey::unregister(hwnd, HOTKEY_PEEK);
            self.peek_hotkey = None;
        }
        if let Some(h) = want {
            // The chosen combination first, then the fallbacks: Windows keeps Win+Space and
            // Win+Shift+Space (older files may name them), so a fallback keeps Peek usable.
            let registered = std::iter::once(h).chain(FALLBACKS).find(|c| {
                hotkey::register(hwnd, HOTKEY_PEEK, c.mods | hotkey::mods::NOREPEAT, c.vk)
            });
            self.peek_hotkey = registered;
            if registered != Some(h) {
                self.arm_held_retry("the Peek shortcut");
            }
            // Before the notices: with 「显示托盘图标」 off the icon stays while no shortcut
            // works (the notice names the tray menu) and leaves again once one does.
            self.apply_tray_wanted("peek shortcut");
            match registered {
                Some(c) => {
                    tracing::info!(hotkey = %c, "peek hotkey registered");
                    if c != h {
                        tracing::warn!(wanted = %h, "peek hotkey taken; using fallback");
                        // The user's choice stays in settings (it is retried on every sync);
                        // toast only when the effective combination actually changed.
                        if (Some(c) != prev || choice_changed)
                            && let Some(t) = &self.tray
                        {
                            t.show_info(
                                "PecoFence",
                                &pecofence_core::i18n::format(
                                    "“速览栅栏”改用 {1}：快捷键 {0} 已被系统或其他程序占用。",
                                    &[peek_hotkey_label(h), peek_hotkey_label(c)],
                                ),
                                false,
                            );
                        }
                    }
                }
                None => {
                    tracing::warn!("no peek hotkey combination is free");
                    if (prev.is_some() || choice_changed)
                        && let Some(t) = &self.tray
                    {
                        t.show_info(
                            "PecoFence",
                            pecofence_core::i18n::text(
                                "“速览栅栏”的快捷键都被占用了，请从托盘菜单使用。",
                            ),
                            true,
                        );
                    }
                }
            }
        }
    }

    /// Something was held by another process when PecoFence asked for it (`what`: the chosen
    /// Peek shortcut, the command line's pipe): it is asked for again after
    /// `HELD_RETRY_FIRST_MS`, then after twice that, up to once every `HELD_RETRY_MAX_MS`.
    /// Both were asked for only at the start and at a change of the settings: a previous copy
    /// that had not quite ended, or a program that let the keys go later, left this run on
    /// the fallback and without the command line until then (feedback #329).
    pub(super) fn arm_held_retry(&mut self, what: &'static str) {
        if self.held_retry_ms != 0 {
            return;
        }
        self.held_retry_ms = HELD_RETRY_FIRST_MS;
        tracing::info!(
            what,
            first_ms = HELD_RETRY_FIRST_MS,
            max_ms = HELD_RETRY_MAX_MS,
            "held by another process: it is asked for again later"
        );
        window::set_timer(self.control.hwnd(), TIMER_HELD_RETRY, HELD_RETRY_FIRST_MS);
    }

    /// `TIMER_HELD_RETRY`: see `arm_held_retry`.
    pub(super) fn retry_held(&mut self) {
        let hwnd = self.control.hwnd();
        window::kill_timer(hwnd, TIMER_HELD_RETRY);
        let after_ms = std::mem::take(&mut self.held_retry_ms);
        if self._ipc.is_none()
            && let Some(name) = self.ipc_pipe.clone()
        {
            self._ipc = IpcServer::start(&name, hwnd, self.ipc_pending.clone(), true);
            if self._ipc.is_some() {
                tracing::info!(after_ms, "the command line's pipe is free again: taken");
            }
        }
        let peek = &self.state.config.settings.peek;
        let want = (peek.enabled && !peek.double_ctrl).then(|| peek.chosen_hotkey());
        // The settings page records a shortcut: `resume_hotkeys` asks for all of them.
        if let Some(h) = want.filter(|_| !self.hotkeys_paused && want != self.peek_hotkey) {
            // On a fallback only the chosen one is news; with none, any of them.
            let free = self.hotkey_free(h)
                || (self.peek_hotkey.is_none() && FALLBACKS.iter().any(|c| self.hotkey_free(*c)));
            if free {
                tracing::info!(after_ms, wanted = %h, "a Peek shortcut is free again: asked for");
                self.sync_peek_hotkey();
                self.push_settings_state();
            }
        }
        let waits = (self._ipc.is_none() && self.ipc_pipe.is_some())
            || (want.is_some() && want != self.peek_hotkey);
        if waits {
            self.held_retry_ms = after_ms.saturating_mul(2).clamp(1, HELD_RETRY_MAX_MS);
            window::set_timer(hwnd, TIMER_HELD_RETRY, self.held_retry_ms);
        } else {
            tracing::info!(after_ms, "nothing is held by another process any more");
        }
    }

    /// Peek is on with a shortcut, and neither the chosen combination nor a fallback could be
    /// registered: the notice of that sends the user to the tray menu.
    pub(super) fn peek_without_shortcut(&self) -> bool {
        let peek = &self.state.config.settings.peek;
        peek.enabled && !peek.double_ctrl && self.peek_hotkey.is_none()
    }

    /// 「双击 Ctrl」 as Peek's shortcut: listened to while Peek is on and chosen, and not while
    /// the settings page records a shortcut (the taps would start a Peek).
    fn sync_double_ctrl(&self) {
        let peek = &self.state.config.settings.peek;
        crate::double_ctrl::set_enabled(
            peek.enabled && peek.double_ctrl && !self.hotkeys_paused,
            self.control.hwnd(),
        );
    }

    /// Whether `h` can be the Peek hotkey right now: it is ours already, or `RegisterHotKey`
    /// takes it (and it is released again at once).
    pub(super) fn peek_hotkey_free(&self, h: Hotkey) -> bool {
        self.peek_hotkey == Some(h) || self.hotkey_free(h)
    }

    /// Whether `RegisterHotKey` takes `h` (it is released again at once).
    pub(super) fn hotkey_free(&self, h: Hotkey) -> bool {
        let hwnd = self.control.hwnd();
        let free = hotkey::register(hwnd, HOTKEY_PROBE, h.mods | hotkey::mods::NOREPEAT, h.vk);
        if free {
            hotkey::unregister(hwnd, HOTKEY_PROBE);
        }
        free
    }

    /// The settings page started recording a shortcut: release ours so that pressing one
    /// reaches the page instead of starting a Peek or 「临时显示 Windows 桌面」.
    pub(super) fn pause_hotkeys(&mut self) {
        if self.hotkeys_paused {
            return;
        }
        let hwnd = self.control.hwnd();
        if self.peek_hotkey.is_some() {
            hotkey::unregister(hwnd, HOTKEY_PEEK);
        }
        if self.windows_desktop_hotkey.is_some() {
            hotkey::unregister(hwnd, HOTKEY_WINDOWS_DESKTOP);
        }
        self.drop_plugin_keys();
        self.hotkeys_paused = true;
        self.sync_double_ctrl();
    }

    /// Recording ended (or the settings window went away): register the shortcuts again.
    pub(super) fn resume_hotkeys(&mut self) {
        if !std::mem::take(&mut self.hotkeys_paused) {
            return;
        }
        let before = (self.peek_hotkey, self.windows_desktop_hotkey);
        let hwnd = self.control.hwnd();
        let again =
            |id: i32, h: Hotkey| hotkey::register(hwnd, id, h.mods | hotkey::mods::NOREPEAT, h.vk);
        // Another program took one meanwhile: the syncs below try again (Peek through its
        // fallbacks).
        if let Some(h) = self.peek_hotkey
            && !again(HOTKEY_PEEK, h)
        {
            self.peek_hotkey = None;
        }
        if let Some(h) = self.windows_desktop_hotkey
            && !again(HOTKEY_WINDOWS_DESKTOP, h)
        {
            self.windows_desktop_hotkey = None;
        }
        // Settings applied during the recording (pecofence-cli, say) take effect now.
        self.sync_peek_hotkey();
        self.sync_windows_desktop_hotkey();
        self.sync_plugin_keys();
        if (self.peek_hotkey, self.windows_desktop_hotkey) != before {
            self.push_settings_state();
        }
    }

    /// 「快捷键」 on the settings page: a recorded key press or a combination from the list
    /// (it replaces 「双击 Ctrl」). A combination that is refused or taken leaves the settings
    /// as they are and the page keeps recording.
    pub(super) fn set_peek_hotkey_from_page(&mut self, mods: u32, vk: u32) {
        let recording = self.hotkeys_paused;
        self.resume_hotkeys();
        let h = Hotkey::new(mods, vk);
        let refused = match h.check() {
            Err(problem) => Some(hotkey_problem_text(problem, h)),
            Ok(_) if self.state.config.settings.windows_desktop_hotkey() == Some(h) => {
                Some(pecofence_core::i18n::format(
                    "{0} 已经是“{1}”的快捷键，请换一个",
                    &[
                        peek_hotkey_label(h),
                        pecofence_core::i18n::text("临时显示 Windows 桌面").to_string(),
                    ],
                ))
            }
            Ok(_) if !self.peek_hotkey_free(h) => {
                tracing::info!(hotkey = %h, "peek hotkey refused: taken");
                Some(pecofence_core::i18n::format(
                    "{0} 已被 Windows 或其他程序占用，请换一个",
                    &[peek_hotkey_label(h)],
                ))
            }
            Ok(_) => None,
        };
        match &refused {
            Some(_) if recording => self.pause_hotkeys(),
            Some(_) => {}
            None => {
                let mut settings = self.state.config.settings.clone();
                settings.peek.set_hotkey(h);
                settings.peek.double_ctrl = false;
                self.apply_settings(settings, "settings");
                // The choice already in the settings changes nothing above, but while a
                // fallback stands in for it, it is free again now: switch back.
                let before = self.peek_hotkey;
                self.sync_peek_hotkey();
                if self.peek_hotkey != before {
                    self.push_settings_state();
                }
            }
        }
        if let Some(host) = &self.settings {
            host.post_json(
                &serde_json::json!({ "type": "peekHotkeyResult", "ok": refused.is_none(), "text": refused })
                    .to_string(),
            );
        }
    }

    /// `peekHotkey` of the settings state: the chosen shortcut, the one registered (`null`
    /// when Peek is off, 「双击 Ctrl」 is chosen or every combination is taken) and the quick
    /// choices.
    pub(super) fn peek_hotkey_json(&self) -> serde_json::Value {
        serde_json::json!({
            "chosen": hotkey_json(self.state.config.settings.peek.chosen_hotkey()),
            "active": self.peek_hotkey.map(hotkey_json),
            "presets": PRESETS.map(hotkey_json),
        })
    }

    /// `toggle_peek` for a key of the user's (the Peek's hotkey, Ctrl twice, a plugin's
    /// shortcut): a Peek that opens gets the keyboard also over the Start menu, Search and
    /// the other windows of Windows' shell, which close for it.
    pub(super) fn toggle_peek_by_key(&mut self) {
        self.peek_by_key = true;
        self.toggle_peek();
        self.peek_by_key = false;
    }

    /// Peek: fences float above everything (over a dimmer) until ended.
    pub(super) fn toggle_peek(&mut self) {
        if let Some(p) = self.peek.as_mut() {
            let now = Instant::now();
            if p.is_closing() {
                // Pressed again during the fade-out: dim again, nothing to rebuild. The fences
                // that were fading out fade back in on the next frame (any still held first
                // come over their window then).
                p.reopen(now);
                self.peek_from = self.peek_back.take();
                self.peek_raise_in = Some(0);
                window::set_timer(self.control.hwnd(), TIMER_PEEK_RAISE, PEEK_RAISE_LIMIT_MS);
                self.ctx.frames.request();
                self.show_search_with_peek();
            } else {
                self.end_peek("hotkey or tray menu");
            }
            return;
        }
        if self.fences.is_empty() {
            return;
        }
        self.note_search_dialog();
        pecofence_platform::hangwatch::part_now();
        // The desktop or a fence has the keyboard now: it gets it back when the user closes
        // the Peek (`end_peek`).
        let front = desktop::foreground_window();
        let ours = self.fences.values().any(|w| w.hwnd() == front)
            || self
                .anchor
                .borrow()
                .as_ref()
                .is_some_and(|a| a.is_desktop_window(front));
        self.peek_from = ours.then_some(front);
        // The Start menu or another window of Windows' shell closes for the Peek: the desktop.
        self.peek_front = Some(match desktop::window_band(front) {
            0 | 1 => front,
            _ => desktop::shell_window(),
        });
        self.peek_back = None;
        self.peek_left_held = None;
        self.peek_passed_over = None;
        let dim = self.state.config.settings.peek.dim;
        let overlay = match PeekOverlay::show(
            &self.peek_class,
            self.queue.clone(),
            self.control.hwnd(),
            dim,
            self.peek_by_key,
            &self.ctx.motion,
        ) {
            Ok(o) => o,
            Err(e) => {
                tracing::warn!(error = %e, "peek dimmer failed");
                return;
            }
        };
        let over = overlay.hwnds();
        let animating = overlay.animating(Instant::now());
        self.peek = Some(overlay);
        self.prefetch_lnk_targets();
        self.ctx.behavior.floating.set(true);
        self.redraw_for_floating();
        // A Peek that ended a moment ago may still wait to make its fences opaque.
        self.rest_peek_fades();
        let held = self.prepare_peek_fade();
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.hold_for_peek(&held);
            a.peek_only = self.peek_only;
            a.set_peek(true, &over);
        }
        if !held.is_empty() {
            self.peek_raise_in = Some(PEEK_RAISE_FRAMES);
            window::set_timer(self.control.hwnd(), TIMER_PEEK_RAISE, PEEK_RAISE_LIMIT_MS);
        }
        if animating || !held.is_empty() {
            self.ctx.frames.request();
        }
        if self.show_search_with_peek() {
            return;
        }
        // The search box's window is made once the Peek's own first frames are out.
        window::set_timer(
            self.control.hwnd(),
            TIMER_PEEK_SEARCH_READY,
            PEEK_SEARCH_READY_MS,
        );
    }

    /// `TIMER_PEEK_SEARCH_READY`: the search box's window is made, hidden, so that the first
    /// letter only has to show it. Not when the Peek is ending or the box is open already
    /// (a Peek started with the box, or a letter typed in its first moments).
    pub(super) fn prepare_peek_search(&mut self) {
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) || crate::peek_search::is_open() {
            return;
        }
        let dark = self.theme_mode == ThemeMode::Dark;
        crate::peek_search::prepare(self.queue.clone(), dark, &self.in_sight());
    }

    /// The fences another program's window hides completely do not pop up over it: each is made
    /// transparent here, raised `PEEK_RAISE_FRAMES` frames later (`raise_peek_held`), when
    /// that has reached the screen, and then fades in with the dimmer. A fence on visible
    /// desktop is left alone (it would blink). Returns the fences to hold back; none with
    /// animations off.
    fn prepare_peek_fade(&mut self) -> Vec<HWND> {
        if !self.ctx.motion.enabled() {
            return Vec::new();
        }
        let covered = self
            .anchor
            .borrow()
            .as_ref()
            .map(|a| a.covered_fences())
            .unwrap_or_default();
        let held: Vec<HWND> = self
            .fences
            .values()
            .filter(|w| self.peek_only.is_none_or(|only| only == w.hwnd()))
            .filter(|w| covered.contains(&w.hwnd()) && w.peek_fade_prepare())
            .map(|w| w.hwnd())
            .collect();
        tracing::debug!(
            covered = covered.len(),
            held = held.len(),
            fences = self.fences.len(),
            "peek: fences hidden by a window fade in with the dimmer"
        );
        held
    }

    /// `PEEK_RAISE_LIMIT_MS` after the Peek opened: fences that still wait for the frame
    /// clock's beats are raised now and fade in. Nothing to do when the beats came first, when
    /// the Peek is closing or over.
    pub(super) fn peek_raise_overdue(&mut self) {
        let Some(beats_left) = self.peek_raise_in.take() else {
            return;
        };
        tracing::debug!(
            beats_left,
            limit_ms = PEEK_RAISE_LIMIT_MS,
            "peek: the frame clock is slow to beat; covered fences raised at the limit"
        );
        self.raise_peek_held();
    }

    /// Frame tick of the Peek's fence fade: counts down to the raise of the held fences, then
    /// raises them and starts the fade-in. True while it still waits.
    pub(super) fn tick_peek_raise(&mut self) -> bool {
        match self.peek_raise_in {
            None => false,
            Some(0) => {
                self.peek_raise_in = None;
                self.raise_peek_held();
                false
            }
            Some(n) => {
                self.peek_raise_in = Some(n - 1);
                true
            }
        }
    }

    /// Frame tick after a Peek: counts down to `rest_peek_fades`. True while it still waits.
    pub(super) fn tick_peek_rest(&mut self) -> bool {
        match self.peek_rest_in {
            None => false,
            Some(0) => {
                self.rest_peek_fades();
                false
            }
            Some(n) => {
                self.peek_rest_in = Some(n - 1);
                true
            }
        }
    }

    /// Every fence the Peek faded is opaque again, with its shadow.
    fn rest_peek_fades(&mut self) {
        if self.peek_rest_in.take().is_some() {
            tracing::debug!("peek: faded fences opaque again");
        }
        for w in self.fences.values() {
            w.peek_fade_rest();
        }
    }

    /// The held fences come over the windows (transparent by now) and every fence the Peek
    /// took fades in.
    fn raise_peek_held(&mut self) {
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) {
            return;
        }
        let raised = self
            .anchor
            .borrow_mut()
            .as_mut()
            .is_some_and(|a| a.release_peek_held());
        if raised {
            // As after the dimmer's focus handoff: the search box stays over the fences.
            crate::peek_search::raise();
        }
        for w in self.fences.values() {
            w.peek_fade_in();
        }
    }

    /// The Peek starts to end: the fences that go back under a window fade out with the dimmer,
    /// and so do the fences it showed although they are hidden (隐藏所有栅栏): they faded only
    /// after the dimmer was gone, a second motion. Fences still held (never raised) stay as
    /// they are. Returns whether any fades.
    fn begin_peek_fade_out(&mut self) -> bool {
        self.peek_raise_in = None;
        // The anchor is asked first and let go: the fades below touch windows.
        let (covered, hidden_again): (Vec<HWND>, Vec<HWND>) = match self.anchor.borrow().as_ref() {
            Some(a) => (
                a.covered_fences()
                    .into_iter()
                    .filter(|f| !a.is_peek_held(*f))
                    .collect(),
                a.peek_shown_fences(),
            ),
            None => return false,
        };
        let fading = self
            .fences
            .values()
            .filter(|w| {
                (covered.contains(&w.hwnd()) || hidden_again.contains(&w.hwnd()))
                    && w.peek_fade_out()
            })
            .count();
        tracing::debug!(
            covered = covered.len(),
            hidden_again = hidden_again.len(),
            fading,
            "peek ending: fences that go back under a window or are hidden again fade out"
        );
        fading > 0
    }

    /// A file drag out of a fence started (`true`) or came back to a fence, the desktop or Esc
    /// (`false`) during the Peek: the dimmer and the search box fade out while it runs, so the
    /// window the file goes to shows as it is, and fade in again after it (the pointer passes
    /// through them meanwhile, see `peek::set_drag_click_through`).
    pub(super) fn peek_drag(&mut self, dragging: bool) {
        if let Some(p) = self.peek.as_mut() {
            p.set_dragging(dragging, Instant::now());
            crate::peek_search::set_dragging(dragging);
            self.ctx.frames.request();
        }
    }

    /// A drag out of a fence during the Peek was let go over another program's window, which
    /// takes the drop next (#238). File Explorer asks 「替换或跳过文件」 when the name is taken,
    /// and our thread waits inside the drop for the answer: no frame and no message of ours
    /// runs until then, so a fade would never finish, and the dimmer and the floating fences
    /// would stay above the question and take its clicks. The Peek ends at once instead; the
    /// dimmer is already faded out for the drag, so nothing jumps.
    pub(super) fn end_peek_for_drop(&mut self) {
        let Some(p) = self.peek.as_ref() else {
            return;
        };
        tracing::info!(
            closing = p.is_closing(),
            "peek: a file goes to another window; ending the peek before the drop"
        );
        self.end_peek("file dropped on another window");
        self.end_peek_now();
    }

    /// Whether `front` is a window of the Peek: a dimmer, a fence, the search box or another
    /// window of PecoFence's that shows over the desktop (`DesktopAnchor::is_own_overlay`).
    fn peek_window_in_front(&self, front: HWND) -> bool {
        self.peek.as_ref().is_some_and(|p| p.contains(front))
            || (self.anchor.borrow().as_ref()).is_some_and(|a| a.is_own_overlay(front))
    }

    /// The Peek's dimmer went to another place among the windows (`WM_WINDOWPOSCHANGED` with
    /// a new order): the fences, and the search box over them, go back above it. Windows
    /// raises the dimmer when it makes it the foreground window, with or without a change of
    /// the focus, and that can land after the last time the fences were put above it.
    pub(super) fn on_peek_mask_moved(&mut self, dimmer: HWND) {
        if !self
            .peek
            .as_ref()
            .is_some_and(|p| p.contains(dimmer) && !p.is_closing())
        {
            return;
        }
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.reanchor("peek mask moved");
        }
        crate::peek_search::raise();
    }

    /// A window of the Peek (the search box, the dimmer) lost the keyboard to a window of
    /// another thread (`Command::PeekKeyboardLeft`; `late`: the one look 30 ms after it), in a
    /// Peek in which a window's coming to the front was passed over because a window of the
    /// Peek was in front by the time it was handled (`peek_passed_over`). That window can take
    /// the foreground once more, and Windows sends no second event for it: Listary's launcher,
    /// which opens at Ctrl twice as the Peek does, took the foreground 21 to 30 ms after the
    /// Peek began, the Peek took it back 1 to 13 ms later (the dimmer's claim, or the search
    /// box's as the dimmer's hand-over ended, `on_peek_focused`), and the launcher took it
    /// again 15 to 85 ms after that. The Peek stayed open under it, without the keyboard.
    /// The loss of the keyboard is the one sign of that second taking: the window in front
    /// then goes through `DesktopAnchor::on_foreground` as the change it is, unless its event
    /// did come since (`told`: the window under a Start menu that closed for the Peek comes to
    /// the front twice, with an event each time).
    pub(super) fn peek_keyboard_left(&mut self, late: bool) {
        let Some(passed) = self.peek_passed_over else {
            return;
        };
        if !self.peek.as_ref().is_some_and(|p| !p.is_closing()) {
            return;
        }
        let front = desktop::foreground_window();
        let ours = self.peek_window_in_front(front);
        let told =
            (self.anchor.borrow().as_ref()).is_some_and(|a| a.told_of_front_since(front, passed));
        tracing::info!(
            late,
            ours,
            told,
            class = %desktop::class_name(front),
            "peek: a window of the Peek lost the keyboard after a window's coming to the front was passed over; the window in front decides"
        );
        if front.0.is_null() {
            // The window that takes the keyboard is not active yet: one look later.
            if !late {
                window::set_timer(self.control.hwnd(), TIMER_PEEK_FRONT, PEEK_FRONT_LATE_MS);
            }
            return;
        }
        if ours || told {
            // The Peek took the keyboard back meanwhile, or the event is handled already.
            return;
        }
        self.peek_passed_over = None;
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.on_foreground(front);
        }
    }

    /// The asynchronous focus handoff may have raised the topmost dimmer above the fences.
    /// Reapply the Peek band only if this completion belongs to the current overlay.
    pub(super) fn on_peek_focused(&mut self, dimmer: HWND) {
        if !self.peek.as_ref().is_some_and(|p| p.contains(dimmer)) {
            return;
        }
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            // The Peek took the keyboard from the Start menu or another window of Windows' shell:
            // the fences are no-activate windows again at once (a window of ours in front is not
            // reported by the foreground hook, and a press on a fence that still counted as an
            // ordinary window would take the keyboard from the dimmer).
            a.fences_follow_flyout("peek focused");
            a.reanchor("peek focused");
        }
        crate::peek_search::raise();
        // A window that came to the front while the Peek took the keyboard (`end_peek`): it ends
        // the Peek now when it is still in front.
        if !crate::peek::taking_foreground()
            && let Some(reason) = self.peek_left_held.take()
        {
            let front = desktop::foreground_window();
            let ours = self.peek_window_in_front(front);
            tracing::info!(
                reason,
                ours,
                class = %desktop::class_name(front),
                "peek: the keyboard is taken; what came to the front meanwhile ends the Peek when it is still there"
            );
            if !ours && !front.0.is_null() {
                return self.end_peek(reason);
            }
            self.peek_passed_over = Some(Instant::now());
        }
        // The dimmer's focus handoff runs on another thread and can land after the search box
        // took the keyboard (double Ctrl opens both at once): give it back to the box, or
        // Enter, Backspace and the arrows would go to the dimmer. Once a fence was clicked in
        // this Peek the dimmer has the keyboard for that fence (`peek_keys_to_fence`).
        if !crate::peek::has_key_fence() {
            // In the Peek of a web plugin's shortcut its page has it.
            let open = self.peek.as_ref().is_some_and(|p| !p.is_closing());
            let plugin = self.peek_plugin.filter(|_| open);
            if !plugin.is_some_and(|f| self.focus_plugin_page(f)) {
                crate::peek_search::focus();
            }
        }
    }

    /// A mouse button went down in a fence while the search box had the keyboard (a Peek by
    /// double Ctrl opens with the box; feedback #240: Delete on the file just clicked went to
    /// the empty box). The dimmer takes the keyboard and hands the keys on to that fence, as
    /// in a Peek without the box; the box stays open, and typing goes back into it
    /// (`peek_search_type`). The same when an arrow key or Tab in the empty box has gone into
    /// a fence (`peek_search::on_key`).
    pub(super) fn peek_keys_to_fence(&mut self) {
        let peeking = self.peek.as_ref().filter(|p| !p.is_closing());
        // A note's editor or a name box the same press opened has the keyboard by now.
        let from_box = crate::peek_search::has_keyboard();
        // No window has it: the press closed the Start menu this Peek began under.
        let from_nobody = desktop::foreground_window().0.is_null();
        let taken = (from_box || from_nobody) && peeking.is_some_and(|p| p.take_keys_from_box());
        tracing::info!(
            peeking = peeking.is_some(),
            from_box,
            from_nobody,
            taken,
            "peek: a fence was pressed, or entered by a key, while the search box or no window had the keyboard; the keys go to that fence"
        );
    }

    /// `pecofence-cli peek start --search`: Peek with `text` in its search box (started when it
    /// is not running, the text replaced when the box is open). False without fence windows.
    pub(super) fn peek_search_text(&mut self, text: &str) -> bool {
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) {
            self.toggle_peek();
        }
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) {
            return false;
        }
        if crate::peek_search::is_open() {
            crate::peek_search::set_text(text);
        } else {
            self.open_peek_search(text);
        }
        self.update_peek_search();
        true
    }

    /// Characters typed on the dimmer: open the search box with them, or add them to it.
    pub(super) fn peek_search_type(&mut self, text: &str) {
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) {
            return;
        }
        if crate::peek_search::is_open() {
            // The dimmer had the keyboard for a clicked fence: typing is for the box again.
            crate::peek_search::append(text);
            crate::peek_search::focus();
        } else {
            self.open_peek_search(text);
        }
        self.update_peek_search();
    }

    /// 打开速览时显示搜索框: the Peek that starts brings its empty search box. Not a Peek of one
    /// plugin's window (its shortcut), whose keys are the plugin's, and not one opened while a
    /// file of another program is held: it is to go into a fence, which the box might cover.
    /// False when it brings none.
    fn show_search_with_peek(&mut self) -> bool {
        if !self.state.config.settings.peek.show_search || self.peek_only.is_some() {
            return false;
        }
        if window::primary_button_down_async() {
            tracing::info!("peek: a mouse button is held, no search box until something is typed");
            return false;
        }
        tracing::info!("peek: the search box shows before anything is typed");
        self.open_empty_search();
        true
    }

    /// The search box with nothing typed yet.
    pub(super) fn open_empty_search(&mut self) {
        if !crate::peek_search::is_open() {
            self.open_peek_search("");
            self.update_peek_search();
        }
    }

    /// Opens the search box with `text`: in the upper middle of the screen, or beside the
    /// fences in sight when it would cover one there.
    pub(super) fn open_peek_search(&mut self, text: &str) {
        let dark = self.theme_mode == ThemeMode::Dark;
        crate::peek_search::open(text, self.queue.clone(), dark, &self.in_sight());
    }

    /// What the search box keeps clear of as it opens.
    fn in_sight(&self) -> crate::peek_search::InSight {
        crate::peek_search::InSight {
            fences: self.fence_plates(|_| true),
            icons: (self.fences.values())
                .filter(|w| desktop::is_visible(w.hwnd()) && w.is_desktop_arranged())
                .flat_map(|w| w.icon_rects())
                .collect(),
        }
    }

    /// Screen rectangles of the fences in sight that `pick` takes, for the search box to keep
    /// clear of. A 「桌面」 arranged like the desktop is left out: it has no plate, and its
    /// window spans all its loose icons, wherever they are.
    fn fence_plates(&self, pick: impl Fn(&FenceId) -> bool) -> Vec<RECT> {
        self.fences
            .iter()
            .filter(|(id, w)| desktop::is_visible(w.hwnd()) && !w.is_desktop_arranged() && pick(id))
            .map(|(_, w)| w.rect())
            .collect()
    }

    /// Re-runs the search for the text in the box over every fence, its hidden tabs and rolled-up
    /// fences included. The highlighted match stays if it still matches, else the first one
    /// (fences in reading order: left to right, then top down; tabs in strip order).
    pub(super) fn update_peek_search(&mut self) {
        let typed = crate::peek_search::query().unwrap_or_default();
        if typed.is_empty() {
            self.show_search_cue();
        }
        let query = typed.trim().to_lowercase();
        self.rank_fence_matches(&query);
        // The first matches of this search: a box that covers a fence holding some moves
        // aside, this once (typing on never moves it).
        if !self.search.placed && !self.peek_hits.is_empty() {
            self.search.placed = true;
            let holding =
                self.fence_plates(|id| self.peek_hits.iter().any(|(host, _, _)| host == id));
            crate::peek_search::keep_clear(&holding);
        }
        self.schedule_everything(typed.trim());
        self.refresh_search_rows();
        crate::peek_search::rows_shown_for_change();
    }

    /// Shows the matches: each fence switches to the tab holding its highlighted match, else
    /// stays on its tab if that has matches, else moves to the first tab that has some (the tab
    /// it showed before comes back once it has none, and when the search ends). Then the marks
    /// go to every fence and the match count to the box.
    pub(super) fn show_peek_hits(&mut self, searching: bool) {
        let started = std::time::Instant::now();
        self.show_peek_hits_now(searching);
        crate::peek_search::slow_stage("fence_marks", started);
    }

    fn show_peek_hits_now(&mut self, searching: bool) {
        let current = self.peek_hits.get(self.peek_hit).copied();
        let hosts: Vec<FenceId> = self.fences.keys().copied().collect();
        for host in hosts {
            let shown = self.state.active_tab_of(host);
            let before = self.peek_tabs.get(&host).copied().unwrap_or(shown);
            let tabs_with_hits: Vec<FenceId> = self
                .peek_hits
                .iter()
                .filter(|(h, _, _)| *h == host)
                .map(|&(_, tab, _)| tab)
                .collect();
            let want = match current {
                Some((h, tab, _)) if h == host => tab,
                _ if tabs_with_hits.is_empty() || tabs_with_hits.contains(&before) => before,
                _ => tabs_with_hits[0],
            };
            if want != shown {
                self.peek_tabs.entry(host).or_insert(before);
                self.switch_tab(host, want);
            }
            if want == before {
                self.peek_tabs.remove(&host);
            }
        }
        for (id, w) in &self.fences {
            let shown = self.state.active_tab_of(*id);
            let marks = searching.then(|| {
                let mut tab_hits: HashMap<FenceId, usize> = HashMap::new();
                for &(_, tab, _) in self.peek_hits.iter().filter(|(host, _, _)| host == id) {
                    *tab_hits.entry(tab).or_default() += 1;
                }
                SearchMarks {
                    matches: self
                        .peek_hits
                        .iter()
                        .filter(|(host, tab, _)| host == id && *tab == shown)
                        .map(|&(_, _, item)| item)
                        .collect(),
                    current: current
                        .filter(|(host, _, _)| host == id)
                        .map(|(_, _, item)| item),
                    tab_hits,
                }
            });
            w.set_search_marks(marks);
        }
        let rows = self
            .search
            .rows
            .iter()
            .filter(|r| {
                !matches!(
                    r,
                    super::search::RowKind::ShowAll | super::search::RowKind::ToDesktop
                )
            })
            .count();
        // The bottom bar says how many there are; the box says it only when there are none.
        let status = if searching && rows == 0 {
            pecofence_core::i18n::text("没有匹配的文件").to_string()
        } else {
            String::new()
        };
        crate::peek_search::set_status(&status);
    }

    /// Closes the search box, puts back the tabs it switched and draws every fence as usual
    /// again (fences it expanded roll back up).
    fn end_peek_search(&mut self) {
        window::kill_timer(self.control.hwnd(), TIMER_PEEK_SEARCH_READY);
        crate::peek_search::drop_prepared();
        crate::peek_search::close();
        self.peek_hits.clear();
        self.peek_hit = 0;
        let (dialog, before) = (self.search.dialog, self.search.before);
        let waited = self.search.asked_at.is_some();
        self.search = Default::default();
        // Smart fences that waited for an answer the closed search box will not get.
        if waited {
            self.ask_next_smart();
        }
        // What was in front stays noted until the next Peek notes it again.
        self.search.dialog = dialog;
        self.search.before = before;
        window::kill_timer(self.control.hwnd(), TIMER_EVERYTHING);
        for (host, tab) in std::mem::take(&mut self.peek_tabs) {
            if self.state.active_tab_of(host) != tab {
                self.switch_tab(host, tab);
            }
        }
        for w in self.fences.values() {
            w.set_search_marks(None);
        }
    }

    /// Ends the peek the way the user sees it: the dimmer fades out (83 ms) while the fences
    /// stay in the topmost band, then `end_peek_now` runs from the frame tick. Repeated calls
    /// during the fade are no-ops. `reason` (a fixed text) goes to the log.
    pub(super) fn end_peek(&mut self, reason: &'static str) {
        let now = Instant::now();
        if self.peek.as_ref().is_none_or(|p| p.is_closing()) {
            return;
        }
        if PEEK_FOCUS_LOST.contains(&reason) {
            // While the Peek takes the keyboard (`peek::taking_foreground`): a Peek opened by a
            // key closes the Start menu or another window of Windows' shell for that
            // (`window::claim_foreground_from_shell`), and the window under it comes to the
            // front for some milliseconds. Decided when the keyboard is taken
            // (`on_peek_focused`).
            if crate::peek::taking_foreground() {
                tracing::info!(
                    reason,
                    "peek: a window came to the front while the Peek takes the keyboard; decided when that is done"
                );
                self.peek_left_held = Some(reason);
                return;
            }
            // The same change, reported after the Peek got the keyboard. Not after an open
            // made from this Peek (`peek_open`): then it is the opened window's request, which
            // Windows refused because a press on a fence came after the open. Kept, the Peek
            // stayed over that window, dimmed behind it, until the user ended it (GitHub #273);
            // it ends as it does when the opened window comes to the front.
            let front = desktop::foreground_window();
            if reason == "another window came to the front"
                && self.peek_window_in_front(front)
                && self.peek_open.is_none()
            {
                tracing::info!(
                    reason,
                    class = %desktop::class_name(front),
                    "peek: a window of the Peek is in front by now; peek kept"
                );
                // That window can take the foreground once more, without a second event
                // (`peek_keyboard_left`).
                self.peek_passed_over = Some(Instant::now());
                return;
            }
        }
        let Some(p) = self.peek.as_mut() else {
            return;
        };
        // The Start menu closed for this Peek a moment ago: Windows brings the window that was
        // under it to the front. Keep the Peek and take the keyboard back.
        if PEEK_FOCUS_LOST.contains(&reason) && crate::peek::shell_closed_within(PEEK_SHELL_SETTLE)
        {
            let front = desktop::foreground_window();
            tracing::info!(
                reason,
                class = %desktop::class_name(front),
                "peek: the window under the shell window that closed for the Peek came to the front; peek kept, the keyboard is taken back"
            );
            p.take_focus(self.control.hwnd());
            return;
        }
        // Windows 10 can make the desktop the foreground window about a second after a click
        // on it that came just before the Peek's shortcut. That click was no move away from the
        // Peek (the dimmer covers the desktop, so a click during the Peek never reaches it):
        // keep the Peek and take the keyboard back.
        let age = p.age(now);
        if PEEK_FOCUS_LOST.contains(&reason) && age < PEEK_LATE_DESKTOP {
            let front = desktop::foreground_window();
            if self
                .anchor
                .borrow()
                .as_ref()
                .is_some_and(|a| a.is_desktop_window(front))
            {
                tracing::info!(
                    reason,
                    ms = age.as_millis() as u64,
                    "desktop came to the front just after the peek began; peek kept"
                );
                p.take_focus(self.control.hwnd());
                return;
            }
        }
        tracing::info!(reason, "peek ending");
        // Closed by the user with nothing opened: the keyboard goes back where it was.
        self.peek_back = self
            .peek_from
            .take()
            .filter(|_| PEEK_CLOSED_BY_USER.contains(&reason));
        if !PEEK_CLOSED_BY_USER.contains(&reason) {
            self.peek_front = None;
        }
        // Before the search box closes below.
        self.peek_open_stands_alone();
        if !self.ctx.motion.enabled() {
            self.end_peek_now();
            return;
        }
        let fences_fade = self.begin_peek_fade_out();
        let Some(p) = self.peek.as_mut() else {
            return;
        };
        p.begin_close(now, fences_fade);
        let finished = p.close_finished(now);
        self.end_peek_search();
        if finished {
            self.end_peek_now();
        } else {
            self.ctx.frames.request();
        }
    }

    /// Ends the peek at once (layout rebuilds, config swaps, shutdown).
    /// After `floating` changed: only the fences that float differently are redrawn. Redrawing
    /// every fence took 15 to 20 ms in the last frame of the Peek's fade out on a 4K screen.
    fn redraw_for_floating(&self) {
        let started = Instant::now();
        let redrawn = self
            .fences
            .values()
            .filter(|w| w.redraw_for_floating())
            .count();
        tracing::debug!(
            floating = self.ctx.behavior.floating.get(),
            redrawn,
            fences = self.fences.len(),
            ms = crate::share_log::millis(started.elapsed()),
            "fences redrawn for the Peek"
        );
    }

    /// The Peek ends, and a search result was opened from it a moment ago (`peek_open`): the
    /// open's hidden owner belongs to the search box, which goes with the Peek and would take
    /// it along (it goes when its own fade is over, before or after the dimmer's). The owner
    /// stands alone and takes the foreground now, so that what Windows shows for the open
    /// later, the UAC prompt of a program that asks for administrator rights, has an owner in
    /// front; nothing gets the foreground back afterwards. The Peek fades as it did. GitHub
    /// #284: the prompt waited in the taskbar whenever it came after the Peek's windows had
    /// gone (5 of 5 with the prompt's program held for 0.6 s; about 1 in 10 without).
    fn peek_open_stands_alone(&mut self) {
        let Some(owner) = self.peek_open.take() else {
            return;
        };
        let there = desktop::is_window(owner);
        let took = there && window::open_owner_stands_alone(owner);
        if there {
            self.peek_back = None;
        }
        tracing::info!(
            there,
            took,
            "peek ends with an open made from its search box: the open's hidden owner stands alone and takes the foreground (there: false, Windows had answered the open already; took: false, the UAC prompt may wait in the taskbar)"
        );
    }

    pub(super) fn end_peek_now(&mut self) {
        if self.peek.is_none() {
            return;
        }
        let started = Instant::now();
        self.peek_open_stands_alone();
        self.end_peek_search();
        let searched = Instant::now();
        self.ctx.behavior.floating.set(false);
        self.redraw_for_floating();
        let redrawn = Instant::now();
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.set_peek(false, &[]);
        }
        // The fences the Peek faded are back under the windows: they become opaque again a few
        // frames later (`PEEK_REST_FRAMES`), at once when nothing animates.
        self.peek_raise_in = None;
        if self.ctx.motion.enabled() && self.fences.values().any(|w| w.peek_faded()) {
            self.peek_rest_in = Some(PEEK_REST_FRAMES);
            self.ctx.frames.request();
        } else {
            self.rest_peek_fades();
        }
        let anchored = Instant::now();
        // Dropping the windows destroys them (after the fences left the topmost band).
        self.peek = None;
        self.peek_from = None;
        self.peek_only = None;
        self.peek_plugin = None;
        // A web plugin's page has the keyboard (its shortcut, a click in it) and would keep it
        // under the windows, with everything typed next.
        let front = desktop::foreground_window();
        if let Some(before) = self.peek_front.take()
            && self.fences.values().any(|w| w.hwnd() == front)
        {
            let started = Instant::now();
            let given = window::claim_foreground(before);
            let ms = crate::share_log::millis(started.elapsed());
            tracing::info!(
                given,
                ms,
                "peek ended: the keyboard goes from a fence back to the window that had it"
            );
        }
        // A Peek opened from the desktop (or a fence) and closed by the user: the keyboard
        // goes back there. With the dimmer gone Windows gave it to the next window in line,
        // the taskbar, and the arrow keys moved through the taskbar's buttons.
        if let Some(back) = self.peek_back.take() {
            let front = desktop::foreground_window();
            let class = desktop::class_name(front);
            // A card on screen (the undo card, a tip) is the next window in line as well:
            // Windows gave it the keyboard, the card showed no mark and took no key. A card
            // the user went to with F6 has a button with the focus mark and keeps the keys.
            let card = self
                .notices()
                .any(|n| n.hwnd() == front && !n.has_keyboard());
            // The search box that Esc closed still has the keyboard while it fades out; when
            // it is gone the keyboard goes to the next window in line all the same.
            let search = class == "PecoFence.PeekSearch";
            // Explorer keeps the window of Windows 11's desktop menu, empty, once that menu was
            // open: it can be the next in line, too.
            let menu = crate::anchor::is_desktop_menu_host(front);
            let taskbar = front.0.is_null() || card || search || menu || class == "Shell_TrayWnd";
            let given = taskbar && window::claim_foreground(back);
            tracing::debug!(
                taskbar,
                card,
                search,
                menu,
                given,
                "peek ended: the keyboard goes back to where it was"
            );
        }
        // The dimmer had the keyboard and passed the keys on to a fence (Tab, the arrows), so
        // that fence gets no WM_KILLFOCUS now: its focus ring goes with the Peek. It stayed on
        // an icon while the keys went to the window that came to the front.
        let front = desktop::foreground_window();
        let rings = self
            .fences
            .values()
            .filter(|w| w.hwnd() != front && w.keyboard_left())
            .count();
        let ms = crate::share_log::millis;
        tracing::debug!(
            search_ms = ms(searched - started),
            redraw_ms = ms(redrawn - searched),
            zorder_ms = ms(anchored - redrawn),
            dimmer_ms = ms(anchored.elapsed()),
            rings,
            "peek ended"
        );
    }
}
