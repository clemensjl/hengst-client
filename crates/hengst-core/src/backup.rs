//! Backups of instances: zip archives in `<root>/backups/<id>/backup-<unix seconds>[-<n>].zip`,
//! each with a manifest entry `hengst-backup.json` naming the instance.
//!
//! Security notes (the reviewer's checklist, in the order the checks run):
//! - Ownership (`own`): a backup is only what lies directly in `backups/<id>/` (neither folder a
//!   link), has a name of exactly the grammar `backup-<digits>[-<digits>].zip`, is a plain file
//!   (not a link), opens as a zip and has a manifest of this format naming the same instance id.
//!   `list`, `restore` and `delete` take nothing else; `delete` removes that one file only.
//! - The archive check (`check_archive`) runs on the zip directory before anything is unpacked:
//!   at most `Limits::entries` entries, each file at most `Limits::entry` bytes and all together
//!   at most `Limits::total` bytes uncompressed, and an entry of `ratio_from` bytes or more at most
//!   `ratio` times its compressed size (zip bombs); an archive that unpacks to `ratio_from` bytes
//!   or more at most `total_ratio` times the archive's size (bombs of many small entries); no two
//!   entries may share bytes of the file (overlapping entries). Link entries are refused. Every
//!   name passes `check_rel` (`paths::portable_rel`: no `..`, no root or leading `/`, no drive
//!   letter, no `:` and so no alternate data stream, no backslash and so no UNC path, no empty or
//!   `.` component, no reserved device name, no trailing dot or space, no character Windows refuses
//!   in names, at most `MAX_REL_DEPTH` levels and `MAX_REL_CHARS` characters). Two names NTFS
//!   takes for one (any case) are refused. The manifest must match the content (file count, bytes,
//!   and the mark of the instance) and `instance.json` must be there and not from a newer format.
//! - A backup carries the `createdAt` of the instance it was made of (manifest, or the archive's
//!   `instance.json` for older backups). One of an earlier instance with the same id (deleted and
//!   made again) is marked in `list` and restored only with `other_instance` set.
//! - Restoring first checks that the drive keeps `Limits::reserve` bytes free after unpacking the
//!   declared bytes, then unpacks into a fresh folder `<root>/tmp/restore-<id>-<pid>-<n>` (same
//!   volume as `instances/`, made with `create_dir`, so never an existing folder), folders one level
//!   at a time and each checked to be no link (`paths::make_dirs_below`), counting the bytes
//!   actually read against the declared sizes and the limits. The restored `instance.json` loses
//!   its Java path (and a memory setting out of range): `Restored::reset` names them. Then, with
//!   the run lock checked again, the instance folder is renamed away and the new one renamed into
//!   its place (back on failure); a journal in `tmp/` names the moved-away folder while the instance
//!   is missing, and `recover` (run by every backup command and by `instances::list`) puts it back
//!   when the process ended between the two renames. The old folder goes to the `trash` callback.
//!   Any error before the swap removes the temp folder and leaves the instance untouched. Only the
//!   instance the backup names is replaced.
//! - Creating never follows links: entries are read with `symlink_metadata`, links and reparse
//!   points are skipped and reported, and each file is opened without following a reparse point
//!   and checked again on the open handle. The finished archive passes `check_archive` before it is
//!   renamed to its final name (never over an existing file), so every backup made can be restored.
//! - Both refuse while the game of the instance runs (run lock) and hold the instance lock.

use crate::content::install::refuse_running;
use crate::instances::{
    check_id, instance_dir, is_link, lock_existing, open_plain, try_lock_instance, INSTANCE_FILE,
    INSTANCE_FORMAT,
};
use crate::paths::{
    join_relative, make_dirs_below, portable_rel, replace_file, unique_temp, write_atomic_sync,
    Paths, Replace,
};
use crate::process::CancelFlag;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The manifest entry at the top of every backup.
pub const MANIFEST: &str = "hengst-backup.json";
/// The manifest format this build reads and writes.
const FORMAT: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_INSTANCE_FILE_BYTES: u64 = 1024 * 1024;
const MAX_SUFFIX: u32 = 999;
const NEWER: &str = "the backup was made by a newer Hengst Client";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Entries (files and folders) besides the manifest.
    pub entries: usize,
    /// Uncompressed bytes of one file.
    pub entry: u64,
    /// Uncompressed bytes of all files.
    pub total: u64,
    /// Largest allowed ratio of uncompressed to compressed size ...
    pub ratio: u64,
    /// ... for entries of at least this many bytes.
    pub ratio_from: u64,
    /// Largest allowed ratio of all uncompressed bytes to the archive's size, for archives that
    /// unpack to at least `ratio_from` bytes (many small entries of a bomb).
    pub total_ratio: u64,
    /// Free space a restore leaves on the drive of the data folder, beyond what it unpacks.
    pub reserve: u64,
}

