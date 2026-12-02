//! Where Snapix keeps its settings and log.
//! - `SNAPIX_DATA_DIR` set: that folder (tests, advanced users).
//! - MSIX: `%APPDATA%\Snapix` (Windows redirects it into the package's private folder).
//! - Installed (MSI, setup exe): `%APPDATA%\Snapix`.
//! - Portable: the exe's folder if it is writable, else `%APPDATA%\Snapix`.

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;

/// True when running from an MSIX package.
pub fn is_packaged() -> bool {
    let mut len = 0u32;
    // SAFETY: length query only (null buffer); any result other than "no package" means packaged.
    let r = unsafe { GetCurrentPackageFullName(&mut len, None) };
    r != APPMODEL_ERROR_NO_PACKAGE
}

/// `%APPDATA%\Snapix` (Roaming AppData via `SHGetKnownFolderPath`).
pub fn appdata_dir() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: the returned PWSTR is copied, then freed with CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None).ok()?;
        let dir = PathBuf::from(p.to_string().ok()?);
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        Some(dir.join("Snapix"))
    }
}

/// Windows' Screenshots folder (`Pictures\Screenshots`, where PrintScreen saves), else Pictures.
pub fn screenshots_dir() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
    for id in [&FOLDERID_Screenshots, &FOLDERID_Pictures] {
        // SAFETY: the returned PWSTR is copied, then freed with CoTaskMemFree.
        unsafe {
            if let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None) {
                let dir = p.to_string().ok().map(PathBuf::from);
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                if dir.is_some() {
                    return dir;
                }
            }
        }
    }
    None
}

/// The desktop wallpaper's file (None for a solid colour or a slideshow without a current file).
pub fn wallpaper() -> Option<PathBuf> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut buf = [0u16; 1024];
    // SAFETY: buffer of the length passed.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    (n > 0 && p.is_file()).then_some(p)
}

/// Local date and time for file names: `2026-11-27_21-05-09`.
pub fn timestamp() -> String {
    // SAFETY: plain query.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// `dir/Snapix_<timestamp>.<ext>`, with `_2`, `_3`… if that name is taken.
pub fn screenshot_path(dir: &Path, ext: &str) -> PathBuf {
    let base = format!("Snapix_{}", timestamp());
    let mut p = dir.join(format!("{base}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base}_{n}.{ext}"));
        n += 1;
    }
    p
}

/// Can we create files in `dir`? (Probes with a temp file: ACLs and read-only media both count.)
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".snapix-probe-{}", std::process::id()));
    let ok = std::fs::File::create_new(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// The decision, separated from the system queries so it can be tested.
pub fn choose(
    env_override: Option<PathBuf>,
    packaged: bool,
    exe_dir: Option<PathBuf>,
    exe_dir_writable: bool,
    appdata: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(p) = env_override.filter(|p| !p.as_os_str().is_empty()) {
        return Some(p);
    }
    if !packaged && exe_dir_writable {
        return exe_dir;
    }
    appdata
}

/// The data folder, created if missing.
pub fn data_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let packaged = is_packaged();
    // installed by the setup exe (its uninstaller sits next to the exe): %APPDATA%, even when the
    // install folder is writable (a per-user install in %LOCALAPPDATA%\Programs)
    let installed = exe_dir.as_deref().is_some_and(|d| d.join("unins000.exe").is_file());
    let exe_writable = !packaged && !installed && exe_dir.as_deref().is_some_and(writable);
    let dir = choose(
        std::env::var_os("SNAPIX_DATA_DIR").map(PathBuf::from),
        packaged,
        exe_dir,
        exe_writable,
        appdata_dir(),
    )?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision() {
        let (exe, app, env) = (
            Some(PathBuf::from("C:/p")),
            Some(PathBuf::from("C:/a")),
            Some(PathBuf::from("C:/e")),
        );
        assert_eq!(
            choose(env.clone(), true, exe.clone(), true, app.clone()),
            env,
            "override wins"
        );
        assert_eq!(
            choose(Some(PathBuf::new()), false, exe.clone(), true, app.clone()),
            exe,
            "empty override ignored"
        );
        assert_eq!(
            choose(None, false, exe.clone(), true, app.clone()),
            exe,
            "portable: next to the exe"
        );
        assert_eq!(
            choose(None, false, exe.clone(), false, app.clone()),
            app,
            "read-only exe folder: AppData"
        );
        assert_eq!(choose(None, true, exe.clone(), true, app.clone()), app, "MSIX: AppData");
    }

    #[test]
    fn this_process_is_not_packaged_and_temp_is_writable() {
        assert!(!is_packaged());
        assert!(writable(&std::env::temp_dir()));
        assert!(!writable(Path::new("Z:/surely/not/a/real/folder")));
        assert!(appdata_dir().is_some_and(|p| p.ends_with("Snapix")));
        assert!(screenshots_dir().is_some());
        let t = timestamp();
        assert_eq!(t.len(), 19, "{t}");
        let d = std::env::temp_dir().join(format!("snapix-names-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = screenshot_path(&d, "png");
        std::fs::write(&a, b"x").unwrap();
        let b = screenshot_path(&d, "png");
        assert_ne!(a, b, "a taken name gets a suffix");
        assert!(b.to_string_lossy().ends_with("_2.png") || b.file_name() != a.file_name());
        let _ = std::fs::remove_dir_all(&d);
    }
}
