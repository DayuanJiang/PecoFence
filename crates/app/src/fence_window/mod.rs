//! A fence window: composition-backed, never activated, anchored above the desktop.
//!
//! Visual tree: root → chrome panel (full window: backdrop, title, stroke) + content panel
//! (below the title bar; its surface clips the icon grid naturally).

use crate::anchor::{self, AnchorCell};
use crate::commands::{
    Command, CommandQueue, DesktopDrop, DropPlace, TransferMode, WM_APP_DESKTOP_SHAPE,
    WM_APP_DOCK_HAND_OVER, WM_APP_FADE_DONE, WM_APP_SCRIPT_PICTURE, WM_APP_SET_VISIBLE,
    WM_APP_TAB_RAIL, WM_APP_TAB_SWAP_DONE, WM_APP_UNMINIMIZE, WM_APP_ZOOM_PRESS,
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
    Backdrop, BackdropCrop, ContentDraw, CornerMark, EmptyAction, FenceChrome, FenceStyle,
    GroupHeaderDraw, HeaderColumn, ItemCell, RAIL_BOTTOM, RAIL_COLLAPSED_BOTTOM, RAIL_ROW_H,
    RAIL_ROW_INSET, RAIL_ROW_RIGHT, RAIL_TOP, RowCell, RowColumns, RowsDraw, ScrollbarDraw,
    StripClip, TabDraw, TitleDeco, TitleState,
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
mod box_edit;
mod consts;
mod desktop_layout;
mod dnd;
mod dock;
mod frame;
mod group;
mod handler;
mod hit;
mod items;
mod note_text;
mod render;
mod roll;
mod scroll;
mod selection;
mod snap;
mod state;
mod tabs;
#[cfg(test)]
mod tests;
mod tooltip;
mod web;
mod window_drag;
mod zoom;

pub(crate) use handler::found_file_drag_out;

pub use api::FenceWindow;
pub use box_edit::BoxDo;
pub use dnd::{filter_folder_paths, shell_drop_landed};
pub use dock::DOCK_STRIP_CLASS;
pub use frame::FrameHandle;
pub use hit::view_after_click;
pub(crate) use roll::left_for_width;
pub use state::{DesktopArea, PluginDrops, WindowsIconPlaces};

use self::consts::*;
use self::dnd::*;
use self::group::*;
use self::hit::*;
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
    /// 闲置时的不透明度 (`idleOpacity`): what a fence nobody uses fades to; 1 = never.
    pub idle_opacity: std::cell::Cell<f32>,
    /// Temporary readability backing while fences float over other applications.
    pub floating: std::cell::Cell<bool>,
    pub hover_peek: std::cell::Cell<bool>,
    pub snapping: std::cell::Cell<bool>,
    /// Gap kept to other fences and the work-area edges while snapping, in DIPs
    /// (`snapping.gapPx`).
    pub snap_gap_dip: std::cell::Cell<f32>,
    /// Resizing keeps whole icon columns and rows (`snapping.sizeToCells`).
    pub size_to_cells: std::cell::Cell<bool>,
    /// Alignment guides while dragging / resizing with snapping on (`snapping.guideLines`).
    pub guide_lines: std::cell::Cell<bool>,
    /// 允许栅栏重叠 (`snapping.allowOverlap`): a fence stays where it is let go, on another
    /// one too, and an edge dragged by hand does not stop at a neighbour.
    pub allow_overlap: std::cell::Cell<bool>,
    pub backdrop: std::cell::Cell<BackdropMode>,
    /// Rolled fences expand on a single title click (hover peek off while set).
    pub click_to_expand: std::cell::Cell<bool>,
    /// How long the pointer rests on a rolled fence before it expands, and on a tab before
    /// the hover switch (`rollUp.hoverSpeed`).
    pub hover_speed: std::cell::Cell<pecofence_core::HoverSpeed>,
    /// How long a fence takes to open and to roll up (`rollUp.rollSpeed`).
    pub roll_speed: std::cell::Cell<pecofence_core::RollSpeed>,
    /// The same two for docked fences, in ms (`rollUp.dockWaitMs`, `rollUp.dockSlideMs`).
    pub dock_wait_ms: std::cell::Cell<u32>,
    pub dock_slide_ms: std::cell::Cell<u32>,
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
    /// The docked fence a hover opened last, and where the strips of its edge begin (screen x):
    /// the next one there takes its place at once (`dock.rs`).
    pub dock_open: std::cell::Cell<Option<(HWND, i32)>>,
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
    /// Window top the pass gave it, and for a fence that opened upward the bottom edge too:
    /// that is the edge its height keeps.
    pub top: i32,
    pub bottom: Option<i32>,
    /// How far below its resting top that is (negative: above it).
    pub dy: i32,
    /// The fences that pushed it, directly or through the ones in between.
    pub by: Vec<HWND>,
    /// The work-area edge stopped it short of where the push wanted it (it still overlaps the
    /// fence that pushed it), and the largest shift (px) of this push so far: for the log lines.
    pub blocked: bool,
    pub max_dy: i32,
}

