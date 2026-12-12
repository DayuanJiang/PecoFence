//! Geometry for a panel moving inside its own group. The position is local to the
//! group's content, while hit-testing and alignment guides use native screen pixels.
use super::panel_layout::PanelLayout;
use super::*;
use crate::drag_guides::GuideLine;
use crate::layout::clearance::{axis_span, nearest_free};
use pecofence_platform::POINT;
use std::collections::HashSet;
use std::rc::Weak;

const MIN_PANEL_INSET_DIP: f32 = 8.0;
/// Modifiers sampled on the last move/size frame, including stationary drags.
#[derive(Clone, Copy, Default)]
pub(crate) struct DragState {
    owner: Option<HWND>,
    alt: bool,
    equal: bool,
    pub(super) axes: SizingEdges,
}
impl DragState {
    pub(super) fn sample(hwnd: HWND) -> Self {
        Self {
            owner: Some(hwnd),
            alt: window::key_down_async(msg::VK_MENU),
            equal: super::spacing::equal_key(),
            axes: SizingEdges::default(),
        }
    }

    /// Use the displacement from the original press, not from the previous
    /// frame. A stationary hold or a small cross-axis tremor keeps its rulers.
    pub(super) fn moving(hwnd: HWND, start: (i32, i32), point: (i32, i32)) -> Self {
        let (dx, dy) = window::drag_threshold();
        let horizontal = start.0.abs_diff(point.0) > dx as u32;
        let vertical = start.1.abs_diff(point.1) > dy as u32;
        Self {
            axes: SizingEdges {
                left: horizontal,
                right: horizontal,
                top: vertical,
                bottom: vertical,
            },
            ..Self::sample(hwnd)
        }
    }
    pub(crate) fn tracks(self, hwnd: HWND) -> bool {
        self.owner == Some(hwnd)
    }
    pub(super) fn modifier_changed(self, hwnd: HWND) -> bool {
        self.tracks(hwnd)
            && (self.alt != window::key_down_async(msg::VK_MENU)
                || self.equal != super::spacing::equal_key())
    }
}
#[derive(Default)]
pub(super) struct DragFeedback {
    pub lines: Vec<GuideLine>,
    peers: Vec<RECT>,
    bounds: Option<RECT>,
}

pub(super) fn show_hosted_guides(
    behavior: &Behavior,
    hwnd: HWND,
    placed: RECT,
    feedback: &DragFeedback,
    sizing: Option<SizingEdges>,
) {
    if feedback.bounds.is_none() {
        show_guides(behavior, hwnd, &feedback.lines);
        return;
    }
    show_distances(
        behavior,
        hwnd,
        placed,
        &feedback.peers,
        feedback.bounds,
        sizing,
        &feedback.lines,
    );
}

/// The uncompressed arrangement at the start of a resize. Preferred rectangles
/// stay in screen coordinates during the gesture; the saved values use local DIPs.
#[derive(Debug)]
pub(crate) struct GroupBasis {
    pub layout: PanelLayout,
    pub group: FenceId,
    pub host: RECT,
    pub dpi: u32,
    pub automatic: bool,
}

impl GroupBasis {
    pub fn growing(&self, rect: RECT) -> bool {
        self.automatic
            && rect.right - rect.left >= self.host.right - self.host.left
            && rect.bottom - rect.top >= self.host.bottom - self.host.top
    }
    pub fn offset(&self, root: bool, rect: RECT) -> [i32; 2] {
        if root {
            [0, 0]
        } else {
            [rect.left - self.host.left, rect.top - self.host.top]
        }
    }
}

impl Behavior {
    pub(super) fn has_panel_children(&self, hwnd: HWND) -> bool {
        self.widget_canvases
            .borrow()
            .get(&(hwnd.0 as isize))
            .is_some_and(Canvas::has_panels)
    }

    /// The first WM_SIZING may not arrive until the pointer moves.
    pub(super) fn begin_resize_guides(&self, hwnd: HWND, grip: usize) {
        self.group_resize_grip.set(Some((hwnd, grip)));
        self.refresh_group_margins();
        if !self.magnets.settings.get().smart.distances {
            return;
        }
        let entry = self
            .widget_windows
            .borrow()
            .get(&(hwnd.0 as isize))
            .copied();
        let Some(parent) = entry
            .filter(|e| e.panel_slot.is_some())
            .and_then(|e| e.parent)
        else {
            let rect = window::window_rect(hwnd);
            show_distances(
                self,
                hwnd,
                rect,
                &other_fence_rects(self, hwnd, &[]),
                work_area_under(&rect),
                Some(SizingEdges::from_wmsz(grip)),
                &[],
            );
            return;
        };
        let canvases = self.widget_canvases.borrow();
        let Some(canvas) = canvases.get(&(parent.0 as isize)) else {
            return;
        };
        let feedback = DragFeedback {
            peers: canvas.sibling_rects(hwnd),
            bounds: Some(canvas.host),
            lines: Vec::new(),
        };
        drop(canvases);
        show_hosted_guides(
            self,
            hwnd,
            window::window_rect(hwnd),
            &feedback,
            Some(SizingEdges::from_wmsz(grip)),
        );
    }

    /// Sample after child placement so that compressed panels and the host
    /// border are measured in the same frame and in physical screen pixels.
    pub(crate) fn refresh_group_margins(&self) {
        self.update_drag_guides(|guides| {
            let Some((hwnd, grip)) = self.group_resize_grip.get() else {
                return;
            };
            let canvases = self.widget_canvases.borrow();
            let canvas = canvases
                .get(&(hwnd.0 as isize))
                .filter(|c| self.magnets.settings.get().smart.distances && c.has_panels());
            let mut margins = Vec::new();
            let mut stack = None;
            let mut dpi = 96;
            if let Some(c) = canvas {
                let rects: Vec<_> = c.panels.iter().map(|p| p.rect).collect();
                margins =
                    super::spacing::group_measures(c.host, &rects, SizingEdges::from_wmsz(grip));
                stack = c
                    .view
                    .upgrade()
                    .and_then(|v| v.try_borrow().ok()?.as_ref().map(|v| v.stack.clone()));
                dpi = c.dpi;
            }
            // A transient borrow during layout must not clear the fixed side.
            if canvas.is_some() && stack.is_none() {
                return;
            }
            drop(canvases);
            guides.show_margins(&margins, stack.as_deref(), dpi);
        });
    }
}

