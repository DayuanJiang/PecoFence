//! Windows.Graphics.Capture: the frames of a live wallpaper window, kept on the renderer's
//! Direct3D device so Liquid Glass can show the wallpaper as it plays.
//!
//! Wallpaper Engine's scene player draws with Direct3D into a window without a redirection
//! bitmap (`WS_EX_NOREDIRECTIONBITMAP`), which PrintWindow cannot read. Windows.Graphics.Capture
//! hands out the picture Windows composes for a window instead. A player is a child of the
//! desktop (`Progman` on Windows 11 24H2+), so its top-level window is read: it holds the
//! player and Explorer's icons, which is what glass over the desktop would show anyway.
//! Where Windows refuses the window (it does up to Windows 11 24H2) there is no stream, and
//! the fences look as they do without one. Before Windows 11 26H2 it is not asked at all
//! (`asked_here`): Windows 10 ends the program inside the question.

use crate::bindings::{HWND, RECT};
use crate::capture_bindings::*;
use crate::window::window_rect;
use windows_core::Interface;

/// Why there is no stream, for good: Windows.Graphics.Capture is missing or does not hand the
/// window out, or it cannot leave out its border (before Windows 11). Asking again for the
/// same window gets the same answer.
pub const REFUSED: &str = "the window cannot be read with Windows.Graphics.Capture";
/// Why there is no stream right now: Windows hands the window out, but the session or its
/// textures could not be made (memory, a busy device). That can pass: ask again later.
pub const UNAVAILABLE: &str = "a capture session could not be started just now";
/// Why there is no stream yet: Windows is asking the user whether this program may leave the
/// screenshot border out ([`border_left_out`]). Ask again soon: the answer starts the stream.
pub const ASKING: &str = "Windows asks whether this program may leave the screenshot border out";
/// The answer was no: no stream in this run, for any window.
pub const BORDER_STAYS: &str = "Windows does not let this program leave the screenshot border out";

/// Windows' answer to the question of [`border_left_out`], asked once a run.
enum Border {
    NotAsked,
    Asking,
    Allowed,
    Stays,
}

static BORDER: std::sync::Mutex<Border> = std::sync::Mutex::new(Border::NotAsked);

/// Whether Windows leaves the screenshot border out for this program's sessions: the coloured
/// line it draws round a window for as long as it is captured, which for a live wallpaper is
/// a yellow line along the edges of the monitor (feedback #346).
///
/// A program without a package may leave it out (Windows keeps "NonPackaged = Allow"). For a
/// packaged one, the Microsoft Store edition, `SetIsBorderRequired(false)` succeeds and reads
/// back as false, and Windows draws the border all the same until the user has said yes to
/// its own question, which `GraphicsCaptureAccess.RequestAccessAsync(Borderless)` brings
/// once; Windows keeps the answer for the package. Measured on build 26300 with the build as
/// a loose package: border without the request, the question with it, no border after Yes
/// and none in the runs after.
///
/// The request waits for the user's answer, so it runs on a thread of its own: `ASKING`
/// until it is in, then `Ok` or `BORDER_STAYS`. A border round the desktop is worse than no
/// stream.
/// Windows was asked and does not let this program leave the screenshot border out (the user
/// answered No to its question): Settings says so beside the switch.
pub fn border_stays() -> bool {
    matches!(
        *BORDER.lock().unwrap_or_else(|e| e.into_inner()),
        Border::Stays
    )
}

