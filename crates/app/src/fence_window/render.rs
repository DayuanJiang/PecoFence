//! Everything that rasterises a surface: chrome panel, content grid, rows, backdrop crop, icon / label fitting and per-item fade sampling.

use super::*;

pub(super) fn header_column(c: DetailColumn) -> HeaderColumn {
    match c {
        DetailColumn::Name => HeaderColumn::Name,
        DetailColumn::Date => HeaderColumn::Date,
        DetailColumn::Type => HeaderColumn::Type,
        DetailColumn::Size => HeaderColumn::Size,
    }
}

pub(super) fn sort_column(sort: SortMode) -> Option<HeaderColumn> {
    match sort {
        SortMode::Name => Some(HeaderColumn::Name),
        SortMode::Date => Some(HeaderColumn::Date),
        SortMode::Type => Some(HeaderColumn::Type),
        SortMode::Size => Some(HeaderColumn::Size),
        _ => None,
    }
}

pub(super) fn column_sort(c: DetailColumn) -> SortMode {
    match c {
        DetailColumn::Name => SortMode::Name,
        DetailColumn::Date => SortMode::Date,
        DetailColumn::Type => SortMode::Type,
        DetailColumn::Size => SortMode::Size,
    }
}

/// Opacity of the lock glyph: its hover fade `shown` (0..=1), or the pulse `since` its start
/// when the lock has just refused a drag: full strength dipping to `LOCK_PULSE_LOW` halfway
/// and back, whatever the hover fade is doing.
pub(super) fn lock_alpha(shown: f32, pulse: Option<Duration>) -> f32 {
    match pulse {
        Some(since) if since < LOCK_PULSE => {
            let t = since.as_secs_f32() / LOCK_PULSE.as_secs_f32();
            1.0 - (1.0 - LOCK_PULSE_LOW) * (std::f32::consts::PI * t).sin()
        }
        _ => shown,
    }
}

/// Has the drag that began with `press` on a locked fence become one the lock refuses, with
/// the pointer now at `pt` (`inside` the fence's window or not)? Past the drag `threshold`;
/// and, when the press also began a selection rectangle, only once the pointer is outside the
/// fence: inward the drag selects icons, outward it can only have been meant to resize.
pub(super) fn lock_drag_refused(
    press: LockPress,
    pt: (i32, i32),
    threshold: (i32, i32),
    inside: bool,
) -> bool {
    let moved = (pt.0 - press.at.0).abs() > threshold.0 || (pt.1 - press.at.1).abs() > threshold.1;
    moved && !(press.leave_only && inside)
}

/// Title-row things whose state alpha fades (keys of the chrome [`Fades`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ChromeKey {
    /// Title-row reveal (title-on-hover).
    Title,
    /// Title row hovered: row pill + chevron reveal.
    Hover,
    Up,
    Chevron,
    /// Rolled item count.
    Count,
    /// The lock glyph of a locked fence: shown while the pointer is over the fence.
    Lock,
    /// The view button: shown while the pointer is over the fence, and its hover fill.
    View,
    ViewHover,
    /// A tab pill under the pointer, by the tab's id: a reorder moves the fade with its pill.
    Tab(FenceId),
    /// A tab head with files dragged over it (drop-target look).
    TabDrop(FenceId),
    /// A tab that just joined the strip (merge, re-attach): 1 → 0 is its fade-in remainder,
    /// so the pill draws at alpha `1 - value` (Fluent Fade In, 83 ms linear).
    TabNew(FenceId),
    /// A lone title that just changed with the folder shown: 1 → 0 is the remainder of the
    /// fade-in of its name and glyph, in step with the icons' cross-fade.
    TitleSwap,
}

/// The selected anchor's unfolded label: `text` is the full name fitted to `MAX_UNFOLD_LINES`
/// at `label_w`, `lines` how many lines it takes (measured once, when the cache fills).
pub(super) struct UnfoldCache {
    pub(super) id: ItemId,
    pub(super) label_w: f32,
    pub(super) name: String,
    pub(super) text: String,
    pub(super) lines: u32,
}

/// How strong a dragged icon shows in the room the others made for it.
pub(super) const GAP_GHOST_ALPHA: f32 = 0.35;

/// Where the hover and selection plates of a content `width_dip` wide end: before the
/// scrollbar's strip in a fence that scrolls, nowhere otherwise.
/// What the content surface shows since the last draw of the icons view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContentShown {
    /// `Panel::generation`: another one means that the surface was made anew since.
    generation: u32,
    size_px: (i32, i32),
    /// The height the items show in (`scroll_view_h`), px.
    view_h_px: i32,
    /// The scroll offset it was drawn at, px.
    scroll_px: i32,
    /// The scrollbar was drawn inside its own strip (the thin thumb, no track and buttons).
    bar_thin: bool,
}

/// The parts of the content surface a scroll frame draws, in px (left, top, right, bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScrollPart {
    /// How far the content went up since the last draw (negative: down).
    dy: i32,
    /// The rows' area, whose picture moves by `-dy`.
    moved: [i32; 4],
    /// The strip of it that came into view; none when the offset is the same pixel.
    strip: Option<[i32; 4]>,
    /// The scrollbar's strip along the right edge: its thumb moves the other way, so it is
    /// drawn again in full. `SCROLL_STRIP` wide, where no icon or name is, while the thumb is
    /// thin; twice that with the thumb the pointer widened, its track and buttons, which lie
    /// over the last column (those icons are drawn again with it).
    bar: [i32; 4],
}

impl ScrollPart {
    pub(super) fn new(
        dy: i32,
        surface_px: (i32, i32),
        view_h_px: i32,
        scale: f32,
        bar_thin: bool,
    ) -> Self {
        let (w, h) = surface_px;
        let bottom = view_h_px.min(h);
        let strips = if bar_thin { 1.0 } else { 2.0 };
        let bar_w = (strips * pecofence_render::fence_chrome::SCROLL_STRIP * scale).ceil() as i32;
        let strip = match dy {
            0 => None,
            d if d > 0 => Some([0, bottom - d, w, bottom]),
            d => Some([0, 0, w, -d]),
        };
        Self {
            dy,
            moved: [0, 0, w, bottom],
            strip,
            bar: [(w - bar_w).max(0), 0, w, h],
        }
    }

    /// A cell at `x`, `y` (px, as drawn) of `w` x `h` px paints into one of the parts.
    pub(super) fn touches(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let in_bar = x + w > self.bar[0] as f32;
        let in_strip = self
            .strip
            .is_some_and(|s| y + h > s[1] as f32 && y < s[3] as f32);
        in_bar || in_strip
    }
}

pub(super) fn plates_right(width_dip: f32, scrolls: bool) -> f32 {
    if scrolls {
        width_dip - pecofence_render::fence_chrome::SCROLL_STRIP
    } else {
        f32::INFINITY
    }
}

/// Room on each side of an icon's name inside its cell: the usual one, or the smaller one of
/// a name that was fitted to the wider box.
pub(super) fn label_inset(wide: bool) -> f32 {
    if wide {
        pecofence_render::fence_chrome::ICON_LABEL_SIDE_INSET_WIDE
    } else {
        pecofence_render::fence_chrome::ICON_LABEL_SIDE_INSET
    }
}

/// How much earlier the columns of the list and details views end in a fence that scrolls: a
/// row plate ends 4 DIPs before the edge, the strip is 8.
pub(super) fn rows_strip(scrolls: bool) -> f32 {
    if scrolls {
        pecofence_render::fence_chrome::SCROLL_STRIP - 4.0
    } else {
        0.0
    }
}

/// Applies (or removes) the DWM system backdrop for the chosen material.
pub(super) fn apply_system_backdrop(hwnd: HWND, mode: BackdropMode, dark: bool) {
    // DWM materials fall back to a solid colour on never-activated windows (verified on 26200),
    // so Acrylic is drawn by our own wallpaper pipeline; DWM is only told the colour mode.
    let _ = mode;
    let _ = dwm::set_system_backdrop(hwnd, dwm::SystemBackdrop::None);
    let _ = dwm::set_immersive_dark_mode(hwnd, dark);
}

/// The fence clips its window itself (`update_shape_clip`), so DWM must neither round it nor
/// draw its frame. DWM's small Fluent corner (4 DIP) left the 8 DIP rim a sliver of plate
/// outside its arc.
pub(super) fn apply_window_shape(hwnd: HWND) {
    let _ = dwm::set_nonclient_rendering(hwnd, false);
    let _ = dwm::set_corner_preference(hwnd, dwm::CornerPreference::DoNotRound);
}

