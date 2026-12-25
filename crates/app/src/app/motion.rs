//! Frame-clock plumbing and window lifetime around fades / GPU recovery.

use super::*;
use pecofence_platform::dwm;

/// Debug-only fault injection (`--test-script device-lost <n>`): the next `n` device rebuilds
/// fail as a driver reset in progress would make them.
#[cfg(debug_assertions)]
pub(super) static TEST_FAILING_RECOVERIES: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// GPU memory (dedicated plus shared) this process may gain over its baseline before an idle
/// point rebuilds the render stack to hand it back (`hand_back_gpu_memory`).
const GPU_REBUILD_GROWTH: u64 = 64 << 20;
/// The same for software rendering (WARP, the basic display adapter of a virtual machine), whose
/// surfaces live in this process's own memory and show in its private commit: rolling a fence up
/// and down kept 35 to 65 KB there each time, which only a rebuild gave back.
const SOFTWARE_REBUILD_GROWTH: u64 = 8 << 20;
/// The shortest time between two of those rebuilds.
const GPU_REBUILD_MIN_GAP: Duration = Duration::from_secs(300);

/// The graphics device of an idle rebuild while a thread of its own makes it
/// (`hand_back_gpu_memory`), with what the rebuild's log line says of the moment it was asked.
pub(super) struct PendingDevice {
    made: std::sync::mpsc::Receiver<windows_core::Result<pecofence_render::stack::DeviceAhead>>,
    asked: Instant,
    /// The stack's device when it was asked for: a device loss meanwhile makes it stale.
    generation: u32,
    software: bool,
    baseline: u64,
    before: u64,
    /// The device once it has come, while the wallpaper's pictures are decoded for it
    /// (`glass_pictures_ready`, Liquid Glass).
    arrived: Option<pecofence_render::stack::DeviceAhead>,
}

impl App {
    /// A fence window that is no longer needed (deleted, merged into another window as a tab)
    /// fades out before it is destroyed; until then it lives in `dying`.
    pub(super) fn retire_window(&mut self, w: FenceWindow) {
        self.forget_selected_window(w.hwnd());
        if w.retire() {
            self.dying.push(w);
        }
        // Its icons may be needed nowhere now: the GPU trim prunes them (see `prune_icons`).
        arm_gpu_trim(self.control.hwnd(), GPU_TRIM_IDLE_MS);
    }

    /// `DXGI_ERROR_DEVICE_REMOVED`: rebuild the device, drop GPU bitmaps, recreate every surface.
    /// A failure (the driver is still resetting) is retried on a timer: a window that lost its
    /// device reports it only once, so nothing else would ever try again. When WARP had to
    /// stand in for the GPU, the retries ask for the hardware device again until they have
    /// backed off to their longest wait (about half a minute).
    pub(super) fn recover_device(&mut self) {
        let back_to_gpu =
            self.ctx.stack.on_fallback_warp() && self.device_retry_ms < DEVICE_RETRY_MAX_MS;
        if !self.fences.values().any(|w| w.device_lost()) && !back_to_gpu {
            self.device_retry_ms = DEVICE_RETRY_FIRST_MS;
            return;
        }
        if !self.glass_pictures_ready(Self::recover_device) {
            return;
        }
        if let Err(e) = self.rebuild_render_stack(None) {
            tracing::error!(error = %e, "render stack recovery failed");
            self.schedule_device_retry();
            return;
        }
        if self.fences.values().any(|w| w.device_lost()) || self.ctx.stack.on_fallback_warp() {
            // A window got no new surfaces (logged there), or WARP draws: rebuild everything
            // again later.
            self.schedule_device_retry();
        } else {
            self.device_retry_ms = DEVICE_RETRY_FIRST_MS;
        }
    }

    /// Arms the recovery retry unless one is pending; each armed retry waits twice as long as
    /// the previous one, up to `DEVICE_RETRY_MAX_MS`. The windows queue one request each, so a
    /// burst of failures within one batch arms a single retry.
    fn schedule_device_retry(&mut self) {
        if self.device_retry_pending {
            return;
        }
        self.device_retry_pending = true;
        tracing::info!(ms = self.device_retry_ms, "GPU recovery retry scheduled");
        window::set_timer(
            self.control.hwnd(),
            TIMER_DEVICE_RETRY,
            self.device_retry_ms,
        );
        self.device_retry_ms = (self.device_retry_ms * 2).min(DEVICE_RETRY_MAX_MS);
    }

