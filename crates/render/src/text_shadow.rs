//! The soft shadow of text that stands on the wallpaper or on a plate too weak for it: built in
//! ([`TextShadow::built_in`]) and a theme file's (`textShadow`). Each caption's blurred shape is
//! drawn once into a small alpha mask and kept, so a redraw (a hover fade, a scroll frame) only
//! fills the cached masks in the shadow colour, and a fence at rest costs nothing. The masks share
//! pages of one bitmap each: a driver gives every bitmap a block of memory of its own, several
//! times the size of a small mask. The masks a frame lacks are best made together
//! ([`TextShadows::prepare`]): one by one each pays for its own begin and end of drawing.

use crate::gpu_bindings as b;
use crate::name_pictures::NameText;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use windows_canvas::{ColorF, DrawingSession, Matrix3x2, Rect, TextFormat, Vector2};
use windows_core::{Interface, Result};

/// Masks kept for all fences together; past this many, the half drawn longest ago goes.
const MAX_MASKS: usize = 1024;
/// Side of a page of masks, in pixels (256 KB, about 50 labels at 100 %).
const PAGE: u32 = 512;

/// A caption's shadow: its colour, its blur (the Gaussian's standard deviation) and how far it
/// falls below the text, in DIPs, and how many times it is laid on (one layer of a thin
/// stroke's blur is faint).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShadow {
    pub color: ColorF,
    pub blur: f32,
    pub offset: f32,
    pub layers: u8,
}

impl TextShadow {
    /// The shadow of light text, as Windows gives the names of its desktop icons; dark text has
    /// a light one, which does not show on a bright ground.
    pub fn built_in(light_text: bool, alpha: f32) -> Self {
        let (c, a, offset, layers) = match light_text {
            true => (0.0, 1.0, 0.7, 3),
            false => (1.0, 0.8, 0.0, 3),
        };
        Self {
            color: ColorF::new(c, c, c, a * alpha),
            blur: 1.4,
            offset,
            layers,
        }
    }

    /// How far past the text it reaches, in DIPs.
    pub fn reach(&self) -> f32 {
        (self.blur * 3.0).ceil() + self.offset.ceil()
    }
}

#[derive(Default)]
pub struct TextShadows {
    device: Option<Device>,
    masks: HashMap<u64, Mask>,
    /// Counts the shadows drawn; a mask remembers when it was last used.
    clock: u64,
    /// The device a shadow failed on: the text is drawn without one there.
    failed_on: Option<usize>,
}

/// The device the masks belong to, and the brush that fills them in the shadow colour.
struct Device {
    device: b::ID2D1Device,
    fill: b::ID2D1SolidColorBrush,
    /// Made for new masks, let go by [`TextShadows::trim`].
    maker: Option<Maker>,
    /// The page new masks go to, filled row by row. A page lives while a mask is on it.
    shelf: Option<Shelf>,
}

/// An alpha-only bitmap holding masks, and its size in pixels.
struct Page(b::ID2D1Bitmap1, (u32, u32));

struct Shelf {
    page: Rc<Page>,
    /// Where the next mask of the current row goes, and the row's height so far.
    x: u32,
    y: u32,
    row_h: u32,
}

/// A drawing context of its own to make masks in (the caller's context is inside a surface
/// draw, with its clips and layers pushed), the opaque brush for the glyphs, and the two
/// bitmaps of a page's size the masks are blurred in.
struct Maker {
    context: b::ID2D1DeviceContext,
    glyphs: b::ID2D1SolidColorBrush,
    blur: Option<[b::ID2D1Bitmap1; 2]>,
}

struct Mask {
    text: String,
    /// Holds the format, so its address stays its name while the mask lives.
    format: TextFormat,
    size: [u32; 5],
    /// The page holding the mask and its pixels there; None: no glyphs to shadow.
    bitmap: Option<(Rc<Page>, b::D2D_RECT_F)>,
    /// Where the mask lies, in DIPs from the text's top left in its layout box.
    rect: Rect,
    used: u64,
}

