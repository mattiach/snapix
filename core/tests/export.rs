//! Safe export (ARCHITECTURE.md, "Export"): for every format, a document over a
//! "secret" image, with a solid redaction and a crop, exported and decoded again:
//! 1. every pixel of the redaction has the solid colour (lossless formats exactly, JPEG closely);
//! 2. the file has only the containers' basic structures (no metadata, no extra chunks/segments);
//! 3. the size is the crop's: nothing outside it is in the file.

use snapix_core::edit::*;
use snapix_core::export::*;

const W: u32 = 96;
const H: u32 = 64;

/// Busy opaque "secret": every pixel different from its neighbours.
fn secret() -> Vec<u8> {
    let mut s = 0x9E37_79B9u32;
    (0..W * H)
        .flat_map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            [(s >> 8) as u8, (s >> 16) as u8, (s >> 24) as u8, 255]
        })
        .collect()
}

const CROP: RectU = RectU {
    x: 8,
    y: 4,
    w: 72,
    h: 50,
};
/// In document (uncropped) coordinates, inside the crop.
const COVER: RectF = RectF {
    x: 20.0,
    y: 10.0,
    w: 30.0,
    h: 20.0,
};
const SOLID: [u8; 3] = [12, 200, 34];

fn doc() -> DocState {
    let d = DocState::new(W, H);
    let r = Redaction {
        id: d.peek_id(),
        area: Area::Rect {
            rect: COVER,
            rotation: 0.0,
        },
        kind: RedactKind::Solid { color: SOLID },
    };
    let d = d.apply(&Edit::AddRedaction(r)).unwrap();
    d.apply(&Edit::SetCrop(Some(CROP))).unwrap()
}

fn decode(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).unwrap().into_rgba8()
}

/// PNG chunk types in order.
fn png_chunks(b: &[u8]) -> Vec<String> {
    let mut v = Vec::new();
    let mut i = 8;
    while i + 8 <= b.len() {
        let len = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        v.push(String::from_utf8_lossy(&b[i + 4..i + 8]).into_owned());
        i += 12 + len;
    }
    v
}

/// JPEG marker bytes before the entropy-coded data ends (SOS is followed by the scan).
fn jpeg_markers(b: &[u8]) -> Vec<u8> {
    let mut v = vec![b[1]];
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        v.push(m);
        if m == 0xDA {
            break;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        i += 2 + len;
    }
    v
}

/// RIFF chunk ids of a WebP after "WEBP".
fn webp_chunks(b: &[u8]) -> Vec<String> {
    let mut v = Vec::new();
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        v.push(String::from_utf8_lossy(&b[i..i + 4]).into_owned());
        i += 8 + len + (len & 1);
    }
    v
}

/// Tag ids of the first TIFF IFD (little-endian files, as the encoder writes).
fn tiff_tags(b: &[u8]) -> Vec<u16> {
    assert_eq!(&b[..4], b"II*\0");
    let ifd = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let n = u16::from_le_bytes([b[ifd], b[ifd + 1]]) as usize;
    (0..n)
        .map(|k| u16::from_le_bytes([b[ifd + 2 + k * 12], b[ifd + 3 + k * 12]]))
        .collect()
}