impl Pushed {
    /// `hwnd` at `rect` is still where the pass put it, so its shift stands: by its top, or
    /// by its bottom edge for a fence that opened upward (its top moves with its height).
    pub fn is_at(&self, hwnd: HWND, rect: &RECT) -> bool {
        self.hwnd == hwnd && (self.top == rect.top || self.bottom == Some(rect.bottom))
    }
}

/// A window in the system move / size loop and, for a title drag, the selection moving along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeMove {
    pub hwnd: HWND,
    pub moving: bool,
    pub group: Vec<HWND>,
}

impl Behavior {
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
        if let Ok(mut guides) = self.drag_guides.try_borrow_mut()
            && let Some(guides) = guides.as_mut()
        {
            more |= guides.tick(now);
        }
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
    /// 「悬停等待时间」, or the short wait once a hover has expanded a rolled fence.
    /// With whether it is the short wait, which counts only while the pointer rests
    /// (`handler::arm_peek_open`). So does every wait on the strip of a `docked` fence.
    pub fn peek_open_wait(&self, hwnd: HWND, docked: bool) -> (u32, bool) {
        self.note_rolled_title_pointer(true);
        // (The pointer on a strip beside that of an open docked fence.)
        let edge = window::window_rect(hwnd).left;
        let quick = self.roll_quick.get() || self.dock_open.get().is_some_and(|o| o.1 == edge);
        let ms = tab_hover_wait_ms(self.open_wait_ms(docked), quick);
        tracing::debug!(ms, quick, docked, "hover expand armed");
        (ms, quick || docked)
    }

    /// The first wait before a rolled fence opens, under the pointer or a dragged file.
    pub fn open_wait_ms(&self, docked: bool) -> u32 {
        if docked {
            self.dock_rest_ms()
        } else {
            self.hover_open_ms()
        }
    }

    /// `dock_wait_ms` less the three frames that pass before the slide is seen (`dock_step`):
    /// the fence comes when the wait is over.
    pub fn dock_rest_ms(&self) -> u32 {
        self.dock_wait_ms.get() - self.dock_frames_ms()
    }

