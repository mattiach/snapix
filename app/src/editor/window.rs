//! The editor window. On screen:
//! 1. the image: the source with adjustments and redaction patches (`DocSource`, the same pixels
//!    the export uses), a GPU texture drawn as a mesh so crop and orientation are exact;
//! 2. the shapes: rasterised by tiny-skia at screen resolution with the export's own paths
//!    (`draw_shapes_banded`), clipped to the crop;
//! 3. the editor UI (toolbar, Inspector, handles).
//!
//! Input goes to `Markup` in image coordinates; Copy/Export/Close are returned to the app.

use super::textedit::Cmd;
use super::{Affine, Hover, Markup, Mods, Out, Resize, Tool, View, key_sequence};
use crate::gpu::{Gpu, Painter, SURFACE_FORMAT};
use egui::{Color32, Pos2, Rect as ERect, pos2};
use snapix_core::edit::render::{base_pixmap, same};
use snapix_core::edit::tiny_skia::{Pixmap, Transform};
use snapix_core::edit::*;
use snapix_core::export::{DocSource, Flat, flatten};
use snapix_core::pixels::Pixels;
use std::collections::BTreeMap;
use std::sync::Arc;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

/// What the app must do for an editor.
pub enum Request {
    Copy(Flat),
    Export(Flat),
    InsertImage,
    /// An image file for the Beautify background.
    ChooseBackground,
    /// Save the Beautify presets (this JSON) to a file the user chooses.
    ExportPresets(String),
    /// Read Beautify presets from a file the user chooses.
    ImportPresets,
    /// OCR of the document (without Beautify), text to the clipboard.
    CopyText(Flat),
    /// The window's close button: the app closes the editor, or asks first (`ask_close`).
    Close,
    /// "Close without saving" in the editor's own confirmation.
    Discard,
    /// File > Capture: a new capture.
    Capture,
    /// The Settings menu command.
    Settings,
}

/// Every action of the menu bar (`menu::EditorMenu`), handled by `Editor::menu` (the menu's test
/// checks the bar against it).
#[cfg(test)]
pub const MENU_ACTIONS: &[&str] = &[
    "capture",
    "copy",
    "copy-text",
    "export",
    "insert-image",
    "close",
    "undo",
    "redo",
    "select-all",
    "delete",
    "mode-edit",
    "mode-beauty",
    "fit",
    "original-size",
    "rotate-left",
    "rotate-right",
    "flip-h",
    "flip-v",
    "settings",
];

struct ImageTex {
    _texture: wgpu::Texture,
    linear: egui::TextureId,
    nearest: egui::TextureId,
    /// The adjustments and patches it shows.
    key: (Adjustments, Vec<usize>),
}

pub struct Editor {
    pub markup: Markup,
    pub beauty: super::beauty::Beauty,
    pub source: DocSource,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    egui: egui_winit::State,
    painter: Option<Painter>,
    image: Option<ImageTex>,
    shapes: Option<(Vec<(egui::TextureHandle, [u32; 4])>, ShapesKey)>,
    view: View,
    cursor: Option<(f32, f32)>,
    mods: ModifiersState,
    panning: Option<(f32, f32)>,
    /// The pointer's shape over the image (what a press there would do), shown through egui's
    /// output so egui-winit always knows the cursor it last set.
    canvas_cursor: egui::CursorIcon,
    /// Pressed on the toolbar during the last paint.
    pending_request: Option<Request>,
    /// "Close without saving?" is shown (in the window: a Windows message box ran its own modal
    /// loop and could freeze the editor behind it).
    confirm_close: bool,
    menu: super::menu::EditorMenu,
}

#[derive(PartialEq)]
struct ShapesKey {
    doc: usize,
    pending: Option<Shape>,
    t: [f32; 6],
    vp: (u32, u32),
    /// Where the texture goes (x, y, w, h, physical px): the image's rectangle on screen, cut to
    /// the window. Shapes are clipped to it anyway: rasterising (and uploading) only that is exact,
    /// and much less than the whole window for a small capture.
    at: [u32; 4],
}

