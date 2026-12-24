//! Theme / accent / backdrop / icon-variant / shadow / tray-glyph helpers and visual refresh.

use super::live_wallpaper::{LIVE_REFRESH, LiveWallpaper};
use super::wallpaper_refresh::LIVE_MARK;
use super::*;
use pecofence_core::{READY_THEME_PREFIX, READY_THEMES};

/// The theme for `mode`, retinted with the user's accent when it could be read (WinUI
/// AccentFillColorDefault: AccentLight2 on dark, AccentDark1 on light). A custom theme
/// starts from its own base style and its values win over the accent. A size chosen in 栅栏圆角
/// wins over both, as a theme file with that `cornerRadius` (GitHub #310); the name strip of a
/// docked fence is never rounder than the fences.
pub(super) fn theme_for(
    mode: ThemeMode,
    style: pecofence_core::ThemeStyle,
    custom: Option<&CustomTheme>,
    accent: Option<&systheme::AccentPalette>,
    corners: pecofence_core::FenceCorners,
) -> Theme {
    let style = custom.map_or(style, |c| c.base);
    let mut theme = Theme::for_mode(mode);
    if style == pecofence_core::ThemeStyle::LiquidGlass {
        theme = theme.with_liquid_glass();
    }
    if let Some(p) = accent {
        theme = theme
            .with_accent(if mode == ThemeMode::Dark {
                p.light2
            } else {
                p.dark1
            })
            .with_other_accent(if mode == ThemeMode::Dark {
                p.dark1
            } else {
                p.light2
            });
    }
    let mut theme = match custom {
        Some(c) => c.apply(theme),
        None => theme,
    };
    if let Some(radius) = corners.radius() {
        theme.corner_radius = radius;
        theme.strip_radius = theme.strip_radius.min(radius);
    }
    theme
}

/// The custom theme the settings name, read from the `themes` folder: None when no theme is
/// chosen, an error (also written to the log) when the file is missing or invalid. The fences
/// then keep the built-in style.
pub(super) fn load_custom_theme(
    state: &AppState,
) -> std::result::Result<Option<CustomTheme>, String> {
    let Some(name) = state.config.settings.custom_theme.as_deref() else {
        return Ok(None);
    };
    let path = state.themes_dir().join(format!("{name}.json"));
    let result = if name.starts_with(READY_THEME_PREFIX) {
        ready_theme(name)
            .ok_or_else(|| "there is no ready-made theme of this name".to_string())
            .and_then(CustomTheme::parse)
    } else if name.contains(['/', '\\']) {
        Err("the name must not contain a path".to_string())
    } else {
        std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| CustomTheme::parse(&text))
    };
    if let Err(error) = &result {
        tracing::warn!(path = %path.display(), %error, "custom theme not loaded");
    }
    let theme = result?;
    // A misspelt font would fall back without a word, so it is an error like a wrong key.
    let faces = [&theme.fonts.label_family, &theme.fonts.title_family];
    let installed = |face: &&String| pecofence_platform::fonts::font_family_exists(face);
    if let Some(face) = faces.into_iter().flatten().find(|f| !installed(f)) {
        let error = format!(r#"the font "{face}" is not installed"#);
        tracing::warn!(path = %path.display(), %error, "custom theme not loaded");
        return Err(error);
    }
    Ok(Some(theme))
}

/// The ready-made themes of 主题风格, in the order of [`READY_THEMES`]: Settings shows each as
/// a card, and `customTheme` names one as `builtin:<name>`.
const READY_THEME_FILES: [&str; 4] = [
    include_str!("../../../../ui/themes/solid.json"),
    include_str!("../../../../ui/themes/frosted-glass.json"),
    include_str!("../../../../ui/themes/warm.json"),
    include_str!("../../../../ui/themes/midnight.json"),
];

/// The text of the ready-made theme `customTheme` names (`builtin:warm`).
fn ready_theme(name: &str) -> Option<&'static str> {
    let name = name.strip_prefix(READY_THEME_PREFIX)?;
    let at = READY_THEMES.iter().position(|n| *n == name)?;
    Some(READY_THEME_FILES[at])
}

/// How the log and a report name the chosen theme: a ready-made theme by its name, a theme
/// file as `file` (its name is the user's own text).
pub(super) fn theme_label(name: Option<&str>) -> &str {
    match name {
        None => "none",
        Some(name) if ready_theme(name).is_some() => name,
        Some(_) => "file",
    }
}

/// The ready-made themes for the cards of the settings page: each name with its values.
pub(super) fn ready_themes_json() -> serde_json::Value {
    let theme = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap_or_default();
    READY_THEMES
        .iter()
        .zip(READY_THEME_FILES)
        .map(|(name, text)| serde_json::json!({ "name": name, "theme": theme(text) }))
        .collect()
}

/// The example themes 0.5.1 and earlier wrote into a new `themes` folder. The ready-made
/// themes took their place, so a copy nobody changed is not listed as a theme of the user's.
const OLD_EXAMPLES: [&str; 3] = [
    include_str!("../../../../ui/themes/before-0.5.2/frosted-glass.json"),
    include_str!("../../../../ui/themes/before-0.5.2/warm.json"),
    include_str!("../../../../ui/themes/before-0.5.2/rounded.json"),
];

fn is_old_example(text: &str) -> bool {
    let plain = |t: &str| t.replace('\r', "").trim().to_string();
    OLD_EXAMPLES.iter().any(|old| plain(old) == plain(text))
}

/// Writes the theme file a new `themes` folder starts with, named in the interface language:
/// a copy of 暖色 to change, so the list has a file of the user's own.
pub(super) fn write_starter_theme(dir: &Path) {
    let name = pecofence_core::i18n::text("我的主题");
    let path = dir.join(format!("{name}.json"));
    if let Err(e) = std::fs::write(&path, READY_THEME_FILES[2]) {
        tracing::warn!(path = %path.display(), error = %e, "starter theme not written");
    }
}

/// The theme files in the `themes` folder by name, as Settings lists them: the user's own.
/// An old example left as it was written is listed only while it is the chosen theme.
pub(super) fn custom_theme_names(state: &AppState) -> Vec<String> {
    let chosen = state.config.settings.custom_theme.as_deref();
    let old_example = |p: &Path| {
        // The old examples are under 500 bytes: a larger file is not read.
        p.metadata().is_ok_and(|m| m.len() < 1024)
            && std::fs::read_to_string(p).is_ok_and(|text| is_old_example(&text))
    };
    let mut names: Vec<String> = std::fs::read_dir(state.themes_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .filter_map(|p| {
            let name = p.file_stem()?.to_string_lossy().into_owned();
            (chosen == Some(name.as_str()) || !old_example(&p)).then_some(name)
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Whether the popup menus are dark: 菜单颜色 on its own, or the colour mode's.
pub(super) fn menus_dark(menu: pecofence_core::MenuColor, mode: ThemeMode) -> bool {
    match menu {
        pecofence_core::MenuColor::FollowMode => mode == ThemeMode::Dark,
        pecofence_core::MenuColor::Light => false,
        pecofence_core::MenuColor::Dark => true,
    }
}

/// Draws the popup menus as 菜单颜色 and the colour mode `mode` say.
pub(super) fn apply_menu_colors(menu: pecofence_core::MenuColor, mode: ThemeMode, why: &str) {
    let dark = menus_dark(menu, mode);
    tracing::debug!(?menu, ?mode, dark, why, "menu colours set");
    tray::set_dark_menus(dark);
}

/// 菜单样式: the menus in Windows 11's look or as Windows' classic menus, from the next menu that
/// opens. `reason`: what keeps them classic whatever the setting says.
pub(super) fn apply_menu_style(style: pecofence_core::MenuStyle) {
    let reason = pecofence_platform::menu_w11::forced_classic().unwrap_or("none");
    tracing::info!(?style, reason, "menu style set");
    pecofence_platform::menu_w11::set_classic(style == pecofence_core::MenuStyle::Compact);
}

pub(super) fn pick_theme_mode(setting: ThemeSetting, args: &Args) -> ThemeMode {
    if args.light {
        return ThemeMode::Light;
    }
    if args.dark {
        return ThemeMode::Dark;
    }
    match setting {
        ThemeSetting::Light => ThemeMode::Light,
        ThemeSetting::Dark => ThemeMode::Dark,
        ThemeSetting::FollowAppMode => {
            if systheme::apps_use_light_theme() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            }
        }
        ThemeSetting::FollowWindowsMode => {
            if systheme::system_uses_light_theme() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            }
        }
    }
}

/// Developer knob: `PECOFENCE_ACRYLIC="tint_alpha,luminosity_opacity,blur_sigma_px"` overrides the
/// acrylic recipe so the material can be tuned without rebuilding.
fn tuned_tint(
    mut tint: pecofence_render::backdrop::MicaTint,
) -> pecofence_render::backdrop::MicaTint {
    if let Ok(spec) = pecofence_core::brand::var("PECOFENCE_ACRYLIC") {
        let parts: Vec<f32> = spec
            .split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        if let [a, lum, sigma, rest @ ..] = &parts[..] {
            let (a, lum, sigma) = (*a, *lum, *sigma);
            tint.color.a = a;
            tint.luminosity_opacity = lum;
            tint.blur_sigma_dip = sigma;
            if let Some(c) = rest.first() {
                tint.chroma = *c;
            }
            tracing::info!(
                a,
                lum,
                sigma,
                chroma = tint.chroma,
                "acrylic recipe overridden via PECOFENCE_ACRYLIC"
            );
        }
    }
    tint
}

pub(super) fn wallpaper_snapshot(
    wallpaper_override: Option<&str>,
) -> Result<wallpaper::WallpaperSnapshot> {
    wallpaper_snapshot_from(
        &mut wallpaper::ExplorerObject::default(),
        wallpaper_override,
    )
}

/// [`wallpaper_snapshot`] for a thread that reads more than once: `explorer` keeps Explorer's
/// object from one read to the next.
pub(super) fn wallpaper_snapshot_from(
    explorer: &mut wallpaper::ExplorerObject,
    wallpaper_override: Option<&str>,
) -> Result<wallpaper::WallpaperSnapshot> {
    let mut snapshot = explorer.query()?;
    if let Some(p) = wallpaper_override {
        for m in &mut snapshot.monitors {
            m.path = Some(PathBuf::from(p));
        }
    }
    Ok(snapshot)
}

/// Size and last-write time of a wallpaper file (None when it cannot be read).
fn file_stamp(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.file_size(), meta.last_write_time()))
}

/// Everything needed to build one monitor's backdrop. `Send`, so another virtual desktop's
/// wallpaper can be decoded on a worker thread.
#[derive(Clone)]
pub(super) struct MonitorRecipe {
    path: Option<PathBuf>,
    position: WallpaperPosition,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    /// The bounding box of all monitors, which a Span picture covers.
    span: RECT,
    background: [u8; 3],
    tint: pecofence_render::backdrop::MicaTint,
    downscale: u32,
    decode_divisor: u32,
    /// A capture of the live wallpaper covering this monitor, shown instead of the picture.
    pub(super) live: Option<Arc<Image>>,
    /// Liquid Glass: the blur that frosts a capture (see `show_live`), at this monitor's DPI.
    frost_blur: Option<f32>,
}

