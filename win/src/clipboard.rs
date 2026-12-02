//! Images on the clipboard: PNG + CF_DIBV5 in one transaction. A `private` copy (the
//! raw capture, before any redaction) also carries the formats Windows documents for leaving
//! an item out of clipboard history and cloud sync (ARCHITECTURE.md, "Clipboard and privacy").
//! They do **not** hide it from other programs reading the clipboard.

use crate::error::{Error, Kind, Result};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

const CF_DIBV5: u32 = 17;
pub const CF_HDROP: u32 = 15;

/// `DROPFILES` + NUL-terminated UTF-16 paths + a final NUL (CF_HDROP).
pub fn hdrop_bytes(files: &[std::path::PathBuf]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let mut out = Vec::new();
    out.extend_from_slice(&20u32.to_le_bytes()); // pFiles: offset of the list
    out.extend_from_slice(&[0u8; 8]); // pt
    out.extend_from_slice(&0u32.to_le_bytes()); // fNC
    out.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for f in files {
        for c in f.as_os_str().encode_wide().chain([0]) {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn format(name: PCWSTR) -> u32 {
    // SAFETY: constant NUL-terminated name.
    unsafe { RegisterClipboardFormatW(name) }
}

pub fn png_format() -> u32 {
    format(w!("PNG"))
}

/// The open clipboard for this scope, owned by a message-only window of the calling thread
/// (`EmptyClipboard` needs an owner for `SetClipboardData` to work on a worker thread).
struct Open {
    owner: HWND,
}

impl Open {
    fn new() -> Result<Open> {
        // SAFETY: a system window class; destroyed in Drop.
        let owner = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map_err(|e| Error::new(e, "clipboard owner window"))?;
        // another program may hold the clipboard for a moment: 20 tries over ~200 ms
        for _ in 0..20 {
            // SAFETY: our window, this thread.
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Open { owner });
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // SAFETY: our window.
        unsafe {
            let _ = DestroyWindow(owner);
        }
        Err(Error {
            kind: Kind::ClipboardBusy,
            hresult: 0,
            context: "OpenClipboard".into(),
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by this thread; nothing is delayed-rendered, so the data stays after the
        // owner window is destroyed.
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.owner);
        }
    }
}

fn global(bytes: &[u8]) -> Result<HGLOBAL> {
    // SAFETY: a block of the requested size, written within it.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|e| Error::new(e, "GlobalAlloc"))?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return Err(Error::last("GlobalLock"));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}

/// Replace the clipboard with an image. `file`: the same image as a file (CF_HDROP: paste as a
/// file in Explorer, chats, mail). `private`: keep it out of Win+V history and cloud sync.
pub fn set_image(png: &[u8], dibv5: &[u8], file: Option<&std::path::Path>, private: bool) -> Result<()> {
    let _open = Open::new()?;
    let zero = 0u32.to_le_bytes();
    let hdrop = file.map(|f| hdrop_bytes(&[f.to_path_buf()]));
    let mut items: Vec<(u32, &[u8])> = vec![(png_format(), png), (CF_DIBV5, dibv5)];
    if let Some(h) = &hdrop {
        items.push((CF_HDROP, h));
    }
    if private {
        items.push((format(w!("ExcludeClipboardContentFromMonitorProcessing")), &zero));
        items.push((format(w!("CanIncludeInClipboardHistory")), &zero));
        items.push((format(w!("CanUploadToCloudClipboard")), &zero));
    }
    // SAFETY: clipboard open by this thread; on success the system owns each handle.
    unsafe {
        EmptyClipboard().map_err(|e| Error::new(e, "EmptyClipboard"))?;
        for (fmt, data) in items {
            let h = global(data)?;
            if let Err(e) = SetClipboardData(fmt, Some(HANDLE(h.0))) {
                let _ = GlobalFree(Some(h));
                return Err(Error::new(e, format!("SetClipboardData {fmt}")));
            }
        }
    }
    Ok(())
}

/// The formats on the clipboard now (tests and diagnostics).
pub fn formats() -> Result<Vec<u32>> {
    let _open = Open::new()?;
    let mut v = Vec::new();
    let mut f = 0;
    loop {
        // SAFETY: clipboard open by this thread.
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        v.push(f);
    }
    Ok(v)
}

const CF_UNICODETEXT: u32 = 13;

/// Text on the clipboard (CF_UNICODETEXT), replacing its content.
pub fn set_text(text: &str) -> Result<()> {
    let _open = Open::new()?;
    let utf16: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // SAFETY: clipboard open by this thread; on success the system owns the handle.
    unsafe {
        EmptyClipboard().map_err(|e| Error::new(e, "EmptyClipboard"))?;
        let h = global(&utf16)?;
        if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(Error::new(e, "SetClipboardData text"));
        }
    }
    Ok(())
}

/// The clipboard's text, if it has any.
pub fn text() -> Option<String> {
    let _open = Open::new().ok()?;
    // SAFETY: clipboard open by this thread; the handle is locked only while it is read.
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT).ok()?;
        let g = HGLOBAL(h.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let n = windows::Win32::System::Memory::GlobalSize(g) / 2;
        let s = std::slice::from_raw_parts(p, n);
        let end = s.iter().position(|c| *c == 0).unwrap_or(n);
        let t = String::from_utf16_lossy(&s[..end]);
        let _ = GlobalUnlock(g);
        Some(t)
    }
}
