//! Fluent motion: the one place that knows durations, curves and how to animate.
//!
//! Two engines, picked by *where* the animated value lives:
//!
//! 1. **Compositor animations** ([`Motion`]) for properties of a [`Visual`] — `Opacity`,
//!    `Offset`, `Size`, `Scale`, clips. These are `Windows.UI.Composition` key-frame /
//!    implicit animations and run on DWM's compositor thread at display refresh, with zero
//!    work in this process once started. This is how WinUI / Explorer move things. The
//!    `windows-composition` wrapper exposes only part of that API, so this module reaches the
//!    rest through the generated [`crate::comp`] bindings (via the vendored `as_raw()`).
//! 2. **Client tweens** ([`Tween`]) for values that are rasterised *inside* a Direct2D
//!    surface — a hover highlight's alpha, the scroll offset of a list. The app redraws the
//!    surface each frame while a tween runs, ticked by the compositor clock
//!    (`pecofence_platform::frameclock`). Easing math comes from the `bezier_easing` crate
//!    (a port of gre/bezier-easing, the CSS `cubic-bezier()` solver).
//!
//! Both honour the user's "animation effects" switch: with animations off, [`Motion`] sets the
//! final value directly and [`Motion::tween`] returns a finished tween.
//!
//! Constants follow the Windows 11 motion guidance (Fluent "timing and easing" and the WinUI
//! `Common_themeresources` tokens): 83 / 167 / 250 / 333 ms, decelerate `(0,0,0,1)`,
//! accelerate `(1,0,1,1)`, point-to-point `(0.55,0.55,0,1)`, collapse `(1,1,0,1)`.

use crate::comp;
use crate::stack::RenderStack;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};
use windows_composition::Visual;
use windows_core::{HSTRING, Interface, Result};
use windows_numerics::{Vector2, Vector3};
use windows_time::TimeSpan;

/// `ControlFasterAnimationDuration`: fades (hover in/out, tooltip, scrollbar opacity).
pub const FASTER: Duration = Duration::from_millis(83);
/// Where a fade-in that answers the pointer, a click or a key starts, so that its first frame
/// already shows the answer: from 0 the first frame showed nothing, and a hover fill, a
/// selection, a tab's new page or a filtered list came one frame late.
pub const FADE_IN_FIRST: f32 = 0.2;
/// `ControlFastAnimationDuration`: small moves, exits, collapse, scrollbar expand/contract.
pub const FAST: Duration = Duration::from_millis(167);
/// `ControlNormalAnimationDuration`: medium moves, entrances.
pub const NORMAL: Duration = Duration::from_millis(250);
/// Large entrances / expand (WinUI Expander opens in 333 ms).
pub const SLOW: Duration = Duration::from_millis(333);

/// Fluent easing curves. Each maps to a CSS-style `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Curve {
    Linear,
    /// Fast-out slow-in `(0,0,0,1)`: entrances, things arriving under the pointer.
    Decelerate,
    /// Slow-out fast-in `(1,0,1,1)`: exits, dismissals.
    Accelerate,
    /// `(0.55,0.55,0,1)`: a value moving from one resting place to another (scroll, reorder).
    PointToPoint,
    /// `(1,1,0,1)`: WinUI Expander collapse.
    Collapse,
    /// Zero velocity at both ends, for a liquid plate's continuous silhouette change.
    Smooth,
}

impl Curve {
    /// `None` for [`Curve::Linear`].
    pub const fn control_points(self) -> Option<[f32; 4]> {
        match self {
            Curve::Linear => None,
            Curve::Decelerate => Some([0.0, 0.0, 0.0, 1.0]),
            Curve::Accelerate => Some([1.0, 0.0, 1.0, 1.0]),
            Curve::PointToPoint => Some([0.55, 0.55, 0.0, 1.0]),
            Curve::Collapse => Some([1.0, 1.0, 0.0, 1.0]),
            Curve::Smooth => Some([0.42, 0.0, 0.58, 1.0]),
        }
    }

    const ALL: [Curve; 6] = [
        Curve::Linear,
        Curve::Decelerate,
        Curve::Accelerate,
        Curve::PointToPoint,
        Curve::Collapse,
        Curve::Smooth,
    ];
}