    /// The time of those three frames, or all of the wait when it is shorter.
    pub fn dock_frames_ms(&self) -> u32 {
        let frames = 3 * pecofence_platform::frameclock::refresh_interval();
        self.dock_wait_ms.get().min(frames.as_millis() as u32)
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
        if let Some(p) = self.pushed.borrow().iter().find(|p| p.is_at(hwnd, &rect)) {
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

/// The snapping gap (`snapping.gapPx`, DIPs) in device px at `scale`, rounded. Every place
/// that lines fences up takes it from here: cut off in some and rounded in others, a fence
/// moved next to another sat 1 px closer than one sized to it (a gap of 3 at 150 %). A gap under
/// 1 DIP (`snapping.onePixelGap`) is one device px at every scale.
pub fn snap_gap_px(gap_dip: f32, scale: f32) -> i32 {
    if gap_dip > 0.0 && gap_dip < 1.0 {
        return 1;
    }
    (gap_dip * scale).round() as i32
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
            &mut snapped,
            HWND::default(),
            snap_gap_px(behavior.snap_gap_dip.get(), scale),
            (SNAP_DIST_DIP as f32 * scale) as i32,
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
    /// Last write time (Unix seconds) and size in bytes, for the details columns.
    pub mtime: i64,
    pub size: u64,
    /// The mark of a cloud file on its icon (`shell::cloud_mark`), and whether the icon is a
    /// shortcut that shows its arrow: the mark then stands beside the arrow.
    pub cloud: Option<(pecofence_platform::shell::CloudMark, bool)>,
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

impl ItemView {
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
            mtime,
            size,
            cloud: None,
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
    /// A light plugin's view: the number of the plugin's start (0 for a script's output). A
    /// press made on the view of an earlier start does nothing in a later one's.
    pub run: u32,
    /// A light plugin with a handler for `keydown`: the keys PecoFence does not keep go to it,
    /// and the fence's window has no input method.
    pub keys: bool,
    /// A light plugin with a handler for `dblclick`: the second press of a double-click on a
    /// row is the double-click. Without one it is a press as any other, and its release a
    /// click: quick presses on a counter all count.
    pub dblclick: bool,
    /// The view of a light plugin that declares less than PecoFence 0.5.7: its rows keep the
    /// sizes 0.5.6 gave them (a box's padding, the distance of rows, a to-do row one line of
    /// text), so that in a fence sized for it nothing is taller and no line wraps earlier.
    pub old_sizes: bool,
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

impl ScriptView {
    /// Whether the view holds a control: a box, a drop-down, a button, a slider, another of
    /// HTML's inputs, or a plate (a card, a chip, a text with a background of its own); or a
    /// plugin's grey text, the weakest a view has (over a wallpaper's bright part the passed
    /// row of a countdown read at 2.1 : 1 and next month's days of a calendar at 2.7 : 1). The
    /// backing behind a fence's rows is for such a view; a view of plain rows, text pieces
    /// and to-dos has none and looks as the note, clock and folder fences beside it.
    pub fn has_controls(&self) -> bool {
        let live = self.rows.iter().enumerate().filter(|(_, r)| !r.hidden);
        live.into_iter().any(|(at, r)| {
            let cell = |c: &ScriptCellView| {
                c.slider.is_some() || c.button.is_some() || c.control.is_some()
            };
            // A plate is a background with something on it. An empty box with one is a rule
            // line or a colour mark, and `transparent` paints nothing.
            let paints = |c: &str| !c.trim().eq_ignore_ascii_case("transparent");
            let filled = |s: &host_view::Style| {
                s.background.as_deref().is_some_and(paints) || s.background_image.is_some()
            };
            let holds = !r.text.is_empty()
                || !r.spans.is_empty()
                || (self.rows.get(at + 1)).is_some_and(|next| next.parent == Some(at));
            r.input.as_ref().is_some_and(|i| i.kind != "note")
                || r.cells.iter().any(cell)
                || (holds && r.style.as_ref().is_some_and(filled))
                || (r.plugin && grey_text(r))
        })
    }

    /// [`Self::has_controls`] for the view that follows one for which it was `was`: a view
    /// that shows nothing yet (正在运行…, a plugin that starts again) keeps it, so the backing
    /// does not go and come back between two views with controls.
    pub fn controls_after(&self, was: bool) -> bool {
        if self.quiet { was } else { self.has_controls() }
    }
}

/// Whether a plugin's row shows a text in grey (`color: "gray"`, a style's `GrayText`): its
/// own, a cell's, a piece's or a drawing's.
fn grey_text(r: &ScriptRowView) -> bool {
    let grey = |c: &Option<String>| {
        let c = c.as_deref().unwrap_or_default().trim().to_ascii_lowercase();
        matches!(c.as_str(), "gray" | "grey" | "graytext")
    };
    let styled = |s: &Option<host_view::Style>| s.as_ref().is_some_and(|s| grey(&s.color));
    fn drawn(steps: &[host_view::Step], grey: &dyn Fn(&Option<String>) -> bool) -> bool {
        let inside = |s: &host_view::Step| drawn(s.g.as_deref().unwrap_or_default(), grey);
        (steps.iter()).any(|s| (s.text.is_some() && grey(&s.color)) || inside(s))
    }
    grey(&r.color)
        || styled(&r.style)
        || r.cells.iter().any(|c| grey(&c.color))
        || (r.spans.iter()).any(|s| grey(&s.color) || styled(&s.style))
        || (r.canvas.as_ref()).is_some_and(|c| drawn(&c.draw, &grey))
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
    /// The user may drag the row to another place among its siblings (`draggable`).
    pub draggable: bool,
    /// A region that scrolls by itself in which a row is followed (`follow`): it stays at its
    /// end while it stands there.
    pub sticks: bool,
    /// A row inside a container (a plugin row with `children`): its container's place in the
    /// rows. A container's rows follow it. `key`: of a top-level container, a number that
    /// changes with what places its boxes. `style`: the row's CSS style.
    pub parent: Option<usize>,
    pub container: bool,
    pub key: u64,
    pub style: Option<host_view::Style>,
    /// A script's row: the line of the output it was read from, and which of the line's cells
    /// stands first in it (a line with a text box is several rows).
    pub source: (usize, usize),
}

/// Where a row that is dragged among its siblings would go: the line shows at the top of row
/// `row` (`below`: at its bottom, after the last sibling), and the row would then stand before
/// row `before` (None: at the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReorderGap {
    pub row: usize,
    pub below: bool,
    pub before: Option<usize>,
}

/// The gap nearest to height `y` for row `dragged` of `rows` among its siblings (the rows of
/// its container, or the top-level rows) that take the pointer: `area` gives a row's top and
/// bottom as drawn. None where the row stands already (above itself or above the sibling
/// after it), or when it has no sibling.
pub fn reorder_gap(
    rows: &[ScriptRowView],
    area: impl Fn(usize) -> Option<(f32, f32)>,
    dragged: usize,
    y: f32,
) -> Option<ReorderGap> {
    let parent = rows.get(dragged)?.parent;
    let siblings: Vec<(usize, (f32, f32))> = (0..rows.len())
        .filter(|&i| rows[i].parent == parent)
        .filter_map(|i| Some((i, area(i)?)))
        .collect();
    let at = siblings.iter().position(|(i, _)| *i == dragged)?;
    // Above the first sibling whose middle is under the pointer, else after the last one.
    let to = (siblings.iter()).position(|(_, (top, bottom))| y < (top + bottom) / 2.0);
    let to = to.unwrap_or(siblings.len());
    if to == at || to == at + 1 {
        return None;
    }
    Some(match siblings.get(to) {
        Some((row, _)) => ReorderGap {
            row: *row,
            below: false,
            before: Some(*row),
        },
        None => ReorderGap {
            row: siblings.last()?.0,
            below: true,
            before: None,
        },
    })
}

/// A row's or a cell's colour as drawn on a dark or a light plate. A plugin's may say how
/// opaque it is; a script's is a name or `#rrggbb`.
pub(crate) fn script_color(
    plugin: bool,
    color: &Option<String>,
    dark: bool,
) -> Option<pecofence_render::ColorF> {
    use pecofence_core::script_output::{color_rgb, plugin_rgba};
    let color = color.as_deref()?;
    let [r, g, b, a] = match plugin {
        true => plugin_rgba(color, dark)?,
        false => color_rgb(color, dark).map(|[r, g, b]| [r, g, b, 0xFF])?,
    };
    Some(pecofence_render::ColorF::from_rgba8(r, g, b, a))
}

/// What a thing of a script fence that takes a click is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetKind {
    /// A row (a container is one).
    Row,
    /// A cell of a row of cells.
    Cell,
    /// A row's text box.
    Input,
    /// A piece of a row's text that takes a click (`id` or `href`).
    Piece,
    /// A step of a row's drawing that has an id.
    Shape,
}

/// One thing of one view of a script fence: what a press, a tip, an open text box and a
/// click that waits for the app stand on. The view may be another by the time they act (a
/// plugin shows a new one up to ten times a second), so the thing is looked up again in the
/// rows of that moment ([`resolve_target`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScriptTarget {
    /// The start of the plugin whose view it was in ([`ScriptView::run`]).
    pub run: u32,
    pub kind: TargetKind,
    /// Its id as a hash; None when it has none.
    pub id: Option<u64>,
    /// Where it stood: the row and the cell (a plain row's cell is 0; the row itself stands
    /// after its last cell, and its pieces after that).
    pub row: usize,
    pub cell: usize,
}

/// The kind and the id of what stands at `row`, `cell` of `rows`.
fn target_at(rows: &[ScriptRowView], row: usize, cell: usize) -> Option<(TargetKind, Option<u64>)> {
    let hash = |id: &Option<String>| {
        id.as_ref().map(|id| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut h);
            h.finish()
        })
    };
    let r = rows.get(row)?;
    // A step of the row's drawing stands after the pieces; it is known by its id.
    if cell > r.cells.len() + r.spans.len() {
        let step = (r.canvas.as_ref()?.draw).get(cell - r.cells.len() - r.spans.len() - 1)?;
        return Some((TargetKind::Shape, hash(&step.id)));
    }
    // A piece is known by its id, else by its address.
    if cell > r.cells.len() {
        let piece = r.spans.get(cell - r.cells.len() - 1)?;
        let id = if piece.id.is_some() {
            &piece.id
        } else {
            &piece.href
        };
        return Some((TargetKind::Piece, hash(id)));
    }
    let line = r.input.as_ref().filter(|i| i.is_field());
    Some(match (r.cells.get(cell), line) {
        (Some(c), _) => (TargetKind::Cell, hash(&c.id)),
        (None, Some(line)) => (TargetKind::Input, hash(&line.id)),
        (None, None) => (TargetKind::Row, hash(&r.id)),
    })
}

