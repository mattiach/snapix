//! Atomic writes: write a hidden temp file in the destination folder, verify it,
//! commit with `MoveFileExW`. On any error the destination is untouched and no temp file is left.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows::Win32::Storage::FileSystem::*;
use windows::core::PCWSTR;

#[derive(Debug)]
pub enum SaveError {
    Io(std::io::Error),
    /// The file read back does not verify; nothing was changed.
    Verify,
    /// The destination is open in another program.
    Locked,
    ReadOnly,
}

impl From<std::io::Error> for SaveError {
    fn from(e: std::io::Error) -> SaveError {
        SaveError::Io(e)
    }
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(e) => write!(f, "cannot write the file: {e}"),
            SaveError::Verify => write!(f, "the written file could not be read back correctly"),
            SaveError::Locked => write!(f, "the destination is in use by another program"),
            SaveError::ReadOnly => write!(f, "the destination is read-only"),
        }
    }
}

impl std::error::Error for SaveError {}

/// Every `SaveError::message_id` (the i18n test checks each exists).
pub const MESSAGE_IDS: &[&str] = &[
    "save-error-io",
    "save-error-verify",
    "save-error-locked",
    "save-error-read-only",
];

impl SaveError {
    /// Message id in `assets/i18n/*.ftl`.
    pub fn message_id(&self) -> &'static str {
        match self {
            SaveError::Io(_) => "save-error-io",
            SaveError::Verify => "save-error-verify",
            SaveError::Locked => "save-error-locked",
            SaveError::ReadOnly => "save-error-read-only",
        }
    }
}

const TMP_MARK: &str = ".sxtmp-";
const ORPHAN_AGE: Duration = Duration::from_secs(24 * 3600);
const MAX_NAME: usize = 255;

fn wide(p: &Path) -> Vec<u16> {
    win_path(p).into_iter().chain([0]).collect()
}

/// The path as UTF-16, in its `\\?\` form when long.
fn win_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().collect();
    let bs = b'\\' as u16;
    if w.len() < 248 || w.starts_with(&[bs, bs, b'?' as u16]) {
        return w;
    }
    let w: Vec<u16> = std::path::absolute(p).map_or(w, |a| a.as_os_str().encode_wide().collect());
    if w.starts_with(&[bs, bs, b'?' as u16]) || w.starts_with(&[bs, bs, b'.' as u16, bs]) {
        return w;
    }
    let mut v: Vec<u16> = if w.starts_with(&[bs, bs]) {
        r"\\?\UNC".encode_utf16().chain(w[1..].iter().copied()).collect()
    } else {
        r"\\?\".encode_utf16().chain(w.iter().copied()).collect()
    };
    for c in &mut v {
        if *c == b'/' as u16 {
            *c = bs;
        }
    }
    v
}

/// A random suffix for temp names (no RNG dependency: the std hasher is randomly seeded).
fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::hash::RandomState::new().build_hasher().finish()
}

fn temp_path(dst: &Path, mark: &str) -> PathBuf {
    let room = MAX_NAME - 1 - mark.len() - 8;
    let mut used = 0;
    let name: String = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= room
        })
        .collect();
    let n = random() as u32;
    dst.with_file_name(format!(".{name}{mark}{n:08x}"))
}

fn set_attributes(p: &Path, a: FILE_FLAGS_AND_ATTRIBUTES) {
    // SAFETY: NUL-terminated path alive for the call; a failure only leaves the attributes as they were.
    unsafe {
        let _ = SetFileAttributesW(PCWSTR(wide(p).as_ptr()), a);
    }
}

