//! "High-performance graphics for Java": the Windows per-user graphics preference
//! (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`, value name = full path of the program,
//! data `GpuPreference=2;`) for the Java that is about to start. Opt-in, per user, no admin rights,
//! reversible.
//!
//! Rules:
//! - Only a value named after an absolute path to `java.exe` or `javaw.exe` is ever written.
//! - A value that is there and was not written by Hengst is never changed ("set by Windows").
//! - What Hengst writes is noted first in a book (`<root>/gpu-preferences.json`, written
//!   atomically), then written; turning it off removes each noted value that still holds exactly
//!   what Hengst wrote. A value the user changed meanwhile stays and is reported.
//! - Everything goes through the seam [`GpuStore`]. The real registry key is reached only through
//!   `RegistryStore::user_gpu_preferences`, which does not exist in this crate's test builds; tests
//!   use [`MemoryStore`], [`FileStore`] or a scratch key below `HKCU\Software\HengstClient-test-*`.

use crate::paths::{write_atomic_sync, Paths, Replace};
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The data Hengst writes: "high performance".
pub const HIGH_PERFORMANCE: &str = "GpuPreference=2;";

/// The book of values Hengst wrote, in the data folder.
pub const BOOK_FILE: &str = "gpu-preferences.json";

/// `<root>/gpu-preferences.json`.
pub fn book_path(paths: &Paths) -> PathBuf {
    paths.root().join(BOOK_FILE)
}

/// Where graphics preferences are kept, by program path.
pub trait GpuStore {
    fn get(&self, exe: &str) -> Result<Option<String>>;
    fn set(&self, exe: &str, data: &str) -> Result<()>;
    fn remove(&self, exe: &str) -> Result<()>;
}

/// The preference of one program, as Hengst sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GpuState {
    /// No preference for this program.
    Unset,
    /// Hengst has just written it.
    Set,
    /// Written by Hengst earlier and unchanged.
    Ours,
    /// Set by Windows, the user or another program; Hengst leaves it alone.
    Foreign,
}

/// What `revert_all` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reverted {
    /// Program paths whose value Hengst removed.
    pub removed: Vec<String>,
    /// Program paths whose value was changed after Hengst wrote it; they stay as they are.
    pub changed: Vec<String>,
}

/// The book: program path to the data Hengst wrote for it.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Book {
    format: u32,
    written: BTreeMap<String, String>,
}

impl Book {
    fn empty() -> Self {
        Book {
            format: 1,
            written: BTreeMap::new(),
        }
    }

    /// The book at `path`; `None` when there is none. A book that cannot be read stops everything
    /// (its text is never quoted).
    fn load(path: &Path) -> Result<Option<Book>> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Book>(&bytes)
                .ok()
                .filter(|b| b.format == 1)
                .map(Some)
                .ok_or_else(|| {
                    Error::GpuPreference("the record of written preferences is unreadable".into())
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, path: &Path) -> Result<()> {
        write_atomic_sync(path, &serde_json::to_vec_pretty(self)?, Replace::Always)?;
        Ok(())
    }
}

/// The value name for `exe`: an absolute path on a drive (`C:\…`) to `java.exe` or `javaw.exe`
/// (any case), as text. No UNC (`\\server\share`, `//server/share`), no device or verbatim prefix
/// (`\\?\`, `\\.\`) and no `..` component: a start passes a managed runtime under the data folder
/// or the chosen Java as `validate_java` returns it (canonical, verbatim prefix removed).
fn value_name(exe: &Path) -> Result<&str> {
    use std::path::{Component, Prefix};
    let java = exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("java.exe") || n.eq_ignore_ascii_case("javaw.exe"));
    let mut parts = exe.components();
    let on_drive = matches!(
        parts.next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
    ) && parts.all(|c| !matches!(c, Component::ParentDir));
    match exe.to_str() {
        Some(name)
            if java
                && on_drive
                && exe.is_absolute()
                && !name.contains('\0')
                && !name.starts_with(['\\', '/']) =>
        {
            Ok(name)
        }
        _ => Err(Error::GpuPreference(
            "only an absolute path to java.exe or javaw.exe is accepted".into(),
        )),
    }
}

fn state(current: Option<&str>, noted: Option<&str>) -> GpuState {
    match current {
        None => GpuState::Unset,
        Some(v) if noted == Some(v) => GpuState::Ours,
        Some(_) => GpuState::Foreign,
    }
}

