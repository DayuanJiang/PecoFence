//! A fence window: composition-backed, never activated, anchored above the desktop.
//!
//! The glass plate and rim can deform independently. The header and content surfaces
//! keep their native pixel size; the content surface also clips its scrolling grid.

use crate::anchor::{self, AnchorCell};
use crate::commands::WidgetDropTarget;
use crate::commands::{
    Command, CommandQueue, DesktopDrop, DropPlace, TransferMode, WM_APP_DESKTOP_SHAPE,
    WM_APP_FADE_DONE, WM_APP_SCRIPT_PICTURE, WM_APP_SET_VISIBLE, WM_APP_TAB_RAIL,
    WM_APP_TAB_SWAP_DONE, WM_APP_UNMINIMIZE, WM_APP_ZOOM_PRESS,
};
use crate::icons::{IconCache, Lookup};
use crate::layout::{
    CellRect, DetailColumn, DetailColumns, FIT_SLACK_PX, Grid, GridMetrics, GridSpec, GroupSpan,
    ItemLayout, RowMetrics, group_spans,
};
use crate::shadow::{ShadowStyle, ShadowWindow};
use pecofence_core::{
    CivilDate, DateBucket, FenceId, HorizontalAnchor, IconAlign, IconKey, ItemId, ItemKey,
    SortMode, ViewLayout, date_bucket,
};
use pecofence_platform::dragdrop::{
    self as dragdrop, DragImage, DragPoint, DropEffect, DropHandler, DropImage,
    DropTargetRegistration, IDataObject,
};
use pecofence_platform::fileinfo;
use pecofence_platform::frameclock::FrameClock;
use pecofence_platform::tooltip::Tooltip;
use pecofence_platform::tray::PopupMenu;
use pecofence_platform::window::{
    self, MessageHandler, StandardCursor, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{HWND, RECT, desktop, dwm, hotkey, monitors, msg};
use pecofence_plugin_host::view as host_view;
use pecofence_render::fence_chrome::{
    Backdrop, BackdropCrop, ChromePart, ContentDraw, CornerMark, EmptyAction, FenceChrome,
    FenceStyle, GroupHeaderDraw, HeaderColumn, ItemCell, RAIL_BOTTOM, RAIL_COLLAPSED_BOTTOM,
    RAIL_ROW_H, RAIL_ROW_INSET, RAIL_ROW_RIGHT, RAIL_TOP, RowCell, RowColumns, RowsDraw,
    ScrollbarDraw, StripClip, TabDraw, TitleDeco, TitleState,
};
use pecofence_render::motion::{self, Curve, Fades, Motion, Prop, Tween};
use pecofence_render::{
    BitmapCache, ColorF, ContainerVisual, DesktopWindowTarget, Image, Matrix3x2, MonitorBackdrop,
    Panel, Rect, RenderStack, Theme,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows_core::Result;

/// File operations of PecoFence's own that are running (a paste, a delete, a move into a
/// folder). The shell takes the activation from the fence that owns the operation and gives
/// it back about 0.3 s later: the selection turned grey for those frames after every Delete
/// and Ctrl+V (`on_activate` keeps its colour while this is above zero).
static OWN_FILE_OPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn own_file_op_started() {
    OWN_FILE_OPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Live wallpaper frames while real-time rendering shows them: one entry per monitor whose
/// live wallpaper has a frame. Shared with every fence window.
#[derive(Default)]
pub(crate) struct LiveFrames {
    pub monitors: Vec<LiveFrame>,
}

impl LiveFrames {
    /// The frame under the screen rectangle (`x`, `y`, `w`, `h`): the one of the monitor
    /// its centre is on, as the backdrops are picked.
    pub(crate) fn under(&self, (x, y, w, h): (i32, i32, i32, i32)) -> Option<&LiveFrame> {
        let (cx, cy) = (x + w / 2, y + h / 2);
        self.monitors.iter().find(|f| {
            let r = f.monitor;
            cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom
        })
    }
}

impl LiveFrame {
    /// The frame for a plate at DPI scale `scale`: Liquid Glass shows it instead of the still
    /// wallpaper, and picks the text colours over it from its sample.
    pub(crate) fn glass(&self, scale: f32) -> pecofence_render::LiveGlass<'_> {
        pecofence_render::LiveGlass {
            texture: self.texture,
            frost_sigma: pecofence_render::gpu_glass::LIVE_FROST_DIP * scale,
            sample: self.sample.as_deref(),
        }
    }
}

/// The newest frame of the live wallpaper on `monitor`.
pub(crate) struct LiveFrame {
    pub monitor: RECT,
    /// The frame's running number: a fence draws again when it is another one than it drew.
    pub serial: u64,
    /// The frame's texture on the renderer's device and the window rectangle it covers.
    pub texture: pecofence_render::LiveTexture,
    /// Rows of the picture for the text colours over it (`GpuCapturer::sample`), once some
    /// have come.
    pub sample: Option<Rc<Image>>,
    /// Keeps the texture alive for as long as a fence may draw it.
    pub _keep: pecofence_platform::live_capture::GpuFrame,
}

pub fn own_file_op_ended() {
    use std::sync::atomic::Ordering::Relaxed;
    let _ = OWN_FILE_OPS.try_update(Relaxed, Relaxed, |n| n.checked_sub(1));
}

fn own_file_op_running() -> bool {
    OWN_FILE_OPS.load(std::sync::atomic::Ordering::Relaxed) > 0
}

mod api;
mod collision;
mod consts;
mod desktop_layout;
mod dnd;
mod elastic;
mod frame;
mod group;
mod handler;
mod hit;
pub(crate) mod hosted;
mod items;
pub(crate) mod jelly;
pub(crate) mod magnets;
mod note_text;
pub(crate) mod panel_layout;
mod render;
mod roll;
mod scroll;
mod selection;
mod snap;
mod spacing;
mod state;
mod tabs;
#[cfg(test)]
mod tests;
mod tooltip;
mod web;
mod window_drag;
mod zoom;

pub use api::FenceWindow;
pub use dnd::{filter_folder_paths, shell_drop_landed};
pub use frame::FrameHandle;
pub(crate) use roll::{compact_left_for_width, expanded_span_for_width};
pub use state::{DesktopArea, PluginDrops, WindowsIconPlaces};

use self::consts::*;
use self::dnd::*;
use self::group::*;
use self::hit::*;
use self::hosted::{finish_hosted_drag, resize_hosted, show_hosted_guides, snap_hosted_drag};
use self::items::*;
use self::note_text::TodoDrag;
use self::render::*;
use self::roll::*;
use self::scroll::*;
use self::selection::*;
use self::snap::*;
use self::state::*;
use self::tabs::*;
use self::tooltip::*;
use self::window_drag::*;

/// Shared per-process context for all fence windows.
pub struct FenceContext {
    pub stack: Rc<RenderStack>,
    pub class: WindowClass,
    pub chrome: Rc<FenceChrome>,
    pub theme: RefCell<Theme>,
    pub backdrops: RefCell<Rc<BackdropSets>>,
    /// The live wallpaper frames the fences show (`App::tick_live_streams`); a new window
    /// starts with them.
    pub live_frames: RefCell<Rc<LiveFrames>>,
    pub anchor: AnchorCell,
    pub taskbar_created: u32,
    pub icons: Rc<RefCell<IconCache>>,
    pub bitmaps: Rc<RefCell<BitmapCache>>,
    pub queue: CommandQueue,
    pub shadow_class: WindowClass,
    pub shadow_style: std::cell::Cell<ShadowStyle>,
    pub behavior: Rc<Behavior>,
    /// Compositor animations + Fluent constants (see `pecofence_render::motion`).
    pub motion: Rc<Motion>,
    /// Frame ticks for client-side tweens; call `request()` whenever a tween is running.
    pub frames: Rc<FrameClock>,
}

/// Live-tunable behaviour flags shared by all fence windows (mirrors `Settings`).
pub struct Behavior {
    /// The current desktop membership/drop eligibility, shared by native move loops.
    pub widget_windows: std::cell::RefCell<HashMap<isize, WidgetWindow>>,
    pub(crate) widget_canvases: RefCell<HashMap<isize, hosted::Canvas>>,
    pub(crate) group_resize_grip: Cell<Option<(HWND, usize)>>,
    pub(crate) group_resize: RefCell<HashMap<isize, Rc<hosted::GroupBasis>>>,
    pub(crate) fence_views: RefCell<HashMap<isize, std::rc::Weak<RefCell<Option<FenceViewState>>>>>,
    /// Geometry survives feedback changes throughout a drag, including capture loss.
    pub(crate) drag_contacts: RefCell<collision::DragSession>,
    /// Only views that received spring pressures need a visual reset.
    pub(crate) elastic_windows: RefCell<HashSet<isize>>,
    pub(crate) hosted_drag: std::cell::Cell<hosted::DragState>,
    /// Open in icon activation order, so Esc on a group closes its latest popup.
    pub widget_popups: std::cell::RefCell<Vec<FenceId>>,
    /// 闲置时的不透明度 (`idleOpacity`): what a fence nobody uses fades to; 1 = never.
    pub idle_opacity: std::cell::Cell<f32>,
    /// Temporary readability backing while fences float over other applications.
    pub floating: std::cell::Cell<bool>,
    pub hover_peek: std::cell::Cell<bool>,
    pub snapping: std::cell::Cell<bool>,
    pub jelly_collision: std::cell::Cell<bool>,
    /// Gap kept to other fences and the work-area edges while snapping, in DIPs
    /// (`snapping.gapPx`).
    pub(crate) magnets: magnets::Magnets,
    /// Resizing keeps whole icon columns and rows (`snapping.sizeToCells`).
    pub size_to_cells: std::cell::Cell<bool>,
    /// Alignment guides while dragging / resizing with snapping on (`snapping.guideLines`).
    pub guide_lines: std::cell::Cell<bool>,
    pub backdrop: std::cell::Cell<BackdropMode>,
    /// Rolled fences expand on a single title click (hover peek off while set).
    pub click_to_expand: std::cell::Cell<bool>,
    /// How long the pointer rests on a rolled fence before it expands, and on a tab before
    /// the hover switch (`rollUp.hoverSpeed`).
    pub hover_speed: std::cell::Cell<pecofence_core::HoverSpeed>,
    /// Title row drawn only while hovered; at rest the plate starts at the content.
    pub title_on_hover: std::cell::Cell<bool>,
    /// Title (or tab strip) position in the title row (`titleAlign`).
    pub title_align: std::cell::Cell<pecofence_core::TitleAlign>,
    /// Tabs in the title row or in a column on the left (`tabBar`).
    pub tab_bar: std::cell::Cell<pecofence_core::TabBar>,
    /// Item names in the backdrop's ink or always white / black (`labelColor`).
    pub label_color: std::cell::Cell<pecofence_core::LabelColor>,
    /// Scrollbar drawn only while hovered / shortly after scrolling.
    pub hide_inactive_scrollbar: std::cell::Cell<bool>,
    /// Resting the pointer on another tab switches to it (`rollUp.switchTabOnHover`).
    pub switch_tab_on_hover: std::cell::Cell<bool>,
    /// No rolled item count and no roll chevron (`rollUp.hideCountAndChevron`).
    pub hide_count_and_chevron: std::cell::Cell<bool>,
    /// A rolled fence only as wide as its title row needs (`rollUp.compactRolled`).
    pub compact_rolled: std::cell::Cell<bool>,
    /// `SPI_GETWHEELSCROLLLINES`: rows per wheel notch; `u32::MAX` (`WHEEL_PAGESCROLL`) = one
    /// viewport, 0 = the wheel does not scroll. Refreshed on WM_SETTINGCHANGE.
    pub wheel_lines: std::cell::Cell<u32>,
    /// For icons dragged out of a fence and held over the bare desktop: the point last asked
    /// about (`Command::DragOverDesktop`) and the title of the fence beside it that takes
    /// icons let go there (`App::fence_beside`), if one does.
    pub drag_beside: std::cell::RefCell<Option<((i32, i32), Option<String>)>>,
    /// Explorer's "Single-click to open an item (point to select)": resting the pointer on an
    /// item selects it and a click opens it, as on the desktop. Refreshed on WM_SETTINGCHANGE.
    pub single_click: std::cell::Cell<bool>,
    /// Explorer's "Show pop-up description for folder and desktop items": a resting pointer
    /// shows the item's infotip. Refreshed on WM_SETTINGCHANGE.
    pub info_tips: std::cell::Cell<bool>,
    /// The fences are drawn without a graphics card (`RenderStack::software`): the bound on
    /// how many icons move at once applies (`prune_content_motion`).
    pub software_rendering: std::cell::Cell<bool>,
    /// Outline of the spot a fence dragged over another one will move to on release, or of
    /// the fence it would join as a tab.
    pub drop_preview: std::cell::RefCell<Option<crate::drop_preview::DropPreview>>,
    pub(crate) caption_preview: std::cell::Cell<Option<crate::commands::CaptionPreview>>,
    pub(crate) feedback_frames: Rc<pecofence_platform::frameclock::FrameClock>,
    pub drag_guides: std::cell::RefCell<Option<crate::drag_guides::DragGuides>>,
    /// Fence windows (and their host fence ids) selected with a marquee on the desktop; a
    /// title drag of one of them moves them all. Owned by the App (`App::set_fence_selection`).
    pub selection: std::cell::RefCell<Vec<(HWND, FenceId)>>,
    /// Fence windows moved down (or up) out of an expanded neighbour's way
    /// (`rollUp.pushNeighbors`). Owned by the App's push pass (`app/push.rs`).
    pub pushed: std::cell::RefCell<Vec<Pushed>>,
    /// 双击空白放大 is on (`zoom.enabled`).
    pub zoom_enabled: std::cell::Cell<bool>,
    /// The fence double-clicked into the zoomed state (`fence_window/zoom.rs`). Only one at a
    /// time: a fence that starts zooming claims it and the others close (see
    /// `App::on_frame`). The push pass holds this window still, so a zoom never moves another
    /// fence.
    pub zoom_owner: std::cell::RefCell<Option<FenceId>>,
    /// For each fence window with 向上展开: the room above its bottom edge and below its top
    /// edge it may open into, the fences there sliding out of its way or not (`app/push.rs`).
    /// With `rollUp.pushNeighbors` also for every other fence that pushes: the room below its
    /// top edge (the room above is the work area's).
    pub expand_room: std::cell::RefCell<Vec<(HWND, i32, i32)>>,
    /// The system move / size loop in progress (one at a time: it is modal).
    pub size_move: std::cell::RefCell<Option<SizeMove>>,
    /// Set while a title drag moves windows on a mouse move (`window_drag.rs`): they move at
    /// once and redraw their backdrop for the new place on the next frame instead.
    pub defer_backdrop: std::cell::Cell<bool>,
    /// Open while the app runs a frame (`App::on_frame`): the smaller sizes the frame's
    /// height animations ask for and the moves of its push pass. They are applied in one
    /// batch when the frame has them all, so a fence that rolls up and the fences that
    /// follow it move in the same composed frame. `None` outside a frame: a position applies
    /// at once.
    pub frame_positions: std::cell::RefCell<Option<Vec<window::WindowPos>>>,
    /// Height animations whose last step is in `frame_positions`, with the rolled state they
    /// end in: they land (`FrameHandle::land`) once the batch is applied.
    pub frame_landings: std::cell::RefCell<Vec<(HWND, Option<bool>)>>,
    /// Height animations that size their window once (`FenceWindow::on_frame`): the window, the
    /// height of the part of it that shows at this step, and whether the fence gets smaller.
    /// The window is larger than that part meanwhile; `frame_rect` gives the part that shows.
    pub step_heights: std::cell::RefCell<Vec<(HWND, i32, bool)>>,
    /// A rolled fence expanded under the pointer: the next rolled fence the pointer comes to
    /// waits `TAB_HOVER_NEXT_MS` only (as the tabs of a strip do after a hover switch).
    pub roll_quick: std::cell::Cell<bool>,
    /// When the pointer left the title of a rolled or hover-expanded fence while `roll_quick`
    /// (`TAB_HOVER_NEXT_KEEP` later the full wait is back).
    pub roll_title_left: std::cell::Cell<Option<Instant>>,
    /// Opens under way on threads of their own (`App::start_launch`). While one runs and no
    /// box of Windows waits for an answer about it, the pointer over a fence is Windows'
    /// "working in background" arrow.
    pub opening: std::cell::Cell<u32>,
    /// When the latest of them began: an open that never comes back (a shell extension that
    /// hangs) stops showing after [`OPENING_SHOWS`].
    pub opening_since: std::cell::Cell<Option<Instant>>,
    /// The last look found the plain arrow although an open was under way: why goes to the
    /// log when this changes (and for each open that begins so), not at every move of the
    /// pointer.
    pub opening_plain: std::cell::Cell<bool>,
}

#[derive(Clone, Copy)]
pub struct WidgetWindow {
    pub fence: FenceId,
    pub widget: bool,
    pub movable: bool,
    pub parent: Option<HWND>,
    pub accepts_widgets: bool,
    pub hosted: bool,
    pub panel_slot: Option<(RECT, u32)>,
}

/// How long the "working in background" pointer shows for an open: longer than Windows takes
/// to give up on a computer that does not answer (21 s) and than most downloads of a file that
/// is only online; an open still not back by then tells the user nothing more.
pub const OPENING_SHOWS: std::time::Duration = std::time::Duration::from_secs(120);

/// A fence window the push pass moved down (or up, out of the way of a fence that expands
/// upward). The shift stands only while the window is still at the top the pass gave it:
/// anything else that moves it makes its new place the resting one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pushed {
    pub hwnd: HWND,
    /// Window top the pass gave it.
    pub top: i32,
    /// How far below its resting top that is (negative: above it).
    pub dy: i32,
    /// The fences that pushed it, directly or through the ones in between.
    pub by: Vec<HWND>,
    /// The work-area edge stopped it short of where the push wanted it (it still overlaps the
    /// fence that pushed it), and the largest shift (px) of this push so far: for the log lines.
    pub blocked: bool,
    pub max_dy: i32,
}

/// A window in the system move / size loop and, for a title drag, the selection moving along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeMove {
    pub hwnd: HWND,
    pub moving: bool,
    pub group: Vec<HWND>,
}