/// Indices that hold every item whose cell crosses the band `top..bottom` (content DIPs, ends
/// excluded). Cells run down the content in list order, so the band's rows are found by
/// bisection, without a look at every item of a fence with thousands. Where the cells stand
/// anywhere (像桌面一样排列) every index is returned; callers test the cells they get.
pub(super) fn band_range(
    layout: &ItemLayout,
    count: usize,
    top: f32,
    bottom: f32,
) -> std::ops::Range<usize> {
    if matches!(layout, ItemLayout::Grid(g) if g.has_slots()) {
        return 0..count;
    }
    // The first index `above` no longer holds for (it holds for a run of leading indices).
    let first = |above: &dyn Fn(CellRect) -> bool| {
        let (mut lo, mut hi) = (0, count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if above(layout.cell(mid)) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let start = first(&|c| c.y + c.h <= top);
    let end = first(&|c| c.y < bottom);
    start..end.max(start)
}

/// The order in which the items get their names while the fence rests: the rows in `view`,
/// then outward from them, below and above in turn, `near` items each way; then the last
/// `far` items of the list from its end (where End jumps) and its first `far` (Home); then
/// outward again over everything left. Every index below `count` once.
pub(super) fn fit_ahead_order(
    count: usize,
    view: std::ops::Range<usize>,
    near: usize,
    far: usize,
) -> Vec<usize> {
    let (start, end) = (view.start.min(count), view.end.min(count));
    let mut order = Vec::with_capacity(count);
    let mut taken = vec![false; count];
    let mut take = |i: usize| {
        if i < count && !taken[i] {
            taken[i] = true;
            order.push(i);
        }
    };
    let outward = |from: usize, to: usize, take: &mut dyn FnMut(usize)| {
        for d in from..to {
            take(end + d);
            if start > d {
                take(start - 1 - d);
            }
        }
    };
    (start..end).for_each(&mut take);
    outward(0, near, &mut take);
    (0..far.min(count)).for_each(|d| take(count - 1 - d));
    (0..far.min(count)).for_each(&mut take);
    outward(near, count, &mut take);
    order
}

/// Every index of the two `bands` below `count` once, the first band's before the second's:
/// what a content draw looks at for icons and names instead of every item of the fence.
pub(super) fn band_indices(
    bands: &[std::ops::Range<usize>; 2],
    count: usize,
) -> impl Iterator<Item = usize> + use<> {
    let [a, b] = bands.clone();
    let a = a.start.min(count)..a.end.min(count);
    let b = b.start.min(count)..b.end.min(count);
    let first = a.clone();
    a.chain(b.filter(move |i| !first.contains(i)))
}

/// How opaque the Liquid Glass pane is over a live wallpaper that cannot be read, for a fence
/// opacity of at most 1 (更厚实 stays opaque): 0.78 at 默认, 0.65 at 更透明 and below. The pane
/// colour is near white in light mode and a dark slate in dark mode
/// (`MonitorRecipe::show_neutral`), so the names keep 4.5 to 1 against it over any wallpaper,
/// a black one under the light pane and a white one under the dark pane included.
/// `dark_tinted`: the fence has a 色调 in dark mode. The wash lies over the pane at 22 %
/// whatever the pane's alpha and a light one (黄, 青) lightens the dark pane, so the pane is
/// 0.74 at least there; the light pane keeps 4.5 to 1 under every preset as it is.
fn unreadable_pane_alpha(opacity: f32, dark_tinted: bool) -> f32 {
    let floor = if dark_tinted { 0.74 } else { 0.65 };
    (0.5 + 0.28 * opacity).clamp(floor, 0.78)
}

/// The look of what the icons view drew last: a number for everything the cells share and,
/// in paint order, each cell's ink rectangle (DIPs) with a number for its look. Kept with
/// `ContentShown` after a draw of every cell in view; a scroll frame draws only the rows that
/// came in and keeps none.
pub(super) struct ContentDrawn {
    shared: u64,
    /// The theme it was drawn with.
    theme: pecofence_render::Theme,
    /// The scrollbar's look, apart from `shared`: it changes by itself (it widens under the
    /// pointer, it fades), and its strip is then a part like a changed cell's.
    bar: Option<ScrollbarDraw>,
    cells: Vec<([f32; 4], u64)>,
}

/// The union of `rects` (left, top, right, bottom) as rectangles that do not overlap: a strip
/// for every stretch between two of their top and bottom edges, as wide as the rects that
/// cover it, and strips of the same width one under the other joined.
pub(super) fn disjoint(rects: &[[i32; 4]]) -> Vec<[i32; 4]> {
    let mut edges: Vec<i32> = rects.iter().flat_map(|r| [r[1], r[3]]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut out: Vec<[i32; 4]> = Vec::new();
    for strip in edges.windows(2) {
        let (top, bottom) = (strip[0], strip[1]);
        let mut across: Vec<(i32, i32)> = (rects.iter())
            .filter(|r| r[1] <= top && r[3] >= bottom)
            .map(|r| (r[0], r[2]))
            .collect();
        across.sort_unstable();
        let mut spans: Vec<(i32, i32)> = Vec::new();
        for (left, right) in across {
            match spans.last_mut() {
                Some(span) if left <= span.1 => span.1 = span.1.max(right),
                _ => spans.push((left, right)),
            }
        }
        for (left, right) in spans {
            let above = out
                .iter_mut()
                .find(|o| o[0] == left && o[2] == right && o[3] == top);
            match above {
                Some(o) => o[3] = bottom,
                None => out.push([left, top, right, bottom]),
            }
        }
    }
    out
}

impl FenceViewState {
    /// Opacity multiplier the plate is drawn with. A fully transparent fence draws the
    /// default plate while it shows it (its alpha comes from `plate_reveal`).
    pub(super) fn material_opacity(&self) -> f32 {
        let opacity = if self.is_clear() { 1.0 } else { self.opacity };
        if self.behavior.floating.get() && self.theme.liquid_glass {
            opacity.max(1.0)
        } else if opacity <= 1.0 && self.over_unreadable_wallpaper() {
            let dark_tinted =
                self.style.tint.is_some() && self.theme.mode == pecofence_render::ThemeMode::Dark;
            unreadable_pane_alpha(opacity, dark_tinted)
        } else {
            opacity
        }
    }

    /// Liquid Glass on a monitor whose live wallpaper cannot be read
    /// (`BackdropSets::unreadable`, by the fence's centre): there is no picture to refract, so
    /// the plate is a see-through pane over the wallpaper itself.
    pub(super) fn over_unreadable_wallpaper(&self) -> bool {
        let unreadable = &self.backdrops.unreadable;
        // A live frame is a picture to refract.
        if !self.theme.liquid_glass || unreadable.is_empty() || self.live_frame().is_some() {
            return false;
        }
        let (x, y, w, h) = self.backdrop_rect.unwrap_or_else(|| {
            let r = window::window_rect(self.hwnd);
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        });
        let (cx, cy) = (x + w / 2, y + h / 2);
        unreadable
            .iter()
            .any(|m| cx >= m.left && cx < m.right && cy >= m.top && cy < m.bottom)
    }

    /// Drops the text colour choices kept for this plate (`material_foreground` keeps the last
    /// one near its threshold): the plate itself changed (`what`), so the next pick starts
    /// from the neutral threshold.
    pub(super) fn forget_text_choice(&self, what: &str) {
        tracing::debug!(
            fence = %self.title,
            what,
            dark_text = ?self.glass_dark_text.get(),
            "text colour choice dropped: the plate changed"
        );
        self.glass_dark_text.set(None);
        self.bare_dark_text.set(None);
        self.plate_halo.set(false);
    }

    /// The text colours for the plate as it is now ([`Self::material_ink`]); a script or plugin
    /// fence whose view holds a control also gets the backing its weakest text needs over
    /// this part of the wallpaper. A view of plain rows has none: it looks as the note,
    /// clock and folder fences beside it.
    pub(super) fn material_foreground(&self) -> Theme {
        let ink = self.material_ink();
        // The plate as each look draws it: a fully transparent one only while it shows.
        let plate = match (self.is_clear(), self.theme.liquid_glass) {
            _ if !self.script_controls || self.bare() || self.behavior.floating.get() => None,
            (true, _) if !self.plate_visible_target() => None,
            (true, _) => Some((1.0, self.style.tint)),
            (false, true) => Some((self.material_opacity(), self.style.tint)),
            (false, false) => Some((self.material_opacity(), self.plate_tint())),
        };
        let live = self.live_crop();
        let (Some((opacity, tint)), Some(image)) =
            (plate, live.as_ref().or(self.backdrop_crop.as_ref()))
        else {
            self.plate_kept.replace(None);
            self.backing_fade.set(None);
            return ink;
        };
        // While the fence is dragged its backing stays as it was (worked out again when the
        // move ends, `redraw_after_move`): the plate does not change under the pointer as
        // the fence crosses the wallpaper. Not when the text colour turned meanwhile: the
        // other text needs the other backing.
        let light = |t: &Theme| t.text_primary.r > 0.5;
        if self.dragged()
            && let Some(kept) = self.plate_kept.borrow().as_ref()
            && light(&kept.backed) == light(&ink)
        {
            return self.faded(ink.with_backing(kept.backed.backing));
        }
        // This runs several times a frame: the backing is kept for the crop, the plate and
        // the text colour it was worked out for. (Not
        // over a live wallpaper, whose picture is another one at every frame.)
        let key = (
            self.crop_serial,
            self.theme,
            ink,
            opacity.to_bits(),
            tint.map(|c| [c.r, c.g, c.b, c.a].map(f32::to_bits)),
        );
        if live.is_none()
            && let Some(kept) = self.plate_kept.borrow().as_ref().filter(|k| k.key == key)
        {
            return self.faded(kept.backed);
        }
        let backed = ink.with_backing_over(&self.theme, image, opacity, tint);
        self.plate_kept
            .replace(live.is_none().then_some(super::PlateKept { key, backed }));
        // (Negative: the light backing behind dark text.)
        let strength = match backed.backing.r > 0.5 {
            true => -backed.backing.a,
            false => backed.backing.a,
        };
        if self.backing_logged.replace(strength) != strength {
            tracing::debug!(
                fence = %self.title,
                strength,
                light_text = backed.text_primary.r > 0.5,
                opacity,
                "backing of a fence of rows picked for the plate's weakest part"
            );
        }
        self.faded(backed)
    }

    /// The plate shows another backing than the view's text needs now (no backing is none,
    /// whatever its colour): the plate is to be drawn again with the rows.
    pub(super) fn backing_stale(&self) -> bool {
        let (now, drawn) = (self.material_foreground().backing, self.backing_drawn.get());
        (now.a > 0.0 || drawn.a > 0.0) && now != drawn
    }

    /// The user is moving this fence: by its title (`remote_drag`) or in Windows' own move
    /// and size loop.
    pub(super) fn dragged(&self) -> bool {
        self.remote_drag.is_some()
            || (self.behavior.size_move.try_borrow()).is_ok_and(|m| {
                (m.as_ref()).is_some_and(|m| m.hwnd == self.hwnd || m.group.contains(&self.hwnd))
            })
    }

    /// `theme` with its backing as strong as it shows now: a backing of another strength
    /// (or none) comes in over 150 ms from the one that showed, with the app's own tween
    /// (the plate and the rows are drawn each frame meanwhile, `backing_fading`). A fence's
    /// first backing and the other backing (the text colour turned) show at once.
    fn faded(&self, mut theme: Theme) -> Theme {
        const FADE: Duration = Duration::from_millis(150);
        let now = Instant::now();
        let to = theme.backing;
        let light = |c: ColorF| c.r > 0.5;
        let next = match self.backing_fade.get() {
            Some((t, c)) if (t.target() - to.a).abs() < 1e-4 => {
                (t, if to.a > 0.0 { to } else { c })
            }
            Some((t, c)) if to.a == 0.0 || t.target() == 0.0 || light(c) == light(to) => (
                Tween::new(t.value_at(now), to.a, FADE, Curve::Linear, now),
                if to.a > 0.0 { to } else { c },
            ),
            _ => (Tween::at(to.a, now), to),
        };
        self.backing_fade.set(Some(next));
        theme.backing = ColorF {
            a: next.0.value_at(now),
            ..next.1
        };
        theme
    }

    /// The backing is on its way to another strength (`faded`).
    pub(super) fn backing_fading(&self, now: Instant) -> bool {
        (self.backing_fade.get()).is_some_and(|(t, _)| !t.is_done(now))
    }

    /// The fence was moved (the app hears its new bounds): a script or plugin fence is drawn
    /// once more, with the backing for where it stands now.
    pub(super) fn redraw_after_move(&mut self) {
        if self.script.is_some() {
            let _ = self.redraw();
        }
    }

    /// Adapt content to the clear plate instead of darkening the whole wallpaper.
    fn material_ink(&self) -> Theme {
        if self.theme.liquid_glass && self.gpu_glass.borrow().failed() {
            return self.theme;
        }
        if self.bare() {
            // 像桌面一样排列: white captions with a shadow, as Windows draws desktop icons.
            return self.theme.desktop_ink();
        }
        // Over a live wallpaper's frames the text follows the picture as it is now.
        let live = self.live_crop();
        match live.as_ref().or(self.backdrop_crop.as_ref()) {
            Some(image) if self.is_clear() => {
                // Captions sit on bare wallpaper at rest, on the default plate while it shows
                // (the pointer over the fence, a Peek): the ink is picked for what
                // is behind them now. The two agree unless the plate is much darker or
                // lighter than the wallpaper (a dark theme file over a light wallpaper, light
                // mode over a dark photo); `redraw_chrome_only` draws the content again then.
                let on_plate = self.plate_visible_target();
                // Each of the two keeps its own choice near its threshold.
                let memory = if on_plate {
                    &self.glass_dark_text
                } else {
                    &self.bare_dark_text
                };
                let previous = memory.get();
                let foreground = if on_plate {
                    self.theme
                        .over_clear_plate(image, self.style.tint, previous)
                } else {
                    self.theme.over_bare_wallpaper(image, previous)
                };
                let dark_text = foreground.text_primary.r < 0.5;
                if previous != Some(dark_text) {
                    tracing::debug!(
                        fence = %self.title,
                        on_plate,
                        wallpaper = self.theme.wallpaper_brightness(image),
                        ?previous,
                        dark_text,
                        "text colour of a fully transparent fence picked"
                    );
                }
                memory.set(Some(dark_text));
                foreground
            }
            None if self.is_clear() => Theme {
                text_halo: true,
                bare: true,
                ..self.theme
            },
            Some(image) if self.theme.liquid_glass => {
                // The GPU renders a complete wallpaper-backed material, so floating
                // fences do not expose application text through a transparent centre.
                let previous = self.glass_dark_text.get();
                let theme = Theme {
                    text_halo: self.plate_halo.get(),
                    ..self.theme
                };
                let foreground = theme.over_glass_with_previous_ink(
                    image,
                    self.material_opacity(),
                    self.style.tint,
                    previous,
                );
                let dark_text = foreground.text_primary.r < 0.5;
                let halo = foreground.text_halo;
                if previous != Some(dark_text) || theme.text_halo != halo {
                    tracing::debug!(
                        fence = %self.title,
                        mean = ?self.theme.plate_color(
                            image,
                            self.material_opacity(),
                            self.style.tint
                        ),
                        ?previous,
                        dark_text,
                        halo,
                        "text colour picked from the glass"
                    );
                }
                self.glass_dark_text.set(Some(dark_text));
                self.plate_halo.set(halo);
                foreground
            }
            Some(image) => {
                // Fluent: the see-through plate is as bright as the wallpaper behind it,
                // whatever the colour mode, so the ink is picked from the plate as drawn.
                let opacity = self.material_opacity();
                let tint = self.plate_tint();
                let previous = self.glass_dark_text.get();
                let previous_halo = self.plate_halo.get();
                let mut foreground = self.theme.over_acrylic_with_previous(
                    image,
                    opacity,
                    tint,
                    previous,
                    previous_halo,
                );
                let dark_text = foreground.text_primary.r < 0.5;
                let halo = foreground.text_halo;
                // In a Peek the fence floats over other windows, not over the wallpaper the
                // text was picked for. Light text needs a dark plate and the windows behind may
                // well be light, so a light-mode fence that took light text shows the mode's
                // dark text meanwhile, as it always did. Dark text reads over either.
                if self.light_text_in_light_mode(dark_text) && self.behavior.floating.get() {
                    foreground = self.theme;
                }
                if previous != Some(dark_text) || previous_halo != halo {
                    let (brightness, bright_share) =
                        self.theme.acrylic_plate_stats(image, opacity, tint);
                    tracing::debug!(
                        fence = %self.title,
                        brightness,
                        bright_share,
                        opacity,
                        ?previous,
                        dark_text,
                        previous_halo,
                        halo,
                        "text colour picked from the plate"
                    );
                }
                self.glass_dark_text.set(Some(dark_text));
                self.plate_halo.set(halo);
                foreground
            }
            None => self.theme,
        }
    }

    /// Fluent in light mode with `dark_text` picked: whether the plate made the fence take
    /// light text.
    fn light_text_in_light_mode(&self, dark_text: bool) -> bool {
        !dark_text && self.theme.mode == pecofence_render::ThemeMode::Light
    }

    /// Whether a Peek changes this fence's text: a Fluent fence in light mode whose plate made
    /// it take light text (as `material_foreground` last picked it).
    pub(super) fn peek_changes_text(&self) -> bool {
        !self.theme.liquid_glass
            && !self.is_clear()
            && self.backdrop_crop.is_some()
            && self
                .glass_dark_text
                .get()
                .is_some_and(|dark| self.light_text_in_light_mode(dark))
    }

    /// The tint washed over the whole plate (a tint for the title row alone leaves the plate
    /// under the item names as it is).
    fn plate_tint(&self) -> Option<ColorF> {
        self.style.tint.filter(|_| !self.style.tint_title_only)
    }

    /// The colour of the band the title and tabs sit on: the plate with the tint wash. None
    /// for a fully transparent fence, whose title sits on the wallpaper.
    fn title_band_color(&self) -> Option<ColorF> {
        if self.is_clear() {
            return None;
        }
        let tint = self.style.tint;
        Some(match &self.backdrop_crop {
            Some(image) if !image.bgra.is_empty() => {
                self.theme.plate_color(image, self.material_opacity(), tint)
            }
            _ => {
                let solid = self.theme.solid_fill;
                tint.map_or(solid, |t| pecofence_render::theme::lerp(solid, t, 0.22))
            }
        })
    }

    /// Drops the per-item fades: the view now shows a different list (tab switch, layout
    /// change), so nothing should cross-fade from the old one.
    pub(super) fn reset_item_fades(&mut self) {
        self.item_hover.clear();
        self.item_sel.clear();
        self.drop_fades.clear();
        self.search_dim.clear();
        self.search_fades_for = None;
    }

    /// Syncs the per-item hover / selection / drop-target / search-dim fades from the logical
    /// state and samples them for the items drawn: one `(hover, selection, drop_target, item
    /// alpha)` per index of `drawn`, in its order. During a Peek search the matches show a
    /// lighter selection, the current match the full one, and the rest fade to
    /// `SEARCH_DIM_ALPHA`. Called at the top of every content draw, so outside a search it
    /// touches only the items that are on (hovered, selected, the drop target) and the fades
    /// still in the maps, never every item of a fence with thousands.
    pub(super) fn item_alphas(
        &mut self,
        now: Instant,
        drawn: impl Iterator<Item = usize>,
    ) -> Vec<(f32, f32, f32, f32)> {
        let animate = self.motion.enabled();
        let dragging = self.ole_drag;
        if let Some(m) = &self.search {
            // Every item's fades take their targets from the marks, the item list, the hover
            // and the drop target. Setting a fade to the target it has does nothing, so they
            // are set when one of those changed, not at every draw: a fence of 8000 files
            // set 32 000 fades in each frame of the matches' fade-in.
            let inputs = (self.hover, self.drop_item, dragging, animate);
            let stale = self.search_fades_for != Some(inputs);
            if stale {
                tracing::debug!(
                    fence = %self.fence_id,
                    items = self.items.len(),
                    matches = m.matches.len(),
                    "search fades set for every item"
                );
            }
            self.search_fades_for = Some(inputs);
            for (i, it) in self.items.iter().enumerate().filter(|_| stale) {
                let hit = m.matches.contains(&it.id);
                let hover = (self.hover == Some(i) && !dragging && !hit) as u8 as f32;
                let sel = if m.current == Some(it.id) {
                    1.0
                } else if hit {
                    SEARCH_MATCH_SELECTION
                } else {
                    0.0
                };
                self.item_hover.set(animate, it.id, hover, now);
                self.item_sel.set(animate, it.id, sel, now);
                let drop = (self.drop_item == Some(i)) as u8 as f32;
                self.drop_fades.set(animate, it.id, drop, now);
                self.search_dim
                    .set(animate, it.id, (!hit) as u8 as f32, now);
            }
        } else {
            let id_at = |i: usize| self.items.get(i).map(|it| it.id);
            let hover = self.hover.filter(|_| !dragging).and_then(id_at);
            if let Some(id) = hover {
                self.item_hover.set(animate, id, 1.0, now);
            }
            self.item_hover
                .release_unless(animate, now, |id| Some(*id) == hover);
            let selected: HashSet<ItemId> =
                self.selected.iter().filter_map(|&i| id_at(i)).collect();
            for id in &selected {
                self.item_sel.set(animate, *id, 1.0, now);
            }
            self.item_sel
                .release_unless(animate, now, |id| selected.contains(id));
            let drop = self.drop_item.and_then(id_at);
            if let Some(id) = drop {
                self.drop_fades.set(animate, id, 1.0, now);
            }
            self.drop_fades
                .release_unless(animate, now, |id| Some(*id) == drop);
            self.search_dim.release_unless(animate, now, |_| false);
            self.search_fades_for = None;
        }
        let out = drawn
            .map(|i| {
                let id = &self.items[i].id;
                let dim = self.search_dim.value(id, now);
                (
                    self.item_hover.value(id, now),
                    self.item_sel.value(id, now),
                    self.drop_fades.value(id, now),
                    1.0 - dim * (1.0 - SEARCH_DIM_ALPHA),
                )
            })
            .collect();
        // While a hover or selection fill fades: what this draw shows of it and how far the
        // next refresh of the screen is (which refresh first shows the fill after an input).
        if tracing::enabled!(tracing::Level::DEBUG)
            && (self.item_hover.busy(now) || self.item_sel.busy(now))
        {
            let out: &Vec<(f32, f32, f32, f32)> = &out;
            let hover = out.iter().map(|a| a.0).fold(0.0, f32::max);
            let selection = out.iter().map(|a| a.1).fold(0.0, f32::max);
            tracing::debug!(
                hover,
                selection,
                next_refresh = ?dwm::next_refresh_ms(),
                "fill drawn"
            );
        }
        // Fades that settled at 0 go; ids that left the list were dropped in `replace_items`
        // (no per-draw id set: this runs every frame of a glide).
        self.item_hover.prune(now, |_| true);
        self.item_sel.prune(now, |_| true);
        self.drop_fades.prune(now, |_| true);
        self.search_dim.prune(now, |_| true);
        out
    }

    /// Indices of the items a content draw has to look at: the rows that cross the viewport,
    /// or every item while some glide to new cells (one may be drawn far from its cell). While
    /// the icons stand apart for a drag (`DropGap`) the cells in view hold icons at most the
    /// room's width away in the list, and the dragged ones stand in the room.
    pub(super) fn rows_drawn(
        &self,
        layout: &ItemLayout,
        scroll: f32,
        view_h: f32,
    ) -> std::iter::Chain<std::ops::Range<usize>, std::vec::IntoIter<usize>> {
        let count = self.items.len();
        let (range, extra) = if !self.item_motion.is_empty() {
            (0..count, Vec::new())
        } else if let Some(g) = &self.gap {
            let (cw, _) = self.content_size_px();
            let cells = g.cells(count);
            let preview = self.layout_of(cw as f32 / self.scale(), cells);
            let seen = band_range(&preview, cells, scroll - 1.0, scroll + view_h + 1.0);
            let range = seen.start.saturating_sub(g.n)..(seen.end + g.own.len()).min(count);
            let extra = (g.own.iter().copied())
                .filter(|i| !range.contains(i))
                .collect();
            (range, extra)
        } else {
            (
                band_range(layout, count, scroll - 1.0, scroll + view_h + 1.0),
                Vec::new(),
            )
        };
        range.chain(extra)
    }

    /// How many of the icons on the move are in the content's view at `now` or end there (a
    /// cell's size beyond it counts: an icon half in is drawn). Icons on their way into the
    /// view count from the start, so the count does not pass the bound in the middle of a
    /// glide.
    fn motion_in_view(&self, now: Instant) -> usize {
        const BEYOND: f32 = 120.0;
        let scale = self.scale();
        let (w, h) = self.content_size_px();
        let (w, h) = (w as f32 / scale, h as f32 / scale);
        let scroll = self.scroll_y;
        let seen = |x: f32, y: f32| x > -BEYOND && x < w && y - scroll > -BEYOND && y - scroll < h;
        self.item_motion
            .values()
            .filter(|m| {
                seen(m.x.value_at(now), m.y.value_at(now)) || seen(m.x.target(), m.y.target())
            })
            .count()
    }

    /// Drops finished layout / icon motion before a content draw (a finished tween sits at its
    /// end value, so nothing changes visually) and folds the caret away once it has faded out.
    pub(super) fn prune_content_motion(&mut self, now: Instant) {
        let sliding = !self.item_motion.is_empty();
        // The scroll bar that new icons brought (`sb_arrives`) follows them until the first is
        // fully in. The ones that started later go on by themselves.
        if self.sb_arrives
            && (self.item_motion.values()).any(|m| m.alpha.origin() < 1.0 && m.alpha.is_done(now))
        {
            tracing::debug!("the first new icon is in: the scroll bar stops following the rest");
            self.sb_arrives = false;
        }
        // Without a graphics card, more icons on the move in view than a frame draws well are
        // at their places with this draw: a thousand icons that came to 「桌面」 at once (a
        // deleted fence's) glided as one blur, 50 ms a frame for the 480 of them in view. With
        // a card the glide of 500 icons costs under 2 ms a frame, and nothing is bounded: the
        // bound used to hold everywhere and counted the icons outside the view too, so a
        // fence of 500 files lost its motion when a file left or came (239 counted, 134 seen).
        if self.behavior.software_rendering.get() && self.item_motion.len() > MOTION_MAX_ICONS {
            let moving = self.motion_in_view(now);
            if moving > MOTION_MAX_ICONS {
                tracing::debug!(
                    fence = %self.fence_id,
                    in_view = moving,
                    all = self.item_motion.len(),
                    max = MOTION_MAX_ICONS,
                    "too many icons would glide or fade in view at once: they take their places without the motion"
                );
                self.item_motion.clear();
            }
        }
        self.item_motion.retain(|_, m| !m.done(now));
        if sliding && self.item_motion.is_empty() {
            // The icons have come to rest: the one under a resting pointer may be another now
            // (the hover was last tested while they were still drawn at their old places).
            tracing::debug!("layout motion ended: hover refresh requested");
            self.request_hover_refresh();
        }
        let leaving = !self.leaving.is_empty();
        self.leaving.retain(|l| !l.alpha.is_done(now));
        if self.bare()
            && ((sliding && self.item_motion.is_empty()) || (leaving && self.leaving.is_empty()))
        {
            // 像桌面一样排列: the window's shape held the way of the gliding icons and the
            // places of the leaving ones (`desktop_shape`); now it is the cells again.
            tracing::debug!("desktop icons at rest: the window takes the shape of its cells");
            self.sync_desktop_shape(true);
            // And its size, which reached to them (`arrange_desktop`).
            self.queue.push(Command::DesktopIconsAtRest);
        }
        for item in &mut self.items {
            if item.icon_fade.is_some_and(|t| t.is_done(now)) {
                item.icon_fade = None;
            }
        }
        if self.drop_insert.is_none() && self.caret_alpha.is_done(now) {
            self.caret_shown = None;
        }
    }

    /// Notes whether a content fade / motion is still running after a draw and keeps the frame
    /// clock ticking while it is.
    pub(super) fn note_content_fades(&mut self, now: Instant) {
        self.content_busy = self.item_hover.busy(now)
            || self.item_sel.busy(now)
            || self.header_fades.busy(now)
            || self.drop_fades.busy(now)
            || self.search_dim.busy(now)
            || !self.selection_inactive.is_done(now)
            || !self.drop_inactive.is_done(now)
            || !self.drop_wash.is_done(now)
            || !self.caret_alpha.is_done(now)
            || self.item_motion.values().any(|m| !m.done(now))
            || self.leaving.iter().any(|l| !l.alpha.is_done(now))
            || self
                .items
                .iter()
                .any(|i| i.icon_fade.is_some_and(|t| !t.is_done(now)));
        if self.content_busy {
            self.frames.request();
        }
    }

    /// The item drawn with the keyboard focus ring: the Peek search's current match while a
    /// search runs, else the cursor item after keyboard navigation.
    pub(super) fn focus_index(&self) -> Option<usize> {
        match &self.search {
            Some(m) => m
                .current
                .and_then(|id| self.items.iter().position(|it| it.id == id)),
            None => self.focus_visible.then_some(self.anchor_index).flatten(),
        }
    }

    /// The keyboard focus mark is on the title row: the fence has the keyboard by keys and no
    /// icon can carry the mark (rolled up, an empty tab, the focused icon gone).
    pub(super) fn title_focus(&self) -> bool {
        self.focus_visible
            && self.search.is_none()
            && !self.strip_shows()
            && (self.roll_target() || self.focus_index().is_none())
    }

    /// Ends the keyboard focus mark (the keyboard left, a mouse press) and returns whether it
    /// showed. A mark on the title row is repainted here; one on an icon by the caller's
    /// content redraw.
    pub(super) fn end_focus_mark(&mut self) -> bool {
        let on_title = self.title_focus();
        let shown = std::mem::take(&mut self.focus_visible);
        if shown && on_title {
            tracing::debug!(fence = %self.fence_id, "keyboard focus mark leaves the title row");
            let _ = self.redraw_chrome_only();
        }
        shown
    }

    /// Selection colour blend for this draw: the activation cross-fade, pushed towards neutral
    /// grey (1) while a drag from elsewhere hovers the fence (`drop_inactive`, 83 ms) —
    /// Explorer's view is inactive then and only the drop target reads accent.
    pub(super) fn selection_inactive_now(&self, now: Instant) -> f32 {
        // The Peek search's current match reads accent although the search box has the focus.
        if self.search.is_some() {
            return 0.0;
        }
        let base = self.selection_inactive.value_at(now);
        let foreign = self.drop_inactive.value_at(now).clamp(0.0, 1.0);
        base + (1.0 - base) * foreign
    }

    /// Empty-state caption for the fence being shown.
    /// The empty fence's text for a draw at `now`, with how strongly it shows: whole in a
    /// fence without items, and the rest of what the icons at the edge of empty show (the
    /// last one fading out, the first ones fading in), so text and icon cross-fade. The text
    /// stood there in the frame the last icon vanished, and was gone a frame before the first
    /// icon began to show. None once an icon is at full strength.
    pub(super) fn empty_text_draw(&self, now: Instant) -> Option<(&'static str, f32)> {
        // An item that is not fading in is at full strength: the usual case, without a look
        // at every item.
        if self.item_motion.len() < self.items.len() {
            return None;
        }
        let leaving = self.leaving.iter().map(|l| l.alpha.value_at(now));
        let arriving = self.items.iter().map(|it| {
            self.item_motion
                .get(&it.id)
                .map_or(1.0, |m| m.alpha.value_at(now))
        });
        let shown = leaving
            .chain(arriving)
            .fold(0.0f32, f32::max)
            .clamp(0.0, 1.0);
        (shown < 1.0).then(|| (self.empty_text(), 1.0 - shown))
    }

    /// The content height the text of an empty fence is placed by, when it is not the
    /// present one: the height the fence had while it was empty, for the text that fades out
    /// under arriving icons. A fence of automatic height grows with them: the text jumped
    /// down in one frame and lay across the names of the first row.
    pub(super) fn empty_text_height(&mut self, now: Instant) -> Option<f32> {
        let now_h = self.content_size_px().1 as f32 / self.scale();
        if self.items.is_empty() {
            self.empty_text_h = Some(now_h);
            return None;
        }
        // Only while the text still shows: a fence that has its icons draws none.
        self.empty_text_draw(now)?;
        let kept = self.empty_text_h.filter(|h| (h - now_h).abs() > 0.5)?;
        tracing::debug!(
            kept,
            now_h,
            "the text of an empty fence stays where it stood"
        );
        Some(kept)
    }

    pub(super) fn empty_text(&self) -> &'static str {
        if self.bare() {
            // An empty desktop shows nothing.
            ""
        } else if self.is_inbox {
            pecofence_core::i18n::text("没有未归类的项目")
        } else if self.drop_hover {
            pecofence_core::i18n::text("松开即可放入")
        } else if let Some(text) = self.empty_override {
            text
        } else if self.is_portal && self.portal_missing {
            pecofence_core::i18n::text("找不到此文件夹。")
        } else if self.is_portal {
            pecofence_core::i18n::text("此文件夹为空。")
        } else if self.is_clear() {
            ""
        } else {
            pecofence_core::i18n::text("将项目拖到此处")
        }
    }

    /// Syncs the title-row fades from the logical state and samples them for this draw.
    pub(super) fn title_state(&mut self, now: Instant) -> TitleState {
        let animate = self.motion.enabled();
        let title_visible = self.title_visible_target();
        let rolled = self.roll_target();
        // Title on hover folds the title row away (the plate starts at the content) and the
        // plate's top edge glides back up with the reveal; 全透明 fades the plate itself.
        let reveal = title_visible as u8 as f32;
        if (self.title_reveal.target() - reveal).abs() > f32::EPSILON {
            let dur = self.anim_dur(motion::FAST);
            self.title_reveal
                .retarget(reveal, dur, Curve::Decelerate, now);
        }
        let plate = self.plate_visible_target() as u8 as f32;
        if (self.plate_reveal.target() - plate).abs() > f32::EPSILON {
            let dur = self.anim_dur(motion::FAST);
            self.plate_reveal.retarget(plate, dur, Curve::Linear, now);
        }
        // 像桌面一样排列 has no title row: nothing above the plate, no title. Neither has a
        // fence with 「不显示」 (`rowless`): its row, when it is out, lies on the plate.
        let (plate_top, plate_top_rest) = if self.bare() || self.rowless() {
            (0.0, 0.0)
        } else {
            let folded = |reveal: f32| self.theme.title_height * (1.0 - reveal.clamp(0.0, 1.0));
            (
                folded(self.title_reveal.value_at(now)),
                folded(self.title_reveal.target()),
            )
        };
        let plate_clear = 1.0 - self.plate_reveal.value_at(now).clamp(0.0, 1.0);
        let shown = (!self.bare()) as u8 as f32;
        let lock_shown = self.locked && self.pointer_reveals() && !self.row_gone();
        // The view button, where the row has room for one, while the pointer is over the fence.
        let view_box = self.view_button_box();
        let view_shown = view_box.is_some() && self.pointer_reveals();
        let view_glyph = if self.layout == ViewLayout::Icons {
            pecofence_render::fence_chrome::VIEW_LIST_GLYPH
        } else {
            pecofence_render::fence_chrome::VIEW_ICONS_GLYPH
        };
        // Open only by a hover expansion: the chevron keeps the rolled glyph (the roll's own
        // progress is 1 as the peek begins, so nothing jumps) and turns once a click keeps
        // the fence open, with the timing of a roll-up.
        // The roll-up that ends the peek counts as the peek still: the roll's progress takes
        // the chevron over on its way to 1.
        let closing =
            self.peek_t.target() > 0.5 && self.roll_anim.as_ref().is_some_and(|a| a.rolled_at_end);
        let peek = (self.peeking || closing) as u8 as f32;
        if (self.peek_t.target() - peek).abs() > f32::EPSILON {
            if peek > 0.5 || !animate {
                self.peek_t = Tween::at(peek, now);
            } else {
                self.peek_t
                    .retarget(peek, motion::FAST, Curve::Decelerate, now);
            }
        }
        let peek = self.peek_t.value_at(now);
        let f = &mut self.chrome_fades;
        f.set(animate, ChromeKey::Title, title_visible as u8 as f32, now);
        f.set(
            animate,
            ChromeKey::Hover,
            self.title_hover as u8 as f32,
            now,
        );
        f.set(animate, ChromeKey::Up, self.up_hovered as u8 as f32, now);
        f.set(
            animate,
            ChromeKey::Chevron,
            self.chevron_hovered as u8 as f32,
            now,
        );
        f.set(animate, ChromeKey::Count, rolled as u8 as f32, now);
        f.set(animate, ChromeKey::Lock, lock_shown as u8 as f32, now);
        f.set(animate, ChromeKey::View, view_shown as u8 as f32, now);
        f.set(
            animate,
            ChromeKey::ViewHover,
            self.view_hovered as u8 as f32,
            now,
        );
        let pulse = self.lock_pulse.map(|t| now.saturating_duration_since(t));
        let lock = lock_alpha(f.value(&ChromeKey::Lock, now), pulse);
        if pulse.is_some_and(|since| since >= LOCK_PULSE) {
            self.lock_pulse = None;
        }
        let ntabs = if self.tabs.len() > 1 {
            self.tabs.len()
        } else {
            0
        };
        for i in 0..ntabs {
            let id = self.tabs[i].id;
            f.set(
                animate,
                ChromeKey::Tab(id),
                (self.tab_hover == Some(i)) as u8 as f32,
                now,
            );
            f.set(
                animate,
                ChromeKey::TabDrop(id),
                (self.drop_tab == Some(i)) as u8 as f32,
                now,
            );
        }
        let inside = self.press_inside;
        let view_a = f.value(&ChromeKey::View, now) * (1.0 - f.value(&ChromeKey::Count, now));
        let view_hover = f.value(&ChromeKey::ViewHover, now);
        let view_pressed = self.pressed == Some(PressTarget::View) && inside;
        TitleState {
            title: f.value(&ChromeKey::Title, now) * shown,
            hover: f.value(&ChromeKey::Hover, now) * shown,
            up_hover: f.value(&ChromeKey::Up, now),
            up_pressed: self.pressed == Some(PressTarget::Up) && inside,
            chevron_hover: f.value(&ChromeKey::Chevron, now),
            chevron_pressed: self.pressed == Some(PressTarget::Chevron) && inside,
            count: f.value(&ChromeKey::Count, now),
            merge_hint: self.merge_t.value_at(now),
            plate_top,
            plate_top_rest,
            plate_clear,
            edge_top: self.edge_top && !self.theme.liquid_glass,
            swap: f.value(&ChromeKey::TitleSwap, now),
            strip_clip: self.tab_strip_clip(),
            lock,
            peek,
            // It gives its place to the rolled count while that fades out after an expand.
            view: view_box.map(|rect| pecofence_render::fence_chrome::ViewButton {
                rect,
                glyph: view_glyph,
                alpha: view_a,
                hover: view_hover,
                pressed: view_pressed,
            }),
        }
    }

    /// The lock refused a drag (a title or edge drag of a locked fence): the lock glyph
    /// pulses once so the fence reads as locked, not as stuck. With animations off there is
    /// no pulse; the glyph itself still shows under the pointer.
    pub(super) fn pulse_lock(&mut self, why: &'static str) {
        let pulsing = self.lock_pulse.is_some();
        let animate = self.motion.enabled();
        tracing::debug!(
            fence = %self.fence_id,
            why,
            pulsing,
            animate,
            "the lock refused a drag: lock glyph pulse"
        );
        // The answer shows where the user looks: the pointer turns into the "not allowed" sign
        // for as long as the button is held over the fence (`on_setcursor`). The glyph's pulse
        // alone is 12 px wide at the far end of the title row, and with animations off there
        // was nothing.
        self.lock_refused = true;
        window::set_standard_cursor(StandardCursor::No);
        if pulsing || !animate {
            return;
        }
        self.lock_pulse = Some(Instant::now());
        let _ = self.redraw_chrome_only();
    }

    /// A press on a locked fence was remembered (`lock_press`) and the pointer is now at the
    /// screen point `pt`: past the drag threshold with the button still held, that is a drag
    /// the lock refuses. A press that also began a selection rectangle counts only once the
    /// pointer has left the fence.
    pub(super) fn note_lock_drag(&mut self, pt: (i32, i32)) {
        let Some(press) = self.lock_press else {
            return;
        };
        if !window::key_down(msg::VK_LBUTTON) {
            self.lock_press = None;
            return;
        }
        let r = window::window_rect(self.hwnd);
        let inside = pt.0 >= r.left && pt.0 < r.right && pt.1 >= r.top && pt.1 < r.bottom;
        if lock_drag_refused(press, pt, window::drag_threshold(), inside) {
            self.lock_press = None;
            self.pulse_lock(if press.leave_only {
                "edge drag out of a locked fence"
            } else if self.tab_drag.is_some() {
                "tab drag on a locked fence"
            } else {
                "drag on a locked fence"
            });
        }
    }

    /// Places the title-row fades at their rest values (first draw: nothing fades in).
    pub(super) fn snap_chrome_fades(&mut self) {
        let now = Instant::now();
        let title = self.title_visible_target() as u8 as f32;
        self.chrome_fades.snap(ChromeKey::Title, title, now);
        self.title_reveal = Tween::at(title, now);
        self.plate_reveal = Tween::at(self.plate_visible_target() as u8 as f32, now);
        self.chrome_fades
            .snap(ChromeKey::Count, self.roll_target() as u8 as f32, now);
    }

    /// A draw's outcome, passed on; a failure that is no device loss is written to the log,
    /// once per fence, part and error code (`RedrawFailures`). Nearly every caller of a
    /// redraw drops its result (a new look, a new opacity, a frame of an animation), so a
    /// fence whose draws fail kept the picture it had and the log said nothing: "theme
    /// refreshed" is written whether or not a fence drew (feedback #313: white fences that
    /// no look and no opacity changed, on a graphics card no test PC has). A device loss
    /// has its own line and its recovery (`note_draw_result`).
    fn note_redraw(&mut self, content: bool, drawn: Result<()>) -> Result<()> {
        if let Err(error) = &drawn
            && !pecofence_render::is_device_lost(error.code())
            && let Some(failed) = self.redraw_failures.note(content, error.code().0)
        {
            tracing::warn!(
                fence = %self.fence_id,
                content,
                %error,
                failed,
                "a fence's redraw failed"
            );
        }
        drawn
    }

    /// Draws the chrome (backdrop, tabs or title, rim, chevron).
    pub(super) fn draw_chrome_panel(&mut self) -> Result<()> {
        let drawn = self.draw_chrome();
        self.note_redraw(false, drawn)
    }

    fn draw_chrome(&mut self) -> Result<()> {
        self.live_drawn = self.live_frame().map(|f| f.serial);
        self.sync_idle_fade(Instant::now());
        let now = Instant::now();
        // The tab rects first: they bring the strip's scroll up to this size (the active tab in
        // view), and the strip's clip in `title_state` reads that scroll. In the other order a
        // narrowed fence kept the last frame's scroll and a fade at its right end.
        let rects = self.tab_rects();
        let state = self.title_state(now);
        // DIP size the crop covers (larger than the surface mid size animation).
        let (crop_w, crop_h) = self.backdrop_rect.map_or((0.0, 0.0), |(_, _, w, h)| {
            (w as f32 / self.scale(), h as f32 / self.scale())
        });
        let crop = self.backdrop_crop.as_ref().map(|img| BackdropCrop {
            image: img,
            key: &self.backdrop_key,
            width: crop_w,
            height: crop_h,
        });
        let wallpaper = self.backdrops.for_mode(self.backdrop_mode()).clone();
        // (A copy of the set's handle: the frame's sample is read while the chrome is drawn.)
        let live_frames = self.live_frames.clone();
        let backdrop = match (self.backdrop_mode(), crop) {
            (BackdropMode::Acrylic, _) if self.theme.liquid_glass && !wallpaper.is_empty() => {
                let (x, y, w, h) = self.backdrop_rect.unwrap_or_else(|| {
                    let r = window::window_rect(self.hwnd);
                    (r.left, r.top, r.right - r.left, r.bottom - r.top)
                });
                let scale = self.scale();
                Backdrop::GpuGlass {
                    material: &self.gpu_glass,
                    wallpaper: &wallpaper,
                    rect: [x, y, w, h],
                    scale,
                    live: live_frames.under((x, y, w, h)).map(|f| f.glass(scale)),
                }
            }
            (BackdropMode::Acrylic, Some(crop)) => Backdrop::Glass(crop, self.scale()),
            _ => Backdrop::Solid,
        };
        let bitmaps = self.bitmaps.clone();
        // Rolled up, a clock or a plugin fence alone shows its time or caption for its name.
        // With more than one tab there is no caption: the strip shows each fence's name.
        let title = self.rolled_caption().unwrap_or_else(|| self.title.clone());
        let rolled = self.roll_target();
        // A roll set / cancelled without the animation (reduced motion, retire, external
        // geometry) leaves the progress tween behind: rest it at the settled state.
        if self.roll_anim.is_none()
            && (self.roll_t.target() - self.rolled_up as u8 as f32).abs() > f32::EPSILON
        {
            self.roll_t = Tween::at(self.rolled_up as u8 as f32, now);
        }
        let roll_t = self.roll_t.value_at(now);
        // The count is drawn while it fades out after expanding, not only while rolled.
        // A note (便签) has no items to count.
        // A smart fence shows its count after the name, rolled or not: no second one. A
        // filter tag carries the count too.
        let count = ((rolled || state.count > 0.0) && self.shows_rolled_count())
            .then(|| self.rolled_count_caption());
        let title_count = self.title_count.clone();
        let filter_tag = self.filter_tag.clone();
        let opacity = self.material_opacity();
        // Titles and tabs without a 「标题颜色」 of their own follow 「文字颜色」 (#141).
        let theme = self
            .material_foreground()
            .with_label_color(self.behavior.label_color.get());
        self.backing_drawn.set(theme.backing);
        let scale = self.scale();
        let chrome = self.chrome.clone();
        let xs = self.tab_draw_xs(now);
        let active = self.active_index();
        // A pressed tab counts as dragged only past the drag threshold; a plain click keeps the
        // pressed caption and the SwitchTab pill glide.
        let dragging = self.tab_drag.as_ref().filter(|d| d.moved).map(|d| d.index);
        // A dragged tab carries the active fill itself: no pill glide underneath it.
        if dragging.is_some() {
            self.pill_anim = None;
        }
        // Active pill mid-glide: drawn at the tweened place instead of on the active tab. The
        // glide's end was the tab's rect when it started; once it is done the active tab draws
        // its own fill, so a strip that changed width meanwhile (Peek badges) is not left with
        // the pill at the old place.
        if self
            .pill_anim
            .is_some_and(|(x, w)| x.is_done(now) && w.is_done(now))
        {
            self.pill_anim = None;
        }
        let pill = self
            .pill_anim
            .map(|(x, w)| (x.value_at(now), w.value_at(now)));
        let deco = self.laid_deco();
        // A title in the fence's own tint (标题颜色 → 跟随色调) sits on a band washed with
        // that tint: its lightness moves until it reads against the band.
        let tint = self.style.tint;
        let follows = |c: Option<ColorF>| c.is_some() && c == tint;
        let band = (follows(self.style.title_color)
            || self.tabs.iter().any(|t| follows(t.title_color)))
        .then(|| self.title_band_color())
        .flatten();
        let light_text = theme.text_primary.r > 0.5;
        let on_band = move |color: Option<ColorF>| match (color, tint, band) {
            (Some(c), Some(tint), Some(band)) if c == tint => {
                Some(pecofence_render::theme::legible_on(c, band, light_text))
            }
            _ => color,
        };
        let style = FenceStyle {
            // 只给标题栏上色 in a window without a title row: nothing to wash.
            tint: self
                .style
                .tint
                .filter(|_| !(self.style.tint_title_only && self.row_gone())),
            title_align: self.behavior.title_align.get(),
            tab_rail: self.rail_w(),
            hide_count_and_chevron: self.behavior.hide_count_and_chevron.get(),
            rail_chevron_first: self.rail_chevron_first(),
            title_below: self.title_below(),
            dock: self.dock,
            title_color: on_band(self.style.title_color),
            ..self.style
        };
        let strip = self.strip_shows();
        if strip {
            self.strip_theme = Some(theme);
            if let Some(s) = &mut self.stand_in {
                s.redraw_next();
            }
        }
        let style = if strip {
            self.strip_style(false)
        } else {
            style
        };
        let pressed_tab = match self.pressed {
            Some(PressTarget::Tab(t)) if self.press_inside => Some(t),
            _ => None,
        };
        let badges: Vec<Option<String>> = self.tabs.iter().map(|t| self.tab_badge(t.id)).collect();
        let tabs: Vec<TabDraw<'_>> = self
            .tabs
            .iter()
            .zip(rects.iter())
            .enumerate()
            .map(|(i, (t, (x, w)))| TabDraw {
                key: t.id.as_u128(),
                x: xs.get(i).copied().unwrap_or(*x),
                w: *w,
                title: &t.title,
                title_size: t.title_size,
                title_color: on_band(t.title_color),
                folder_icon: t.folder_icon,
                up_button: i == active && t.up_button,
                desktop_icon: t.desktop_icon,
                active: i == active,
                hover: self.chrome_fades.value(&ChromeKey::Tab(t.id), now),
                pressed: pressed_tab == Some(i),
                color: t.color.map(|c| ColorF::from_rgba8(c[0], c[1], c[2], 0xFF)),
                drop_target: self.chrome_fades.value(&ChromeKey::TabDrop(t.id), now),
                dragging: dragging == Some(i),
                alpha: (1.0 - self.chrome_fades.value(&ChromeKey::TabNew(t.id), now))
                    * self.tab_search_alpha(t.id),
                badge: badges[i].as_deref(),
            })
            .collect();
        let title_focus = self.title_focus();
        let title = if strip {
            self.strip_name().to_string()
        } else {
            title
        };
        let ok = self.chrome_panel.draw(self.dpi, |session, wd, hd| {
            chrome.draw(
                session,
                &mut bitmaps.borrow_mut(),
                &theme,
                scale,
                wd,
                hd,
                backdrop,
                &title,
                title_count.as_deref(),
                filter_tag
                    .as_ref()
                    .map(|(k, t, c)| (k.as_str(), t.as_str(), c.as_str())),
                count.as_deref(),
                rolled,
                roll_t,
                opacity,
                &tabs,
                pill,
                deco,
                state,
                style,
            )?;
            // Not on a title row that is folded away (「鼠标悬停时才显示标题栏」).
            if title_focus && (rolled || state.title > 0.0) {
                chrome.draw_title_focus(session, &theme, scale, wd, hd, &tabs, style)?;
            }
            Ok(())
        })?;
        self.note_draw_result(ok);
        if self.dock.is_some() && !strip {
            self.draw_stand_in()?;
        }
        let inset = (state.plate_top * scale).round() as i32;
        self.sync_plate_shape(inset, 1.0 - state.plate_clear);
        self.chrome_fades.prune(now, |k| match k {
            ChromeKey::Tab(id) | ChromeKey::TabDrop(id) | ChromeKey::TabNew(id) => {
                self.tabs.iter().any(|t| t.id == *id)
            }
            _ => true,
        });
        self.tab_slide.retain(|(_, t)| !t.is_done(now));
        if self.tab_settle.is_some_and(|(_, t)| t.is_done(now)) {
            self.tab_settle = None;
        }
        self.chrome_busy = self.chrome_fades.busy(now)
            || !self.title_reveal.is_done(now)
            || !self.plate_reveal.is_done(now)
            || self.pill_anim.is_some()
            || !self.merge_t.is_done(now)
            || !self.peek_t.is_done(now)
            || !self.tab_slide.is_empty()
            || self.tab_settle.is_some()
            || self.lock_pulse.is_some()
            || self.backing_fading(now);
        if self.chrome_busy {
            self.frames.request();
        }
        Ok(())
    }

    /// Re-crops the wallpaper under the window when its rect changed. While the height
    /// animates the crop is cut once for the taller end of the tween in either direction —
    /// the taller of the current height, the tween's target and the crop already in hand —
    /// so the moving bottom edge only reveals or conceals finished pixels. Liquid Glass
    /// instead follows the curved bottom bezel each frame. Returns whether the crop changed.
    pub(super) fn update_backdrop(&mut self) -> bool {
        let r = self.shown_rect();
        self.update_backdrop_at(r)
    }

    /// Also accepts a pending pure move, so the GPU surface is prepared before Windows
    /// changes the HWND position. Only a tiny contrast sample is computed on the CPU.
    pub(super) fn update_backdrop_at(&mut self, r: RECT) -> bool {
        let mut w = r.right - r.left;
        let mut h = r.bottom - r.top;
        // Liquid Glass's displacement field is rebuilt by the GPU renderer only on
        // size/DPI changes; position changes retain every uploaded image.
        if !self.theme.liquid_glass {
            if let Some(target) = self.height_target_px().filter(|_| !self.dock_rolls()) {
                h = h.max(target);
            }
            // Collapsing to a left tab column (or expanding from it) moves the width too;
            // only a left-anchored width animation keeps `r.left` still so a wider crop is reused.
            if let Some((target, align)) = self.width_target_px()
                && align == HorizontalAnchor::Left
            {
                w = w.max(target);
            }
        }
        let shrinking = !self.theme.liquid_glass && self.sizes_change();
        if self.backdrop_crop.is_some()
            && let Some((l, t, cw, ch)) = self.backdrop_rect
            && (l, t) == (r.left, r.top)
            && (cw == w || (shrinking && cw >= w))
            && (ch == h || (shrinking && ch >= h))
        {
            // Same rect, or a collapse / shrink whose crop (cut for the larger start) still
            // covers the visible part: the surface clips it.
            return false;
        }
        let want = (r.left, r.top, w, h);
        let cx = r.left + w.min(r.right - r.left) / 2;
        let cy = r.top + h.min(r.bottom - r.top) / 2;
        // The set for this fence's *effective* material, so an override crops the right tint.
        let set = self.backdrops.for_mode(self.backdrop_mode());
        let hit = set
            .iter()
            .find(|b| cx >= b.left && cx < b.left + b.width && cy >= b.top && cy < b.top + b.height)
            .or(set.first());
        let origin = hit.map(|b| b.crop_origin(r.left, r.top));
        if !self.theme.liquid_glass
            && self.backdrop_crop.is_some()
            && origin.is_some()
            && origin == self.backdrop_origin
            && self
                .backdrop_rect
                .is_some_and(|(_, _, cw, ch)| (cw, ch) == (w, h))
        {
            // A move by less than one texel: the crop and its upload stay as they are.
            self.backdrop_rect = Some(want);
            return false;
        }
        self.backdrop_origin = origin;
        self.crop_serial += 1;
        self.backdrop_crop = if self.theme.liquid_glass && !set.is_empty() {
            Some(pecofence_render::liquid_glass::foreground_sample(
                set,
                [r.left, r.top, w, h],
            ))
        } else {
            hit.map(|b| b.crop_screen_rect(r.left, r.top, w, h))
        };
        self.backdrop_rect = Some(want);
        // The uploaded bitmap belongs to the old crop.
        if !self.theme.liquid_glass {
            self.bitmaps.borrow_mut().remove(&self.backdrop_key);
        }
        true
    }

    /// The window moved: re-crops the backdrop for where it is now and redraws what shows it.
    pub(super) fn refresh_backdrop(&mut self) {
        self.backdrop_stale = false;
        let old_ink = self.material_foreground().label_look();
        if self.update_backdrop() {
            if old_ink != self.material_foreground().label_look()
                || (self.theme.liquid_glass && self.row_metrics().is_some())
            {
                // Moving clear glass across a light/dark boundary also changes the icon labels.
                let _ = self.redraw();
            } else {
                let _ = self.redraw_chrome_only();
            }
        }
    }

    /// Forces a fresh crop (new wallpaper set, material or theme) even at the same rect.
    pub(super) fn invalidate_backdrop(&mut self) {
        self.backdrop_rect = None;
        self.strip_theme = None;
        if let Some(s) = &mut self.stand_in {
            s.redraw_next();
        }
        self.update_backdrop();
    }

    /// Gives the content panel another size: the one call every way to a size goes through (a
    /// window resized by the user, the command line, a restored layout or snapshot, Ctrl+Z, a
    /// display change, a height animation, a title row that folds away for good, a tab column
    /// that comes or goes). A plugin's fence then has the app tell the plugin
    /// (`ToolShownChanged`, whose `sync_light` sends `resize` when the size in DIPs changed).
    /// Only the user's own drag told it before, through `FenceBoundsChanged` at its end: the
    /// rest left the plugin with its old `pf.fence` size until it showed its next view. During
    /// that drag nothing is told here either: the plugin gets one event, at the drag's end.
    pub(super) fn resize_content(&mut self, w: i32, h: i32) -> Result<()> {
        let before = self.content_panel.size_px();
        self.content_panel.resize(w, h)?;
        let dragged = (self.behavior.size_move.try_borrow())
            .is_ok_and(|drag| drag.as_ref().is_some_and(|drag| drag.hwnd == self.hwnd));
        if self.script.is_some() && !dragged && self.content_panel.size_px() != before {
            self.queue.push(Command::ToolShownChanged);
        }
        Ok(())
    }

    /// Lays out the content panel below the title bar (and beside a left tab column) and
    /// resizes both surfaces.
    pub(super) fn layout_panels(&mut self, w: i32, h: i32) -> Result<()> {
        // A content swap still moving would be laid out at the wrong size: settle it first.
        self.finish_content_swap_now();
        // Entrance / exit scales pivot on the window centre (visual units are physical px).
        self.motion
            .set_center(&self.root, w as f32 / 2.0, h as f32 / 2.0);
        self.update_shape_clip(w, h)?;
        self.chrome_panel.resize(w, h)?;
        // A fence collapsed (or collapsing) to its left tab column keeps the width it returns
        // to; the column's width follows the expanded fence.
        if !self.narrowed() && self.roll_anim.as_ref().is_none_or(|a| a.width.is_none()) {
            self.expanded_w_px = w;
        }
        self.rail_dip = self.measure_rail_w();
        self.content_x = self.rail_px();
        self.content_y = self.content_top_px();
        let content_h = (h - self.head_px()).max(1);
        self.resize_content((w - self.content_x).max(1), content_h)?;
        self.content_panel
            .visual
            .set_offset(self.content_x as f32, self.content_y as f32, 0.0);
        self.content_panel
            .visual
            .set_visible(!self.rolled_up || self.roll_anim.is_some());
        self.layout_web();
        Ok(())
    }

    /// The clip must follow every height-animation frame even while content stays frozen. It
    /// starts at the plate top: a title row folded away by title on hover is cut off too.
    pub(super) fn update_shape_clip(&self, w: i32, h: i32) -> Result<()> {
        let inset = self.plate_inset_px.clamp(0, (h - 1).max(0));
        // Square top corners at the screen edge: the rounded clip starts above the window.
        let up = self.square_top_px();
        // A row at the bottom is folded away there: the shape ends above it.
        let below = self.title_below();
        let top = if below { -up } else { inset - up };
        if self.strip_shows() {
            self.clip_strip(&self.root, w, h)?;
        } else {
            self.motion.clip_rounded_at(
                &self.root,
                (0.0, top as f32),
                w as f32,
                (h - inset + up) as f32,
                self.theme.corner_radius * self.scale(),
            )?;
        }
        // The content of such a fence ends where the row begins, also while a height animation
        // keeps its surface at the open size (under a row at the top that surface runs out of
        // the window's lower edge).
        let cut = below.then(|| (w, (h - self.head_px()).max(0)));
        if self.content_cut.replace(cut) != cut {
            match cut {
                Some((wide, tall)) => self.motion.clip_rounded_at(
                    &self.content_layer,
                    (0.0, 0.0),
                    wide as f32,
                    tall as f32,
                    0.0,
                )?,
                None => self.motion.clear_clip(&self.content_layer)?,
            }
        }
        // A fence that keeps its bottom edge: what is drawn for `h` stands on the window's
        // lower edge (`Motion::anchor_far`). In step with the window that is where it is
        // anyway; where the window's size of a step reaches the screen before the step's
        // picture (a PC with a graphics card after a rest: up to 0.14 s), the last picture
        // stays where it was on the screen, with the title row at the bottom, as it stays at
        // the top edge of a fence that keeps that one. In the same way a row that keeps its right
        // edge stands on that one: the picture of the next, narrower step was on the screen a
        // frame before the window's left edge had moved, and the row's right end drew back
        // from the screen edge by up to 62 px in each roll-up.
        let anchor = (
            self.keeps_right_edge().then_some(w),
            (self.row_bottom || self.anim_upward).then_some(h),
        );
        if self.root_anchor.replace(anchor) != anchor {
            let px = |v: Option<i32>| v.map(|v| v as f32);
            self.motion
                .anchor_far(&self.root, px(anchor.0), px(anchor.1))?;
        }
        Ok(())
    }

    /// How far above the plate its rounded shape starts, in px: the corner radius while the
    /// plate's top edge lies on the screen edge (square top corners), else 0. Liquid Glass
    /// keeps its round corners: its lens and bezel are one rounded shape.
    pub(super) fn square_top_px(&self) -> i32 {
        let folded_top = self.plate_inset_px != 0 && !self.title_below();
        if self.edge_top && !folded_top && !self.theme.liquid_glass {
            (self.theme.corner_radius * self.scale()).ceil() as i32
        } else {
            0
        }
    }

    /// Is the window's top edge on the top edge of its monitor's work area?
    pub(super) fn at_edge_top(&self) -> bool {
        let r = self.behavior.frame_rect(self.hwnd);
        monitors::query(monitors::monitor_from_point((r.left + r.right) / 2, r.top))
            .is_some_and(|m| r.top <= m.work_area.top)
    }

    /// Updates the top-edge state before drawing or after a move.
    pub(super) fn note_edge_top(&mut self) -> bool {
        let at_edge = self.at_edge_top();
        if at_edge == self.edge_top {
            return false;
        }
        self.edge_top = at_edge;
        true
    }

    /// After a move: refresh the plate, rim and shadow when their top corners change shape.
    pub(super) fn sync_edge_top(&mut self) {
        if !self.note_edge_top() {
            return;
        }
        tracing::debug!(fence = %self.fence_id, at_edge = self.edge_top, "top corners follow the screen edge");
        let (w, h) = self.chrome_panel.size_px();
        if let Err(error) = self.update_shape_clip(w, h) {
            tracing::warn!(%error, "plate clip update failed");
        }
        let _ = self.redraw_chrome_only();
        self.update_shadow_now();
    }

    /// `label_w` is the width the label must fit: the cell width less the room beside the name
    /// for icons, the name column's text width for rows. `wide_w` is the wider box an icon's
    /// name may take when that shows more of it (`text::fit_lines_wider`), `label_w` again
    /// where there is none. Changing either drops every fitted label. Icons are asked for the
    /// items `near` the viewport only, which all lie in one of the two index `bands`
    /// (`band_range` around the scroll offset and around where a glide ends); the others get
    /// theirs when they scroll in (a crowded fence would otherwise extract every thumbnail at
    /// startup). Names are fitted later still, for the items a draw shows (`fit_drawn`).
    pub(super) fn ensure_icons_and_labels(
        &mut self,
        label_w: f32,
        wide_w: f32,
        bands: [std::ops::Range<usize>; 2],
        near: impl Fn(usize) -> bool,
    ) {
        // A zoom tween fetches at the size it ends at (`fence_window/zoom.rs`).
        let icon_px = (self.icon_fetch_dip() * self.scale()).round() as u32;
        if (self.label_w - label_w).abs() > 0.5 || (self.label_wide_w - wide_w).abs() > 0.5 {
            self.label_w = label_w;
            self.label_wide_w = wide_w;
            for item in &mut self.items {
                item.label = None;
            }
            self.unfold_cache = None;
            self.fit_ahead_done = false;
        }
        // Explorer's list and details rows show folders without the preview of their contents.
        let rows = self.layout != ViewLayout::Icons;
        let now = Instant::now();
        let mut started = false;
        let mut pending = false;
        let (mut together, mut longest) = (0usize, Duration::ZERO);
        let mut icons = self.icons.borrow_mut();
        for i in band_indices(&bands, self.items.len()) {
            if !near(i) {
                continue;
            }
            let item = &mut self.items[i];
            if item.wants_icon(icon_px) {
                let icon_only = item.icon_only || (rows && item.is_folder);
                match icons.get(&item.icon_key, &item.path, icon_px, self.dpi, icon_only) {
                    Lookup::Ready(Some(img)) => {
                        item.icon = Some(img);
                        item.icon_px = icon_px;
                        item.icon_stand_in = None;
                        // A new item that held its fade-in for the picture: both come now, as
                        // one fade.
                        let held = item.fade_waits.take().and_then(|start| {
                            let m = self.item_motion.get_mut(&item.id)?;
                            (m.alpha.value_at(now) <= 0.0).then(|| {
                                m.alpha = self.motion.tween(
                                    0.0,
                                    1.0,
                                    motion::FAST,
                                    Curve::Linear,
                                    start.max(now),
                                );
                                now.saturating_duration_since(start)
                            })
                        });
                        if let Some(waited) = held {
                            together += 1;
                            longest = longest.max(waited);
                            item.icon_waited = false;
                            started = true;
                        } else if item.icon_waited {
                            // Delivered by the worker: cross-fade over the loading tile (167 ms
                            // linear); a synchronous cache hit shows at once.
                            item.icon_waited = false;
                            item.icon_fade =
                                Some(
                                    self.motion
                                        .tween(0.0, 1.0, motion::FAST, Curve::Linear, now),
                                );
                            started = true;
                        }
                    }
                    Lookup::Ready(None) => {
                        item.icon_failed = true;
                        // No picture will come: the name waits no longer.
                        if let Some(start) = item.fade_waits.take()
                            && let Some(m) = self.item_motion.get_mut(&item.id)
                            && m.alpha.value_at(now) <= 0.0
                        {
                            m.alpha = self.motion.tween(
                                0.0,
                                1.0,
                                motion::FAST,
                                Curve::Linear,
                                start.max(now),
                            );
                            started = true;
                        }
                        // No picture for the new key: the stand-in goes too (the glyph shows).
                        if item.icon_stand_in.take().is_some() {
                            item.icon = None;
                        }
                    }
                    // Another size's bitmap is the same picture: it stays up, and the sharper
                    // one replaces it without the fade.
                    Lookup::Pending => {
                        item.icon_waited = item.icon.is_none();
                        pending = true;
                    }
                }
            }
        }
        drop(icons);
        self.icons_pending = pending;
        if together > 0 {
            tracing::debug!(
                icons = together,
                waited_ms = longest.as_millis() as u64,
                "new icons fade in with their pictures"
            );
        }
        if started {
            self.frames.request();
        }
    }

    /// Before a draw of the items `drawn`: each gets its name fitted and, in the details
    /// view, its date, type and size, unless it has them. A name costs one DirectWrite layout
    /// or more, and they used to be made for every item of the fence at its first draw: a
    /// folder of 8000 files laid out 8000 names to show 40, at every tab switch, view change
    /// and cleared filter. Now a name is fitted when its item is first drawn.
    pub(super) fn fit_drawn(
        &mut self,
        drawn: impl Iterator<Item = usize>,
        label_w: f32,
        wide_w: f32,
    ) {
        let mut fitted = 0usize;
        for i in drawn {
            fitted += self.ensure_texts(i, label_w, wide_w) as usize;
        }
        if fitted > 0 {
            tracing::trace!(
                fence = %self.fence_id,
                fitted,
                items = self.items.len(),
                "names fitted for the items drawn"
            );
        }
    }

    /// After a content draw: while names are missing, the fitting ahead is due once nothing
    /// has been drawn for `FIT_AHEAD_REST_MS` (every draw sets the timer anew, so a glide or
    /// a fade keeps putting it off).
    pub(super) fn arm_fit_ahead(&mut self) {
        if self.fit_ahead_done || self.items.is_empty() {
            return;
        }
        self.fit_ahead_input = pecofence_platform::sysparams::last_input_tick();
        self.fit_ahead_waits = 0;
        window::set_timer(self.hwnd, TIMER_FIT_AHEAD, FIT_AHEAD_REST_MS);
    }

    /// `TIMER_FIT_AHEAD`: one piece of names fitted ahead, if the fence rests. A fence that
    /// is rolled up, hidden or retired does nothing and waits for its next draw; one that
    /// moves, or whose user just pressed a key or moved the mouse, looks again after the
    /// rest time; one with names left goes on after a short pause; one with every name
    /// fitted stops, and no timer is left.
    pub(super) fn fit_ahead_tick(&mut self) {
        window::kill_timer(self.hwnd, TIMER_FIT_AHEAD);
        if self.fit_ahead_done
            || self.retired
            || self.rolled_up
            || self.label_w <= 0.0
            || !desktop::is_visible(self.hwnd)
        {
            return;
        }
        let input = pecofence_platform::sysparams::last_input_tick();
        let moving = self.scroll_anim.is_some()
            || !self.item_motion.is_empty()
            || !self.leaving.is_empty()
            || !self.outgoing.is_empty()
            || self.roll_anim.is_some()
            || self.content_busy
            || self.ole_drag
            || self.marquee.is_some()
            || self.peeking
            // Another fence's animation, a Peek rising: any frame asked for in the app.
            || self.frames.armed()
            || window::key_down(msg::VK_LBUTTON);
        if moving || input != self.fit_ahead_input {
            self.fit_ahead_input = input;
            self.fit_ahead_waits += 1;
            if self.fit_ahead_waits > FIT_AHEAD_WAITS {
                tracing::debug!(
                    fence = %self.fence_id,
                    moving,
                    "names fitted ahead: put off until the next content draw"
                );
                return;
            }
            window::set_timer(self.hwnd, TIMER_FIT_AHEAD, FIT_AHEAD_REST_MS);
            return;
        }
        self.fit_ahead_waits = 0;
        let started = Instant::now();
        let (fitted, left) = self.fit_ahead(started);
        tracing::debug!(
            fence = %self.fence_id,
            items = self.items.len(),
            fitted,
            left,
            ms = (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0,
            "names fitted ahead while the fence rests"
        );
        if left {
            window::set_timer(self.hwnd, TIMER_FIT_AHEAD, FIT_AHEAD_PAUSE_MS);
        } else {
            self.fit_ahead_done = true;
        }
    }

    /// Fits names in the order of `fit_ahead_order` until `FIT_AHEAD_PIECE` has passed since
    /// `started`: how many were fitted, and whether any are left.
    fn fit_ahead(&mut self, started: Instant) -> (usize, bool) {
        let (cw, _) = self.content_size_px();
        let layout = self.layout(cw as f32 / self.scale());
        let view_h = self.scroll_view_h(&layout);
        let count = self.items.len();
        let view = band_range(
            &layout,
            count,
            self.scroll_y - 1.0,
            self.scroll_y + view_h + 1.0,
        );
        let screen = view.len().max(1);
        let (label_w, wide_w) = (self.label_w, self.label_wide_w);
        let details = self.layout == ViewLayout::Details;
        let mut fitted = 0usize;
        for i in fit_ahead_order(count, view, 2 * screen, 6 * screen) {
            let it = &self.items[i];
            if it.label.is_some() && (!details || it.size_label.is_some()) {
                continue;
            }
            if started.elapsed() >= FIT_AHEAD_PIECE {
                return (fitted, true);
            }
            self.ensure_texts(i, label_w, wide_w);
            fitted += 1;
        }
        (fitted, false)
    }

    /// Fits item `i`'s name to `label_w` (`wide_w`: see `ensure_icons_and_labels`) and, for
    /// the details view, formats its date, type and size, unless it has them. True when the
    /// name was fitted now.
    fn ensure_texts(&mut self, i: usize, label_w: f32, wide_w: f32) -> bool {
        let layout = self.layout;
        let item = &mut self.items[i];
        let fit = item.label.is_none();
        if fit {
            let (label, wide) = match layout {
                // No lines to fit into. The full name counts as not shortened, so the
                // selected item never unfolds.
                ViewLayout::Icons if self.label_lines == 0 => (item.name.clone(), false),
                ViewLayout::Icons => pecofence_render::text::fit_lines_wider(
                    &item.name,
                    &self.chrome.label_format(),
                    label_w.max(1.0),
                    wide_w.max(1.0),
                    self.label_lines as u32,
                ),
                _ => (
                    pecofence_render::text::fit_width(
                        &item.name,
                        &self.chrome.row_format(),
                        label_w,
                    ),
                    false,
                ),
            };
            item.label = Some(label);
            item.label_wide = wide;
        }
        if layout == ViewLayout::Details {
            if item.date_label.is_none() {
                item.date_label = Some(item.date_text());
            }
            if item.type_label.is_none() {
                // The shell is asked once per extension for as long as this list is shown.
                item.type_label = Some(
                    self.type_names
                        .get(&item.path, item.is_folder)
                        .unwrap_or_default(),
                );
            }
            if item.size_label.is_none() {
                item.size_label = Some(item.size_text());
            }
        }
        fit
    }

    /// True when an item near the viewport is still waiting for its icon (as of the last
    /// content draw).
    pub fn has_pending_icons(&self) -> bool {
        self.icons_pending
    }

    /// Redraws the chrome surface only (backdrop/title); the content surface is untouched.
    pub fn redraw_chrome_only(&mut self) -> Result<()> {
        // A fully transparent fence picks its text for what is behind it: the wallpaper, or
        // its plate while that shows (`material_foreground`). When the plate comes or goes
        // and the pick changes with it, the content is drawn again in the new colour.
        if self.is_clear()
            && !self.bare()
            && self
                .content_look
                .get()
                .is_some_and(|look| look != self.material_foreground().label_look())
        {
            return self.redraw();
        }
        self.draw_chrome_panel()
    }

    /// `Ok(false)` from a surface draw means the GPU device is gone: ask the app to rebuild the
    /// stack once, then recreate our surfaces (`recreate_surfaces`).
    pub(super) fn note_draw_result(&mut self, ok: bool) {
        if !ok && !self.device_lost {
            self.device_lost = true;
            tracing::warn!(fence = %self.fence_id, "composition surface lost its device");
            self.queue.push(Command::DeviceLost);
        }
    }

    pub fn redraw(&mut self) -> Result<()> {
        self.draw_chrome_panel()?;
        if self.rolled_up && self.roll_anim.is_none() {
            return Ok(());
        }
        self.redraw_content()
    }

    /// The columns of the rows at `width_dip`. A fence that scrolls keeps the strip along its
    /// right edge for the thumb (`SCROLL_STRIP`): the columns end that much earlier.
    pub(super) fn columns_for(&self, width_dip: f32) -> DetailColumns {
        self.columns_at(width_dip, self.scroll_max() > 0.0)
    }

    /// `columns_for` for a caller that already knows whether the rows scroll.
    pub(super) fn columns_at(&self, width_dip: f32, scrolls: bool) -> DetailColumns {
        // The columns end 8 DIPs before the edge anyway (4 inside the row plate): the plate
        // gives way to the strip, and they keep their 4 inside it.
        let width_dip = width_dip - rows_strip(scrolls);
        match self.layout {
            ViewLayout::Details => {
                DetailColumns::for_width_with(width_dip, self.column_widths, self.columns_visible)
            }
            _ => DetailColumns {
                name_x: DetailColumns::NAME_X,
                name_w: (width_dip - DetailColumns::NAME_X - DetailColumns::GUTTER).max(40.0),
                date: None,
                type_: None,
                size: None,
            },
        }
    }

    /// Fills `unfold_cache` for item `i` at `label_w` unless it already holds that entry: one
    /// DirectWrite layout pass per anchor / width / name change instead of one per redraw.
    pub(super) fn refresh_unfold_cache(&mut self, i: usize, label_w: f32) {
        let it = &self.items[i];
        let fresh = self
            .unfold_cache
            .as_ref()
            .is_some_and(|c| c.id == it.id && c.label_w == label_w && c.name == it.name);
        if fresh {
            return;
        }
        let (text, lines) = pecofence_render::text::fit_lines_counted(
            &it.name,
            &self.chrome.label_format(),
            label_w.max(1.0),
            MAX_UNFOLD_LINES,
        );
        self.unfold_cache = Some(UnfoldCache {
            id: it.id,
            label_w,
            name: it.name.clone(),
            text,
            lines,
        });
    }

    /// A note or a script fence is about to draw text that measures `extent`: keeps the
    /// scroll offset inside it and returns the offset and the overlay scrollbar to draw.
    fn scroll_tool_text(
        &mut self,
        extent: pecofence_render::fence_chrome::ToolTextExtent,
    ) -> (f32, Option<ScrollbarDraw>) {
        self.take_tool_extent(extent);
        let (layout, view_h) = self.scroll_extent();
        self.scroll_y = self.scroll_y.clamp(0.0, layout.max_scroll(view_h));
        self.sync_scrollbar_alpha();
        // The offset rests on whole pixels, a line's top need not: at rest on a line the text
        // is drawn from that line's own top, on the pixels it has without any scrolling.
        let near = 0.5 / self.scale() + 0.01;
        let scroll = self
            .tool_line_tops
            .iter()
            .copied()
            .find(|top| (top - self.scroll_y).abs() <= near)
            .unwrap_or(self.scroll_y);
        (scroll, self.scrollbar_draw_in(&layout, view_h))
    }

    /// 脚本栅栏: the key of the decoded picture of an `image=` row, decoding the file when it is
    /// new (or changed): at most as tall as `height_dip` and, to keep memory small, no bigger
    /// than twice that on screen. The last 40 pictures are kept (a list of pictures shows that many at once).
    /// A plugin's picture (`plugin`) is read only when it is at most 20 MB and 4096 pixels on a
    /// side; `blur` keeps it blurred (a plugin row's `blur`).
    ///
    /// Decoded here, in the draw, only when it is not there yet: a small file always is
    /// (`IN_DRAW_BYTES`), a bigger one when the rows did not wait for it
    /// (`prepare_script_pictures`: another tab's rows, another display scale, a file changed
    /// since).
    fn script_image_key(
        &mut self,
        path: &str,
        height_dip: f32,
        scale: f32,
        plugin: bool,
        blur: bool,
    ) -> String {
        let p = ScriptPicture::of(path, height_dip, scale, blur);
        if self.script_images.iter().any(|(k, _)| *k == p.key) {
            return p.key;
        }
        let began = Instant::now();
        let image = if p.network() {
            let place = p.place;
            tracing::warn!(
                place,
                "script fence picture not on this computer's disks: not read"
            );
            None
        } else if p.too_big(plugin) {
            tracing::warn!(
                bytes = p.file_bytes,
                path,
                "plugin picture over 20 MB: not read"
            );
            None
        } else {
            let mut image = decode_script_picture(path, p.bound, plugin);
            // Decoded at up to twice its size on screen: the blur is as wide there.
            if blur && let Some(image) = image.as_mut() {
                image.blur(8.0 * scale);
            }
            if p.file_bytes > IN_DRAW_BYTES {
                tracing::debug!(
                    ms = (began.elapsed().as_secs_f64() * 10_000.0).round() / 10.0,
                    file_bytes = p.file_bytes,
                    bound = p.bound,
                    plugin,
                    blur,
                    "script fence picture decoded in the draw: the rows did not wait for it (another tab's rows, another scale, a file changed since)"
                );
            }
            image
        };
        self.keep_script_picture(p.key.clone(), image);
        p.key
    }

    /// Keeps a decoded picture (None: it cannot be shown) with the last 40.
    fn keep_script_picture(&mut self, key: String, image: Option<Image>) {
        const KEPT: usize = 40;
        self.script_images.push((key, image));
        while self.script_images.len() > KEPT {
            let (old, _) = self.script_images.remove(0);
            self.bitmaps.borrow_mut().remove(&old);
        }
    }

    /// Before new rows of fence `fence` are shown (`App::hold_rows`): the pictures the draw
    /// would decode, the ones of files over `IN_DRAW_BYTES` that are not decoded yet, go to
    /// a worker thread, a blurred one with its sharp form (the draw wants that one under the
    /// pointer). Some: they are on their way, and `Command::ScriptPicturesReady` with this
    /// number follows when all of them are there; None: there is nothing to wait for. At the
    /// draw a photo of 1 MB took 11 to 17 ms and one of 20 MB 104 to 192 ms on a test box,
    /// with the fences standing still.
    pub(super) fn prepare_script_pictures(
        &mut self,
        fence: FenceId,
        rows: &[ScriptRowView],
    ) -> Option<u32> {
        let scale = self.scale();
        // One job per file and size, with the keys wanted of it (the sharp picture, the
        // blurred one).
        let mut jobs: Vec<PictureJob> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        let mut want = |path: &str, height: f32, plugin: bool, blur: bool| {
            for blurred in [false, true] {
                if blurred && !blur {
                    continue;
                }
                let p = ScriptPicture::of(path, height, scale, blurred);
                if p.network()
                    || p.too_big(plugin)
                    || p.file_bytes <= IN_DRAW_BYTES
                    || keys.contains(&p.key)
                    || self.script_images.iter().any(|(k, _)| *k == p.key)
                {
                    continue;
                }
                keys.push(p.key.clone());
                // A worker of rows that waited before has it already.
                if self.script_decoding.contains(&p.key) {
                    continue;
                }
                self.script_decoding.push(p.key.clone());
                let same = jobs
                    .iter_mut()
                    .find(|j| j.path == path && j.bound == p.bound && j.plugin == plugin);
                match same {
                    Some(job) => job.keys.push((p.key, blurred)),
                    None => jobs.push(PictureJob {
                        path: path.to_string(),
                        bound: p.bound,
                        plugin,
                        file_bytes: p.file_bytes,
                        keys: vec![(p.key, blurred)],
                    }),
                }
            }
        };
        // The pictures as `draw_script_rows` asks for them.
        for r in rows {
            if let Some(path) = r.image.as_deref() {
                want(path, r.image_height, r.plugin, r.blur);
            }
            for cell in &r.cells {
                if let Some(path) = cell.image.as_deref() {
                    want(path, cell.image_height, r.plugin, cell.blur);
                }
            }
            for step in r.canvas.as_ref().map_or(&[][..], |c| &c.draw[..]) {
                if let Some(path) = step.image.as_deref() {
                    let h = step.at.get(3).copied().unwrap_or(256.0).clamp(8.0, 2000.0);
                    want(path, h, true, false);
                }
            }
        }
        if keys.is_empty() {
            self.script_wanted = None;
            return None;
        }
        if !jobs.is_empty() {
            let (to, tell) = (
                self.script_decoded.clone(),
                self.poster(WM_APP_SCRIPT_PICTURE, 0),
            );
            let work = jobs.clone();
            let spawned = std::thread::Builder::new()
                .name("pecofence-row-picture".into())
                .spawn(move || {
                    let began = Instant::now();
                    let _com = pecofence_platform::com::MtaGuard::init();
                    for job in work {
                        let one = Instant::now();
                        let sharp = decode_script_picture(&job.path, job.bound, job.plugin);
                        let made: Vec<(String, Option<Image>)> = job
                            .keys
                            .into_iter()
                            .map(|(key, blurred)| {
                                let mut image = sharp.clone();
                                if blurred && let Some(image) = image.as_mut() {
                                    image.blur(8.0 * scale);
                                }
                                (key, image)
                            })
                            .collect();
                        tracing::debug!(
                            ms = (one.elapsed().as_secs_f64() * 10_000.0).round() / 10.0,
                            file_bytes = job.file_bytes,
                            bound = job.bound,
                            plugin = job.plugin,
                            forms = made.len(),
                            ok = sharp.is_some(),
                            "script fence picture decoded on a worker thread"
                        );
                        if let Ok(mut done) = to.lock() {
                            done.extend(made);
                        }
                    }
                    tracing::debug!(
                        ms = (began.elapsed().as_secs_f64() * 10_000.0).round() / 10.0,
                        "script fence pictures: the worker thread is through; the window is told"
                    );
                    tell();
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "script fence pictures: no thread to decode them; the rows are shown now, their pictures decoded in the draw");
                self.script_decoding
                    .retain(|k| !jobs.iter().any(|j| j.keys.iter().any(|(key, _)| key == k)));
                self.script_wanted = None;
                return None;
            }
        }
        self.script_serial = self.script_serial.wrapping_add(1);
        tracing::debug!(
            %fence,
            serial = self.script_serial,
            pictures = keys.len(),
            files = jobs.len(),
            "script fence: a worker thread decodes the pictures of the new rows; the app is told when they are all there"
        );
        self.script_wanted = Some((fence, self.script_serial, keys));
        Some(self.script_serial)
    }

    /// `WM_APP_SCRIPT_PICTURE`: a worker thread is through with its pictures: they are kept, and
    /// once every picture the app waits for is there it is told (`Command::ScriptPicturesReady`).
    pub(super) fn take_script_pictures(&mut self) {
        let pictures = match self.script_decoded.lock() {
            Ok(mut done) => std::mem::take(&mut *done),
            Err(_) => Vec::new(),
        };
        for (key, image) in pictures {
            self.script_decoding.retain(|k| *k != key);
            self.keep_script_picture(key, image);
        }
        let Some((fence, serial, keys)) = &self.script_wanted else {
            return;
        };
        let missing = keys
            .iter()
            .filter(|k| !self.script_images.iter().any(|(c, _)| c == *k))
            .count();
        tracing::debug!(
            %fence,
            serial,
            pictures = keys.len(),
            missing,
            "script fence pictures: are all the pictures the new rows wait for decoded (the app is told when none is missing)"
        );
        if missing == 0 {
            self.queue.push(Command::ScriptPicturesReady {
                fence: *fence,
                serial: *serial,
            });
            self.script_wanted = None;
        }
    }

    /// 脚本栅栏: the script's output lines and the footer in place of items, scrolled as the
    /// view's offset says. A second drawing follows when the first one had to move the offset
    /// (the rows shrank under it, a followed line went to its place at once).
    pub(super) fn redraw_script(&mut self) -> Result<()> {
        let (began, computed) = (Instant::now(), self.chrome.flex_computed());
        for _ in 0..2 {
            let Some((band, follow)) = self.draw_script_rows()? else {
                return Ok(());
            };
            if !self.settle_script_scroll(band, follow) {
                break;
            }
        }
        // The frame's whole time and how often the boxes of containers were computed in it
        // (RUST_LOG=pecofence::script_frame=trace: the steps of plugin-flex.ps1 read it).
        tracing::trace!(
            target: "pecofence::script_frame",
            fence = %self.active,
            ms = (began.elapsed().as_secs_f64() * 100_000.0).round() / 100.0,
            rows = self.script.as_ref().map_or(0, |s| s.rows.len()),
            computed = self.chrome.flex_computed() - computed,
            width = self.content_size_px().0,
            "script frame"
        );
        Ok(())
    }

    /// 脚本栅栏: what a drawing of the rows leaves to do about the offset. The offset the rows
    /// outgrew goes back inside them, and a followed row (`follow=`) whose key changed is
    /// brought to the middle of the band: by a glide, at once when the pane is a new one, and
    /// not at all while the user's own scrolling is recent. True when the offset moved at once.
    fn settle_script_scroll(
        &mut self,
        band: pecofence_render::fence_chrome::ScriptBand,
        follow: Option<(f32, f32)>,
    ) -> bool {
        let max = (band.content - band.height).max(0.0);
        let mut moved = false;
        if self.scroll_y > max + 0.01 {
            self.scroll_anim = None;
            self.scroll_y = max;
            moved = true;
        }
        let key = self
            .script
            .as_ref()
            .and_then(|s| s.rows.iter().find_map(|r| r.follow.clone()));
        if key == self.script_scroll.follow {
            return moved;
        }
        self.script_scroll.follow = key.clone();
        let (Some(_), Some((top, height))) = (key, follow) else {
            return moved;
        };
        let target = (top + height / 2.0 - band.height / 2.0).clamp(0.0, max);
        if std::mem::take(&mut self.script_scroll.follow_now) {
            let target = snap_offset(target, self.scale()).clamp(0.0, max);
            self.scroll_anim = None;
            if (target - self.scroll_y).abs() > 0.01 {
                self.scroll_y = target;
                moved = true;
            }
        } else if !self
            .script_scroll
            .user_at
            .is_some_and(|at| at.elapsed() < SCRIPT_FOLLOW_PAUSE)
        {
            self.scroll_to_quietly(target, motion::SLOW);
        }
        moved
    }

    /// 脚本栅栏: draws the rows once. Returns the band that scrolls and the place of the
    /// followed row in it (None: nothing was drawn).
    fn draw_script_rows(
        &mut self,
    ) -> Result<
        Option<(
            pecofence_render::fence_chrome::ScriptBand,
            Option<(f32, f32)>,
        )>,
    > {
        let Some(script) = self.script.clone() else {
            return Ok(None);
        };
        use pecofence_render::fence_chrome::{
            CellMark, ScriptBand, ScriptCellDraw, ScriptImageDraw, ScriptRowDraw, ScriptScroll,
            ScrollbarDraw,
        };
        // A plugin's `fit` row and the row under it: drawn as the native clock draws its time
        // and date, scaled with the fence, in their short forms when it is narrow.
        let plain = |r: &ScriptRowView| {
            r.cells.is_empty()
                && r.image.is_none()
                && r.spans.is_empty()
                && r.chart.is_none()
                && r.canvas.is_none()
                && r.input.is_none()
                && r.progress.is_none()
                && r.todo.is_none()
                && r.icon.is_none()
                && !r.blur
                && !r.separator
                && !r.container
        };
        // A clock's view (a `fit` row first, at most a date under it): drawn as the native
        // clock. A `fit` row in other views is sized among the rows (`draw_script`).
        if script
            .rows
            .first()
            .is_some_and(|r| r.size.as_deref() == Some("fit"))
            && script.rows.len() <= 2
            && script.rows.iter().all(plain)
        {
            let (big, under) = (&script.rows[0], script.rows.get(1));
            let short = |r: &ScriptRowView| r.short.clone().unwrap_or_default();
            let (time, time_short) = (big.text.clone(), short(big));
            let (date, date_short) =
                under.map_or_else(Default::default, |r| (r.text.clone(), short(r)));
            let theme = self
                .material_foreground()
                .with_label_color(self.behavior.label_color.get());
            let chrome = self.chrome.clone();
            let ok = self
                .content_panel
                .draw_ex(self.dpi, |session, _clip, wd, hd| {
                    let (time, _) = chrome.clock_time(wd, hd, &time, &[time_short.as_str()], &date);
                    let (shown, _) = chrome.clock_date(wd, hd, time, &date, &date_short);
                    chrome.draw_clock(session, &theme, wd, hd, time, &date, shown)?;
                    Ok(())
                })?;
            self.note_draw_result(ok);
            return Ok(None);
        }
        // Another page of a list, another tab: the rows go back to their top.
        let pane = script.rows.iter().find_map(|r| r.pane.clone());
        if pane != self.script_scroll.pane {
            self.script_scroll.pane = pane;
            self.script_scroll.follow = None;
            self.script_scroll.follow_now = true;
            self.script_scroll.user_at = None;
            self.scroll_anim = None;
            self.scroll_y = 0.0;
        }
        let pinned_rows = script
            .rows
            .iter()
            .position(|r| r.pane.is_some())
            .unwrap_or(0);
        // The row after the marker: the next top-level row (a container whole).
        let follow_row = script
            .rows
            .iter()
            .position(|r| r.follow.is_some())
            .and_then(|i| (i + 1..script.rows.len()).find(|&j| script.rows[j].parent.is_none()));
        // The scrollbar, as the view's tweens have it now; its thumb is placed once the rows
        // say how tall they are.
        self.sync_scrollbar_alpha();
        let now = Instant::now();
        let (bar_alpha, bar_width, bar_parts) = (
            self.sb_alpha.value_at(now),
            self.sb_width.value_at(now),
            self.sb_parts.value_at(now),
        );
        let arrow_hover = [
            self.sb_arrow_fades.value(&ScrollHit::ArrowUp, now),
            self.sb_arrow_fades.value(&ScrollHit::ArrowDown, now),
        ];
        let held = |h: ScrollHit| self.page_repeat == Some(h) && self.sb_pointer == Some(h);
        let arrow_pressed = [held(ScrollHit::ArrowUp), held(ScrollHit::ArrowDown)];
        let (above, radius) = (
            self.content_y as f32 / self.scale(),
            self.theme.corner_radius,
        );
        let bar = move |band: ScriptBand| {
            let max = (band.content - band.height).max(0.0);
            if max <= 0.0 || bar_alpha <= 0.0 {
                return None;
            }
            // The band less what the window's rounded corners would cut, as the hit test has
            // it (`scrollbar_geometry_in`).
            let (top, h) = scrollbar_band(band.top, band.height, above + band.top, radius);
            let (track_top, track_h) = scrollbar_track(top, h);
            let thumb_h = scrollbar_thumb_h(track_h, band.height, band.content);
            Some(ScrollbarDraw {
                thumb_y: track_top + (track_h - thumb_h) * (band.offset.clamp(0.0, max) / max),
                thumb_h,
                width: bar_width,
                alpha: bar_alpha,
                parts: bar_parts,
                band_top: top,
                band_h: h,
                arrow_hover,
                arrow_pressed,
            })
        };
        let scale = self.scale();
        let scroll = ScriptScroll {
            pinned_rows,
            offset: self.scroll_y,
            follow_row,
            bar: &bar,
            old_sizes: script.old_sizes,
            thumbs: bar_alpha,
        };
        // The pictures first: decoding changes `self`, and the rows then borrow what it decoded.
        // A blurred one is sharp while the pointer is on it.
        let hovered = self.script_hover;
        // In a container the row under the pointer may be another than the one a click goes
        // to: its blur lifts too.
        // Only beside a hovered row: a row the pointer has left wears no plate and stays blurred.
        let pointed = hovered
            .and(self.script_node)
            .filter(|n| Some(*n) != hovered);
        let image_keys: Vec<Option<String>> = (0..script.rows.len())
            .map(|i| {
                let r = &script.rows[i];
                let blur = r.blur && hovered != Some((i, 0)) && pointed != Some((i, 0));
                let path = r.image.as_deref()?;
                Some(self.script_image_key(path, r.image_height, scale, r.plugin, blur))
            })
            .collect();
        let cell_keys: Vec<Vec<Option<String>>> = (0..script.rows.len())
            .map(|i| {
                let r = &script.rows[i];
                (0..r.cells.len())
                    .map(|c| {
                        let cell = &r.cells[c];
                        let blur = cell.blur && hovered != Some((i, c));
                        let path = cell.image.as_deref()?;
                        Some(self.script_image_key(path, cell.image_height, scale, r.plugin, blur))
                    })
                    .collect()
            })
            .collect();
        // A drawing's pictures, by step, at the size the step asks (else 256 DIPs at most).
        let canvas_keys: Vec<Vec<Option<String>>> = script
            .rows
            .iter()
            .map(|r| {
                let steps = r.canvas.as_ref().map_or(&[][..], |c| &c.draw[..]);
                steps
                    .iter()
                    .map(|step| {
                        let path = step.image.as_deref()?;
                        let h = step.at.get(3).copied().unwrap_or(256.0).clamp(8.0, 2000.0);
                        Some(self.script_image_key(path, h, scale, true, false))
                    })
                    .collect()
            })
            .collect();
        let canvas_pictures: Vec<Vec<Option<ScriptImageDraw<'_>>>> = canvas_keys
            .iter()
            .map(|keys| {
                keys.iter()
                    .map(|key| picture(&self.script_images, key, 0.0))
                    .collect()
            })
            .collect();
        let picked = self.material_foreground();
        // Colour names take the shade for the plate they are on: light text means a dark one.
        let dark = picked.text_primary.r > 0.5;
        let theme = picked.with_label_color(self.behavior.label_color.get());
        // A plugin's grey is the theme's secondary text, which keeps its contrast on the plate.
        let grey = |c: &str| matches!(c.trim().to_ascii_lowercase().as_str(), "gray" | "grey");
        let quiet = theme.text_secondary;
        let color_of = |plugin: bool, c: &Option<String>| match c.as_deref() {
            Some(c) if plugin && grey(c) => Some(quiet),
            _ => super::script_color(plugin, c, dark),
        };
        // A plugin row's or cell's look under the pointer (`hover: {color, text}`), in place of
        // its own.
        fn look(
            on: bool,
            hover: &Option<pecofence_plugin_host::view::Hover>,
        ) -> Option<&pecofence_plugin_host::view::Hover> {
            hover.as_ref().filter(|_| on)
        }
        let cells: Vec<Vec<ScriptCellDraw<'_>>> = script
            .rows
            .iter()
            .zip(&cell_keys)
            .enumerate()
            .map(|(i, (r, keys))| {
                r.cells
                    .iter()
                    .zip(keys)
                    .enumerate()
                    .map(|(ci, (c, key))| ScriptCellDraw {
                        text: look(hovered == Some((i, ci)), &c.hover)
                            .and_then(|h| h.text.as_deref())
                            .unwrap_or(&c.text),
                        color: color_of(
                            r.plugin,
                            &look(hovered == Some((i, ci)), &c.hover).and_then(|h| h.color.clone()),
                        )
                        .or(color_of(r.plugin, &c.color)),
                        hover: c.hover.is_some() || c.wheel,
                        clickable: c.clickable,
                        slider: c.slider,
                        width: c.width,
                        align: c.align,
                        checked: c.checked,
                        bold: c.bold,
                        gap: c.gap,
                        checkbox: c.checkbox,
                        fill: c.fill,
                        under: c.under,
                        blur: c.blur,
                        image: picture(&self.script_images, key, c.image_height),
                        mark: match &c.control {
                            Some(super::Control::Radio { .. }) => CellMark::Radio,
                            Some(super::Control::Switch) => CellMark::Switch {
                                disabled: !c.clickable,
                            },
                            Some(super::Control::Color(value)) => {
                                (color_of(true, &Some(value.clone())))
                                    .map_or(CellMark::Check, CellMark::Swatch)
                            }
                            _ => CellMark::Check,
                        },
                        button: c.button,
                        radius: c.radius,
                        glyph: c.glyph,
                        shape: c.shape,
                        // A cell that stands for an input is on a line as tall as a control.
                        line: match c.control.is_some() || c.button.is_some() {
                            true if c.line > 0.0 => c.line,
                            true => pecofence_render::fence_chrome::CONTROL_H,
                            false => 0.0,
                        },
                    })
                    .collect()
            })
            .collect();
        // The box that is typed in: its row, the editor's text and its marks.
        let typed = (self.box_row()).and_then(|row| {
            self.box_draw(row)
                .map(|(text, marks)| (row, text.to_string(), marks))
        });
        let rows: Vec<ScriptRowDraw<'_>> = script
            .rows
            .iter()
            .zip(&cells)
            .zip(&image_keys)
            .zip(&canvas_pictures)
            .enumerate()
            .map(|(i, (((r, cells), key), pictures))| ScriptRowDraw {
                fit: (r.size.as_deref() == Some("fit")).then(|| r.short.as_deref().unwrap_or("")),
                spans: &r.spans,
                blur: r.blur,
                progress: r.progress,
                chart: r.chart.as_ref(),
                canvas: r.canvas.as_deref().map(|c| (c, &pictures[..])),
                line: r.input.as_ref().filter(|i| i.is_field()).map(|l| {
                    let lines = if l.kind == "text" { l.lines } else { 1 };
                    // A box that is typed in shows the editor's text.
                    let shown = (typed.as_ref().filter(|t| t.0 == i)).map_or(l.shown(), |t| &t.1);
                    (shown, l.placeholder.as_str(), lines)
                }),
                dropdown: r.input.as_ref().is_some_and(|i| i.kind == "select"),
                calendar: r.input.as_ref().is_some_and(|i| i.kind == "date"),
                clock: r.input.as_ref().is_some_and(|i| i.kind == "time"),
                read_only: r.input.as_ref().is_some_and(|i| i.read_only),
                edit: typed.as_ref().filter(|t| t.0 == i).map(|t| t.2),
                insert: (self.reorder.and_then(|r| r.0))
                    .filter(|gap| gap.row == i)
                    .map(|gap| gap.below),
                // A region that scrolls: where it stood; one that follows a row is at its
                // end when it is new and while it stands there.
                scroll: (r.container && r.style.as_ref().is_some_and(|s| s.region())).then(|| {
                    let key = super::region_key(r, i);
                    let kept = self.region_scroll.iter().find(|k| k.0 == key);
                    let (offset, at_end) = kept.map_or(([0.0, 0.0], true), |k| (k.1, k.2));
                    (offset, r.sticks && at_end)
                }),
                // Also a row with a look under the pointer, the wheel or a menu of its own (a
                // right-click finds it).
                hover: r.plugin
                    && (r.blur
                        || r.tip.is_some()
                        || r.clickable
                        || r.hover.is_some()
                        || r.wheel
                        || r.drag.is_some()
                        || !r.menu.is_empty()),
                cells,
                image: picture(&self.script_images, key, r.image_height),
                hidden: r.hidden,
                text: look(hovered == Some((i, 0)), &r.hover)
                    .and_then(|h| h.text.as_deref())
                    .unwrap_or(&r.text),
                separator: r.separator,
                todo: r.todo,
                color: color_of(
                    r.plugin,
                    &look(hovered == Some((i, 0)), &r.hover).and_then(|h| h.color.clone()),
                )
                .or(color_of(r.plugin, &r.color)),
                icon: r.icon.as_deref(),
                clickable: r.clickable,
                opens: r.opens,
                size: match r.size.as_deref() {
                    Some("small") => 0.86,
                    Some("large") => 1.3,
                    Some("xlarge") => 1.7,
                    Some("huge") => 2.4,
                    _ => 1.0,
                },
                bold: r.bold,
                parent: r.parent,
                container: r.container,
                key: r.key,
                style: r.style.as_ref(),
                check: r.plugin && r.todo.is_some(),
            })
            .collect();
        let chrome = self.chrome.clone();
        let bitmaps = self.bitmaps.clone();
        let hint = if script.quiet {
            pecofence_core::i18n::text("正在运行…")
        } else if script.rows.iter().any(|r| r.plugin) {
            ""
        } else {
            pecofence_core::i18n::text("脚本没有输出文字")
        };
        // The hover plates fade like an icon's: the row or button under the pointer in, the
        // others out.
        let now = Instant::now();
        let animate = self.motion.enabled();
        for at in hovered.into_iter().chain(pointed) {
            self.script_fades.set(animate, at, 1.0, now);
        }
        self.script_fades.release_unless(animate, now, |at| {
            hovered == Some(*at) || pointed == Some(*at)
        });
        // What fades: a row, its cells, and the pieces of its text that take a click (a link
        // answers the pointer), which count after the row behind its cells (`script_pair`).
        let fades = |r: &ScriptRowDraw<'_>, cell: usize| {
            let pieces = r.cells.len() + 1;
            cell < r.cells.len().max(1) || (pieces..pieces + r.spans.len()).contains(&cell)
        };
        let hover: Vec<((usize, usize), f32)> = rows
            .iter()
            .enumerate()
            .flat_map(|(row, r)| {
                let all = 0..r.cells.len() + 1 + r.spans.len();
                all.filter(move |cell| fades(r, *cell))
                    .map(move |cell| (row, cell))
            })
            .map(|at| (at, self.script_fades.value(&at, now)))
            .filter(|(_, a)| *a > 0.0)
            .collect();
        self.script_fades.prune(now, |&(row, cell)| {
            rows.get(row).is_some_and(|r| fades(r, cell))
        });
        let pressed = match self.pressed {
            Some(PressTarget::ScriptRow(t)) if self.press_inside => self.script_resolve(&t),
            _ => None,
        };
        let text_size = self.text_size;
        let width_dip = self.content_size_px().0 as f32 / scale;
        // A plugin's text box inside a container whose editor is open: at another width or
        // scale the box may stand elsewhere, so the editor closes (with its text).
        if let Some((row, _, _)) = (self.line_opened)
            .filter(|(_, w, s)| (w - width_dip).abs() > 0.01 || (s - scale).abs() > 0.001)
        {
            self.line_opened = None;
            self.queue.push(Command::PluginLineMoved {
                fence: self.active,
                row,
            });
        }
        // A fence too narrow for the footer's line shows the status without the script's name.
        let (footer, footer_form) =
            chrome.script_footer(&script.footer, &script.footer_short, width_dip);
        if footer_form != self.script_footer_form {
            tracing::debug!(
                fence = %self.active,
                width = width_dip.round(),
                form = footer_form,
                from = self.script_footer_form,
                "script footer: the form that fits the width"
            );
            self.script_footer_form = footer_form;
        }
        let mut drawn = None;
        let ok = self
            .content_panel
            .draw_ex(self.dpi, |session, _clip, wd, hd| {
                drawn = Some(chrome.draw_script(
                    session, &theme, scale, wd, hd, text_size, &rows, &hover, pressed, &bitmaps,
                    hint, &footer, &scroll,
                )?);
                Ok(())
            })?;
        self.note_draw_result(ok);
        // The frame clock goes on until the plates have faded.
        self.content_busy = self.script_fades.busy(now) || self.backing_fading(now);
        if self.content_busy {
            self.frames.request();
        }
        let Some(drawn) = drawn else {
            return Ok(None);
        };
        self.script_painted = drawn.painted;
        self.box_drawn = self.chrome.take_edit();
        self.box_follow();
        // The regions that scroll by themselves keep their place by their id: where each
        // stands now (held to its content) and whether that is its end.
        let rows = self.script.as_ref().map_or(&[][..], |s| &s.rows[..]);
        self.region_scroll = (drawn.regions.iter())
            .filter_map(|r| {
                let key = super::region_key(rows.get(r.row)?, r.row);
                Some((key, r.offset, r.offset[1] >= r.max[1] - 0.5))
            })
            .collect();
        self.script_regions = drawn.regions;
        self.script_scroll.band_top = drawn.band.top;
        self.script_scroll.band_h = drawn.band.height;
        self.script_scroll.content_h = drawn.band.content;
        self.script_scroll.row_step = drawn.row_step;
        self.script_scroll.rows_end = drawn.rows_end;
        // A new plugin fence's first rows: the fence asks for the height that shows them all
        // and 16 DIPs under the last of them. Only in a window of its own: a window with
        // other tabs has one size for all of them, and a plugin's wish does not change it.
        let alone = self.tabs.len() <= 1;
        if self.fit_first_rows && drawn.rows_end > 0.0 {
            self.fit_first_rows = false;
            let height = self.content_y + ((drawn.rows_end + 16.0) * self.scale()).ceil() as i32;
            tracing::info!(fence = %self.active, height, alone, "plugin fence: its first rows are drawn (alone: it asks for the height that shows them; else the window has other tabs and keeps its size)");
            if alone {
                self.queue
                    .push(Command::FirstRowsDrawn(self.active, height));
            }
        }
        // A message of PecoFence's own in a fence that is too short for it (the fence took
        // the height of its plugin's one row, and the plugin was taken down since): the
        // fence asks for the height that shows the message over its footer.
        if let Some(asked) = self.grow_to_rows {
            // (The band ends over the footer: the window is that much taller than the rows.)
            let need = drawn.rows_end + 16.0;
            let short = need - (drawn.band.top + drawn.band.height);
            let now = pecofence_platform::window::window_rect(self.hwnd);
            let height = now.bottom - now.top + (short * self.scale()).ceil() as i32;
            if alone && drawn.rows_end > 0.0 && short > 0.5 && height != asked {
                self.grow_to_rows = Some(height);
                self.queue
                    .push(Command::FirstRowsDrawn(self.active, height));
            }
        }
        // The wheel and a thumb let go rest on a line's top, as in a note.
        self.tool_line_tops = drawn.tops;
        Ok(Some((drawn.band, drawn.follow)))
    }

    /// 便签与待办: the note's lines in place of items.
    pub(super) fn redraw_note(&mut self) -> Result<()> {
        if self.note.is_none() {
            return Ok(());
        }
        // A dragged to-do changes places with the lines the pointer has passed.
        self.reorder_dragged_todo(Instant::now());
        // While the note is edited, the editor's text with its selection and caret; while a
        // to-do is dragged, the text with that line where it has got to.
        let marks = self.note_edit_marks();
        let Some(text) = self
            .note_edit
            .as_ref()
            .map(|e| e.text.clone())
            .or_else(|| self.note_shown())
        else {
            return Ok(());
        };
        let now = Instant::now();
        let moving = self.note_drag_draw(now);
        let lines = super::note_text::note_draw_lines(&text, marks.is_some());
        let scale = self.scale();
        let theme = self
            .material_foreground()
            .with_label_color(self.behavior.label_color.get());
        let chrome = self.chrome.clone();
        let hint =
            pecofence_core::i18n::text("单击这里写字。行首写 [ ] 的一行是待办，单击方框打勾。");
        let text_size = self.text_size;
        // Lines that do not fit scroll.
        let width_dip = self.content_size_px().0 as f32 / scale;
        let extent = chrome.note_extent(width_dip, text_size, &lines)?;
        let (scroll, scrollbar) = self.scroll_tool_text(extent);
        // The check box under the pointer, or the one held (while the pointer is on it).
        let hot = match self.pressed {
            Some(PressTarget::NoteBox(line)) => self.press_inside.then_some((line, true)),
            _ => self.note_box_hover.map(|line| (line, false)),
        };
        // The web address under the pointer, or the one held (while the pointer is on it).
        let link_hot = match self.pressed {
            Some(PressTarget::NoteLink(line, start)) => self.press_inside.then_some((line, start)),
            _ => self.note_link_hover,
        };
        let mut drawn = pecofence_render::fence_chrome::NoteDrawn::default();
        let ok = self
            .content_panel
            .draw_ex(self.dpi, |session, _clip, wd, hd| {
                let edit = marks.as_ref().map(|(selection, caret)| {
                    pecofence_render::fence_chrome::NoteEditDraw {
                        caret: *caret,
                        selection,
                    }
                });
                let drag = moving.as_ref().map(|(offsets, lifted)| {
                    pecofence_render::fence_chrome::NoteDragDraw {
                        offsets,
                        lifted: *lifted,
                    }
                });
                drawn = chrome.draw_note(
                    session,
                    &theme,
                    scale,
                    wd,
                    hd,
                    text_size,
                    &lines,
                    hint,
                    None,
                    scroll,
                    scrollbar,
                    edit.as_ref(),
                    hot,
                    link_hot,
                    drag.as_ref(),
                )?;
                Ok(())
            })?;
        self.note_draw_result(ok);
        // What a draw of the note costs (a long note is laid out for its height and again
        // for the drawing, at every blink of the caret too).
        tracing::debug!(
            fence = %self.active,
            lines = lines.len(),
            editing = marks.is_some(),
            ms = crate::share_log::millis(now.elapsed()),
            "note draw"
        );
        // The frame clock goes on while lines glide or the lifted line's plate fades.
        self.content_busy = self.note_lines_moving(now);
        if self.content_busy {
            self.frames.request();
        }
        self.note_boxes = drawn
            .boxes
            .into_iter()
            .map(|(line, r)| (line, [r.left, r.top, r.right, r.bottom]))
            .collect();
        self.note_links = drawn
            .links
            .into_iter()
            .map(|(line, start, r)| (line, start, [r.left, r.top, r.right, r.bottom]))
            .collect();
        Ok(())
    }

    /// 时钟与日期: the time and date in place of items.
    pub(super) fn redraw_clock(&mut self) -> Result<()> {
        let Some(seconds) = self.clock else {
            return Ok(());
        };
        let (time, date, short_date) = pecofence_platform::fileinfo::clock_texts(seconds);
        // For a clock too narrow for the time at its smallest size: the time without its
        // seconds, then without the AM / PM marker of a 12 hour format too.
        let time_short = if seconds {
            pecofence_platform::fileinfo::clock_texts(false).0
        } else {
            String::new()
        };
        let time_plain = pecofence_platform::fileinfo::clock_time_plain();
        let theme = self
            .material_foreground()
            .with_label_color(self.behavior.label_color.get());
        let chrome = self.chrome.clone();
        let mut sizes = self.clock_text;
        let mut area = (0.0, 0.0);
        let mut date_shown = self.clock_date;
        let mut date_text = String::new();
        let mut time_shown = self.clock_time;
        let ok = self
            .content_panel
            .draw_ex(self.dpi, |session, _clip, wd, hd| {
                area = (wd, hd);
                let shorter = [time_short.as_str(), time_plain.as_str()];
                let (time, which) = chrome.clock_time(wd, hd, &time, &shorter, &date);
                time_shown = which;
                let (shown, which) = chrome.clock_date(wd, hd, time, &date, &short_date);
                date_shown = which;
                date_text = shown.to_string();
                sizes = chrome.draw_clock(session, &theme, wd, hd, time, &date, shown)?;
                Ok(())
            })?;
        self.note_draw_result(ok);
        self.clock_text = sizes;
        if time_shown != self.clock_time {
            tracing::debug!(
                fence = %self.active,
                area_w = area.0.round(),
                time = time_shown,
                from = self.clock_time,
                "clock time: with its seconds while they fit the width"
            );
            self.clock_time = time_shown;
        }
        if date_shown != self.clock_date {
            tracing::debug!(
                fence = %self.active,
                area_w = area.0.round(),
                date_dip = sizes.1,
                date = date_shown,
                text = %date_text,
                from = self.clock_date,
                "clock date: the form that fits the width on one line"
            );
            self.clock_date = date_shown;
        }
        // Once per size the user ends up with: not on every step of a resize drag (the end of
        // the drag draws the clock again).
        if sizes != self.clock_text_logged && self.behavior.size_move.borrow().is_none() {
            tracing::info!(
                fence = %self.active,
                area_w = area.0.round(),
                area_h = area.1.round(),
                time_dip = sizes.0,
                date_dip = sizes.1,
                from_time_dip = self.clock_text_logged.0,
                from_date_dip = self.clock_text_logged.1,
                "clock text size"
            );
            self.clock_text_logged = sizes;
        }
        Ok(())
    }

    pub(super) fn redraw_content(&mut self) -> Result<()> {
        let drawn = self.draw_content();
        self.note_redraw(true, drawn)
    }

    fn draw_content(&mut self) -> Result<()> {
        // What the surface holds of the icons view, and whether this draw is a frame of a
        // scroll glide (`tick`): any other draw below starts from nothing.
        let shown = self.content_shown.take();
        let looks_shown = self.content_drawn.take();
        let scroll_frame = std::mem::take(&mut self.scroll_frame);
        self.sync_idle_fade(Instant::now());
        let picked = self.material_foreground();
        self.content_look.set(Some(picked.label_look()));
        // A plugin's theme is what the fence draws (the content is drawn again when that
        // changes): light text means `dark`.
        let light_text = picked.text_primary.r > 0.5;
        if let Some(web) = &self.web {
            web.set_theme(light_text);
            return self.redraw_web();
        }
        if self.script.is_some()
            && let Some(was) = self.light_text.replace(Some(light_text))
            && was != light_text
        {
            self.queue.push(Command::FenceInkChanged {
                fence: self.active,
                light_text,
            });
        }
        if self.note.is_some() {
            return self.redraw_note();
        }
        if self.clock.is_some() {
            return self.redraw_clock();
        }
        if self.script.is_some() {
            return self.redraw_script();
        }
        if self.row_metrics().is_some() {
            return self.redraw_rows();
        }
        let (cw, _) = self.content_size_px();
        let scale = self.scale();
        let width_dip = cw as f32 / scale;
        let layout = self.layout(width_dip);
        let ItemLayout::Grid(grid) = &layout else {
            return Ok(());
        };
        let view_h = self.scroll_view_h(&layout);
        // While the icons stand apart for a drag the content is as long as their layout.
        let preview = self.gap_layout(width_dip);
        let content = preview.as_ref().unwrap_or(&layout);
        let max_scroll = content.max_scroll(view_h);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
        // Drawn at a whole device pixel, also while a glide passes between two (at rest the
        // offset is one): a scroll frame can then move the picture it has and draw only the
        // rows that came in, and they meet the moved ones exactly.
        let scroll_px = (self.scroll_y * scale).round() as i32;
        let scroll = scroll_px as f32 / scale;
        // A fence that scrolls keeps the strip along its right edge for the thumb: no name
        // takes the wider box there and the plates end before the strip.
        let scrolls = max_scroll > 0.0;
        let label_w = grid.metrics.cell_w - 2.0 * label_inset(false);
        let wide_w = if scrolls {
            label_w
        } else {
            grid.metrics.cell_w - 2.0 * label_inset(true)
        };
        if scrolls != self.strip_kept {
            self.strip_kept = scrolls;
            tracing::debug!(
                fence = %self.fence_id,
                scrolls,
                max_scroll,
                label_w,
                wide_w,
                "scrollbar strip: names and plates {}",
                if scrolls { "end before it" } else { "use the whole cell" }
            );
        }
        // The rows in view plus one viewport above and below, and the same around where a
        // running glide ends (End, PageDown, a thumb drag, a Peek reveal).
        let target = self.scroll_target();
        let near = |y: f32, h: f32, at: f32| y + h > at - view_h && y < at + 2.0 * view_h;
        let count = self.items.len();
        // While the icons stand apart for a drag, one in view may come from a room's width
        // further up or down the list.
        let reach = self.gap.as_ref().map_or(0, |g| g.n + g.own.len());
        let rows_near = |at: f32| {
            let r = band_range(&layout, count, at - view_h, at + 2.0 * view_h);
            r.start.saturating_sub(reach)..(r.end + reach).min(count)
        };
        let (here, there) = (rows_near(scroll), rows_near(target));
        let draw_started = Instant::now();
        self.ensure_icons_and_labels(label_w, wide_w, [here, there], |i| {
            let c = grid.cell(i);
            // Not for a cell right of the content (a 「桌面」 with more icons than cells).
            c.x < width_dip && (reach > 0 || near(c.y, c.h, scroll) || near(c.y, c.h, target))
        });
        let labels_spent = draw_started.elapsed();

        let now = Instant::now();
        self.prune_content_motion(now);
        let empty_text_height = self.empty_text_height(now);
        self.sync_scrollbar_alpha();
        // Only the cells in the viewport are prepared (`draw_content` skips the others anyway);
        // an item gliding in from outside counts where it is drawn.
        let fit = self.desktop_fit_dip();
        let placed: Vec<(usize, f32, f32, f32)> = self
            .rows_drawn(&layout, scroll, view_h)
            .filter_map(|i| {
                let item = &self.items[i];
                let c = grid.cell(i);
                let (x, y, alpha) = match self.item_motion.get(&item.id) {
                    Some(m) => (m.x.value_at(now), m.y.value_at(now), m.alpha.value_at(now)),
                    None => {
                        let (x, y) = self.rest_origin(i, &c, preview.as_ref());
                        (x, y, 1.0)
                    }
                };
                let alpha = if self.in_gap(i) {
                    alpha * GAP_GHOST_ALPHA
                } else {
                    alpha
                };
                let y = y - scroll;
                // In view from top to bottom and, for the cells of a 「桌面」 with more icons
                // than its screen has cells, from left to right: the ones past the right edge
                // were all drawn (1,200 icons: 0.6 s a draw).
                // An icon of 「桌面」 at rest in a column past the screen's edge is left out, also
                // where a strip of that column is still on the screen; one on its way is drawn.
                let left_out = c.x + c.w > fit + 0.5 && (x - c.x).abs() < 0.5;
                (y + c.h >= 0.0 && y <= view_h && x < width_dip && !left_out)
                    .then_some((i, x, y, alpha))
            })
            .collect();
        // A frame of a scroll glide with nothing else going on: the picture of the last draw
        // moves by the pixels scrolled, and only the rows that came into view and the strip
        // of the scrollbar are drawn (`ScrollPart`). Drawing every icon and name in view
        // again took 2.5 ms a frame in a fence of 1280 x 760, 5.5 ms with Liquid Glass.
        let surface_px = self.content_panel.size_px();
        let view_h_px = (view_h * scale).round() as i32;
        let scrollbar = self.scrollbar_draw_in(content, view_h);
        let bar_thin = scrollbar
            .as_ref()
            .is_none_or(|b| b.parts <= 0.0 && b.width <= ScrollbarDraw::REST_WIDTH + 2.0);
        // Only without a graphics card: with one a frame of whole icons is cheap (0.7 ms, 1.3 ms
        // with Liquid Glass), and Windows kept one to three surface-sized buffers (9 to 26 MB
        // for a fence of 1920 x 1140 px) of the moved and partly drawn surface after a scroll.
        let part = shown
            .filter(|s| {
                scroll_frame
                    && self.behavior.software_rendering.get()
                    && scrolls
                    && s.generation == self.content_panel.generation()
                    && s.size_px == surface_px
                    && s.view_h_px == view_h_px
                    && (view_h * scale - view_h_px as f32).abs() < 0.01
                    && !self.device_lost
                    && self.item_motion.is_empty()
                    && self.leaving.is_empty()
                    && self.marquee.is_none()
                    && !self.ole_drag
                    && self.drop_item.is_none()
                    // A drop target's highlight and its border belong to the view, and the
                    // insertion line goes to the place under the pointer: moved with the
                    // picture, the border left a stripe per frame across the fence (the wheel
                    // under a held icon).
                    && self.drop_insert.is_none()
                    && !self.drop_hover
                    // The icons stand apart for a drag: they are not where the rows are.
                    && self.gap.is_none()
                    && (scroll_px - s.scroll_px).abs() < view_h_px
            })
            .map(|s| {
                ScrollPart::new(
                    scroll_px - s.scroll_px,
                    surface_px,
                    view_h_px,
                    scale,
                    s.bar_thin && bar_thin,
                )
            });
        // Two icons paint outside their cells: the selected one whose full name unfolds below
        // it, and the one with the keyboard's ring. While one of them is on the strip that
        // came in, or reaches into it, everything is drawn (the part of it that lies on the
        // moved picture would stay as it was).
        let outside = [
            self.anchor_index.filter(|a| self.selected.contains(a)),
            self.focus_index(),
        ];
        // How far below its cell a full name reaches: under a 32 px icon with one name line
        // that is more than the cell's height again (six lines), which was taken for it.
        let reach = super::desktop_layout::unfold_room_dip(&grid.metrics) + 4.0;
        let part = part.filter(|p| {
            !placed.iter().any(|&(i, _, y, _)| {
                outside.contains(&Some(i)) && {
                    let c = grid.cell(i);
                    p.strip.is_some_and(|s| {
                        (y + c.h + reach) * scale > s[1] as f32 && y * scale - 4.0 < s[3] as f32
                    })
                }
            })
        });
        let placed: Vec<(usize, f32, f32, f32)> = match &part {
            Some(p) => placed
                .into_iter()
                .filter(|&(i, x, y, _)| {
                    let c = grid.cell(i);
                    p.touches(x * scale, y * scale, c.w * scale, c.h * scale)
                })
                .collect(),
            None => placed,
        };
        let fit_started = Instant::now();
        self.fit_drawn(placed.iter().map(|&(i, ..)| i), label_w, wide_w);
        let labels_spent = labels_spent + fit_started.elapsed();
        let placed_count = placed.len();
        let alphas = self.item_alphas(now, placed.iter().map(|&(i, ..)| i));
        let dragging = self.ole_drag;
        let cut = self.cut.clone();
        let pressed = match self.pressed {
            Some(PressTarget::Item(i)) if self.press_inside => Some(i),
            _ => None,
        };
        let focused = self.focus_index();
        // The selected anchor item shows its full name (Windows desktop): only when the fitted
        // label had to be shortened, and never under an open rename edit.
        let unfold = self.anchor_index.filter(|&a| {
            a < self.items.len()
                && self.selected.contains(&a)
                && !dragging
                && self.renaming != Some(self.items[a].id)
        });
        let shortened = unfold.filter(|&i| {
            let it = &self.items[i];
            it.label.as_deref().unwrap_or(&it.name) != it.name
        });
        if let Some(i) = shortened {
            self.refresh_unfold_cache(i, label_w);
        }
        // 像桌面一样排列: a selected shortened name needs room below its cell in the shape.
        self.sync_desktop_shape(false);
        let full: Option<(&str, u32)> = shortened.and_then(|i| {
            let id = self.items[i].id;
            self.unfold_cache
                .as_ref()
                .filter(|c| c.id == id)
                .map(|c| (c.text.as_str(), c.lines))
        });
        let calm = self.calm_icons();
        let keys: Vec<_> = {
            let icons = self.icons.borrow();
            placed
                .iter()
                .map(|&(i, ..)| self.items[i].drawn_icon(&icons, calm))
                .collect()
        };
        // Removed items fade out beneath everything else (painted first).
        let mut cells: Vec<ItemCell<'_>> = self
            .leaving
            .iter()
            .map(|l| ItemCell {
                x: l.x,
                y: l.y - scroll,
                w: l.w,
                h: l.h,
                icon_key: &l.icon_key,
                icon: l.icon.as_deref(),
                label: &l.label,
                hover: 0.0,
                selection: 0.0,
                pressed: false,
                focused: false,
                dimmed: false,
                failed: l.failed,
                drop_target: 0.0,
                alpha: l.alpha.value_at(now),
                icon_alpha: 1.0,
                cloud: None,
                full_label: None,
                label_inset: label_inset(l.label_wide),
            })
            .collect();
        let drawn = placed.iter().zip(&keys).zip(&alphas);
        cells.extend(drawn.map(|((&(i, x, y, alpha), key), fade)| {
            let item = &self.items[i];
            let c = grid.cell(i);
            ItemCell {
                x,
                y,
                w: c.w,
                h: c.h,
                icon_key: &key.0,
                icon: key.1.as_deref(),
                // The name under an open rename box is not drawn: the box holds it.
                label: if self.renaming == Some(item.id) {
                    ""
                } else {
                    item.label.as_deref().unwrap_or(&item.name)
                },
                hover: fade.0,
                selection: fade.1,
                pressed: pressed == Some(i) && !dragging,
                focused: focused == Some(i),
                dimmed: cut.contains(&item.id),
                failed: item.icon_failed,
                drop_target: fade.2,
                alpha: alpha * fade.3,
                icon_alpha: item.icon_fade.map_or(1.0, |t| t.value_at(now)),
                cloud: item.cloud,
                full_label: if unfold == Some(i) { full } else { None },
                label_inset: label_inset(item.label_wide),
            }
        }));
        let group_headers = group_header_draws(&layout, scroll, 0.0);
        let spill = self.spill_mark();
        let content = ContentDraw {
            items: &cells,
            group_headers: &group_headers,
            icon_size: self.icon_size as f32 * self.zoom_icon,
            label_lines: self.label_lines,
            line_h: grid.metrics.line_h,
            icon_top: grid.metrics.icon_top,
            label_gap: grid.metrics.label_gap,
            scrollbar,
            empty_text: self.empty_text_draw(now),
            empty_text_height,
            empty_action: self.empty_action_draw(),
            drop_highlight: self.drop_wash.value_at(now),
            marquee: self.marquee_rect_dip(),
            insert_caret: self.insert_caret_dip(0.0),
            insert_caret_alpha: self.caret_alpha.value_at(now),
            selection_inactive: self.selection_inactive_now(now),
            items_bottom: view_h,
            plates_right: plates_right(width_dip, scrolls),
            corner_mark: spill.as_ref().map(|(text, rect)| CornerMark {
                text,
                rect: *rect,
                hover: self.spill_hover,
            }),
            // And with a graphics card: there a name as text is cheap (a scroll frame of 0.6 ms
            // without the pictures), and their pages were graphics memory that the idle trim
            // did not give back.
            names_as_text: !self.item_motion.is_empty() || !self.behavior.software_rendering.get(),
        };
        let theme = self
            .material_foreground()
            .with_label_color(self.behavior.label_color.get());
        let chrome = self.chrome.clone();
        let bitmaps = self.bitmaps.clone();
        let draw = |session: &pecofence_render::DrawingSession<'_>,
                    clip: &pecofence_render::Clip<'_>,
                    wd: f32,
                    hd: f32| {
            chrome.draw_content(
                session,
                Some(clip),
                &theme,
                scale,
                &mut bitmaps.borrow_mut(),
                wd,
                hd,
                &content,
            )
        };
        // What this frame draws: the rows a scroll brought in (`part`), or, with every cell in
        // view at hand, only the cells that look different from the last draw with what stands
        // around them (`pieces`), or everything. One icon more in a selection drew the whole
        // surface, which for 「桌面」 arranged like the desktop is the size of the screen
        // (stress round marquee-08).
        let line_h = grid.metrics.line_h;
        let margin = pecofence_render::fence_chrome::cell_ink_margin(&theme);
        let looks = part.is_none().then(|| ContentDrawn {
            shared: ContentDraw {
                scrollbar: None,
                ..content
            }
            .shared_signature(
                scale,
                surface_px.0 as f32,
                surface_px.1 as f32,
                chrome.label_font_signature(),
            ),
            theme,
            bar: content.scrollbar,
            cells: (cells.iter())
                .map(|c| (c.ink(line_h, margin), c.signature()))
                .collect(),
        });
        let (pieces, all_why) = match &looks {
            None => (None, ""),
            Some(looks) => {
                match self.content_parts(shown, looks_shown.as_ref(), looks, scale, surface_px) {
                    Ok(pieces) => (Some(pieces), ""),
                    Err(why) => (None, why),
                }
            }
        };
        let panel = &self.content_panel;
        let mut moving = Duration::ZERO;
        let ok = match (&part, &pieces) {
            (Some(p), _) => {
                let mut ok = true;
                if let Some(strip) = p.strip {
                    let began = Instant::now();
                    ok = panel.scroll(p.moved, -p.dy)?;
                    moving = began.elapsed();
                    ok = ok && panel.draw_part(self.dpi, strip, draw)?;
                }
                ok && panel.draw_part(self.dpi, p.bar, draw)?
            }
            (None, Some(pieces)) => {
                let mut ok = true;
                for piece in pieces {
                    let [l, t, r, b] = piece.map(|v| v as f32 / scale);
                    let inside: Vec<ItemCell<'_>> = (cells.iter())
                        .filter(|c| {
                            let ink = c.ink(line_h, margin);
                            ink[0] < r && l < ink[2] && ink[1] < b && t < ink[3]
                        })
                        .copied()
                        .collect();
                    let content = ContentDraw {
                        items: &inside,
                        ..content
                    };
                    ok = panel.draw_part(self.dpi, *piece, |session, clip, wd, hd| {
                        chrome.draw_content(
                            session,
                            Some(clip),
                            &theme,
                            scale,
                            &mut bitmaps.borrow_mut(),
                            wd,
                            hd,
                            &content,
                        )
                    })?;
                    if !ok {
                        break;
                    }
                }
                ok
            }
            (None, None) => panel.draw_ex(self.dpi, draw)?,
        };
        let piece_count = pieces.as_ref().map_or(0, Vec::len);
        self.content_drawn = looks.filter(|_| ok);
        self.note_draw_result(ok);
        self.content_shown = ok.then_some(ContentShown {
            generation: self.content_panel.generation(),
            size_px: surface_px,
            view_h_px,
            scroll_px,
            bar_thin,
        });
        self.note_content_fades(now);
        let how = match (&part, piece_count) {
            (Some(_), _) => "scrolled",
            (None, 0) => "all",
            (None, _) => "cells",
        };
        self.log_content_draw(
            draw_started,
            labels_spent,
            placed_count,
            how,
            moving,
            piece_count,
            all_why,
        );
        self.arm_fit_ahead();
        Ok(())
    }

    /// The parts of the content surface (pixel rectangles) that show something else than at
    /// the last draw, when only cells changed and they are few; else why the whole surface
    /// is drawn. `shown` and `last`: what `redraw_content` kept of the last draw.
    fn content_parts(
        &self,
        shown: Option<ContentShown>,
        last: Option<&ContentDrawn>,
        now: &ContentDrawn,
        scale: f32,
        (width, height): (i32, i32),
    ) -> std::result::Result<Vec<[i32; 4]>, &'static str> {
        /// More parts than this, more than a quarter of the cells (two cells always may: the
        /// pointer going from one icon to the next changes two, also in a 「桌面」 with a few
        /// icons on a surface as large as the screen) or more than half of the surface: one
        /// whole draw is cheaper. Each part is a draw of its own for Windows: three icons
        /// gliding over a wide 「桌面」 in ten parts took 4 to 9 ms a frame where the whole
        /// took 2 ms, and the frames came late (owner-frames-A).
        const MAX_PARTS: usize = 4;
        const MAX_CHANGED: usize = 48;
        // Another view or tool drew the surface since: `redraw_content` took what was kept.
        let Some(shown) = shown else {
            return Err("first draw of this view");
        };
        if shown.generation != self.content_panel.generation()
            || shown.size_px != (width, height)
            || self.device_lost
        {
            return Err("new surface");
        }
        let Some(last) = last else {
            return Err("after a scroll frame");
        };
        if last.shared != now.shared || last.theme != now.theme {
            return Err("something all cells share changed");
        }
        if last.cells.len() != now.cells.len() {
            return Err("other cells");
        }
        let mut parts: Vec<[i32; 4]> = Vec::new();
        // The scrollbar alone changed (wider under the pointer, narrower again, a fade): its
        // strip at its widest is a part. Every frame of that drew all icons in view.
        if last.bar != now.bar {
            parts.push(ScrollPart::new(0, (width, height), height, scale, false).bar);
        }
        let mut changed = 0;
        for (was, is) in last.cells.iter().zip(&now.cells) {
            if was == is {
                continue;
            }
            changed += 1;
            if changed > MAX_CHANGED || changed > (now.cells.len() / 4).max(2) {
                return Err("many cells changed");
            }
            for ink in [was.0, is.0] {
                let part = [
                    ((ink[0] * scale).floor() as i32).max(0),
                    ((ink[1] * scale).floor() as i32).max(0),
                    ((ink[2] * scale).ceil() as i32).min(width),
                    ((ink[3] * scale).ceil() as i32).min(height),
                ];
                if part[0] < part[2] && part[1] < part[3] {
                    parts.push(part);
                }
            }
        }
        // Changed cells stand side by side along the edge of a growing rectangle: their
        // union, not the rectangle around them all.
        let parts = disjoint(&parts);
        let area: i64 = (parts.iter())
            .map(|p| (p[2] - p[0]) as i64 * (p[3] - p[1]) as i64)
            .sum();
        // Nothing looks different: the draw was asked for by name (a new fence, a setting),
        // and what it is for may be something no cell's number tells. Everything is drawn.
        if parts.is_empty() {
            return Err("nothing changed");
        }
        if parts.len() > MAX_PARTS || area * 2 > width as i64 * height as i64 {
            return Err("large parts");
        }
        Ok(parts)
    }

    /// One line per content draw: how many items the fence has, how many were drawn, and
    /// what the time went to (`labels`: icon requests and fitted names; the rest: the
    /// per-item states and the drawing). `part`: `all` of the surface, `scrolled` (the
    /// picture moved and only the rows that came in and the scrollbar's strip were drawn) or
    /// `cells` (only the `pieces` around the cells whose look changed). `moving`: of the
    /// rest, what moving the picture took. `all_why`: why everything was drawn.
    fn log_content_draw(
        &self,
        started: Instant,
        labels: Duration,
        drawn: usize,
        part: &str,
        moving: Duration,
        pieces: usize,
        all_why: &str,
    ) {
        let ms = |d: Duration| (d.as_secs_f64() * 100_000.0).round() / 100.0;
        let spent = started.elapsed();
        tracing::debug!(
            fence = %self.active,
            items = self.items.len(),
            drawn,
            scroll = self.scroll_y.round(),
            ms = ms(spent),
            labels_ms = ms(labels),
            draw_ms = ms(spent.saturating_sub(labels)),
            part,
            move_ms = ms(moving),
            pieces,
            all_why,
            "content draw"
        );
    }

    /// List / Details: rows below an optional fixed header.
    pub(super) fn redraw_rows(&mut self) -> Result<()> {
        let Some(metrics) = self.row_metrics() else {
            return Ok(());
        };
        let (cw, _) = self.content_size_px();
        let scale = self.scale();
        let width_dip = cw as f32 / scale;
        let layout = self.layout(width_dip);
        let view_h = self.scroll_view_h(&layout);
        // While the rows stand apart for a drag the content is as long as their layout.
        let preview = self.gap_layout(width_dip);
        let content = preview.as_ref().unwrap_or(&layout);
        let max_scroll = content.max_scroll(view_h);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
        let scrolls = max_scroll > 0.0;
        if scrolls != self.strip_kept {
            self.strip_kept = scrolls;
            tracing::debug!(
                fence = %self.fence_id,
                scrolls,
                max_scroll,
                "scrollbar strip: columns and plates {}",
                if scrolls { "end before it" } else { "use the whole width" }
            );
        }
        let cols = self.columns_at(width_dip, scrolls);
        let text_w = (cols.name_w - metrics.icon - 8.0 - 4.0).max(20.0);
        let scroll = self.scroll_y;
        // The rows in view plus one viewport above and below, and the same around where a
        // running glide ends (as in `redraw_content`).
        let target = self.scroll_target();
        let near = |y: f32, h: f32, at: f32| y + h > at - view_h && y < at + 2.0 * view_h;
        let count = self.items.len();
        // While the icons stand apart for a drag, one in view may come from a room's width
        // further up or down the list.
        let reach = self.gap.as_ref().map_or(0, |g| g.n + g.own.len());
        let rows_near = |at: f32| {
            let r = band_range(&layout, count, at - view_h, at + 2.0 * view_h);
            r.start.saturating_sub(reach)..(r.end + reach).min(count)
        };
        let (here, there) = (rows_near(scroll), rows_near(target));
        let draw_started = Instant::now();
        self.ensure_icons_and_labels(text_w, text_w, [here, there], |i| {
            let c = layout.cell(i);
            reach > 0 || near(c.y, c.h, scroll) || near(c.y, c.h, target)
        });
        let labels_spent = draw_started.elapsed();

        let now = Instant::now();
        self.prune_content_motion(now);
        let empty_text_height = self.empty_text_height(now);
        self.sync_scrollbar_alpha();
        // Only the rows in the viewport are prepared (`draw_rows` skips the others anyway); a
        // row gliding in from outside counts where it is drawn.
        let placed: Vec<(usize, f32, f32)> = self
            .rows_drawn(&layout, scroll, view_h)
            .filter_map(|i| {
                let item = &self.items[i];
                let c = layout.cell(i);
                let (y, alpha) = match self.item_motion.get(&item.id) {
                    Some(m) => (m.y.value_at(now), m.alpha.value_at(now)),
                    None => (self.rest_origin(i, &c, preview.as_ref()).1, 1.0),
                };
                let alpha = if self.in_gap(i) {
                    alpha * GAP_GHOST_ALPHA
                } else {
                    alpha
                };
                let y = y - scroll + metrics.header_h;
                (y + c.h > metrics.header_h && y <= metrics.header_h + view_h)
                    .then_some((i, y, alpha))
            })
            .collect();
        let fit_started = Instant::now();
        self.fit_drawn(placed.iter().map(|&(i, ..)| i), text_w, text_w);
        let labels_spent = labels_spent + fit_started.elapsed();
        let placed_count = placed.len();
        let alphas = self.item_alphas(now, placed.iter().map(|&(i, ..)| i));
        let dragging = self.ole_drag;
        let cut = self.cut.clone();
        let pressed_item = match self.pressed {
            Some(PressTarget::Item(i)) if self.press_inside => Some(i),
            _ => None,
        };
        let header_pressed = match self.pressed {
            Some(PressTarget::Header(c)) if self.press_inside => Some(header_column(c)),
            _ => None,
        };
        let focused = self.focus_index();
        // Header cell hover fades (Details only).
        let header_alphas: Vec<(HeaderColumn, f32)> = if metrics.header_h > 0.0 {
            let animate = self.motion.enabled();
            let hovered = self.header_hover.map(header_column);
            let shown = [
                Some(HeaderColumn::Name),
                cols.date.map(|_| HeaderColumn::Date),
                cols.type_.map(|_| HeaderColumn::Type),
                cols.size.map(|_| HeaderColumn::Size),
            ];
            for c in shown.into_iter().flatten() {
                self.header_fades
                    .set(animate, c, (hovered == Some(c)) as u8 as f32, now);
            }
            let out = shown
                .into_iter()
                .flatten()
                .map(|c| (c, self.header_fades.value(&c, now)))
                .collect();
            self.header_fades.prune(now, |_| true);
            out
        } else {
            self.header_fades.clear();
            Vec::new()
        };
        let calm = self.calm_icons();
        let keys: Vec<_> = {
            let icons = self.icons.borrow();
            placed
                .iter()
                .map(|&(i, ..)| self.items[i].drawn_icon(&icons, calm))
                .collect()
        };
        // Removed rows fade out beneath everything else (painted first).
        let mut rows: Vec<RowCell<'_>> = self
            .leaving
            .iter()
            .map(|l| RowCell {
                y: l.y - scroll + metrics.header_h,
                h: l.h,
                icon_key: &l.icon_key,
                icon: l.icon.as_deref(),
                name: &l.label,
                date: &l.date,
                type_name: &l.type_,
                size: &l.size,
                hover: 0.0,
                selection: 0.0,
                pressed: false,
                focused: false,
                dimmed: false,
                failed: l.failed,
                drop_target: 0.0,
                alpha: l.alpha.value_at(now),
                icon_alpha: 1.0,
                cloud: None,
            })
            .collect();
        let drawn = placed.iter().zip(&keys).zip(&alphas);
        rows.extend(drawn.map(|((&(i, y, alpha), key), fade)| {
            let item = &self.items[i];
            let c = layout.cell(i);
            RowCell {
                y,
                h: c.h,
                icon_key: &key.0,
                icon: key.1.as_deref(),
                name: item.label.as_deref().unwrap_or(&item.name),
                date: item.date_label.as_deref().unwrap_or(""),
                type_name: item.type_label.as_deref().unwrap_or(""),
                size: item.size_label.as_deref().unwrap_or(""),
                hover: fade.0,
                selection: fade.1,
                pressed: pressed_item == Some(i) && !dragging,
                focused: focused == Some(i),
                dimmed: cut.contains(&item.id),
                failed: item.icon_failed,
                drop_target: fade.2,
                alpha: alpha * fade.3,
                icon_alpha: item.icon_fade.map_or(1.0, |t| t.value_at(now)),
                cloud: item.cloud,
            }
        }));
        let group_headers = group_header_draws(&layout, scroll, metrics.header_h);
        let scrollbar = self.scrollbar_draw_in(content, view_h);
        let empty_text = self.empty_text_draw(now);
        let marquee = self.marquee_rect_dip().map(|m| Rect {
            left: m.left,
            top: m.top + metrics.header_h,
            right: m.right,
            bottom: m.bottom + metrics.header_h,
        });
        let draw = RowsDraw {
            rows: &rows,
            group_headers: &group_headers,
            columns: RowColumns {
                name_x: cols.name_x,
                name_w: cols.name_w,
                date: cols.date,
                type_: cols.type_,
                size: cols.size,
            },
            icon_size: metrics.icon,
            header_h: metrics.header_h,
            sort_column: sort_column(self.sort),
            // The chevron points down with the largest value on top, as File Explorer's.
            sort_descending: self.sort.descending(self.sort_reverse),
            header_hover: &header_alphas,
            header_pressed,
            scrollbar,
            empty_text,
            empty_text_height,
            empty_action: self.empty_action_draw(),
            drop_highlight: self.drop_wash.value_at(now),
            marquee,
            insert_caret: self.insert_caret_dip(metrics.header_h),
            insert_caret_alpha: self.caret_alpha.value_at(now),
            selection_inactive: self.selection_inactive_now(now),
            origin_x: self.content_x as f32 / self.scale(),
            origin_y: self.content_y as f32 / self.scale(),
            rows_bottom: metrics.header_h + view_h,
            plates_right: plates_right(width_dip, scrolls),
        };
        let label_color = self.behavior.label_color.get();
        let theme = self.material_foreground().with_label_color(label_color);
        let chrome = self.chrome.clone();
        let bitmaps = self.bitmaps.clone();
        let wallpaper = self.backdrops.for_mode(self.backdrop_mode()).clone();
        // The glass is sampled under each text only to pick its ink: a fixed name colour skips it.
        let backdrop = if self.theme.liquid_glass
            && !wallpaper.is_empty()
            && label_color == pecofence_core::LabelColor::Auto
        {
            let r = self.backdrop_rect.unwrap_or_else(|| {
                let r = window::window_rect(self.hwnd);
                (r.left, r.top, r.right - r.left, r.bottom - r.top)
            });
            Some(Backdrop::GpuGlass {
                material: &self.gpu_glass,
                wallpaper: &wallpaper,
                rect: [r.0, r.1, r.2, r.3],
                scale,
                live: self.live_glass(),
            })
        } else {
            None
        };
        let opacity = self.material_opacity();
        let ok = self
            .content_panel
            .draw_ex(self.dpi, |session, clip, wd, hd| {
                chrome.draw_rows(
                    session,
                    Some(clip),
                    &theme,
                    scale,
                    &mut bitmaps.borrow_mut(),
                    wd,
                    hd,
                    &draw,
                    backdrop.as_ref().map(|b| (b, opacity, self.style.tint)),
                )
            })?;
        self.note_draw_result(ok);
        self.note_content_fades(now);
        self.log_content_draw(
            draw_started,
            labels_spent,
            placed_count,
            "all",
            Duration::ZERO,
            0,
            "rows",
        );
        self.arm_fit_ahead();
        Ok(())
    }
}

/// The picture of a script or plugin row by its cache key, when it is decoded: drawn `height`
/// DIPs tall (0: as the drawing's step asks).
fn picture<'a>(
    images: &'a [(String, Option<Image>)],
    key: &'a Option<String>,
    height: f32,
) -> Option<pecofence_render::fence_chrome::ScriptImageDraw<'a>> {
    let key = key.as_deref()?;
    let (_, image) = images.iter().find(|(k, _)| k == key)?;
    Some(pecofence_render::fence_chrome::ScriptImageDraw {
        key,
        image: image.as_ref()?,
        height,
    })
}