pub(super) fn begin_group_resize(behavior: &Behavior, hwnd: HWND) {
    let canvases = behavior.widget_canvases.borrow();
    let mut bases = behavior.group_resize.borrow_mut();
    bases.clear();
    let mut pending = vec![hwnd];
    while let Some(member) = pending.pop() {
        let key = member.0 as isize;
        if !bases.contains_key(&key)
            && let Some(canvas) = canvases.get(&key)
            && let Some(basis) = &canvas.basis
        {
            bases.insert(key, Rc::clone(basis));
            pending.extend(canvas.panels.iter().map(|p| p.hwnd));
        }
    }
}

pub(super) fn end_group_resize(
    behavior: &Behavior,
    root: HWND,
    commit: bool,
    queue: &CommandQueue,
) {
    let bases = std::mem::take(&mut *behavior.group_resize.borrow_mut());
    if !commit {
        return;
    }
    for (key, basis) in bases {
        let hwnd = HWND(key as _);
        let rect = window::window_rect(hwnd);
        if basis.growing(rect) || rect == basis.host {
            continue;
        }
        let offset = basis.offset(hwnd == root, rect);
        let canvases = behavior.widget_canvases.borrow();
        let Some(canvas) = canvases.get(&key) else {
            continue;
        };
        // The compositor can deliver the final WM_SIZE before the next app frame.
        let origin = [
            rect.left + canvas.content.left - canvas.host.left,
            rect.top + canvas.content.top - canvas.host.top,
        ];
        let scale = basis.dpi.max(96) as f32 / 96.0;
        let members = basis
            .layout
            .panels
            .iter()
            .map(|p| {
                let r = p.preferred;
                (
                    p.id,
                    [
                        (r.left + offset[0] - origin[0]) as f32 / scale,
                        (r.top + offset[1] - origin[1]) as f32 / scale,
                    ],
                    [
                        (r.right - r.left) as f32 / scale,
                        (r.bottom - r.top) as f32 / scale,
                    ],
                )
            })
            .collect();
        queue.push(Command::StoreGroupLayout {
            group: basis.group,
            members,
        });
    }
}

pub(crate) struct Canvas {
    pub host: RECT,
    pub basis: Option<Rc<GroupBasis>>,
    pub split: bool,
    pub group: FenceId,
    pub area: RECT,
    pub dpi: u32,
    content: RECT,
    panels: Vec<HostedPanel>,
    view: Weak<RefCell<Option<FenceViewState>>>,
    locked: bool,
}

struct HostedPanel {
    id: FenceId,
    hwnd: HWND,
    rect: RECT,
    view: Weak<RefCell<Option<FenceViewState>>>,
}

#[derive(Default)]
struct IconGrid {
    centres: Vec<[i32; 2]>,
    icons: Vec<RECT>,
    cells: Vec<RECT>,
}

impl Canvas {
    pub(crate) fn new(host: &FenceWindow, group: FenceId, locked: bool) -> Self {
        let content = host.content_screen_rect();
        let area = host.view.borrow().as_ref().map_or_else(
            || {
                panel_area(
                    content,
                    GridMetrics::for_icon_size(48, 2),
                    host.dpi().max(96) as f32 / 96.0,
                    &[],
                )
            },
            |view| {
                padded_area(
                    content,
                    view.grid_metrics(),
                    view.scale(),
                    &icon_grid(view).icons,
                    view.behavior.magnets.spacing(view.hwnd).padding,
                )
            },
        );
        Self {
            host: host.rect(),
            basis: None,
            split: false,
            group,
            area,
            dpi: host.dpi(),
            content,
            panels: Vec::new(),
            view: Rc::downgrade(&host.view),
            locked,
        }
    }

    pub(crate) fn layout_area(&self, split: bool) -> RECT {
        let mut area = self.area;
        if split {
            area.top += (area.bottom - area.top) / 2;
        }
        area
    }

    pub(crate) fn group_minimum(&self) -> Option<[i32; 2]> {
        let min = self.basis.as_ref()?.layout.minimum();
        Some([
            min[0] + (self.host.right - self.host.left) - (self.area.right - self.area.left),
            min[1] * if self.split { 2 } else { 1 } + (self.host.bottom - self.host.top)
                - (self.area.bottom - self.area.top),
        ])
    }

    pub(crate) fn preferred_rect(&self, position: [f32; 2], size: [f32; 2]) -> RECT {
        let scale = self.dpi.max(96) as f32 / 96.0;
        let left = self.content.left + (position[0] * scale).round() as i32;
        let top = self.content.top + (position[1] * scale).round() as i32;
        RECT {
            left,
            top,
            right: left + ((size[0] * scale).round() as i32).max(1),
            bottom: top + ((size[1] * scale).round() as i32).max(1),
        }
    }

    pub(crate) fn add_panel(&mut self, window: &FenceWindow, rect: RECT) {
        self.panels.push(HostedPanel {
            id: window.id,
            hwnd: window.hwnd(),
            rect,
            view: Rc::downgrade(&window.view),
        });
    }