    /// TIMER_DEVICE_RETRY fired.
    pub(super) fn retry_device_recovery(&mut self) {
        self.device_retry_pending = false;
        self.recover_device();
    }

    /// Before the render stack is rebuilt under Liquid Glass: the wallpaper's full pictures are
    /// back in the backdrops. They leave memory when they are uploaded, a new device needs them
    /// again, and the draw that uploads them decoded the wallpaper once more on this thread
    /// (the device's recovery took 90 to 106 ms on a test box where Fluent takes under 20).
    /// False: a worker thread decodes them now, and `again` (the caller) runs when they are
    /// in place. True: nothing to wait for, or no thread: the draw decodes, as before.
    fn glass_pictures_ready(&mut self, again: fn(&mut App)) -> bool {
        match self.glass_pictures.take() {
            Some(true) => return true,
            // One decode at a time: every window reports its lost device.
            Some(false) => {
                self.glass_pictures = Some(false);
                return false;
            }
            None => {}
        }
        let sets = self.ctx.backdrops.borrow().clone();
        let gone =
            (sets.acrylic.iter()).any(|b| b.gpu.as_ref().is_some_and(|g| g.retained_bytes() == 0));
        let (Some(snapshot), Some(signature)) =
            (self.last_wallpaper.clone(), self.wallpaper_sig.clone())
        else {
            return true;
        };
        let theme = *self.ctx.theme.borrow();
        let recipes = visuals::monitor_recipes(&theme, &snapshot, &self.live);
        let same = visuals::backdrop_signature(&snapshot, &self.live) == signature
            && recipes.len() == sets.acrylic.len();
        tracing::debug!(
            gone,
            same,
            monitors = recipes.len(),
            "render stack rebuild: are the wallpaper's full pictures gone (uploaded), and are the backdrops still the ones of the last wallpaper read"
        );
        if !gone || !same {
            return true;
        }
        let generation = self.wallpaper_cache.generation();
        let started = self.decode_pictures(recipes, "new graphics device", move |app, _, images| {
            // Back into the backdrops they were uploaded from, unless those were replaced.
            let sets = app.ctx.backdrops.borrow().clone();
            let current = app.wallpaper_sig.as_deref() == Some(signature.as_str())
                && generation == app.wallpaper_cache.generation();
            let restored = images.is_ok() && current;
            if let (Ok(images), true) = (images, current) {
                for (backdrop, image) in sets.acrylic.iter().zip(images) {
                    if let Some(gpu) = &backdrop.gpu {
                        gpu.restore(image);
                    }
                }
            }
            tracing::info!(
                restored,
                "render stack rebuild: the wallpaper's full pictures were decoded on a worker thread first (not restored: the draw decodes them, as before)"
            );
            app.glass_pictures = Some(true);
            again(app);
        });
        self.glass_pictures = started.then_some(false);
        !started
    }

    /// A new GPU device (`made` ahead on another thread, or made here), then new surfaces for
    /// every window, redrawn at once.
    fn rebuild_render_stack(
        &mut self,
        made: Option<pecofence_render::stack::DeviceAhead>,
    ) -> windows_core::Result<()> {
        // Streams hold textures on the old device: drop them before it goes.
        self.stop_live_streams(true);
        self.rebuild_stack(made)?;
        // The new device may be another kind (the hardware one failed and WARP took over).
        self.ctx
            .behavior
            .software_rendering
            .set(self.ctx.stack.software());
        dwm::set_steps_wait(!self.ctx.stack.software());
        self.ctx.bitmaps.borrow_mut().clear();
        // Liquid Glass: the wallpapers prepared for the other virtual desktops had their full
        // pictures uploaded to the old device too, and a switch to one of them would decode it
        // on this thread. They are dropped and prepared again by the worker.
        if self.ctx.theme.borrow().liquid_glass {
            let current = self.ctx.backdrops.borrow().clone();
            self.wallpaper_cache.clear();
            if let Some(signature) = self.wallpaper_sig.clone() {
                self.wallpaper_cache.insert(signature, current);
            }
            window::set_timer(
                self.control.hwnd(),
                TIMER_WALLPAPER_PREWARM,
                WALLPAPER_PREWARM_DELAY_MS,
            );
        }
        self.ctx.chrome.forget_text_layouts();
        for w in self.fences.values() {
            w.recreate_surfaces(&self.ctx.stack);
        }
        self.redraw_notices();
        // Fresh streams on the new device, for a live wallpaper still on screen.
        self.arm_live_frame_timer();
        Ok(())
    }