/// A mask still to draw on its page, with the top left of its caption's layout box there.
struct New<'a> {
    key: u64,
    mask: Mask,
    caption: NameText<'a>,
    at: Vector2,
}

fn color(c: ColorF) -> b::D2D_COLOR_F {
    b::D2D_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

impl Device {
    fn maker(&mut self) -> Result<&mut Maker> {
        Ok(match &mut self.maker {
            Some(maker) => maker,
            none => none.insert(Maker::new(&self.device)?),
        })
    }

    /// Room for a mask of `size` pixels: its page and its pixels there.
    fn place(&mut self, size: (u32, u32)) -> Result<(Rc<Page>, b::D2D_RECT_F)> {
        // A clear pixel right of and below each mask keeps its neighbours out of its edges.
        let (w, h) = (size.0 + 1, size.1 + 1);
        if w > PAGE || h > PAGE {
            // Wider or taller than a page (a long title at a high DPI): a page of its own.
            return Ok((Rc::new(self.maker()?.page(w, h)?), pixels(0, 0, size)));
        }
        let mut shelf = self.shelf.take();
        if let Some(s) = &mut shelf
            && s.x + w > PAGE
        {
            (s.x, s.y, s.row_h) = (0, s.y + s.row_h, 0);
        }
        let mut shelf = match shelf {
            Some(s) if s.y + h <= PAGE => s,
            _ => Shelf {
                page: Rc::new(self.maker()?.page(PAGE, PAGE)?),
                x: 0,
                y: 0,
                row_h: 0,
            },
        };
        let placed = (shelf.page.clone(), pixels(shelf.x, shelf.y, size));
        shelf.x += w;
        shelf.row_h = shelf.row_h.max(h);
        self.shelf = Some(shelf);
        Ok(placed)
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
        let glyphs = unsafe { context.CreateSolidColorBrush(&color(ColorF::BLACK), None)? };
        Ok(Self {
            context,
            glyphs,
            blur: None,
        })
    }

    /// A bitmap of `w` x `h` pixels in `format` to draw into, filled with `first`.
    fn bitmap(
        &self,
        (w, h): (u32, u32),
        format: b::DXGI_FORMAT,
        first: Option<&[u8]>,
    ) -> Result<b::ID2D1Bitmap1> {
        let properties = b::D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: b::D2D1_PIXEL_FORMAT {
                format,
                alphaMode: b::D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: b::D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let size = b::D2D_SIZE_U {
            width: w,
            height: h,
        };
        let pitch = first.map_or(0, |_| w);
        let first = first.map(|v| v.as_ptr().cast());
        unsafe { self.context.CreateBitmap(size, first, pitch, &properties) }
    }

    /// Draws the masks of `new`, all on one page, at `scale`: the glyphs, blurred by `blur`
    /// DIPs and laid on `layers` times. The blur is a Gaussian of weighted copies of the glyphs
    /// added up, across and then down: plain bitmap draws, which need none of the memory a
    /// Direct2D blur effect keeps once it has run. The passes run in colour bitmaps (Direct2D
    /// does not add up alpha-only ones); only the page is alpha-only.
    fn render(
        &mut self,
        new: &[(&New<'_>, &Rc<Page>, b::D2D_RECT_F)],
        scale: f32,
        blur: f32,
        layers: u8,
    ) -> Result<()> {
        let Some((_, page, first)) = new.first() else {
            return Ok(());
        };
        let of_a_page = page.1 == (PAGE, PAGE);
        let blurred = match self.blur.take().filter(|_| of_a_page) {
            Some(kept) => kept,
            None => {
                let one = || self.bitmap(page.1, b::DXGI_FORMAT_B8G8R8A8_UNORM, None);
                [one()?, one()?]
            }
        };
        let [glyphs, across] = &blurred;
        // The part of the page the new masks lie in.
        let part = new.iter().fold(*first, |a, (_, _, r)| b::D2D_RECT_F {
            left: a.left.min(r.left),
            top: a.top.min(r.top),
            right: a.right.max(r.right),
            bottom: a.bottom.max(r.bottom),
        });
        let weights = gaussian(blur * scale);
        let r = (weights.len() / 2) as f32;
        let clear = color(ColorF::TRANSPARENT);
        let nearest = b::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
        let context = &self.context;
        unsafe {
            // Pixels: the text is scaled, and the copies move by whole pixels.
            context.SetDpi(96.0, 96.0);
            context.SetTarget(glyphs);
            context.BeginDraw();
            context.SetTextAntialiasMode(b::D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.SetTransform(&Matrix3x2::identity());
            context.Clear(Some(&clear));
            for (new, _, _) in new {
                let layout: b::IDWriteTextLayout = new.caption.layout.raw().cast()?;
                context.SetTransform(
                    &(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(new.at.x, new.at.y)),
                );
                context.DrawTextLayout(
                    Vector2::zero(),
                    &layout,
                    &self.glyphs,
                    b::D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            context.SetTransform(&Matrix3x2::identity());
            context.SetPrimitiveBlend(b::D2D1_PRIMITIVE_BLEND_ADD);
            for (from, to, dx, dy) in [(glyphs, across, 1.0, 0.0), (across, glyphs, 0.0, 1.0)] {
                context.SetTarget(to);
                context.Clear(Some(&clear));
                for (i, weight) in weights.iter().enumerate() {
                    let d = i as f32 - r;
                    let dest = b::D2D_RECT_F {
                        left: part.left + d * dx,
                        top: part.top + d * dy,
                        right: part.right + d * dx,
                        bottom: part.bottom + d * dy,
                    };
                    context.DrawBitmap(from, Some(&dest), *weight, nearest, Some(&part), None);
                }
            }
            context.SetPrimitiveBlend(b::D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            // The masks that lie in this part already keep their pixels: nothing is drawn there.
            context.SetTarget(&page.0);
            for _ in 0..layers {
                context.DrawBitmap(glyphs, Some(&part), 1.0, nearest, Some(&part), None);
            }
            let ended = context.EndDraw(None, None);
            context.SetTarget(None::<&b::ID2D1Image>);
            ended.ok()?;
        }
        self.blur = of_a_page.then_some(blurred);
        Ok(())
    }

    /// A clear alpha-only page of `w` x `h` pixels for masks.
    fn page(&self, w: u32, h: u32) -> Result<Page> {
        let clear = vec![0u8; (w * h) as usize];
        let bitmap = self.bitmap((w, h), b::DXGI_FORMAT_A8_UNORM, Some(&clear))?;
        Ok(Page(bitmap, (w, h)))
    }
}

/// Normalised weights of a Gaussian with standard deviation `sigma` pixels, out to three of
/// them on each side; a single tap when it is too narrow to blur.
fn gaussian(sigma: f32) -> Vec<f32> {
    if sigma < 0.3 {
        return vec![1.0];
    }
    let r = (sigma * 3.0).ceil() as i32;
    let taps: Vec<f32> = (-r..=r)
        .map(|d| (-((d * d) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = taps.iter().sum();
    taps.iter().map(|t| t / sum).collect()
}

/// The name of `caption`'s mask, and what else tells it from others: its layout box (0 x 0 for
/// one line that fits it), DPI scale, blur and layers, as bits. One line that fits its box has
/// the same glyphs in any box it fits: only where they sit changes (alignment), so a tab or
/// title that widens or narrows keeps its mask.
fn name(caption: NameText<'_>, scale: f32, shadow: TextShadow) -> (u64, [u32; 5]) {
    let m = caption.layout.metrics();
    let fits = m.line_count <= 1
        && m.width_including_trailing_whitespace <= m.layout_width
        && m.height <= m.layout_height;
    let (w, h) = match fits {
        true => (0.0, 0.0),
        false => (m.layout_width, m.layout_height),
    };
    let size = [w, h, scale, shadow.blur, f32::from(shadow.layers)].map(f32::to_bits);
    let mut hasher = DefaultHasher::new();
    (caption.text, caption.format.raw().as_raw() as usize, size).hash(&mut hasher);
    (hasher.finish(), size)
}

impl TextShadows {
    /// Fills the shadow of `caption`, whose layout box has its top left at `origin`. When the
    /// device cannot make the masks, the log says so once and the text has no shadow.
    pub fn draw(
        &mut self,
        session: &DrawingSession<'_>,
        caption: NameText<'_>,
        origin: Vector2,
        shadow: TextShadow,
    ) {
        if let Ok(context) = session.raw().cast() {
            self.draw_on(&context, caption, origin, shadow);
        }
    }

    /// [`Self::draw`] on a Direct2D context.
    pub fn draw_on(
        &mut self,
        context: &b::ID2D1DeviceContext,
        caption: NameText<'_>,
        origin: Vector2,
        shadow: TextShadow,
    ) {
        if shadow.color.a > 0.0 {
            self.on_device(context, |s, scale| {
                s.try_draw(context, scale, caption, origin, shadow)
            });
        }
    }

    /// Makes the masks `captions` still lack for `shadow`, all in one go.
    pub fn prepare(
        &mut self,
        session: &DrawingSession<'_>,
        captions: &[NameText<'_>],
        shadow: TextShadow,
    ) {
        if let Ok(context) = session.raw().cast() {
            self.on_device(&context, |s, scale| s.make(captions, scale, shadow));
        }
    }

    /// Runs `work` with the masks of the context's device and its DPI scale.
    fn on_device(
        &mut self,
        context: &b::ID2D1DeviceContext,
        work: impl FnOnce(&mut Self, f32) -> Result<()>,
    ) {
        let Ok(device) = (unsafe { context.GetDevice() }) else {
            return;
        };
        let id = device.as_raw() as usize;
        if self.failed_on == Some(id) {
            return;
        }
        let run = || -> Result<()> {
            // A rebuilt device (after a device loss) cannot draw the old masks.
            if (self.device.as_ref()).is_none_or(|d| d.device.as_raw() != device.as_raw()) {
                self.masks.clear();
                self.device = Some(Device {
                    fill: unsafe { context.CreateSolidColorBrush(&color(ColorF::BLACK), None)? },
                    device,
                    maker: None,
                    shelf: None,
                });
            }
            let mut dpi = (96.0, 96.0);
            unsafe { context.GetDpi(&mut dpi.0, &mut dpi.1) };
            work(self, dpi.0 / 96.0)
        };
        if let Err(error) = run() {
            tracing::warn!(%error, "text shadow unavailable; drawing text without it");
            self.failed_on = Some(id);
            self.masks.clear();
        }
    }

    fn has(&self, key: u64, caption: NameText<'_>, size: [u32; 5]) -> bool {
        self.masks.get(&key).is_some_and(|mask| {
            mask.text == caption.text
                && mask.format.raw().as_raw() == caption.format.raw().as_raw()
                && mask.size == size
        })
    }

    fn try_draw(
        &mut self,
        context: &b::ID2D1DeviceContext,
        scale: f32,
        caption: NameText<'_>,
        origin: Vector2,
        shadow: TextShadow,
    ) -> Result<()> {
        let (key, size) = name(caption, scale, shadow);
        self.clock += 1;
        if !self.has(key, caption, size) {
            self.make(&[caption], scale, shadow)?;
        }
        let Some(mask) = self.masks.get_mut(&key) else {
            return Ok(());
        };
        mask.used = self.clock;
        let (Some((page, source)), Some(device)) = (&mask.bitmap, &self.device) else {
            return Ok(());
        };
        let m = caption.layout.metrics();
        let (x, y) = (origin.x + m.left, origin.y + m.top + shadow.offset);
        let dest = b::D2D_RECT_F {
            left: x + mask.rect.left,
            top: y + mask.rect.top,
            right: x + mask.rect.right,
            bottom: y + mask.rect.bottom,
        };
        unsafe {
            device.fill.SetColor(&color(shadow.color));
            // FillOpacityMask needs aliased geometry; the mask itself is soft.
            let mode = context.GetAntialiasMode();
            context.SetAntialiasMode(b::D2D1_ANTIALIAS_MODE_ALIASED);
            context.FillOpacityMask(&page.0, &device.fill, Some(&dest), Some(source));
            context.SetAntialiasMode(mode);
        }
        Ok(())
    }

    fn make(&mut self, captions: &[NameText<'_>], scale: f32, shadow: TextShadow) -> Result<()> {
        let started = std::time::Instant::now();
        let mut new: Vec<New<'_>> = Vec::new();
        for &caption in captions {
            let (key, size) = name(caption, scale, shadow);
            if self.has(key, caption, size) || new.iter().any(|n| n.key == key) {
                continue;
            }
            let m = caption.layout.metrics();
            // The blur reaches three standard deviations; a little more holds glyph overhangs.
            let pad = (shadow.blur * 3.0).ceil() + 2.0;
            let (left, top) = ((m.left - pad).floor(), (m.top - pad).floor());
            let (w, h) = (
                (m.left + m.width + pad).ceil() - left,
                (m.top + m.height + pad).ceil() - top,
            );
            let bitmap = match &mut self.device {
                Some(device) if !caption.text.trim().is_empty() && m.width > 0.0 => {
                    let px = |v: f32| (v * scale).ceil() as u32;
                    Some(device.place((px(w), px(h)))?)
                }
                _ => None,
            };
            let corner = bitmap.as_ref().map_or((0.0, 0.0), |(_, r)| (r.left, r.top));
            new.push(New {
                key,
                caption,
                at: Vector2::new(corner.0 - left * scale, corner.1 - top * scale),
                mask: Mask {
                    text: caption.text.to_string(),
                    format: caption.format.clone(),
                    size,
                    bitmap,
                    // From the top left of the text, which the next layouts may place elsewhere.
                    rect: Rect::from_xywh(left - m.left, top - m.top, w, h),
                    used: self.clock,
                },
            });
        }
        if new.is_empty() {
            return Ok(());
        }
        if let Some(device) = &mut self.device {
            let drawn: Vec<_> = (new.iter())
                .filter_map(|n| n.mask.bitmap.as_ref().map(|(page, r)| (n, page, *r)))
                .collect();
            for on_a_page in drawn.chunk_by(|a, b| Rc::ptr_eq(a.1, b.1)) {
                (device.maker()?).render(on_a_page, scale, shadow.blur, shadow.layers)?;
            }
        }
        // Once per caption (the mask is kept): the first ones of a device also pay for the
        // device's first text draw.
        tracing::debug!(
            ms = started.elapsed().as_secs_f32() * 1000.0,
            new = new.len(),
            masks = self.masks.len(),
            "caption shadow masks made"
        );
        if self.masks.len() + new.len() > MAX_MASKS {
            self.forget_older_half();
        }
        self.masks.extend(new.into_iter().map(|n| (n.key, n.mask)));
        Ok(())
    }

    /// Lets go of the context new masks are made in, and the blur's resources with it, once
    /// drawing has gone quiet; the masks stay, and the next new caption makes one again.
    pub fn trim(&mut self) {
        if let Some(device) = &mut self.device {
            device.maker = None;
        }
    }

    /// Drops every mask (another theme: other blurs, other fonts).
    pub fn clear(&mut self) {
        self.masks.clear();
    }

    fn forget_older_half(&mut self) {
        let mut used: Vec<u64> = self.masks.values().map(|m| m.used).collect();
        used.sort_unstable();
        if let Some(&keep_from) = used.get(used.len() / 2) {
            self.masks.retain(|_, m| m.used >= keep_from);
        }
    }

    /// Masks held (diagnostics and tests).
    pub fn len(&self) -> usize {
        self.masks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_canvas::{GpuDevice, TextAlignment, TextLayout};

    fn soft(layers: u8) -> TextShadow {
        TextShadow {
            color: ColorF::BLACK,
            blur: 3.0,
            offset: 4.0,
            layers,
        }
    }

    /// Shadows `text` laid out in `rect`, as the fence chrome does.
    fn shadow(
        shadows: &mut TextShadows,
        s: &DrawingSession<'_>,
        text: &str,
        format: &TextFormat,
        rect: Rect,
    ) {
        let layout = TextLayout::new(text, format, rect.width(), rect.height()).unwrap();
        let caption = NameText {
            layout: &layout,
            text,
            format,
        };
        shadows.draw(s, caption, Vector2::new(rect.left, rect.top), soft(1));
    }

    /// Alpha of the pixel at (x, y) of a premultiplied BGRA read-back `width` pixels wide.
    fn alpha(pixels: &[u8], width: u32, x: u32, y: u32) -> u8 {
        pixels[((y * width + x) * 4 + 3) as usize]
    }

    #[test]
    fn a_blurred_shadow_is_drawn_from_a_cached_mask() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (w, h) = (160, 60);
        let target = gpu.create_render_target(w, h).unwrap();
        let format = TextFormat::new("Segoe UI", 20.0).unwrap();
        let rect = Rect::from_xywh(10.0, 10.0, 140.0, 30.0);
        let mut shadows = TextShadows::default();
        for _ in 0..2 {
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    shadow(&mut shadows, s, "Shadow", &format, rect);
                    Ok(())
                })
                .unwrap();
        }
        // The second frame reused the mask; a blank caption makes an empty one.
        assert_eq!(shadows.len(), 1);
        let pixels = target.read_pixels().unwrap();
        let column = |x: u32| (0..h).map(|y| alpha(&pixels, w, x, y)).max().unwrap();
        let row = |y: u32| (0..w).map(|x| alpha(&pixels, w, x, y)).max().unwrap();
        // Soft: it reaches past the glyphs, fading out, and nothing is fully opaque.
        assert!((10..90).any(|x| column(x) > 30), "a shadow is drawn");
        assert!(row(40) > 0, "the blur and offset reach below the text");
        assert!(
            pixels.chunks(4).all(|p| p[3] < 250),
            "a blur leaves no solid pixel"
        );
        assert_eq!(column(w - 2), 0, "nothing far right of the text");
        target
            .draw(|s| {
                shadow(&mut shadows, s, "  ", &format, rect);
                Ok(())
            })
            .unwrap();
        assert_eq!(shadows.len(), 2);
    }

    #[test]
    fn one_line_keeps_its_mask_while_its_box_widens() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (w, h) = (160, 40);
        let target = gpu.create_render_target(w, h).unwrap();
        let format = TextFormat::new("Segoe UI", 16.0)
            .unwrap()
            .with_alignment(TextAlignment::Center);
        let mut shadows = TextShadows::default();
        // The alpha-weighted middle of what was drawn, in pixels from the left.
        let mut middle = |box_w: f32| {
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    shadow(
                        &mut shadows,
                        s,
                        "Tab",
                        &format,
                        Rect::from_xywh(0.0, 0.0, box_w, 30.0),
                    );
                    Ok(())
                })
                .unwrap();
            let pixels = target.read_pixels().unwrap();
            let (mut sum, mut weight) = (0.0, 0.0);
            for y in 0..h {
                for x in 0..w {
                    let a = alpha(&pixels, w, x, y) as f32;
                    sum += a * x as f32;
                    weight += a;
                }
            }
            sum / weight
        };
        let (narrow, wide) = (middle(100.0), middle(140.0));
        assert_eq!(shadows.len(), 1, "one mask for both boxes");
        assert!((wide - narrow - 20.0).abs() < 1.5, "{narrow} {wide}");
    }

    #[test]
    fn masks_share_pages_and_a_long_one_gets_its_own() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(100, 40).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let mut shadows = TextShadows::default();
        let pages = |shadows: &TextShadows| {
            let mut pages: Vec<*const Page> = shadows
                .masks
                .values()
                .filter_map(|m| m.bitmap.as_ref().map(|(page, _)| Rc::as_ptr(page)))
                .collect();
            pages.sort();
            pages.dedup();
            pages.len()
        };
        target
            .draw(|s| {
                for i in 0..60 {
                    let rect = Rect::from_xywh(0.0, 0.0, 80.0, 32.0);
                    shadow(&mut shadows, s, &format!("Label {i}"), &format, rect);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(shadows.len(), 60);
        assert_eq!(pages(&shadows), 1, "60 small labels fit one page");
        let long = TextFormat::new("Segoe UI", 40.0).unwrap();
        target
            .draw(|s| {
                let rect = Rect::from_xywh(0.0, 0.0, 2000.0, 60.0);
                shadow(&mut shadows, s, &"A long title ".repeat(6), &long, rect);
                shadow(
                    &mut shadows,
                    s,
                    "Label 60",
                    &format,
                    Rect::from_xywh(0.0, 0.0, 80.0, 32.0),
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(
            pages(&shadows),
            2,
            "the long one alone, the next label on the first page"
        );
    }

    #[test]
    fn masks_made_together_are_the_ones_made_one_by_one() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (w, h) = (240, 120);
        let target = gpu.create_render_target(w, h).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let texts = ["Report", "季度预算 final", "Holiday photos of 2026", "a"];
        let layouts = texts.map(|t| TextLayout::new(t, &format, 80.0, 40.0).unwrap());
        let captions: Vec<NameText<'_>> = (texts.iter().zip(&layouts))
            .map(|(text, layout)| NameText {
                layout,
                text,
                format: &format,
            })
            .collect();
        let draw = |together: bool, layers: u8| {
            let mut shadows = TextShadows::default();
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    if together {
                        shadows.prepare(s, &captions, soft(layers));
                        assert_eq!(shadows.len(), texts.len());
                    }
                    for (i, caption) in captions.iter().enumerate() {
                        let at = Vector2::new(20.0 + 110.0 * (i % 2) as f32, 50.0 * (i / 2) as f32);
                        shadows.draw(s, *caption, at, soft(layers));
                    }
                    assert_eq!(shadows.len(), texts.len());
                    Ok(())
                })
                .unwrap();
            target.read_pixels().unwrap()
        };
        let once = draw(false, 1);
        assert!(once.iter().any(|v| *v > 0));
        assert!(draw(true, 1) == once, "the same pixels");
        // Three layers: as if the shadow was drawn three times.
        let thrice = draw(true, 3);
        for (one, three) in once.chunks(4).zip(thrice.chunks(4)) {
            let clear = 1.0 - f32::from(one[3]) / 255.0;
            let expected = (1.0 - clear.powi(3)) * 255.0;
            assert!(
                (f32::from(three[3]) - expected).abs() < 4.0,
                "{one:?} {three:?}"
            );
        }
    }

    #[test]
    fn the_blur_weights_are_a_normalised_gaussian() {
        assert_eq!(gaussian(0.0), vec![1.0]);
        let w = gaussian(2.0);
        assert_eq!(w.len(), 13);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!(w[0], w[12]);
        assert!(w[6] > w[5] && w[5] > w[0]);
    }

    #[test]
    fn the_oldest_masks_go_first() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(40, 20).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let rect = Rect::from_xywh(0.0, 0.0, 40.0, 20.0);
        let mut shadows = TextShadows::default();
        target
            .draw(|s| {
                for i in 0..MAX_MASKS + 1 {
                    // Blank captions make no bitmap, so this stays quick.
                    shadow(&mut shadows, s, &" ".repeat(i + 1), &format, rect);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(shadows.len(), MAX_MASKS / 2 + 1);
    }
}