/// The id of what stands at `row`, `cell` of `rows`, as a pointer event names it: the cell's,
/// the row's (also for its text box), the piece's, the drawn shape's.
pub fn target_id(rows: &[ScriptRowView], row: usize, cell: usize) -> Option<String> {
    let r = rows.get(row)?;
    let after = cell.checked_sub(r.cells.len() + 1);
    match (r.cells.get(cell), after) {
        (Some(c), _) => c.id.clone(),
        (None, None) => r.id.clone(),
        (None, Some(p)) => match r.spans.get(p) {
            Some(piece) => piece.id.clone(),
            None => (r.canvas.as_ref()?.draw).get(p - r.spans.len())?.id.clone(),
        },
    }
}

/// What a region that scrolls by itself keeps its place by: its id, else its row's place.
pub fn region_key(row: &ScriptRowView, at: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match &row.id {
        Some(id) => id.hash(&mut h),
        None => at.hash(&mut h),
    }
    h.finish()
}

/// What stands at `row`, `cell` of the rows of run `run`, as a target.
pub fn script_target(run: u32, rows: &[ScriptRowView], row: usize, cell: usize) -> ScriptTarget {
    let (kind, id) = target_at(rows, row, cell).unwrap_or((TargetKind::Row, None));
    ScriptTarget {
        run,
        kind,
        id,
        row,
        cell,
    }
}

