//! Mica-like backdrop: the monitor's wallpaper, mapped the way Explorer shows it, downscaled,
//! blurred once per monitor, and tinted. Fences then draw a crop of it (plan §6.1).
//!
//! All image math here is plain Rust on 32-bit BGRA buffers. Everything is opaque (alpha 255),
//! so premultiplied and straight alpha coincide.

use std::cell::RefCell;
use std::rc::Rc;
use windows_canvas::ColorF;

/// Wallpaper fill mode as reported by `IDesktopWallpaper::GetPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WallpaperPosition {
    Center,
    Tile,
    Stretch,
    Fit,
    #[default]
    Fill,
    Span,
}

/// An opaque BGRA image.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// `v.round() as u8` for a `v` that is not negative, without the C runtime's `roundf`: the
/// call took most of the time of a bilinear sample (four a sample, 256 samples for the ink of
/// one text over Liquid Glass).
#[inline]
fn round_u8(v: f32) -> u8 {
    let down = v as u8;
    // The part after the point is exact in an f32 of this size; a half rounds up, as `round` does.
    if v - down as f32 >= 0.5 {
        down.saturating_add(1)
    } else {
        down
    }
}

impl Image {
    pub fn solid(width: u32, height: u32, color: [u8; 3]) -> Self {
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            bgra.extend_from_slice(&[color[2], color[1], color[0], 255]);
        }
        Self {
            width,
            height,
            bgra,
        }
    }

    #[inline]
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.bgra[i],
            self.bgra[i + 1],
            self.bgra[i + 2],
            self.bgra[i + 3],
        ]
    }

    /// Bilinear sample at continuous source coordinates (clamped).
    pub(crate) fn sample(&self, sx: f32, sy: f32) -> [u8; 4] {
        let maxx = (self.width - 1) as f32;
        let maxy = (self.height - 1) as f32;
        let sx = sx.clamp(0.0, maxx);
        let sy = sy.clamp(0.0, maxy);
        // Not negative after the clamp, where the cast rounds down as `floor` does (another
        // call into the C runtime).
        let x0 = sx as u32;
        let y0 = sy as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        let p00 = self.px(x0, y0);
        let p10 = self.px(x1, y0);
        let p01 = self.px(x0, y1);
        let p11 = self.px(x1, y1);
        let mut out = [0u8; 4];
        for c in 0..4 {
            let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
            let bottom = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
            out[c] = round_u8(top * (1.0 - fy) + bottom * fy);
        }
        out
    }

    /// Dispersion only needs one color channel at each additional sampling position.
    #[inline]
    pub(crate) fn sample_channel(&self, sx: f32, sy: f32, channel: usize) -> u8 {
        let sx = sx.clamp(0.0, (self.width - 1) as f32);
        let sy = sy.clamp(0.0, (self.height - 1) as f32);
        let x0 = sx as u32;
        let y0 = sy as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        let pixel = |x, y| self.bgra[((y * self.width + x) * 4) as usize + channel] as f32;
        let top = pixel(x0, y0) * (1.0 - fx) + pixel(x1, y0) * fx;
        let bottom = pixel(x0, y1) * (1.0 - fx) + pixel(x1, y1) * fx;
        round_u8(top * (1.0 - fy) + bottom * fy)
    }

    /// Resamples into a `dst_w` x `dst_h` image where destination pixel (x, y) maps to the
    /// source rectangle `src` (in source pixels, may extend outside; outside = `bg`).
    fn resample_region(&self, src: [f32; 4], dst_w: u32, dst_h: u32, bg: [u8; 3]) -> Image {
        if src == [0.0, 0.0, self.width as f32, self.height as f32]
            && (dst_w, dst_h) == (self.width, self.height)
        {
            // 1:1 (clear glass, a monitor-sized picture): every sample lands on its pixel.
            return self.clone();
        }
        let mut out = Vec::with_capacity((dst_w * dst_h * 4) as usize);
        let sw = src[2] - src[0];
        let sh = src[3] - src[1];
        for y in 0..dst_h {
            let sy = src[1] + (y as f32 + 0.5) / dst_h as f32 * sh;
            for x in 0..dst_w {
                let sx = src[0] + (x as f32 + 0.5) / dst_w as f32 * sw;
                if sx < 0.0 || sy < 0.0 || sx >= self.width as f32 || sy >= self.height as f32 {
                    out.extend_from_slice(&[bg[2], bg[1], bg[0], 255]);
                } else {
                    // The rectangle describes pixel edges; sample() indexes pixel centres.
                    // Without this half-texel correction even a 1:1 clear wallpaper blurs.
                    out.extend_from_slice(&self.sample(sx - 0.5, sy - 0.5));
                }
            }
        }
        Image {
            width: dst_w,
            height: dst_h,
            bgra: out,
        }
    }

    /// Icon Tint: pulls every pixel toward `tint` scaled by its own luminance (a colour wash that
    /// keeps the icon's shading), by `strength` (0..1). Premultiplied BGRA in, same out.
    pub fn colorize(&mut self, tint: [u8; 3], strength: f32) {
        let k = strength.clamp(0.0, 1.0);
        let (tr, tg, tb) = (
            tint[0] as f32 / 255.0,
            tint[1] as f32 / 255.0,
            tint[2] as f32 / 255.0,
        );
        for px in self.bgra.as_chunks_mut::<4>().0 {
            let (b, g, r) = (px[0] as f32, px[1] as f32, px[2] as f32);
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            px[2] = (r + (lum * tr - r) * k).round().clamp(0.0, 255.0) as u8;
            px[1] = (g + (lum * tg - g) * k).round().clamp(0.0, 255.0) as u8;
            px[0] = (b + (lum * tb - b) * k).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Chameleon: desaturate by `desat` (0..1) and multiply the opacity by `alpha`, so icons
    /// recede into the glass instead of shouting from it. Premultiplied BGRA in, same out.
    /// Whole numbers in steps of 1/256: with `f32::round`, a library call for every channel,
    /// a 128 px icon took 1.2 ms, and the copies of a fence full of icons are made in one go.
    pub fn fade(&mut self, desat: f32, alpha: f32) {
        let d = (desat.clamp(0.0, 1.0) * 256.0).round() as u32;
        let a = (alpha.clamp(0.0, 1.0) * 256.0).round() as u32;
        for px in self.bgra.as_chunks_mut::<4>().0 {
            let (b, g, r) = (px[0] as u32, px[1] as u32, px[2] as u32);
            let lum = (54 * r + 183 * g + 19 * b) >> 8;
            let mix = |c: u32| ((((c * (256 - d) + lum * d) >> 8) * a + 128) >> 8) as u8;
            px[2] = mix(r);
            px[1] = mix(g);
            px[0] = mix(b);
            px[3] = ((px[3] as u32 * a + 128) >> 8) as u8;
        }
    }

    /// Crops a pixel rectangle (clamped to bounds; empty rects yield a 1x1 image).
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Image {
        let x0 = x.clamp(0, self.width as i32 - 1);
        let y0 = y.clamp(0, self.height as i32 - 1);
        let x1 = (x + w).clamp(x0 + 1, self.width as i32);
        let y1 = (y + h).clamp(y0 + 1, self.height as i32);
        let cw = (x1 - x0) as u32;
        let ch = (y1 - y0) as u32;
        let mut bgra = Vec::with_capacity((cw * ch * 4) as usize);
        for row in y0..y1 {
            let start = ((row as u32 * self.width + x0 as u32) * 4) as usize;
            bgra.extend_from_slice(&self.bgra[start..start + (cw * 4) as usize]);
        }
        Image {
            width: cw,
            height: ch,
            bgra,
        }
    }

    /// Averages each `factor` x `factor` block (edge blocks may be partial).
    pub fn downscale_box(&self, factor: u32) -> Image {
        Self::downscale_pixels(&self.bgra, self.width, self.height, factor)
    }

    /// [`Image::downscale_box`] of `width` x `height` BGRA pixels held elsewhere (a bitmap).
    pub fn downscale_pixels(pixels: &[u8], width: u32, height: u32, factor: u32) -> Image {
        let factor = factor.max(1) as usize;
        let (sw, sh) = (width as usize, height as usize);
        let width = sw.div_ceil(factor);
        let height = sh.div_ceil(factor);
        let mut bgra = Vec::with_capacity(width * height * 4);
        let mut sums = vec![0u32; width * 4];
        for by in 0..height {
            sums.fill(0);
            let rows = by * factor..((by + 1) * factor).min(sh);
            let row_count = rows.len() as u32;
            for y in rows {
                let row = &pixels[y * sw * 4..(y + 1) * sw * 4];
                for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                    let sum = &mut sums[x / factor * 4..x / factor * 4 + 4];
                    for c in 0..4 {
                        sum[c] += px[c] as u32;
                    }
                }
            }
            for bx in 0..width {
                let n = row_count * ((bx + 1) * factor).min(sw).saturating_sub(bx * factor) as u32;
                bgra.extend(
                    sums[bx * 4..bx * 4 + 4]
                        .iter()
                        .map(|s| ((s + n / 2) / n) as u8),
                );
            }
        }
        Image {
            width: width as u32,
            height: height as u32,
            bgra,
        }
    }

    /// Three-pass box blur ≈ Gaussian with the given sigma (in pixels of this image).
    pub fn blur(&mut self, sigma: f32) {
        if sigma <= 0.5 || self.width < 3 || self.height < 3 {
            return;
        }
        let mut tmp = vec![0u8; self.bgra.len()];
        for r in gaussian_box_radii(sigma) {
            box_blur_h(&self.bgra, &mut tmp, self.width, self.height, r);
            box_blur_v(&tmp, &mut self.bgra, self.width, self.height, r);
        }
    }

    /// Same Gaussian approximation as `blur`, for black premultiplied shadow masks.
    /// RGB stays untouched. Single-channel buffers and row-major vertical passes avoid
    /// repeatedly filtering three zero channels and striding through a large BGRA buffer.
    pub fn blur_alpha(&mut self, sigma: f32) {
        if sigma <= 0.5 || self.width < 3 || self.height < 3 {
            return;
        }
        let w = self.width as usize;
        let h = self.height as usize;
        let mut alpha: Vec<u8> = self.bgra.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        let mut tmp = vec![0; alpha.len()];
        let mut sums = vec![0i32; w];
        for radius in gaussian_box_radii(sigma) {
            let norm = 1.0 / (2 * radius + 1) as f32;
            for y in 0..h {
                let row = y * w;
                let mut sum = 0i32;
                for x in -radius..=radius {
                    sum += alpha[row + x.clamp(0, w as i32 - 1) as usize] as i32;
                }
                for x in 0..w {
                    tmp[row + x] = (sum as f32 * norm).round() as u8;
                    let add = (x as i32 + radius + 1).min(w as i32 - 1) as usize;
                    let sub = (x as i32 - radius).max(0) as usize;
                    sum += alpha[row + add] as i32 - alpha[row + sub] as i32;
                }
            }
            sums.fill(0);
            for y in -radius..=radius {
                let row = y.clamp(0, h as i32 - 1) as usize * w;
                for x in 0..w {
                    sums[x] += tmp[row + x] as i32;
                }
            }
            for y in 0..h {
                let row = y * w;
                let add = (y as i32 + radius + 1).min(h as i32 - 1) as usize * w;
                let sub = (y as i32 - radius).max(0) as usize * w;
                for x in 0..w {
                    alpha[row + x] = (sums[x] as f32 * norm).round() as u8;
                    sums[x] += tmp[add + x] as i32 - tmp[sub + x] as i32;
                }
            }
        }
        for (pixel, alpha) in self.bgra.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
            pixel[3] = alpha;
        }
    }

    /// Applies the Mica recipe: composite `tint` (alpha = TintOpacity), then move each pixel's
    /// luminance towards the tint's luminance by `luminosity_opacity` (WinUI default 1.0), so the
    /// wallpaper contributes mostly hue, as real Mica does.
    /// WinUI Acrylic/Mica recipe, in the real order: (1) a *luminosity* blend pulls every
    /// pixel's brightness towards the tint's brightness while keeping the wallpaper's hue
    /// (out-of-gamut results are clipped towards the luminance, not clamped per channel, so
    /// colours do not shift); (2) a thin colour tint on top. `noise` is kept for experiments and
    /// is 0 in the shipped recipes — grain is tiled at device resolution when drawing.
    pub fn tint(&mut self, tint: ColorF, luminosity_opacity: f32, noise: f32, chroma: f32) {
        let chroma = chroma.clamp(0.0, 1.5);
        let a = tint.a.clamp(0.0, 1.0);
        let lo = luminosity_opacity.clamp(0.0, 1.0);
        let tr = tint.r * 255.0;
        let tg = tint.g * 255.0;
        let tb = tint.b * 255.0;
        let tint_lum = 0.2126 * tr + 0.7152 * tg + 0.0722 * tb;
        let noise_amp = noise.clamp(0.0, 0.2) * 255.0;
        if a == 0.0 && lo == 0.0 && noise_amp == 0.0 && (chroma - 1.0).abs() <= f32::EPSILON {
            // Clear glass: every step below leaves the colour as it is.
            for p in self.bgra.as_chunks_mut::<4>().0 {
                p[3] = 255;
            }
            return;
        }
        let mut seed: u32 = 0x9E37_79B9;
        for p in self.bgra.as_chunks_mut::<4>().0 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let n = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 2.0 * noise_amp;
            let (mut b, mut g, mut r) = (p[0] as f32, p[1] as f32, p[2] as f32);
            // (1) luminosity blend
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let target = lum * (1.0 - lo) + tint_lum * lo + n;
            let d = target - lum;
            r += d;
            g += d;
            b += d;
            // ClipColor (W3C compositing spec): keep hue when a channel leaves 0..255.
            let l = target;
            let min = r.min(g).min(b);
            let max = r.max(g).max(b);
            if min < 0.0 && (l - min) > f32::EPSILON {
                let k = l / (l - min);
                r = l + (r - l) * k;
                g = l + (g - l) * k;
                b = l + (b - l) * k;
            }
            if max > 255.0 && (max - l) > f32::EPSILON {
                let k = (255.0 - l) / (max - l);
                r = l + (r - l) * k;
                g = l + (g - l) * k;
                b = l + (b - l) * k;
            }
            // (1b) chroma: scale the colour offsets around the (pinned) luminance.
            if (chroma - 1.0).abs() > f32::EPSILON {
                r = l + (r - l) * chroma;
                g = l + (g - l) * chroma;
                b = l + (b - l) * chroma;
            }
            // (2) colour tint
            b = b * (1.0 - a) + tb * a;
            g = g * (1.0 - a) + tg * a;
            r = r * (1.0 - a) + tr * a;
            p[0] = b.round().clamp(0.0, 255.0) as u8;
            p[1] = g.round().clamp(0.0, 255.0) as u8;
            p[2] = r.round().clamp(0.0, 255.0) as u8;
            p[3] = 255;
        }
    }
}

