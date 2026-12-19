//! The top-level windows a capture can select, in z-order (topmost first), with their DWM frame
//! bounds (without the shadow). Left out: hidden, minimized, cloaked (other virtual desktops,
//! suspended UWP), click-through overlays (`WS_EX_TRANSPARENT`, e.g. game overlays covering the
//! screen), the desktop itself, and our own windows.

use snapix_core::desktop::Rect;
use snapix_core::pick::WindowInfo;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetRegionData, GetWindowRgn, NULLREGION, RGNDATAHEADER};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<HWND>` of `windows`, alive for the synchronous enumeration.
    unsafe { (*(data.0 as *mut Vec<HWND>)).push(h) };
    TRUE
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: buffer with its length.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Frame bounds of one window if it can be selected.
pub fn selectable(h: HWND, exclude_pid: u32) -> Option<Rect> {
    // SAFETY: queries on a window handle; a window destroyed meanwhile just fails them.
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let ex_style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex_style & WS_EX_TRANSPARENT.0 != 0 {
            return None;
        }
        if ex_style & WS_EX_LAYERED.0 != 0 {
            let mut alpha = 255u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
            if GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok()
                && flags.0 & LWA_ALPHA.0 != 0
                && alpha == 0
            {
                return None;
            }
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if exclude_pid != 0 && pid == exclude_pid {
            return None;
        }
        if matches!(class(h).as_str(), "Progman" | "WorkerW") {
            return None;
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as _,
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            GetWindowRect(h, &mut r).ok()?;
        }
        let rect = Rect::from_ltrb(r.left, r.top, r.right, r.bottom);
        (!rect.is_empty()).then_some(rect)
    }
}

/// Copy an explicit window region while the desktop is still visible. Windows often returns no
/// region for ordinary rectangular windows, in which case the DWM frame remains the fallback.
fn hit_regions(h: HWND, frame: Rect) -> Option<Vec<Rect>> {
    use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
    // SAFETY: the region and buffers are owned here. RGNDATA contains a header followed by RECTs.
    unsafe {
        let mut origin = RECT::default();
        GetWindowRect(h, &mut origin).ok()?;
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_invalid() {
            return None;
        }
        let result = (|| {
            let kind = GetWindowRgn(h, region);
            if kind.0 == 0 {
                return None;
            }
            if kind == NULLREGION {
                return Some(Vec::new());
            }
            let size = GetRegionData(region, 0, None) as usize;
            if !(size_of::<RGNDATAHEADER>()..=1_048_576).contains(&size) {
                return None;
            }
            let mut buf = vec![0u32; size.div_ceil(4)];
            if GetRegionData(region, size as u32, Some(buf.as_mut_ptr() as _)) as usize != size {
                return None;
            }
            let header = &*(buf.as_ptr() as *const RGNDATAHEADER);
            let start = header.dwSize as usize;
            let count = header.nCount as usize;
            if start < size_of::<RGNDATAHEADER>() || count > size.saturating_sub(start) / size_of::<RECT>() {
                return None;
            }
            let rects = (0..count)
                .filter_map(|i| {
                    let r = std::ptr::read_unaligned(
                        (buf.as_ptr() as *const u8).add(start + i * size_of::<RECT>()) as *const RECT
                    );
                    let rect = Rect::from_ltrb(
                        r.left + origin.left,
                        r.top + origin.top,
                        r.right + origin.left,
                        r.bottom + origin.top,
                    );
                    rect.intersect(&frame)
                })
                .collect();
            Some(rects)
        })();
        let _ = DeleteObject(HGDIOBJ(region.0));
        result
    }
}

/// No show/hide animation for one of our windows (DWM's zoom-and-fade). The capture overlay shows
/// the frozen screen: animated, the screen seemed to zoom; it must appear at once.
pub fn no_transitions(hwnd: isize) {
    use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    let on = TRUE;
    // SAFETY: our own window; a BOOL with its size.
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(hwnd as _),
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &on as *const _ as _,
            size_of::<BOOL>() as u32,
        );
    }
}

/// Dark native popup menus for this process (the editor's submenus, the tray menu), matching the
/// dark UI: muda draws only the menu bar. uxtheme's `SetPreferredAppMode(ForceDark)` and
/// `FlushMenuThemes`, exported by ordinal only (undocumented; Explorer and Notepad use them).
/// Missing on a Windows that lacks them: the menus stay light, nothing else changes.
pub fn dark_menus() {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{PCSTR, w};
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;
    const FORCE_DARK: i32 = 2;
    // SAFETY: uxtheme stays loaded for the process (never freed); each function is called with
    // the signature it has had since Windows 10 1903, and only if the ordinal exists.
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        if let Some(f) = GetProcAddress(lib, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(FORCE_DARK);
        }
        if let Some(f) = GetProcAddress(lib, PCSTR(FLUSH_MENU_THEMES as *const u8)) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

/// Selectable windows, topmost first. `exclude_pid`: our process (0 = none, in tests).
pub fn windows(exclude_pid: u32) -> Vec<WindowInfo> {
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `all`.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter_map(|h| {
            selectable(h, exclude_pid).map(|rect| {
                WindowInfo {
                    rect,
                    hwnd: h.0 as isize,
                    hit_regions: hit_regions(h, rect),
                }
            })
        })
        .collect()
}