/// Where target `t` stands in `rows`, the rows of run `run` now: the row and the cell. A thing
/// with an id is found by its kind and id: the only one, or among several the one at its old
/// place, else the first. When no thing has its id, or it has none, the thing at its old
/// place is it when that is of its kind and has no id either. None: the thing is gone (a
/// press on it is cancelled), or the plugin was started again since.
pub fn resolve_target(
    run: u32,
    rows: &[ScriptRowView],
    t: &ScriptTarget,
) -> Option<(usize, usize)> {
    if run != t.run {
        return None;
    }
    let here = target_at(rows, t.row, t.cell);
    if t.id.is_some() {
        if here == Some((t.kind, t.id)) {
            return Some((t.row, t.cell));
        }
        // A row's cells; the row itself (and its text box) stands after its last cell, its
        // pieces after that.
        let parts = |r: &ScriptRowView| match t.kind {
            TargetKind::Cell => 0..r.cells.len(),
            TargetKind::Piece => r.cells.len() + 1..r.cells.len() + 1 + r.spans.len(),
            TargetKind::Shape => {
                let from = r.cells.len() + 1 + r.spans.len();
                from..from + r.canvas.as_ref().map_or(0, |c| c.draw.len())
            }
            _ => r.cells.len()..r.cells.len() + 1,
        };
        let mut all =
            (rows.iter().enumerate()).flat_map(|(row, r)| parts(r).map(move |cell| (row, cell)));
        if let Some(at) =
            all.find(|&(row, cell)| target_at(rows, row, cell) == Some((t.kind, t.id)))
        {
            return Some(at);
        }
    }
    (here == Some((t.kind, None))).then_some((t.row, t.cell))
}

