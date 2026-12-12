//! Optional spring and skin feedback. Receives solved contacts read-only;
//! this layer never sets a window position or chooses a drop target.
use super::collision::{ContactKey, ContactKind, DragResponse, Windows, body};
use super::*;
use pecofence_render::contour::{self, Outline, Pressure, PressureMode, dot, mul, sub};
use pecofence_render::elastic_skin::Skin;

const CLICK: ContactKey = (0, 0);

type Loads = HashMap<isize, Vec<(ContactKey, Pressure, f32)>>;

#[derive(Default)]
pub(super) struct Elastic {
    contacts: HashMap<ContactKey, Spring>,
    last: Option<Instant>,
    pub(super) skin: Option<Skin>,
    clipped: bool,
    click_until: Option<Instant>,
}

struct Spring {
    pressure: Pressure,
    goal: f32,
    velocity: f32,
}

impl Elastic {
    fn set(&mut self, next: Vec<(ContactKey, Pressure, f32)>) {
        self.click_until = None;
        for spring in self.contacts.values_mut() {
            spring.goal = 0.0;
        }
        for (key, pressure, impulse) in next {
            self.press(key, pressure, impulse);
        }
    }

    fn press(&mut self, key: ContactKey, pressure: Pressure, impulse: f32) {
        let spring = self.contacts.entry(key).or_insert(Spring {
            pressure: Pressure {
                depth: pressure.depth * 0.24,
                ..pressure
            },
            goal: 0.0,
            velocity: impulse,
        });
        spring.goal = pressure.depth;
        spring.pressure = Pressure {
            depth: spring.pressure.depth,
            ..pressure
        };
    }

    fn end_click(&mut self) {
        self.click_until = None;
        if let Some(spring) = self.contacts.get_mut(&CLICK) {
            spring.goal = 0.0;
        }
    }

    fn step(&mut self, now: Instant) -> bool {
        if self.click_until.is_some_and(|deadline| now >= deadline) {
            self.end_click();
        }
        let time = self.last.map_or(1.0 / 60.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        let steps = (time * 240.0).ceil().clamp(1.0, 12.0) as usize;
        let dt = time.min(0.05) / steps as f32;
        let mut active = false;
        self.contacts.retain(|_, spring| {
            super::jelly::spring(
                &mut spring.pressure.depth,
                &mut spring.velocity,
                spring.goal,
                steps,
                dt,
            );
            let moving =
                (spring.pressure.depth - spring.goal).abs() > 0.018 || spring.velocity.abs() > 0.22;
            if !moving {
                spring.pressure.depth = spring.goal;
                spring.velocity = 0.0;
            }
            active |= moving;
            moving || spring.goal != 0.0
        });
        let active = active || self.click_until.is_some();
        self.last = active.then_some(now);
        active
    }
}

impl FenceViewState {
    pub(super) fn elastic_press(&mut self, down: bool) {
        if !down {
            self.elastic.end_click();
        } else if self.behavior.jelly_enabled() {
            let cursor = window::cursor_pos();
            let frame = window::window_rect(self.hwnd);
            let (w, h) = self.chrome_panel.size_px();
            let outline = self.rest_contour(w as f32, h as f32).points();
            let at = [
                (cursor.x - frame.left) as f32,
                (cursor.y - frame.top) as f32,
            ];
            let (point, outward) = contour::nearest_edge(&outline, at);
            let scale = self.scale();
            self.elastic.press(
                CLICK,
                Pressure {
                    point,
                    direction: mul(outward, -1.0),
                    depth: 3.6 * scale,
                    half_span: 7.0 * scale,
                    mode: PressureMode::Tap,
                },
                31.0 * scale,
            );
            self.elastic.click_until = Some(Instant::now() + std::time::Duration::from_millis(115));
        } else {
            return;
        }
        self.frames.request();
    }

