//! Importing a Modrinth modpack (`.mrpack`) from a local file into a new instance. Format:
//! <https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack>.
//!
//! Security notes (the reviewer's checklist, in the order the checks run):
//! - Only a local file: `read` and `install` take a path the caller chose (the app's file dialog);
//!   nothing here fetches a pack.
//! - Limits before anything is unpacked or written (`check_entries`): the pack file at most 64 MiB,
//!   at most 20,000 zip entries, every entry at most `MAX_FILE_BYTES` and all of them together at
//!   most 2 GiB uncompressed (as declared in the zip directory), and an entry of 1 MiB or more may
//!   not be more than 200 times its compressed size (zip bombs). While extracting, the bytes
//!   actually read are counted against the same limits, so a lying zip directory gains nothing.
//!   The downloads count against the 2 GiB as well and each against `MAX_FILE_BYTES`.
//! - Every path, of `files[].path` and of `overrides/` and `client-overrides/` entries, passes
//!   `pack_path` (`paths::join_relative`: no `..`, no root or leading `/` or `\`, no drive letter,
//!   no `:` (also alternate data streams), no backslash, no empty or `.` component, no reserved
//!   device name, no trailing dot or space) and may not name the launcher's own files at the top
//!   of the instance (`instance.json`, `hengst-content.json`, `.natives`). Two paths NTFS takes
//!   for one file (Unicode case folding) are refused. Zip entries that are links are refused.
//! - Download hosts: only `https` URLs on `cdn.modrinth.com`, `github.com`,
//!   `raw.githubusercontent.com`, `gitlab.com`, on the default port and without user info
//!   (`pick_url`); anything else is `PackHostRefused`. Every file needs a SHA-512 and is verified
//!   in memory before it is written to staging, and only verified files are moved into the
//!   instance.
//! - Everything is written into the new instance folder only (made by `instances::create`, which
//!   never reuses a folder): targets are joined onto it with `join_relative`, an existing file is
//!   never overwritten except an `overrides/` file by its `client-overrides/` counterpart, and no
//!   links are ever created, so no write can be redirected out of the folder.
//! - Any error or a cancel after the folder was made moves the whole folder to the `trash`
//!   callback (`instances::delete`): no half instance remains in the list.
//! - The import runs nothing: no installer, no file from the pack. The loader is installed the
//!   normal way at the first start.
//! - `install` reads the pack again and refuses it when it no longer matches the preview the user
//!   confirmed.

use super::book::{self, Book, BookEntry, BOOK_FILE};
use super::install::{cancelled, download_limit, staged_path, staging_dir};
use super::{check_remote_id, hex_hash, safe_file_name, Provider};
use crate::download::{verify, Downloader, MAX_FILE_BYTES, MAX_JSON_BYTES};
use crate::instances::{
    create, delete, load, validate_name, Instance, InstanceLoader, NewInstance, INSTANCE_FILE,
};
use crate::loaders::LoaderKind;
use crate::paths::{join_relative, replace_file, unique_temp, validate_id, Paths};
use crate::process::CancelFlag;
use crate::progress::{Progress, ProgressSink, Transfer};
use crate::{Error, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// One file of the pack to download for the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    /// Relative to the instance folder, checked by `pack_path`.
    pub path: String,
    /// The first allowed download URL.
    pub url: String,
    pub sha1: Option<String>,
    pub sha512: String,
    pub size: u64,
    /// `env.client: optional`: the caller decides whether it is installed.
    pub optional: bool,
}

/// What a pack would create, for the user to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackPreview {
    pub name: String,
    pub version_id: String,
    pub game: String,
    pub loader: Option<InstanceLoader>,
    /// The files to download (required and optional), in index order.
    pub files: Vec<PackFile>,
    /// Paths of files only for the dedicated server (`env.client: unsupported`): not installed.
    pub skipped_server_only: Vec<String>,
    /// `.jar` files in `overrides/` and `client-overrides/`: no platform origin, sorted.
    pub override_jars: Vec<String>,
}

