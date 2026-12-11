//! Beautify in the editor: the style being edited, the panel, the preview. The preview is
//! `beautify::render` of the flattened document scaled to the window (same code as the export,
//! smaller), recomputed when the document, the style or the window change.

use crate::i18n::t;
use snapix_core::beautify::{Aspect, Background, Saved, Style, WindowFrame, layout, render};
use std::sync::Arc;

/// Straight RGBA picture (width, height, pixels).
pub type Picture = Arc<(u32, u32, Vec<u8>)>;

pub struct Beauty {
    /// The Beautify view is shown (instead of the editing view).
    pub shown: bool,
    /// Copy and Save apply the style.
    pub enabled: bool,
    pub style: Style,
    pub presets: Vec<snapix_core::beautify::Preset>,
    /// The background picture's pixels, for the background they belong to.
    picture: Option<(Background, Picture)>,
    preview: Option<(egui::TextureHandle, PreviewKey)>,
    /// The last preview's geometry.
    pub geom: Option<PreviewGeom>,
    preset_name: String,
    /// The preset whose bin was pressed: its row asks "Delete?".
    deleting: Option<usize>,
    open_section: Option<&'static str>,
    /// Presets changed (the app writes beautify.toml).
    pub presets_changed: bool,
}

struct PreviewKey {
    doc: usize,
    style: Style,
    vp: (u32, u32),
    picture: usize,
}

/// Where the document is in the preview, so the editor can be used on it: the preview's size and
/// the content rectangle (x, y, w, h), in preview pixels (= physical pixels on screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewGeom {
    pub size: (f32, f32),
    pub content: (f32, f32, f32, f32),
}

/// What the panel asks the app (or the editor) to do.
pub enum Ask {
    ChooseImage,
    /// Auto-style from the document (the editor renders it only then).
    Auto,
    /// Save the presets to a file the user chooses (the JSON text).
    ExportPresets(String),
    /// Read presets from a file the user chooses.
    ImportPresets,
}

/// Pixels of the background's picture, loaded from its file.
pub fn load_picture(bg: &Background) -> Option<Picture> {
    let path = match bg {
        Background::Wallpaper { .. } => snapix_win::paths::wallpaper()?,
        Background::Image { path, .. } => std::path::PathBuf::from(path),
        _ => return None,
    };
    let bytes = std::fs::read(&path)
        .map_err(|e| log::warn!("background {}: {e}", path.display()))
        .ok()?;
    snapix_core::edit::picture::decode_rgba8(&bytes)
        .map(Arc::new)
        .map_err(|e| log::warn!("background {}: {e}", path.display()))
        .ok()
}

impl Beauty {
    pub fn new(saved: &Saved) -> Beauty {
        Beauty {
            shown: false,
            enabled: saved.enabled,
            style: saved.last.clone(),
            presets: saved.presets.clone(),
            picture: None,
            preview: None,
            geom: None,
            preset_name: String::new(),
            deleting: None,
            open_section: None,
            presets_changed: false,
        }
    }

    /// Presets read from a file: added, replacing those with the same name. How many.
    pub fn import(&mut self, list: Vec<snapix_core::beautify::Preset>) -> usize {
        let mut saved = self.saved();
        let n = saved.import_presets(list);
        self.presets = saved.presets;
        self.presets_changed |= n > 0;
        n
    }

    pub fn saved(&self) -> Saved {
        Saved {
            enabled: self.enabled,
            last: self.style.clone(),
            presets: self.presets.clone(),
        }
    }

    /// The picture for the current background (loaded once per background).
    pub fn picture(&mut self) -> Option<Picture> {
        let needs = matches!(
            self.style.background,
            Background::Wallpaper { .. } | Background::Image { .. }
        );
        if !needs {
            return None;
        }
        let same_source = |a: &Background, b: &Background| match (a, b) {
            (Background::Wallpaper { .. }, Background::Wallpaper { .. }) => true,
            (Background::Image { path: p, .. }, Background::Image { path: q, .. }) => p == q,
            _ => false,
        };
        if !self
            .picture
            .as_ref()
            .is_some_and(|(bg, _)| same_source(bg, &self.style.background))
        {
            self.picture = load_picture(&self.style.background).map(|p| (self.style.background.clone(), p));
        }
        self.picture.as_ref().map(|(_, p)| p.clone())
    }

