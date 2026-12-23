//! Screen-space drag contacts. Movement, snapping and release use the same
//! undeformed outlines regardless of whether visual feedback is enabled.
use super::*;
use pecofence_render::contour::{self, Outline, Point, add, dot, mul, sub};

type ViewRef = std::rc::Weak<RefCell<Option<FenceViewState>>>;
pub(super) type Windows = HashMap<isize, ViewRef>;
pub(super) type ContactKey = (isize, isize);

#[derive(Default)]
pub(crate) struct DragSession {
    previous: HashMap<isize, RECT>,
    input_at: Option<Instant>,
    normals: HashMap<ContactKey, Point>,
    pub(super) tile_target: Option<(HWND, HWND)>,
    rebound: HashMap<isize, RECT>,
}

impl FenceViewState {
    pub(super) fn rest_contour(&self, width: f32, height: f32) -> Outline {
        let top = (self.plate_inset_px as f32).clamp(0.0, (height - 1.0).max(0.0));
        let radius = self.theme.corner_radius * self.scale();
        let top_radius = if self.square_top_px() > 0 {
            0.0
        } else {
            radius
        };
        Outline {
            bounds: [0.0, top, width, height],
            radii: [top_radius, top_radius, radius, radius],
        }
    }
}

pub(super) fn rebound_position(behavior: &Behavior, source: HWND) -> Option<RECT> {
    behavior
        .drag_contacts
        .borrow()
        .rebound
        .get(&(source.0 as isize))
        .copied()
}

#[derive(Default)]
pub(super) struct DragResponse {
    pub(crate) touching: Option<HWND>,
    pub(super) correction: Point,
    pub(super) contacts: Vec<Contact>,
    axes: [bool; 2],
}

impl DragResponse {
    pub(super) fn correct(&self, rect: &mut RECT) {
        let [x, y] = self.correction.map(|n| n.round() as i32);
        rect.left += x;
        rect.right += x;
        rect.top += y;
        rect.bottom += y;
    }

    pub(super) fn free_snap(
        &self,
        before: RECT,
        rect: &mut RECT,
        guides: &mut Vec<crate::drag_guides::GuideLine>,
    ) {
        if self.axes[0] {
            rect.left = before.left;
            rect.right = before.right;
        }
        if self.axes[1] {
            rect.top = before.top;
            rect.bottom = before.bottom;
        }
        guides.retain(|line| !self.axes[usize::from(!line.vertical)]);
    }

    pub(super) fn axes(&self) -> [bool; 2] {
        self.axes
    }

    pub(super) fn follow_hosted(
        &self,
        behavior: &Behavior,
        hwnd: HWND,
        at: (i32, i32),
        mut raw: RECT,
        rect: &mut RECT,
        guides: &mut Vec<crate::drag_guides::GuideLine>,
    ) {
        if self.touching.is_none() {
            return;
        }
        self.correct(&mut raw);
        let old = *rect;
        self.free_snap(raw, rect, guides);
        if !super::hosted::hosted_contact_position(behavior, hwnd, at, *rect) {
            *rect = old;
            guides.clear();
        }
    }
}

fn origin_of(rect: RECT) -> Point {
    [rect.left as f32, rect.top as f32]
}

pub(super) struct Body {
    id: isize,
    rect: RECT,
    outline: Outline,
    pub(super) points: Vec<Point>,
    pub(super) scale: f32,
}

impl Body {
    fn new(id: isize, view: &FenceViewState, rect: RECT) -> Self {
        let outline = view
            .rest_contour(
                (rect.right - rect.left).max(1) as f32,
                (rect.bottom - rect.top).max(1) as f32,
            )
            .translated(origin_of(rect));
        Self {
            id,
            rect,
            outline,
            points: outline.points(),
            scale: view.scale(),
        }
    }

    pub(super) fn local(&self, point: Point) -> Point {
        sub(point, origin_of(self.rect))
    }
    fn minimum_extent(&self) -> f32 {
        let [l, t, r, b] = self.outline.bounds;
        (r - l).min(b - t)
    }
}

