//! Fences selected together by drawing a rectangle on the empty desktop: every fence the
//! marquee touches is selected as it is drawn (Explorer's rubber band), Ctrl or Shift adds to
//! the selection, and a click on the desktop or on any fence ends it. Selected fences wear a
//! white ring, like the other drag feedback; a title drag of one of them moves them all
//! (`fence_window::group`). A marquee that touches no fence and selects no Windows icon still
//! offers a new fence or a folder fence there (two small buttons at its corner, see
//! `marquee_offer.rs`), unless 「在桌面空白处拖出矩形时显示「新建栅栏」按钮」 is off.

use super::*;
use crate::anchor::MarqueeEvent;

/// Smallest fence (DIPs) the buttons beside a drawn rectangle make: a title with two icons side
/// by side under it. A rectangle of 48 device pixels each way brought the buttons up, and the
/// fence made from it (64 x 50) held neither an icon nor its own name box.
const OFFER_MIN_W: f32 = 160.0;
const OFFER_MIN_H: f32 = 128.0;

/// `dip` in device pixels at `dpi`.
fn px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi.max(96) as f32 / 96.0).round() as i32
}

/// The fence that a rectangle drawn on the empty desktop offers (screen px): the rectangle
/// itself when the smallest fence fits in it; grown to that size when it is as long as the
/// smallest fence one way and at least half of it the other way (a row or a column of icons);
/// None for a smaller one, a drag by habit (100 x 100, say). From 0.5.2 to 0.5.5 the buttons
/// came only for a rectangle of the smallest fence's size, and nothing said so: someone who
/// drew the row of icons he wanted, a little under 128 DIPs high, got nothing (feedback #310:
/// 19 of 28 rectangles, "by luck").
/// It grows towards the corner where the button came up (`at_left`, `at_top`:
/// `marquee_offer::release_corner`), so the corner where the drag began stays, and is moved
/// back into `work`, its monitor's work area.
fn fence_rect_for(rect: RECT, at_left: bool, at_top: bool, dpi: u32, work: RECT) -> Option<RECT> {
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    let (min_w, min_h) = (px(OFFER_MIN_W, dpi), px(OFFER_MIN_H, dpi));
    let row = w >= min_w && 2 * h >= min_h;
    let column = h >= min_h && 2 * w >= min_w;
    if !row && !column {
        return None;
    }
    let (grow_w, grow_h) = ((min_w - w).max(0), (min_h - h).max(0));
    let mut r = rect;
    if at_left {
        r.left -= grow_w;
    } else {
        r.right += grow_w;
    }
    if at_top {
        r.top -= grow_h;
    } else {
        r.bottom += grow_h;
    }
    // Only what was added may leave the work area: a rectangle drawn across it stays as drawn.
    let dx = (work.left - r.left).max(0).min(grow_w) - (r.right - work.right).max(0).min(grow_w);
    let dy = (work.top - r.top).max(0).min(grow_h) - (r.bottom - work.bottom).max(0).min(grow_h);
    Some(RECT {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    })
}

/// What the events of one desktop rectangle cost the UI thread (`App::on_desktop_marquee`).
#[derive(Default)]
pub(super) struct MarqueeWork {
    reports: u32,
    press: Duration,
    moves: Duration,
    longest: Duration,
    /// Of `moves`: drawing the rectangle itself.
    band: Duration,
}

impl App {
    /// One event of a rectangle drawn on the desktop, and what it cost: the line at its end
    /// says how many reports the rectangle had and where their time went.
    pub(super) fn on_desktop_marquee(&mut self, event: MarqueeEvent) {
        let started = Instant::now();
        let (press, moved, end) = (
            matches!(event, MarqueeEvent::Pressed { .. }),
            matches!(event, MarqueeEvent::Moved(_)),
            matches!(
                event,
                MarqueeEvent::Released(_) | MarqueeEvent::Cancelled | MarqueeEvent::Escaped
            ),
        );
        if press {
            self.marquee_work = MarqueeWork::default();
        }
        self.desktop_marquee_event(event);
        let spent = started.elapsed();
        let w = &mut self.marquee_work;
        if press {
            w.press = spent;
        } else if moved {
            w.reports += 1;
            w.moves += spent;
            w.longest = w.longest.max(spent);
        } else if end && w.reports > 0 {
            let ms = |d: Duration| d.as_secs_f32() * 1000.0;
            tracing::debug!(
                reports = w.reports,
                press_ms = ms(w.press),
                moves_ms = ms(w.moves),
                longest_ms = ms(w.longest),
                band_ms = ms(w.band),
                end_ms = ms(spent),
                "desktop marquee cadence"
            );
            w.reports = 0;
        }
    }

