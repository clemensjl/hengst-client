//! The installation book `<instance>/hengst-content.json`: which files in `mods/` the launcher put
//! there, from which project and version, with their hashes. Files in `mods/` that are not in the
//! book are the user's own ("added by hand") and are never replaced.
//!
//! Format rule (as `instance.json`): read through `serde_json::Value`; a `format` above
//! `BOOK_FORMAT` makes the book read-only (every write is refused with `InstanceFormatTooNew`);
//! unknown top-level fields survive a write. Writes are atomic and happen under the per-instance
//! content lock.

use super::{safe_file_name, Provider};
use crate::instances::{instance_dir, is_link};
use crate::loaders::forge::{lock_file, LockTiming};
use crate::paths::{remove_stale_temps, write_atomic_sync, Paths, Replace};
use crate::{Error, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const BOOK_FILE: &str = "hengst-content.json";
pub(crate) const BOOK_FORMAT: u32 = 1;
pub(crate) const MODS_DIR: &str = "mods";
pub(crate) const DISABLED_SUFFIX: &str = ".disabled";
/// Thousands of entries fit; anything larger is not read.
const MAX_BOOK_BYTES: u64 = 8 * 1024 * 1024;
const LOCK_TIMING: LockTiming = LockTiming {
    notice_after: Duration::from_secs(5),
    limit: Duration::from_secs(20),
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookEntry {
    pub provider: Provider,
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    /// The enabled name (`x.jar`); while disabled the file is `x.jar.disabled` on disk.
    pub file_name: String,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub enabled: bool,
    /// Installed by the user's choice, not only as a dependency.
    pub explicit: bool,
    pub installed_at: u64,
    /// Projects (same provider) this file needs, to warn before one of them is removed.
    #[serde(default)]
    pub requires: Vec<String>,
    /// When the provider published this version (RFC 3339, as the platform sent it), kept at
    /// install so an update check offers only newer files. Missing in entries written earlier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
}

impl BookEntry {
    /// Same file for NTFS, which folds case beyond ASCII (`É.jar` is `é.jar`).
    pub(crate) fn names(&self, file_name: &str) -> bool {
        self.file_name.to_lowercase() == file_name.to_lowercase()
    }

    /// An empty project id (a pack file without a platform project) is never the same project as
    /// anything, so such entries are never taken for an older version of one another.
    pub(crate) fn same_project(&self, provider: Provider, project_id: &str) -> bool {
        !project_id.is_empty() && self.provider == provider && self.project_id == project_id
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Book {
    pub entries: Vec<BookEntry>,
    extra: serde_json::Map<String, serde_json::Value>,
    /// Written by a newer build: readable as far as it parses, never written.
    too_new: Option<u32>,
}

impl Book {
    pub fn find(&self, file_name: &str) -> Option<&BookEntry> {
        self.entries.iter().find(|e| e.names(file_name))
    }

    /// Fails for a book from a newer format; call before changing anything on disk.
    pub fn ensure_writable(&self, id: &str) -> Result<()> {
        match self.too_new {
            Some(format) => Err(Error::InstanceFormatTooNew {
                id: id.to_string(),
                format,
            }),
            None => Ok(()),
        }
    }
}

fn unreadable(id: &str, reason: &str) -> Error {
    Error::InstanceUnreadable {
        id: id.to_string(),
        reason: format!("{BOOK_FILE} {reason}"),
    }
}

/// Reads the book of the instance in `dir`; a missing book is an empty one. A link, an oversized
/// or damaged file, and an entry whose file name fails `safe_file_name` (the name becomes a path
/// later) make it unreadable. The reasons are fixed texts: serde's messages quote file content.
pub(crate) fn read(dir: &Path, id: &str) -> Result<Book> {
    let path = dir.join(BOOK_FILE);
    match std::fs::symlink_metadata(&path) {
        Ok(m) if is_link(&m) || !m.is_file() => return Err(unreadable(id, "is not a plain file")),
        Ok(m) if m.len() > MAX_BOOK_BYTES => return Err(unreadable(id, "is too large")),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Book::default()),
        Err(e) => return Err(e.into()),
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)?
        .take(MAX_BOOK_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BOOK_BYTES {
        return Err(unreadable(id, "is too large"));
    }
    let Ok(serde_json::Value::Object(mut map)) = serde_json::from_slice(&bytes) else {
        return Err(unreadable(id, "is not a JSON object"));
    };
    let Some(format) = map.get("format").and_then(serde_json::Value::as_u64) else {
        return Err(unreadable(id, "has no format number"));
    };
    let entries = map
        .remove("entries")
        .unwrap_or(serde_json::Value::Array(Vec::new()));
    map.remove("format");
    if format > u64::from(BOOK_FORMAT) {
        let entries: Vec<BookEntry> = serde_json::from_value(entries).unwrap_or_default();
        return Ok(Book {
            entries: entries
                .into_iter()
                .filter(|e| safe_file_name(&e.file_name).is_ok())
                .collect(),
            extra: map,
            too_new: Some(u32::try_from(format).unwrap_or(u32::MAX)),
        });
    }
    if format < u64::from(BOOK_FORMAT) {
        return Err(unreadable(id, "has an unsupported format"));
    }
    let entries: Vec<BookEntry> = serde_json::from_value(entries)
        .map_err(|_| unreadable(id, "has missing or unexpected data"))?;
    if entries
        .iter()
        .any(|e| safe_file_name(&e.file_name).is_err())
    {
        return Err(unreadable(id, "names an unsafe file"));
    }
    Ok(Book {
        entries,
        extra: map,
        too_new: None,
    })
}

/// Writes the book atomically (temp file, flush, rename). Refuses a book from a newer format.
pub(crate) fn write(dir: &Path, id: &str, book: &Book) -> Result<()> {
    book.ensure_writable(id)?;
    let mut map = book.extra.clone();
    map.insert("format".into(), BOOK_FORMAT.into());
    map.insert("entries".into(), serde_json::to_value(&book.entries)?);
    let path = dir.join(BOOK_FILE);
    remove_stale_temps(&path);
    write_atomic_sync(
        &path,
        &serde_json::to_vec_pretty(&serde_json::Value::Object(map))?,
        Replace::Always,
    )?;
    Ok(())
}

/// The exclusive content lock of an instance (`<root>/tmp/content-<id>.lock`), held until the file
/// is dropped. Only for ids that `instance_dir` accepted.
pub(crate) fn lock(paths: &Paths, id: &str) -> Result<std::fs::File> {
    instance_dir(paths, id)?;
    let path = paths.tmp().join(format!("content-{id}.lock"));
    lock_file(
        &path,
        &format!("content of instance {id}"),
        LOCK_TIMING,
        &|_| {},
    )
}

/// `<dir>/mods` when it is a real folder; `None` when it does not exist. A link (junction,
/// symlink) or a file there is refused: nothing is written through a link.
pub(crate) fn mods_dir(dir: &Path) -> Result<Option<PathBuf>> {
    let mods = dir.join(MODS_DIR);
    match std::fs::symlink_metadata(&mods) {
        Ok(m) if m.is_dir() && !is_link(&m) => Ok(Some(mods)),
        Ok(_) => Err(Error::UnsafePath(MODS_DIR.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Whether anything (file, folder, link) has this name.
pub(crate) fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a plain file (not a link).
pub(crate) fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_link(&m))
}

pub(crate) fn disabled_name(file_name: &str) -> String {
    format!("{file_name}{DISABLED_SUFFIX}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Platform(Provider),
    /// In `mods/`, not in the book: added by hand (or by another tool).
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledItem {
    /// The enabled name (`x.jar`), also for a disabled file.
    pub file_name: String,
    pub enabled: bool,
    pub origin: Origin,
    /// In the book, but neither `x.jar` nor `x.jar.disabled` is in `mods/`.
    pub missing: bool,
    pub entry: Option<BookEntry>,
}

/// Everything in `mods/` of instance `id` that is a `*.jar` or `*.jar.disabled` plain file with a
/// name `safe_file_name` accepts, plus every book entry, sorted by file name. A book from a newer
/// format is listed as far as it parses.
pub fn list(paths: &Paths, id: &str) -> Result<Vec<InstalledItem>> {
    let dir = instance_dir(paths, id)?;
    let book = read(&dir, id)?;
    let mut items: Vec<InstalledItem> = Vec::new();
    if let Some(mods) = mods_dir(&dir)? {
        for entry in std::fs::read_dir(&mods)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let (base, enabled) = match name.strip_suffix(DISABLED_SUFFIX) {
                Some(base) => (base.to_string(), false),
                None => (name.clone(), true),
            };
            if safe_file_name(&base).is_err() || !plain_file(&entry.path()) {
                continue;
            }
            // Both `x.jar` and `x.jar.disabled`: the enabled one is what the game loads.
            if let Some(seen) = items
                .iter_mut()
                .find(|i| i.file_name.eq_ignore_ascii_case(&base))
            {
                seen.enabled |= enabled;
                continue;
            }
            let entry = book.find(&base).cloned();
            items.push(InstalledItem {
                origin: entry
                    .as_ref()
                    .map_or(Origin::Manual, |e| Origin::Platform(e.provider)),
                file_name: entry.as_ref().map_or(base, |e| e.file_name.clone()),
                enabled,
                missing: false,
                entry,
            });
        }
    }
    for e in &book.entries {
        if !items.iter().any(|i| e.names(&i.file_name)) {
            items.push(InstalledItem {
                file_name: e.file_name.clone(),
                enabled: e.enabled,
                origin: Origin::Platform(e.provider),
                missing: true,
                entry: Some(e.clone()),
            });
        }
    }
    items.sort_by_key(|i| i.file_name.to_lowercase());
    Ok(items)
}