fn gaussian_box_radii(sigma: f32) -> [i32; 3] {
    // Kovesi's three-box Gaussian approximation; shared by color and alpha-only blur.
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n)
        / (-4.0 * wl as f32 - 4.0))
        .round() as i32;
    [0, 1, 2].map(|i| if i < m { (wl - 1) / 2 } else { (wu - 1) / 2 }.max(1))
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: u32, h: u32, r: i32) {
    let w = w as i32;
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h as i32 {
        let row = (y * w * 4) as usize;
        let mut acc = [0i32; 4];
        for x in -r..=r {
            let xc = x.clamp(0, w - 1) as usize * 4;
            for c in 0..4 {
                acc[c] += src[row + xc + c] as i32;
            }
        }
        for x in 0..w {
            let o = row + x as usize * 4;
            for c in 0..4 {
                dst[o + c] = (acc[c] as f32 * norm).round() as u8;
            }
            let add = (x + r + 1).clamp(0, w - 1) as usize * 4;
            let sub = (x - r).clamp(0, w - 1) as usize * 4;
            for c in 0..4 {
                acc[c] += src[row + add + c] as i32 - src[row + sub + c] as i32;
            }
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: u32, h: u32, r: i32) {
    let h = h as i32;
    let stride = (w * 4) as usize;
    let norm = 1.0 / (2 * r + 1) as f32;
    for x in 0..w as usize {
        let col = x * 4;
        let mut acc = [0i32; 4];
        for y in -r..=r {
            let yc = y.clamp(0, h - 1) as usize * stride;
            for c in 0..4 {
                acc[c] += src[yc + col + c] as i32;
            }
        }
        for y in 0..h {
            let o = y as usize * stride + col;
            for c in 0..4 {
                dst[o + c] = (acc[c] as f32 * norm).round() as u8;
            }
            let add = (y + r + 1).clamp(0, h - 1) as usize * stride;
            let sub = (y - r).clamp(0, h - 1) as usize * stride;
            for c in 0..4 {
                acc[c] += src[add + col + c] as i32 - src[sub + col + c] as i32;
            }
        }
    }
}

/// 填充 with a picture taller than the screen's shape: the share of the rows that do not fit
/// which Explorer cuts at the top; the rest goes at the bottom. A picture wider than the screen's
/// shape is centred. Measured with five picture shapes on Windows builds 17763 and 26100 (0.330
/// to 0.335). With the middle taken instead, the picture in a fence lay a sixth of those rows
/// above the desktop's own: a line of the wallpaper showed twice in a 更透明 Liquid Glass fence
/// and broke at the edge of every other one.
/// 跨区 cuts the same third on builds 26100 and 26300 and takes the middle on builds 17763 and
/// 19045 (one monitor each; 填充 cuts the third on all four). Not measured: 跨区 over several
/// monitors on any build, and builds 22000 to 22631; there 跨区 keeps the middle, as it always
/// had (the caller of `map_span` chooses).
pub const FILL_TOP_SHARE: f32 = 1.0 / 3.0;

/// Maps a wallpaper onto a monitor of `mon_w` x `mon_h` pixels the way Explorer does, producing
/// an image downscaled by `downscale` (e.g. 4 → quarter resolution).
pub fn map_wallpaper(
    wallpaper: &Image,
    position: WallpaperPosition,
    mon_w: u32,
    mon_h: u32,
    downscale: u32,
    background: [u8; 3],
) -> Image {
    let downscale = downscale.max(1);
    let dst_w = (mon_w / downscale).max(1);
    let dst_h = (mon_h / downscale).max(1);
    let (mw, mh) = (mon_w as f32, mon_h as f32);
    let (ww, wh) = (wallpaper.width as f32, wallpaper.height as f32);

    // Source rectangle (in wallpaper pixels) that covers the whole monitor.
    let src: [f32; 4] = match position {
        WallpaperPosition::Stretch => [0.0, 0.0, ww, wh],
        WallpaperPosition::Fill | WallpaperPosition::Span => {
            // Scale to cover; what does not fit is cut as Explorer cuts it (`FILL_TOP_SHARE`).
            let scale = (mw / ww).max(mh / wh);
            let vis_w = mw / scale;
            let vis_h = mh / scale;
            let top = if position == WallpaperPosition::Fill {
                FILL_TOP_SHARE
            } else {
                0.5
            };
            let x0 = (ww - vis_w) / 2.0;
            let y0 = (wh - vis_h) * top;
            [x0, y0, x0 + vis_w, y0 + vis_h]
        }
        WallpaperPosition::Fit => {
            // Scale to contain, letterbox with background.
            let scale = (mw / ww).min(mh / wh);
            let vis_w = mw / scale;
            let vis_h = mh / scale;
            let x0 = (ww - vis_w) / 2.0;
            let y0 = (wh - vis_h) / 2.0;
            [x0, y0, x0 + vis_w, y0 + vis_h]
        }
        WallpaperPosition::Center => {
            let x0 = (ww - mw) / 2.0;
            let y0 = (wh - mh) / 2.0;
            [x0, y0, x0 + mw, y0 + mh]
        }
        WallpaperPosition::Tile => {
            // Approximate: tile by wrapping coordinates. Build explicitly.
            let mut out = Vec::with_capacity((dst_w * dst_h * 4) as usize);
            for y in 0..dst_h {
                let sy = ((y as f32 + 0.5) * downscale as f32) % wh;
                for x in 0..dst_w {
                    let sx = ((x as f32 + 0.5) * downscale as f32) % ww;
                    out.extend_from_slice(&wallpaper.sample(sx - 0.5, sy - 0.5));
                }
            }
            return Image {
                width: dst_w,
                height: dst_h,
                bgra: out,
            };
        }
    };
    wallpaper.resample_region(src, dst_w, dst_h, background)
}

/// Span: one picture covers the bounding box of all monitors (`span_w` x `span_h` pixels) the
/// way Fill covers one monitor. Returns, downscaled by `downscale`, the part a `mon_w` x
/// `mon_h` monitor at `x`, `y` in that box shows. `top_share`: the share of the rows that do
/// not fit which is cut at the top (0.5 the middle; see `FILL_TOP_SHARE`).
#[allow(clippy::too_many_arguments)]
pub fn map_span(
    wallpaper: &Image,
    span_w: u32,
    span_h: u32,
    x: u32,
    y: u32,
    mon_w: u32,
    mon_h: u32,
    downscale: u32,
    background: [u8; 3],
    top_share: f32,
) -> Image {
    let downscale = downscale.max(1);
    let (ww, wh) = (wallpaper.width as f32, wallpaper.height as f32);
    let scale = (span_w as f32 / ww).max(span_h as f32 / wh);
    // The box's part of the picture, then this monitor's part of it.
    let x0 = (ww - span_w as f32 / scale) / 2.0 + x as f32 / scale;
    let y0 = (wh - span_h as f32 / scale) * top_share + y as f32 / scale;
    let src = [x0, y0, x0 + mon_w as f32 / scale, y0 + mon_h as f32 / scale];
    let (dst_w, dst_h) = ((mon_w / downscale).max(1), (mon_h / downscale).max(1));
    wallpaper.resample_region(src, dst_w, dst_h, background)
}

/// Material recipe applied to the blurred wallpaper (Mica and Acrylic share the pipeline).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicaTint {
    /// Tint colour; alpha = TintOpacity.
    pub color: ColorF,
    /// How far each pixel's luminance is pulled towards the tint's luminance (1.0 = flat Mica).
    pub luminosity_opacity: f32,
    /// Blur sigma in DIPs (scaled to the monitor's DPI by the caller; DWM Acrylic uses 30).
    pub blur_sigma_dip: f32,
    /// Peak per-pixel noise amplitude (0..1); Acrylic uses ~0.02–0.03.
    pub noise: f32,
    /// Saturation kept after the luminosity blend (1.0 = wallpaper chroma untouched). Without
    /// it a saturated wallpaper region reads as a different material than a dull one.
    pub chroma: f32,
}

impl MicaTint {
    /// Clear, colourless glass. Preserve the wallpaper's luminance and detail: thickness
    /// comes from the curved bezel, not a mode-coloured acrylic veil.
    pub const LIQUID_DARK: Self = Self {
        color: ColorF::new(1.0, 1.0, 1.0, 0.0),
        luminosity_opacity: 0.0,
        blur_sigma_dip: 0.0,
        noise: 0.0,
        chroma: 1.0,
    };
    pub const LIQUID_LIGHT: Self = Self::LIQUID_DARK;
    /// Mica dark: TintColor #202020 — wallpaper contributes mostly hue.
    pub const MICA_DARK: Self = Self {
        color: ColorF::new(
            0x20 as f32 / 255.0,
            0x20 as f32 / 255.0,
            0x20 as f32 / 255.0,
            0.80,
        ),
        luminosity_opacity: 1.0,
        blur_sigma_dip: 36.0,
        noise: 0.0,
        chroma: 1.0,
    };
    /// Mica light: TintColor #F3F3F3.
    pub const MICA_LIGHT: Self = Self {
        color: ColorF::new(
            0xF3 as f32 / 255.0,
            0xF3 as f32 / 255.0,
            0xF3 as f32 / 255.0,
            0.50,
        ),
        luminosity_opacity: 1.0,
        blur_sigma_dip: 36.0,
        noise: 0.0,
        chroma: 1.0,
    };
    /// Acrylic dark: frosted glass — strong blur, wallpaper colours and brightness stay visible.
    pub const ACRYLIC_DARK: Self = Self {
        color: ColorF::new(
            0x2C as f32 / 255.0,
            0x2C as f32 / 255.0,
            0x2C as f32 / 255.0,
            0.06,
        ),
        // 2026-09-09: user asked for more see-through glass — less luminance pull towards the
        // tint and more of the wallpaper's own colour (was 0.70 / 0.75; 0.40 was still too much).
        luminosity_opacity: 0.10,
        blur_sigma_dip: 30.0,
        noise: 0.0,
        chroma: 0.85,
    };
    /// Acrylic light.
    pub const ACRYLIC_LIGHT: Self = Self {
        color: ColorF::new(
            0xFC as f32 / 255.0,
            0xFC as f32 / 255.0,
            0xFC as f32 / 255.0,
            0.0,
        ),
        luminosity_opacity: 0.20,
        blur_sigma_dip: 30.0,
        noise: 0.0,
        chroma: 0.92,
    };
    pub const DARK: Self = Self::MICA_DARK;
    pub const LIGHT: Self = Self::MICA_LIGHT;
}

/// The ready-to-sample backdrop for one monitor.
#[derive(Clone, Debug)]
pub struct MonitorBackdrop {
    /// Monitor rectangle in virtual-screen pixels.
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// Downscale factor between screen pixels and `image` pixels.
    pub downscale: u32,
    /// Blurred + tinted image at monitor_size / downscale.
    pub image: Image,
    /// Liquid Glass: the full-resolution image for the GPU material. `image` is then only a
    /// small copy for CPU contrast sampling.
    pub gpu: Option<GpuPixels>,
}

/// Full-resolution backdrop pixels that only the GPU upload needs. The upload takes them, so
/// a 4K wallpaper does not stay resident in process memory next to its texture; `rebuild`
/// recreates them if the upload has to be redone (device loss, or a failed upload).
#[derive(Clone)]
pub struct GpuPixels {
    /// Screen pixels per image pixel.
    pub downscale: u32,
    /// Size of the full image, wherever it lives now (memory before upload, texture after).
    full_bytes: usize,
    pixels: Rc<RefCell<Option<Image>>>,
    rebuild: Rc<dyn Fn() -> Option<Image>>,
}

impl GpuPixels {
    pub fn new(
        downscale: u32,
        image: Image,
        rebuild: impl Fn() -> Option<Image> + 'static,
    ) -> Self {
        Self {
            downscale,
            full_bytes: image.bgra.len(),
            pixels: Rc::new(RefCell::new(Some(image))),
            rebuild: Rc::new(rebuild),
        }
    }

    /// The pixels for one upload: the retained copy the first time, a rebuild afterwards.
    pub fn take(&self) -> Option<Image> {
        let retained = self.pixels.borrow_mut().take();
        retained.or_else(|| (self.rebuild)())
    }

    /// Puts back pixels a failed upload took, so its retry does not have to rebuild them.
    pub fn restore(&self, image: Image) {
        let mut pixels = self.pixels.borrow_mut();
        if pixels.is_none() {
            *pixels = Some(image);
        }
    }

    pub fn full_bytes(&self) -> usize {
        self.full_bytes
    }

    /// Bytes still held in process memory (0 once uploaded).
    pub fn retained_bytes(&self) -> usize {
        self.pixels.borrow().as_ref().map_or(0, |i| i.bgra.len())
    }
}

impl std::fmt::Debug for GpuPixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuPixels")
            .field("downscale", &self.downscale)
            .field("retained_bytes", &self.retained_bytes())
            .finish()
    }
}

