//! The wgpu (DX12) device, created once on a background thread at start-up, and a pool of egui
//! painters (context + renderer) for the overlay windows.
//! wgpu enumerates every adapter (600–740 ms with a discrete and an integrated GPU), so this can
//! never be on the capture path; `MemoryHints::MemoryUsage` keeps the idle cost at ~+51 MB private
//! instead of ~+227 MB. An egui renderer compiles its shaders when created (~45 ms): one per
//! monitor is made here too, so an overlay window only needs its surface.

use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// Surface format of every window (egui-wgpu expects a non-sRGB target).
pub const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct Painter {
    pub ctx: egui::Context,
    pub renderer: egui_wgpu::Renderer,
}

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    painters: Mutex<Vec<Painter>>,
}

impl Gpu {
    fn painter(&self) -> Painter {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx);
        crate::style::add_system_fonts(&ctx, &crate::i18n::current());
        Painter {
            ctx,
            renderer: egui_wgpu::Renderer::new(&self.device, SURFACE_FORMAT, Default::default()),
        }
    }

    /// A painter from the pool, or a new one (~tens of ms) if more windows are open than expected.
    pub fn take_painter(&self) -> Painter {
        if let Some(p) = self.painters.lock().unwrap().pop() {
            return p;
        }
        let t = Instant::now();
        let p = self.painter();
        log::info!(
            "egui painter created on demand in {:.0} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
        p
    }

    pub fn give_back(&self, p: Painter) {
        self.painters.lock().unwrap().push(p);
    }
}

/// The current device (replaced after a loss), or why there is none.
static GPU: RwLock<Option<Result<Arc<Gpu>, String>>> = RwLock::new(None);

struct Callbacks {
    ready: Box<dyn Fn() + Send + Sync>,
    lost: Box<dyn Fn() + Send + Sync>,
}

static CALLBACKS: OnceLock<Callbacks> = OnceLock::new();

