//! Settings: every key with its default, stored as `settings.toml` in the data folder.
//! Reading never fails: a missing file gives the defaults, a key that can't be read keeps its
//! default (with a warning) and the other keys are kept.

use crate::export::ExportFormat;
use crate::hotkey::Hotkey;

/// A language setting is `system` or a language code (`en`, `pt`, `zh-Hans`): letters, digits and `-`.
/// Which languages exist is the app's (its embedded files); an unknown code falls back to English.
pub fn valid_language(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 20
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// What happens when a region is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterCapture {
    CopyAndEdit,
    Copy,
    Edit,
    Save,
    CopyAndSave,
}

impl AfterCapture {
    pub const ALL: &'static [AfterCapture] = &[
        AfterCapture::CopyAndEdit,
        AfterCapture::Copy,
        AfterCapture::Edit,
        AfterCapture::Save,
        AfterCapture::CopyAndSave,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AfterCapture::CopyAndEdit => "copy-and-edit",
            AfterCapture::Copy => "copy",
            AfterCapture::Edit => "edit",
            AfterCapture::Save => "save",
            AfterCapture::CopyAndSave => "copy-and-save",
        }
    }

    pub fn copies(self) -> bool {
        matches!(
            self,
            AfterCapture::CopyAndEdit | AfterCapture::Copy | AfterCapture::CopyAndSave
        )
    }

    pub fn edits(self) -> bool {
        matches!(self, AfterCapture::CopyAndEdit | AfterCapture::Edit)
    }

    pub fn saves(self) -> bool {
        matches!(self, AfterCapture::Save | AfterCapture::CopyAndSave)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "system" (the Windows display language, English if not available) or a language code.
    pub language: String,
    /// Global shortcut that starts a capture (`[hotkeys] capture`, empty = none: captures from
    /// the tray only).
    pub capture_hotkey: Option<Hotkey>,
    /// Global shortcut that captures the last selected region again (`[hotkeys] repeat`, empty =
    /// none: off by default, so a second shortcut can't collide with another program unasked).
    pub repeat_hotkey: Option<Hotkey>,
    /// Shortcut of a Start menu link that starts Snapix with `--capture`, so it works also when
    /// Snapix isn't running (`[hotkeys] launch`, empty = no link). Windows handles it (Explorer),
    /// it must have Ctrl+Alt.
    pub launch_hotkey: Option<Hotkey>,
    /// Draw the mouse pointer into the capture.
    pub capture_cursor: bool,
    pub after_capture: AfterCapture,
    /// Where captures are saved (automatic saves, the Save dialog's start); empty = Windows'
    /// Screenshots folder.
    pub save_folder: String,
    /// Format of automatic saves (the Save dialog uses the extension chosen there).
    pub save_format: ExportFormat,
    /// JPEG quality of saved files, 1–100.
    pub jpeg_quality: u8,
    /// Notifications after a copy or a save (errors are always shown).
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: "system".into(),
            capture_hotkey: Some("PrintScreen".parse().expect("valid default")),
            repeat_hotkey: None,
            launch_hotkey: None,
            capture_cursor: false,
            after_capture: AfterCapture::CopyAndEdit,
            save_folder: String::new(),
            save_format: ExportFormat::Png,
            jpeg_quality: 100,
            notifications: true,
        }
    }
}

/// `[hotkeys] <key>`: Some(None) = set empty (no shortcut), None = absent or invalid (warned).
fn optional_hotkey(table: &toml::Table, key: &str, warnings: &mut Vec<String>) -> Option<Option<Hotkey>> {
    let v = table.get("hotkeys").and_then(|t| t.get(key))?;
    match v.as_str().map(str::trim) {
        Some("") => Some(None),
        Some(text) => match text.parse::<Hotkey>() {
            Ok(k) => Some(Some(k)),
            Err(e) => {
                warnings.push(format!("hotkeys.{key}: {e}"));
                None
            }
        },
        None => {
            warnings.push(format!("hotkeys.{key}: not a string"));
            None
        }
    }
}