impl Behavior {
    pub(crate) fn jelly_enabled(&self) -> bool {
        self.jelly_collision.get() && pecofence_platform::sysparams::client_area_animation()
    }

    pub fn apply_jelly_setting(&self, enabled: bool) {
        if self.jelly_collision.replace(enabled) && !enabled {
            jelly::clear();
            elastic::clear(self);
            if let Some(preview) = self.drop_preview.borrow_mut().as_mut() {
                preview.reset_tile_jelly();
            }
            self.feedback_frames.request();
        }
    }

    /// An open is under way and nothing of it waits for the user: Windows' desktop shows its
    /// "working in background" pointer then (0.27 s after a double-click on a shortcut to a
    /// computer that does not answer, for the 21 s Windows takes to give up), and so do the
    /// fences. A box Windows put up for that open (the target is gone, the file has no
    /// program) is the user's turn: the plain arrow.
    pub fn opening_in_background(&self) -> bool {
        let under_way = self.opening.get();
        if under_way == 0 {
            return false;
        }
        let too_long = self
            .opening_since
            .get()
            .is_none_or(|began| began.elapsed() >= OPENING_SHOWS);
        let windows_box = !too_long && pecofence_platform::desktop::box_of_another_thread_shows();
        let plain = too_long || windows_box;
        if self.opening_plain.replace(plain) != plain {
            tracing::debug!(
                under_way,
                busy = !plain,
                windows_box,
                too_long,
                "launch: what the pointer over the fences shows while an open is under way changed (the plain arrow while Windows shows a box of that open, or after two minutes)"
            );
        }
        !plain
    }