/// The row that row `at` of `rows` stands for when the pointer is on it: `at` itself when
/// `has` holds for it, else the first container upward from it for which it holds. A row of a
/// container that has no click, tip, menu or `hover: "event"` of its own hands the pointer to
/// its container.
pub fn row_up(
    rows: &[ScriptRowView],
    at: usize,
    has: impl Fn(&ScriptRowView) -> bool,
) -> Option<usize> {
    let mut at = Some(at);
    while let Some(i) = at {
        let row = rows.get(i)?;
        if has(row) {
            return Some(i);
        }
        // A container stands before its rows.
        at = row.parent.filter(|p| *p < i);
    }
    None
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
    /// The cell stands for a plugin row's input of one of HTML's types.
    pub control: Option<Control>,
    /// The cell is HTML's input of type `button` or `submit`, drawn as a button of this kind.
    pub button: Option<pecofence_render::fence_chrome::ButtonKind>,
    /// A button's own height in DIPs (its style's `height`); 0: a control's.
    pub line: f32,
    /// A button's own corner radius (its style's `borderRadius`) and the size of its icon
    /// (its style's `fontSize`; 0: the usual one).
    pub radius: Option<f32>,
    pub glyph: f32,
    /// A plugin's cell that takes a click and has no look of its own: a command's quiet
    /// plate, a glyph's square under the pointer, or neither.
    pub shape: pecofence_render::fence_chrome::CellShape,
}