/// Eased progress for `t` in `0..=1` (clamped) — the client-side twin of the compositor's
/// `CubicBezierEasingFunction`.
pub fn ease(curve: Curve, t: f32) -> f32 {
    let t = if t.is_nan() { 1.0 } else { t.clamp(0.0, 1.0) };
    match curve.control_points() {
        None => t,
        Some(_) => EASINGS.with(|e| e[curve as usize].sample(t)),
    }
}

thread_local! {
    static EASINGS: Vec<bezier_easing::BezierEasing<f32>> = Curve::ALL
        .iter()
        .map(|c| {
            let [x1, y1, x2, y2] = c.control_points().unwrap_or([0.0, 0.0, 1.0, 1.0]);
            bezier_easing::BezierEasing::new(x1, y1, x2, y2).expect("valid Fluent curve")
        })
        .collect();
}

/// WinUI `ScrollPresenter` rule for a programmatic / wheel scroll: 5 ms per pixel, clamped to
/// 50..=1000 ms.
pub fn scroll_duration(distance_px: f32) -> Duration {
    let ms = (distance_px.abs() * 5.0).clamp(50.0, 1000.0);
    Duration::from_millis(ms as u64)
}

/// Animatable [`Visual`] properties addressed by name in the composition API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Opacity,
    Offset,
    Scale,
}

impl Prop {
    const fn name(self) -> &'static str {
        match self {
            Prop::Opacity => "Opacity",
            Prop::Offset => "Offset",
            Prop::Scale => "Scale",
        }
    }
}

/// Compositor-side animation helper bound to the app's compositor.
pub struct Motion {
    raw: comp::Compositor,
    enabled: Cell<bool>,
    easings: RefCell<Vec<(Curve, comp::CompositionEasingFunction)>>,
}

fn timespan(d: Duration) -> TimeSpan {
    // Composition rejects zero durations; 1 ms is indistinguishable from a snap.
    TimeSpan::from_millis((d.as_millis() as i64).max(1))
}

fn raw_visual(v: &Visual) -> Result<comp::Visual> {
    v.as_raw().cast::<comp::Visual>()
}

impl Motion {
    pub fn new(stack: &RenderStack) -> Result<Self> {
        Ok(Self {
            raw: stack.compositor.as_raw().cast::<comp::Compositor>()?,
            enabled: Cell::new(true),
            easings: RefCell::new(Vec::new()),
        })
    }

