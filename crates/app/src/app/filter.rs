//! 筛选 in an icon fence: what the fence shows narrows to the names that match
//! the typed text, matched as the Peek search matches names (pinyin too, without its loosest
//! letters-in-order match). The files stay as they are; the filter is not saved, and going
//! into another folder clears it, as Explorer's search box does.

use super::*;
use crate::commands::{KEY_CTRL, KEY_SHIFT};
use crate::filter_box;

/// Whether `item` stays in a fence filtered by `query` (lower case, trimmed): matching the text
/// and of its 类型 (the `kind:` words). The text first: 程序 needs a shortcut's target, and a
/// shortcut whose target is still being read stays out until it is known.
pub(super) fn filter_keeps(item: &pecofence_core::Item, query: &str) -> bool {
    let (types, text) = pecofence_core::type_filter::split(query);
    let named = text.is_empty()
        || peek::search_match(&item.display_name, item.path(), &text)
            .is_some_and(|(score, _)| !pecofence_core::matcher::is_loose_score(score));
    if !named || types.is_empty() {
        return named;
    }
    let file = item
        .path()
        .and_then(|p| std::path::Path::new(p).file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| item.display_name.clone());
    type_fit(
        &types,
        &file,
        item.is_folder,
        item.path(),
        Some((item.mtime, item.size)),
    ) == Some(true)
}