    fn rebuild_stack(
        &self,
        made: Option<pecofence_render::stack::DeviceAhead>,
    ) -> windows_core::Result<()> {
        #[cfg(debug_assertions)]
        {
            use std::sync::atomic::Ordering;
            if TEST_FAILING_RECOVERIES
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                    0x887A_0005_u32 as i32, // DXGI_ERROR_DEVICE_REMOVED
                )));
            }
        }
        // Windows that lost their device draw at once, with WARP while the driver still
        // resets. A rebuild nothing waits for (back to the GPU, handing back GPU memory) keeps
        // the current device unless the hardware one can be created.
        if let Some(mut made) = made {
            let shadows = made.shadows.take();
            self.ctx.stack.recover_with(made)?;
            if let Some(shadows) = shadows {
                self.ctx.chrome.take_over_shadows(shadows);
            }
            return Ok(());
        }
        let lost = self.fences.values().any(|w| w.device_lost());
        self.ctx.stack.recover(lost)
    }

    /// Drawing has been quiet for `GPU_TRIM_IDLE_MS`. An animation still running keeps its
    /// caches and the check is retried: composition-only runs (fades) never draw to re-arm it.
    /// A run whose last frame is over a second old has stalled and does not block the trim.
    pub(super) fn trim_gpu_if_idle(&mut self) {
        if self
            .frame_prev
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            arm_gpu_trim(self.control.hwnd(), GPU_TRIM_IDLE_MS);
            return;
        }
        // The lens of a button the pointer has left (Liquid Glass), which a fence at rest kept
        // until its next frames.
        let lenses: usize = self.fences.values().map(|w| w.drop_idle_glass()).sum();
        if lenses > 0 {
            tracing::debug!(lenses, "glass lenses of controls no longer drawn dropped");
        }
        // Before the trim, which then frees the GPU memory of the bitmaps dropped here.
        self.prune_icons();
        self.read_docked_icons();
        self.ctx.bitmaps.borrow_mut().prune_wallpapers();
        // Diagnostic: keep every GPU cache (compare glitches with and without the trim).
        if pecofence_core::brand::var_os("PECOFENCE_NO_GPU_TRIM").is_none() {
            self.ctx.chrome.trim();
            self.ctx.stack.trim();
        }
    }

    /// Drops every icon no fence window needs (see `needed_icons`) from the icon cache and its
    /// GPU uploads. Runs when drawing has gone quiet: whatever made icons unneeded (an icon
    /// size, layout or DPI change, a portal navigating, a fence closed or deleted, files
    /// removed) redrew a fence or retired its window, and by then the new icons have replaced
    /// the old ones on screen. Returns whether GPU bitmaps were released.
    pub(super) fn prune_icons(&mut self) -> bool {
        let needed = self.needed_icons();
        let icons = self.ctx.icons.borrow_mut().retain_needed(&needed);
        let mut bitmaps = self.ctx.bitmaps.borrow_mut();
        let before = bitmaps.len();
        // A calm copy (图标融入背景) has its icon's key plus `~`.
        bitmaps.retain(|key| {
            !IconCache::is_draw_key(key) || needed.contains(key.trim_end_matches('~'))
        });
        let uploads = before - bitmaps.len();
        if icons + uploads > 0 {
            tracing::debug!(
                icons,
                uploads,
                kept = needed.len(),
                "unneeded icons dropped"
            );
        }
        uploads > 0
    }

    /// Drops the icon extractions no fence window waits for any more, keeping the cached
    /// icons: when a fence's icon size changes or a portal navigates, the new icons would
    /// otherwise queue behind the old requests until `prune_icons` runs, and that waits for
    /// the drawing to go quiet, which every icon arriving postpones.
    pub(super) fn drop_unneeded_icon_requests(&self) {
        let needed = self.needed_icons();
        self.ctx.icons.borrow_mut().drop_unneeded_requests(&needed);
    }

    /// `IconCache::draw_key`s of what the fence windows show or can switch to at once: their
    /// items at the current icon size and DPI, and the items of their other tabs at those
    /// tabs' own size, so a tab switch stays instant.
    fn needed_icons(&self) -> HashSet<String> {
        let icons = self.ctx.icons.borrow();
        let mut needed = HashSet::new();
        for (&host, w) in &self.fences {
            w.needed_icons(&icons, &mut needed);
            for (key, px) in self.state.tab_icons(host, w.active_fence(), w.dpi()) {
                needed.insert(icons.draw_key(key, px));
            }
        }
        needed
    }

    /// `TIMER_IDLE_TRIM`: retried while a frame was drawn in the last second, so an animation
    /// never pays for the pages it touches again, and while Settings, Peek or an inline rename
    /// is open or a drag, move or resize holds the mouse button (they are in use without
    /// drawing a fence).
    pub(super) fn trim_if_idle(&mut self) {
        if self
            .frame_prev
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            arm_idle_trim(self.control.hwnd(), GPU_TRIM_IDLE_MS);
            return;
        }
        if self.settings.is_some()
            || self.peek.is_some()
            || crate::rename::active_target().is_some()
            || self.ctx.behavior.size_move.borrow().is_some()
            || window::key_down(msg::VK_LBUTTON)
        {
            arm_idle_trim(self.control.hwnd(), IDLE_TRIM_MS);
            return;
        }
        self.hand_back_gpu_memory();
        let before = pecofence_platform::memstats::MemoryStats::current().ok();
        let started = Instant::now();
        let (handed_back, available_mb) = pecofence_platform::memstats::trim_working_set();
        if !handed_back {
            // The next drawing makes the trim due again, as always: no timer of its own
            // while memory stays short.
            tracing::debug!(
                available_mb,
                needs_mb = pecofence_platform::memstats::TRIM_NEEDS_AVAILABLE_MB,
                "working set kept: memory is short, its pages would not stay in memory"
            );
            return;
        }
        if let Some(m) = before {
            tracing::debug!(
                private_ws_mb = m.private_working_set / (1 << 20),
                ms = started.elapsed().as_secs_f32() * 1000.0,
                available_mb,
                "working set handed back"
            );
        }
    }

    /// At an idle point: once this process's GPU memory grew by `GPU_REBUILD_GROWTH` over its
    /// baseline (read at the first idle point after startup and after each rebuild), rebuilds
    /// the render stack the way device loss does. DirectComposition and the GPU driver keep
    /// some memory no trim gives back (each new surface size, Liquid Glass resources sized to
    /// every glide frame); a new device starts without it. On integrated GPUs this is system
    /// memory. WARP and the basic display adapter report 0: there the private commit is
    /// watched instead, with `SOFTWARE_REBUILD_GROWTH`.
    ///
    /// The new device is made on a thread of its own, since Windows opens files inside
    /// `D3D11CreateDevice`, and the shadows of the texts on screen are drawn on it there; its
    /// arrival arms the idle timer again, and the idle point that finds it there swaps it in
    /// (`finish_idle_rebuild`). The fences draw with the old device until then.
    fn hand_back_gpu_memory(&mut self) {
        if let Some(pending) = self.device_ahead.take() {
            self.finish_idle_rebuild(pending);
            return;
        }
        // The test script's `hand-back-gpu`: a rebuild whatever the memory says.
        let forced = std::mem::take(&mut self.test_hand_back);
        let Some((software, used)) = self.rebuild_measure() else {
            return;
        };
        let mb = |b: u64| (b as f64 / (1u64 << 20) as f64 * 10.0).round() / 10.0;
        let Some(baseline) = self
            .gpu_baseline
            .filter(|&(kind, _)| kind == software)
            .map(|(_, b)| b)
            .or(forced.then_some(used))
        else {
            tracing::debug!(software, mb = mb(used), "GPU memory baseline");
            self.gpu_baseline = Some((software, used));
            return;
        };
        let growth = if software {
            SOFTWARE_REBUILD_GROWTH
        } else {
            GPU_REBUILD_GROWTH
        };
        if !forced
            && (used < baseline.saturating_add(growth)
                || self
                    .gpu_rebuilt
                    .is_some_and(|t| t.elapsed() < GPU_REBUILD_MIN_GAP))
        {
            return;
        }
        let asked = Instant::now();
        // Also when the device cannot be made: the next try waits for the gap.
        self.gpu_rebuilt = Some(asked);
        let allow_warp = self.ctx.stack.starts_on_warp();
        let (tx, made) = std::sync::mpsc::channel();
        let control = self.control.hwnd().0 as isize;
        let texts = self.ctx.chrome.shadow_texts();
        let spawned = std::thread::Builder::new()
            .name("pecofence-device".into())
            .spawn(move || {
                let _ = tx.send(pecofence_render::stack::RenderStack::make_device_ahead(
                    allow_warp, texts,
                ));
                window::post_message(
                    pecofence_platform::HWND(control as *mut core::ffi::c_void),
                    WM_APP_DEVICE_AHEAD,
                    0,
                    0,
                );
            });
        match spawned {
            Ok(_) => {
                tracing::info!(
                    software,
                    forced,
                    baseline_mb = mb(baseline),
                    before_mb = mb(used),
                    "idle rebuild: the new graphics device is being made on a thread of its own"
                );
                self.device_ahead = Some(PendingDevice {
                    made,
                    asked,
                    generation: self.ctx.stack.generation(),
                    software,
                    baseline,
                    before: used,
                    arrived: None,
                });
            }
            // Nothing was replaced: the old device keeps drawing.
            Err(error) => {
                tracing::warn!(%error, "idle rebuild: no thread for the new graphics device")
            }
        }
    }

    /// An idle point with a device asked for earlier: still being made, it is left for the
    /// idle point its arrival brings; made, it goes in and every window gets new surfaces.
    fn finish_idle_rebuild(&mut self, mut pending: PendingDevice) {
        use std::sync::mpsc::TryRecvError;
        let waited_ms = (pending.asked.elapsed().as_secs_f32() * 1000.0).round();
        let arrived = match pending.arrived.take() {
            Some(made) => Ok(Ok(made)),
            None => pending.made.try_recv(),
        };
        let made = match arrived {
            Ok(Ok(made)) => made,
            Err(TryRecvError::Empty) => {
                tracing::debug!(
                    waited_ms,
                    "idle rebuild: the new graphics device is not there yet"
                );
                self.device_ahead = Some(pending);
                return;
            }
            // Nothing was replaced: the old device keeps drawing.
            Ok(Err(error)) => {
                tracing::warn!(%error, waited_ms, "idle rebuild: the new graphics device was not made");
                return;
            }
            Err(TryRecvError::Disconnected) => {
                tracing::warn!(
                    waited_ms,
                    "idle rebuild: the thread for the new graphics device ended without one"
                );
                return;
            }
        };
        if self.ctx.stack.generation() != pending.generation {
            tracing::info!(
                waited_ms,
                "idle rebuild: the device made ahead is dropped, a device loss rebuilt the stack meanwhile"
            );
            return;
        }
        // Liquid Glass: the wallpaper's full pictures are decoded on a worker thread before the
        // new device needs them (`glass_pictures_ready`); the device waits here meanwhile, and
        // this runs again when they are in place.
        if !self.glass_pictures_ready(Self::hand_back_gpu_memory) {
            pending.arrived = Some(made);
            self.device_ahead = Some(pending);
            return;
        }
        let mb = |b: u64| (b as f64 / (1u64 << 20) as f64 * 10.0).round() / 10.0;
        let device_ms = made.made_ms.round();
        let started = Instant::now();
        if let Err(e) = self.rebuild_render_stack(Some(made)) {
            // Nothing was replaced: the old device keeps drawing.
            tracing::warn!(error = %e, "render stack rebuild for GPU memory failed");
            return;
        }
        if self.fences.values().any(|w| w.device_lost()) {
            // A window got no new surfaces (logged there): the device-loss retry rebuilds again.
            self.schedule_device_retry();
        }
        self.gpu_baseline = None;
        let after = self.rebuild_measure().map_or(0, |(_, m)| m);
        tracing::info!(
            software = pending.software,
            baseline_mb = mb(pending.baseline),
            before_mb = mb(pending.before),
            after_mb = mb(after),
            ms = (started.elapsed().as_secs_f32() * 1000.0).round(),
            device_ms,
            waited_ms,
            "render stack rebuilt to hand back GPU memory"
        );
    }

    /// What `hand_back_gpu_memory` watches: `(false, GPU memory)`, or `(true, private commit)`
    /// when the adapter reports no GPU memory (software rendering).
    fn rebuild_measure(&self) -> Option<(bool, u64)> {
        match self.ctx.stack.gpu_memory() {
            Some((local, shared)) if local + shared > 0 => Some((false, local + shared)),
            _ => pecofence_platform::memstats::MemoryStats::current()
                .ok()
                .map(|m| (true, m.private_commit as u64)),
        }
    }

    /// TIMER_ICON_SOURCES: the shell said that icons changed (an installer is done, an image of
    /// the system image list changed), which is when Explorer's desktop reads its icons again.
    /// The fences' pictures of shortcuts, programs and icon files whose icon file is no longer
    /// as it was are read again from that file; the others are left alone
    /// (`IconCache::recheck_sources`).
    pub(super) fn recheck_icon_sources(&mut self) {
        let looked_at = self.ctx.icons.borrow_mut().recheck_sources();
        tracing::debug!(
            looked_at,
            "shell notice about icons: the files of the cached icons are looked at"
        );
    }

    pub(super) fn on_icons_ready(&mut self) {
        let (n, next_retry, replaced) = {
            let mut icons = self.ctx.icons.borrow_mut();
            (
                icons.drain_results(),
                icons.flush_retries(),
                icons.take_replaced(),
            )
        };
        if !replaced.is_empty() {
            // A re-check (after a start at sign-in, after a shell notice about icons) brought a
            // different picture: the old one's GPU copy goes, and the windows showing it look
            // it up again.
            self.ctx
                .bitmaps
                .borrow_mut()
                .retain(|key| !replaced.contains(key.trim_end_matches('~')));
            for w in self.fences.values() {
                w.reload_icons(&replaced);
            }
        }
        if n > 0 {
            for w in self.fences.values() {
                w.redraw_if_pending_icons();
            }
        }
        if let Some(d) = next_retry {
            // Failed extractions waiting for another attempt, or the next re-check pass: come
            // back when the first is due.
            let ms = d.as_millis().clamp(50, 600_000) as u32;
            window::set_timer(self.control.hwnd(), TIMER_ICONS, ms);
        }
        self.read_docked_icons();
    }

    /// The icons of docked fences are read before they open, or a fence slid out in 0.1 s
    /// without them the first time: a few at a time, one fence after the other, while no other
    /// icon is asked for. It goes on with each batch that has come in.
    fn read_docked_icons(&self) {
        if !self.ctx.icons.borrow().reading() {
            let _ = self.fences.values().any(|w| w.read_icons_ahead());
        }
    }

    /// The first frame after the start: the fences are on their way in. The Windows desktop
    /// icons go when that fade is half way (83 ms later; at once with animations off), so the
    /// desktop is never empty in between and both show together for those few frames only.
    fn hide_icons_as_fences_come(&mut self) {
        let fading = self.ctx.motion.enabled();
        tracing::debug!(
            fading,
            "start: first frame, the Windows desktop icons go next"
        );
        if fading {
            let ms = pecofence_render::motion::FASTER.as_millis() as u32;
            window::set_timer(self.control.hwnd(), TIMER_START_ICONS, ms);
        } else {
            self.hide_icons_after_start();
        }
    }

    /// Hides the Windows desktop icons for the start (`TIMER_START_ICONS`), unless the setting
    /// went off or 「临时显示 Windows 桌面」 came on in the meantime.
    pub(super) fn hide_icons_after_start(&mut self) {
        let asked = self.state.config.settings.hide_real_icons
            && !self.no_hide_icons
            && !self.windows_desktop;
        // A desktop that lost its picture to an earlier version's reads of the wallpaper
        // (`pecofence_platform::wallpaper::query`): Explorer draws the desktop when the icons
        // are hidden, and it has the picture again a few seconds after its record was put
        // back on. The icons stay until then, this once, so that the picture comes back with
        // their going.
        if asked && let Some(wait) = pecofence_platform::wallpaper::picture_back_in() {
            tracing::info!(
                wait_ms = wait.as_millis() as u64,
                "start: Explorer's record of the wallpaper was off; Windows' desktop icons are hidden when Explorer has the picture again"
            );
            let ms = wait.as_millis() as u32 + 50;
            window::set_timer(self.control.hwnd(), TIMER_START_ICONS, ms);
            return;
        }
        // The watchdog shows the icons again after a crash: they are hidden only once its
        // start (on a thread of its own) has reported.
        if asked
            && self
                .anchor
                .borrow_mut()
                .as_mut()
                .is_some_and(|a| !a.settle_watchdog(false))
        {
            tracing::debug!("start: the watchdog is still being started, the icons wait for it");
            window::set_timer(self.control.hwnd(), TIMER_START_ICONS, 50);
            return;
        }
        let hidden = asked
            && self
                .anchor
                .borrow_mut()
                .as_mut()
                .is_some_and(|a| a.request_hide_desktop_icons());
        tracing::info!(
            asked,
            hidden,
            "start: Windows desktop icons hidden as the fences come in"
        );
    }

    /// 退出 in the tray menu, or for an update: the fences fade out (167 ms) while Explorer
    /// brings its icons back, and the program ends when they have gone. They were cut off in
    /// one frame. The end of a Windows session does not wait, and with animations off (or no
    /// fence on screen) nothing fades. `reason`: the quit's, or that the hold of
    /// `TIMER_QUIT_FADE` is over.
    pub(super) fn fade_out_and_quit(&mut self, reason: &'static str) {
        let fading =
            reason != "session end" && self.fences.values().fold(false, |any, w| w.retire() | any);
        tracing::debug!(
            reason,
            fading,
            fences = self.fences.len(),
            "quit: the fences fade out first"
        );
        if fading {
            let fade = pecofence_render::motion::FAST.as_millis() as u32;
            // Two frames more, so the last step of the fade is on screen.
            window::quit_after(fade + 33);
        } else {
            window::post_quit(0);
        }
    }

    /// One compositor frame: advance every fence's client tweens; ask for another frame while
    /// anything still moves.
    pub(super) fn on_frame(&mut self) {
        let now = Instant::now();
        self.busy.frames = self.busy.frames.saturating_add(1);
        if std::mem::take(&mut self.hide_icons_at_frame) {
            self.hide_icons_as_fences_come();
        }
        // Frame cadence diagnostics (debug level): a gap since the previous frame of more than
        // ~1.5 compositor periods, or a slow frame, is what the user perceives as a hitch.
        if let Some(prev) = self.frame_prev.replace(now) {
            let gap = now.duration_since(prev);
            self.frame_run.frames += 1;
            self.frame_run.max_gap = self.frame_run.max_gap.max(gap);
        } else {
            self.frame_run = FrameRun {
                started: Some(now),
                ..FrameRun::default()
            };
            // Counted per run: frames started by the clock's timeout instead of a compositor tick.
            self.ctx.frames.take_timeouts();
        }
        let mut more = false;
        // The smaller sizes the height animations ask for and the moves of the push pass are
        // noted and applied together (`apply_frame_positions`).
        *self.ctx.behavior.frame_positions.borrow_mut() = Some(Vec::new());
        // Dying windows are ticked too: their shadow fades on the frame clock until the exit
        // fade's completion drops them.
        for w in self.fences.values().chain(self.dying.iter()) {
            more |= w.on_frame(now);
        }
        // One zoom at a time: the fence that started zooming owns the screen, and every other
        // fence that is still zoomed (at rest or mid-tween) closes back to where it came from
        // before the new one grows (`fence_window/zoom.rs`).
        if let Some(owner) = *self.ctx.behavior.zoom_owner.borrow() {
            for (&id, w) in &self.fences {
                if id != owner && w.zoom_open() {
                    w.close_zoom();
                    more = true;
                }
            }
        }
        self.reflow_pushed();
        self.apply_frame_positions();
        // Peek dimmer: a layered window, so its alpha is a client tween ticked here. The last
        // frame writes the clear alpha before the windows are torn down.
        let mut peek_done = false;
        more |= self.tick_peek_raise();
        if let Some(p) = self.peek.as_mut() {
            more |= p.on_frame(now);
            peek_done = p.close_finished(now);
        }
        if peek_done {
            self.end_peek_now();
        }
        more |= self.tick_peek_rest();
        // The alignment guides and the landing outline of a drag: layered windows as well.
        more |= self.ctx.behavior.tick_drag_feedback(now);
        let spent = now.elapsed();
        self.frame_run.max_frame = self.frame_run.max_frame.max(spent);
        self.frame_run.work += spent;
        if more {
            self.ctx.frames.request();
        } else {
            self.end_frame_run(now);
        }
    }

    /// Applies the window positions the frame noted (`Behavior::frame_positions`) in one batch:
    /// a fence that rolls up (or gets shorter by itself), the fences that follow it and their
    /// shadows are at their new places in the same composed frame. Then the animations that
    /// ended land.
    fn apply_frame_positions(&self) {
        let behavior = self.ctx.behavior.clone();
        let noted = behavior
            .frame_positions
            .borrow()
            .clone()
            .unwrap_or_default();
        let window_of = |hwnd: HWND| {
            self.fences
                .values()
                .chain(self.dying.iter())
                .find(|w| w.hwnd() == hwnd)
        };
        // How many windows must not be torn by a refresh (`dwm::clear_of_refresh`): all of them
        // when a fence opens or rolls up in one step. In an animation the others are a step of
        // a few pixels apart for a picture, and a frame that waits for all of them comes too
        // late at a high refresh rate: there it is the one whose place and size change, and none
        // without a graphics card (`dwm::steps_wait`).
        let sized = |p: &&window::WindowPos| p.size.is_some();
        let at_once = noted
            .iter()
            .filter(sized)
            .any(|p| window_of(p.hwnd).is_some_and(|w| w.rolls_at_once()));
        let together = if at_once && noted.len() > 1 {
            2 * noted.len()
        } else if !at_once && !dwm::steps_wait() {
            0
        } else {
            usize::from(noted.iter().any(|p| {
                p.size
                    .is_some_and(|size| window::place_and_size_change(p.hwnd, p.x, p.y, size))
            }))
        };
        // Before the shadows are drawn, so that they are on the plates' side of the refresh.
        if together > 0 {
            dwm::clear_of_refresh(together);
        }
        // While the batch is still open the windows answer with their new rects: the shadow
        // of a fence that gets smaller is drawn for its new plate.
        let mut shadows = Vec::new();
        for p in &noted {
            let Some(w) = window_of(p.hwnd) else {
                continue;
            };
            if let Some(shadow) = w.frame_handle().shadow_before_batch(p.size.is_some()) {
                let (at, shadow_at) = (window::window_rect(p.hwnd), window::window_rect(shadow));
                shadows.push(window::WindowPos {
                    hwnd: shadow,
                    x: shadow_at.left + p.x - at.left,
                    y: shadow_at.top + p.y - at.top,
                    size: None,
                });
            }
        }
        let mut positions = behavior
            .frame_positions
            .borrow_mut()
            .take()
            .unwrap_or_default();
        positions.extend(shadows);
        if !positions.is_empty() {
            tracing::trace!(
                windows = positions.len(),
                "frame: window positions in one batch"
            );
            if together > 0 {
                dwm::late_change();
                dwm::clear_of_refresh(together);
            }
            // No borrow held: the windows' handlers run synchronously.
            window::set_window_positions(&positions);
        }
        let landings = std::mem::take(&mut *behavior.frame_landings.borrow_mut());
        for (hwnd, rolled_at_end) in landings {
            if let Some(w) = window_of(hwnd) {
                w.frame_handle().land(rolled_at_end);
            }
        }
    }

    /// Closes the animation run in progress, whose last frame was at `now`.
    pub(super) fn end_frame_run(&mut self, now: Instant) {
        // End of an animation run: counted for the activity line, stuttered when it had a
        // gap of two 60 Hz frames or a frame that took longer than a 60 Hz period to
        // produce. One by one at info only when it stuttered badly (a gap of six frames, a
        // frame of three): smaller hitches came by the dozen in an hour and filled most of
        // the feedback logs.
        let r = &self.frame_run;
        let total = now.duration_since(r.started.unwrap_or(now));
        let timer_frames = self.ctx.frames.take_timeouts();
        let ms = crate::share_log::millis;
        self.activity.animation_runs += 1;
        if r.max_gap > Duration::from_millis(33) || r.max_frame > Duration::from_millis(16) {
            self.activity.stuttered_runs += 1;
            self.activity.max_gap_ms = self.activity.max_gap_ms.max(ms(r.max_gap));
        }
        if r.max_gap > Duration::from_millis(100) || r.max_frame > Duration::from_millis(50) {
            tracing::info!(
                frames = r.frames + 1,
                total_ms = ms(total),
                max_gap_ms = ms(r.max_gap),
                max_frame_ms = ms(r.max_frame),
                timer_frames,
                work_ms = ms(r.work),
                "animation run stuttered"
            );
        } else {
            tracing::debug!(
                frames = r.frames + 1,
                total_ms = ms(total),
                max_gap_ms = ms(r.max_gap),
                max_frame_ms = ms(r.max_frame),
                timer_frames,
                work_ms = ms(r.work),
                "animation run"
            );
        }
        self.frame_prev = None;
        // The plates' gradient brushes are worth keeping only from frame to frame.
        self.ctx.bitmaps.borrow_mut().drop_gradients();
        if std::mem::take(&mut self.desktop_arrange_after_frames) {
            let started = Instant::now();
            self.arrange_desktop_fence();
            tracing::debug!(
                ms = ms(started.elapsed()),
                "desktop fence arranged after the push animation"
            );
        }
    }
}