impl MonitorRecipe {
    /// Shows `capture` instead of the picture. A capture is a still picture: through clear
    /// glass it would not line up with the video moving around the fence, so Liquid Glass
    /// frosts it like Fluent does, and drops the detail the frost hides.
    pub(super) fn show_live(&mut self, capture: Arc<Image>) {
        if let Some(blur) = self.frost_blur {
            self.tint.blur_sigma_dip = blur;
            self.downscale = 4;
        }
        self.live = Some(capture);
    }

    /// Shows a neutral colour instead of the picture: the live wallpaper over it cannot be
    /// captured, and the Windows wallpaper under it is not what the monitor shows. Liquid
    /// Glass draws it as a see-through pane (`unreadable_monitors`) and gives its `pane`
    /// colour: the theme's solid fill, a milky white in light mode and a dark slate in dark
    /// mode.
    pub(super) fn show_neutral(&mut self, dark: bool, pane: Option<pecofence_render::ColorF>) {
        self.path = None;
        self.background = match pane {
            Some(c) => [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8),
            None if dark => [40, 40, 44],
            None => [212, 214, 218],
        };
    }

    pub(super) fn rect(&self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.left + self.width,
            bottom: self.top + self.height,
        }
    }

    /// Decode, map, blur and tint: the expensive part (~360 ms for a 4K picture).
    pub(super) fn build_image(&self) -> Result<Image> {
        let decoded;
        let (image, position) = match (&self.live, &self.path) {
            // The capture is this monitor's part of the window already.
            (Some(live), _) => (&**live, WallpaperPosition::Stretch),
            (None, Some(p)) => {
                let (w, h) = (self.width as u32, self.height as u32);
                let span = &self.span;
                let (span_w, span_h) = (
                    (span.right - span.left) as u32,
                    (span.bottom - span.top) as u32,
                );
                let d = match self.position {
                    // One picture pixel is one screen pixel: a smaller decode would shrink it.
                    WallpaperPosition::Center | WallpaperPosition::Tile => {
                        wallpaper::decode_native(
                            p,
                            w,
                            h,
                            self.position == WallpaperPosition::Center,
                        )?
                    }
                    WallpaperPosition::Span => wallpaper::decode_scaled(
                        p,
                        (span_w / self.decode_divisor).max(1),
                        (span_h / self.decode_divisor).max(1),
                    )?,
                    _ => wallpaper::decode_scaled(
                        p,
                        (w / self.decode_divisor).max(1),
                        (h / self.decode_divisor).max(1),
                    )?,
                };
                let picture = Image {
                    width: d.width,
                    height: d.height,
                    bgra: d.bgra,
                };
                if self.position == WallpaperPosition::Span {
                    // Where 跨区 was measured to cut a taller picture as 填充 does: one monitor
                    // on build 26100 (see `FILL_TOP_SHARE` for what was not measured).
                    let top_share = if (span_w, span_h) == (w, h)
                        && pecofence_platform::desktop::os_build() >= 26100
                    {
                        pecofence_render::backdrop::FILL_TOP_SHARE
                    } else {
                        0.5
                    };
                    // This monitor's part, already at the backdrop's size.
                    decoded = pecofence_render::backdrop::map_span(
                        &picture,
                        span_w,
                        span_h,
                        (self.left - span.left) as u32,
                        (self.top - span.top) as u32,
                        w,
                        h,
                        self.downscale,
                        self.background,
                        top_share,
                    );
                    (&decoded, WallpaperPosition::Stretch)
                } else {
                    decoded = picture;
                    (&decoded, self.position)
                }
            }
            (None, None) => {
                decoded = Image::solid(1, 1, self.background);
                (&decoded, self.position)
            }
        };
        let MonitorBackdrop { image, .. } = MonitorBackdrop::build(
            image,
            position,
            self.left,
            self.top,
            self.width,
            self.height,
            self.background,
            self.tint,
            self.downscale,
        );
        Ok(image)
    }

    /// Bytes a set with this monitor adds to the backdrop cache (see `BackdropCache`).
    fn estimated_bytes(&self) -> usize {
        let w = (self.width as usize).div_ceil(self.downscale as usize);
        let h = (self.height as usize).div_ceil(self.downscale as usize);
        let full = w * h * 4;
        if self.frost_blur.is_some() {
            // Clear glass: the image the GPU upload takes plus its 8x sampling copy.
            full + w.div_ceil(8) * h.div_ceil(8) * 4
        } else {
            full
        }
    }

    /// The backdrop around an image from [`MonitorRecipe::build_image`]. Clear glass keeps the
    /// half-resolution pixels (a solid colour is monitor-sized too) only until the GPU upload;
    /// contrast sampling uses a copy 8x smaller. Uploading again (device loss) re-decodes.
    pub(super) fn finish(self, image: Image, liquid_glass: bool) -> MonitorBackdrop {
        let backdrop = MonitorBackdrop {
            left: self.left,
            top: self.top,
            width: self.width,
            height: self.height,
            downscale: self.downscale,
            image,
            gpu: None,
        };
        if !liquid_glass {
            return backdrop;
        }
        // A rebuild must reproduce these pixels: a file rewritten in place since is a new
        // wallpaper (the next check replaces the whole set), not this one.
        let stamp = self.path.as_deref().map(file_stamp);
        backdrop.into_gpu_backed(8, move || {
            if self.path.as_deref().map(file_stamp) != stamp {
                tracing::info!("wallpaper file changed; not rebuilding the old set");
                return None;
            }
            match self.build_image() {
                Ok(image) => Some(image),
                Err(error) => {
                    tracing::warn!(%error, "wallpaper rebuild for GPU upload failed");
                    None
                }
            }
        })
    }
}

/// One recipe per live monitor of `snapshot`, with the captures of `live` wallpapers.
pub(super) fn monitor_recipes(
    theme: &Theme,
    snapshot: &wallpaper::WallpaperSnapshot,
    live: &[LiveWallpaper],
) -> Vec<MonitorRecipe> {
    let position = match snapshot.position {
        wallpaper::Position::Center => WallpaperPosition::Center,
        wallpaper::Position::Tile => WallpaperPosition::Tile,
        wallpaper::Position::Stretch => WallpaperPosition::Stretch,
        wallpaper::Position::Fit => WallpaperPosition::Fit,
        wallpaper::Position::Fill => WallpaperPosition::Fill,
        wallpaper::Position::Span => WallpaperPosition::Span,
    };
    let infos = monitors::enumerate();
    // The bounding box of the monitors (not the disconnected outputs, see below).
    let span = snapshot
        .monitors
        .iter()
        .map(|m| m.rect)
        .filter(|r| r.right > r.left && r.bottom > r.top)
        .reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for m in &snapshot.monitors {
        let w = m.rect.right - m.rect.left;
        let h = m.rect.bottom - m.rect.top;
        // IDesktopWallpaper also lists disconnected outputs with an empty rectangle.
        // They must not become a spurious 1px texture over the live monitor's origin.
        if w <= 0 || h <= 0 {
            continue;
        }
        // Blur is specified in DIPs: scale to this monitor's DPI (200 % → twice the pixels).
        let (cx, cy) = (
            (m.rect.left + m.rect.right) / 2,
            (m.rect.top + m.rect.bottom) / 2,
        );
        let dpi = infos
            .iter()
            .find(|i| {
                cx >= i.bounds.left
                    && cx < i.bounds.right
                    && cy >= i.bounds.top
                    && cy < i.bounds.bottom
            })
            .map(|i| i.dpi)
            .unwrap_or(96)
            .max(96);
        let mut tint = if theme.liquid_glass {
            theme.acrylic_tint()
        } else {
            tuned_tint(theme.acrylic_tint())
        };
        let scale = dpi as f32 / 96.0;
        tint.blur_sigma_dip *= scale;
        let mut recipe = MonitorRecipe {
            path: m.path.clone(),
            position,
            left: m.rect.left,
            top: m.rect.top,
            width: w,
            height: h,
            span,
            background: snapshot.background,
            tint,
            // Clear glass keeps wallpaper detail for refraction, at half the monitor's
            // resolution (a quarter of the texture memory; the GPU scales it up with linear
            // filtering, which the glass shows no sharper). Acrylic discards the detail. A
            // picture scaled to the monitor is decoded at most at the monitor's size (Acrylic:
            // half of it); Center and Tile decode it at its own scale (`build_image`).
            downscale: if theme.liquid_glass { 2 } else { 4 },
            decode_divisor: if theme.liquid_glass { 1 } else { 2 },
            live: None,
            frost_blur: theme.liquid_glass.then_some(
                pecofence_render::backdrop::MicaTint::ACRYLIC_DARK.blur_sigma_dip * scale,
            ),
        };
        if let Some(l) = live.iter().find(|l| l.monitor == m.rect) {
            if let Some(image) = l.image.clone() {
                recipe.show_live(image);
            } else if l.blind {
                recipe.show_neutral(
                    theme.mode == ThemeMode::Dark,
                    theme.liquid_glass.then_some(theme.solid_fill),
                );
            }
        }
        out.push(recipe);
    }
    out
}

/// The monitors whose live wallpaper cannot be read: Liquid Glass fences there are drawn as
/// see-through panes (`BackdropSets::unreadable`).
pub(super) fn unreadable_monitors(live: &[LiveWallpaper]) -> Vec<RECT> {
    live.iter()
        .filter(|l| l.blind && l.image.is_none())
        .map(|l| l.monitor)
        .collect()
}

/// `snapshot`'s signature, plus the monitors whose backdrop shows a live wallpaper's capture
/// or, when it cannot be captured, a neutral colour.
pub(super) fn backdrop_signature(
    snapshot: &wallpaper::WallpaperSnapshot,
    live: &[LiveWallpaper],
) -> String {
    let mut signature = snapshot.signature();
    for l in live.iter().filter(|l| l.image.is_some() || l.blind) {
        let m = l.monitor;
        let blind = if l.image.is_none() { "blind," } else { "" };
        signature.push_str(&format!(
            "{LIVE_MARK}{blind}{},{},{},{}",
            m.left, m.top, m.right, m.bottom
        ));
    }
    signature
}

/// Mean brightness (0 to 255) of the first monitor's backdrop picture as it was built, blurred
/// and tinted, for the "backdrops ready" line: a report of white fences (feedback #313) had that
/// line and nothing that told a white backdrop from any other.
fn backdrop_brightness(images: &[Image]) -> u32 {
    images.first().map_or(0, |image| {
        pecofence_platform::live_wallpaper::mean_brightness(&image.bgra)
    })
}

/// The last [`check_backdrop`]: the backdrop's brightness and Explorer's own (-1: not read).
static BACKDROP_CHECK: [std::sync::atomic::AtomicI32; 2] =
    [const { std::sync::atomic::AtomicI32::new(-1) }; 2];
/// Why the last [`check_backdrop`] could not read Explorer's window (empty: it could).
static BACKDROP_UNREAD: std::sync::Mutex<&'static str> = std::sync::Mutex::new("");

/// What [`check_backdrop`] is given for the backdrop just built (`images`, of `recipes`): its
/// brightness and how many monitors got a picture. None with a live wallpaper's capture:
/// Explorer's window is then not what the monitor shows.
fn backdrop_to_check(recipes: &[MonitorRecipe], images: &[Image]) -> Option<(u32, usize)> {
    (!images.is_empty() && recipes.iter().all(|r| r.live.is_none())).then(|| {
        (
            backdrop_brightness(images),
            recipes.iter().filter(|r| r.path.is_some()).count(),
        )
    })
}

