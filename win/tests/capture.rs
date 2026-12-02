//! Capture, window list and clipboard against the real desktop (needs an interactive session;
//! prints SKIPPED without one). The clipboard test replaces the clipboard: it runs only with
//! `SNAPIX_TEST_CLIPBOARD=1` (CI sets it).

use snapix_core::desktop::{Frame, Rect};
use snapix_win::capture::{Backend, Capturer, gdi};
use snapix_win::{clipboard, monitors, toplevel};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn pmv2() {
    // as the app's manifest does; physical pixels everywhere (first call wins, later ones fail)
    // SAFETY: a process-wide setting with a constant context.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn interactive() -> bool {
    let ok = monitors::desktop().is_ok();
    if !ok {
        println!("SKIPPED: no interactive desktop");
    }
    ok
}

fn differing(a: &Frame, b: &Frame) -> f64 {
    let n = a
        .bgra
        .chunks_exact(4)
        .zip(b.bgra.chunks_exact(4))
        .filter(|(p, q)| (0..3).any(|k| p[k].abs_diff(q[k]) > 8))
        .count();
    n as f64 / (a.w as f64 * a.h as f64)
}

#[test]
fn every_monitor_is_captured_at_its_size_and_matches_gdi() {
    pmv2();
    if !interactive() {
        return;
    }
    let d = monitors::desktop().unwrap();
    let mut c = Capturer::new();
    let first = c.capture(&d).unwrap();
    let t = Instant::now();
    let frames = c.capture(&d).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("capture of {} monitor(s), devices warm: {ms:.1} ms", d.monitors.len());
    assert!(ms < 500.0, "{ms} ms");
    for ((m, (f, backend)), _) in d.monitors.iter().zip(&frames).zip(&first) {
        assert_eq!((f.w, f.h), (m.rect.w, m.rect.h), "{}", m.name);
        // CI runners have no local display session: there GDI is the expected fallback
        if std::env::var("CI").is_err() {
            assert_eq!(*backend, Backend::Dda, "{}: DDA expected on a local session", m.name);
        }
        let black = f.bgra.chunks_exact(4).filter(|p| p[..3] == [0, 0, 0]).count() as f64 / (f.w as f64 * f.h as f64);
        assert!(black < 0.99, "{}: the frame is black (first DDA frame taken?)", m.name);
        assert!(
            agrees_with_gdi(&mut c, &d, m),
            "{}: DDA and GDI disagree on a still screen",
            m.name
        );
    }
}

/// DDA and GDI see the same screen. The two captures are milliseconds apart, so moving content
/// (a video) makes them differ for real: up to 5 tries; if two GDI captures in a row differ as
/// much, the screen is changing and nothing can be compared (true, reported).
fn agrees_with_gdi(c: &mut Capturer, d: &snapix_core::desktop::Desktop, m: &snapix_core::desktop::Monitor) -> bool {
    let i = d.monitors.iter().position(|x| x == m).unwrap();
    for attempt in 1..=5 {
        let g0 = gdi(m).unwrap();
        let dda = c.capture(d).unwrap().swap_remove(i).0;
        let g1 = gdi(m).unwrap();
        let diff = differing(&dda, &g0).min(differing(&dda, &g1));
        println!(
            "{}: try {attempt}: DDA vs GDI {:.2} % pixels differ",
            m.name,
            diff * 100.0
        );
        if diff < 0.3 {
            return true;
        }
        if differing(&g0, &g1) > 0.3 {
            println!("SKIPPED comparison on {}: the screen content is moving", m.name);
            return true;
        }
    }
    false
}

struct TestWindow(HWND);

impl TestWindow {
    fn new(r: Rect, ex: WINDOW_EX_STYLE) -> TestWindow {
        // SAFETY: a window of a system class owned by this test, destroyed on drop.
        let h = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | ex,
                w!("STATIC"),
                w!("snapix test"),
                WS_POPUP | WS_VISIBLE,
                r.x,
                r.y,
                r.w as i32,
                r.h as i32,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        TestWindow(h)
    }

