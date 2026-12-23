//! Ctrl+Z in a fence, as on the desktop: undoes the newest thing the user did in the fences.
//! Put back here: a fence move or resize, icons moved between fences, a fence deleted from
//! its menu, a 「立即应用」 of the sorting rules, a rename made in a fence, a folder or text
//! file made from a fence. File operations the shell recorded in Windows' own undo list (a
//! delete to the Recycle Bin, files moved or copied into a folder or onto the desktop, a
//! paste) are handed to Windows: Ctrl+Z runs the desktop view's undo command. Layout steps and
//! file steps share one stack, newest first. A short stack in memory, gone at restart and
//! when the whole layout is replaced (import, backup, snapshot restore).

use super::*;
use crate::state::{DeletedFence, FolderRename};
use items::RenameError;

/// Steps kept; the oldest go first.
const UNDO_KEPT: usize = 20;
/// Bounds changes this close together are one step: a group drag ends with one per fence.
const SAME_GESTURE: Duration = Duration::from_millis(400);
/// How long after a fence was moved the desktop icons sent to other cells count as its doing.
const DISPLACED_WITHIN: Duration = Duration::from_secs(2);

pub(super) enum UndoStep {
    /// Fences moved or resized: where each one was (its expanded rect, device px). `icons`:
    /// the hand-placed icons of the 「桌面」 fence that the move sent to other cells, with the
    /// cell each had and the cell it was sent to (`note_displaced_for_undo`).
    Bounds {
        at: Instant,
        rects: Vec<(FenceId, RECT)>,
        icons: Option<(FenceId, Vec<(ItemId, [u16; 2], [u16; 2])>)>,
    },
    /// Desktop icons moved into `to`: where each one was.
    Items {
        to: FenceId,
        places: Vec<(FenceId, pecofence_core::ItemRef)>,
        closed_groups: Vec<super::desktop_widgets::ClosedGroup>,
    },
    /// Icons dragged to another place of their own fence: the 手动 place every icon of the
    /// fence had before, and, on a 「桌面」 that places its icons freely, the grid cells the
    /// moved ones stood in.
    Order {
        fence: FenceId,
        places: Vec<(ItemId, Option<u32>)>,
        cells: Vec<(ItemId, [u16; 2])>,
    },
    /// The order before icons were dragged within a folder shown in a fence.
    FolderOrder {
        fence: FenceId,
        folder: String,
        order: Vec<String>,
    },
    /// A fence deleted from its menu.
    Deleted(Box<DeletedFence>),
    /// A fence sent away from the current virtual desktop (its menu, Settings): the desktops
    /// its window showed on before (empty: every desktop).
    Desktops { fence: FenceId, before: Vec<String> },
    /// A fence made by hand (the rectangle's button, a fence's or the tray's menu): Ctrl+Z
    /// takes it away again while nothing would go with it (no icons, no rule, no note text).
    NewFence(FenceId),
    /// The fence 「桌面」's "+N" mark made for the icons that found no cell: Ctrl+Z puts those
    /// icons back into 「桌面」 and takes the fence away if nothing else is in it by then.
    SpillFence { fence: FenceId, items: Vec<ItemId> },
    /// Icons 「立即应用」 sorted: where each was, grouped by the fence it went to.
    Refiled {
        id: u64,
        places: Vec<(FenceId, Vec<(FenceId, pecofence_core::ItemRef)>)>,
    },
    /// A file renamed in a fence (renamed directly, so Windows' undo list does not hold it).
    Renamed { from: PathBuf, to: PathBuf },
    /// A to-do dragged to another line of a note, or ticked by a click on its check box,
    /// while the note is not being edited (`what` for the log): the note's text before and
    /// after. Ctrl+Z puts the text back while the note still reads as the step left it; once
    /// it was changed in another way the step is spent, so nothing written since is lost.
    NoteLine {
        fence: FenceId,
        before: String,
        after: String,
        what: &'static str,
    },
    /// Folders or files made from a fence (made directly too): Ctrl+Z moves them to the
    /// Recycle Bin, as Explorer's own undo of 新建 does, without a record in Windows' undo list
    /// (a record would be the newest one there, and the next step handed to Windows would
    /// bring the item back instead of undoing its own operation). Each path comes with the
    /// item's creation time: whatever else has that name by the time of the undo (the item
    /// was renamed, another one was made under its first name) is not it and stays.
    Created {
        items: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    },
    /// A file operation the shell recorded in Windows' undo list: Ctrl+Z passes the undo on.
    /// Windows undoes the newest operation of its list, which is this one unless another
    /// program's came after it, exactly as Ctrl+Z on the desktop would.
    /// `paths`: the first files of a delete, to see afterwards whether Windows brought them
    /// back (it keeps no record of a very large delete, and its undo then does nothing).
    Shell {
        what: &'static str,
        paths: Vec<PathBuf>,
    },
    /// A file operation nothing can undo (a permanent delete): Ctrl+Z says so and stops there,
    /// rather than put back an older step the user did not mean.
    Permanent { what: &'static str },
    /// A fence dragged by its title onto another fence's title: it became a tab there. `tabs`
    /// are the tabs its own window had (itself among them, in strip order), `before` where that
    /// window stood before the drag (its expanded rect, device px).
    Merged {
        fence: FenceId,
        tabs: Vec<FenceId>,
        before: RECT,
    },
    /// A tab dragged out of its window, or split out from the tab menu. `settled` once the
    /// drag that tore it off has ended: until then the new window's move is part of this step.
    Split {
        change: Box<pecofence_core::TabDetach>,
        settled: bool,
    },
}

/// What the notice's 撤销 undoes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UndoNotice {
    /// The fence deleted from its menu.
    Deleted(FenceId),
    /// The 「立即应用」 step of this id.
    Refiled(u64),
    /// The fence sent to another virtual desktop.
    Desktops(FenceId),
}