    /// Editing one child while compressed makes the visible arrangement the
    /// new starting point. Mixing edited coordinates with old preferred sibling
    /// coordinates could otherwise place two panels in the same slot.
    pub(crate) fn compressed_members(&self) -> Option<Vec<(FenceId, [f32; 2], [f32; 2])>> {
        let basis = self.basis.as_ref()?;
        if self.panels.iter().all(|panel| {
            basis
                .layout
                .panels
                .iter()
                .any(|p| p.id == panel.id && p.preferred == panel.rect)
        }) {
            return None;
        }
        let scale = self.dpi.max(96) as f32 / 96.0;
        Some(
            self.panels
                .iter()
                .map(|p| {
                    let r = p.rect;
                    (
                        p.id,
                        self.position_of(r),
                        [
                            (r.right - r.left) as f32 / scale,
                            (r.bottom - r.top) as f32 / scale,
                        ],
                    )
                })
                .collect(),
        )
    }

    pub(crate) fn has_panels(&self) -> bool {
        !self.panels.is_empty()
    }

    fn magnets<'a>(&self, behavior: &'a Behavior, hwnd: HWND) -> magnets::Plan<'a> {
        behavior.magnets.plan(
            hwnd,
            self.dpi,
            &[],
            self.panels
                .iter()
                .filter(|p| p.hwnd != hwnd)
                .map(|p| p.hwnd),
        )
    }

    fn sibling_rects(&self, hwnd: HWND) -> Vec<RECT> {
        self.panels
            .iter()
            .filter(|p| p.hwnd != hwnd)
            .map(|p| p.rect)
            .collect()
    }

    fn grid(&self) -> IconGrid {
        self.view
            .upgrade()
            .and_then(|view| {
                let view = view.try_borrow().ok()?;
                Some(icon_grid(view.as_ref()?))
            })
            .unwrap_or_default()
    }

    pub(crate) fn obstacles(&self, source: HWND) -> Vec<RECT> {
        let mut cells = self.grid().cells;
        cells.extend(
            self.panels
                .iter()
                .filter(|panel| panel.hwnd != source)
                .map(|panel| panel.rect),
        );
        cells
    }

    pub(crate) fn position_of(&self, rect: RECT) -> [f32; 2] {
        let scale = self.dpi.max(96) as f32 / 96.0;
        [
            (rect.left - self.content.left) as f32 / scale,
            (rect.top - self.content.top) as f32 / scale,
        ]
    }

    pub(crate) fn rect_at(&self, position: [f32; 2], size: RECT) -> RECT {
        let scale = self.dpi.max(96) as f32 / 96.0;
        let offset =
            |value: f32, extent: i32| ((value * scale).round() as i32).clamp(0, extent.max(0));
        rect_at(
            size,
            self.content.left + offset(position[0], self.content.right - self.content.left),
            self.content.top + offset(position[1], self.content.bottom - self.content.top),
        )
    }

    pub(crate) fn resize_area(&self, source: HWND, rect: RECT) -> RECT {
        let mut area = self.area;
        for other in self.obstacles(source) {
            if other.top < rect.bottom && other.bottom > rect.top {
                if other.right <= rect.left {
                    area.left = area.left.max(other.right);
                }
                if other.left >= rect.right {
                    area.right = area.right.min(other.left);
                }
            }
            if other.left < rect.right && other.right > rect.left {
                if other.bottom <= rect.top {
                    area.top = area.top.max(other.bottom);
                }
                if other.top >= rect.bottom {
                    area.bottom = area.bottom.min(other.top);
                }
            }
        }
        area
    }
}

/// Stop a panel midway through the gutter beside an outer icon column. Where
/// that column/row is empty, keep the nominal gutter so sparse grids don't
/// use up the canvas. A tiny host can have no room for a panel at all.
pub(crate) fn panel_area(content: RECT, metrics: GridMetrics, scale: f32, icons: &[RECT]) -> RECT {
    let gutter_x = (metrics.pad_x + (metrics.cell_w - metrics.icon) * 0.5) * scale;
    let gutter_y = (metrics.pad_y + metrics.icon_top) * scale;
    let side = |nominal: f32, distance: Option<i32>| {
        let gutter = distance
            .map(|px| px as f32)
            .filter(|px| *px >= 0.0 && *px <= nominal * 2.0)
            .unwrap_or(nominal);
        (gutter * 0.5)
            .round()
            .max((MIN_PANEL_INSET_DIP * scale).ceil()) as i32
    };
    let left = side(gutter_x, icons.iter().map(|r| r.left - content.left).min());
    let right = side(
        gutter_x,
        icons.iter().map(|r| content.right - r.right).min(),
    );
    let top = side(gutter_y, icons.iter().map(|r| r.top - content.top).min());
    // The bottom icon edge has its label under it. Keep the nominal inset.
    let bottom = side(gutter_y, None);
    let left = content.left + left;
    let top = content.top + top;
    RECT {
        left,
        top,
        right: (content.right - right).max(left),
        bottom: (content.bottom - bottom).max(top),
    }
}

pub(crate) fn padded_area(
    content: RECT,
    metrics: GridMetrics,
    scale: f32,
    icons: &[RECT],
    padding: Option<[f32; 4]>,
) -> RECT {
    let Some(padding) = padding else {
        return panel_area(content, metrics, scale, icons);
    };
    let [top, right, bottom, left] = padding.map(|n| (n * scale).round() as i32);
    let left = content.left + left;
    let top = content.top + top;
    RECT {
        left,
        top,
        right: (content.right - right).max(left),
        bottom: (content.bottom - bottom).max(top),
    }
}

fn view_panel_area(view: &FenceViewState, window: RECT) -> RECT {
    padded_area(
        RECT {
            left: window.left + view.content_x,
            top: window.top + view.content_y,
            ..window
        },
        view.grid_metrics(),
        view.scale(),
        &icon_grid(view).icons,
        view.behavior.magnets.spacing(view.hwnd).padding,
    )
}

fn intersect(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}

