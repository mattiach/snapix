//! Snapix: tray app. Start-up: data folder and log, command line, single instance (a second start
//! forwards its command and exits), settings, GPU on a worker, then the winit event loop with the
//! hidden host window (shortcuts, forwarded commands, tray).

#![windows_subsystem = "windows"]

mod editor;
mod gpu;
mod hotkey_ui;
mod i18n;
mod logger;
mod overlay;
mod settings_ui;
mod style;
mod ui;
mod welcome;
mod worker;

use i18n::{t, tf};
use snapix_core::command::Command;
use snapix_core::export::{ExportFormat, ExportOptions};
use snapix_core::settings::{AfterCapture, Settings};
use snapix_win::host::{Host, HostEvent};
use snapix_win::tray::Tray;
use snapix_win::{hotkey, instance};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

const HOTKEY_CAPTURE: i32 = 1;
const HOTKEY_REPEAT: i32 = 2;
const MENU_QUIT: u32 = 1;
const MENU_CAPTURE: u32 = 2;
const MENU_SETTINGS: u32 = 3;
const MENU_REPEAT: u32 = 4;
/// "Capture in N s": item id = MENU_DELAY + N.
const MENU_DELAY: u32 = 100;
const DELAYS: [u32; 3] = [3, 5, 10];

/// Existing overlay windows remain valid when a display-change broadcast leaves monitor geometry
/// unchanged. Exclusive-fullscreen games can generate these broadcasts during mode transitions.
fn same_display_layout(a: &snapix_core::desktop::Desktop, b: &snapix_core::desktop::Desktop) -> bool {
    a.monitors.len() == b.monitors.len()
        && a.monitors.iter().all(|old| {
            b.monitors.iter().any(|new| {
                old.handle == new.handle && old.rect == new.rect && old.rotation == new.rotation
            })
        })
}

enum UserEvent {
    Host(HostEvent),
    Command(Command, &'static str),
    GpuReady,
    Shot(Result<Box<worker::Shot>, snapix_win::Error>),
    GpuLost,
    Copied(Result<(u32, u32), snapix_win::Error>),
    Saved(Result<PathBuf, String>),
    TextCopied(Result<usize, snapix_win::Error>),
    /// Run the window requests queued during a paint (`App::deferred`).
    RunDeferred,
    /// A menu bar item (its id: `editor::menu::id`).
    Menu(String),
}

/// A window's request that may open a modal window (confirmation, Save/Open dialogs): run from
/// `user_event`, never inside the paint that produced it (a modal window inside WM_PAINT may not
/// show and return at once: the editor's Done did nothing).
enum Deferred {
    Editor(WindowId, editor::window::Request),
    Settings(settings_ui::Out),
    Welcome(welcome::Out),
}

struct App {
    host: Host,
    tray: Option<Tray>,
    proxy: EventLoopProxy<UserEvent>,
    capture: Sender<worker::Request>,
    capture_cursor: bool,
    after_capture: AfterCapture,
    save_folder: Option<PathBuf>,
    jpeg_quality: u8,
    editors: Vec<editor::window::Editor>,
    /// The device was lost and is being made again.
    gpu_lost: bool,
    /// What is in effect (and in settings.toml).
    settings: Settings,
    settings_window: Option<settings_ui::SettingsWindow>,
    deferred: Vec<Deferred>,
    /// Beautify's last style and presets (`beautify.toml`).
    beauty: snapix_core::beautify::Saved,
    data_dir: Option<PathBuf>,
    /// A capture is being taken (worker) or shown (session): a new request is ignored meanwhile.
    busy: bool,
    /// Frozen before the GPU was ready: shown when it is.
    pending: Option<Box<worker::Shot>>,
    session: Option<overlay::Session>,
    /// The last selection and the monitors it was made on (in memory only).
    last_region: Option<(snapix_core::desktop::Rect, snapix_core::desktop::Desktop)>,
    /// The capture in progress repeats `last_region`.
    repeat: bool,
    /// First run: the welcome window is shown once the GPU is ready.
    welcome_pending: bool,
    welcome: Option<welcome::Welcome>,
    /// The capture shortcut couldn't be registered at start-up (PrintScreen owned by Windows).
    capture_taken: bool,
}

impl App {
    /// `repeat`: take the last region again instead of opening the overlay (when possible).
    fn request_capture(&mut self, delay: Duration, repeat: bool) {
        // a device lost while idle is found here, before a capture needs it
        gpu::check();
        if self.busy {
            log::info!("capture already in progress");
            return;
        }
        self.busy = true;
        self.repeat = repeat;
        let req = worker::Request {
            delay,
            requested: Instant::now(),
            cursor: self.capture_cursor,
        };
        if self.capture.send(req).is_err() {
            self.busy = false;
            log::error!("the capture thread is not running");
        }
    }

