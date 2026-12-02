//! The first-run window: what Snapix does (three illustrated steps), the capture shortcut
//! (recorded, PrintScreen by default, can be none) and start with Windows (on by default). Closing
//! it in any way keeps what it shows: the defaults if nothing was changed.

use crate::gpu::{Gpu, Painter, SURFACE_FORMAT};
use crate::hotkey_ui::{Change, Recorder};
use crate::i18n::t;
use crate::ui::icons::{self, Icon};
use snapix_core::hotkey::Hotkey;
use std::sync::Arc;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

pub enum Out {
    /// The choices (also when the window is closed).
    Done { capture: Option<Hotkey>, autostart: bool },
    /// A shortcut is being recorded: the app suspends its own (as for Settings).
    Recording(bool),
}

pub struct Welcome {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    egui: egui_winit::State,
    painter: Option<Painter>,
    capture: Recorder,
    autostart: bool,
    /// The default shortcut couldn't be registered (Windows' Snipping Tool owns PrintScreen).
    taken: bool,
    mods: ModifiersState,
    out: Option<Out>,
}

impl Welcome {
    pub fn open(el: &ActiveEventLoop, gpu: &Gpu, capture: Option<Hotkey>, taken: bool) -> Result<Welcome, String> {
        let attrs = Window::default_attributes()
            .with_title(t("welcome-title"))
            .with_inner_size(LogicalSize::new(640.0, 600.0))
            .with_min_inner_size(LogicalSize::new(600.0, 560.0))
            .with_visible(false);
        let window = Arc::new(el.create_window(attrs).map_err(|e| format!("welcome window: {e}"))?);
        let surface = gpu
            .instance
            .create_surface(window.clone())
            .map_err(|e| format!("surface: {e}"))?;
        let size = window.inner_size();
        let caps = surface.get_capabilities(&gpu.adapter);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: SURFACE_FORMAT,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Srgb,
        };
        surface.configure(&gpu.device, &config);
        let painter = gpu.take_painter();
        let egui = egui_winit::State::new(
            painter.ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut w = Welcome {
            window,
            surface,
            config,
            egui,
            painter: Some(painter),
            capture: Recorder::new(capture),
            // Snapix must be running for its shortcut to work: on unless the user says otherwise
            autostart: true,
            taken,
            mods: ModifiersState::empty(),
            out: None,
        };
        w.paint(gpu);
        w.window.set_visible(true);
        w.window.focus_window();
        log::info!("welcome shown");
        Ok(w)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    fn done(&self) -> Out {
        Out::Done {
            capture: self.capture.value,
            autostart: self.autostart,
        }
    }

    pub fn event(&mut self, gpu: &Gpu, event: &WindowEvent) -> Option<Out> {
        if let WindowEvent::ModifiersChanged(m) = event {
            self.mods = m.state();
        }
        if let WindowEvent::KeyboardInput { event: k, .. } = event
            && self.capture.recording()
        {
            if self.capture.key(k, self.mods) == Some(Change::Stopped) {
                self.out = Some(Out::Recording(false));
            }
            self.window.request_redraw();
            return self.out.take();
        }
        let r = self.egui.on_window_event(&self.window, event);
        // egui-winit answers `repaint` to RedrawRequested too: never redraw because of a redraw
        if r.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            self.window.request_redraw();
        }
        match event {
            WindowEvent::RedrawRequested => self.paint(gpu),
            // closing keeps what is shown (the defaults if nothing was changed)
            WindowEvent::CloseRequested => return Some(self.done()),
            WindowEvent::Resized(s) => {
                self.config.width = s.width.max(1);
                self.config.height = s.height.max(1);
                self.surface.configure(&gpu.device, &self.config);
                self.window.request_redraw();
            }
            _ => {}
        }
        self.out.take()
    }

    fn paint(&mut self, gpu: &Gpu) {
        let Some(mut painter) = self.painter.take() else { return };
        let raw = self.egui.take_egui_input(&self.window);
        let ctx = painter.ctx.clone();
        let packaged = snapix_win::paths::is_packaged();
        let full = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.ui(ui, packaged));
            });
        });
        self.egui
            .handle_platform_output(&self.window, full.platform_output.clone());
        crate::gpu::present_egui(gpu, &self.surface, &self.config, &self.window, &mut painter, full);
        self.painter = Some(painter);
    }

    fn ui(&mut self, ui: &mut egui::Ui, packaged: bool) {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t("welcome-heading")).size(22.0).strong());
        ui.label(t("welcome-intro"));
        ui.add_space(12.0);
        // the flow, as three cards
        let steps = [
            (Icon::Select, "welcome-step-capture"),
            (Icon::Arrow, "welcome-step-annotate"),
            (Icon::Copy, "welcome-step-share"),
        ];
        ui.columns(3, |cols| {
            for (i, (col, (icon, id))) in cols.iter_mut().zip(steps).enumerate() {
                egui::Frame::group(col.style()).corner_radius(10.0).show(col, |ui| {
                    ui.set_min_height(120.0);
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                        icons::paint(ui.painter(), rect, icon, crate::style::ACCENT);
                        ui.label(egui::RichText::new(format!("{}.", i + 1)).strong());
                        ui.add(egui::Label::new(t(id)).wrap());
                    });
                });
            }
        });
        ui.add_space(16.0);
        ui.label(egui::RichText::new(t("welcome-shortcut")).size(16.0).strong());
        ui.add(egui::Label::new(t("welcome-shortcut-help")).wrap());
        match self.capture.ui(ui, true) {
            Some(Change::Started) => self.out = Some(Out::Recording(true)),
            Some(Change::Stopped) => self.out = Some(Out::Recording(false)),
            None => {}
        }
        if self.capture.value.is_none() {
            note(ui, "settings-hotkey-none-note");
        }
        if self.taken && self.capture.value.is_some_and(|k| k.to_string() == "PrintScreen") {
            ui.colored_label(
                egui::Color32::from_rgb(0xE0, 0xA0, 0x40),
                t("welcome-printscreen-taken"),
            );
            if ui.link(t("settings-free-printscreen")).clicked() {
                snapix_win::autostart::open_settings_page("ms-settings:easeofaccess-keyboard");
            }
        }
        ui.add_space(12.0);
        if packaged {
            note(ui, "settings-startup-packaged");
        } else {
            ui.checkbox(&mut self.autostart, t("settings-startup-portable"))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            note(ui, "settings-startup-note");
        }
        ui.add_space(16.0);
        ui.add_enabled_ui(!self.capture.recording(), |ui| {
            if ui.add(crate::style::primary(t("welcome-start"))).clicked() {
                self.out = Some(self.done());
            }
        });
        note(ui, "welcome-later");
    }

    pub fn close(mut self, gpu: &Gpu) {
        if let Some(p) = self.painter.take() {
            gpu.give_back(p);
        }
        self.window.set_visible(false);
    }
}

fn note(ui: &mut egui::Ui, id: &str) {
    ui.add(egui::Label::new(egui::RichText::new(t(id)).small().weak()).wrap());
}
