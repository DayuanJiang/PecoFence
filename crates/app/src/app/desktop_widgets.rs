//! Desktop widget membership uses existing fence IDs. A hosted widget keeps its
//! own window and runtime, while the group's layout owns its transient bounds.

use super::*;
use crate::commands::WidgetDropTarget;
use crate::drop_preview::{CardKind, PreviewCard};
use crate::fence_window::WidgetWindow;
use crate::fence_window::hosted::{Canvas, GroupBasis, locate_panel};
use crate::fence_window::panel_layout::{Panel, PanelLayout};
use pecofence_core::{Fence, WidgetDisplay, WidgetHostedSize};

struct WidgetDropPlan {
    widget: FenceId,
    is_plugin: bool,
    from: Option<FenceId>,
    target: Option<FenceId>,
    group: Option<FenceId>,
    create: bool,
}

pub(super) fn accepts_widgets(fence: &Fence) -> bool {
    fence.holds_items() && !fence.desktop_layout
}

fn movable_fence(fence: &Fence) -> bool {
    fence.kind == pecofence_core::FenceKind::Virtual
        && accepts_widgets(fence)
        && fence.tab_host.is_none()
}

fn next_group_title<'a>(base: &str, titles: impl Iterator<Item = &'a str>) -> String {
    let used: HashSet<_> = titles.map(str::to_lowercase).collect();
    let mut title = base.to_owned();
    let mut suffix = 2;
    while used.contains(&title.to_lowercase()) {
        title = format!("{base} ({suffix})");
        suffix += 1;
    }
    title
}

fn prunable_group(fence: &Fence, rules: &[pecofence_core::rules::Rule]) -> bool {
    fence.drag_created_group
        && movable_fence(fence)
        && fence.tab_order.iter().all(|&id| id == fence.id)
        && fence.items.is_empty()
        && fence.desktop_members().next().is_none()
        && !rules
            .iter()
            .any(|rule| rule.target == pecofence_core::rules::Target::Fence(fence.id))
}

pub(super) struct ClosedGroup {
    fence: crate::state::DeletedFence,
    parent: Option<(FenceId, usize)>,
}

fn would_cycle(owners: &HashMap<FenceId, FenceId>, mut parent: FenceId, member: FenceId) -> bool {
    loop {
        if parent == member {
            return true;
        }
        let Some(&next) = owners.get(&parent) else {
            return false;
        };
        parent = next;
    }
}

// A tab owns its own children, but shares geometry and spacing with its host.
// Keep the page id until visibility has been checked at every level, even
// when the previous page’s windows are still fading out.
struct DesktopGroups<'a> {
    layout: &'a pecofence_core::Layout,
    owners: HashMap<FenceId, FenceId>,
}
impl<'a> DesktopGroups<'a> {
    fn new(layout: &'a pecofence_core::Layout) -> Self {
        let owners = layout
            .fences
            .iter()
            .flat_map(|f| f.desktop_members().map(|id| (id, f.id)))
            .collect();
        Self { layout, owners }
    }
    fn path(&self, id: FenceId) -> impl Iterator<Item = (FenceId, FenceId)> + '_ {
        let pair = |page| (page, self.layout.host_of(page));
        std::iter::successors(Some(pair(id)), move |&(_, host)| {
            self.owners.get(&host).copied().map(pair)
        })
        .take(self.owners.len() + 1)
    }
    fn active(&self, page: FenceId) -> bool {
        self.path(page)
            .all(|(page, host)| self.layout.active_tab_of(host) == page)
    }
    fn spacing(
        &self,
        id: FenceId,
        global: pecofence_core::ResolvedSpacing,
    ) -> pecofence_core::ResolvedSpacing {
        self.path(id)
            .find_map(|(_, host)| {
                let spacing = self
                    .layout
                    .fences
                    .iter()
                    .find(|f| f.id == host)?
                    .fence_spacing;
                (spacing != pecofence_core::FenceSpacing::Parent)
                    .then(|| spacing.resolve(global, None))
            })
            .unwrap_or(global)
    }
}

impl App {
    pub(super) fn widget_parent(&self, widget: FenceId) -> Option<FenceId> {
        self.state
            .fences()
            .iter()
            .find(|fence| fence.desktop_members().any(|id| id == widget))
            .map(|fence| fence.id)
    }

    pub(super) fn widget_root(&self, mut member: FenceId) -> FenceId {
        // A layout read from disk can be inspected before membership is normalized.
        member = self.state.host_of(member);
        for _ in self.state.fences() {
            let Some(parent) = self.widget_parent(member) else {
                break;
            };
            member = self.state.host_of(parent);
        }
        member
    }

    pub(super) fn is_desktop_widget(&self, id: FenceId) -> bool {
        self.state
            .fence(id)
            .is_some_and(|fence| fence.tab_host.is_none())
            && self
                .state
                .config
                .scripts
                .get(&id)
                .is_some_and(|spec| spec.path.starts_with("plugin:"))
    }

    pub(super) fn has_expanded_widgets(&self, group: &Fence) -> bool {
        group
            .group_fences
            .iter()
            .any(|id| self.fences.contains_key(id))
            || group.widgets.iter().any(|id| {
                self.fences.contains_key(id)
                    && self.state.fence(*id).is_some_and(|widget| {
                        widget.widget_display_in(group) == WidgetDisplay::Expanded
                    })
            })
    }

    pub(super) fn widget_icon(
        &self,
        widget: FenceId,
    ) -> Option<(String, Rc<pecofence_render::Image>)> {
        let id = self
            .state
            .config
            .scripts
            .get(&widget)?
            .path
            .strip_prefix("plugin:")?;
        let plugin = self.plugin(id)?;
        let name = plugin.manifest.icon.as_deref()?;
        let bytes = crate::app::local_plugin::read_asset(&plugin.dir, name).ok()?;
        if !pecofence_core::plugins::valid_icon_png(&bytes) {
            return None;
        }
        let image = pecofence_platform::wallpaper::decode_square_png(&bytes, 128, 512).ok()?;
        let hash = pecofence_platform::http::sha256_hex(&bytes);
        let key = format!("{id}/{}:{hash}", plugin.manifest.version);
        Some((
            key,
            Rc::new(pecofence_render::Image {
                width: image.width,
                height: image.height,
                bgra: image.bgra,
            }),
        ))
    }

    pub(super) fn normalize_widget_groups(&mut self) {
        let plugins: HashSet<_> = self
            .state
            .fences()
            .iter()
            .map(|fence| fence.id)
            .filter(|&id| self.is_desktop_widget(id))
            .collect();
        let ordinary: HashSet<_> = self
            .state
            .fences()
            .iter()
            .filter(|fence| movable_fence(fence) && !self.state.window_holds_inbox(fence.id))
            .map(|fence| fence.id)
            .collect();
        let groups: Vec<_> = self
            .state
            .fences()
            .iter()
            .filter(|fence| fence.desktop_members().next().is_some())
            .map(|fence| {
                (
                    fence.id,
                    accepts_widgets(fence),
                    fence.widgets.clone(),
                    fence.group_fences.clone(),
                )
            })
            .collect();
        let mut owners = HashMap::new();
        for (id, eligible, mut widgets, mut fences) in groups {
            let len = widgets.len() + fences.len();
            for (members, valid) in [(&mut widgets, &plugins), (&mut fences, &ordinary)] {
                members.retain(|&member| {
                    if !eligible
                        || !valid.contains(&member)
                        || owners.contains_key(&member)
                        || would_cycle(&owners, self.state.host_of(id), member)
                    {
                        return false;
                    }
                    owners.insert(member, self.state.host_of(id));
                    true
                });
            }
            if widgets.len() + fences.len() != len
                && let Some(fence) = self.state.fence_mut(id)
            {
                fence.widgets = widgets;
                fence.group_fences = fences;
                self.state.mark_dirty();
            }
        }
        let open = self.ctx.behavior.widget_popups.borrow().clone();
        for id in open.into_iter().filter(|id| !owners.contains_key(id)) {
            self.set_widget_popup(id, false);
        }
    }

