//! The capture overlay: one borderless topmost window per monitor, created on demand (18–33 ms),
//! showing the frozen frame. The selection logic is `snapix_core::pick`; this module draws it and
//! feeds it pointer and keyboard input in virtual-desktop pixels.
//!
//! Window coordinates are physical: the window's client origin (read back from Windows, not
//! assumed) plus the pointer position.

use crate::gpu::{Gpu, Painter, SURFACE_FORMAT};
use crate::i18n::t;
use crate::style::{ACCENT, BAR_TOP, bar};
use crate::worker::Shot;
use egui::{Color32, Rect as ERect, Stroke, pos2, vec2};
use snapix_core::desktop::Rect;
use snapix_core::pick::{Mode, Picker};
use std::sync::Arc;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

pub enum Outcome {
    Selected(Rect),
    Cancelled,
}

const DIM: Color32 = Color32::from_black_alpha(110);

struct View {
    monitor: usize,
    /// Client-area origin in virtual-desktop pixels.
    origin: (i32, i32),
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    egui: egui_winit::State,
    painter: Option<Painter>,
    tex: egui::TextureId,
    shown: bool,
}

pub struct Session {
    pub shot: Box<Shot>,
    picker: Picker,
    views: Vec<View>,
    /// Monitor that shows the mode bar (where the pointer was).
    bar_monitor: usize,
    outcome: Option<Outcome>,
    shown_logged: bool,
}

fn frame_texture(gpu: &Gpu, f: &snapix_core::desktop::Frame) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width: f.w,
        height: f.h,
        depth_or_array_layers: 1,
    };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("frozen frame"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // non-sRGB: egui-wgpu passes native texture values through to the (non-sRGB) surface,
        // so the frozen pixels reach the screen unchanged. An sRGB view would be decoded to
        // linear and never re-encoded, so the overlay would look much darker.
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        &f.bgra,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(f.w * 4),
            rows_per_image: Some(f.h),
        },
        size,
    );
    tex
}