/// One log line with the brightness of a backdrop just built ([`backdrop_to_check`]) beside
/// that of Explorer's own wallpaper window. The backdrop is built from the file the wallpaper
/// read names; when the two are far apart the fences got another picture than the desktop
/// shows (the dark look's tint leaves a backdrop within about 15 of its picture, the light
/// look's lifts it by up to 50). Feedback #313 reported white fences in dark mode and
/// nothing in its log told a white desktop from a wrong read. For the decoding thread, after
/// it handed the backdrop over: reading the window waits for Windows' compositor.
fn check_backdrop((backdrop, pictures): (u32, usize)) {
    use std::sync::atomic::Ordering::Relaxed;
    let read = pecofence_platform::live_wallpaper::explorer_wallpaper_brightness();
    let desktop = read.map_or(-1, |(brightness, _)| brightness as i32);
    // Which of Explorer's windows was read, or why none gave pixels.
    let (what, reason) = match read {
        Ok((_, window)) => (window, ""),
        Err(why) => ("", why),
    };
    BACKDROP_CHECK[0].store(backdrop as i32, Relaxed);
    BACKDROP_CHECK[1].store(desktop, Relaxed);
    if let Ok(mut unread) = BACKDROP_UNREAD.lock() {
        *unread = reason;
    }
    tracing::info!(
        backdrop,
        desktop,
        readable = read.is_ok(),
        what,
        reason,
        pictures,
        "backdrop check: the backdrop's brightness beside that of Explorer's own desktop window (desktop; -1: no pixels of it, and reason says why; what: the window that was read)"
    );
}

/// The last [`check_backdrop`] for a report: `backdrop 233, desktop 58`.
pub(super) fn backdrop_check_words() -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let [backdrop, desktop] = BACKDROP_CHECK.each_ref().map(|v| v.load(Relaxed));
    check_words(
        backdrop,
        desktop,
        BACKDROP_UNREAD.lock().map_or("", |why| *why),
    )
}

/// [`backdrop_check_words`] of the two numbers (-1: none) and of why the desktop gave none.
fn check_words(backdrop: i32, desktop: i32, unread: &str) -> String {
    match (backdrop, desktop) {
        (-1, _) => "backdrop not checked".to_string(),
        (backdrop, -1) => format!("backdrop {backdrop}, desktop unread ({unread})"),
        (backdrop, desktop) => format!("backdrop {backdrop}, desktop {desktop}"),
    }
}

/// E_PENDING: the monitor topology or the wallpaper is not ready yet.
fn pending() -> windows_core::Error {
    windows_core::Error::from_hresult(windows_core::HRESULT(0x8000000Au32 as i32))
}

/// What the startup worker read and decoded.
struct StartupResult {
    snapshot: wallpaper::WallpaperSnapshot,
    /// `snapshot.signature()` as read right after the query (see `take`).
    signature: String,
    recipes: Vec<MonitorRecipe>,
    images: Vec<Image>,
}

/// How long the start waits (`StartupBackdrops::settled`) for Explorer to answer the wallpaper
/// query before the fences go up with the solid backdrop. A responsive Explorer answers within a few ms; at
/// logon or after a large copy it has taken seconds.
const STARTUP_WALLPAPER_WAIT: Duration = Duration::from_millis(150);

/// Shared between the startup worker and the UI thread. One lock covers both fields, so exactly
/// one side acts on the outcome: `finish` takes it when it is already there, otherwise it leaves
/// the control window for the worker to post to.
#[derive(Default)]
struct StartupSlot {
    outcome: Option<std::result::Result<StartupResult, String>>,
    /// The control window (`HWND` as isize) to post `WM_APP_STARTUP_BACKDROPS` to; 0 while
    /// `finish` still waits.
    notify: isize,
}

/// The startup backdrops: the wallpaper query (a COM call into Explorer) and the decode run on
/// a worker thread while the rest of startup runs. The start goes on to the first fence window
/// when they are in (`settled`, asked by `App::start_read_in`), unless Explorer is slow to
/// answer: the fences then start with the solid backdrop and `App::finish_startup_backdrops`
/// swaps the glass in when it arrives.
pub(super) struct StartupBackdrops {
    slot: Arc<Mutex<StartupSlot>>,
    /// One message when the query has been answered, one when the decode is done.
    stages: std::sync::mpsc::Receiver<()>,
    /// What `look` has seen of them.
    answered: bool,
    done: bool,
    /// `BackdropCache::generation` when `finish` gave up waiting: a theme or layout change
    /// since makes the late result stale.
    pub(super) generation: u64,
}

impl StartupBackdrops {
    pub(super) fn start(
        theme: &Theme,
        wallpaper_override: Option<&str>,
        wake: super::sync::StartWake,
    ) -> Self {
        let slot: Arc<Mutex<StartupSlot>> = Arc::default();
        let (stage_tx, stages) = std::sync::mpsc::channel();
        let theme = *theme;
        let wallpaper_override = wallpaper_override.map(str::to_string);
        let work = {
            let slot = slot.clone();
            move || {
                let outcome = pecofence_platform::com::MtaGuard::init().and_then(|_com| {
                    let snapshot = wallpaper_snapshot(wallpaper_override.as_deref());
                    let _ = stage_tx.send(());
                    let snapshot = snapshot?;
                    let signature = snapshot.signature();
                    let recipes = if pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some() {
                        Vec::new()
                    } else {
                        monitor_recipes(&theme, &snapshot, &[])
                    };
                    let images = recipes
                        .iter()
                        .map(MonitorRecipe::build_image)
                        .collect::<Result<Vec<_>>>()?;
                    Ok(StartupResult {
                        snapshot,
                        signature,
                        recipes,
                        images,
                    })
                });
                let to_check = (outcome.as_ref().ok())
                    .and_then(|built| backdrop_to_check(&built.recipes, &built.images));
                let notify = match slot.lock() {
                    Ok(mut slot) => {
                        slot.outcome = Some(outcome.map_err(|error| error.to_string()));
                        slot.notify
                    }
                    Err(_) => 0,
                };
                let _ = stage_tx.send(());
                wake.ping();
                if notify != 0 {
                    window::post_message(
                        HWND(notify as *mut core::ffi::c_void),
                        WM_APP_STARTUP_BACKDROPS,
                        0,
                        0,
                    );
                }
                if let Some(built) = to_check {
                    check_backdrop(built);
                }
            }
        };
        if let Err(error) = std::thread::Builder::new()
            .name("pecofence-wallpaper-startup".into())
            .spawn(work)
        {
            tracing::warn!(%error, "wallpaper startup thread failed to start");
        }
        Self {
            slot,
            stages,
            answered: false,
            done: false,
            generation: 0,
        }
    }