impl MonitorBackdrop {
    /// The point (virtual-screen pixels) lies on its monitor.
    pub fn holds(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.left + self.width && y >= self.top && y < self.top + self.height
    }

    /// Builds the backdrop: map → blur (σ in *screen* pixels) → tint.
    pub fn build(
        wallpaper: &Image,
        position: WallpaperPosition,
        left: i32,
        top: i32,
        width: i32,
        height: i32,
        background: [u8; 3],
        tint: MicaTint,
        downscale: u32,
    ) -> Self {
        // `tint.blur_sigma_dip` has already been scaled to this monitor's DPI by the caller.
        let blur_sigma_screen_px = tint.blur_sigma_dip;
        let mut image = map_wallpaper(
            wallpaper,
            position,
            width.max(1) as u32,
            height.max(1) as u32,
            downscale,
            background,
        );
        image.blur(blur_sigma_screen_px / downscale as f32);
        image.tint(tint.color, tint.luminosity_opacity, tint.noise, tint.chroma);
        Self {
            left,
            top,
            width,
            height,
            downscale,
            image,
            gpu: None,
        }
    }

    /// Moves the full-resolution image into a [`GpuPixels`] slot and keeps a copy
    /// `sample_factor` times smaller for CPU sampling. `rebuild` must reproduce the same
    /// full-resolution image.
    pub fn into_gpu_backed(
        mut self,
        sample_factor: u32,
        rebuild: impl Fn() -> Option<Image> + 'static,
    ) -> Self {
        let sample = self.image.downscale_box(sample_factor);
        let full = std::mem::replace(&mut self.image, sample);
        self.gpu = Some(GpuPixels::new(self.downscale, full, rebuild));
        self.downscale *= sample_factor.max(1);
        self
    }

