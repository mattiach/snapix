//! Work off the UI thread: the capture (D3D11 devices kept on its own thread, prepared at
//! start-up) and the clipboard copy (PNG encoding of a full screen takes tens of ms).

use snapix_core::desktop::{Desktop, Frame, compose};
use snapix_core::pick::WindowInfo;
use snapix_win::capture::{Backend, Capturer};
use snapix_win::{Error, Kind};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// Everything frozen at the moment of the capture.
pub struct Shot {
    pub desktop: Desktop,
    /// One per monitor, upright, in `desktop.monitors` order.
    pub frames: Vec<Frame>,
    /// Selectable windows, topmost first, at capture time.
    pub windows: Vec<WindowInfo>,
    /// When the capture was asked for (shortcut, tray, command): T1/T2 are measured from here.
    pub requested: Instant,
}

impl Shot {
    pub fn compose(&self, r: snapix_core::desktop::Rect) -> Frame {
        compose(&self.desktop, &self.frames, r)
    }
}

pub struct Request {
    pub delay: Duration,
    pub requested: Instant,
    pub cursor: bool,
}

/// Start the capture thread; `done` receives each result (on the worker).
pub fn start(done: impl Fn(Result<Box<Shot>, Error>) + Send + 'static) -> Sender<Request> {
    let (tx, rx) = channel::<Request>();
    let spawned = std::thread::Builder::new().name("capture".into()).spawn(move || {
        let mut capturer = Capturer::new();
        let pid = std::process::id();
        for req in rx {
            if !req.delay.is_zero() {
                std::thread::sleep(req.delay);
            }
            let r = (|| {
                let t = Instant::now();
                let desktop = snapix_win::monitors::desktop()?;
                let mut frames = capturer.capture(&desktop)?;
                let t_frames = t.elapsed();
                if req.cursor {
                    for ((f, _), m) in frames.iter_mut().zip(&desktop.monitors) {
                        snapix_win::capture::draw_cursor(f, (m.rect.x, m.rect.y));
                    }
                }
                let windows = snapix_win::toplevel::windows(pid);
                let backends: Vec<Backend> = frames.iter().map(|(_, b)| *b).collect();
                log::info!(
                    "capture: {} monitor(s) {backends:?} in {:.1} ms (T1 {:.1} ms after the request, delay excluded), {} windows",
                    desktop.monitors.len(),
                    t_frames.as_secs_f64() * 1000.0,
                    (req.requested.elapsed() - req.delay - (t.elapsed() - t_frames)).as_secs_f64() * 1000.0,
                    windows.len()
                );
                Ok(Box::new(Shot { desktop, frames: frames.into_iter().map(|(f, _)| f).collect(), windows, requested: req.requested + req.delay }))
            })();
            done(r);
        }
    });
    if let Err(e) = spawned {
        log::error!("cannot start the capture thread: {e}");
    }
    tx
}

/// A capture as an exportable flat image (straight RGBA).
pub fn flat_of(frame: &Frame) -> snapix_core::export::Flat {
    let mut rgba = frame.bgra.clone();
    for p in rgba.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    snapix_core::export::Flat {
        w: frame.w,
        h: frame.h,
        pixels: snapix_core::pixels::Pixels::Rgba8(rgba),
    }
}

/// The flat image back as a BGRA frame (for the clipboard payloads).
pub fn frame_of(flat: &snapix_core::export::Flat) -> Frame {
    let mut bgra = snapix_core::pixels::rgba8(flat.pixels.clone());
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Frame {
        w: flat.w,
        h: flat.h,
        bgra,
    }
}

/// Encode and write `flat` to `path` atomically, verified by decoding the header back.
pub fn save(
    flat: snapix_core::export::Flat,
    path: std::path::PathBuf,
    o: snapix_core::export::ExportOptions,
    done: impl FnOnce(Result<std::path::PathBuf, String>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let t = Instant::now();
        let r = snapix_core::export::encode(&flat, &o)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let (f, w, h) = (o.format, flat.w, flat.h);
                snapix_win::atomic::write_atomic(&path, &bytes, |b| snapix_core::export::verify(b, f, w, h))
                    .map_err(|e| crate::i18n::t(e.message_id()) + &format!(" ({e})"))
            })
            .map(|()| path.clone());
        log::info!(
            "save {} in {:.0} ms: {:?}",
            path.display(),
            t.elapsed().as_secs_f64() * 1000.0,
            r
        );
        done(r);
    });
}