    /// Mirror of `SPI_GETCLIENTAREAANIMATION`; the app sets it at start-up and on
    /// `WM_SETTINGCHANGE`. When false every animation degenerates to setting the end value.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.get()
    }

    fn easing(&self, curve: Curve) -> Result<comp::CompositionEasingFunction> {
        if let Some((_, e)) = self.easings.borrow().iter().find(|(c, _)| *c == curve) {
            return Ok(e.clone());
        }
        let e: comp::CompositionEasingFunction = match curve.control_points() {
            None => self.raw.CreateLinearEasingFunction()?.cast()?,
            Some([x1, y1, x2, y2]) => self
                .raw
                .CreateCubicBezierEasingFunction(Vector2::new(x1, y1), Vector2::new(x2, y2))?
                .cast()?,
        };
        self.easings.borrow_mut().push((curve, e.clone()));
        Ok(e)
    }

    fn scalar(
        &self,
        to: f32,
        dur: Duration,
        curve: Curve,
    ) -> Result<comp::ScalarKeyFrameAnimation> {
        let a = self.raw.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &self.easing(curve)?)?;
        a.SetDuration(timespan(dur))?;
        Ok(a)
    }

    fn vector3(
        &self,
        to: Vector3,
        dur: Duration,
        curve: Curve,
    ) -> Result<comp::Vector3KeyFrameAnimation> {
        let a = self.raw.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &self.easing(curve)?)?;
        a.SetDuration(timespan(dur))?;
        Ok(a)
    }

    /// Animates `Opacity` from its current (possibly mid-animation) value to `to`; in no time, it
    /// is there at once.
    pub fn fade_to(&self, v: &Visual, to: f32, dur: Duration, curve: Curve) -> Result<()> {
        if !self.enabled.get() || dur.is_zero() {
            v.set_opacity(to);
            return Ok(());
        }
        raw_visual(v)?.StartAnimation(
            &HSTRING::from(Prop::Opacity.name()),
            &self.scalar(to, dur, curve)?,
        )
    }

    /// Animates `Offset` (z stays 0) from its current value to `(x, y)`.
    pub fn move_to(&self, v: &Visual, x: f32, y: f32, dur: Duration, curve: Curve) -> Result<()> {
        if !self.enabled.get() {
            v.set_offset(x, y, 0.0);
            return Ok(());
        }
        raw_visual(v)?.StartAnimation(
            &HSTRING::from(Prop::Offset.name()),
            &self.vector3(Vector3::new(x, y, 0.0), dur, curve)?,
        )
    }

    /// Animates a uniform `Scale` (about the visual's centre point, which the caller sets).
    pub fn scale_to(&self, v: &Visual, s: f32, dur: Duration, curve: Curve) -> Result<()> {
        if !self.enabled.get() {
            v.set_scale(Vector3::new(s, s, 1.0));
            return Ok(());
        }
        raw_visual(v)?.StartAnimation(
            &HSTRING::from(Prop::Scale.name()),
            &self.vector3(Vector3::new(s, s, 1.0), dur, curve)?,
        )
    }

    /// Stops a running animation on `prop`, leaving the property at its current value.
    pub fn stop(&self, v: &Visual, prop: Prop) -> Result<()> {
        raw_visual(v)?.StopAnimation(&HSTRING::from(prop.name()))
    }

    /// Sets the pivot (in the visual's own units) that [`Motion::scale_to`] scales about.
    pub fn set_center(&self, v: &Visual, x: f32, y: f32) {
        v.set_center_point(Vector3::new(x, y, 0.0));
    }

    /// Sets a uniform scale immediately (the resting value before / after [`Motion::scale_to`]).
    pub fn set_scale(&self, v: &Visual, s: f32) {
        v.set_scale(Vector3::new(s, s, 1.0));
    }

    /// Glues `v` to the lower edge of its parent (`height`) or to its right one (`width`): its
    /// origin stands that many px above or left of the edge, whatever size the parent has when
    /// the compositor draws it (for a window's root visual: the window's size of that refresh). A
    /// window that grows or shrinks at its top or left edge keeps a picture drawn for another
    /// size where it was on the screen, also when the window's new size reaches the screen before
    /// the next picture does. `None`: back at the parent's top or left edge.
    pub fn anchor_far(&self, v: &Visual, width: Option<f32>, height: Option<f32>) -> Result<()> {
        self.anchor_at(v, width.map(|w| (1.0, w)), height)
    }

    /// [`Motion::anchor_far`] with any point of `v` glued to the same point of its parent across:
    /// `across` is that point (0 the left end, 0.5 the middle, 1 the right end) and `v`'s width.
    pub fn anchor_at(
        &self,
        v: &Visual,
        across: Option<(f32, f32)>,
        height: Option<f32>,
    ) -> Result<()> {
        let visual = raw_visual(v)?;
        let (rel_x, x) = across.map_or((0.0, 0.0), |(at, width)| (at, -at * width));
        let (rel_y, y) = height.map_or((0.0, 0.0), |h| (1.0, -h));
        visual.SetRelativeOffsetAdjustment(Vector3::new(rel_x, rel_y, 0.0))?;
        visual.SetOffset(Vector3::new(x, y, 0.0))
    }

    pub fn clear_clip(&self, v: &Visual) -> Result<()> {
        raw_visual(v)?.SetClip(None::<&comp::CompositionClip>)
    }

    /// Clip the entire fence, including scrolling content. Reuse its geometry on resize.
    /// Coordinates are physical composition pixels, not DIPs.
    pub fn clip_rounded(&self, v: &Visual, width: f32, height: f32, radius: f32) -> Result<()> {
        self.clip_rounded_at(v, (0.0, 0.0), width, height, radius)
    }

    /// [`Motion::clip_rounded`] for a rectangle starting at `left`, `top` from the visual's
    /// origin (a fence whose title row is folded away, or with square corners at an edge of
    /// the screen).
    pub fn clip_rounded_at(
        &self,
        v: &Visual,
        (left, top): (f32, f32),
        width: f32,
        height: f32,
        radius: f32,
    ) -> Result<()> {
        let visual = raw_visual(v)?;
        let existing = visual
            .Clip()
            .ok()
            .and_then(|c| c.cast::<comp::CompositionGeometricClip>().ok())
            .and_then(|c| c.Geometry().ok())
            .and_then(|g| g.cast::<comp::CompositionRoundedRectangleGeometry>().ok());
        let geometry = match existing {
            Some(g) => g,
            None => {
                let g = self.raw.CreateRoundedRectangleGeometry()?;
                visual.SetClip(&self.raw.CreateGeometricClipWithGeometry(&g)?)?;
                g
            }
        };
        let radius = radius.min(width.min(height) * 0.5).max(0.0);
        geometry.SetOffset(Vector2::new(left, top))?;
        geometry.SetSize(Vector2::new(width, height))?;
        geometry.SetCornerRadius(Vector2::new(radius, radius))
    }

    /// Read back the actual clip properties for frame-by-frame geometry diagnostics.
    pub fn rounded_clip_bounds(&self, v: &Visual) -> Result<(Vector2, Vector2)> {
        let geometry = raw_visual(v)?
            .Clip()?
            .cast::<comp::CompositionGeometricClip>()?
            .Geometry()?
            .cast::<comp::CompositionRoundedRectangleGeometry>()?;
        Ok((geometry.Size()?, geometry.CornerRadius()?))
    }

    /// Runs `start` (which should start one or more animations) inside a scoped batch and
    /// calls `done` on the compositor's callback thread once every animation in the batch has
    /// finished. `done` must be thread-safe and cheap — post a message back to the window;
    /// never touch UI state from it. With animations disabled `start` still runs and `done`
    /// is invoked immediately on the calling thread.
    pub fn batch(
        &self,
        start: impl FnOnce() -> Result<()>,
        done: impl Fn() + Send + 'static,
    ) -> Result<()> {
        if !self.enabled.get() {
            start()?;
            done();
            return Ok(());
        }
        let batch = self
            .raw
            .CreateScopedBatch(comp::CompositionBatchTypes::Animation)?;
        // Subscribe before End: a batch may complete as soon as it is ended (no animations, or
        // animations disabled by the system). `EventRevoker` unsubscribes on drop, so only the
        // token is kept: the handler lives as long as the batch, which the compositor holds
        // until it completes. `forget` would also keep the revoker's reference to the batch,
        // leaking every batch and its handler.
        let _ = batch.Completed(move |_, _| done())?.into_token();
        let result = start();
        batch.End()?;
        result
    }

    /// A client-side tween that respects the animations switch (zero duration when off).
    pub fn tween(&self, from: f32, to: f32, dur: Duration, curve: Curve, now: Instant) -> Tween {
        // Test hook: PECOFENCE_TEST_SLOW=<n> makes every client tween n times as long (a clip
        // of an animation a person can follow).
        static SLOW: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        let slow = *SLOW.get_or_init(|| {
            std::env::var("PECOFENCE_TEST_SLOW")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|n| (2..=100).contains(n))
                .unwrap_or(1)
        });
        let dur = if self.enabled.get() {
            dur * slow
        } else {
            Duration::ZERO
        };
        Tween::new(from, to, dur, curve, now)
    }
}

