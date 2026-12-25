//! The per-thread composition stack: dispatcher queue, compositor, GPU device.

use crate::text_shadow::{ShadowTexts, ShadowsAhead};
use pecofence_platform::HWND;
use std::cell::RefCell;
use windows_canvas::{GpuDevice, RenderTarget};
use windows_composition::{
    CompositionGraphicsDevice, Compositor, DesktopWindowTarget, DispatcherQueueController,
};
use windows_core::Result;

enum QueueOwner {
    /// Queue created by `windows-composition` (DQTAT_COM_ASTA).
    Wrapper(#[allow(dead_code)] DispatcherQueueController),
    /// Queue created by our own binding with DQTAT_COM_NONE (used when the wrapper fails on
    /// an OLE-initialized thread).
    Platform(#[allow(dead_code)] pecofence_platform::dispatcher::DispatcherQueue),
}

/// Owns everything needed to composite on the current (UI) thread.
///
/// Create it once, after `OleGuard::init()`, and keep it alive for the process lifetime.
/// See [`RenderStack::adapter_info`].
pub struct AdapterInfo {
    pub name: String,
    /// PCI ids: 0x10de NVIDIA, 0x1002 AMD, 0x8086 Intel, 0x1414 Microsoft (WARP).
    pub vendor: u32,
    pub device: u32,
    /// `32.0.21025.10016`, or `unknown`.
    pub driver: String,
}

pub struct RenderStack {
    _queue: QueueOwner,
    pub compositor: Compositor,
    /// The D3D/D2D device and the composition graphics device built on it. Replaced as a unit
    /// after `DXGI_ERROR_DEVICE_REMOVED` (see [`RenderStack::recover`]).
    gpu: RefCell<Gpu>,
    /// True when Direct3D fell back to the WARP software rasterizer at start-up.
    pub is_warp: bool,
    /// Which dispatcher-queue path was used ("wrapper" or "platform").
    pub queue_path: &'static str,
}

struct Gpu {
    device: GpuDevice,
    graphics: CompositionGraphicsDevice,
    generation: u32,
    is_warp: bool,
}

thread_local! {
    static DRAW_HOOK: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static QUIET: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Called after every panel draw on this thread (the app uses it to schedule [`RenderStack::trim`]
/// once drawing goes quiet). Must be cheap and must not draw.
pub fn set_draw_hook(hook: impl Fn() + 'static) {
    DRAW_HOOK.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

/// Runs `f`, whose draws do not call the draw hook. For content that refreshes by itself (a
/// clock's tick, a script's new output): nobody is using PecoFence then, and a fence that
/// refreshes every few seconds would otherwise keep the memory housekeeping that waits for
/// drawing to go quiet from ever running.
pub fn quiet_draws<R>(f: impl FnOnce() -> R) -> R {
    QUIET.with(|q| q.set(q.get() + 1));
    let result = f();
    QUIET.with(|q| q.set(q.get().saturating_sub(1)));
    result
}

pub(crate) fn note_draw() {
    if QUIET.with(|q| q.get()) > 0 {
        return;
    }
    DRAW_HOOK.with(|h| {
        if let Ok(hook) = h.try_borrow()
            && let Some(hook) = hook.as_ref()
        {
            hook();
        }
    });
}

/// A Direct3D / Direct2D device made away from the UI thread (`RenderStack::make_device_ahead`)
/// for a rebuild that nothing waits for. Windows opens files inside `D3D11CreateDevice` (it
/// looks the program up in its DirectX database each time): on the UI thread a held open kept
/// every fence still for 0.4 s once, in a rebuild that otherwise takes 20 ms.
pub struct DeviceAhead {
    device: GpuDevice,
    is_warp: bool,
    /// How long Windows took to make it.
    pub made_ms: f32,
    /// The shadows of the texts on screen, drawn on it already: on the UI thread they took more
    /// than half of the rebuild (18 to 33 of 34 to 54 ms without a graphics card).
    pub shadows: Option<ShadowsAhead>,
}

#[cfg(test)]
impl DeviceAhead {
    pub(crate) fn gpu(&self) -> &GpuDevice {
        &self.device
    }
}

// SAFETY: none of the device's objects belongs to the thread that made it. The Direct3D
// device is free-threaded; the Direct2D factory is made without locking
// (D2D1_FACTORY_TYPE_SINGLE_THREADED: one thread at a time, whichever it is); the DirectWrite
// factory is the shared one. The maker hands the whole value over and never touches it again.
unsafe impl Send for DeviceAhead {}

/// The device part of a GPU stack; callable on any thread.
fn make_device(allow_warp: bool) -> Result<DeviceAhead> {
    let started = std::time::Instant::now();
    let (device, is_warp) = match GpuDevice::new() {
        Ok(d) => (d, false),
        Err(e) if allow_warp => {
            tracing::warn!(error = %e, "hardware D3D11 device failed; using WARP");
            (GpuDevice::new_warp()?, true)
        }
        Err(e) => return Err(e),
    };
    Ok(DeviceAhead {
        device,
        is_warp,
        made_ms: started.elapsed().as_secs_f32() * 1000.0,
        shadows: None,
    })
}

/// The composition graphics device on `made`, on the compositor's thread.
fn finish_gpu(compositor: &Compositor, generation: u32, made: DeviceAhead) -> Result<(Gpu, bool)> {
    let started = std::time::Instant::now();
    let DeviceAhead {
        device,
        is_warp,
        made_ms,
        ..
    } = made;
    let graphics = device.create_graphics_device(compositor)?;
    tracing::debug!(
        generation,
        is_warp,
        device_ms = made_ms,
        graphics_ms = started.elapsed().as_secs_f32() * 1000.0,
        "GPU device made"
    );
    Ok((
        Gpu {
            device,
            graphics,
            generation,
            is_warp,
        },
        is_warp,
    ))
}

fn create_gpu(compositor: &Compositor, generation: u32, allow_warp: bool) -> Result<(Gpu, bool)> {
    finish_gpu(compositor, generation, make_device(allow_warp)?)
}

impl RenderStack {
    pub fn new() -> Result<Self> {
        let (queue, queue_path) = match DispatcherQueueController::create_on_current_thread() {
            Ok(q) => (QueueOwner::Wrapper(q), "wrapper(DQTAT_COM_ASTA)"),
            Err(e) => {
                tracing::warn!(error = %e, "composition dispatcher queue failed; using DQTAT_COM_NONE fallback");
                (
                    QueueOwner::Platform(
                        pecofence_platform::dispatcher::DispatcherQueue::create_on_current_thread(
                        )?,
                    ),
                    "platform(DQTAT_COM_NONE)",
                )
            }
        };
        let compositor = Compositor::new()?;
        let (gpu, is_warp) = create_gpu(&compositor, 0, true)?;
        Ok(Self {
            _queue: queue,
            compositor,
            gpu: RefCell::new(gpu),
            is_warp,
            queue_path,
        })
    }

    /// Idle release of GPU scratch memory: Direct2D's intermediate and effect-output caches,
    /// then the driver's internal buffers (`IDXGIDevice3::Trim`, after `ClearState` as its
    /// documentation requires). Uploaded bitmaps and drawing surfaces are kept; the next draw
    /// rebuilds the caches, so call this only once rendering has gone quiet.
    pub fn trim(&self) {
        use crate::gpu_bindings as b;
        use windows_core::Interface;
        crate::panel::release_retired_surfaces();
        let gpu = self.gpu.borrow();
        let result = (|| -> Result<()> {
            let d2d: b::ID2D1Device = gpu.device.d2d_device().cast()?;
            let d3d: b::ID3D11Device = gpu.device.d3d_device().cast()?;
            let dxgi: b::IDXGIDevice3 = d3d.cast()?;
            unsafe {
                d2d.ClearResources(0);
                d3d.GetImmediateContext()?.ClearState();
                dxgi.Trim();
            }
            Ok(())
        })();
        match result {
            Ok(()) => tracing::debug!("GPU caches trimmed"),
            Err(error) => tracing::debug!(%error, "GPU trim unavailable"),
        }
    }

    /// Calls `done`, on a thread of its own, once what was drawn up to now is on screen: the
    /// graphics device has finished it and Windows has put the windows on screen again. The
    /// compositor takes a commit over at once and shows its surfaces when their drawing is
    /// done, which takes up to 0.1 s without a graphics card (a text's shadow). False: `done`
    /// is never called.
    pub fn when_on_screen(&self, done: impl FnOnce() + Send + 'static) -> bool {
        use crate::gpu_bindings as b;
        use windows_core::Interface;
        let Some(finished) = pecofence_platform::event::Event::new() else {
            return false;
        };
        let asked = (|| -> Result<()> {
            let dxgi: b::IDXGIDevice2 = self.gpu.borrow().device.d3d_device().cast()?;
            // SAFETY: the event is open until the thread below has waited for it.
            unsafe { dxgi.EnqueueSetEvent(b::HANDLE(finished.handle())).ok() }
        })();
        if let Err(error) = asked {
            tracing::debug!(%error, "no notice of finished drawing");
            return false;
        }
        std::thread::Builder::new()
            .name("pecofence-drawn".into())
            .spawn(move || {
                let asked = std::time::Instant::now();
                let in_time = finished.wait(1000);
                if !in_time {
                    // The device may still set it: the handle must stay what it is.
                    std::mem::forget(finished);
                }
                let drawn_ms = asked.elapsed().as_secs_f32() * 1000.0;
                // A drawing that was finished at once may be committed only now.
                pecofence_platform::dwm::wait_for_frame();
                tracing::debug!(
                    in_time,
                    drawn_ms,
                    shown_ms = asked.elapsed().as_secs_f32() * 1000.0,
                    "what was drawn is on screen"
                );
                done();
            })
            .is_ok()
    }

    /// The Direct3D device the fences render on, as a raw pointer: Windows.Graphics.Capture
    /// starts its session on it so live wallpapers stay on the GPU. Valid until [`Self::recover`].
    pub fn d3d_device_ptr(&self) -> *mut core::ffi::c_void {
        use windows_core::Interface;
        let gpu = self.gpu.borrow();
        Interface::as_raw(gpu.device.d3d_device())
    }

    /// The fences are drawn without a graphics card: WARP, or Microsoft's Basic Render Driver
    /// (a virtual machine, a remote session, a PC without a display driver). What a card
    /// draws for nothing costs processor time and this process's own memory there.
    pub fn software(&self) -> bool {
        self.is_warp || self.adapter_info().is_some_and(|a| a.vendor == 0x1414)
    }

    /// The adapter the fences render on, for feedback reports: its name and the version of its
    /// user-mode driver (`AMD Radeon(TM) Graphics, driver 32.0.21025.10016`).
    pub fn adapter(&self) -> Option<String> {
        self.adapter_info()
            .map(|a| format!("{}, driver {}", a.name, a.driver))
    }

    /// The adapter the fences render on: name, PCI vendor and device id, driver version.
    pub fn adapter_info(&self) -> Option<AdapterInfo> {
        use crate::gpu_bindings as b;
        use windows_core::Interface;
        let gpu = self.gpu.borrow();
        let dxgi: b::IDXGIDevice = gpu.device.d3d_device().cast().ok()?;
        // SAFETY: plain DXGI queries on a live device; `desc` is a local of the stated type.
        unsafe {
            let adapter = dxgi.GetAdapter().ok()?;
            let mut desc = b::DXGI_ADAPTER_DESC::default();
            adapter.GetDesc(&mut desc).ok().ok()?;
            let len = desc.Description.iter().position(|&c| c == 0);
            let name = String::from_utf16_lossy(&desc.Description[..len.unwrap_or(128)]);
            // DXGI answers for the D3D10-era IDXGIDevice with the driver's version (the one
            // Device Manager shows); it refuses the newer interfaces.
            let driver = match adapter.CheckInterfaceSupport(&b::IDXGIDevice::IID) {
                Ok(v) => {
                    let v = v as u64;
                    format!(
                        "{}.{}.{}.{}",
                        v >> 48,
                        (v >> 32) & 0xFFFF,
                        (v >> 16) & 0xFFFF,
                        v & 0xFFFF
                    )
                }
                Err(_) => "unknown".to_string(),
            };
            Some(AdapterInfo {
                name: name.trim().to_string(),
                vendor: desc.VendorId,
                device: desc.DeviceId,
                driver,
            })
        }
    }

    /// This process's GPU memory in bytes on the device's adapter, `(local, non_local)`: what
    /// Task Manager shows as dedicated and shared GPU memory. On integrated GPUs local is
    /// system memory too.
    pub fn gpu_memory(&self) -> Option<(u64, u64)> {
        use crate::gpu_bindings as b;
        use windows_core::Interface;
        let gpu = self.gpu.borrow();
        let dxgi: b::IDXGIDevice = gpu.device.d3d_device().cast().ok()?;
        let adapter: b::IDXGIAdapter3 = unsafe { dxgi.GetAdapter() }.ok()?.cast().ok()?;
        let usage = |group| {
            let mut info = b::DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            unsafe { adapter.QueryVideoMemoryInfo(0, group, &mut info) }
                .ok()
                .map(|()| info.CurrentUsage)
                .ok()
        };
        Some((
            usage(b::DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?,
            usage(b::DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?,
        ))
    }

    /// The current composition graphics device (allocates drawing surfaces).
    pub fn graphics(&self) -> CompositionGraphicsDevice {
        self.gpu.borrow().graphics.clone()
    }

    /// True while a stack that started on the GPU draws with WARP: the hardware device could
    /// not be created when the lost one was replaced.
    pub fn on_fallback_warp(&self) -> bool {
        !self.is_warp && self.gpu.borrow().is_warp
    }

    /// Rebuilds the D3D/D2D device and the composition graphics device after device loss
    /// (sleep, driver update), or to hand back GPU memory the old device kept. Callers must
    /// then recreate every drawing surface. A stack that started on hardware falls back to
    /// WARP only with `allow_warp`; otherwise a hardware device that cannot be created yet is
    /// an error, so the caller retries instead of drawing on the CPU until PecoFence restarts.
    pub fn recover(&self, allow_warp: bool) -> Result<()> {
        let generation = self.gpu.borrow().generation + 1;
        let (gpu, is_warp) = create_gpu(&self.compositor, generation, allow_warp || self.is_warp)?;
        tracing::info!(generation, is_warp, "GPU device rebuilt");
        *self.gpu.borrow_mut() = gpu;
        Ok(())
    }

    /// The device's number: 0 at the start, one more with every rebuild.
    pub fn generation(&self) -> u32 {
        self.gpu.borrow().generation
    }

    /// Whether a rebuild that nothing waits for may fall back to WARP: only a stack that
    /// started on it (`recover` with `allow_warp` false).
    pub fn starts_on_warp(&self) -> bool {
        self.is_warp
    }

    /// Makes the Direct3D / Direct2D device of a rebuild, and the shadows of `texts` on it, on
    /// the calling thread, which need not be the UI thread; `recover_with` puts it in.
    pub fn make_device_ahead(allow_warp: bool, texts: ShadowTexts) -> Result<DeviceAhead> {
        let mut made = make_device(allow_warp)?;
        if let Ok(device) = windows_core::Interface::cast(made.device.d2d_device()) {
            made.shadows = Some(texts.make(&device));
        }
        Ok(made)
    }

    /// `recover` with a device made ahead: only the composition graphics device is made
    /// here. Callers must then recreate every drawing surface.
    pub fn recover_with(&self, made: DeviceAhead) -> Result<()> {
        let generation = self.gpu.borrow().generation + 1;
        let made_ms = made.made_ms;
        let (gpu, is_warp) = finish_gpu(&self.compositor, generation, made)?;
        tracing::info!(generation, is_warp, made_ms, "GPU device rebuilt");
        *self.gpu.borrow_mut() = gpu;
        Ok(())
    }

    /// An off-screen Direct2D target of `width` x `height` device pixels on the current GPU
    /// device, for one-off rasterisation with CPU read-back (the shell drag image).
    pub fn create_render_target(&self, width: u32, height: u32) -> Result<RenderTarget> {
        self.gpu.borrow().device.create_render_target(width, height)
    }

    /// Creates a composition target for a window created on this thread.
    pub fn create_target(&self, hwnd: HWND) -> Result<DesktopWindowTarget> {
        // SAFETY: the caller guarantees `hwnd` is a live window owned by this thread.
        unsafe {
            self.compositor
                .create_desktop_window_target_for_hwnd(pecofence_platform::hwnd_ptr(hwnd), false)
        }
    }
}