/// Writes "high performance" for `exe` unless a value is there already: `Set` when written now,
/// `Ours` when Hengst's value is there, `Foreign` when another value is there (left alone). The
/// book notes the value before it is written; a failed write takes the note back.
pub fn ensure_high_performance(
    store: &(impl GpuStore + ?Sized),
    book: &Path,
    exe: &Path,
) -> Result<GpuState> {
    let name = value_name(exe)?;
    let mut noted = Book::load(book)?.unwrap_or_else(Book::empty);
    let current = store.get(name)?;
    match state(
        current.as_deref(),
        noted.written.get(name).map(String::as_str),
    ) {
        GpuState::Unset => {}
        other => return Ok(other),
    }
    noted.written.insert(name.into(), HIGH_PERFORMANCE.into());
    noted.save(book)?;
    if let Err(e) = store.set(name, HIGH_PERFORMANCE) {
        noted.written.remove(name);
        noted.save(book)?;
        return Err(e);
    }
    Ok(GpuState::Set)
}

/// The state of `exe`'s preference, without writing anything.
pub fn status(store: &(impl GpuStore + ?Sized), book: &Path, exe: &Path) -> Result<GpuState> {
    let name = value_name(exe)?;
    let noted = Book::load(book)?.unwrap_or_else(Book::empty);
    Ok(state(
        store.get(name)?.as_deref(),
        noted.written.get(name).map(String::as_str),
    ))
}

/// Removes every value Hengst wrote that still holds what it wrote; values changed since are
/// left and reported, and no longer count as Hengst's. When a removal fails, the book keeps the
/// entries not yet handled and the error is returned. The book is a file the user can edit: an
/// entry Hengst could not have written (a name `value_name` refuses, data other than
/// `HIGH_PERFORMANCE`) is dropped without touching the store.
pub fn revert_all(store: &(impl GpuStore + ?Sized), book: &Path) -> Result<Reverted> {
    let Some(mut noted) = Book::load(book)? else {
        return Ok(Reverted::default());
    };
    let mut done = Reverted::default();
    let entries: BTreeMap<String, String> = std::mem::take(&mut noted.written)
        .into_iter()
        .filter(|(name, data)| {
            data == HIGH_PERFORMANCE && value_name(Path::new(name)).is_ok_and(|n| n == name)
        })
        .collect();
    let mut rest = entries.into_iter();
    while let Some((name, data)) = rest.next() {
        let result = match store.get(&name) {
            Ok(Some(v)) if v == data => store
                .remove(&name)
                .map(|()| done.removed.push(name.clone())),
            Ok(Some(_)) => {
                done.changed.push(name.clone());
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            noted.written.insert(name, data);
            noted.written.extend(rest);
            noted.save(book)?;
            return Err(e);
        }
    }
    noted.save(book)?;
    Ok(done)
}

/// A store in memory, for tests.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, String>>,
    sets: Mutex<usize>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// A copy of every value.
    pub fn values(&self) -> BTreeMap<String, String> {
        self.values.lock().unwrap().clone()
    }

    /// How often `set` was called.
    pub fn sets(&self) -> usize {
        *self.sets.lock().unwrap()
    }
}

impl GpuStore for MemoryStore {
    fn get(&self, exe: &str) -> Result<Option<String>> {
        Ok(self.values.lock().unwrap().get(exe).cloned())
    }
    fn set(&self, exe: &str, data: &str) -> Result<()> {
        *self.sets.lock().unwrap() += 1;
        self.values.lock().unwrap().insert(exe.into(), data.into());
        Ok(())
    }
    fn remove(&self, exe: &str) -> Result<()> {
        self.values.lock().unwrap().remove(exe);
        Ok(())
    }
}

/// A store in a JSON file (an object of program path to data), for the end-to-end build of the
/// desktop app, which must never touch the registry. Written atomically.
#[derive(Clone, Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl FileStore {
    fn read(&self) -> Result<BTreeMap<String, String>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    fn write(&self, values: &BTreeMap<String, String>) -> Result<()> {
        write_atomic_sync(
            &self.path,
            &serde_json::to_vec_pretty(values)?,
            Replace::Always,
        )?;
        Ok(())
    }
}

impl GpuStore for FileStore {
    fn get(&self, exe: &str) -> Result<Option<String>> {
        Ok(self.read()?.remove(exe))
    }
    fn set(&self, exe: &str, data: &str) -> Result<()> {
        let mut values = self.read()?;
        values.insert(exe.into(), data.into());
        self.write(&values)
    }
    fn remove(&self, exe: &str) -> Result<()> {
        let mut values = self.read()?;
        if values.remove(exe).is_some() {
            self.write(&values)?;
        }
        Ok(())
    }
}

