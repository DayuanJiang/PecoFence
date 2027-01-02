//! `FenceViewState`: everything one fence window knows about itself, plus its smallest accessors.

use super::*;

/// The icons of a 手动 fence making room while dragged icons rest on a place between them
/// (stress round, dndin-14): every icon stands where a drop there would put it, in a
/// layout with one cell more for every dragged icon of another fence (`gap_layout`); the
/// dragged ones of this fence show faint in the room itself.
pub(super) struct DropGap {
    /// The insertion index the room was made for (`drop_insert`).
    pub(super) at: usize,
    /// How many icons stand before the room (the dragged ones not counted).
    pub(super) room: usize,
    /// Cells of the room: one for every dragged icon.
    pub(super) n: usize,
    /// The dragged icons that belong to this fence: their indices, ascending.
    pub(super) own: Vec<usize>,
}

impl DropGap {
    /// Cells of the layout the icons stand in, for a fence of `len` icons.
    pub(super) fn cells(&self, len: usize) -> usize {
        len - self.own.len() + self.n
    }

    /// The cell icon `i` stands in.
    pub(super) fn cell_of(&self, i: usize) -> usize {
        match self.own.binary_search(&i) {
            Ok(k) => self.room + k,
            Err(k) if i - k < self.room => i - k,
            Err(k) => i - k + self.n,
        }
    }

    /// The icon that stands in `cell`; none in the room (the dragged icons shown there take
    /// no drop) and past the last icon.
    pub(super) fn item_at(&self, cell: usize, len: usize) -> Option<usize> {
        if cell >= self.room && cell < self.room + self.n {
            return None;
        }
        let rank = if cell < self.room {
            cell
        } else {
            cell - self.n
        };
        let i = nth_not_in(&self.own, rank);
        (i < len).then_some(i)
    }
}

/// The index of the `rank`-th icon (from 0) that is not one of `own` (ascending indices).
pub(super) fn nth_not_in(own: &[usize], rank: usize) -> usize {
    let mut i = rank;
    for &o in own {
        if o <= i {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// What a plugin fence takes dropped on it (`drop` in its manifest): files (folders too for a
/// launcher), text, links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PluginDrops {
    pub files: bool,
    pub folders: bool,
    pub text: bool,
    pub links: bool,
}

/// 像桌面一样排列: where the fence arranges its icons (screen px).
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopArea {
    /// The monitor's work area.
    pub work: RECT,
    /// Other fences' rects: cells under them stay free.
    pub covered: Vec<RECT>,
    /// 自由摆放: the saved grid cell `[column, row]` of each icon (the fence's
    /// `desktop_cells`); None = the icons stand down the columns in their order.
    pub free: Option<BTreeMap<ItemId, [u16; 2]>>,
    /// 自由摆放 with no saved cells yet: where Windows' own desktop has the icons, so they keep
    /// those places (#204). Icons with a saved cell keep theirs.
    pub windows: Option<WindowsIconPlaces>,
    /// 自由摆放: where the desktop menu was opened a moment ago (screen px). New icons without a
    /// cell go to the free cell nearest to it, as 新建 and 粘贴 of that menu place them on a
    /// Windows desktop (#238); without it they take the first free cell.
    pub menu_at: Option<(i32, i32)>,
}

/// Windows' own desktop icons, as Explorer's desktop view had them when PecoFence read it.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowsIconPlaces {
    /// The spacing of Windows' icon grid in DIPs.
    pub spacing: (f32, f32),
    /// The top-left of each icon's place on Windows' desktop (screen px).
    pub places: BTreeMap<ItemId, (i32, i32)>,
}

impl WindowsIconPlaces {
    /// Windows' grid spacing in px on a monitor at `scale` (its DPI / 96).
    pub fn spacing_at(&self, scale: f32) -> (i32, i32) {
        (
            (self.spacing.0 * scale).round() as i32,
            (self.spacing.1 * scale).round() as i32,
        )
    }
}

/// A window on its way from `from` to `to` (screen px of its top-left corner); `t` runs 0 to 1.
#[derive(Clone, Copy, Debug)]
pub(super) struct WindowGlide {
    pub(super) from: (i32, i32),
    pub(super) to: (i32, i32),
    pub(super) t: Tween,
    /// The glide's own time and curve: its clock starts again with its first frame.
    pub(super) time: Duration,
    pub(super) curve: Curve,
    /// Its first frame has run (`tick_glide` starts `t` there).
    pub(super) begun: bool,
    /// The app hears the new bounds when the window has arrived (a fence the user dropped);
    /// false for a place the app itself chose and has recorded (a display change).
    pub(super) notify: bool,
}

impl WindowGlide {
    /// The first frame of the glide: its clock starts at `now`, with the time and the curve
    /// it was asked for (a display change: a quarter of a second, point to point; it ran
    /// 167 ms decelerating, the landing glide's values). True the first time.
    pub(super) fn begin(&mut self, now: Instant) -> bool {
        if std::mem::replace(&mut self.begun, true) {
            return false;
        }
        self.t = Tween::new(0.0, 1.0, self.time, self.curve, now);
        true
    }

    /// Where the window is at `now`, and whether it has arrived.
    pub(super) fn at(&self, now: Instant) -> ((i32, i32), bool) {
        if self.t.is_done(now) {
            return (self.to, true);
        }
        let p = self.t.value_at(now);
        let along = |a: i32, b: i32| a + ((b - a) as f32 * p).round() as i32;
        (
            (along(self.from.0, self.to.0), along(self.from.1, self.to.1)),
            false,
        )
    }
}

/// A press the lock of a locked fence refuses to turn into a move or a resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LockPress {
    /// Screen point of the press.
    pub(super) at: (i32, i32),
    /// The press also began a selection rectangle (an edge band over empty content, where an
    /// unlocked fence resizes): only a drag that leaves the fence, as a resize outward would,
    /// counts as refused. A drag inward selects icons and is no business of the lock.
    pub(super) leave_only: bool,
}

/// What [`FenceViewState::material_foreground`] keeps for a script or plugin fence: the text
/// colours with the backing, with what they were worked out for (the crop's number, the
/// theme of the plate, the text colours picked, the plate's opacity and tint).
pub(super) struct PlateKept {
    pub(super) key: (u64, Theme, Theme, u32, Option<[u32; 4]>),
    pub(super) backed: Theme,
}

