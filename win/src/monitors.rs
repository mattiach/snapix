//! The monitors of the virtual desktop, in physical pixels (the process is PMv2-aware).

use crate::error::{Error, Result};
use snapix_core::desktop::{Desktop, Monitor, Rect, Rotation};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::{BOOL, PCWSTR};

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<HMONITOR>` passed by `desktop` for this synchronous call.
    unsafe { (*(data.0 as *mut Vec<HMONITOR>)).push(m) };
    TRUE
}

fn rotation(device: &[u16]) -> Rotation {
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: NUL-terminated device name from MONITORINFOEXW; `dm` sized as declared.
    let ok = unsafe { EnumDisplaySettingsW(PCWSTR(device.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool();
    if !ok {
        return Rotation::R0;
    }
    // SAFETY: the display variant of the union is the one EnumDisplaySettingsW fills.
    match unsafe { dm.Anonymous1.Anonymous2.dmDisplayOrientation } {
        DMDO_90 => Rotation::R90,
        DMDO_180 => Rotation::R180,
        DMDO_270 => Rotation::R270,
        _ => Rotation::R0,
    }
}

pub fn desktop() -> Result<Desktop> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes into `handles`, alive for the call.
    if !unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize)) }.as_bool() {
        return Err(Error::last("EnumDisplayMonitors"));
    }
    let mut monitors = Vec::new();
    for h in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: MONITORINFOEXW with its size set, for a handle just enumerated.
        if !unsafe { GetMonitorInfoW(h, &mut info as *mut _ as *mut MONITORINFO) }.as_bool() {
            continue; // disconnected meanwhile
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        // SAFETY: plain query; on failure the defaults (100 %) stay.
        let _ = unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
        let r = info.monitorInfo.rcMonitor;
        let n = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        monitors.push(Monitor {
            name: String::from_utf16_lossy(&info.szDevice[..n]),
            handle: h.0 as isize,
            rect: Rect::from_ltrb(r.left, r.top, r.right, r.bottom),
            scale: dx as f32 / 96.0,
            rotation: rotation(&info.szDevice),
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    if monitors.is_empty() {
        return Err(Error {
            kind: crate::Kind::MonitorChanged,
            hresult: 0,
            context: "no monitor".into(),
        });
    }
    Ok(Desktop { monitors })
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_machine_has_a_primary_monitor_at_the_origin() {
        // needs the PMv2 manifest of the app for physical sizes; the test exe is not PMv2, so only
        // the topology is checked here
        let d = super::desktop().unwrap();
        let p = d.monitors.iter().find(|m| m.primary).expect("a primary monitor");
        assert_eq!((p.rect.x, p.rect.y), (0, 0));
        assert!(
            d.monitors
                .iter()
                .all(|m| !m.rect.is_empty() && m.scale >= 1.0 && m.name.starts_with(r"\\.\"))
        );
    }
}
