//! The capture shortcut that works also when Snapix isn't running: a Start menu link (current user)
//! to `snapix.exe --capture` with a shortcut key. Explorer owns link shortcut keys, so it starts
//! Snapix (or a second instance that forwards the capture to the running one). Windows accepts
//! Ctrl+Alt combinations; Explorer can take a moment to notice a new or changed link.
//! Not for the MSIX package (its writes to the user's folders are virtualised): callers check
//! `paths::is_packaged`.

use crate::error::{Error, Result};
use crate::wide;
use snapix_core::hotkey::Hotkey;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::{Interface, PCWSTR};

/// Where the link goes: the user's Start menu Programs folder ("Snapix capture.lnk", plus the
/// instance suffix so tests never touch the real one).
pub fn path() -> Option<PathBuf> {
    // SAFETY: the returned string is freed with CoTaskMemFree after copying it.
    let dir = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Programs, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s?
    };
    Some(Path::new(&dir).join(format!("Snapix capture{}.lnk", crate::instance::suffix())))
}

/// The link's `WORD` hotkey: virtual key in the low byte, HOTKEYF_* in the high byte.
pub fn link_hotkey(h: &Hotkey) -> u16 {
    let mut mods = 0u16;
    if h.shift {
        mods |= 0x01;
    }
    if h.ctrl {
        mods |= 0x02;
    }
    if h.alt {
        mods |= 0x04;
    }
    (mods << 8) | (crate::hotkey::vk_of(h) as u16 & 0xFF)
}

fn com() {
    // SAFETY: plain call; "already initialised" (any apartment) is fine for an in-process object.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Write the link at `link` to `exe --capture` with shortcut `key`, or remove it (`None`).
pub fn set(link: &Path, target: Option<(&Path, &Hotkey)>) -> Result<()> {
    let Some((exe, key)) = target else {
        return match std::fs::remove_file(link) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error {
                kind: crate::error::Kind::Other,
                hresult: 0,
                context: format!("remove the launch link: {e}"),
            }),
            _ => Ok(()),
        };
    };
    // a link already right is left alone: Explorer keeps the key it registered for it
    if let Some((word, path)) = read(link)
        && word == link_hotkey(key)
        && path.eq_ignore_ascii_case(&exe.to_string_lossy())
    {
        return Ok(());
    }
    com();
    let wrap = |e: windows::core::Error| Error::new(e, "launch link");
    let (exe_w, args, desc, dir) = (
        wide(&exe.to_string_lossy()),
        wide("--capture"),
        wide("Snapix: capture"),
        wide(
            &exe.parent()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
    );
    let file = wide(&link.to_string_lossy());
    // SAFETY: COM objects released on drop; strings NUL-terminated and alive for the calls.
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(wrap)?;
        sl.SetPath(PCWSTR(exe_w.as_ptr())).map_err(wrap)?;
        sl.SetArguments(PCWSTR(args.as_ptr())).map_err(wrap)?;
        sl.SetDescription(PCWSTR(desc.as_ptr())).map_err(wrap)?;
        sl.SetWorkingDirectory(PCWSTR(dir.as_ptr())).map_err(wrap)?;
        sl.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0).map_err(wrap)?;
        sl.SetHotkey(link_hotkey(key)).map_err(wrap)?;
        let pf: IPersistFile = sl.cast().map_err(wrap)?;
        pf.Save(PCWSTR(file.as_ptr()), true).map_err(wrap)
    }
}

/// The shortcut key and target of an existing link (tests, diagnostics).
pub fn read(link: &Path) -> Option<(u16, String)> {
    com();
    let file = wide(&link.to_string_lossy());
    // SAFETY: as in `set`; the path buffer is written within its length.
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = sl.cast().ok()?;
        pf.Load(PCWSTR(file.as_ptr()), STGM_READ).ok()?;
        let key = sl.GetHotkey().ok()?;
        let mut buf = [0u16; 520];
        sl.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some((key, String::from_utf16_lossy(&buf[..n])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_hotkey_word() {
        let k: Hotkey = "Ctrl+Alt+S".parse().unwrap();
        assert_eq!(link_hotkey(&k), 0x0653, "HOTKEYF_CONTROL|HOTKEYF_ALT, 'S'");
        let k: Hotkey = "Ctrl+Alt+Shift+F9".parse().unwrap();
        assert_eq!(link_hotkey(&k), 0x0778);
    }

    #[test]
    fn write_read_and_remove_a_link() {
        // in the temp folder, never the Start menu
        let link = std::env::temp_dir().join(format!("snapix-link-test-{}.lnk", std::process::id()));
        let exe = std::env::current_exe().unwrap();
        let k: Hotkey = "Ctrl+Alt+S".parse().unwrap();
        set(&link, Some((&exe, &k))).unwrap();
        let (key, target) = read(&link).expect("link readable");
        assert_eq!(key, 0x0653);
        assert!(target.eq_ignore_ascii_case(&exe.to_string_lossy()), "{target}");
        set(&link, None).unwrap();
        assert!(!link.exists());
        set(&link, None).expect("removing a missing link is fine");
    }
}