fn temporary_clip(window: RECT, area: RECT) -> Option<RECT> {
    let visible = intersect(window, area);
    (visible != window).then_some(RECT {
        left: visible.left - window.left,
        top: visible.top - window.top,
        right: visible.right - window.left,
        bottom: visible.bottom - window.top,
    })
}

impl Canvas {
    /// Reapply ancestor bounds after the layout pass, including when a panel
    /// could not be moved this frame. Clearing every clip would expose it at
    /// its previous bounds until the next parent resize.
    pub(crate) fn clip_layout(
        canvases: &HashMap<isize, Canvas>,
        moving: Option<HWND>,
    ) -> HashSet<isize> {
        let hosted: HashSet<_> = canvases
            .values()
            .flat_map(|canvas| canvas.panels.iter())
            .map(|panel| panel.hwnd.0 as isize)
            .collect();
        for (&hwnd, canvas) in canvases {
            if !hosted.contains(&hwnd) {
                clip_panels(
                    canvases,
                    HWND(hwnd as _),
                    canvas.area,
                    moving,
                    canvases.len(),
                );
            }
        }
        hosted
    }
}

fn clip_panels(
    canvases: &HashMap<isize, Canvas>,
    host: HWND,
    area: RECT,
    moving: Option<HWND>,
    remaining: usize,
) {
    if remaining == 0 {
        return;
    }
    let Some(canvas) = canvases.get(&(host.0 as isize)) else {
        return;
    };
    for panel in &canvas.panels {
        let Some(view) = panel.view.upgrade() else {
            continue;
        };
        let Ok(mut view) = view.try_borrow_mut() else {
            continue;
        };
        let Some(view) = view.as_mut() else {
            continue;
        };
        let window = window::window_rect(panel.hwnd);
        let carried = moving == Some(panel.hwnd)
            || view
                .remote_drag
                .as_ref()
                .is_some_and(|drag| drag.hwnd == panel.hwnd && drag.started);
        view.set_hosted_clip(if carried {
            None
        } else {
            temporary_clip(window, area)
        });
        if canvases.contains_key(&(panel.hwnd.0 as isize)) {
            let local = view_panel_area(view, window);
            let allowed = if carried {
                local
            } else {
                intersect(local, area)
            };
            clip_panels(canvases, panel.hwnd, allowed, moving, remaining - 1);
        }
    }
}

impl FenceViewState {
    /// Windows can present the new outer rectangle before the app's next frame.
    pub(super) fn hosted_parent_resized(&self) {
        let Ok(canvases) = self.behavior.widget_canvases.try_borrow() else {
            return;
        };
        if canvases.contains_key(&(self.hwnd.0 as isize)) {
            let area = view_panel_area(self, window::window_rect(self.hwnd));
            let moving = self
                .behavior
                .size_move
                .borrow()
                .as_ref()
                .filter(|m| m.moving)
                .map(|m| m.hwnd);
            clip_panels(&canvases, self.hwnd, area, moving, canvases.len());
            self.frames.request();
        }
    }

    pub(super) fn set_hosted_clip(&mut self, clip: Option<RECT>) {
        if self.hosted_clip == clip {
            return;
        }
        self.hosted_clip = clip;
        let visible = if let Some(r) = clip {
            r.right > r.left
                && r.bottom > r.top
                && self
                    .motion
                    .clip_rect(
                        &self.hosted_viewport,
                        r.left as f32,
                        r.top as f32,
                        (r.right - r.left) as f32,
                        (r.bottom - r.top) as f32,
                    )
                    .is_ok()
        } else {
            let _ = self.motion.clear_clip(&self.hosted_viewport);
            true
        };
        self.hosted_viewport.set_visible(visible);
        self.apply_shadow_alpha(Instant::now());
    }
}

fn icon_grid(view: &FenceViewState) -> IconGrid {
    let (w, h) = view.content_size_px();
    let scale = view.scale();
    let mut result = IconGrid::default();
    let layout = view.layout(w as f32 / scale);
    let origin = window::client_to_screen(
        view.hwnd,
        POINT {
            x: view.content_x,
            y: view.content_y,
        },
    );
    let viewport = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + w,
        bottom: origin.y + h,
    };
    let header = match &layout {
        ItemLayout::Grid(_) => 0.0,
        ItemLayout::Rows { metrics, .. } => metrics.header_h,
    };
    for index in 0..view.items.len() {
        let c = layout.cell(index);
        let y = c.y - view.scroll_y + header;
        let screen = |x: f32, y: f32| {
            [
                origin.x + (x * scale).round() as i32,
                origin.y + (y * scale).round() as i32,
            ]
        };
        let [left, top] = screen(c.x, y);
        let [right, bottom] = screen(c.x + c.w, y + c.h);
        let cell = RECT {
            left: left.max(viewport.left),
            top: top.max(viewport.top),
            right: right.min(viewport.right),
            bottom: bottom.min(viewport.bottom),
        };
        if cell.left >= cell.right || cell.top >= cell.bottom {
            continue;
        }
        if let Some(last) = result.cells.last_mut()
            && last.top == cell.top
            && last.bottom == cell.bottom
            && last.right == cell.left
        {
            last.right = cell.right;
        } else {
            result.cells.push(cell);
        }
        if let ItemLayout::Grid(grid) = &layout {
            let centre = screen(
                c.x + c.w / 2.0,
                y + grid.metrics.icon_top + grid.metrics.icon / 2.0,
            );
            if contains(viewport, (centre[0], centre[1])) {
                result.centres.push(centre);
            }
            let x = c.x + (c.w - grid.metrics.icon) / 2.0;
            let y = y + grid.metrics.icon_top;
            let [left, top] = screen(x, y);
            let [right, bottom] = screen(x + grid.metrics.icon, y + grid.metrics.icon);
            let clip = RECT {
                left: left.max(viewport.left),
                top: top.max(viewport.top),
                right: right.min(viewport.right),
                bottom: bottom.min(viewport.bottom),
            };
            if clip.left < clip.right && clip.top < clip.bottom {
                result.icons.push(clip);
            }
        }
    }
    result
}