    pub(super) fn prune_empty_desktop_groups(&mut self) -> Vec<ClosedGroup> {
        let mut deleted = Vec::new();
        loop {
            let empty = self
                .state
                .fences()
                .iter()
                .find(|fence| prunable_group(fence, &self.state.config.rules.list))
                .map(|fence| fence.id);
            let Some(id) = empty else { break };
            let Some(group) = self.state.delete_fence_keeping(id) else {
                break;
            };
            let parent = self
                .widget_parent(id)
                .and_then(|id| self.state.fence_mut(id))
                .and_then(|p| {
                    let position = p.group_fences.iter().position(|&member| member == id)?;
                    p.group_fences.remove(position);
                    Some((p.id, position))
                });
            deleted.push(ClosedGroup {
                fence: group,
                parent,
            });
        }
        if !deleted.is_empty() {
            self.schedule_save();
        }
        deleted
    }

    pub(super) fn restore_desktop_groups(&mut self, deleted: Vec<ClosedGroup>) {
        for group in deleted.into_iter().rev() {
            let id = group.fence.fence.id;
            if self.state.undelete_fence(group.fence)
                && let Some((parent, position)) = group.parent
                && let Some(parent) = self.state.fence_mut(parent)
            {
                parent
                    .group_fences
                    .insert(position.min(parent.group_fences.len()), id);
            }
        }
    }

    fn plan_widget_drop(
        &self,
        widget: FenceId,
        target: WidgetDropTarget,
        at: (i32, i32),
    ) -> Option<WidgetDropPlan> {
        let widget = self.state.host_of(widget);
        let is_plugin = self.is_desktop_widget(widget);
        let source = self.state.fence(widget)?;
        let from = self.widget_parent(widget);
        if source.locked
            || (!is_plugin && !movable_fence(source))
            || self.state.window_holds_inbox(widget)
            || from.is_some_and(|id| self.state.fence(id).is_some_and(|f| f.locked))
        {
            return None;
        }
        let target = match target {
            WidgetDropTarget::Fence { window, fence } => {
                let w = self.window_for(fence)?;
                if w.hwnd() != window || w.active_fence() != fence || !desktop::is_visible(window) {
                    return None;
                }
                let target = self
                    .state
                    .fence(fence)?
                    .widgets
                    .iter()
                    .copied()
                    .find(|&member| {
                        w.item_cell_rect(member).is_some_and(|rect| {
                            (rect.left..rect.right).contains(&at.0)
                                && (rect.top..rect.bottom).contains(&at.1)
                        })
                    });
                Some(target.unwrap_or(fence))
            }
            WidgetDropTarget::Desktop if from.is_some() => None,
            _ => return None,
        };
        if target == Some(widget) {
            return None;
        }
        let mut create = false;
        let group = if let Some(id) = target {
            let f = self.state.fence(id)?;
            if f.locked {
                return None;
            }
            if self.is_desktop_widget(id) {
                let parent = self.widget_parent(id);
                create = parent.is_none();
                let group = parent.unwrap_or(id);
                if self.state.fence(group)?.locked {
                    return None;
                }
                Some(group)
            } else if accepts_widgets(f) {
                create = !is_plugin
                    && self.widget_parent(id).is_none()
                    && self.state.tabs_of(id) == [id]
                    && movable_fence(f)
                    && !f.drag_created_group
                    && f.desktop_members().next().is_none();
                Some(id)
            } else {
                return None;
            }
        } else {
            None
        };
        if let Some(page) = group {
            let tree = DesktopGroups::new(self.state.layout_ref());
            if !tree.active(page) || tree.path(page).any(|(_, host)| host == widget) {
                return None;
            }
        }
        Some(WidgetDropPlan {
            widget,
            is_plugin,
            from,
            target,
            group,
            create,
        })
    }

    pub(super) fn refresh_caption_preview(&mut self) {
        use crate::commands::CaptionTarget;
        let behavior = self.ctx.behavior.clone();
        let intent = behavior.caption_preview.get();
        let tab = intent.and_then(|intent| match intent.target {
            CaptionTarget::Tabs(hwnd) => Some((hwnd, intent.at)),
            CaptionTarget::Nest(_) => None,
        });
        for w in self.fences.values() {
            let match_tab = tab.filter(|(hwnd, _)| *hwnd == w.hwnd());
            w.set_merge_hint(match_tab.is_some(), match_tab.map_or((0, 0), |(_, at)| at));
        }
        let Some(intent) = intent else {
            if let Some(layer) = behavior.drop_preview.borrow_mut().as_mut() {
                layer.clear_structure();
            }
            return;
        };
        let Some(source) = self.fence_of_hwnd(intent.source) else {
            return;
        };
        let (picture, receiver) = match intent.target {
            CaptionTarget::Tabs(hwnd) => (self.tab_preview(source, hwnd), Some(hwnd)),
            CaptionTarget::Nest(target) => (
                self.group_preview(source, target, intent.at),
                target.window(),
            ),
        };
        let underneath = desktop::top_level_windows()
            .into_iter()
            .find(|&hwnd| hwnd == intent.source || Some(hwnd) == receiver)
            .unwrap_or(intent.source);
        if let Some(layer) = behavior.drop_preview.borrow_mut().as_mut() {
            match picture {
                Some((cards, dpi)) => layer.show_structure(
                    cards,
                    dpi,
                    &self.ctx.theme.borrow(),
                    &self.ctx.stack,
                    underneath,
                ),
                None => layer.clear_structure(),
            }
        };
    }

