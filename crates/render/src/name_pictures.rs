//! The name of an icon, with its edge, kept as a picture between draws. With a theme file's halo
//! a name is drawn five times (the halo four ways, then the ink): 36 of the 40 µs an icon took,
//! on every frame of a hover fade, a roll or a drag over the fence; with a shadow, twice. Each name is drawn once into a page of pictures and copied from there afterwards.
//! The copy is what drawing the name again gives, pixel for pixel: the picture is made at the
//! same part of a pixel, with the brushes' colours and the text settings of the drawing it
//! stands in for, and the caller uses it only where nothing lies under the name.
//!
//! Memory: pages of `PAGE_W` x `PAGE_H` pixels (0.5 MB each), at most `MAX_PAGES` (8 MB) for
//! all fences together. When they are full, the page whose names were drawn longest ago
//! goes; a name that finds no room in a frame that uses every page is drawn the old way.
//! When drawing goes quiet ([`NamePictures::trim`], three seconds after the last frame) every
//! page is let go: at rest the pictures take no memory, and the next draws make the ones
//! they need again. (Kept for the names in view, 16 pages stayed in graphics memory after a
//! scroll through 2,000 names on a PC with a graphics card.)
//!
//! The fences use the pictures only where they are drawn without a graphics card (a virtual
//! machine, a remote session; `ContentDraw::names_as_text` otherwise). That is where a name
//! as text is dear, and the pages are plain memory of the process there. With a graphics card
//! a scroll frame took 0.6 ms without them, the pages were dedicated graphics memory, and
//! after they were let go the render stack's idle trim gave nothing back (53 to 71 MB at
//! rest after a scroll against 36 MB without the pictures).
//!
//! Making a picture one at a time cost 0.4 ms each on a PC without a GPU (a target switch
//! and a flush per name), so the new names of a frame wait ([`Drawn::Waits`]) and are made
//! together ([`NamePictures::make`]), at most `MAX_NEW` a frame: a frame that meets many new
//! names (the first draw of a large fence) draws the others as text, as before.

use crate::gpu_bindings as b;
use crate::text_shadow::{TextShadow, TextShadows};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use windows_canvas::{ColorF, DrawingSession, Matrix3x2, TextFormat, TextLayout, Vector2};
use windows_core::{Interface, Result};

/// Size of a page of pictures, in pixels: about 45 two-line names at 100 %, 20 at 150 %.
const PAGE_W: u32 = 512;
const PAGE_H: u32 = 256;
/// Pages kept for all fences together (8 MB).
const MAX_PAGES: usize = 16;
/// A name's place within a pixel is told apart in steps of this many to a pixel.
const PHASES: f32 = 64.0;
/// New pictures a content draw makes at most.
const MAX_NEW: usize = 32;

/// What [`NamePictures::draw`] did with a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// Copied from its picture.
    Yes,
    /// Its picture is made by the next [`NamePictures::make`]: draw the name again after it.
    Waits,
    /// Not drawn: the caller draws the text itself.
    No,
}

#[derive(Default)]
pub struct NamePictures {
    device: Option<Device>,
    names: HashMap<u64, Name>,
    /// The names of this frame whose pictures are still to make.
    waiting: Vec<Waiting>,
    /// Counts the content draws; a page remembers the last one that drew a name from it.
    frame: u64,
    next_page: u32,
    /// The device a picture failed on: the names are drawn the old way there.
    failed_on: Option<usize>,
}

/// The device the pictures belong to, its pages, and what new pictures are drawn with.
struct Device {
    device: b::ID2D1Device,
    pages: Vec<Page>,
    /// Made for new pictures, let go by [`NamePictures::trim`].
    maker: Option<Maker>,
}

/// A bitmap holding pictures, filled row by row.
struct Page {
    id: u32,
    bitmap: b::ID2D1Bitmap1,
    /// Where the next picture of the current row goes, and the row's height so far.
    x: u32,
    y: u32,
    row_h: u32,
    used: u64,
}

/// A drawing context of its own to make pictures in (the caller's context is inside a
/// surface draw, with its clips pushed), and its brushes.
struct Maker {
    context: b::ID2D1DeviceContext,
    ink: b::ID2D1SolidColorBrush,
    halo: b::ID2D1SolidColorBrush,
}

