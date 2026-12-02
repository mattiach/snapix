//! The editor's menu bar: native Win32 menus through muda. File, Edit, View, and
//! Settings as a command of its own. An item's id is "<window id>:<action>"; the action is what
//! the editor's own shortcut or button does (`Editor::menu`), so the keys are only shown as text.

use crate::i18n::t;
use muda::{Menu, MenuItem, MenuTheme, PredefinedMenuItem, Submenu};

/// (action, message id, shortcut shown) of an item; `None` is a separator.
type Entry = Option<(&'static str, &'static str, &'static str)>;

#[rustfmt::skip]
const FILE: &[Entry] = &[
    Some(("capture", "tray-capture", "")), None,
    Some(("copy", "markup-copy", "Ctrl+C")),
    Some(("copy-text", "editor-copy-text", "Ctrl+Shift+C")),
    Some(("export", "markup-export", "Ctrl+S")), None,
    Some(("insert-image", "markup-insert-image", "")), None,
    Some(("close", "menu-close", "")),
];
#[rustfmt::skip]
const EDIT: &[Entry] = &[
    Some(("undo", "markup-undo", "Ctrl+Z")),
    Some(("redo", "markup-redo", "Ctrl+Y")), None,
    Some(("select-all", "menu-select-all", "Ctrl+A")),
    Some(("delete", "markup-delete", "Del")),
];
#[rustfmt::skip]
const VIEW: &[Entry] = &[
    Some(("mode-edit", "editor-mode-edit", "")),
    Some(("mode-beauty", "editor-mode-beauty", "")), None,
    Some(("fit", "menu-fit", "Ctrl+0")),
    Some(("original-size", "menu-original-size", "Ctrl+1")), None,
    Some(("rotate-left", "markup-rotate-left", "")),
    Some(("rotate-right", "markup-rotate-right", "")),
    Some(("flip-h", "markup-flip-h", "")),
    Some(("flip-v", "markup-flip-v", "")),
];

/// The id of `action` in the menus of window `window`, and back.
pub fn id(window: u64, action: &str) -> String {
    format!("{window}:{action}")
}
pub fn parse(id: &str) -> Option<(u64, &str)> {
    let (w, a) = id.split_once(':')?;
    Some((w.parse().ok()?, a))
}

/// A message as a menu text: the `menu-*` ones carry their own `&` access key; in the others a
/// `&` is a character (doubled, or Windows would take it as an access key).
fn text(msg: &str, key: &str) -> String {
    let mut s = t(msg);
    if !msg.starts_with("menu-") {
        s = s.replace('&', "&&");
    }
    if key.is_empty() { s } else { format!("{s}\t{key}") }
}

pub struct EditorMenu {
    bar: Menu,
    /// Every submenu and item with the message (and shortcut) of its text, to write it again in
    /// another language (`relabel`).
    subs: Vec<(&'static str, Submenu)>,
    items: Vec<(&'static str, &'static str, MenuItem)>,
    undo: MenuItem,
    redo: MenuItem,
    /// (undo, redo) enabled as last set.
    applied: Option<(bool, bool)>,
}

impl EditorMenu {
    pub fn build(window: u64) -> EditorMenu {
        let bar = Menu::new();
        let (mut subs, mut items, mut by_action) = (Vec::new(), Vec::new(), Vec::new());
        for (title, entries) in [("menu-file", FILE), ("menu-edit", EDIT), ("menu-view", VIEW)] {
            let sub = Submenu::new(t(title), true);
            for e in entries {
                let _ = match e {
                    Some((action, msg, key)) => {
                        let item = MenuItem::with_id(id(window, action), text(msg, key), true, None);
                        let r = sub.append(&item);
                        items.push((*msg, *key, item.clone()));
                        by_action.push((*action, item));
                        r
                    }
                    None => sub.append(&PredefinedMenuItem::separator()),
                };
            }
            let _ = bar.append(&sub);
            subs.push((title, sub));
        }
        let settings = MenuItem::with_id(id(window, "settings"), t("menu-settings"), true, None);
        let _ = bar.append(&settings);
        items.push(("menu-settings", "", settings));
        let find = |a: &str| {
            by_action
                .iter()
                .find(|(x, _)| *x == a)
                .map(|(_, i)| i.clone())
                .expect("in EDIT")
        };
        EditorMenu {
            undo: find("undo"),
            redo: find("redo"),
            bar,
            subs,
            items,
            applied: None,
        }
    }

    /// Every text again, in the language now in use (Settings changed it).
    pub fn relabel(&self) {
        for (msg, sub) in &self.subs {
            sub.set_text(t(msg));
        }
        for (msg, key, item) in &self.items {
            item.set_text(text(msg, key));
        }
    }

    /// Show the bar on the window `hwnd` (dark, like the editor).
    pub fn attach(&self, hwnd: isize) {
        // SAFETY: the editor's own live top-level window, on this (the UI) thread.
        if let Err(e) = unsafe { self.bar.init_for_hwnd_with_theme(hwnd, MenuTheme::Dark) } {
            log::warn!("menu bar: {e}");
        }
    }

    /// Undo and Redo enabled as the history allows (only written when it changed).
    pub fn update(&mut self, can_undo: bool, can_redo: bool) {
        if self.applied == Some((can_undo, can_redo)) {
            return;
        }
        self.undo.set_enabled(can_undo);
        self.redo.set_enabled(can_redo);
        self.applied = Some((can_undo, can_redo));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_texts() {
        assert_eq!(parse(&id(42, "copy-text")), Some((42, "copy-text")));
        assert_eq!(parse("x:copy"), None);
        assert_eq!(parse("copy"), None);
        // every item's text exists, and every action is one `Editor::menu` knows
        for e in FILE.iter().chain(EDIT).chain(VIEW).flatten() {
            assert!(!t(e.1).is_empty() && t(e.1) != e.1, "{} has no text", e.1);
            assert!(super::super::window::MENU_ACTIONS.contains(&e.0), "{} not handled", e.0);
        }
        assert_eq!(text("markup-copy", "Ctrl+C"), format!("{}\tCtrl+C", t("markup-copy")));
    }
}