    fn tab_preview(&self, source: FenceId, target: HWND) -> Option<(Vec<PreviewCard>, u32)> {
        let window = self.window_for(self.fence_of_hwnd(target)?)?;
        let (rect, rail) = window.merge_preview_rect()?;
        let dpi = window.dpi();
        let span = if rail {
            rect.bottom - rect.top
        } else {
            rect.right - rect.left
        };
        let minimum = if rail { 18 } else { 32 } * dpi as i32 / 96;
        let mut names: Vec<_> = self
            .state
            .tabs_of(source)
            .into_iter()
            .filter_map(|id| self.state.fence(id).map(|fence| fence.title.clone()))
            .collect();
        let available = (span / minimum.max(1)).max(1) as usize;
        if names.len() > available {
            let hidden = names.len() - available + 1;
            names.truncate(available);
            if let Some(last) = names.last_mut() {
                last.push_str(&format!(" +{hidden}"));
            }
        }
        let total = names.len() as i32;
        let cards = names
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let index = index as i32;
                let rect = if rail {
                    RECT {
                        top: rect.top + span * index / total,
                        bottom: rect.top + span * (index + 1) / total,
                        ..rect
                    }
                } else {
                    RECT {
                        left: rect.left + span * index / total,
                        right: rect.left + span * (index + 1) / total,
                        ..rect
                    }
                };
                PreviewCard {
                    rect,
                    name,
                    kind: CardKind::Tab,
                }
            })
            .collect();
        Some((cards, dpi))
    }

    fn group_preview(
        &self,
        source: FenceId,
        target: WidgetDropTarget,
        at: (i32, i32),
    ) -> Option<(Vec<PreviewCard>, u32)> {
        let plan = self.plan_widget_drop(source, target, at)?;
        let group = plan.group?;
        let host = self.window_for(group)?;
        let dpi = host.dpi();
        let scale = dpi.max(96) as f32 / 96.0;
        let name = |id| {
            self.state
                .fence(id)
                .map(|fence| fence.title.clone())
                .unwrap_or_default()
        };
        let make = |id, rect| PreviewCard {
            rect,
            name: name(id),
            kind: CardKind::Child,
        };
        let frame = host.rect();
        let content = host.content_screen_rect();
        if plan.create {
            let mut cards = vec![PreviewCard {
                rect: frame,
                name: self.next_widget_group_title(),
                kind: CardKind::Group,
            }];
            let header = (pecofence_render::theme::TITLE_HEIGHT * scale).round() as i32;
            let content = RECT {
                top: (frame.top + header).min(frame.bottom),
                ..frame
            };
            let metrics =
                crate::layout::GridMetrics::for_icon_size(self.state.config.settings.icon_size, 2);
            let global = self.state.config.settings.snapping.global_spacing();
            let area = crate::fence_window::hosted::padded_area(
                content,
                metrics,
                scale,
                &[],
                global.padding,
            );
            let gaps = [group, plan.widget].map(|id| {
                self.state
                    .fence(id)
                    .map_or(global, |f| f.fence_spacing.resolve(global, None))
            });
            cards.extend(
                [group, plan.widget]
                    .into_iter()
                    .zip(spaced_rects(area, &gaps, false, dpi))
                    .map(|(id, rect)| make(id, rect)),
            );
            return Some((cards, dpi));
        }

        let group = self.state.fence(group)?;
        let mut ordinary = group.group_fences.clone();
        let mut widgets = group.widgets.clone();
        ordinary.retain(|id| *id != plan.widget);
        widgets.retain(|id| *id != plan.widget);
        let list = if plan.is_plugin {
            &mut widgets
        } else {
            &mut ordinary
        };
        let insert = plan
            .target
            .and_then(|id| list.iter().position(|member| *member == id))
            .unwrap_or(list.len());
        list.insert(insert, plan.widget);
        let widget = self.state.fence(plan.widget)?;
        let canvas = Canvas::new(host, group.id, group.locked);
        let has_items = host.item_count() > 0;
        if plan.is_plugin && widget.widget_display_in(group) != WidgetDisplay::Expanded {
            // Icons use the item's grid, not the hosted rectangles. Indicate the
            // membership with a compact card within the receiving content area.
            let width = (140.0 * scale).round() as i32;
            let height = (30.0 * scale).round() as i32;
            let right = canvas.area.right;
            let bottom = canvas.area.bottom;
            let rect = RECT {
                left: (right - width).max(canvas.area.left),
                top: (bottom - height).max(canvas.area.top),
                right,
                bottom,
            };
            return (rect.left < right && rect.top < bottom)
                .then(|| (vec![make(plan.widget, rect)], dpi));
        }
        let members = ordinary
            .into_iter()
            .map(|id| (id, true))
            .chain(widgets.into_iter().map(|id| (id, false)))
            .filter_map(|(id, ordinary)| {
                let fence = self.state.fence(id)?;
                (ordinary || fence.widget_display_in(group) == WidgetDisplay::Expanded).then_some(
                    PanelPlacement {
                        id,
                        spacing: fence.fence_spacing.resolve(
                            self.state.config.settings.snapping.global_spacing(),
                            Some(self.ctx.behavior.magnets.spacing(host.hwnd())),
                        ),
                        size: fence.widget_hosted_size,
                        position: (id != plan.widget || plan.from == plan.group)
                            .then_some(fence.widget_hosted_position)
                            .flatten(),
                    },
                )
            })
            .collect();
        let rect = plan_panels(&canvas, members, has_items)
            .into_iter()
            .find_map(|(id, rect)| (id == plan.widget).then_some(rect))
            .unwrap_or(content);
        (rect.left < rect.right && rect.top < rect.bottom)
            .then(|| (vec![make(plan.widget, rect)], dpi))
    }

    pub(super) fn drop_widget(
        &mut self,
        widget: FenceId,
        target: WidgetDropTarget,
        at: (i32, i32),
        start: Option<RECT>,
    ) {
        let Some(plan) = self.plan_widget_drop(widget, target, at) else {
            self.restore_widget_drop(self.state.host_of(widget), start);
            return;
        };
        let WidgetDropPlan {
            widget,
            is_plugin,
            from,
            target,
            mut group,
            create: created_group,
        } = plan;
        if created_group {
            group = group.and_then(|id| self.create_widget_group(id));
            if group.is_none() {
                self.restore_widget_drop(widget, start);
                return;
            }
        }
        if from.is_none() {
            self.remember_widget_size(widget);
        }
        if let Some(parent) = from.and_then(|id| self.state.fence_mut(id)) {
            parent.widgets.retain(|&id| id != widget);
            parent.group_fences.retain(|&id| id != widget);
        }
        self.set_widget_popup(widget, false);
        if from != group
            && let Some(fence) = self.state.fence_mut(widget)
        {
            fence.widget_hosted_position = None;
        }
        if let Some(parent) = group.and_then(|id| self.state.fence_mut(id)) {
            let members = if is_plugin {
                &mut parent.widgets
            } else {
                &mut parent.group_fences
            };
            let index = target
                .and_then(|id| members.iter().position(|&member| member == id))
                .map_or(members.len(), |index| index + usize::from(created_group));
            members.insert(index, widget);
        } else {
            self.place_standalone_widget(widget, at);
        }
        self.state.mark_dirty();
        self.schedule_save();
        self.resync_windows();
        if from != group
            && let Some(window) = self.fences.get(&widget)
        {
            window.animate_widget_placement();
        }
        self.sync_light();
        if created_group && let Some(group) = group {
            self.name_new_widget_group(group);
        }
    }

    fn restore_widget_drop(&mut self, widget: FenceId, start: Option<RECT>) {
        if let Some(rect) = start
            && let Some(window) = self.fences.get(&widget)
        {
            window.set_bounds(rect);
        }
        self.sync_widget_windows();
    }

    pub(super) fn drop_items_on_widget(&mut self, widget: FenceId, items: &[ItemId]) {
        if !self.is_desktop_widget(widget)
            || !items
                .iter()
                .any(|id| self.state.config.items.contains_key(id))
        {
            return;
        }
        let parent = self.widget_parent(widget);
        let group = if let Some(parent) = parent {
            if self.state.fence(parent).is_none_or(|group| group.locked) {
                return;
            }
            parent
        } else {
            let Some(group) = self.create_widget_group(widget) else {
                return;
            };
            group
        };
        self.state.move_items(items, group);
        self.state.mark_dirty();
        self.schedule_save();
        self.resync_windows();
        self.sync_light();
        if parent.is_none() {
            self.name_new_widget_group(group);
        }
    }

    fn name_new_widget_group(&mut self, group: FenceId) {
        if self
            .fences
            .get(&group)
            .is_some_and(|window| desktop::is_visible(window.hwnd()))
        {
            self.name_new_fence(group);
        }
    }

    fn next_widget_group_title(&self) -> String {
        next_group_title(
            pecofence_core::i18n::text("新栅栏"),
            self.state.fences().iter().map(|fence| fence.title.as_str()),
        )
    }

    fn create_widget_group(&mut self, widget: FenceId) -> Option<FenceId> {
        if self.state.fence(widget)?.locked {
            return None;
        }
        let rect = self.fences.get(&widget)?.rect();
        let is_plugin = self.is_desktop_widget(widget);
        let title = self.next_widget_group_title();
        let group = self.state.new_fence(&title, rect)?;
        self.remember_widget_size(widget);
        let host = self.state.fence_mut(group)?;
        host.drag_created_group = true;
        if is_plugin {
            host.widgets.push(widget);
        } else {
            host.group_fences.push(widget);
        }
        Some(group)
    }

    fn remember_widget_size(&mut self, id: FenceId) {
        if let Some(fence) = self.state.fence_mut(id) {
            fence.widget_standalone_size = Some([fence.geometry.w, fence.expanded_h]);
        }
    }

    pub(super) fn remember_widget_resize(&mut self, id: FenceId) {
        if self.widget_parent(id).is_none()
            && let Some(fence) = self.state.fence_mut(id)
        {
            fence.widget_standalone_size = Some([fence.geometry.w, fence.expanded_h]);
            self.state.mark_dirty();
            self.schedule_save();
        }
    }

    fn use_visible_panel_layout(&mut self, group: FenceId) {
        let Some(host) = self.window_for(group) else {
            return;
        };
        let members = self
            .ctx
            .behavior
            .widget_canvases
            .borrow()
            .get(&(host.hwnd().0 as isize))
            .and_then(Canvas::compressed_members);
        if let Some(members) = members {
            self.store_group_layout(group, members);
        }
    }

    pub(super) fn resize_hosted_panel(
        &mut self,
        id: FenceId,
        rect: RECT,
        before: RECT,
        slot: RECT,
        dpi: u32,
    ) {
        let id = self.state.host_of(id);
        if let Some(group) = self.widget_parent(id)
            && self.state.fence(group).is_some_and(|g| !g.locked)
            && let Some(host) = self.window_for(group)
        {
            let position = self
                .ctx
                .behavior
                .widget_canvases
                .borrow()
                .get(&(host.hwnd().0 as isize))
                .map(|c| c.position_of(rect));
            if let Some(position) = position {
                self.use_visible_panel_layout(group);
                if let Some(fence) = self.state.fence_mut(id) {
                    fence.widget_hosted_size = Some(remember_panel_size(
                        fence.widget_hosted_size,
                        rect,
                        before,
                        slot,
                        dpi,
                    ));
                    fence.widget_hosted_position = Some(position);
                    self.state.mark_dirty();
                    self.schedule_save();
                }
            }
        }
        self.sync_widget_windows();
    }

    pub(super) fn move_hosted_panel(
        &mut self,
        id: FenceId,
        group: FenceId,
        position: Option<[f32; 2]>,
    ) {
        let id = self.state.host_of(id);
        if let Some(position) = position
            && self.widget_parent(id) == Some(group)
            && self.state.fence(group).is_some_and(|g| !g.locked)
            && self.state.fence(id).is_some_and(|f| !f.locked)
        {
            self.use_visible_panel_layout(group);
            if let Some(fence) = self.state.fence_mut(id)
                && fence.widget_hosted_position != Some(position)
            {
                fence.widget_hosted_position = Some(position);
                self.state.mark_dirty();
                self.schedule_save();
            }
        }
        self.sync_widget_windows();
    }

    fn place_standalone_widget(&mut self, id: FenceId, at: (i32, i32)) {
        let Some(fence) = self.state.fence(id) else {
            return;
        };
        let size = fence
            .widget_standalone_size
            .unwrap_or([fence.geometry.w, fence.expanded_h]);
        let monitor = monitors::monitor_from_point(at.0, at.1);
        let Some(info) = monitors::query(monitor) else {
            return;
        };
        let scale = info.dpi as f32 / 96.0;
        let rect = standalone_rect(info.work_area, at, size, scale);
        self.state
            .set_fence_bounds(id, rect, false, rect.bottom - rect.top, false, false);
        if let Some(fence) = self.state.fence_mut(id) {
            fence.widget_standalone_size = Some(size);
        }
        if let Some(window) = self.fences.get(&id) {
            window.restore_geometry(rect, false, rect.bottom - rect.top);
            if window.set_off_desktop(false) {
                window.show(true);
            }
        }
    }

    fn set_widget_popup(&self, id: FenceId, open: bool) -> bool {
        {
            let mut popups = self.ctx.behavior.widget_popups.borrow_mut();
            match popups.iter().position(|&popup| popup == id) {
                Some(index) if !open => {
                    popups.remove(index);
                }
                None if open => popups.push(id),
                _ => return false,
            }
        }
        if let Some(web) = self.fences.get(&id).and_then(FenceWindow::web) {
            web.set_widget_popup(open);
        }
        if let Some(host) = self
            .widget_parent(id)
            .and_then(|parent| self.window_for(parent))
        {
            host.redraw();
        }
        true
    }

    fn widget_popup_position(
        &self,
        tree: &DesktopGroups<'_>,
        id: FenceId,
        keep_current: bool,
    ) -> Option<RECT> {
        let parent = *tree.owners.get(&id)?;
        let group = self.state.fence(parent)?;
        let widget = self.state.fence(id)?;
        let host = self.window_for(parent)?;
        let window = self.fences.get(&id)?;
        if widget.widget_display_in(group) != WidgetDisplay::Icons
            || !tree.active(parent)
            || host.active_fence() != parent
            || !host.shows_content()
            || !self.on_current_desktop(parent)
            || self
                .anchor
                .borrow()
                .as_ref()
                .is_some_and(|anchor| anchor.quick_hides(host.hwnd(), self.windows_desktop))
        {
            return None;
        }
        let root = self.window_for(self.widget_root(parent))?;
        let tile = host.item_cell_rect(id)?;
        let at = (
            tile.left + (tile.right - tile.left) / 2,
            tile.top + (tile.bottom - tile.top) / 2,
        );
        let monitor = monitors::query(monitors::monitor_from_point(at.0, at.1))?;
        let work = monitor.work_area;
        let scale = monitor.dpi.max(96) as f32 / 96.0;
        let magnets = &self.ctx.behavior.magnets;
        let obstacle = |f: &FenceWindow| magnets.obstacle(window.hwnd(), f.hwnd(), f.rect(), scale);
        let mut occupied = vec![root.rect()];
        let mut padded = vec![obstacle(root)];
        let open = self.ctx.behavior.widget_popups.borrow();
        for (&other, fence) in &self.fences {
            if other != id
                && fence.hwnd() != root.hwnd()
                && (open.contains(&other) || self.widget_parent(other).is_none())
                && !fence.is_desktop_arranged()
                && desktop::is_visible(fence.hwnd())
                && crate::layout::clearance::overlaps(&work, &fence.rect(), 0)
            {
                occupied.push(fence.rect());
                padded.push(obstacle(fence));
            }
        }
        let current = window.rect();
        if keep_current && popup_fits(&current, &work, &occupied) {
            return Some(current);
        }
        let size = widget
            .widget_standalone_size
            .unwrap_or([widget.geometry.w, widget.expanded_h]);
        let preferred = standalone_rect(work, at, size, scale);
        let min_h = (140.0 * scale).round() as i32;
        popup_rect(
            magnets.screen(work, scale),
            padded[0],
            preferred,
            &padded,
            0,
            min_h,
        )
        .or_else(|| popup_rect(work, root.rect(), preferred, &occupied, 0, min_h))
    }

    pub(super) fn open_widget(&mut self, id: FenceId) {
        if self.ctx.behavior.widget_popups.borrow().contains(&id) {
            self.close_widget_popup(id);
            return;
        }
        let Some(rect) =
            self.widget_popup_position(&DesktopGroups::new(self.state.layout_ref()), id, false)
        else {
            return;
        };
        if let Some(window) = self.fences.get(&id) {
            window.restore_geometry(rect, false, rect.bottom - rect.top);
        }
        self.set_widget_popup(id, true);
        self.sync_widget_windows();
        self.sync_light();
    }

    pub(super) fn close_widget_popup(&mut self, id: FenceId) {
        if self.set_widget_popup(id, false) {
            self.sync_widget_windows();
            self.sync_light();
        }
    }

    pub(super) fn store_group_layout(
        &mut self,
        group: FenceId,
        members: Vec<(FenceId, [f32; 2], [f32; 2])>,
    ) {
        let mut changed = false;
        for (id, position, size) in members {
            if !self
                .state
                .fence(group)
                .is_some_and(|g| g.desktop_members().any(|m| m == id))
            {
                continue;
            }
            if let Some(f) = self.state.fence_mut(id) {
                let hosted = WidgetHostedSize {
                    size,
                    offset: f.widget_hosted_size.map_or([0.0; 2], |s| s.offset),
                };
                if f.widget_hosted_position != Some(position)
                    || f.widget_hosted_size != Some(hosted)
                {
                    f.widget_hosted_position = Some(position);
                    f.widget_hosted_size = Some(hosted);
                    changed = true;
                }
            }
        }
        if changed {
            self.state.mark_dirty();
            self.schedule_save();
        }
    }

    /// Resolve membership once per layout pass, never by walking the tree on mouse move.
    fn refresh_spacing(&self, tree: &DesktopGroups<'_>) {
        let global = self.state.config.settings.snapping.global_spacing();
        let mut windows = self.ctx.behavior.magnets.windows.borrow_mut();
        windows.clear();
        for (&id, w) in &self.fences {
            windows.insert(w.hwnd().0 as isize, tree.spacing(id, global));
        }
    }

    pub(super) fn sync_widget_windows(&mut self) {
        let tree = DesktopGroups::new(self.state.layout_ref());
        self.refresh_spacing(&tree);
        let open = self.ctx.behavior.widget_popups.borrow().clone();
        for id in open {
            if self.fences.get(&id).is_some_and(|window| {
                window.dragging_caption()
                    || self
                        .ctx
                        .behavior
                        .size_move
                        .borrow()
                        .as_ref()
                        .is_some_and(|moving| moving.hwnd == window.hwnd())
            }) {
                continue;
            }
            if let Some(rect) = self.widget_popup_position(&tree, id, true) {
                if let Some(window) = self.fences.get(&id)
                    && window.rect() != rect
                {
                    window.set_hosted_bounds(rect);
                }
            } else {
                self.set_widget_popup(id, false);
            }
        }
        let open = self.ctx.behavior.widget_popups.borrow().clone();
        let mut groups: Vec<_> = self
            .state
            .fences()
            .iter()
            .filter(|fence| fence.desktop_members().next().is_some())
            .collect();
        let owners = &tree.owners;
        groups.sort_by_cached_key(|group| tree.path(group.id).count());
        let moving = self
            .ctx
            .behavior
            .size_move
            .borrow()
            .as_ref()
            .map(|drag| (drag.hwnd, drag.moving));
        let caption_drag = moving.filter(|(_, is_move)| *is_move).map(|(hwnd, _)| hwnd);
        let moving = moving.map(|(hwnd, _)| hwnd);
        let mut widget_hosts = Vec::new();
        let mut panel_slots = HashMap::new();
        let mut canvases = HashMap::new();
        for (&id, window) in &self.fences {
            let active = self.state.active_tab_of(id);
            let split = window.item_count() > 0
                && self
                    .state
                    .fence(active)
                    .is_some_and(|group| self.has_expanded_widgets(group));
            window.set_widget_split(split);
        }
        for group in groups {
            let host_id = self.state.host_of(group.id);
            let host = self.fences.get(&host_id);
            let showing =
                host.is_some_and(|host| {
                    host.shows_content()
                        && !self.anchor.borrow().as_ref().is_some_and(|anchor| {
                            anchor.quick_hides(host.hwnd(), self.windows_desktop)
                        })
                }) && self.on_current_desktop(group.id)
                    && tree.active(group.id);
            let installed: Vec<_> = group
                .desktop_members()
                .filter_map(|id| {
                    let window = self.fences.get(&id)?;
                    let member = self.state.fence(id)?;
                    let display = if group.group_fences.contains(&id) {
                        WidgetDisplay::Expanded
                    } else {
                        member.widget_display_in(group)
                    };
                    Some((id, window, display, member))
                })
                .collect();
            let mut placed = HashMap::new();
            let expanded: Vec<_> = installed
                .iter()
                .filter(|(_, _, mode, _)| *mode == WidgetDisplay::Expanded)
                .collect();
            if showing
                && !expanded.is_empty()
                && let Some(host) = host
            {
                let mut canvas = Canvas::new(host, group.id, group.locked);
                let minimums = expanded
                    .iter()
                    .map(|(id, window, _, _)| {
                        let own = window.panel_minimum();
                        let nested = self
                            .ctx
                            .behavior
                            .widget_canvases
                            .borrow()
                            .get(&(window.hwnd().0 as isize))
                            .and_then(Canvas::group_minimum)
                            .unwrap_or([0, 0]);
                        (*id, [own[0].max(nested[0]), own[1].max(nested[1])])
                    })
                    .collect();
                let members = expanded
                    .into_iter()
                    .map(|(id, window, _, f)| PanelPlacement {
                        spacing: self.ctx.behavior.magnets.spacing(window.hwnd()),
                        id: *id,
                        size: f.widget_hosted_size,
                        position: f.widget_hosted_position,
                    })
                    .collect();
                let frozen = self
                    .ctx
                    .behavior
                    .group_resize
                    .borrow()
                    .get(&(host.hwnd().0 as isize))
                    .cloned();
                let panels = arrange_group(
                    &mut canvas,
                    members,
                    &minimums,
                    host.item_count() > 0,
                    frozen,
                    moving == Some(host.hwnd()),
                );
                // Recover an already undersized group from an older configuration.
                if moving.is_none()
                    && !host.is_rolled()
                    && !host.rolling()
                    && host.animation_end_height_px().is_none()
                    && !owners.contains_key(&host_id)
                    && let Some([w, h]) = canvas.group_minimum()
                {
                    let mut rect = canvas.host;
                    rect.right = rect.right.max(rect.left + w);
                    rect.bottom = rect.bottom.max(rect.top + h);
                    if rect != canvas.host {
                        host.set_hosted_bounds(rect);
                        self.ctx.frames.request();
                    }
                }
                for (id, rect) in panels {
                    canvas.add_panel(&self.fences[&id], rect);
                    placed.insert(id, rect);
                }
                for (&id, &rect) in &placed {
                    let hwnd = self.fences[&id].hwnd();
                    panel_slots.insert(id, (canvas.resize_area(hwnd, rect), canvas.dpi));
                }
                canvases.insert(host.hwnd().0 as isize, canvas);
            }
            for (id, window, mode, _) in installed {
                let expanded = mode == WidgetDisplay::Expanded;
                let panel = placed.get(&id).copied();
                let popup = showing && !expanded && open.contains(&id);
                if (panel.is_some() || popup)
                    && let Some(host) = host
                {
                    widget_hosts.push((window.hwnd(), host.hwnd()));
                }
                if moving == Some(window.hwnd()) || window.dragging_caption() {
                    continue;
                }
                if let Some(rect) = panel
                    && window.rect() != rect
                {
                    window.set_hosted_bounds(rect);
                }
                let changed = window.set_off_desktop(panel.is_none() && !popup);
                if changed && (panel.is_some() || popup) {
                    window.show(true);
                }
            }
        }
        if let Some(anchor) = self.anchor.borrow_mut().as_mut() {
            anchor.set_widget_hosts(widget_hosts);
        }
        let hosted = Canvas::clip_layout(&canvases, caption_drag);
        for window in self.fences.values() {
            let hwnd = window.hwnd().0 as isize;
            let visible = canvases.get(&hwnd).is_some_and(Canvas::has_panels);
            window.finish_hosted_layout(visible, hosted.contains(&hwnd));
        }
        *self.ctx.behavior.widget_canvases.borrow_mut() = canvases;
        self.ctx.behavior.refresh_group_margins();
        *self.ctx.behavior.widget_windows.borrow_mut() = self
            .fences
            .iter()
            .filter_map(|(&id, window)| {
                let active = self.state.active_tab_of(id);
                let fence = self.state.fence(active)?;
                let host = self.state.fence(id)?;
                let widget = self.is_desktop_widget(id);
                let parent = owners.get(&id).copied();
                let accepts = if widget {
                    parent.is_none_or(|id| self.state.fence(id).is_some_and(|group| !group.locked))
                } else {
                    accepts_widgets(fence)
                };
                Some((
                    window.hwnd().0 as isize,
                    WidgetWindow {
                        fence: active,
                        widget,
                        movable: movable_fence(host)
                            && !host.locked
                            && !fence.locked
                            && !self.state.window_holds_inbox(id),
                        parent: parent
                            .and_then(|parent| self.window_for(parent))
                            .map(FenceWindow::hwnd),
                        accepts_widgets: accepts && !fence.locked,
                        hosted: parent.is_some(),
                        panel_slot: panel_slots.get(&id).copied(),
                    },
                ))
            })
            .collect();
    }
}

