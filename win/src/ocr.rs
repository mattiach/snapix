//! Text recognition with `Windows.Media.Ocr` (offline, the languages installed in Windows).
//! Usable from an unpackaged exe; images above `MaxImageDimension`
//! (10000 px) are refused, so larger ones are scaled down first; small UI text in English is read
//! at ~91 % of words, paths are often missed. Call from a thread that can use WinRT (`init`).

use crate::error::{Error, Kind, Result};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// x, y, w, h in the image's pixels.
    pub rect: (f32, f32, f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub words: Vec<Word>,
}

/// Lines joined with line breaks (what "Copy text" puts on the clipboard).
pub fn text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\r\n")
}

/// WinRT for the calling thread (a worker; the UI thread is already initialised by winit).
pub fn init() {
    // SAFETY: plain call; "already initialised" (other apartment) is fine to ignore.
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
}

/// Recognise straight RGBA8 `w`×`h` with the user's display languages.
pub fn recognize(
    rgba: &[u8],
    w: u32,
    h: u32,
    scale_down: impl Fn(&[u8], (u32, u32), (u32, u32)) -> Vec<u8>,
) -> Result<Vec<Line>> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
        let mut e = Error::new(e, "OcrEngine for the user's languages");
        e.kind = Kind::OcrLanguageMissing;
        e
    })?;
    let max = OcrEngine::MaxImageDimension().map_err(|e| Error::new(e, "MaxImageDimension"))?;
    let k = (max as f32 / w.max(h) as f32).min(1.0);
    let (sw, sh) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
    let px = if k < 1.0 {
        scale_down(rgba, (w, h), (sw, sh))
    } else {
        rgba.to_vec()
    };
    let mut bgra = px;
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let wrt = |e: windows::core::Error| Error::new(e, "Windows.Media.Ocr");
    let dw = DataWriter::new().map_err(wrt)?;
    dw.WriteBytes(&bgra).map_err(wrt)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(
        &dw.DetachBuffer().map_err(wrt)?,
        BitmapPixelFormat::Bgra8,
        sw as i32,
        sh as i32,
    )
    .map_err(wrt)?;
    let result = engine.RecognizeAsync(&bmp).map_err(wrt)?.join().map_err(wrt)?;
    let back = 1.0 / k;
    let mut lines = Vec::new();
    for l in result.Lines().map_err(wrt)? {
        let mut words = Vec::new();
        for wd in l.Words().map_err(wrt)? {
            let r = wd.BoundingRect().map_err(wrt)?;
            words.push(Word {
                text: wd.Text().map_err(wrt)?.to_string(),
                rect: (r.X * back, r.Y * back, r.Width * back, r.Height * back),
            });
        }
        lines.push(Line {
            text: l.Text().map_err(wrt)?.to_string(),
            words,
        });
    }
    Ok(lines)
}