/// A name with its place on a page, before its picture is drawn there.
struct Waiting {
    key: u64,
    name: Name,
    layout: TextLayout,
    /// The layout box's top left as the caller draws it, and the caller's transform moved
    /// onto the page: the text is drawn into the picture with the numbers it is drawn with
    /// on the fence, a whole number of pixels away.
    origin: Vector2,
    placed: Matrix3x2,
    ink: ColorF,
    edge: NameEdge,
}

/// What a name is drawn over: its soft shadow, then its halo (colour and width).
#[derive(Clone, Copy, Debug, Default)]
pub struct NameEdge {
    pub shadow: Option<TextShadow>,
    pub halo: Option<(ColorF, f32)>,
}

struct Name {
    text: String,
    /// Holds the format, so its address stays its name while the picture lives.
    format: TextFormat,
    look: [u32; 20],
    page: u32,
    /// The picture's pixels on its page.
    source: b::D2D_RECT_F,
    /// From the whole pixel the layout box starts at to the picture's top left, in pixels.
    offset: (f32, f32),
}

/// A name to draw: its layout, and the text and format that name its picture.
#[derive(Clone, Copy)]
pub struct NameText<'a> {
    pub layout: &'a TextLayout,
    pub text: &'a str,
    pub format: &'a TextFormat,
}

/// The offsets (DIPs) at which a halo of `width` repeats the text under it: four ways, eight
/// when a theme makes it wider than a DIP.
pub fn halo_ways(width: f32) -> ([(f32, f32); 8], usize) {
    let (w, d) = (width, width * std::f32::consts::FRAC_1_SQRT_2);
    let ways = [
        (-w, 0.0),
        (w, 0.0),
        (0.0, -w),
        (0.0, w),
        (-d, -d),
        (d, -d),
        (-d, d),
        (d, d),
    ];
    (ways, if width > 1.0 { 8 } else { 4 })
}