pub(crate) const LIMITS: Limits = Limits {
    entries: 200_000,
    entry: 8 * 1024 * 1024 * 1024,
    total: 64 * 1024 * 1024 * 1024,
    ratio: 1000,
    ratio_from: 1024 * 1024,
    total_ratio: 250,
    reserve: 1024 * 1024 * 1024,
};

/// A backup as `list` shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupInfo {
    /// The file name, the backup's handle for `restore` and `delete`.
    pub name: String,
    /// Unix seconds.
    pub created_at: u64,
    /// Files in the backup (folders not counted).
    pub files: u64,
    /// Their uncompressed bytes.
    pub bytes: u64,
    /// The size of the archive.
    pub size: u64,
    /// Made of an earlier instance with the same id (deleted and made again since), or of one
    /// that cannot be told: restoring it needs its own confirmation.
    pub other_instance: bool,
}

/// Settings of a restored `instance.json` that are not taken from the backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    /// The Java path (a program the launcher would start): back to the automatic choice.
    JavaPath,
    /// A memory setting outside 512 to 65536 MiB (a start argument): back to the default.
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub info: BackupInfo,
    /// Paths (relative, `/`-separated) left out: links, reparse points, names that cannot be
    /// stored or restored safely, special files.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    /// Where the previous state of the instance stayed, when `trash` failed or left it.
    pub previous_kept: Option<PathBuf>,
    /// Settings of the backup's `instance.json` that were not restored.
    pub reset: Vec<Reset>,
}

/// Points in a restore where tests step in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Everything is unpacked; the swap comes next.
    Unpacked,
    /// The instance folder was moved away, the restored one is not in place yet.
    Swapping,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    instance: String,
    created_at: u64,
    files: u64,
    bytes: u64,
    /// `createdAt` of the instance the backup was made of: tells a backup of an earlier instance
    /// with the same id. Missing in backups made before it was written; then the archive's own
    /// `instance.json` tells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instance_created_at: Option<u64>,
}

const MIB: u64 = 1024 * 1024;
const MEMORY_MB: std::ops::RangeInclusive<u64> = 512..=65536;

fn invalid(why: &str) -> Error {
    Error::BackupInvalid(why.to_string())
}

fn not_found(name: &str) -> Error {
    Error::BackupNotFound {
        name: name.to_string(),
    }
}

/// `backup-<digits>.zip` or `backup-<digits>-<digits>.zip`.
fn is_backup_name(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("backup-")
        .and_then(|r| r.strip_suffix(".zip"))
    else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    match rest.split_once('-') {
        Some((secs, n)) => digits(secs) && digits(n),
        None => digits(rest),
    }
}

/// The order of `list`: seconds, then the suffix.
fn order_key(name: &str, created_at: u64) -> (u64, u64) {
    let n = name
        .strip_suffix(".zip")
        .and_then(|r| r.rsplit_once('-'))
        .and_then(|(head, n)| head.contains('-').then_some(n))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    (created_at, n)
}

/// Whether `path` is a plain folder (`true`), missing (`false`), or something else (an error: a
/// link or a file is never used as a backup folder).
fn plain_dir_or_missing(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() && !is_link(&m) => Ok(true),
        Ok(_) => Err(invalid("the backup folder is a link or not a folder")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// `<root>/backups/<id>`, when it exists (or after making it, with `make`). Neither folder may be
/// a link.
fn backup_dir(paths: &Paths, id: &str, make: bool) -> Result<Option<PathBuf>> {
    check_id(id)?;
    let root = paths.root().join("backups");
    let dir = root.join(id);
    for folder in [&root, &dir] {
        if !plain_dir_or_missing(folder)? {
            if !make {
                return Ok(None);
            }
            match std::fs::create_dir(folder) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            if !plain_dir_or_missing(folder)? {
                return Err(invalid("the backup folder cannot be made"));
            }
        }
    }
    Ok(Some(dir))
}

fn read_manifest(zip: &mut zip::ZipArchive<File>) -> Result<Manifest> {
    let bad = || invalid("the backup has no valid hengst-backup.json");
    let mut raw = Vec::new();
    zip.by_name(MANIFEST)
        .map_err(|_| bad())?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|_| bad())?;
    if raw.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(bad());
    }
    let manifest: Manifest = serde_json::from_slice(&raw).map_err(|_| bad())?;
    if manifest.format > FORMAT {
        return Err(invalid(NEWER));
    }
    if manifest.format != FORMAT {
        return Err(bad());
    }
    Ok(manifest)
}