    fn desktop_marquee_event(&mut self, event: MarqueeEvent) {
        match event {
            MarqueeEvent::Pressed { additive, invert } => {
                let kept = if additive {
                    self.ctx.behavior.selection.borrow().clone()
                } else {
                    // A click on the empty desktop also ends the icon selection in the fences.
                    self.end_item_selection(HWND(std::ptr::null_mut()));
                    Vec::new()
                };
                self.set_fence_selection(kept.clone());
                self.marquee_base = Some(kept);
                // A new rectangle: an answer still out belongs to the one before.
                self.offer_ask = None;
                for w in self.fences.values().filter(|w| w.is_desktop_arranged()) {
                    w.begin_desktop_band(additive, invert);
                }
                // The rectangle the 「＋ 新建栅栏」 buttons stand beside stays for now: the press
                // makes them leave, and it fades with them (`OfferEvent::Fading`). It went in
                // the frame of the press, and the buttons stood without it for their fade.
                self.marquee_band_drawn = false;
                if self.marquee_offer.is_none() {
                    self.hide_marquee_band();
                } else {
                    tracing::debug!(
                        "desktop press while the new-fence buttons show: their rectangle leaves with them"
                    );
                }
                self.marquee_draws_band = pecofence_platform::shell_icons::desktop_icons_hidden();
            }
            MarqueeEvent::Moved(rect) => {
                for w in self.fences.values().filter(|w| w.is_desktop_arranged()) {
                    w.band_desktop_items(rect);
                }
                let selection = self.marquee_selection(rect);
                self.set_fence_selection(selection);
                if self.marquee_draws_band {
                    self.marquee_band_drawn = true;
                    self.show_marquee_band(rect, crate::marquee_band::DRAWN);
                }
            }
            MarqueeEvent::Released(rect) => {
                // 像桌面一样排列: icons the rectangle selected count as touched (no new-fence
                // offer for them, as for selected Windows icons).
                let mut banded = false;
                // The loose area that takes the keyboard: 「桌面」 when icons of several
                // monitors are selected (its Ctrl+C and Delete are for all of them,
                // `with_loose_selection`).
                let inbox = self.state.inbox_id();
                let mut keys: Option<(bool, HWND)> = None;
                let mut selected = 0;
                for (id, w) in &self.fences {
                    if !w.is_desktop_arranged() {
                        continue;
                    }
                    banded |= w.band_desktop_items(rect);
                    let here = w.end_desktop_band();
                    selected += here;
                    if here > 0 && keys.is_none_or(|(is_inbox, _)| !is_inbox) {
                        keys = Some((Some(*id) == inbox, w.hwnd()));
                    }
                }
                if let Some((_, hwnd)) = keys {
                    // The press and the release went to Explorer's desktop, which kept the
                    // keyboard: Delete, F2, Enter or Ctrl+C did nothing to the icons
                    // (feedback #108). Their fence takes it, as a click on an icon does.
                    let foreground = window::claim_foreground(hwnd);
                    tracing::info!(
                        selected,
                        foreground,
                        "icons selected on the desktop; their fence takes the keyboard"
                    );
                }
                let touched = banded
                    || !self.fences_touching(rect).is_empty()
                    || self.locked_fence_under(rect);
                let selection = self.marquee_selection(rect);
                self.marquee_base = None;
                let count = selection.len();
                self.set_fence_selection(selection);
                if touched {
                    tracing::info!(count, "fences selected on the desktop");
                } else if let Some(fence) = self.room_for_a_fence(rect) {
                    if !self.state.config.settings.offer_new_fence {
                        tracing::info!("desktop marquee touched no fence; new fence offer is off");
                    } else if !self.ask_desktop_icons_selected(fence) {
                        self.offer_new_fence(fence);
                    }
                }
                // The rectangle stays, fainter, while the buttons are offered: it is what they
                // refer to, at the size the fence will have (a rectangle smaller than the
                // smallest fence has grown to it). It goes with them (`on_marquee_offer`).
                let offered = self.marquee_offer.as_ref().map(|(_, fence)| *fence);
                if let Some(fence) = offered
                    && self.marquee_draws_band
                {
                    self.show_marquee_band(fence, crate::marquee_band::OFFERED);
                } else if self.offer_ask.is_none() {
                    self.hide_marquee_band();
                }
                // (With the question to Explorer out, the rectangle stays as drawn until the
                // answer brings the buttons or takes it away: `on_desktop_icons_selected`.)
                let offered = offered.is_some();
                tracing::debug!(
                    offered,
                    band = self.marquee_draws_band,
                    "desktop marquee released: the rectangle stays with the offer"
                );
            }
            MarqueeEvent::Cancelled => {
                self.hide_marquee_band();
                self.marquee_base = None;
                for w in self.fences.values().filter(|w| w.is_desktop_arranged()) {
                    w.end_desktop_band();
                }
            }
            MarqueeEvent::Escaped => {
                self.hide_marquee_band();
                let kept = self.marquee_base.take().unwrap_or_default();
                let fences = kept.len();
                self.set_fence_selection(kept);
                let mut icons = 0;
                for w in self.fences.values().filter(|w| w.is_desktop_arranged()) {
                    // A rectangle that touches no icon leaves the ones kept at the press.
                    let nowhere = RECT {
                        left: i32::MIN,
                        top: i32::MIN,
                        right: i32::MIN,
                        bottom: i32::MIN,
                    };
                    w.band_desktop_items(nowhere);
                    icons += w.end_desktop_band();
                }
                tracing::info!(
                    fences,
                    icons,
                    "desktop marquee cancelled by Esc: the selection is as at the press"
                );
            }
            // As 「显示所有栅栏」 from the command line does in this mode: the icons go again and
            // every fence comes back (nothing happens when the mode ended meanwhile).
            MarqueeEvent::DoubleClickInWindowsDesktop => {
                self.set_windows_desktop(false, "double-click on the desktop");
            }
            MarqueeEvent::HiddenByDoubleClick => self.offer_hide_tip(),
            MarqueeEvent::FencesShown => self.hide_tip_leaves(),
            MarqueeEvent::MenuAt(pt) => {
                tracing::debug!(
                    ?pt,
                    "desktop menu opened there: the next new icons go under it"
                );
                self.desktop_menu_at = Some((Instant::now() + super::fences::MENU_PLACE_FOR, pt));
                self.name_after_menu = Some(Instant::now() + super::fences::MENU_PLACE_FOR);
                self.name_edit_waits = pecofence_platform::shell_icons::desktop_icons_hidden();
            }
        }
    }