    fn update_drag_guides(&self, update: impl FnOnce(&mut crate::drag_guides::DragGuides)) {
        if let Ok(mut slot) = self.drag_guides.try_borrow_mut()
            && let Some(guides) = slot.as_mut()
        {
            update(guides);
            guides.restack(|hwnd| self.fence_views.borrow().contains_key(&(hwnd.0 as isize)));
        }
    }

    /// One frame of the drag feedback's fades (the alignment guides and the landing outline
    /// are layered windows: their alpha is a client tween, ticked by `App::on_frame`). Returns
    /// true while one is still on its way.
    pub fn tick_drag_feedback(&self, now: Instant) -> bool {
        let mut more = false;
        if let Ok(mut preview) = self.drop_preview.try_borrow_mut()
            && let Some(preview) = preview.as_mut()
        {
            more |= preview.tick(now);
        }
        self.update_drag_guides(|guides| more |= guides.tick(now));
        more
    }

    /// The wait before a rolled fence expands under the pointer or a dragged file, and before
    /// the tab under a resting pointer is switched to.
    pub fn hover_open_ms(&self) -> u32 {
        self.hover_speed.get().delay_ms(Tooltip::hover_delay_ms())
    }

    /// Keeps the short wait of rolled fences while the pointer is on the title of a rolled or
    /// hover-expanded fence (`on_title`) and for `TAB_HOVER_NEXT_KEEP` after it left one.
    pub fn note_rolled_title_pointer(&self, on_title: bool) {
        if !self.roll_quick.get() {
            return;
        }
        match (on_title, self.roll_title_left.get()) {
            (true, Some(left)) => {
                self.roll_title_left.set(None);
                if left.elapsed() > TAB_HOVER_NEXT_KEEP {
                    tracing::debug!(
                        "hover expand: off the rolled titles too long, the full wait again"
                    );
                    self.roll_quick.set(false);
                }
            }
            (false, None) => self.roll_title_left.set(Some(Instant::now())),
            _ => {}
        }
    }

