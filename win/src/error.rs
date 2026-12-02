//! Typed errors for Windows API failures. The HRESULT and the context go to the log only; the UI
//! shows the translated message of `message_id`.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Elevated window, secure desktop (UAC), protected content.
    AccessDenied,
    /// The window or item is gone (closed, invalid handle).
    TargetUnavailable,
    /// Display mode change, monitor disconnected, desktop switch (`DXGI_ERROR_ACCESS_LOST`).
    MonitorChanged,
    /// GPU removed or reset (driver update, TDR).
    DeviceLost,
    /// Another program holds the clipboard open.
    ClipboardBusy,
    /// A privacy setting or capability denies the operation.
    MissingPermission,
    /// The shortcut is already registered by another program (or by Windows, e.g. PrintScreen).
    HotkeyInUse,
    /// The capture backend is not available here (remote session, unsupported adapter).
    Unsupported,
    /// No installed Windows language can be used for text recognition.
    OcrLanguageMissing,
    Other,
}

/// Every kind (the i18n test checks each has a message).
pub const ALL_KINDS: &[Kind] = &[
    Kind::AccessDenied,
    Kind::TargetUnavailable,
    Kind::MonitorChanged,
    Kind::DeviceLost,
    Kind::ClipboardBusy,
    Kind::MissingPermission,
    Kind::HotkeyInUse,
    Kind::Unsupported,
    Kind::OcrLanguageMissing,
    Kind::Other,
];

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: Kind,
    pub hresult: i32,
    /// What was being done ("RegisterHotKey Ctrl+Shift+S"): for the log.
    pub context: String,
}

// HRESULT values (winerror.h / dxgi.h).
const E_ACCESSDENIED: i32 = 0x8007_0005u32 as i32;
const HR_ERROR_INVALID_WINDOW_HANDLE: i32 = 0x8007_0578u32 as i32; // 1400
const HR_ERROR_HOTKEY_ALREADY_REGISTERED: i32 = 0x8007_0581u32 as i32; // 1409
const HR_ERROR_SHARING_VIOLATION: i32 = 0x8007_0020u32 as i32; // 32
const CLIPBRD_E_CANT_OPEN: i32 = 0x8004_01D0u32 as i32;
const DXGI_ERROR_ACCESS_LOST: i32 = 0x887A_0026u32 as i32;
const DXGI_ERROR_DEVICE_REMOVED: i32 = 0x887A_0005u32 as i32;
const DXGI_ERROR_DEVICE_RESET: i32 = 0x887A_0007u32 as i32;
const DXGI_ERROR_DEVICE_HUNG: i32 = 0x887A_0006u32 as i32;
const DXGI_ERROR_DRIVER_INTERNAL_ERROR: i32 = 0x887A_0020u32 as i32;
const DXGI_ERROR_UNSUPPORTED: i32 = 0x887A_0004u32 as i32;
const DXGI_ERROR_NOT_CURRENTLY_AVAILABLE: i32 = 0x887A_0022u32 as i32;
const DXGI_ERROR_SESSION_DISCONNECTED: i32 = 0x887A_0028u32 as i32;

pub fn kind_of(hresult: i32) -> Kind {
    match hresult {
        E_ACCESSDENIED => Kind::AccessDenied,
        HR_ERROR_INVALID_WINDOW_HANDLE => Kind::TargetUnavailable,
        HR_ERROR_HOTKEY_ALREADY_REGISTERED => Kind::HotkeyInUse,
        CLIPBRD_E_CANT_OPEN | HR_ERROR_SHARING_VIOLATION => Kind::ClipboardBusy,
        DXGI_ERROR_ACCESS_LOST => Kind::MonitorChanged,
        DXGI_ERROR_DEVICE_REMOVED
        | DXGI_ERROR_DEVICE_RESET
        | DXGI_ERROR_DEVICE_HUNG
        | DXGI_ERROR_DRIVER_INTERNAL_ERROR => Kind::DeviceLost,
        DXGI_ERROR_UNSUPPORTED | DXGI_ERROR_NOT_CURRENTLY_AVAILABLE | DXGI_ERROR_SESSION_DISCONNECTED => {
            Kind::Unsupported
        }
        _ => Kind::Other,
    }
}

impl Error {
    pub fn new(e: windows::core::Error, context: impl Into<String>) -> Error {
        let hresult = e.code().0;
        Error {
            kind: kind_of(hresult),
            hresult,
            context: context.into(),
        }
    }

    /// From `GetLastError` after a call that returned FALSE.
    pub fn last(context: impl Into<String>) -> Error {
        Error::new(windows::core::Error::from_thread(), context)
    }

    /// Message id in `assets/i18n/*.ftl`.
    pub fn message_id(&self) -> &'static str {
        match self.kind {
            Kind::AccessDenied => "error-access-denied",
            Kind::TargetUnavailable => "error-target-unavailable",
            Kind::MonitorChanged => "error-monitor-changed",
            Kind::DeviceLost => "error-device-lost",
            Kind::ClipboardBusy => "error-clipboard-busy",
            Kind::MissingPermission => "error-missing-permission",
            Kind::HotkeyInUse => "error-hotkey-in-use",
            Kind::Unsupported => "error-unsupported",
            Kind::OcrLanguageMissing => "error-ocr-language",
            Kind::Other => "error-other",
        }
    }

    /// Worth one automatic retry (the condition is usually transient).
    pub fn retryable(&self) -> bool {
        matches!(self.kind, Kind::MonitorChanged | Kind::ClipboardBusy | Kind::DeviceLost)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {:?} (HRESULT {:#010x})",
            self.context, self.kind, self.hresult as u32
        )
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_table() {
        for (hr, kind) in [
            (0x8007_0005u32, Kind::AccessDenied),
            (0x8007_0578, Kind::TargetUnavailable),
            (0x8007_0581, Kind::HotkeyInUse),
            (0x8004_01D0, Kind::ClipboardBusy),
            (0x8007_0020, Kind::ClipboardBusy),
            (0x887A_0026, Kind::MonitorChanged),
            (0x887A_0005, Kind::DeviceLost),
            (0x887A_0007, Kind::DeviceLost),
            (0x887A_0006, Kind::DeviceLost),
            (0x887A_0020, Kind::DeviceLost),
            (0x887A_0004, Kind::Unsupported),
            (0x887A_0022, Kind::Unsupported),
            (0x887A_0028, Kind::Unsupported),
            (0x8000_4005, Kind::Other),
        ] {
            assert_eq!(kind_of(hr as i32), kind, "{hr:#x}");
        }
    }

    #[test]
    fn from_windows_error_keeps_hresult_and_context() {
        let e = Error::new(
            windows::core::Error::from_hresult(windows::core::HRESULT(0x8007_0581u32 as i32)),
            "RegisterHotKey X",
        );
        assert_eq!(e.kind, Kind::HotkeyInUse);
        assert_eq!(e.message_id(), "error-hotkey-in-use");
        assert!(e.to_string().contains("RegisterHotKey X") && e.to_string().contains("0x80070581"));
        assert!(!e.retryable());
    }
}