struct PanelPlacement {
    spacing: pecofence_core::ResolvedSpacing,
    id: FenceId,
    size: Option<WidgetHostedSize>,
    position: Option<[f32; 2]>,
}

fn plan_panels(
    canvas: &Canvas,
    members: Vec<PanelPlacement>,
    has_items: bool,
) -> Vec<(FenceId, RECT)> {
    let gaps: Vec<_> = members.iter().map(|m| m.spacing).collect();
    let slots = spaced_rects(canvas.area, &gaps, has_items, canvas.dpi);
    let mut requests: Vec<_> = members.into_iter().zip(slots).collect();
    // Reserve explicit positions first. Automatic members fit around them.
    requests.sort_by_key(|(member, _)| member.position.is_none());
    let mut occupied = canvas.obstacles(HWND::default());
    let mut placed = Vec::new();
    for (member, slot) in requests {
        let automatic = fit_panel(slot, member.size, canvas.dpi);
        let rect = if let Some(position) = member.position {
            let size = member.size.map_or(automatic, |size| {
                fit_panel(canvas.area, Some(size), canvas.dpi)
            });
            locate_panel(canvas.rect_at(position, size), canvas.area, &occupied).or_else(|| {
                locate_panel(canvas.rect_at(position, automatic), canvas.area, &occupied)
            })
        } else {
            locate_panel(automatic, canvas.area, &occupied)
        };
        if let Some(rect) = rect {
            occupied.push(rect);
            placed.push((member.id, rect));
        }
    }
    placed
}