    /// The wait before the rolled fence the pointer came to expands: the hover delay of
    /// 「展开快慢」, or the short wait once a hover has expanded a rolled fence.
    /// With whether it is the short wait, which counts only while the pointer rests
    /// (`handler::arm_peek_open`).
    pub fn peek_open_wait(&self) -> (u32, bool) {
        self.note_rolled_title_pointer(true);
        let quick = self.roll_quick.get();
        let ms = tab_hover_wait_ms(self.hover_open_ms(), quick);
        tracing::debug!(ms, quick, "hover expand armed");
        (ms, quick)
    }

    /// A rolled fence expanded under the pointer: the next ones wait the short time.
    pub fn rolled_fence_hover_expanded(&self) {
        self.roll_quick.set(true);
        self.roll_title_left.set(None);
    }

    /// Inside the app's frame: notes `pos` for the frame's batch and returns true. A second
    /// note for the same window moves the first (a fence that is resized by its animation
    /// and pushed in the same frame). Outside a frame: false, the caller applies it.
    pub fn defer_position(&self, pos: window::WindowPos) -> bool {
        let mut guard = self.frame_positions.borrow_mut();
        let Some(batch) = guard.as_mut() else {
            return false;
        };
        match batch.iter_mut().find(|p| p.hwnd == pos.hwnd) {
            Some(p) => {
                (p.x, p.y) = (pos.x, pos.y);
                p.size = pos.size.or(p.size);
            }
            None => batch.push(pos),
        }
        true
    }