/// The path, open archive and manifest of a backup that is provably one of `id`'s own; anything
/// else is `BackupNotFound` (or `BackupInvalid` for a link as backup folder or a newer format).
fn own(paths: &Paths, id: &str, name: &str) -> Result<(PathBuf, zip::ZipArchive<File>, Manifest)> {
    if !is_backup_name(name) {
        return Err(not_found(name));
    }
    let Some(dir) = backup_dir(paths, id, false)? else {
        return Err(not_found(name));
    };
    let path = dir.join(name);
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && !is_link(&m) => {}
        _ => return Err(not_found(name)),
    }
    let file = File::open(&path).map_err(|_| not_found(name))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| not_found(name))?;
    let manifest = match read_manifest(&mut zip) {
        Ok(m) => m,
        Err(Error::BackupInvalid(why)) if why == NEWER => return Err(invalid(NEWER)),
        Err(_) => return Err(not_found(name)),
    };
    if manifest.instance != id {
        return Err(not_found(name));
    }
    Ok((path, zip, manifest))
}

/// At most `MAX_INSTANCE_FILE_BYTES` of `reader`; `None` when there is more or it fails.
fn read_instance_file(reader: impl Read) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    reader
        .take(MAX_INSTANCE_FILE_BYTES + 1)
        .read_to_end(&mut raw)
        .ok()?;
    (raw.len() as u64 <= MAX_INSTANCE_FILE_BYTES).then_some(raw)
}

/// `createdAt` of an `instance.json`.
fn created_at(raw: &[u8]) -> Option<u64> {
    serde_json::from_slice::<serde_json::Value>(raw)
        .ok()?
        .get("createdAt")?
        .as_u64()
}

/// `createdAt` of the instance in the folder `dir`, the mark of which instance it is.
fn created_at_of(dir: &Path) -> Option<u64> {
    created_at(&read_instance_file(
        open_plain(&dir.join(INSTANCE_FILE)).ok()?,
    )?)
}

/// Whether a backup with mark `origin` is of another instance than the one whose mark is `here`
/// (an unknown mark on either side counts as another).
fn is_other(origin: Option<u64>, here: Option<u64>) -> bool {
    origin.is_none() || origin != here
}

/// A relative path from a backup or for one: stays inside the folder it is joined to, and is a
/// name Windows can create as written.
fn check_rel(rel: &str) -> Result<()> {
    if portable_rel(rel) {
        Ok(())
    } else {
        Err(invalid("the backup has an unsafe path"))
    }
}

/// One entry of a checked archive.
struct Item {
    index: usize,
    rel: String,
    dir: bool,
    size: u64,
}

/// What `check_archive` found.
struct Checked {
    /// The entries to unpack, in archive order.
    items: Vec<Item>,
    /// Their uncompressed bytes, as declared.
    bytes: u64,
    /// `createdAt` of the archive's `instance.json`.
    origin: Option<u64>,
}