/// A filter's text as the UI shows it: its `kind:` words as their labels (类型：PDF, in the UI
/// language), then the rest.
pub(super) fn filter_words(text: &str) -> String {
    let (types, typed) = pecofence_core::type_filter::split(text);
    types
        .iter()
        .map(pecofence_core::type_filter::label)
        .chain((!typed.is_empty()).then_some(typed))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether the file `file` at `path` (as of `stamp`, its modified time and size; None: any) is
/// of `types`, a shortcut by its real target as the rules read it (so the filter, the Peek's
/// type tab, Everything's words and a saved smart fence agree). None while a shortcut's target
/// is being read off the UI thread: the row is held back until it is known.
pub(super) fn type_fit(
    types: &[pecofence_core::type_filter::TypeToken],
    file: &str,
    is_folder: bool,
    path: Option<&str>,
    stamp: Option<super::lnk_targets::Stamp>,
) -> Option<bool> {
    let target = match path {
        Some(p) if pecofence_core::type_filter::needs_target(types, file, is_folder) => {
            match super::lnk_targets::known(p, stamp) {
                Some(t) => t,
                None => {
                    super::lnk_targets::ask(p, stamp);
                    return None;
                }
            }
        }
        _ => None,
    };
    Some(pecofence_core::type_filter::matches(
        types,
        file,
        is_folder,
        || target,
    ))
}

/// A place among the icons a filtered fence shows, as a place among all its icons. `shown`
/// says for every icon, in the fence's order, whether the filter leaves it; `index` counts
/// the shown ones, as the window does. The place is before the shown icon that stands there,
/// and right behind the last shown one for a place past the end.
fn place_among_all(shown: &[bool], index: usize) -> usize {
    let kept: Vec<usize> = (0..shown.len()).filter(|i| shown[*i]).collect();
    match kept.get(index) {
        Some(i) => *i,
        None => kept.last().map_or(shown.len(), |i| i + 1),
    }
}

/// The letter or digit that `text` doubles while the fence is filtered by it alone.
fn doubled_letter(filter: Option<&str>, text: &str) -> Option<String> {
    let letter = filter.filter(|f| f.len() == 1 && f.as_bytes()[0].is_ascii_alphanumeric())?;
    text.eq_ignore_ascii_case(&letter.repeat(2))
        .then(|| letter.to_string())
}

/// A look whether the user has left the fence that is filtered by typing (one shot; a timer of
/// the control window): see `App::watch_typed_filter`.
pub(super) const TIMER_TYPED_FILTER: usize = 182;
/// How long after the keyboard moved: a menu, a dialog or a file operation that ends leaves the
/// desktop in front for a moment before the fence has the keyboard again.
const TYPED_FILTER_LOOK_MS: u32 = 300;

/// The shortest time between two syncs for new shortcuts whose targets are still being read.
const LNK_FILE_GAP: std::time::Duration = std::time::Duration::from_millis(250);

impl App {
    /// Shortcut targets were read (`TIMER_LNK_TARGETS`): the Peek list with a type tab and the
    /// fences filtered by a type show the rows they held back, and new desktop shortcuts that
    /// waited for theirs are filed.
    pub(super) fn lnk_targets_read(&mut self) {
        let read = super::lnk_targets::taken();
        // New desktop shortcuts waited for these (`hold_unread_shortcuts`): they are filed now
        // (those still unread wait on; after the longest wait the pass reads them itself).
        // While targets still come they are filed a few times a second, so a batch of them
        // arrives together and the fences lay out once; the last one's answer files the rest.
        let unread = self
            .lnk_held
            .keys()
            .filter(|p| super::lnk_targets::known(&p.to_string_lossy(), None).is_none())
            .count();
        if !self.lnk_held.is_empty() && (unread == 0 || self.lnk_filed.elapsed() >= LNK_FILE_GAP) {
            self.lnk_filed = Instant::now();
            tracing::debug!(
                waiting = self.lnk_held.len(),
                unread,
                "shortcut targets came: the desktop is synced for the shortcuts that waited"
            );
            // The pass sees them as files that just came, as it would have without the wait
            // (a shortcut made from the desktop's menu goes where the menu was opened).
            if let Ok(mut pending) = self.fs_pending.lock() {
                pending.extend(self.lnk_held.keys().cloned().map(FsEvent::Added));
            }
            self.on_fs_batch(true);
        }
        if !read {
            return;
        }
        if crate::peek_search::is_open() && crate::peek_search::type_tab().is_some() {
            let query = crate::peek_search::query()
                .map(|q| q.trim().to_lowercase())
                .unwrap_or_default();
            self.rank_fence_matches(&query);
            self.refresh_search_rows();
        }
        let typed: Vec<FenceId> = self
            .fence_filters
            .iter()
            .filter(|(_, t)| !pecofence_core::type_filter::split(t).0.is_empty())
            .map(|(id, _)| *id)
            .collect();
        for id in typed {
            self.refresh_fence(id);
            self.sync_filter_view(id);
        }
    }

    /// The Peek began: the fences' shortcuts get their targets read, so 程序 has them at hand.
    pub(super) fn prefetch_lnk_targets(&self) {
        let mut asked = 0;
        for f in self.state.fences() {
            for it in self.state.unsorted_items_of(f) {
                if let Some(p) = it.path()
                    && !it.is_folder
                    && p.to_lowercase().ends_with(".lnk")
                    && super::lnk_targets::known(p, Some((it.mtime, it.size))).is_none()
                {
                    super::lnk_targets::ask(p, Some((it.mtime, it.size)));
                    asked += 1;
                }
            }
        }
        tracing::debug!(asked, "type filter: the fences' shortcut targets asked for");
    }

    /// A boxed icon list can be filtered. Leave the bare desktop and widgets alone.
    pub(super) fn filterable(&self, id: FenceId) -> bool {
        self.state.fence(id).is_some_and(|f| f.tool.is_none())
            && !self
                .fences
                .get(&self.state.host_of(id))
                .is_some_and(|w| w.is_desktop_arranged())
    }

    /// A drop index of fence `fence` as its window counts it, among the icons its filter
    /// leaves, as the index among all its icons: for icons that come from another fence and
    /// are let go between the matches (`App::move_items_at` counts among all). An ordinary
    /// fence in 手动 order can be filtered since Ctrl+F works in it: without this such an icon
    /// landed far from where it was let go. A drag inside the fence needs none: it changes
    /// places among the shown icons only (`AppState::reorder_visible_items`).
    pub(super) fn unfiltered_index(&self, fence: FenceId, index: usize) -> usize {
        let (Some(q), Some(f)) = (self.fence_filter(fence), self.state.fence(fence)) else {
            return index;
        };
        let shown: Vec<bool> = (self.state.items_of(f).iter())
            .map(|it| filter_keeps(it, &q))
            .collect();
        let all = place_among_all(&shown, index);
        tracing::debug!(%fence, index, all, "a drop among a filtered fence's icons: its place among all of them");
        all
    }

    /// The filter of fence `id` for matching (lower case, trimmed); None when it has none.
    pub(super) fn fence_filter(&self, id: FenceId) -> Option<String> {
        self.fence_filters
            .get(&id)
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
    }

    /// Opens the filter box of fence `fence` over its title row, with the filter it has:
    /// Ctrl+F or 筛选…, which keep that filter until Esc or ×, or `typed`, a letter typed in
    /// the fence.
    pub(super) fn open_fence_filter(&mut self, fence: FenceId, why: &str, typed: bool) {
        if !self.filterable(fence) {
            tracing::info!(%fence, why, "filter: this fence shows no icons of its own to filter");
            return;
        }
        self.open_strip_now(fence);
        if !typed && self.typed_filter == Some(fence) {
            self.typed_filter = None;
        }
        let Some(w) = self.window_for(fence) else {
            return;
        };
        if typed && w.active_fence() != fence {
            return;
        }
        tracing::info!(%fence, why, filtered = self.fence_filter(fence).is_some(), "filter opened");
        let title = self
            .state
            .fence(fence)
            .map(|f| self.state.display_title(f))
            .unwrap_or_default();
        let cue = pecofence_core::i18n::format("筛选“{0}”", &[title]);
        let current = self.fence_filters.get(&fence).cloned().unwrap_or_default();
        let new_row = w.set_filter_row(true, None);
        // Rolled up to its tab column a fence has no place for the box and shows no icons: it
        // opens, as with a click on a tab.
        if w.rests_rolled() && w.tab_rail_dip() > 0.0 {
            self.set_roll(fence, false);
        }
        let Some(w) = self.window_for(fence) else {
            return;
        };
        filter_box::open(
            w.hwnd(),
            (w.title_row_rect(), new_row),
            fence,
            &current,
            &cue,
            self.queue.clone(),
            w.box_look(self.theme_mode),
        );
        filter_box::set_quick(self.typed_filter == Some(fence));
        self.sync_filter_view(fence);
        if !typed {
            filter_box::reveal();
        }
    }

    /// Text typed in fence `fence` without Ctrl+F (see `Command::TypeFenceFilter`). The box
    /// opens with the filter the fence has: one that was typed goes on letter by letter, one of
    /// Ctrl+F gets a further word and stays the kind it is.
    pub(super) fn type_fence_filter(&mut self, fence: FenceId, text: &str) {
        let mut text = text.to_string();
        if !filter_box::has_focus(fence) {
            if self.fence_filter(fence).is_none() {
                self.end_typed_filter("typing in another fence");
                self.typed_filter = Some(fence);
            } else if self.typed_filter != Some(fence) {
                text.insert(0, ' ');
            }
            self.open_fence_filter(fence, "typing", true);
        }
        filter_box::insert(fence, &text);
        filter_box::reveal();
    }

    /// A key of the filter box that is for the icons (`Command::FilterKeyToFence`). With no
    /// icon to act on the box stays.
    pub(super) fn filter_key_to_fence(&mut self, fence: FenceId, key: u32) {
        let tab = key & !KEY_SHIFT == KEY_CTRL | 0x09;
        let Some(w) = self
            .window_for(fence)
            .filter(|w| w.active_fence() == fence && (w.item_count() > 0 || tab))
        else {
            return;
        };
        let items = w.selected_items();
        tracing::info!(%fence, key = format_args!("{key:#x}"), selected = items.len(), "a key of the filter box is for the icons: the fence takes the keyboard");
        filter_box::close();
        self.give_keyboard(fence, "a key of the filter box is for the icons");
        let Some(w) = self.window_for(fence) else {
            return;
        };
        // The keys with Ctrl as commands: Ctrl may be up by now, and a C alone would be text.
        const CTRL_C: u32 = KEY_CTRL | 0x43;
        const CTRL_X: u32 = KEY_CTRL | 0x58;
        const CTRL_TAB: u32 = KEY_CTRL | 0x09;
        const CTRL_ENTER: u32 = KEY_CTRL | msg::VK_RETURN;
        let vk = key & !(KEY_CTRL | KEY_SHIFT);
        match key & !KEY_SHIFT {
            CTRL_C | CTRL_X => self.queue.push(Command::ClipboardVerb {
                fence,
                items,
                cut: vk == 0x58,
            }),
            CTRL_ENTER => self.queue.push(Command::RunAsAdmin { fence, items }),
            CTRL_TAB => {
                if let Some(tab) = w.next_tab(key & KEY_SHIFT != 0) {
                    self.queue.push(Command::SwitchTab {
                        host: self.state.host_of(fence),
                        tab,
                    });
                }
            }
            _ => w.press_key(vk),
        }
    }

    pub(super) fn accept_fence_filter(&mut self, fence: FenceId) {
        if self.typed_filter != Some(fence) || self.fence_filter(fence).is_none() {
            return;
        }
        if let Some(w) = self.window_for(fence)
            && w.active_fence() == fence
            && w.open_filter_match(&self.queue)
        {
            filter_box::close();
            self.set_fence_filter(fence, String::new(), "result opened");
        }
    }

    /// The icons fence `fence` shows that match `query` best: those whose name begins with it
    /// before those with a word that does, a pinyin match, or a name that only contains it.
    fn best_matches(&self, fence: FenceId, query: &str) -> HashSet<ItemId> {
        let (_, text) = pecofence_core::type_filter::split(query);
        let kinds: Vec<(ItemId, u32)> = self
            .window_for(fence)
            .map(|w| w.item_ids())
            .unwrap_or_default()
            .into_iter()
            .map(|id| {
                let score = self
                    .state
                    .item(id)
                    .and_then(|it| peek::search_match(&it.display_name, it.path(), &text))
                    .map_or(0, |(score, _)| score);
                (id, pecofence_core::matcher::kind_of_score(score))
            })
            .collect();
        let best = kinds.iter().map(|(_, k)| *k).max().unwrap_or(0);
        kinds
            .into_iter()
            .filter(|(_, k)| *k == best)
            .map(|(id, _)| id)
            .collect()
    }

    /// The same letter typed twice in a box opened by typing (`doubled_letter`): as in File
    /// Explorer it goes on to the next icon that begins with the letter, and the box keeps one
    /// of them. Not when the doubled letter stands at the start of a word of some name (`ll`
    /// finds Llama), nor when the one letter stands at the start of none.
    fn same_letter_again(&self, fence: FenceId, text: &str) -> Option<String> {
        let letter = doubled_letter(self.fence_filter(fence).as_deref(), text)?;
        let starts = |query: &str| {
            self.state.fence(fence).is_some_and(|f| {
                self.state.unsorted_items_of(f).any(|it| {
                    peek::search_match(&it.display_name, it.path(), query)
                        .is_some_and(|(score, _)| pecofence_core::matcher::starts_a_word(score))
                })
            })
        };
        (starts(&letter) && !starts(&letter.repeat(2))).then_some(letter)
    }

    /// The keyboard may have left the fence that is filtered by typing: a look in a moment.
    pub(super) fn watch_typed_filter(&self) {
        if self.typed_filter.is_some() {
            window::set_timer(
                self.control.hwnd(),
                TIMER_TYPED_FILTER,
                TYPED_FILTER_LOOK_MS,
            );
        }
    }

    /// `TIMER_TYPED_FILTER`: a filter typed into a fence lasts while the user is in that fence,
    /// so a letter typed by mistake does not leave a fence behind that shows a part of its
    /// icons. Its name box, menus, dialogs and file operations belong to it.
    pub(super) fn end_left_filter(&mut self) {
        let Some(fence) = self.typed_filter else {
            return;
        };
        if self.fileops_running > 0 {
            self.watch_typed_filter();
            return;
        }
        let front = desktop::root_ancestor(desktop::foreground_window());
        let own = self.window_for(fence).map(|w| w.hwnd());
        if front.0.is_null() || own == Some(front) {
            return;
        }
        let class = desktop::class_name(front);
        let pid = desktop::window_pid(front);
        let left = if pid == std::process::id() {
            matches!(
                class.as_str(),
                "PecoFence.Fence"
                    | "PecoFence.PeekDimmer"
                    | "PecoFence.PeekSearch"
                    | "PecoFence.Settings"
                    | "PecoFence.SmartEditor"
                    | "PecoFence.NoteEdit"
            )
        } else {
            class != "SeerWindowClass" && self.shell_host.borrow().fence_of()(pid).is_none()
        };
        tracing::debug!(%fence, %class, left, "filter by typing: another window is in front");
        if left {
            self.end_typed_filter("the user went elsewhere");
        }
    }

    /// The filter typed into a fence goes, wherever it is.
    pub(super) fn end_typed_filter(&mut self, why: &str) {
        let Some(fence) = self.typed_filter else {
            return;
        };
        if filter_box::active_fence() == Some(fence) {
            filter_box::close();
        }
        self.set_fence_filter(fence, String::new(), why);
    }

    /// Whether the filter of fence `fence` hides any of `items`.
    pub(super) fn filter_hides(&self, fence: FenceId, items: &[ItemId]) -> bool {
        self.fence_filter(fence).is_some_and(|query| {
            (items.iter())
                .filter_map(|id| self.state.item(*id))
                .any(|it| !filter_keeps(it, &query))
        })
    }

    /// The user has just put `items` into fence `fence` (a drop, a paste, 新建): a filter that
    /// hides any of them goes, so they are seen where they came.
    pub(super) fn show_past_filter(&mut self, fence: FenceId, items: &[ItemId], why: &str) {
        if self.filter_hides(fence, items) {
            tracing::info!(%fence, why, items = items.len(), "the filter hides what the user has just put into the fence: it goes");
            if filter_box::active_fence() == Some(fence) {
                filter_box::close();
            }
            self.set_fence_filter(fence, String::new(), why);
        }
    }

    /// `item` gets the path `new` now: a filter typed into the fence that shows it and would hide
    /// it under its new name goes first, so the icon stays in sight and selected.
    pub(super) fn rename_past_typed_filter(&mut self, item: ItemId, new: &Path) {
        let Some((fence, query)) =
            (self.typed_filter).and_then(|f| Some((f, self.fence_filter(f)?)))
        else {
            return;
        };
        let shown = (self.window_for(fence)).is_some_and(|w| w.item_ids().contains(&item));
        let renamed = self.state.item(item).filter(|_| shown).map(|it| {
            let mut it = it.clone();
            let name = new.file_name().unwrap_or_default();
            it.display_name = name.to_string_lossy().to_string();
            it.path = Some(new.to_string_lossy().to_string());
            it
        });
        if renamed.is_some_and(|it| !filter_keeps(&it, &query)) {
            self.end_typed_filter("the new name does not match it");
        }
    }

    /// 筛选: how many items fence `f` shows now and has without its filter.
    fn filter_counts(&self, f: &pecofence_core::Fence) -> (usize, usize) {
        // Counted, never shown: without the sort of the whole folder.
        let items: Vec<&pecofence_core::Item> = self.state.unsorted_items_of(f).collect();
        let shown = match self.fence_filter(f.id) {
            None => items.len(),
            // The window that shows this fence shows exactly the matches (`item_views`): they
            // are not matched a second time for the count.
            Some(q) => self
                .fences
                .get(&self.state.host_of(f.id))
                .filter(|w| w.active_fence() == f.id)
                .map(|w| w.item_count())
                .unwrap_or_else(|| items.iter().filter(|it| filter_keeps(it, &q)).count()),
        };
        (shown, items.len())
    }

    /// 筛选: the count in the open box ("4 / 31", all of them while the text is empty), and the
    /// tag of the filtered fence once its box is closed (its text, and its count unless the
    /// count capsule of a smart fence alone shows it already). Returns how many items the fence
    /// shows when it had to count them.
    pub(super) fn sync_filter_view(&self, fence: FenceId) -> Option<usize> {
        let f = self.state.fence(fence)?;
        let text = self.fence_filters.get(&fence).map_or("", |t| t.trim());
        let open = filter_box::active_fence() == Some(fence);
        let host = self.state.host_of(fence);
        // (The row is that of the tab shown.)
        let shows = self.state.active_tab_of(host) == fence;
        if !open && text.is_empty() {
            if let Some(w) = self.fences.get(&host).filter(|_| shows) {
                w.set_filter_row(false, None);
            }
            return None;
        }
        let (shown, total) = self.filter_counts(f);
        if open {
            let count = if text.is_empty() {
                pecofence_core::i18n::format("{0} 项", &[total.to_string()])
            } else {
                format!("{shown} / {total}")
            };
            let picked = (self.fences.get(&host))
                .is_some_and(|w| w.active_fence() == fence && !w.selected_items().is_empty());
            filter_box::set_count(&count, picked);
        }
        let tag = (!open && !text.is_empty() && self.filter_has_tag(fence)).then(|| {
            let single = self.state.tabs_of(host).len() <= 1;
            let count = if single && f.smart.is_some() {
                String::new()
            } else {
                format!("{shown} / {total}")
            };
            // The type and the text apart: a chip of its own for the type.
            let (types, typed) = pecofence_core::type_filter::split(text);
            let kind = types
                .iter()
                .map(pecofence_core::type_filter::label)
                .collect::<Vec<_>>()
                .join(" ");
            (kind, typed, count)
        });
        if let Some(w) = self.fences.get(&host).filter(|_| shows) {
            w.set_filter_row(open, tag);
        }
        Some(shown)
    }

    /// The filter of fence `fence` is now `text` (empty: none): the fence shows what matches.
    /// Typed without Ctrl+F it selects the best match, which Enter opens.
    pub(super) fn set_fence_filter(&mut self, fence: FenceId, text: String, why: &str) {
        let typed = self.typed_filter == Some(fence);
        if typed && let Some(letter) = self.same_letter_again(fence, &text) {
            tracing::info!(%fence, "filter by typing: the same letter again, the next icon that begins with it");
            filter_box::put_back(fence, &letter);
            if let Some(w) = self.window_for(fence) {
                w.select_match(&self.best_matches(fence, &letter), true);
            }
            return;
        }
        let before = self.fence_filter(fence);
        if text.is_empty() {
            self.fence_filters.remove(&fence);
            if typed && filter_box::active_fence() != Some(fence) {
                self.typed_filter = None;
            }
        } else {
            self.fence_filters.insert(fence, text);
        }
        let now = self.fence_filter(fence);
        if now == before {
            return;
        }
        // A filter that replaces most of what the fence shows (the first letter, clearing it)
        // cross-fades the page instead of cutting.
        let host = self.state.host_of(fence);
        if self.state.active_tab_of(host) == fence
            && let Some(w) = self.fences.get(&host)
        {
            w.fade_next_refill(now.is_some());
        }
        self.refresh_fence(fence);
        if let Some(w) = self.window_for(fence).filter(|w| w.active_fence() == fence) {
            match now {
                Some(query) if typed => w.select_match(&self.best_matches(fence, &query), false),
                Some(_) => {}
                // Everything shows again: what was picked among the matches stays in view.
                None => w.show_selected(),
            }
        }
        // The count the box shows, or every item of a fence whose filter is gone. It used to
        // be counted for this line alone, by listing, sorting and matching the whole folder a
        // third time at every letter typed.
        let shown = self.sync_filter_view(fence).unwrap_or_else(|| {
            self.state
                .fence(fence)
                .map_or(0, |f| self.state.unsorted_items_of(f).count())
        });
        tracing::info!(%fence, why, chars = self.fence_filter(fence).map_or(0, |t| t.chars().count()), shown, "filter changed");
    }

    /// Drops fence `fence`'s filter (another folder shown, the fence deleted).
    pub(super) fn clear_fence_filter(&mut self, fence: FenceId, why: &str) {
        if filter_box::active_fence() == Some(fence) {
            filter_box::close();
        }
        if self.typed_filter == Some(fence) {
            self.typed_filter = None;
        }
        if self.fence_filters.remove(&fence).is_some() {
            tracing::info!(%fence, why, "filter cleared");
        }
        self.sync_filter_view(fence);
    }

    /// The filter of fence `id` has a tag in its window: in the title row of a single title, or
    /// in the row beside a left tab column. A tab strip has no room for one (`filter_title`).
    fn filter_has_tag(&self, id: FenceId) -> bool {
        self.ctx.behavior.tab_bar.get() == pecofence_core::TabBar::Left
            || self.state.tabs_of(self.state.host_of(id)).len() <= 1
    }

    /// The title of a filtered fence in a tab strip: `<title> · 筛选：<text>`. Where a tag shows
    /// the filter the title is the name alone, as it is while the box shows the text.
    pub(super) fn filter_title(&self, id: FenceId, title: String) -> String {
        if filter_box::active_fence() == Some(id) || self.filter_has_tag(id) {
            return title;
        }
        match self.fence_filters.get(&id).map(|t| t.trim()) {
            Some(t) if !t.is_empty() => {
                pecofence_core::i18n::format("{0} · 筛选：{1}", &[title, filter_words(t)])
            }
            _ => title,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{doubled_letter, place_among_all};

    #[test]
    fn a_doubled_letter_goes_on_only_after_the_single_one() {
        assert_eq!(doubled_letter(Some("r"), "rr").as_deref(), Some("r"));
        assert_eq!(doubled_letter(Some("r"), "Rr").as_deref(), Some("r"));
        assert_eq!(doubled_letter(Some("7"), "77").as_deref(), Some("7"));
        // Another letter, a word pasted into the empty box, a doubled Chinese character (an
        // input method's word), a sign, a longer text.
        assert_eq!(doubled_letter(Some("r"), "re"), None);
        assert_eq!(doubled_letter(None, "rr"), None);
        assert_eq!(doubled_letter(Some("人"), "人人"), None);
        assert_eq!(doubled_letter(Some("-"), "--"), None);
        assert_eq!(doubled_letter(Some("rr"), "rrr"), None);
    }

    #[test]
    fn a_drop_among_the_shown_icons_lands_beside_them_among_all() {
        // Of a b C d E f the filter leaves C and E.
        let shown = [false, false, true, false, true, false];
        assert_eq!(place_among_all(&shown, 0), 2, "before C");
        assert_eq!(place_among_all(&shown, 1), 4, "before E");
        assert_eq!(place_among_all(&shown, 2), 5, "behind E");
        assert_eq!(place_among_all(&shown, 9), 5);
        // Nothing shown: at the end. Everything shown: the same place.
        assert_eq!(place_among_all(&[false, false], 0), 2);
        assert_eq!(place_among_all(&[true, true, true], 1), 1);
        assert_eq!(place_among_all(&[true, true, true], 3), 3);
    }
}