/// A launch-link shortcut Windows accepts: Ctrl+Alt (Shift allowed), no Win key, and a key a link
/// can have: Windows' own shortcut-key field refuses Pause (with Ctrl it is Break), PrintScreen
/// sends no key-down, and Ctrl+Alt+Delete belongs to Windows.
pub fn valid_launch_hotkey(k: &Hotkey) -> bool {
    use crate::hotkey::Key;
    k.ctrl && k.alt && !k.win && !matches!(k.key, Key::Pause | Key::PrintScreen | Key::Delete)
}

impl Settings {
    /// Settings from TOML text, plus a warning for every value that could not be used.
    pub fn from_toml(text: &str) -> (Settings, Vec<String>) {
        let mut s = Settings::default();
        let mut warnings = Vec::new();
        let table: toml::Table = match toml::from_str(text) {
            Ok(t) => t,
            Err(e) => {
                warnings.push(format!("not valid TOML, using the defaults: {e}"));
                return (s, warnings);
            }
        };
        match table.get("language").map(|v| v.as_str()) {
            None => {}
            Some(Some(l)) if valid_language(l) => s.language = l.to_string(),
            Some(v) => warnings.push(format!("language: {v:?} is not a language code")),
        }
        if let Some(k) = optional_hotkey(&table, "capture", &mut warnings) {
            s.capture_hotkey = k;
        }
        if let Some(k) = optional_hotkey(&table, "repeat", &mut warnings) {
            s.repeat_hotkey = k;
        }
        match optional_hotkey(&table, "launch", &mut warnings) {
            Some(Some(k)) if !valid_launch_hotkey(&k) => {
                warnings.push(format!("hotkeys.launch: {k} needs Ctrl+Alt"));
            }
            Some(k) => s.launch_hotkey = k,
            None => {}
        }
        match table.get("capture").and_then(|t| t.get("after")) {
            None => {}
            Some(v) => match v
                .as_str()
                .and_then(|n| AfterCapture::ALL.iter().find(|a| a.name() == n))
            {
                Some(a) => s.after_capture = *a,
                None => warnings.push(format!(
                    "capture.after: {v} is not one of copy-and-edit, copy, edit, save, copy-and-save"
                )),
            },
        }
        let save = table.get("save");
        match save.and_then(|t| t.get("folder")) {
            None => {}
            Some(v) => match v.as_str() {
                Some(f) => s.save_folder = f.to_string(),
                None => warnings.push("save.folder: not a string".into()),
            },
        }
        match save.and_then(|t| t.get("jpeg_quality")) {
            None => {}
            Some(v) => match v.as_integer().filter(|q| (1..=100).contains(q)) {
                Some(q) => s.jpeg_quality = q as u8,
                None => warnings.push("save.jpeg_quality: not a number from 1 to 100".into()),
            },
        }
        match save.and_then(|t| t.get("format")) {
            None => {}
            Some(v) => match v.as_str().and_then(ExportFormat::from_ext) {
                Some(f) => s.save_format = f,
                None => warnings.push(format!("save.format: {v} is not png, jpg, webp, bmp or tif")),
            },
        }
        match table.get("ui").and_then(|t| t.get("notifications")) {
            None => {}
            Some(v) => match v.as_bool() {
                Some(b) => s.notifications = b,
                None => warnings.push("ui.notifications: not true/false".into()),
            },
        }
        match table.get("capture").and_then(|t| t.get("cursor")) {
            None => {}
            Some(v) => match v.as_bool() {
                Some(b) => s.capture_cursor = b,
                None => warnings.push("capture.cursor: not true/false".into()),
            },
        }
        (s, warnings)
    }