    pub(super) fn tick_elastic(&mut self, now: Instant) -> bool {
        if !self.behavior.jelly_enabled() {
            self.elastic.contacts.clear();
            self.elastic.click_until = None;
        }
        // A frame may be requested while a target's view is borrowed. Its
        // contact lease still ends with the drag even if that view missed clear.
        if !self
            .behavior
            .elastic_windows
            .borrow()
            .contains(&(self.hwnd.0 as isize))
        {
            for (&key, spring) in &mut self.elastic.contacts {
                if key != CLICK {
                    spring.goal = 0.0;
                }
            }
        }
        if self.elastic.contacts.is_empty() && self.elastic.skin.is_none() {
            return false;
        }
        let active = self.elastic.step(now);
        let (w, h) = self.chrome_panel.size_px();
        let outline = self.rest_contour(w.max(1) as f32, h.max(1) as f32);
        let mut contacts: Vec<_> = self.elastic.contacts.iter().collect();
        contacts.sort_by_key(|(key, _)| **key);
        let pressures: Vec<_> = contacts
            .into_iter()
            .map(|(_, spring)| spring.pressure)
            .collect();
        let next = (!pressures.is_empty()).then(|| Skin::new(outline, pressures, self.scale()));
        if next != self.elastic.skin {
            let damage = self
                .elastic
                .skin
                .as_ref()
                .zip(next.as_ref())
                .and_then(|(old, new)| old.damage(new));
            self.elastic.skin = next;
            if let Err(error) = self.clip_elastic_plate() {
                tracing::debug!(%error, "elastic plate clip unavailable");
            }
            let began = Instant::now();
            if let Err(error) = self.draw_elastic_plate(damage.as_deref()) {
                tracing::debug!(%error, "elastic plate draw unavailable");
            }
            let plate = began.elapsed();
            self.update_elastic_shadow();
            tracing::trace!(
                target: "pecofence::render_timing",
                plate_us = plate.as_micros(),
                shadow_us = (began.elapsed() - plate).as_micros(),
                "elastic plate frame"
            );
        }
        active
    }

    pub(super) fn elastic_debug(&self) -> (usize, i32, bool) {
        (
            self.elastic.contacts.len(),
            self.elastic
                .contacts
                .values()
                .map(|s| (s.pressure.depth.abs() * 100.0).round() as i32)
                .max()
                .unwrap_or(0),
            self.motion.has_contour_clip(&self.chrome_panel.visual),
        )
    }

    fn clip_elastic_plate(&self) -> windows_core::Result<()> {
        let plate = &self.chrome_panel.visual;
        if let Some(skin) = self.elastic.skin.as_ref() {
            self.motion
                .clip_contour(plate, self.stack.contour_path(&skin.outline, 1.0)?)
        } else {
            self.motion.clear_clip(plate)
        }
    }