pub struct FenceViewState {
    pub fence_id: FenceId,
    pub title: String,
    pub rolled_up: bool,
    pub is_inbox: bool,
    /// Expanded window height in physical pixels (restored when un-rolling).
    pub expanded_h_px: i32,
    pub icon_size: u32,
    /// The factor the icons are drawn at while the fence is zoomed (1 = not zoomed). The
    /// grid, the cell and every hit test read the icon size through it, so a zoom scales the
    /// content instead of re-flowing it (`fence_window/zoom.rs`).
    pub(super) zoom_icon: f32,
    /// The rect to go back to when the zoom closes; `None` while the fence is not zoomed.
    pub(super) zoom_home: Option<RECT>,
    /// The centred box and the icon factor the zoom is heading for while it is open, kept so
    /// an interrupted close can turn back out to the same place.
    pub(super) zoom_far: Option<(RECT, f32)>,
    /// While the fence is zoomed at rest: sees every mouse press, so one outside the fence
    /// closes the zoom (`fence_window/zoom.rs`).
    pub(super) zoom_press: Option<pecofence_platform::window::PressWatch>,
    /// The zoom tween in flight.
    pub(super) zoom_anim: Option<crate::fence_window::zoom::ZoomAnim>,
    pub label_lines: u8,
    pub items: Vec<ItemView>,
    /// Tabs shown in the title row (the host itself first). One entry = plain title.
    pub(super) tabs: Vec<TabView>,
    /// The fence whose items are displayed (a tab id, or the host's own id).
    pub(super) active: FenceId,
    pub(super) tab_hover: Option<usize>,
    pub(super) tab_drag: Option<TabDrag>,
    /// Tab pills sliding to their slots after a reorder (drag past a neighbour, 左移 / 右移,
    /// cancel): 167 ms point-to-point, keyed by tab id so a strip refresh cannot desync them.
    pub(super) tab_slide: Vec<(FenceId, Tween)>,
    /// The just-released dragged pill settling from the pointer into its slot (167 ms).
    pub(super) tab_settle: Option<(FenceId, Tween)>,
    /// Slot a fence being dragged over this title would be inserted at (drag-to-merge onto a
    /// tabbed strip): the strip opens a `TAB_MERGE_GAP_W` gap there and the neighbours slide
    /// aside. None = no hint, or a plain (single-tab) title.
    pub(super) merge_gap: Option<usize>,
    /// Natural pill widths by caption (folder glyph and search badge), see `tab_natural_widths`.
    pub(super) tab_natural_w: RefCell<Vec<(String, u8, bool, (bool, bool), Option<String>, f32)>>,
    /// How far (DIPs) a title-row strip too wide for its room is scrolled, see `tab_rects`.
    pub(super) tab_scroll: Cell<f32>,
    /// Last frame of the strip's edge auto-scroll (`tab_strip_autoscroll`); None while idle.
    pub(super) tab_edge_last: Option<Instant>,
    /// Screen point of a fence dragged over this title to merge (the insertion gap follows it).
    pub(super) merge_pointer: Option<(i32, i32)>,
    /// Tab head under an OLE drag (highlighted like a folder drop target; not the hover).
    pub(super) drop_tab: Option<usize>,
    /// Drag dwell timer: the rolled-fence unroll is armed.
    pub(super) drag_peek_armed: bool,
    /// The tab a drag rests on, which `TIMER_DRAG_TAB` will show.
    pub(super) drag_tab_switch: Option<FenceId>,
    /// Client point of a plain right button press, which took the capture: the release opens a
    /// menu only when it pairs with one here and the pointer stayed on it (a right drag that
    /// starts on an icon becomes the shell drag and takes this, one from anywhere else opens
    /// nothing, and a cancel press records none).
    pub(super) rbutton_press: Option<(i32, i32)>,
    /// Item whose inline rename edit is open: its label stays folded under the edit box.
    pub(super) renaming: Option<ItemId>,
    /// The fence-title rename popup is open (a hover peek stays expanded under it).
    pub(super) title_renaming: bool,
    /// A fence just made: when its name box was asked for. The box opens when the fade-in
    /// running then has ended (`rename_after_fade_in`).
    pub(super) rename_after_fade: Option<Instant>,
    /// The anchor item's unfolded label, cached by (item, cell width, name) so a content redraw
    /// (hover fade, scroll glide, marquee) does not lay the text out again.
    pub(super) unfold_cache: Option<UnfoldCache>,
    /// The details view's type names by extension, asked from the shell as rows come near the
    /// viewport (`ensure_texts`); emptied with every new item list (`replace_items`).
    pub(super) type_names: pecofence_platform::fileinfo::TypeNames,
    /// Every item has its fitted name (and, in the details view, its column texts): the
    /// fitting ahead has nothing left and its timer is off. Cleared wherever names are dropped
    /// or the list changes.
    pub(super) fit_ahead_done: bool,
    /// When the user last pressed a key or used the mouse, as of the last content draw or
    /// piece (`sysparams::last_input_tick`): a later input puts the next piece off.
    pub(super) fit_ahead_input: Option<u32>,
    /// How often in a row a piece was put off (`FIT_AHEAD_WAITS`).
    pub(super) fit_ahead_waits: u8,
    /// The last content draw kept the scrollbar's strip clear (the fence scrolled): only for
    /// the debug line when that changes.
    pub(super) strip_kept: bool,
    /// What the content surface shows since the last draw of the icons view
    /// (`redraw_content`): a frame of a scroll glide moves that picture and draws only the
    /// rows that came in. None after any other draw of the content.
    pub(super) content_shown: Option<super::render::ContentShown>,
    /// The content draw that follows is a frame of a scroll glide and nothing else asked for
    /// it (`tick`).
    pub(super) scroll_frame: bool,
    /// A tab was just torn off; the App will hand us the new window to drag.
    pub(super) detach_pending: bool,
    pub(super) detach_cancelled: bool,
    pub(super) remote_drag: Option<RemoteDrag>,
    /// Title decorations of the fence being shown: the portal's folder glyph and up button, the
    /// Task View glyph of a window bound to virtual desktops.
    pub(super) deco: TitleDeco,
    /// The infotip of the Task View glyph (the desktops it shows on), `None` while it shows on
    /// every desktop.
    pub(super) desktop_tip: Option<String>,
    pub(super) up_hovered: bool,
    pub(super) chevron_hovered: bool,
    /// The pointer is on the view button (`view_button_box`).
    pub(super) view_hovered: bool,
    /// Where (screen px) and when the last click on the view button changed the view: the
    /// second press of a double-click there does nothing (`view_click_again`).
    pub(super) view_click: Option<((i32, i32), Instant)>,
    /// The fence opened, or a hover expansion was kept open, with the pointer over it: where
    /// the pointer was (screen px). The view button keeps away until the pointer has moved
    /// from there (`hold_view_button`): the click or double-click on the title that opened
    /// the fence is often followed by one more at the same place, and that one is the
    /// title's, as it was before the button came up under it.
    pub(super) view_rest_at: Option<(i32, i32)>,
    /// Control the mouse button is held on, and whether the pointer is still over it (Win32
    /// button semantics: the pressed fill hides when you drag off and returns when you come
    /// back; release outside cancels).
    pub(super) pressed: Option<PressTarget>,
    /// The id of the plugin's row, cell, piece or drawn shape that was pressed last, as its
    /// view had it then: a press that a new view cancels names it (`pointercancel`), and the
    /// new view has no such thing to ask.
    pub(super) pressed_script_id: Option<String>,
    pub(super) press_inside: bool,
    /// Client point of the press (a chevron press dragged past the threshold becomes a title
    /// drag, so the right end of the title row still moves the fence).
    pub(super) press_origin: (i32, i32),
    /// Keyboard focus ring shown on the cursor item (after keyboard navigation, until a mouse
    /// click or focus loss).
    pub(super) focus_visible: bool,
    /// This fence (or its rename popup) is the active window: selection draws in the accent;
    /// otherwise in neutral grey (Explorer LISS_SELECTEDNOTFOCUS), cross-faded over 167 ms.
    pub(super) win_active: bool,
    pub(super) selection_inactive: Tween,
    /// 1 while a drag from elsewhere hovers the fence (own selection greys out so only the
    /// drop target reads accent), 83 ms both ways like the other drop feedback.
    pub(super) drop_inactive: Tween,
    /// Draw-side state fades (WinUI 83 ms brush transitions), synced from the logical
    /// hover / selection / header fields at draw time and sampled while painting. Keyed by
    /// item id so a refresh that moves an item (sort, reorder drop, watcher reconcile) carries
    /// its fade with it instead of leaving it on the index.
    pub(super) item_hover: Fades<ItemId>,
    pub(super) item_sel: Fades<ItemId>,
    pub(super) header_fades: Fades<HeaderColumn>,
    pub(super) chrome_fades: Fades<ChromeKey>,
    /// Drop-target fade per item (a folder under a drag), 83 ms both ways.
    pub(super) drop_fades: Fades<ItemId>,
    /// Peek search marks (None = no search) and the per-item dimming they fade (83 ms).
    pub(super) search: Option<SearchMarks>,
    /// The hover, drop target, drag and animation state the search fades of every item were
    /// last set for (`item_alphas`); None when the marks or the item list changed since.
    pub(super) search_fades_for: Option<(Option<usize>, Option<usize>, bool, bool)>,
    pub(super) search_dim: Fades<ItemId>,
    /// A Peek search holds this fence open (a hover peek that does not close until the search
    /// has no matches here any more).
    pub(super) search_expanded: bool,
    /// Where a Peek search scrolled this fence, per tab it scrolled (it may switch tabs): the
    /// offset before the search first moved that tab and the offset the search last put it
    /// at. When the search ends each goes back there, unless the user scrolled it meanwhile:
    /// the tab on show glides, a tab that is not on show gets it into `scroll_memory`. The
    /// search is a temporary view: the tabs it switched and the fences it expanded go back too.
    pub(super) search_scroll: HashMap<FenceId, (f32, f32)>,
    /// Fence-wide drop wash + ring alpha (83 ms in, 167 ms out).
    pub(super) drop_wash: Tween,
    /// Insertion caret alpha (83 ms) and the slot it is (still) drawn at while fading out.
    pub(super) caret_alpha: Tween,
    pub(super) caret_shown: Option<usize>,
    /// Drag-to-merge title highlight: logical state and its alpha (83 ms in, 167 ms out).
    pub(super) merge_hint: bool,
    pub(super) merge_t: Tween,
    /// Layout motion: items gliding to new cells / fading in, and removed items fading out.
    pub(super) item_motion: HashMap<ItemId, ItemMotion>,
    /// When an edge drag last changed the column count (`reflow_items`): a change that
    /// follows within the glide's time places the icons at once.
    pub(super) column_change_at: Option<Instant>,
    pub(super) leaving: Vec<LeavingItem>,
    /// The filter box changed the filter: when the next `replace_items` brings a whole new
    /// list (a refill, not a rearrangement), it cross-fades instead of cutting.
    pub(super) fade_next_refill: bool,
    /// Icons of our own just let go on this fence: when, and where the centre of each one's
    /// drag picture was (unscrolled content DIPs). The next list refresh starts them there.
    pub(super) drop_landing: Option<(Instant, HashMap<ItemId, (f32, f32)>)>,
    /// When a drag out of this fence ended in a drop: the list change that follows within
    /// `DROP_LANDING_MAX` is the user's own (its icons left for where they were let go).
    pub(super) dragged_out: Option<Instant>,
    /// A fade was still running when the surface was last drawn: `tick` redraws it.
    pub(super) content_busy: bool,
    pub(super) chrome_busy: bool,
    /// Mouse is somewhere over the window (title or content) — drives title-on-hover and the
    /// inactive-scrollbar rule.
    pub(super) mouse_inside: bool,
    /// Last scroll / scrollbar activity, for the inactive-scrollbar linger.
    pub(super) last_scroll: Option<Instant>,
    /// A rolled title was pressed with click-to-expand on; released without dragging = expand.
    pub(super) click_pending: Option<(i32, i32)>,
    /// The last title click expanded the fence (click-to-expand); a WM_NCLBUTTONDBLCLK that
    /// completes it must not roll the fence back up.
    pub(super) suppress_dblclk: bool,
    /// The last left press was on empty space, and the fence has shown no other folder since:
    /// a double-click that completes it goes up one level in a subfolder (feedback #130) or
    /// zooms the fence (`fence_window/zoom.rs`). A first click that opened or entered
    /// something (single-click open) leaves it false.
    pub(super) dblclk_blank: bool,
    /// The last double-click on an item: when and where (client px). With `navigated_at` it
    /// tells presses three and four of a quick row on a folder (`on_lbuttondblclk`).
    pub(super) item_dblclk: Option<(Instant, i32, i32)>,
    /// The last plain press on an icon: when, on which one, where (client px). The next press
    /// on it within the double-click time is the second press of a double-click when the
    /// pointer has not gone farther than a drag begins (`second_press_of_double_click`), and
    /// never the slow second click that renames.
    pub(super) item_press: Option<(Instant, ItemId, i32, i32)>,
    /// When the fence last showed another folder (`begin_portal_navigation`).
    pub(super) navigated_at: Option<Instant>,
    /// Double-click on a folder item navigates inside the portal instead of launching it.
    pub(super) navigate_folders: bool,
    /// The folder the shown fence's drops land in when it is a portal (its current folder).
    pub(super) portal_folder: Option<PathBuf>,
    /// Icons grid, compact list or details rows (FenceView.layout).
    pub(super) layout: ViewLayout,
    /// Current sort, for the details header indicator.
    pub(super) sort: SortMode,
    pub(super) sort_reverse: bool,
    /// Items sit under 今天 / 昨天 / … section headers (FenceView.group_by_date).
    pub(super) group_by_date: bool,
    pub(super) header_hover: Option<DetailColumn>,
    /// Details column widths (修改日期, 类型, 大小) in DIPs.
    pub(super) column_widths: [f32; 3],
    /// Details columns shown (header context menu).
    pub(super) columns_visible: [bool; 3],
    pub(super) col_drag: Option<ColDrag>,
    /// The fence shows the files in a folder, either at its root or after navigating there.
    pub(super) is_portal: bool,
    /// 便签与待办: the fence shown is a note with this text, drawn in place of items (None =
    /// it shows items).
    pub(super) note: Option<String>,
    /// The note is being edited: what its editor holds, drawn in place of `note`.
    pub(super) note_edit: Option<NoteEditView>,
    /// A plugin's box that is typed in on the fence itself (`box_edit`).
    pub(super) box_edit: Option<super::box_edit::BoxEdit>,
    /// Such a box closed while a word was composed: what still comes of the word is dropped.
    pub(super) box_swallow: bool,
    /// A press in the edited note's text is held: moving the pointer selects.
    pub(super) note_drag: bool,
    /// The press held on a to-do of a note that is not being edited: a click on its
    /// release, or the line follows the pointer to another place (`TodoDrag`).
    pub(super) todo_drag: Option<TodoDrag>,
    /// Lines of the note on their way to their places after a to-do moved: the line and the
    /// top it is drawn at (content DIPs before scrolling; 167 ms).
    pub(super) note_slide: Vec<(usize, Tween)>,
    /// The line drawn lifted and how much of its plate shows: it comes while the to-do is
    /// dragged and goes while the released line settles.
    pub(super) note_lift: Option<(usize, Tween)>,
    /// The note's to-do check boxes as last drawn: line index and (left, top, right, bottom)
    /// in content DIPs.
    pub(super) note_boxes: Vec<(usize, [f32; 4])>,
    /// The note's web addresses as last drawn (none while it is edited): the line, the
    /// address's start in the line's text (UTF-16 units), and one box (left, top, right,
    /// bottom) in content DIPs per line on screen the address runs over.
    pub(super) note_links: Vec<(usize, usize, [f32; 4])>,
    /// 时钟与日期: the fence shown is a clock; true = with seconds. None = it shows items.
    pub(super) clock: Option<bool>,
    /// The clock's time and date text sizes (DIPs) as last drawn, and as last logged.
    pub(super) clock_text: (f32, f32),
    pub(super) clock_text_logged: (f32, f32),
    /// The clock's date line as last drawn: "long", "short" (no year, the short weekday) or
    /// "none", by what fits the width.
    pub(super) clock_date: &'static str,
    /// The clock's time as last drawn: "full", or "short" (without its seconds, which did not
    /// fit the width at the smallest size).
    pub(super) clock_time: &'static str,
    /// 文字大小 of a note or script fence: 0 small, 1 normal, 2 large, 3 extra large.
    pub(super) text_size: u8,
    /// A note's or a script fence's text as last measured (`take_tool_extent`): the height
    /// its content scrolls over (0 while it shows its hint, or items), the top of each line
    /// of text from the first one's (the content rests on one of them) and one wheel line.
    pub(super) tool_text_h: f32,
    pub(super) tool_line_tops: Vec<f32>,
    pub(super) tool_line_step: f32,
    /// 脚本栅栏: the fence shown is a script fence with this output and footer.
    pub(super) script: Option<ScriptView>,
    /// 网页层: the web plugin's page shown in place of the content.
    pub(super) web: Option<Rc<crate::web_plugin::WebFence>>,
    /// The pages of this window's other web tabs that were shown here before: each stays
    /// alive, hidden and out of the content panel, until its tab is shown again or its fence
    /// is no longer a tab of this window (`set_tabs`). Music of a tab in the background plays
    /// on, and a tab comes back as the page it was.
    pub(super) web_parked: Vec<Rc<crate::web_plugin::WebFence>>,
    /// Its clickable rows as last drawn: row index and (left, top, right, bottom) in content
    /// DIPs.
    pub(super) script_painted: pecofence_render::Records,
    /// The clickable row and cell under the pointer (cell 0 for a plain row).
    pub(super) script_hover: Option<(usize, usize)>,
    /// The row whose own area the pointer is on (in a container: the innermost one), which
    /// its tip and `hover: "event"` go by.
    pub(super) script_node: Option<(usize, usize)>,
    /// A plugin's text box inside a container, open now: its row, and the content width
    /// (DIPs) and scale it opened at. Its editor closes when one of the two changes.
    pub(super) line_opened: Option<(usize, f32, f32)>,
    /// The hover plates of its rows and cells fading in and out (as `item_hover`).
    pub(super) script_fades: Fades<(usize, usize)>,
    /// Which form of the footer was drawn last (`FenceChrome::script_footer`), for the log.
    pub(super) script_footer_form: &'static str,
    /// The pictures of `image=` rows decoded (the newest last, a few kept): their key (path,
    /// modification time and size), None when the file could not be decoded.
    pub(super) script_images: Vec<(String, Option<Image>)>,
    /// The keys of the pictures worker threads are decoding (`prepare_script_pictures`), and
    /// where the workers leave them for `take_script_pictures`.
    pub(super) script_decoding: Vec<String>,
    pub(super) script_decoded: ScriptPictures,
    /// The pictures the app waits for before it shows new rows: the rows' fence, the number
    /// the wait was given and the pictures' keys (`prepare_script_pictures`).
    pub(super) script_wanted: Option<(FenceId, u32, Vec<String>)>,
    pub(super) script_serial: u32,
    /// How the rows of the script scroll, as last drawn (the offset is `scroll_y`).
    pub(super) script_scroll: ScriptScrollState,
    /// The glide running was started by a script following a line: its end does not light up
    /// the scrollbar.
    pub(super) quiet_glide: bool,
    /// A slider of the script being dragged (the mouse is captured).
    pub(super) slider_drag: Option<SliderDrag>,
    /// The key that went down last went to a plugin that hears the keys: the character it
    /// makes is not typed into the fence.
    pub(super) key_to_plugin: bool,
    /// A plugin's regions that scroll by themselves: by key ([`super::region_key`]), how far
    /// the content is moved up and whether that is its end; the regions as drawn last; and a
    /// thumb that is held: its region's row and where on the thumb it was taken (DIPs).
    pub(super) region_scroll: Vec<(u64, [f32; 2], bool)>,
    pub(super) script_regions: Vec<pecofence_render::fence_chrome::RegionDrawn>,
    /// Where this fence's last drawing drew the text of its box that is typed in, and where
    /// that box's row stood (`FenceChrome::take_edit`). The fence's own: the fences draw
    /// with one chrome object, and another fence's drawing knows nothing of this box.
    pub(super) box_drawn: (
        Option<pecofence_render::fence_chrome::EditPlaced>,
        Option<(usize, pecofence_render::Rect)>,
    ),
    pub(super) region_drag: Option<(usize, f32, bool)>,
    /// A `draggable` row of a plugin's view is being dragged among its siblings (the pressed
    /// row): where it would go now, and when the rows last scrolled for it.
    pub(super) reorder: Option<(Option<super::ReorderGap>, Instant)>,
    /// 便签与待办: the line whose check box is under the pointer.
    pub(super) note_box_hover: Option<usize>,
    /// 便签与待办: the web address under the pointer (its line and start).
    pub(super) note_link_hover: Option<(usize, usize)>,
    /// The portal's folder could not be found (its empty state says so).
    pub(super) portal_missing: bool,
    /// The empty-state text in place of the usual one (a smart fence's state, a filter that
    /// matches nothing), and a smart fence's count in its capsule at the right ("6"; see
    /// `FenceWindow::set_status_view`).
    pub(super) empty_override: Option<&'static str>,
    /// The label of a clickable row under that text (`set_status_view`: a smart fence
    /// that needs Everything offers to start or install it).
    pub(super) empty_action: Option<&'static str>,
    /// The pointer is over that row.
    pub(super) empty_action_hover: bool,
    /// The pointer is over 「桌面」's "+N" mark (`spill_mark`).
    pub(super) spill_hover: bool,
    pub(super) title_count: Option<String>,
    /// What the count capsule's infotip says (`FenceWindow::set_count_tip`): a count with a
    /// "+" shows the newest files only, and this says of how many. None: no infotip.
    pub(super) count_tip: Option<String>,
    /// 筛选: the fence is filtered right now (Esc clears it).
    pub(super) filter_active: bool,
    pub(super) filter_typed: bool,
    /// 筛选: the tag of a filtered single title once its box closed: the type (「类型：PDF」, or
    /// empty), the text and the count (empty when the count capsule shows it).
    pub(super) filter_tag: Option<(String, String, String)>,
    /// 筛选: the filter box of the fence shown is open.
    pub(super) filter_box: bool,
    /// 智能栅栏: the fence shows a search, so nothing is dropped into it.
    pub(super) refuses_drops: bool,
    /// A plugin fence whose plugin takes drops: what it takes.
    pub(super) plugin_drop: Option<PluginDrops>,
    /// Width the cached labels were fitted for; a change invalidates them.
    pub(super) label_w: f32,
    /// The wider box an icon's name may take (`ensure_icons_and_labels`); `label_w` without one.
    pub(super) label_wide_w: f32,
    /// An item near the viewport was still waiting for its icon at the last content draw
    /// (`ensure_icons_and_labels`): a delivered batch then redraws this window.
    pub(super) icons_pending: bool,
    /// Height (DIPs) of the content when the fence was last drawn empty: the text of an
    /// empty fence stays where it stood then while it fades out under arriving icons.
    pub(super) empty_text_h: Option<f32>,
    pub(super) hover: Option<usize>,
    pub(super) title_hover: bool,
    pub(super) selected: HashSet<usize>,
    /// Scroll offset in DIPs as drawn and hit-tested; while `scroll_anim` runs it is the
    /// animated value (WinUI ScrollPresenter: wheel, keyboard and paging glide, thumb drags and
    /// auto-scroll write it directly).
    pub(super) scroll_y: f32,
    /// Last scroll offset per tab of this window (session only, like Explorer): switching
    /// away and back restores where that tab was.
    pub(super) scroll_memory: HashMap<FenceId, f32>,
    /// Offset to re-apply once the new tab's items have arrived (`set_items`); `set_grid`
    /// consumes it, so a tab switch whose tabs differ in layout keeps the restored offset.
    pub(super) scroll_restore: Option<f32>,
    /// Portal 上一级: the folder just left, which the parent's `set_items` selects and scrolls
    /// into view (Explorer), with the focus ring if it was showing.
    pub(super) select_after_nav: Option<(ItemId, bool)>,
    /// Ctrl+Tab asked for the tab switch under way: once the new tab's icons are here, the
    /// first one in view takes the selection and the focus mark (`focus_after_tab_keys`).
    pub(super) tab_switch_by_keys: bool,
    /// The folder shown changed by keys with no icon to select (Enter into a subfolder,
    /// Alt+Right): the first icon of the folder that arrives takes the focus mark.
    pub(super) focus_first_after_nav: bool,
    /// The user's own Delete (key or menu) of some items is under way (see `UserDelete`). When
    /// the focused item goes with them, the item that followed it takes the focus and the
    /// selection (`focus_after_delete`).
    pub(super) user_delete: Option<UserDelete>,
    /// Smooth-scroll client tween (the offset is rasterised into the D2D content surface, so
    /// the surface is redrawn per frame from `tick`). Its target is where pending input
    /// accumulates: a second wheel notch retargets from the anticipated end, not from the
    /// current frame.
    pub(super) scroll_anim: Option<ScrollGlide>,
    pub(super) dpi: u32,
    pub(super) theme: Theme,
    /// Last contrast choice for a clear plate; interior mutability keeps the draw API read-only.
    pub(super) glass_dark_text: Cell<Option<bool>>,
    /// How strong the backing of a script or plugin fence was when it was logged last (its
    /// alpha, negative for the light one): the log gets a line when it changes.
    pub(super) backing_logged: Cell<f32>,
    /// A plugin fence made just now: when its first rows are drawn it asks for the height
    /// they need (`Command::FirstRowsDrawn`), once.
    pub(super) fit_first_rows: bool,
    /// The fence shows a message of PecoFence's own (its plugin is not installed or was
    /// taken down): where it is too short for the message it asks for the height that shows
    /// it. The height asked for last, so that it asks once for a height (0: none yet).
    pub(super) grow_to_rows: Option<i32>,
    /// The view shown holds a control (`ScriptView::controls_after`): its rows get the
    /// backing their weakest text needs.
    pub(super) script_controls: bool,
    /// The backing the plate was drawn with last (`draw_chrome_panel`).
    pub(super) backing_drawn: Cell<ColorF>,
    /// Last contrast choice of a fully transparent fence for the bare wallpaper (its plate
    /// hidden); `glass_dark_text` keeps the one for its plate. Reset with it.
    pub(super) bare_dark_text: Cell<Option<bool>>,
    /// A script fence: whether its content was last drawn in light text (a plugin's `pf.theme`
    /// is `dark` then).
    pub(super) light_text: Cell<Option<bool>>,
    /// The text colours the content was last drawn with (`Theme::label_look`): a
    /// fully transparent fence draws its content again when its plate comes or goes and the
    /// pick changes (`redraw_chrome_only`).
    pub(super) content_look: Cell<Option<(ColorF, ColorF, ColorF)>>,
    pub(super) backdrops: Rc<BackdropSets>,
    pub(super) backdrop_crop: Option<Image>,
    /// Counts the crops: what was worked out for one crop is kept until the next.
    pub(super) crop_serial: u64,
    /// A script or plugin fence's text colours with its backing and the plate's colours by
    /// cell, as worked out last (`material_foreground`).
    pub(super) plate_kept: RefCell<Option<PlateKept>>,
    /// The backing's strength on its way to the one worked out last, and its colour
    /// (`faded`). None: no backing was shown yet.
    pub(super) backing_fade: Cell<Option<(Tween, ColorF)>>,
    /// Screen rect (left, top, width, height) `backdrop_crop` was cut for. While the height
    /// animates the crop covers the taller end, so the per-frame chrome draws reuse it.
    pub(super) backdrop_rect: Option<(i32, i32, i32, i32)>,
    /// A drag moved the window without redrawing the backdrop for its new place
    /// (`Behavior::defer_backdrop`): the next frame does.
    pub(super) backdrop_stale: bool,
    /// Acrylic: `MonitorBackdrop::crop_origin` of `backdrop_crop` (a move within one texel of
    /// the quarter-size image cuts the same pixels).
    pub(super) backdrop_origin: Option<(i32, i32, i32, i32)>,
    /// `BitmapCache` key of the uploaded crop (per window; dropped whenever the crop changes).
    pub(super) backdrop_key: String,
    pub(super) gpu_glass: RefCell<pecofence_render::gpu_glass::GpuGlass>,
    /// Live wallpaper frames to show instead of `backdrops` (Liquid Glass, real-time).
    pub(super) live_frames: Rc<super::LiveFrames>,
    /// The number of the live frame the chrome was last drawn with (None: drawn without one).
    pub(super) live_drawn: Option<u64>,
    /// The `LiveFrame::sample` the content was last checked against: `material_foreground`
    /// picks the text colours from the part of it under this fence (`live_crop`), as it does
    /// from `backdrop_crop`.
    pub(super) live_sample: Option<Rc<Image>>,
    pub(super) chrome_panel: Panel,
    pub(super) content_panel: Panel,
    /// Device px from the window's top-left corner to the content panel as last laid out
    /// (`layout_panels`, `sync_rail`): the left tab column's width (0 without one) and the
    /// title row's height (0 beside a left tab column). Client points become content points by
    /// subtracting them.
    pub(super) content_x: i32,
    pub(super) content_y: i32,
    /// The left tab column's width in DIPs as last measured (`sync_rail`).
    pub(super) rail_dip: f32,
    /// Expanded window width (device px): what a fence collapsed to its left tab column
    /// returns to, and the width the layout records for it.
    pub(super) expanded_w_px: i32,
    /// The window is collapsed (or collapsing) to its left tab column: it is as narrow as the
    /// column, and `expanded_w_px` keeps its width.
    pub(super) column_collapsed: bool,
    /// Rolled (or rolling) to the width its title row needs (`rollUp.compactRolled`):
    /// `expanded_w_px` keeps its width.
    pub(super) compact_collapsed: bool,
    /// The side edge that stays where it is when `rollUp.compactRolled` narrows or widens this
    /// fence, as in `Fence::geometry.anchor` (a left tab column always stays on the left).
    pub(super) compact_align: pecofence_core::HorizontalAnchor,
    /// The side edge of the screen the fence is docked at (`dock.rs`).
    pub(super) dock: Option<HorizontalAnchor>,
    /// Its window is the strip now: `expanded_w_px` keeps its width.
    pub(super) at_strip: bool,
    /// Where along the edge its strip lies (screen y), and the work area it is docked in.
    pub(super) dock_top: i32,
    pub(super) dock_work: RECT,
    /// Its strip while the fence is open.
    pub(super) stand_in: Option<super::dock::StandIn>,
    /// When its strip was pressed: the second click of a double-click falls on the stand-in.
    pub(super) strip_pressed: Option<Instant>,
    /// The colours its strip was drawn with last, as picked for what lies behind it.
    pub(super) strip_theme: Option<Theme>,
    /// How far its opening has got: 0 the stand-in shows, 1 the picture is out of sight, 2 the
    /// window is at the open fence's place (`FrameHandle::dock_step`). 3: it goes at once, for
    /// another one that takes its place. 4: closed again, its window is back at the edge.
    pub(super) dock_opened: u8,
    /// When the wait of the pointer that opens it is over, and whether that rests at the edge
    /// of the screen, over a window that may cover the strip.
    pub(super) dock_due: Instant,
    pub(super) dock_from_edge: bool,
    /// When its roll was asked for, and when its opening slide began (for the log).
    pub(super) dock_asked: Instant,
    pub(super) dock_slid: Instant,
    /// The next roll changes places with another docked fence at once (`dock.rs`).
    pub(super) dock_hands_over: bool,
    /// Opening, the docked fence whose place it takes once it is there.
    pub(super) dock_takes: Option<HWND>,
    pub(super) _target: DesktopWindowTarget,
    /// Root of the window's visual tree: whole-window fades / scales animate this.
    pub(super) root: ContainerVisual,
    /// Independent of root show/hide fades and content tab/roll transitions.
    pub(super) idle_layer: ContainerVisual,
    /// Holds the content panels, over the chrome (see where it is made).
    pub(super) content_layer: ContainerVisual,
    pub(super) idle_fade: Tween,
    pub(super) idle_opacity_applied: f32,
    /// A popup menu of this fence is open (WM_ENTERMENULOOP to WM_EXITMENULOOP): the fence
    /// keeps its full strength under its own menu, the other fences stay as they are.
    pub(super) menu_open: bool,
    pub(super) chrome: Rc<FenceChrome>,
    pub(super) icons: Rc<RefCell<IconCache>>,
    pub(super) bitmaps: Rc<RefCell<BitmapCache>>,
    pub(super) queue: CommandQueue,
    pub(super) drag: Option<DragState>,
    /// An OLE drag started from this window is running: hover is suppressed, the selection keeps
    /// its normal look (Explorer leaves the source drawn as is; the shell drag image is the only
    /// feedback).
    pub(super) ole_drag: bool,
    /// Client-pixel point of the press that became the OLE drag: the drag image lifts off
    /// from there (the pointer has already moved past the drag threshold when the shell asks
    /// for the image, see `render_drag_image`).
    pub(super) ole_drag_press: (i32, i32),
    pub(super) marquee: Option<MarqueeState>,
    /// Folder item highlighted as the drop target of a running drag.
    pub(super) drop_item: Option<usize>,
    /// Insertion caret index while an internal drag reorders this fence.
    pub(super) drop_insert: Option<usize>,
    /// The room the icons make while dragged icons rest on a
    /// place between them.
    pub(super) gap: Option<DropGap>,
    /// The place the pointer rests on and where it came to rest (screen px), until the icons
    /// make room there (`TIMER_DROP_ROOM`).
    pub(super) gap_wait: Option<(usize, (i32, i32))>,
    pub(super) scroll_drag: Option<ScrollDrag>,
    /// Track segment pressed and held: pages again at the keyboard-repeat cadence until the
    /// thumb reaches the pointer (TIMER_SCROLL_REPEAT).
    pub(super) page_repeat: Option<ScrollHit>,
    /// Pointer inside the scrollbar hot zone (the 12 DIP strip); the thumb widens 0.4 s later.
    pub(super) scrollbar_hot: bool,
    /// Thumb width 2..=6 DIP (167 ms decelerate after the expand / contract delays).
    pub(super) sb_width: Tween,
    /// Thumb opacity 0..=1 (83 ms linear; always 1 unless the inactive-scrollbar rule hides it).
    pub(super) sb_alpha: Tween,
    /// The last list change made the content scroll with icons that fade in: the bar is drawn
    /// at their strength until they are in.
    pub(super) sb_arrives: bool,
    /// Track fill + arrow buttons reveal 0..=1 (83 ms linear with the expand / contract).
    pub(super) sb_parts: Tween,
    /// PointerOver fades of the two arrow buttons (83 ms), keyed by `ArrowUp` / `ArrowDown`.
    pub(super) sb_arrow_fades: Fades<ScrollHit>,
    /// Scrollbar part under the pointer as of the last mouse message (None = off the bar).
    pub(super) sb_pointer: Option<ScrollHit>,
    /// A scrollbar tween was started: `tick` redraws the content until both have settled.
    pub(super) sb_busy: bool,
    /// OLE drag edge auto-scroll (see `DragScroll`).
    pub(super) drag_scroll: Option<DragScroll>,
    /// Type-to-select prefix and when it was last extended.
    pub(super) type_ahead: String,
    pub(super) type_ahead_at: Option<Instant>,
    /// Slow-double-click rename armed for this item (TIMER_RENAME).
    pub(super) pending_rename: Option<ItemId>,
    pub(super) tip: Option<Tooltip>,
    pub(super) tip_target: Option<TipTarget>,
    pub(super) tip_shown: bool,
    /// When a visible infotip was last hidden (fast re-show while sweeping between items).
    pub(super) tip_hidden_at: Option<Instant>,
    /// Client px where TIMER_TIP was armed and whether it is armed: like TME_HOVER the tip
    /// shows only once the pointer has rested inside the SM_C[XY]MOUSEHOVER box for the delay.
    pub(super) tip_anchor: (i32, i32),
    pub(super) tip_armed: bool,
    /// The lock refused a drag of the press that is still held (`pulse_lock`): over the fence
    /// the pointer is the "not allowed" sign until the button is let go.
    pub(super) lock_refused: bool,
    /// This fence is dragged by its title and the drop would make it a tab of the fence under
    /// the pointer (`merge_carry`): it shows through, so that fence's lit title is seen.
    pub(super) merge_carry: bool,
    /// Screen px of the last mouse move the infotip logic took (`update_tip_target`). As in
    /// comctl32, a move to the same point neither arms nor re-targets the tip: Windows sends
    /// one after a click, when a window appears or when the content moves under a resting
    /// pointer. A tip that a click, a key or the wheel hid comes back only when the pointer
    /// really moves. Forgotten when the pointer leaves the window for another point
    /// (`on_mouseleave`), so a pointer that comes back to the very point gets its tip.
    pub(super) tip_move_at: Option<(i32, i32)>,
    /// 自由摆放: the icons the user is moving by hand right now. The placing of their new
    /// cells leaves them out of its glide (`glide_to_new_slots`): they arrive from where they
    /// were let go (`land_moved_icons`), not from their old cells.
    pub(super) hand_moved: Vec<ItemId>,
    /// Items on the clipboard via 剪切 (drawn at half alpha like Explorer).
    pub(super) cut: HashSet<ItemId>,
    /// Ctrl+wheel accumulator (touchpads deliver fractional notches).
    pub(super) wheel_zoom_accum: i32,
    /// Wheel-over-tabs accumulator: one tab per whole notch (touchpads deliver fractions).
    pub(super) wheel_tab_accum: i32,
    /// The wheel over a plugin's `wheel: true` row or cell (that one), short of a whole notch.
    pub(super) wheel_plugin_accum: (Option<(usize, usize)>, i32),
    /// The tab TIMER_TAB_HOVER will switch to while the pointer stays on it.
    pub(super) tab_hover_switch: Option<usize>,
    /// A hover switched a tab of this strip: the next tabs wait `TAB_HOVER_NEXT_MS` only.
    pub(super) tab_hover_quick: bool,
    /// When the pointer left the tabs while `tab_hover_quick` (`TAB_HOVER_NEXT_KEEP`).
    pub(super) tab_strip_left: Option<Instant>,
    /// Where the pointer rested on the strip (screen px) when a switch that it did not make showed
    /// another tab or scrolled the strip (`hover_waits`), and the tab there since, until the
    /// pointer leaves that tab (`hover_may_switch`).
    pub(super) hover_held: Option<((i32, i32), Option<usize>)>,
    /// The hover switch on its way followed another: its content is placed without the swap.
    pub(super) tab_swap_at_once: bool,
    /// That switch has placed its tab: the item list that follows stands at once
    /// (`replace_items` takes this).
    pub(super) place_next_items: bool,
    /// Fence height follows the item grid (FenceView.auto_height).
    pub(super) auto_height: bool,
    /// The left tab column appeared or grew (a tab joined, a caption changed, 标签栏位置): the
    /// next height pass lets a fence too short for it grow (`take_rail_growth_px`).
    pub(super) rail_grow: bool,
    /// Mouse move/resize disabled (menu "锁定位置和大小").
    pub(super) locked: bool,
    /// A left press on a locked fence where it would move or resize without the lock, and
    /// that nothing else took (no scrollbar, icon, tab or button): a drag from there pulses
    /// the lock glyph once (`note_lock_drag`).
    pub(super) lock_press: Option<LockPress>,
    /// When the lock glyph's pulse started (the lock refused a drag): its opacity dips to 0.4
    /// and comes back within `LOCK_PULSE`.
    pub(super) lock_pulse: Option<Instant>,
    /// 向上展开: each expansion opens upward where the fence fits above its title row, else
    /// downward (`clearance::expand_side`); the title row stays where the user put it.
    pub(super) expand_upward: bool,
    /// The title row is at the bottom: height changes (roll-up, expand, auto height) keep the
    /// bottom edge in place. Set as a 向上展开 fence starts to expand, kept while it rolls back.
    pub(super) row_bottom: bool,
    /// The `row_bottom` the running height animation started with: it keeps moving that edge.
    pub(super) anim_upward: bool,
    /// What `update_shape_clip` last gave the compositor for a title row at the bottom
    /// (`title_below`): the size the content layer is cut to (above the row), and how far the
    /// root visual stands left of the window's right edge (`keeps_right_edge`) and above its
    /// lower edge. None: no cut, at the left edge, at the top edge. Kept so that a step which
    /// changes nothing makes no call.
    pub(super) content_cut: Cell<Option<(i32, i32)>>,
    pub(super) root_anchor: Cell<(Option<i32>, Option<i32>)>,
    /// The title row is laid out for this width instead of the window's (`title_x_in`).
    pub(super) row_w_for: Cell<Option<i32>>,
    /// The part of a change of the window's width by which the title moves in the window as the
    /// fence opens or rolls up (`glue_title`): 0 at the left end, about 1 at the right.
    pub(super) title_moves: Cell<f32>,
    /// How many steps of the running height animation made no picture (`holds_step`, tests).
    pub(super) steps_held: Cell<u32>,
    /// How the height animation that runs sizes its windows, decided once for the whole
    /// animation (`height_once`): once for the animation, or at every step. None: not asked
    /// yet since the animation began.
    pub(super) once: std::cell::Cell<Option<bool>>,
    /// Per-fence material override; None follows the global setting.
    pub(super) backdrop_override: Option<BackdropMode>,
    /// Per-fence opacity multiplier for the glass layer (1.0 = default).
    pub(super) opacity: f32,
    /// The view the fence asks for (`set_grid`): `layout` is the icon view while 像桌面一样
    /// 排列 is on and this again when it goes off.
    pub(super) wanted_layout: ViewLayout,
    /// 像桌面一样排列 (`Fence::desktop_layout`): the work area this fence arranges its icons
    /// in and the other fences' rects over it (screen px). Some = no title row, plate or
    /// edges; the window covers only the cells its icons take.
    pub(super) desktop: Option<DesktopArea>,
    /// The cells of the items (and one more for a drop after the last), content-local DIPs,
    /// from `arrange_desktop`.
    pub(super) desktop_slots: Vec<CellRect>,
    /// `replace_items` placed the cells of a new item list itself (the glide needs them) and
    /// they moved: the next `arrange_desktop` reports that, so the window is fitted and drawn.
    pub(super) desktop_slots_moved: bool,
    /// The look of the cells the icons view drew last (`redraw_content`): the next draw
    /// redraws only the cells that changed since. Goes with `content_shown`.
    pub(super) content_drawn: Option<super::render::ContentDrawn>,
    /// 自由摆放: the grid the icons stand on and the cell (column, row) of each item, from
    /// `arrange_desktop`; None while the icons are arranged in columns.
    pub(super) desktop_free: Option<(super::desktop_layout::FreeGrid, Vec<(i32, i32)>)>,
    /// 自由摆放: the icons the latest pass gave a cell other than their saved one (the app
    /// saves them when it reads the note `arrange_desktop` sent).
    pub(super) desktop_free_sent: Option<Vec<(ItemId, [u16; 2])>>,
    /// The icons selected when a rectangle drawn on the desktop started (kept with Ctrl or
    /// Shift); None while no rectangle is drawn.
    pub(super) desktop_band_base: Option<HashSet<usize>>,
    /// That rectangle was started with Ctrl: the icons it touches leave the selection when
    /// they were in it and join it when they were not (Explorer's rule; they only joined).
    pub(super) desktop_band_invert: bool,
    /// The (selected icon, icon count) the window's shape was last made for.
    pub(super) desktop_shape_for: Option<(Option<(usize, u32)>, usize)>,
    /// The shape `WM_APP_DESKTOP_SHAPE` applies.
    pub(super) desktop_shape_pending: Option<Vec<RECT>>,
    /// Per-fence title on hover; None follows `Behavior::title_on_hover`.
    pub(super) title_on_hover_override: Option<bool>,
    /// 鼠标移入时保持透明 (`AppearanceOverride::transparent_on_hover`); see `stays_clear`.
    pub(super) transparent_on_hover: bool,
    /// 「显示标题栏」 → 「不显示」 (`AppearanceOverride::title_hidden`): the title row folds away
    /// as with title on hover, and the pointer does not bring it back.
    pub(super) title_hidden: bool,
    /// Per-fence colour wash / title colour / title size.
    pub(super) style: FenceStyle,
    /// Icon grid spacing in DIPs (FenceView.spacing).
    pub(super) spacing: i32,
    /// 图标对齐 of the icon grid (FenceView.icon_align).
    pub(super) icon_align: IconAlign,
    /// 图标融入背景 takes in this fence (FenceView.blend_icons).
    pub(super) blend_icons: bool,
    /// Keyboard/selection anchor: the last item clicked or moved to with the arrow keys.
    pub(super) anchor_index: Option<usize>,
    /// Start of a Shift range selection.
    pub(super) range_anchor: Option<usize>,
    /// A draw hit `DXGI_ERROR_DEVICE_REMOVED`; surfaces must be recreated (task 6).
    pub(super) device_lost: bool,
    /// The redraws of this fence that failed with another error (`note_redraw`).
    pub(super) redraw_failures: RedrawFailures,
    pub(super) drop_hover: bool,
    pub(super) roll_anim: Option<RollAnim>,
    /// Roll progress 0 (expanded) ..= 1 (rolled), phase-locked with the roll's height tween
    /// (same duration and curve): the chevron rotates with it instead of flipping at the end.
    pub(super) roll_t: Tween,
    /// 1 while the fence is open only by a hover expansion, back to 0 in the time of a roll-up
    /// when a click keeps it open: the chevron keeps the rolled glyph meanwhile (`TitleState::peek`).
    pub(super) peek_t: Tween,
    /// Auto-height settle (250 ms point-to-point): the bottom edge glides to the fitting
    /// height. Separate from `roll_anim` so it never blocks hover-peek or the chevron.
    pub(super) height_anim: Option<Tween>,
    /// An icon size step is giving the fence another height: once the fence has it (`land`),
    /// the selected item is brought back into view (`FenceWindow::keep_selection_in_view`).
    pub(super) reveal_after_height: bool,
    /// Whole-window fade in progress and its generation (see `VisFade`).
    pub(super) vis_fade: Option<VisFade>,
    pub(super) vis_gen: usize,
    pub(super) vis_deadline: Option<Instant>,
    /// The Peek fades this fence with its dimmer (`peek_fade_prepare`): the root opacity and
    /// the shadow's alpha are the Peek's until `peek_fade_rest`, or until a show / hide fade
    /// takes them over.
    pub(super) peek_faded: bool,
    /// Under a fence opened on top of it (`App::fade_covered_fences`): faded out with the
    /// Peek's fade until that one rolls up or moves off (feedback #207).
    pub(super) covered_faded: bool,
    /// What the current whole-window fade did so far (see `FadeTrace`).
    pub(super) fade_trace: FadeTrace,
    /// `FenceWindow::retire` was called: the window is fading out for good and lives only in
    /// `App::dying`. Nothing may show it again, and every hide must end in `FadeOutDone`.
    pub(super) retired: bool,
    /// The fence belongs to other virtual desktops than the current one (在哪个虚拟桌面显示):
    /// it stays hidden, whoever asks to show it (quick hide, Peek, a new window).
    pub(super) off_desktop: bool,
    /// Outgoing content panels of tab switches, still fading out under the new panel (a
    /// second switch mid-swap hands off from the current opacity instead of snapping, so more
    /// than one can be in flight); all parked in `spares` when `WM_APP_TAB_SWAP_DONE` arrives
    /// with the newest generation. At most two spares are kept.
    pub(super) outgoing: Vec<Panel>,
    pub(super) spares: Vec<Panel>,
    pub(super) swap_gen: usize,
    pub(super) swap_deadline: Option<Instant>,
    /// Active-tab pill gliding to the newly selected tab: (x, w) in DIPs, 167 ms decelerate.
    pub(super) pill_anim: Option<(Tween, Tween)>,
    pub(super) stack: Rc<RenderStack>,
    pub(super) motion: Rc<Motion>,
    pub(super) frames: Rc<FrameClock>,
    pub(super) hwnd: HWND,
    pub(super) shadow: ShadowWindow,
    /// When the shadow bitmap was last uploaded (throttle for interactive resizing).
    pub(super) shadow_uploaded: Option<Instant>,
    /// TIMER_SHADOW is waiting to bring the shadow up to date after a throttled size step.
    pub(super) shadow_timer: bool,
    /// While the height or width animates: the plate's size at this step and at the step
    /// before it, when this step came and how long after the one before (`shadow_step_rect`).
    pub(super) shadow_steps: Option<((i32, i32), (i32, i32), Instant, Duration)>,
    /// A plate that grew has landed: the shadow takes its final size at this time
    /// (`update_shadow_now`).
    pub(super) shadow_settles: Option<Instant>,
    /// What the last shadow bitmap for a new size cost to make and present.
    pub(super) shadow_cost: Duration,
    /// Constant alpha of the shadow window (0..=1), a client tween mirroring the root's
    /// whole-window fade: a layered HWND has no compositor property, so `tick` re-issues the
    /// cached shadow bitmap with the sampled alpha each frame while `shadow_fading`.
    pub(super) shadow_alpha: Tween,
    pub(super) shadow_fading: bool,
    /// Title on hover: 1 = title row shown, 0 = folded away — the plate then starts at the
    /// content, and its top edge glides up (167 ms decelerate) when the pointer arrives.
    pub(super) title_reveal: Tween,
    /// 全透明: 1 = plate shown, 0 = cleared (167 ms linear); always 1 for other opacities.
    pub(super) plate_reveal: Tween,
    /// Plate top inset (device px) and plate alpha as of the last chrome draw: the root clip
    /// and the shadow follow them (`sync_plate_shape`).
    pub(super) plate_inset_px: i32,
    pub(super) plate_alpha: f32,
    /// The window's top edge lies on the top edge of its monitor's work area (docked to the
    /// top, or dragged there): the top corners of the plate and of its shadow are square
    /// there and round again when the fence leaves (`sync_edge_top`).
    pub(super) edge_top: bool,
    /// Temporarily expanded by hovering a rolled fence (state stays "rolled" for persistence).
    pub(super) peeking: bool,
    /// The current temporary expansion came from pointer hover, rather than a drag or search.
    pub(super) pointer_peek: bool,
    /// A hover peek (or a file drag) opened it and raised it above the other fences
    /// (`Command::RaiseForHover`): the roll-up that follows puts it back.
    pub(super) hover_raised: bool,
    /// Rolled up on request (the chevron, a title click, the menu, the CLI) with the pointer
    /// on the fence: a hover peek must not open it again under that resting pointer. Lifted
    /// when the pointer leaves the fence, and by any expand.
    pub(super) peek_blocked: bool,
    /// The pointer was off the fence while its window slid (`slides`), and `peek_blocked` stayed:
    /// lifted when the pointer comes to the fence once it stands still (`note_pointer_move`).
    pub(super) left_sliding: bool,
    /// When the window last moved (WM_MOVE), for `slides`.
    pub(super) moved_at: Option<Instant>,
    /// A hover expansion began with the pointer resting on the roll arrow: where (screen px)
    /// and when. The expansion can take the title row away from under the pointer (a fence at
    /// the bottom of the screen, 向上展开), and the click the pointer rested there for still
    /// counts as the arrow's (`rested_on_arrow`).
    pub(super) peek_arrow_at: Option<((i32, i32), Instant)>,
    /// A click on the roll arrow opened the fence: where the pointer was (screen px). When the
    /// title row leaves it (向上展开, a row at the bottom of the screen), the next press at
    /// that place is still the arrow's (`arrow_click_rest`). Forgotten once the pointer moves.
    pub(super) arrow_click_at: Option<((i32, i32), Instant)>,
    /// 收起时缩到标题的宽度: rolled up by a press on its title row, the row keeps the fence's
    /// width until the pointer has left it (`lift_peek_block`), then narrows.
    pub(super) compact_hold: bool,
    /// Open, but only as tall as the fences below leave room for (`rollUp.pushNeighbors`:
    /// they slide down, at most to the bottom of the work area): the window's height now.
    /// `expanded_h_px` keeps the full height, which is what is saved and what the fence opens
    /// to again once there is room. None when the window is as tall as `expanded_h_px`.
    pub(super) capped_h_px: Option<i32>,
    /// Let go over another fence: the window glides from where it was dropped to the free
    /// spot it lands on (`FenceWindow::glide_to`), ticked by the frame clock.
    pub(super) glide: Option<WindowGlide>,
    /// A display change places every fence in one pass (`FenceWindow::defer_moves`): while
    /// this is set, a placement that only moves the window waits in `pending_place` and the
    /// window glides there when the pass is over.
    pub(super) defer_place: bool,
    pub(super) pending_place: Option<RECT>,
    /// The app is placing the window (`FenceWindow::place_window`, a cancelled drag put back):
    /// the rect it sets is already in the target monitor's pixels, so a WM_DPICHANGED sent
    /// inside that SetWindowPos (a move onto a monitor with another scale) must not scale it
    /// again.
    pub(super) placing: bool,
    pub(super) behavior: Rc<Behavior>,
}