fn border_left_out() -> Result<(), &'static str> {
    if !crate::process::is_packaged() {
        return Ok(());
    }
    let mut border = BORDER.lock().unwrap_or_else(|e| e.into_inner());
    match *border {
        Border::Allowed => Ok(()),
        Border::Stays => Err(BORDER_STAYS),
        Border::Asking => Err(ASKING),
        Border::NotAsked => {
            *border = Border::Asking;
            tracing::info!(
                "live wallpaper stream: Windows is asked whether this packaged program may leave the screenshot border out; no stream until it says yes"
            );
            std::thread::spawn(|| {
                let began = std::time::Instant::now();
                let answer = GraphicsCaptureAccess::RequestAccessAsync(
                    GraphicsCaptureAccessKind::Borderless,
                )
                .and_then(|asked| asked.join());
                let allowed = answer == Ok(AppCapabilityAccessStatus::Allowed);
                let error = (answer.as_ref().err())
                    .map_or(String::new(), |e| format!("{:#010x}", e.code().0));
                // 0 denied by the system, 1 not declared in the package, 2 denied by the
                // user, 3 the question is still to come, 4 allowed; -1 with an error.
                tracing::info!(
                    allowed,
                    status = answer.as_ref().map_or(-1, |status| status.0),
                    error = %error,
                    waited_ms = began.elapsed().as_millis() as u64,
                    "live wallpaper stream: Windows' answer about the screenshot border"
                );
                *BORDER.lock().unwrap_or_else(|e| e.into_inner()) = if allowed {
                    Border::Allowed
                } else {
                    Border::Stays
                };
            });
            Err(ASKING)
        }
    }
}

/// The first Windows build on which Windows.Graphics.Capture is asked about a window: Windows
/// 11 26H2, the only one measured to hand a wallpaper player's window out. Builds 26100 and
/// 20348 answer 0x80070057 for it. On Windows 10 20H2 (build 19042 with GraphicsCapture.dll
/// 10.0.19041.488) the same question throws a C++ exception inside GraphicsCapture.dll that
/// nothing there catches, and Rust cannot catch it either: 0.5.2 asked once per player window
/// under Liquid Glass, also with 动态壁纸实时渲染 off, and ended 0.8 s after it found the
/// player, at every start (feedback #265). So below this build nothing here calls into
/// Windows.Graphics.Capture.
const FIRST_BUILD: u32 = 26300;

/// Whether a Windows of this build is asked ([`FIRST_BUILD`]).
fn asks(build: u32) -> bool {
    build >= FIRST_BUILD
}

/// Whether Windows.Graphics.Capture is asked on this PC. Where it is not, [`offered`] says no
/// and [`GpuCapturer::new`] says [`REFUSED`] without a call into it. The first call writes
/// the decision to the log.
pub fn asked_here() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        let build = crate::desktop::os_build();
        let asked = asks(build);
        let reason = if asked {
            "this Windows build hands a wallpaper player's window out"
        } else {
            "older Windows builds refuse a wallpaper player's window, and Windows 10 ends the program inside the question"
        };
        tracing::info!(
            build,
            first_build = FIRST_BUILD,
            asked,
            reason,
            "real-time live wallpaper: whether Windows.Graphics.Capture is asked on this Windows build"
        );
        asked
    })
}

/// A capture item for `hwnd`, when Windows.Graphics.Capture accepts the window. Every way
/// into Windows.Graphics.Capture starts here: none where [`asked_here`] says no.
unsafe fn item(hwnd: HWND) -> Option<GraphicsCaptureItem> {
    if !asked_here() {
        return None;
    }
    static INTEROP: windows_core::imp::FactoryCache<
        GraphicsCaptureItem,
        IGraphicsCaptureItemInterop,
    > = windows_core::imp::FactoryCache::new();
    let interop = INTEROP.call(|factory| Ok(factory.clone())).ok()?;
    // SAFETY: the interop factory creates a GraphicsCaptureItem for the window.
    unsafe { interop.CreateForWindow(hwnd.0) }.ok()
}

/// Whether Windows.Graphics.Capture hands `hwnd` out, itself or the top-level window it is
/// in: one or two calls, no session; none and no where [`asked_here`] says no. For telling
/// the user that 动态壁纸实时渲染 would work here while it is switched off.
pub fn offered(hwnd: HWND) -> bool {
    let root = crate::desktop::root_ancestor(hwnd);
    // SAFETY: `item` only asks the interop factory about a window handle.
    unsafe { item(hwnd).is_some() || (!root.0.is_null() && root != hwnd && item(root).is_some()) }
}

/// How many rows of a frame [`GpuCapturer::sample`] reads, spread evenly from top to bottom.
pub const SAMPLE_ROWS: u32 = 128;

