//! GPU glass over a shared wallpaper texture. Movement only updates a transform:
//! the displacement field, specular ring, source upload and effect graph stay resident.
use crate::{Image, MonitorBackdrop, gpu_bindings as b, theme::Lens};
use std::{
    collections::HashMap,
    rc::{Rc, Weak},
};
use windows_canvas::{DrawingSession, Matrix3x2, Rect, Vector2};
use windows_core::{Interface, Result};

/// How much Liquid Glass frosts a live wallpaper frame, in DIPs. The still path applies the
/// same blur on the CPU (`MonitorRecipe::show_live`).
pub const LIVE_FROST_DIP: f32 = 3.0;

/// A live wallpaper window's latest frame, on the renderer's Direct3D device.
#[derive(Clone, Copy, Debug)]
pub struct LiveTexture {
    /// The frame's `ID3D11Texture2D`, as a raw pointer. Valid until the capturer's next frame
    /// and only on the thread that draws.
    pub texture: usize,
    /// The window rectangle the frame covers (virtual-screen pixels).
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// The live texture Liquid Glass shows instead of the wallpaper, and the frost it gets.
#[derive(Clone, Copy)]
pub struct LiveGlass<'a> {
    pub texture: LiveTexture,
    /// Gaussian blur sigma in screen pixels (`LIVE_FROST_DIP` × DPI scale).
    pub frost_sigma: f32,
    /// Rows of the picture, spread evenly from the top of the frame's window to its bottom
    /// and as wide as the frame: what the text colours over it are picked from. None until
    /// the first rows have come from the graphics card.
    pub sample: Option<&'a Image>,
}

impl LiveGlass<'_> {
    /// The live picture under the screen rectangle (`x`, `y`, `w`, `h`), for picking a text
    /// colour as from a still wallpaper's sample: the rows of `sample` that lie in it.
    pub fn sample_under(&self, [x, y, w, h]: [i32; 4]) -> Option<Image> {
        let rows = self.sample?;
        let window = &self.texture;
        let row = |y: i32| (y - window.top) * rows.height as i32 / (window.height as i32).max(1);
        Some(rows.crop(x - window.left, row(y), w, (row(y + h) - row(y)).max(1)))
    }
}

fn property<T: Copy>(effect: &b::ID2D1Effect, index: i32, kind: i32, value: &T) -> Result<()> {
    // Only POD scalar/float arrays are passed by this module.
    let bytes = unsafe { std::slice::from_raw_parts((value as *const T).cast(), size_of::<T>()) };
    unsafe { effect.SetValue(index as u32, kind, bytes).ok() }
}

fn scalar(effect: &b::ID2D1Effect, index: i32, value: f32) -> Result<()> {
    property(effect, index, b::D2D1_PROPERTY_TYPE_FLOAT, &value)
}

fn enumeration(effect: &b::ID2D1Effect, index: i32, value: i32) -> Result<()> {
    property(effect, index, b::D2D1_PROPERTY_TYPE_ENUM, &value)
}

fn matrix(effect: &b::ID2D1Effect, value: [f32; 6]) -> Result<()> {
    property(
        effect,
        b::D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX,
        b::D2D1_PROPERTY_TYPE_MATRIX_3X2,
        &value,
    )
}

fn color_matrix(effect: &b::ID2D1Effect, value: [f32; 20]) -> Result<()> {
    enumeration(
        effect,
        b::D2D1_COLORMATRIX_PROP_ALPHA_MODE,
        b::D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT,
    )?;
    property(
        effect,
        b::D2D1_COLORMATRIX_PROP_COLOR_MATRIX,
        b::D2D1_PROPERTY_TYPE_MATRIX_5X4,
        &value,
    )
}

fn bitmap(
    context: &b::ID2D1DeviceContext,
    width: u32,
    height: u32,
    data: *const std::ffi::c_void,
    pitch: u32,
    format: b::DXGI_FORMAT,
) -> Result<b::ID2D1Bitmap1> {
    let properties = b::D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: b::D2D1_PIXEL_FORMAT {
            format,
            alphaMode: b::D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: b::D2D1_BITMAP_OPTIONS_NONE,
        ..Default::default()
    };
    unsafe {
        context.CreateBitmap(
            b::D2D_SIZE_U { width, height },
            Some(data),
            pitch,
            &properties,
        )
    }
}

struct Wallpaper {
    image: b::ID2D1Image,
}

struct Upload {
    source: Weak<Vec<MonitorBackdrop>>,
    wallpaper: Rc<Wallpaper>,
}