    /// Crops the backdrop under a screen rectangle (virtual-screen pixels). The part off this
    /// monitor repeats its edge pixels: the crop is drawn over the whole window, so a smaller
    /// one would be stretched.
    pub fn crop_screen_rect(&self, x: i32, y: i32, w: i32, h: i32) -> Image {
        let d = self.downscale as i32;
        let (_, _, lx, ly) = self.crop_origin(x, y);
        let (cw, ch) = ((w / d).max(1), (h / d).max(1));
        let image = &self.image;
        let (iw, ih) = (image.width as i32, image.height as i32);
        if lx >= 0 && ly >= 0 && lx + cw <= iw && ly + ch <= ih {
            return image.crop(lx, ly, cw, ch);
        }
        let mut bgra = Vec::with_capacity((cw * ch * 4) as usize);
        for row in ly..ly + ch {
            let line = row.clamp(0, ih - 1) * iw;
            for col in lx..lx + cw {
                let i = ((line + col.clamp(0, iw - 1)) * 4) as usize;
                bgra.extend_from_slice(&image.bgra[i..i + 4]);
            }
        }
        Image {
            width: cw as u32,
            height: ch as u32,
            bgra,
        }
    }

    /// Where `crop_screen_rect` starts for a rectangle at `x`, `y`: this monitor's origin and
    /// the image pixel. Equal origins (and sizes) cut equal crops.
    pub fn crop_origin(&self, x: i32, y: i32) -> (i32, i32, i32, i32) {
        let d = self.downscale as i32;
        (self.left, self.top, (x - self.left) / d, (y - self.top) / d)
    }
}