    /// The step of a height animation that sizes `hwnd` once: the height that shows, and
    /// whether the fence gets smaller (`step_heights`).
    pub fn step_height(&self, hwnd: HWND) -> Option<(i32, bool)> {
        self.step_heights
            .borrow()
            .iter()
            .find(|s| s.0 == hwnd)
            .map(|s| (s.1, s.2))
    }

    /// Notes the step (`step_heights`), or with `None` that the window is its fence again.
    pub fn set_step_height(&self, hwnd: HWND, step: Option<(i32, bool)>) {
        let mut steps = self.step_heights.borrow_mut();
        steps.retain(|s| s.0 != hwnd);
        if let Some((h, shrinks)) = step {
            steps.push((hwnd, h, shrinks));
        }
    }

    /// `hwnd` holds another fence away from its resting place now (the push pass).
    pub fn pushes(&self, hwnd: HWND) -> bool {
        self.pushed.borrow().iter().any(|p| p.by.contains(&hwnd))
    }

    /// The rectangle `hwnd` has once the frame's batch is applied: what the rest of the frame
    /// lays out for. Outside a frame, and for a window the frame does not move, its rect now.
    pub fn frame_rect(&self, hwnd: HWND) -> RECT {
        let mut r = window::window_rect(hwnd);
        let guard = self.frame_positions.borrow();
        if let Some(p) = guard
            .as_ref()
            .and_then(|batch| batch.iter().find(|p| p.hwnd == hwnd))
        {
            let (w, h) = p.size.unwrap_or((r.right - r.left, r.bottom - r.top));
            r = RECT {
                left: p.x,
                top: p.y,
                right: p.x + w,
                bottom: p.y + h,
            };
        }
        // A height animation that sizes its window once: the fence is the part that shows.
        if let Some((h, _)) = self.step_height(hwnd) {
            r.bottom = r.top + h;
        }
        r
    }

    /// `rect`, `hwnd`'s window rectangle, without the push shift: what the layout records.
    pub fn resting_rect(&self, hwnd: HWND, mut rect: RECT) -> RECT {
        if let Some(p) = self
            .pushed
            .borrow()
            .iter()
            .find(|p| p.hwnd == hwnd && p.top == rect.top)
        {
            rect.top -= p.dy;
            rect.bottom -= p.dy;
        }
        rect
    }

    /// The user moved `hwnd`: where it is now is where it rests.
    pub fn release_push(&self, hwnd: HWND) {
        self.pushed.borrow_mut().retain(|p| p.hwnd != hwnd);
    }

    /// The pointer is over a fence that `hwnd` pushed out of its way: moving onto it must not
    /// close `hwnd`'s hover peek (the fence would slide away from under the pointer).
    pub fn holds_open(&self, hwnd: HWND, pt: pecofence_platform::POINT) -> bool {
        self.pushed.borrow().iter().any(|p| {
            let r = window::window_rect(p.hwnd);
            p.by.contains(&hwnd)
                && pt.x >= r.left
                && pt.x < r.right
                && pt.y >= r.top
                && pt.y < r.bottom
        })
    }
}

/// A rectangle the user drew for a new fence, moved as a fence dragged there snaps: the
/// snapping gap from a fence or screen edge it nearly touches, in line with an edge it nearly
/// lines up with. Unchanged with snapping off.
pub fn snap_drawn_rect(behavior: &Behavior, rect: RECT) -> RECT {
    let mut snapped = rect;
    if behavior.snapping.get() {
        let centre = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let scale = monitors::query(monitors::monitor_from_point(centre.0, centre.1))
            .map_or(1.0, |m| m.scale());
        snap_rect(
            behavior,
            &mut snapped,
            HWND::default(),
            (scale * 96.).round() as u32,
        );
    }
    tracing::debug!(drawn = ?rect, ?snapped, "drawn rectangle snapped for a new fence");
    snapped
}

/// Queues `FenceBoundsChanged` with `hwnd`'s window rectangle as it is now, the push shift taken
/// out in the same breath (a push pass running before the command is handled cannot skew it).
pub(super) fn queue_bounds_changed(
    queue: &CommandQueue,
    behavior: &Behavior,
    fence: FenceId,
    hwnd: HWND,
) {
    queue.push(Command::FenceBoundsChanged {
        fence,
        rect: behavior.resting_rect(hwnd, window::window_rect(hwnd)),
    });
}

/// How the shown items fit the window (see [`FenceWindow::fit_report`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitReport {
    pub columns: usize,
    pub rows: usize,
    /// Window height (device px) showing every row, capped at the work-area bottom.
    pub fitting_height_px: i32,
    /// The expanded height is shorter than the content needs.
    pub overflow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropMode {
    /// Wallpaper-derived frosted glass, with a solid fallback when no sample is available.
    Acrylic,
}

/// The shared frosted-glass wallpaper images, one per monitor.
#[derive(Default)]
pub struct BackdropSets {
    pub acrylic: Rc<Vec<MonitorBackdrop>>,
    /// The monitors (virtual-screen pixels) whose live wallpaper cannot be read: their
    /// backdrop is a plain pane colour, and Liquid Glass lets the wallpaper itself show
    /// through it (`FenceViewState::material_opacity`).
    pub unreadable: Vec<RECT>,
}

impl BackdropSets {
    pub fn for_mode(&self, mode: BackdropMode) -> &Rc<Vec<MonitorBackdrop>> {
        match mode {
            BackdropMode::Acrylic => &self.acrylic,
        }
    }
}