    /// The fence a rectangle that touched nothing offers (`fence_rect_for`), with the reason in
    /// the log when it offers none: the buttons came or stayed away without a word, and a
    /// report could not say why (feedback #310).
    fn room_for_a_fence(&self, rect: RECT) -> Option<RECT> {
        // The monitor the fence will stand on: the one that holds the rectangle's centre
        // (`AppState::new_fence`). A row drawn across two monitors grew at the scale of the
        // one its top-left corner was on, and its fence came up on the other, lower than the
        // smallest fence there (224 px on a monitor at 200 %, where that is 256).
        let centre = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let monitor = monitors::query(monitors::monitor_from_point(centre.0, centre.1));
        let dpi = monitor.as_ref().map_or(monitors::system_dpi(), |m| m.dpi);
        let work = monitor.map_or(rect, |m| m.work_area);
        let (at_left, at_top) = crate::marquee_offer::release_corner(&rect, window::cursor_pos());
        let fence = fence_rect_for(rect, at_left, at_top, dpi, work);
        let grown = fence.is_some_and(|f| f != rect);
        // A rectangle that grew is shown where its fence will stand: the click snaps it as a
        // fence dragged there (`on_marquee_offer`), and one pushed back from a work-area edge
        // lay right at that edge, so its fence came up the snapping gap away from the pale
        // rectangle (14 px at 175 %). A rectangle that did not grow stays as it was drawn.
        let fence = fence.map(|f| match grown {
            true => crate::fence_window::snap_drawn_rect(&self.ctx.behavior, f),
            false => f,
        });
        // The part that was added must be empty desktop too.
        let in_the_way = grown
            && fence
                .is_some_and(|f| !self.fences_touching(f).is_empty() || self.locked_fence_under(f));
        // And no icon of 「桌面」 arranged like the desktop may stand there: the rectangle as
        // drawn touched none (it would have selected it), and the fence made over one sent
        // that icon to another cell.
        let icon_in_the_way = grown
            && !in_the_way
            && fence.is_some_and(|f| {
                self.fences
                    .values()
                    .any(|w| w.is_desktop_arranged() && w.desktop_icon_under(f))
            });
        tracing::info!(
            w = rect.right - rect.left,
            h = rect.bottom - rect.top,
            fence_w = px(OFFER_MIN_W, dpi),
            fence_h = px(OFFER_MIN_H, dpi),
            dpi,
            offers = fence.is_some() && !in_the_way && !icon_in_the_way,
            grown,
            fence_in_the_way = in_the_way,
            icon_in_the_way,
            fence = ?fence,
            "desktop rectangle touched nothing: the fence it offers (grown: to the smallest fence; fence_in_the_way: another fence stands where it would reach; icon_in_the_way: an icon of the desktop fence arranged like the desktop does; fence: where it will stand, snapped when grown)"
        );
        fence.filter(|_| !in_the_way && !icon_in_the_way)
    }