    /// The frozen frames are here: the last region again (repeat, same monitors), else the overlay.
    fn shot_ready(&mut self, el: &ActiveEventLoop, shot: Box<worker::Shot>) {
        if std::mem::take(&mut self.repeat) {
            match &self.last_region {
                Some((r, layout)) if shot.desktop.same_layout(layout) => {
                    let r = *r;
                    self.busy = false;
                    log::info!("repeat {r:?}");
                    let frame = shot.compose(r);
                    self.after_selection(el, frame, (r.x, r.y));
                    return;
                }
                Some(_) => log::info!("repeat: the monitors changed, the region is chosen again"),
                None => log::info!("repeat: no region yet, one is chosen"),
            }
        }
        self.show(el, shot);
    }

    /// Show the frozen capture, now if the GPU is ready.
    fn show(&mut self, el: &ActiveEventLoop, shot: Box<worker::Shot>) {
        let Some(gpu) = gpu::get() else {
            if let Some(e) = gpu::failed() {
                log::error!("no GPU, the capture cannot be shown: {e}");
                self.busy = false;
                self.notify("Snapix", &t("error-gpu"), true);
            } else {
                log::info!("capture waits for the GPU");
                self.pending = Some(shot);
            }
            return;
        };
        match overlay::Session::open(el, &gpu, shot) {
            Ok(s) => self.session = Some(s),
            Err(e) => {
                self.busy = false;
                log::error!("overlay: {e}");
                self.notify("Snapix", &t("error-other"), true);
            }
        }
    }

    fn copy(&self, frame: snapix_core::desktop::Frame, private: bool) {
        let proxy = self.proxy.clone();
        worker::copy(frame, private, move |res| {
            let _ = proxy.send_event(UserEvent::Copied(res));
        });
    }

    fn save(&self, flat: snapix_core::export::Flat, path: PathBuf) {
        let format = path
            .extension()
            .and_then(|e| ExportFormat::from_ext(&e.to_string_lossy()))
            .unwrap_or(ExportFormat::Png);
        let mut o = ExportOptions::new(format);
        o.jpeg_quality = self.jpeg_quality;
        let proxy = self.proxy.clone();
        worker::save(flat, path, o, move |r| {
            let _ = proxy.send_event(UserEvent::Saved(r));
        });
    }

    /// What follows a selection (`[capture] after`).
    fn after_selection(&mut self, el: &ActiveEventLoop, frame: snapix_core::desktop::Frame, at: (i32, i32)) {
        let a = self.after_capture;
        if a.copies() {
            // raw capture, nothing redacted yet: kept out of clipboard history and cloud sync
            self.copy(frame.clone(), true);
        }
        if a.saves() {
            match &self.save_folder {
                Some(dir) => {
                    let ext = self.settings.save_format.exts()[0];
                    self.save(worker::flat_of(&frame), snapix_win::paths::screenshot_path(dir, ext))
                }
                None => self.notify("Snapix", &t("error-no-folder"), true),
            }
        }
        if a.edits() {
            let Some(gpu) = gpu::get() else { return };
            let src = snapix_core::export::DocSource::rgba8(frame.w, frame.h, editor::window::rgba_from_bgra(&frame));
            match editor::window::Editor::open(el, &gpu, src, at, &self.beauty) {
                Ok(e) => self.editors.push(e),
                Err(e) => {
                    log::error!("editor: {e}");
                    self.notify("Snapix", &t("error-other"), true);
                }
            }
        }
    }

    fn defer(&mut self, d: Deferred) {
        self.deferred.push(d);
        let _ = self.proxy.send_event(UserEvent::RunDeferred);
    }

    fn run_deferred(&mut self, el: &ActiveEventLoop) {
        let Some(gpu) = gpu::get() else { return };
        for d in std::mem::take(&mut self.deferred) {
            match d {
                Deferred::Editor(id, r) => {
                    // the editor may have been closed by an earlier request
                    if let Some(i) = self.editors.iter().position(|e| e.id() == id) {
                        self.editor_request(el, i, r);
                    }
                }
                Deferred::Settings(settings_ui::Out::Close) => {
                    if let Some(w) = self.settings_window.take() {
                        w.close(&gpu);
                    }
                }
                Deferred::Settings(settings_ui::Out::Save { settings, autostart }) => {
                    let r = self.apply_settings(settings, autostart);
                    if let Some(w) = self.settings_window.as_mut() {
                        w.saved(r);
                    }
                }
                Deferred::Settings(settings_ui::Out::Recording(on))
                | Deferred::Welcome(welcome::Out::Recording(on)) => self.pause_shortcuts(on),
                Deferred::Welcome(welcome::Out::Done { capture, autostart }) => {
                    let Some(w) = self.welcome.take() else { continue };
                    w.close(&gpu);
                    let mut s = self.settings.clone();
                    s.capture_hotkey = capture;
                    log::info!("welcome: shortcut {capture:?}, start with Windows {autostart}");
                    if let Err(e) = self.apply_settings(s, autostart) {
                        self.notify("Snapix", &e, true);
                    }
                    // Windows 11 puts new tray icons in the overflow: say where Snapix is
                    self.notify(&t("tray-running-title"), &t("tray-running-body"), false);
                }
                Deferred::Settings(settings_ui::Out::ChooseFolder) => {
                    let mut d = rfd::FileDialog::new();
                    if let Some(h) = self.settings_window.as_ref().and_then(|w| w.hwnd()) {
                        d = d.set_parent(&HwndParent(h));
                    }
                    if let (Some(f), Some(w)) = (d.pick_folder(), self.settings_window.as_mut()) {
                        w.set_folder(&f);
                    }
                }
            }
        }
    }

