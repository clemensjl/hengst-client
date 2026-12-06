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
//!   `ratio` times its compressed size (zip bombs). Link entries are refused. Every name passes
//!   `check_rel` (`paths::join_relative`: no `..`, no root or leading `/`, no drive letter, no `:`
//!   and so no alternate data stream, no backslash and so no UNC path, no empty or `.` component, no
//!   reserved device name, no trailing dot or space; and no character Windows refuses in names).
//!   Two names NTFS takes for one (any case) are refused. The manifest must match the content
//!   (file count and bytes) and `instance.json` must be there and not from a newer format.
//! - Restoring unpacks into a fresh folder `<root>/tmp/restore-<id>-<pid>-<n>` (same volume as
//!   `instances/`, made with `create_dir`, so never an existing folder), counting the bytes actually
//!   read against the declared sizes and the limits; then, with the run lock checked again, the
//!   instance folder is renamed away and the new one renamed into its place (back on failure). The
//!   old folder goes to the `trash` callback. Any error before the swap removes the temp folder and
//!   leaves the instance untouched. Only the instance the backup names is replaced.
//! - Creating never follows links: entries are read with `symlink_metadata`, links and reparse
//!   points are skipped and reported, and each file is opened without following a reparse point
//!   and checked again on the open handle. The finished archive passes `check_archive` before it is
//!   renamed to its final name (never over an existing file), so every backup made can be restored.
//! - Both refuse while the game of the instance runs (run lock) and hold the instance lock.

use crate::content::install::refuse_running;
use crate::instances::{
    check_id, instance_dir, is_link, lock_existing, INSTANCE_FILE, INSTANCE_FORMAT,
};
use crate::paths::{join_relative, replace_file, unique_temp, Paths};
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
}

pub(crate) const LIMITS: Limits = Limits {
    entries: 200_000,
    entry: 8 * 1024 * 1024 * 1024,
    total: 64 * 1024 * 1024 * 1024,
    ratio: 1000,
    ratio_from: 1024 * 1024,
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
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    instance: String,
    created_at: u64,
    files: u64,
    bytes: u64,
}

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

/// A relative path from a backup or for one: stays inside the folder it is joined to, and is a
/// name Windows can create as written.
fn check_rel(rel: &str) -> Result<()> {
    let unsafe_path = || invalid("the backup has an unsafe path");
    join_relative(Path::new("."), rel).map_err(|_| unsafe_path())?;
    if rel
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(unsafe_path());
    }
    Ok(())
}

/// One entry of a checked archive.
struct Item {
    index: usize,
    rel: String,
    dir: bool,
    size: u64,
}

/// Every check of an archive that needs no unpacking, plus `instance.json` (read with a limit).
/// Returns the entries to unpack, in archive order.
fn check_archive(zip: &mut zip::ZipArchive<File>, id: &str, limits: Limits) -> Result<Vec<Item>> {
    if zip.len() > limits.entries.saturating_add(1) {
        return Err(Error::BackupTooLarge);
    }
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut instance_file = None;
    for index in 0..zip.len() {
        // Raw: only the directory data is read, nothing is decompressed.
        let entry = zip
            .by_index_raw(index)
            .map_err(|_| invalid("the backup is damaged"))?;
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
    let mut raw = Vec::new();
    zip.by_index(index)
        .map_err(|_| bad_config())?
        .take(MAX_INSTANCE_FILE_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|_| bad_config())?;
    if raw.len() as u64 > MAX_INSTANCE_FILE_BYTES {
        return Err(bad_config());
    }
    let format = serde_json::from_slice::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| v.get("format").and_then(serde_json::Value::as_u64));
    if !matches!(format, Some(f) if f == u64::from(INSTANCE_FORMAT)) {
        return Err(bad_config());
    }
    Ok(items)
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
        let target = join_relative(dest, &item.rel)?;
        if item.dir {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut entry = zip
            .by_index(item.index)
            .map_err(|_| invalid("the backup is damaged"))?;
        let mut out = File::create_new(&target)?;
        // Read errors include a failed CRC check of the entry.
        let copied = std::io::copy(&mut (&mut entry).take(item.size + 1), &mut out)?;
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

/// Opens a file without following a reparse point, and refuses it when the handle is one after
/// all (the file was replaced by a link since it was listed).
fn open_plain(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if is_link(&meta) || !meta.is_file() {
        return Err(invalid("a file of the instance changed into a link"));
    }
    Ok(file)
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
    let _lock = lock_existing(paths, id)?;
    refuse_running(paths, id)?;
    let src = instance_dir(paths, id)?;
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
    let written = write_zip(&tmp, &sources, id, now, limits, cancel).and_then(|counts| {
        // The same check a restore runs: what is stored can be restored.
        let mut zip = zip::ZipArchive::new(File::open(&tmp)?)
            .map_err(|_| invalid("the backup just written cannot be read"))?;
        check_archive(&mut zip, id, limits)?;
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
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !is_backup_name(&name) {
            continue;
        }
        let Ok((path, _, manifest)) = own(paths, id, &name) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        out.push(BackupInfo {
            name,
            created_at: manifest.created_at,
            files: manifest.files,
            bytes: manifest.bytes,
            size: meta.len(),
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
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
) -> Result<Restored> {
    restore_with(paths, id, name, trash, cancel, LIMITS)
}

pub(crate) fn restore_with(
    paths: &Paths,
    id: &str,
    name: &str,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    limits: Limits,
) -> Result<Restored> {
    let _lock = lock_existing(paths, id)?;
    refuse_running(paths, id)?;
    let current = instance_dir(paths, id)?;
    let (_, mut zip, _) = own(paths, id, name)?;
    let items = check_archive(&mut zip, id, limits)?;
    let staging = TempDir::new(paths, "restore", id)?;
    extract(&mut zip, &items, staging.path(), limits, cancel)?;
    drop(zip);
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    refuse_running(paths, id)?;

    // The swap: the current folder out, the restored one in, the current one back on failure.
    let previous = TempDir::new(paths, "restore-old", id)?.keep();
    std::fs::remove_dir(&previous)?;
    replace_file(&current, &previous)?;
    if let Err(e) = replace_file(staging.path(), &current) {
        if replace_file(&previous, &current).is_err() {
            return Err(Error::Io(std::io::Error::other(format!(
                "restoring instance {id} failed and its previous state could not be put back; it is in {}",
                previous.display()
            ))));
        }
        return Err(e.into());
    }
    staging.keep();
    let kept = match trash(&std::path::absolute(&previous)?) {
        Ok(()) if std::fs::symlink_metadata(&previous).is_err() => None,
        _ => Some(previous),
    };
    Ok(Restored {
        previous_kept: kept,
    })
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