/// One eased `f32` value moving from `from` to `to` over `dur`. The caller samples it with
/// [`Tween::value_at`] each frame and redraws; when [`Tween::is_done`] it can be dropped.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    dur: Duration,
    curve: Curve,
}

impl Tween {
    pub fn new(from: f32, to: f32, dur: Duration, curve: Curve, now: Instant) -> Self {
        Self {
            from,
            to,
            start: now,
            dur,
            curve,
        }
    }

    /// A tween that is already at `value`.
    pub fn at(value: f32, now: Instant) -> Self {
        Self::new(value, value, Duration::ZERO, Curve::Linear, now)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// The value it started from.
    pub fn origin(&self) -> f32 {
        self.from
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.dur.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / self.dur.as_secs_f32()).min(1.0)
    }

    pub fn value_at(&self, now: Instant) -> f32 {
        let p = ease(self.curve, self.progress(now));
        self.from + (self.to - self.from) * p
    }

    pub fn is_done(&self, now: Instant) -> bool {
        self.progress(now) >= 1.0
    }

    /// Begins again at `now`; what it takes and how.
    pub fn restart(&mut self, now: Instant) -> (Duration, Curve) {
        self.start = now;
        (self.dur, self.curve)
    }

    /// Moves the whole tween by `by`, keeping its timing (a slide whose strip scrolled).
    pub fn shift(&mut self, by: f32) {
        self.from += by;
        self.to += by;
    }