/// Ids of the 「立即应用」 steps, so the notice undoes its own one.
static NEXT_REFILED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl UndoStep {
    pub(super) fn folder_item_renamed(&mut self, rename: &FolderRename) {
        if let Self::FolderOrder { folder, order, .. } = self {
            rename.rekey_order(folder, order);
            if let Some(new) = rename.rekey_folder(folder) {
                *folder = new;
            }
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Bounds { .. } => "bounds",
            Self::Items { .. } => "items",
            Self::Order { .. } | Self::FolderOrder { .. } => "icon order",
            Self::Deleted(_) => "deleted fence",
            Self::Desktops { .. } => "virtual desktops",
            Self::NewFence(_) => "new fence",
            Self::SpillFence { .. } => "fence for icons without a cell",
            Self::Refiled { .. } => "rules applied",
            Self::Renamed { .. } => "rename",
            Self::NoteLine { what, .. } => what,
            Self::Created { .. } => "new item",
            Self::Shell { what, .. } | Self::Permanent { what } => what,
            Self::Merged { .. } => "merge into tabs",
            Self::Split { .. } => "tab split out",
        }
    }
}

impl App {
    fn push_undo(&mut self, step: UndoStep) {
        tracing::info!(
            kind = step.kind(),
            depth = self.undo.len() + 1,
            "undo step noted"
        );
        self.undo.push(step);
        if self.undo.len() > UNDO_KEPT {
            self.undo.remove(0);
        }
    }

    /// A to-do of note `fence` was dragged to another line or ticked (`what`): the note's
    /// text until then and since. A drag gives the fence the keyboard, so a Ctrl+Z right
    /// after it lands here.
    pub(super) fn note_line_for_undo(
        &mut self,
        fence: FenceId,
        before: String,
        after: String,
        what: &'static str,
    ) {
        self.push_undo(UndoStep::NoteLine {
            fence,
            before,
            after,
            what,
        });
    }

    /// The whole layout was replaced: no step applies to it any more.
    pub(super) fn clear_undo(&mut self, why: &'static str) {
        if !self.undo.is_empty() {
            tracing::info!(steps = self.undo.len(), why, "undo steps dropped");
            self.undo.clear();
        }
        self.undo_notice = None;
    }

    /// A user move or resize of `fence` that left `before` (its expanded rect until then).
    pub(super) fn note_bounds_for_undo(&mut self, fence: FenceId, before: RECT) {
        // The drag that tore this tab off ends here: where the new window was let go belongs
        // to the split, which Ctrl+Z takes back as a whole.
        if let Some(UndoStep::Split { change, settled }) = self.undo.last_mut()
            && change.tab == fence
            && !*settled
        {
            *settled = true;
            tracing::debug!(%fence, "undo: the torn-off tab's move stays part of its split");
            return;
        }
        let now = Instant::now();
        if let Some(UndoStep::Bounds { at, rects, .. }) = self.undo.last_mut()
            && now.duration_since(*at) < SAME_GESTURE
            && !rects.iter().any(|(f, _)| *f == fence)
        {
            rects.push((fence, before));
            *at = now;
            return;
        }
        self.push_undo(UndoStep::Bounds {
            at: now,
            rects: vec![(fence, before)],
            icons: None,
        });
    }

    /// The window of 「桌面」 (`desk`, 自由摆放) gave icons the cells `cells`, placing them from
    /// the saved cells `from`. Right after a fence was moved, the icons that had a cell and
    /// got another one are the ones that fence was let go on: Ctrl+Z of the move puts them back
    /// as well (the fence went back and the icons stayed where it had sent them).
    pub(super) fn note_displaced_for_undo(
        &mut self,
        desk: FenceId,
        from: &std::collections::BTreeMap<ItemId, [u16; 2]>,
        cells: &[(ItemId, [u16; 2])],
    ) {
        let Some(UndoStep::Bounds { at, icons, .. }) = self.undo.last_mut() else {
            return;
        };
        if at.elapsed() >= DISPLACED_WITHIN {
            return;
        }
        let moved: Vec<(ItemId, [u16; 2], [u16; 2])> = cells
            .iter()
            .filter_map(|(item, cell)| {
                from.get(item)
                    .filter(|old| *old != cell)
                    .map(|old| (*item, *old, *cell))
            })
            .collect();
        if moved.is_empty() {
            return;
        }
        let list = &mut icons.get_or_insert_with(|| (desk, Vec::new())).1;
        let before = list.len();
        for (item, old, sent) in moved {
            // Sent on twice within one move: the first cell is the one it goes back to.
            match list.iter_mut().find(|(i, ..)| *i == item) {
                Some(noted) => noted.2 = sent,
                None => list.push((item, old, sent)),
            }
        }
        tracing::info!(
            icons = list.len() - before,
            "undo: desktop icons the moved fence sent to other cells are noted with the move"
        );
    }

