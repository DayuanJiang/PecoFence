//! 网页层 in the fence: the web plugin's page (`crate::web_plugin::WebFence`) lies over the
//! content panel, inside its visual, so it moves, clips, rolls up and fades with the fence. The
//! fence sends it the mouse over the page and its cursor, and gives it the keyboard on a press.
//!
//! A window with tabs keeps the pages of its web tabs: the page of the fence shown is `web`, the
//! pages of tabs that were shown before wait in `web_parked`, hidden and out of the panel, until
//! their tab is shown again. The window serves the three timers of `crate::web_plugin` for all
//! of them (`on_timer`).

use super::handler::HandlerCtx;
use super::*;
use crate::web_plugin::{TIMER_WEB_INPUT, TIMER_WEB_READY, TIMER_WEB_SUSPEND, WebFence};

impl FenceViewState {
    /// The page takes the content panel's place (px in the window's client area) and scale.
    pub(super) fn layout_web(&self) {
        if let Some(web) = &self.web {
            let (w, h) = self.content_panel.size_px();
            let scale = f64::from(self.scale());
            web.set_bounds(self.content_x, self.content_y, w, h, scale);
        }
    }

    /// Whether the page shows: the window is (being) shown and the fence is not rolled up.
    pub(super) fn web_shown(&self, window_visible: bool) {
        if let Some(web) = &self.web {
            web.set_shown(window_visible && !self.rolled_up);
        }
    }

    /// Takes the page shown out of the content panel it lies in and hands it over.
    fn take_web(&mut self) -> Option<Rc<WebFence>> {
        let web = self.web.take()?;
        self.content_panel.visual.children().remove(&web.visual);
        Some(web)
    }

    /// The window gets the tabs `tabs` and shows `active` (`set_tabs`, before the content panel
    /// is swapped). A page shown for another fence leaves the panel it is in now: it does not
    /// take part in the fade of the panel, and it is not left in a panel that is put aside. It
    /// is kept for its tab (hidden: `hide`, low memory, suspended 30 s later unless its plugin
    /// runs in the background), or closed when its fence is no longer a tab here; the pages
    /// kept for tabs that left are closed too. Returns the pages to close, which the caller
    /// drops when the view is no longer borrowed, and whether a page left the content.
    pub(super) fn park_web(
        &mut self,
        tabs: &[TabView],
        active: FenceId,
    ) -> (Vec<Rc<WebFence>>, bool) {
        let stays = |web: &Rc<WebFence>| tabs.iter().any(|t| t.id == web.fence);
        let kept = std::mem::take(&mut self.web_parked);
        let (kept, mut closed): (Vec<_>, Vec<_>) = kept.into_iter().partition(stays);
        self.web_parked = kept;
        let mut left = false;
        if self.web.as_ref().is_some_and(|w| w.fence != active)
            && let Some(web) = self.take_web()
        {
            left = true;
            let parked = stays(&web);
            tracing::info!(
                plugin = %web.plugin.id,
                fence = %web.fence,
                now_shown = %active,
                parked,
                "web plugin: the window shows another fence, the page leaves the content (parked: kept hidden for its tab; else its fence is no longer a tab here and the page closes)"
            );
            if parked {
                // The page hears no more of a button it held or of the pointer over it.
                web.capture_lost();
                web.mouse(msg::WM_MOUSELEAVE, 0, 0);
                web.set_shown(false);
                self.web_parked.push(web);
            } else {
                closed.push(web);
            }
        }
        if !closed.is_empty() {
            tracing::info!(
                pages = closed.len(),
                kept = self.web_parked.len(),
                "web plugin: pages of fences that are no longer tabs of this window close"
            );
            // The media session and the programs may be read no more.
            self.queue.push(Command::ToolShownChanged);
        }
        (closed, left)
    }

    /// The content panel under a page draws nothing: the page lies on the fence's glass.
    pub(super) fn redraw_web(&mut self) -> Result<()> {
        let ok = self.content_panel.draw(self.dpi, |session, _, _| {
            session.clear(ColorF {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            });
            Ok(())
        })?;
        self.note_draw_result(ok);
        Ok(())
    }
}