    /// Redirects the tween towards a new target, starting from wherever it is *now* so the
    /// motion stays continuous (a hover that leaves halfway through its fade-in fades back
    /// from that alpha, not from 1). Asking for the target it already has is always a no-op:
    /// a running tween is not restarted and a finished one stays finished (WinUI implicit
    /// animations do nothing when FinalValue equals the current value).
    pub fn retarget(&mut self, to: f32, dur: Duration, curve: Curve, now: Instant) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        self.from = self.value_at(now);
        self.to = to;
        self.start = now;
        self.dur = dur;
        self.curve = curve;
    }
}

/// A set of independent `0..=1` fades keyed by *what* is fading (an item index, a tab, a
/// header column, a named chrome control). This is the client-side twin of WinUI's per-state
/// brush transitions: the app keeps its logical `bool` / `Option` state for hit-testing and
/// syncs the fades from it at draw time with [`Fades::set`], then samples [`Fades::value`]
/// while painting. Absent keys rest at 0, so a key that faded out is simply dropped
/// ([`Fades::prune`]). Fade-in and fade-out may use different durations (the app currently
/// runs every state fade at 83 ms both ways); both collapse to a snap when animations are off.
pub struct Fades<K> {
    map: HashMap<K, Tween>,
    dur_in: Duration,
    dur_out: Duration,
    curve: Curve,
}

impl<K: Hash + Eq + Copy> Fades<K> {
    pub fn new(dur_in: Duration, dur_out: Duration, curve: Curve) -> Self {
        Self {
            map: HashMap::new(),
            dur_in,
            dur_out,
            curve,
        }
    }

    /// Drives `key` towards `to` (0 or 1), continuing from wherever it is now. A key that is
    /// absent rests at 0, so driving it to 0 is a no-op; driving it to 1 starts a fifth of
    /// the way in ([`FADE_IN_FIRST`]): the draw that starts the fade shows it. (That draw is
    /// the one that follows the mouse message; from 0 it painted nothing, and the fill came
    /// with the next frame.)
    /// `animate` is [`Motion::enabled`]: false snaps to `to`.
    pub fn set(&mut self, animate: bool, key: K, to: f32, now: Instant) {
        match self.map.get_mut(&key) {
            Some(t) => {
                if (t.target() - to).abs() > f32::EPSILON {
                    let dur = if !animate {
                        Duration::ZERO
                    } else if to > t.target() {
                        self.dur_in
                    } else {
                        self.dur_out
                    };
                    t.retarget(to, dur, self.curve, now);
                }
            }
            None => {
                if to > 0.0 {
                    let dur = if animate { self.dur_in } else { Duration::ZERO };
                    self.map.insert(
                        key,
                        Tween::new(to * FADE_IN_FIRST, to, dur, self.curve, now),
                    );
                }
            }
        }
    }

    /// Drives every fade whose key `on` rejects towards 0, exactly as `set(animate, key, 0.0,
    /// now)` would for each of them. A caller with thousands of keys then only has to `set`
    /// the few that are on, not every key each frame.
    pub fn release_unless(&mut self, animate: bool, now: Instant, on: impl Fn(&K) -> bool) {
        let dur = if animate {
            self.dur_out
        } else {
            Duration::ZERO
        };
        let curve = self.curve;
        for (key, t) in &mut self.map {
            if t.target() > f32::EPSILON && !on(key) {
                t.retarget(0.0, dur, curve, now);
            }
        }
    }

    /// Places `key` at `value` immediately (no transition), e.g. when the thing it describes
    /// was rebuilt and the old fade would be misleading.
    pub fn snap(&mut self, key: K, value: f32, now: Instant) {
        if value <= 0.0 {
            self.map.remove(&key);
        } else {
            self.map.insert(key, Tween::at(value, now));
        }
    }

    pub fn value(&self, key: &K, now: Instant) -> f32 {
        self.map.get(key).map_or(0.0, |t| t.value_at(now))
    }

    /// Hands the fade of `old` to `new` as it is (the thing it describes got a new identity,
    /// e.g. a renamed file whose id comes from its path). `new`'s own fade, if any, is replaced.
    pub fn rekey(&mut self, old: &K, new: K) {
        if let Some(t) = self.map.remove(old) {
            self.map.insert(new, t);
        }
    }

    /// True when no key is on or fading out (every key rests at 0).
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// True while any fade is still moving (the caller keeps requesting frames).
    pub fn busy(&self, now: Instant) -> bool {
        self.map.values().any(|t| !t.is_done(now))
    }