/// Localised caption of a "按时间分组" section (literal keys keep `check-locales.py` honest).
pub(super) fn bucket_caption(bucket: DateBucket) -> &'static str {
    match bucket {
        DateBucket::Today => pecofence_core::i18n::text("今天"),
        DateBucket::Yesterday => pecofence_core::i18n::text("昨天"),
        DateBucket::ThisWeek => pecofence_core::i18n::text("本周"),
        DateBucket::ThisMonth => pecofence_core::i18n::text("本月"),
        DateBucket::Earlier => pecofence_core::i18n::text("更早"),
    }
}

/// Section headers of `layout` in surface DIPs: scrolled by `scroll` and, for rows, pushed
/// below the fixed column header by `header_h` (the same offset the row cells get). Headers
/// are static: item motion glides the items, the bands stay where the new layout puts them.
pub(super) fn group_header_draws(
    layout: &ItemLayout,
    scroll: f32,
    header_h: f32,
) -> Vec<GroupHeaderDraw<'static>> {
    layout
        .headers()
        .into_iter()
        .map(|h| GroupHeaderDraw {
            y: h.rect.y - scroll + header_h,
            h: h.rect.h,
            text: bucket_caption(h.bucket),
        })
        .collect()
}

/// A picture of a script or plugin row whose file is at most this big is decoded in the draw
/// (an icon took 0.4 to 0.6 ms on a test box); a bigger one on a worker thread before its
/// rows are shown (`FenceViewState::prepare_script_pictures`).
const IN_DRAW_BYTES: u64 = 64 * 1024;