fn color(c: ColorF) -> b::D2D_COLOR_F {
    b::D2D_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

impl NamePictures {
    /// A content draw starts: the pages a frame draws from are the ones it cannot give up.
    pub fn next_frame(&mut self) {
        self.frame += 1;
        self.waiting.clear();
    }

    /// Draws `name`, its layout box's top left at `origin`, in `ink` over its `edge` from
    /// its picture. A name without a picture waits for one when
    /// `may_wait` (the caller calls [`Self::make`] and draws it again); otherwise, and when no
    /// picture can be had (a transform that is more than a shift, a name larger than a page,
    /// `MAX_NEW` new names in this frame already, no page to spare, a device that cannot
    /// make pictures), nothing is drawn and the caller draws the text itself.
    pub fn draw(
        &mut self,
        session: &DrawingSession<'_>,
        name: NameText<'_>,
        origin: Vector2,
        ink: ColorF,
        edge: NameEdge,
        may_wait: bool,
    ) -> Drawn {
        let Ok(context) = session.raw().cast::<b::ID2D1DeviceContext>() else {
            return Drawn::No;
        };
        let Ok(device) = (unsafe { context.GetDevice() }) else {
            return Drawn::No;
        };
        let id = device.as_raw() as usize;
        if self.failed_on == Some(id) {
            return Drawn::No;
        }
        match self.try_draw(&context, device, name, origin, ink, edge, may_wait) {
            Ok(drawn) => drawn,
            Err(error) => {
                self.fail(id, &error);
                Drawn::No
            }
        }
    }

    /// Draws the pictures of the names that wait, all in one go (their shadows from `shadows`).
    pub fn make(&mut self, session: &DrawingSession<'_>, shadows: &mut TextShadows) {
        let waiting = std::mem::take(&mut self.waiting);
        let (Ok(context), Some(device)) = (
            session.raw().cast::<b::ID2D1DeviceContext>(),
            &mut self.device,
        ) else {
            return;
        };
        if waiting.is_empty() {
            return;
        }
        match device.render(&context, &waiting, shadows) {
            Ok(()) => self
                .names
                .extend(waiting.into_iter().map(|w| (w.key, w.name))),
            Err(error) => {
                let id = device.device.as_raw() as usize;
                self.fail(id, &error);
            }
        }
    }

    fn fail(&mut self, device: usize, error: &windows_core::Error) {
        tracing::warn!(%error, "name pictures unavailable; drawing the names as text");
        self.failed_on = Some(device);
        self.clear();
    }

    fn try_draw(
        &mut self,
        context: &b::ID2D1DeviceContext,
        device: b::ID2D1Device,
        name: NameText<'_>,
        origin: Vector2,
        ink: ColorF,
        edge: NameEdge,
        may_wait: bool,
    ) -> Result<Drawn> {
        // The fences draw with a transform that scales to the screen's DPI and shifts to the
        // surface's place; anything else (a turn, a stretch) is not for pictures.
        let mut placed = Matrix3x2::identity();
        unsafe { context.GetTransform(&mut placed) };
        if placed.m12 != 0.0 || placed.m21 != 0.0 || placed.m11 != placed.m22 || placed.m11 <= 0.0 {
            return Ok(Drawn::No);
        }
        // A rebuilt device (after a device loss) cannot draw the old pictures.
        if self
            .device
            .as_ref()
            .is_none_or(|d| d.device.as_raw() != device.as_raw())
        {
            self.names.clear();
            self.waiting.clear();
            self.device = Some(Device {
                device,
                pages: Vec::new(),
                maker: None,
            });
        }
        let mut dpi = (96.0, 96.0);
        unsafe { context.GetDpi(&mut dpi.0, &mut dpi.1) };
        // Pixels to a unit of the context, and to a DIP of the layout.
        let unit = dpi.0 / 96.0;
        let scale = placed.m11 * unit;
        // The pixel the layout box starts in, and how far into it: text that starts at another
        // part of a pixel has other pixels.
        let split = |v: f32| {
            let whole = v.floor();
            let step = ((v - whole) * PHASES).round();
            if step >= PHASES {
                (whole + 1.0, 0.0)
            } else {
                (whole, step)
            }
        };
        let at = (
            (origin.x * placed.m11 + placed.m31) * unit,
            (origin.y * placed.m22 + placed.m32) * unit,
        );
        let ((px, step_x), (py, step_y)) = (split(at.0), split(at.1));
        let m = name.layout.metrics();
        let (halo_color, halo_w) = edge.halo.unwrap_or((ColorF::TRANSPARENT, 0.0));
        let shadow = edge.shadow.unwrap_or(TextShadow {
            color: ColorF::TRANSPARENT,
            blur: 0.0,
            offset: 0.0,
            layers: 0,
        });
        let look = [
            m.layout_width,
            m.layout_height,
            scale,
            step_x,
            step_y,
            ink.r,
            ink.g,
            ink.b,
            ink.a,
            halo_color.r,
            halo_color.g,
            halo_color.b,
            halo_color.a,
            halo_w,
            shadow.color.r,
            shadow.color.g,
            shadow.color.b,
            shadow.color.a,
            shadow.blur * f32::from(shadow.layers),
            shadow.offset,
        ]
        .map(f32::to_bits);
        let (text, format) = (name.text, name.format.raw().as_raw() as usize);
        let mut hasher = DefaultHasher::new();
        (text, format, look).hash(&mut hasher);
        let key = hasher.finish();
        let kept = self.names.get(&key).is_some_and(|n| {
            n.text == text && n.format.raw().as_raw() as usize == format && n.look == look
        });
        if !kept {
            if self.waiting.iter().any(|w| w.key == key) {
                return Ok(Drawn::Waits);
            }
            if !may_wait
                || self.waiting.len() >= MAX_NEW
                || text.trim().is_empty()
                || m.width <= 0.0
            {
                return Ok(Drawn::No);
            }
            // The edge's reach; a little more holds glyph overhangs.
            let pad = halo_w.ceil().max(shadow.reach()) + 2.0;
            let phase = (at.0 - px, at.1 - py);
            let x0 = ((m.left - pad) * scale + phase.0).floor();
            let y0 = ((m.top - pad) * scale + phase.1).floor();
            let x1 = ((m.left + m.width + pad) * scale + phase.0).ceil();
            let y1 = ((m.top + m.height + pad) * scale + phase.1).ceil();
            let size = ((x1 - x0) as u32, (y1 - y0) as u32);
            let Some(device) = &mut self.device else {
                return Ok(Drawn::No);
            };
            let Some((page, source)) = device.place(size, self.frame, &mut self.next_page)? else {
                return Ok(Drawn::No);
            };
            // A page that went took its names with it.
            let pages = &device.pages;
            self.names
                .retain(|_, n| pages.iter().any(|p| p.id == n.page));
            self.waiting.push(Waiting {
                key,
                name: Name {
                    text: text.to_string(),
                    format: name.format.clone(),
                    look,
                    page,
                    source,
                    offset: (x0, y0),
                },
                layout: name.layout.clone(),
                origin,
                // The caller's transform, moved by whole pixels onto the picture's place.
                placed: Matrix3x2 {
                    m31: placed.m31 + (source.left - x0 - px) / unit,
                    m32: placed.m32 + (source.top - y0 - py) / unit,
                    ..placed
                },
                ink,
                edge,
            });
            return Ok(Drawn::Waits);
        }
        let (Some(kept), Some(device)) = (self.names.get(&key), &mut self.device) else {
            return Ok(Drawn::No);
        };
        let Some(page) = device.pages.iter_mut().find(|p| p.id == kept.page) else {
            return Ok(Drawn::No);
        };
        page.used = self.frame;
        let (w, h) = (
            kept.source.right - kept.source.left,
            kept.source.bottom - kept.source.top,
        );
        let left = ((px + kept.offset.0) / unit - placed.m31) / placed.m11;
        let top = ((py + kept.offset.1) / unit - placed.m32) / placed.m22;
        let dest = b::D2D_RECT_F {
            left,
            top,
            right: left + w / scale,
            bottom: top + h / scale,
        };
        unsafe {
            // Whole pixels onto whole pixels: no smoothing at the picture's edges.
            let mode = context.GetAntialiasMode();
            context.SetAntialiasMode(b::D2D1_ANTIALIAS_MODE_ALIASED);
            context.DrawBitmap(
                &page.bitmap,
                Some(&dest),
                1.0,
                b::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&kept.source),
                None,
            );
            context.SetAntialiasMode(mode);
        }
        Ok(Drawn::Yes)
    }

    /// Drawing has gone quiet: every page, every picture and the context they are made in
    /// are let go, so that at rest the names take no memory. The draws after the rest make
    /// the pictures they need again, `MAX_NEW` a frame.
    pub fn trim(&mut self) {
        let pages = self.device.as_ref().map_or(0, |d| d.pages.len());
        if pages > 0 {
            tracing::debug!(
                pages,
                names = self.names.len(),
                "name pictures: at rest every page is let go"
            );
        }
        self.names.clear();
        self.waiting.clear();
        self.device = None;
    }

    /// Drops every picture and page (the render stack was rebuilt to hand memory back).
    pub fn clear(&mut self) {
        tracing::debug!(
            names = self.names.len(),
            pages = self.device.as_ref().map_or(0, |d| d.pages.len()),
            "name pictures: all dropped"
        );
        self.names.clear();
        self.waiting.clear();
        self.device = None;
    }

    /// Pictures and pages held (diagnostics and tests).
    pub fn len(&self) -> (usize, usize) {
        (
            self.names.len(),
            self.device.as_ref().map_or(0, |d| d.pages.len()),
        )
    }
}