/// OCR of `flat` (on the calling worker thread), scaled down first if it is too large.
fn recognize(flat: snapix_core::export::Flat) -> Result<Vec<snapix_win::ocr::Line>, Error> {
    snapix_win::ocr::init();
    let rgba = snapix_core::pixels::rgba8(flat.pixels);
    let shrink = |px: &[u8], from: (u32, u32), to: (u32, u32)| {
        snapix_core::pixels::rgba8(snapix_core::resample::resize(
            &snapix_core::pixels::Pixels::Rgba8(px.to_vec()),
            from,
            to,
        ))
    };
    snapix_win::ocr::recognize(&rgba, flat.w, flat.h, shrink)
}

/// OCR of `flat` on a worker; the text goes to the clipboard. Ok(words) — 0 = no text found.
pub fn copy_text(flat: snapix_core::export::Flat, done: impl FnOnce(Result<usize, Error>) + Send + 'static) {
    std::thread::spawn(move || {
        let t = Instant::now();
        let (w, h) = (flat.w, flat.h);
        let r = recognize(flat).and_then(|lines| {
            let words: usize = lines.iter().map(|l| l.words.len()).sum();
            if words > 0 {
                snapix_win::clipboard::set_text(&snapix_win::ocr::text(&lines))?;
            }
            Ok(words)
        });
        log::info!(
            "OCR {w}x{h} in {:.0} ms: {:?}",
            t.elapsed().as_secs_f64() * 1000.0,
            r.as_ref().map(|n| *n)
        );
        done(r);
    });
}

/// Where copies are also written as files (CF_HDROP), removed after a day.
pub fn clip_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("Snapix").join("clip")
}

/// Every hour for the app's lifetime: remove clipboard files older than a day (a paste can come
/// much later than the copy, so they are never removed on exit).
pub fn clean_clip_dir_hourly() {
    loop {
        clean_clip_dir();
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// Remove clipboard files older than a day.
pub fn clean_clip_dir() {
    let Ok(entries) = std::fs::read_dir(clip_dir()) else {
        return;
    };
    let day = Duration::from_secs(24 * 3600);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().unwrap_or_default() > day);
        if old && e.file_name().to_string_lossy().starts_with("Snapix_") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The PNG as a file for CF_HDROP; None if it can't be written (the copy goes on without it).
fn clip_file(png: &[u8]) -> Option<std::path::PathBuf> {
    let dir = clip_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let p = snapix_win::paths::screenshot_path(&dir, "png");
    std::fs::write(&p, png)
        .map_err(|e| log::warn!("clipboard file {}: {e}", p.display()))
        .ok()?;
    Some(p)
}

/// Copy a capture to the clipboard on a worker (`private`: kept out of history and cloud sync).
pub fn copy(frame: Frame, private: bool, done: impl FnOnce(Result<(u32, u32), Error>) + Send + 'static) {
    std::thread::spawn(move || {
        let t = Instant::now();
        let r = snapix_core::clip::png(&frame)
            .map_err(|e| Error {
                kind: Kind::Other,
                hresult: 0,
                context: format!("PNG: {e}"),
            })
            .and_then(|png| {
                let file = clip_file(&png);
                snapix_win::clipboard::set_image(&png, &snapix_core::clip::dibv5(&frame), file.as_deref(), private)
            })
            .map(|()| (frame.w, frame.h));
        log::info!(
            "clipboard copy {}x{} in {:.0} ms: {:?}",
            frame.w,
            frame.h,
            t.elapsed().as_secs_f64() * 1000.0,
            r.as_ref().map(|_| ())
        );
        done(r);
    });
}