/// What is known of a row's picture before it is decoded.
struct ScriptPicture {
    /// The path, the file's time and size, the size it is decoded to and whether blurred.
    key: String,
    /// The side it is decoded to at most, in pixels.
    bound: u32,
    file_bytes: u64,
    /// `shell::drive_kind` of the path.
    place: &'static str,
}

impl ScriptPicture {
    fn of(path: &str, height_dip: f32, scale: f32, blur: bool) -> Self {
        let bound = ((height_dip * scale).ceil() as u32 * 2).clamp(64, 1024);
        let place = pecofence_platform::shell::drive_kind(std::path::Path::new(path));
        let mut picture = Self {
            key: String::new(),
            bound,
            file_bytes: 0,
            place,
        };
        let stamp = if picture.network() {
            None
        } else {
            std::fs::metadata(path).ok()
        }
        .and_then(|m| Some((m.modified().ok()?, m.len())))
        .and_then(|(t, len)| Some((t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs(), len)))
        .unwrap_or_default();
        picture.file_bytes = stamp.1;
        picture.key = format!("scriptimg:{path}|{}|{}|{bound}|{blur}", stamp.0, stamp.1);
        picture
    }

    /// A picture comes from this computer's own disks: a share or a mapped network drive is
    /// not even asked whether the file is there (that already signs in to the server, with
    /// no click, and the fence would wait for a slow one at every draw).
    fn network(&self) -> bool {
        !matches!(self.place, "fixed" | "removable" | "ramdisk")
    }

