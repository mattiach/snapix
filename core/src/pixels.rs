//! Source pixels of a document: straight RGBA, 8 or 16 bit. Captures are always 8-bit sRGB; the
//! editing core handles both.

#[derive(Clone, Debug)]
pub enum Pixels {
    Rgba8(Vec<u8>),
    Rgba16(Vec<u16>),
}

/// 8-bit straight RGBA (16-bit values rounded: v · 255 / 65535).
pub fn rgba8(px: Pixels) -> Vec<u8> {
    match px {
        Pixels::Rgba8(v) => v,
        Pixels::Rgba16(v) => v.iter().map(|&s| ((s as u32 * 255 + 32767) / 65535) as u8).collect(),
    }
}