/// Temp files left by a crash more than 24 h ago in `dir` are removed. Only the names matching
/// the temp pattern are listed, not the whole folder (every save runs this).
pub fn clean_orphans(dir: &Path) {
    for name in temp_names(dir) {
        let path = dir.join(&name);
        let old = std::fs::symlink_metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() > ORPHAN_AGE);
        let name = name.to_string_lossy();
        if name.starts_with('.') && name.contains(TMP_MARK) && old {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Names in `dir` matching `.*<TMP_MARK>*` (`FindFirstFileExW`; the caller checks them again,
/// as the system also matches the 8.3 names).
fn temp_names(dir: &Path) -> Vec<std::ffi::OsString> {
    use std::os::windows::ffi::OsStringExt;
    let pattern = wide(&dir.join(format!(".*{TMP_MARK}*")));
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: NUL-terminated pattern alive for the call; `data` is the structure the basic
    // information level fills.
    let found = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let Ok(handle) = found else { return Vec::new() };
    let mut names = Vec::new();
    loop {
        let n = data
            .cFileName
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(data.cFileName.len());
        names.push(std::ffi::OsString::from_wide(&data.cFileName[..n]));
        // SAFETY: open search handle, the same structure.
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            break;
        }
    }
    // SAFETY: the handle FindFirstFileExW returned, closed once.
    unsafe {
        let _ = FindClose(handle);
    }
    names
}

fn win_err(e: windows::core::Error, dst: &Path) -> SaveError {
    let code = e.code().0 as u32 & 0xFFFF;
    if matches!(code, 5 | 1175) && attributes(dst) & FILE_ATTRIBUTE_READONLY.0 != 0 {
        return SaveError::ReadOnly;
    }
    // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33),
    // ERROR_UNABLE_TO_REMOVE_REPLACED (1175): the destination is open in another program
    if matches!(code, 5 | 32 | 33 | 1175) {
        SaveError::Locked
    } else {
        SaveError::Io(std::io::Error::other(e.message().trim_end_matches('.').to_string()))
    }
}

/// Write the hidden temp file next to `dst` and verify it (points 2–3).
fn write_temp(dst: &Path, bytes: &[u8], verify: impl Fn(&[u8]) -> bool) -> Result<PathBuf, SaveError> {
    if let Some(dir) = dst.parent() {
        clean_orphans(dir);
    }
    let tmp = temp_path(dst, TMP_MARK);
    let result = (|| {
        let mut f = std::fs::File::create_new(&tmp)?;
        set_attributes(&tmp, FILE_ATTRIBUTE_HIDDEN);
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if !verify(&std::fs::read(&tmp)?) {
            return Err(SaveError::Verify);
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(tmp),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Write `bytes` to `dst` atomically. `verify` receives the bytes read back from the temp file
/// (e.g. decodes the header) and must return true.
pub fn write_atomic(dst: &Path, bytes: &[u8], verify: impl Fn(&[u8]) -> bool) -> Result<(), SaveError> {
    let tmp = write_temp(dst, bytes, verify)?;
    // attributes of the file being replaced (0 = there is none), given back after the move
    let previous = attributes(dst) & KEPT_ATTRIBUTES;
    // SAFETY: both paths NUL-terminated and alive for the call.
    let moved = unsafe {
        MoveFileExW(
            PCWSTR(wide(&tmp).as_ptr()),
            PCWSTR(wide(dst).as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if let Err(e) = moved {
        let _ = std::fs::remove_file(&tmp);
        return Err(win_err(e, dst));
    }
    // the destination now has the temp's attributes (hidden): the replaced file's, or plain
    set_attributes(
        dst,
        match previous {
            0 => FILE_ATTRIBUTE_NORMAL,
            a => FILE_FLAGS_AND_ATTRIBUTES(a),
        },
    );
    Ok(())
}

/// Attributes `SetFileAttributesW` can give back to a replaced file (read-only refuses the move).
const KEPT_ATTRIBUTES: u32 = FILE_ATTRIBUTE_HIDDEN.0
    | FILE_ATTRIBUTE_SYSTEM.0
    | FILE_ATTRIBUTE_ARCHIVE.0
    | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0
    | FILE_ATTRIBUTE_OFFLINE.0;

fn attributes(p: &Path) -> u32 {
    // SAFETY: NUL-terminated path alive for the call.
    match unsafe { GetFileAttributesW(PCWSTR(wide(p).as_ptr())) } {
        INVALID_FILE_ATTRIBUTES => 0,
        a => a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("snapix-atomic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn temps(d: &Path) -> usize {
        std::fs::read_dir(d)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(TMP_MARK))
            .count()
    }

    #[test]
    fn writes_replaces_and_leaves_no_temp() {
        let d = dir("ok");
        let p = d.join("a.png");
        write_atomic(&p, b"one", |_| true).unwrap();
        write_atomic(&p, b"two", |b| b == b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        let attrs = std::os::windows::fs::MetadataExt::file_attributes(&std::fs::metadata(&p).unwrap());
        assert_eq!(attrs & 0x2, 0, "destination must not stay hidden");
        assert_eq!(temps(&d), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_replaced_file_keeps_its_attributes() {
        let d = dir("attrs");
        let p = d.join("a.png");
        std::fs::write(&p, b"original").unwrap();
        set_attributes(
            &p,
            FILE_FLAGS_AND_ATTRIBUTES(FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0),
        );
        write_atomic(&p, b"new", |_| true).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"new");
        let a = attributes(&p);
        assert_ne!(a & FILE_ATTRIBUTE_HIDDEN.0, 0, "hidden by its owner: stays hidden");
        assert_ne!(a & FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0, 0);
        let q = d.join("new.png");
        write_atomic(&q, b"new", |_| true).unwrap();
        assert_eq!(attributes(&q) & FILE_ATTRIBUTE_HIDDEN.0, 0, "a new file is visible");
        assert_eq!(temps(&d), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_verify_keeps_original() {
        let d = dir("verify");
        let p = d.join("a.png");
        std::fs::write(&p, b"original").unwrap();
        assert!(matches!(write_atomic(&p, b"new", |_| false), Err(SaveError::Verify)));
        assert_eq!(std::fs::read(&p).unwrap(), b"original");
        assert_eq!(temps(&d), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn locked_destination_keeps_original() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("locked");
        let p = d.join("a.png");
        std::fs::write(&p, b"original").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        let r = write_atomic(&p, b"new", |_| true);
        assert!(matches!(r, Err(SaveError::Locked)), "{r:?}");
        drop(lock);
        assert_eq!(std::fs::read(&p).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "only the original is left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_orphans_are_cleaned() {
        let d = dir("orphan");
        let orphan = d.join(".x.png.sxtmp-deadbeef");
        let fresh = d.join(".y.png.sxtmp-cafebabe");
        let others = [d.join("x.png.sxtmp-deadbeef"), d.join(".x.png")];
        let old = SystemTime::now() - Duration::from_secs(25 * 3600);
        for p in others.iter().chain([&orphan, &fresh]) {
            std::fs::write(p, b"").unwrap();
            if *p != fresh {
                std::fs::File::options()
                    .write(true)
                    .open(p)
                    .unwrap()
                    .set_modified(old)
                    .unwrap();
            }
        }
        clean_orphans(&d);
        assert!(!orphan.exists() && fresh.exists());
        assert!(others.iter().all(|p| p.exists()), "only hidden temp files are orphans");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn hidden(p: &Path) -> bool {
        attributes(p) & FILE_ATTRIBUTE_HIDDEN.0 != 0
    }

    fn units(p: &Path) -> usize {
        p.file_name().unwrap().to_string_lossy().encode_utf16().count()
    }

    #[test]
    fn full_paths_above_max_path() {
        let d = dir("long");
        let mut folder = d.clone();
        while folder.as_os_str().len() < 270 {
            folder.push("cartella-lunga");
        }
        std::fs::create_dir_all(&folder).unwrap();
        let p = folder.join("a.png");
        assert!(p.as_os_str().len() > 260);
        std::fs::write(&p, b"original").unwrap();
        write_atomic(&p, b"one", |b| b == b"one").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"one");
        assert!(!hidden(&p));
        assert_eq!(temps(&folder), 0);
        let orphan = folder.join(".a.png.sxtmp-deadbeef");
        std::fs::write(&orphan, b"").unwrap();
        let old = SystemTime::now() - Duration::from_secs(25 * 3600);
        std::fs::File::options()
            .write(true)
            .open(&orphan)
            .unwrap()
            .set_modified(old)
            .unwrap();
        clean_orphans(&folder);
        assert!(!orphan.exists(), "found through the \\\\?\\ form");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_up_to_the_component_limit() {
        let d = dir("names");
        for stem in ["n".repeat(251), "漢".repeat(200), "𝄞".repeat(125)] {
            let p = d.join(format!("{stem}.png"));
            write_atomic(&p, b"one", |_| true).unwrap();
            write_atomic(&p, b"two", |_| true).unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), b"two");
            assert!(units(&temp_path(&p, TMP_MARK)) <= MAX_NAME);
        }
        assert_eq!(temps(&d), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn read_only_destination_is_not_called_locked() {
        let d = dir("readonly");
        let p = d.join("a.png");
        std::fs::write(&p, b"original").unwrap();
        set_attributes(&p, FILE_ATTRIBUTE_READONLY);
        let r = write_atomic(&p, b"new", |_| true);
        assert!(matches!(r, Err(SaveError::ReadOnly)), "{r:?}");
        assert_eq!(std::fs::read(&p).unwrap(), b"original");
        assert_eq!(temps(&d), 0);
        set_attributes(&p, FILE_ATTRIBUTE_NORMAL);
        let _ = std::fs::remove_dir_all(&d);
    }
}