    pub fn to_toml(&self) -> String {
        let mut root = toml::Table::new();
        root.insert("language".into(), self.language.clone().into());
        let mut hotkeys = toml::Table::new();
        let text = |k: &Option<Hotkey>| k.as_ref().map(|k| k.to_string()).unwrap_or_default();
        hotkeys.insert("capture".into(), text(&self.capture_hotkey).into());
        hotkeys.insert("repeat".into(), text(&self.repeat_hotkey).into());
        hotkeys.insert("launch".into(), text(&self.launch_hotkey).into());
        root.insert("hotkeys".into(), hotkeys.into());
        let mut capture = toml::Table::new();
        capture.insert("cursor".into(), self.capture_cursor.into());
        capture.insert("after".into(), self.after_capture.name().into());
        root.insert("capture".into(), capture.into());
        let mut save = toml::Table::new();
        save.insert("folder".into(), self.save_folder.clone().into());
        save.insert("jpeg_quality".into(), (self.jpeg_quality as i64).into());
        save.insert("format".into(), self.save_format.exts()[0].into());
        root.insert("save".into(), save.into());
        let mut ui = toml::Table::new();
        ui.insert("notifications".into(), self.notifications.into());
        root.insert("ui".into(), ui.into());
        toml::to_string(&root).expect("a table of strings serialises")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let d = Settings::default();
        let (back, w) = Settings::from_toml(&d.to_toml());
        assert_eq!(back, d);
        assert!(w.is_empty());
        assert_eq!(Settings::from_toml(""), (d, vec![]));
    }

    #[test]
    fn values_are_read() {
        let (s, w) = Settings::from_toml("language = \"it\"\n[hotkeys]\ncapture = \"ctrl+shift+s\"\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.language, "it");
        assert_eq!(s.capture_hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+Shift+S"));
    }

    #[test]
    fn after_capture_and_save() {
        let (s, w) = Settings::from_toml(
            "[capture]\nafter = \"copy-and-save\"\n[save]\nfolder = 'D:/shots'\njpeg_quality = 75\n",
        );
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.after_capture, AfterCapture::CopyAndSave);
        assert!(s.after_capture.copies() && s.after_capture.saves() && !s.after_capture.edits());
        assert_eq!((s.save_folder.as_str(), s.jpeg_quality), ("D:/shots", 75));
        let (s, w) = Settings::from_toml("[capture]\nafter = \"print\"\n[save]\njpeg_quality = 0\n");
        assert_eq!((s.after_capture, s.jpeg_quality), (AfterCapture::CopyAndEdit, 100));
        assert_eq!(w.len(), 2);
        assert!(AfterCapture::CopyAndEdit.copies() && AfterCapture::CopyAndEdit.edits());
        let (back, w) = Settings::from_toml(&s.to_toml());
        assert!(w.is_empty());
        assert_eq!(back, s);
    }

    #[test]
    fn repeat_shortcut_is_optional() {
        assert_eq!(Settings::default().repeat_hotkey, None);
        let (s, w) = Settings::from_toml("[hotkeys]\nrepeat = \"shift+printscreen\"\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            s.repeat_hotkey.as_ref().map(|k| k.to_string()).as_deref(),
            Some("Shift+PrintScreen")
        );
        let (back, w) = Settings::from_toml(&s.to_toml());
        assert!(w.is_empty());
        assert_eq!(back, s, "round trip");
        let (s, w) = Settings::from_toml("[hotkeys]\nrepeat = \"\"\n");
        assert!(w.is_empty() && s.repeat_hotkey.is_none(), "empty = none");
        let (s, w) = Settings::from_toml("[hotkeys]\nrepeat = \"Ctrl+\"\ncapture = \"Ctrl+Shift+S\"\n");
        assert_eq!((s.repeat_hotkey, w.len()), (None, 1), "invalid: warning, stays off");
        assert_eq!(s.capture_hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+Shift+S"));
    }

    #[test]
    fn capture_shortcut_can_be_none_and_new_keys_round_trip() {
        let d = Settings::default();
        assert_eq!(d.capture_hotkey.map(|k| k.to_string()).as_deref(), Some("PrintScreen"));
        assert_eq!(
            (d.jpeg_quality, d.save_format, d.notifications),
            (100, ExportFormat::Png, true)
        );
        assert_eq!(d.launch_hotkey, None);
        let (s, w) = Settings::from_toml(
            "[hotkeys]\ncapture = \"\"\nlaunch = \"ctrl+alt+s\"\n[save]\nformat = \"jpg\"\n[ui]\nnotifications = false\n",
        );
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.capture_hotkey, None, "empty = no capture shortcut");
        assert_eq!(s.launch_hotkey.map(|k| k.to_string()).as_deref(), Some("Ctrl+Alt+S"));
        assert_eq!((s.save_format, s.notifications), (ExportFormat::Jpeg, false));
        let (back, w) = Settings::from_toml(&s.to_toml());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back, s, "round trip");
        // the link's shortcut needs Ctrl+Alt (Windows); a bad format keeps PNG
        let (s, w) = Settings::from_toml("[hotkeys]\nlaunch = \"Shift+F5\"\n[save]\nformat = \"gif\"\n");
        assert_eq!((s.launch_hotkey, s.save_format, w.len()), (None, ExportFormat::Png, 2));
        assert!(valid_launch_hotkey(&"Ctrl+Alt+Shift+X".parse().unwrap()));
        assert!(!valid_launch_hotkey(&"Ctrl+Win+X".parse().unwrap()));
        for k in ["Ctrl+Alt+Pause", "Ctrl+Alt+PrintScreen", "Ctrl+Alt+Delete"] {
            assert!(
                !valid_launch_hotkey(&k.parse().unwrap()),
                "{k}: Windows can't use it in a link"
            );
        }
        assert!(valid_launch_hotkey(&"Ctrl+Alt+1".parse().unwrap()));
    }