pub(super) fn body(windows: &Windows, id: isize, rect: RECT) -> Option<Body> {
    let view = windows.get(&id)?.upgrade()?;
    let view = view.try_borrow().ok()?;
    let view = view.as_ref()?;
    Some(Body::new(id, view, rect))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContactKind {
    Push,
    Pull,
}

/// Carried subtrees have already been excluded. Only the immediate parent
/// pulls on its child. Higher ancestors contain both and must not push.
fn contact_kind(
    entries: &HashMap<isize, WidgetWindow>,
    source: HWND,
    other: HWND,
) -> Option<ContactKind> {
    if entries
        .get(&(source.0 as isize))
        .and_then(|entry| entry.parent)
        == Some(other)
    {
        Some(ContactKind::Pull)
    } else if super::snap::within_fence(entries, source, other) {
        None
    } else {
        Some(ContactKind::Push)
    }
}

/// Contact points are relative to each window. The normal is shared.
pub(super) struct Contact {
    pub key: ContactKey,
    pub hit: contour::Contact,
    pub kind: ContactKind,
    pub scale: f32,
    pub normal_speed: f32,
    limit: f32,
}

impl Contact {
    fn new(
        a: &Body,
        b: &Body,
        mut hit: contour::Contact,
        kind: ContactKind,
        normal_speed: f32,
    ) -> Self {
        hit.moving = a.local(hit.moving);
        hit.other = b.local(hit.other);
        Self {
            key: (a.id, b.id),
            hit,
            kind,
            scale: b.scale,
            normal_speed,
            limit: (a.minimum_extent().min(b.minimum_extent()) * 0.35).min(13.0 * b.scale),
        }
    }
}

impl DragSession {
    /// Take the first pre-contact rectangle once per gesture. A parent being
    /// pulled across its own edge never pushes its child or changes its landing.
    fn resolve(
        &mut self,
        contacts: Vec<Contact>,
        position: impl Fn(isize) -> RECT,
    ) -> DragResponse {
        self.normals = contacts.iter().map(|c| (c.key, c.hit.normal)).collect();
        let mut result = DragResponse::default();
        for c in contacts.iter().filter(|c| c.kind == ContactKind::Push) {
            let (source, other) = c.key;
            self.rebound
                .entry(source)
                .or_insert_with(|| position(source));
            result.touching.get_or_insert(HWND(other as _));
            for (axis, normal) in result.axes.iter_mut().zip(c.hit.normal) {
                *axis |= normal.abs() > 0.3;
            }
        }
        // Resolve simultaneous contacts together, allowing only shallow overlap.
        for _ in 0..3 {
            for c in contacts.iter().filter(|c| c.kind == ContactKind::Push) {
                let normal = c.hit.normal;
                let excess =
                    (c.hit.penetration + dot(result.correction, normal) - c.limit).max(0.0);
                result.correction = sub(result.correction, mul(normal, excess));
            }
        }
        result.contacts = contacts;
        result
    }
}

fn near(rect: RECT, other: RECT, previous: RECT, slop: i32) -> bool {
    rect.left.min(previous.left) <= other.right + slop
        && rect.right.max(previous.right) >= other.left - slop
        && rect.top.min(previous.top) <= other.bottom + slop
        && rect.bottom.max(previous.bottom) >= other.top - slop
}

/// Uses the painted parent contour when a hosted fence is pulled across it.
/// A panel moving wholly inside its own group does not push against the group.
fn pull(parent: &Body, moving: &Body, pointer: Point) -> Option<contour::Contact> {
    let (edge, outward) = contour::nearest_edge(&parent.points, pointer);
    let delta = sub(pointer, edge);
    let distance = dot(delta, delta).sqrt();
    let pulling = dot(outward, delta) >= 0.0;
    if !pulling || distance > 56.0 * parent.scale {
        return None;
    }
    let normal = if distance > 0.01 {
        mul(delta, distance.recip())
    } else {
        outward
    };
    let amount =
        (distance / (14.0 * parent.scale)).min(1.0) * (1.0 - distance / (56.0 * parent.scale));
    Some(contour::Contact {
        normal,
        moving: contour::nearest_point(&moving.points, edge),
        other: edge,
        penetration: amount * 12.0 * parent.scale,
        half_span: 14.0 * parent.scale,
    })
}

pub(super) fn drag_selection(
    behavior: &Behavior,
    hwnd: HWND,
    rect: RECT,
    start: RECT,
    members: &[GroupMember],
    point: (i32, i32),
) -> DragResponse {
    let dx = rect.left - start.left;
    let dy = rect.top - start.top;
    let moving: Vec<_> = std::iter::once((hwnd, rect))
        .chain(members.iter().map(|member| {
            let r = member.start;
            (
                member.hwnd,
                RECT {
                    left: r.left + dx,
                    top: r.top + dy,
                    right: r.right + dx,
                    bottom: r.bottom + dy,
                },
            )
        }))
        .collect();
    drag(behavior, &moving, point)
}

fn drag(behavior: &Behavior, moving: &[(HWND, RECT)], point: (i32, i32)) -> DragResponse {
    let windows = behavior.fence_views.borrow();
    let entries = behavior.widget_windows.borrow();
    let mut session = behavior.drag_contacts.borrow_mut();
    let bodies: Vec<_> = moving
        .iter()
        .filter_map(|&(hwnd, rect)| body(&windows, hwnd.0 as isize, rect))
        .collect();
    let z = desktop::top_level_windows();
    let now = Instant::now();
    let dt = session.input_at.replace(now).map_or(1.0 / 60.0, |old| {
        now.saturating_duration_since(old)
            .as_secs_f32()
            .clamp(0.008, 0.050)
    });
    let mut contacts = Vec::new();
    for &hwnd in &z {
        let id = hwnd.0 as isize;
        if !windows.contains_key(&id)
            || moving
                .iter()
                .any(|&(source, _)| super::snap::within_fence(&entries, hwnd, source))
            || !desktop::has_visible_surface(hwnd)
        {
            continue;
        }
        let rect = window::window_rect(hwnd);
        for a in &bodies {
            let Some(kind) = contact_kind(&entries, HWND(a.id as _), hwnd) else {
                continue;
            };
            let parent = kind == ContactKind::Pull;
            let previous = session.previous.get(&a.id).copied().unwrap_or(a.rect);
            let retained = session.normals.get(&(a.id, id)).copied();
            if retained.is_none() && !near(a.rect, rect, previous, 8) && !parent {
                continue;
            }
            let Some(b) = body(&windows, id, rect) else {
                continue;
            };
            let hit = if parent {
                pull(&b, a, [point.0 as f32, point.1 as f32])
            } else {
                contour::contact(
                    &a.points,
                    &b.points,
                    sub(origin_of(previous), origin_of(a.rect)),
                    if retained.is_some() {
                        5.0 * b.scale
                    } else {
                        0.9 * b.scale
                    },
                    retained,
                )
            };
            let Some(hit) = hit else { continue };
            if !parent && !exposed(&z, moving, hwnd, hit) {
                continue;
            }
            let normal_speed = dot(sub(origin_of(a.rect), origin_of(previous)), hit.normal) / dt;
            contacts.push(Contact::new(a, &b, hit, kind, normal_speed));
        }
    }
    session.previous = bodies.iter().map(|a| (a.id, a.rect)).collect();
    session.resolve(contacts, |id| window::window_rect(HWND(id as _)))
}

fn exposed(
    windows: &[HWND],
    moving: &[(HWND, RECT)],
    candidate: HWND,
    contact: contour::Contact,
) -> bool {
    let tangent = [-contact.normal[1], contact.normal[0]];
    let base = add(contact.other, mul(contact.normal, 2.0));
    [0.0, contact.half_span * 0.6, -contact.half_span * 0.6]
        .into_iter()
        .any(|offset| {
            let point = add(base, mul(tangent, offset)).map(|x| x.round() as i32);
            let at = (point[0], point[1]);
            let hit = desktop::root_ancestor(desktop::window_from_point(at.0, at.1));
            if hit == candidate {
                return true;
            }
            if !super::snap::pass_through(hit) && !moving.iter().any(|(window, _)| *window == hit) {
                return false;
            }
            // Each selected source is in the same drag. Walk under all of them.
            super::snap::surface_beneath(windows, hit, at, |hwnd| {
                moving.iter().any(|(window, _)| *window == hwnd)
            }) == Some(candidate)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fence_window::elastic::contact_loads;
    use crate::layout::clearance;

    fn panel(id: isize, left: i32, top: i32) -> Body {
        let rect = RECT {
            left,
            top,
            right: left + 100,
            bottom: top + 100,
        };
        let outline = Outline {
            bounds: [
                left as f32,
                top as f32,
                rect.right as f32,
                rect.bottom as f32,
            ],
            radii: [10.0; 4],
        };
        Body {
            id,
            rect,
            outline,
            points: outline.points(),
            scale: 1.0,
        }
    }

    #[test]
    fn feedback_never_changes_the_drag_snap_or_landing() {
        let start = panel(1, 30, 30);
        let right = panel(2, 150, 75);
        let bottom = panel(3, 75, 150);
        let work = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 480,
        };
        let run = |enabled: [bool; 2]| {
            let mut session = DragSession::default();
            let mut held = start.rect;
            let mut positions = Vec::new();
            for (step, on) in enabled.into_iter().enumerate() {
                let a = panel(1, 80, if step == 0 { 30 } else { 80 });
                let contacts = [&right, &bottom]
                    .into_iter()
                    .filter_map(|b| {
                        let hit = contour::contact(&a.points, &b.points, [0.0; 2], 1.0, None)?;
                        Some(Contact::new(&a, b, hit, ContactKind::Push, 25.0))
                    })
                    .collect();
                let response = session.resolve(contacts, |_| held);
                assert_eq!(response.axes(), [true, step == 1]);
                assert!(response.touching.is_some());
                let loads = contact_loads(&response, on);
                assert_eq!(loads.len(), if on { step + 2 } else { 0 });
                held = a.rect;
                response.correct(&mut held);
                assert!(held.left < a.rect.left);
                let mut snapped = panel(1, held.left + 2, held.top + 2).rect;
                response.free_snap(held, &mut snapped, &mut Vec::new());
                assert_eq!(snapped.left, held.left);
                assert_eq!(snapped.top, held.top + if step == 0 { 2 } else { 0 });
                positions.push(snapped);
            }
            let origin = session.rebound[&1];
            assert_eq!(origin, start.rect);
            let others = [right.rect, bottom.rect];
            let landed =
                clearance::rebound_spot(&held, Default::default(), &others, &work, true, 8, origin)
                    .unwrap();
            assert!(
                others
                    .iter()
                    .all(|other| !clearance::overlaps(&landed, other, 0))
            );
            (positions, landed)
        };
        let baseline = run([true, true]);
        for switches in [[false, false], [true, false], [false, true]] {
            assert_eq!(run(switches), baseline);
        }
    }

    #[test]
    fn nested_panels_pull_only_the_immediate_parent_and_push_their_siblings() {
        let hwnd = |id: usize| HWND(id as _);
        let entries = [
            (1, None),
            (2, Some(1)),
            (3, Some(2)),
            (4, Some(3)),
            (5, Some(3)),
        ]
        .into_iter()
        .map(|(id, parent)| {
            (
                id,
                WidgetWindow {
                    fence: pecofence_core::FenceId::nil(),
                    widget: false,
                    movable: true,
                    parent: parent.map(hwnd),
                    accepts_widgets: true,
                    hosted: parent.is_some(),
                    panel_slot: None,
                },
            )
        })
        .collect();
        for ancestor in [1, 2] {
            assert_eq!(contact_kind(&entries, hwnd(4), hwnd(ancestor)), None);
        }
        assert_eq!(
            contact_kind(&entries, hwnd(4), hwnd(3)),
            Some(ContactKind::Pull)
        );
        assert_eq!(
            contact_kind(&entries, hwnd(4), hwnd(5)),
            Some(ContactKind::Push)
        );
        let child = panel(4, 30, 0);
        let parent = panel(3, 0, 0);
        let hit = pull(&parent, &child, [112.0, 50.0]).unwrap();
        let mut session = DragSession::default();
        let response = session.resolve(
            vec![Contact::new(&child, &parent, hit, ContactKind::Pull, 0.0)],
            |_| panic!("pull requested a rebound"),
        );
        assert_eq!(contact_loads(&response, true).len(), 2);
        assert!(contact_loads(&response, false).is_empty());
        assert_eq!(response.axes(), [false; 2]);
        assert_eq!(response.correction, [0.0; 2]);
        assert!(session.rebound.is_empty());
    }
}