/// Prefer the user-authored rectangles even when outside today's smaller host.
/// A legacy or partially automatic layout is seeded from the usual placement
/// pass; subsequent resize frames all use the same pre-gesture arrangement.
fn arrange_group(
    canvas: &mut Canvas,
    members: Vec<PanelPlacement>,
    minimums: &HashMap<FenceId, [i32; 2]>,
    has_items: bool,
    frozen: Option<Rc<GroupBasis>>,
    root: bool,
) -> Vec<(FenceId, RECT)> {
    canvas.split = has_items;
    let live = frozen.filter(|b| {
        b.group == canvas.group
            && b.dpi == canvas.dpi
            && !b.growing(canvas.host)
            && b.layout.panels.len() == members.len()
            && b.layout.panels.iter().all(|p| minimums.contains_key(&p.id))
    });
    let offset = live
        .as_ref()
        .map_or([0, 0], |b| b.offset(root, canvas.host));
    let basis = live.unwrap_or_else(|| {
        let mut rects: Vec<_> = members
            .iter()
            .filter_map(|m| Some((m.id, canvas.preferred_rect(m.position?, m.size?.size))))
            .collect();
        let automatic = members
            .iter()
            .all(|m| m.position.is_none() && m.size.is_none());
        if rects.len() != members.len()
            || rects.iter().enumerate().any(|(i, (_, r))| {
                rects[..i]
                    .iter()
                    .any(|(_, q)| crate::layout::clearance::overlaps(r, q, 0))
            })
        {
            let ids: Vec<_> = members.iter().map(|m| m.id).collect();
            let gaps: Vec<_> = members.iter().map(|m| m.spacing).collect();
            rects = plan_panels(canvas, members, has_items);
            if rects.len() != ids.len() {
                // A layout saved by an older build may already be too small.
                // Generate every slot, even before its parent can grow to the minimum.
                let mut reference = canvas.area;
                let gap = gaps
                    .iter()
                    .flat_map(|s| s.pair(*s, canvas.dpi.max(96) as f32 / 96.))
                    .max()
                    .unwrap_or_default();
                let extent = ids.len() as i32 * (gap + 1) * 2;
                reference.right = reference.right.max(reference.left + extent);
                reference.bottom = reference.bottom.max(reference.top + extent);
                rects = ids
                    .into_iter()
                    .zip(spaced_rects(reference, &gaps, has_items, canvas.dpi))
                    .collect();
            }
        }
        let panels = rects
            .into_iter()
            .map(|(id, preferred)| Panel {
                id,
                preferred,
                minimum: minimums[&id],
            })
            .collect();
        Rc::new(GroupBasis {
            layout: PanelLayout::new(panels),
            group: canvas.group,
            host: canvas.host,
            dpi: canvas.dpi,
            automatic,
        })
    });
    // Manually placed panels may use clear space beside icons as well as the
    // lower half. Reserve the icon band if the proposed projection hits a cell.
    let mut placed = basis.layout.fit(canvas.area, offset);
    if has_items {
        let obstacles = canvas.obstacles(HWND::default());
        if placed.iter().any(|(_, r)| {
            obstacles
                .iter()
                .any(|q| crate::layout::clearance::overlaps(r, q, 0))
        }) {
            placed = basis.layout.fit(canvas.layout_area(true), offset);
        }
    }
    canvas.basis = Some(basis);
    placed
}