    /// Looks what the worker has sent since the last look: the question to Explorer answered,
    /// the decode done.
    fn look(&mut self) {
        use std::sync::mpsc::TryRecvError;
        loop {
            match self.stages.try_recv() {
                Ok(()) if !self.answered => self.answered = true,
                Ok(()) | Err(TryRecvError::Disconnected) => {
                    self.answered = true;
                    self.done = true;
                    return;
                }
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    /// Whether the start need not wait for the wallpaper any longer: it is read and decoded,
    /// or Explorer has not answered the question within `STARTUP_WALLPAPER_WAIT` of `asked`,
    /// the moment after the desktop sync at which the start first asks (the fences then
    /// start on the solid backdrop, as before). Never waits itself: the UI thread stood here
    /// until the decode was done, 1.3 to 1.8 s in two starts right after a restart while
    /// Windows Defender scanned.
    pub(super) fn settled(&mut self, asked: Instant) -> bool {
        self.look();
        self.done || (!self.answered && asked.elapsed() >= STARTUP_WALLPAPER_WAIT)
    }

    /// What `build_backdrop_sets` returns, plus the snapshot, from the worker's result. `None`
    /// when the worker is not done (Explorer has not answered the query, or the start gave up
    /// waiting for the decode): the worker then posts `WM_APP_STARTUP_BACKDROPS` to `control`
    /// when it is.
    pub(super) fn finish(
        &mut self,
        theme: &Theme,
        control: HWND,
    ) -> Option<Result<(Rc<BackdropSets>, wallpaper::WallpaperSnapshot, String)>> {
        let started = std::time::Instant::now();
        self.look();
        if !self.done {
            let waiting = match self.slot.lock() {
                Ok(mut slot) if slot.outcome.is_none() => {
                    slot.notify = control.0 as isize;
                    true
                }
                _ => false,
            };
            if waiting {
                tracing::info!(
                    answered = self.answered,
                    "wallpaper not answered yet; fences start with the solid backdrop"
                );
                return None;
            }
            // The worker finished just now (the lock decides, so it will not post as well).
        }
        Some(self.take(theme, started))
    }

    /// Builds the sets from the finished worker's result.
    pub(super) fn take(
        &mut self,
        theme: &Theme,
        started: std::time::Instant,
    ) -> Result<(Rc<BackdropSets>, wallpaper::WallpaperSnapshot, String)> {
        let failed = |message: String| {
            windows_core::Error::new(windows_core::HRESULT(0x8000_4005_u32 as i32), message)
        };
        let result = self
            .slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.outcome.take())
            .ok_or_else(|| failed("wallpaper worker ended without a result".into()))?;
        let StartupResult {
            snapshot,
            signature,
            recipes,
            images,
        } = result.map_err(failed)?;
        if pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some() {
            return Ok((Rc::new(BackdropSets::default()), snapshot, signature));
        }
        let brightness = backdrop_brightness(&images);
        let backdrops: Vec<MonitorBackdrop> = recipes
            .into_iter()
            .zip(images)
            .map(|(recipe, image)| recipe.finish(image, theme.liquid_glass))
            .collect();
        if backdrops.is_empty() {
            return Err(pending());
        }
        tracing::info!(
            position = ?snapshot.position,
            waited_ms = started.elapsed().as_millis(),
            count = backdrops.len(),
            brightness,
            "backdrops ready"
        );
        if signature != snapshot.signature() {
            // Explorer finished replacing the image while WIC read it (as in
            // `App::finish_backdrops`).
            return Err(pending());
        }
        Ok((
            Rc::new(BackdropSets {
                acrylic: Rc::new(backdrops),
                ..Default::default()
            }),
            snapshot,
            signature,
        ))
    }
}

/// Reads the wallpaper again on a worker thread and asks the control window for a wallpaper
/// check (`WM_APP_WALLPAPER`) when it no longer matches `signature` or cannot be read.
pub(super) fn verify_wallpaper_later(control: HWND, signature: String) {
    let control = control.0 as isize;
    let post = move || {
        window::post_message(
            HWND(control as *mut core::ffi::c_void),
            WM_APP_WALLPAPER,
            0,
            0,
        );
    };
    let spawned = std::thread::Builder::new()
        .name("pecofence-wallpaper-verify".into())
        .spawn(move || {
            let same = pecofence_platform::com::MtaGuard::init()
                .ok()
                .and_then(|_com| wallpaper::signature())
                .is_some_and(|current| current == signature);
            if !same {
                post();
            }
        });
    if spawned.is_err() {
        post();
    }
}

/// How long a theme, scale or monitor change waits for the wallpaper read it rebuilds the
/// backdrops from. Explorer answers within a few ms; when it is busy the fences take the new
/// theme on the backdrops they have, and the read's answer rebuilds them.
const REFRESH_WAIT: Duration = Duration::from_millis(150);

/// Another virtual desktop's wallpaper, decoded on a worker thread ahead of a switch there:
/// a cache miss at switch time (a 4K decode) outlasts the switch animation, so the fences
/// would arrive showing the previous desktop's picture.
pub(super) struct PrewarmJob {
    signature: String,
    /// `BackdropCache::generation` and material when the job started.
    generation: u64,
    liquid_glass: bool,
    snapshot: wallpaper::WallpaperSnapshot,
    recipes: Vec<MonitorRecipe>,
    result: Arc<Mutex<Option<std::result::Result<Vec<Image>, String>>>>,
}

/// The other virtual desktops' pictures laid out like `current` (same position, colour and
/// monitors), nearest desktop first since Ctrl+Win+Arrow moves one step. Desktops without a
/// picture of their own, and a picture already listed (in any spelling), are skipped.
fn other_desktop_snapshots(
    current: &wallpaper::WallpaperSnapshot,
    desktops: &[([u8; 16], Option<PathBuf>)],
    current_id: Option<[u8; 16]>,
) -> Vec<wallpaper::WallpaperSnapshot> {
    let here = current_id
        .and_then(|id| desktops.iter().position(|(d, _)| *d == id))
        .unwrap_or(0) as isize;
    let mut order: Vec<(isize, &PathBuf)> = desktops
        .iter()
        .enumerate()
        .filter_map(|(i, (_, path))| Some((i as isize - here, path.as_ref()?)))
        .filter(|(distance, _)| *distance != 0)
        .collect();
    // Nearest first; to the right before to the left at the same distance.
    order.sort_by_key(|(distance, _)| (distance.abs(), *distance < 0));
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (_, path) in order {
        let key = path.to_string_lossy().to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let mut snapshot = current.clone();
        for m in &mut snapshot.monitors {
            if m.rect.right > m.rect.left && m.rect.bottom > m.rect.top {
                m.path = Some(path.clone());
            }
        }
        out.push(snapshot);
    }
    out
}

pub(super) fn backdrop_mode_for(b: pecofence_core::Backdrop) -> BackdropMode {
    match b {
        pecofence_core::Backdrop::Acrylic => BackdropMode::Acrylic,
    }
}

pub(super) fn icon_variant_for(s: &pecofence_core::IconSettings) -> IconVariant {
    IconVariant {
        tint: s.tint_rgb,
        tint_strength: (s.tint_strength.clamp(0.0, 1.0) * 100.0).round() as u8,
        shortcut_arrows: s.shortcut_arrows,
    }
}

pub(super) fn fence_style_for(f: &pecofence_core::Fence) -> FenceStyle {
    let a = f.appearance.as_ref();
    let rgb = |c: [u8; 3]| pecofence_render::ColorF::from_rgba8(c[0], c[1], c[2], 0xFF);
    FenceStyle {
        tint: a.and_then(|a| a.tint_rgb).map(rgb),
        tint_title_only: a.is_some_and(|a| a.tint_title_only),
        title_color: a.and_then(|a| a.title_rgb).map(rgb),
        title_size: match a.and_then(|a| a.title_size).unwrap_or_default() {
            TitleSize::Small => 0,
            TitleSize::Normal => 1,
            TitleSize::Large => 2,
            TitleSize::ExtraLarge => 3,
        },
        // Global (标题对齐, 标签栏位置, the count and chevron): the window takes them from
        // `Behavior` at draw time.
        title_align: pecofence_core::TitleAlign::Left,
        tab_rail: 0.0,
        hide_count_and_chevron: false,
        rail_chevron_first: false,
        title_below: false,
        dock: None,
        strip: None,
    }
}

/// 文字大小 of a note or script fence as its window takes it: 0 small, 1 normal, 2 large, 3
/// extra large (`pecofence_render::fence_chrome::TOOL_TEXT_SIZES`).
pub(super) fn text_size_index(f: &pecofence_core::Fence) -> u8 {
    match f
        .appearance
        .as_ref()
        .and_then(|a| a.text_size)
        .unwrap_or_default()
    {
        TitleSize::Small => 0,
        TitleSize::Normal => 1,
        TitleSize::Large => 2,
        TitleSize::ExtraLarge => 3,
    }
}

pub(super) fn shadow_style_for(theme: &Theme) -> ShadowStyle {
    let mut shadow = match theme.mode {
        ThemeMode::Dark => ShadowStyle::DARK,
        ThemeMode::Light => ShadowStyle::LIGHT,
    };
    if theme.liquid_glass {
        shadow.sigma = 12.0;
        shadow.offset_y = 5.0;
    }
    shadow.radius = theme.corner_radius;
    let custom = theme.shadow;
    shadow.opacity = custom.opacity.unwrap_or(shadow.opacity);
    shadow.sigma = custom.blur.unwrap_or(shadow.sigma);
    shadow.offset_y = custom.offset.unwrap_or(shadow.offset_y);
    shadow
}

pub(super) fn tray_icon_image(size: i32, _accent: [u8; 3], _dark: bool) -> Vec<u8> {
    // The product mark, variant E: white corner brackets and a 2×2 grid on an indigo rounded
    // plate. Same geometry as scripts/make-msix-assets.py (64-unit mark), so the tray, the
    // settings window, the exe and the Store tiles all show one icon. Premultiplied BGRA.
    const PLATE: [f32; 3] = [0x47 as f32, 0x68 as f32, 0xDE as f32];
    const SS: i32 = 4; // supersampling per axis
    let side = size as f32;
    let plate_r = side * 0.22;
    // Mark occupies 76% of the side (12% margin), like the taskbar-size tiles.
    let unit = side * 0.76 / 64.0;
    let origin = side * 0.12;
    let sample = |sx: f32, sy: f32| -> (f32, f32) {
        // (plate coverage, mark alpha) at one sample point.
        let dx = (sx - side / 2.0).abs() - (side / 2.0 - plate_r);
        let dy = (sy - side / 2.0).abs() - (side / 2.0 - plate_r);
        let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - plate_r;
        let plate = (0.5 - d).clamp(0.0, 1.0);
        // Mark coordinates in 64-unit space.
        let mx = (sx - origin) / unit;
        let my = (sy - origin) / unit;
        let mut mark = 0.0f32;
        let stroke_half = 3.0;
        // Straight legs of the four brackets as capsules (round caps).
        let legs: [((f32, f32), (f32, f32)); 8] = [
            ((27.0, 8.0), (14.0, 8.0)),
            ((8.0, 14.0), (8.0, 27.0)),
            ((37.0, 8.0), (50.0, 8.0)),
            ((56.0, 14.0), (56.0, 27.0)),
            ((8.0, 37.0), (8.0, 50.0)),
            ((14.0, 56.0), (27.0, 56.0)),
            ((56.0, 37.0), (56.0, 50.0)),
            ((50.0, 56.0), (37.0, 56.0)),
        ];
        for ((ax, ay), (bx, by)) in legs {
            let (vx, vy) = (bx - ax, by - ay);
            let t = (((mx - ax) * vx + (my - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            let (cx, cy) = (ax + vx * t, ay + vy * t);
            let dist = ((mx - cx).powi(2) + (my - cy).powi(2)).sqrt() - stroke_half;
            mark = mark.max((0.5 - dist * unit).clamp(0.0, 1.0));
        }
        // Quarter arcs of radius 6 around the bracket corners, limited to their quadrant.
        let arcs: [((f32, f32), bool, bool); 4] = [
            ((14.0, 14.0), true, true),
            ((50.0, 14.0), false, true),
            ((14.0, 50.0), true, false),
            ((50.0, 50.0), false, false),
        ];
        for ((cx, cy), left, top) in arcs {
            let in_quadrant =
                (if left { mx <= cx } else { mx >= cx }) && (if top { my <= cy } else { my >= cy });
            if in_quadrant {
                let dist =
                    (((mx - cx).powi(2) + (my - cy).powi(2)).sqrt() - 6.0).abs() - stroke_half;
                mark = mark.max((0.5 - dist * unit).clamp(0.0, 1.0));
            }
        }
        // 2×2 rounded squares (8 units, radius 2); the off-diagonal pair is lighter.
        let squares: [(f32, f32, f32); 4] = [
            (22.0, 22.0, 1.0),
            (35.0, 22.0, 0.65),
            (22.0, 35.0, 0.65),
            (35.0, 35.0, 1.0),
        ];
        for (qx, qy, alpha) in squares {
            let (ccx, ccy) = (qx + 4.0, qy + 4.0);
            let ex = (mx - ccx).abs() - 2.0;
            let ey = (my - ccy).abs() - 2.0;
            let dist =
                (ex.max(0.0).powi(2) + ey.max(0.0).powi(2)).sqrt() + ex.max(ey).min(0.0) - 2.0;
            mark = mark.max((0.5 - dist * unit).clamp(0.0, 1.0) * alpha);
        }
        (plate, mark)
    };
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (SS * SS) as f32;
    for y in 0..size {
        for x in 0..size {
            let (mut plate, mut mark) = (0.0f32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    let (p, m) = sample(px, py);
                    plate += p;
                    mark += m * p;
                }
            }
            plate *= inv;
            mark *= inv;
            if plate <= 0.0 {
                continue;
            }
            // Composite white mark over the plate, then premultiply by the plate coverage.
            let mix = |c: f32| {
                (c * (plate - mark) + 255.0 * mark)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            let i = ((y * size + x) * 4) as usize;
            bgra[i] = mix(PLATE[2]);
            bgra[i + 1] = mix(PLATE[1]);
            bgra[i + 2] = mix(PLATE[0]);
            bgra[i + 3] = (plate * 255.0).round() as u8;
        }
    }
    bgra
}

impl App {
    /// Starts decoding the nearest other virtual desktop's wallpaper that is not cached yet,
    /// if the cache has room for it without evicting a visited desktop.
    pub(super) fn prewarm_wallpapers(&mut self) {
        if self.prewarm.is_some()
            || self.wallpaper_override.is_some()
            || pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some()
        {
            return;
        }
        let Some(current) = self.wallpaper_sig.clone() else {
            return;
        };
        // The last check's read: asking Explorer again here would wait on it on the UI thread.
        let Some(snapshot) = self.last_wallpaper.clone() else {
            return;
        };
        if snapshot.signature() != current {
            // A switch or a wallpaper change in progress: its signal re-arms this.
            return;
        }
        let theme = *self.ctx.theme.borrow();
        let candidates = other_desktop_snapshots(
            &snapshot,
            &wallpaper::desktop_wallpapers(),
            wallpaper::desktop_id_kept(),
        );
        for candidate in candidates {
            if candidate
                .monitors
                .iter()
                .filter_map(|m| m.path.as_deref())
                .any(|p| !p.is_file())
            {
                continue;
            }
            let signature = candidate.signature();
            if signature.eq_ignore_ascii_case(&current) || self.wallpaper_cache.contains(&signature)
            {
                continue;
            }
            let recipes = monitor_recipes(&theme, &candidate, &[]);
            let bytes = recipes.iter().map(MonitorRecipe::estimated_bytes).sum();
            if recipes.is_empty() || !self.wallpaper_cache.has_room(bytes) {
                tracing::debug!(bytes, "no room to prepare another desktop's wallpaper");
                return;
            }
            let result = Arc::new(Mutex::new(None));
            let spawned = {
                let recipes = recipes.clone();
                let result = result.clone();
                let control = self.control.hwnd().0 as isize;
                std::thread::Builder::new()
                    .name("pecofence-wallpaper-prewarm".into())
                    .spawn(move || {
                        let images = pecofence_platform::com::MtaGuard::init()
                            .and_then(|_com| {
                                recipes
                                    .iter()
                                    .map(MonitorRecipe::build_image)
                                    .collect::<Result<Vec<_>>>()
                            })
                            .map_err(|error| error.to_string());
                        if let Ok(mut slot) = result.lock() {
                            *slot = Some(images);
                        }
                        window::post_message(
                            HWND(control as *mut core::ffi::c_void),
                            WM_APP_PREWARM_DONE,
                            0,
                            0,
                        );
                    })
            };
            if let Err(error) = spawned {
                tracing::warn!(%error, "wallpaper prewarm thread failed to start");
                return;
            }
            tracing::debug!(%signature, "preparing another desktop's wallpaper");
            self.prewarm = Some(PrewarmJob {
                signature,
                generation: self.wallpaper_cache.generation(),
                liquid_glass: theme.liquid_glass,
                snapshot: candidate,
                recipes,
                result,
            });
            return;
        }
    }

    /// The startup wallpaper worker finished after the fences went up with the solid backdrop
    /// (Explorer was slow to answer): the glass comes in now, as for a wallpaper change.
    pub(super) fn finish_startup_backdrops(&mut self) {
        let Some(mut job) = self.startup_backdrops.take() else {
            return;
        };
        let control = self.control.hwnd();
        if job.generation != self.wallpaper_cache.generation() || self.wallpaper_sig.is_some() {
            // A theme or layout change, or a wallpaper check, got there first (as in
            // `finish_prewarm`): a read from before it must not be cached or shown.
            tracing::debug!("startup wallpaper arrived late and is stale; discarded");
            if self.wallpaper_sig.is_none() {
                window::post_message(control, WM_APP_WALLPAPER, 0, 0);
            }
            return;
        }
        let theme = *self.ctx.theme.borrow();
        match job.take(&theme, Instant::now()) {
            Ok((backdrops, snapshot, signature)) => {
                self.wallpaper_cache
                    .insert(signature.clone(), backdrops.clone());
                // The check gets the set itself, as in `show_decoded`: a set over the
                // cache's size is not kept there, and the check decoded it a second time.
                self.follow_decoded(&snapshot, "startup", Some((backdrops, signature)));
                // The registry watchers were up before this snapshot was taken, so only the
                // other desktops are left to prepare (as the normal startup path does).
                window::set_timer(control, TIMER_WALLPAPER_PREWARM, WALLPAPER_PREWARM_DELAY_MS);
            }
            Err(error) => {
                tracing::warn!(%error, "wallpaper unavailable at startup; solid backdrop");
                // Not readable: keep trying as for a signal (as the normal startup path does).
                window::post_message(control, WM_APP_WALLPAPER, 0, 0);
            }
        }
    }

    /// The worker finished: cache the set (uploading clear glass right away, so its pixels
    /// leave process memory) unless the theme, layout or file changed meanwhile, then
    /// prepare the next desktop.
    pub(super) fn finish_prewarm(&mut self) {
        let Some(job) = self.prewarm.take() else {
            return;
        };
        let Some(result) = job.result.lock().ok().and_then(|mut slot| slot.take()) else {
            self.prewarm = Some(job);
            return;
        };
        let images = match result {
            Ok(images) => images,
            Err(error) => {
                tracing::debug!(%error, "another desktop's wallpaper could not be prepared");
                return;
            }
        };
        let liquid_glass = self.ctx.theme.borrow().liquid_glass;
        if job.generation != self.wallpaper_cache.generation()
            || job.liquid_glass != liquid_glass
            || job.snapshot.signature() != job.signature
        {
            tracing::debug!("prepared wallpaper is stale; discarded");
            self.prewarm_wallpapers();
            return;
        }
        let set: Rc<Vec<MonitorBackdrop>> = Rc::new(
            job.recipes
                .into_iter()
                .zip(images)
                .map(|(recipe, image)| recipe.finish(image, liquid_glass))
                .collect(),
        );
        let backdrops = Rc::new(BackdropSets {
            acrylic: set.clone(),
            ..Default::default()
        });
        if !self
            .wallpaper_cache
            .insert_if_room(job.signature, backdrops)
        {
            return;
        }
        if liquid_glass
            && let Err(error) = self
                .ctx
                .bitmaps
                .borrow_mut()
                .preload_wallpaper(&self.ctx.stack, &set)
        {
            // The first draw uploads it instead.
            tracing::debug!(%error, "prepared wallpaper upload deferred");
        }
        tracing::info!("wallpaper prepared for another desktop");
        self.prewarm_wallpapers();
    }

    /// A wallpaper signal or the 5 s poll: follows the Windows wallpaper and the live
    /// wallpapers over it, and captures those that are due, once the reader's worker has read
    /// it (`on_wallpaper_read`). A poll while a read is out is skipped.
    pub(super) fn check_wallpaper(&mut self, reason: &'static str) {
        self.wallpaper_reader.request(reason);
    }

    /// The reader's answer: the check it was for runs on it, then a check asked for meanwhile
    /// starts. `discard` while the monitors settle: the display change rebuilds the backdrops.
    pub(super) fn on_wallpaper_read(&mut self, discard: bool) {
        if let Some((reason, read)) = self.wallpaper_reader.answer(Duration::ZERO) {
            match read {
                Ok(snapshot) if discard => {
                    self.last_wallpaper = Some(snapshot);
                    tracing::debug!(reason, "wallpaper read while monitors settle; not shown");
                }
                Ok(snapshot) => self.follow_snapshot(&snapshot, reason),
                Err(error) => tracing::debug!(reason, %error, "wallpaper not readable"),
            }
        }
        if let Some(reason) = self.wallpaper_reader.take_again() {
            self.wallpaper_reader.request(reason);
        }
    }

    /// A fresh read for a rebuild, waited for `REFRESH_WAIT` at most; None when Explorer did not
    /// answer in time (its answer then runs a check, which rebuilds the backdrops).
    fn read_wallpaper_now(
        &mut self,
    ) -> Option<std::result::Result<wallpaper::WallpaperSnapshot, String>> {
        let started = Instant::now();
        if self.wallpaper_reader.is_pending() {
            // A check's read, started before what this rebuild is for (a display change): its
            // check runs again afterwards (`on_wallpaper_read`), and a new read follows.
            let Some((reason, _)) = self.wallpaper_reader.answer(REFRESH_WAIT) else {
                tracing::info!(
                    waited_ms = started.elapsed().as_millis(),
                    "wallpaper read still out; backdrops rebuilt when it is back"
                );
                return None;
            };
            self.wallpaper_reader.queue(reason);
        }
        self.wallpaper_reader.request(wallpaper_refresh::REFRESH);
        let left = REFRESH_WAIT.saturating_sub(started.elapsed());
        let answer = self.wallpaper_reader.answer(left).map(|(_, read)| read);
        if answer.is_none() {
            tracing::info!(
                waited_ms = started.elapsed().as_millis(),
                "Explorer did not answer the wallpaper read in time; backdrops rebuilt when it does"
            );
        }
        answer
    }

    /// Decodes the wallpaper of `snapshot` for `theme` on a worker thread and hands the
    /// backdrops built from it to `then` on this thread (`why` names the caller in the log).
    /// The decode, with its blur and tint, takes 0.1 to 0.4 s (a 4K picture about 0.36 s;
    /// 427 ms once on a test box with two processors, for a configuration import), and while
    /// this thread did it no fence answered. False: no thread for it, `then` is not called.
    fn decode_backdrops(
        &mut self,
        theme: Theme,
        snapshot: wallpaper::WallpaperSnapshot,
        why: &'static str,
        then: impl FnOnce(&mut App, Result<(Rc<BackdropSets>, String)>) + Send + 'static,
    ) -> bool {
        let signature = backdrop_signature(&snapshot, &self.live);
        // The solid look has no pictures (as `StartupBackdrops::take`).
        let recipes = if pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some() {
            Vec::new()
        } else {
            monitor_recipes(&theme, &snapshot, &self.live)
        };
        let started = Instant::now();
        self.decode_pictures(recipes, why, move |app, recipes, images| {
            let brightness = images.as_deref().map_or(0, backdrop_brightness);
            let built = app.finish_backdrops(theme, &snapshot, &signature, recipes, images);
            tracing::info!(
                why,
                ok = built.is_ok(),
                error = built.as_ref().err().map(|e| e.to_string()),
                position = ?snapshot.position,
                elapsed_ms = started.elapsed().as_millis(),
                brightness,
                "backdrops ready"
            );
            then(app, built.map(|backdrops| (backdrops, signature)));
        })
    }

    /// Builds the pictures of `recipes` on a worker thread (the decode, the blur and the tint)
    /// and hands them to `then` on this thread. False: no thread for it, `then` is not called.
    pub(super) fn decode_pictures(
        &self,
        recipes: Vec<MonitorRecipe>,
        why: &'static str,
        then: impl FnOnce(&mut App, Vec<MonitorRecipe>, std::result::Result<Vec<Image>, String>)
        + Send
        + 'static,
    ) -> bool {
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        tracing::debug!(
            why,
            monitors = recipes.len(),
            "backdrops: the wallpaper is decoded on a worker thread; the fences keep theirs until it is done"
        );
        let work = move || {
            let images = pecofence_platform::com::MtaGuard::init()
                .and_then(|_com| {
                    recipes
                        .iter()
                        .map(MonitorRecipe::build_image)
                        .collect::<Result<Vec<_>>>()
                })
                .map_err(|error| error.to_string());
            let to_check =
                (images.as_ref().ok()).and_then(|images| backdrop_to_check(&recipes, images));
            let job: super::light_host::UiJob =
                Box::new(move |app: &mut App| then(app, recipes, images));
            Self::post_job(&jobs, control, job);
            if let Some(built) = to_check {
                check_backdrop(built);
            }
        };
        let spawned = std::thread::Builder::new()
            .name("pecofence-wallpaper-decode".into())
            .spawn(work);
        if let Err(error) = &spawned {
            tracing::warn!(%error, why, "wallpaper decode thread failed to start; the backdrops stay as they are");
        }
        spawned.is_ok()
    }

    /// The worker's pictures as backdrops (`decode_backdrops`), on this thread. An error when
    /// the decode failed, or when what was decoded is no longer the wallpaper: Explorer
    /// replaced the file while it was read, or a newer read came meanwhile.
    fn finish_backdrops(
        &self,
        theme: Theme,
        snapshot: &wallpaper::WallpaperSnapshot,
        signature: &str,
        recipes: Vec<MonitorRecipe>,
        images: std::result::Result<Vec<Image>, String>,
    ) -> Result<Rc<BackdropSets>> {
        let images = images.map_err(|message| {
            windows_core::Error::new(windows_core::HRESULT(0x8000_4005_u32 as i32), message)
        })?;
        if pecofence_core::brand::var_os("PECOFENCE_SOLID").is_some() {
            return Ok(Rc::new(BackdropSets::default()));
        }
        let backdrops: Vec<MonitorBackdrop> = recipes
            .into_iter()
            .zip(images)
            .map(|(recipe, image)| recipe.finish(image, theme.liquid_glass))
            .collect();
        let newer_read = (self.last_wallpaper.as_ref())
            .is_some_and(|last| last.signature() != snapshot.signature());
        if backdrops.is_empty()
            || newer_read
            || signature != backdrop_signature(snapshot, &self.live)
        {
            // Not cached under the old metadata, or a later desktop round trip could
            // resurrect it.
            return Err(pending());
        }
        let unreadable = unreadable_monitors(&self.live);
        if !unreadable.is_empty() {
            tracing::debug!(
                monitors = unreadable.len(),
                liquid_glass = theme.liquid_glass,
                "backdrops: live wallpaper not readable; Liquid Glass panes there are see-through"
            );
        }
        Ok(Rc::new(BackdropSets {
            acrylic: Rc::new(backdrops),
            unreadable,
        }))
    }

    /// The pictures of a wallpaper `show_wallpaper` had not seen are there: its check runs
    /// again and finds them. Not after a theme, scale or monitor change meanwhile
    /// (`generation`): that rebuild decodes for itself.
    fn show_decoded(
        &mut self,
        snapshot: wallpaper::WallpaperSnapshot,
        wanted: &str,
        generation: u64,
        built: Result<(Rc<BackdropSets>, String)>,
        reason: &'static str,
    ) {
        // A check for another wallpaper may have a decode of its own under way by now.
        if self.decoding.as_deref() == Some(wanted) {
            self.decoding = None;
        }
        match built {
            Ok((backdrops, signature)) if generation == self.wallpaper_cache.generation() => {
                self.wallpaper_cache
                    .insert(signature.clone(), backdrops.clone());
                // The check gets the set itself. The cache keeps no set of a live wallpaper
                // (a capture is never shown again) and none over its size: a check that
                // looked for the decoded set there did not find it and decoded it again, at
                // once and for ever, and the fences never got it (a player whose picture
                // cannot be read: the fences kept the glass of the wallpaper under it).
                self.follow_decoded(&snapshot, reason, Some((backdrops, signature)));
            }
            Ok(_) => tracing::debug!(reason, "wallpaper decoded before a rebuild; discarded"),
            Err(error) => {
                tracing::info!(reason, %error, "wallpaper not ready; retaining last backdrop")
            }
        }
    }

    /// What a check does once the wallpaper has been read (also run on the startup snapshot,
    /// whose read happened on a worker).
    pub(super) fn follow_snapshot(
        &mut self,
        snapshot: &wallpaper::WallpaperSnapshot,
        reason: &'static str,
    ) {
        self.follow_decoded(snapshot, reason, None);
    }

    /// [`Self::follow_snapshot`], with the set a worker thread decoded for this check and the
    /// signature it was decoded for (`show_decoded`).
    fn follow_decoded(
        &mut self,
        snapshot: &wallpaper::WallpaperSnapshot,
        reason: &'static str,
        decoded: Option<(Rc<BackdropSets>, String)>,
    ) {
        self.last_wallpaper = Some(snapshot.clone());
        self.detect_live_wallpapers(snapshot);
        let refreshed = self.show_wallpaper(snapshot, reason, decoded);
        // A wallpaper signal, or a new wallpaper the poll found without one.
        if reason == "notification" || (reason == "poll" && refreshed) {
            self.resettle_live_wallpapers();
        }
        self.capture_live_wallpapers(LIVE_REFRESH);
        self.tell_live_wallpaper();
    }

    /// Wallpaper-only refresh: reuse a recent desktop's pixels and preserve icon/geometry
    /// caches. Failed reads must not advance the signature, so the next check can retry.
    /// True when the backdrops were rebuilt.
    fn show_wallpaper(
        &mut self,
        snapshot: &wallpaper::WallpaperSnapshot,
        reason: &'static str,
        decoded: Option<(Rc<BackdropSets>, String)>,
    ) -> bool {
        let signature = backdrop_signature(snapshot, &self.live);
        if self.wallpaper_sig.as_ref() == Some(&signature) {
            return false;
        }
        // The same files with new contents: the old set can never be shown again. Drop it
        // before inserting the new one so the byte cap does not evict another desktop's set.
        if let Some(old) = self.wallpaper_sig.as_deref()
            && supersedes(old, &signature)
        {
            self.wallpaper_cache.remove(old);
        }
        let started = Instant::now();
        let cached = self.wallpaper_cache.get(&signature);
        let cache_hit = cached.is_some();
        // The set decoded for this check, when it is still the one wanted (the live
        // wallpapers were looked at again since).
        let decoded = decoded
            .filter(|(_, of)| *of == signature)
            .map(|(set, _)| set);
        let backdrops = match cached.or(decoded) {
            Some(backdrops) => backdrops,
            // A wallpaper not seen before is decoded on a worker thread, and this check runs
            // again with its pictures (`show_decoded`); the last backdrop stays until then, as
            // it did while this thread decoded. One decode per wallpaper: while a change
            // settles the checks come every 100 ms.
            None => {
                if self.decoding.as_deref() != Some(signature.as_str()) {
                    let theme = *self.ctx.theme.borrow();
                    let (shown, generation) = (snapshot.clone(), self.wallpaper_cache.generation());
                    let wanted = signature.clone();
                    let started = self.decode_backdrops(
                        theme,
                        snapshot.clone(),
                        reason,
                        move |app, built| {
                            app.show_decoded(shown, &wanted, generation, built, reason)
                        },
                    );
                    self.decoding = started.then_some(signature);
                }
                return false;
            }
        };
        // What Explorer answered differently from the read whose backdrops were shown.
        let differs = self
            .wallpaper_sig
            .as_deref()
            .map(|shown| key_change(shown, &signature))
            .unwrap_or_default();
        self.wallpaper_sig = Some(signature);
        *self.ctx.backdrops.borrow_mut() = backdrops.clone();
        for window in self.fences.values() {
            window.set_backdrops(backdrops.clone());
        }
        // How long ago each change signal came: none before a refresh the poll found means the
        // signals did not reach this process.
        let [setting_change, desktop_key, desktops_key, themes_folder] =
            wallpaper::signal_ages_ms();
        tracing::info!(
            reason,
            cache_hit,
            elapsed_ms = started.elapsed().as_millis(),
            last_setting_change_ms = ?setting_change,
            last_desktop_key_ms = ?desktop_key,
            last_desktops_key_ms = ?desktops_key,
            last_themes_folder_ms = ?themes_folder,
            differs,
            "wallpaper refreshed"
        );
        true
    }

    /// Explorer's 「文件扩展名」 setting: when it is not what was seen last (or `anyway`, once
    /// in a run), every icon's name is asked from the shell again, so all names are written
    /// the same way, as on Windows' desktop.
    ///
    /// The shell lists each folder of the desktop for that, which a thread of its own does
    /// (`names_listed` takes the names): on the thread of the windows the listing was most
    /// of the first one-minute tick (18 of 20 ms as a rule on a test box, 62 and 163 ms on a
    /// busy one), and it waits as long as the folder does (OneDrive, a share).
    pub(super) fn follow_extensions_setting(&mut self, anyway: bool) {
        let show = pecofence_platform::shell_icons::show_extensions();
        let switched = std::mem::replace(&mut self.show_extensions, show) != show;
        if !switched && !anyway {
            return;
        }
        let folders = self.state.display_name_folders();
        self.names_asked += 1;
        let (serial, count) = (self.names_asked, folders.len());
        let (out, control) = (self.names_listed.clone(), self.control.hwnd().0 as isize);
        let spawned = std::thread::Builder::new()
            .name("pecofence-icon-names".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let _apartment = pecofence_platform::com::MtaGuard::init();
                test_slow_names();
                let listed = crate::state::list_display_names(folders);
                let ms = started.elapsed().as_millis() as u64;
                *out.lock().unwrap_or_else(|e| e.into_inner()) = Some((serial, listed, ms));
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    crate::commands::WM_APP_NAMES_LISTED,
                    0,
                    0,
                );
            });
        let started = spawned.is_ok();
        tracing::info!(
            show_extensions = show,
            switched,
            folders = count,
            serial,
            started,
            "Explorer's file name extensions setting was read: the icons' names are asked again, on a thread of their own"
        );
    }

    /// The thread of `follow_extensions_setting` has the shell's names: the ones that differ
    /// are taken, unless the names were asked again since (that ask's thread brings them).
    pub(super) fn names_listed(&mut self) {
        let left = self
            .names_listed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some((serial, listed, ms)) = left else {
            return;
        };
        if serial != self.names_asked {
            let last = self.names_asked;
            tracing::info!(
                serial,
                last,
                ms,
                "the icons' names were listed: dropped, they were asked again since"
            );
            return;
        }
        let renamed = self.state.take_display_names(&listed);
        tracing::info!(
            serial,
            folders = listed.len(),
            renamed,
            ms,
            "the icons' names were listed: the changed ones are taken"
        );
        if renamed > 0 {
            self.refresh_portals();
            self.refresh_all();
            self.schedule_save();
        }
    }

    pub(super) fn on_system_settings_changed(&mut self) {
        self.refresh_language();
        // The region's time and date formats (12 or 24 hours) may be what changed.
        self.refresh_clocks("a system setting changed");
        self.ctx
            .motion
            .set_enabled(sysparams::client_area_animation());
        self.ctx
            .behavior
            .wheel_lines
            .set(sysparams::wheel_scroll_lines());
        let single_click = pecofence_platform::shell_icons::single_click_open();
        if self.ctx.behavior.single_click.replace(single_click) != single_click {
            tracing::info!(single_click, "Explorer's click to open setting changed");
        }
        let info_tips = pecofence_platform::shell_icons::show_info_tips();
        if self.ctx.behavior.info_tips.replace(info_tips) != info_tips {
            tracing::info!(info_tips, "Explorer's pop-up description setting changed");
        }
        self.follow_extensions_setting(false);
        if self.name_edit_waits && !pecofence_platform::shell_icons::desktop_icons_hidden() {
            self.name_edit_waits = false;
            window::set_timer(self.control.hwnd(), TIMER_NAME_EDIT, 500);
        }
        let icons_only = pecofence_platform::shell_icons::icons_only();
        if std::mem::replace(&mut self.icons_only, icons_only) != icons_only {
            let asked = self.ctx.icons.borrow_mut().recheck_previews();
            tracing::info!(
                icons_only,
                asked,
                "Explorer's always show icons, never thumbnails setting changed: the thumbnails and folder previews are asked again"
            );
        }
        self.apply_fonts();
        // Any broadcast that reaches us after the work area moved (taskbar, DPI, resolution
        // races) must re-layout, or every later set_fence_bounds normalizes against a stale
        // work area and the saved geometry drifts by the taskbar height. Once the monitors
        // settled, like a display change.
        if !self.follow_work_areas("a settings broadcast") {
            self.refresh_visuals(false);
        }
    }

    /// Lays the fences out again when a work area is not what the layout knows. True: it will.
    pub(super) fn follow_work_areas(&self, behind: &str) -> bool {
        let moved = work_areas() != self.state.work_areas;
        if moved {
            tracing::info!(behind, "work areas changed; re-laying out");
            window::set_timer(self.control.hwnd(), TIMER_WORKAREA, DISPLAY_SETTLE_MS);
        }
        moved
    }

    /// Icon labels and List / Details rows follow the desktop's icon-title font
    /// (`SPI_GETICONTITLELOGFONT`, which already carries the Accessibility text size; re-read on
    /// WM_SETTINGCHANGE) unless the custom theme names its own (its size times the text size),
    /// and titles the theme's title font. 「字体」 (`font`, feedback #208) takes the place of
    /// both families, at the sizes and weights they have, and 「图标名称字号」 (`label_size`,
    /// feedback #239, #391) makes the names smaller or larger from there. When a font changed, every fence
    /// refits its labels and re-lays out its grid or rows, then settles its auto height.
    /// The texts the start is about to draw, laid out ahead on a thread of their own
    /// (`fence_chrome::prepare_text`). With `wake`, when the App is made: the fences' titles,
    /// which the start waits for (`start_text_in`: the flag in `start_texts`, `wake` has the
    /// waiting start look again), and behind them the names of the icons known from the last
    /// run. Without, after the start's sync of the desktop: the names it brought (a first
    /// start knows none before), which nothing waits for.
    pub(super) fn prepare_start_text(&mut self, wake: Option<&sync::StartWake>) {
        /// Names laid out ahead at most: what a text needs from a font's file is shared by
        /// the texts of its script, and a start shows a few hundred names at most.
        const NAMES: usize = 400;
        let mut new = |texts: &mut dyn Iterator<Item = String>, most: usize| -> Vec<String> {
            let texts: Vec<String> = texts
                .filter(|text| !text.is_empty() && !self.start_texts_laid.contains(text))
                .take(most)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            self.start_texts_laid.extend(texts.iter().cloned());
            texts
        };
        let titles: Vec<String> = self
            .state
            .fences()
            .iter()
            .map(|f| f.title.clone())
            .collect();
        let names: Vec<String> = (self.state.config.items.values())
            .map(|item| item.display_name.clone())
            .collect();
        let titles = new(&mut titles.into_iter(), usize::MAX);
        let names = new(&mut names.into_iter(), NAMES);
        if titles.is_empty() && names.is_empty() {
            return;
        }
        // Set when the titles are laid out, and also when no thread could be had for them.
        struct Done(
            std::sync::Arc<std::sync::atomic::AtomicBool>,
            Option<sync::StartWake>,
        );
        impl Drop for Done {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::Release);
                if let Some(wake) = &self.1 {
                    wake.ping();
                }
            }
        }
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if wake.is_some() {
            self.start_texts.push(flag.clone());
        }
        let done = Done(flag, wake.cloned());
        // The fonts as `apply_fonts` will set them: it runs when the titles are laid out, so
        // that its own first layout finds the fonts' files open.
        let (title_face, title_weight, label) = self.wanted_fonts(false);
        pecofence_render::fence_chrome::prepare_text(
            pecofence_render::fence_chrome::TextFonts::new(title_face, title_weight, label),
            titles,
            names,
            Box::new(move || drop(done)),
        );
    }

    /// The fonts the fences are to be drawn in (see `apply_fonts`): the titles' family and
    /// weight, and the icon names' family, size and weight. `say`: a chosen font that is not
    /// installed is logged.
    fn wanted_fonts(&self, say: bool) -> (Option<String>, Option<i32>, Option<(String, f32, i32)>) {
        let fonts = self
            .custom_theme
            .as_ref()
            .map(|c| c.fonts.clone())
            .unwrap_or_default();
        let chosen = self.state.config.settings.font.clone();
        let chosen = chosen.filter(|face| !face.trim().is_empty()).filter(|face| {
            let installed = pecofence_platform::fonts::font_family_exists(face);
            if !installed && say {
                tracing::warn!(font = %face, "the chosen font is not installed; the built-in fonts stay");
            }
            installed
        });
        let title_family = chosen.clone().or(fonts.title_family);
        let system = sysparams::icon_title_font();
        let text_scale = sysparams::text_scale_percent() as f32 / 100.0;
        // 图标名称字号, a step from the size the names have by themselves.
        let step = self.state.config.settings.label_size.label_scale();
        let family = chosen
            .or(fonts.label_family)
            .or_else(|| system.as_ref().map(|f| f.family.clone()));
        let label = family.map(|family| {
            let size = fonts
                .label_size
                .map(|s| s * text_scale)
                .or(system.as_ref().map(|f| f.size_dip))
                .unwrap_or(12.0 * text_scale);
            let weight = fonts
                .label_weight
                .or(system.as_ref().map(|f| f.weight))
                .unwrap_or(400);
            (family, size * step, weight)
        });
        (title_family, fonts.title_weight, label)
    }

    pub(super) fn apply_fonts(&mut self) {
        // A setting or a theme that changes while the start waits for its reads and texts:
        // the start sets the fonts itself when it goes on, from what the settings say then
        // (`start_goes_on`). Setting a font lays a text out, and the font's file may be the
        // one the texts' thread still waits for.
        if self.start_waits_for_reads() {
            tracing::info!(
                "fonts: a change during the start's wait is taken up when the fence windows are made"
            );
            return;
        }
        let (title_family, title_weight, label) = self.wanted_fonts(true);
        let titles = self
            .ctx
            .chrome
            .set_title_font(title_family.as_deref(), title_weight)
            .unwrap_or(false);
        let labels = label.as_ref().is_some_and(|(family, size, weight)| {
            self.ctx
                .chrome
                .set_icon_title_font(family, *size, pecofence_render::FontWeight(*weight))
                .unwrap_or(false)
        });
        if !titles && !labels {
            return;
        }
        let size = self.ctx.chrome.label_size();
        let family = label.map(|(family, _, _)| family);
        tracing::info!(label = ?family, title = ?title_family, size, "fonts changed");
        // The shadows a theme draws under text were made from the old font's glyphs.
        self.ctx.chrome.forget_text_shadows();
        let ids: Vec<FenceId> = self.fences.keys().copied().collect();
        for id in ids {
            if let Some(w) = self.fences.get(&id) {
                w.on_icon_font_changed();
            }
            self.apply_auto_height(id);
        }
    }

    /// Watches the `themes` folder once it exists; a watcher ends when its folder goes away.
    pub(super) fn sync_theme_watcher(&mut self) {
        if self.theme_watcher.as_ref().is_some_and(|w| w.is_running()) {
            return;
        }
        self.theme_watcher = None;
        let dir = self.state.themes_dir();
        if !dir.is_dir() {
            return;
        }
        let control = self.control.hwnd().0 as isize;
        let watcher = DirWatcher::start(&dir, move |_| {
            window::post_message(
                HWND(control as *mut core::ffi::c_void),
                WM_APP_THEMES_CHANGED,
                0,
                0,
            );
        });
        match watcher {
            Ok(w) => self.theme_watcher = Some(w),
            Err(e) => tracing::warn!(dir = %dir.display(), error = %e, "themes watcher failed"),
        }
    }

    /// A theme file was saved, added or removed: the fences take the chosen file as it is now,
    /// and Settings lists the folder again.
    pub(super) fn on_themes_changed(&mut self) {
        self.refresh_visuals(false);
        self.push_settings_state();
    }

    pub(super) fn refresh_visuals(&mut self, force: bool) {
        // The pictures a call before this one had decoded for its theme (see below).
        let decoded = self.decoded.take();
        let mode = self.theme_override.unwrap_or_else(|| {
            pick_theme_mode(
                self.state.config.settings.theme,
                &Args {
                    light: false,
                    dark: false,
                    wallpaper_override: None,
                    portable: false,
                    no_hide_icons: false,
                    exit_after_ms: None,
                    dump_stats: false,
                    open_settings: false,
                    new_fence: false,
                    portal: None,
                    test_script: None,
                    instance: None,
                    restarted_after_crash: None,
                    restart_times: None,
                },
            )
        });
        let accent = systheme::accent_palette();
        let accent_changed = accent != self.accent;
        let loaded = load_custom_theme(&self.state);
        self.custom_theme_error = loaded.as_ref().err().cloned();
        let custom = loaded.ok().flatten();
        let style = custom
            .as_ref()
            .map_or(self.state.config.settings.theme_style, |c| c.base);
        let style_changed = self.ctx.theme.borrow().liquid_glass
            != (style == pecofence_core::ThemeStyle::LiquidGlass)
            || custom != self.custom_theme;
        let corners = self.state.config.settings.fence_corners;
        let theme = theme_for(mode, style, custom.as_ref(), accent.as_ref(), corners);
        // 栅栏圆角 alone keeps the wallpaper sets and the icons, so it shows at once.
        let corners_changed = self.ctx.theme.borrow().corner_radius != theme.corner_radius;
        if mode == self.theme_mode
            && !style_changed
            && !accent_changed
            && !corners_changed
            && !force
        {
            return;
        }
        let theme_changed = mode != self.theme_mode || style_changed;
        // The wallpaper sets are accent-independent and expensive: rebuild them only for a
        // mode change (or a forced refresh), not for a Settings › Colours retint. They are
        // decoded on a worker thread, and until the pictures are there nothing changes: this
        // runs again then, and the fences take the theme and its backdrops in one step, as
        // they did when this thread decoded and no fence answered meanwhile.
        let built = match decoded.filter(|(for_theme, _)| *for_theme == theme) {
            Some((_, built)) => Some(built),
            // One decode per look: Windows announces a change of its colour mode several
            // times in a row. A forced refresh (the monitors changed) always gets its own.
            None if !force && self.refreshing == Some(theme) => return,
            None if theme_changed || force => match self.read_wallpaper_now() {
                Some(Ok(snapshot)) => {
                    self.last_wallpaper = Some(snapshot.clone());
                    self.refresh_jobs += 1;
                    let job = self.refresh_jobs;
                    let again = move |app: &mut App, built| {
                        // A change that came later has a decode of its own.
                        if app.refresh_jobs == job {
                            app.refreshing = None;
                            app.decoded = Some((theme, built));
                            app.refresh_visuals(force);
                        }
                    };
                    if self.decode_backdrops(theme, snapshot, "look or layout changed", again) {
                        self.refreshing = Some(theme);
                        return;
                    }
                    None
                }
                Some(Err(error)) => Some(Err(windows_core::Error::new(
                    windows_core::HRESULT(0x8000_4005_u32 as i32),
                    error,
                ))),
                // The read's answer runs a check: with no signature it rebuilds the backdrops.
                None => None,
            },
            None => None,
        };
        self.custom_theme = custom;
        if style_changed {
            // Before the fences take the theme, so their title rows lay out in its font.
            self.apply_fonts();
            // The old theme's shadows (its blur, its fonts) are not drawn again.
            self.ctx.chrome.forget_text_shadows();
        }
        let backdrops = if theme_changed || force {
            // Theme/DPI/layout changes invalidate cached material recipes and coordinates.
            self.wallpaper_cache.clear();
            window::set_timer(
                self.control.hwnd(),
                TIMER_WALLPAPER_PREWARM,
                WALLPAPER_PREWARM_DELAY_MS,
            );
            match built {
                Some(Ok((backdrops, signature))) => {
                    self.wallpaper_cache
                        .insert(signature.clone(), backdrops.clone());
                    self.wallpaper_sig = Some(signature);
                    backdrops
                }
                Some(Err(error)) => {
                    tracing::warn!(%error, "backdrop refresh deferred until wallpaper is readable");
                    self.wallpaper_sig = None;
                    window::post_message(self.control.hwnd(), WM_APP_WALLPAPER, 0, 0);
                    self.ctx.backdrops.borrow().clone()
                }
                // The read's answer runs a check: with no signature it rebuilds the backdrops.
                None => {
                    self.wallpaper_sig = None;
                    self.ctx.backdrops.borrow().clone()
                }
            }
        } else {
            self.ctx.backdrops.borrow().clone()
        };
        if mode != self.theme_mode || force {
            apply_menu_colors(self.state.config.settings.menu_color, mode, "colour mode");
        }
        self.theme_mode = mode;
        self.accent = accent;
        *self.ctx.theme.borrow_mut() = theme;
        *self.ctx.backdrops.borrow_mut() = backdrops.clone();
        // Icon bitmaps are accent-independent: an accent-only change (Settings > Colours)
        // keeps them; a mode change or a forced refresh re-extracts them.
        if theme_changed || force {
            // Wallpaper uploads follow their backdrop set: a rebuilt set uploads afresh.
            self.ctx.bitmaps.borrow_mut().clear_keyed();
        }
        let shadow = shadow_style_for(&theme);
        self.ctx.shadow_style.set(shadow);
        if let Some(h) = &self.settings {
            if theme_changed {
                h.set_theme(mode, theme.liquid_glass);
            }
            self.push_settings_state();
        }
        self.smart_editor_theme_changed(theme_changed.then_some((mode, theme.liquid_glass)));
        for w in self.fences.values() {
            w.set_theme(theme, backdrops.clone(), shadow);
        }
        // Leaving Liquid Glass stops the draws that would otherwise release old textures.
        self.ctx.bitmaps.borrow_mut().prune_wallpapers();
        if style_changed {
            // Liquid Glass needs about 60 MB more GPU memory than Fluent: the next idle point
            // reads the new style's baseline instead of rebuilding the render stack for it.
            self.gpu_baseline = None;
        }
        let chosen = self.state.config.settings.custom_theme.as_deref();
        tracing::info!(
            ?mode,
            ?style,
            theme = theme_label(chosen),
            loaded = self.custom_theme.is_some(),
            square_corners = corners == pecofence_core::FenceCorners::Square,
            corner_dip = theme.corner_radius,
            accent = ?accent.map(|a| a.accent),
            "theme refreshed"
        );
        // The card that offers Fluent leaves at once when the user chose Fluent elsewhere.
        self.retire_live_wallpaper_card();
    }

    /// Global icon tint / shortcut arrows changed: flush the caches and let icons reload
    /// processed. 图标融入背景 alone changed: the icons stay, the fences are drawn again, and
    /// off also drops the uploads of the calm copies (their keys end in `~`).
    pub(super) fn apply_icon_variant(&mut self) {
        let settings = &self.state.config.settings.icons;
        let (variant, calm) = (icon_variant_for(settings), settings.chameleon);
        let started = std::time::Instant::now();
        let (reload, copies) = {
            let mut icons = self.ctx.icons.borrow_mut();
            (icons.set_variant(variant), icons.set_calm(calm))
        };
        if reload {
            self.ctx.bitmaps.borrow_mut().clear_keyed();
            for w in self.fences.values() {
                w.drop_icons();
            }
        }
        let Some(copies) = copies else {
            return;
        };
        let mut bitmaps = self.ctx.bitmaps.borrow_mut();
        let before = bitmaps.len();
        if !calm {
            bitmaps.retain(|key| !key.ends_with('~'));
        }
        let uploads_dropped = before - bitmaps.len();
        drop(bitmaps);
        tracing::info!(
            on = calm,
            copies,
            uploads_dropped,
            reload,
            ms = (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0,
            "calm icons switched: the cached icons stay, their calm copies are made or dropped"
        );
        if !reload {
            for w in self.fences.values() {
                w.redraw();
            }
        }
    }
}

#[cfg(test)]
mod prewarm_tests {
    use super::other_desktop_snapshots;
    use pecofence_platform::RECT;
    use pecofence_platform::wallpaper::{MonitorWallpaper, Position, WallpaperSnapshot};
    use std::path::PathBuf;

    #[test]
    fn other_desktops_nearest_first_each_picture_once() {
        let rect = |right| RECT {
            left: 0,
            top: 0,
            right,
            bottom: 10,
        };
        let current = WallpaperSnapshot {
            position: Position::Fill,
            background: [0, 0, 0],
            monitors: vec![
                MonitorWallpaper {
                    monitor_id: "live".into(),
                    rect: rect(10),
                    path: Some("C:/here.jpg".into()),
                },
                // Disconnected output: stays without a picture.
                MonitorWallpaper {
                    monitor_id: "gone".into(),
                    rect: rect(0),
                    path: None,
                },
            ],
        };
        let desk = |n: u8, path: Option<&str>| ([n; 16], path.map(PathBuf::from));
        let desktops = [
            desk(0, Some("C:/a.jpg")),
            desk(1, Some("C:/b.jpg")),
            desk(2, Some("C:/here.jpg")),
            desk(3, None),
            desk(4, Some("C:/A.JPG")),
            desk(5, Some("C:/c.jpg")),
        ];
        let paths: Vec<Vec<Option<PathBuf>>> =
            other_desktop_snapshots(&current, &desktops, Some([2; 16]))
                .into_iter()
                .map(|s| s.monitors.into_iter().map(|m| m.path).collect())
                .collect();
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            paths,
            vec![
                // The current desktop (2) and desktop 3 (no picture of its own) are skipped;
                // desktop 4's picture is desktop 0's in another spelling, listed once.
                vec![p("C:/b.jpg"), None],
                vec![p("C:/A.JPG"), None],
                vec![p("C:/c.jpg"), None],
            ]
        );
    }
}

#[cfg(test)]
mod backdrop_check_tests {
    use super::check_words;

