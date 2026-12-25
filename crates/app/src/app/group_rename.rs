//! F2 or 重命名 on several selected icons (feedback #392): the name box opens on one of them and
//! names all, numbered as File Explorer numbers them (`rename_series`); one Ctrl+Z takes it back.

use super::items::{RenameError, rename_on_disk};
use super::*;
use pecofence_core::rename_series::{series_names, split_ext};

/// A file and the path it is to have.
pub(super) type Renaming = (ItemId, PathBuf, PathBuf);

/// The two are one name, also in another case.
pub(super) fn same_name(a: &Path, b: &Path) -> bool {
    ItemKey::from_path(&a.to_string_lossy()) == ItemKey::from_path(&b.to_string_lossy())
}

impl App {
    /// Opens the name box on `lead` (the icon with the focus, or the one that was
    /// right-clicked) for all of `items`, the selected icons in the order of the view: the
    /// numbers go on from `lead` to the end and around to the start. Special icons (回收站)
    /// are left out.
    pub(super) fn rename_items(&mut self, fence: FenceId, lead: ItemId, mut items: Vec<ItemId>) {
        let at = items.iter().position(|id| *id == lead).unwrap_or(0);
        items.rotate_left(at);
        let is_file = |app: &Self, id: &ItemId| {
            (app.state.item(*id)).is_some_and(|it| !it.is_namespace() && it.path().is_some())
        };
        let Some(lead) = items.iter().copied().find(|id| is_file(self, id)) else {
            return;
        };
        let mut rest = self.with_loose_selection(fence, items);
        rest.retain(|id| *id != lead && is_file(self, id));
        self.begin_item_rename(fence, lead);
        if crate::rename::active_item_text(lead).is_some() && !rest.is_empty() {
            tracing::info!(others = rest.len(), "name box opened for several icons");
            crate::rename::set_active_rest(rest);
        }
    }

    /// The name box of `lead` closed over `typed`: `lead` and `rest` get that name. False: there
    /// is nothing to rename; else `show_awaited_name` runs when the files have their names.
    pub(super) fn rename_group(&mut self, lead: ItemId, rest: Vec<ItemId>, typed: &str) -> bool {
        let Some(it) = self.state.item(lead) else {
            return false;
        };
        let typed = typed.trim();
        if typed.is_empty() || typed == it.display_name {
            return false;
        }
        let file_name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        // Each file keeps its own extension (a folder has none). One the box showed is no part
        // of the common name, also when another was typed.
        let lead_name = it
            .path()
            .and_then(|p| file_name(Path::new(p)))
            .unwrap_or_default();
        let shown = !it.is_folder
            && !split_ext(&lead_name).1.is_empty()
            && crate::rename::rename_hidden_suffix(&it.display_name, &lead_name, false).is_empty();
        let base = if shown { split_ext(typed).0 } else { typed };
        let base = base.trim_end_matches(['.', ' ']).to_string();
        let (mut files, mut exts) = (Vec::new(), Vec::new());
        for id in std::iter::once(lead).chain(rest) {
            let Some(it) = self.state.item(id).filter(|it| !it.is_namespace()) else {
                continue;
            };
            let Some(path) = it.path().map(PathBuf::from) else {
                continue;
            };
            let name = file_name(&path).unwrap_or_default();
            let ext = if it.is_folder { "" } else { split_ext(&name).1 };
            exts.push(ext.to_string());
            files.push((id, path));
        }
        tracing::info!(
            files = files.len(),
            extension_shown = shown,
            "one name for several icons"
        );
        let plan = move || {
            let names = series_names(&base, &exts, |i, name| {
                let to = files[i].1.with_file_name(name);
                !same_name(&files[i].1, &to) && to.exists()
            });
            (files.into_iter().zip(names))
                .map(|((id, from), name)| {
                    let to = from.with_file_name(name);
                    (id, from, to)
                })
                .collect()
        };
        self.rename_files(lead, plan, true);
        true
    }

    /// Renames what `plan` says, on a thread (the disk or a share's server may keep it
    /// waiting); then the item table, the views and Ctrl+Z (`undoable`) follow in one go. Files
    /// this process may not rename go to the shell, which asks for the permission once.
    pub(super) fn rename_files(
        &mut self,
        lead: ItemId,
        plan: impl FnOnce() -> Vec<Renaming> + Send + 'static,
        undoable: bool,
    ) {
        let work = move || {
            let mut out = Vec::new();
            for (id, from, to) in plan() {
                if from != to {
                    let done = rename_on_disk(&from, &to, same_name(&from, &to));
                    out.push(((id, from, to), done));
                }
            }
            out
        };
        type Shown = Option<Box<dyn FnOnce(&mut App)>>;
        type Out = Vec<(Renaming, std::result::Result<(), RenameError>)>;
        let then = move |app: &mut App, out: Out, shown: Shown| {
            let (mut done, mut denied, mut error) = (Vec::new(), Vec::new(), None);
            for (file, result) in out {
                match result {
                    Ok(()) => done.push(file),
                    Err(RenameError::Denied(_)) => denied.push(file),
                    Err(e) => error = error.or(Some(e)),
                }
            }
            tracing::info!(
                renamed = done.len(),
                to_the_shell = denied.len(),
                ?error,
                undoable,
                "several icons renamed"
            );
            app.renamed(&done);
            if let Some(shown) = shown {
                shown(app);
            }
            // A folder fence's item has a new id, made from its path.
            if let Some((id, _, to)) = done.iter().find(|(id, ..)| *id == lead) {
                let new_id = crate::state::portal_item_id(&to.to_string_lossy());
                for w in app.fences.values() {
                    w.reveal_item(*id);
                    w.reveal_item(new_id);
                }
            }
            let pairs = |files: &[Renaming]| -> Vec<(PathBuf, PathBuf)> {
                files
                    .iter()
                    .map(|(_, from, to)| (from.clone(), to.clone()))
                    .collect()
            };
            if undoable && !(done.is_empty() && denied.is_empty()) {
                app.note_rename_for_undo([pairs(&done), pairs(&denied)].concat());
            }
            if !denied.is_empty() {
                for (_, _, to) in &denied {
                    app.state.forget_orphan_at(to);
                }
                let owner = app.owner_of_item(denied[0].0);
                app.start_shell_rename(pairs(&denied), owner, false);
            }
            match error {
                Some(RenameError::Exists) => app.toast(Self::name_taken()),
                Some(RenameError::Io(e)) => {
                    app.toast(pecofence_core::i18n::format("重命名失败：{0}", &[e]));
                }
                _ => {}
            }
            app.show_awaited_name();
        };
        let path = self
            .state
            .item(lead)
            .and_then(|it| it.path().map(PathBuf::from));
        let share = path
            .filter(|p| self.state.is_portal_item(lead) && crate::state::on_share(p))
            .and_then(|p| p.parent().map(Path::to_path_buf));
        match share {
            Some(dir) => self.on_share_thread(dir, work, move |app, out, shown| {
                then(app, out, Some(shown))
            }),
            None => self.on_disk_thread(work, move |app, out| then(app, out, None)),
        }
    }
}