/// Every check of an archive that needs no unpacking, plus `instance.json` (read with a limit).
/// `archive_size` is the size of the zip file.
fn check_archive(
    zip: &mut zip::ZipArchive<File>,
    id: &str,
    limits: Limits,
    archive_size: u64,
) -> Result<Checked> {
    if zip.len() > limits.entries.saturating_add(1) {
        return Err(Error::BackupTooLarge);
    }
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut instance_file = None;
    // Where each entry lies in the file: two entries sharing data unpack it twice (a bomb).
    let mut spans = Vec::with_capacity(zip.len());
    for index in 0..zip.len() {
        // Raw: only the directory data and the local header are read, nothing is decompressed.
        let entry = zip
            .by_index_raw(index)
            .map_err(|_| invalid("the backup is damaged"))?;
        let data_start = entry
            .data_start()
            .ok_or_else(|| invalid("the backup is damaged"))?;
        spans.push((
            entry.header_start(),
            data_start.saturating_add(entry.compressed_size()),
        ));
        if entry.is_symlink() {
            return Err(invalid("the backup contains a link"));
        }
        let name = entry
            .name()
            .map_err(|_| invalid("the backup has an entry name that cannot be read"))?
            .into_owned();
        if !seen.insert(name.trim_end_matches('/').to_lowercase()) {
            return Err(invalid("the backup has an entry twice"));
        }
        if name == MANIFEST {
            continue;
        }
        let (rel, dir) = match name.strip_suffix('/') {
            Some(rel) => (rel.to_string(), true),
            None => (name, false),
        };
        check_rel(&rel)?;
        if rel
            .split('/')
            .next()
            .is_some_and(|top| top.eq_ignore_ascii_case(".natives"))
        {
            return Err(invalid("the backup has an unsafe path"));
        }
        let (size, packed) = (entry.size(), entry.compressed_size());
        if dir {
            if size != 0 {
                return Err(invalid("the backup is damaged"));
            }
        } else {
            files += 1;
            bytes = bytes.saturating_add(size);
            if size > limits.entry || bytes > limits.total {
                return Err(Error::BackupTooLarge);
            }
            if size >= limits.ratio_from && size > packed.saturating_mul(limits.ratio) {
                return Err(Error::BackupTooLarge);
            }
            if rel == INSTANCE_FILE {
                instance_file = Some(index);
            }
        }
        items.push(Item {
            index,
            rel,
            dir,
            size,
        });
        if items.len() > limits.entries {
            return Err(Error::BackupTooLarge);
        }
    }
    spans.sort_unstable();
    if spans.windows(2).any(|w| w[1].0 < w[0].1) {
        return Err(invalid("the backup has overlapping entries"));
    }
    if bytes >= limits.ratio_from && bytes > archive_size.saturating_mul(limits.total_ratio) {
        return Err(Error::BackupTooLarge);
    }
    let manifest = read_manifest(zip)?;
    if manifest.instance != id {
        return Err(invalid("the backup belongs to another instance"));
    }
    if manifest.files != files || manifest.bytes != bytes {
        return Err(invalid("the backup's manifest does not match its content"));
    }
    let bad_config =
        || invalid("the backup's instance.json is missing, damaged or from a newer Hengst Client");
    let index = instance_file.ok_or_else(bad_config)?;
    let raw = read_instance_file(zip.by_index(index).map_err(|_| bad_config())?)
        .ok_or_else(bad_config)?;
    let format = serde_json::from_slice::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| v.get("format").and_then(serde_json::Value::as_u64));
    if !matches!(format, Some(f) if f == u64::from(INSTANCE_FORMAT)) {
        return Err(bad_config());
    }
    let origin = created_at(&raw);
    if manifest
        .instance_created_at
        .is_some_and(|mark| Some(mark) != origin)
    {
        return Err(invalid("the backup's manifest does not match its content"));
    }
    Ok(Checked {
        items,
        bytes,
        origin,
    })
}

/// Bytes free for this user on the drive of `dir`; `None` when it cannot be told.
#[cfg(windows)]
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call; `free` is a valid
    // u64 to write to; the other two outputs are optional and passed as null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
fn free_bytes(_: &Path) -> Option<u64> {
    None
}

/// Refuses to unpack `bytes` into `dir` unless the drive keeps `reserve` bytes free after it.
fn check_free_space(dir: &Path, bytes: u64, reserve: u64) -> Result<()> {
    let needed = bytes.saturating_add(reserve);
    match free_bytes(dir) {
        Some(free) if free < needed => Err(Error::NotEnoughSpace {
            needed_mb: needed.div_ceil(MIB),
            free_mb: free / MIB,
        }),
        _ => Ok(()),
    }
}