/// Pictures of script and plugin rows on their way from the worker threads to the window.
pub(super) type ScriptPictures = std::sync::Arc<std::sync::Mutex<Vec<(String, Option<Image>)>>>;

impl FenceViewState {
    /// Posts `msg` with `wparam` to this window from the compositor's callback thread.
    pub(super) fn poster(&self, msg: u32, wparam: usize) -> impl Fn() + Send + 'static {
        let hwnd = self.hwnd.0 as isize;
        move || window::post_message(HWND(hwnd as *mut core::ffi::c_void), msg, wparam, 0)
    }

    /// The fence's rectangle on screen as its backdrop sees it.
    fn backdrop_area(&self) -> (i32, i32, i32, i32) {
        self.backdrop_rect.unwrap_or_else(|| {
            let r = window::window_rect(self.hwnd);
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        })
    }

    /// The live wallpaper frame under this fence (by its centre, as the backdrops), when
    /// real-time rendering has one for its monitor.
    pub(super) fn live_frame(&self) -> Option<&super::LiveFrame> {
        if self.live_frames.monitors.is_empty() {
            return None;
        }
        self.live_frames.under(self.backdrop_area())
    }

    /// That frame for the plate: Liquid Glass shows it instead of the still wallpaper, and
    /// picks the text colours over it from its sample.
    pub(super) fn live_glass(&self) -> Option<pecofence_render::LiveGlass<'_>> {
        Some(self.live_frame()?.glass(self.scale()))
    }

    /// The live picture under this fence for picking text colours (`LiveGlass::sample_under`).
    /// None without a frame, and until its first rows have come.
    pub(super) fn live_crop(&self) -> Option<Image> {
        let (x, y, w, h) = self.backdrop_area();
        self.live_glass()?.sample_under([x, y, w, h])
    }

    pub(super) fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    /// Adopts a new DPI: rescales the remembered expanded height, refits the labels and reloads
    /// the icons at the new pixel size. Returns true when something changed.
    pub(super) fn apply_dpi(&mut self, new_dpi: u32) -> bool {
        let new_dpi = new_dpi.max(96);
        if new_dpi == self.dpi {
            return false;
        }
        let old = self.dpi.max(96) as f32;
        tracing::info!(fence = %self.fence_id, from = self.dpi, to = new_dpi, "fence DPI changed");
        self.dpi = new_dpi;
        // The optical bezel and upload mask are measured in DIPs. A DPI change can keep
        // the same physical rectangle, so geometry alone cannot validate the old crop.
        self.backdrop_rect = None;
        self.expanded_h_px = (self.expanded_h_px as f32 * new_dpi as f32 / old).round() as i32;
        self.capped_h_px = self
            .capped_h_px
            .map(|h| (h as f32 * new_dpi as f32 / old).round() as i32);
        self.expanded_w_px = (self.expanded_w_px as f32 * new_dpi as f32 / old).round() as i32;
        self.reload_icons_and_labels();
        self.snap_item_motion();
        // The infotip window scales its max width from the owner DPI at creation: rebuild it
        // on the next show.
        self.hide_tip();
        self.tip = None;
        true
    }

    /// Drops every fitted label and lets the icons reload lazily at the current size. Each icon
    /// keeps its old bitmap, drawn scaled into the new box, until the new one replaces it
    /// without a cross-fade (Explorer does the same): the icons never blank out in between.
    pub(super) fn reload_icons_and_labels(&mut self) {
        for item in &mut self.items {
            item.icon_failed = false;
            item.icon_waited = false;
            item.icon_fade = None;
            item.label = None;
        }
        self.unfold_cache = None;
        self.fit_ahead_done = false;
    }

    /// The grid the fence asks for; its layout is the fence's own (`wanted_layout`).
    pub(super) fn grid(&self) -> GridSpec {
        GridSpec {
            icon_size: self.icon_size,
            label_lines: self.label_lines,
            spacing: self.spacing,
            icon_align: self.icon_align,
            layout: self.wanted_layout,
            blend_icons: self.blend_icons,
        }
    }

    /// The layout shown for `wanted`: 像桌面一样排列 shows icons whatever the fence's view.
    pub(super) fn shown_layout(&self, wanted: ViewLayout) -> ViewLayout {
        if self.bare() {
            ViewLayout::Icons
        } else {
            wanted
        }
    }

    /// Takes `grid`. Another icon size or shown layout reloads the icons; another cell refits
    /// the labels; the alignment only moves the cells.
    pub(super) fn take_grid(&mut self, grid: GridSpec) {
        let layout = self.shown_layout(grid.layout);
        if self.layout != layout {
            self.header_hover = None;
            self.header_fades.clear();
        }
        let reload = self.icon_size != grid.icon_size || self.layout != layout;
        let refit = self.label_lines != grid.label_lines || self.spacing != grid.spacing;
        self.icon_size = grid.icon_size;
        self.label_lines = grid.label_lines;
        self.spacing = grid.spacing;
        self.icon_align = grid.icon_align;
        self.blend_icons = grid.blend_icons;
        self.wanted_layout = grid.layout;
        self.layout = layout;
        if reload {
            self.reload_icons_and_labels();
        } else if refit {
            for item in &mut self.items {
                item.label = None;
            }
            self.unfold_cache = None;
        }
        // Another view has other texts (the columns of the details view).
        self.fit_ahead_done = false;
    }

    /// Lays the items out for `grid` at once, also when only the shown layout changes (像桌面一样
    /// 排列 on or off). Returns whether anything changed.
    pub(super) fn apply_grid(&mut self, grid: GridSpec) -> bool {
        // Consumes the tab switch's pending offset either way (see `set_tabs`).
        let restore = self.scroll_restore.take();
        let layout = self.shown_layout(grid.layout);
        if self.grid() == grid && self.layout == layout {
            return false;
        }
        // Icons / list / details picked for the tab on show: the old view fades out under the
        // new one (the tab switch's cross-fade without its slide). A tab switch brings its own
        // swap; icon size, label lines and spacing steps (Ctrl+wheel, a slider) stay cuts.
        let cross_fade = self.layout != layout
            && restore.is_none()
            && self.outgoing.is_empty()
            && self.content_swap_shows();
        if self.layout != layout {
            self.scroll_anim = None;
            // A genuine layout change starts at the top; a tab switch between tabs of
            // different layouts keeps the restored offset (the redraw clamps it).
            self.scroll_y = restore.unwrap_or(0.0);
            self.reset_item_fades();
            tracing::debug!(
                fence = %self.fence_id,
                from = ?self.layout,
                to = ?layout,
                cross_fade,
                tab_switch = restore.is_some(),
                swapping = !self.outgoing.is_empty(),
                "view mode changed"
            );
        }
        self.take_grid(grid);
        self.snap_item_motion();
        // The view or the cell size changed under a selection (not a tab switch, which brings
        // its own offset): the focused file, else the first selected one, stays on screen, as
        // in Explorer. A view change started at the top and left it out of sight.
        if restore.is_none() {
            self.reveal_selection();
        }
        if cross_fade {
            // After `take_grid`: the swap draws the new panel once, in the new view.
            self.begin_content_swap(0);
        }
        let _ = self.redraw();
        // Another icon is under the resting pointer now (a Ctrl+wheel step): the hover fill
        // goes to it at once; it stayed on the old icon until the fence had its new height.
        self.request_hover_refresh();
        true
    }

    /// Scrolls the focused item, else the first selected one, into view for the geometry the
    /// fence has now. Returns whether the offset changed.
    pub(super) fn reveal_selection(&mut self) -> bool {
        let Some(i) = self
            .anchor_index
            .filter(|i| self.selected.contains(i))
            .or_else(|| self.selected.iter().min().copied())
            .filter(|i| *i < self.items.len())
        else {
            return false;
        };
        let before = self.scroll_y;
        self.scroll_into_view(i, false);
        tracing::debug!(
            fence = %self.fence_id,
            item = i,
            from = before,
            to = self.scroll_y,
            "view changed: the selected item is kept in view"
        );
        self.scroll_y != before
    }

    /// The layout the icons stand in while they make room for a drag (`DropGap`).
    pub(super) fn gap_layout(&self, width_dip: f32) -> Option<ItemLayout> {
        self.gap
            .as_ref()
            .map(|g| self.layout_of(width_dip, g.cells(self.items.len())))
    }

    /// Where icon `i` stands when no motion carries it: its cell `c`, or the cell it holds in
    /// `preview` (`gap_layout`) while the icons make room for a drag.
    pub(super) fn rest_origin(
        &self,
        i: usize,
        c: &CellRect,
        preview: Option<&ItemLayout>,
    ) -> (f32, f32) {
        match (&self.gap, preview) {
            (Some(g), Some(p)) => {
                let pc = p.cell(g.cell_of(i));
                (pc.x, pc.y)
            }
            _ => (c.x, c.y),
        }
    }

    /// Is icon `i` one of the dragged icons, shown faint in the room made for it?
    pub(super) fn in_gap(&self, i: usize) -> bool {
        self.gap
            .as_ref()
            .is_some_and(|g| g.own.binary_search(&i).is_ok())
    }

    /// Ends the layout motion at once: the geometry it was computed for (cell size, layout,
    /// width, DPI) is gone, so old origins would glide to the wrong places.
    pub(super) fn snap_item_motion(&mut self) {
        self.item_motion.clear();
        self.leaving.clear();
    }

    pub(super) fn backdrop_mode(&self) -> BackdropMode {
        self.backdrop_override
            .unwrap_or_else(|| self.behavior.backdrop.get())
    }

    /// Zero when animations are off (client tweens then snap; the begin delays still apply,
    /// they are behaviour rather than motion).
    pub(super) fn anim_dur(&self, dur: Duration) -> Duration {
        if self.motion.enabled() {
            dur
        } else {
            Duration::ZERO
        }
    }

    /// A roll is seen on its way: not with 展开动画快慢 at 瞬间, which switches Windows' animations
    /// off for the roll alone.
    pub(super) fn roll_animates(&self) -> bool {
        self.motion.enabled()
            && self.behavior.roll_speed.get() != pecofence_core::RollSpeed::Instant
    }

    /// 像桌面一样排列: drawn like the Windows desktop (no title row, plate, rim or edges).
    pub(super) fn bare(&self) -> bool {
        self.desktop.is_some()
    }

    /// 便签与待办: the line of the to-do whose check box (with a little slack) is at client
    /// point (`x`, `y`).
    pub(super) fn note_box_at(&self, x: i32, y: i32) -> Option<usize> {
        if self.note.is_none()
            || self.rolled_up
            || (y < self.content_y || self.in_row_below(y))
            || x < self.content_x
        {
            return None;
        }
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        const SLACK: f32 = 4.0;
        self.note_boxes
            .iter()
            .find(|(_, r)| {
                cx >= r[0] - SLACK && cx < r[2] + SLACK && cy >= r[1] - SLACK && cy < r[3] + SLACK
            })
            .map(|&(line, _)| line)
    }

    /// 便签与待办: a press at client point (`x`, `y`) in a note's text opens the editor with
    /// the caret where the press was: the command that does it, which the caller sends at
    /// once or, for a press on a to-do, on the release (`begin_todo_press`). None when this
    /// window shows no note, the point is not in its content, or a check box is there
    /// (`press_tool_at` takes that press).
    pub(super) fn note_press(&self, x: i32, y: i32) -> Option<Command> {
        if self.note.is_none()
            || self.rolled_up
            || (y < self.content_y || self.in_row_below(y))
            || x < self.content_x
        {
            return None;
        }
        // A check box ticks, a web address opens (the second click of a double-click on one
        // does nothing more).
        if self.note_box_at(x, y).is_some() || self.note_link_at(x, y).is_some() {
            return None;
        }
        Some(Command::EditNote {
            fence: self.active,
            caret: self.note_offset_at(x, y),
        })
    }

    /// 便签与待办: the web address (its line and start) at client point (`x`, `y`) of a note
    /// that is not being edited.
    pub(super) fn note_link_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if self.note.is_none()
            || self.note_edit.is_some()
            || self.rolled_up
            || (y < self.content_y || self.in_row_below(y))
            || x < self.content_x
            || self.scrollbar_hit(x, y).is_some()
        {
            return None;
        }
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        self.note_links
            .iter()
            .find(|(_, _, r)| cx >= r[0] && cx < r[2] && cy >= r[1] && cy < r[3])
            .map(|&(line, start, _)| (line, start))
    }

    /// 脚本栅栏: the row and cell a click at client point (`x`, `y`) goes to. In a container
    /// that is the first row from the one under the pointer upward that takes a click (a text
    /// box, a row with an id); it also wears the hover and the pressed plate.
    pub(super) fn script_row_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let (row, cell) = self.script_node_at(x, y)?;
        let rows = &self.script.as_ref()?.rows;
        // A cell that takes a click is it (also in a row of a container), and so is a piece of
        // a text.
        let cells = &rows.get(row)?.cells;
        if cells.get(cell).is_some_and(|c| c.clickable) || cell > cells.len() {
            return Some((row, cell));
        }
        match super::row_up(rows, row, |r| r.clickable || r.drag.is_some()) {
            Some(up) if up != row => Some((up, 0)),
            _ => Some((row, cell)),
        }
    }

    /// 脚本栅栏: the pointer at client (`x`, `y`) drags row `row` among its siblings: the gap it
    /// would go to shows as a line (none outside the fence's content, where a release moves
    /// nothing), and near an edge of the scrolling part the rows move by a line.
    pub(super) fn reorder_moved(&mut self, row: usize, x: i32, y: i32) {
        let scale = self.scale();
        let (w, h) = self.content_size_px();
        let (px, py) = (x - self.content_x, y - self.content_y);
        let inside = px >= 0 && py >= 0 && px < w && py < h;
        let cy = py as f32 / scale;
        let area = |i: usize| {
            let cells = self.script.as_ref()?.rows.get(i)?.cells.len();
            self.script_area(i, cells).map(|r| (r[1], r[3]))
        };
        let rows = self.script.as_ref().map_or(&[][..], |s| &s.rows[..]);
        let gap = (inside.then(|| super::reorder_gap(rows, area, row, cy))).flatten();
        let band = (
            self.script_scroll.band_top,
            self.script_scroll.band_top + self.script_scroll.band_h,
        );
        let turn = match cy {
            _ if !inside => 0.0,
            y if y < band.0 + 16.0 => -1.0,
            y if y > band.1 - 16.0 => 1.0,
            _ => 0.0,
        };
        let Some((shown, scrolled)) = self.reorder.as_mut() else {
            return;
        };
        let changed = std::mem::replace(shown, gap) != gap;
        if changed {
            tracing::debug!(fence = %self.active, row, cy, ?gap, "plugin row dragged among its siblings: its gap");
        }
        if turn != 0.0 && scrolled.elapsed() >= std::time::Duration::from_millis(150) {
            *scrolled = Instant::now();
            let to = self.scroll_target() + turn * self.scroll_dims().row_step;
            self.scroll_to_by_wheel(
                self.tool_line_snap(to),
                std::time::Duration::from_millis(150),
            );
        }
        if changed {
            let _ = self.redraw_content();
        }
    }

    /// 脚本栅栏: what stands at `row`, `cell` of the view shown, as a target that a later view is
    /// asked for.
    pub(super) fn script_target(&self, row: usize, cell: usize) -> super::ScriptTarget {
        let shown = self.script.as_ref();
        let (run, rows) = shown.map_or((0, &[][..]), |s| (s.run, &s.rows[..]));
        super::script_target(run, rows, row, cell)
    }

    /// 脚本栅栏: where target `t` stands in the view shown now (its row and cell), None when it
    /// is gone.
    pub(super) fn script_resolve(&self, t: &super::ScriptTarget) -> Option<(usize, usize)> {
        let s = self.script.as_ref()?;
        super::resolve_target(s.run, &s.rows, t)
    }

    /// 脚本栅栏: the row and cell whose own area holds client point (`x`, `y`): the one painted
    /// last there.
    pub(super) fn script_node_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if self.script.is_none()
            || self.rolled_up
            || (y < self.content_y || self.in_row_below(y))
            || x < self.content_x
        {
            return None;
        }
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        let at = self.script_painted.at(cx, cy)?;
        Some(self.script_pair(&self.script_painted.items[at]))
    }

    /// 脚本栅栏: the row and cell a painted record stands for. A row behind its cells counts as
    /// the cell after its last one (a plain row as cell 0), a piece of its text that takes a
    /// click as one after that.
    pub(super) fn script_pair(&self, p: &pecofence_render::Painted) -> (usize, usize) {
        let rows = self.script.as_ref().map(|s| &s.rows);
        let cells = rows.and_then(|r| r.get(p.row)).map_or(0, |r| r.cells.len());
        match p.part {
            pecofence_render::Part::Cell(c) => (p.row, c),
            pecofence_render::Part::Row => (p.row, cells),
            pecofence_render::Part::Piece(piece) => (p.row, cells + 1 + piece),
            // A step of the row's drawing stands after the pieces.
            pecofence_render::Part::Shape(step) => {
                let pieces = rows.and_then(|r| r.get(p.row)).map_or(0, |r| r.spans.len());
                (p.row, cells + 1 + pieces + step)
            }
        }
    }

    /// The innermost region that scrolls by itself under client point (`x`, `y`), with the
    /// point in content DIPs and whether it is on the region's sideways thumb; `thumb`: only
    /// when the point is on one of its thumbs (a little wider than drawn). A region in a region
    /// is under the point where the outer one shows it.
    pub(super) fn region_at(&self, x: i32, y: i32, thumb: bool) -> Option<(usize, f32, f32, bool)> {
        if self.script.is_none() || self.rolled_up {
            return None;
        }
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        let regions = &self.script_regions;
        let inside = |r: &pecofence_render::Rect| {
            cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom
        };
        let shows = |at: usize| {
            let up = |at: &usize| regions.get(*at).and_then(|r| r.parent);
            std::iter::successors(Some(at), up).all(|at| inside(&regions[at].view))
        };
        let near = |t: Option<pecofence_render::Rect>, across: bool| {
            t.is_some_and(|t| match across {
                true => cx >= t.left && cx < t.right && cy >= t.top - 6.0 && cy < t.bottom + 3.0,
                false => cx >= t.left - 6.0 && cx < t.right + 3.0 && cy >= t.top && cy < t.bottom,
            })
        };
        let at = (0..regions.len()).rev().find(|at| {
            let r = &regions[*at];
            shows(*at) && (!thumb || near(r.thumb, false) || near(r.thumb_x, true))
        })?;
        Some((at, cx, cy, near(regions[at].thumb_x, true)))
    }

    /// Moves the content of the region drawn at `at` to `offset` (held to what there is)
    /// sideways (`axis` 0) or up and down (1) and draws the fence again; false when it stands
    /// there already. The popup over a text box that stands in the region closes with its
    /// text: the box moves away under it. (A box typed in on the fence goes with its row.)
    pub(super) fn region_scroll_to(&mut self, at: usize, axis: usize, offset: f32) -> bool {
        let Some(r) = self.script_regions.get(at).copied() else {
            return false;
        };
        let mut to = r.offset;
        to[axis] = offset.clamp(0.0, r.max[axis]);
        if (to[axis] - r.offset[axis]).abs() < 0.5 {
            return false;
        }
        let rows = self.script.as_ref().map_or(&[][..], |s| &s.rows[..]);
        let Some(key) = rows.get(r.row).map(|row| super::region_key(row, r.row)) else {
            return false;
        };
        let inside = |row: usize| {
            let up = |i: &usize| rows.get(*i).and_then(|r| r.parent).filter(|p| p < i);
            std::iter::successors(Some(row), up).any(|p| p == r.row)
        };
        if let Some((row, _, _)) = self.line_opened.filter(|l| inside(l.0)) {
            self.line_opened = None;
            self.queue.push(Command::PluginLineMoved {
                fence: self.active,
                row,
            });
        }
        self.region_scroll.retain(|k| k.0 != key);
        self.region_scroll.push((key, to, to[1] >= r.max[1] - 0.5));
        tracing::debug!(fence = %self.active, row = r.row, axis, to = to[axis], max = r.max[axis], "plugin region scrolled");
        let _ = self.redraw_content();
        true
    }

    /// The wheel over the regions under client point (`x`, `y`): the innermost one that can
    /// still move that way takes it, `notches` of three lines down or (`sideways`) to the
    /// right; at its end the wheel is the next one's outward. False when none moved.
    pub(super) fn region_wheel(&mut self, x: i32, y: i32, sideways: bool, notches: f32) -> bool {
        let step = 3.0 * self.script_scroll.row_step.max(16.0);
        let axis = usize::from(!sideways);
        let mut at = self.region_at(x, y, false).map(|r| r.0);
        while let Some(i) = at {
            let r = self.script_regions[i];
            if self.region_scroll_to(i, axis, r.offset[axis] + notches * step) {
                return true;
            }
            at = r.parent;
        }
        false
    }

    /// The held thumb of the region of row `row`, taken `grab` DIPs under its top (or right
    /// of its left edge: `sideways`), follows the pointer at client (`x`, `y`): the region's
    /// content goes where the thumb stands for.
    pub(super) fn region_drag_to(&mut self, row: usize, grab: f32, sideways: bool, x: i32, y: i32) {
        let Some(at) = self.script_regions.iter().position(|r| r.row == row) else {
            self.region_drag = None;
            return;
        };
        let r = self.script_regions[at];
        let scale = self.scale();
        let (thumb, pointer, from, room, axis) = match sideways {
            true => {
                let cx = (x - self.content_x) as f32 / scale;
                (r.thumb_x, cx, r.view.left, r.view.width(), 0)
            }
            false => {
                let cy = (y - self.content_y) as f32 / scale;
                (r.thumb, cy, r.view.top, r.view.height(), 1)
            }
        };
        let Some(thumb) = thumb else {
            return;
        };
        let length = if sideways {
            thumb.width()
        } else {
            thumb.height()
        };
        let way = (room - length).max(1.0);
        self.region_scroll_to(at, axis, (pointer - grab - from) / way * r.max[axis]);
    }

    /// A plugin fence: what its plugin hears of a press (`up`: of the release after one) on
    /// target `t`, with the pointer at client (`x`, `y`): where that is from the target's top
    /// left, in DIPs, and the modifier keys held. None for a script fence, and for a target
    /// that the view shown now does not have.
    pub(super) fn plugin_pointer(
        &self,
        t: super::ScriptTarget,
        up: bool,
        (x, y): (i32, i32),
    ) -> Option<Command> {
        use pecofence_platform::msg::{VK_CONTROL, VK_MENU, VK_SHIFT};
        let at = self.script_resolve(&t)?;
        (self.script.as_ref()?.rows.get(at.0)).filter(|r| r.plugin)?;
        let records = &self.script_painted.items;
        let own = records.iter().find(|p| self.script_pair(p) == at)?.rect;
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale - own.left;
        let cy = (y - self.content_y) as f32 / scale - own.top;
        Some(Command::PluginPointer {
            fence: self.active,
            target: t,
            up,
            at: (cx, cy),
            keys: [VK_CONTROL, VK_SHIFT, VK_MENU].map(window::key_down),
        })
    }

    /// 脚本栅栏: the part of the area of row `row`, cell `cell` that shows (content DIPs).
    pub(super) fn script_area(&self, row: usize, cell: usize) -> Option<[f32; 4]> {
        let records = &self.script_painted;
        let at = (records.items.iter()).position(|p| self.script_pair(p) == (row, cell))?;
        let r = records.shown(at)?;
        Some([r.left, r.top, r.right, r.bottom])
    }

    /// 脚本栅栏: the areas that take the pointer as the debug dump lists them (the row, the
    /// cell, the part that shows): the rows in their order, a row's cells before the row
    /// itself, a container's rows from the one painted last to the first.
    pub(super) fn script_areas(&self) -> Vec<(usize, usize, [f32; 4])> {
        let rows = self.script.as_ref().map_or(&[][..], |s| &s.rows[..]);
        let top = |mut i: usize| {
            while let Some(p) = rows.get(i).and_then(|r| r.parent).filter(|p| *p < i) {
                i = p;
            }
            i
        };
        let records = &self.script_painted;
        let mut out: Vec<(usize, usize, [f32; 4])> = Vec::new();
        // Where the areas of the top-level row being listed start.
        let mut group: Option<(usize, usize)> = None;
        let close = |group: Option<(usize, usize)>, out: &mut Vec<(usize, usize, [f32; 4])>| {
            let Some((row, from)) = group.filter(|g| g.1 < out.len()) else {
                return;
            };
            let cells = rows.get(row).map_or(0, |r| r.cells.len());
            if rows.get(row).is_some_and(|r| r.container) {
                out[from..].reverse();
            } else if cells > 0 && out[from].1 == cells {
                out[from..].rotate_left(1);
            }
        };
        for (i, p) in records.items.iter().enumerate() {
            let row = top(p.row);
            if group.map(|g| g.0) != Some(row) {
                close(group, &mut out);
                group = Some((row, out.len()));
            }
            if let Some(r) = records.shown(i) {
                let (row, cell) = self.script_pair(p);
                out.push((row, cell, [r.left, r.top, r.right, r.bottom]));
            }
        }
        close(group, &mut out);
        out
    }

    /// A plugin fence's pointer went from row `old` to row `new` (row, cell): what the App
    /// hears, when one of the two rows tells its plugin (`hover: "event"`).
    pub(super) fn plugin_hover_moved(
        &self,
        old: Option<(usize, usize)>,
        new: Option<(usize, usize)>,
    ) -> Option<Command> {
        let rows = &self.script.as_ref()?.rows;
        // The row that tells: the one under the pointer, or the first container upward.
        let telling = |at: Option<(usize, usize)>| {
            let event = |r: &super::ScriptRowView| r.hover.as_ref().is_some_and(|h| h.event);
            at.and_then(|h| super::row_up(rows, h.0, event))
        };
        let (old, row) = (telling(old), telling(new));
        (old != row).then_some(Command::PluginHover {
            fence: self.active,
            // The row itself stands after its last cell.
            row: row.map(|i| self.script_target(i, rows[i].cells.len())),
        })
    }

    /// The window is about to show another fence (`set_tabs`): what the pointer and the keys
    /// hold on the tool of the fence shown ends, while `active` still names that fence. Its
    /// plugin hears that the pointer left its row and that a press on a row of its is
    /// cancelled. A held slider, region thumb, dragged row or to-do is let go where it stood,
    /// and the picture of an open note editor goes with its tab (the app saves the text by the
    /// note's own id). The heights a plugin asked for its own window (`fit_first_rows`,
    /// `grow_to_rows`) are not carried to another tab. Nothing is drawn here: the content of
    /// the new tab follows.
    pub(super) fn end_tool_inputs(&mut self) {
        let node = self.script_node.take();
        let hover_end = self.plugin_hover_moved(node, None);
        let press = matches!(self.pressed, Some(PressTarget::ScriptRow(_)));
        let held = self.slider_drag.is_some()
            || self.region_drag.is_some()
            || self.reorder.is_some()
            || self.todo_drag.is_some()
            || self.note_drag;
        let editor = self.note_edit.is_some();
        if hover_end.is_some() || press || held || editor {
            tracing::info!(
                fence = %self.active,
                hover = hover_end.is_some(),
                press,
                held,
                editor,
                "the window shows another fence: what was held on this fence's tool ends (hover: its plugin is told that the pointer left the row; press: that the press on its row is cancelled; held: a slider, a region's thumb, a dragged row or to-do, a selection in the note; editor: the note's editor was still drawn)"
            );
        }
        if let Some(cmd) = hover_end {
            self.queue.push(cmd);
        }
        if press {
            self.queue
                .push(Command::ScriptPressCancelled { fence: self.active });
        }
        if matches!(
            self.pressed,
            Some(PressTarget::ScriptRow(_) | PressTarget::NoteBox(_) | PressTarget::NoteLink(..))
        ) {
            self.pressed = None;
            self.press_inside = false;
        }
        self.script_hover = None;
        self.slider_drag = None;
        self.region_drag = None;
        self.region_scroll.clear();
        self.reorder = None;
        self.line_opened = None;
        self.wheel_plugin_accum = (None, 0);
        self.todo_drag = None;
        self.note_slide.clear();
        self.note_lift = None;
        self.note_drag = false;
        if self.note_edit.take().is_some() {
            // A hover expansion that the editor held open counts down again.
            self.resume_peek_close();
        }
        self.fit_first_rows = false;
        self.grow_to_rows = None;
    }

    /// The plugin row or cell at client (x, y) whose wheel is the plugin's (`wheel: true`).
    pub(super) fn plugin_wheel_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let (row, cell) = self.script_node_at(x, y)?;
        let rows = &self.script.as_ref()?.rows;
        let from = match rows.get(row)?.cells.get(cell) {
            Some(c) if c.wheel => return Some((row, cell)),
            // Over a cell that does not take it, its row does not either (as at top level); a
            // container above it may.
            Some(_) => rows[row].parent.filter(|p| *p < row)?,
            None => row,
        };
        // The row itself, else the first container upward that takes the wheel.
        let up = super::row_up(rows, from, |r| r.wheel)?;
        Some((up, rows[up].cells.len()))
    }

    /// 脚本栅栏: where client x `x` is on a slider drawn in `rect` (content DIPs), 0 to 1.
    pub(super) fn slider_fraction(&self, rect: [f32; 4], x: i32) -> f32 {
        let inset = pecofence_render::fence_chrome::SCRIPT_SLIDER_INSET;
        let cx = (x - self.content_x) as f32 / self.scale();
        ((cx - rect[0] - inset) / (rect[2] - rect[0] - 2.0 * inset).max(1.0)).clamp(0.0, 1.0)
    }

    /// 脚本栅栏: row `row` is a row of cells (a `::` line).
    pub(super) fn script_row_has_cells(&self, row: usize) -> bool {
        self.script
            .as_ref()
            .and_then(|s| s.rows.get(row))
            .is_some_and(|r| !r.cells.is_empty())
    }

    /// 脚本栅栏: a press on a slider of a row of cells hands its position to the script at once
    /// and starts a drag (the caller captures the mouse). Rows and buttons act on the release
    /// instead (`press_tool_at`).
    pub(super) fn script_slider_press(&mut self, x: i32, y: i32) -> Option<Command> {
        let (row, cell) = self.script_row_at(x, y)?;
        let slider = (self.script.as_ref()?.rows.get(row)?.cells.get(cell))
            .filter(|c| c.slider.is_some())?;
        // A plugin's `range` input hears `input` from the press on and `change` at the release;
        // a slider cell hears `change` all along, and none for a press that does not move.
        let range = matches!(slider.control, Some(super::Control::Range { .. }));
        let rect = self.script_area(row, cell)?;
        let fraction = self.slider_fraction(rect, x);
        let target = self.script_target(row, cell);
        self.slider_drag = Some(SliderDrag {
            target,
            rect,
            last: Instant::now(),
            moved: range,
        });
        Some(Command::ScriptRowClicked {
            fence: self.active,
            target,
            fraction: Some(fraction),
            dragging: range,
            double: false,
        })
    }

    /// Row `row` is a light plugin's and the plugin has no handler for `dblclick`: a second
    /// press within the double-click time is a press as the first (pressed look, the click at
    /// the release), on a plain row, a to-do, a piece, a drawn shape and a cell alike. A
    /// counter's "+1" pressed twice quickly counts two.
    pub(super) fn second_press_is_a_press(&self, row: usize) -> bool {
        let Some(script) = self.script.as_ref() else {
            return false;
        };
        !script.dblclick && script.rows.get(row).is_some_and(|r| r.plugin)
    }

    /// 脚本栅栏: the second click of a double-click at client point (`x`, `y`) on a row or cell
    /// with a `dblaction=`: the command that sends it. None on a row of a plugin without a
    /// handler for `dblclick` (`second_press_is_a_press`).
    pub(super) fn script_double_click(&self, x: i32, y: i32) -> Option<Command> {
        let (row, cell) = self.script_row_at(x, y)?;
        if self.second_press_is_a_press(row) {
            return None;
        }
        let view = self.script.as_ref()?.rows.get(row)?;
        let dbl = match view.cells.get(cell) {
            Some(c) => c.dbl,
            None => view.dbl,
        };
        dbl.then_some(Command::ScriptRowClicked {
            fence: self.active,
            target: self.script_target(row, cell),
            fraction: None,
            dragging: false,
            double: true,
        })
    }

    /// 脚本栅栏: the pointer moved to client x `x` while a slider is held: the command that
    /// tells the script, at most every 80 ms.
    pub(super) fn slider_drag_move(&mut self, x: i32) -> Option<Command> {
        let (target, rect) = {
            let sd = self.slider_drag.as_mut()?;
            sd.moved = true;
            if sd.last.elapsed() < std::time::Duration::from_millis(80) {
                return None;
            }
            sd.last = Instant::now();
            (sd.target, sd.rect)
        };
        Some(Command::ScriptRowClicked {
            fence: self.active,
            target,
            fraction: Some(self.slider_fraction(rect, x)),
            dragging: true,
            double: false,
        })
    }

    /// 脚本栅栏: the slider is let go at client x `x`: its last position, when the pointer
    /// moved at all since the press.
    pub(super) fn slider_drag_end(&mut self, x: i32) -> Option<Command> {
        let sd = self.slider_drag.take()?;
        sd.moved.then(|| Command::ScriptRowClicked {
            fence: self.active,
            target: sd.target,
            fraction: Some(self.slider_fraction(sd.rect, x)),
            dragging: false,
            double: false,
        })
    }

    /// The empty state's action row as drawn now: only under the text the app set (a drag
    /// over the fence says 「松开即可放入」 alone).
    pub(super) fn empty_action_draw(&self) -> Option<EmptyAction<'static>> {
        let label = self.empty_action?;
        (self.items.is_empty() && !self.drop_hover && self.empty_override.is_some()).then_some(
            EmptyAction {
                label,
                hover: self.empty_action_hover,
            },
        )
    }

    /// The empty state's action row is under the client point.
    pub(super) fn empty_action_at(&self, x: i32, y: i32) -> bool {
        let Some(action) = self.empty_action_draw() else {
            return false;
        };
        if self.rolled_up || x < self.content_x || (y < self.content_y || self.in_row_below(y)) {
            return false;
        }
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        let (w, h) = self.content_size_px();
        let header_h = self.row_metrics().map_or(0.0, |m| m.header_h);
        self.chrome
            .empty_action_rect(
                self.empty_text(),
                action.label,
                w as f32 / scale,
                h as f32 / scale,
                header_h,
            )
            .is_some_and(|r| cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom)
    }

    /// A press on the empty state's action row: the app does what the row says.
    pub(super) fn empty_action_press(&self, x: i32, y: i32) -> Option<Command> {
        self.empty_action_at(x, y)
            .then_some(Command::EmptyActionClicked { fence: self.active })
    }

    /// The icons of 「桌面」 that found no cell on the screen (`arrange_desktop` put them in the
    /// columns past the work area's right edge, where nobody sees them).
    pub(super) fn left_out_items(&self) -> Vec<ItemId> {
        let Some(area) = self.desktop.as_ref().filter(|_| self.bare()) else {
            return Vec::new();
        };
        let fit = (area.work.right - area.work.left) as f32 / self.scale();
        self.items
            .iter()
            .zip(&self.desktop_slots)
            .filter(|(_, c)| c.x + c.w > fit + 0.5)
            .map(|(it, _)| it.id)
            .collect()
    }

    /// Where the cells of 「桌面」 that are on the screen end (content DIPs): a cell that reaches
    /// past it is one of the columns past the work area's right edge, and its icon is left
    /// out (not drawn, counted by the "+N" mark). Infinite for every other fence.
    pub(super) fn desktop_fit_dip(&self) -> f32 {
        match self.desktop.as_ref().filter(|_| self.bare()) {
            Some(area) => (area.work.right - area.work.left) as f32 / self.scale(),
            None => f32::INFINITY,
        }
    }

    /// 「桌面」's "+N" mark while N icons are left out: its text and where it is, at the
    /// bottom right corner of the window (content DIPs).
    pub(super) fn spill_mark(&self) -> Option<(String, pecofence_render::Rect)> {
        let n = self.left_out_items().len();
        if n == 0 {
            return None;
        }
        let text = format!("+{n}");
        let (w, h) = self.chrome.corner_mark_size(&text);
        // With icons left out the window reaches to the work area's corner (`arrange_desktop`).
        let scale = self.scale();
        let work = &self.desktop.as_ref()?.work;
        let right = (work.right - work.left) as f32 / scale - SPILL_MARK_INSET;
        let bottom = (work.bottom - work.top) as f32 / scale - SPILL_MARK_INSET;
        Some((
            text,
            pecofence_render::Rect::new(right - w, bottom - h, right, bottom),
        ))
    }

    /// The "+N" mark is under the client point.
    pub(super) fn spill_mark_at(&self, x: i32, y: i32) -> bool {
        let Some((_, r)) = self.spill_mark() else {
            return false;
        };
        let scale = self.scale();
        let cx = (x - self.content_x) as f32 / scale;
        let cy = (y - self.content_y) as f32 / scale;
        cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom
    }

    /// A press on the "+N" mark: the app puts the icons that are left out into a new fence.
    pub(super) fn spill_mark_press(&self, x: i32, y: i32) -> Option<Command> {
        self.spill_mark_at(x, y)
            .then(|| Command::DesktopSpillClicked {
                items: self.left_out_items(),
            })
    }

    /// The pointer moved to the client point (None: it left the window): the "+N" mark
    /// lights up under it. True when that changed, and the content needs a redraw.
    pub(super) fn hover_spill_mark(&mut self, at: Option<(i32, i32)>) -> bool {
        let over = at.is_some_and(|(x, y)| self.spill_mark_at(x, y));
        std::mem::replace(&mut self.spill_hover, over) != over
    }

    /// The pointer moved to the client point (None: it left the window): the action row
    /// lights up under it. True when that changed, and the content needs a redraw.
    pub(super) fn hover_empty_action(&mut self, at: Option<(i32, i32)>) -> bool {
        let over = at.is_some_and(|(x, y)| self.empty_action_at(x, y));
        std::mem::replace(&mut self.empty_action_hover, over) != over
    }

    /// The fence shown is a tool (小工具) in place of items: it takes no drops and no marquee,
    /// and counts no items. Its window can be merged with others like any fence's.
    pub(super) fn shows_tool(&self) -> bool {
        self.note.is_some() || self.clock.is_some() || self.script.is_some() || self.web.is_some()
    }

    /// 自动高度 acts now: the window follows the height of its icons. While the fence shown is
    /// a tool it keeps the height it has (a tool has no rows of icons to fit).
    pub(super) fn follows_grid(&self) -> bool {
        self.auto_height && !self.shows_tool()
    }

    /// What the title row shows in place of the fence's name once the fence is rolled up
    /// (feedback #175): 时钟与日期's time, hours and minutes in Windows' region format (12 or 24
    /// hours), or a light plugin's `view.caption` (the 时钟 plugin's time). None for any other
    /// fence, or when Windows gives no time. None too in a window with more than one tab: its
    /// title row is the strip, and each pill keeps its fence's name. Asked rolled or not: the
    /// compact rolled width measures it before a roll-up starts.
    pub(super) fn caption_when_rolled(&self) -> Option<String> {
        if self.tabs.len() > 1 || self.dock.is_some() {
            return None;
        }
        let time = (self.clock)
            .is_some()
            .then(|| pecofence_platform::fileinfo::clock_texts(false).0);
        rolled_caption_of(
            time,
            self.script.as_ref().and_then(|s| s.caption.as_deref()),
        )
    }

    /// [`Self::caption_when_rolled`] while the fence is rolled (or rolling) up: the title row's
    /// text in place of the name.
    pub(super) fn rolled_caption(&self) -> Option<String> {
        self.roll_target()
            .then(|| self.caption_when_rolled())
            .flatten()
    }

    /// The rolled title shows 「N 项」 before the chevron: not for a tool (no items), a smart
    /// fence (its capsule counts) or a filter tag (it carries the count), and beside a tab
    /// strip only where every tab fits before it (`tabs_leave_count_room`).
    pub(super) fn shows_rolled_count(&self) -> bool {
        !self.shows_tool()
            && self.dock.is_none()
            && self.title_count.is_none()
            && self.filter_tag.is_none()
            && self.tabs_leave_count_room()
    }

    /// 「12 项」: the count a rolled fence shows before its chevron, in the interface language.
    pub(super) fn rolled_count_caption(&self) -> String {
        pecofence_core::i18n::format("{0} 项", &[self.items.len().to_string()])
    }

    /// The room that count takes in the title row, as drawn (its text is measured: a count in
    /// words is wider than 「12 项」).
    pub(super) fn rolled_count_room(&self) -> f32 {
        self.chrome.rolled_count_room(&self.rolled_count_caption())
    }

    /// Nothing can be dropped here: a tool fence, or a smart fence (it shows a search).
    pub(super) fn takes_no_drops(&self) -> bool {
        self.shows_tool() || self.refuses_drops
    }

    /// Arms TIMER_CLOCK for just after the next minute (or second) boundary, or stops it when
    /// the window shows no clock. Rolled up, the clock shows hours and minutes in its title row
    /// and ticks each minute.
    pub(super) fn arm_clock(&self) {
        match self.clock {
            Some(seconds) => {
                let seconds = seconds && !self.roll_target();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                let period_ms: u128 = if seconds { 1000 } else { 60_000 };
                let wait = period_ms - now.as_millis() % period_ms + 20;
                window::set_timer(self.hwnd, TIMER_CLOCK, wait as u32);
            }
            None => window::kill_timer(self.hwnd, TIMER_CLOCK),
        }
    }

    pub(super) fn title_h_px(&self) -> i32 {
        if self.bare() {
            return 0;
        }
        (self.theme.title_height * self.scale()).round() as i32
    }

    /// Size of the content surface. Equal to the window minus the title bar after every
    /// `layout_panels`; during a height animation it stays at the expanded size (hit-testing,
    /// scrolling and redraws keep addressing the frozen surface).
    pub(super) fn content_size_px(&self) -> (i32, i32) {
        self.content_panel.size_px()
    }
}