    fn listed(&self, exclude_pid: u32) -> Option<Rect> {
        toplevel::windows(exclude_pid)
            .into_iter()
            .find(|w| w.hwnd == self.0.0 as isize)
            .map(|w| w.rect)
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: the window this test created.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

#[test]
fn window_list_filters() {
    pmv2();
    if !interactive() {
        return;
    }
    let r = Rect::new(40, 40, 320, 180);
    let w = TestWindow::new(r, WINDOW_EX_STYLE::default());
    assert_eq!(w.listed(0), Some(r), "visible popup listed with its bounds");
    assert_eq!(
        toplevel::windows(0)
            .iter()
            .position(|x| x.hwnd == w.0.0 as isize)
            .map(|i| i < 3),
        Some(true),
        "topmost: near the front of the z-order"
    );
    assert_eq!(w.listed(std::process::id()), None, "our own windows are left out");

    // SAFETY: the test's own window.
    unsafe {
        let _ = ShowWindow(w.0, SW_MINIMIZE);
    }
    assert_eq!(w.listed(0), None, "minimized");
    // SAFETY: the test's own window.
    unsafe {
        let _ = ShowWindow(w.0, SW_RESTORE);
        let on: windows::core::BOOL = TRUE;
        DwmSetWindowAttribute(w.0, DWMWA_CLOAK, &on as *const _ as _, 4).unwrap();
    }
    assert_eq!(w.listed(0), None, "cloaked");

    let t = TestWindow::new(r, WS_EX_TRANSPARENT | WS_EX_LAYERED);
    assert_eq!(t.listed(0), None, "click-through overlay");

    // partly off-screen windows keep their real bounds; the picker clips them
    let off = TestWindow::new(Rect::new(-200, 100, 400, 100), WINDOW_EX_STYLE::default());
    assert_eq!(off.listed(0), Some(Rect::new(-200, 100, 400, 100)));
}

#[test]
fn the_cursor_is_drawn_at_its_hot_spot() {
    let mut f = Frame::new(64, 64);
    // SAFETY: a shared system cursor, never destroyed.
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW).unwrap() };
    snapix_win::capture::draw_icon(&mut f, HICON(arrow.0), (20, 20));
    let changed: Vec<(u32, u32)> = (0..64)
        .flat_map(|y| (0..64).map(move |x| (x, y)))
        .filter(|&(x, y)| f.pixel(x, y)[..3] != [0, 0, 0])
        .collect();
    assert!(!changed.is_empty(), "the arrow was drawn");
    // the arrow's hot spot is its tip, top-left: everything drawn is at or below/right of it
    assert!(
        changed.iter().all(|&(x, y)| x >= 19 && y >= 19),
        "{:?}",
        &changed[..changed.len().min(5)]
    );
    // off the frame: nothing happens, no panic
    let mut g = Frame::new(8, 8);
    snapix_win::capture::draw_icon(&mut g, HICON(arrow.0), (-500, -500));
    assert!(g.bgra.iter().all(|b| *b == 0));
}

#[test]
fn clipboard_image_with_privacy_formats() {
    if std::env::var("SNAPIX_TEST_CLIPBOARD").as_deref() != Ok("1") {
        println!("SKIPPED: set SNAPIX_TEST_CLIPBOARD=1 (replaces the clipboard)");
        return;
    }
    let f = Frame {
        w: 2,
        h: 1,
        bgra: vec![0, 0, 255, 255, 255, 0, 0, 255],
    };
    let png = snapix_core::clip::png(&f).unwrap();
    let dib = snapix_core::clip::dibv5(&f);
    // SAFETY: registering a format name (a static wide string).
    let reg = |n: windows::core::PCWSTR| unsafe { windows::Win32::System::DataExchange::RegisterClipboardFormatW(n) };
    let private = [
        reg(w!("ExcludeClipboardContentFromMonitorProcessing")),
        reg(w!("CanIncludeInClipboardHistory")),
        reg(w!("CanUploadToCloudClipboard")),
    ];
    clipboard::set_image(&png, &dib, None, true).unwrap();
    let fm = clipboard::formats().unwrap();
    assert!(fm.contains(&clipboard::png_format()) && fm.contains(&17), "{fm:?}");
    assert!(!fm.contains(&clipboard::CF_HDROP), "no file given, no CF_HDROP");
    assert!(
        private.iter().all(|p| fm.contains(p)),
        "privacy formats present: {fm:?}"
    );
    let file = std::env::temp_dir().join("snapix test clip.png");
    std::fs::write(&file, &png).unwrap();
    clipboard::set_image(&png, &dib, Some(&file), false).unwrap();
    let fm = clipboard::formats().unwrap();
    assert!(
        private.iter().all(|p| !fm.contains(p)),
        "a normal copy has none: {fm:?}"
    );
    assert!(fm.contains(&clipboard::CF_HDROP), "the file is offered too: {fm:?}");
    let _ = std::fs::remove_file(&file);
}

#[test]
fn hdrop_layout() {
    let b = clipboard::hdrop_bytes(&[std::path::PathBuf::from(r"C:\a b.png")]);
    assert_eq!(u32::from_le_bytes(b[0..4].try_into().unwrap()), 20, "list offset");
    assert_eq!(u32::from_le_bytes(b[16..20].try_into().unwrap()), 1, "wide paths");
    let names: Vec<u16> = b[20..]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    assert_eq!(String::from_utf16_lossy(&names), "C:\\a b.png\0\0");
}