pub(super) fn icon_centres(view: &FenceViewState) -> Vec<[i32; 2]> {
    icon_grid(view).centres
}

fn contains(area: RECT, point: (i32, i32)) -> bool {
    point.0 >= area.left && point.0 < area.right && point.1 >= area.top && point.1 < area.bottom
}

pub(crate) fn panel_fits(rect: RECT, area: RECT, occupied: &[RECT]) -> bool {
    crate::layout::clearance::fits(&rect, &area, occupied)
}

pub(crate) fn locate_panel(wanted: RECT, area: RECT, occupied: &[RECT]) -> Option<RECT> {
    if panel_fits(wanted, area, occupied) {
        return Some(wanted);
    }
    if area.left >= area.right || area.top >= area.bottom {
        return None;
    }
    let rect = RECT {
        right: wanted
            .left
            .saturating_add((wanted.right - wanted.left).min(area.right - area.left)),
        bottom: wanted
            .top
            .saturating_add((wanted.bottom - wanted.top).min(area.bottom - area.top)),
        ..wanted
    };
    nearest_free(&rect, occupied, &area, 0)
}

fn rect_at(rect: RECT, left: i32, top: i32) -> RECT {
    RECT {
        left,
        top,
        right: left.saturating_add(rect.right - rect.left),
        bottom: top.saturating_add(rect.bottom - rect.top),
    }
}

fn best_axis(
    axis: usize,
    moving: &[[i32; 2]],
    fixed: &[[i32; 2]],
    limit: i32,
) -> Option<([i32; 2], [i32; 2])> {
    let across = 1 - axis;
    moving
        .iter()
        .flat_map(|a| fixed.iter().map(move |b| (a, b)))
        .filter_map(|(a, b)| {
            let delta = b[axis] - a[axis];
            (delta.abs() <= limit).then_some((delta, a, b))
        })
        .min_by_key(|(delta, a, b)| (delta.abs(), a[across].abs_diff(b[across])))
        .map(|(_, a, b)| (*a, *b))
}

fn panel_preview(
    wanted: RECT,
    current: RECT,
    area: RECT,
    grid: &IconGrid,
    moving: &[[i32; 2]],
    obstacles: &[RECT],
    capture: i32,
) -> (RECT, Vec<GuideLine>) {
    let axes = [0, 1].map(|axis| best_axis(axis, moving, &grid.centres, capture));
    let raw = [wanted.left, wanted.top];
    for keep in [[true, true], [true, false], [false, true], [false, false]] {
        let matches = [0, 1].map(|axis| axes[axis].filter(|_| keep[axis]));
        let position = [0, 1]
            .map(|axis| matches[axis].map_or(raw[axis], |(a, b)| raw[axis] + b[axis] - a[axis]));
        let rect = rect_at(wanted, position[0], position[1]);
        if !panel_fits(rect, area, obstacles) {
            continue;
        }
        let guides = matches
            .into_iter()
            .enumerate()
            .filter_map(|(axis, pair)| {
                let (a, b) = pair?;
                let across = 1 - axis;
                let source = a[across] + position[across] - axis_span(wanted, across)[0];
                Some(GuideLine {
                    vertical: axis == 0,
                    at: b[axis],
                    from: source.min(b[across]),
                    to: source.max(b[across]),
                })
            })
            .collect();
        return (rect, guides);
    }

    (
        nearest_free(&wanted, obstacles, &area, 0).unwrap_or(current),
        Vec::new(),
    )
}

fn with_canvas<T>(
    behavior: &Behavior,
    source: HWND,
    point: (i32, i32),
    f: impl FnOnce(&Canvas) -> T,
) -> Option<T> {
    let entry = *behavior.widget_windows.borrow().get(&(source.0 as isize))?;
    entry.panel_slot?;
    let parent = entry.parent?;
    let canvases = behavior.widget_canvases.borrow();
    let canvas = canvases.get(&(parent.0 as isize))?;
    // The inset constrains the panel's edges, not whether the pointer has
    // left the group. Otherwise the strip inside the outer frame detaches it.
    contains(canvas.content, point).then(|| f(canvas))
}

