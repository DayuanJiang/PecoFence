//! The shadow of light text: Windows' own, as under the names of its desktop icons
//! ([`TextShadow::windows`]), or a theme file's (`textShadow`). Each caption's shape is drawn once
//! into a small alpha mask and kept, so a redraw (a hover fade, a scroll frame) only fills the
//! cached masks in the shadow colour, and a fence at rest costs nothing. The masks share pages of
//! one bitmap each: a driver gives every bitmap a block of memory of its own, several times the
//! size of a small mask. The masks a frame lacks are best made together
//! ([`TextShadows::prepare`]): one by one each pays for its own begin and end of drawing.

use crate::gpu_bindings as b;
use crate::name_pictures::{NameText, PHASES};
use crate::panel::{Shown, drawing};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows_canvas::{ColorF, DrawingSession, Matrix3x2, TextFormat, TextLayout, Vector2};
use windows_core::{Interface, Result};

/// Masks kept for all fences together; past this many, the half drawn longest ago goes.
const MAX_MASKS: usize = 1024;
/// Side of a page of masks, in pixels (256 KB, about 50 labels at 100 %).
const PAGE: u32 = 512;
/// Height of a page for the masks of passing texts (64 KB): a clock with seconds needs a new mask
/// every second and drops it after `PASSING`, so a page of labels is no place for them.
const PASSING_PAGE: u32 = 128;

/// A text that changes (a clock, a script's rows) leaves a mask behind with every change: one
/// that was not drawn for this long goes when the next one is made.
const PASSING: Duration = Duration::from_secs(5);

/// A caption's shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShadow {
    pub color: ColorF,
    /// A theme file's: the blur (the Gaussian's standard deviation) and how far it falls below
    /// the text, in DIPs. None: Windows' own.
    pub soft: Option<(f32, f32)>,
    /// The text changes by itself (`PASSING`).
    pub passing: bool,
    /// The text is on its way to another place: any mask it has serves it, on whatever part of a
    /// pixel it is now.
    pub moving: bool,
}

/// How a mask is made of the text's pixels: copies of them moved across and then down, each with
/// its weight, added up (never over full). `touched`: a pixel the text only touches counts in
/// full. `reach`: how far past the text the result goes. All in pixels.
struct Kernel {
    across: Vec<(f32, f32)>,
    down: Vec<(f32, f32)>,
    touched: bool,
    reach: f32,
}

impl TextShadow {
    /// The shadow Windows draws under the names of its desktop icons, measured at 100, 125, 150
    /// and 175 %: each pixel the text touches darkens the 4 x 5 pixels around the one below and
    /// half a pixel right of it by a sixteenth, at every scale.
    pub fn windows(alpha: f32) -> Self {
        Self {
            color: ColorF::new(0.0, 0.0, 0.0, alpha),
            soft: None,
            passing: false,
            moving: false,
        }
    }

    /// How far past the text it reaches, in DIPs at 100 % or more.
    pub fn reach(&self) -> f32 {
        self.soft
            .map_or(3.0, |(blur, offset)| (blur * 3.0).ceil() + offset.ceil())
    }

    fn kernel(&self, scale: f32) -> Kernel {
        match self.soft {
            None => Kernel {
                across: [-1.0, 0.0, 1.0, 2.0].map(|d| (d, 0.25)).into(),
                down: [-1.0, 0.0, 1.0, 2.0, 3.0].map(|d| (d, 0.25)).into(),
                touched: true,
                reach: 3.0,
            },
            Some((blur, _)) => {
                let taps = gaussian(blur * scale);
                Kernel {
                    across: taps.clone(),
                    reach: (taps.len() / 2) as f32,
                    down: taps,
                    touched: false,
                }
            }
        }
    }
}

/// The texts on screen whose shadows another device will need, for the thread that makes it
/// ([`TextShadows::texts`]).
#[derive(Default)]
pub struct ShadowTexts(Vec<ShadowText>);

struct ShadowText {
    text: String,
    format: TextFormat,
    laid: (f32, f32),
    scale: f32,
    /// The Gaussian of a theme file's shadow, as in `name`; under 0: Windows' own shadow.
    blur: f32,
    part: Vector2,
}

// SAFETY: strings, numbers and DirectWrite text formats, which nothing changes once they are made
// and whose factory (the shared one) serves any thread.
unsafe impl Send for ShadowTexts {}

/// Their masks on that device.
pub struct ShadowsAhead(TextShadows);

// SAFETY: as for `DeviceAhead`, whose device the masks belong to: none of it belongs to the thread
// that made it, the maker hands the whole value over and never touches it again.
unsafe impl Send for ShadowsAhead {}