/// Straight RGBA8 (BGRA from the capture converted).
pub fn rgba_from_bgra(f: &snapix_core::desktop::Frame) -> Vec<u8> {
    let mut v = f.bgra.clone();
    for p in v.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    v
}

impl Editor {
    /// A window for a capture, sized to show it whole (at most 85 % of the monitor at `near`).
    pub fn open(
        el: &ActiveEventLoop,
        gpu: &Gpu,
        source: DocSource,
        near: (i32, i32),
        saved: &snapix_core::beautify::Saved,
    ) -> Result<Editor, String> {
        let monitor = el.available_monitors().find(|m| {
            let (p, s) = (m.position(), m.size());
            near.0 >= p.x && near.1 >= p.y && near.0 < p.x + s.width as i32 && near.1 < p.y + s.height as i32
        });
        let (mpos, msize) = monitor
            .as_ref()
            .map(|m| (m.position(), m.size()))
            .unwrap_or((PhysicalPosition::new(0, 0), PhysicalSize::new(1920, 1080)));
        let scale = monitor.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
        // room for the toolbar above the image
        let chrome = (180.0 * scale) as u32;
        let w = (source.w + chrome).clamp((900.0 * scale) as u32, msize.width * 85 / 100);
        let h = (source.h + chrome).clamp((600.0 * scale) as u32, msize.height * 85 / 100);
        let attrs = Window::default_attributes()
            .with_title("Snapix")
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(w, h))
            // never so small that the toolbar and the canvas stop being usable
            .with_min_inner_size(winit::dpi::LogicalSize::new(960.0, 640.0))
            .with_position(PhysicalPosition::new(
                mpos.x + (msize.width as i32 - w as i32) / 2,
                mpos.y + (msize.height as i32 - h as i32) / 2,
            ));
        let window = Arc::new(el.create_window(attrs).map_err(|e| format!("editor window: {e}"))?);
        // the menu bar first: it takes its height from the client area measured below
        let menu = super::menu::EditorMenu::build(u64::from(window.id()));
        if let Some(h) = hwnd_of(&window) {
            menu.attach(h);
        }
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
        let markup = Markup::new(source.w, source.h, BTreeMap::new(), Tool::Select);
        let mut e = Editor {
            markup,
            beauty: super::beauty::Beauty::new(saved),
            source,
            window,
            surface,
            config,
            egui,
            painter: Some(painter),
            image: None,
            shapes: None,
            view: View::new((size.width, size.height)),
            cursor: None,
            mods: ModifiersState::empty(),
            panning: None,
            canvas_cursor: egui::CursorIcon::Default,
            pending_request: None,
            confirm_close: false,
            menu,
        };
        e.paint(gpu);
        e.window.set_visible(true);
        e.window.focus_window();
        Ok(e)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn hwnd(&self) -> Option<isize> {
        hwnd_of(&self.window)
    }

    /// The language changed: the menu bar's texts again (egui's are read at every frame).
    pub fn relabel_menu(&self) {
        self.menu.relabel();
        self.window.request_redraw();
    }

    /// A menu bar command (`menu::MENU_ACTIONS`): what its shortcut or button does.
    pub fn menu(&mut self, action: &str) -> Option<Request> {
        let r = match action {
            "capture" => Some(Request::Capture),
            "settings" => Some(Request::Settings),
            "close" => Some(Request::Close),
            "copy" => self.shortcut("Ctrl+C"),
            "copy-text" => self.shortcut("Ctrl+Shift+C"),
            "export" => self.shortcut("Ctrl+S"),
            "undo" => self.shortcut("Ctrl+Z"),
            "redo" => self.shortcut("Ctrl+Y"),
            "select-all" => self.shortcut("Ctrl+A"),
            "delete" => self.shortcut("Del"),
            "fit" => self.shortcut("Ctrl+0"),
            "original-size" => self.shortcut("Ctrl+1"),
            "mode-edit" => {
                self.beauty.shown = false;
                None
            }
            "mode-beauty" => {
                super::ui::enter_beauty(&mut self.markup, &mut self.beauty.shown);
                None
            }
            // the toolbar's buttons: insert-image, rotate-left, rotate-right, flip-h, flip-v
            name => {
                let o = self.markup.button(name);
                self.out(o)
            }
        };
        self.window.request_redraw();
        r
    }