    /// Ctrl+Z of a fence move: the desktop icons it had sent to other cells go back to theirs.
    /// One the user has put elsewhere since, one whose cell another icon has taken, and one
    /// that left 「桌面」 stay. `glides`: a
    /// fence is still on its way back and covers the cells; the arrange at the end of its
    /// glide places the icons.
    fn put_desktop_icons_back(
        &mut self,
        desk: FenceId,
        icons: &[(ItemId, [u16; 2], [u16; 2])],
        glides: bool,
    ) {
        let Some(now) = self
            .state
            .fence(desk)
            .filter(|f| f.free_placement && f.desktop_layout)
            .map(|f| f.desktop_cells.clone())
        else {
            return;
        };
        let going: Vec<(ItemId, [u16; 2])> = icons
            .iter()
            .filter(|(item, _, sent)| now.get(item) == Some(sent))
            .map(|(item, old, _)| (*item, *old))
            .collect();
        let back: Vec<(ItemId, [u16; 2])> = going
            .iter()
            .filter(|(_, old)| {
                !now.iter()
                    .any(|(other, c)| c == old && !going.iter().any(|(g, _)| g == other))
            })
            .copied()
            .collect();
        tracing::info!(
            noted = icons.len(),
            back = back.len(),
            glides,
            "undo: desktop icons go back to the cells they had before the fence was moved"
        );
        if back.is_empty() || !self.state.set_desktop_cells(desk, &back) {
            return;
        }
        self.schedule_save();
        if !glides {
            self.arrange_desktop_fence();
        }
    }

    /// `fence` was dropped on another fence's title and is a tab there now. The drag noted
    /// where its window stood before (a Bounds step): that step becomes the merge's, so Ctrl+Z
    /// splits the fence out again at that place. A merge that no move of the window preceded
    /// (a tab torn off and dropped on another strip in one drag) is covered by its split.
    pub(super) fn note_merge_for_undo(&mut self, fence: FenceId, tabs: &[FenceId]) {
        let Some(UndoStep::Bounds { rects, .. }) = self.undo.last_mut() else {
            tracing::debug!(%fence, "undo: merge not noted, no move of the window before it");
            return;
        };
        let Some(i) = rects.iter().position(|(f, _)| *f == fence) else {
            tracing::debug!(%fence, "undo: merge not noted, the last move was another fence's");
            return;
        };
        let (_, before) = rects.remove(i);
        if rects.is_empty() {
            self.undo.pop();
        }
        self.push_undo(UndoStep::Merged {
            fence,
            tabs: tabs.to_vec(),
            before,
        });
    }

    /// `fence`, a window of its own until now, was merged into another from the tab menu's
    /// 合并到…: Ctrl+Z splits it out again where it stood (`before`, its expanded rect).
    pub(super) fn note_menu_merge_for_undo(
        &mut self,
        fence: FenceId,
        tabs: &[FenceId],
        before: RECT,
    ) {
        self.push_undo(UndoStep::Merged {
            fence,
            tabs: tabs.to_vec(),
            before,
        });
    }

    /// A tab left its window (`change`), by a drag (`from_drag`) or from the tab menu.
    pub(super) fn note_split_for_undo(
        &mut self,
        change: pecofence_core::TabDetach,
        from_drag: bool,
    ) {
        self.push_undo(UndoStep::Split {
            change: Box::new(change),
            settled: !from_drag,
        });
    }

    /// The tear-off was cancelled (Esc, the right button): its step goes with it.
    pub(super) fn drop_split_step(&mut self, tab: FenceId) {
        if matches!(self.undo.last(), Some(UndoStep::Split { change, .. }) if change.tab == tab) {
            self.undo.pop();
            tracing::debug!(%tab, "undo: the cancelled tear-off is no step");
        }
    }

    /// Desktop icons the user moved into `to` from `places` (see `AppState::item_places`).
    pub(super) fn note_items_for_undo(
        &mut self,
        to: FenceId,
        places: Vec<(FenceId, pecofence_core::ItemRef)>,
    ) {
        let places: Vec<_> = places.into_iter().filter(|(f, _)| *f != to).collect();
        if !places.is_empty() {
            let closed_groups = self.prune_empty_desktop_groups();
            if !closed_groups.is_empty() {
                self.resync_windows();
            }
            self.push_undo(UndoStep::Items {
                to,
                places,
                closed_groups,
            });
        }
    }

    /// The user dragged icons of `fence` to another place in it: `places` is the 手动 order
    /// it had (`AppState::manual_places`), `cells` the grid cells the moved icons of a freely
    /// placed 「桌面」 stood in. One step of Ctrl+Z, like a move to another fence.
    pub(super) fn note_order_for_undo(
        &mut self,
        fence: FenceId,
        places: Vec<(ItemId, Option<u32>)>,
        cells: Vec<(ItemId, [u16; 2])>,
    ) {
        if !places.is_empty() || !cells.is_empty() {
            self.push_undo(UndoStep::Order {
                fence,
                places,
                cells,
            });
        }
    }

    pub(super) fn note_folder_order_for_undo(
        &mut self,
        fence: FenceId,
        folder: String,
        order: Vec<String>,
    ) {
        self.push_undo(UndoStep::FolderOrder {
            fence,
            folder,
            order,
        });
    }

    pub(super) fn note_deleted_for_undo(&mut self, deleted: DeletedFence) {
        self.push_undo(UndoStep::Deleted(Box::new(deleted)));
    }

    /// The user made `fence` by hand. Without a step of its own, Ctrl+Z right after it undid
    /// whatever came before (an older move of another fence).
    pub(super) fn note_new_fence_for_undo(&mut self, fence: FenceId) {
        self.push_undo(UndoStep::NewFence(fence));
    }

    /// 「桌面」's "+N" mark put `items` into the new `fence`.
    pub(super) fn note_spill_fence_for_undo(&mut self, fence: FenceId, items: Vec<ItemId>) {
        self.push_undo(UndoStep::SpillFence { fence, items });
    }

