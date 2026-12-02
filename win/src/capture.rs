//! Screenshot capture of every monitor: DXGI Desktop Duplication on a D3D11 device kept per
//! adapter (7 ms p95 per 1440p monitor), GDI `BitBlt` when DDA fails (remote sessions,
//! secure desktop, unsupported adapter).
//!
//! The first frame after `DuplicateOutput` has `LastPresentTime = 0`
//! and is **all black**; the image arrives 8–10 ms later. A frame is accepted only with
//! `LastPresentTime != 0`, waiting at most `FIRST_FRAME`.

use crate::error::{Error, Kind, Result};
use snapix_core::desktop::{Desktop, Frame, Monitor, Rotation};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::Interface;

const FIRST_FRAME: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Dda,
    Gdi,
}

struct Output {
    monitor: isize,
    output: IDXGIOutput1,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

/// Holds one D3D11 device per adapter that drives a monitor. Not `Sync`: use it from one thread
/// (the capture worker).
pub struct Capturer {
    outputs: Vec<Output>,
}

fn outputs() -> Vec<Output> {
    let mut v = Vec::new();
    // SAFETY: COM calls on objects created here; failures skip the adapter or output.
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return v;
        };
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            i += 1;
            let mut j = 0;
            let mut dev: Option<(ID3D11Device, ID3D11DeviceContext)> = None;
            while let Ok(o) = a.EnumOutputs(j) {
                j += 1;
                let Ok(desc) = o.GetDesc() else { continue };
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                if dev.is_none() {
                    let (mut d, mut c) = (None, None);
                    let created = D3D11CreateDevice(
                        &a,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut d),
                        None,
                        Some(&mut c),
                    );
                    match (created, d, c) {
                        (Ok(()), Some(d), Some(c)) => dev = Some((d, c)),
                        (r, _, _) => {
                            log::warn!("D3D11 device for an adapter: {r:?}");
                            break;
                        }
                    }
                }
                let (Some((d, c)), Ok(o1)) = (&dev, o.cast::<IDXGIOutput1>()) else {
                    continue;
                };
                v.push(Output {
                    monitor: desc.Monitor.0 as isize,
                    output: o1,
                    device: d.clone(),
                    context: c.clone(),
                });
            }
        }
    }
    v
}

fn rotation(r: DXGI_MODE_ROTATION) -> Rotation {
    match r {
        DXGI_MODE_ROTATION_ROTATE90 => Rotation::R90,
        DXGI_MODE_ROTATION_ROTATE180 => Rotation::R180,
        DXGI_MODE_ROTATION_ROTATE270 => Rotation::R270,
        _ => Rotation::R0,
    }
}

/// GPU texture → tightly packed BGRA in memory.
fn readback(d: &ID3D11Device, c: &ID3D11DeviceContext, tex: &ID3D11Texture2D) -> Result<Frame> {
    // SAFETY: a staging copy of `tex`, mapped for reading and unmapped before returning.
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut desc);
        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(Error {
                kind: Kind::Unsupported,
                hresult: 0,
                context: format!("desktop format {:?} (HDR?)", desc.Format),
            });
        }
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        let mut staging = None;
        d.CreateTexture2D(&desc, None, Some(&mut staging))
            .map_err(|e| Error::new(e, "CreateTexture2D staging"))?;
        let staging = staging.expect("created");
        c.CopyResource(&staging, tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        c.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))
            .map_err(|e| Error::new(e, "Map staging"))?;
        let (w, h) = (desc.Width as usize, desc.Height as usize);
        let mut f = Frame::new(desc.Width, desc.Height);
        for y in 0..h {
            let src = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w * 4);
            f.bgra[y * w * 4..(y + 1) * w * 4].copy_from_slice(src);
        }
        c.Unmap(&staging, 0);
        Ok(f)
    }
}

fn dda(o: &Output, m: &Monitor) -> Result<Frame> {
    // SAFETY: COM calls on our objects; every acquired frame is released.
    unsafe {
        let dup = o
            .output
            .DuplicateOutput(&o.device)
            .map_err(|e| Error::new(e, format!("DuplicateOutput {}", m.name)))?;
        let rot = rotation(dup.GetDesc().Rotation);
        let deadline = Instant::now() + FIRST_FRAME;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            dup.AcquireNextFrame(left.as_millis().max(1) as u32, &mut info, &mut res)
                .map_err(|e| Error::new(e, format!("AcquireNextFrame {}", m.name)))?;
            if info.LastPresentTime == 0 {
                // pointer-only update: the surface is not the desktop image yet (S1b: black)
                let _ = dup.ReleaseFrame();
                if Instant::now() >= deadline {
                    return Err(Error {
                        kind: Kind::Unsupported,
                        hresult: 0,
                        context: format!("no desktop image from DDA within {FIRST_FRAME:?} on {}", m.name),
                    });
                }
                continue;
            }
            let tex: std::result::Result<ID3D11Texture2D, _> = res.expect("acquired").cast();
            let frame = tex
                .map_err(|e| Error::new(e, "desktop resource"))
                .and_then(|t| readback(&o.device, &o.context, &t));
            let _ = dup.ReleaseFrame();
            let frame = frame?.upright(rot);
            if (frame.w, frame.h) != (m.rect.w, m.rect.h) {
                return Err(Error {
                    kind: Kind::MonitorChanged,
                    hresult: 0,
                    context: format!(
                        "DDA frame {}x{} for {} {:?} (rotation {rot:?})",
                        frame.w, frame.h, m.name, m.rect
                    ),
                });
            }
            return Ok(frame);
        }
    }
}