#[test]
fn redacted_and_cropped_export_carries_only_the_final_pixels() {
    let src = DocSource::rgba8(W, H, secret());
    let flat = flatten(&doc(), &src);
    assert_eq!((flat.w, flat.h), (CROP.w, CROP.h));
    for &f in ExportFormat::ALL {
        let o = ExportOptions::new(f);
        let bytes = encode(&flat, &o).unwrap();
        assert!(verify(&bytes, f, CROP.w, CROP.h), "{f:?}: verify");
        let img = decode(&bytes);
        assert_eq!(img.dimensions(), (CROP.w, CROP.h), "{f:?}: the crop's size");
        let lossy = f == ExportFormat::Jpeg;
        // the cover, in output coordinates; JPEG: 8 px inside its edge (4:2:0 chroma blocks mix
        // in the noise next to it), lossless formats: all of it
        let m = if lossy { 8 } else { 0 };
        let (x0, y0) = (COVER.x as u32 - CROP.x + m, COVER.y as u32 - CROP.y + m);
        let (x1, y1) = (
            COVER.x as u32 - CROP.x + COVER.w as u32 - m,
            COVER.y as u32 - CROP.y + COVER.h as u32 - m,
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.get_pixel(x, y).0;
                for c in 0..3 {
                    let d = p[c].abs_diff(SOLID[c]);
                    assert!(if lossy { d <= 10 } else { d == 0 }, "{f:?} ({x},{y}): {p:?}");
                }
            }
        }
        // only the basic structures of each container
        match f {
            ExportFormat::Png => assert_eq!(
                png_chunks(&bytes),
                ["IHDR", "sRGB", "IDAT", "IEND"].map(String::from),
                "PNG chunks"
            ),
            ExportFormat::Jpeg => {
                let m = jpeg_markers(&bytes);
                // SOI, APP0 (JFIF), DQT, SOF0/SOF2, DHT, DRI, SOS: no APP1 (EXIF/XMP), APP2 (ICC), COM
                assert!(
                    m.iter()
                        .all(|x| [0xD8, 0xE0, 0xDB, 0xC0, 0xC2, 0xC4, 0xDD, 0xDA].contains(x)),
                    "JPEG markers {m:x?}"
                );
            }
            ExportFormat::Webp => assert_eq!(
                webp_chunks(&bytes),
                ["VP8L"].map(String::from),
                "WebP: no VP8X/EXIF/ICCP/XMP"
            ),
            ExportFormat::Tiff => {
                // baseline image tags only (sizes, strips, compression, colour, resolution)
                let allowed = [
                    256, 257, 258, 259, 262, 273, 277, 278, 279, 282, 283, 284, 296, 317, 338, 339,
                ]; // + Predictor, SampleFormat
                let t = tiff_tags(&bytes);
                assert!(t.iter().all(|x| allowed.contains(x)), "TIFF tags {t:?}");
            }
            ExportFormat::Bmp => {
                // header + pixel data: the file is exactly that long (nothing appended)
                let off = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
                let row = (CROP.w as usize * 3).div_ceil(4) * 4;
                assert_eq!(bytes.len(), off + row * CROP.h as usize, "BMP size");
            }
        }
    }
}

#[test]
fn transparency_is_kept_or_flattened() {
    // half-transparent source: PNG keeps alpha, JPEG and a flattened PNG put it on the background
    let px: Vec<u8> = (0..8 * 8).flat_map(|_| [200, 100, 0, 128]).collect();
    let src = DocSource::rgba8(8, 8, px);
    let flat = flatten(&DocState::new(8, 8), &src);
    let png = decode(&encode(&flat, &ExportOptions::new(ExportFormat::Png)).unwrap());
    // the render composites premultiplied: a half-transparent value may move by 1
    let p = png.get_pixel(3, 3).0;
    assert!(
        p[3] == 128 && p[0].abs_diff(200) <= 1 && p[1].abs_diff(100) <= 1 && p[2] == 0,
        "{p:?}"
    );
    let mut o = ExportOptions::new(ExportFormat::Png);
    o.flatten = true;
    o.background = [0, 0, 0];
    let flat_png = decode(&encode(&flat, &o).unwrap());
    assert_eq!(flat_png.get_pixel(3, 3).0, [100, 50, 0, 255]);
    let jpg = decode(&encode(&flat, &ExportOptions::new(ExportFormat::Jpeg)).unwrap());
    let p = jpg.get_pixel(3, 3).0;
    assert!(p[3] == 255 && p[0].abs_diff(228) <= 6, "on white: {p:?}");
}

#[test]
fn format_from_extension() {
    assert_eq!(ExportFormat::from_ext("JPG"), Some(ExportFormat::Jpeg));
    assert_eq!(ExportFormat::from_ext("tiff"), Some(ExportFormat::Tiff));
    assert_eq!(ExportFormat::from_ext("gif"), None);
}