fn fit_panel(slot: RECT, saved: Option<WidgetHostedSize>, dpi: u32) -> RECT {
    let Some(saved) = saved else { return slot };
    let scale = dpi.max(96) as f32 / 96.0;
    let axis = |start: i32, end: i32, index: usize| {
        let size = ((saved.size[index] * scale).round() as i32).clamp(1, (end - start).max(1));
        let offset =
            ((saved.offset[index] * scale).round() as i32).clamp(0, (end - start - size).max(0));
        (start + offset, start + offset + size)
    };
    let (left, right) = axis(slot.left, slot.right, 0);
    let (top, bottom) = axis(slot.top, slot.bottom, 1);
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

fn remember_panel_size(
    saved: Option<WidgetHostedSize>,
    rect: RECT,
    before: RECT,
    slot: RECT,
    dpi: u32,
) -> WidgetHostedSize {
    let scale = dpi.max(96) as f32 / 96.0;
    let mut size = WidgetHostedSize {
        size: [
            (rect.right - rect.left) as f32 / scale,
            (rect.bottom - rect.top) as f32 / scale,
        ],
        offset: [
            (rect.left - slot.left) as f32 / scale,
            (rect.top - slot.top) as f32 / scale,
        ],
    };
    if let Some(saved) = saved {
        for (axis, unchanged) in [
            (rect.left, rect.right) == (before.left, before.right),
            (rect.top, rect.bottom) == (before.top, before.bottom),
        ]
        .into_iter()
        .enumerate()
        {
            if unchanged {
                size.size[axis] = saved.size[axis];
                size.offset[axis] = saved.offset[axis];
            }
        }
    }
    size
}

use crate::layout::clearance::fits as popup_fits;

fn popup_rect(
    work: RECT,
    host: RECT,
    preferred: RECT,
    occupied: &[RECT],
    gap: i32,
    min_height: i32,
) -> Option<RECT> {
    use crate::layout::clearance::{nearest_free_apart, nearest_free_shorter};
    let (w, h) = (
        preferred.right - preferred.left,
        preferred.bottom - preferred.top,
    );
    [
        (host.right + gap, preferred.top),
        (host.left - w - gap, preferred.top),
        (preferred.left, host.bottom + gap),
        (preferred.left, host.top - h - gap),
    ]
    .into_iter()
    .map(|(left, top)| RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    })
    .find(|r| popup_fits(r, &work, occupied))
    .or_else(|| nearest_free_apart(&preferred, occupied, &work, gap))
    .or_else(|| nearest_free_shorter(&preferred, occupied, &work, gap, min_height))
}

