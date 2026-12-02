//! Export of a document: the flattened render, encoded in memory as PNG, JPEG, WebP (lossless), BMP or
//! TIFF. **Only the final pixels are written**: no layers, no source, no EXIF/XMP/ICC/text chunks
//! (PNG carries only the sRGB chunk).

use crate::edit::redact::{Patch, PatchCache};
use crate::edit::{Adjustments, DocState};
use crate::pixels::Pixels;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExportFormat {
    Png,
    Jpeg,
    Webp,
    Bmp,
    Tiff,
}

impl ExportFormat {
    pub const ALL: &'static [ExportFormat] = &[
        ExportFormat::Png,
        ExportFormat::Jpeg,
        ExportFormat::Webp,
        ExportFormat::Bmp,
        ExportFormat::Tiff,
    ];

    /// Extensions for the save dialog, the first one is proposed.
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            ExportFormat::Png => &["png"],
            ExportFormat::Jpeg => &["jpg", "jpeg"],
            ExportFormat::Webp => &["webp"],
            ExportFormat::Bmp => &["bmp"],
            ExportFormat::Tiff => &["tif", "tiff"],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ExportFormat::Png => "PNG",
            ExportFormat::Jpeg => "JPEG",
            ExportFormat::Webp => "WebP",
            ExportFormat::Bmp => "BMP",
            ExportFormat::Tiff => "TIFF",
        }
    }

    /// The format of a file name's extension (case-insensitive).
    pub fn from_ext(ext: &str) -> Option<ExportFormat> {
        let e = ext.to_ascii_lowercase();
        ExportFormat::ALL
            .iter()
            .copied()
            .find(|f| f.exts().contains(&e.as_str()))
    }

    fn image_format(self) -> image::ImageFormat {
        match self {
            ExportFormat::Png => image::ImageFormat::Png,
            ExportFormat::Jpeg => image::ImageFormat::Jpeg,
            ExportFormat::Webp => image::ImageFormat::WebP,
            ExportFormat::Bmp => image::ImageFormat::Bmp,
            ExportFormat::Tiff => image::ImageFormat::Tiff,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExportOptions {
    pub format: ExportFormat,
    /// JPEG only, 1–100.
    pub jpeg_quality: u8,
    /// What transparent pixels are flattened on (always for JPEG, on request for the others).
    pub background: [u8; 3],
    pub flatten: bool,
}

impl ExportOptions {
    pub fn new(format: ExportFormat) -> ExportOptions {
        ExportOptions {
            format,
            jpeg_quality: 90,
            background: [255, 255, 255],
            flatten: false,
        }
    }
}

/// The document's source: straight sRGB pixels and the caches shared by preview and export.
#[derive(Clone, Debug)]
pub struct DocSource {
    pub w: u32,
    pub h: u32,
    pub pixels: Arc<Pixels>,
    /// Redaction patches, shared by the preview and the export of this source.
    pub patch_cache: Arc<Mutex<PatchCache>>,
    /// The last adjusted bases (`base`), most recent first.
    pub base_cache: Arc<Mutex<Bases>>,
}

/// Adjusted images by their adjustments, most recent first.
pub type Bases = Vec<(Adjustments, Arc<Pixels>)>;

/// Adjusted bases kept: the one on screen and the one being computed for it.
const BASES: usize = 2;

impl DocSource {
    /// From straight RGBA8 (a capture: `compose` output, converted from BGRA).
    pub fn rgba8(w: u32, h: u32, rgba: Vec<u8>) -> DocSource {
        assert_eq!(rgba.len(), w as usize * h as usize * 4, "pixel buffer size");
        DocSource {
            w,
            h,
            pixels: Arc::new(Pixels::Rgba8(rgba)),
            patch_cache: Arc::default(),
            base_cache: Arc::default(),
        }
    }

    /// The document's base for `a`: the source itself when neutral, else the adjusted pixels
    /// (cached; computed once for the preview and the export).
    pub fn base(&self, a: &Adjustments) -> Arc<Pixels> {
        if a.is_neutral() {
            return self.pixels.clone();
        }
        let lock = || self.base_cache.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut c = lock();
            if let Some(i) = c.iter().position(|(k, _)| k == a) {
                let hit = c.remove(i);
                c.insert(0, hit.clone());
                return hit.1;
            }
        }
        // computed without the lock: the preview reading a cached base never waits for it
        let p = Arc::new(crate::edit::adjust::apply(&self.pixels, self.w, a));
        let mut c = lock();
        c.retain(|(k, _)| k != a);
        c.insert(0, (*a, p.clone()));
        c.truncate(BASES);
        p
    }

    /// The redaction patches of `doc`, through the cache.
    pub fn patches(&self, doc: &DocState) -> Vec<Arc<Patch>> {
        if doc.redactions.is_empty() {
            return Vec::new();
        }
        let base = self.base(&doc.adjust);
        let mut c = self.patch_cache.lock().unwrap_or_else(|e| e.into_inner());
        crate::edit::redact::patches(doc, self.w, self.h, (&*base).into(), &crate::edit::render::same, &mut c)
    }
}

/// The flattened document, straight sRGB.
pub struct Flat {
    pub w: u32,
    pub h: u32,
    pub pixels: Pixels,
}

/// Render the document at full resolution (the source of truth for export, copy and tests).
pub fn flatten(doc: &DocState, src: &DocSource) -> Flat {
    let patches = src.patches(doc);
    let base = src.base(&doc.adjust);
    let (w, h, pixels) =
        crate::edit::render::render_pixels_with(doc, src.w, src.h, &base, &crate::edit::render::same, &patches);
    Flat { w, h, pixels }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    Encode(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::Encode(e) => write!(f, "the image could not be encoded: {e}"),
        }
    }
}