impl Device {
    /// Room for a picture of `size` pixels: the page's id and the pixels there. The current
    /// page while it has room, then a new one; with `MAX_PAGES` in use, the page drawn from
    /// longest ago makes way, unless this very frame drew from it (None: no room).
    fn place(
        &mut self,
        size: (u32, u32),
        frame: u64,
        next_id: &mut u32,
    ) -> Result<Option<(u32, b::D2D_RECT_F)>> {
        // A clear pixel right of and below each picture keeps its neighbours out of its edges.
        let (w, h) = (size.0 + 1, size.1 + 1);
        if w > PAGE_W || h > PAGE_H {
            return Ok(None);
        }
        if let Some(page) = self.pages.last_mut() {
            if page.x + w > PAGE_W {
                (page.x, page.y, page.row_h) = (0, page.y + page.row_h, 0);
            }
            if page.y + h <= PAGE_H {
                let source = pixels(page.x, page.y, size);
                page.x += w;
                page.row_h = page.row_h.max(h);
                page.used = frame;
                return Ok(Some((page.id, source)));
            }
        }
        if self.pages.len() >= MAX_PAGES {
            let oldest = (0..self.pages.len())
                .min_by_key(|i| self.pages[*i].used)
                .unwrap_or(0);
            if self.pages[oldest].used >= frame {
                tracing::debug!(
                    pages = self.pages.len(),
                    "name pictures: every page is in use in this frame; this name is drawn as text"
                );
                return Ok(None);
            }
            let gone = self.pages.remove(oldest);
            tracing::debug!(
                page = gone.id,
                idle_frames = frame - gone.used,
                "name pictures: the page drawn from longest ago made way"
            );
        }
        let maker = match &mut self.maker {
            Some(maker) => maker,
            none => none.insert(Maker::new(&self.device)?),
        };
        let page = Page {
            id: *next_id,
            bitmap: maker.page()?,
            x: w,
            y: 0,
            row_h: h,
            used: frame,
        };
        *next_id = next_id.wrapping_add(1);
        tracing::debug!(
            page = page.id,
            pages = self.pages.len() + 1,
            "name pictures: new page"
        );
        self.pages.push(page);
        Ok(Some((
            self.pages[self.pages.len() - 1].id,
            pixels(0, 0, size),
        )))
    }