impl PackPreview {
    /// The files to download (required and optional, not the server-only ones).
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// The paths the user may leave out (`env.client: optional`).
    pub fn optional_files(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|f| f.optional)
            .map(|f| f.path.clone())
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    pack_bytes: u64,
    entries: usize,
    unpacked: u64,
    entry: u64,
    ratio: u64,
    ratio_from: u64,
}

const LIMITS: Limits = Limits {
    pack_bytes: 64 * 1024 * 1024,
    entries: 20_000,
    unpacked: 2 * 1024 * 1024 * 1024,
    entry: MAX_FILE_BYTES as u64,
    ratio: 200,
    ratio_from: 1024 * 1024,
};

/// Where pack files may come from. Production is `DEFAULT_POLICY`; tests allow the local mock.
#[derive(Clone, Debug)]
struct Policy {
    limits: Limits,
    hosts: &'static [&'static str],
    /// Off only in tests: then `http` and any port are accepted for the listed hosts.
    https_only: bool,
}

/// The hosts the Modrinth format documentation allows for `downloads`.
const ALLOWED_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

const DEFAULT_POLICY: Policy = Policy {
    limits: LIMITS,
    hosts: ALLOWED_HOSTS,
    https_only: true,
};

const INDEX: &str = "modrinth.index.json";
/// Applied in this order; `client-overrides/` replaces what `overrides/` put there.
/// `server-overrides/` is for the dedicated server and is ignored.
const LAYERS: [&str; 2] = ["overrides/", "client-overrides/"];
/// Top-level names in the instance folder that belong to the launcher (lower case).
const PROTECTED: [&str; 3] = [INSTANCE_FILE, BOOK_FILE, ".natives"];

fn invalid(why: impl Into<String>) -> Error {
    Error::PackInvalid(why.into())
}

/// A relative path from the pack, accepted only when it stays inside the instance folder and does
/// not name the launcher's own files there.
fn pack_path(rel: &str) -> Result<()> {
    join_relative(Path::new("."), rel)?;
    let top = rel.split('/').next().unwrap_or(rel).to_lowercase();
    if PROTECTED.contains(&top.as_str()) {
        return Err(Error::UnsafePath(rel.to_string()));
    }
    // A jar in `mods/` that the installed list would skip (`book::list` takes only names that
    // pass `safe_file_name`, and no subfolders) would be loaded by the game without being shown.
    // `get`, not slicing: the cut may not fall on a char boundary.
    let ends = |s: &str, end: &str| {
        s.len() >= end.len()
            && s.get(s.len() - end.len()..)
                .is_some_and(|e| e.eq_ignore_ascii_case(end))
    };
    if rel
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("mods/"))
    {
        let name = &rel[5..];
        let base = if ends(name, ".disabled") {
            &name[..name.len() - ".disabled".len()]
        } else {
            name
        };
        if ends(base, ".jar") {
            safe_file_name(base).map_err(|_| Error::UnsafePath(rel.to_string()))?;
        }
    }
    Ok(())
}

/// A game or loader version from the pack: `validate_id`, and no trailing dot (Windows drops it
/// from a folder name) and not only dots.
fn pack_version(v: &str) -> Result<()> {
    validate_id(v)?;
    if v.ends_with('.') || v.bytes().all(|b| b == b'.') {
        return Err(Error::UnsafePath(v.to_string()));
    }
    Ok(())
}

/// The layer and relative path of an override entry; `None` for every other entry (the index,
/// `server-overrides/`, anything else) and for directory entries (folders are made on demand).
fn override_of(name: &str) -> Result<Option<(usize, &str)>> {
    for (layer, prefix) in LAYERS.iter().enumerate() {
        if let Some(rel) = name.strip_prefix(prefix) {
            // A directory entry (also the layer folder itself, `overrides/`): skipped, folders
            // are made on demand.
            if rel.is_empty() || rel.ends_with('/') {
                return Ok(None);
            }
            pack_path(rel)?;
            return Ok(Some((layer, rel)));
        }
    }
    Ok(None)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    format_version: u64,
    game: String,
    version_id: String,
    name: String,
    #[serde(default)]
    files: Vec<IndexFile>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    path: String,
    #[serde(default)]
    hashes: BTreeMap<String, String>,
    env: Option<Env>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: Option<u64>,
}