/// Takes out of the restored `instance.json` at `path` what would start a program or become a
/// start argument unchecked: the Java path always, a memory setting outside `MEMORY_MB`.
/// Everything else stays as the backup has it.
fn reset_instance_file(path: &Path) -> Result<Vec<Reset>> {
    use serde_json::Value;
    let bad =
        || invalid("the backup's instance.json is missing, damaged or from a newer Hengst Client");
    let raw = read_instance_file(open_plain(path)?).ok_or_else(bad)?;
    let Ok(Value::Object(mut map)) = serde_json::from_slice::<Value>(&raw) else {
        return Err(bad());
    };
    let mut reset = Vec::new();
    if map.get("java").is_some_and(|v| !v.is_null()) {
        map.remove("java");
        reset.push(Reset::JavaPath);
    }
    if map
        .get("memoryMb")
        .is_some_and(|v| !v.is_null() && !v.as_u64().is_some_and(|m| MEMORY_MB.contains(&m)))
    {
        map.remove("memoryMb");
        reset.push(Reset::Memory);
    }
    if !reset.is_empty() {
        write_atomic_sync(
            path,
            &serde_json::to_vec_pretty(&Value::Object(map))?,
            Replace::Always,
        )?;
    }
    Ok(reset)
}

/// A temp folder of this process under `<root>/tmp`, removed when dropped unless `keep` was called.
struct TempDir(Option<PathBuf>);

impl TempDir {
    fn new(paths: &Paths, prefix: &str, id: &str) -> Result<TempDir> {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = paths.tmp();
        std::fs::create_dir_all(&tmp)?;
        let dir = tmp.join(format!("{prefix}-{id}-{}-{n}", std::process::id()));
        // `create_dir` fails on anything already there: always our own, fresh folder.
        std::fs::create_dir(&dir)?;
        Ok(TempDir(Some(dir)))
    }

    fn path(&self) -> &Path {
        self.0.as_deref().expect("used before it was kept")
    }