impl Session {
    pub fn open(el: &ActiveEventLoop, gpu: &Gpu, shot: Box<Shot>) -> Result<Session, String> {
        let cursor = snapix_win::input::cursor_pos();
        let bar_monitor = shot.desktop.monitor_near(cursor.0, cursor.1).unwrap_or(0);
        let mut views = Vec::new();
        for (i, m) in shot.desktop.monitors.iter().enumerate() {
            let attrs = Window::default_attributes()
                .with_title("Snapix")
                .with_visible(false)
                .with_decorations(false)
                .with_resizable(false)
                .with_skip_taskbar(true)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_position(PhysicalPosition::new(m.rect.x, m.rect.y))
                .with_inner_size(PhysicalSize::new(m.rect.w, m.rect.h));
            let window = Arc::new(el.create_window(attrs).map_err(|e| format!("overlay window: {e}"))?);
            // shown at once: DWM's ~250 ms zoom-and-fade would make the frozen screen seem to move
            {
                use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(h) = window.window_handle()
                    && let RawWindowHandle::Win32(h) = h.as_raw()
                {
                    snapix_win::toplevel::no_transitions(h.hwnd.get());
                }
            }
            let origin = window
                .inner_position()
                .map(|p| (p.x, p.y))
                .unwrap_or((m.rect.x, m.rect.y));
            let size = window.inner_size();
            if origin != (m.rect.x, m.rect.y) || (size.width, size.height) != (m.rect.w, m.rect.h) {
                // the selection stays right (it uses `origin`), but the image would be offset
                log::warn!(
                    "overlay on {} at {origin:?} {}x{}, monitor {:?}",
                    m.name,
                    size.width,
                    size.height,
                    m.rect
                );
            }
            let surface = gpu
                .instance
                .create_surface(window.clone())
                .map_err(|e| format!("surface: {e}"))?;
            let caps = surface.get_capabilities(&gpu.adapter);
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: SURFACE_FORMAT,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 1,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                color_space: wgpu::SurfaceColorSpace::Srgb,
            };
            surface.configure(&gpu.device, &config);
            let mut painter = gpu.take_painter();
            let texture = frame_texture(gpu, &shot.frames[i]);
            let view = texture.create_view(&Default::default());
            let tex = painter
                .renderer
                .register_native_texture(&gpu.device, &view, wgpu::FilterMode::Nearest);
            let egui = egui_winit::State::new(
                painter.ctx.clone(),
                egui::ViewportId::ROOT,
                &window,
                Some(window.scale_factor() as f32),
                None,
                None,
            );
            window.set_cursor(CursorIcon::Crosshair);
            views.push(View {
                monitor: i,
                origin,
                window,
                surface,
                config,
                egui,
                painter: Some(painter),
                tex,
                shown: false,
            });
        }
        let mut s = Session {
            shot,
            picker: Picker::new(Mode::Region, cursor),
            views,
            bar_monitor,
            outcome: None,
            shown_logged: false,
        };
        for i in 0..s.views.len() {
            s.paint(gpu, i);
        }
        Ok(s)
    }

    pub fn owns(&self, id: WindowId) -> bool {
        self.views.iter().any(|v| v.window.id() == id)
    }

    pub fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    fn redraw_all(&self) {
        for v in &self.views {
            v.window.request_redraw();
        }
    }

    pub fn event(&mut self, gpu: &Gpu, id: WindowId, event: &WindowEvent) {
        let Some(i) = self.views.iter().position(|v| v.window.id() == id) else {
            return;
        };
        let consumed = {
            let v = &mut self.views[i];
            let r = v.egui.on_window_event(&v.window, event);
            // egui-winit answers `repaint` to RedrawRequested too: never redraw because of a redraw
            if r.repaint && !matches!(event, WindowEvent::RedrawRequested) {
                v.window.request_redraw();
            }
            r.consumed
        };
        let origin = self.views[i].origin;
        match event {
            WindowEvent::RedrawRequested => self.paint(gpu, i),
            WindowEvent::CursorMoved { position, .. } => {
                self.picker.moved((
                    origin.0 + position.x.floor() as i32,
                    origin.1 + position.y.floor() as i32,
                ));
                self.redraw_all();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed if !consumed => self.picker.press(self.picker.cursor),
                ElementState::Released => {
                    if let Some(r) = self
                        .picker
                        .release(self.picker.cursor, &self.shot.desktop, &self.shot.windows)
                    {
                        self.outcome = Some(Outcome::Selected(r));
                    }
                    self.redraw_all();
                }
                _ => {}
            },
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.outcome = Some(Outcome::Cancelled),
            WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed => {
                let step = if self.views[i].egui.egui_ctx().input(|inp| inp.modifiers.shift) {
                    10
                } else {
                    1
                };
                let (x, y) = self.picker.cursor;
                match &k.logical_key {
                    Key::Named(NamedKey::Escape) => self.outcome = Some(Outcome::Cancelled),
                    // arrows move the pointer by 1 px (10 with Shift): precise edges
                    Key::Named(NamedKey::ArrowLeft) => snapix_win::input::set_cursor_pos(x - step, y),
                    Key::Named(NamedKey::ArrowRight) => snapix_win::input::set_cursor_pos(x + step, y),
                    Key::Named(NamedKey::ArrowUp) => snapix_win::input::set_cursor_pos(x, y - step),
                    Key::Named(NamedKey::ArrowDown) => snapix_win::input::set_cursor_pos(x, y + step),
                    // Enter takes what is highlighted (keyboard-only use)
                    Key::Named(NamedKey::Enter) if !self.picker.dragging() => {
                        if let Some(r) = self.picker.highlight(&self.shot.desktop, &self.shot.windows) {
                            self.outcome = Some(Outcome::Selected(r));
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::CloseRequested => self.outcome = Some(Outcome::Cancelled),
            _ => {}
        }
    }

    fn paint(&mut self, gpu: &Gpu, i: usize) {
        let highlight = self.picker.highlight(&self.shot.desktop, &self.shot.windows);
        let cursor = self.picker.cursor;
        let mode = self.picker.mode;
        let dragging = self.picker.dragging();
        let bounds = self.shot.desktop.bounds();
        let show_bar = i == self.bar_monitor;
        let v = &mut self.views[i];
        let m = &self.shot.desktop.monitors[v.monitor];
        let Some(mut painter) = v.painter.take() else { return };
        let ppp = v.window.scale_factor() as f32;
        let origin = v.origin;
        let to_pt = |x: i32, y: i32| pos2((x - origin.0) as f32 / ppp, (y - origin.1) as f32 / ppp);
        let tex = v.tex;
        let raw = v.egui.take_egui_input(&v.window);
        let mut chosen_mode = None;
        let mut all_screens = false;
        let mut cancel = false;
        let out = painter.ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            // the crosshair everywhere; the bar's buttons, drawn after, show the hand over them
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            let full = ctx.content_rect();
            let p = ctx.layer_painter(egui::LayerId::background());
            p.image(
                tex,
                full,
                ERect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            // dim everything but the highlighted rectangle
            match highlight.and_then(|h| h.intersect(&m.rect).map(|on| (h, on))) {
                Some((h, on)) => {
                    let r = ERect::from_min_max(to_pt(on.x, on.y), to_pt(on.right(), on.bottom()));
                    for d in [
                        ERect::from_min_max(full.min, pos2(full.max.x, r.min.y)),
                        ERect::from_min_max(pos2(full.min.x, r.max.y), full.max),
                        ERect::from_min_max(pos2(full.min.x, r.min.y), pos2(r.min.x, r.max.y)),
                        ERect::from_min_max(pos2(r.max.x, r.min.y), pos2(full.max.x, r.max.y)),
                    ] {
                        p.rect_filled(d, 0.0, DIM);
                    }
                    let whole = ERect::from_min_max(to_pt(h.x, h.y), to_pt(h.right(), h.bottom()));
                    p.rect_stroke(whole, 0.0, Stroke::new(2.0 / ppp, ACCENT), egui::StrokeKind::Inside);
                    if m.rect.contains(h.x, h.y) || (dragging && m.rect.contains(cursor.0, cursor.1)) {
                        size_label(&p, whole, h, full);
                    }
                }
                None => {
                    p.rect_filled(full, 0.0, DIM);
                }
            }
            if show_bar {
                egui::Area::new(egui::Id::unique("mode-bar"))
                    .anchor(egui::Align2::CENTER_TOP, vec2(0.0, BAR_TOP))
                    .show(&ctx, |ui| {
                        bar(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (md, id) in [
                                    (Mode::Region, "overlay-region"),
                                    (Mode::Window, "overlay-window"),
                                    (Mode::Screen, "overlay-screen"),
                                ] {
                                    if ui
                                        .selectable_label(mode == md, t(id))
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        chosen_mode = Some(md);
                                    }
                                }
                                ui.separator();
                                if ui.button(t("overlay-all-screens")).clicked() {
                                    all_screens = true;
                                }
                                if crate::ui::tip::tip(ui.button(t("overlay-cancel")), t("overlay-cancel"), "Esc")
                                    .clicked()
                                {
                                    cancel = true;
                                }
                            });
                        });
                    });
            }
        });
        if let Some(md) = chosen_mode {
            self.picker.mode = md;
        }
        if all_screens {
            self.outcome = Some(Outcome::Selected(bounds));
        }
        if cancel {
            self.outcome = Some(Outcome::Cancelled);
        }
        let v = &mut self.views[i];
        v.egui.handle_platform_output(&v.window, out.platform_output.clone());
        crate::gpu::present_egui(gpu, &v.surface, &v.config, &v.window, &mut painter, out);
        if !v.shown {
            v.window.set_visible(true);
            v.shown = true;
            if v.monitor == self.bar_monitor {
                v.window.focus_window();
            }
        }
        v.painter = Some(painter);
        if chosen_mode.is_some() {
            self.redraw_all();
        }
        if !self.shown_logged && self.views.iter().all(|v| v.shown) {
            self.shown_logged = true;
            log::info!(
                "overlay shown: T2 {:.1} ms after the request",
                self.shot.requested.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// Close the windows and give the painters back.
    pub fn close(mut self, gpu: &Gpu) -> Box<Shot> {
        for v in &mut self.views {
            if let Some(mut p) = v.painter.take() {
                p.renderer.free_texture(&v.tex);
                gpu.give_back(p);
            }
            v.window.set_visible(false);
        }
        self.shot
    }
}

/// "W × H" pill above the selection's top-left corner (inside it when there is no room).
fn size_label(p: &egui::Painter, r: ERect, h: Rect, full: ERect) {
    let text = format!("{} × {}", h.w, h.h);
    let galley = p.layout_no_wrap(text, egui::FontId::proportional(13.0), Color32::WHITE);
    let size = galley.size() + vec2(14.0, 6.0);
    let mut at = pos2(r.min.x, r.min.y - size.y - 6.0);
    if at.y < full.min.y + 4.0 {
        at.y = r.min.y + 6.0;
    }
    at.x =
        at.x.clamp(full.min.x + 4.0, (full.max.x - size.x - 4.0).max(full.min.x));
    let bg = ERect::from_min_size(at, size);
    p.rect_filled(bg, 6.0, Color32::from_black_alpha(190));
    p.galley(bg.min + vec2(7.0, 3.0), galley, Color32::WHITE);
}