#[derive(Deserialize)]
struct Env {
    client: Option<String>,
}

/// Reads a pack file and returns what it would create. Nothing is written.
pub fn read(file: &Path) -> Result<PackPreview> {
    read_with(file, &DEFAULT_POLICY)
}

fn read_with(file: &Path, policy: &Policy) -> Result<PackPreview> {
    let mut zip = open(file, policy)?;
    preview_of(&mut zip, policy)
}

fn open(file: &Path, policy: &Policy) -> Result<zip::ZipArchive<File>> {
    let f = File::open(file)?;
    if f.metadata()?.len() > policy.limits.pack_bytes {
        return Err(Error::PackTooLarge);
    }
    zip::ZipArchive::new(f).map_err(|_| invalid("the file is not a zip archive"))
}

fn entry_name<R: Read>(entry: &zip::read::ZipFile<'_, R>) -> Result<String> {
    entry
        .name()
        .map(|n| n.into_owned())
        .map_err(|_| invalid("the modpack has an entry name that cannot be read"))
}

/// The override entries of a pack and the uncompressed size its zip directory declares in all.
type Entries = (Vec<(usize, String)>, u64);

/// The limits on the zip directory, checked before any entry is unpacked. Returns the override
/// entries as (layer, path) with the declared total, and refuses links and paths NTFS would take
/// for one file.
fn check_entries(zip: &mut zip::ZipArchive<File>, limits: Limits) -> Result<Entries> {
    if zip.len() > limits.entries {
        return Err(Error::PackTooLarge);
    }
    let mut total = 0u64;
    let mut overrides = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        // Raw: only the directory data is read, nothing is decompressed.
        let entry = zip.by_index_raw(i)?;
        let (size, packed) = (entry.size(), entry.compressed_size());
        total = total.saturating_add(size);
        if size > limits.entry || total > limits.unpacked {
            return Err(Error::PackTooLarge);
        }
        if size >= limits.ratio_from && size > packed.saturating_mul(limits.ratio) {
            return Err(Error::PackTooLarge);
        }
        if entry.is_symlink() {
            return Err(invalid("the modpack contains a link"));
        }
        let name = entry_name(&entry)?;
        if let Some((layer, rel)) = override_of(&name)? {
            if !seen.insert((layer, rel.to_lowercase())) {
                return Err(invalid(format!("the modpack has {rel} twice")));
            }
            overrides.push((layer, rel.to_string()));
        }
    }
    Ok((overrides, total))
}

fn loader_kind(key: &str) -> Option<LoaderKind> {
    match key {
        "fabric-loader" => Some(LoaderKind::Fabric),
        "quilt-loader" => Some(LoaderKind::Quilt),
        "forge" => Some(LoaderKind::Forge),
        "neoforge" => Some(LoaderKind::NeoForge),
        _ => None,
    }
}

/// The first download URL from an allowed host over https (default port, no user info).
fn pick_url(downloads: &[String], path: &str, policy: &Policy) -> Result<String> {
    let mut refused = None;
    for raw in downloads {
        let Ok(url) = reqwest::Url::parse(raw) else {
            refused.get_or_insert_with(|| "an invalid address".to_string());
            continue;
        };
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        let scheme_ok = url.scheme() == "https" || (!policy.https_only && url.scheme() == "http");
        if !scheme_ok {
            refused.get_or_insert_with(|| format!("{}://{host}", url.scheme()));
            continue;
        }
        let plain = url.username().is_empty()
            && url.password().is_none()
            && (!policy.https_only || url.port().is_none());
        if plain && policy.hosts.contains(&host.as_str()) {
            return Ok(raw.clone());
        }
        refused.get_or_insert(host);
    }
    Err(match refused {
        Some(host) => Error::PackHostRefused { host },
        None => invalid(format!("{path} has no download address")),
    })
}