    #[test]
    fn a_report_says_why_the_desktop_was_not_read() {
        assert_eq!(check_words(55, 58, ""), "backdrop 55, desktop 58");
        assert_eq!(
            check_words(55, -1, "PrintWindow drew nothing"),
            "backdrop 55, desktop unread (PrintWindow drew nothing)"
        );
        assert_eq!(check_words(-1, -1, ""), "backdrop not checked");
        // A black desktop is a number, not "unread".
        assert_eq!(check_words(7, 0, ""), "backdrop 7, desktop 0");
    }
}

#[cfg(test)]
mod tray_icon_tests {
    use super::tray_icon_image;

    /// Every pixel is premultiplied (colour ≤ alpha) and the corners stay transparent.
    #[test]
    fn tray_icon_is_premultiplied_with_rounded_corners() {
        for size in [16, 20, 24, 32, 48] {
            let px = tray_icon_image(size, [0, 0, 0], true);
            assert_eq!(px.len(), (size * size * 4) as usize);
            for c in px.chunks(4) {
                assert!(
                    c[0] <= c[3] && c[1] <= c[3] && c[2] <= c[3],
                    "not premultiplied"
                );
            }
            assert!(
                px[3] < 40,
                "corner pixel must be (nearly) transparent at {size}"
            );
            let centre = (((size / 2) * size + size / 2) * 4) as usize;
            assert_eq!(px[centre + 3], 255, "plate must be opaque at {size}");
        }
    }