impl std::error::Error for ExportError {}

fn enc(e: impl std::fmt::Display) -> ExportError {
    ExportError::Encode(e.to_string())
}

/// Straight RGBA8 over the opaque `bg`, in place.
fn flatten_on(v: &mut [u8], bg: [u8; 3]) {
    for p in v.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for (c, b) in p.iter_mut().zip(bg) {
            *c = ((*c as u32 * a + b as u32 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

/// Encode the flattened document (8-bit sRGB; a 16-bit render is rounded).
pub fn encode(flat: &Flat, o: &ExportOptions) -> Result<Vec<u8>, ExportError> {
    use image::{ExtendedColorType as C, ImageEncoder};
    let (w, h) = (flat.w, flat.h);
    let mut px = crate::pixels::rgba8(flat.pixels.clone());
    let flatten = o.flatten || o.format == ExportFormat::Jpeg;
    if flatten {
        flatten_on(&mut px, o.background);
    }
    let opaque = flatten || px.chunks_exact(4).all(|p| p[3] == 255);
    let (data, color) = if opaque {
        (px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(), C::Rgb8)
    } else {
        (px, C::Rgba8)
    };
    let mut out = Vec::new();
    match o.format {
        ExportFormat::Png => {
            // the png crate directly: the sRGB chunk is written, nothing else
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(if opaque {
                png::ColorType::Rgb
            } else {
                png::ColorType::Rgba
            });
            e.set_depth(png::BitDepth::Eight);
            e.set_compression(png::Compression::Balanced);
            e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut wr = e.write_header().map_err(enc)?;
            wr.write_image_data(&data).map_err(enc)?;
            wr.finish().map_err(enc)?;
        }
        ExportFormat::Jpeg => {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, o.jpeg_quality.clamp(1, 100))
                .write_image(&data, w, h, color)
                .map_err(enc)?
        }
        ExportFormat::Webp => image::codecs::webp::WebPEncoder::new_lossless(&mut out)
            .write_image(&data, w, h, color)
            .map_err(enc)?,
        ExportFormat::Bmp => image::codecs::bmp::BmpEncoder::new(&mut out)
            .write_image(&data, w, h, color)
            .map_err(enc)?,
        ExportFormat::Tiff => image::codecs::tiff::TiffEncoder::new(Cursor::new(&mut out))
            .write_image(&data, w, h, color)
            .map_err(enc)?,
    }
    Ok(out)
}

/// The written file decodes as `format` at `w`×`h` (atomic writes check the bytes read back).
pub fn verify(bytes: &[u8], format: ExportFormat, w: u32, h: u32) -> bool {
    image::ImageReader::with_format(Cursor::new(bytes), format.image_format())
        .into_dimensions()
        .is_ok_and(|d| d == (w, h))
}