    /// A plugin's picture of more than 20 MB is not read.
    fn too_big(&self, plugin: bool) -> bool {
        plugin && self.file_bytes > pecofence_plugin_host::view::MAX_IMAGE_BYTES
    }
}

/// The pictures a worker thread makes of one file at one size: their keys, and whether each
/// is the blurred form.
#[derive(Clone)]
struct PictureJob {
    path: String,
    bound: u32,
    plugin: bool,
    file_bytes: u64,
    keys: Vec<(String, bool)>,
}

/// Decodes a row's picture, on the UI thread in a draw or on a worker thread.
fn decode_script_picture(path: &str, bound: u32, plugin: bool) -> Option<Image> {
    let file = std::path::Path::new(path);
    let decoded = if plugin {
        pecofence_platform::wallpaper::decode_scaled_within(
            file,
            bound,
            bound,
            pecofence_plugin_host::view::MAX_IMAGE_SIDE,
        )
    } else {
        pecofence_platform::wallpaper::decode_scaled(file, bound, bound)
    };
    decoded
        .map(|d| Image {
            width: d.width,
            height: d.height,
            bgra: d.bgra,
        })
        .map_err(|e| tracing::warn!(error = %e, path, plugin, "script fence picture not decoded (a plugin's: past 4096 pixels on a side, or not a picture)"))
        .ok()
}