/// `BitBlt` of the monitor's rectangle from the screen (layered windows included).
pub fn gdi(m: &Monitor) -> Result<Frame> {
    let (w, h) = (m.rect.w as i32, m.rect.h as i32);
    // SAFETY: GDI objects created and released here; the DIB's bits are read while it exists.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(Error::last("GetDC screen"));
        }
        let mem = CreateCompatibleDC(Some(screen));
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
        let result = match CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(dib) => {
                let old = SelectObject(mem, dib.into());
                let r = BitBlt(mem, 0, 0, w, h, Some(screen), m.rect.x, m.rect.y, SRCCOPY | CAPTUREBLT)
                    .map_err(|e| Error::new(e, format!("BitBlt {}", m.name)))
                    .map(|()| Frame {
                        w: m.rect.w,
                        h: m.rect.h,
                        bgra: std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec(),
                    });
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
                r
            }
            Err(e) => Err(Error::new(e, "CreateDIBSection")),
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result
    }
}

/// Draw the current mouse pointer into `f`, the frame of the monitor whose top-left corner is
/// `origin` (virtual-desktop pixels). Nothing when the pointer is hidden or on another monitor.
pub fn draw_cursor(f: &mut Frame, origin: (i32, i32)) {
    use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo};
    let mut ci = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: CURSORINFO with its size set.
    if unsafe { GetCursorInfo(&mut ci) }.is_err() || ci.flags.0 & CURSOR_SHOWING.0 == 0 {
        return;
    }
    draw_icon(
        f,
        windows::Win32::UI::WindowsAndMessaging::HICON(ci.hCursor.0),
        (ci.ptScreenPos.x - origin.0, ci.ptScreenPos.y - origin.1),
    );
}

/// `DrawIconEx` of a cursor whose hot spot is at `at` (frame pixels), through a DIB of the frame.
pub fn draw_icon(f: &mut Frame, icon: windows::Win32::UI::WindowsAndMessaging::HICON, at: (i32, i32)) {
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, GetIconInfo, ICONINFO};
    // SAFETY: GDI objects created and released here; the DIB's bits are the frame's size.
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(icon, &mut info).is_err() {
            return;
        }
        let (hx, hy) = (info.xHotspot as i32, info.yHotspot as i32);
        for b in [info.hbmColor, info.hbmMask] {
            if !b.is_invalid() {
                let _ = DeleteObject(b.into());
            }
        }
        let (x, y) = (at.0 - hx, at.1 - hy);
        if x >= f.w as i32 || y >= f.h as i32 || x + 256 < 0 || y + 256 < 0 {
            return;
        }
        let mem = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: f.w as i32,
                biHeight: -(f.h as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(dib) = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let n = f.bgra.len();
            std::ptr::copy_nonoverlapping(f.bgra.as_ptr(), bits as *mut u8, n);
            let old = SelectObject(mem, dib.into());
            if DrawIconEx(mem, x, y, icon, 0, 0, 0, None, DI_NORMAL).is_ok() {
                std::ptr::copy_nonoverlapping(bits as *const u8, f.bgra.as_mut_ptr(), n);
            }
            SelectObject(mem, old);
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(mem);
    }
}

impl Capturer {
    /// Creates the D3D11 devices (~40 ms per adapter): call it on the capture worker at start-up.
    pub fn new() -> Capturer {
        let outputs = outputs();
        log::info!("capture: {} DDA output(s)", outputs.len());
        Capturer { outputs }
    }

    /// One upright frame per monitor of `d` (same order), and the backend each one used.
    pub fn capture(&mut self, d: &Desktop) -> Result<Vec<(Frame, Backend)>> {
        if d.monitors
            .iter()
            .any(|m| !self.outputs.iter().any(|o| o.monitor == m.handle))
        {
            // a monitor was added or the layout changed since the devices were made
            self.outputs = outputs();
        }
        let mut frames = Vec::with_capacity(d.monitors.len());
        for m in &d.monitors {
            let dda = match self.outputs.iter().find(|o| o.monitor == m.handle) {
                Some(o) => dda(o, m),
                None => Err(Error {
                    kind: Kind::Unsupported,
                    hresult: 0,
                    context: format!("no DDA output for {}", m.name),
                }),
            };
            match dda {
                Ok(f) => frames.push((f, Backend::Dda)),
                Err(e) => {
                    log::warn!("DDA failed, using GDI: {e}");
                    if e.kind == Kind::DeviceLost || e.kind == Kind::MonitorChanged {
                        self.outputs = outputs();
                    }
                    frames.push((gdi(m)?, Backend::Gdi));
                }
            }
        }
        Ok(frames)
    }
}

impl Default for Capturer {
    fn default() -> Self {
        Self::new()
    }
}