    fn update_elastic_shadow(&mut self) {
        if pecofence_core::brand::var_os("PECOFENCE_NO_SHADOW").is_some() {
            return;
        }
        if let Some(skin) = self.elastic.skin.as_ref() {
            let rect = self.behavior.frame_rect(self.hwnd);
            let fill = self.theme.glass_layer_fill;
            let rim = self.theme.glass_rim_top;
            self.elastic.clipped =
                self.shadow
                    .update_outline(rect, self.dpi, &skin.outline, fill, rim);
        } else if std::mem::take(&mut self.elastic.clipped) {
            self.shadow.invalidate();
            self.update_shadow_now();
        }
    }
}

fn apply(windows: &Windows, hwnd: isize, pressures: Vec<(ContactKey, Pressure, f32)>) {
    let Some(view) = windows.get(&hwnd).and_then(std::rc::Weak::upgrade) else {
        return;
    };
    let Ok(mut slot) = view.try_borrow_mut() else {
        return;
    };
    let Some(view) = slot.as_mut() else { return };
    view.elastic.set(pressures);
    view.frames.request();
}

pub(super) fn clear(behavior: &Behavior) {
    let painted = behavior.elastic_windows.take();
    if painted.is_empty() {
        return;
    }
    behavior.feedback_frames.request();
    let windows = behavior.fence_views.borrow();
    for hwnd in painted {
        apply(&windows, hwnd, Vec::new());
    }
}

fn present(behavior: &Behavior, loads: Loads) {
    if loads.is_empty() {
        clear(behavior);
        return;
    }
    let previous = behavior
        .elastic_windows
        .replace(loads.keys().copied().collect());
    let windows = behavior.fence_views.borrow();
    for id in previous {
        if !loads.contains_key(&id) {
            apply(&windows, id, Vec::new());
        }
    }
    for (id, pressures) in loads {
        apply(&windows, id, pressures);
    }
}

pub(super) fn show_contacts(behavior: &Behavior, response: &DragResponse) {
    present(behavior, contact_loads(response, behavior.jelly_enabled()));
}

pub(super) fn contact_loads(response: &DragResponse, enabled: bool) -> Loads {
    let mut loads = Loads::new();
    if !enabled {
        return loads;
    }
    for contact in &response.contacts {
        let (source, target) = contact.key;
        let hit = contact.hit;
        let pulling = contact.kind == ContactKind::Pull;
        let scale = contact.scale;
        let impulse = (contact.normal_speed * 0.067).clamp(0.0, 190.0 * scale);
        let direction = hit.normal;
        let depth = (hit.penetration
            + if pulling {
                0.0
            } else {
                dot(response.correction, direction)
            })
        .max(0.0);
        let mode = if pulling {
            PressureMode::Pull
        } else {
            PressureMode::Push
        };
        let depth = if !pulling && hit.penetration < 1.0 {
            depth + 0.6 * scale
        } else {
            depth
        };
        let (a_depth, b_depth) = if pulling {
            (0.30 * depth, 0.83 * depth)
        } else {
            let buildup = ((hit.penetration - depth) / (21.0 * scale)).clamp(0.0, 1.0);
            let visual_depth = depth + buildup * 7.0 * scale;
            (0.42 * visual_depth, 0.58 * visual_depth)
        };
        loads.entry(source).or_default().push((
            contact.key,
            Pressure {
                point: hit.moving,
                direction: mul(direction, -1.0),
                depth: a_depth,
                half_span: hit.half_span,
                mode,
            },
            impulse * 0.42,
        ));
        loads.entry(target).or_default().push((
            contact.key,
            Pressure {
                point: hit.other,
                direction,
                depth: b_depth,
                half_span: hit.half_span,
                mode,
            },
            impulse * 0.58,
        ));
    }
    loads
}

/// Tile proxies already resolve an exposed target and keep their own sprite
/// animation. The actual fence under the tile uses the same skin and spring.
pub(super) fn tile_contact(
    behavior: &Behavior,
    source: HWND,
    target: Option<HWND>,
    carried: Option<RECT>,
    source_radius: f32,
    at: (i32, i32),
) {
    let windows = behavior.fence_views.borrow();
    let load = target.zip(carried).and_then(|(target, rect)| {
        let id = target.0 as isize;
        let b = body(&windows, id, window::window_rect(target))?;
        let edge = (rect.right - rect.left).min(rect.bottom - rect.top);
        let radius = super::widget_tile_radius(edge as f32, source_radius);
        let a = Outline {
            bounds: [
                rect.left as f32,
                rect.top as f32,
                rect.right as f32,
                rect.bottom as f32,
            ],
            radii: [radius; 4],
        };
        let (point, direction, depth, span) = if target == source {
            let cursor = [at.0 as f32, at.1 as f32];
            let (point, normal) = contour::nearest_edge(&b.points, cursor);
            let reach = 38.0 * b.scale;
            let distance = dot(sub(cursor, point), normal);
            if !(-3.0 * b.scale..reach).contains(&distance) {
                return None;
            }
            let x = (distance / reach).clamp(0.0, 1.0);
            (point, normal, x * (1.0 - x) * 33.0 * b.scale, 8.0 * b.scale)
        } else {
            let hit = contour::contact(&a.points(), &b.points, [0.0; 2], 1.0 * b.scale, None)?;
            (
                hit.other,
                hit.normal,
                (hit.penetration * 0.45).min(11.0 * b.scale),
                hit.half_span,
            )
        };
        Some((
            id,
            Pressure {
                point: b.local(point),
                direction,
                depth,
                half_span: span,
                mode: PressureMode::Push,
            },
        ))
    });
    drop(windows);
    let mut loads = Loads::new();
    if let Some((id, pressure)) = load {
        loads.insert(id, vec![((source.0 as isize, id), pressure, 0.0)]);
    }
    present(behavior, loads);
}