/// One item as shown in a fence.
#[derive(Clone, Debug)]
pub struct ItemView {
    pub id: ItemId,
    pub path: PathBuf,
    pub name: String,
    pub is_folder: bool,
    pub icon_key: IconKey,
    pub icon_only: bool,
    pub widget: Option<WidgetTile>,
    /// Last write time (Unix seconds) and size in bytes, for the details columns.
    pub mtime: i64,
    pub size: u64,
    /// Local calendar day of `mtime` ("按时间分组" sections); namespace items have none.
    local_date: Option<CivilDate>,
    /// Label fitted to the cell width (computed lazily).
    label: Option<String>,
    /// `label` was fitted to the wider box, which showed more of the name (icons view;
    /// `text::fit_lines_wider`). Set with `label`.
    label_wide: bool,
    /// Details columns, formatted lazily (locale date, shell type name, KB size).
    date_label: Option<String>,
    type_label: Option<String>,
    size_label: Option<String>,
    icon: Option<Rc<Image>>,
    /// Pixel size `icon` was extracted at. After an icon-size, layout or DPI change the old
    /// bitmap stays up, scaled into the new box, until the new size arrives; its GPU upload
    /// is keyed by this size, never by the size being shown.
    icon_px: u32,
    icon_failed: bool,
    /// The icon lookup came back pending at least once: when it finally lands the bitmap
    /// cross-fades in over the loading tile (a synchronous cache hit shows at once).
    icon_waited: bool,
    /// Bitmap opacity 0 → 1 (167 ms linear) after an asynchronous icon arrived.
    icon_fade: Option<Tween>,
    /// A new item whose fade-in waits for its picture (`ICON_WAIT_MAX`): the moment the fade
    /// would have started without the wait. Taken when the picture is there.
    fade_waits: Option<Instant>,
    /// `icon` is the picture the item showed under its previous icon key (a rename changes a
    /// per-file key, a save a by-content one) and stays up until the new one arrives: the
    /// draw key it is uploaded under, so it is never cached under the new key's.
    icon_stand_in: Option<String>,
}

#[derive(Clone, Debug)]
pub struct WidgetTile {
    pub rgb: Option<[u8; 3]>,
    pub icon: Option<(String, Rc<Image>)>,
}

/// Peek search marks for one fence: matching items are highlighted, every other item dims, and
/// `current` (what Enter opens) is drawn selected with a focus ring. A rolled-up fence with
/// matches expands until they are gone. `tab_hits` counts the matches in each tab: a tab with
/// some shows the number in a badge, a tab without any dims.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchMarks {
    pub matches: HashSet<ItemId>,
    pub current: Option<ItemId>,
    pub tab_hits: HashMap<FenceId, usize>,
}

/// A standard 48-DIP tile uses the fence radius; a smaller icon keeps the same silhouette.
fn widget_tile_radius(edge_px: f32, fence_radius: f32) -> f32 {
    edge_px * (fence_radius / 48.0).clamp(0.0, 0.5)
}

impl ItemView {
    fn apply_widget_icon(&mut self, px: u32, accent: [u8; 3], corner_radius: f32) {
        let Some(widget) = &self.widget else {
            return;
        };
        let px = px.max(1);
        let rgb = widget.rgb.unwrap_or(accent);
        let source = widget.icon.as_ref();
        let key = match source {
            Some((asset, _)) => format!("widget:asset:{asset}:{px}"),
            None => format!("widget:tile:{rgb:?}:{px}:{corner_radius}"),
        };
        if self.icon_stand_in.as_deref() == Some(&key) {
            return;
        }
        let mut image = Image::solid(px, px, rgb);
        if let Some((_, source)) = source {
            for y in 0..px {
                for x in 0..px {
                    let from = ((y * source.height / px) * source.width + x * source.width / px)
                        as usize
                        * 4;
                    let to = (y * px + x) as usize * 4;
                    image.bgra[to..to + 4].copy_from_slice(&source.bgra[from..from + 4]);
                }
            }
        } else if corner_radius > 0.0 {
            let radius = widget_tile_radius(px as f32, corner_radius);
            for y in 0..px {
                for x in 0..px {
                    let dx = (radius - x.min(px - 1 - x) as f32 - 0.5).max(0.0);
                    let dy = (radius - y.min(px - 1 - y) as f32 - 0.5).max(0.0);
                    let alpha = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                    if alpha < 1.0 {
                        let start = (y * px + x) as usize * 4;
                        for channel in &mut image.bgra[start..start + 4] {
                            *channel = (*channel as f32 * alpha).round() as u8;
                        }
                    }
                }
            }
        }
        self.icon = Some(Rc::new(image));
        self.icon_px = px;
        self.icon_stand_in = Some(key);
    }
    /// Details "修改日期" text; namespace items (Recycle Bin, ...) have none.
    fn date_text(&self) -> String {
        if pecofence_platform::shell::is_namespace_path(&self.path) {
            String::new()
        } else {
            fileinfo::format_local_datetime(self.mtime)
        }
    }

    /// The icon for `px` is still to come: none yet, or only one of another size.
    fn wants_icon(&self, px: u32) -> bool {
        (self.icon.is_none() || self.icon_px != px) && !self.icon_failed
    }

    /// Bitmap-cache key of `icon` as it is drawn: the stand-in's own key while one is up.
    fn draw_key(&self, icons: &IconCache) -> String {
        match &self.icon_stand_in {
            Some(key) => key.clone(),
            None => icons.draw_key(&self.icon_key, self.icon_px),
        }
    }

    /// The picture to draw and its bitmap-cache key. `calm` (图标融入背景, the pointer
    /// elsewhere): the calm copy the icon cache made when the icon was loaded, under the key
    /// plus `~`; an icon the cache has no copy of (a stand-in) shows as it is.
    fn drawn_icon(&self, icons: &IconCache, calm: bool) -> (String, Option<Rc<Image>>) {
        let mut key = self.draw_key(icons);
        match calm.then(|| icons.calm_image(&key)).flatten() {
            Some(img) => {
                key.push('~');
                (key, Some(img))
            }
            None => (key, self.icon.clone()),
        }
    }

