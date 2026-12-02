//! Notification-area icon (`Shell_NotifyIconW`, version 4) and its context menu.

use crate::error::{Error, Result};
use crate::host::WM_TRAY;
use crate::wide;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

const ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    tip: String,
}

/// The exe's icon (resource ordinal 1) at the small-icon size for the system DPI; the generic
/// application icon if there is none (test executables).
fn load_icon() -> HICON {
    // SAFETY: plain resource loads; a shared stock icon is never destroyed.
    unsafe {
        let dpi = GetDpiForSystem();
        let (cx, cy) = (
            GetSystemMetricsForDpi(SM_CXSMICON, dpi),
            GetSystemMetricsForDpi(SM_CYSMICON, dpi),
        );
        if let Ok(m) = GetModuleHandleW(None)
            && let Ok(h) = LoadImageW(Some(m.into()), PCWSTR(1 as _), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR)
        {
            return HICON(h.0);
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

impl Tray {
    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        for (dst, src) in d.szTip.iter_mut().zip(self.tip.encode_utf16().take(127)) {
            *dst = src;
        }
        d
    }

    /// Add the icon. Call `readd` on `HostEvent::TaskbarCreated`.
    pub fn add(hwnd: HWND, tip: &str) -> Result<Tray> {
        let t = Tray {
            hwnd,
            icon: load_icon(),
            tip: tip.to_string(),
        };
        t.readd()?;
        Ok(t)
    }

    pub fn readd(&self) -> Result<()> {
        let d = self.data();
        // SAFETY: `d` is a complete NOTIFYICONDATAW for our window.
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
                return Err(Error::last("Shell_NotifyIconW NIM_ADD"));
            }
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
        Ok(())
    }

    /// A notification from the icon (a toast on Windows 11). Not shown while the user has
    /// "Do not disturb" on (`NIIF_RESPECT_QUIET_TIME`).
    pub fn notify(&self, title: &str, body: &str, warning: bool) -> Result<()> {
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = (if warning { NIIF_WARNING } else { NIIF_INFO }) | NIIF_RESPECT_QUIET_TIME;
        for (dst, src) in d.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63)) {
            *dst = src;
        }
        for (dst, src) in d.szInfo.iter_mut().zip(body.encode_utf16().take(255)) {
            *dst = src;
        }
        // SAFETY: `d` describes our existing icon.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool() {
            Ok(())
        } else {
            Err(Error::last("Shell_NotifyIconW NIF_INFO"))
        }
    }

    /// Show a context menu at (x, y) and return the chosen item id. `items`: (id > 0, text);
    /// text "-" is a separator.
    pub fn menu(&self, x: i32, y: i32, items: &[(u32, String)]) -> Option<u32> {
        // SAFETY: the menu is created, used and destroyed here; texts outlive AppendMenuW.
        unsafe {
            let m = CreatePopupMenu().ok()?;
            for (id, text) in items {
                if text == "-" {
                    let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
                } else {
                    let w = wide(text);
                    let _ = AppendMenuW(m, MF_STRING, *id as usize, PCWSTR(w.as_ptr()));
                }
            }
            // the documented dance: foreground first, so the menu closes when clicking elsewhere
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                m,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0,
                x,
                y,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(m);
            (cmd.0 > 0).then_some(cmd.0 as u32)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let d = self.data();
        // SAFETY: removes our own icon.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
    }
}