/// Side length (device pixels) of the tiled acrylic noise texture.
pub const NOISE_TILE_PX: u32 = 128;

/// A premultiplied, very faint grey grain tile, drawn 1:1 in device pixels over acrylic.
pub fn noise_tile() -> &'static Image {
    static TILE: std::sync::OnceLock<Image> = std::sync::OnceLock::new();
    TILE.get_or_init(|| {
        let n = NOISE_TILE_PX;
        let mut bgra = vec![0u8; (n * n * 4) as usize];
        let mut seed: u32 = 0x1234_5678;
        for p in bgra.as_chunks_mut::<4>().0 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let v = (seed >> 24) as u8; // 0..255 grey
            let a = 5u32; // ≈2 % opacity: felt, not seen
            let c = (v as u32 * a / 255) as u8;
            p[0] = c;
            p[1] = c;
            p[2] = c;
            p[3] = a as u8;
        }
        Image {
            width: n,
            height: n,
            bgra,
        }
    })
}

#[cfg(test)]
mod pixel_regressions {
    use super::*;

    /// The rounding of a bilinear sample gives what `round` gives: every eighth of a level,
    /// and the f32 just below, at and just above every half.
    #[test]
    fn a_sample_rounds_as_round_does() {
        for i in 0..=255 * 8 {
            let v = i as f32 / 8.0;
            assert_eq!(round_u8(v), v.round() as u8, "{v}");
        }
        for i in 0..255 {
            let half = i as f32 + 0.5;
            for v in [
                f32::from_bits(half.to_bits() - 1),
                half,
                f32::from_bits(half.to_bits() + 1),
            ] {
                assert_eq!(round_u8(v), v.round() as u8, "{v}");
            }
        }
        assert_eq!(round_u8(255.0), 255);
    }