    /// Draws the pictures of `waiting` into their places, as `like` (the context they will
    /// be copied to) draws text: its DPI, its text smoothing and its text settings. One
    /// begin and end of drawing for each page they are on.
    fn render(
        &mut self,
        like: &b::ID2D1DeviceContext,
        waiting: &[Waiting],
        shadows: &mut TextShadows,
    ) -> Result<()> {
        let maker = match &mut self.maker {
            Some(maker) => maker,
            none => none.insert(Maker::new(&self.device)?),
        };
        let mut dpi = (96.0, 96.0);
        unsafe { like.GetDpi(&mut dpi.0, &mut dpi.1) };
        let unit = dpi.0 / 96.0;
        let context = &maker.context;
        let end = |context: &b::ID2D1DeviceContext| unsafe {
            let ended = context.EndDraw(None, None);
            context.SetTarget(None::<&b::ID2D1Image>);
            ended.ok()
        };
        let mut target = None;
        for w in waiting {
            let Some(page) = self.pages.iter().find(|p| p.id == w.name.page) else {
                continue;
            };
            let layout: b::IDWriteTextLayout = w.layout.raw().cast()?;
            let source = &w.name.source;
            let clip = b::D2D_RECT_F {
                left: source.left / unit,
                top: source.top / unit,
                right: source.right / unit,
                bottom: source.bottom / unit,
            };
            let at = |dx: f32, dy: f32| Vector2::new(w.origin.x + dx, w.origin.y + dy);
            unsafe {
                if target != Some(page.id) {
                    if target.is_some() {
                        end(context)?;
                    }
                    target = Some(page.id);
                    context.SetTarget(&page.bitmap);
                    context.SetDpi(dpi.0, dpi.1);
                    context.SetTextAntialiasMode(like.GetTextAntialiasMode());
                    let params = like.GetTextRenderingParams().ok();
                    context.SetTextRenderingParams(params.as_ref());
                    context.BeginDraw();
                }
                context.SetTransform(&Matrix3x2::identity());
                context.PushAxisAlignedClip(&clip, b::D2D1_ANTIALIAS_MODE_ALIASED);
                context.Clear(Some(&color(ColorF::TRANSPARENT)));
                context.SetTransform(&w.placed);
                if let Some(shadow) = w.edge.shadow {
                    let caption = NameText {
                        layout: &w.layout,
                        text: &w.name.text,
                        format: &w.name.format,
                    };
                    shadows.draw_on(context, caption, w.origin, shadow);
                }
                if let Some((halo, width)) = w.edge.halo {
                    maker.halo.SetColor(&color(halo));
                    let (ways, n) = halo_ways(width);
                    for (dx, dy) in &ways[..n] {
                        context.DrawTextLayout(
                            at(*dx, *dy),
                            &layout,
                            &maker.halo,
                            b::D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                }
                maker.ink.SetColor(&color(w.ink));
                context.DrawTextLayout(
                    at(0.0, 0.0),
                    &layout,
                    &maker.ink,
                    b::D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                context.PopAxisAlignedClip();
            }
        }
        if target.is_some() {
            end(context)?;
        }
        Ok(())
    }
}

/// The rectangle of `size` pixels at (`x`, `y`) on a page (whose DIPs are pixels).
fn pixels(x: u32, y: u32, (w, h): (u32, u32)) -> b::D2D_RECT_F {
    b::D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + w) as f32,
        bottom: (y + h) as f32,
    }
}

impl Maker {
    fn new(device: &b::ID2D1Device) -> Result<Self> {
        let context = unsafe { device.CreateDeviceContext(b::D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };
        let black = color(ColorF::BLACK);
        let ink = unsafe { context.CreateSolidColorBrush(&black, None)? };
        let halo = unsafe { context.CreateSolidColorBrush(&black, None)? };
        Ok(Self { context, ink, halo })
    }

    /// A page to draw pictures into; a picture clears its own pixels first.
    fn page(&self) -> Result<b::ID2D1Bitmap1> {
        let properties = b::D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: b::D2D1_PIXEL_FORMAT {
                format: b::DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: b::D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: b::D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let size = b::D2D_SIZE_U {
            width: PAGE_W,
            height: PAGE_H,
        };
        unsafe { self.context.CreateBitmap(size, None, 0, &properties) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_canvas::{GpuDevice, TextAlignment, WordWrapping};

    fn ink() -> ColorF {
        ColorF::new(0.1, 0.1, 0.1, 0.9)
    }

    fn edge() -> NameEdge {
        NameEdge {
            halo: Some((ColorF::new(1.0, 1.0, 1.0, 0.55), 0.75)),
            shadow: Some(TextShadow::built_in(true, 1.0)),
        }
    }

    fn label_format() -> TextFormat {
        TextFormat::new("Segoe UI", 12.0)
            .unwrap()
            .with_alignment(TextAlignment::Center)
            .with_word_wrapping(WordWrapping::Wrap)
    }

    /// The name the way `FenceChrome::draw_caption` draws it: the shadow, the halo four ways,
    /// then the ink.
    fn as_text(
        s: &DrawingSession<'_>,
        shadows: &mut TextShadows,
        name: NameText<'_>,
        origin: Vector2,
    ) {
        let layout = name.layout;
        shadows.draw(s, name, origin, edge().shadow.unwrap());
        let (color, width) = edge().halo.unwrap();
        let brush = s.create_solid_brush(color).unwrap();
        let (ways, n) = halo_ways(width);
        for (dx, dy) in &ways[..n] {
            s.draw_text_layout(Vector2::new(origin.x + dx, origin.y + dy), layout, &brush);
        }
        s.draw_text_layout(origin, layout, &s.create_solid_brush(ink()).unwrap());
    }

    #[test]
    fn a_name_copied_from_its_picture_is_the_text_drawn_again() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (text_target, copy_target) = (
            gpu.create_render_target(200, 80).unwrap(),
            gpu.create_render_target(200, 80).unwrap(),
        );
        let format = label_format();
        let text = "季度预算 final report";
        let layout = TextLayout::new(text, &format, 76.0, 32.0).unwrap();
        let name = NameText {
            layout: &layout,
            text,
            format: &format,
        };
        let mut names = NamePictures::default();
        let mut shadows = TextShadows::default();
        // As a fence draws at 100 % and at 150 %: scaled to the screen and moved to its place
        // on the surface. On a whole pixel and at two other parts of one.
        for zoom in [1.0, 1.5] {
            let placed = Matrix3x2 {
                m11: zoom,
                m12: 0.0,
                m21: 0.0,
                m22: zoom,
                m31: 7.0,
                m32: 5.0,
            };
            for (x, y) in [(10.0, 8.0), (20.5, 9.25), (33.3, 12.7)] {
                let origin = Vector2::new(x, y);
                text_target
                    .draw(|s| {
                        s.clear(ColorF::TRANSPARENT);
                        s.set_transform(&placed);
                        as_text(s, &mut shadows, name, origin);
                        Ok(())
                    })
                    .unwrap();
                let as_drawn = text_target.read_pixels().unwrap();
                assert!(as_drawn.iter().any(|v| *v != 0), "the text is there");
                // The frame that meets the name makes its picture; the next one copies it.
                for first in [Drawn::Waits, Drawn::Yes] {
                    copy_target
                        .draw(|s| {
                            s.clear(ColorF::TRANSPARENT);
                            s.set_transform(&placed);
                            names.next_frame();
                            assert_eq!(names.draw(s, name, origin, ink(), edge(), true), first);
                            if first == Drawn::Waits {
                                names.make(s, &mut shadows);
                                let again = names.draw(s, name, origin, ink(), edge(), false);
                                assert_eq!(again, Drawn::Yes);
                            }
                            Ok(())
                        })
                        .unwrap();
                    // The shadow is a stretched mask at 150 %: a step of rounding may differ.
                    let copied = copy_target.read_pixels().unwrap();
                    let off = (copied.iter().zip(&as_drawn))
                        .map(|(a, b)| a.abs_diff(*b))
                        .max();
                    assert!(off <= Some(1), "at {x}, {y}, zoom {zoom}: {off:?}");
                }
            }
        }
        assert_eq!(
            names.len(),
            (6, 1),
            "a picture for each part of a pixel and zoom"
        );
        // Another ink is another picture.
        copy_target
            .draw(|s| {
                names.next_frame();
                let white = ColorF::new(1.0, 1.0, 1.0, 1.0);
                let drawn = names.draw(s, name, Vector2::new(10.0, 8.0), white, edge(), true);
                assert_eq!(drawn, Drawn::Waits);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn pages_make_way_and_rest_lets_them_all_go() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(100, 40).unwrap();
        let format = label_format();
        let origin = Vector2::new(4.0, 4.0);
        let mut names = NamePictures::default();
        let mut shadows = TextShadows::default();
        let mut waits = Vec::new();
        // 40 new names a frame: MAX_NEW get a picture, the others are for the caller to draw.
        for frame in 0..40 {
            target
                .draw(|s| {
                    names.next_frame();
                    let mut waiting = 0;
                    for i in 0..40 {
                        let text = format!("Name {frame} {i} of a file");
                        let layout = TextLayout::new(&text, &format, 76.0, 32.0).unwrap();
                        let name = NameText {
                            layout: &layout,
                            text: &text,
                            format: &format,
                        };
                        match names.draw(s, name, origin, ink(), edge(), true) {
                            Drawn::Waits => waiting += 1,
                            Drawn::No => {}
                            Drawn::Yes => panic!("{text} has no picture yet"),
                        }
                    }
                    waits.push(waiting);
                    names.make(s, &mut shadows);
                    Ok(())
                })
                .unwrap();
        }
        assert!(waits.iter().all(|n| *n == MAX_NEW), "{waits:?}");
        let (kept, pages) = names.len();
        assert_eq!(
            pages, MAX_PAGES,
            "1280 pictures do not fit: the oldest pages went"
        );
        assert!(kept < 40 * MAX_NEW && kept >= MAX_NEW * 8, "{kept}");
        // A name of the first frame is new again, one of the last frame is copied.
        target
            .draw(|s| {
                names.next_frame();
                for (text, drawn) in [
                    ("Name 0 0 of a file", Drawn::No),
                    ("Name 39 0 of a file", Drawn::Yes),
                ] {
                    let layout = TextLayout::new(text, &format, 76.0, 32.0).unwrap();
                    let name = NameText {
                        layout: &layout,
                        text,
                        format: &format,
                    };
                    assert_eq!(names.draw(s, name, origin, ink(), edge(), false), drawn);
                }
                Ok(())
            })
            .unwrap();
        // At rest nothing stays, and a name is new again afterwards.
        names.trim();
        assert_eq!(names.len(), (0, 0));
        target
            .draw(|s| {
                names.next_frame();
                let text = "Name 39 0 of a file";
                let layout = TextLayout::new(text, &format, 76.0, 32.0).unwrap();
                let name = NameText {
                    layout: &layout,
                    text,
                    format: &format,
                };
                assert_eq!(
                    names.draw(s, name, origin, ink(), edge(), true),
                    Drawn::Waits
                );
                names.make(s, &mut shadows);
                Ok(())
            })
            .unwrap();
        assert_eq!(names.len(), (1, 1));
    }
}
