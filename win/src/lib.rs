//! Windows layer: every unsafe call into Win32/WinRT, behind small safe functions. Errors are
//! typed (`error::Error`); raw HRESULTs never reach the UI.

pub mod atomic;
pub mod autostart;
pub mod capture;
pub mod clipboard;
pub mod error;
pub mod host;
pub mod hotkey;
pub mod input;
pub mod instance;
pub mod lang;
pub mod launch_link;
pub mod monitors;
pub mod ocr;
pub mod paths;
pub mod toplevel;
pub mod tray;

pub use error::{Error, Kind, Result};

/// UTF-16, NUL-terminated.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