    /// Writes raw BGRA dumps for a visual check: `cargo test -p pecofence tray_icon_dump -- --ignored`.
    #[test]
    #[ignore]
    fn tray_icon_dump() {
        for size in [16, 20, 24, 32, 48, 64] {
            let px = tray_icon_image(size, [0, 0, 0], true);
            std::fs::write(format!("../../.cache/tray-{size}.bgra"), px).unwrap();
        }
    }
}

#[cfg(test)]
mod ready_theme_tests {
    use super::*;

    /// Every ready-made theme loads by its name and names no font (a missing font would
    /// refuse the theme); a name that is not on the list loads nothing.
    #[test]
    fn ready_themes_load_by_name() {
        for name in READY_THEMES {
            let text = ready_theme(&format!("{READY_THEME_PREFIX}{name}")).expect(name);
            let theme = CustomTheme::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(theme.fonts, Default::default(), "{name}");
        }
        assert_eq!(ready_themes_json().as_array().unwrap().len(), 4);
        assert_eq!(ready_themes_json()[0]["theme"]["base"], "fluent");
        assert!(ready_theme("builtin:rounded").is_none());
        assert!(ready_theme("warm").is_none());
    }

    /// 栅栏圆角: 直角 takes the rounding away in both styles and from a theme file's own
    /// radius, and changes nothing else of the look; 跟随主题 leaves what they give.
    #[test]
    fn square_corners_win_over_the_style_and_the_theme_file() {
        use pecofence_core::{FenceCorners, ThemeStyle};
        let file = CustomTheme::parse(r#"{ "base": "fluent", "cornerRadius": 24 }"#).unwrap();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            for (style, custom, radius) in [
                (ThemeStyle::Fluent, None, 8.0),
                (ThemeStyle::LiquidGlass, None, 16.0),
                (ThemeStyle::LiquidGlass, Some(&file), 24.0),
            ] {
                let theme = |corners| theme_for(mode, style, custom, None, corners);
                let round = theme(FenceCorners::FollowTheme);
                let square = theme(FenceCorners::Square);
                let own = theme(FenceCorners::Px(20));
                assert_eq!((own.corner_radius, own.strip_radius), (20.0, 8.0));
                let small = theme(FenceCorners::Px(4));
                assert_eq!((small.corner_radius, small.strip_radius), (4.0, 4.0));
                assert_eq!(theme(FenceCorners::Px(0)), square);
                assert_eq!(round.corner_radius, radius);
                assert_eq!(square.corner_radius, 0.0);
                let rounded_again = Theme {
                    corner_radius: radius,
                    strip_radius: 8.0,
                    ..square
                };
                assert_eq!(rounded_again, round);
            }
        }
    }