pub(super) fn snap_hosted_drag(
    view: &ViewCell,
    behavior: &Behavior,
    hwnd: HWND,
    point: (i32, i32),
    wanted: &mut RECT,
) -> Option<DragFeedback> {
    with_canvas(behavior, hwnd, point, |canvas| {
        let current = window::window_rect(hwnd);
        if canvas.locked {
            behavior.hosted_drag.set(DragState::default());
            *wanted = canvas
                .panels
                .iter()
                .find(|panel| panel.hwnd == hwnd)
                .map_or(current, |panel| panel.rect);
            return DragFeedback::default();
        }
        let grid = canvas.grid();
        let panels = canvas.sibling_rects(hwnd);
        let occupied: Vec<_> = grid
            .cells
            .iter()
            .copied()
            .chain(panels.iter().copied())
            .collect();
        let alt = snap_paused();
        let bounds = canvas
            .view
            .upgrade()
            .and_then(|v| {
                v.try_borrow()
                    .ok()?
                    .as_ref()
                    .map(|v| window::window_rect(v.hwnd))
            })
            .or(Some(canvas.content));
        if alt || !behavior.snapping.get() {
            behavior.magnets.reset();
            *wanted = locate_panel(*wanted, canvas.area, &occupied).unwrap_or(current);
            return DragFeedback {
                peers: panels,
                bounds,
                ..Default::default()
            };
        }
        let moving = view
            .try_borrow()
            .ok()
            .and_then(|v| {
                let v = v.as_ref().filter(|v| v.hwnd == hwnd)?;
                Some(
                    icon_grid(v)
                        .centres
                        .into_iter()
                        .map(|[x, y]| {
                            [x + wanted.left - current.left, y + wanted.top - current.top]
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        let plan = canvas.magnets(behavior, hwnd);
        let prefs = behavior.magnets.settings.get().smart;
        let capture = plan.capture();
        let (rect, mut guides) = panel_preview(
            *wanted,
            current,
            canvas.area,
            &grid,
            if prefs.icons { &moving } else { &[] },
            &occupied,
            capture,
        );
        *wanted = rect;
        let lines = plan.apply(wanted, &panels, Some(canvas.area), true, None, |r| {
            panel_fits(r, canvas.area, &occupied)
        });
        guides.retain(|g| {
            if g.vertical {
                wanted.left == rect.left
            } else {
                wanted.top == rect.top
            }
        });
        guides.extend(lines);
        DragFeedback {
            lines: guides,
            peers: panels,
            bounds,
        }
    })
}

/// Let a carried panel compress an adjacent panel during the preview. The
/// group inset and icons still bound it, and mouse-up checks the full slot.
pub(super) fn hosted_contact_position(
    behavior: &Behavior,
    hwnd: HWND,
    at: (i32, i32),
    rect: RECT,
) -> bool {
    with_canvas(behavior, hwnd, at, |canvas| {
        !canvas.locked && panel_fits(rect, canvas.area, &canvas.grid().cells)
    })
    .unwrap_or(false)
}

pub(super) fn finish_hosted_drag(
    behavior: &Behavior,
    hwnd: HWND,
    fence: FenceId,
    point: (i32, i32),
    queue: &CommandQueue,
) -> bool {
    with_canvas(behavior, hwnd, point, |canvas| {
        let rect = window::window_rect(hwnd);
        let position = (!canvas.locked && panel_fits(rect, canvas.area, &canvas.obstacles(hwnd)))
            .then(|| canvas.position_of(rect));
        queue.push(Command::MoveHostedPanel {
            fence,
            group: canvas.group,
            position,
        });
    })
    .is_some()
}

#[cfg(test)]
fn alignment_capture(dpi: u32) -> i32 {
    (SNAP_DIST_DIP as f32 * dpi.max(96) as f32 / 96.0).round() as i32
}

#[derive(Clone, Copy)]
enum ResizeEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl ResizeEdge {
    fn coordinate(self, rect: &mut RECT) -> &mut i32 {
        match self {
            Self::Left => &mut rect.left,
            Self::Right => &mut rect.right,
            Self::Top => &mut rect.top,
            Self::Bottom => &mut rect.bottom,
        }
    }

    fn targets(self, mut wanted: RECT, references: &[RECT], capture: i32) -> Vec<GuideLine> {
        let vertical = matches!(self, Self::Left | Self::Right);
        let pointer = *self.coordinate(&mut wanted);
        let mut targets: Vec<_> = references
            .iter()
            .flat_map(|r| {
                let (edges, from, to) = if vertical {
                    ([r.left, r.right], r.top, r.bottom)
                } else {
                    ([r.top, r.bottom], r.left, r.right)
                };
                edges.map(|at| GuideLine {
                    vertical,
                    at,
                    from,
                    to,
                })
            })
            .filter(|line| line.at.abs_diff(pointer) <= capture as u32)
            .collect();
        // At the same coordinate, use the reference closest to the dragged edge.
        let (from, to) = if vertical {
            (wanted.top, wanted.bottom)
        } else {
            (wanted.left, wanted.right)
        };
        targets.sort_by_key(|line| {
            let gap = (from - line.to).max(line.from - to).max(0);
            (line.at, gap, line.to - line.from)
        });
        targets.dedup_by_key(|line| line.at);
        targets
    }
}

fn resize_preview(
    mut wanted: RECT,
    bounded: RECT,
    edges: SizingEdges,
    references: &[RECT],
    capture: i32,
    fits: impl Fn(RECT) -> bool,
) -> Option<(RECT, Vec<GuideLine>)> {
    let horizontal = edges
        .left
        .then_some(ResizeEdge::Left)
        .or(edges.right.then_some(ResizeEdge::Right));
    let vertical = edges
        .top
        .then_some(ResizeEdge::Top)
        .or(edges.bottom.then_some(ResizeEdge::Bottom));
    let targets = |edge: Option<ResizeEdge>| {
        edge.map_or_else(Vec::new, |edge| edge.targets(wanted, references, capture))
    };
    let (xs, ys) = (targets(horizontal), targets(vertical));
    let pointer = [horizontal, vertical].map(|edge| edge.map(|edge| *edge.coordinate(&mut wanted)));
    let mut best = None;
    // Prefer a legal two-axis snap for corners. If a snap would hit an
    // obstacle or cross the minimum size, another target or one axis can win.
    for x in xs.iter().copied().map(Some).chain([None]) {
        for y in ys.iter().copied().map(Some).chain([None]) {
            let mut rect = bounded;
            let mut cost = (0, 0);
            let lines = [x, y];
            for ((edge, pointer), line) in
                [horizontal, vertical].into_iter().zip(pointer).zip(lines)
            {
                if let (Some(edge), Some(pointer), Some(line)) = (edge, pointer, line) {
                    *edge.coordinate(&mut rect) = line.at;
                    cost.1 += line.at.abs_diff(pointer);
                } else {
                    cost.0 += 1;
                }
            }
            if best.as_ref().is_none_or(|(rank, _, _)| cost < *rank) && fits(rect) {
                best = Some((cost, rect, lines));
            }
        }
    }
    let (_, rect, lines) = best?;
    let guides = lines
        .into_iter()
        .flatten()
        .map(|mut line| {
            let (from, to) = if line.vertical {
                (rect.top, rect.bottom)
            } else {
                (rect.left, rect.right)
            };
            line.from = line.from.min(from);
            line.to = line.to.max(to);
            line
        })
        .collect();
    Some((rect, guides))
}

pub(super) fn resize_hosted(
    behavior: &Behavior,
    hwnd: HWND,
    wanted: &mut RECT,
    before: RECT,
    mut edges: SizingEdges,
    rules: &SizeRules,
) -> Option<DragFeedback> {
    let entry = *behavior.widget_windows.borrow().get(&(hwnd.0 as isize))?;
    let (slot, _) = entry.panel_slot?;
    if rules.rolled_h.is_some() {
        edges.top = false;
        edges.bottom = false;
    }
    let fit = |rect| fit_hosted_resize(rect, before, slot, edges, rules.min_w, rules.min_h);
    let mut bounded = *wanted;
    bound_size(&mut bounded, edges, rules);
    let bounded = fit(bounded);
    let canvases = behavior.widget_canvases.borrow();
    let Some(canvas) = entry
        .parent
        .and_then(|parent| canvases.get(&(parent.0 as isize)))
    else {
        *wanted = before;
        return Some(DragFeedback::default());
    };
    let grid = canvas.grid();
    let siblings = canvas.sibling_rects(hwnd);
    let obstacles: Vec<_> = grid
        .cells
        .into_iter()
        .chain(siblings.iter().copied())
        .collect();
    let snap = behavior.snapping.get() && !snap_paused();
    let plan = canvas.magnets(behavior, hwnd);
    let prefs = behavior.magnets.settings.get().smart;
    let fits = |rect| fit(rect) == rect && panel_fits(rect, canvas.area, &obstacles);
    let raw = *wanted;
    let (mut rect, mut guides) = resize_preview(
        raw,
        bounded,
        edges,
        if snap && prefs.icons {
            &grid.icons
        } else {
            &[]
        },
        plan.capture(),
        fits,
    )
    .unwrap_or_else(|| (window::window_rect(hwnd), Vec::new()));
    if snap {
        let lines = plan.resize(
            raw,
            &mut rect,
            edges,
            rules,
            &siblings,
            Some(canvas.area),
            true,
            fits,
        );
        guides.retain(|g| {
            if g.vertical {
                g.at == rect.left || g.at == rect.right
            } else {
                g.at == rect.top || g.at == rect.bottom
            }
        });
        guides.extend(lines);
    } else {
        behavior.magnets.reset();
    }
    *wanted = rect;
    Some(DragFeedback {
        lines: guides,
        peers: siblings,
        bounds: entry.parent.map(window::window_rect),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn two_icon_centres_can_snap_independently_inside_a_group() {
        for scale in [1.0_f32, 1.5] {
            let px = |n| (n as f32 * scale).round() as i32;
            let area = rect(0, 0, px(640), px(480));
            let grid = IconGrid {
                centres: vec![[px(128), px(47)], [px(40), px(180)]],
                cells: vec![
                    rect(px(95), 0, px(162), px(91)),
                    rect(0, px(153), px(65), px(206)),
                ],
                ..Default::default()
            };
            let wanted = rect(px(78), px(122), px(288), px(245));
            let icon = [px(125), px(177)];
            let (placed, lines) =
                panel_preview(wanted, wanted, area, &grid, &[icon], &grid.cells, px(8));
            assert_eq!(placed.left + icon[0] - wanted.left, px(128));
            assert_eq!(placed.top + icon[1] - wanted.top, px(180));
            assert_eq!(
                lines,
                [
                    GuideLine {
                        vertical: true,
                        at: px(128),
                        from: px(47),
                        to: px(180)
                    },
                    GuideLine {
                        vertical: false,
                        at: px(180),
                        from: px(40),
                        to: px(128)
                    },
                ]
            );
            let collision = [rect(
                placed.right - 1,
                placed.top,
                placed.right + 1,
                placed.bottom,
            )];
            let (clear, _) = panel_preview(wanted, wanted, area, &grid, &[icon], &collision, px(8));
            assert!(panel_fits(clear, area, &collision));
        }
    }

    #[test]
    fn a_hosted_resize_snaps_every_dragged_edge_and_keeps_its_opposite() {
        for dpi in [96, 144] {
            let px = |value: i32| (value * dpi as i32 + 48) / 96;
            let r = |left, top, right, bottom| rect(px(left), px(top), px(right), px(bottom));
            let area = r(20, 30, 680, 500);
            let before = r(185, 155, 490, 375);
            let icon_column = r(140, 44, 188, 92);
            let requested = [
                (1, r(142, 155, 490, 375), r(140, 155, 490, 375)),
                (2, r(185, 155, 548, 375), r(185, 155, 550, 375)),
                (3, r(185, 112, 490, 375), r(185, 110, 490, 375)),
                (4, r(142, 112, 490, 375), r(140, 110, 490, 375)),
                (5, r(185, 112, 548, 375), r(185, 110, 550, 375)),
                (6, r(185, 155, 490, 498), r(185, 155, 490, 500)),
                (7, r(142, 155, 490, 498), r(140, 155, 490, 500)),
                (8, r(185, 155, 548, 498), r(185, 155, 550, 500)),
            ];
            // Use the inside-facing edge of the upper panel as the top target,
            // with its other edge outside the capture radius.
            let references = [area, icon_column, r(550, 75, 610, 110)];
            for (direction, wanted, expected) in requested {
                let edges = SizingEdges::from_wmsz(direction);
                let fit = |rect| fit_hosted_resize(rect, before, area, edges, px(150), px(100));
                let (placed, guides) = resize_preview(
                    wanted,
                    fit(wanted),
                    edges,
                    &references,
                    alignment_capture(dpi),
                    |rect| fit(rect) == rect && panel_fits(rect, area, &references[1..]),
                )
                .unwrap();
                assert_eq!(placed, expected, "WMSZ {direction} at {dpi} DPI");
                let x = if edges.left {
                    Some(expected.left)
                } else {
                    edges.right.then_some(expected.right)
                };
                let y = if edges.top {
                    Some(expected.top)
                } else {
                    edges.bottom.then_some(expected.bottom)
                };
                assert_eq!(
                    guides
                        .iter()
                        .map(|line| (line.vertical, line.at))
                        .collect::<Vec<_>>(),
                    x.map(|at| (true, at))
                        .into_iter()
                        .chain(y.map(|at| (false, at)))
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn a_hosted_resize_skips_illegal_snaps_without_drawing_their_guides() {
        let area = rect(0, 0, 700, 550);
        let obstacle = rect(426, 363, 500, 440);
        let references = [rect(100, 367, 135, 425), rect(430, 55, 485, 130)];
        let wanted = rect(160, 170, 424, 359);
        let edges = SizingEdges::from_wmsz(8);
        let fits = |rect| panel_fits(rect, area, &[obstacle]);
        let (placed, guides) = resize_preview(wanted, wanted, edges, &references, 8, fits).unwrap();
        assert_eq!(placed, rect(160, 170, 430, 359));
        assert_eq!(
            (guides.len(), guides[0].at, guides[0].vertical),
            (1, 430, true)
        );

        let edges = SizingEdges::from_wmsz(2);
        let wanted = rect(160, 170, 264, 350);
        let bounded = rect(160, 170, 270, 350);
        let (placed, guides) = resize_preview(
            wanted,
            bounded,
            edges,
            &[rect(266, 5, 300, 80)],
            8,
            |rect| panel_fits(rect, area, &[obstacle]) && rect.right - rect.left >= 110,
        )
        .unwrap();
        assert_eq!(placed, bounded);
        assert!(guides.is_empty());
        assert_eq!(
            resize_preview(wanted, bounded, edges, &[], 8, fits),
            Some((bounded, Vec::new()))
        );
    }

    #[test]
    fn a_canvas_position_is_local_and_the_saved_position_survives_temporary_clamping() {
        let mut canvas = Canvas {
            host: rect(-800, 90, -140, 720),
            basis: None,
            split: false,
            group: FenceId::new_v4(),
            content: rect(-800, 120, -140, 720),
            area: rect(-791, 129, -149, 711),
            dpi: 144,
            panels: Vec::new(),
            view: Weak::new(),
            locked: false,
        };
        let before = canvas.area;
        let position = [185.0, 128.0];
        let size = rect(0, 0, 240, 180);
        let original = canvas.rect_at(position, size);
        let actual_dips = canvas.position_of(original);
        assert!((actual_dips[0] - position[0]).abs() < 0.5);
        assert_eq!(actual_dips[1], position[1]);
        assert_eq!(original.left, -522);
        canvas.area.right -= 250;
        let confined = locate_panel(original, canvas.area, &[]).unwrap();
        assert!(confined.left < original.left);
        canvas.area = before;
        assert_eq!(
            locate_panel(canvas.rect_at(position, size), canvas.area, &[]),
            Some(original)
        );
    }

    #[test]
    fn the_nested_frame_inset_halves_the_nominal_icon_gutter() {
        let metrics = GridMetrics::for_icon_size(128, 2);
        assert_eq!(
            panel_area(rect(0, 36, 1000, 640), metrics, 1.0, &[]),
            rect(8, 44, 992, 632)
        );
        assert_eq!(
            panel_area(rect(10, 54, 1510, 960), metrics, 1.5, &[]),
            rect(22, 66, 1498, 948)
        );
        let tiny = panel_area(rect(0, 0, 1, 1), metrics, 1.5, &[]);
        assert_eq!(tiny.left, tiny.right);
        assert_eq!(tiny.top, tiny.bottom);
        assert!(locate_panel(rect(0, 0, 1, 1), tiny, &[]).is_none());
    }

    #[test]
    fn host_inset_uses_nearby_icon_edges_and_keeps_a_visible_margin() {
        let content = rect(0, 36, 600, 440);
        let metrics = GridMetrics::for_icon_size(48, 2);
        let icons = [rect(20, 56, 68, 104), rect(532, 56, 580, 104)];
        assert_eq!(
            panel_area(content, metrics, 1.0, &icons),
            rect(10, 46, 590, 432)
        );
        assert_eq!(
            panel_area(
                content,
                metrics.with_spacing(-12),
                1.0,
                &[rect(2, 40, 50, 88)]
            ),
            rect(8, 44, 592, 432)
        );
        let wanted = rect(0, 140, 250, 350);
        let area = panel_area(content, metrics, 1.0, &icons);
        assert_eq!(
            locate_panel(wanted, area, &[]),
            Some(rect(10, 140, 260, 350))
        );
    }

    #[test]
    fn a_stale_child_is_clipped_to_the_new_parent_edge() {
        let window = rect(852, 356, 1104, 534);
        assert_eq!(
            temporary_clip(window, rect(208, 180, 1005, 718)),
            Some(rect(0, 0, 153, 178))
        );
        assert_eq!(temporary_clip(window, rect(208, 180, 1232, 718)), None);
        let outside = temporary_clip(window, rect(208, 180, 800, 718)).unwrap();
        assert!(outside.right <= outside.left);
    }

    #[test]
    fn an_icon_alignment_survives_a_grid_row_blocked_by_a_label() {
        let area = rect(0, 0, 700, 470);
        let grid = IconGrid {
            centres: vec![[345, 125]],
            cells: vec![rect(260, 35, 390, 207)],
            ..Default::default()
        };
        let wanted = rect(270, 228, 463, 398);
        let (placed, guides) =
            panel_preview(wanted, wanted, area, &grid, &[[349, 279]], &grid.cells, 8);
        assert_eq!(placed, rect(266, 228, 459, 398));
        assert_eq!(guides[0].at, 345);
        assert!(guides[0].vertical);
    }
}