    /// A marquee on the empty desktop that touched nothing: two small buttons beside the
    /// corner where the pointer is now offer a fence or a folder fence there. They take neither the
    /// foreground nor the keyboard (the menu that came before took both, so Delete and a new
    /// drag did nothing until it was closed).
    pub(super) fn offer_new_fence(&mut self, rect: RECT) {
        self.marquee_offer = None;
        self.marquee_offer_leaving = None;
        match crate::marquee_offer::MarqueeOffer::show(&self.ctx, rect, window::cursor_pos()) {
            Ok(offer) => self.marquee_offer = Some((offer, rect)),
            Err(e) => tracing::warn!(error = %e, "marquee offer not shown"),
        }
    }

    /// The offer's buttons were clicked or went away (`Command::MarqueeOffer`).
    pub(super) fn on_marquee_offer(&mut self, event: crate::marquee_offer::OfferEvent) {
        use crate::marquee_offer::OfferEvent;
        // The buttons fade out by themselves: the rectangle they belong to fades with them
        // (it stood to the end of their fade and went in one frame), unless a new rectangle
        // is being drawn already.
        if let OfferEvent::Fading(opacity) = event {
            // The rectangle of the buttons that leave by themselves, or of the button just
            // clicked: it went in the frame of the click, while the buttons took 167 ms.
            let rect = match (&self.marquee_offer, &self.marquee_offer_leaving) {
                (Some((_, rect)), _) | (None, Some((_, rect))) => Some(*rect),
                (None, None) => None,
            };
            if (self.marquee_base.is_none() || !self.marquee_band_drawn)
                && self.marquee_draws_band
                && let Some(rect) = rect
            {
                if opacity == 0 {
                    self.hide_marquee_band();
                } else {
                    let strength =
                        (crate::marquee_band::OFFERED as u32 * opacity as u32 / 255) as u8;
                    self.show_marquee_band(rect, strength);
                }
            }
            return;
        }
        let Some((offer, rect)) = self.marquee_offer.take() else {
            return;
        };
        // After a click the buttons fade out by themselves while the fence fades in: they
        // stay alive until the next rectangle's buttons take their place (`offer_new_fence`).
        // The rectangle that stayed with the buttons goes with them, unless a new rectangle
        // is being drawn already (its band is on screen now). After a click it fades with the
        // buttons while the fence fades in or the folder picker opens (`OfferEvent::Fading`).
        if matches!(event, OfferEvent::Dismissed(_)) {
            if self.marquee_base.is_none() || !self.marquee_band_drawn {
                self.hide_marquee_band();
            }
        } else {
            self.marquee_offer_leaving = Some((offer, rect));
        }
        tracing::info!(?event, ?rect, "marquee offer answered");
        // Drawn beside another fence: the same gap as a fence dragged there.
        let rect = match event {
            OfferEvent::Dismissed(_) => rect,
            _ => crate::fence_window::snap_drawn_rect(&self.ctx.behavior, rect),
        };
        match event {
            OfferEvent::NewFence => self.create_fence_with_rename(rect),
            // The picker opens where the rectangle was.
            OfferEvent::ShowFolder => {
                self.pick_folder_then(rect.left, rect.top, move |app, folder| {
                    app.create_portal_in(folder, rect)
                })
            }
            OfferEvent::Dismissed(_) | OfferEvent::Fading(_) => {}
        }
    }

