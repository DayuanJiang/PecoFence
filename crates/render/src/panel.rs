//! A sprite visual backed by a Direct2D drawing surface, sized in physical pixels and drawn
//! in device-independent pixels.

use crate::comp;
use crate::stack::RenderStack;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use windows_canvas::{
    DrawingSession, ID2D1DeviceContext, Matrix3x2, Rect, check_device_lost, is_device_lost,
};
use windows_composition::{
    CompositionDrawingSurface, CompositionGraphicsDevice, Compositor, SpriteVisual,
};
use windows_core::{Interface, Result};

/// Clip control for the surface being drawn (see [`Panel::draw_ex`]). windows-canvas has no
/// clip API, so this reaches the device context behind the session.
pub struct Clip<'a> {
    context: &'a ID2D1DeviceContext,
}

impl Clip<'_> {
    /// Runs `f` with drawing clipped to `rect` (DIPs, the same space as the session's drawing
    /// calls); the clip is popped afterwards even when `f` fails.
    pub fn scoped(&self, rect: &Rect, f: impl FnOnce() -> Result<()>) -> Result<()> {
        let _clip = pecofence_platform::d2d::push_axis_aligned_clip(
            self.context,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
        )?;
        f()
    }
}

/// Ends the surface draw only on the panic path (mirrors the windows-canvas composition bridge).
struct EndDrawGuard<'a>(&'a CompositionDrawingSurface);

impl Drop for EndDrawGuard<'_> {
    fn drop(&mut self) {
        let _ = self.0.end_draw();
    }
}

thread_local! {
    /// Surfaces that `Panel::resize` took off their visual while their last update was still
    /// waiting for the composition commit, each with the commit batch of that update.
    static RETIRED: RefCell<Vec<(CompositionDrawingSurface, comp::CompositionCommitBatch)>> =
        const { RefCell::new(Vec::new()) };
}

/// Releases the retired surfaces whose last update has been committed.
pub fn release_retired_surfaces() {
    RETIRED.with(|r| {
        if let Ok(mut r) = r.try_borrow_mut() {
            r.retain(|(_, batch)| !batch.IsEnded().unwrap_or(true));
        }
    });
}

/// One draw of a panel, for who keeps what it drew with (`TextShadows`).
#[derive(Clone)]
pub(crate) struct Shown {
    /// The panel's last whole draw.
    whole: Weak<Cell<u64>>,
    draw: u64,
}

impl Shown {
    /// The panel still shows what this draw left there: it lives, and nothing cleared it since.
    pub(crate) fn still(&self) -> bool {
        self.whole.upgrade().is_some_and(|w| self.draw >= w.get())
    }
}