    /// Details "大小" text; namespace items have none.
    fn size_text(&self) -> String {
        if pecofence_platform::shell::is_namespace_path(&self.path) {
            String::new()
        } else {
            fileinfo::format_size_kb(self.size, self.is_folder)
        }
    }

    pub fn new(
        id: ItemId,
        path: PathBuf,
        name: String,
        is_folder: bool,
        icon_key: IconKey,
        icon_only: bool,
        mtime: i64,
        size: u64,
    ) -> Self {
        let local_date = if pecofence_platform::shell::is_namespace_path(&path) {
            None
        } else {
            fileinfo::local_civil_date(mtime).map(|(y, m, d)| CivilDate::new(y, m, d))
        };
        Self {
            id,
            path,
            name,
            is_folder,
            icon_key,
            icon_only,
            widget: None,
            mtime,
            size,
            local_date,
            label: None,
            label_wide: false,
            date_label: None,
            type_label: None,
            size_label: None,
            icon: None,
            icon_px: 0,
            icon_failed: false,
            icon_waited: false,
            icon_fade: None,
            fade_waits: None,
            icon_stand_in: None,
        }
    }
}

/// 脚本栅栏: what a script fence shows, the rows of its last output and a footer line (script
/// name, update time or what went wrong).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptView {
    pub rows: Vec<ScriptRowView>,
    pub footer: String,
    /// The footer without the script's name (the status alone), shown when the whole line
    /// does not fit the fence's width; empty when the footer is the name alone.
    pub footer_short: String,
    /// The first run has not ended: the empty body says 「正在运行…」 in place of the "printed
    /// no text" hint.
    pub quiet: bool,
    /// A light plugin's `view.caption`: the title row shows it in place of the name while the
    /// fence is rolled up (a clock's time, feedback #175).
    pub caption: Option<String>,
}

/// A note while its editor is open (`crate::note_edit`): the text as it stands in the
/// editor (line breaks are `\n`), the two ends of the selection in UTF-16 units (the caret is
/// at `active`), and whether the caret shows right now (it blinks).
#[derive(Clone, Debug, PartialEq)]
pub struct NoteEditView {
    pub text: String,
    pub anchor: usize,
    pub active: usize,
    pub caret_on: bool,
}

/// One row of a script fence as drawn (see `pecofence_core::script_output`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptRowView {
    pub text: String,
    pub separator: bool,
    pub todo: Option<bool>,
    /// `color=` as the script wrote it, resolved for the theme when drawn.
    pub color: Option<String>,
    pub icon: Option<String>,
    /// The script's tooltip, else what a click opens, runs or copies.
    pub tip: Option<String>,
    pub clickable: bool,
    /// A click opens a URL or a file (an arrow shows on hover).
    pub opens: bool,
    /// A double-click has an action of its own (`dblaction=`).
    pub dbl: bool,
    /// A picture (`image=`) in place of text, and how tall it is at most (DIPs).
    pub image: Option<String>,
    pub image_height: f32,
    /// `hidden=true`: nothing is drawn and the row takes no room.
    pub hidden: bool,
    /// `pane=<key>`: the rows above this one stay in place, the rows below scroll (a new key
    /// brings them back to their top).
    pub pane: Option<String>,
    /// `follow=<key>`: the row after this one is kept in the middle of the scrolling rows, each
    /// time the key changes.
    pub follow: Option<String>,
    /// A plugin row's `size` (`small` to `huge`, or `fit`), its narrow form and bold.
    pub size: Option<String>,
    pub short: Option<String>,
    pub bold: bool,
    /// A row of cells side by side (a `::` line): the fields above are not used then.
    pub cells: Vec<ScriptCellView>,
    /// A plugin's row: its pictures are limited in size, and a view of plugin rows with no text
    /// shows no hint.
    pub plugin: bool,
    /// A plugin row's parts (`pecofence_plugin_host::view::Row`): its id (clicks go to the
    /// plugin with it), pieces of one line, the text or picture blurred until the pointer is on
    /// it, a bar under the text, a chart and a drawing.
    pub id: Option<String>,
    pub spans: Vec<host_view::Span>,
    pub blur: bool,
    pub progress: Option<f32>,
    pub chart: Option<host_view::Chart>,
    pub canvas: Option<Rc<host_view::Canvas>>,
    /// A plugin row's input: `note` (the fence is a note), `line` (a one-line box) or `text` (a
    /// box of several lines).
    pub input: Option<host_view::Input>,
    /// A plugin row's entries for a right-click on it, its look under the pointer (or
    /// `"event"`: the plugin hears the pointer come and go), and whether the wheel over it is
    /// the plugin's.
    pub menu: Vec<host_view::MenuItem>,
    pub hover: Option<host_view::Hover>,
    pub wheel: bool,
    /// A plugin row's drag, as the app checked it: a press that leaves the drag threshold
    /// starts it, and the plugin hears `dragend`.
    pub drag: Option<RowDrag>,
}

/// What a drag of a plugin row carries out.
#[derive(Clone, Debug, PartialEq)]
pub enum RowDrag {
    /// A data file, by the path the plugin named, and the folder it must really be in (the
    /// plugin's data folder or a picked folder): read from the disk when the drag starts.
    File {
        path: PathBuf,
        root: PathBuf,
    },
    Text(String),
    /// An http or https link.
    Url(String),
}

/// The real path of a plugin row's file `path` when it is a file there, of a data type and
/// really inside `root` (no link leads out).
pub(crate) fn row_file(path: &Path, root: &Path) -> Option<PathBuf> {
    let real = crate::state::canonical_path(path.to_path_buf());
    let name = real.file_name()?.to_string_lossy();
    let inside = real.starts_with(crate::state::canonical_path(root.to_path_buf()));
    let data = pecofence_core::folder_write::is_data_file(&name);
    (inside && data && real.is_file()).then_some(real)
}