fn create() -> Result<Gpu, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| format!("no DX12 adapter: {e}"))?;
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu {
        // not silent: the UI will be slow (virtual machines without a GPU)
        log::warn!(
            "GPU: only the software adapter is available ({}); drawing will be slow",
            info.name
        );
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("snapix"),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
    .map_err(|e| format!("request_device: {e}"))?;
    // wgpu's default handler panics: an error after a device loss would end the app
    device.on_uncaptured_error(Arc::new(|e| log::error!("wgpu: {e}")));
    // driver update, TDR, adapter removed: the app is told and makes a new device
    device.set_device_lost_callback(|reason, msg| {
        log::error!("GPU lost ({reason:?}): {msg}");
        if let Some(c) = CALLBACKS.get() {
            (c.lost)();
        }
    });
    let gpu = Gpu {
        instance,
        adapter,
        device,
        queue,
        painters: Mutex::new(Vec::new()),
    };
    let monitors = snapix_win::monitors::desktop().map(|d| d.monitors.len()).unwrap_or(1);
    let t = Instant::now();
    let pool: Vec<Painter> = (0..monitors).map(|_| gpu.painter()).collect();
    log::info!(
        "{} egui painter(s) in {:.0} ms",
        pool.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    *gpu.painters.lock().unwrap() = pool;
    Ok(gpu)
}

/// The GPU thread is creating a device.
static INIT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Before the process ends: let a device being created finish (at most `max`). Ending the process
/// while a thread is inside the D3D12 driver can end it with a fast-fail instead of exit code 0
/// (seen once in the E2E suite: 0xC0000409 with many instances starting at once).
pub fn settle(max: std::time::Duration) {
    let t = Instant::now();
    while INIT_RUNNING.load(std::sync::atomic::Ordering::Acquire) && t.elapsed() < max {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if INIT_RUNNING.load(std::sync::atomic::Ordering::Acquire) {
        log::warn!("exit while the GPU is still being initialised");
    }
}

fn spawn_init() {
    INIT_RUNNING.store(true, std::sync::atomic::Ordering::Release);
    let spawned = std::thread::Builder::new().name("snapix-gpu".into()).spawn(|| {
        let t = Instant::now();
        let r = create().map(Arc::new);
        match &r {
            Ok(g) => log::info!(
                "GPU ready in {:.0} ms: {} ({:?})",
                t.elapsed().as_secs_f64() * 1000.0,
                g.adapter.get_info().name,
                g.adapter.get_info().backend
            ),
            Err(e) => log::error!("GPU initialisation failed: {e}"),
        }
        *GPU.write().unwrap() = Some(r);
        INIT_RUNNING.store(false, std::sync::atomic::Ordering::Release);
        if let Some(c) = CALLBACKS.get() {
            (c.ready)();
        }
    });
    if let Err(e) = spawned {
        INIT_RUNNING.store(false, std::sync::atomic::Ordering::Release);
        *GPU.write().unwrap() = Some(Err(format!("cannot start the GPU thread: {e}")));
    }
}

/// Start creating the device. `ready` runs (on the worker) each time a device is ready or failed,
/// `lost` when the device is lost.
pub fn init_in_background(ready: impl Fn() + Send + Sync + 'static, lost: impl Fn() + Send + Sync + 'static) {
    let _ = CALLBACKS.set(Callbacks {
        ready: Box::new(ready),
        lost: Box::new(lost),
    });
    spawn_init();
}

/// After a loss: forget the device and make a new one.
pub fn restart() {
    *GPU.write().unwrap() = None;
    spawn_init();
}

/// Ask wgpu to report a loss now (before a capture is shown on a device that may be gone).
pub fn check() {
    if let Some(g) = get() {
        let _ = g.device.poll(wgpu::PollType::Poll);
    }
}

/// The device if it is ready (never blocks).
pub fn get() -> Option<Arc<Gpu>> {
    GPU.read().unwrap().as_ref().and_then(|r| r.as_ref().ok().cloned())
}

/// The initialisation failed for good (no device will come).
pub fn failed() -> Option<String> {
    GPU.read().unwrap().as_ref().and_then(|r| r.as_ref().err().cloned())
}

/// Debug builds: lose the device on purpose (`--lose-gpu`, the recovery test).
#[cfg(debug_assertions)]
pub fn lose_for_test() {
    if let Some(g) = get() {
        g.device.destroy();
        // the loss is reported at the next poll (as a real one is at the next use of the GPU)
        let _ = g.device.poll(wgpu::PollType::Poll);
    }
}

/// Draw an egui frame into a window's surface and present it. An outdated or lost surface is
/// configured again and a redraw requested. Shared by every window (overlay, editor, settings).
pub fn present_egui(
    gpu: &Gpu,
    surface: &wgpu::Surface<'static>,
    config: &wgpu::SurfaceConfiguration,
    window: &Arc<winit::window::Window>,
    painter: &mut Painter,
    mut out: egui::FullOutput,
) {
    let frame = match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
            surface.configure(&gpu.device, config);
            window.request_redraw();
            return;
        }
        other => {
            log::warn!("surface: {other:?}");
            return;
        }
    };
    let ppp = out.pixels_per_point;
    let jobs = painter.ctx.tessellate(std::mem::take(&mut out.shapes), ppp);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [config.width, config.height],
        pixels_per_point: ppp,
    };
    for (id, list) in &out.textures_delta.set {
        for delta in list {
            painter.renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
    }
    let target = frame.texture.create_view(&Default::default());
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let cmds = painter
        .renderer
        .update_buffers(&gpu.device, &gpu.queue, &mut enc, &jobs, &screen);
    {
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        painter.renderer.render(&mut pass, &jobs, &screen);
    }
    gpu.queue.submit(cmds.into_iter().chain([enc.finish()]));
    window.pre_present_notify();
    gpu.queue.present(frame);
    for id in &out.textures_delta.free {
        painter.renderer.free_texture(id);
    }
    out.textures_delta.clear();
    match out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.repaint_delay)
    {
        // an animation: the next frame now
        Some(d) if d.is_zero() => window.request_redraw(),
        // a tooltip's delay, the text caret's blink: a frame then (Duration::MAX = never)
        Some(d) if d < Duration::from_secs(60) => redraw_later(window, d),
        _ => {}
    }
}

/// A redraw of `window` after `delay`, from a sleeping thread (winit's `request_redraw` works
/// from any thread). A request no earlier than one already pending is dropped.
fn redraw_later(window: &Arc<winit::window::Window>, delay: Duration) {
    static PENDING: Mutex<Vec<(winit::window::WindowId, Instant)>> = Mutex::new(Vec::new());
    let now = Instant::now();
    let at = now + delay;
    {
        let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        p.retain(|(_, t)| *t > now);
        if p.iter().any(|(id, t)| *id == window.id() && *t <= at) {
            return;
        }
        p.push((window.id(), at));
    }
    let w = Arc::downgrade(window);
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        if let Some(w) = w.upgrade() {
            w.request_redraw();
        }
    });
}