/// A Windows.Graphics.Capture session on the renderer's Direct3D device. The newest frame is
/// copied into one of two textures of our own and stays on the GPU; the caller asks for it
/// with [`GpuCapturer::next_frame`] from the thread that draws, so the textures are never
/// touched from two threads at once. The renderer wraps the texture into a Direct2D bitmap:
/// both live on the same device.
pub struct GpuCapturer {
    /// Kept alive so the textures and frame pool keep a device to live on.
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    window: HWND,
    rect: RECT,
    textures: [ID3D11Texture2D; 2],
    /// The texture the next frame goes into; the other one holds the newest frame.
    current: usize,
    /// The rows [`GpuCapturer::sample`] reads on their way to the CPU, whether a copy into
    /// them is out, and whether a frame came since the last copy.
    rows: Option<ID3D11Texture2D>,
    rows_asked: bool,
    rows_new: bool,
}

/// One frame ready for the GPU: `texture` holds the window's pixels on the renderer's device.
/// It keeps the texture alive; the next frame but one is copied over it.
#[derive(Clone)]
pub struct GpuFrame {
    texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
}

impl GpuFrame {
    /// The frame's `ID3D11Texture2D` as a raw pointer, valid while this frame is alive.
    pub fn texture_ptr(&self) -> *mut core::ffi::c_void {
        windows_core::Interface::as_raw(&self.texture)
    }
}

