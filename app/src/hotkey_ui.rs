//! Recording a shortcut instead of typing it: "Change…", then the keys. Used by Settings and the
//! first-run window. While it records, the app suspends its own shortcuts (`Change::Started`),
//! or pressing the current one would start a capture instead of being recorded.

use crate::i18n::t;
use snapix_core::hotkey::{Hotkey, Key};
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

/// The recorder began or ended (the app suspends / restores its shortcuts).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Started,
    Stopped,
}

/// The shortcut key of a physical key (the US positions Windows uses for letters and digits).
pub fn key_of(code: KeyCode) -> Option<Key> {
    use KeyCode::*;
    let letters = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR,
        KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    if let Some(i) = letters.iter().position(|c| *c == code) {
        return Some(Key::Letter((b'A' + i as u8) as char));
    }
    let digits = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    if let Some(i) = digits.iter().position(|c| *c == code) {
        return Some(Key::Digit(i as u8));
    }
    let f = [
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24,
    ];
    if let Some(i) = f.iter().position(|c| *c == code) {
        return Some(Key::F(i as u8 + 1));
    }
    Some(match code {
        PrintScreen => Key::PrintScreen,
        Pause => Key::Pause,
        Insert => Key::Insert,
        Delete => Key::Delete,
        Home => Key::Home,
        End => Key::End,
        PageUp => Key::PageUp,
        PageDown => Key::PageDown,
        Space => Key::Space,
        _ => return None,
    })
}

pub struct Recorder {
    pub value: Option<Hotkey>,
    recording: bool,
    /// Why the last keys were refused.
    error: Option<String>,
}

impl Recorder {
    pub fn new(value: Option<Hotkey>) -> Recorder {
        Recorder {
            value,
            recording: false,
            error: None,
        }
    }

    pub fn recording(&self) -> bool {
        self.recording
    }

    /// A key event of the window while recording: Some when recording ended (a shortcut taken,
    /// or Esc). The caller gives the event to nothing else while `recording()`.
    pub fn key(&mut self, e: &KeyEvent, mods: ModifiersState) -> Option<Change> {
        if !self.recording {
            return None;
        }
        let PhysicalKey::Code(code) = e.physical_key else {
            return None;
        };
        // Windows sends PrintScreen's key-up only
        let pressed = e.state == ElementState::Pressed || code == KeyCode::PrintScreen;
        if !pressed || e.repeat {
            return None;
        }
        if code == KeyCode::Escape {
            self.recording = false;
            return Some(Change::Stopped);
        }
        // a modifier alone: keep waiting for the key
        let key = key_of(code)?;
        let h = Hotkey {
            ctrl: mods.control_key(),
            alt: mods.alt_key(),
            shift: mods.shift_key(),
            win: mods.super_key(),
            key,
        };
        if h.blocks_typing() {
            self.error = Some(crate::i18n::tf("hotkey-blocks-typing", &[("shortcut", &h.to_string())]));
            return None;
        }
        self.value = Some(h);
        self.error = None;
        self.recording = false;
        Some(Change::Stopped)
    }

    /// The shortcut (or "None"), Change… and, with `allow_none`, Remove. Some(Started/Stopped)
    /// when recording begins or is cancelled with the button.
    pub fn ui(&mut self, ui: &mut egui::Ui, allow_none: bool) -> Option<Change> {
        let mut change = None;
        ui.horizontal(|ui| {
            if self.recording {
                ui.label(
                    egui::RichText::new(t("hotkey-press"))
                        .strong()
                        .color(crate::style::ACCENT),
                );
                if ui.button(t("hotkey-cancel")).clicked() {
                    self.recording = false;
                    change = Some(Change::Stopped);
                }
            } else {
                let text = self.value.map(|k| k.to_string()).unwrap_or_else(|| t("hotkey-none"));
                ui.label(egui::RichText::new(text).monospace().strong());
                if ui.button(t("hotkey-change")).clicked() {
                    self.recording = true;
                    self.error = None;
                    change = Some(Change::Started);
                }
                if allow_none && self.value.is_some() && ui.button(t("hotkey-remove")).clicked() {
                    self.value = None;
                }
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(egui::Color32::from_rgb(0xE0, 0x70, 0x60), e);
        }
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_keys_map_to_shortcut_keys() {
        assert_eq!(key_of(KeyCode::KeyA), Some(Key::Letter('A')));
        assert_eq!(key_of(KeyCode::KeyZ), Some(Key::Letter('Z')));
        assert_eq!(key_of(KeyCode::Digit7), Some(Key::Digit(7)));
        assert_eq!(key_of(KeyCode::F1), Some(Key::F(1)));
        assert_eq!(key_of(KeyCode::F24), Some(Key::F(24)));
        assert_eq!(key_of(KeyCode::PrintScreen), Some(Key::PrintScreen));
        assert_eq!(key_of(KeyCode::PageDown), Some(Key::PageDown));
        // modifiers alone and keys a shortcut can't use
        for c in [
            KeyCode::ShiftLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::Escape,
            KeyCode::Comma,
        ] {
            assert_eq!(key_of(c), None, "{c:?}");
        }
        // every mapped key prints back as a shortcut the parser reads
        let k = Hotkey {
            ctrl: true,
            alt: false,
            shift: true,
            win: false,
            key: key_of(KeyCode::KeyS).unwrap(),
        };
        assert_eq!(k.to_string().parse::<Hotkey>(), Ok(k));
    }
}