    /// The Windows icons show, so Explorer's own rectangle may have selected some of them:
    /// the drag was for those files then, and the new-fence offer stays out of the way of
    /// their menu. Explorer is asked on a thread (the question stood on this one for up to
    /// 200 ms while Explorer's desktop thread was busy), and the buttons for `fence` come when
    /// the answer is in (`on_desktop_icons_selected`). False when nothing is asked (the icons
    /// are hidden, or there is no desktop view): the buttons come now.
    fn ask_desktop_icons_selected(&mut self, fence: RECT) -> bool {
        self.offer_ask = None;
        if pecofence_platform::shell_icons::desktop_icons_hidden() {
            return false;
        }
        let def_view = self
            .anchor
            .borrow()
            .as_ref()
            .and_then(|a| a.host())
            .map(|h| h.def_view);
        let Some(def_view) = def_view else {
            return false;
        };
        self.offer_asks += 1;
        let asked = pecofence_platform::shell_icons::ask_desktop_selected_count(
            def_view,
            self.control.hwnd(),
            crate::commands::WM_APP_ICONS_SELECTED,
            self.offer_asks,
        );
        if asked {
            self.offer_ask = Some((self.offer_asks, fence));
        }
        asked
    }

    /// Explorer's answer to `ask_desktop_icons_selected` (`count` -1: none within 200 ms,
    /// which counts as no icon selected, as it did when this thread waited for it).
    pub(super) fn on_desktop_icons_selected(&mut self, ask: usize, count: isize) {
        let Some((_, fence)) = self.offer_ask.take_if(|(n, _)| *n == ask) else {
            tracing::debug!(
                ask,
                count,
                "an answer about selected icons for a rectangle that is gone"
            );
            return;
        };
        if count > 0 {
            tracing::info!(
                selected = count,
                "desktop marquee selected icons; no new fence offer"
            );
            self.hide_marquee_band();
            return;
        }
        tracing::info!(
            count,
            "desktop marquee selected no icon of Windows'; the new fence offer comes"
        );
        self.offer_new_fence(fence);
        if self.marquee_offer.is_some() && self.marquee_draws_band {
            self.show_marquee_band(fence, crate::marquee_band::OFFERED);
        } else {
            self.hide_marquee_band();
        }
    }

    fn show_marquee_band(&mut self, rect: RECT, strength: u8) {
        if self.marquee_band.is_none() {
            match crate::marquee_band::MarqueeBand::create() {
                Ok(band) => self.marquee_band = Some(band),
                Err(e) => {
                    tracing::warn!(error = %e, "marquee band unavailable");
                    self.marquee_draws_band = false;
                    return;
                }
            }
        }
        let (host, raised) = self.anchor.borrow().as_ref().map_or((None, false), |a| {
            (a.host().map(|h| h.host), a.desktop_raised())
        });
        let dpi = monitors::monitor_from_point(rect.left, rect.top);
        let dpi = monitors::query(dpi).map_or(monitors::system_dpi(), |m| m.dpi);
        let Some(band) = self.marquee_band.as_mut() else {
            return;
        };
        let first = band.shown().is_none();
        let started = Instant::now();
        band.show(rect, dpi, host, raised, strength);
        self.marquee_work.band += started.elapsed();
        // Over the raised desktop the band went to the top of the topmost band: the fences
        // that float there go above it again, where they are when the desktop is not raised.
        if first && raised {
            tracing::debug!(
                "desktop rectangle while Windows shows the desktop: it joins the topmost band, under the fences"
            );
            if let Some(a) = self.anchor.borrow_mut().as_mut() {
                a.reanchor("desktop rectangle over the raised desktop");
            }
        }
    }

    fn hide_marquee_band(&mut self) {
        if let Some(band) = self.marquee_band.as_mut() {
            band.hide();
        }
    }

    /// The marquee band's rect while it shows (test dumps).
    pub(super) fn marquee_band_shown(&self) -> Option<RECT> {
        self.marquee_band.as_ref().and_then(|b| b.shown())
    }

    /// The selection a marquee over `rect` stands for: what a Ctrl / Shift marquee kept, plus
    /// every fence it touches.
    fn marquee_selection(&self, rect: RECT) -> Vec<(HWND, FenceId)> {
        let mut selection = self.marquee_base.clone().unwrap_or_default();
        for hit in self.fences_touching(rect) {
            if !selection.contains(&hit) {
                selection.push(hit);
            }
        }
        selection
    }