    /// A key sequence ("Ctrl+S", "Del"…) outside text editing: the view's own, then Markup's.
    fn shortcut(&mut self, seq: &str) -> Option<Request> {
        match seq {
            "Ctrl+0" => self.view.fitted = true,
            "Ctrl+1" => {
                let at = (self.view.vp.0 as f32 / 2.0, self.view.vp.1 as f32 / 2.0);
                let f = 1.0 / self.view.scale;
                self.view.zoom_at(f, at);
            }
            _ => {
                let undo = ["Ctrl+Z".to_string()];
                let redo = ["Ctrl+Y".to_string(), "Ctrl+Shift+Z".to_string()];
                let o = self.markup.key(seq, &undo, &redo);
                return self.out(o);
            }
        }
        None
    }
}

fn hwnd_of(window: &Window) -> Option<isize> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

impl Editor {
    /// Changes not copied or saved yet.
    pub fn unsaved(&self) -> bool {
        self.markup.history.can_undo() && !self.markup.history.exported_current()
    }

    /// Ask "close without saving?" in the window (the app calls it when there are changes).
    pub fn ask_close(&mut self) {
        self.confirm_close = true;
        self.window.focus_window();
        self.window.request_redraw();
    }

    /// The current state was copied or saved.
    pub fn mark_exported(&mut self) {
        self.markup.history.mark_exported();
    }

    /// What Copy and Save write: the document, styled when Beautify is on.
    pub fn flat(&mut self) -> Flat {
        let flat = flatten(self.markup.doc(), &self.source);
        if self.beauty.enabled {
            match self.beauty.apply(&flat) {
                Some(styled) => return styled,
                None => log::warn!("beautify failed; the plain image is used"),
            }
        }
        flat
    }

    /// The part of the image shown: the crop (none while cropping).
    fn region(&self) -> (f32, f32, f32, f32) {
        let d = self.markup.doc();
        match self.markup.view_region() {
            Some(r) => (r.x as f32, r.y as f32, r.w as f32, r.h as f32),
            None => (0.0, 0.0, d.image_size.w as f32, d.image_size.h as f32),
        }
    }

    /// Height of the toolbar's strip (physical px), which the fitted image leaves clear; less in a
    /// short window.
    fn top(&self) -> f32 {
        let strip = crate::style::PANEL_TOP * self.window.scale_factor() as f32;
        strip.min(self.view.vp.1 as f32 * 0.25).round()
    }

    /// The viewport of the Beautify preview: below the toolbar.
    fn preview_vp(&self) -> (u32, u32) {
        (self.view.vp.0, self.view.vp.1.saturating_sub(self.top() as u32).max(1))
    }

    fn transform(&mut self) -> Affine {
        let (o, r) = (self.markup.doc().orient, self.region());
        if self.view.fitted {
            self.view.top = self.top();
            self.view.fit(o, r);
        }
        self.view.screen_from_image(o, r)
    }

    /// Image → screen in use, and its scale. In Beautify: on the preview's content, so the
    /// document is edited where it appears in the styled image.
    fn view_now(&mut self) -> (Affine, f32) {
        if self.beauty.shown
            && let Some(g) = self.beauty.geom
        {
            let d = self.markup.doc();
            let r = d.region();
            let region = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            let (mut t, scale) = super::view_on_preview(self.preview_vp(), g.size, g.content, d.orient, region);
            t.m[5] += self.top();
            return (t, scale);
        }
        (self.transform(), self.view.scale)
    }

