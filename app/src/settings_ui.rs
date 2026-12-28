//! The Settings window (tray menu). Edits a copy of the settings; Save hands it to the app, which
//! applies it (shortcuts, language, capture options) and writes `settings.toml`.

use crate::gpu::{Gpu, Painter, SURFACE_FORMAT};
use crate::hotkey_ui::{Change, Recorder};
use crate::i18n::t;
use snapix_core::export::ExportFormat;
use snapix_core::settings::{AfterCapture, Settings, valid_launch_hotkey};
use std::sync::Arc;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

pub enum Out {
    /// Apply and save these settings; `autostart` = start with Windows (unpackaged builds).
    Save {
        settings: Settings,
        autostart: bool,
    },
    Close,
    /// Show the folder dialog (outside the paint: no modal window inside WM_PAINT).
    ChooseFolder,
    /// A shortcut is being recorded (true) or not any more: the app suspends / restores its own.
    Recording(bool),
}

pub struct SettingsWindow {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    egui: egui_winit::State,
    painter: Option<Painter>,
    draft: Settings,
    capture: Recorder,
    repeat: Recorder,
    launch: Recorder,
    autostart: bool,
    mods: ModifiersState,
    /// The result of the last Save: (text, is an error).
    message: Option<(String, bool)>,
    out: Option<Out>,
    section: usize,
}

const ERROR: egui::Color32 = egui::Color32::from_rgb(0xE0, 0x70, 0x60);

fn after_name(a: AfterCapture) -> String {
    t(match a {
        AfterCapture::CopyAndEdit => "settings-after-copy-edit",
        AfterCapture::Copy => "settings-after-copy",
        AfterCapture::Edit => "settings-after-edit",
        AfterCapture::Save => "settings-after-save",
        AfterCapture::CopyAndSave => "settings-after-copy-save",
    })
}

fn language_name(code: &str) -> String {
    if code == "system" {
        return t("settings-language-system");
    }
    crate::i18n::names()
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| code.into())
}

/// Why the shortcuts can't be saved as they are (the first problem), if anything.
fn shortcut_problem(capture: &Recorder, repeat: &Recorder, launch: &Recorder) -> Option<String> {
    let (c, r, l) = (capture.value, repeat.value, launch.value);
    if r.is_some() && r == c {
        return Some(t("settings-repeat-same"));
    }
    if let Some(k) = l {
        if !valid_launch_hotkey(&k) {
            return Some(t("settings-launch-needs"));
        }
        if Some(k) == c || Some(k) == r {
            return Some(t("settings-launch-same"));
        }
    }
    None
}