/// A script fence's slider held down: where it is drawn (content DIPs), when the script was last
/// told its position and whether the pointer moved since the press.
pub(super) struct SliderDrag {
    pub(super) target: super::ScriptTarget,
    pub(super) rect: [f32; 4],
    pub(super) last: Instant,
    pub(super) moved: bool,
}

/// The rolled title row's text in place of the name: a clock's time (`clock_time`, None for a
/// fence that is no clock; an empty time is none), else a plugin's `view.caption`.
pub(super) fn rolled_caption_of(
    clock_time: Option<String>,
    plugin: Option<&str>,
) -> Option<String> {
    match clock_time {
        Some(time) => (!time.is_empty()).then_some(time),
        None => plugin.map(str::to_string),
    }
}

/// What a fence keeps of its redraws that failed with an error that is no device loss: how
/// many, and which kinds the log already has. A kind is the part (the content, else the
/// chrome) with the error's code: a draw that fails once fails at every frame, so each kind
/// is written once per fence.
#[derive(Default)]
pub(super) struct RedrawFailures {
    pub(super) failed: u32,
    said: Vec<(bool, i32)>,
}

impl RedrawFailures {
    /// A redraw of the content (else of the chrome) failed with `code`. The failed redraws
    /// so far when this kind is the first of its kind here and a log line is due.
    pub(super) fn note(&mut self, content: bool, code: i32) -> Option<u32> {
        self.failed = self.failed.saturating_add(1);
        if self.said.contains(&(content, code)) {
            return None;
        }
        self.said.push((content, code));
        Some(self.failed)
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    #[test]
    fn icons_and_cells_of_a_room_match() {
        // Six icons, the second and the fifth dragged, two icons before the room.
        let g = DropGap {
            at: 3,
            room: 2,
            n: 2,
            own: vec![1, 4],
        };
        assert_eq!(g.cells(6), 6);
        let cells: Vec<usize> = (0..6).map(|i| g.cell_of(i)).collect();
        assert_eq!(cells, [0, 2, 1, 4, 3, 5]);
        let icons: Vec<Option<usize>> = (0..7).map(|c| g.item_at(c, 6)).collect();
        assert_eq!(
            icons,
            [Some(0), Some(2), None, None, Some(3), Some(5), None]
        );
        // Three icons of another fence, one icon before their room in a fence of four.
        let g = DropGap {
            at: 1,
            room: 1,
            n: 3,
            own: Vec::new(),
        };
        assert_eq!(g.cells(4), 7);
        let cells: Vec<usize> = (0..4).map(|i| g.cell_of(i)).collect();
        assert_eq!(cells, [0, 4, 5, 6]);
        let icons: Vec<Option<usize>> = (0..8).map(|c| g.item_at(c, 4)).collect();
        assert_eq!(
            icons,
            [Some(0), None, None, None, Some(1), Some(2), Some(3), None]
        );
        assert_eq!(nth_not_in(&[0, 1], 0), 2);
        assert_eq!(nth_not_in(&[3], 5), 6);
    }
}