    /// Drops fades that finished at 0 and any key `keep` rejects (indices past the end of a
    /// rebuilt list). Call once per frame after sampling.
    pub fn prune(&mut self, now: Instant, keep: impl Fn(&K) -> bool) {
        self.map
            .retain(|k, t| keep(k) && !(t.is_done(now) && t.target() <= 0.0));
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// How far a button is into its hover look and into its pressed look (0..=1 each) at a draw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ButtonState {
    pub hover: f32,
    pub pressed: f32,
}

/// The hover and pressed looks of a set of buttons keyed by `K` (the two buttons beside a
/// rectangle drawn on the desktop, the buttons of a corner card): each goes to its state in
/// 83 ms, as the hover fill of a fence's icons and WinUI's button brushes do, and at once
/// with Windows' animations off. They changed colour in one frame.
pub struct ButtonFades<K> {
    hover: Fades<K>,
    pressed: Fades<K>,
}

impl<K: Hash + Eq + Copy> Default for ButtonFades<K> {
    fn default() -> Self {
        Self {
            hover: Fades::new(FASTER, FASTER, Curve::Linear),
            pressed: Fades::new(FASTER, FASTER, Curve::Linear),
        }
    }
}

impl<K: Hash + Eq + Copy> ButtonFades<K> {
    /// Drives every button of `keys` towards what it is now: under the pointer when
    /// `hover(key)`, held down when `pressed(key)`. `animate` is [`Motion::enabled`].
    pub fn sync(
        &mut self,
        animate: bool,
        keys: &[K],
        hover: impl Fn(K) -> bool,
        pressed: impl Fn(K) -> bool,
        now: Instant,
    ) {
        for &key in keys {
            self.hover.set(animate, key, hover(key) as u8 as f32, now);
            self.pressed
                .set(animate, key, pressed(key) as u8 as f32, now);
        }
        self.hover.prune(now, |_| true);
        self.pressed.prune(now, |_| true);
    }

    pub fn state(&self, key: K, now: Instant) -> ButtonState {
        ButtonState {
            hover: self.hover.value(&key, now),
            pressed: self.pressed.value(&key, now),
        }
    }