    /// The styled image at full size (Copy, Save).
    pub fn apply(&mut self, flat: &snapix_core::export::Flat) -> Option<snapix_core::export::Flat> {
        let rgba = snapix_core::pixels::rgba8(flat.pixels.clone());
        let pic = self.picture();
        let (w, h, px) = render(&rgba, flat.w, flat.h, &self.style, 1.0, pic.as_deref())?;
        Some(snapix_core::export::Flat {
            w,
            h,
            pixels: snapix_core::pixels::Pixels::Rgba8(px),
        })
    }

    /// The preview texture for a viewport (physical px) and its size, re-rendered when the
    /// document, the style, the background picture or the viewport changed. `hold`: a gesture is
    /// in progress (drawing, dragging, typing): a document change alone keeps the last preview
    /// (re-rendering it at every pointer move would stutter); the editor draws the live document
    /// over it meanwhile.
    pub fn preview(
        &mut self,
        ctx: &egui::Context,
        doc_key: usize,
        flat: impl FnOnce() -> snapix_core::export::Flat,
        vp: (u32, u32),
        hold: bool,
    ) -> Option<(egui::TextureId, [usize; 2])> {
        let style = self.style.clamped();
        let pic = self.picture();
        let picture = pic.as_ref().map(|p| Arc::as_ptr(p) as usize).unwrap_or(0);
        if let Some((h, k)) = &self.preview
            && (k.doc == doc_key || hold)
            && k.style == style
            && k.vp == vp
            && k.picture == picture
        {
            return Some((h.id(), h.size()));
        }
        let flat = flat();
        // the scale that fits the whole canvas in the window, never above 100 %
        let full = layout(flat.w, flat.h, &style, 1.0).canvas;
        let margin = 48.0;
        let k = ((vp.0 as f32 - margin).max(1.0) / full.0 as f32)
            .min((vp.1 as f32 - margin).max(1.0) / full.1 as f32)
            .min(1.0);
        let rgba = snapix_core::pixels::rgba8(flat.pixels);
        let (sw, sh) = (
            ((flat.w as f32 * k).round() as u32).max(1),
            ((flat.h as f32 * k).round() as u32).max(1),
        );
        let small = if (sw, sh) == (flat.w, flat.h) {
            rgba
        } else {
            let px = snapix_core::pixels::Pixels::Rgba8(rgba);
            snapix_core::pixels::rgba8(snapix_core::resample::resize(&px, (flat.w, flat.h), (sw, sh)))
        };
        let scaled = style.scaled(k);
        let (w, h, px) = render(&small, sw, sh, &scaled, 1.0, pic.as_deref())?;
        self.geom = Some(PreviewGeom {
            size: (w as f32, h as f32),
            content: layout(sw, sh, &scaled, 1.0).content,
        });
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
        let key = PreviewKey {
            doc: doc_key,
            style,
            vp,
            picture,
        };
        match &mut self.preview {
            Some((tex, pk)) => {
                tex.set(img, egui::TextureOptions::LINEAR);
                *pk = key;
            }
            None => {
                self.preview = Some((
                    ctx.load_texture("beautify-preview", img, egui::TextureOptions::LINEAR),
                    key,
                ))
            }
        }
        self.preview.as_ref().map(|(h, _)| (h.id(), h.size()))
    }