#[cfg(test)]
mod unreadable_pane_tests {
    use super::unreadable_pane_alpha;
    use pecofence_render::{Theme, ThemeMode};

    fn luminance(rgb: [f32; 3]) -> f32 {
        let linear = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    }

    /// The nine 色调 presets (`TINT_PALETTE` in app/fence_options.rs), 红 to 灰.
    const TINTS: [[u8; 3]; 9] = [
        [0xE7, 0x48, 0x56],
        [0xF7, 0x63, 0x0C],
        [0xFF, 0xB9, 0x00],
        [0x10, 0x89, 0x3E],
        [0x00, 0xB7, 0xC3],
        [0x00, 0x78, 0xD4],
        [0x87, 0x64, 0xB8],
        [0xE3, 0x00, 0x8C],
        [0x7A, 0x75, 0x74],
    ];

    /// The pane lets the wallpaper through and nobody knows what that wallpaper shows: the
    /// names still read (4.5 to 1) over the worst one, black under the light pane with its
    /// dark names and white under the dark pane with its light names, at every opacity,
    /// without a 色调 and with each preset. Composed as `fence_chrome::draw_plate` draws it:
    /// the pane at its alpha, the glass layer at the same share, the tint wash at 22 %.
    #[test]
    fn names_read_on_the_pane_over_any_wallpaper() {
        assert_eq!(unreadable_pane_alpha(1.0, false), 0.78);
        assert!((unreadable_pane_alpha(0.55, false) - 0.654).abs() < 0.001);
        let tints = TINTS.map(|t| Some(t.map(|c| c as f32 / 255.0)));
        for (mode, behind) in [(ThemeMode::Light, 0.0), (ThemeMode::Dark, 1.0)] {
            let theme = Theme::for_mode(mode).with_liquid_glass();
            let (pane, layer, ink) = (theme.solid_fill, theme.glass_layer_fill, theme.text_primary);
            for tint in std::iter::once(None).chain(tints) {
                for opacity in [0.1, 0.55, 0.8, 1.0] {
                    let dark_tinted = tint.is_some() && mode == ThemeMode::Dark;
                    let alpha = unreadable_pane_alpha(opacity, dark_tinted);
                    let mut shown =
                        [pane.r, pane.g, pane.b].map(|c| alpha * c + (1.0 - alpha) * behind);
                    for (s, l) in shown.iter_mut().zip([layer.r, layer.g, layer.b]) {
                        *s += (l - *s) * layer.a * alpha;
                    }
                    if let Some(t) = tint {
                        for (s, t) in shown.iter_mut().zip(t) {
                            *s += (t - *s) * 0.22;
                        }
                    }
                    let (x, y) = (luminance(shown), luminance([ink.r, ink.g, ink.b]));
                    let contrast = (x.max(y) + 0.05) / (x.min(y) + 0.05);
                    assert!(
                        contrast >= 4.5,
                        "{mode:?}, tint {tint:?} at {opacity}: {contrast:.2} to 1"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod scroll_part_tests {
    use super::ScrollPart;

    #[test]
    fn the_strip_is_what_came_into_view() {
        // 1280 x 760 px surface, the rows show in the upper 720 px, 100 %.
        let down = ScrollPart::new(96, (1280, 760), 720, 1.0, true);
        assert_eq!(down.moved, [0, 0, 1280, 720]);
        assert_eq!(down.strip, Some([0, 624, 1280, 720]));
        let up = ScrollPart::new(-40, (1280, 760), 720, 1.0, true);
        assert_eq!(up.strip, Some([0, 0, 1280, 40]));
        // The same pixel: nothing moves, only the scrollbar's strip is drawn.
        assert_eq!(ScrollPart::new(0, (1280, 760), 720, 1.0, true).strip, None);
    }

    #[test]
    fn the_bar_strip_is_wider_for_the_widened_thumb() {
        let thin = ScrollPart::new(10, (1280, 760), 760, 1.5, true);
        assert_eq!(thin.bar, [1268, 0, 1280, 760]);
        let wide = ScrollPart::new(10, (1280, 760), 760, 1.5, false);
        assert_eq!(wide.bar, [1256, 0, 1280, 760]);
    }

    #[test]
    fn cells_on_the_strip_or_under_the_bar_are_drawn() {
        let p = ScrollPart::new(96, (1280, 760), 720, 1.0, false);
        // A row that came in at the bottom, a row above it, the last column under the wide bar.
        assert!(p.touches(0.0, 640.0, 80.0, 96.0));
        assert!(!p.touches(0.0, 500.0, 80.0, 96.0));
        assert!(p.touches(1190.0, 100.0, 80.0, 96.0));
        let thin = ScrollPart::new(96, (1280, 760), 720, 1.0, true);
        assert!(!thin.touches(1190.0, 100.0, 80.0, 96.0));
    }
}

#[cfg(test)]
mod parts_tests {
    use super::disjoint;

    #[test]
    fn overlapping_rects_become_their_union_in_pieces_that_do_not_overlap() {
        // A column of two cells and a row of two cells that meet in a corner, as along the
        // edge of a growing rectangle: an L, not the square around it.
        let rects = [
            [0, 0, 100, 100],
            [0, 90, 100, 200],
            [90, 100, 200, 200],
            [0, 0, 100, 100],
        ];
        let parts = disjoint(&rects);
        assert_eq!(parts, vec![[0, 0, 100, 100], [0, 100, 200, 200]]);
        let area: i32 = parts.iter().map(|p| (p[2] - p[0]) * (p[3] - p[1])).sum();
        assert_eq!(area, 100 * 100 + 200 * 100);
        // Two rects apart stay two.
        assert_eq!(
            disjoint(&[[0, 0, 10, 10], [20, 0, 30, 10]]),
            vec![[0, 0, 10, 10], [20, 0, 30, 10]]
        );
        assert!(disjoint(&[]).is_empty());
    }
}