    /// True while a look is still on its way (the owner keeps drawing).
    pub fn busy(&self, now: Instant) -> bool {
        self.hover.busy(now) || self.pressed.busy(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_looks_take_83_ms_and_snap_without_animations() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut b: ButtonFades<u8> = ButtonFades::default();
        b.sync(true, &[1, 2], |k| k == 1, |_| false, t0);
        // The draw that follows the pointer shows a fifth of the hover look already.
        assert!((b.state(1, t0).hover - FADE_IN_FIRST).abs() < 1e-3);
        assert_eq!(b.state(2, t0), ButtonState::default());
        assert!(b.busy(t0));
        let mid = t0 + ms(40);
        let h = b.state(1, mid).hover;
        assert!(h > 0.4 && h < 0.8, "{h}");
        let end = t0 + FASTER;
        assert_eq!(b.state(1, end).hover, 1.0);
        assert!(!b.busy(end));
        // Pressed, then the pointer goes to the other button: each look travels its own way.
        b.sync(true, &[1, 2], |k| k == 1, |k| k == 1, end);
        let half = end + ms(42);
        assert!(b.state(1, half).pressed > 0.4 && b.state(1, half).pressed < 0.8);
        b.sync(true, &[1, 2], |k| k == 2, |_| false, half);
        let later = half + FASTER;
        assert_eq!(b.state(1, later), ButtonState::default());
        assert_eq!(b.state(2, later).hover, 1.0);
        assert!(!b.busy(later));
        // Windows' animations off: there at once.
        let mut s: ButtonFades<u8> = ButtonFades::default();
        s.sync(false, &[1], |_| true, |_| true, t0);
        assert_eq!(
            s.state(1, t0),
            ButtonState {
                hover: 1.0,
                pressed: 1.0
            }
        );
        assert!(!s.busy(t0));
        s.sync(false, &[1], |_| false, |_| false, t0);
        assert_eq!(s.state(1, t0), ButtonState::default());
    }

    #[test]
    fn liquid_height_changes_smoothly_at_display_frame_intervals() {
        let start = Instant::now();
        let height = Tween::new(72.0, 282.0, SLOW, Curve::Smooth, start);
        assert!(height.value_at(start + Duration::from_millis(16)) < 74.0);
        let mut previous = 72.0;
        for ms in (8..=336).step_by(8) {
            let next = height.value_at(start + Duration::from_millis(ms));
            assert!(next >= previous);
            assert!(next - previous < 10.0, "silhouette jumped at {ms} ms");
            previous = next;
        }
        assert_eq!(previous, 282.0);
    }

    #[test]
    fn curves_hit_endpoints_and_stay_in_range() {
        for c in Curve::ALL {
            assert!((ease(c, 0.0)).abs() < 1e-4, "{c:?} start");
            assert!((ease(c, 1.0) - 1.0).abs() < 1e-4, "{c:?} end");
            let mut prev = 0.0f32;
            for i in 0..=100 {
                let v = ease(c, i as f32 / 100.0);
                assert!(
                    (-1e-4..=1.0 + 1e-4).contains(&v),
                    "{c:?} out of range at {i}: {v}"
                );
                assert!(v + 1e-3 >= prev, "{c:?} not monotonic at {i}");
                prev = v;
            }
        }
        assert_eq!(ease(Curve::Linear, 0.25), 0.25);
        assert_eq!(ease(Curve::Decelerate, f32::NAN), 1.0);
        assert_eq!(ease(Curve::Decelerate, 7.0), 1.0);
    }

    #[test]
    fn decelerate_is_front_loaded_and_accelerate_back_loaded() {
        assert!(ease(Curve::Decelerate, 0.5) > 0.8);
        assert!(ease(Curve::Accelerate, 0.5) < 0.2);
        let p = ease(Curve::PointToPoint, 0.5);
        assert!(p > 0.5 && p < 0.95, "{p}");
    }

    #[test]
    fn scroll_duration_clamps() {
        assert_eq!(scroll_duration(1.0), Duration::from_millis(50));
        assert_eq!(scroll_duration(-40.0), Duration::from_millis(200));
        assert_eq!(scroll_duration(10_000.0), Duration::from_millis(1000));
    }

    #[test]
    fn fades_sync_from_logical_state_and_prune() {
        let t0 = Instant::now();
        let mut f: Fades<usize> = Fades::new(
            Duration::from_millis(100),
            Duration::from_millis(200),
            Curve::Linear,
        );
        // Absent keys rest at 0 and driving them to 0 allocates nothing.
        f.set(true, 3, 0.0, t0);
        assert!(f.map.is_empty());
        assert_eq!(f.value(&3, t0), 0.0);
        // Hover in: to 1 over dur_in, and the draw that starts it shows a fifth already.
        f.set(true, 3, 1.0, t0);
        assert!(f.busy(t0));
        assert!((f.value(&3, t0) - FADE_IN_FIRST).abs() < 1e-3);
        let mid = t0 + Duration::from_millis(50);
        assert!((f.value(&3, mid) - 0.6).abs() < 1e-3);
        // Same target again: no restart.
        f.set(true, 3, 1.0, mid);
        assert!((f.value(&3, mid) - 0.6).abs() < 1e-3);
        // Hover out halfway: continues from 0.6 over dur_out (200 ms).
        f.set(true, 3, 0.0, mid);
        let q = mid + Duration::from_millis(100);
        assert!((f.value(&3, q) - 0.3).abs() < 1e-3);
        let end = mid + Duration::from_millis(200);
        assert!(!f.busy(end + Duration::from_millis(1)));
        // Prune drops finished fade-outs and rejected keys.
        f.set(true, 9, 1.0, end);
        f.prune(end + Duration::from_millis(1), |k| *k < 5);
        assert!(f.map.is_empty());
        // Animations off: snaps.
        f.set(false, 1, 1.0, t0);
        assert_eq!(f.value(&1, t0), 1.0);
        assert!(!f.busy(t0));
        f.snap(1, 0.0, t0);
        assert!(f.map.is_empty());
        // A rekey carries the running fade to the new key; an absent key carries nothing.
        f.set(true, 4, 1.0, t0);
        let mid = t0 + Duration::from_millis(50);
        f.rekey(&4, 8);
        assert_eq!(f.value(&4, mid), 0.0);
        assert!((f.value(&8, mid) - 0.6).abs() < 1e-3);
        f.rekey(&2, 6);
        assert_eq!(f.map.len(), 1);
    }

    #[test]
    fn release_unless_fades_out_the_keys_that_are_no_longer_on() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut f: Fades<usize> = Fades::new(ms(100), ms(200), Curve::Linear);
        let mut by_set: Fades<usize> = Fades::new(ms(100), ms(200), Curve::Linear);
        for fades in [&mut f, &mut by_set] {
            fades.set(true, 1, 1.0, t0);
            fades.set(true, 2, 1.0, t0);
            fades.set(true, 3, 1.0, t0);
        }
        // Key 2 stays on; 1 and 3 go off halfway through their fade-in. The same by `set`.
        let mid = t0 + ms(50);
        f.release_unless(true, mid, |k| *k == 2);
        by_set.set(true, 1, 0.0, mid);
        by_set.set(true, 2, 1.0, mid);
        by_set.set(true, 3, 0.0, mid);
        for at in [mid, mid + ms(100), mid + ms(200), mid + ms(300)] {
            for key in 1..=3 {
                assert_eq!(f.value(&key, at), by_set.value(&key, at), "key {key}");
            }
            assert_eq!(f.busy(at), by_set.busy(at));
        }
        assert!((f.value(&1, mid + ms(100)) - 0.3).abs() < 1e-3);
        assert_eq!(f.value(&2, mid + ms(100)), 1.0);
        // Called again it restarts nothing, and with animations off it snaps.
        f.release_unless(true, mid + ms(100), |k| *k == 2);
        assert!((f.value(&1, mid + ms(100)) - 0.3).abs() < 1e-3);
        f.release_unless(false, mid + ms(100), |_| false);
        assert_eq!(f.value(&2, mid + ms(100)), 0.0);
        // Keys already on their way out keep their fade, as with `set`.
        assert!((f.value(&1, mid + ms(100)) - 0.3).abs() < 1e-3);
        assert!(!f.busy(mid + ms(200)));
    }

