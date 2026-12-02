//! Windows.Media.Ocr on text drawn with GDI (Segoe UI). SKIPPED when Windows has no
//! OCR language (some server images).

use snapix_win::Kind;
use snapix_win::ocr::{self, recognize};
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

/// Black text on white, `px` high, straight RGBA.
fn render(text: &str, px: i32, w: i32, h: i32, at: (i32, i32)) -> Vec<u8> {
    // SAFETY: a memory DC and bitmap made, read and released here.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        SelectObject(dc, dib.into());
        std::ptr::write_bytes(bits as *mut u8, 255, (w * h * 4) as usize);
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0));
        let mut r = RECT {
            left: at.0,
            top: at.1,
            right: w,
            bottom: h,
        };
        let mut t: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(dc, &mut t, &mut r, DT_NOPREFIX);
        let mut v = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        for p in v.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        v
    }
}

/// Nearest-neighbour reduction (enough for a test).
fn nearest(src: &[u8], (w, h): (u32, u32), (nw, nh): (u32, u32)) -> Vec<u8> {
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = (x * w / nw, y * h / nh);
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * nw + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    out
}

fn available(r: &snapix_win::Result<Vec<ocr::Line>>) -> bool {
    match r {
        Err(e) if e.kind == Kind::OcrLanguageMissing => {
            println!("SKIPPED: no OCR language in Windows");
            false
        }
        _ => true,
    }
}

#[test]
fn reads_ui_text_with_word_boxes() {
    ocr::init();
    let img = render("Snapix captures the screen", 28, 700, 80, (10, 20));
    let r = recognize(&img, 700, 80, nearest);
    if !available(&r) {
        return;
    }
    let lines = r.unwrap();
    let text = ocr::text(&lines);
    assert!(text.contains("captures") && text.contains("screen"), "{text:?}");
    let w = lines
        .iter()
        .flat_map(|l| &l.words)
        .find(|w| w.text == "screen")
        .expect("word box");
    assert!(w.rect.0 > 200.0 && w.rect.1 >= 10.0 && w.rect.1 < 40.0, "{:?}", w.rect);
}

#[test]
fn images_above_the_ocr_limit_are_scaled_down_not_refused() {
    ocr::init();
    // wider than MaxImageDimension (10000 px on Windows 11)
    let (w, h) = (12000, 200);
    let img = render("Overview", 120, w, h, (9000, 20));
    let r = recognize(&img, w as u32, h as u32, nearest);
    if !available(&r) {
        return;
    }
    let lines = r.unwrap();
    let word = lines
        .iter()
        .flat_map(|l| &l.words)
        .find(|w| w.text.contains("Overview"))
        .expect("read after scaling");
    assert!(
        word.rect.0 > 8500.0,
        "rectangle back in the original's pixels: {:?}",
        word.rect
    );
}
