//! Global shortcuts with `RegisterHotKey` on the host window.

use crate::error::{Error, Result};
use snapix_core::hotkey::{Hotkey, Key};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The virtual-key code of a key.
pub fn vk(key: Key) -> u32 {
    let v = match key {
        Key::Letter(c) => return c as u32, // 'A'..'Z' = 0x41..0x5A
        Key::Digit(d) => return b'0' as u32 + d as u32,
        Key::F(n) => return VK_F1.0 as u32 + n as u32 - 1,
        Key::PrintScreen => VK_SNAPSHOT,
        Key::Pause => VK_PAUSE,
        Key::Insert => VK_INSERT,
        Key::Delete => VK_DELETE,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::Space => VK_SPACE,
    };
    v.0 as u32
}

/// The virtual key a combination actually produces: with Ctrl held, Pause is Break (`VK_CANCEL`),
/// so Ctrl+…+Pause registered as `VK_PAUSE` would never fire.
pub fn vk_of(h: &Hotkey) -> u32 {
    if h.ctrl && h.key == Key::Pause {
        VK_CANCEL.0 as u32
    } else {
        vk(h.key)
    }
}

pub fn modifiers(h: &Hotkey) -> HOT_KEY_MODIFIERS {
    let mut m = MOD_NOREPEAT;
    for (on, flag) in [
        (h.ctrl, MOD_CONTROL),
        (h.alt, MOD_ALT),
        (h.shift, MOD_SHIFT),
        (h.win, MOD_WIN),
    ] {
        if on {
            m |= flag;
        }
    }
    m
}

/// Register `h` as `id` on `hwnd`. `Kind::HotkeyInUse` when another program (or Windows, for
/// PrintScreen with "Use the Print screen key to open screen capture" on) already owns it.
pub fn register(hwnd: HWND, id: i32, h: &Hotkey) -> Result<()> {
    // SAFETY: plain call; a failure leaves nothing registered.
    unsafe { RegisterHotKey(Some(hwnd), id, modifiers(h), vk_of(h)) }
        .map_err(|e| Error::new(e, format!("RegisterHotKey {h}")))
}

pub fn unregister(hwnd: HWND, id: i32) {
    // SAFETY: plain call; unregistering an unknown id only fails.
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_keys() {
        let k = |s: &str| s.parse::<Hotkey>().unwrap();
        assert_eq!(vk(k("A").key), 0x41);
        assert_eq!(vk(k("Z").key), 0x5A);
        assert_eq!(vk(k("0").key), 0x30);
        assert_eq!(vk(k("F1").key), 0x70);
        assert_eq!(vk(k("F24").key), 0x87);
        assert_eq!(vk(k("PrintScreen").key), 0x2C);
        assert_eq!(vk_of(&k("Pause")), 0x13);
        assert_eq!(vk_of(&k("Ctrl+Alt+Pause")), 0x03, "Ctrl turns Pause into Break");
        let m = modifiers(&k("Ctrl+Shift+Win+A"));
        assert_eq!(m, MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT | MOD_WIN);
    }
}
