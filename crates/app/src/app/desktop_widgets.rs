//! Desktop widget membership uses existing fence IDs. A hosted widget keeps its
//! own window and runtime, while the group's layout owns its transient bounds.

use super::*;
use pecofence_core::Fence;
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
}
#[cfg(test)]
mod tests {
    use super::*;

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
}