    fn open_settings(&mut self, el: &ActiveEventLoop) {
        let Some(gpu) = gpu::get() else { return };
        if let Some(w) = &self.settings_window {
            w.focus();
            return;
        }
        let autostart = snapix_win::autostart::get(&snapix_win::autostart::value_name()).is_some();
        match settings_ui::SettingsWindow::open(el, &gpu, &self.settings, autostart) {
            Ok(w) => self.settings_window = Some(w),
            Err(e) => log::error!("settings: {e}"),
        }
    }

    /// While a shortcut is being recorded, ours are off (else pressing the current one would start
    /// a capture instead of being recorded); back on from the settings in effect.
    fn pause_shortcuts(&mut self, paused: bool) {
        if paused {
            hotkey::unregister(self.host.hwnd(), HOTKEY_CAPTURE);
            hotkey::unregister(self.host.hwnd(), HOTKEY_REPEAT);
            log::info!("shortcuts paused (recording)");
        } else {
            for (k, e) in register_shortcuts(self.host.hwnd(), &self.settings) {
                log::warn!("shortcut {k} after recording: {e}");
            }
        }
    }

    /// Put new settings in effect and write them. On a shortcut conflict nothing changes.
    fn apply_settings(&mut self, s: Settings, autostart: bool) -> Result<(), String> {
        if (&s.capture_hotkey, &s.repeat_hotkey) != (&self.settings.capture_hotkey, &self.settings.repeat_hotkey)
            && let Some((k, e)) = register_shortcuts(self.host.hwnd(), &s).into_iter().next()
        {
            // the old ones again: the user keeps working shortcuts
            let _ = register_shortcuts(self.host.hwnd(), &self.settings);
            log::warn!("new shortcut {k}: {e}");
            return Err(tf(e.message_id(), &[("shortcut", &k)]));
        }
        if s.launch_hotkey != self.settings.launch_hotkey && !snapix_win::paths::is_packaged() {
            apply_launch_link(s.launch_hotkey.as_ref()).map_err(|e| {
                log::warn!("launch link: {e}");
                t(e.message_id())
            })?;
        }
        if s.language != self.settings.language {
            log::info!("language {}", i18n::set_language(&s.language));
            // the open editors' menu bars follow at once
            for e in &self.editors {
                e.relabel_menu();
            }
        }
        if !snapix_win::paths::is_packaged() {
            let name = snapix_win::autostart::value_name();
            let cmd = std::env::current_exe()
                .ok()
                .map(|e| snapix_win::autostart::command_for(&e));
            if let Err(e) = snapix_win::autostart::set(&name, if autostart { cmd.as_deref() } else { None }) {
                log::warn!("start with Windows: {e}");
                return Err(t(e.message_id()));
            }
        }
        self.capture_cursor = s.capture_cursor;
        self.after_capture = s.after_capture;
        self.save_folder = save_folder_of(&s);
        self.jpeg_quality = s.jpeg_quality;
        self.settings = s;
        if let Some(dir) = &self.data_dir {
            let text = self.settings.to_toml();
            snapix_win::atomic::write_atomic(&dir.join("settings.toml"), text.as_bytes(), |b| b == text.as_bytes())
                .map_err(|e| t(e.message_id()))?;
        }
        log::info!("settings saved");
        Ok(())
    }

    fn save_beauty(&self) {
        let Some(dir) = &self.data_dir else { return };
        let text = self.beauty.to_toml();
        if let Err(e) =
            snapix_win::atomic::write_atomic(&dir.join("beautify.toml"), text.as_bytes(), |b| b == text.as_bytes())
        {
            log::warn!("beautify.toml: {e}");
        }
    }