impl GpuCapturer {
    /// Starts capturing `hwnd` (or the top-level window that contains it) on `device`, the
    /// renderer's Direct3D device. Call from the UI thread: the session and its textures are
    /// used there from then on. The error is [`REFUSED`] (ask again only for another window),
    /// [`UNAVAILABLE`] (ask again later), [`ASKING`] (ask again soon) or [`BORDER_STAYS`] (no
    /// stream in this run).
    pub fn new(device: *mut core::ffi::c_void, hwnd: HWND) -> Result<Self, &'static str> {
        // SAFETY: `device` is a live ID3D11Device owned by the caller; borrowing keeps it so.
        unsafe {
            let borrowed = ID3D11Device::from_raw_borrowed(&device).ok_or(UNAVAILABLE)?;
            // Refused until a window gives a capture item; then what its session says.
            let mut failure = REFUSED;
            let device = borrowed.clone();
            let context = device.GetImmediateContext().map_err(|_| UNAVAILABLE)?;
            let root = crate::desktop::root_ancestor(hwnd);
            let mut targets = vec![hwnd];
            if !root.0.is_null() && root != hwnd {
                targets.push(root);
            }
            for target in targets {
                let Some(item) = item(target) else {
                    continue;
                };
                let rect = window_rect(target);
                let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
                if w <= 0 || h <= 0 {
                    continue;
                }
                // Windows hands the window out: a packaged program asks about the border now.
                border_left_out()?;
                match Self::start(&device, &context, item, target, rect) {
                    Ok(capturer) => return Ok(capturer),
                    Err(reason) => failure = reason,
                }
            }
            Err(failure)
        }
    }

    /// The window the frames are of: the one given to [`GpuCapturer::new`], or the top-level
    /// window that contains it.
    pub fn window(&self) -> HWND {
        self.window
    }

    /// That window's rectangle when the session started (virtual-screen pixels): the frames
    /// keep this size, so a window that has another one by now needs a new session.
    pub fn rect(&self) -> RECT {
        self.rect
    }

    /// The newest frame, if Windows.Graphics.Capture presented one since the last call. None
    /// is the normal answer for a picture that did not change.
    pub fn next_frame(&mut self) -> Option<GpuFrame> {
        // The pool hands its frames out oldest first: every one but the last is given back
        // unused, so the picture is not one frame behind the wallpaper for each one waiting.
        // (The pool holds two; the bound is for an answer that never ends.)
        let mut newest = None;
        for _ in 0..4 {
            let Ok(frame) = self.pool.TryGetNextFrame() else {
                break;
            };
            if let Some(older) = newest.replace(frame) {
                close(&older);
            }
        }
        let frame = newest?;
        let result = (|| -> Option<GpuFrame> {
            let surface = frame.Surface().ok()?;
            let access: IDirect3DDxgiInterfaceAccess = surface.cast().ok()?;
            let source: ID3D11Texture2D =
                unsafe { access.GetInterface::<ID3D11Texture2D>() }.ok()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: the description is written into `desc`.
            unsafe { source.GetDesc(&mut desc as *mut _) };
            let (width, height) = self.size();
            if (desc.Width, desc.Height) != (width, height) {
                return None;
            }
            let owned = &self.textures[self.current];
            let destination: ID3D11Resource = owned.cast().ok()?;
            let source: ID3D11Resource = source.cast().ok()?;
            // SAFETY: both resources have the same size and format, on this device.
            unsafe { self.context.CopyResource(&destination, &source) };
            Some(GpuFrame {
                texture: owned.clone(),
                width,
                height,
            })
        })();
        close(&frame);
        if result.is_some() {
            self.current = 1 - self.current;
            self.rows_new = true;
        }
        result
    }

    /// The graphics device is gone (a driver reset, a card that was taken out): no frame comes
    /// any more, and the renderer finds out at its next draw.
    pub fn device_lost(&self) -> bool {
        // SAFETY: a plain call on the device this capturer keeps alive.
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    /// Whether rows asked for with [`GpuCapturer::sample`] are still on their way.
    pub fn sampling(&self) -> bool {
        self.rows_asked
    }

    /// For the text colours over the picture: [`SAMPLE_ROWS`] rows of a frame, top to bottom,
    /// as BGRA pixels, and how many pixels a row has. One call asks the graphics card for the
    /// rows of the newest frame, if a frame came since the last ones; a later call returns
    /// them once the card has copied them. It never waits for the card (None: nothing new,
    /// or the rows have not arrived).
    pub fn sample(&mut self) -> Option<(Vec<u8>, u32)> {
        if !self.rows_asked && !self.rows_new {
            return None;
        }
        let (width, height) = self.size();
        if self.rows.is_none() {
            let desc = D3D11_TEXTURE2D_DESC {
                Height: SAMPLE_ROWS,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ as u32,
                ..texture_desc(width, height)
            };
            // SAFETY: the texture is created from this device with the description above.
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut self.rows as *mut _))
            }
            .ok()
            .ok()?;
        }
        let rows: ID3D11Resource = self.rows.as_ref()?.cast().ok()?;
        if self.rows_asked {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the staging texture is ours; `mapped` is written when the call succeeds.
            // It fails while the card has not copied the rows yet: asked again next time.
            unsafe {
                self.context.Map(
                    &rows,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT as u32,
                    Some(&mut mapped as *mut _),
                )
            }
            .ok()
            .ok()?;
            let row = width as usize * 4;
            let mut pixels = vec![0u8; row * SAMPLE_ROWS as usize];
            // SAFETY: the mapped rows are `SAMPLE_ROWS` rows of `width` BGRA pixels,
            // `RowPitch` apart.
            unsafe {
                for y in 0..SAMPLE_ROWS as usize {
                    let from = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(from, pixels.as_mut_ptr().add(y * row), row);
                }
                self.context.Unmap(&rows, 0);
            }
            self.rows_asked = false;
            return Some((pixels, width));
        }
        let newest: ID3D11Resource = self.textures[1 - self.current].cast().ok()?;
        for row in 0..SAMPLE_ROWS {
            let top = (2 * row + 1) * height / (2 * SAMPLE_ROWS);
            let line = D3D11_BOX {
                left: 0,
                top,
                front: 0,
                right: width,
                bottom: top + 1,
                back: 1,
            };
            // SAFETY: the line lies inside the frame, and row `row` inside the staging texture.
            unsafe {
                self.context
                    .CopySubresourceRegion(&rows, 0, 0, row, 0, &newest, 0, Some(&line));
            }
        }
        // SAFETY: sends the copies to the card now, so they are done when nothing else draws.
        unsafe { self.context.Flush() };
        (self.rows_asked, self.rows_new) = (true, false);
        None
    }

    fn size(&self) -> (u32, u32) {
        (
            (self.rect.right - self.rect.left) as u32,
            (self.rect.bottom - self.rect.top) as u32,
        )
    }

    unsafe fn start(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        item: GraphicsCaptureItem,
        window: HWND,
        rect: RECT,
    ) -> Result<Self, &'static str> {
        let (width, height) = (
            (rect.right - rect.left) as u32,
            (rect.bottom - rect.top) as u32,
        );
        let dxgi: IDXGIDevice = device.cast().map_err(|_| UNAVAILABLE)?;
        let mut direct3d: Option<windows_core::IInspectable> = None;
        // SAFETY: the call writes an IInspectable for the device into `direct3d`.
        unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(
                windows_core::Interface::as_raw(&dxgi),
                &mut direct3d as *mut _ as *mut *mut core::ffi::c_void,
            )
            .ok()
            .map_err(|_| UNAVAILABLE)?;
        }
        let direct3d: IDirect3DDevice = direct3d
            .ok_or(UNAVAILABLE)?
            .cast()
            .map_err(|_| UNAVAILABLE)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct3d,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 {
                width: width as i32,
                height: height as i32,
            },
        )
        .map_err(|_| UNAVAILABLE)?;
        let session = pool.CreateCaptureSession(&item).map_err(|_| UNAVAILABLE)?;
        // No pointer in the frames.
        if let Ok(session2) = session.cast::<IGraphicsCaptureSession2>() {
            let _ = session2.SetIsCursorCaptureEnabled(false);
        }
        // Windows draws a coloured border around a window for as long as it is captured. Only
        // Windows 11 can leave it out (Windows 10 has no IGraphicsCaptureSession3): where it
        // cannot, a border around the desktop is worse than no stream.
        let borderless = session
            .cast::<IGraphicsCaptureSession3>()
            .and_then(|session3| session3.SetIsBorderRequired(false));
        let textures = [
            create_texture(device, width, height),
            create_texture(device, width, height),
        ];
        let (Ok(()), [Some(first), Some(second)]) = (&borderless, textures) else {
            close(&session);
            close(&pool);
            return Err(if borderless.is_err() {
                REFUSED
            } else {
                UNAVAILABLE
            });
        };
        if session.StartCapture().is_err() {
            close(&session);
            close(&pool);
            return Err(UNAVAILABLE);
        }
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            pool,
            session,
            window,
            rect,
            textures: [first, second],
            current: 0,
            rows: None,
            rows_asked: false,
            rows_new: false,
        })
    }
}

