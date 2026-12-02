//! Clipboard payloads of an image: PNG (registered "PNG" format, keeps transparency) and CF_DIBV5
//! (what most Windows programs read). Byte building only; `snapix-win` puts them on the clipboard.

use crate::desktop::Frame;

/// PNG, 8-bit RGBA, sRGB chunk, fast compression (the clipboard is on the capture path).
pub fn png(f: &Frame) -> Result<Vec<u8>, String> {
    let mut rgba = f.bgra.clone();
    for p in rgba.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, f.w, f.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// CF_DIBV5: BITMAPV5HEADER + 32-bit BGRA bottom-up, alpha mask, `LCS_sRGB`.
pub fn dibv5(f: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(124 + f.bgra.len());
    let mut le = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    le(124); // bV5Size
    le(f.w);
    le(f.h); // > 0: bottom-up, what most readers expect
    le(1 | (32 << 16)); // planes = 1, bit count = 32
    le(3); // BI_BITFIELDS
    le(u32::try_from(f.w as u64 * f.h as u64 * 4).unwrap_or(0));
    le(2835); // 72 dpi
    le(2835);
    le(0); // colours used
    le(0); // important
    le(0x00FF_0000); // red mask
    le(0x0000_FF00);
    le(0x0000_00FF);
    le(0xFF00_0000); // alpha
    le(0x7352_4742); // LCS_sRGB
    for _ in 0..9 {
        le(0); // endpoints
    }
    le(0); // gamma
    le(0);
    le(0);
    le(4); // LCS_GM_IMAGES
    le(0); // profile data
    le(0); // profile size
    le(0); // reserved
    debug_assert_eq!(out.len(), 124);
    for row in f.bgra.chunks_exact(f.w as usize * 4).rev() {
        out.extend_from_slice(row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Frame {
        // 2x2: blue, green / red, half-transparent white (BGRA)
        Frame {
            w: 2,
            h: 2,
            bgra: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128],
        }
    }

    #[test]
    fn png_round_trip_keeps_pixels_and_alpha() {
        let bytes = png(&sample()).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 2));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(
            &buf[..16],
            &[0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 128]
        );
    }

    #[test]
    fn dibv5_header_and_bottom_up_rows() {
        let d = dibv5(&sample());
        assert_eq!(d.len(), 124 + 16);
        assert_eq!(u32::from_le_bytes(d[0..4].try_into().unwrap()), 124);
        assert_eq!(
            i32::from_le_bytes(d[8..12].try_into().unwrap()),
            2,
            "positive height = bottom-up"
        );
        assert_eq!(
            &d[124..132],
            &[0, 0, 255, 255, 255, 255, 255, 128],
            "first stored row = bottom row"
        );
        assert_eq!(&d[132..140], &[255, 0, 0, 255, 0, 255, 0, 255]);
    }
}
