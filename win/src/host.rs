//! The hidden host window: receives global shortcuts (`WM_HOTKEY`), commands from a second instance
//! (`WM_COPYDATA`), the tray icon's notifications and `TaskbarCreated` (Explorer restarted).
//! A hidden top-level window, not a message-only one: message-only windows don't get broadcasts
//! such as `TaskbarCreated`. It lives on the UI thread; winit's message loop dispatches to it.

use crate::error::{Error, Result};
use crate::wide;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// `COPYDATASTRUCT::dwData` of a forwarded command ("SX" + version 1).
pub const COPYDATA_COMMAND: usize = 0x5358_0001;
/// Tray icon callback message.
pub const WM_TRAY: u32 = WM_APP + 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    Hotkey(i32),
    Command(String),
    /// Right click (or keyboard menu) on the tray icon, at this screen point.
    TrayMenu {
        x: i32,
        y: i32,
    },
    /// Left click / Enter on the tray icon.
    TrayActivate,
    /// Explorer restarted: the tray icon must be added again.
    TaskbarCreated,
    /// A monitor was added, removed, or changed resolution or orientation.
    DisplayChanged,
    /// Windows asks the app to end: `WM_CLOSE` (the Restart Manager of an installer or an update)
    /// or the end of the session. Left to `DefWindowProcW`, `WM_CLOSE` would destroy this window
    /// and leave a running Snapix that a second start can no longer reach.
    Quit,
}

type Callback = Box<dyn FnMut(HostEvent)>;

pub struct Host {
    hwnd: HWND,
    class: Vec<u16>,
    callback: *mut Callback,
}

pub fn class_name(suffix: &str) -> String {
    format!("Snapix.Host{suffix}")
}

fn taskbar_created() -> u32 {
    // SAFETY: static NUL-terminated string.
    unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: GWLP_USERDATA holds the `*mut Callback` set at WM_NCCREATE, valid until the window
    // is destroyed (Host::drop destroys the window before freeing it).
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(lp.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let cb = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Callback;
        if cb.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let event = match msg {
            WM_HOTKEY => Some(HostEvent::Hotkey(wp.0 as i32)),
            WM_DISPLAYCHANGE => Some(HostEvent::DisplayChanged),
            WM_CLOSE => Some(HostEvent::Quit),
            WM_ENDSESSION if wp.0 != 0 => Some(HostEvent::Quit),
            WM_COPYDATA => {
                let cds = &*(lp.0 as *const COPYDATASTRUCT);
                if cds.dwData != COPYDATA_COMMAND || cds.lpData.is_null() || cds.cbData > 4096 {
                    return LRESULT(0);
                }
                let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                (*cb)(HostEvent::Command(String::from_utf8_lossy(bytes).into_owned()));
                return LRESULT(1);
            }
            WM_TRAY => match (lp.0 & 0xFFFF) as u32 {
                // NOTIFYICON_VERSION_4: LOWORD(lParam) = event, wParam = anchor point
                WM_CONTEXTMENU => Some(HostEvent::TrayMenu { x: (wp.0 & 0xFFFF) as i16 as i32, y: ((wp.0 >> 16) & 0xFFFF) as i16 as i32 }),
                0x400 /* NIN_SELECT */ | 0x401 /* NIN_KEYSELECT */ => Some(HostEvent::TrayActivate),
                _ => None,
            },
            m if m == taskbar_created() => Some(HostEvent::TaskbarCreated),
            _ => None,
        };
        match event {
            Some(e) => {
                (*cb)(e);
                LRESULT(0)
            }
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl Host {
    /// Create the host window. `suffix` isolates instances (tests); empty in normal use.
    pub fn new(suffix: &str, on_event: impl FnMut(HostEvent) + 'static) -> Result<Host> {
        let class = wide(&class_name(suffix));
        let callback: *mut Callback = Box::into_raw(Box::new(Box::new(on_event)));
        // SAFETY: class name and title outlive the calls; `callback` is handed to WM_NCCREATE and
        // freed in Drop (or below if creation fails).
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None)
                .map_err(|e| Error::new(e, "GetModuleHandleW"))?
                .into();
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                let e = Error::last("RegisterClassExW");
                // a class left registered by an earlier Host in this process is fine
                if e.hresult != windows::core::HRESULT::from_win32(ERROR_CLASS_ALREADY_EXISTS.0).0 {
                    drop(Box::from_raw(callback));
                    return Err(e);
                }
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(class.as_ptr()),
                windows::core::w!("Snapix"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst),
                Some(callback as *const _),
            );
            match hwnd {
                Ok(hwnd) => Ok(Host { hwnd, class, callback }),
                Err(e) => {
                    drop(Box::from_raw(callback));
                    Err(Error::new(e, "CreateWindowExW host"))
                }
            }
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: our window and class; the callback is freed after the window can no longer call it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if let Ok(h) = GetModuleHandleW(None) {
                let _ = UnregisterClassW(PCWSTR(self.class.as_ptr()), Some(h.into()));
            }
            drop(Box::from_raw(self.callback));
        }
    }
}

/// Dispatch pending messages of this thread (tests; the app uses winit's loop).
pub fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop on the calling thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