impl FenceWindow {
    /// 网页层: the fence shows `web`'s page in place of its content; a page that waited for its
    /// tab (`web_parked`) comes back as it is. None: the page shown is closed. The page shown
    /// until now is closed too, unless it belongs to another fence that is still a tab of this
    /// window: that one is kept for its tab.
    pub fn set_web(&self, web: Option<Rc<WebFence>>) {
        let mut closed = Vec::new();
        self.with_view(|v| {
            if v.web.as_ref().map(Rc::as_ptr) == web.as_ref().map(Rc::as_ptr) {
                return;
            }
            let new_fence = web.as_ref().map(|w| w.fence);
            if let Some(o) = v.take_web() {
                let other = o.fence != v.active && Some(o.fence) != new_fence;
                if other && v.tabs.iter().any(|t| t.id == o.fence) {
                    o.set_shown(false);
                    v.web_parked.push(o);
                } else {
                    closed.push(o);
                    // Whatever closed it: the media session and the programs may be read no
                    // more.
                    v.queue.push(Command::ToolShownChanged);
                }
            }
            if let Some(w) = &web {
                // The page of this fence that waited for its tab: `web` itself comes out of
                // the list, another page of the same fence (one made before) closes.
                let waiting = std::mem::take(&mut v.web_parked);
                let (same, kept): (Vec<_>, Vec<_>) =
                    waiting.into_iter().partition(|p| p.fence == w.fence);
                v.web_parked = kept;
                let back = same.iter().any(|p| Rc::ptr_eq(p, w));
                closed.extend(same.into_iter().filter(|p| !Rc::ptr_eq(p, w)));
                tracing::info!(
                    plugin = %w.plugin.id,
                    fence = %w.fence,
                    back,
                    kept = v.web_parked.len(),
                    "web plugin: the window shows this page (back: it waited for its tab here and is the page it was; else a page made now)"
                );
                v.content_panel.visual.children().insert_at_top(&w.visual);
            }
            v.web = web;
            v.layout_web();
            v.web_shown(desktop::is_visible(v.hwnd));
            let _ = v.redraw_content();
        });
        // Closed with no borrow held: closing the browser may let messages in.
        drop(closed);
    }

    /// The page of `fence` that waits for its tab here becomes the page shown (as `set_web`
    /// with it). False when no page of that fence waits: the app makes one.
    pub fn show_parked_web(&self, fence: FenceId) -> bool {
        let page = self.view.borrow().as_ref().and_then(|v| {
            let waits = v.web_parked.iter().find(|w| w.fence == fence);
            waits.cloned()
        });
        match page {
            Some(page) => {
                self.set_web(Some(page));
                true
            }
            None => false,
        }
    }

    /// Closes the page of `fence` in this window, shown or waiting for its tab (the page
    /// failed, it starts anew, or its plugin may no longer run).
    pub fn drop_web(&self, fence: FenceId) {
        let mut closed = Vec::new();
        self.with_view(|v| {
            let shown = v.web.as_ref().is_some_and(|w| w.fence == fence);
            if shown && let Some(web) = v.take_web() {
                closed.push(web);
                let _ = v.redraw_content();
            }
            let waiting = std::mem::take(&mut v.web_parked);
            let (gone, kept): (Vec<_>, Vec<_>) =
                waiting.into_iter().partition(|w| w.fence == fence);
            v.web_parked = kept;
            closed.extend(gone);
            if !closed.is_empty() {
                tracing::info!(
                    %fence,
                    shown,
                    pages = closed.len(),
                    "web plugin: the page of this fence closes (shown: it was the page the window shows; else it waited for its tab)"
                );
                // The media session and the programs may be read no more.
                v.queue.push(Command::ToolShownChanged);
            }
        });
        // Closed with no borrow held: closing the browser may let messages in.
        drop(closed);
    }

    /// The page of `fence` in this window, shown or waiting for its tab.
    pub fn web_of(&self, fence: FenceId) -> Option<Rc<WebFence>> {
        let view = self.view.borrow();
        let v = view.as_ref()?;
        let mut pages = v.web.iter().chain(&v.web_parked);
        pages.find(|w| w.fence == fence).cloned()
    }

    /// Every page of this window: the one shown and those that wait for their tabs.
    pub fn webs(&self) -> Vec<Rc<WebFence>> {
        let view = self.view.borrow();
        let pages: Option<Vec<_>> = view
            .as_ref()
            .map(|v| v.web.iter().chain(&v.web_parked).cloned().collect());
        pages.unwrap_or_default()
    }

    /// A page left the content at a tab switch (`set_tabs`). When a press in it had given it
    /// the keyboard (`WebFence::focus`), the browser's window inside this one still has it:
    /// keys would go to a page nobody sees, and Ctrl+Tab would not reach the fence. This
    /// window is in front and the keyboard is not on it: it takes the keyboard back. Called
    /// with no borrow of the view held (the focus change sends this window messages).
    pub(super) fn keyboard_back_from_page(&self) {
        let hwnd = self.hwnd();
        let (focused, front) = pecofence_platform::ime::focus_state(hwnd);
        let back = front && !focused;
        if back {
            window::set_focus(hwnd);
        }
        tracing::info!(
            front,
            focused,
            back,
            "web plugin: a page left the content at a tab switch (back: the fence window was in front without the keyboard and took it back from the page)"
        );
    }