impl ShadowTexts {
    /// Draws the masks on `device`. What cannot be drawn is left to the draw that needs it.
    pub(crate) fn make(self, device: &b::ID2D1Device) -> ShadowsAhead {
        let mut shadows = TextShadows::default();
        if let Err(error) = self.make_in(&mut shadows, device) {
            tracing::debug!(%error, "caption shadows for a device made ahead: not made");
            shadows = TextShadows::default();
        }
        shadows.trim_maker();
        ShadowsAhead(shadows)
    }

    fn make_in(self, shadows: &mut TextShadows, device: &b::ID2D1Device) -> Result<()> {
        shadows.device = Some(Device::new(device.clone())?);
        let texts: Vec<(ShadowText, TextLayout)> = (self.0.into_iter())
            .filter_map(|t| {
                let layout = TextLayout::new(&t.text, &t.format, t.laid.0, t.laid.1).ok()?;
                Some((t, layout))
            })
            .collect();
        for alike in texts.chunk_by(|(a, _), (b, _)| (a.scale, a.blur) == (b.scale, b.blur)) {
            let (scale, blur) = (alike[0].0.scale, alike[0].0.blur);
            let captions: Vec<(NameText<'_>, Vector2)> = (alike.iter())
                .map(|(t, layout)| {
                    let caption = NameText {
                        layout,
                        text: &t.text,
                        format: &t.format,
                    };
                    let m = layout.metrics();
                    (
                        caption,
                        Vector2::new(t.part.x / scale - m.left, t.part.y / scale - m.top),
                    )
                })
                .collect();
            let place = Place {
                transform: Matrix3x2::scale(scale, scale),
                unit: 1.0,
                scale,
            };
            let shadow = TextShadow {
                soft: (blur >= 0.0).then_some((blur, 0.0)),
                ..TextShadow::windows(1.0)
            };
            shadows.make(&captions, &place, shadow)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct TextShadows {
    device: Option<Device>,
    masks: HashMap<u64, Mask>,
    /// By a caption's name without its part of a pixel ([`ANY`]): the last mask made for it.
    any: HashMap<u64, u64>,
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
    /// The pages new masks go to, filled row by row: one for texts that stay, one for passing
    /// ones. A page lives while a mask is on it.
    shelves: [Option<Shelf>; 2],
}

/// An alpha-only bitmap holding masks.
struct Page(b::ID2D1Bitmap1);

struct Shelf {
    page: Rc<Page>,
    /// Where the next mask of the current row goes, and the row's height so far.
    x: u32,
    y: u32,
    row_h: u32,
}

/// A drawing context of its own to make masks in (the caller's context is inside a surface
/// draw, with its clips and layers pushed), the opaque brush for the glyphs, and the two
/// bitmaps the masks are blurred in, with their size: as large as the masks made so far needed,
/// up to a page. (A clock keeps them: its ticks are quiet draws, which no trim follows. Of a
/// page's size they were 2 MB of graphics memory at rest for a text of 170 x 60 pixels.)
struct Maker {
    context: b::ID2D1DeviceContext,
    glyphs: b::ID2D1SolidColorBrush,
    blur: Option<([b::ID2D1Bitmap1; 2], (u32, u32))>,
}

struct Mask {
    text: String,
    /// Holds the format, so its address stays its name while the mask lives.
    format: TextFormat,
    size: [u32; 6],
    /// The box the text was laid out in, in DIPs.
    laid: (f32, f32),
    /// The page holding the mask and its pixels there; None: no glyphs to shadow.
    bitmap: Option<(Rc<Page>, b::D2D_RECT_F)>,
    /// The room round the text in the mask, in pixels, and the part of a pixel the text starts at.
    pad: f32,
    part: Vector2,
    used: u64,
    /// The draw it was last used in.
    shown: Option<Shown>,
    passing: bool,
    drawn: Instant,
}

/// Where a context draws: its transform, the pixels to a unit of it, and to a DIP of the text
/// (in steps of 1/64, so that a mask serves a press that shrinks an icon a little).
struct Place {
    transform: Matrix3x2,
    unit: f32,
    scale: f32,
}

impl Place {
    fn of(context: &b::ID2D1DeviceContext) -> Self {
        let (mut transform, mut dpi) = (Matrix3x2::identity(), (96.0, 96.0));
        unsafe {
            context.GetTransform(&mut transform);
            context.GetDpi(&mut dpi.0, &mut dpi.1);
        }
        let unit = dpi.0 / 96.0;
        let size = transform.m11.hypot(transform.m12) * unit;
        Self {
            transform,
            unit,
            scale: ((size * 64.0).round() / 64.0).max(0.25),
        }
    }

    /// Where `caption`'s text starts, in pixels, when its layout box has its top left at `origin`,
    /// and how far into a pixel that is: text that starts at another part of a pixel touches other
    /// pixels. (Turned text has no pixel: None.)
    fn start(&self, caption: NameText<'_>, origin: Vector2) -> (Option<Vector2>, Vector2) {
        let (t, m) = (&self.transform, caption.layout.metrics());
        if t.m12 != 0.0 || t.m21 != 0.0 || t.m11 == 0.0 || t.m22 == 0.0 {
            return (None, Vector2::zero());
        }
        let split = |v: f32| {
            let px = v * self.unit;
            (px, px - ((px * PHASES).round() / PHASES).floor())
        };
        let x = split((origin.x + m.left) * t.m11 + t.m31);
        let y = split((origin.y + m.top) * t.m22 + t.m32);
        (Some(Vector2::new(x.0, y.0)), Vector2::new(x.1, y.1))
    }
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
    fn new(device: b::ID2D1Device) -> Result<Self> {
        let maker = Maker::new(&device)?;
        Ok(Self {
            // (A brush of one context of a device serves in all of them.)
            fill: unsafe { (maker.context).CreateSolidColorBrush(&color(ColorF::BLACK), None)? },
            device,
            maker: Some(maker),
            shelves: [None, None],
        })
    }

    fn maker(&mut self) -> Result<&mut Maker> {
        Ok(match &mut self.maker {
            Some(maker) => maker,
            none => none.insert(Maker::new(&self.device)?),
        })
    }

    /// Room for a mask of `size` pixels: its page and its pixels there.
    fn place(&mut self, size: (u32, u32), passing: bool) -> Result<(Rc<Page>, b::D2D_RECT_F)> {
        // A clear pixel right of and below each mask keeps its neighbours out of its edges.
        let (w, h) = (size.0 + 1, size.1 + 1);
        let page_h = if passing { PASSING_PAGE } else { PAGE };
        if w > PAGE || h > page_h {
            // Wider or taller than a page (a long title at a high DPI): a page of its own.
            let page = self.maker()?.page(side(w), side(h))?;
            return Ok((Rc::new(page), pixels(0, 0, size)));
        }
        let mut shelf = self.shelves[usize::from(passing)].take();
        if let Some(s) = &mut shelf
            && s.x + w > PAGE
        {
            (s.x, s.y, s.row_h) = (0, s.y + s.row_h, 0);
        }
        let mut shelf = match shelf {
            Some(s) if s.y + h <= page_h => s,
            _ => Shelf {
                page: Rc::new(self.maker()?.page(PAGE, page_h)?),
                x: 0,
                y: 0,
                row_h: 0,
            },
        };
        let placed = (shelf.page.clone(), pixels(shelf.x, shelf.y, size));
        shelf.x += w;
        shelf.row_h = shelf.row_h.max(h);
        self.shelves[usize::from(passing)] = Some(shelf);
        Ok(placed)
    }
}

/// The side of a bitmap that holds `v` pixels: a power of two up to a page's. Without a graphics
/// card what is drawn into and read from other sizes is off by a level or two here and there.
fn side(v: u32) -> u32 {
    if v <= PAGE { v.next_power_of_two() } else { v }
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

    /// Draws the masks of `new`, all on one page, at `scale`: the glyphs, then `kernel`'s copies
    /// of them: plain bitmap draws, which need none of the memory a Direct2D blur effect keeps
    /// once it has run. The passes run in colour bitmaps (Direct2D does not add up alpha-only
    /// ones); only the page is alpha-only.
    fn render(
        &mut self,
        new: &[(&New<'_>, &Rc<Page>, b::D2D_RECT_F)],
        scale: f32,
        kernel: &Kernel,
    ) -> Result<()> {
        let Some((_, page, first)) = new.first() else {
            return Ok(());
        };
        // The part of the page the new masks lie in, and that part in the blur's bitmaps.
        let part = new.iter().fold(*first, |a, (_, _, r)| b::D2D_RECT_F {
            left: a.left.min(r.left),
            top: a.top.min(r.top),
            right: a.right.max(r.right),
            bottom: a.bottom.max(r.bottom),
        });
        let (w, h) = (part.right - part.left, part.bottom - part.top);
        let (own, size) = (pixels(0, 0, (w as u32, h as u32)), (w as u32, h as u32));
        let (blurred, has) = match self.blur.take() {
            Some(kept) if size.0 <= kept.1.0 && size.1 <= kept.1.1 => kept,
            small => {
                let was = small.map_or((0, 0), |s| s.1);
                let size = match size.0 <= PAGE && size.1 <= PAGE {
                    true => (side(size.0.max(was.0)), side(size.1.max(was.1))),
                    false => size,
                };
                let one = || self.bitmap(size, b::DXGI_FORMAT_B8G8R8A8_UNORM, None);
                ([one()?, one()?], size)
            }
        };
        let [glyphs, across] = &blurred;
        // Six times the double: a pixel that is 1/64 full is full.
        let double = [(0.0, 1.0); 2];
        let touched = if kernel.touched { 6 } else { 0 };
        let passes = (std::iter::repeat_n(&double[..], touched))
            .map(|taps| (taps, 0.0, 0.0))
            .chain([(&kernel.across[..], 1.0, 0.0), (&kernel.down[..], 0.0, 1.0)]);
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
                    &(Matrix3x2::scale(scale, scale)
                        * Matrix3x2::translation(new.at.x - part.left, new.at.y - part.top)),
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
            let (mut from, mut to) = (glyphs, across);
            for (taps, dx, dy) in passes {
                context.SetTarget(to);
                context.Clear(Some(&clear));
                for (d, weight) in taps {
                    let dest = b::D2D_RECT_F {
                        left: d * dx,
                        top: d * dy,
                        right: w + d * dx,
                        bottom: h + d * dy,
                    };
                    context.DrawBitmap(from, Some(&dest), *weight, nearest, Some(&own), None);
                }
                std::mem::swap(&mut from, &mut to);
            }
            context.SetPrimitiveBlend(b::D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            // The masks that lie in this part already keep their pixels: nothing is drawn there.
            context.SetTarget(&page.0);
            context.DrawBitmap(from, Some(&part), 1.0, nearest, Some(&own), None);
            let ended = context.EndDraw(None, None);
            context.SetTarget(None::<&b::ID2D1Image>);
            ended.ok()?;
        }
        self.blur = (has.0 <= PAGE && has.1 <= PAGE).then_some((blurred, has));
        Ok(())
    }

    /// A clear alpha-only page of `w` x `h` pixels for masks.
    fn page(&self, w: u32, h: u32) -> Result<Page> {
        let clear = vec![0u8; (w * h) as usize];
        let bitmap = self.bitmap((w, h), b::DXGI_FORMAT_A8_UNORM, Some(&clear))?;
        Ok(Page(bitmap))
    }
}

/// A Gaussian with standard deviation `sigma` pixels as copies and their weights, out to three of
/// them on each side; a single one when it is too narrow to blur.
fn gaussian(sigma: f32) -> Vec<(f32, f32)> {
    if sigma < 0.3 {
        return vec![(0.0, 1.0)];
    }
    let r = (sigma * 3.0).ceil() as i32;
    let taps: Vec<(f32, f32)> = (-r..=r)
        .map(|d| (d as f32, (-((d * d) as f32) / (2.0 * sigma * sigma)).exp()))
        .collect();
    let sum: f32 = taps.iter().map(|t| t.1).sum();
    taps.iter().map(|t| (t.0, t.1 / sum)).collect()
}

/// The name of `caption`'s mask, and what else tells it from others: its layout box (0 x 0 for
/// one line that fits it), scale, blur and the part of a pixel it starts at (in `PHASES`), as bits. One line that fits its box has
/// the same glyphs in any box it fits: only where they sit changes (alignment), so a tab or
/// title that widens or narrows keeps its mask.
fn name(caption: NameText<'_>, scale: f32, part: Vector2, shadow: TextShadow) -> (u64, [u32; 6]) {
    let m = caption.layout.metrics();
    let fits = m.line_count <= 1
        && m.width_including_trailing_whitespace <= m.layout_width
        && m.height <= m.layout_height;
    let (w, h) = match fits {
        true => (0.0, 0.0),
        false => (m.layout_width, m.layout_height),
    };
    let blur = shadow.soft.map_or(-1.0, |s| s.0);
    // (In steps: a box that moves is a hair wider or narrower at every place.)
    let step = |v: f32| (v * PHASES).round();
    let size = [step(w), step(h), scale, blur, step(part.x), step(part.y)].map(f32::to_bits);
    let mut hasher = DefaultHasher::new();
    (caption.text, caption.format.raw().as_raw() as usize, size).hash(&mut hasher);
    (hasher.finish(), size)
}

/// Stands for every part of a pixel in the `name` of a caption.
const ANY: Vector2 = Vector2 { x: -1.0, y: -1.0 };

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
            self.on_device(context, |s| s.try_draw(context, caption, origin, shadow));
        }
    }

    /// Makes the masks `captions` (with the top left of their layout boxes) still lack for
    /// `shadow`, all in one go.
    pub fn prepare(
        &mut self,
        session: &DrawingSession<'_>,
        captions: &[(NameText<'_>, Vector2)],
        shadow: TextShadow,
    ) {
        if let Ok(context) = session.raw().cast() {
            self.on_device(&context, |s| s.make(captions, &Place::of(&context), shadow));
        }
    }

    /// Runs `work` with the masks of the context's device.
    fn on_device(
        &mut self,
        context: &b::ID2D1DeviceContext,
        work: impl FnOnce(&mut Self) -> Result<()>,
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
                self.device = Some(Device::new(device)?);
            }
            work(self)
        };
        if let Err(error) = run() {
            tracing::warn!(%error, "text shadow unavailable; drawing text without it");
            self.failed_on = Some(id);
            self.masks.clear();
        }
    }

    /// The name of the mask `caption` needs at `part` of a pixel, and whether it is there. (For a
    /// text in motion the one it has serves.)
    fn find(
        &self,
        caption: NameText<'_>,
        scale: f32,
        part: Vector2,
        shadow: TextShadow,
    ) -> (u64, [u32; 6], bool) {
        let (key, size) = name(caption, scale, part, shadow);
        let is = |key: &u64, like: usize| {
            self.masks.get(key).is_some_and(|mask| {
                mask.text == caption.text
                    && mask.format.raw().as_raw() == caption.format.raw().as_raw()
                    && mask.size[..like] == size[..like]
            })
        };
        if is(&key, size.len()) {
            return (key, size, true);
        }
        if shadow.moving
            && let Some(&other) = self.any.get(&name(caption, scale, ANY, shadow).0)
            && is(&other, 4)
        {
            return (other, size, true);
        }
        (key, size, false)
    }

    fn try_draw(
        &mut self,
        context: &b::ID2D1DeviceContext,
        caption: NameText<'_>,
        origin: Vector2,
        shadow: TextShadow,
    ) -> Result<()> {
        let place = Place::of(context);
        let (start, part) = place.start(caption, origin);
        let (key, _, there) = self.find(caption, place.scale, part, shadow);
        self.clock += 1;
        if !there {
            self.make(&[(caption, origin)], &place, shadow)?;
        }
        let Some(mask) = self.masks.get_mut(&key) else {
            return Ok(());
        };
        (mask.used, mask.drawn) = (self.clock, Instant::now());
        mask.shown = drawing();
        let (Some((page, source)), Some(device)) = (&mask.bitmap, &self.device) else {
            return Ok(());
        };
        let (scale, t, m) = (place.scale, &place.transform, caption.layout.metrics());
        let down = shadow.soft.map_or(0.0, |(_, offset)| offset * scale);
        let at = match start {
            // Whole pixels onto whole pixels.
            Some(s) => {
                let (x, y) = ((s.x - mask.part.x).round(), (s.y - mask.part.y).round());
                Vector2::new(
                    ((x - mask.pad) / place.unit - t.m31) / t.m11,
                    ((y - mask.pad + down.round()) / place.unit - t.m32) / t.m22,
                )
            }
            None => Vector2::new(
                origin.x + m.left - mask.pad / scale,
                origin.y + m.top + (down - mask.pad) / scale,
            ),
        };
        let dest = b::D2D_RECT_F {
            left: at.x,
            top: at.y,
            right: at.x + (source.right - source.left) / scale,
            bottom: at.y + (source.bottom - source.top) / scale,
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

    fn make(
        &mut self,
        captions: &[(NameText<'_>, Vector2)],
        place: &Place,
        shadow: TextShadow,
    ) -> Result<()> {
        let started = Instant::now();
        let scale = place.scale;
        let kernel = shadow.kernel(scale);
        let mut new: Vec<New<'_>> = Vec::new();
        for &(caption, origin) in captions {
            let part = place.start(caption, origin).1;
            let (key, size, there) = self.find(caption, scale, part, shadow);
            if there || new.iter().any(|n| n.key == key) {
                continue;
            }
            self.any.insert(name(caption, scale, ANY, shadow).0, key);
            let m = caption.layout.metrics();
            // A little more room than the shadow's reach holds glyph overhangs.
            let pad = kernel.reach + (2.0 * scale).ceil();
            let w = (part.x + m.width * scale).ceil() + 2.0 * pad;
            let h = (part.y + m.height * scale).ceil() + 2.0 * pad;
            let bitmap = match &mut self.device {
                Some(device) if !caption.text.trim().is_empty() && m.width > 0.0 => {
                    Some(device.place((w as u32, h as u32), shadow.passing)?)
                }
                _ => None,
            };
            let corner = bitmap.as_ref().map_or((0.0, 0.0), |(_, r)| (r.left, r.top));
            new.push(New {
                key,
                caption,
                at: Vector2::new(
                    corner.0 + pad + part.x - m.left * scale,
                    corner.1 + pad + part.y - m.top * scale,
                ),
                mask: Mask {
                    text: caption.text.to_string(),
                    format: caption.format.clone(),
                    size,
                    laid: (m.layout_width, m.layout_height),
                    bitmap,
                    pad,
                    part,
                    used: self.clock,
                    shown: None,
                    passing: shadow.passing,
                    drawn: started,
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
                (device.maker()?).render(on_a_page, scale, &kernel)?;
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
        if shadow.passing {
            self.masks
                .retain(|_, m| !m.passing || m.drawn.elapsed() < PASSING);
        }
        if self.masks.len() + new.len() > MAX_MASKS {
            self.forget_older_half();
        }
        self.masks.extend(new.into_iter().map(|n| (n.key, n.mask)));
        if self.any.len() > MAX_MASKS {
            let masks = &self.masks;
            self.any.retain(|_, key| masks.contains_key(key));
        }
        Ok(())
    }

    /// Once drawing has gone quiet: lets go of the context new masks are made in, and the blur's
    /// resources with it, and of the masks of texts no panel shows any more. (Kept, the names of
    /// a scroll through 800 icons held 2.5 MB of graphics memory at 100 %, and up to 8 MB at
    /// 150 %.) The next new caption makes the context again.
    pub fn trim(&mut self) {
        let had = self.masks.len();
        self.masks
            .retain(|_, m| m.shown.as_ref().is_some_and(Shown::still));
        let (kept, dropped) = (self.masks.len(), had - self.masks.len());
        if dropped > 0 {
            tracing::debug!(
                kept,
                dropped,
                "caption shadows no fence shows any more dropped"
            );
        }
        self.any.retain(|_, key| self.masks.contains_key(key));
        self.trim_maker();
        for shelf in self.device.iter_mut().flat_map(|d| &mut d.shelves) {
            shelf.take_if(|s| Rc::strong_count(&s.page) == 1);
        }
    }

    fn trim_maker(&mut self) {
        if let Some(device) = &mut self.device {
            device.maker = None;
        }
    }

    /// The texts on screen, for `ShadowTexts::make`. Passing ones are left out: they have changed
    /// by the time the other device is there, and some are laid out with GDI's advances.
    pub fn texts(&self) -> ShadowTexts {
        let mut texts: Vec<ShadowText> = (self.masks.values())
            .filter(|m| !m.passing && m.shown.as_ref().is_some_and(Shown::still))
            .map(|m| ShadowText {
                text: m.text.clone(),
                format: m.format.clone(),
                laid: m.laid,
                scale: f32::from_bits(m.size[2]),
                blur: f32::from_bits(m.size[3]),
                part: m.part,
            })
            .collect();
        texts.sort_by(|a, b| (a.scale.total_cmp(&b.scale)).then(a.blur.total_cmp(&b.blur)));
        ShadowTexts(texts)
    }

    /// The device `ahead` was made for takes over.
    pub fn take_over(&mut self, ahead: ShadowsAhead) {
        *self = ahead.0;
    }

    /// The text is drawn from its kept picture (`name_pictures`), shadow and all: its mask is in
    /// use as if it had been drawn.
    pub fn touch(
        &mut self,
        session: &DrawingSession<'_>,
        caption: NameText<'_>,
        origin: Vector2,
        shadow: TextShadow,
    ) {
        let Ok(context) = session.raw().cast() else {
            return;
        };
        let place = Place::of(&context);
        let part = place.start(caption, origin).1;
        let key = self.find(caption, place.scale, part, shadow).0;
        if let Some(mask) = self.masks.get_mut(&key) {
            mask.shown = drawing();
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
    use windows_canvas::{GpuDevice, Rect, TextAlignment};

    fn soft() -> TextShadow {
        TextShadow {
            soft: Some((3.0, 4.0)),
            ..TextShadow::windows(1.0)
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
        shadows.draw(s, caption, Vector2::new(rect.left, rect.top), soft());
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
    fn at_rest_only_the_shadows_a_panel_shows_are_kept() {
        use crate::panel::numbered;
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(200, 60).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let mut shadows = TextShadows::default();
        // The names `names` in a panel: all of it drawn, or a part.
        let show = |shadows: &mut TextShadows, panel: &Rc<_>, all: bool, names: &[i32]| {
            numbered(panel, all, || {
                target.draw(|s| {
                    for i in names {
                        let rect = Rect::from_xywh(0.0, 0.0, 80.0, 32.0);
                        shadow(shadows, s, &format!("Label {i}"), &format, rect);
                    }
                    Ok(())
                })
            })
            .unwrap();
        };
        let (scrolled, other) = (Rc::default(), Rc::default());
        show(&mut shadows, &other, true, &[1]);
        for i in 0..100 {
            show(&mut shadows, &scrolled, true, &[2 * i + 10, 2 * i + 11]);
        }
        show(&mut shadows, &scrolled, false, &[2]);
        assert_eq!(shadows.len(), 202);
        shadows.trim();
        assert_eq!(
            shadows.len(),
            4,
            "the other panel's name, the last whole draw's two and the part's"
        );
        drop(other);
        shadows.trim();
        assert_eq!(shadows.len(), 3, "a panel that is gone shows nothing");
        drop(scrolled);
        shadows.trim();
        assert!(shadows.is_empty() && shadows.device.unwrap().shelves[0].is_none());
    }

    #[test]
    fn shadows_made_ahead_on_another_thread_are_the_ones_the_next_draw_wants() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let label = TextFormat::new("Segoe UI", 12.0)
            .unwrap()
            .with_alignment(TextAlignment::Center);
        let title = TextFormat::new("Segoe UI", 14.0).unwrap();
        let texts = [
            ("Report", &label, 74.0),
            ("Holiday photos of the year 2026", &label, 74.0),
            ("季度预算", &title, 300.0),
        ];
        let draw = |gpu: &GpuDevice, shadows: &mut TextShadows, zoom: f32, kind: TextShadow| {
            let target = gpu.create_render_target(480, 160).unwrap();
            let panel = Rc::default();
            crate::panel::numbered(&panel, true, || {
                target.draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    s.set_transform(&Matrix3x2::scale(zoom, zoom));
                    for (i, (text, format, width)) in texts.iter().enumerate() {
                        let layout = TextLayout::new(text, format, *width, 34.0)?;
                        let caption = NameText {
                            layout: &layout,
                            text,
                            format,
                        };
                        let at = Vector2::new(8.3 + 90.0 * i as f32, 6.0);
                        shadows.draw(s, caption, at, kind);
                    }
                    Ok(())
                })
            })
            .unwrap();
            (panel, target.read_pixels().unwrap())
        };
        for (zoom, kind) in [
            (1.0, TextShadow::windows(1.0)),
            (1.5, TextShadow::windows(1.0)),
            (1.25, soft()),
        ] {
            let mut shadows = TextShadows::default();
            let (_panel, before) = draw(&gpu, &mut shadows, zoom, kind);
            assert_eq!(shadows.texts().0.len(), texts.len());
            let on_screen = shadows.texts();
            let made = std::thread::spawn(move || {
                crate::stack::RenderStack::make_device_ahead(true, on_screen)
            });
            let mut made = made.join().unwrap().unwrap();
            shadows.take_over(made.shadows.take().unwrap());
            assert_eq!(shadows.len(), texts.len());
            let (_panel, after) = draw(made.gpu(), &mut shadows, zoom, kind);
            assert_eq!(shadows.len(), texts.len(), "no other shadow was made");
            assert!(shadows.device.unwrap().maker.is_none(), "nor any again");
            assert!(before == after, "the same pixels");
        }
    }

    #[test]
    fn a_clock_at_rest_holds_no_more_than_its_text_needs() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let target = gpu.create_render_target(200, 60).unwrap();
        let format = TextFormat::new("Segoe UI", 28.0).unwrap();
        let mut shadows = TextShadows::default();
        for second in 10..16 {
            let text = format!("10:24:{second}");
            let layout = TextLayout::new(&text, &format, 180.0, 40.0).unwrap();
            let caption = NameText {
                layout: &layout,
                text: &text,
                format: &format,
            };
            let kind = TextShadow {
                passing: true,
                ..TextShadow::windows(1.0)
            };
            target
                .draw(|s| {
                    shadows.draw(s, caption, Vector2::new(8.0, 8.0), kind);
                    Ok(())
                })
                .unwrap();
        }
        let device = shadows.device.unwrap();
        let (w, h) = device.maker.unwrap().blur.unwrap().1;
        assert!(w <= 256 && h <= 64, "{w} x {h}");
        assert!(device.shelves[0].is_none(), "no page of labels for it");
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
        let captions: Vec<(NameText<'_>, Vector2)> = (texts.iter().zip(&layouts).enumerate())
            .map(|(i, (text, layout))| {
                let caption = NameText {
                    layout,
                    text,
                    format: &format,
                };
                let at = Vector2::new(20.3 + 110.0 * (i % 2) as f32, 50.0 * (i / 2) as f32);
                (caption, at)
            })
            .collect();
        let draw = |together: bool, kind: TextShadow| {
            let mut shadows = TextShadows::default();
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    if together {
                        shadows.prepare(s, &captions, kind);
                        assert_eq!(shadows.len(), texts.len());
                    }
                    for (caption, at) in &captions {
                        shadows.draw(s, *caption, *at, kind);
                    }
                    assert_eq!(shadows.len(), texts.len());
                    Ok(())
                })
                .unwrap();
            target.read_pixels().unwrap()
        };
        for kind in [soft(), TextShadow::windows(1.0)] {
            let once = draw(false, kind);
            assert!(once.iter().any(|v| *v > 0));
            assert!(draw(true, kind) == once, "the same pixels");
        }
    }

    #[test]
    fn a_text_in_motion_uses_the_mask_it_has() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (w, h) = (160, 60);
        let target = gpu.create_render_target(w, h).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let mut shadows = TextShadows::default();
        // The pixels of the shadow, with the text's box at `x`, `width` wide.
        let mut draw = |text: &str, x: f32, width: f32, moving: bool| {
            let layout = TextLayout::new(text, &format, width, 40.0).unwrap();
            let caption = NameText {
                layout: &layout,
                text,
                format: &format,
            };
            let kind = TextShadow {
                moving,
                ..TextShadow::windows(1.0)
            };
            target
                .draw(|s| {
                    s.clear(ColorF::TRANSPARENT);
                    shadows.draw(s, caption, Vector2::new(x, 8.0), kind);
                    Ok(())
                })
                .unwrap();
            (shadows.len(), target.read_pixels().unwrap())
        };
        for (n, text) in ["Report", "Holiday photos of 2026"].into_iter().enumerate() {
            let (masks, rest) = draw(text, 10.4, 60.0, false);
            assert_eq!(masks, 2 * n + 1);
            // On its way, a hair narrower: the same mask, whole pixels on.
            let (masks, moved) = draw(text, 15.6, 59.9999, true);
            assert_eq!(masks, 2 * n + 1);
            let moved_by = |d: usize| {
                (0..(h * w) as usize)
                    .filter(|i| i % (w as usize) < w as usize - 8)
                    .all(|i| moved[(i + d) * 4 + 3] == rest[i * 4 + 3])
            };
            assert!(moved_by(5));
            // At rest there: its own.
            assert_eq!(draw(text, 15.6, 60.0, false).0, 2 * n + 2);
        }
    }

    #[test]
    fn the_shadow_of_windows_is_a_sixteenth_for_each_pixel_the_text_touches() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let gpu = GpuDevice::new_or_warp().unwrap();
        let (w, h) = (200, 60);
        let target = gpu.create_render_target(w, h).unwrap();
        let format = TextFormat::new("Segoe UI", 12.0).unwrap();
        let text = "季度 final";
        let layout = TextLayout::new(text, &format, 80.0, 20.0).unwrap();
        let caption = NameText {
            layout: &layout,
            text,
            format: &format,
        };
        for (zoom, x) in [(1.0, 10.0), (1.0, 10.5), (1.5, 10.0), (1.25, 10.2)] {
            let draw = |shadow: bool| {
                let mut shadows = TextShadows::default();
                target
                    .draw(|s| {
                        s.clear(ColorF::TRANSPARENT);
                        s.set_transform(&Matrix3x2::scale(zoom, zoom));
                        let at = Vector2::new(x, 8.0);
                        if shadow {
                            shadows.draw(s, caption, at, TextShadow::windows(1.0));
                        } else {
                            let black = s.create_solid_brush(ColorF::BLACK)?;
                            s.draw_text_layout(at, &layout, &black);
                        }
                        Ok(())
                    })
                    .unwrap();
                target.read_pixels().unwrap()
            };
            let (text, shadow) = (draw(false), draw(true));
            let touched = |x: i32, y: i32| {
                let inside = x >= 0 && y >= 0 && x < w as i32 && y < h as i32;
                inside && alpha(&text, w, x as u32, y as u32) > 4
            };
            for (x, y) in (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))) {
                let near = (-1..=3)
                    .flat_map(|dy| (-1..=2).map(move |dx| (dx, dy)))
                    .filter(|(dx, dy)| touched(x - dx, y - dy));
                let expected = (near.count() as f32 / 16.0).min(1.0) * 255.0;
                let drawn = f32::from(alpha(&shadow, w, x as u32, y as u32));
                assert!(
                    (drawn - expected).abs() < 4.0,
                    "at {x},{y}, zoom {zoom}: {drawn}, expected {expected}"
                );
            }
        }
    }

    #[test]
    fn the_blur_weights_are_a_normalised_gaussian() {
        assert_eq!(gaussian(0.0), vec![(0.0, 1.0)]);
        let w = gaussian(2.0);
        assert_eq!(w.len(), 13);
        assert!((w.iter().map(|t| t.1).sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!((w[0].0, w[12].0, w[0].1), (-6.0, 6.0, w[12].1));
        assert!(w[6].1 > w[5].1 && w[5].1 > w[0].1);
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