    /// Showing, unlocked fence windows that `rect` (screen px) overlaps.
    fn fences_touching(&self, rect: RECT) -> Vec<(HWND, FenceId)> {
        let mut hits: Vec<(HWND, FenceId)> = self
            .fences
            .iter()
            .filter(|(id, w)| {
                let r = w.rect();
                desktop::is_visible(w.hwnd())
                    && !w.is_desktop_arranged()
                    && !self.state.fence(**id).is_some_and(|f| f.locked)
                    && r.left < rect.right
                    && rect.left < r.right
                    && r.top < rect.bottom
                    && rect.top < r.bottom
            })
            .map(|(id, w)| (w.hwnd(), *id))
            .collect();
        // Stable order (the map's is not): top to bottom, then left to right.
        hits.sort_by_key(|(h, _)| {
            let r = window::window_rect(*h);
            (r.top, r.left)
        });
        hits
    }

    /// A showing, locked fence overlaps `rect` (screen px). A locked fence joins no selection,
    /// but the rectangle over it is not on the empty desktop: it offers no new fence (the
    /// fence made there took the locked fence's place and pushed it away).
    fn locked_fence_under(&self, rect: RECT) -> bool {
        let under = self.fences.iter().find(|(id, w)| {
            let r = w.rect();
            desktop::is_visible(w.hwnd())
                && !w.is_desktop_arranged()
                && self.state.fence(**id).is_some_and(|f| f.locked)
                && r.left < rect.right
                && rect.left < r.right
                && r.top < rect.bottom
                && rect.top < r.bottom
        });
        if let Some((id, _)) = under {
            tracing::info!(fence = %id, "desktop marquee over a locked fence; no new fence offer");
        }
        under.is_some()
    }

    /// Replaces the selection, updating the rings of the fences that joined or left it.
    /// Ends the icon selection in every fence window but `except`, as a click elsewhere on the
    /// Windows desktop does (the fences and the desktop are one view to the user).
    /// 像桌面一样排列: a rectangle drawn over icons of several monitors selects them in each
    /// monitor's loose area, and Ctrl+C, Ctrl+X or Delete pressed then is for all of them, as
    /// on a Windows desktop. `items` of the loose area `fence`, with the icons selected in
    /// the other areas (a press on a fence ends the selection of every other one, so those
    /// are of the same rectangle).
    pub(super) fn with_loose_selection(
        &self,
        fence: FenceId,
        mut items: Vec<ItemId>,
    ) -> Vec<ItemId> {
        let host = self.state.host_of(fence);
        let loose = |id: &FenceId| self.fences.get(id).is_some_and(|w| w.is_desktop_arranged());
        if loose(&host) {
            let others = self
                .fences
                .iter()
                .filter(|(id, _)| **id != host && loose(id));
            items.extend(others.flat_map(|(_, w)| w.selected_items()));
        }
        items
    }

    pub(super) fn end_item_selection(&self, except: HWND) {
        for w in self.fences.values() {
            if w.hwnd() != except {
                w.end_item_selection();
            }
        }
    }

    pub(super) fn set_fence_selection(&mut self, selection: Vec<(HWND, FenceId)>) {
        let old = self.ctx.behavior.selection.replace(selection.clone());
        if old == selection {
            return;
        }
        for (hwnd, id) in &old {
            if !selection.contains(&(*hwnd, *id))
                && let Some(w) = self.fences.get(id)
                && w.hwnd() == *hwnd
            {
                // The fence Settings edits keeps its ring and is drawn again: only the
                // selection holds the plate of a fully transparent fence.
                w.set_group_selected(self.settings_ring.contains(id));
            }
        }
        for (hwnd, id) in &selection {
            if !old.contains(&(*hwnd, *id))
                && let Some(w) = self.fences.get(id)
                && w.hwnd() == *hwnd
            {
                w.set_group_selected(true);
            }
        }
    }