/// A plugin row's input that is drawn as a cell, with what its events carry.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// `checkbox`: a click turns it over.
    Checkbox,
    /// `checkbox` with `switch`: a check box drawn as a switch.
    Switch,
    /// `range`: a slider from `min` to `max` in steps of `step`.
    Range { min: f64, max: f64, step: f64 },
    /// `radio`: one of the inputs of its `name` is chosen; its `value` and its own id.
    Radio {
        name: Option<String>,
        value: String,
        id: Option<String>,
    },
    /// `color`: its value (`#rrggbb`), shown as a swatch; a click opens Windows' dialog.
    Color(String),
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
        let mut rows = Vec::new();
        for (line, (source, parsed)) in text.lines().zip(parse(text)).enumerate() {
            let row = match parsed {
                ScriptLine::Separator => Self {
                    separator: true,
                    ..Self::default()
                },
                ScriptLine::Cells(cells) if cells.iter().any(|c| c.input.is_some()) => {
                    let boxes = Self::line_of_boxes(cells, line, source, rows.len());
                    rows.extend(boxes);
                    continue;
                }
                ScriptLine::Cells(cells) => Self {
                    cells: cells.into_iter().map(script_cell).collect(),
                    ..Self::default()
                },
                ScriptLine::Row(r) => Self {
                    tip: r.tooltip.clone().or_else(|| r.target().map(str::to_string)),
                    clickable: r.clickable(),
                    opens: matches!(r.action, Some(RowAction::Href(_) | RowAction::Open(_))),
                    dbl: r.dbl_action.is_some() && r.input.is_none(),
                    input: script_box(&r),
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
            };
            rows.push(Self {
                source: (line, 0),
                ..row
            });
        }
        rows
    }

    /// Line `line` of a script's output, a row of cells with a text box in it, as the rows from
    /// place `at` on: a text box is a row of its own in a view, so the line is a container as a
    /// light plugin's (a CSS flexbox) that holds the boxes, and the cells between them as rows
    /// of cells. `source` is the line as printed.
    fn line_of_boxes(
        cells: Vec<pecofence_core::script_output::ScriptRow>,
        line: usize,
        source: &str,
        at: usize,
    ) -> Vec<Self> {
        use host_view::{Len, Style};
        use pecofence_core::script_output::ScriptRow;
        use std::hash::{Hash, Hasher};
        // DIPs at the normal text size: from one thing's edge to the next one's, and how far a
        // button's plate reaches past its text.
        const GAP: f32 = 8.0;
        const PLATE: f32 = 7.0;
        const LEAST: f32 = 60.0;
        let dip = |v: f32| Len::Rem(v / pecofence_render::fence_chrome::TOOL_TEXT_SIZES[1]);
        let stretches = |c: &ScriptRow| c.fill || c.slider.is_some();
        let plate = |c: &ScriptRow| match c.input.is_none() && c.clickable() {
            true => PLATE,
            false => 0.0,
        };
        let mut key = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut key);
        let mut rows = vec![Self {
            container: true,
            key: key.finish(),
            source: (line, 0),
            style: Some(Style {
                // Without a cell that stretches the line goes on under itself in a narrow fence,
                // as every row of cells.
                wrap: u8::from(!cells.iter().any(stretches)),
                gap: [dip(GAP), Len::Auto],
                align_items: 3,
                ..Style::default()
            }),
            ..Self::default()
        }];
        let mut first = 0;
        while let Some(c) = cells.get(first) {
            let input = script_box(c);
            let end = match &input {
                Some(_) => first + 1,
                None => (cells.iter().skip(first).position(|c| c.input.is_some()))
                    .map_or(cells.len(), |n| first + n),
            };
            let (group, last) = (&cells[first..end], &cells[end - 1]);
            let after =
                (cells.get(end)).map(|next| last.gap.unwrap_or(GAP + plate(last) + plate(next)));
            let grow = group.iter().filter(|c| stretches(c)).count() as f32;
            let mut style = Style {
                grow: Some(grow),
                margin: [None, after.map(dip), None, None],
                ..Style::default()
            };
            let mut row = Self {
                parent: Some(at),
                source: (line, first),
                ..Self::default()
            };
            if input.is_some() {
                style.min_width = dip(c.width.map_or(LEAST, |w| w.min(LEAST)));
                match c.fill {
                    true => style.basis = Len::Px(0.0),
                    false => style.width = c.width.map_or(Len::Auto, dip),
                }
                row.clickable = true;
                row.tip = c.tooltip.clone();
                row.color = c.color.clone();
                row.bold = c.bold;
                row.input = input;
            } else {
                row.cells = group.iter().cloned().map(script_cell).collect();
            }
            rows.push(Self {
                style: Some(style),
                ..row
            });
            first = end;
        }
        rows
    }

    /// The text box of `action` among a script's `rows` shows `text`: what the user typed
    /// there, until the script prints again.
    pub fn set_typed(rows: &mut [Self], action: &str, text: &str) {
        let boxes = rows.iter_mut().filter_map(|r| r.input.as_mut());
        for input in boxes.filter(|i| i.id.as_deref() == Some(action)) {
            input.value = text.to_string();
        }
    }
}

/// The most a script's text box takes (UTF-16 units): the script prints it back in its output,
/// up to nine characters for one when it is percent-encoded, and the output has a limit.
const MAX_SCRIPT_INPUT: usize = 500;

/// The text box of a script's row or cell (`input=`): a light plugin's one-line input, known by
/// its action. None for a row or cell without one.
fn script_box(r: &pecofence_core::script_output::ScriptRow) -> Option<host_view::Input> {
    let Some(pecofence_core::script_output::RowAction::Script(action)) = &r.action else {
        return None;
    };
    Some(host_view::Input {
        kind: "line".into(),
        id: Some(action.clone()),
        value: r.input.clone()?,
        placeholder: r.text.clone(),
        max: Some(MAX_SCRIPT_INPUT),
        ..host_view::Input::default()
    })
}

/// A cell of a script's row of cells.
fn script_cell(c: pecofence_core::script_output::ScriptRow) -> ScriptCellView {
    ScriptCellView {
        tip: c.tooltip.clone().or_else(|| c.target().map(str::to_string)),
        clickable: c.clickable(),
        text: c.text,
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
    /// A tool (小工具): it holds no icons.
    pub tool: bool,
}

type ViewCell = Rc<RefCell<Option<FenceViewState>>>;