fn standalone_rect(work: RECT, at: (i32, i32), size: [f32; 2], scale: f32) -> RECT {
    let width = ((size[0] * scale).round() as i32).clamp(1, (work.right - work.left).max(1));
    let height = ((size[1] * scale).round() as i32).clamp(1, (work.bottom - work.top).max(1));
    let left =
        at.0.saturating_sub(width / 2)
            .max(work.left)
            .min(work.right - width);
    let top =
        at.1.saturating_sub((14.0 * scale) as i32)
            .max(work.top)
            .min(work.bottom - height);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[cfg(test)]
fn widget_rects(rect: RECT, count: usize, has_items: bool, dpi: u32) -> Vec<RECT> {
    spaced_rects(
        rect,
        &vec![pecofence_core::SnappingSettings::default().global_spacing(); count],
        has_items,
        dpi,
    )
}
fn spaced_rects(
    mut rect: RECT,
    spacing: &[pecofence_core::ResolvedSpacing],
    has_items: bool,
    dpi: u32,
) -> Vec<RECT> {
    let count = spacing.len();
    if count == 0 {
        return Vec::new();
    }
    let scale = dpi.max(96) as f32 / 96.;
    if has_items {
        rect.top += (rect.bottom - rect.top) / 2;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let cols = (f64::sqrt(count as f64 * width.max(1) as f64 / height.max(1) as f64).round()
        as usize)
        .clamp(1, count);
    let rows = count.div_ceil(cols);
    // Keep tracks aligned. Each shared gutter accommodates its widest adjacent pair.
    let mut x = vec![0; cols];
    let mut y = vec![0; rows];
    for (i, s) in spacing.iter().enumerate() {
        let (c, r) = (i % cols, i / cols);
        if c > 0 {
            x[c] = x[c].max(s.pair(spacing[i - 1], scale)[0]);
        }
        if r > 0 {
            y[r] = y[r].max(s.pair(spacing[i - cols], scale)[1]);
        }
    }
    for v in [&mut x, &mut y] {
        for i in 1..v.len() {
            v[i] += v[i - 1];
        }
    }
    let width = width - x[cols - 1];
    let height = height - y[rows - 1];
    let (cols, rows) = (cols as i32, rows as i32);
    if width < cols || height < rows {
        return Vec::new();
    }
    (0..count as i32)
        .map(|i| {
            let (col, row) = (i % cols, i / cols);
            let (x, y) = (rect.left + x[col as usize], rect.top + y[row as usize]);
            RECT {
                left: x + col * width / cols,
                top: y + row * height / rows,
                right: x + (col + 1) * width / cols,
                bottom: y + (row + 1) * height / rows,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_spacing_uses_adjacent_track_gaps_and_asymmetric_padding() {
        use pecofence_core::ResolvedSpacing;
        for dpi in [96, 120, 144, 168, 192] {
            let scale = dpi as f32 / 96.;
            let px = |n: f32| (n * scale).round() as i32;
            let frame = RECT {
                left: 0,
                top: 36,
                right: 1200,
                bottom: 436,
            };
            let area = crate::fence_window::hosted::padded_area(
                frame,
                crate::layout::GridMetrics::for_icon_size(48, 2),
                scale,
                &[],
                Some([1., 3., 4., 2.5]),
            );
            assert_eq!(
                [area.left, area.top, area.right, area.bottom],
                [px(2.5), 36 + px(1.), 1200 - px(3.), 436 - px(4.)]
            );
            let settings = [0.5, 2., 10.5].map(|x| ResolvedSpacing {
                gap: [x, 6.],
                padding: None,
            });
            let slots = spaced_rects(area, &settings, false, dpi);
            assert_eq!(slots.len(), 3);
            assert_eq!(slots[1].left - slots[0].right, px(2.));
            assert_eq!(slots[2].left - slots[1].right, px(10.5));
            assert_eq!((slots[0].left, slots[2].right), (area.left, area.right));
            let column = RECT {
                right: 300,
                bottom: 1200,
                ..area
            };
            let slots = spaced_rects(column, &settings, false, dpi);
            assert_eq!(slots[1].top - slots[0].bottom, px(6.));
        }
    }

    #[test]
    fn group_names_use_the_first_available_windows_suffix() {
        let available = |titles: &[&str]| next_group_title("New Fence", titles.iter().copied());
        assert_eq!(available(&["Programs", "New Fence (2)"]), "New Fence");
        assert_eq!(available(&["new fence", "New Fence (3)"]), "New Fence (2)");
        assert_eq!(
            available(&["New Fence", "NEW FENCE (2)", "New Fence (3)"]),
            "New Fence (4)"
        );
    }

    #[test]
    fn popup_avoids_a_fence_in_the_preferred_clock_position() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1030,
            bottom: 650,
        };
        let host = RECT {
            left: 25,
            top: 295,
            right: 400,
            bottom: 629,
        };
        let countdown = RECT {
            left: 599,
            top: 408,
            right: 879,
            bottom: 648,
        };
        let old = RECT {
            left: 408,
            top: 346,
            right: 688,
            bottom: 586,
        };
        let occupied = [host, countdown];
        assert!(!popup_fits(&old, &work, &occupied));
        let found = popup_rect(work, host, old, &occupied, 8, 140).unwrap();
        assert!(popup_fits(&found, &work, &occupied));
        assert_eq!(
            (found.right - found.left, found.bottom - found.top),
            (280, 240)
        );
    }

    #[test]
    fn popup_stays_closed_if_no_usable_size_fits_beside_a_group() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 240,
        };
        let host = RECT {
            left: 0,
            top: 0,
            right: 240,
            bottom: 240,
        };
        let other = RECT {
            left: 240,
            top: 0,
            right: 480,
            bottom: 240,
        };
        let preferred = RECT {
            left: 0,
            top: 0,
            right: 250,
            bottom: 200,
        };
        assert!(popup_rect(work, host, preferred, &[host, other], 8, 140).is_none());
    }

    #[test]
    fn two_icon_popups_fit_without_moving_or_overlapping_the_first() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 820,
        };
        let host = RECT {
            left: 440,
            top: 180,
            right: 820,
            bottom: 550,
        };
        let preferred = RECT {
            left: 510,
            top: 250,
            right: 790,
            bottom: 490,
        };
        let first = popup_rect(work, host, preferred, &[host], 8, 140).unwrap();
        let second = popup_rect(work, host, preferred, &[host, first], 8, 140).unwrap();
        assert!(popup_fits(&first, &work, &[host, second]));
        assert!(popup_fits(&second, &work, &[host, first]));
    }

    #[test]
    fn panel_restores_a_user_resize_after_the_host_grows_and_across_dpis() {
        let slot = RECT {
            left: 30,
            top: 40,
            right: 480,
            bottom: 340,
        };
        let after = RECT {
            left: 120,
            top: 70,
            right: 450,
            bottom: 280,
        };
        let saved = remember_panel_size(None, after, slot, slot, 144);
        assert_eq!(saved.size, [220.0, 140.0]);
        assert_eq!(saved.offset, [60.0, 20.0]);
        assert_eq!(fit_panel(slot, Some(saved), 144), after);
        let cramped = RECT {
            right: 240,
            bottom: 145,
            ..slot
        };
        assert_eq!(fit_panel(cramped, Some(saved), 144), cramped);
        let narrower = RECT {
            right: 210,
            ..cramped
        };
        let saved = remember_panel_size(Some(saved), narrower, cramped, cramped, 144);
        assert_eq!(saved.size, [120.0, 140.0]);
        assert_eq!(
            fit_panel(slot, Some(saved), 96),
            RECT {
                left: 30,
                top: 60,
                right: 150,
                bottom: 200
            }
        );
    }

    #[test]
    fn only_an_empty_drag_created_group_without_rules_or_tabs_is_pruned() {
        let mut group = sample_group();
        let member = uuid::Uuid::new_v4();
        assert!(!prunable_group(&group, &[]));
        group.drag_created_group = true;
        assert!(prunable_group(&group, &[]));
        group.widgets.push(member);
        assert!(!prunable_group(&group, &[]));
        group.widgets.clear();
        group.group_fences.push(member);
        assert!(!prunable_group(&group, &[]));
        group.group_fences.clear();
        group.items.push(pecofence_core::ItemRef {
            item_id: member,
            manual_index: None,
            assigned_by: pecofence_core::AssignedBy::Migration,
        });
        assert!(!prunable_group(&group, &[]));
        group.items.clear();
        group.tab_order.push(member);
        assert!(!prunable_group(&group, &[]));
        group.tab_order.clear();
        let rule = pecofence_core::rules::Rule::new(
            "Keep",
            pecofence_core::rules::Target::Fence(group.id),
            vec![],
        );
        assert!(!prunable_group(&group, &[rule]));
        assert!(prunable_group(&group, &[]));
    }

    fn sample_group() -> Fence {
        Fence::new(
            "Group",
            pecofence_core::FenceKind::Virtual,
            pecofence_core::NormGeometry {
                monitor: "test".into(),
                x: 0.,
                y: 0.,
                w: 300.,
                h: 200.,
                work_w: 1920.,
                work_h: 1080.,
                anchor: pecofence_core::Anchor::LeftTop,
            },
        )
    }

    #[test]
    fn switching_tab_groups_hides_the_previous_subtree_and_keeps_host_spacing() {
        let [mut host, mut second, mut a, mut b, c, d] = std::array::from_fn(|_| sample_group());
        let ids = [a.id, b.id, c.id, d.id];
        let second_id = second.id;
        host.fence_spacing = pecofence_core::FenceSpacing::Custom {
            gap: [5.5, 12.],
            padding: [4.; 4],
        };
        host.group_fences.push(a.id);
        second.tab_host = Some(host.id);
        second.group_fences.push(b.id);
        a.group_fences.push(c.id);
        b.group_fences.push(d.id);
        let mut layout = pecofence_core::Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![host, second, a, b, c, d],
        };
        for page in [None, Some(second_id), None] {
            layout.fences[0].active_tab = page;
            let tree = DesktopGroups::new(&layout);
            for (i, id) in ids.into_iter().enumerate() {
                assert_eq!(tree.active(id), i % 2 == usize::from(page.is_some()));
                assert_eq!(tree.spacing(id, Default::default()).gap, [5.5, 12.]);
            }
        }
        layout.fences[3].fence_spacing = pecofence_core::FenceSpacing::Global;
        assert_eq!(
            DesktopGroups::new(&layout)
                .spacing(ids[3], Default::default())
                .gap,
            [0.; 2]
        );
    }

    #[test]
    fn a_nested_group_cannot_become_a_member_of_itself_or_a_descendant() {
        let top = uuid::Uuid::new_v4();
        let middle = uuid::Uuid::new_v4();
        let bottom = uuid::Uuid::new_v4();
        let owners = HashMap::from([(middle, top), (bottom, middle)]);
        assert!(would_cycle(&owners, top, top));
        assert!(would_cycle(&owners, bottom, top));
        assert!(would_cycle(&owners, bottom, middle));
        assert!(!would_cycle(&owners, top, bottom));
    }

    #[test]
    fn widget_panels_fit_in_the_group_and_leave_icons_their_own_space() {
        let area = RECT {
            left: -640,
            top: 20,
            right: 0,
            bottom: 520,
        };
        for dpi in [96, 144, 192] {
            for n in [1, 2, 3, 6, 12] {
                let panels = widget_rects(area, n, true, dpi);
                assert_eq!(panels.len(), n);
                for (i, panel) in panels.iter().enumerate() {
                    assert!(panel.top >= 270 && panel.bottom <= 520);
                    assert!(panel.left >= -640 && panel.right <= 0);
                    assert!(panel.right > panel.left && panel.bottom > panel.top);
                    for other in &panels[..i] {
                        assert!(
                            other.right <= panel.left
                                || other.left >= panel.right
                                || other.bottom <= panel.top
                                || other.top >= panel.bottom
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn detaching_uses_the_standalone_dips_at_the_destination_dpi() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let original = [320.0, 210.0];
        for (scale, expected) in [(1.0, (320, 210)), (1.5, (480, 315)), (2.0, (640, 420))] {
            let rect = standalone_rect(work, (-10, 1000), original, scale);
            assert_eq!((rect.right - rect.left, rect.bottom - rect.top), expected);
            assert!(rect.right <= 0 && rect.bottom <= 1080);
        }
        let cramped = RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 160,
        };
        assert_eq!(standalone_rect(cramped, (40, 40), original, 1.5), cramped);
        assert_eq!(standalone_rect(work, (-100, 80), original, 1.5).right, 0);
    }
}