impl SettingsWindow {
    pub fn open(
        el: &ActiveEventLoop,
        gpu: &Gpu,
        settings: &Settings,
        autostart: bool,
    ) -> Result<SettingsWindow, String> {
        let attrs = Window::default_attributes()
            .with_title(t("settings-title"))
            .with_inner_size(LogicalSize::new(680.0, 440.0))
            .with_min_inner_size(LogicalSize::new(600.0, 400.0))
            .with_visible(false);
        let window = Arc::new(el.create_window(attrs).map_err(|e| format!("settings window: {e}"))?);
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
        let mut w = SettingsWindow {
            window,
            surface,
            config,
            egui,
            painter: Some(painter),
            capture: Recorder::new(settings.capture_hotkey),
            repeat: Recorder::new(settings.repeat_hotkey),
            launch: Recorder::new(settings.launch_hotkey),
            draft: settings.clone(),
            autostart,
            mods: ModifiersState::empty(),
            message: None,
            out: None,
            section: 0,
        };
        w.paint(gpu);
        w.window.set_visible(true);
        w.window.focus_window();
        Ok(w)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Bring the window to the front (asked for again while open).
    pub fn focus(&self) {
        self.window.focus_window();
    }

    /// The folder chosen in the dialog.
    pub fn set_folder(&mut self, d: &std::path::Path) {
        self.draft.save_folder = d.to_string_lossy().into_owned();
        self.window.request_redraw();
    }

    pub fn hwnd(&self) -> Option<isize> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match self.window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    /// The app's answer to Save.
    pub fn saved(&mut self, result: Result<(), String>) {
        self.message = Some(match result {
            Ok(()) => (t("settings-saved"), false),
            Err(e) => (e, true),
        });
        self.window.request_redraw();
    }

    fn recording(&self) -> bool {
        self.capture.recording() || self.repeat.recording() || self.launch.recording()
    }

    pub fn event(&mut self, gpu: &Gpu, event: &WindowEvent) -> Option<Out> {
        if let WindowEvent::ModifiersChanged(m) = event {
            self.mods = m.state();
        }
        // while recording, keys are the shortcut being recorded, not egui's
        if let WindowEvent::KeyboardInput { event: k, .. } = event
            && self.recording()
        {
            let mods = self.mods;
            for r in [&mut self.capture, &mut self.repeat, &mut self.launch] {
                if r.key(k, mods) == Some(Change::Stopped) {
                    self.out = Some(Out::Recording(false));
                }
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
            WindowEvent::CloseRequested => return Some(Out::Close),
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
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style_of(egui::Theme::Dark)).inner_margin(egui::Margin::same(16)),
                )
                .show(ui, |ui| self.ui(ui, packaged));
        });
        self.egui
            .handle_platform_output(&self.window, full.platform_output.clone());
        crate::gpu::present_egui(gpu, &self.surface, &self.config, &self.window, &mut painter, full);
        self.painter = Some(painter);
    }

    /// A recorder's row: starting it (or cancelling it) tells the app.
    fn shortcut_row(&mut self, ui: &mut egui::Ui, which: usize) {
        let others_recording = self.recording();
        let r = match which {
            0 => &mut self.capture,
            1 => &mut self.repeat,
            _ => &mut self.launch,
        };
        // one recorder at a time
        ui.add_enabled_ui(!others_recording || r.recording(), |ui| match r.ui(ui, true) {
            Some(Change::Started) => self.out = Some(Out::Recording(true)),
            Some(Change::Stopped) => self.out = Some(Out::Recording(false)),
            None => {}
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, packaged: bool) {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::BOTTOM),
            |ui| {
                ui.label(crate::style::strong(ui.ctx(), t("settings-title")).size(20.0));
                ui.label(
                    egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .small()
                        .weak(),
                );
            },
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (index, id) in [
                "settings-section-general",
                "settings-section-shortcuts",
                "settings-section-capture",
                "settings-section-saving",
            ]
            .into_iter()
            .enumerate()
            {
                if ui.selectable_label(self.section == index, t(id)).clicked() {
                    self.section = index;
                }
            }
        });
        ui.separator();
        let problem = shortcut_problem(&self.capture, &self.repeat, &self.launch);
        let footer = 52.0;
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - footer).max(80.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(6.0);
                self.sections(ui, packaged, problem.as_deref(), self.section);
            });
        ui.separator();
        ui.add_space(4.0);
        // against the right edge, the default action last; what happened on their left
        let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ok = problem.is_none() && !self.recording();
            if ui.add_enabled(ok, crate::style::primary(t("settings-save"))).clicked() {
                self.draft.capture_hotkey = self.capture.value;
                self.draft.repeat_hotkey = self.repeat.value;
                self.draft.launch_hotkey = self.launch.value;
                self.out = Some(Out::Save {
                    settings: self.draft.clone(),
                    autostart: self.autostart,
                });
            }
            if ui.button(t("settings-close")).clicked() {
                self.out = Some(Out::Close);
            }
            if let Some((m, err)) = &self.message {
                let c = if *err {
                    ERROR
                } else {
                    egui::Color32::from_rgb(0x60, 0xC0, 0x80)
                };
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(m).color(c)).wrap());
                });
            }
        });
    }

    fn sections(&mut self, ui: &mut egui::Ui, packaged: bool, problem: Option<&str>, active: usize) {
        let grid = |id: &str| egui::Grid::new(id.to_string()).num_columns(2).spacing([20.0, 8.0]);
        // General first: the language is the first thing someone looks for
        if active == 0 {
            grid("general").show(ui, |ui| {
                ui.label(t("settings-language"));
                egui::ComboBox::from_id_salt("language")
                    .selected_text(language_name(&self.draft.language))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.draft.language, "system".into(), language_name("system"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        for (code, name) in crate::i18n::names() {
                            ui.selectable_value(&mut self.draft.language, code.to_string(), name)
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();

                ui.label(t("settings-notifications"));
                ui.checkbox(&mut self.draft.notifications, t("settings-notifications-done"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();

                ui.label(t("settings-startup"));
                if packaged {
                    ui.label(egui::RichText::new(t("settings-startup-packaged")).small());
                } else {
                    ui.vertical(|ui| {
                        ui.checkbox(&mut self.autostart, t("settings-startup-portable"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        note(ui, "settings-startup-note");
                    });
                }
                ui.end_row();
            });
        }

        if active == 1 {
            grid("shortcuts").show(ui, |ui| {
                ui.label(t("settings-hotkey"));
                ui.vertical(|ui| {
                    self.shortcut_row(ui, 0);
                    if self.capture.value.is_none() {
                        note(ui, "settings-hotkey-none-note");
                    }
                    let link = ui.link(t("settings-free-printscreen"));
                    if crate::ui::tip::tip(link, t("settings-free-printscreen-tip"), "").clicked() {
                        snapix_win::autostart::open_settings_page("ms-settings:easeofaccess-keyboard");
                    }
                });
                ui.end_row();

                ui.label(t("settings-repeat"));
                self.shortcut_row(ui, 1);
                ui.end_row();

                if !packaged {
                    ui.label(t("settings-launch"));
                    ui.vertical(|ui| {
                        self.shortcut_row(ui, 2);
                        note(ui, "settings-launch-note");
                    });
                    ui.end_row();
                }
            });
            if let Some(p) = problem {
                ui.colored_label(ERROR, p);
            }
        }

        if active == 2 {
            grid("capture").show(ui, |ui| {
                ui.label(t("settings-after"));
                egui::ComboBox::from_id_salt("after")
                    .selected_text(after_name(self.draft.after_capture))
                    .show_ui(ui, |ui| {
                        for a in AfterCapture::ALL {
                            ui.selectable_value(&mut self.draft.after_capture, *a, after_name(*a))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();

                ui.label(t("settings-cursor"));
                ui.checkbox(&mut self.draft.capture_cursor, t("settings-cursor-include"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();
            });
        }

        if active == 3 {
            grid("saving").show(ui, |ui| {
                ui.label(t("settings-folder"));
                ui.vertical(|ui| {
                    let shown = if self.draft.save_folder.is_empty() {
                        t("settings-folder-default")
                    } else {
                        self.draft.save_folder.clone()
                    };
                    ui.add(egui::Label::new(egui::RichText::new(shown).small()).wrap());
                    ui.horizontal(|ui| {
                        if ui.button(t("settings-folder-choose")).clicked() {
                            self.out = Some(Out::ChooseFolder);
                        }
                        if !self.draft.save_folder.is_empty() && ui.button(t("settings-folder-reset")).clicked() {
                            self.draft.save_folder.clear();
                        }
                    });
                });
                ui.end_row();

                ui.label(t("settings-format"));
                egui::ComboBox::from_id_salt("format")
                    .selected_text(self.draft.save_format.name())
                    .show_ui(ui, |ui| {
                        for f in ExportFormat::ALL {
                            ui.selectable_value(&mut self.draft.save_format, *f, f.name())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();

                ui.label(t("settings-jpeg"));
                ui.add(egui::Slider::new(&mut self.draft.jpeg_quality, 1..=100).suffix(" %"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();
            });
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_conflicts() {
        let rec = |s: Option<&str>| Recorder::new(s.map(|s| s.parse().unwrap()));
        let none = || rec(None);
        assert_eq!(shortcut_problem(&rec(Some("PrintScreen")), &none(), &none()), None);
        assert_eq!(
            shortcut_problem(&none(), &none(), &none()),
            None,
            "no shortcut at all is fine"
        );
        assert!(shortcut_problem(&rec(Some("Ctrl+F9")), &rec(Some("Ctrl+F9")), &none()).is_some());
        assert!(
            shortcut_problem(&none(), &none(), &rec(Some("Shift+F9"))).is_some(),
            "the link needs Ctrl+Alt"
        );
        assert!(shortcut_problem(&rec(Some("Ctrl+Alt+S")), &none(), &rec(Some("Ctrl+Alt+S"))).is_some());
        assert_eq!(
            shortcut_problem(&rec(Some("PrintScreen")), &none(), &rec(Some("Ctrl+Alt+S"))),
            None
        );
    }
}