impl Drop for GpuCapturer {
    fn drop(&mut self) {
        close(&self.session);
        close(&self.pool);
    }
}

/// Ends a session, a frame pool or a frame.
fn close(object: &impl Interface) {
    if let Ok(closable) = object.cast::<IClosable>() {
        let _ = closable.Close();
    }
}

/// A texture of our own that frames are copied into and Direct2D draws from.
fn texture_desc(width: u32, height: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn create_texture(device: &ID3D11Device, width: u32, height: u32) -> Option<ID3D11Texture2D> {
    let mut texture: Option<ID3D11Texture2D> = None;
    // SAFETY: the texture is created from this device with the description above.
    unsafe {
        device.CreateTexture2D(
            &texture_desc(width, height),
            None,
            Some(&mut texture as *mut _),
        )
    }
    .ok()
    .ok()?;
    texture
}

#[cfg(test)]
mod tests {
    use super::asks;

    /// Feedback #265: Windows 10 20H2 threw inside GraphicsCapture.dll when asked. Only the
    /// build measured to hand a player's window out is asked, and the ones after it.
    #[test]
    fn only_windows_11_26h2_and_later_is_asked() {
        // Windows 10 20H2 and 22H2, Server 2022, Windows 11 23H2, 24H2 and 25H2.
        for build in [0, 19042, 19045, 20348, 22631, 26100, 26200] {
            assert!(!asks(build), "build {build}");
        }
        for build in [26300, 27000] {
            assert!(asks(build), "build {build}");
        }
    }
}