    /// 图标融入背景: the whole-number fade stays within one level of the exact value, leaves a
    /// picture alone at (0, 1), and keeps every colour at or under its alpha (premultiplied).
    #[test]
    fn fade_matches_the_exact_values() {
        let px = [
            [10u8, 200, 90, 255],
            [0, 0, 0, 0],
            [40, 30, 20, 60],
            [255, 255, 255, 255],
        ];
        let img = Image {
            width: 4,
            height: 1,
            bgra: px.concat(),
        };
        let mut same = img.clone();
        same.fade(0.0, 1.0);
        assert_eq!(same.bgra, img.bgra);
        let mut calm = img.clone();
        calm.fade(0.3, 0.9);
        for (p, c) in px.iter().zip(calm.bgra.as_chunks::<4>().0) {
            let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let exact = [b, g, r].map(|v| (v + (lum - v) * 0.3) * 0.9);
            for i in 0..3 {
                assert!((c[i] as f32 - exact[i]).abs() <= 1.5, "{p:?} -> {c:?}");
                assert!(c[i] <= c[3], "{p:?} -> {c:?}");
            }
            assert!((c[3] as f32 - p[3] as f32 * 0.9).abs() <= 1.0);
        }
    }

    #[test]
    fn one_to_one_resample_and_clear_tint_keep_every_pixel() {
        let (w, h) = (37u32, 23u32);
        let mut seed = 0x1234_5678u32;
        let bgra = (0..w * h * 4)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if i % 4 == 3 { 255 } else { (seed >> 24) as u8 }
            })
            .collect();
        let img = Image {
            width: w,
            height: h,
            bgra,
        };
        // What the general path samples for each destination pixel of a 1:1 mapping.
        let mut expected = Vec::new();
        for y in 0..h {
            let sy = (y as f32 + 0.5) / h as f32 * h as f32;
            for x in 0..w {
                let sx = (x as f32 + 0.5) / w as f32 * w as f32;
                expected.extend_from_slice(&img.sample(sx - 0.5, sy - 0.5));
            }
        }
        let mapped = map_wallpaper(&img, WallpaperPosition::Fill, w, h, 1, [0, 0, 0]);
        assert_eq!(mapped.bgra, expected);
        assert_eq!(mapped.bgra, img.bgra);
        let mut tinted = mapped.clone();
        let t = MicaTint::LIQUID_DARK;
        tinted.tint(t.color, t.luminosity_opacity, t.noise, t.chroma);
        assert_eq!(tinted.bgra, img.bgra);
    }

    #[test]
    fn gpu_backed_backdrop_samples_small_and_hands_out_full_pixels_once() {
        let mut full = Image::solid(10, 6, [0, 0, 0]);
        full.bgra[..4].copy_from_slice(&[40, 80, 120, 255]);
        let backdrop = MonitorBackdrop {
            left: 0,
            top: 0,
            width: 10,
            height: 6,
            downscale: 1,
            image: full.clone(),
            gpu: None,
        }
        .into_gpu_backed(4, || Some(Image::solid(10, 6, [9, 9, 9])));
        // Partial edge blocks average only their own pixels.
        assert_eq!((backdrop.image.width, backdrop.image.height), (3, 2));
        assert_eq!(backdrop.image.px(0, 0), [3, 5, 8, 255]);
        assert_eq!(backdrop.downscale, 4);
        let gpu = backdrop.gpu.as_ref().unwrap();
        assert_eq!(gpu.downscale, 1);
        assert_eq!(gpu.retained_bytes(), full.bgra.len());
        assert_eq!(gpu.take().unwrap().bgra, full.bgra);
        assert_eq!(gpu.retained_bytes(), 0);
        // A failed upload hands its pixels back for the retry.
        gpu.restore(full.clone());
        assert_eq!(gpu.retained_bytes(), full.bgra.len());
        assert_eq!(gpu.take().unwrap().bgra, full.bgra);
        // Taken already: later uploads rebuild.
        assert_eq!(gpu.take().unwrap().px(0, 0), [9, 9, 9, 255]);
        // Partial right/bottom blocks average only their own pixels.
        let mut ramp = Image::solid(10, 6, [0, 0, 0]);
        for (i, p) in ramp.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = (i % 10) as u8 * 10;
        }
        let small = ramp.downscale_box(4);
        assert_eq!(small.px(2, 1)[0], 85); // columns 8 and 9: (80 + 90) / 2, rounded
        assert_eq!(small.px(0, 1)[0], 15); // columns 0..3
    }

    #[test]
    fn fill_cuts_a_third_of_a_taller_picture_at_the_top_and_centres_a_wider_one() {
        // Each row of a 4 x 10 picture holds its own number; a 4 x 4 monitor shows four of the
        // ten rows: six do not fit, two of them are cut at the top (Explorer's third).
        let mut tall = Image::solid(4, 10, [0, 0, 0]);
        for (i, p) in tall.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = (i / 4) as u8 * 10;
        }
        let rows = |image: &Image| {
            (0..image.height)
                .map(|y| image.px(0, y)[0])
                .collect::<Vec<_>>()
        };
        let fill = map_wallpaper(&tall, WallpaperPosition::Fill, 4, 4, 1, [0, 0, 0]);
        assert_eq!(rows(&fill), [20, 30, 40, 50]);
        // 跨区: the third or the middle, as its caller says.
        let third = map_span(&tall, 4, 4, 0, 0, 4, 4, 1, [0, 0, 0], FILL_TOP_SHARE);
        assert_eq!(rows(&third), [20, 30, 40, 50]);
        let middle = map_span(&tall, 4, 4, 0, 0, 4, 4, 1, [0, 0, 0], 0.5);
        assert_eq!(rows(&middle), [30, 40, 50, 60]);
        // Each column of a 10 x 4 picture holds its own number: the middle four of the ten.
        let mut wide = Image::solid(10, 4, [0, 0, 0]);
        for (i, p) in wide.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = (i % 10) as u8 * 10;
        }
        let columns = |image: &Image| {
            (0..image.width)
                .map(|x| image.px(x, 0)[0])
                .collect::<Vec<_>>()
        };
        let mapped = map_wallpaper(&wide, WallpaperPosition::Fill, 4, 4, 1, [0, 0, 0]);
        assert_eq!(columns(&mapped), [30, 40, 50, 60]);
    }

    #[test]
    fn span_gives_each_monitor_its_part_of_one_picture() {
        let mut image = Image::solid(8, 2, [0, 0, 0]);
        for (i, p) in image.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = (i % 8) as u8 * 10;
        }
        let blue = |image: &Image| image.bgra.chunks(4).map(|p| p[0]).collect::<Vec<_>>();
        // Two 4 x 2 monitors side by side: the left half and the right half.
        let left = map_span(&image, 8, 2, 0, 0, 4, 2, 1, [0, 0, 0], 0.5);
        let right = map_span(&image, 8, 2, 4, 0, 4, 2, 1, [0, 0, 0], 0.5);
        assert_eq!(blue(&left), [0, 10, 20, 30, 0, 10, 20, 30]);
        assert_eq!(blue(&right), [40, 50, 60, 70, 40, 50, 60, 70]);
        // A single monitor: the same pixels as Fill.
        for (w, h) in [(8, 2), (4, 4), (12, 3)] {
            assert_eq!(
                map_span(&image, w, h, 0, 0, w, h, 2, [0, 0, 0], 0.5).bgra,
                map_wallpaper(&image, WallpaperPosition::Fill, w, h, 2, [0, 0, 0]).bgra
            );
        }
    }

    #[test]
    fn crop_off_the_monitor_keeps_its_size_and_repeats_the_edge() {
        let mut image = Image::solid(4, 3, [0, 0, 0]);
        for (i, p) in image.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = i as u8;
        }
        let backdrop = MonitorBackdrop {
            left: 100,
            top: 0,
            width: 8,
            height: 6,
            downscale: 2,
            image,
            gpu: None,
        };
        let blue = |crop: &Image| crop.bgra.chunks(4).map(|p| p[0]).collect::<Vec<_>>();
        // Inside: the plain crop.
        assert_eq!(blue(&backdrop.crop_screen_rect(102, 2, 4, 2)), [5, 6]);
        // One texel off the monitor on the left, the right and the bottom: still 6 x 3, the
        // image's pixels where they are, the edges repeated around them.
        let crop = backdrop.crop_screen_rect(98, 2, 12, 6);
        assert_eq!((crop.width, crop.height), (6, 3));
        assert_eq!(
            blue(&crop),
            [4, 4, 5, 6, 7, 7, 8, 8, 9, 10, 11, 11, 8, 8, 9, 10, 11, 11]
        );
    }

    #[test]
    fn alpha_only_blur_matches_the_original_bgra_blur() {
        for (width, height) in [(3, 5), (73, 31), (110, 92)] {
            let mut image = Image::solid(width, height, [0; 3]);
            for (i, pixel) in image.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                pixel[3] = ((i * 37 + i / width as usize * 71) % 256) as u8;
            }
            for sigma in [0.25, 1.0, 8.0, 12.0, 24.0] {
                let mut reference = image.clone();
                let mut optimized = image.clone();
                reference.blur(sigma);
                optimized.blur_alpha(sigma);
                assert_eq!(
                    optimized.bgra, reference.bgra,
                    "{width}x{height} sigma={sigma}"
                );
            }
        }
    }

    #[test]
    fn channel_sampler_preserves_dispersion_pixels() {
        let mut image = Image::solid(23, 17, [0; 3]);
        for (i, pixel) in image.bgra.iter_mut().enumerate() {
            *pixel = ((i * 73 + i / 4 * 29) % 256) as u8;
        }
        for y in [-2.5, 0.0, 0.25, 7.75, 15.9, 18.0] {
            for x in [-1.0, 0.5, 8.8, 21.99, 25.0] {
                let reference = image.sample(x, y);
                for (channel, expected) in reference.into_iter().enumerate() {
                    assert_eq!(image.sample_channel(x, y, channel), expected);
                }
            }
        }
    }
}