/// One cell of a row of cells: a button (clickable), a slider (`slider`) or text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptCellView {
    pub text: String,
    pub color: Option<String>,
    pub tip: Option<String>,
    pub clickable: bool,
    /// The slider's position, 0 to 1.
    pub slider: Option<f32>,
    pub width: Option<f32>,
    pub align: f32,
    pub checked: bool,
    pub bold: bool,
    pub gap: Option<f32>,
    pub dbl: bool,
    pub checkbox: Option<bool>,
    /// A picture in the cell (`image=`), `image_height` tall at most (DIPs).
    pub image: Option<String>,
    pub image_height: f32,
    pub fill: bool,
    pub under: bool,
    /// A plugin cell's id, and whether its text or picture is blurred until the pointer is on it.
    pub id: Option<String>,
    pub blur: bool,
    /// A plugin cell's look under the pointer, and whether the wheel over it is the plugin's.
    pub hover: Option<host_view::Hover>,
    pub wheel: bool,
    /// The cell is a text box (`input=`) of a script, drawn as one; true: it is empty and its
    /// text is the hint.
    pub field: Option<bool>,
}

/// The action of a script's text box, which the box is known by.
fn box_action(r: &pecofence_core::script_output::ScriptRow) -> Option<String> {
    match (&r.input, &r.action) {
        (Some(_), Some(pecofence_core::script_output::RowAction::Script(a))) => Some(a.clone()),
        _ => None,
    }
}

impl ScriptRowView {
    /// `text` as plain rows (an error, a hint).
    pub fn plain(text: &str) -> Vec<Self> {
        text.lines()
            .map(|t| Self {
                text: t.to_string(),
                ..Self::default()
            })
            .collect()
    }

    /// A failed run: `error` (the line that says what went wrong) in the colour of a
    /// `color=red` row, then what the script printed until it failed, as plain rows.
    pub fn failed(error: &str, output: &str) -> Vec<Self> {
        let mut rows = Vec::new();
        if !error.is_empty() {
            rows.push(Self {
                text: error.to_string(),
                color: Some("red".to_string()),
                ..Self::default()
            });
        }
        rows.extend(Self::plain(output));
        rows
    }

    /// A script's output read as rows with their parameters.
    pub fn from_output(text: &str) -> Vec<Self> {
        use pecofence_core::script_output::{RowAction, ScriptLine, parse};
        parse(text)
            .into_iter()
            .map(|line| match line {
                ScriptLine::Separator => Self {
                    separator: true,
                    ..Self::default()
                },
                ScriptLine::Cells(cells) => Self {
                    cells: cells
                        .into_iter()
                        .map(|c| ScriptCellView {
                            id: box_action(&c),
                            field: c.input.as_ref().map(String::is_empty),
                            tip: c.tooltip.clone().or_else(|| c.target().map(str::to_string)),
                            clickable: c.clickable(),
                            text: c.input.filter(|v| !v.is_empty()).unwrap_or(c.text),
                            color: c.color,
                            slider: c.slider,
                            width: c.width,
                            align: c.align,
                            checked: c.checked,
                            bold: c.bold,
                            gap: c.gap,
                            dbl: c.dbl_action.is_some(),
                            checkbox: c.checkbox,
                            image: c.image,
                            image_height: c.height.unwrap_or(96.0),
                            fill: c.fill,
                            under: c.under,
                            ..ScriptCellView::default()
                        })
                        .collect(),
                    ..Self::default()
                },
                ScriptLine::Row(r) => Self {
                    id: box_action(&r),
                    input: r.input.clone().map(|value| host_view::Input {
                        kind: "line".into(),
                        value,
                        placeholder: r.text.clone(),
                        ..host_view::Input::default()
                    }),
                    tip: r.tooltip.clone().or_else(|| r.target().map(str::to_string)),
                    clickable: r.clickable(),
                    opens: matches!(r.action, Some(RowAction::Href(_) | RowAction::Open(_))),
                    dbl: r.dbl_action.is_some(),
                    image: r.image.clone(),
                    hidden: r.hidden,
                    pane: r.pane.clone(),
                    follow: r.follow.clone(),
                    image_height: r.height.unwrap_or(96.0),
                    text: r.text,
                    separator: false,
                    todo: r.todo,
                    color: r.color,
                    icon: r.icon,
                    ..Self::default()
                },
            })
            .collect()
    }

    /// The text box of `action` among a script's `rows` shows `text`: what the user typed
    /// there, until the script prints again.
    pub fn set_typed(rows: &mut [Self], action: &str, text: &str) {
        for row in rows {
            if row.id.as_deref() == Some(action)
                && let Some(input) = &mut row.input
            {
                input.value = text.to_string();
            }
            let boxes = row.cells.iter_mut().filter(|c| c.field.is_some());
            for cell in boxes.filter(|c| c.id.as_deref() == Some(action)) {
                cell.text = text.to_string();
                cell.field = Some(text.is_empty());
            }
        }
    }
}

/// One tab of a tabbed fence window (Fences 6): another fence shown inside this window.
#[derive(Clone, Debug)]
pub struct TabView {
    pub id: FenceId,
    /// A portal tab's current folder (where files dropped on its pill land); None = desktop.
    pub folder: Option<PathBuf>,
    pub title: String,
    pub color: Option<[u8; 3]>,
    pub title_size: u8,
    pub title_color: Option<ColorF>,
    /// A folder portal whose title icon is shown: the tab pill carries the folder glyph.
    pub folder_icon: bool,
    /// A folder portal shown inside a subfolder: while it is the shown tab, its folder glyph is
    /// the up button.
    pub up_button: bool,
    /// The window shows on some virtual desktops only: the pill carries the Task View glyph.
    pub desktop_icon: bool,
    /// Items and files can be dropped on its pill (not on a smart fence's).
    pub takes_drops: bool,
}

type ViewCell = Rc<RefCell<Option<FenceViewState>>>;