/// The values below a key of `HKEY_CURRENT_USER`.
#[cfg(windows)]
#[derive(Clone, Debug)]
pub struct RegistryStore {
    subkey: Vec<u16>,
}

#[cfg(windows)]
impl RegistryStore {
    /// The real per-user graphics preferences. Not compiled into this crate's tests, so no test
    /// here can reach the key.
    #[cfg(not(test))]
    pub fn user_gpu_preferences() -> Self {
        Self::under(r"Software\Microsoft\DirectX\UserGpuPreferences")
    }

    /// The key `HKCU\<subkey>`; besides `user_gpu_preferences`, only the test on a scratch key
    /// calls it.
    pub(crate) fn under(subkey: &str) -> Self {
        Self {
            subkey: wide(subkey),
        }
    }
}

/// NUL-terminated UTF-16.
#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A registry call that failed; only the code is reported.
#[cfg(windows)]
fn registry_error(code: u32) -> Error {
    Error::GpuPreference(format!("registry error {code}"))
}

#[cfg(windows)]
impl GpuStore for RegistryStore {
    fn get(&self, exe: &str) -> Result<Option<String>> {
        use windows_sys::Win32::Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS,
        };
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ,
        };
        let name = wide(exe);
        let mut buf: Vec<u16> = vec![0; 64];
        loop {
            let mut bytes = (buf.len() * 2) as u32;
            // SAFETY: subkey and name are NUL-terminated UTF-16 strings; `buf` is writable for
            // `bytes` bytes, and the call writes at most that many.
            let code = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    self.subkey.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            match code {
                ERROR_SUCCESS => {
                    // The size counts the terminating NUL.
                    let len = (bytes as usize / 2).saturating_sub(1);
                    return String::from_utf16(&buf[..len])
                        .map(Some)
                        .map_err(|_| Error::GpuPreference("the value is not text".into()));
                }
                ERROR_FILE_NOT_FOUND => return Ok(None),
                ERROR_MORE_DATA => buf.resize((bytes as usize).div_ceil(2) + 1, 0),
                other => return Err(registry_error(other)),
            }
        }
    }

    fn set(&self, exe: &str, data: &str) -> Result<()> {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
        let (name, data) = (wide(exe), wide(data));
        // SAFETY: subkey and name are NUL-terminated UTF-16; `data` is readable for the byte
        // count given, which includes its terminating NUL as REG_SZ requires.
        let code = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                self.subkey.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        match code {
            ERROR_SUCCESS => Ok(()),
            other => Err(registry_error(other)),
        }
    }

    fn remove(&self, exe: &str) -> Result<()> {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, HKEY_CURRENT_USER};
        let name = wide(exe);
        // SAFETY: subkey and name are NUL-terminated UTF-16 strings that live across the call.
        let code =
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, self.subkey.as_ptr(), name.as_ptr()) };
        match code {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(registry_error(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const JAVA: &str = r"C:\Hengst\runtime\java-runtime-delta\bin\javaw.exe";

    fn exe() -> &'static Path {
        Path::new(JAVA)
    }

    fn book_in(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join(BOOK_FILE)
    }

    fn book_json(book: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(book).unwrap()).unwrap()
    }

    #[test]
    fn writes_high_performance_when_empty() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        assert_eq!(status(&store, &book, exe()).unwrap(), GpuState::Unset);
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Set
        );
        assert_eq!(
            store.values(),
            BTreeMap::from([(JAVA.to_string(), "GpuPreference=2;".to_string())])
        );
        assert_eq!(status(&store, &book, exe()).unwrap(), GpuState::Ours);
        assert_eq!(
            book_json(&book),
            serde_json::json!({ "format": 1, "written": { JAVA: "GpuPreference=2;" } })
        );
    }

    #[test]
    fn foreign_value_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        // Power saving, set in the Windows settings; and the same text Hengst would write, but
        // not written by Hengst.
        for foreign in ["GpuPreference=1;", "GpuPreference=2;"] {
            store.set(JAVA, foreign).unwrap();
            let before = store.sets();
            assert_eq!(
                ensure_high_performance(&store, &book, exe()).unwrap(),
                GpuState::Foreign
            );
            assert_eq!(status(&store, &book, exe()).unwrap(), GpuState::Foreign);
            assert_eq!(store.get(JAVA).unwrap().as_deref(), Some(foreign));
            assert_eq!(store.sets(), before, "nothing written");
            assert!(!book.exists(), "nothing noted");
            // Not ours, so turning it off leaves it too.
            assert_eq!(revert_all(&store, &book).unwrap(), Reverted::default());
            assert_eq!(store.get(JAVA).unwrap().as_deref(), Some(foreign));
        }
    }

    #[test]
    fn tampered_book_cannot_make_revert_remove_other_values() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        // Values of other programs under the key, and a book someone edited to name them, with
        // exactly the data the store holds.
        let victims = [
            (r"C:\Games\game.exe", "GpuPreference=2;"),
            (r"C:\Tools\java.exe", "GpuPreference=1;"),
            (r"\\server\share\java.exe", "GpuPreference=2;"),
            (r"C:\x\..\Windows\java.exe", "GpuPreference=2;"),
            ("relative\\java.exe", "GpuPreference=2;"),
        ];
        for (name, data) in victims {
            store.set(name, data).unwrap();
        }
        let written: serde_json::Map<String, serde_json::Value> = victims
            .iter()
            .map(|(n, d)| (n.to_string(), serde_json::Value::from(*d)))
            .chain([(JAVA.to_string(), HIGH_PERFORMANCE.into())])
            .collect();
        store.set(JAVA, HIGH_PERFORMANCE).unwrap();
        std::fs::write(
            &book,
            serde_json::to_vec(&serde_json::json!({ "format": 1, "written": written })).unwrap(),
        )
        .unwrap();
        let done = revert_all(&store, &book).unwrap();
        assert_eq!(done.removed, vec![JAVA.to_string()]);
        assert!(done.changed.is_empty());
        for (name, data) in victims {
            assert_eq!(store.get(name).unwrap().as_deref(), Some(data), "{name}");
        }
        // The forged entries are dropped from the book, not kept for a later revert.
        assert_eq!(
            book_json(&book),
            serde_json::json!({ "format": 1, "written": {} })
        );
    }

    #[test]
    fn value_name_refuses_unc_device_and_parent_paths() {
        for bad in [
            r"\\server\share\bin\java.exe",
            "//server/share/bin/java.exe",
            r"\\?\C:\jdk\bin\java.exe",
            r"\\.\C:\jdk\bin\java.exe",
            r"\\?\UNC\server\share\java.exe",
            r"C:\jdk\..\bin\java.exe",
            r"C:\jdk\bin\..\java.exe",
            r"C:\jdk\bin\notjava.exe",
            r"jdk\bin\java.exe",
        ] {
            assert!(
                matches!(value_name(Path::new(bad)), Err(Error::GpuPreference(_))),
                "{bad}"
            );
        }
        // The forms a start passes: a managed runtime under the data folder, and the chosen Java
        // as `validate_java` returns it (canonical, verbatim prefix removed).
        for good in [
            JAVA,
            r"D:\jdk-21\bin\JAVA.EXE",
            r"C:\Program Files\Java\bin\java.exe",
        ] {
            assert_eq!(value_name(Path::new(good)).unwrap(), good);
        }
    }

    #[test]
    fn own_value_is_not_written_twice() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        ensure_high_performance(&store, &book, exe()).unwrap();
        for _ in 0..3 {
            assert_eq!(
                ensure_high_performance(&store, &book, exe()).unwrap(),
                GpuState::Ours
            );
        }
        assert_eq!(store.sets(), 1);
    }

    #[test]
    fn revert_removes_only_our_unchanged_values() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        let other = r"D:\Games\other\javaw.exe";
        let java = r"C:\Hengst\runtime\jre-legacy\bin\java.exe";
        store.set(other, "GpuPreference=1;").unwrap();
        ensure_high_performance(&store, &book, exe()).unwrap();
        ensure_high_performance(&store, &book, Path::new(java)).unwrap();
        let r = revert_all(&store, &book).unwrap();
        let mut removed = r.removed.clone();
        removed.sort();
        assert_eq!(removed, [JAVA, java]);
        assert!(r.changed.is_empty());
        assert_eq!(
            store.values(),
            BTreeMap::from([(other.to_string(), "GpuPreference=1;".to_string())])
        );
        assert_eq!(
            book_json(&book),
            serde_json::json!({ "format": 1, "written": {} })
        );
        // Turning it off twice changes nothing more.
        assert_eq!(revert_all(&store, &book).unwrap(), Reverted::default());
    }

    #[test]
    fn revert_reports_values_changed_by_the_user() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        ensure_high_performance(&store, &book, exe()).unwrap();
        // The user picks "power saving" in the Windows settings afterwards.
        store.set(JAVA, "GpuPreference=1;").unwrap();
        assert_eq!(status(&store, &book, exe()).unwrap(), GpuState::Foreign);
        let r = revert_all(&store, &book).unwrap();
        assert_eq!(
            r,
            Reverted {
                removed: Vec::new(),
                changed: vec![JAVA.to_string()]
            }
        );
        assert_eq!(
            store.get(JAVA).unwrap().as_deref(),
            Some("GpuPreference=1;")
        );
        // No longer Hengst's: a later start leaves it alone as well.
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Foreign
        );
        // A value the user removed: nothing to do, nothing reported.
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        ensure_high_performance(&store, &book, exe()).unwrap();
        store.remove(JAVA).unwrap();
        assert_eq!(revert_all(&store, &book).unwrap(), Reverted::default());
    }

    #[test]
    fn other_fields_of_the_value_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        // Windows writes other settings into the same value ("Optimizations for windowed games").
        for value in [
            "SwapEffectUpgradeEnable=1;",
            "SwapEffectUpgradeEnable=1;GpuPreference=2;",
        ] {
            store.set(JAVA, value).unwrap();
            assert_eq!(
                ensure_high_performance(&store, &book, exe()).unwrap(),
                GpuState::Foreign
            );
            assert_eq!(store.get(JAVA).unwrap().as_deref(), Some(value));
        }
    }

    /// A store that checks the book already names the program when its value is written, and can
    /// be told to fail.
    struct Checking<'a> {
        inner: MemoryStore,
        book: &'a Path,
        fail: Cell<bool>,
    }

    impl GpuStore for Checking<'_> {
        fn get(&self, exe: &str) -> Result<Option<String>> {
            self.inner.get(exe)
        }
        fn set(&self, exe: &str, data: &str) -> Result<()> {
            let noted = book_json(self.book)["written"][exe]
                .as_str()
                .map(String::from);
            assert_eq!(noted.as_deref(), Some(data), "noted before written");
            if self.fail.get() {
                return Err(Error::GpuPreference("test".into()));
            }
            self.inner.set(exe, data)
        }
        fn remove(&self, exe: &str) -> Result<()> {
            self.inner.remove(exe)
        }
    }

    #[test]
    fn book_is_written_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let book = book_in(&dir);
        let store = Checking {
            inner: MemoryStore::new(),
            book: &book,
            fail: Cell::new(true),
        };
        // A failed write takes the note back.
        assert!(matches!(
            ensure_high_performance(&store, &book, exe()),
            Err(Error::GpuPreference(_))
        ));
        assert_eq!(book_json(&book)["written"], serde_json::json!({}));
        store.fail.set(false);
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Set
        );
        // No temp file is left next to the book.
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [BOOK_FILE]);
    }

    #[test]
    fn an_unreadable_book_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        std::fs::write(&book, b"{ not json").unwrap();
        let err = ensure_high_performance(&store, &book, exe()).unwrap_err();
        assert!(matches!(err, Error::GpuPreference(_)), "{err}");
        assert!(!err.to_string().contains("not json"), "{err}");
        assert!(store.values().is_empty());
        assert!(revert_all(&store, &book).is_err());
        assert_eq!(std::fs::read(&book).unwrap(), b"{ not json");
    }

    #[test]
    fn only_absolute_java_paths_are_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let (store, book) = (MemoryStore::new(), book_in(&dir));
        for bad in [
            r"javaw.exe",
            r"bin\javaw.exe",
            r"C:\Windows\explorer.exe",
            r"C:\Games\game.exe",
            r"C:\j\javaw.exe.bak",
            r"C:\j\javaw",
            "C:\\j\\java\u{0}.exe",
        ] {
            let err = ensure_high_performance(&store, &book, Path::new(bad)).unwrap_err();
            assert!(matches!(err, Error::GpuPreference(_)), "{bad:?}: {err}");
            assert!(status(&store, &book, Path::new(bad)).is_err(), "{bad:?}");
        }
        assert!(store.values().is_empty());
        assert!(!book.exists());
        for ok in [r"C:\j\bin\java.exe", r"D:\Java\JDK 21\bin\JAVAW.EXE"] {
            ensure_high_performance(&store, &book, Path::new(ok)).unwrap();
        }
        assert_eq!(store.values().len(), 2);
    }

    #[test]
    fn file_store_keeps_values_in_one_json_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gpu-store.json");
        let store = FileStore::new(&file);
        assert_eq!(store.get(JAVA).unwrap(), None);
        store.remove(JAVA).unwrap();
        store.set(JAVA, "GpuPreference=2;").unwrap();
        store.set("other", "x").unwrap();
        assert_eq!(
            FileStore::new(&file).get(JAVA).unwrap().as_deref(),
            Some("GpuPreference=2;")
        );
        store.remove(JAVA).unwrap();
        assert_eq!(store.get(JAVA).unwrap(), None);
        assert_eq!(store.get("other").unwrap().as_deref(), Some("x"));
        let book = book_in(&dir);
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Set
        );
        assert_eq!(revert_all(&store, &book).unwrap().removed, [JAVA]);
    }

    /// The registry store on a scratch key of this test process (`HKCU\Software\
    /// HengstClient-test-<pid>`), deleted afterwards even when the test fails. The real key is
    /// not reachable from here: `user_gpu_preferences` does not exist in test builds.
    #[cfg(windows)]
    #[test]
    fn registry_store_roundtrip_under_a_scratch_key() {
        use windows_sys::Win32::System::Registry::{RegDeleteKeyW, HKEY_CURRENT_USER};
        struct Scratch(String);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let wide: Vec<u16> = self.0.encode_utf16().chain([0]).collect();
                // SAFETY: `wide` is a NUL-terminated UTF-16 string that lives across the call.
                unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide.as_ptr()) };
            }
        }
        let scratch = Scratch(format!(
            r"Software\HengstClient-test-{}",
            std::process::id()
        ));
        assert!(scratch.0.starts_with(r"Software\HengstClient-test-"));
        let store = RegistryStore::under(&scratch.0);

        // The key does not exist yet: nothing there, removing is fine.
        assert_eq!(store.get(JAVA).unwrap(), None);
        store.remove(JAVA).unwrap();
        store.set(JAVA, "SwapEffectUpgradeEnable=1;").unwrap();
        assert_eq!(
            store.get(JAVA).unwrap().as_deref(),
            Some("SwapEffectUpgradeEnable=1;")
        );
        store.remove(JAVA).unwrap();
        assert_eq!(store.get(JAVA).unwrap(), None);

        let dir = tempfile::tempdir().unwrap();
        let book = book_in(&dir);
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Set
        );
        assert_eq!(
            store.get(JAVA).unwrap().as_deref(),
            Some("GpuPreference=2;")
        );
        assert_eq!(
            ensure_high_performance(&store, &book, exe()).unwrap(),
            GpuState::Ours
        );
        assert_eq!(revert_all(&store, &book).unwrap().removed, [JAVA]);
        assert_eq!(store.get(JAVA).unwrap(), None);
        drop(scratch);
        // The scratch key is gone: a fresh store sees nothing.
        let gone = RegistryStore::under(&format!(
            r"Software\HengstClient-test-{}",
            std::process::id()
        ));
        assert_eq!(gone.get(JAVA).unwrap(), None);
    }

    /// The real key is reached through `RegistryStore::user_gpu_preferences` only, which this
    /// crate's tests cannot call (it is not compiled into them), and nothing in the workspace but
    /// this file names the key or calls that constructor. A later caller (the desktop app) has to
    /// be added to `ALLOWED` here, where a reviewer sees it.
    #[test]
    fn the_real_key_is_named_in_this_file_only() {
        // The desktop app's real run builds its store there (`gpu_store`), in no test build.
        const ALLOWED: &[&str] = &["apps/desktop/src-tauri/src/startup.rs"];
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let this = Path::new("crates/hengst-core/src/perf/gpu.rs");
        let mut found = Vec::new();
        let mut stack = vec![root.join("crates"), root.join("apps")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if !["target", "node_modules", "dist", ".git"].contains(&name.as_str()) {
                        stack.push(path);
                    }
                } else if name.ends_with(".rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    if text.contains("UserGpuPreferences") || text.contains("user_gpu_preferences")
                    {
                        let rel = path.strip_prefix(&root).unwrap().to_path_buf();
                        found.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        found.sort();
        let mut expected: Vec<String> = ALLOWED.iter().map(|s| s.to_string()).collect();
        expected.push(this.to_string_lossy().into_owned());
        expected.sort();
        assert_eq!(found, expected);
    }
}