    #[test]
    fn capture_cursor() {
        assert!(Settings::from_toml("[capture]\ncursor = true\n").0.capture_cursor);
        let (s, w) = Settings::from_toml("[capture]\ncursor = \"yes\"\n");
        assert!(!s.capture_cursor);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn any_language_code_is_kept() {
        for code in ["zh-Hans", "pt", "nb", "system"] {
            let (s, w) = Settings::from_toml(&format!("language = \"{code}\"\n"));
            assert_eq!((s.language.as_str(), w.len()), (code, 0));
        }
        for bad in ["", "-en", "en_US", "a/b", "abcdefghijklmnopqrstuvwxyz"] {
            assert!(!valid_language(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_bad_value_keeps_its_default_only() {
        let (s, w) = Settings::from_toml("language = \"not a language!\"\n[hotkeys]\ncapture = \"Ctrl+Shift+S\"\n");
        assert_eq!(s.language, "system");
        assert_eq!(
            s.capture_hotkey.map(|k| k.to_string()).as_deref(),
            Some("Ctrl+Shift+S"),
            "the valid key is kept"
        );
        assert_eq!(w.len(), 1);
        let (s, w) = Settings::from_toml("language = \"en\"\n[hotkeys]\ncapture = \"Ctrl+\"\n");
        assert_eq!(s.language, "en");
        assert_eq!(s.capture_hotkey, Settings::default().capture_hotkey);
        assert_eq!(w.len(), 1);
        let (s, w) = Settings::from_toml("language = 3\n[hotkeys]\ncapture = 4\n");
        assert_eq!(s, Settings::default());
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn a_file_saved_with_a_utf8_bom_is_read() {
        // Notepad and PowerShell 5 write a BOM
        let (s, w) = Settings::from_toml("\u{feff}language = \"it\"\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.language, "it");
    }

    #[test]
    fn unknown_keys_are_ignored_and_broken_files_give_defaults() {
        let (s, w) = Settings::from_toml("future_key = 1\nlanguage = \"it\"\n");
        assert_eq!(s.language, "it");
        assert!(w.is_empty());
        let (s, w) = Settings::from_toml("this is = = not toml");
        assert_eq!(s, Settings::default());
        assert_eq!(w.len(), 1);
    }
}