thread_local! {
    static DRAWS: Cell<u64> = const { Cell::new(0) };
    static DRAWING: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// Runs `draw`, a draw of all or a part of the panel whose last whole draw `whole` holds.
pub(crate) fn numbered<R>(whole: &Rc<Cell<u64>>, all: bool, draw: impl FnOnce() -> R) -> R {
    let number = DRAWS.get() + 1;
    DRAWS.set(number);
    if all {
        whole.set(number);
    }
    let shown = Shown {
        whole: Rc::downgrade(whole),
        draw: number,
    };
    DRAWING.set(Some(shown));
    let result = draw();
    DRAWING.set(None);
    result
}

/// The panel draw that runs now.
pub(crate) fn drawing() -> Option<Shown> {
    DRAWING.with_borrow(Clone::clone)
}

pub struct Panel {
    pub visual: SpriteVisual,
    /// Replaced by `resize` and by a full redraw that comes before the last update was
    /// committed (`fresh_surface_if_pending`).
    surface: RefCell<CompositionDrawingSurface>,
    width_px: i32,
    height_px: i32,
    /// Make the replacement surface and its brush in `resize`.
    graphics: CompositionGraphicsDevice,
    compositor: Compositor,
    raw_compositor: comp::Compositor,
    /// The commit batch of the last draw; until it has ended, that update is still pending.
    drawn_in: RefCell<Option<comp::CompositionCommitBatch>>,
    /// Counts the times the surface lost what was drawn on it (a new size, a new surface):
    /// who keeps part of an earlier draw (`scroll`, `draw_part`) checks it.
    generation: u32,
    /// The fences are drawn without a graphics card (`RenderStack::software`): only there a
    /// whole redraw over a pending update gets a new surface (`fresh_surface_if_pending`).
    software: bool,
    /// The number of the last whole draw ([`Shown`]).
    whole: Rc<Cell<u64>>,
}

impl Panel {
    pub fn new(stack: &RenderStack) -> Result<Self> {
        let surface = stack.graphics().create_drawing_surface(1.0, 1.0)?;
        let visual = stack.compositor.create_sprite_visual();
        visual.set_brush(&stack.compositor.create_surface_brush(&surface));
        visual.set_size(1.0, 1.0);
        Ok(Self {
            visual,
            surface: RefCell::new(surface),
            width_px: 1,
            height_px: 1,
            graphics: stack.graphics(),
            compositor: stack.compositor.clone(),
            raw_compositor: stack.compositor.as_raw().cast()?,
            drawn_in: RefCell::new(None),
            generation: 0,
            software: stack.software(),
            whole: Rc::default(),
        })
    }

    pub fn size_px(&self) -> (i32, i32) {
        (self.width_px, self.height_px)
    }

    /// See the field: another number means that the surface holds nothing of earlier draws.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Replaces the backing surface with one from the (rebuilt) graphics device, keeping the
    /// visual in place. Contents must be redrawn afterwards.
    pub fn recreate(&mut self, stack: &RenderStack) -> Result<()> {
        let surface = stack
            .graphics()
            .create_drawing_surface(self.width_px as f32, self.height_px as f32)?;
        self.visual
            .set_brush(&stack.compositor.create_surface_brush(&surface));
        *self.surface.get_mut() = surface;
        self.graphics = stack.graphics();
        self.drawn_in.get_mut().take();
        self.generation = self.generation.wrapping_add(1);
        self.software = stack.software();
        Ok(())
    }

    /// Resizes the backing surface (physical pixels). Contents must be redrawn afterwards.
    ///
    /// A surface drawn earlier in the same composition batch is not resized. When such a
    /// pending update is thrown away (by `Resize`, or by dropping the surface) and the panel is
    /// drawn again before the commit, DirectComposition keeps the update's GPU memory for as
    /// long as the graphics device lives: one surface's worth per relayout, where a fence
    /// redraws for its new icon size and then snaps to whole cells. The panel gets a new
    /// surface instead, and the old one is released once its update has been committed.
    pub fn resize(&mut self, width_px: i32, height_px: i32) -> Result<bool> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        if (width_px, height_px) == (self.width_px, self.height_px) {
            return Ok(false);
        }
        release_retired_surfaces();
        let pending = self
            .drawn_in
            .get_mut()
            .take()
            .filter(|batch| !batch.IsEnded().unwrap_or(true));
        if let Some(batch) = pending {
            let surface = self
                .graphics
                .create_drawing_surface(width_px as f32, height_px as f32)?;
            self.visual
                .set_brush(&self.compositor.create_surface_brush(&surface));
            let old = std::mem::replace(self.surface.get_mut(), surface);
            RETIRED.with(|r| r.borrow_mut().push((old, batch)));
            tracing::debug!(
                width_px,
                height_px,
                "surface replaced: its update is not committed yet"
            );
        } else {
            self.surface.get_mut().resize(width_px, height_px)?;
        }
        self.visual.set_size(width_px as f32, height_px as f32);
        self.width_px = width_px;
        self.height_px = height_px;
        self.generation = self.generation.wrapping_add(1);
        Ok(true)
    }

    /// Redraws the whole surface. `draw` receives the session with a DIP transform applied
    /// for `dpi`, plus the surface size in DIPs. Returns `Ok(false)` on device loss.
    pub fn draw(
        &self,
        dpi: u32,
        draw: impl FnOnce(&DrawingSession<'_>, f32, f32) -> Result<()>,
    ) -> Result<bool> {
        self.draw_ex(dpi, |session, _clip, w, h| draw(session, w, h))
    }

    /// [`Panel::draw`] plus a [`Clip`] handle for the callback. Same BeginDraw/EndDraw bracket
    /// and device-loss classification as `CanvasCompositionExt::draw`, done here because that
    /// bridge keeps the device context private.
    pub fn draw_ex(
        &self,
        dpi: u32,
        draw: impl FnOnce(&DrawingSession<'_>, &Clip<'_>, f32, f32) -> Result<()>,
    ) -> Result<bool> {
        self.draw_in(dpi, None, draw)
    }

    /// Moves what the surface shows inside `rect` (px: left, top, right, bottom) by `dy` px
    /// (a scroll): the strip that came free is drawn next with [`Panel::draw_part`].
    /// `Ok(false)` on device loss.
    pub fn scroll(&self, rect: [i32; 4], dy: i32) -> Result<bool> {
        match self.surface.borrow().scroll(rect, 0, dy) {
            Ok(()) => Ok(true),
            Err(e) if is_device_lost(e.code()) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// [`Panel::draw_ex`] for the pixels `rect` (left, top, right, bottom) only: the callback
    /// draws as for the whole surface, what falls outside the rectangle is clipped away, and
    /// the rest of the surface keeps what it shows.
    pub fn draw_part(
        &self,
        dpi: u32,
        rect: [i32; 4],
        draw: impl FnOnce(&DrawingSession<'_>, &Clip<'_>, f32, f32) -> Result<()>,
    ) -> Result<bool> {
        self.draw_in(dpi, Some(rect), draw)
    }

    /// A whole redraw that comes while the surface's last update still waits for the commit
    /// gets a new surface, as a resize does (`resize`): drawn over, that update is thrown away
    /// and DirectComposition keeps its memory for as long as the graphics device lives. On a
    /// PC that renders without a GPU frames come about three to a commit, and a glide in a
    /// screen-sized surface (「桌面」) kept about 17 MB per frame: 214 to 428 MB by its end,
    /// handed back only by the rebuild at the next idle point. The old surface is released
    /// once its update has been committed.
    ///
    /// Only without a GPU. With one the replaced surfaces are graphics memory that waits for
    /// its commit: on a PC with a graphics card a fence of 1920 x 1140 px held about three of
    /// them (26 MB) while it scrolled and 57 to 69 MB more at rest after the start, where the
    /// build without the replacement had 45 MB at the peak and 71 to 74 MB at rest.
    fn fresh_surface_if_pending(&self) -> Result<()> {
        if !self.software {
            return Ok(());
        }
        let pending = self
            .drawn_in
            .borrow()
            .as_ref()
            .is_some_and(|batch| !batch.IsEnded().unwrap_or(true));
        if !pending {
            return Ok(());
        }
        // The new surface first: when it cannot be made, the note of the pending update stays.
        let surface = self
            .graphics
            .create_drawing_surface(self.width_px as f32, self.height_px as f32)?;
        let Some(batch) = self.drawn_in.borrow_mut().take() else {
            return Ok(());
        };
        self.visual
            .set_brush(&self.compositor.create_surface_brush(&surface));
        let old = self.surface.replace(surface);
        RETIRED.with(|r| r.borrow_mut().push((old, batch)));
        tracing::trace!(
            target: "pecofence::render_timing",
            w = self.width_px,
            h = self.height_px,
            "surface replaced for a whole redraw: its last update is not committed yet"
        );
        Ok(())
    }

    fn draw_in(
        &self,
        dpi: u32,
        part: Option<[i32; 4]>,
        draw: impl FnOnce(&DrawingSession<'_>, &Clip<'_>, f32, f32) -> Result<()>,
    ) -> Result<bool> {
        let scale = dpi as f32 / 96.0;
        let width_dip = self.width_px as f32 / scale;
        let height_dip = self.height_px as f32 / scale;
        let started = std::time::Instant::now();
        if part.is_none() {
            // A lost device is `Ok(false)` here as for the draw itself: the caller rebuilds it.
            match self.fresh_surface_if_pending() {
                Ok(()) => {}
                Err(e) if is_device_lost(e.code()) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        let surface = self.surface.borrow();
        let begun = match part {
            Some(rect) => surface.begin_draw_in::<ID2D1DeviceContext>(rect),
            None => surface.begin_draw::<ID2D1DeviceContext>(),
        };
        let (context, (offset_x, offset_y)) = match begun {
            Ok(v) => v,
            Err(e) if is_device_lost(e.code()) => return Ok(false),
            Err(e) => return Err(e),
        };
        // The offset is where the top-left corner of the part goes: the surface's own corner
        // is that far up and left of it.
        let (offset_x, offset_y) = match part {
            Some(rect) => (offset_x - rect[0], offset_y - rect[1]),
            None => (offset_x, offset_y),
        };
        let guard = EndDrawGuard(&surface);
        release_retired_surfaces();
        *self.drawn_in.borrow_mut() = self
            .raw_compositor
            .GetCommitBatch(comp::CompositionBatchTypes::Animation)
            .ok();
        let begun = started.elapsed();
        // When the drawing calls returned; the session's end (Direct2D hands its batch to the
        // graphics card there) is timed apart from them.
        let called;
        let draw_result = {
            let session = DrawingSession::from_borrowed_context_with_dpi(
                &context,
                Matrix3x2::translation(offset_x as f32, offset_y as f32),
                96.0,
            );
            session.set_transform(&Matrix3x2 {
                m11: scale,
                m12: 0.0,
                m21: 0.0,
                m22: scale,
                m31: 0.0,
                m32: 0.0,
            });
            let clip = Clip { context: &context };
            // A part: nothing may land outside it (the rest of the surface is not this
            // draw's). In DIPs, as the session draws; the edges are whole pixels.
            let _part = match part {
                Some(rect) => Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    &context,
                    rect[0] as f32 / scale,
                    rect[1] as f32 / scale,
                    rect[2] as f32 / scale,
                    rect[3] as f32 / scale,
                )?),
                None => None,
            };
            let result = numbered(&self.whole, part.is_none(), || {
                draw(&session, &clip, width_dip, height_dip)
            });
            called = started.elapsed();
            result
        };
        let flushed = started.elapsed();
        // The size of the texture the surface lies in (DirectComposition's atlas), for the
        // trace line below. Without a graphics card a few edge pixels of a large text come out
        // one level apart from one place and one texture size to the next, so the line names
        // both: two pictures of one view that differ so can be told from a change of ours.
        let atlas = if tracing::enabled!(target: "pecofence::render_timing", tracing::Level::TRACE)
        {
            context
                .cast::<crate::gpu_bindings::ID2D1DeviceContext>()
                // SAFETY: `c` is the live device context of this draw, on its thread.
                .map(|c| unsafe { c.GetPixelSize() })
                .ok()
        } else {
            None
        };
        std::mem::forget(guard);
        let end_result = surface.end_draw();
        let ended = started.elapsed();
        drop(context);
        tracing::trace!(
            target: "pecofence::render_timing",
            w = self.width_px,
            h = self.height_px,
            begin_us = begun.as_micros(),
            calls_us = (called - begun).as_micros(),
            flush_us = (flushed - called).as_micros(),
            end_us = (ended - flushed).as_micros(),
            release_us = (started.elapsed() - ended).as_micros(),
            at_x = offset_x,
            at_y = offset_y,
            atlas_w = atlas.map_or(0, |a| a.width),
            atlas_h = atlas.map_or(0, |a| a.height),
            "surface draw"
        );
        crate::stack::note_draw();
        if check_device_lost(&draw_result) || check_device_lost(&end_result) {
            return Ok(false);
        }
        end_result?;
        draw_result.map(|()| true)
    }
}
