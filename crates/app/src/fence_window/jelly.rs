//! Drag pressure and click feedback affect composition only. Real window bounds,
//! capture, pointer coordinates and drop validation remain in the window handlers.
use super::*;

pub(super) const PRESSURE: u32 = msg::WM_APP + 68;
pub(super) const ABSORB: u32 = msg::WM_APP + 69;
const TARGET_EDGE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Edge {
    Left = 1,
    Top,
    Right,
    Bottom,
}

impl Edge {
    fn from_message(value: usize) -> Option<Self> {
        [Self::Left, Self::Top, Self::Right, Self::Bottom]
            .into_iter()
            .find(|edge| *edge as usize == value)
    }

    fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Top => Self::Bottom,
            Self::Right => Self::Left,
            Self::Bottom => Self::Top,
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    fn nearest(rect: RECT, at: (i32, i32)) -> Self {
        [
            (at.0 - rect.left, Self::Left),
            (at.1 - rect.top, Self::Top),
            (rect.right - at.0, Self::Right),
            (rect.bottom - at.1, Self::Bottom),
        ]
        .into_iter()
        .min_by_key(|(distance, _)| *distance)
        .unwrap()
        .1
    }

    fn penetration(self, target: RECT, carried: RECT) -> i32 {
        match self {
            Self::Left => carried.right - target.left,
            Self::Right => target.right - carried.left,
            Self::Top => carried.bottom - target.top,
            Self::Bottom => target.bottom - carried.top,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DragPressure {
    shape: [f32; 2],
    absorption: Option<(Edge, f32)>,
}

#[derive(Clone, Copy)]
struct Contact {
    source: HWND,
    target: HWND,
    edge: Edge,
}

thread_local! {
    static CONTACT: Cell<Option<Contact>> = const { Cell::new(None) };
}

#[derive(Default)]
pub(crate) struct Jelly {
    pub(crate) goal: [f32; 2],
    pub(crate) shape: [f32; 2],
    velocity: [f32; 2],
    last: Option<Instant>,
    edge: Option<Edge>,
    absorption: f32,
    absorption_goal: f32,
    absorption_velocity: f32,
    pressure_edge: Option<Edge>,
}

impl Jelly {
    pub(super) fn absorption(&self) -> f32 {
        self.absorption
    }

    /// The last strip of the carried fence disappears before maximum penetration.
    pub(super) fn absorption_opacity(&self) -> f32 {
        let t = ((self.absorption - 0.72) / 0.23).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }

    pub(crate) fn set_drag(&mut self, pressure: DragPressure) {
        self.goal = pressure.shape;
        self.set_absorption(pressure.absorption);
    }

    fn set_absorption(&mut self, contact: Option<(Edge, f32)>) {
        self.absorption_goal = 0.0;
        if let Some((edge, goal)) = contact {
            if self.edge != Some(edge) {
                self.absorption = 0.0;
                self.absorption_velocity = 0.0;
                self.edge = Some(edge);
            }
            self.absorption_goal = goal;
        }
    }

    /// Scale toward the leading edge, then mask the part already swallowed.
    pub(crate) fn pose(&self, width: f32, height: f32) -> ([f32; 2], [f32; 2], [f32; 4]) {
        let mut pivot = [width / 2.0, height / 2.0];
        let mut scale = self.shape.map(|value| 1.0 + value);
        let mut insets = [0.0; 4];
        let depth = self.absorption.clamp(0.0, 1.0);
        if self.shape != [0.0; 2]
            && let Some(edge) = self.pressure_edge
        {
            // Anchor the far edge so the edge being pushed gives way.
            match edge {
                Edge::Left => pivot[0] = width,
                Edge::Top => pivot[1] = height,
                Edge::Right => pivot[0] = 0.0,
                Edge::Bottom => pivot[1] = 0.0,
            }
        }
        if depth > 0.0
            && let Some(edge) = self.edge
        {
            let axis = usize::from(!edge.horizontal());
            scale[axis] *= 1.0 - depth * 0.55;
            scale[1 - axis] *= 1.0 - depth * 0.32;
            let length = [width, height][axis];
            let leading = matches!(edge, Edge::Left | Edge::Top);
            pivot[axis] = if leading { 0.0 } else { length };
            insets[edge as usize - 1] = length * depth * 0.82;
        }
        (pivot, scale, insets)
    }

    fn content_offset(&self, insets: [f32; 4]) -> [f32; 2] {
        let [left, top, right, bottom] = insets;
        [
            ((right - left) * 0.2).round(),
            ((bottom - top) * 0.2).round(),
        ]
    }

    pub(crate) fn step(&mut self, seconds: f32) -> bool {
        // Bound the timestep after a stalled compositor frame. The two axes
        // settle independently and overshoot briefly after pressure is released.
        let steps = (seconds * 240.0).ceil().clamp(1.0, 12.0) as usize;
        let dt = seconds.min(0.05) / steps as f32;
        let mut moving = spring(
            &mut self.absorption,
            &mut self.absorption_velocity,
            self.absorption_goal,
            steps,
            dt,
        );
        for axis in 0..2 {
            moving |= spring(
                &mut self.shape[axis],
                &mut self.velocity[axis],
                self.goal[axis],
                steps,
                dt,
            );
        }
        moving
    }
}

pub(super) fn spring(
    value: &mut f32,
    velocity: &mut f32,
    goal: f32,
    steps: usize,
    dt: f32,
) -> bool {
    for _ in 0..steps {
        *velocity += (560.0 * (goal - *value) - 18.0 * *velocity) * dt;
        *value += *velocity * dt;
    }
    if (goal - *value).abs() > 0.0004 || velocity.abs() > 0.008 {
        return true;
    }
    *value = goal;
    *velocity = 0.0;
    false
}

impl FenceViewState {
    pub(super) fn jelly_pressure(&mut self, x: f32, y: f32) {
        self.jelly.goal = [x, y];
        self.frames.request();
    }

    pub(super) fn jelly_absorb(&mut self, edge: usize, depth: f32) {
        if edge & TARGET_EDGE != 0 {
            self.jelly.pressure_edge = Edge::from_message(edge ^ TARGET_EDGE);
            return;
        }
        self.jelly
            .set_absorption(Edge::from_message(edge).map(|edge| (edge, depth)));
        self.frames.request();
    }

    pub(super) fn tick_jelly(&mut self, now: Instant) -> bool {
        let spring = &mut self.jelly;
        if !self.behavior.jelly_enabled() {
            if spring.shape != [0.0; 2]
                || spring.goal != [0.0; 2]
                || spring.absorption != 0.0
                || spring.absorption_goal != 0.0
                || spring.last.is_some()
            {
                *spring = Jelly::default();
                self.motion.set_scale(&self.jelly_layer, 1.0);
                let _ = self.motion.clear_clip(&self.jelly_layer);
                self.steady_content.set_offset(0.0, 0.0, 0.0);
                let _ = self.motion.clear_clip(&self.steady_content);
                self.jelly_layer.set_opacity(1.0);
                self.steady_content.set_opacity(1.0);
                self.apply_shadow_alpha(now);
            }
            return false;
        }
        if spring.last.is_none()
            && spring.goal == spring.shape
            && spring.absorption == spring.absorption_goal
        {
            return false;
        }
        let seconds = spring.last.map_or(1.0 / 60.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        let old_opacity = spring.absorption_opacity();
        let active = spring.step(seconds);
        spring.last = active.then_some(now);
        let opacity_changed = old_opacity != spring.absorption_opacity();
        let (w, h) = window::client_size_of(self.hwnd);
        self.apply_jelly_pose(w, h);
        if opacity_changed {
            self.apply_shadow_alpha(now);
        }
        active
    }

    pub(super) fn apply_jelly_pose(&mut self, w: i32, h: i32) {
        let spring = &mut self.jelly;
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let ([x, y], [sx, sy], insets) = spring.pose(w, h);
        self.motion.set_center(&self.jelly_layer, x, y);
        self.motion.set_scale_xy(&self.jelly_layer, sx, sy);
        let opacity = spring.absorption_opacity();
        if self.jelly_layer.opacity() != opacity {
            self.jelly_layer.set_opacity(opacity);
            self.steady_content.set_opacity(opacity);
        }
        let [left, top, right, bottom] = insets;
        if insets != [0.0; 4] {
            let _ = self.motion.clip_rect(
                &self.jelly_layer,
                left,
                top,
                w - left - right,
                h - top - bottom,
            );
            let [dx, dy] = spring.content_offset(insets);
            self.steady_content.set_offset(dx, dy, 0.0);
            // Translate the original pixels. The clip follows the glass aperture
            // in window coordinates even as the content moves behind it.
            let _ = self.motion.clip_rect(
                &self.steady_content,
                left - dx,
                top - dy,
                w - left - right,
                h - top - bottom,
            );
        } else if spring.edge.is_some() {
            let _ = self.motion.clear_clip(&self.jelly_layer);
            self.steady_content.set_offset(0.0, 0.0, 0.0);
            let _ = self.motion.clear_clip(&self.steady_content);
            if spring.absorption == 0.0 && spring.absorption_goal == 0.0 {
                spring.edge = None;
            }
        }
    }
}

fn send(hwnd: HWND, x: f32, y: f32) {
    if !hwnd.0.is_null() {
        window::send_message(hwnd, PRESSURE, x.to_bits() as usize, y.to_bits() as isize);
    }
}

pub(super) fn clear() {
    if let Some(Contact { source, target, .. }) = CONTACT.take() {
        send(source, 0.0, 0.0);
        send(target, 0.0, 0.0);
        window::send_message(source, ABSORB, 0, 0);
    }
}

/// The nearest edge gives a stable compression axis over most of the contact
/// area. Penetration is in DIPs, so the response is comparable across monitors.
fn pressure(rect: RECT, at: (i32, i32), scale: f32) -> (bool, f32) {
    let x = (at.0 - rect.left).min(rect.right - at.0);
    let y = (at.1 - rect.top).min(rect.bottom - at.1);
    (x <= y, (x.min(y) as f32 / (32.0 * scale)).clamp(0.0, 1.0))
}

pub(super) fn contact(
    source: HWND,
    target: Option<HWND>,
    origin: Option<HWND>,
    at: (i32, i32),
    carried: Option<RECT>,
    tile: bool,
) -> DragPressure {
    let target = target.or(origin);
    let Some(target) = target else {
        clear();
        return DragPressure::default();
    };
    if CONTACT
        .get()
        .is_some_and(|pair| pair.source != source || pair.target != target)
    {
        clear();
    }
    let scale = monitors::dpi_for_window(target).max(96) as f32 / 96.0;
    let rect = window::window_rect(target);
    let pulling = Some(target) == origin;
    let outside = (rect.left - at.0)
        .max(at.0 - rect.right)
        .max(rect.top - at.1)
        .max(at.1 - rect.bottom) as f32;
    if pulling && outside < -12.0 * scale {
        clear();
        return DragPressure::default();
    }
    let edge = CONTACT
        .get()
        .map_or_else(|| Edge::nearest(rect, at), |contact| contact.edge);
    CONTACT.set(Some(Contact {
        source,
        target,
        edge,
    }));
    let (mut horizontal, mut depth) = pressure(rect, at, scale);
    let absorption = carried.filter(|_| !pulling).map(|carry| {
        horizontal = edge.horizontal();
        let (target_size, carried_size) = if horizontal {
            (rect.right - rect.left, carry.right - carry.left)
        } else {
            (rect.bottom - rect.top, carry.bottom - carry.top)
        };
        let travel = (target_size.min(carried_size) as f32 * 0.55).clamp(1.0, 72.0 * scale);
        depth = (edge.penetration(rect, carry) as f32 / travel).clamp(0.0, 1.0);
        (edge.opposite(), depth)
    });
    let amount = if pulling {
        -((outside / (12.0 * scale) + 1.0).clamp(0.0, 1.0))
            * (1.0 - (outside / (70.0 * scale)).clamp(0.0, 1.0))
    } else {
        0.33 + 0.67 * depth
    };
    let shape = |strength: f32| {
        let squash = -strength * amount;
        let stretch = strength * 0.48 * amount;
        if horizontal {
            (squash, stretch)
        } else {
            (stretch, squash)
        }
    };
    let (x, y) = shape(0.048);
    if !tile && source != target {
        send(source, x, y);
        let (side, depth) = absorption.map_or((0, 0.0), |(edge, depth)| (edge as usize, depth));
        window::send_message(source, ABSORB, side, depth.to_bits() as isize);
    }
    let held = DragPressure {
        shape: [x, y],
        absorption,
    };
    if !tile {
        if !pulling {
            window::send_message(target, ABSORB, TARGET_EDGE | edge as usize, 0);
        }
        let (x, y) = shape(0.15);
        send(target, x, y);
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_contact_compresses_and_release_rebounds_then_settles() {
        let mut jelly = Jelly {
            goal: [-0.1, 0.05],
            ..Default::default()
        };
        for _ in 0..60 {
            jelly.step(1.0 / 60.0);
        }
        assert_eq!(jelly.shape, jelly.goal);
        jelly.goal = [0.0; 2];
        let rebound = (0..60).any(|_| {
            jelly.step(1.0 / 60.0);
            jelly.shape[0] > 0.003
        });
        assert!(rebound);
        for _ in 0..60 {
            jelly.step(1.0 / 60.0);
        }
        assert_eq!(jelly.shape, [0.0; 2]);
        assert_eq!(jelly.velocity, [0.0; 2]);
    }

    #[test]
    fn the_carried_fence_fades_out_at_full_absorption_and_returns_when_released() {
        for edge in [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom] {
            let mut jelly = Jelly::default();
            jelly.set_absorption(Some((edge, 1.0)));
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            assert_eq!(jelly.absorption_opacity(), 0.0);

            jelly.set_absorption(Some((edge, 0.84)));
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            assert!((0.0..1.0).contains(&jelly.absorption_opacity()));

            jelly.set_absorption(None);
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            assert_eq!(jelly.absorption_opacity(), 1.0);
        }
    }

    #[test]
    fn absorption_clips_the_leading_edge_and_reverses_before_release() {
        for edge in [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom] {
            let mut jelly = Jelly::default();
            jelly.set_absorption(Some((edge, 0.8)));
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            let (pivot, scale, mask) = jelly.pose(320.0, 200.0);
            let axis = usize::from(!edge.horizontal());
            assert!(scale[axis] < scale[1 - axis]);
            assert!(mask[edge as usize - 1] > 100.0);
            assert_eq!(mask.into_iter().filter(|&inset| inset != 0.0).count(), 1);
            assert_eq!(
                pivot[axis],
                match edge {
                    Edge::Left | Edge::Top => 0.0,
                    Edge::Right => 320.0,
                    Edge::Bottom => 200.0,
                }
            );
            jelly.set_absorption(Some((edge, 0.2)));
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            assert!(jelly.pose(320.0, 200.0).2[edge as usize - 1] < mask[edge as usize - 1]);
            jelly.set_absorption(None);
            for _ in 0..60 {
                jelly.step(1.0 / 60.0);
            }
            assert_eq!(
                jelly.pose(320.0, 200.0),
                ([160.0, 100.0], [1.0; 2], [0.0; 4])
            );
        }
    }
}