    /// The user renamed a file in a fence, `from` to `to`.
    pub(super) fn note_rename_for_undo(&mut self, from: PathBuf, to: PathBuf) {
        self.push_undo(UndoStep::Renamed { from, to });
    }

    /// The user made the folders or files `paths` from a fence.
    pub(super) fn note_created_for_undo(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            let items = paths
                .into_iter()
                .map(|p| {
                    let born = std::fs::metadata(&p).and_then(|m| m.created()).ok();
                    (p, born)
                })
                .collect();
            self.push_undo(UndoStep::Created { items });
        }
    }

    /// A paste made `items`: each path with the creation time read when the shell reported it,
    /// so Ctrl+Z recycles that very item and nothing that came to stand at its path since.
    pub(super) fn note_made_for_undo(
        &mut self,
        items: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    ) {
        if !items.is_empty() {
            self.push_undo(UndoStep::Created { items });
        }
    }

    /// A file operation the user started in a fence has finished (`what`). `recorded`: the
    /// shell put it in Windows' undo list; false for one nothing can undo.
    pub(super) fn note_fileop_for_undo(&mut self, what: &'static str, recorded: bool) {
        self.push_undo(if recorded {
            UndoStep::Shell {
                what,
                paths: Vec::new(),
            }
        } else {
            UndoStep::Permanent { what }
        });
    }

    /// A delete into the Recycle Bin that the user started in a fence has finished: a step of
    /// Ctrl+Z that also remembers some of its files (`check_undone_delete`).
    pub(super) fn note_delete_for_undo(&mut self, paths: &[PathBuf]) {
        self.push_undo(UndoStep::Shell {
            what: "delete",
            paths: paths.iter().take(UNDO_DELETE_SAMPLE).cloned().collect(),
        });
    }

    /// Some seconds after Ctrl+Z was passed on to Windows for a delete: when none of the
    /// remembered files is back and Explorer's desktop is at rest, Windows had no record of
    /// that delete (2,000 files were too many in the tests, 500 came back) and the user is
    /// told where the files are. It did nothing and said nothing. While Explorer's desktop is
    /// at work, the undo still waits in its queue or runs (one file on a desktop of 2,000 came
    /// back after 10 to 163 s): the look is put off, so the notice does not come for files
    /// that are on their way. At work: its thread used processor time since the last look, or
    /// it does not answer. An answer alone is no sign of rest: between two pieces of work the
    /// thread answers, with the undo still behind them in its queue (the notice came 54 s
    /// after Ctrl+Z in a test and the file 75 s after the notice).
    pub(super) fn check_undone_delete(&mut self) {
        let Some((paths, put_off, cpu_before)) = self.undone_delete.take() else {
            return;
        };
        let back = paths.iter().filter(|p| p.exists()).count();
        let view = self.desktop_view();
        let cpu = view.and_then(pecofence_platform::busy::window_thread_cpu);
        let worked = cpu
            .zip(cpu_before)
            .map(|(now, before)| now.saturating_sub(before));
        let busy = worked.is_some_and(|w| w >= UNDO_DELETE_BUSY);
        // Asked only of a thread that used no time: a working one keeps the caller waiting.
        let answers = (back == 0 && !busy).then(|| {
            view.is_none_or(|v| pecofence_platform::shell_icons::desktop_view_answers(v, 100))
        });
        let at_work = back == 0 && (busy || answers == Some(false));
        tracing::info!(
            looked_at = paths.len(),
            back,
            at_work,
            put_off,
            explorer_cpu_ms = ?worked.map(|w| w.as_millis()),
            ?answers,
            "undo of a delete: are the files back"
        );
        if at_work {
            if put_off < UNDO_DELETE_CHECKS {
                self.undone_delete = Some((paths, put_off + 1, cpu));
                window::set_timer(
                    self.control.hwnd(),
                    TIMER_UNDO_DELETE_CHECK,
                    UNDO_DELETE_CHECK_MS,
                );
            } else {
                tracing::info!("undo of a delete: Explorer is still at work, no more looks");
            }
            return;
        }
        if back == 0 {
            self.toast(
                pecofence_core::i18n::text(
                    "这次删除无法用 Ctrl+Z 撤销。文件还在回收站里，可以到回收站里还原。",
                )
                .to_string(),
            );
        }
    }

    /// The item whose file is at `path` now: on the desktop or in a folder a fence shows.
    fn item_at(&self, path: &Path) -> Option<ItemId> {
        self.state.live_item_by_path(path).or_else(|| {
            let id = crate::state::portal_item_id(&path.to_string_lossy());
            self.state.is_portal_item(id).then_some(id)
        })
    }

    /// Explorer's desktop view, which takes Windows' own commands.
    fn desktop_view(&self) -> Option<HWND> {
        self.anchor
            .borrow()
            .as_ref()
            .and_then(|a| desktop::resolve_icon_host(a.generation))
            .map(|h| h.def_view)
    }

    /// Passes Ctrl+Z on to Windows (see [`UndoStep::Shell`]). The fences follow through the
    /// folder watchers once Windows has put the files back.
    fn ask_windows_to_undo(&self) -> bool {
        let view = self.desktop_view();
        let asked = view.is_some_and(pecofence_platform::shell_icons::undo_last_file_operation);
        if !asked {
            tracing::warn!(?view, "Windows' undo not asked: no desktop view");
        }
        asked
    }

    /// 「立即应用」 (settings page, tray menu, 快速添加): sorts the desktop by the rules and notes
    /// the moves for Ctrl+Z. Returns how many icons moved and the step's id (None: nothing
    /// moved, no step).
    pub(super) fn apply_rules_now(&mut self) -> (usize, Option<u64>) {
        let entries = shell::enumerate_desktop();
        let refiled = self.state.apply_rules_all(&entries);
        self.refresh_all();
        self.schedule_save();
        if refiled.moved == 0 {
            return (0, None);
        }
        let id = NEXT_REFILED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.push_undo(UndoStep::Refiled {
            id,
            places: refiled.places,
        });
        (refiled.moved, Some(id))
    }

    /// Ctrl+Z: undoes the newest step. A file operation started here that is still running
    /// has no step yet (it is noted when the shell reports back): the undo waits for it and
    /// `drain_fileops` runs it then, so a Ctrl+Z right after a Delete undoes that delete and
    /// not the step before it.
    pub(super) fn undo_last(&mut self, from: &'static str) {
        if self.fileops_running > 0 {
            tracing::info!(
                from,
                running = self.fileops_running,
                "undo waits for the file operation in flight"
            );
            self.undo_waiting = true;
            return;
        }
        let Some(step) = self.undo.pop() else {
            tracing::info!(from, "nothing to undo");
            return;
        };
        self.apply_undo(step, from);
    }

    /// The 撤销 of a notice: puts that fence back, or those icons, whatever came after it.
    fn undo_from_notice(&mut self, target: UndoNotice) {
        let Some(i) = self.undo.iter().rposition(|s| match (s, target) {
            (UndoStep::Deleted(d), UndoNotice::Deleted(fence)) => d.fence.id == fence,
            (UndoStep::Refiled { id, .. }, UndoNotice::Refiled(want)) => *id == want,
            (UndoStep::Desktops { fence, .. }, UndoNotice::Desktops(want)) => *fence == want,
            _ => false,
        }) else {
            tracing::info!(?target, "no longer undoable");
            return;
        };
        let step = self.undo.remove(i);
        self.apply_undo(step, "notice");
    }

    fn apply_undo(&mut self, step: UndoStep, from: &'static str) {
        let kind = step.kind();
        let done = match step {
            UndoStep::Bounds { rects, icons, .. } => {
                let mut n = 0;
                let mut glides = false;
                for (fence, rect) in rects {
                    n += usize::from(self.put_fence_at(fence, rect));
                    glides |= self.fences.get(&fence).is_some_and(|w| w.move_pending());
                }
                if n > 0
                    && let Some((desk, icons)) = icons
                {
                    self.put_desktop_icons_back(desk, &icons, glides);
                }
                n
            }
            UndoStep::Items {
                to,
                places,
                closed_groups,
            } => {
                let restored = !closed_groups.is_empty();
                self.restore_desktop_groups(closed_groups);
                let moved = self.state.put_items_back(&places, to);
                if restored {
                    self.resync_windows();
                }
                if moved > 0 {
                    let mut fences: Vec<FenceId> = places.iter().map(|(f, _)| *f).collect();
                    fences.push(to);
                    fences.dedup();
                    for f in fences {
                        self.refresh_fence(f);
                    }
                }
                moved
            }
            UndoStep::Order {
                fence,
                places,
                cells,
            } => {
                let order = self.state.restore_manual_places(fence, &places);
                let moved = !cells.is_empty() && self.state.set_desktop_cells(fence, &cells);
                tracing::debug!(
                    %fence,
                    icons = places.len(),
                    order,
                    cells = cells.len(),
                    moved,
                    "undo: icons back at their places in the fence"
                );
                if moved {
                    self.arrange_desktop_fence();
                }
                if order || moved {
                    self.refresh_fence(fence);
                }
                usize::from(order || moved)
            }
            UndoStep::FolderOrder {
                fence,
                folder,
                order,
            } => {
                let changed = self.state.set_portal_order(fence, folder, order);
                if changed {
                    self.refresh_fence(fence);
                }
                usize::from(changed)
            }
            UndoStep::Deleted(d) => {
                let id = d.fence.id;
                let portal = d.fence.kind == FenceKind::FolderPortal;
                let back = self.state.undelete_fence(*d);
                if back {
                    self.resync_windows();
                    if portal {
                        self.refresh_portals();
                    }
                    self.refresh_all();
                    self.push_settings_state();
                }
                if self
                    .undo_notice
                    .as_ref()
                    .is_some_and(|(_, t)| *t == UndoNotice::Deleted(id))
                    && let Some((notice, _)) = self.undo_notice.take()
                {
                    notice.leave();
                }
                usize::from(back)
            }
            UndoStep::Desktops { fence, before } => {
                let back = self.state.fence(fence).is_some()
                    && self.set_fence_desktops(fence, before, "undo");
                if self
                    .undo_notice
                    .as_ref()
                    .is_some_and(|(_, t)| *t == UndoNotice::Desktops(fence))
                {
                    self.undo_notice = None;
                }
                if back {
                    self.push_settings_state();
                }
                usize::from(back)
            }
            UndoStep::SpillFence { fence, items } => {
                // The icons still in it go back to the loose icons of its monitor (past the edge
                // again, with the mark).
                let middle = (self.fences.get(&fence))
                    .map(|w| w.rect())
                    .map(|r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
                let desk = middle.and_then(|pt| self.loose_area_at(pt));
                let inside: HashSet<ItemId> = self
                    .state
                    .fence(fence)
                    .map(|f| f.items.iter().map(|r| r.item_id).collect())
                    .unwrap_or_default();
                let back: Vec<ItemId> = items.into_iter().filter(|i| inside.contains(i)).collect();
                let moved = match desk.or(self.state.inbox_id()) {
                    Some(inbox) if !back.is_empty() => self.move_items_unrecorded(&back, inbox),
                    _ => 0,
                };
                let empty =
                    self.state.fence(fence).is_some() && self.delete_fence_prompt(fence).is_none();
                tracing::info!(%fence, moved, empty, "fence for icons without a cell undone");
                if empty {
                    self.delete_fence(fence);
                }
                moved + usize::from(empty)
            }
            UndoStep::NewFence(fence) => {
                // Still there and still empty: it goes as it came. With icons, a rule or a
                // note's text in it by now the step is spent; 删除栅栏 in its menu asks.
                let empty =
                    self.state.fence(fence).is_some() && self.delete_fence_prompt(fence).is_none();
                tracing::info!(%fence, empty, "new fence undone");
                if empty {
                    let gone = self.window_for(fence).map(|w| w.rect());
                    self.delete_fence(fence);
                    if let Some(gone) = gone {
                        self.keyboard_to_nearest_fence(gone);
                    }
                }
                usize::from(empty)
            }
            UndoStep::Refiled { id, places } => {
                let mut n = 0;
                let mut touched: Vec<FenceId> = Vec::new();
                for (to, back) in &places {
                    let moved = self.state.put_items_back(back, *to);
                    if moved > 0 {
                        n += moved;
                        for f in std::iter::once(*to).chain(back.iter().map(|(f, _)| *f)) {
                            if !touched.contains(&f) {
                                touched.push(f);
                            }
                        }
                    }
                }
                for f in touched {
                    self.refresh_fence(f);
                }
                if self
                    .undo_notice
                    .as_ref()
                    .is_some_and(|(_, t)| *t == UndoNotice::Refiled(id))
                    && let Some((notice, _)) = self.undo_notice.take()
                {
                    notice.leave();
                }
                n
            }
            UndoStep::Renamed { from, to } => {
                let name = from.file_name().map(|n| n.to_string_lossy().into_owned());
                match (self.item_at(&to), name) {
                    (Some(item), Some(name)) => match self.rename_item_to(item, &name) {
                        Ok(_) => 1,
                        Err(error) => {
                            tracing::warn!(?error, to = %to.display(), "rename not undone");
                            if error == RenameError::Exists {
                                self.toast(
                                    pecofence_core::i18n::text("此文件夹中已有同名项目。")
                                        .to_string(),
                                );
                            }
                            0
                        }
                    },
                    _ => {
                        tracing::info!(to = %to.display(), "rename not undone: no such item any more");
                        0
                    }
                }
            }
            UndoStep::NoteLine {
                fence,
                before,
                after,
                what,
            } => {
                let unchanged = self.state.note_text(fence) == Some(after.as_str());
                tracing::info!(%fence, unchanged, what, "note step undone");
                if unchanged && self.state.set_note_text(fence, &before) {
                    self.push_note(fence);
                }
                usize::from(unchanged)
            }
            UndoStep::Created { items } => {
                let count = items.len();
                tracing::info!(count, first = ?items.first(), "new items undone: to the Recycle Bin");
                self.start_undo_created(items);
                count
            }
            UndoStep::Shell { paths, .. } => {
                let asked = self.ask_windows_to_undo();
                if asked && !paths.is_empty() {
                    let cpu = self
                        .desktop_view()
                        .and_then(pecofence_platform::busy::window_thread_cpu);
                    self.undone_delete = Some((paths, 0, cpu));
                    window::set_timer(
                        self.control.hwnd(),
                        TIMER_UNDO_DELETE_CHECK,
                        UNDO_DELETE_CHECK_MS,
                    );
                }
                usize::from(asked)
            }
            UndoStep::Permanent { what } => {
                let text = if what == SHELL_PASTE_STEP {
                    pecofence_core::i18n::text("这次粘贴无法撤销，可以手动删除粘贴进来的文件。")
                } else {
                    pecofence_core::i18n::text("永久删除的文件无法撤销。")
                };
                self.toast(text.to_string());
                0
            }
            UndoStep::Merged {
                fence,
                tabs,
                before,
            } => usize::from(self.undo_merge(fence, &tabs, before)),
            UndoStep::Split { change, .. } => usize::from(self.undo_split(*change)),
        };
        tracing::info!(kind, from, done, left = self.undo.len(), "undone");
        if done > 0 {
            self.schedule_save();
        }
    }

    /// Takes a merge by drag back: `fence` leaves the window it was dropped on, gets the tabs
    /// it brought along again and stands where it stood before the drag. A fence that is no
    /// tab any more (split out by hand since) only moves back there.
    fn undo_merge(&mut self, fence: FenceId, tabs: &[FenceId], before: RECT) -> bool {
        if self.state.fence(fence).is_none() {
            tracing::info!(%fence, "merge not undone: the fence is gone");
            return false;
        }
        let host = self.state.host_of(fence);
        if host != fence {
            let (x, y) = ((before.left + before.right) / 2, before.top);
            if self.detach_tab(fence, x, y, false).is_none() {
                tracing::info!(%fence, %host, "merge not undone: the tab could not leave");
                return false;
            }
            // The tabs its window had, in their order (those still in the window it left).
            let mut brought = 0;
            for (k, tab) in tabs.iter().enumerate() {
                if *tab != fence
                    && self.state.host_of(*tab) == host
                    && self.state.attach_tab(*tab, fence)
                {
                    self.state.reorder_tab(fence, *tab, k);
                    brought += 1;
                }
            }
            if brought > 0 {
                self.state.set_active_tab(fence, fence);
                self.resync_windows();
                self.apply_fence_view(host);
                self.apply_fence_view(fence);
            }
            tracing::debug!(%fence, %host, brought, "undo: merged fence split out again");
        }
        self.put_fence_at(fence, before)
    }

    /// Takes a split back: the tab returns to its window at the place it had in the strip. A
    /// tab that the same drag dropped on another window leaves that one first.
    fn undo_split(&mut self, change: pecofence_core::TabDetach) -> bool {
        let tab = change.tab;
        if self.state.fence(tab).is_some() && self.state.host_of(tab) != tab {
            let _ = self.state.detach_tab(tab);
        }
        let back = self.cancel_tab_detach(change);
        tracing::debug!(%tab, back, "undo: split-out tab back in its window");
        if back {
            self.give_keyboard(self.state.host_of(tab), "undo of a split");
        }
        back
    }

    /// Moves `fence` back to `rect` (its expanded rect) the way `fence move` does. False when
    /// it is gone, a tab, or placed by 像桌面一样排列.
    pub(super) fn put_fence_at(&mut self, fence: FenceId, rect: RECT) -> bool {
        if self.state.fence(fence).is_none_or(|f| f.tab_host.is_some()) {
            return false;
        }
        let Some(w) = self.fences.get(&fence) else {
            return false;
        };
        if w.is_desktop_arranged() {
            return false;
        }
        let rolled = self
            .state
            .fence(fence)
            .map_or_else(|| w.is_rolled(), |f| f.rolled_up || w.is_rolled());
        self.ctx.behavior.release_push(w.hwnd());
        if rolled && self.state.fence(fence).is_some_and(|f| f.expand_upward) {
            w.set_row_at_bottom(true);
        }
        let h = rect.bottom - rect.top;
        // A fence that only moved travels back (167 ms, as one let go on another fence travels
        // to its free spot): it stood at its old place in the next frame, and which fence went
        // where was hard to see. Another size, a roll state to change, 向上展开 or animations
        // off: placed at once, as before.
        let now = w.rect();
        let upward = self.state.fence(fence).is_some_and(|f| f.expand_upward);
        let align = self
            .work_area_at((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)
            .map_or(w.compact_align(), |wa| {
                pecofence_core::geometry::horizontal_anchor(
                    pecofence_core::geometry::PxRect {
                        left: rect.left,
                        top: rect.top,
                        right: rect.right,
                        bottom: rect.bottom,
                    },
                    &wa,
                )
            });
        w.set_compact_align(align);
        let now_w = now.right - now.left;
        let to_left = if rolled && w.is_compact_collapsed() {
            crate::fence_window::compact_left_for_width(align, &rect, now_w)
        } else {
            rect.left
        };
        let to = RECT {
            left: to_left,
            right: to_left + now_w,
            bottom: rect.top + (now.bottom - now.top),
            ..rect
        };
        // A rolled fence shows its title row (as wide as its title with 收起时缩到标题的宽度):
        // its own size is the one it opens to.
        let only_moved = !upward
            && (if rolled {
                w.expanded_height_px() == h && w.expanded_width_px() == rect.right - rect.left
            } else {
                to == rect
            });
        let glides = only_moved && w.glide_to(to);
        tracing::info!(
            %fence,
            glides,
            rolled,
            from = ?(now.left, now.top),
            to = ?(rect.left, rect.top),
            "undo: fence goes back to its place"
        );
        if !glides {
            w.restore_geometry(rect, rolled, h);
        }
        self.record_bounds(fence, rect, rolled, h, "undo");
        self.apply_auto_height(fence);
        true
    }

    /// An undo card is up and something newer can be undone: the card takes the newer texts
    /// where it stands and its 撤销 undoes `target` (Ctrl+Z still reaches the older step after
    /// it). False when no undo card is up or it cannot take the texts.
    fn retarget_undo_notice(&mut self, title: &str, body: &str, target: UndoNotice) -> bool {
        let Some((notice, shown)) = self.undo_notice.as_mut() else {
            return false;
        };
        let action = pecofence_core::i18n::text("撤销");
        match notice.set_content(title, body, action, crate::notice::locale()) {
            Ok(()) => {
                tracing::info!(from = ?*shown, to = ?target, "undo notice names the newer step");
                *shown = target;
                true
            }
            Err(error) => {
                tracing::warn!(%error, "undo notice did not take the newer step");
                false
            }
        }
    }

    /// What the undo card keeps clear of: the fences, and a card of another kind that is up
    /// (a tip, the update card, the rating offer). The delete used to get no card then.
    fn undo_notice_avoid_rects(&self) -> Vec<RECT> {
        let cards = self.notice_rects();
        if !cards.is_empty() {
            tracing::info!(cards = cards.len(), "undo notice shows beside another card");
        }
        let mut avoid = self.notice_avoid_rects();
        avoid.extend(cards);
        avoid
    }

    /// After a delete from the fence menu: 「已删除栅栏“X”」 with 撤销. The card of an earlier
    /// undo offer takes the new texts; beside another kind of card (a tip, the update card) it
    /// shows at the nearest free place.
    pub(super) fn offer_undo_delete(&mut self, fence: FenceId, title: &str) {
        if !self.undo_notice_due("fence deleted") {
            return;
        }
        let title = pecofence_core::i18n::format("已删除栅栏“{0}”", &[title.to_string()]);
        let body = pecofence_core::i18n::text("点“撤销”，或在栅栏上按 Ctrl+Z，就能把它找回来。");
        if self.retarget_undo_notice(&title, body, UndoNotice::Deleted(fence)) {
            return;
        }
        self.undo_notice = None;
        match crate::notice::Notice::show(
            &self.ctx,
            &title,
            body,
            pecofence_core::i18n::text("撤销"),
            crate::notice::locale(),
            &self.undo_notice_avoid_rects(),
        ) {
            Ok(notice) => {
                tracing::info!(%fence, "undo notice shown");
                notice.stay_for(crate::notice::UNDO_SHOW_FOR_MS);
                self.undo_notice = Some((notice, UndoNotice::Deleted(fence)));
            }
            Err(error) => tracing::warn!(%error, "undo notice not shown"),
        }
    }

    /// After 「立即应用」 moved `moved` icons (step `id`): 「已按规则整理 N 个项目」 with 撤销. The
    /// card of an earlier undo offer takes the new texts; beside another kind of card it shows
    /// at the nearest free place. Returns whether it is shown.
    pub(super) fn offer_undo_refiled(&mut self, id: u64, moved: usize) -> bool {
        if !self.undo_notice_due("rules applied") {
            return false;
        }
        let title = pecofence_core::i18n::format("已按规则整理 {0} 个项目", &[moved.to_string()]);
        let body =
            pecofence_core::i18n::text("点“撤销”，或在栅栏上按 Ctrl+Z，就能把它们放回原处。");
        if self.retarget_undo_notice(&title, body, UndoNotice::Refiled(id)) {
            return true;
        }
        self.undo_notice = None;
        match crate::notice::Notice::show(
            &self.ctx,
            &title,
            body,
            pecofence_core::i18n::text("撤销"),
            crate::notice::locale(),
            &self.undo_notice_avoid_rects(),
        ) {
            Ok(notice) => {
                tracing::info!(moved, "undo notice shown for the rules applied");
                notice.stay_for(crate::notice::UNDO_SHOW_FOR_MS);
                self.undo_notice = Some((notice, UndoNotice::Refiled(id)));
                true
            }
            Err(error) => {
                tracing::warn!(%error, "undo notice not shown");
                false
            }
        }
    }

    /// Fence `fence` was sent away from the current virtual desktop; its window showed on
    /// `before` until then.
    pub(super) fn note_desktops_for_undo(&mut self, fence: FenceId, before: Vec<String>) {
        self.push_undo(UndoStep::Desktops { fence, before });
    }

    /// After a fence was sent to another virtual desktop from its menu or Settings: 「“X”现在
    /// 只在“Y”上显示」 with 撤销, unless another notice is up (Ctrl+Z still undoes it then). The
    /// caller asks `undo_notice_due` first.
    /// Returns whether it is shown.
    pub(super) fn offer_undo_desktops(&mut self, fence: FenceId, title: &str, on: &str) -> bool {
        if self.notice_showing() {
            tracing::info!("undo notice not shown: another notice is up");
            return false;
        }
        self.undo_notice = None;
        let head = pecofence_core::i18n::format(
            "“{0}”现在只在“{1}”上显示",
            &[title.to_string(), on.to_string()],
        );
        match crate::notice::Notice::show(
            &self.ctx,
            &head,
            pecofence_core::i18n::text("切换到那个虚拟桌面就能看到它；点“撤销”让它回到这个桌面。"),
            pecofence_core::i18n::text("撤销"),
            crate::notice::locale(),
            &self.notice_avoid_rects(),
        ) {
            Ok(notice) => {
                tracing::info!(%fence, "undo notice shown for the fence sent to another desktop");
                notice.stay_for(crate::notice::UNDO_SHOW_FOR_MS);
                self.undo_notice = Some((notice, UndoNotice::Desktops(fence)));
                true
            }
            Err(error) => {
                tracing::warn!(%error, "undo notice not shown");
                false
            }
        }
    }

    /// The undo card after `what` is due: 撤销提示 (Settings › 常规, `undoNotices`) is on and
    /// no card of this kind was shown before (each kind shows once ever, `notices.json`; with
    /// the switch off none is used up). Otherwise no card, said in the log; Ctrl+Z on a fence
    /// still undoes it.
    pub(super) fn undo_notice_due(&self, what: &str) -> bool {
        if !self.state.config.settings.undo_notices {
            tracing::info!(what, "undo notice not shown: 撤销提示 is off");
            return false;
        }
        let first = self.first_undo_card(what);
        if first {
            tracing::info!(what, "undo notice due: the first of its kind");
        } else {
            tracing::info!(
                what,
                "undo notice not shown: one of its kind was shown before; Ctrl+Z still undoes"
            );
        }
        first
    }

    /// The undo notice was clicked, closed or timed out.
    pub(super) fn on_undo_notice(&mut self, target: UndoNotice, event: crate::notice::NoticeEvent) {
        tracing::info!(?target, ?event, "undo notice answered");
        if event == crate::notice::NoticeEvent::Action {
            self.undo_from_notice(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_order_regression_undo_follows_renamed_items_and_folders() {
        let mut step = UndoStep::FolderOrder {
            fence: FenceId::new_v4(),
            folder: r"c:\files\old".into(),
            order: vec!["b.txt".into(), "a.txt".into(), "c.txt".into()],
        };
        let old = Path::new(r"C:\Files\Old");
        let new = Path::new(r"C:\Files\New");
        let file = old.join("z.txt");
        let item = FolderRename::new(&old.join("b.txt"), &file, true, false).unwrap();
        step.folder_item_renamed(&item);
        let folder = FolderRename::new(old, new, true, true).unwrap();
        step.folder_item_renamed(&folder);
        let UndoStep::FolderOrder { folder, order, .. } = step else {
            unreachable!();
        };
        assert_eq!(folder, r"c:\files\new");
        assert_eq!(order, ["z.txt", "a.txt", "c.txt"]);
    }
}
