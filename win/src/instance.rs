//! One running Snapix per user session: a named mutex; a second start forwards its command to the
//! first instance's host window (`WM_COPYDATA`) and exits.

use crate::error::{Error, Result};
use crate::host::{COPYDATA_COMMAND, class_name};
use crate::wide;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// Isolates instances: `SNAPIX_INSTANCE` (tests run their own instance next to the user's).
/// Only letters, digits and '-' are kept.
pub fn suffix() -> String {
    std::env::var("SNAPIX_INSTANCE")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect()
}

/// Held for the lifetime of the primary instance.
pub struct Guard(HANDLE);

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: our mutex handle, closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// `Some(guard)` = we are the primary instance; `None` = another one is running.
pub fn acquire(suffix: &str) -> Result<Option<Guard>> {
    let name = wide(&format!("Local\\Snapix.Instance{suffix}"));
    // SAFETY: NUL-terminated name alive for the call; GetLastError read right after it.
    unsafe {
        let h = CreateMutexW(None, false, PCWSTR(name.as_ptr())).map_err(|e| Error::new(e, "CreateMutexW"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return Ok(None);
        }
        Ok(Some(Guard(h)))
    }
}

/// Send `command` to the running instance. Waits up to `timeout` for its host window (it may be
/// starting) and lets it take the foreground (an overlay must come to the front).
pub fn forward(suffix: &str, command: &str, timeout: Duration) -> Result<()> {
    let class = wide(&class_name(suffix));
    let start = Instant::now();
    let hwnd = loop {
        // SAFETY: NUL-terminated class name alive for the call.
        if let Ok(h) = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) } {
            break h;
        }
        if start.elapsed() > timeout {
            return Err(Error {
                kind: crate::Kind::TargetUnavailable,
                hresult: 0,
                context: "the running instance has no host window".into(),
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let bytes = command.as_bytes();
    let cds = COPYDATASTRUCT {
        dwData: COPYDATA_COMMAND,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut _,
    };
    let mut result = 0usize;
    // SAFETY: `cds` and `bytes` outlive the synchronous SendMessageTimeoutW.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let sent = SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG,
            timeout.as_millis() as u32,
            Some(&mut result),
        );
        if sent.0 == 0 || result != 1 {
            return Err(Error::last("SendMessageTimeoutW WM_COPYDATA"));
        }
    }
    Ok(())
}
