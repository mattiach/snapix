//! Start with Windows, unpackaged builds: a value under `HKCU\Software\Microsoft\Windows\
//! CurrentVersion\Run`. The MSIX package uses its manifest's `StartupTask` instead (registry writes
//! of a packaged app are virtualised and would have no effect), so callers check `is_packaged`.

use crate::error::{Error, Result};
use crate::wide;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::*;
use windows::core::PCWSTR;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The value's name: "Snapix", plus the instance suffix (tests use their own value).
pub fn value_name() -> String {
    format!("Snapix{}", crate::instance::suffix())
}

/// The command line registered for `name`, if any.
pub fn get(name: &str) -> Option<String> {
    let (key, name) = (wide(RUN), wide(name));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: buffer and its byte length; RRF_RT_REG_SZ accepts only strings.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as _),
            Some(&mut len),
        )
    };
    if r.is_err() {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n]))
}

/// Register (`Some(command line)`) or remove (`None`) the value `name`.
pub fn set(name: &str, command: Option<&str>) -> Result<()> {
    let (key, wname) = (wide(RUN), wide(name));
    let mut h = HKEY::default();
    // SAFETY: the key handle is closed below; strings are NUL-terminated and alive for the calls.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut h,
            None,
        )
        .ok()
        .map_err(|e| Error::new(e, "RegCreateKeyExW Run"))?;
        let r = match command {
            Some(c) => {
                let data: Vec<u8> = wide(c).iter().flat_map(|u| u.to_le_bytes()).collect();
                RegSetValueExW(h, PCWSTR(wname.as_ptr()), None, REG_SZ, Some(&data))
            }
            None => match RegDeleteValueW(h, PCWSTR(wname.as_ptr())) {
                e if e == ERROR_FILE_NOT_FOUND => windows::Win32::Foundation::ERROR_SUCCESS,
                e => e,
            },
        };
        let _ = RegCloseKey(h);
        r.ok().map_err(|e| Error::new(e, format!("Run value {name}")))
    }
}

/// The command line for this exe: its quoted path.
pub fn command_for(exe: &std::path::Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Open a page of Windows Settings (`ms-settings:…`).
pub fn open_settings_page(uri: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (op, file) = (wide("open"), wide(uri));
    // SAFETY: NUL-terminated strings alive for the call.
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_read_and_remove_a_value() {
        // a value of its own, never the real "Snapix"
        let name = format!("Snapix-test-{}", std::process::id());
        let cmd = command_for(std::path::Path::new(r"C:\Program Files\Snapix\snapix.exe"));
        assert_eq!(cmd, r#""C:\Program Files\Snapix\snapix.exe""#);
        set(&name, Some(&cmd)).unwrap();
        assert_eq!(get(&name).as_deref(), Some(cmd.as_str()));
        set(&name, None).unwrap();
        assert_eq!(get(&name), None);
        set(&name, None).expect("removing a missing value is fine");
    }
}