    #[test]
    fn retarget_to_same_value_when_done_stays_done() {
        let t0 = Instant::now();
        let mut t = Tween::new(0.0, 1.0, Duration::from_millis(100), Curve::Linear, t0);
        let later = t0 + Duration::from_millis(150);
        assert!(t.is_done(later));
        t.retarget(1.0, Duration::from_millis(250), Curve::PointToPoint, later);
        assert!(t.is_done(later), "same-target retarget must not restart");
        assert_eq!(t.value_at(later + Duration::from_millis(1)), 1.0);
        // A real retarget from the done state continues from the finished value.
        t.retarget(0.0, Duration::from_millis(100), Curve::Linear, later);
        assert!(!t.is_done(later));
        assert_eq!(t.value_at(later), 1.0);
        assert!((t.value_at(later + Duration::from_millis(50)) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn tween_progresses_and_retargets_continuously() {
        let t0 = Instant::now();
        let mut tw = Tween::new(0.0, 1.0, Duration::from_millis(100), Curve::Linear, t0);
        assert_eq!(tw.value_at(t0), 0.0);
        let mid = t0 + Duration::from_millis(50);
        assert!((tw.value_at(mid) - 0.5).abs() < 1e-3);
        assert!(!tw.is_done(mid));
        assert!(tw.is_done(t0 + Duration::from_millis(100)));
        assert_eq!(tw.value_at(t0 + Duration::from_secs(9)), 1.0);

        // Reverse halfway: starts from 0.5, not from 1.0.
        tw.retarget(0.0, Duration::from_millis(100), Curve::Linear, mid);
        assert!((tw.value_at(mid) - 0.5).abs() < 1e-3);
        assert!((tw.value_at(mid + Duration::from_millis(50)) - 0.25).abs() < 1e-3);
        assert_eq!(tw.target(), 0.0);

        // Same target while running: no restart.
        let before = tw.value_at(mid + Duration::from_millis(20));
        tw.retarget(
            0.0,
            Duration::from_millis(500),
            Curve::Decelerate,
            mid + Duration::from_millis(20),
        );
        assert!((tw.value_at(mid + Duration::from_millis(20)) - before).abs() < 1e-6);
        assert!(tw.is_done(mid + Duration::from_millis(100)));

        let done = Tween::at(3.0, t0);
        assert!(done.is_done(t0));
        assert_eq!(done.value_at(t0), 3.0);
        assert_eq!(
            Tween::new(0.0, 1.0, Duration::ZERO, Curve::Decelerate, t0).value_at(t0),
            1.0
        );
    }
}