fn preview_of(zip: &mut zip::ZipArchive<File>, policy: &Policy) -> Result<PackPreview> {
    let limits = policy.limits;
    let (overrides, unpacked) = check_entries(zip, limits)?;
    let mut raw = Vec::new();
    zip.by_name(INDEX)
        .map_err(|_| invalid(format!("the modpack has no {INDEX}")))?
        .take(MAX_JSON_BYTES as u64 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() > MAX_JSON_BYTES {
        return Err(Error::PackTooLarge);
    }
    // A fixed text: serde's messages quote file content.
    let index: Index =
        serde_json::from_slice(&raw).map_err(|_| invalid(format!("{INDEX} is not valid")))?;
    if index.format_version != 1 {
        return Err(invalid("the modpack format version is not supported"));
    }
    if index.game != "minecraft" {
        return Err(invalid("the modpack is not for this game"));
    }

    let mut game = None;
    let mut loaders = Vec::new();
    for (key, version) in &index.dependencies {
        if key == "minecraft" {
            game = Some(version.clone());
        } else if let Some(kind) = loader_kind(key) {
            loaders.push((key.clone(), kind, version.clone()));
        } else {
            return Err(Error::PackUnsupportedLoader { name: key.clone() });
        }
    }
    if loaders.len() > 1 {
        let names: Vec<&str> = loaders.iter().map(|(k, _, _)| k.as_str()).collect();
        return Err(Error::PackUnsupportedLoader {
            name: names.join(" and "),
        });
    }
    let game = game.ok_or_else(|| invalid("the modpack names no game version"))?;
    pack_version(&game)?;
    let loader = match loaders.pop() {
        Some((_, kind, version)) => {
            pack_version(&version)?;
            Some(InstanceLoader {
                kind,
                version: Some(version),
            })
        }
        None => None,
    };

    if index.files.len() > limits.entries {
        return Err(Error::PackTooLarge);
    }
    let mut taken: HashSet<String> = overrides.iter().map(|(_, r)| r.to_lowercase()).collect();
    // Downloads and the zip's own entries share one budget.
    let mut downloads_total = unpacked;
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for f in index.files {
        pack_path(&f.path)?;
        if !taken.insert(f.path.to_lowercase()) {
            return Err(invalid(format!("the modpack has {} twice", f.path)));
        }
        let client = f.env.and_then(|e| e.client);
        match client.as_deref() {
            Some("unsupported") => {
                skipped.push(f.path);
                continue;
            }
            Some("required" | "optional") | None => {}
            Some(_) => return Err(invalid(format!("{} has an unknown environment", f.path))),
        }
        let sha512 = hex_hash(f.hashes.get("sha512").map(String::as_str), 128)
            .ok_or_else(|| invalid(format!("{} has no SHA-512", f.path)))?;
        // The format requires the size; without it a download would have no bound of its own.
        let size = f
            .file_size
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid(format!("{} has no file size", f.path)))?;
        downloads_total = downloads_total.saturating_add(size);
        if size > limits.entry || downloads_total > limits.unpacked {
            return Err(Error::PackTooLarge);
        }
        let url = pick_url(&f.downloads, &f.path, policy)?;
        files.push(PackFile {
            sha1: hex_hash(f.hashes.get("sha1").map(String::as_str), 40),
            sha512,
            size,
            optional: client.as_deref() == Some("optional"),
            url,
            path: f.path,
        });
    }
    let mut override_jars: Vec<String> = overrides
        .into_iter()
        .map(|(_, rel)| rel)
        .filter(|rel| rel.to_ascii_lowercase().ends_with(".jar"))
        .collect();
    override_jars.sort();
    override_jars.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    Ok(PackPreview {
        name: index.name,
        version_id: index.version_id,
        game,
        loader,
        files,
        skipped_server_only: skipped,
        override_jars,
    })
}