    /// A gesture is in progress (drawing, dragging, typing): in Beautify the live document is
    /// drawn over the held preview until it ends.
    fn gesture(&self) -> bool {
        self.markup.dragging() || self.markup.editing.is_some()
    }

    pub fn event(&mut self, gpu: &Gpu, event: &WindowEvent) -> Option<Request> {
        let resp = self.egui.on_window_event(&self.window, event);
        // egui-winit answers `repaint` to RedrawRequested too: never redraw because of a redraw
        if resp.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            self.window.request_redraw();
        }
        // the confirmation is open: input is egui's (its buttons), never the document's
        if self.confirm_close
            && matches!(
                event,
                WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }
            )
        {
            self.window.request_redraw();
            return None;
        }
        let egui_kb = self.egui.egui_ctx().egui_wants_keyboard_input();
        let (t, scale) = self.view_now();
        let inv = t.inverse();
        let to_image = |p: (f32, f32)| {
            let (x, y) = inv.apply(p.0, p.1);
            PointF { x, y }
        };
        let mods = Mods {
            shift: self.mods.shift_key(),
            alt: self.mods.alt_key(),
        };
        let mut req = None;
        match event {
            WindowEvent::RedrawRequested => self.paint(gpu),
            WindowEvent::Resized(s) => {
                self.config.width = s.width.max(1);
                self.config.height = s.height.max(1);
                self.surface.configure(&gpu.device, &self.config);
                self.view.vp = (self.config.width, self.config.height);
                self.window.request_redraw();
            }
            WindowEvent::CloseRequested => req = Some(Request::Close),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = (position.x as f32, position.y as f32);
                self.cursor = Some(p);
                if let Some(last) = self.panning {
                    self.view.pan_by(p.0 - last.0, p.1 - last.1);
                    self.panning = Some(p);
                } else if self.markup.dragging() {
                    self.markup.motion(to_image(p), scale, mods);
                } else if !self.egui.egui_ctx().is_pointer_over_egui() {
                    use egui::CursorIcon as C;
                    self.canvas_cursor = match self.markup.hover(to_image(p), p, &t, scale) {
                        Hover::Resize(Resize::Ew) => C::ResizeHorizontal,
                        Hover::Resize(Resize::Ns) => C::ResizeVertical,
                        Hover::Resize(Resize::Nwse) => C::ResizeNwSe,
                        Hover::Resize(Resize::Nesw) => C::ResizeNeSw,
                        Hover::Handle(_) | Hover::Create => C::Crosshair,
                        Hover::Move => C::Move,
                        Hover::Type => C::Text,
                        Hover::None => C::Default,
                    };
                }
                self.window.request_redraw();
            }
            // Beautify: the preview always fits the window (no zoom, no pan); the rest is editing
            WindowEvent::MouseWheel { .. } if self.beauty.shown => {}
            WindowEvent::MouseInput {
                button: MouseButton::Middle,
                ..
            } if self.beauty.shown => {}
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) if !resp.consumed => {
                    if let Some(p) = self.cursor {
                        self.markup.press(to_image(p), p, &t, scale, mods);
                    }
                }
                (MouseButton::Left, ElementState::Released) => {
                    if let Some(p) = self.cursor {
                        self.markup.release(to_image(p));
                    }
                }
                (MouseButton::Middle, ElementState::Pressed) => self.panning = self.cursor,
                (MouseButton::Middle, ElementState::Released) => self.panning = None,
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } if !resp.consumed => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.0,
                };
                let at = self
                    .cursor
                    .unwrap_or((self.view.vp.0 as f32 / 2.0, self.view.vp.1 as f32 / 2.0));
                self.view.zoom_at(1.15f32.powf(lines), at);
                self.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event: k, .. }
                if k.state == ElementState::Pressed && self.markup.editing.is_some() =>
            {
                self.text_key(k);
                self.window.request_redraw();
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text)) if self.markup.editing.is_some() => {
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                if !text.is_empty() {
                    self.markup.text_cmd(Cmd::Insert(text), false);
                }
                self.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed && !egui_kb => {
                if let Some(seq) = key_sequence(k, self.mods) {
                    req = self.shortcut(&seq);
                }
                self.window.request_redraw();
            }
            _ => {}
        }
        req
    }

    fn out(&mut self, o: Out) -> Option<Request> {
        match o {
            // the last Esc in Beautify goes back to the Edit view, as before editing there
            Out::Exit if self.beauty.shown => {
                self.beauty.shown = false;
                None
            }
            Out::Exit => Some(Request::Close),
            Out::Copy => Some(Request::Copy(self.flat())),
            Out::CopyText => Some(Request::CopyText(flatten(self.markup.doc(), &self.source))),
            Out::Export => Some(Request::Export(self.flat())),
            Out::InsertImage => Some(Request::InsertImage),
            Out::Handled | Out::Pass => None,
        }
    }

    /// Typing into the edited text box: every key goes there.
    fn text_key(&mut self, event: &winit::event::KeyEvent) {
        let (ctrl, shift) = (self.mods.control_key(), self.mods.shift_key());
        let m = &mut self.markup;
        let cmd = match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                m.commit_text();
                None
            }
            Key::Named(NamedKey::Backspace) => Some(Cmd::Backspace),
            Key::Named(NamedKey::Delete) => Some(Cmd::Delete),
            Key::Named(NamedKey::ArrowLeft) => Some(Cmd::Left),
            Key::Named(NamedKey::ArrowRight) => Some(Cmd::Right),
            Key::Named(NamedKey::ArrowUp) => Some(Cmd::Up),
            Key::Named(NamedKey::ArrowDown) => Some(Cmd::Down),
            Key::Named(NamedKey::Home) => Some(Cmd::Home),
            Key::Named(NamedKey::End) => Some(Cmd::End),
            // Ctrl+Enter: done typing and confirmed
            Key::Named(NamedKey::Enter) if ctrl => {
                m.confirm();
                None
            }
            Key::Named(NamedKey::Enter) => Some(Cmd::Insert("\n".into())),
            Key::Named(NamedKey::Tab) => None,
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "a" => Some(Cmd::SelectAll),
                "v" => snapix_win::clipboard::text().map(|t| Cmd::Insert(t.replace("\r\n", "\n").replace('\r', "\n"))),
                "c" | "x" => {
                    if let Some(t) = m.selected_text()
                        && let Err(e) = snapix_win::clipboard::set_text(&t)
                    {
                        log::warn!("copy text: {e}");
                    }
                    c.eq_ignore_ascii_case("x").then_some(Cmd::Delete)
                }
                _ => None,
            },
            _ => event
                .text
                .as_ref()
                .map(|t| t.chars().filter(|c| !c.is_control()).collect::<String>())
                .filter(|t| !t.is_empty())
                .map(Cmd::Insert),
        };
        if let Some(c) = cmd {
            m.text_cmd(c, shift);
        }
    }

    /// The image texture shows the document's adjustments and redactions (re-uploaded when they
    /// change; the patches are cached by the source, as for the export).
    fn sync_image(&mut self, gpu: &Gpu, painter: &mut Painter) {
        let doc = self.markup.doc().clone();
        let patches = self.source.patches(&doc);
        let key = (
            doc.adjust,
            patches.iter().map(|p| Arc::as_ptr(p) as usize).collect::<Vec<_>>(),
        );
        if self.image.as_ref().is_some_and(|i| i.key == key) {
            return;
        }
        let base = self.source.base(&doc.adjust);
        let mut rgba = snapix_core::pixels::rgba8((*base).clone());
        let full = RectU {
            x: 0,
            y: 0,
            w: self.source.w,
            h: self.source.h,
        };
        snapix_core::edit::redact::paste(&mut rgba, full, &patches, |p| match p {
            Pixels::Rgba8(v) => Some(v.as_slice()),
            Pixels::Rgba16(_) => None,
        });
        let size = wgpu::Extent3d {
            width: self.source.w,
            height: self.source.h,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("editor image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // non-sRGB: egui-wgpu passes native texture values straight through
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.source.w * 4),
                rows_per_image: Some(self.source.h),
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        if let Some(old) = self.image.take() {
            painter.renderer.free_texture(&old.linear);
            painter.renderer.free_texture(&old.nearest);
        }
        let linear = painter
            .renderer
            .register_native_texture(&gpu.device, &view, wgpu::FilterMode::Linear);
        let nearest = painter
            .renderer
            .register_native_texture(&gpu.device, &view, wgpu::FilterMode::Nearest);
        self.image = Some(ImageTex {
            _texture: texture,
            linear,
            nearest,
            key,
        });
    }

    /// Shapes at screen resolution, re-rasterised when the document, the shape being drawn, the
    /// view or the window size change.
    fn sync_shapes(&mut self, ctx: &egui::Context, t: &Affine, scale: f32) {
        let doc = self.markup.doc().clone();
        let (vw, vh) = self.view.vp;
        let (rx, ry, rw, rh) = self.region();
        let pts = [(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)].map(|(x, y)| t.apply(x, y));
        let lim = |v: f32, max: u32| v.clamp(0.0, max as f32);
        let x0 = lim(pts.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor(), vw);
        let y0 = lim(pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor(), vh);
        let x1 = lim(pts.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil(), vw);
        let y1 = lim(pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil(), vh);
        let at = [
            x0 as u32,
            y0 as u32,
            ((x1 - x0) as u32).max(1),
            ((y1 - y0) as u32).max(1),
        ];
        let key = ShapesKey {
            doc: Arc::as_ptr(&doc) as usize,
            pending: self.markup.pending.clone(),
            t: t.m,
            vp: self.view.vp,
            at,
        };
        if self.shapes.as_ref().is_some_and(|(_, k)| *k == key) {
            return;
        }
        let mut shapes = doc.shapes.clone();
        if let Some(p) = &self.markup.pending {
            shapes.push(Arc::new(p.clone()));
        }
        let [a, b, c, d, e, f] = t.m;
        let ts = Transform::from_row(a, d, b, e, c - at[0] as f32, f - at[1] as f32);
        // loupes magnify the image under them, redactions included (as in the export)
        let px = self.source.base(&doc.adjust);
        let patches = self.source.patches(&doc);
        let w = self.source.w;
        let base = |r: RectU| -> Option<Pixmap> { base_pixmap((&*px).into(), w, r, &patches) };
        let (aw, ah) = (at[2], at[3]);
        let Some(pm) = snapix_core::edit::render::draw_shapes_banded(aw, ah, &shapes, ts, scale, &same, &base) else {
            return;
        };
        // egui's texture limit can be smaller than the viewport (including on high-DPI screens).
        // Split the raster into independently uploaded tiles, keeping their screen coordinates.
        let limit = ctx.input(|i| i.max_texture_side).clamp(1, u32::MAX as usize) as u32;
        let mut tiles = Vec::new();
        for y in (0..ah).step_by(limit as usize) {
            for x in (0..aw).step_by(limit as usize) {
                let (w, h) = (limit.min(aw - x), limit.min(ah - y));
                let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
                for row in y..y + h {
                    let start = (row as usize * aw as usize + x as usize) * 4;
                    pixels.extend_from_slice(&pm.data()[start..start + w as usize * 4]);
                }
                let img = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &pixels);
                let handle = ctx.load_texture("shapes tile", img, egui::TextureOptions::NEAREST);
                tiles.push((handle, [at[0] + x, at[1] + y, w, h]));
            }
        }
        self.shapes = Some((tiles, key));
    }

    fn paint(&mut self, gpu: &Gpu) {
        let h = &self.markup.history;
        self.menu.update(h.can_undo(), h.can_redo());
        let Some(mut painter) = self.painter.take() else { return };
        self.sync_image(gpu, &mut painter);
        let ctx = painter.ctx.clone();
        // Beautify view: the styled preview (its geometry is the editing view, so it comes first);
        // held during a gesture, the live document drawn over it meanwhile
        let hold = self.gesture();
        let (preview_vp, top) = (self.preview_vp(), self.top());
        let preview = if self.beauty.shown {
            let doc = self.markup.doc().clone();
            let src = &self.source;
            self.beauty.preview(
                &ctx,
                Arc::as_ptr(&doc) as usize,
                || flatten(&doc, src),
                preview_vp,
                hold,
            )
        } else {
            None
        };
        let (t, scale) = self.view_now();
        self.sync_shapes(&ctx, &t, scale);
        // the document itself: outside Beautify, or over the held preview during a gesture
        let show_doc = preview.is_none() || hold;
        let ppp = self.window.scale_factor() as f32;
        let region = self.region();
        let (rx, ry, rw, rh) = region;
        let to_pt = |x: f32, y: f32| {
            let (sx, sy) = t.apply(x, y);
            pos2(sx / ppp, sy / ppp)
        };
        // the region's corners on screen, and their texture coordinates
        let (iw, ih) = (self.source.w as f32, self.source.h as f32);
        let corners = [(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)];
        let tex = self
            .image
            .as_ref()
            .map(|i| if self.view.scale >= 2.0 { i.nearest } else { i.linear });
        let shapes: Vec<_> = self
            .shapes
            .as_ref()
            .into_iter()
            .flat_map(|(tiles, _)| tiles.iter())
            .map(|(handle, at)| {
                let [x, y, w, h] = at.map(|v| v as f32 / ppp);
                (handle.id(), ERect::from_min_size(pos2(x, y), egui::vec2(w, h)))
            })
            .collect();
        let raw = self.egui.take_egui_input(&self.window);
        let mut out = None;
        let mut ask = None;
        let markup = &mut self.markup;
        let beauty = &mut self.beauty;
        let confirming = &mut self.confirm_close;
        let mut discard = false;
        let full_out = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            let full = ctx.content_rect();
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(full, 0.0, Color32::from_rgb(24, 24, 28));
            let pts: Vec<Pos2> = corners.iter().map(|&(x, y)| to_pt(x, y)).collect();
            let clip = ERect::from_points(&pts);
            if let Some((ptex, size)) = preview {
                // centred, one texel per physical pixel
                let sz = egui::vec2(size[0] as f32 / ppp, size[1] as f32 / ppp);
                let r = ERect::from_center_size(full.center() + egui::vec2(0.0, top / 2.0 / ppp), sz);
                p.image(
                    ptex,
                    r,
                    ERect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            if let Some(tex) = tex.filter(|_| show_doc) {
                let mut mesh = egui::Mesh::with_texture(tex);
                for (q, &(x, y)) in pts.iter().zip(&corners) {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: *q,
                        uv: pos2(x / iw, y / ih),
                        color: Color32::WHITE,
                    });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                p.add(egui::Shape::mesh(mesh));
            }
            for (s, at) in shapes.iter().copied().filter(|_| show_doc) {
                p.with_clip_rect(clip).image(
                    s,
                    at,
                    ERect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            out = super::ui::show(&ctx, markup, &t, ppp, scale, &mut beauty.shown);
            if beauty.shown {
                ask = beauty.panel(&ctx);
            }
            if *confirming {
                let frame = crate::style::dialog(&ctx.global_style());
                let modal = egui::Modal::new(egui::Id::unique("confirm close")).frame(frame);
                let r = modal.show(&ctx, |ui| {
                    ui.set_max_width(380.0);
                    ui.label(crate::style::strong(ui.ctx(), crate::i18n::t("editor-discard-title")).size(16.0));
                    ui.add(egui::Label::new(crate::i18n::t("editor-discard")).wrap());
                    ui.add_space(10.0);
                    // keeping the work is the default; losing it takes the plain button
                    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let keep = crate::style::primary(crate::i18n::t("editor-discard-cancel"));
                        if ui.add(keep).clicked() {
                            *confirming = false;
                        }
                        if ui.button(crate::i18n::t("editor-discard-close")).clicked() {
                            discard = true;
                        }
                    });
                });
                // Esc or a click outside: keep editing
                if r.should_close() {
                    *confirming = false;
                }
            }
        });
        if discard {
            self.confirm_close = false;
            self.pending_request = Some(Request::Discard);
        }
        match ask {
            Some(super::beauty::Ask::ChooseImage) => self.pending_request = Some(Request::ChooseBackground),
            Some(super::beauty::Ask::ExportPresets(json)) => self.pending_request = Some(Request::ExportPresets(json)),
            Some(super::beauty::Ask::ImportPresets) => self.pending_request = Some(Request::ImportPresets),
            Some(super::beauty::Ask::Auto) => {
                let f = flatten(self.markup.doc(), &self.source);
                self.beauty.auto(&f);
                self.window.request_redraw();
            }
            None => {}
        }
        if let Some(o) = out
            && let Some(r) = self.out(o)
        {
            self.pending_request = Some(r);
        }
        // over the image (or dragging there), the pointer's shape is the canvas's, unless an egui
        // control chose one or holds the pointer
        let mut platform = full_out.platform_output.clone();
        let e = self.egui.egui_ctx();
        let on_canvas = self.panning.is_some() || self.markup.dragging() || !e.is_pointer_over_egui();
        if platform.cursor_icon == egui::CursorIcon::Default && on_canvas && e.dragged_id().is_none() {
            platform.cursor_icon = if self.panning.is_some() {
                egui::CursorIcon::Grabbing
            } else {
                self.canvas_cursor
            };
        }
        self.egui.handle_platform_output(&self.window, platform);
        crate::gpu::present_egui(gpu, &self.surface, &self.config, &self.window, &mut painter, full_out);
        self.painter = Some(painter);
    }

    /// A request made by a toolbar button during the last paint.
    pub fn take_request(&mut self) -> Option<Request> {
        self.pending_request.take()
    }

    /// The GPU was lost: its objects are gone with it (the document and the edits stay).
    pub fn lose_gpu(&mut self) {
        self.image = None;
        self.shapes = None;
        self.painter = None;
        self.beauty.drop_preview();
    }

    /// A new GPU: surface, painter and egui state again; textures are remade at the next paint.
    pub fn rebind(&mut self, gpu: &Gpu) -> Result<(), String> {
        let surface = gpu
            .instance
            .create_surface(self.window.clone())
            .map_err(|e| format!("surface: {e}"))?;
        surface.configure(&gpu.device, &self.config);
        self.surface = surface;
        let painter = gpu.take_painter();
        self.egui = egui_winit::State::new(
            painter.ctx.clone(),
            egui::ViewportId::ROOT,
            &self.window,
            Some(self.window.scale_factor() as f32),
            None,
            None,
        );
        self.painter = Some(painter);
        self.window.request_redraw();
        Ok(())
    }

    /// Close: free the textures and give the painter back.
    pub fn close(mut self, gpu: &Gpu) {
        if let Some(mut p) = self.painter.take() {
            if let Some(i) = self.image.take() {
                p.renderer.free_texture(&i.linear);
                p.renderer.free_texture(&i.nearest);
            }
            gpu.give_back(p);
        }
        self.window.set_visible(false);
    }

    pub fn insert_image(&mut self, data: Arc<snapix_core::edit::picture::ImageData>) {
        self.markup.insert_image(data);
        self.window.request_redraw();
    }
}
