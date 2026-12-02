//! The mouse cursor, in physical virtual-desktop pixels (PMv2 process).

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: plain query; on failure (secure desktop) the origin.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// Move the cursor (arrow keys in the overlay: 1 px precision).
pub fn set_cursor_pos(x: i32, y: i32) {
    // SAFETY: plain call.
    unsafe {
        let _ = SetCursorPos(x, y);
    }
}