    /// The Beautify panel (right side): as wide as the window allows (240–320 pt), never taller
    /// than it (the content scrolls), in sections that fold. Returns what the app must do.
    pub fn panel(&mut self, ctx: &egui::Context) -> Option<Ask> {
        let mut ask = None;
        let room = ctx.content_rect();
        // the toolbar is above (56 pt), a margin below
        let width = (room.width() * 0.34).clamp(240.0, 320.0);
        let height = (room.height() - 56.0 - 16.0).clamp(120.0, 460.0);
        let id = egui::Id::unique("beautify panel");
        egui::Window::new(t("beauty-title"))
            .id(id)
            // top left (the Inspector is on the right: both can be open); dragged by its header only
            .anchor(
                egui::Align2::LEFT_TOP,
                egui::vec2(12.0, 56.0) + super::ui::drag_offset(ctx, id),
            )
            .movable(false)
            .resizable(false)
            .title_bar(false)
            .min_width(width)
            .max_width(width)
            .max_height(height)
            .show(ctx, |ui| {
                super::ui::panel_header(ui, id, &t("beauty-title"));
                egui::Frame::new()
                    .fill(crate::style::ACCENT.gamma_multiply(0.22))
                    .stroke(egui::Stroke::new(1.0, crate::style::ACCENT.gamma_multiply(0.75)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.checkbox(
                            &mut self.enabled,
                            egui::RichText::new(t("beauty-enabled")).strong(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                if !self.enabled {
                    ui.label(egui::RichText::new(t("beauty-off-note")).small().weak());
                } else {
                    ui.label(
                        egui::RichText::new(t("beauty-on-note"))
                            .small()
                            .color(crate::style::ACCENT),
                    );
                }
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    // sliders use the room there is (the label is beside them)
                    ui.spacing_mut().slider_width = (width - 150.0).max(90.0);
                    ui.add_enabled_ui(self.enabled, |ui| self.sections(ui, &mut ask));
                });
            });
        ask
    }

    fn sections(&mut self, ui: &mut egui::Ui, ask: &mut Option<Ask>) {
        if ui
            .button(t("beauty-auto"))
            .on_hover_text(t("beauty-auto-tip"))
            .clicked()
        {
            *ask = Some(Ask::Auto);
        }
        macro_rules! fold {
            ($id:literal, $body:expr) => {{
                let opened = self.open_section == Some($id);
                let response = egui::CollapsingHeader::new(t($id))
                    .id_salt($id)
                    .open(Some(opened))
                    .show(ui, $body);
                response.header_response.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.header_response.clicked() {
                    self.open_section = if opened { None } else { Some($id) };
                }
            }};
        }
        fold!("beauty-background", |ui| self.background(ui, ask));
        let s = &mut self.style;
        let slider = |ui: &mut egui::Ui, id: &str, v: &mut f32, max: f32, decimals: usize| {
            ui.label(t(id));
            ui.add(egui::Slider::new(v, 0.0..=max).max_decimals(decimals))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.end_row();
        };
        fold!("beauty-section-shape", |ui| {
            egui::Grid::new("beauty shape").num_columns(2).show(ui, |ui| {
                slider(ui, "beauty-padding", &mut s.padding, 400.0, 0);
                slider(ui, "beauty-radius", &mut s.radius, 80.0, 0);
                ui.label(t("beauty-aspect"));
                egui::ComboBox::from_id_salt("beauty aspect")
                    .selected_text(aspect_name(s.aspect))
                    .show_ui(ui, |ui| {
                        for a in Aspect::ALL {
                            ui.selectable_value(&mut s.aspect, *a, aspect_name(*a))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();
                ui.label(t("beauty-frame"));
                egui::ComboBox::from_id_salt("beauty frame")
                    .selected_text(frame_name(s.frame))
                    .show_ui(ui, |ui| {
                        for f in [WindowFrame::None, WindowFrame::Light, WindowFrame::Dark] {
                            ui.selectable_value(&mut s.frame, f, frame_name(f))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    })
                    .response
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.end_row();
            });
        });
        fold!("beauty-shadow", |ui| {
            egui::Grid::new("beauty shadow").num_columns(2).show(ui, |ui| {
                slider(ui, "beauty-shadow-size", &mut s.shadow, 150.0, 0);
                slider(ui, "beauty-shadow-offset", &mut s.shadow_offset, 80.0, 0);
                slider(ui, "beauty-shadow-opacity", &mut s.shadow_opacity, 1.0, 2);
            });
        });
        fold!("beauty-border", |ui| {
            egui::Grid::new("beauty border").num_columns(2).show(ui, |ui| {
                slider(ui, "beauty-border-width", &mut s.border, 20.0, 0);
                ui.label(t("beauty-border-color"));
                let mut rgb = [s.border_color[0], s.border_color[1], s.border_color[2]];
                if crate::ui::color::edit_button(ui, &mut rgb).changed() {
                    s.border_color = [rgb[0], rgb[1], rgb[2], s.border_color[3].max(160)];
                }
                ui.end_row();
            });
        });
        fold!("beauty-presets", |ui| self.presets_ui(ui, ask));
    }

    fn background(&mut self, ui: &mut egui::Ui, ask: &mut Option<Ask>) {
        let kinds = [
            ("beauty-bg-none", Background::None),
            ("beauty-bg-solid", Background::Solid { color: [30, 30, 36] }),
            (
                "beauty-bg-gradient",
                Background::Gradient {
                    from: [124, 77, 255],
                    to: [0, 176, 255],
                    angle: 45.0,
                },
            ),
            ("beauty-bg-wallpaper", Background::Wallpaper { blur: 30.0 }),
            (
                "beauty-bg-image",
                Background::Image {
                    path: String::new(),
                    blur: 0.0,
                },
            ),
        ];
        let current = std::mem::discriminant(&self.style.background);
        let name = kinds
            .iter()
            .find(|(_, b)| std::mem::discriminant(b) == current)
            .map(|(id, _)| t(id))
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(t("beauty-background"));
            egui::ComboBox::from_id_salt("beauty bg")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (id, b) in &kinds {
                        if ui
                            .selectable_label(std::mem::discriminant(b) == current, t(id))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                            && std::mem::discriminant(b) != current
                        {
                            if matches!(b, Background::Image { .. }) {
                                *ask = Some(Ask::ChooseImage);
                            } else {
                                self.style.background = b.clone();
                            }
                        }
                    }
                })
                .response
                .on_hover_cursor(egui::CursorIcon::PointingHand);
        });
        match &mut self.style.background {
            Background::None => {}
            Background::Solid { color } => {
                ui.horizontal(|ui| {
                    ui.label(t("beauty-color"));
                    crate::ui::color::edit_button(ui, color);
                });
            }
            Background::Gradient { from, to, angle } => {
                ui.horizontal(|ui| {
                    ui.label(t("beauty-colors"));
                    crate::ui::color::edit_button(ui, from);
                    crate::ui::color::edit_button(ui, to);
                });
                ui.add(
                    egui::Slider::new(angle, 0.0..=360.0)
                        .suffix("°")
                        .max_decimals(0)
                        .text(t("beauty-angle")),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            Background::Wallpaper { blur } => {
                ui.add(
                    egui::Slider::new(blur, 0.0..=120.0)
                        .max_decimals(0)
                        .text(t("beauty-blur")),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
                if snapix_win::paths::wallpaper().is_none() {
                    ui.label(egui::RichText::new(t("beauty-no-wallpaper")).small().weak());
                }
            }
            Background::Image { path, blur } => {
                ui.label(
                    egui::RichText::new(
                        std::path::Path::new(path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                    .small(),
                );
                if ui.button(t("beauty-choose-image")).clicked() {
                    *ask = Some(Ask::ChooseImage);
                }
                ui.add(
                    egui::Slider::new(blur, 0.0..=120.0)
                        .max_decimals(0)
                        .text(t("beauty-blur")),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        }
    }

    fn presets_ui(&mut self, ui: &mut egui::Ui, ask: &mut Option<Ask>) {
        let mut remove = None;
        for (i, p) in self.presets.iter().enumerate() {
            ui.horizontal(|ui| {
                if self.deleting == Some(i) {
                    // the bin asks first: a misclick doesn't lose a preset
                    ui.label(crate::i18n::tf("beauty-preset-delete-ask", &[("name", &p.name)]));
                    if ui.button(t("beauty-preset-delete-yes")).clicked() {
                        remove = Some(i);
                    }
                    if ui.button(t("beauty-preset-delete-no")).clicked() {
                        self.deleting = None;
                    }
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::ui::icons::button(ui, crate::ui::icons::Icon::Trash, false, t("beauty-preset-delete"))
                    .clicked()
                {
                    self.deleting = Some(i);
                }
                if ui.add_sized([ui.available_width(), ui.spacing().interact_size.y], egui::Button::new(&p.name))
                    .on_hover_text(t("beauty-preset-apply")).clicked() {
                    self.style = p.style.clone();
                }
                });
            });
        }
        if let Some(i) = remove {
            self.presets.remove(i);
            self.deleting = None;
            self.presets_changed = true;
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.preset_name)
                    .hint_text(t("beauty-preset-name"))
                    .desired_width((ui.available_width() - 110.0).max(80.0))
                    .char_limit(12),
            );
            let name = self.preset_name.trim().to_string();
            if ui
                .add_enabled(!name.is_empty() && (self.presets.len() < 10 || self.presets.iter().any(|p| p.name == name)), egui::Button::new(t("beauty-preset-save")))
                .clicked()
            {
                let mut saved = self.saved();
                saved.save_preset(&name, &self.style);
                self.presets = saved.presets;
                self.preset_name.clear();
                self.presets_changed = true;
            }
        });
        // presets as a file: kept, moved to another PC, shared
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.presets.is_empty(), egui::Button::new(t("beauty-presets-export")))
                .on_hover_text(t("beauty-presets-export-tip"))
                .clicked()
            {
                *ask = Some(Ask::ExportPresets(snapix_core::beautify::presets_to_json(
                    &self.presets,
                )));
            }
            if ui
                .button(t("beauty-presets-import"))
                .on_hover_text(t("beauty-presets-import-tip"))
                .clicked()
            {
                *ask = Some(Ask::ImportPresets);
            }
        });
    }

    /// Auto-style from the flattened document; the frame and proportions chosen are kept.
    pub fn auto(&mut self, flat: &snapix_core::export::Flat) {
        let keep = (self.style.frame, self.style.aspect);
        self.style = snapix_core::beautify::auto(&snapix_core::pixels::rgba8(flat.pixels.clone()), flat.w, flat.h);
        (self.style.frame, self.style.aspect) = keep;
    }

    /// The preview texture belongs to a lost GPU's egui context.
    pub fn drop_preview(&mut self) {
        self.preview = None;
        self.geom = None;
    }

    /// Set an Image background from a chosen file.
    pub fn set_image(&mut self, path: &std::path::Path) {
        let blur = match self.style.background {
            Background::Image { blur, .. } => blur,
            _ => 0.0,
        };
        self.style.background = Background::Image {
            path: path.to_string_lossy().into_owned(),
            blur,
        };
        self.picture = None;
    }
}

fn aspect_name(a: Aspect) -> String {
    t(match a {
        Aspect::Free => "beauty-aspect-free",
        Aspect::Wide => "beauty-aspect-wide",
        Aspect::Classic => "beauty-aspect-classic",
        Aspect::Square => "beauty-aspect-square",
        Aspect::Portrait => "beauty-aspect-portrait",
        Aspect::Banner => "beauty-aspect-banner",
    })
}

fn frame_name(f: WindowFrame) -> String {
    t(match f {
        WindowFrame::None => "beauty-frame-none",
        WindowFrame::Light => "beauty-frame-light",
        WindowFrame::Dark => "beauty-frame-dark",
    })
}