    /// 纯色 covers the wallpaper in both colour modes (feedback #234).
    #[test]
    fn the_solid_theme_is_a_plate() {
        let solid = CustomTheme::parse(ready_theme("builtin:solid").unwrap()).unwrap();
        for base in [Theme::light(), Theme::dark()] {
            assert_eq!(solid.apply(base).glass_layer_fill.a, 1.0);
        }
    }

    /// An old example counts as one whatever its line ends, and no longer once it was changed.
    #[test]
    fn old_examples_are_told_from_changed_copies() {
        for old in OLD_EXAMPLES {
            assert!(is_old_example(old));
            assert!(is_old_example(&old.replace('\n', "\r\n")));
            assert!(!is_old_example(
                &old.replace("\"base\"", "\"blur\": 3, \"base\"")
            ));
            CustomTheme::parse(old).unwrap();
        }
        for text in READY_THEME_FILES {
            assert!(!is_old_example(text));
        }
    }

    /// The starter file gets a usable file name in every language.
    #[test]
    fn the_starter_theme_has_a_file_name_in_every_language() {
        for &language in pecofence_core::i18n::SUPPORTED {
            let name = pecofence_core::i18n::text_in(language, "我的主题");
            assert!(!name.is_empty(), "{language:?}");
            assert!(!name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']));
        }
    }
}

/// Debug builds: `PECOFENCE_TEST_SLOW_NAMES_MS` makes the shell's listing of the icons' names
/// take that long, standing in for a desktop folder that answers slowly (OneDrive, a share,
/// a disk that is busy; the kit's stress-perf U).
fn test_slow_names() {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_NAMES_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