/// The project and version id of a Modrinth CDN URL
/// (`https://cdn.modrinth.com/data/<project>/versions/<version>/<file>`).
fn modrinth_ids(url: &str) -> Option<(String, String)> {
    let url = reqwest::Url::parse(url).ok()?;
    if url.host_str() != Some("cdn.modrinth.com") {
        return None;
    }
    let parts: Vec<&str> = url.path_segments()?.collect();
    match parts.as_slice() {
        ["data", project, "versions", version, _, ..] => Some((
            check_remote_id(project).ok()?.to_string(),
            check_remote_id(version).ok()?.to_string(),
        )),
        _ => None,
    }
}

/// The instance name from the pack name: without control characters, at most 64 characters,
/// "Modpack" when nothing is left.
fn instance_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    let short: String = clean.trim().chars().take(64).collect();
    validate_name(&short).unwrap_or_else(|_| "Modpack".to_string())
}

/// Creates a new instance from the pack `file` the user confirmed as `preview`: the loader
/// version fixed as the pack names it, every required file and the optional ones in
/// `include_optional` (by path) downloaded and verified, then `overrides/` and `client-overrides/`
/// unpacked, and every downloaded `mods/*.jar` recorded in the book (Modrinth when it came from
/// Modrinth's CDN, else `Pack`). The pack is read again first and refused when it no longer
/// matches `preview`. On any error or a cancel the new folder goes to `trash`.
#[allow(clippy::too_many_arguments)]
pub async fn install(
    paths: &Paths,
    preview: &PackPreview,
    file: &Path,
    include_optional: &[String],
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Instance> {
    install_with(
        paths,
        preview,
        file,
        include_optional,
        client,
        trash,
        progress,
        cancel,
        now,
        &DEFAULT_POLICY,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn install_with(
    paths: &Paths,
    preview: &PackPreview,
    file: &Path,
    include_optional: &[String],
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
    policy: &Policy,
) -> Result<Instance> {
    let mut zip = open(file, policy)?;
    // All checks again, on the file as it is now.
    if &preview_of(&mut zip, policy)? != preview {
        return Err(invalid("the modpack file changed since it was read"));
    }
    let chosen: Vec<&PackFile> = preview
        .files
        .iter()
        .filter(|f| !f.optional || include_optional.contains(&f.path))
        .collect();
    let inst = create(
        paths,
        &NewInstance {
            name: instance_name(&preview.name),
            game: preview.game.clone(),
            loader: preview.loader.clone(),
        },
        now,
    )?;
    let filled = fill(
        paths, &inst, &chosen, &mut zip, client, progress, cancel, now, policy,
    )
    .await;
    match filled.and_then(|()| load(paths, &inst.id)) {
        Ok(instance) => Ok(instance),
        Err(e) => {
            // The whole new folder goes; the error that stopped the import is the one returned.
            let _ = delete(paths, &inst.id, &|p| trash(p));
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn fill(
    paths: &Paths,
    inst: &Instance,
    chosen: &[&PackFile],
    zip: &mut zip::ZipArchive<File>,
    client: &reqwest::Client,
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
    policy: &Policy,
) -> Result<()> {
    let staging = staging_dir(paths, &inst.id)?;
    let dl = Downloader::new(client.clone());
    progress(Progress::Downloading {
        what: Transfer::Content,
        count: chosen.len(),
    });
    // The bytes actually written, downloads and unpacked entries, against one limit.
    let mut budget = 0u64;
    for (i, f) in chosen.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let left =
            usize::try_from(policy.limits.unpacked.saturating_sub(budget)).unwrap_or(usize::MAX);
        let limit = download_limit(f.size).min(left);
        let bytes = tokio::select! {
            bytes = dl.get_with_retries(&f.url, limit) => bytes?,
            () = cancelled(cancel) => return Err(Error::Cancelled),
        };
        budget += bytes.len() as u64;
        // Verified before it is written anywhere.
        verify(
            &bytes,
            f.sha1.as_deref(),
            Some(&f.sha512),
            Path::new(&f.path),
        )?;
        std::fs::write(staged_path(&staging, i), &bytes)?;
    }
    progress(Progress::Downloaded {
        what: Transfer::Content,
    });

    let mut written: HashSet<String> = HashSet::new();
    for (i, f) in chosen.iter().enumerate() {
        let dest = join_relative(&inst.dir, &f.path)?;
        if book::taken(&dest) {
            return Err(invalid(format!("{} is already in the instance", f.path)));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        replace_file(&staged_path(&staging, i), &dest)?;
        written.insert(f.path.to_lowercase());
    }
    for prefix in LAYERS {
        extract_layer(
            zip,
            &inst.dir,
            prefix,
            &mut budget,
            &mut written,
            policy.limits,
            cancel,
        )?;
    }

    let mut book = Book::default();
    for f in chosen {
        let Some((dir, name)) = f.path.split_once('/') else {
            continue;
        };
        if !dir.eq_ignore_ascii_case(book::MODS_DIR) || safe_file_name(name).is_err() {
            continue;
        }
        let (provider, project_id, version_id) = match modrinth_ids(&f.url) {
            Some((p, v)) => (Provider::Modrinth, p, v),
            None => (Provider::Pack, String::new(), String::new()),
        };
        book.entries.push(BookEntry {
            provider,
            project_id,
            version_id,
            // `safe_file_name` passed: the name ends in the four ASCII bytes `.jar`.
            title: name.get(..name.len() - 4).unwrap_or(name).to_string(),
            file_name: name.to_string(),
            sha1: f.sha1.clone(),
            sha512: Some(f.sha512.clone()),
            enabled: true,
            explicit: true,
            installed_at: now,
            requires: Vec::new(),
            // A pack names no publish date: updates behave as before for its files.
            published: None,
        });
    }
    if !book.entries.is_empty() {
        let _lock = book::lock(paths, &inst.id)?;
        book::write(&inst.dir, &inst.id, &book)?;
    }
    Ok(())
}

/// Unpacks the entries under `prefix` into `dir`, each through a temp file, counting the bytes
/// actually read against the limits. Paths are checked again here (the zip directory is read
/// anew). An existing target is refused unless this import wrote it (an `overrides/` file that
/// `client-overrides/` replaces).
fn extract_layer(
    zip: &mut zip::ZipArchive<File>,
    dir: &Path,
    prefix: &str,
    budget: &mut u64,
    written: &mut HashSet<String>,
    limits: Limits,
    cancel: &CancelFlag,
) -> Result<()> {
    for i in 0..zip.len() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = zip.by_index(i)?;
        let name = entry_name(&entry)?;
        let Some(rel) = name.strip_prefix(prefix) else {
            continue;
        };
        if rel.is_empty() || rel.ends_with('/') {
            continue;
        }
        if entry.is_symlink() {
            return Err(invalid("the modpack contains a link"));
        }
        pack_path(rel)?;
        let dest = join_relative(dir, rel)?;
        let key = rel.to_lowercase();
        if book::taken(&dest) && !written.contains(&key) {
            return Err(invalid(format!("{rel} is already in the instance")));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let limit = limits.entry.min(limits.unpacked.saturating_sub(*budget));
        let tmp = unique_temp(&dest);
        let mut out = File::create_new(&tmp)?;
        let copied = std::io::copy(&mut (&mut entry).take(limit + 1), &mut out);
        drop(out);
        let result = match copied {
            Ok(n) if n > limit => Err(Error::PackTooLarge),
            Ok(n) => replace_file(&tmp, &dest).map(|()| n).map_err(Error::from),
            Err(e) => Err(e.into()),
        };
        match result {
            Ok(n) => *budget += n,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
        written.insert(key);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