    fn editor_request(&mut self, el: &ActiveEventLoop, i: usize, r: editor::window::Request) {
        use editor::window::Request;
        let Some(gpu) = gpu::get() else { return };
        match r {
            Request::Capture => self.command(el, Command::Capture, "menu"),
            Request::Settings => self.open_settings(el),
            Request::Copy(flat) => {
                // after editing: a normal copy (it may be what the user wants in Win+V)
                self.copy(worker::frame_of(&flat), false);
                self.editors[i].mark_exported();
            }
            Request::Export(flat) => {
                let mut d = rfd::FileDialog::new()
                    .set_title(t("editor-save-title"))
                    .set_file_name(format!("Snapix_{}.png", snapix_win::paths::timestamp()));
                for f in ExportFormat::ALL {
                    d = d.add_filter(f.name(), f.exts());
                }
                if let Some(dir) = &self.save_folder {
                    d = d.set_directory(dir);
                }
                if let Some(e) = self.editors[i].hwnd() {
                    d = d.set_parent(&HwndParent(e));
                }
                if let Some(mut path) = d.save_file() {
                    if path
                        .extension()
                        .and_then(|e| ExportFormat::from_ext(&e.to_string_lossy()))
                        .is_none()
                    {
                        path.set_extension("png");
                    }
                    self.save(flat, path);
                    self.editors[i].mark_exported();
                }
            }
            Request::InsertImage => {
                let mut d = rfd::FileDialog::new().add_filter(
                    t("editor-images"),
                    &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"],
                );
                if let Some(e) = self.editors[i].hwnd() {
                    d = d.set_parent(&HwndParent(e));
                }
                if let Some(path) = d.pick_file() {
                    match std::fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| snapix_core::edit::picture::ImageData::from_file(&b))
                    {
                        Ok(data) => self.editors[i].insert_image(data),
                        Err(e) => {
                            log::warn!("insert {}: {e}", path.display());
                            self.notify("Snapix", &t("error-insert-image"), true);
                        }
                    }
                }
            }
            Request::CopyText(flat) => {
                let proxy = self.proxy.clone();
                worker::copy_text(flat, move |r| {
                    let _ = proxy.send_event(UserEvent::TextCopied(r));
                });
            }
            Request::ChooseBackground => {
                let mut d = rfd::FileDialog::new().add_filter(
                    t("editor-images"),
                    &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"],
                );
                if let Some(e) = self.editors[i].hwnd() {
                    d = d.set_parent(&HwndParent(e));
                }
                if let Some(path) = d.pick_file() {
                    self.editors[i].beauty.set_image(&path);
                }
            }
            Request::ExportPresets(json) => {
                let mut d = rfd::FileDialog::new()
                    .set_title(t("beauty-presets-export"))
                    .add_filter(t("beauty-presets-file"), &["json"])
                    .set_file_name("Snapix presets.json");
                if let Some(e) = self.editors[i].hwnd() {
                    d = d.set_parent(&HwndParent(e));
                }
                if let Some(mut path) = d.save_file() {
                    if path.extension().is_none() {
                        path.set_extension("json");
                    }
                    let r = snapix_win::atomic::write_atomic(&path, json.as_bytes(), |b| b == json.as_bytes());
                    match r {
                        Ok(()) => {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            self.notify_done(&tf("beauty-presets-exported", &[("name", &name)]));
                        }
                        Err(e) => {
                            log::warn!("presets to {}: {e}", path.display());
                            self.notify("Snapix", &t(e.message_id()), true);
                        }
                    }
                }
            }
            Request::ImportPresets => {
                let mut d = rfd::FileDialog::new()
                    .set_title(t("beauty-presets-import"))
                    .add_filter(t("beauty-presets-file"), &["json"]);
                if let Some(e) = self.editors[i].hwnd() {
                    d = d.set_parent(&HwndParent(e));
                }
                if let Some(path) = d.pick_file() {
                    let r = std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|text| snapix_core::beautify::presets_from_json(&text));
                    match r {
                        Ok(list) => {
                            let n = self.editors[i].beauty.import(list);
                            self.notify_done(&tf("beauty-presets-imported", &[("count", &n.to_string())]));
                        }
                        Err(e) => {
                            log::warn!("presets from {}: {e}", path.display());
                            self.notify("Snapix", &t("beauty-presets-bad-file"), true);
                        }
                    }
                }
            }
            Request::Close if self.editors[i].unsaved() => {
                // asked inside the editor (no modal Windows message box)
                log::info!("editor: close requested with changes not copied or saved: asking");
                self.editors[i].ask_close();
            }
            Request::Close | Request::Discard => {
                log::info!("editor: closed");
                let e = self.editors.remove(i);
                // the style used last is the next editor's starting point
                self.beauty = e.beauty.saved();
                self.save_beauty();
                e.close(&gpu);
            }
        }
    }

    /// A "done" notification (copied, saved): only with `[ui] notifications` on; logged
    /// either way.
    fn notify_done(&self, body: &str) {
        if self.settings.notifications {
            self.notify("Snapix", body, false);
        } else {
            log::info!("notification off: {body}");
        }
    }

    /// A tray notification; logged either way (it is the only feedback a tray app can give).
    fn notify(&self, title: &str, body: &str, warning: bool) {
        match self.tray.as_ref().map(|t| t.notify(title, body, warning)) {
            Some(Ok(())) => log::info!("notification: {body}"),
            Some(Err(e)) => log::warn!("notification not shown ({e}): {body}"),
            None => log::warn!("notification not shown (no tray icon): {body}"),
        }
    }

    fn command(&mut self, el: &ActiveEventLoop, c: Command, source: &str) {
        log::info!("command: {} ({source})", c.as_str());
        match c {
            Command::Capture => self.request_capture(Duration::ZERO, false),
            Command::Repeat => self.request_capture(Duration::ZERO, true),
            Command::Quit => el.exit(),
            Command::Activate => self.notify(&t("tray-running-title"), &t("tray-running-body"), false),
            #[cfg(debug_assertions)]
            Command::LoseGpu => gpu::lose_for_test(),
            #[cfg(not(debug_assertions))]
            Command::LoseGpu => log::warn!("--lose-gpu exists only in debug builds"),
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(gpu) = gpu::get() else { return };
        if let Some(w) = self.settings_window.as_mut().filter(|w| w.id() == id) {
            if let Some(o) = w.event(&gpu, &event) {
                self.defer(Deferred::Settings(o));
            }
            return;
        }
        if let Some(w) = self.welcome.as_mut().filter(|w| w.id() == id) {
            if let Some(o) = w.event(&gpu, &event) {
                self.defer(Deferred::Welcome(o));
            }
            return;
        }
        if let Some(i) = self.editors.iter().position(|e| e.id() == id) {
            let r = self.editors[i].event(&gpu, &event);
            if std::mem::take(&mut self.editors[i].beauty.presets_changed) {
                self.beauty.presets = self.editors[i].beauty.presets.clone();
                self.save_beauty();
            }
            if let Some(r) = r.or_else(|| self.editors[i].take_request()) {
                self.defer(Deferred::Editor(id, r));
            }
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        if !s.owns(id) {
            return;
        }
        s.event(&gpu, id, &event);
        match s.take_outcome() {
            None => {}
            Some(overlay::Outcome::Cancelled) => {
                self.session.take().map(|s| s.close(&gpu));
                self.busy = false;
                log::info!("capture cancelled");
            }
            Some(overlay::Outcome::Selected(r)) => {
                let shot = self.session.take().expect("session").close(&gpu);
                self.busy = false;
                self.last_region = Some((r, shot.desktop.clone()));
                let frame = shot.compose(r);
                log::info!("selected {r:?}");
                self.after_selection(el, frame, (r.x, r.y));
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: UserEvent) {
        match e {
            UserEvent::Host(HostEvent::Hotkey(HOTKEY_CAPTURE)) => self.command(el, Command::Capture, "shortcut"),
            UserEvent::Host(HostEvent::Hotkey(HOTKEY_REPEAT)) => self.command(el, Command::Repeat, "shortcut"),
            UserEvent::Host(HostEvent::Hotkey(_)) => {}
            UserEvent::Host(HostEvent::Command(s)) => match Command::parse(&s) {
                Some(c) => self.command(el, c, "second instance"),
                None => log::warn!("unknown forwarded command {s:?}"),
            },
            UserEvent::Host(HostEvent::TrayMenu { x, y }) => {
                let mut items = vec![(MENU_CAPTURE, t("tray-capture"))];
                if self.last_region.is_some() {
                    items.push((MENU_REPEAT, t("tray-repeat")));
                }
                for s in DELAYS {
                    items.push((MENU_DELAY + s, tf("tray-capture-delay", &[("seconds", &s.to_string())])));
                }
                items.push((0, "-".into()));
                items.push((MENU_SETTINGS, t("tray-settings")));
                items.push((MENU_QUIT, t("tray-quit")));
                match self.tray.as_ref().and_then(|tray| tray.menu(x, y, &items)) {
                    Some(MENU_QUIT) => self.command(el, Command::Quit, "tray"),
                    Some(MENU_CAPTURE) => self.command(el, Command::Capture, "tray"),
                    Some(MENU_REPEAT) => self.command(el, Command::Repeat, "tray"),
                    Some(MENU_SETTINGS) => self.open_settings(el),
                    Some(id) if id > MENU_DELAY => {
                        self.request_capture(Duration::from_secs((id - MENU_DELAY) as u64), false)
                    }
                    _ => {}
                }
            }
            UserEvent::Host(HostEvent::TrayActivate) => self.command(el, Command::Capture, "tray click"),
            UserEvent::Host(HostEvent::Quit) => self.command(el, Command::Quit, "Windows"),
            UserEvent::Host(HostEvent::DisplayChanged) => {
                // Games using exclusive fullscreen can send WM_DISPLAYCHANGE during a mode
                // transition even when the desktop layout has not changed. Only invalidate the
                // frozen overlay when its monitor geometry actually differs from the current one.
                let changed = self.session.as_ref().is_some_and(|s| {
                    snapix_win::monitors::desktop()
                        .map(|now| !same_display_layout(&s.shot.desktop, &now))
                        .unwrap_or(true)
                });
                if changed {
                    if let (Some(s), Some(g)) = (self.session.take(), gpu::get()) {
                        s.close(&g);
                    }
                    self.busy = false;
                    log::warn!("display configuration changed: capture cancelled");
                    self.notify("Snapix", &t("error-monitor-changed"), true);
                } else {
                    log::debug!("ignored display-change notification: monitor layout is unchanged");
                }
            }
            UserEvent::GpuLost => {
                // windows keep their documents; GPU objects are remade on the new device
                // a capture on screen or waiting for the GPU is dropped (its GPU objects are gone)
                if self.session.take().is_some() | self.pending.take().is_some() {
                    self.busy = false;
                }
                for e in &mut self.editors {
                    e.lose_gpu();
                }
                self.gpu_lost = true;
                gpu::restart();
            }
            UserEvent::Host(HostEvent::TaskbarCreated) => match &self.tray {
                Some(t) => {
                    if let Err(e) = t.readd() {
                        log::warn!("tray icon after Explorer restart: {e}");
                    }
                }
                None => self.tray = add_tray(&self.host),
            },
            UserEvent::Command(c, source) => self.command(el, c, source),
            UserEvent::GpuReady => {
                if std::mem::take(&mut self.gpu_lost) {
                    match gpu::get() {
                        Some(g) => {
                            for e in &mut self.editors {
                                if let Err(err) = e.rebind(&g) {
                                    log::error!("editor after GPU loss: {err}");
                                }
                            }
                            log::info!("GPU recovered");
                            self.notify("Snapix", &t("gpu-recovered"), false);
                        }
                        None => self.notify("Snapix", &t("error-gpu"), true),
                    }
                }
                let (private, ws) = memory_mb();
                let state = if gpu::get().is_some() { "ready" } else { "unavailable" };
                log::info!("GPU {state}; memory: private {private:.1} MB, working set {ws:.1} MB");
                if let Some(shot) = self.pending.take() {
                    self.show(el, shot);
                }
                if std::mem::take(&mut self.welcome_pending) {
                    let opened = gpu::get()
                        .map(|g| welcome::Welcome::open(el, &g, self.settings.capture_hotkey, self.capture_taken));
                    match opened {
                        Some(Ok(w)) => self.welcome = Some(w),
                        Some(Err(e)) => {
                            log::error!("welcome: {e}");
                            self.notify(&t("tray-running-title"), &t("tray-running-body"), false);
                        }
                        // no GPU: at least say where Snapix is
                        None => self.notify(&t("tray-running-title"), &t("tray-running-body"), false),
                    }
                }
            }
            UserEvent::Shot(Ok(shot)) => self.shot_ready(el, shot),
            UserEvent::Shot(Err(e)) => {
                self.busy = false;
                log::error!("capture: {e}");
                self.notify("Snapix", &t(e.message_id()), true);
            }
            UserEvent::Copied(Ok((w, h))) => {
                let body = tf(
                    "capture-copied",
                    &[("width", &w.to_string()), ("height", &h.to_string())],
                );
                self.notify_done(&body);
            }
            UserEvent::RunDeferred => self.run_deferred(el),
            UserEvent::Menu(id) => {
                let Some((window, action)) = editor::menu::parse(&id) else {
                    return;
                };
                // the editor may have been closed since
                if let Some(i) = self.editors.iter().position(|e| u64::from(e.id()) == window)
                    && let Some(r) = self.editors[i].menu(action)
                {
                    self.editor_request(el, i, r);
                }
            }
            UserEvent::TextCopied(Ok(0)) => self.notify_done(&t("ocr-none")),
            // "check it": the OCR may be wrong, so this one is always shown
            UserEvent::TextCopied(Ok(n)) => {
                self.notify("Snapix", &tf("ocr-copied", &[("words", &n.to_string())]), false)
            }
            UserEvent::TextCopied(Err(e)) => {
                log::error!("OCR: {e}");
                self.notify("Snapix", &t(e.message_id()), true);
            }
            UserEvent::Saved(Ok(path)) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.notify_done(&tf("capture-saved", &[("name", &name)]));
            }
            UserEvent::Saved(Err(e)) => {
                log::error!("save: {e}");
                self.notify("Snapix", &e, true);
            }
            UserEvent::Copied(Err(e)) => {
                log::error!("copy: {e}");
                self.notify("Snapix", &t(e.message_id()), true);
            }
        }
    }
}

/// A dialog owner for rfd (the editor window).
struct HwndParent(isize);

impl winit::raw_window_handle::HasWindowHandle for HwndParent {
    fn window_handle(
        &self,
    ) -> Result<winit::raw_window_handle::WindowHandle<'_>, winit::raw_window_handle::HandleError> {
        let h = std::num::NonZeroIsize::new(self.0).ok_or(winit::raw_window_handle::HandleError::Unavailable)?;
        let raw = winit::raw_window_handle::RawWindowHandle::Win32(winit::raw_window_handle::Win32WindowHandle::new(h));
        // SAFETY: the editor's window, alive for the modal dialog.
        Ok(unsafe { winit::raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

impl winit::raw_window_handle::HasDisplayHandle for HwndParent {
    fn display_handle(
        &self,
    ) -> Result<winit::raw_window_handle::DisplayHandle<'_>, winit::raw_window_handle::HandleError> {
        Ok(winit::raw_window_handle::DisplayHandle::windows())
    }
}

/// Register the capture and repeat shortcuts of `s` (removing ours first), each on its own: the
/// ones that failed, as (text, error); the others stay registered.
fn register_shortcuts(hwnd: windows::Win32::Foundation::HWND, s: &Settings) -> Vec<(String, snapix_win::Error)> {
    hotkey::unregister(hwnd, HOTKEY_CAPTURE);
    hotkey::unregister(hwnd, HOTKEY_REPEAT);
    let mut failed = Vec::new();
    for (id, k, what) in [
        (HOTKEY_CAPTURE, &s.capture_hotkey, "shortcut"),
        (HOTKEY_REPEAT, &s.repeat_hotkey, "repeat shortcut"),
    ] {
        match k {
            Some(k) => match hotkey::register(hwnd, id, k) {
                Ok(()) => log::info!("{what} {k} registered"),
                Err(e) => failed.push((k.to_string(), e)),
            },
            None => log::info!("{what}: none"),
        }
    }
    failed
}

/// The Start menu link with the launch shortcut (`Some`), or none (unpackaged builds only).
fn apply_launch_link(k: Option<&snapix_core::hotkey::Hotkey>) -> Result<(), snapix_win::Error> {
    let Some(link) = snapix_win::launch_link::path() else {
        return Ok(());
    };
    let exe = std::env::current_exe().map_err(|e| snapix_win::Error {
        kind: snapix_win::Kind::Other,
        hresult: 0,
        context: format!("current_exe: {e}"),
    })?;
    snapix_win::launch_link::set(&link, k.map(|k| (exe.as_path(), k)))?;
    match k {
        Some(k) => log::info!("launch link {} with {k}", link.display()),
        None => log::info!("launch link: none"),
    }
    Ok(())
}

fn add_tray(host: &Host) -> Option<Tray> {
    Tray::add(host.hwnd(), &t("tray-tooltip"))
        .map_err(|e| log::warn!("tray icon: {e}"))
        .ok()
}

/// Private bytes and working set of this process, in MB.
fn memory_mb() -> (f64, f64) {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: the structure with its size, for the current process.
    unsafe {
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        );
    }
    (c.PrivateUsage as f64 / 1048576.0, c.WorkingSetSize as f64 / 1048576.0)
}

/// The folder captures are saved into: the setting, else Windows' Screenshots folder.
fn save_folder_of(s: &Settings) -> Option<PathBuf> {
    if s.save_folder.is_empty() {
        snapix_win::paths::screenshots_dir()
    } else {
        Some(PathBuf::from(&s.save_folder))
    }
}

/// Beautify's saved state from `dir/beautify.toml` (defaults if missing or unreadable).
fn load_beauty(dir: &Path) -> snapix_core::beautify::Saved {
    let path = dir.join("beautify.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Default::default();
    };
    let (s, err) = snapix_core::beautify::Saved::from_toml(&text);
    if let Some(e) = err {
        log::warn!("{}: {e}; defaults used", path.display());
    }
    s
}

/// Settings from `dir/settings.toml`; written with the defaults if missing (first run: true).
fn load_settings(dir: &Path) -> (Settings, bool) {
    let path = dir.join("settings.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let (s, warnings) = Settings::from_toml(&text);
            for w in warnings {
                log::warn!("{}: {w}", path.display());
            }
            (s, false)
        }
        Err(_) => {
            let s = Settings::default();
            let text = s.to_toml();
            if let Err(e) = snapix_win::atomic::write_atomic(&path, text.as_bytes(), |b| b == text.as_bytes()) {
                log::warn!("cannot write {}: {e}", path.display());
            }
            (s, true)
        }
    }
}

fn run() -> i32 {
    let data_dir: Option<PathBuf> = snapix_win::paths::data_dir();
    if let Some(d) = &data_dir {
        logger::init(d);
    }
    // the image work (shapes while drawing, redactions, Beautify previews) runs on every core:
    // below normal priority, so the other programs keep the computer responsive meanwhile
    let _ = rayon::ThreadPoolBuilder::new()
        .start_handler(|_| {
            use windows::Win32::System::Threading::*;
            // SAFETY: the calling thread's own pseudo-handle.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
        })
        .build_global()
        .inspect_err(|e| log::warn!("image thread pool: {e}"));
    // a tray app has no console: a panic goes to the log, with where it happened
    std::panic::set_hook(Box::new(|info| {
        log::error!(
            "panic: {info}
{}",
            std::backtrace::Backtrace::force_capture()
        );
    }));
    // an argument that isn't valid Unicode is refused like an unknown one (`args()` would panic)
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|a| format!("unknown argument {a:?}")))
        .collect();
    let command = match args.and_then(Command::from_args) {
        Ok(c) => c,
        Err(e) => {
            log::error!("{e}");
            return 2;
        }
    };
    let suffix = instance::suffix();
    let _guard = match instance::acquire(&suffix) {
        Ok(Some(g)) => g,
        Ok(None) => {
            // without arguments: the running instance shows that it is there
            let c = command.unwrap_or(Command::Activate);
            return match instance::forward(&suffix, c.as_str(), Duration::from_secs(5)) {
                Ok(()) => 0,
                Err(e) => {
                    log::error!("forwarding {:?} to the running instance: {e}", c.as_str());
                    1
                }
            };
        }
        Err(e) => {
            log::error!("single-instance check: {e}");
            return 1;
        }
    };
    if command == Some(Command::Quit) {
        // nothing is running: there is nothing to end, and starting would be the opposite
        log::info!("--quit: no running instance");
        return 0;
    }
    log::info!(
        "Snapix {} starting; data folder {:?}; packaged: {}",
        env!("CARGO_PKG_VERSION"),
        data_dir,
        snapix_win::paths::is_packaged()
    );
    let (settings, first_run) = data_dir.as_deref().map(load_settings).unwrap_or_default();
    let lang = i18n::set_language(&settings.language);
    std::thread::spawn(worker::clean_clip_dir_hourly);
    log::info!("language {lang}");

    let event_loop = match EventLoop::<UserEvent>::with_user_event().build() {
        Ok(el) => el,
        Err(e) => {
            log::error!("event loop: {e}");
            return 1;
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy: EventLoopProxy<UserEvent> = event_loop.create_proxy();
    let shot_proxy = proxy.clone();
    let capture = worker::start(move |r| {
        let _ = shot_proxy.send_event(UserEvent::Shot(r));
    });
    // the UI is dark: so are its native popup menus (the editor's submenus, the tray menu)
    snapix_win::toplevel::dark_menus();
    // menu bar items (any window) arrive as events, handled on the loop
    let menu_proxy = proxy.clone();
    muda::MenuEvent::set_event_handler(Some(move |e: muda::MenuEvent| {
        let _ = menu_proxy.send_event(UserEvent::Menu(e.id.0));
    }));
    let app_proxy = proxy.clone();
    if let Some(c) = command {
        // a first start can carry a command too (`snapix --capture`): handled once the loop runs,
        // through the same path as a forwarded one
        let _ = proxy.send_event(UserEvent::Command(c, "command line"));
    }
    let gpu_proxy = proxy.clone();
    let lost_proxy = proxy.clone();
    gpu::init_in_background(
        move || {
            let _ = gpu_proxy.send_event(UserEvent::GpuReady);
        },
        move || {
            let _ = lost_proxy.send_event(UserEvent::GpuLost);
        },
    );
    let host = match Host::new(&suffix, move |e| {
        let _ = proxy.send_event(UserEvent::Host(e));
    }) {
        Ok(h) => h,
        Err(e) => {
            log::error!("host window: {e}");
            return 1;
        }
    };
    let shortcut_errors = register_shortcuts(host.hwnd(), &settings);
    if !snapix_win::paths::is_packaged() {
        // rewritten at every start: a portable Snapix may have been moved since
        if let Err(e) = apply_launch_link(settings.launch_hotkey.as_ref()) {
            log::warn!("launch link: {e}");
        }
    }
    let tray = add_tray(&host);
    let app = App {
        host,
        tray,
        proxy: app_proxy,
        capture,
        capture_cursor: settings.capture_cursor,
        after_capture: settings.after_capture,
        save_folder: save_folder_of(&settings),
        jpeg_quality: settings.jpeg_quality,
        editors: Vec::new(),
        gpu_lost: false,
        settings: settings.clone(),
        settings_window: None,
        deferred: Vec::new(),
        beauty: data_dir.as_deref().map(load_beauty).unwrap_or_default(),
        data_dir: data_dir.clone(),
        busy: false,
        pending: None,
        session: None,
        last_region: None,
        repeat: false,
        welcome_pending: first_run && command.is_none(),
        welcome: None,
        capture_taken: settings
            .capture_hotkey
            .is_some_and(|k| shortcut_errors.iter().any(|(s, _)| *s == k.to_string())),
    };
    for (k, e) in shortcut_errors {
        let msg = tf(e.message_id(), &[("shortcut", &k)]);
        log::warn!("{msg} [{e}]");
        app.notify("Snapix", &msg, true);
    }
    let mut app = app;
    log::info!("ready");
    let r = event_loop.run_app(&mut app);
    hotkey::unregister(app.host.hwnd(), HOTKEY_CAPTURE);
    hotkey::unregister(app.host.hwnd(), HOTKEY_REPEAT);
    drop(app);
    gpu::settle(Duration::from_secs(3));
    match r {
        Ok(()) => {
            log::info!("exit");
            0
        }
        Err(e) => {
            log::error!("event loop: {e}");
            1
        }
    }
}

fn main() {
    std::process::exit(run());
}