    fn keep(mut self) -> PathBuf {
        self.0.take().expect("kept twice")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Unpacks the checked `items` into the fresh folder `dest`, counting the bytes actually read.
fn extract(
    zip: &mut zip::ZipArchive<File>,
    items: &[Item],
    dest: &Path,
    limits: Limits,
    cancel: &CancelFlag,
) -> Result<()> {
    let mut budget = 0u64;
    for item in items {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        // Folders one level at a time, each checked to be a plain folder (no junction below the
        // fresh root), then the file with create-new semantics.
        if item.dir {
            make_dirs_below(dest, &item.rel)?;
            continue;
        }
        if let Some((parent, _)) = item.rel.rsplit_once('/') {
            make_dirs_below(dest, parent)?;
        }
        let target = join_relative(dest, &item.rel)?;
        let mut entry = zip
            .by_index(item.index)
            .map_err(|_| invalid("the backup is damaged"))?;
        let mut out = File::create_new(&target)?;
        // Read errors include a failed CRC check of the entry and data longer than declared.
        let copied =
            std::io::copy(&mut (&mut entry).take(item.size + 1), &mut out).map_err(|e| match e
                .kind()
            {
                std::io::ErrorKind::InvalidData => invalid("the backup is damaged"),
                _ => e.into(),
            })?;
        if copied != item.size {
            return Err(invalid("the backup is damaged"));
        }
        budget = budget.saturating_add(copied);
        if budget > limits.total {
            return Err(Error::BackupTooLarge);
        }
    }
    Ok(())
}

/// A file of the instance to store.
struct Source {
    rel: String,
    abs: PathBuf,
    dir: bool,
}

/// The entries of the instance folder `src` to store, without following links: links, reparse
/// points, special files and names that `check_rel` refuses are skipped and returned. Left out
/// silently: `.natives` and a `hengst-backup.json` at the top, and the launcher's temp files
/// (`*.part`) anywhere.
fn collect(src: &Path, limits: Limits, cancel: &CancelFlag) -> Result<(Vec<Source>, Vec<String>)> {
    let mut sources = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0u64;
    let mut stack = vec![(src.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entries = std::fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                let shown = file_name.to_string_lossy();
                skipped.push(if prefix.is_empty() {
                    shown.into_owned()
                } else {
                    format!("{prefix}/{shown}")
                });
                continue;
            };
            let rel = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            if prefix.is_empty()
                && (name.eq_ignore_ascii_case(".natives") || name.eq_ignore_ascii_case(MANIFEST))
            {
                continue;
            }
            let meta = std::fs::symlink_metadata(entry.path())?;
            if is_link(&meta) || check_rel(&rel).is_err() {
                skipped.push(rel);
                continue;
            }
            if meta.is_dir() {
                stack.push((entry.path(), rel.clone()));
                sources.push(Source {
                    rel,
                    abs: entry.path(),
                    dir: true,
                });
            } else if meta.is_file() {
                if name.ends_with(".part") {
                    continue;
                }
                total = total.saturating_add(meta.len());
                if meta.len() > limits.entry || total > limits.total {
                    return Err(Error::BackupTooLarge);
                }
                sources.push(Source {
                    rel,
                    abs: entry.path(),
                    dir: false,
                });
            } else {
                skipped.push(rel);
            }
            if sources.len() > limits.entries {
                return Err(Error::BackupTooLarge);
            }
        }
    }
    Ok((sources, skipped))
}

/// Already compressed formats are stored as they are.
fn stored(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    [".jar", ".zip", ".png", ".ogg", ".gz", ".mca", ".mcr"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Writes the archive to the new file `tmp`; returns the files and bytes stored.
fn write_zip(
    tmp: &Path,
    sources: &[Source],
    id: &str,
    origin: Option<u64>,
    now: u64,
    limits: Limits,
    cancel: &CancelFlag,
) -> Result<(u64, u64)> {
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;
    let mut zip = zip::ZipWriter::new(File::create_new(tmp)?);
    let (mut files, mut bytes) = (0u64, 0u64);
    for source in sources {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if source.dir {
            zip.add_directory(source.rel.as_str(), SimpleFileOptions::default())?;
            continue;
        }
        let mut file = open_plain(&source.abs)?;
        let size = file.metadata()?.len();
        let method = if stored(&source.rel) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .large_file(size >= u64::from(u32::MAX));
        zip.start_file(source.rel.as_str(), options)?;
        let copied = std::io::copy(&mut (&mut file).take(limits.entry + 1), &mut zip)?;
        bytes = bytes.saturating_add(copied);
        if copied > limits.entry || bytes > limits.total {
            return Err(Error::BackupTooLarge);
        }
        files += 1;
    }
    let manifest = Manifest {
        format: FORMAT,
        instance: id.to_string(),
        created_at: now,
        files,
        bytes,
        instance_created_at: origin,
    };
    zip.start_file(MANIFEST, SimpleFileOptions::default())?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    zip.finish()?.sync_all()?;
    Ok((files, bytes))
}

/// Backs up instance `id` as `backup-<now>.zip` (`-2`, `-3`, ... when that name is taken).
/// Refuses while its game runs.
pub fn create(paths: &Paths, id: &str, now: u64, cancel: &CancelFlag) -> Result<Created> {
    create_with(paths, id, now, cancel, LIMITS)
}

pub(crate) fn create_with(
    paths: &Paths,
    id: &str,
    now: u64,
    cancel: &CancelFlag,
    limits: Limits,
) -> Result<Created> {
    let _ = recover(paths, id);
    let _lock = lock_existing(paths, id)?;
    refuse_running(paths, id)?;
    let src = instance_dir(paths, id)?;
    let origin = created_at_of(&src);
    let (sources, skipped) = collect(&src, limits, cancel)?;
    let dir = backup_dir(paths, id, true)?.ok_or_else(|| invalid("no backup folder"))?;
    let missing = |p: &Path| matches!(std::fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    let name = (1..=MAX_SUFFIX)
        .map(|n| match n {
            1 => format!("backup-{now}.zip"),
            n => format!("backup-{now}-{n}.zip"),
        })
        .find(|name| missing(&dir.join(name)))
        .ok_or_else(|| invalid("too many backups in the same second"))?;
    let target = dir.join(&name);
    let tmp = unique_temp(&target);
    let written = write_zip(&tmp, &sources, id, origin, now, limits, cancel).and_then(|counts| {
        // The same check a restore runs: what is stored can be restored.
        let size = std::fs::metadata(&tmp)?.len();
        let mut zip = zip::ZipArchive::new(File::open(&tmp)?)
            .map_err(|_| invalid("the backup just written cannot be read"))?;
        check_archive(&mut zip, id, limits, size)?;
        drop(zip);
        if !missing(&target) {
            return Err(Error::Io(std::io::Error::from(
                std::io::ErrorKind::AlreadyExists,
            )));
        }
        replace_file(&tmp, &target)?;
        Ok(counts)
    });
    let (files, bytes) = match written {
        Ok(counts) => counts,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    let size = std::fs::metadata(&target)?.len();
    Ok(Created {
        info: BackupInfo {
            name,
            created_at: now,
            files,
            bytes,
            size,
            other_instance: is_other(origin, created_at_of(&src)),
        },
        skipped,
    })
}

/// The own backups of instance `id`, newest first. Other files in the folder are left out. The
/// instance itself need not exist any more.
pub fn list(paths: &Paths, id: &str) -> Result<Vec<BackupInfo>> {
    let Some(dir) = backup_dir(paths, id, false)? else {
        return Ok(Vec::new());
    };
    let _ = recover(paths, id);
    let here = instance_dir(paths, id).ok().and_then(|d| created_at_of(&d));
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !is_backup_name(&name) {
            continue;
        }
        let Ok((path, mut zip, manifest)) = own(paths, id, &name) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let inner = zip
            .by_name(INSTANCE_FILE)
            .ok()
            .and_then(read_instance_file)
            .and_then(|raw| created_at(&raw));
        // A mark that does not fit the archive's own instance.json tells nothing.
        let origin = match manifest.instance_created_at {
            Some(mark) if Some(mark) != inner => None,
            mark => mark.or(inner),
        };
        let other_instance = is_other(origin, here);
        out.push(BackupInfo {
            name,
            created_at: manifest.created_at,
            files: manifest.files,
            bytes: manifest.bytes,
            size: meta.len(),
            other_instance,
        });
    }
    out.sort_by_key(|b| std::cmp::Reverse(order_key(&b.name, b.created_at)));
    Ok(out)
}

/// Replaces instance `id` with the content of its backup `name`: the whole archive is checked and
/// unpacked into a temp folder first, then the folders are swapped and the previous one goes to
/// `trash`. Refuses while the game runs.
pub fn restore(
    paths: &Paths,
    id: &str,
    name: &str,
    other_instance: bool,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
) -> Result<Restored> {
    restore_with(paths, id, name, other_instance, trash, cancel, LIMITS)
}

pub(crate) fn restore_with(
    paths: &Paths,
    id: &str,
    name: &str,
    other_instance: bool,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    limits: Limits,
) -> Result<Restored> {
    restore_seam(
        paths,
        id,
        name,
        other_instance,
        trash,
        cancel,
        limits,
        &|_| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn restore_seam(
    paths: &Paths,
    id: &str,
    name: &str,
    other_instance: bool,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    limits: Limits,
    seam: &dyn Fn(Step),
) -> Result<Restored> {
    let _ = recover(paths, id);
    let _lock = lock_existing(paths, id)?;
    refuse_running(paths, id)?;
    let current = instance_dir(paths, id)?;
    let (path, mut zip, _) = own(paths, id, name)?;
    let checked = check_archive(&mut zip, id, limits, std::fs::metadata(&path)?.len())?;
    if !other_instance && is_other(checked.origin, created_at_of(&current)) {
        return Err(Error::BackupOtherInstance {
            name: name.to_string(),
        });
    }
    std::fs::create_dir_all(paths.tmp())?;
    check_free_space(&paths.tmp(), checked.bytes, limits.reserve)?;
    let staging = TempDir::new(paths, "restore", id)?;
    extract(&mut zip, &checked.items, staging.path(), limits, cancel)?;
    drop(zip);
    let reset = reset_instance_file(&staging.path().join(INSTANCE_FILE))?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    seam(Step::Unpacked);
    refuse_running(paths, id)?;

    // The swap: the current folder out, the restored one in, the current one back on failure.
    // A journal names the moved-away folder and the unpacked one. While the unpacked folder is
    // still there, the swap has not finished, and `recover` can put the previous state back if
    // the process ends between the two renames. The second rename moves the unpacked folder
    // away, so a journal that outlives a finished swap (removing it failed) names a folder that
    // is gone and never brings an old state back.
    let previous = TempDir::new(paths, "restore-old", id)?.keep();
    std::fs::remove_dir(&previous)?;
    let journal = journal_path(paths, id);
    let name_of = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string()
    };
    let entry = format!("{}\n{}", name_of(&previous), name_of(staging.path()));
    write_atomic_sync(&journal, entry.as_bytes(), Replace::Always)?;
    // From here the unpacked folder is not removed when this ends early: it marks the swap as
    // unfinished for `recover`.
    let staging = staging.keep();
    if let Err(e) = replace_file(&current, &previous) {
        let _ = std::fs::remove_file(&journal);
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.into());
    }
    seam(Step::Swapping);
    if let Err(e) = replace_file(&staging, &current) {
        if replace_file(&previous, &current).is_err() {
            // Journal and unpacked folder stay: the next access tries to put it back again.
            return Err(Error::Io(std::io::Error::other(format!(
                "restoring instance {id} failed and its previous state could not be put back; it is in {}",
                previous.display()
            ))));
        }
        let _ = std::fs::remove_file(&journal);
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.into());
    }
    // A journal that cannot be removed now is harmless (see above); `recover` removes it later.
    let _ = std::fs::remove_file(&journal);
    let kept = match trash(&std::path::absolute(&previous)?) {
        Ok(()) if std::fs::symlink_metadata(&previous).is_err() => None,
        _ => Some(previous),
    };
    Ok(Restored {
        previous_kept: kept,
        reset,
    })
}

const JOURNAL_PREFIX: &str = "restore-swap-";
const JOURNAL_SUFFIX: &str = ".json";

fn journal_path(paths: &Paths, id: &str) -> PathBuf {
    paths
        .tmp()
        .join(format!("{JOURNAL_PREFIX}{id}{JOURNAL_SUFFIX}"))
}

/// `<prefix>-<id>-<digits>-<digits>`: a folder name `restore` makes for instance `id`
/// (`restore-old` for the moved-away state, `restore` for the unpacked one).
fn is_temp_name(name: &str, prefix: &str, id: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_prefix(&format!("{prefix}-{id}-"))
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(pid, n)| digits(pid) && digits(n))
}

/// Puts back the previous state of instance `id` when a restore stopped between its two renames
/// (the process ended there): only when the journal of that restore is there, the instance folder
/// is missing, the unpacked folder the journal names is still there (the swap did not finish) and
/// the previous folder it names is a plain folder with an `instance.json`. A journal of a
/// finished swap is removed. Does nothing while another process holds the instance lock (a
/// restore that is still running). Returns whether it put something back.
pub fn recover(paths: &Paths, id: &str) -> Result<bool> {
    check_id(id)?;
    let journal = journal_path(paths, id);
    let raw = match open_plain(&journal) {
        Ok(file) => {
            let mut raw = Vec::new();
            file.take(256).read_to_end(&mut raw)?;
            raw
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let Some(_lock) = try_lock_instance(paths, id)? else {
        return Ok(false);
    };
    let current = paths.instance(id);
    match std::fs::symlink_metadata(&current) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
        Ok(_) => {
            // The swap finished (or was undone): nothing to put back.
            std::fs::remove_file(&journal)?;
            return Ok(false);
        }
    }
    let text = String::from_utf8(raw).unwrap_or_default();
    let Some((previous, staging)) = text
        .split_once('\n')
        .filter(|(p, s)| is_temp_name(p, "restore-old", id) && is_temp_name(s, "restore", id))
    else {
        return Ok(false);
    };
    let (previous, staging) = (paths.tmp().join(previous), paths.tmp().join(staging));
    let plain = |p: &Path, dir: bool| {
        std::fs::symlink_metadata(p)
            .is_ok_and(|m| !is_link(&m) && if dir { m.is_dir() } else { m.is_file() })
    };
    if !plain(&staging, true) {
        // The unpacked folder became the instance: the swap finished and the instance was
        // removed since. Nothing to put back.
        std::fs::remove_file(&journal)?;
        return Ok(false);
    }
    if !plain(&previous, true) || !plain(&previous.join(INSTANCE_FILE), false) {
        return Ok(false);
    }
    replace_file(&previous, &current)?;
    std::fs::remove_file(&journal)?;
    let _ = std::fs::remove_dir_all(&staging);
    Ok(true)
}

/// `recover` for every instance with a journal in `<root>/tmp`; best effort.
pub(crate) fn recover_all(paths: &Paths) {
    let Ok(entries) = std::fs::read_dir(paths.tmp()) else {
        return;
    };
    let ids: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| {
            n.strip_prefix(JOURNAL_PREFIX)?
                .strip_suffix(JOURNAL_SUFFIX)
                .map(str::to_string)
        })
        .collect();
    for id in ids {
        let _ = recover(paths, &id);
    }
}

/// Deletes the own backup `name` of instance `id` (that one file, nothing else).
pub fn delete(paths: &Paths, id: &str, name: &str) -> Result<()> {
    let (path, zip, _) = own(paths, id, name)?;
    drop(zip);
    std::fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests;