    /// Takes the window and its shadow off the screen without a message to any window (a
    /// quit with a web page: `App::shutdown`).
    pub fn cloak(&self) {
        let _ = desktop::set_cloak(self.hwnd(), true);
        self.with_view(|v| {
            let _ = desktop::set_cloak(v.shadow.hwnd(), true);
        });
    }

    /// The page the fence shows.
    pub fn web(&self) -> Option<Rc<WebFence>> {
        self.view.borrow().as_ref()?.web.clone()
    }
}

/// The page the window shows: the mouse, the cursor and the capture are its alone.
fn shown_web(h: &HandlerCtx) -> Option<Rc<WebFence>> {
    h.view.try_borrow().ok()?.as_ref()?.web.clone()
}

/// The page shown and the pages that wait for their tabs. None while the view is in use.
fn all_webs(h: &HandlerCtx) -> Option<(Option<Rc<WebFence>>, Vec<Rc<WebFence>>)> {
    let view = h.view.try_borrow().ok()?;
    let v = view.as_ref()?;
    Some((v.web.clone(), v.web_parked.clone()))
}

/// Mouse messages over the page go to it. A press there also gives it the keyboard; a move goes
/// on to the fence too (its hover, the idle fade).
pub(super) fn on_mouse(
    h: &HandlerCtx,
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    if !(0x0200..=0x020E).contains(&message) && message != msg::WM_MOUSELEAVE {
        return None;
    }
    let web = shown_web(h)?;
    // A title row at the bottom while the fence's height moves: the page's surface, kept at its
    // open size, reaches under the row. The row takes what happens on it.
    let on_row = (0x0200..=0x0209).contains(&message)
        && h.view.try_borrow().is_ok_and(|g| {
            g.as_ref()
                .is_some_and(|v| v.height_animating() && v.in_row_below(msg::hi_i16(lparam)))
        });
    if on_row {
        return None;
    }
    if !web.mouse(message, wparam, lparam) || message == msg::WM_MOUSEMOVE {
        return None;
    }
    if matches!(message, 0x0201 | 0x0204 | 0x0207 | 0x020B) {
        handler::focus_session(&h.view, hwnd);
        web.focus();
    }
    Some(0)
}

pub(super) fn on_setcursor(h: &HandlerCtx, lparam: isize) -> Option<isize> {
    let web = shown_web(h)?;
    ((lparam & 0xFFFF) == msg::HTCLIENT && web.set_cursor()).then_some(1)
}

pub(super) fn on_capture_changed(h: &HandlerCtx) {
    if let Some(web) = shown_web(h) {
        web.capture_lost();
    }
}

/// The three timers of the pages, which stand on the window with one id each: the window serves
/// them for all its pages. `TIMER_WEB_READY` (a browser is made): every page that waits for its
/// browser is set up. `TIMER_WEB_SUSPEND`: the pages hidden for 30 s are suspended, and the
/// timer goes on for the one that is due next. `TIMER_WEB_INPUT` (the look for the browser's
/// window over the page): for the page shown only. A timer with no page left to serve ends.
pub(super) fn on_timer(h: &HandlerCtx, hwnd: HWND, wparam: usize) -> Option<isize> {
    // The view is in use: the timer comes again.
    let Some((shown, parked)) = all_webs(h) else {
        return Some(0);
    };
    let pages = shown.iter().chain(&parked);
    match wparam {
        TIMER_WEB_READY => {
            // Ended before the pages are set up: a browser made meanwhile starts it again.
            window::kill_timer(hwnd, TIMER_WEB_READY);
            pages.for_each(|web| web.setup());
        }
        TIMER_WEB_INPUT => match &shown {
            Some(web) => web.pass_mouse_through(),
            None => window::kill_timer(hwnd, TIMER_WEB_INPUT),
        },
        _ => {
            let next = pages.filter_map(|web| web.suspend_if_due()).min();
            tracing::debug!(
                pages = parked.len() + usize::from(shown.is_some()),
                next_ms = ?next.map(|d| d.as_millis()),
                "web plugin: the hidden pages that were due are suspended; the timer goes on for the next one, or ends"
            );
            match next {
                // A millisecond more: the page is due when the timer comes.
                Some(wait) => {
                    window::set_timer(hwnd, TIMER_WEB_SUSPEND, wait.as_millis() as u32 + 1)
                }
                None => window::kill_timer(hwnd, TIMER_WEB_SUSPEND),
            }
        }
    }
    Some(0)
}

/// The window moved: every page's browser places its windows anew, also a page that waits for
/// its tab (it is shown again at the place the window has then).
pub(super) fn on_moved(h: &HandlerCtx) {
    if let Some((shown, parked)) = all_webs(h) {
        shown
            .iter()
            .chain(&parked)
            .for_each(|web| web.parent_moved());
    }
}
