//! Global shortcut strings ("Ctrl+Shift+S", "PrintScreen"): parsing and the canonical form.
//! The Windows virtual-key mapping lives in `snapix-win`.

use std::fmt;

/// Keys a global shortcut can use. Kept small on purpose: every key here has a fixed virtual-key
/// code on every keyboard layout (letters and digits are the US positions Windows uses for them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Letter(char), // 'A'..='Z'
    Digit(u8),    // 0..=9
    F(u8),        // 1..=24
    PrintScreen,
    Pause,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: Key,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnknownPart(String),
    NoKey,
    TwoKeys,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty shortcut"),
            ParseError::UnknownPart(p) => write!(f, "unknown key or modifier '{p}'"),
            ParseError::NoKey => write!(f, "a shortcut needs a key besides the modifiers"),
            ParseError::TwoKeys => write!(f, "a shortcut has exactly one non-modifier key"),
        }
    }
}

fn key(name: &str) -> Option<Key> {
    let n = name.to_ascii_lowercase();
    let named = match n.as_str() {
        "printscreen" | "prtsc" | "print" => Key::PrintScreen,
        "pause" => Key::Pause,
        "insert" | "ins" => Key::Insert,
        "delete" | "del" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "space" => Key::Space,
        _ => {
            let mut c = n.chars();
            return match (c.next(), c.next()) {
                (Some(ch @ 'a'..='z'), None) => Some(Key::Letter(ch.to_ascii_uppercase())),
                (Some(ch @ '0'..='9'), None) => Some(Key::Digit(ch as u8 - b'0')),
                (Some('f'), Some(_)) => n[1..].parse().ok().filter(|f| (1..=24).contains(f)).map(Key::F),
                _ => None,
            };
        }
    };
    Some(named)
}

impl std::str::FromStr for Hotkey {
    type Err = ParseError;

    /// Case-insensitive, `+`-separated, modifiers in any order ("shift+ctrl+s").
    fn from_str(s: &str) -> Result<Hotkey, ParseError> {
        if s.trim().is_empty() {
            return Err(ParseError::Empty);
        }
        let (mut ctrl, mut alt, mut shift, mut win, mut k) = (false, false, false, false, None);
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "win" | "super" => win = true,
                _ => {
                    let parsed = key(part).ok_or_else(|| ParseError::UnknownPart(part.to_string()))?;
                    if k.replace(parsed).is_some() {
                        return Err(ParseError::TwoKeys);
                    }
                }
            }
        }
        let key = k.ok_or(ParseError::NoKey)?;
        Ok(Hotkey {
            ctrl,
            alt,
            shift,
            win,
            key,
        })
    }
}

impl Hotkey {
    /// A global shortcut that would take a key away from typing everywhere: a letter, a digit or
    /// Space with no Ctrl, Alt or Win (e.g. Shift+C: no capital C could be typed any more).
    pub fn blocks_typing(&self) -> bool {
        matches!(self.key, Key::Letter(_) | Key::Digit(_) | Key::Space) && !(self.ctrl || self.alt || self.win)
    }
}

impl fmt::Display for Hotkey {
    /// Canonical form: Ctrl+Alt+Shift+Win+Key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            Key::Letter(c) => write!(f, "{c}"),
            Key::Digit(d) => write!(f, "{d}"),
            Key::F(n) => write!(f, "F{n}"),
            k => write!(f, "{k:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Hotkey, ParseError> {
        s.parse()
    }

    #[test]
    fn parses_and_canonicalises() {
        for (input, canonical) in [
            ("PrintScreen", "PrintScreen"),
            ("prtsc", "PrintScreen"),
            ("shift+ctrl+s", "Ctrl+Shift+S"),
            ("Ctrl + Alt + F12", "Ctrl+Alt+F12"),
            ("win+shift+5", "Shift+Win+5"),
            ("Ctrl+Alt+Shift+F24", "Ctrl+Alt+Shift+F24"),
            ("alt+pgdn", "Alt+PageDown"),
        ] {
            let h = p(input).unwrap_or_else(|e| panic!("{input}: {e}"));
            assert_eq!(h.to_string(), canonical, "{input}");
            assert_eq!(p(canonical), Ok(h), "canonical form round-trips");
        }
    }

    #[test]
    fn shortcuts_that_would_block_typing() {
        for s in ["Shift+C", "Z", "Shift+5", "Space", "Shift+Space"] {
            assert!(p(s).unwrap().blocks_typing(), "{s}");
        }
        for s in [
            "Ctrl+Shift+C",
            "Alt+Z",
            "Win+5",
            "PrintScreen",
            "Shift+F5",
            "Shift+PrintScreen",
        ] {
            assert!(!p(s).unwrap().blocks_typing(), "{s}");
        }
    }

    #[test]
    fn rejects_invalid() {
        assert_eq!(p(""), Err(ParseError::Empty));
        assert_eq!(p("  "), Err(ParseError::Empty));
        assert_eq!(p("Ctrl+Shift"), Err(ParseError::NoKey));
        assert_eq!(p("Ctrl+A+B"), Err(ParseError::TwoKeys));
        assert_eq!(p("Ctrl+F25"), Err(ParseError::UnknownPart("F25".into())));
        assert_eq!(p("Ctrl+F0"), Err(ParseError::UnknownPart("F0".into())));
        assert_eq!(p("Hyper+A"), Err(ParseError::UnknownPart("Hyper".into())));
        assert_eq!(p("Ctrl+é"), Err(ParseError::UnknownPart("é".into())));
        assert_eq!(p("Ctrl++"), Err(ParseError::UnknownPart("".into())));
    }
}