    /// Settings › 「栅栏」 rings the windows of the fences it edits (`hosts`: one, or several
    /// while fences are edited together; empty off the page or when Settings closes) without
    /// joining the desktop selection that group drags move. A window that leaves the ring keeps
    /// it while the desktop selection holds it.
    pub(super) fn set_settings_ring(&mut self, hosts: Vec<FenceId>) {
        let selected = self.ctx.behavior.selection.borrow().clone();
        let (off, _) = super::fence_options::ring_changes(&self.settings_ring, &hosts);
        for old in off {
            if !selected.iter().any(|(_, id)| *id == old)
                && let Some(w) = self.fences.get(&old)
            {
                w.set_group_selected(false);
            }
        }
        // Every ringed window again, also one that was made anew since (a merge, a split).
        self.settings_ring = hosts
            .into_iter()
            .filter(|h| self.fences.contains_key(h))
            .collect();
        for h in &self.settings_ring {
            if let Some(w) = self.fences.get(h) {
                w.set_group_selected(true);
            }
        }
    }

    /// A fence window going away leaves the selection.
    pub(super) fn forget_selected_window(&mut self, hwnd: HWND) {
        self.ctx
            .behavior
            .selection
            .borrow_mut()
            .retain(|(h, _)| *h != hwnd);
        if let Some(base) = self.marquee_base.as_mut() {
            base.retain(|(h, _)| *h != hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RECT, fence_rect_for, px};

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    const WORK: RECT = RECT {
        left: 0,
        top: 0,
        right: 1600,
        bottom: 860,
    };

    /// The sizes follow the scale (the limit was 48 device pixels at every scale: 24 DIPs on a
    /// 200 % screen).
    #[test]
    fn the_sizes_follow_the_scale() {
        assert_eq!((px(160.0, 96), px(128.0, 96)), (160, 128));
        assert_eq!((px(160.0, 144), px(128.0, 144)), (240, 192));
        assert_eq!((px(160.0, 192), px(128.0, 192)), (320, 256));
        // A monitor that reports no scale counts as 100 %.
        assert_eq!((px(160.0, 0), px(128.0, 0)), (160, 128));
    }

    /// A rectangle the smallest fence fits in is the fence; a drag by habit offers none.
    #[test]
    fn a_large_rectangle_is_the_fence_and_a_small_drag_offers_none() {
        let drawn = r(300, 200, 600, 400);
        assert_eq!(fence_rect_for(drawn, false, false, 96, WORK), Some(drawn));
        // The drag by habit of the stress round.
        assert_eq!(
            fence_rect_for(r(300, 200, 400, 300), false, false, 96, WORK),
            None
        );
        // Long enough one way, under half the smallest fence the other way.
        assert_eq!(
            fence_rect_for(r(300, 200, 379, 400), false, false, 96, WORK),
            None
        );
        assert_eq!(
            fence_rect_for(r(300, 200, 600, 263), false, false, 96, WORK),
            None
        );
        // At 175 % the same pixels are a smaller drag.
        assert_eq!(
            fence_rect_for(r(300, 200, 500, 300), false, false, 168, WORK),
            None
        );
    }

    /// Feedback #310: rectangles a row of icons high, under the smallest fence's height, grow
    /// to it away from the corner the drag began at.
    #[test]
    fn a_row_or_a_column_grows_towards_the_release_corner() {
        // A row released at the bottom right: the top-left corner stays.
        assert_eq!(
            fence_rect_for(r(300, 200, 700, 290), false, false, 96, WORK),
            Some(r(300, 200, 700, 328))
        );
        // A row released at the top left: the bottom-right corner stays.
        assert_eq!(
            fence_rect_for(r(300, 200, 500, 290), true, true, 96, WORK),
            Some(r(300, 162, 500, 290))
        );
        // A column.
        assert_eq!(
            fence_rect_for(r(300, 200, 390, 400), false, false, 96, WORK),
            Some(r(300, 200, 460, 400))
        );
        // The report's 482 x 147 px at 175 % (280 x 224 px is the smallest fence there).
        assert_eq!(
            fence_rect_for(
                r(2534, 1074, 3016, 1221),
                false,
                false,
                168,
                r(0, 0, 3840, 2160)
            ),
            Some(r(2534, 1074, 3016, 1298))
        );
    }

    /// What was added stays on the screen: the fence moves back into the work area.
    #[test]
    fn the_grown_fence_stays_in_the_work_area() {
        assert_eq!(
            fence_rect_for(r(1400, 790, 1590, 860), false, false, 96, WORK),
            Some(r(1400, 732, 1590, 860))
        );
        assert_eq!(
            fence_rect_for(r(10, 10, 200, 80), true, true, 96, WORK),
            Some(r(10, 0, 200, 128))
        );
    }
}