/// Shared by every fence on this D2D device. Rc identity tracks wallpaper/theme changes.
/// An upload lives as long as its backdrop set: the full-resolution pixels are gone after
/// the upload, so the app's bounded round-trip cache decides how many textures stay.
#[derive(Default)]
pub struct WallpaperCache {
    /// Most recent first.
    entries: Vec<Upload>,
    /// Live frames wrapped for Direct2D, by their texture pointer. A stream reuses two
    /// textures, so this stays small; a bitmap keeps its texture alive, so they are dropped
    /// when a stream ends (`forget_live`) and with a new device.
    live: HashMap<usize, b::ID2D1Bitmap1>,
    pub uploads: u64,
}

impl WallpaperCache {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.live.clear();
    }

    /// A stream ended: lets go of the bitmaps over its textures, which free their memory once
    /// the fences have drawn without them.
    pub fn forget_live(&mut self) {
        self.live.clear();
    }

    /// A Direct2D bitmap over a live frame's texture. It stays valid while the stream lives:
    /// both are on this device, and the stream reuses the texture rather than freeing it.
    fn live_bitmap(
        &mut self,
        context: &b::ID2D1DeviceContext,
        pointer: usize,
    ) -> Result<b::ID2D1Bitmap1> {
        if let Some(bitmap) = self.live.get(&pointer) {
            return Ok(bitmap.clone());
        }
        let raw = pointer as *mut core::ffi::c_void;
        // SAFETY: the capturer keeps the texture alive; it lives on this D2D device's D3D
        // device, which `CreateBitmapFromDxgiSurface` requires.
        let texture = unsafe { b::ID3D11Texture2D::from_raw_borrowed(&raw) }.ok_or_else(|| {
            windows_core::Error::from_hresult(windows_core::HRESULT(0x80070057u32 as i32))
        })?;
        let surface: b::IDXGISurface = texture.cast()?;
        let properties = b::D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: b::D2D1_PIXEL_FORMAT {
                format: b::DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: b::D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: b::D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let bitmap = unsafe { context.CreateBitmapFromDxgiSurface(&surface, Some(&properties)) }?;
        self.live.insert(pointer, bitmap.clone());
        Ok(bitmap)
    }

    /// Releases the textures of sets nobody holds any more (a replaced wallpaper, or every
    /// set after leaving Liquid Glass, when `get` no longer runs).
    pub fn prune(&mut self) {
        self.entries.retain(|e| e.source.strong_count() > 0);
    }

    /// Uploads `sources` now instead of at its first draw (see `BitmapCache::preload_wallpaper`).
    pub(crate) fn preload(
        &mut self,
        context: &b::ID2D1DeviceContext,
        sources: &Rc<Vec<MonitorBackdrop>>,
    ) -> Result<()> {
        self.get(context, sources).map(drop)
    }

    fn get(
        &mut self,
        context: &b::ID2D1DeviceContext,
        sources: &Rc<Vec<MonitorBackdrop>>,
    ) -> Result<Rc<Wallpaper>> {
        self.entries.retain(|e| e.source.strong_count() > 0);
        let key = Rc::downgrade(sources);
        if let Some(index) = self.entries.iter().position(|e| e.source.ptr_eq(&key)) {
            let entry = self.entries.remove(index);
            let uploaded = entry.wallpaper.clone();
            self.entries.insert(0, entry);
            return Ok(uploaded);
        }
        let valid: Vec<_> = sources
            .iter()
            .filter(|s| s.image.width > 0 && s.image.height > 0)
            .collect();
        if valid.is_empty() {
            return Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        // Full-resolution pixels leave process memory with this upload. If they cannot be
        // rebuilt, the small sampling copy gives a softer wallpaper, kept (not retried) until
        // the set is replaced: retrying would repeat a failed full decode on the UI thread.
        let full: Vec<Option<Image>> = valid
            .iter()
            .map(|s| s.gpu.as_ref().and_then(|g| g.take()))
            .collect();
        let built = (|| -> Result<Rc<Wallpaper>> {
            let composite = unsafe { context.CreateEffect(&b::CLSID_D2D1Composite)? };
            unsafe { composite.SetInputCount(valid.len() as u32).ok()? };
            for (index, (source, full)) in valid.iter().zip(&full).enumerate() {
                let (pixels, downscale) = match (full, &source.gpu) {
                    (Some(image), Some(gpu)) => (image, gpu.downscale),
                    _ => (&source.image, source.downscale),
                };
                let Image {
                    width,
                    height,
                    bgra,
                } = pixels;
                let image = bitmap(
                    context,
                    *width,
                    *height,
                    bgra.as_ptr().cast(),
                    width * 4,
                    b::DXGI_FORMAT_B8G8R8A8_UNORM,
                )?;
                let transform = unsafe { context.CreateEffect(&b::CLSID_D2D12DAffineTransform)? };
                matrix(
                    &transform,
                    [
                        downscale as f32,
                        0.0,
                        0.0,
                        downscale as f32,
                        source.left as f32,
                        source.top as f32,
                    ],
                )?;
                unsafe {
                    transform.SetInput(0, &image.cast::<b::ID2D1Image>()?, true);
                    composite.SetInput(index as u32, &transform.GetOutput()?, true);
                }
            }
            Ok(Rc::new(Wallpaper {
                image: unsafe { composite.GetOutput()? },
            }))
        })();
        let uploaded = match built {
            Ok(uploaded) => uploaded,
            Err(error) => {
                // Keep the pixels for the retry (typically on a rebuilt device).
                for (source, full) in valid.iter().zip(full) {
                    if let (Some(gpu), Some(image)) = (&source.gpu, full) {
                        gpu.restore(image);
                    }
                }
                return Err(error);
            }
        };
        self.uploads += valid.len() as u64;
        self.entries.insert(
            0,
            Upload {
                source: key,
                wallpaper: uploaded.clone(),
            },
        );
        Ok(uploaded)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub frames: u64,
    pub map_builds: u64,
    pub control_frames: u64,
    pub control_map_builds: u64,
}

/// kube.io's SVG chain: displace the backdrop once, let a strongly saturated copy of the
/// refracted backdrop show through the specular ring, then light the ring itself.
const RIM_SATURATION: f32 = 6.0;
/// The most a plate's lens map is stretched or squeezed in height while a title row glides
/// (`GpuGlass::draw`'s `rest_h`): a 36 DIP row over a plate 150 DIP high or more.
const MAX_STRETCH: f32 = 1.33;
const RIM_LIGHT: f32 = 0.42;
/// Red and blue refract a little more and less than green: the faint colour fringe of a thick
/// glass edge, the cue that separates real glass from a plain blur.
const DISPERSION: f32 = 0.03;
/// The refracted wallpaper is graded a touch before it is drawn: a clear lens keeps colours
/// vivid, where a flat copy reads as a dimmed window. A neutral backdrop stays exactly as it
/// was (saturation leaves grey alone, and the alpha offset only repairs the merge).
const GLASS_SATURATION: f32 = 1.08;

/// Keeps one channel of the refracted image (and its coverage), for the dispersion merge.
fn channel_matrix(channel: usize) -> [f32; 20] {
    let mut values = [0.0; 20];
    values[channel * 4 + channel] = 1.0;
    values[15] = 1.0;
    values
}

/// feColorMatrix `saturate` (Rec. 709 luma weights) in D2D's input-row layout.
fn saturation_matrix(s: f32) -> [f32; 20] {
    let luma = [0.213, 0.715, 0.072];
    let mut values = [0.0; 20];
    for input in 0..3 {
        for output in 0..3 {
            values[input * 4 + output] =
                luma[input] * (1.0 - s) + if input == output { s } else { 0.0 };
        }
    }
    values[15] = 1.0;
    values
}

/// Premultiplied white from the ring's alpha, scaled by `level`. `color_matrix` applies
/// the matrix to premultiplied values, so colour must come from alpha, not an offset.
fn light_matrix(level: f32) -> [f32; 20] {
    let mut values = [0.0; 20];
    values[12..16].fill(level);
    values
}

struct Effects {
    source: Option<Rc<Wallpaper>>,
    border: b::ID2D1Effect,
    /// A live wallpaper frame, moved to its screen position; `border` reads it while a live
    /// frame is shown, so the lens finds the picture's edge pixels beyond its edges too.
    live_transform: b::ID2D1Effect,
    /// Gaussian blur between `border` and `position` while a live frame is shown.
    frost: b::ID2D1Effect,
    /// `position` reads `frost` (live) instead of `border` (still wallpaper).
    live_mode: bool,
    frost_sigma: Option<u32>,
    position: b::ID2D1Effect,
    displace: b::ID2D1Effect,
    /// Red and blue run the same map at a slightly different scale; the three channels are
    /// masked apart and added back together, which fringes only where the picture changes.
    disperse_r: b::ID2D1Effect,
    disperse_b: b::ID2D1Effect,
    light: b::ID2D1Effect,
    output: b::ID2D1Effect,
    surface: Rc<Wallpaper>,
    /// Resample the lens map and the ring to the lens drawn (`geometry`).
    map_border: b::ID2D1Effect,
    map_scale: b::ID2D1Effect,
    ring_scale: b::ID2D1Effect,
    /// What the map and the ring were built for, and the map's own size in texels.
    geometry: Option<(u32, u32, u32, u32, u32)>,
    map_size: (u32, u32),
    /// The lens height (device px) the map and the ring are stretched to now.
    stretched_to: Option<u32>,
    opacity: Option<u32>,
    light_level: Option<u32>,
}

impl Effects {
    fn new(context: &b::ID2D1DeviceContext) -> Result<Self> {
        let effect = |id| unsafe { context.CreateEffect(id) };
        let border = effect(&b::CLSID_D2D1Border)?;
        enumeration(
            &border,
            b::D2D1_BORDER_PROP_EDGE_MODE_X,
            b::D2D1_BORDER_EDGE_MODE_CLAMP,
        )?;
        enumeration(
            &border,
            b::D2D1_BORDER_PROP_EDGE_MODE_Y,
            b::D2D1_BORDER_EDGE_MODE_CLAMP,
        )?;
        let position = effect(&b::CLSID_D2D12DAffineTransform)?;
        // Only a live wallpaper frame goes through this: the still wallpaper was blurred on
        // the CPU already.
        let frost = effect(&b::CLSID_D2D1GaussianBlur)?;
        enumeration(
            &frost,
            b::D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION,
            b::D2D1_GAUSSIANBLUR_OPTIMIZATION_SPEED,
        )?;
        let live_transform = effect(&b::CLSID_D2D12DAffineTransform)?;
        let disperser = || -> Result<b::ID2D1Effect> {
            let disperser = effect(&b::CLSID_D2D1DisplacementMap)?;
            enumeration(
                &disperser,
                b::D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT,
                b::D2D1_CHANNEL_SELECTOR_R,
            )?;
            enumeration(
                &disperser,
                b::D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT,
                b::D2D1_CHANNEL_SELECTOR_G,
            )?;
            Ok(disperser)
        };
        let displace = disperser()?;
        let disperse_r = disperser()?;
        let disperse_b = disperser()?;
        let channel = |index: usize| -> Result<b::ID2D1Effect> {
            let channel = effect(&b::CLSID_D2D1ColorMatrix)?;
            color_matrix(&channel, channel_matrix(index))?;
            Ok(channel)
        };
        let channel_r = channel(0)?;
        let channel_g = channel(1)?;
        let channel_b = channel(2)?;
        let merge = effect(&b::CLSID_D2D1Composite)?;
        enumeration(&merge, 0, b::D2D1_COMPOSITE_MODE_PLUS)?;
        let grade = effect(&b::CLSID_D2D1ColorMatrix)?;
        // The three channel copies were added with PLUS, so their alphas add up to 3; the
        // grade makes the picture opaque again (constant alpha 1) instead of keeping 3.
        let mut graded = saturation_matrix(GLASS_SATURATION);
        graded[15] = 0.0;
        graded[19] = 1.0;
        color_matrix(&grade, graded)?;
        let saturate = effect(&b::CLSID_D2D1ColorMatrix)?;
        color_matrix(&saturate, saturation_matrix(RIM_SATURATION))?;
        property(
            &saturate,
            b::D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT,
            b::D2D1_PROPERTY_TYPE_BOOL,
            &1u32,
        )?;
        // Input 1 (the ring) arrives with the geometry.
        let rim = effect(&b::CLSID_D2D1AlphaMask)?;
        let light = effect(&b::CLSID_D2D1ColorMatrix)?;
        color_matrix(&light, light_matrix(RIM_LIGHT))?;
        let composite = effect(&b::CLSID_D2D1Composite)?;
        let output = effect(&b::CLSID_D2D1ColorMatrix)?;
        // Effects use pixel coordinates; bitmap DPI alone does not resize input 1. The map is
        // resampled to the window explicitly, clamping its outer texels.
        let map_border = effect(&b::CLSID_D2D1Border)?;
        enumeration(
            &map_border,
            b::D2D1_BORDER_PROP_EDGE_MODE_X,
            b::D2D1_BORDER_EDGE_MODE_CLAMP,
        )?;
        enumeration(
            &map_border,
            b::D2D1_BORDER_PROP_EDGE_MODE_Y,
            b::D2D1_BORDER_EDGE_MODE_CLAMP,
        )?;
        let map_scale = effect(&b::CLSID_D2D12DAffineTransform)?;
        let ring_scale = effect(&b::CLSID_D2D12DAffineTransform)?;
        unsafe {
            position.SetInput(0, &border.GetOutput()?, true);
            frost.SetInput(0, &border.GetOutput()?, true);
            displace.SetInput(0, &position.GetOutput()?, true);
            disperse_r.SetInput(0, &position.GetOutput()?, true);
            disperse_b.SetInput(0, &position.GetOutput()?, true);
            channel_r.SetInput(0, &disperse_r.GetOutput()?, true);
            channel_g.SetInput(0, &displace.GetOutput()?, true);
            channel_b.SetInput(0, &disperse_b.GetOutput()?, true);
            merge.SetInputCount(3).ok()?;
            merge.SetInput(0, &channel_r.GetOutput()?, true);
            merge.SetInput(1, &channel_g.GetOutput()?, true);
            merge.SetInput(2, &channel_b.GetOutput()?, true);
            grade.SetInput(0, &merge.GetOutput()?, true);
            saturate.SetInput(0, &grade.GetOutput()?, true);
            rim.SetInput(0, &saturate.GetOutput()?, true);
            composite.SetInputCount(3).ok()?;
            composite.SetInput(0, &grade.GetOutput()?, true);
            composite.SetInput(1, &rim.GetOutput()?, true);
            composite.SetInput(2, &light.GetOutput()?, true);
            output.SetInput(0, &composite.GetOutput()?, true);
            map_scale.SetInput(0, &map_border.GetOutput()?, true);
            displace.SetInput(1, &map_scale.GetOutput()?, true);
            disperse_r.SetInput(1, &map_scale.GetOutput()?, true);
            disperse_b.SetInput(1, &map_scale.GetOutput()?, true);
            rim.SetInput(1, &ring_scale.GetOutput()?, true);
            light.SetInput(0, &ring_scale.GetOutput()?, true);
        }
        Ok(Self {
            source: None,
            border,
            live_transform,
            frost,
            live_mode: false,
            frost_sigma: None,
            position,
            displace,
            disperse_r,
            disperse_b,
            light,
            output,
            surface: Rc::new(Wallpaper {
                image: unsafe { composite.GetOutput()? },
            }),
            map_border,
            map_scale,
            ring_scale,
            geometry: None,
            map_size: (1, 1),
            stretched_to: None,
            opacity: None,
            light_level: Some(RIM_LIGHT.to_bits()),
        })
    }

    /// Builds the lens map and the ring for a `w` x `build_h` lens (device px) when that
    /// geometry changed, and stretches both to the `h` px tall lens drawn now. `build_h` is the
    /// height the lens comes to rest at: while a title row glides in or out the plate's height
    /// changes every frame, and the map (a CPU pass over the plate and two uploads) is built
    /// once for the end instead of for every frame. Returns whether it was built.
    #[allow(clippy::too_many_arguments)]
    fn geometry(
        &mut self,
        context: &b::ID2D1DeviceContext,
        w: u32,
        build_h: u32,
        h: u32,
        scale: f32,
        radius: f32,
        refraction: f32,
    ) -> Result<bool> {
        let key = (
            w,
            build_h,
            scale.to_bits(),
            radius.to_bits(),
            refraction.to_bits(),
        );
        let built = self.geometry != Some(key);
        if built {
            let field = crate::liquid_glass::displacement_field(w, build_h, scale, radius);
            let map = bitmap(
                context,
                field.width,
                field.height,
                field.rgba.as_ptr().cast(),
                field.width * 8,
                b::DXGI_FORMAT_R16G16B16A16_FLOAT,
            )?;
            let ring = bitmap(
                context,
                field.rim_width,
                field.rim_height,
                field.rim.as_ptr().cast(),
                field.rim_pitch,
                b::DXGI_FORMAT_A8_UNORM,
            )?
            .cast::<b::ID2D1Image>()?;
            let scale = field.scale_px * refraction;
            for (displacer, amount) in [
                (&self.disperse_r, 1.0 + DISPERSION),
                (&self.displace, 1.0),
                (&self.disperse_b, 1.0 - DISPERSION),
            ] {
                scalar(
                    displacer,
                    b::D2D1_DISPLACEMENTMAP_PROP_SCALE,
                    scale * amount,
                )?;
            }
            unsafe {
                self.map_border
                    .SetInput(0, &map.cast::<b::ID2D1Image>()?, true);
                self.ring_scale.SetInput(0, &ring, true);
            }
            self.geometry = Some(key);
            self.map_size = (field.width, field.height);
            self.stretched_to = None;
        }
        if self.stretched_to != Some(h) {
            let (map_w, map_h) = self.map_size;
            matrix(
                &self.map_scale,
                [
                    w as f32 / map_w as f32,
                    0.0,
                    0.0,
                    h as f32 / map_h as f32,
                    0.0,
                    0.0,
                ],
            )?;
            matrix(
                &self.ring_scale,
                [1.0, 0.0, 0.0, h as f32 / build_h as f32, 0.0, 0.0],
            )?;
            self.stretched_to = Some(h);
        }
        Ok(built)
    }

    fn set_light(&mut self, level: f32) -> Result<()> {
        if self.light_level != Some(level.to_bits()) {
            color_matrix(&self.light, light_matrix(level))?;
            self.light_level = Some(level.to_bits());
        }
        Ok(())
    }

    fn set_frost(&mut self, sigma: f32) -> Result<()> {
        let sigma = sigma.max(0.0);
        if self.frost_sigma != Some(sigma.to_bits()) {
            scalar(
                &self.frost,
                b::D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
                sigma,
            )?;
            self.frost_sigma = Some(sigma.to_bits());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct GpuGlass {
    effects: Option<Effects>,
    /// Surface row (device px) the last `draw` placed the plate's lens at: a folded title row
    /// moves it down, and header lenses sample the refracted plate relative to it.
    origin_y: f32,
    failed: bool,
    stats: Stats,
    controls: HashMap<u128, Control>,
    text_inks: HashMap<u128, (bool, u64)>,
    /// Where each row's ink was picked over a live frame: its area on screen, the opacity and
    /// the tint (`row_inks_changed`).
    ink_areas: HashMap<u128, ([i32; 4], f32, Option<windows_canvas::ColorF>)>,
    lens: Lens,
}

struct Control {
    effects: Effects,
    brush: b::ID2D1ImageBrush,
    frame: u64,
}

impl GpuGlass {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The theme's lens strength for the next draws (the plate and its controls).
    pub fn set_lens(&mut self, lens: Lens) {
        self.lens = lens;
    }

    /// Draws the plate lens for the screen rect `rect` at surface row `origin_y` (device px;
    /// non-zero while title on hover folds the title row away). `rest_h` is the lens height
    /// (device px) the plate comes to rest at: `rect[3]`, or the end of a title row's glide.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        session: &DrawingSession<'_>,
        cache: &mut WallpaperCache,
        sources: &Rc<Vec<MonitorBackdrop>>,
        rect: [i32; 4],
        rest_h: i32,
        origin_y: f32,
        scale: f32,
        radius: f32,
        opacity: f32,
        hover: f32,
        live: Option<&LiveGlass>,
    ) -> Result<()> {
        if self.failed {
            return Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                0x80004005u32 as i32,
            )));
        }
        let saved = session.transform();
        self.controls
            .retain(|key, control| *key < 5 || control.frame + 1 >= self.stats.frames);
        // Rows, column captions and section headers (keys 0x10000 to 0x3FFFF) are drawn on
        // the content surface, which does not count frames: chrome-only frames (a title hover)
        // must not forget their ink. Visible slots bound how many there are.
        self.text_inks.retain(|key, (_, frame)| {
            (0x10000..0x40000).contains(key) || *frame + 1 >= self.stats.frames
        });
        session.set_transform(&Matrix3x2::identity());
        self.origin_y = origin_y;
        let result = self.draw_inner(
            session, cache, sources, rect, rest_h, origin_y, scale, radius, opacity, hover, live,
        );
        session.set_transform(&saved);
        if let Err(error) = &result {
            // E_OUTOFMEMORY, D3DERR_OUTOFVIDEOMEMORY: this frame is solid, the next tries again.
            let out_of_memory = [0x8007000Eu32, 0x8876017C].contains(&(error.code().0 as u32));
            if out_of_memory {
                tracing::debug!(%error, "GPU glass out of memory for this frame");
            } else if !windows_canvas::is_device_lost(error.code()) {
                tracing::warn!(%error, "GPU glass unavailable; using readable solid material");
                self.failed = true;
            }
        }
        result
    }

    pub fn control_foreground(
        &mut self,
        key: u128,
        theme: crate::Theme,
        sources: &[MonitorBackdrop],
        area: [i32; 4],
        opacity: f32,
        tint: Option<windows_canvas::ColorF>,
        live: Option<&LiveGlass>,
    ) -> crate::Theme {
        if self.failed {
            return theme;
        }
        // Selected tabs still own their inactive lens. Keep it warm for the next switch.
        if let Some(control) = self.controls.get_mut(&key) {
            control.frame = self.stats.frames;
        }
        // Over a live wallpaper's frame the ink follows the picture as it is now.
        let sample = (live.and_then(|live| live.sample_under(area)))
            .unwrap_or_else(|| crate::liquid_glass::foreground_sample(sources, area));
        let previous = self.text_inks.get(&key).map(|(dark, _)| *dark);
        let foreground = theme.over_glass_with_previous_ink(&sample, opacity, tint, previous);
        self.text_inks
            .insert(key, (foreground.text_primary.r < 0.5, self.stats.frames));
        if live.is_some() && (0x10000..0x40000).contains(&key) {
            self.ink_areas.insert(key, (area, opacity, tint));
        }
        foreground
    }

    /// Whether a row drawn over a live frame would pick the other ink from `live`'s sample as
    /// it is now: only then is the content worth drawing again. The rows that would are
    /// forgotten here; the redraw brings back those still shown.
    pub fn row_inks_changed(&mut self, theme: crate::Theme, live: &LiveGlass) -> bool {
        let (mut changed, inks) = (false, &self.text_inks);
        self.ink_areas.retain(|key, &mut (area, opacity, tint)| {
            let (Some(&(dark, _)), Some(sample)) = (inks.get(key), live.sample_under(area)) else {
                return false;
            };
            let now = theme.over_glass_with_previous_ink(&sample, opacity, tint, Some(dark));
            let same = (now.text_primary.r < 0.5) == dark;
            changed |= !same;
            same
        });
        changed
    }

    /// A small lens samples the already-refracted fence surface, before its opacity and
    /// text. This shares the parent effect graph and never captures the desktop or uploads
    /// another wallpaper. ImageBrush provides an antialiased rounded mask at full DPI.
    pub fn draw_control(
        &mut self,
        session: &DrawingSession<'_>,
        key: u128,
        rect: Rect,
        scale: f32,
        radius: f32,
        opacity: f32,
    ) -> Result<bool> {
        let Some(parent) = self.effects.as_ref().filter(|_| !self.failed) else {
            return Ok(false);
        };
        if rect.width() <= 0.0 || rect.height() <= 0.0 || opacity <= 0.0 {
            return Ok(true);
        }
        let context: b::ID2D1DeviceContext = session.raw().cast()?;
        let source = parent.surface.clone();
        if let std::collections::hash_map::Entry::Vacant(entry) = self.controls.entry(key) {
            let effects = Effects::new(&context)?;
            let props = b::D2D1_IMAGE_BRUSH_PROPERTIES {
                sourceRectangle: b::D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: 1.0,
                    bottom: 1.0,
                },
                extendModeX: b::D2D1_EXTEND_MODE_CLAMP,
                extendModeY: b::D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: b::D2D1_INTERPOLATION_MODE_LINEAR,
            };
            let brush = unsafe { context.CreateImageBrush(&effects.surface.image, &props, None)? };
            entry.insert(Control {
                effects,
                brush,
                frame: self.stats.frames,
            });
        }
        let control = self.controls.get_mut(&key).unwrap();
        control.frame = self.stats.frames;
        let effects = &mut control.effects;
        if effects
            .source
            .as_ref()
            .is_none_or(|old| !Rc::ptr_eq(old, &source))
        {
            unsafe { effects.border.SetInput(0, &source.image, true) };
            effects.source = Some(source);
        }
        let (w, h) = (
            (rect.width() * scale).ceil().max(1.0) as u32,
            (rect.height() * scale).ceil().max(1.0) as u32,
        );
        if effects.geometry(&context, w, h, h, scale, radius, self.lens.refraction)? {
            self.stats.control_map_builds += 1;
        }
        effects.set_light(RIM_LIGHT * self.lens.rim_light)?;
        let (x, y) = (rect.left * scale, rect.top * scale);
        // The parent surface starts at the plate top (`origin_y`), not at the window top.
        matrix(
            &effects.position,
            [1.0, 0.0, 0.0, 1.0, -x, -(y - self.origin_y)],
        )?;
        let bounds = b::D2D_RECT_F {
            left: x,
            top: y,
            right: rect.right * scale,
            bottom: rect.bottom * scale,
        };
        let round = b::D2D1_ROUNDED_RECT {
            rect: bounds,
            radiusX: radius * scale,
            radiusY: radius * scale,
        };
        let saved = session.transform();
        session.set_transform(&Matrix3x2::identity());
        unsafe {
            control.brush.SetSourceRectangle(&b::D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: w as f32,
                bottom: h as f32,
            });
            control
                .brush
                .SetTransform(&windows_numerics::Matrix3x2::translation(x, y));
            control.brush.SetOpacity(opacity.clamp(0.0, 1.0));
            context.FillRoundedRectangle(&round, &control.brush);
        }
        session.set_transform(&saved);
        self.stats.control_frames += 1;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inner(
        &mut self,
        session: &DrawingSession<'_>,
        cache: &mut WallpaperCache,
        sources: &Rc<Vec<MonitorBackdrop>>,
        rect: [i32; 4],
        rest_h: i32,
        origin_y: f32,
        scale: f32,
        radius: f32,
        opacity: f32,
        hover: f32,
        live: Option<&LiveGlass>,
    ) -> Result<()> {
        let context: b::ID2D1DeviceContext = session.raw().cast()?;
        if self.effects.is_none() {
            self.effects = Some(Effects::new(&context)?);
        }
        let effects = self.effects.as_mut().unwrap();
        match live {
            Some(live) => {
                // The frame covers the player window at native size; move it to its screen
                // position, then let `position` shift it to the plate as the wallpaper is.
                let bitmap = cache.live_bitmap(&context, live.texture.texture)?;
                let image: b::ID2D1Image = bitmap.cast()?;
                unsafe {
                    effects.live_transform.SetInput(0, &image, true);
                }
                matrix(
                    &effects.live_transform,
                    [
                        1.0,
                        0.0,
                        0.0,
                        1.0,
                        live.texture.left as f32,
                        live.texture.top as f32,
                    ],
                )?;
                effects.set_frost(live.frost_sigma)?;
                if !effects.live_mode {
                    unsafe {
                        effects
                            .border
                            .SetInput(0, &effects.live_transform.GetOutput()?, true);
                        effects
                            .position
                            .SetInput(0, &effects.frost.GetOutput()?, true);
                    }
                    effects.source = None;
                    effects.live_mode = true;
                }
            }
            None => {
                let source = cache.get(&context, sources)?;
                if effects
                    .source
                    .as_ref()
                    .is_none_or(|old| !Rc::ptr_eq(old, &source))
                {
                    unsafe { effects.border.SetInput(0, &source.image, true) };
                    effects.source = Some(source);
                }
                if effects.live_mode {
                    unsafe {
                        effects
                            .position
                            .SetInput(0, &effects.border.GetOutput()?, true);
                        // The frame's texture belongs to a stream that may have ended.
                        effects
                            .live_transform
                            .SetInput(0, None::<&b::ID2D1Image>, true);
                    }
                    effects.live_mode = false;
                }
            }
        }
        let w = rect[2].max(1) as u32;
        let h = rect[3].max(1) as u32;
        // Stretched only a little: a lens far from its rest height (a rolled fence that opens
        // while its title row folds away starts one row high with a rest height near zero) is
        // built for the height drawn, frame by frame, as before.
        let rest = rest_h.max(1) as u32;
        let build_h =
            if (h as f32) <= rest as f32 * MAX_STRETCH && (rest as f32) <= h as f32 * MAX_STRETCH {
                rest
            } else {
                h
            };
        let started = std::time::Instant::now();
        if effects.geometry(&context, w, build_h, h, scale, radius, self.lens.refraction)? {
            self.stats.map_builds += 1;
            tracing::trace!(
                target: "pecofence::render_timing",
                w,
                h = build_h,
                drawn_h = h,
                us = started.elapsed().as_micros(),
                "glass map built"
            );
        }
        matrix(
            &effects.position,
            [1.0, 0.0, 0.0, 1.0, -rect[0] as f32, -rect[1] as f32],
        )?;
        let opacity = opacity.clamp(0.0, 1.0);
        if effects.opacity != Some(opacity.to_bits()) {
            let mut values = [0.0; 20];
            for i in [0, 5, 10, 15] {
                values[i] = opacity;
            }
            color_matrix(&effects.output, values)?;
            effects.opacity = Some(opacity.to_bits());
        }
        // Hover lifts the rim light with the application's existing animation clock.
        effects
            .set_light(RIM_LIGHT * self.lens.rim_light * (1.0 + 0.35 * hover.clamp(0.0, 1.0)))?;
        let area = b::D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w as f32,
            bottom: h as f32,
        };
        unsafe {
            context.DrawImage(
                &effects.output.GetOutput()?,
                Some(&Vector2::new(0.0, origin_y)),
                Some(&area),
                b::D2D1_INTERPOLATION_MODE_LINEAR,
                b::D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        }
        self.stats.frames += 1;
        Ok(())
    }
}
