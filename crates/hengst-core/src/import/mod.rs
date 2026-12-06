//! Importing instances from other launchers: Prism Launcher and MultiMC (`instance.cfg` plus
//! `mmc-pack.json`), the CurseForge app (`minecraftinstance.json`), a profile of the official
//! launcher (`launcher_profiles.json`) and any game folder with a game version the caller names
//! (which covers the Modrinth App and others). `preview` reads and checks; `import` makes a new
//! instance and copies into it. The source is only ever read.
//!
//! Security notes (the reviewer's checklist):
//! - Foreign folders and files are untrusted. Metadata files are opened with `open_plain` (no
//!   reparse point followed) and read only up to `Limits::meta`; only the fields named here are
//!   deserialized (of `launcher_profiles.json` only `profiles`, never the account database).
//! - Files whose name hints at accounts or sign-in (`account`, `credential`, `token`, `msa` in any
//!   case, at any depth) and the launcher's own top-level files and folders (`launcher_*`,
//!   `versions`, `libraries`, `assets`, `runtime`, `natives`, `logs`, `crash-reports`, any `*.log`,
//!   the launcher's browser caches `webcache` and `webcache2`, the old launcher's `bin`, the game's
//!   `debug` output, other launchers' metadata, our `instance.json` and `hengst-content.json`) are
//!   skipped by name, before they are even looked at, so they are never opened or copied.
//! - A game folder that is a drive root, the user profile or a folder above it, a program or
//!   system folder, or the launcher's own data folder (or one above it) is refused before it is
//!   walked.
//! - The walk never follows links or reparse points (`symlink_metadata`, then `open_plain` on
//!   copy), takes only names that `paths::portable_rel` accepts, and keeps limits on entries,
//!   file size and total size. Copies go to `join_relative(new instance, rel)` with `create_new`
//!   and at most the size seen in the preview plus one byte; a mismatch aborts.
//! - Only name, game version, loader and memory are taken. JVM arguments and Java paths are
//!   dropped (and reported in `ImportPreview::dropped`); memory only from 512 to 65536 MiB.
//!   Nothing from a source is executed.
//! - The game folder an official profile names must be an absolute local path on a drive letter
//!   (no UNC, `\\?\`, device or relative path, no `..`) and a plain folder, not a link.
//! - Copies make folders one level at a time, each checked to be no link
//!   (`paths::make_dirs_below`).
//! - `import` re-checks the source and refuses when it differs from the preview. The new instance
//!   is locked until every file is copied (a start or delete waits and gives up); anything that
//!   fails after it was made sends it to the caller's trash, and removes the folder for good when
//!   the trash fails.

use crate::instances::{
    check_id, create_locked, delete_locked, instance_dir, is_link, load, open_plain, validate_name,
    Instance, InstanceLoader, NewInstance,
};
use crate::loaders::LoaderKind;
use crate::paths::{join_relative, make_dirs_below, portable_rel, validate_id, Paths};
use crate::process::CancelFlag;
use crate::{Error, Result};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Prism,
    CurseForge,
    Official,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A Prism Launcher or MultiMC instance folder (the one with `instance.cfg`).
    Prism(PathBuf),
    /// A CurseForge app instance folder (the one with `minecraftinstance.json`).
    CurseForge(PathBuf),
    /// The official launcher's folder (with `launcher_profiles.json`) and a profile id in it.
    Official { dir: PathBuf, profile: String },
    /// Any game folder, with the game version and loader the caller names.
    Folder {
        dir: PathBuf,
        game: String,
        loader: Option<InstanceLoader>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// A symlink, junction or other reparse point.
    Link,
    /// Excluded by name (accounts, launcher files, logs, ...).
    Excluded,
    /// A name Windows or the launcher cannot take as it is.
    Unsafe,
    /// Neither a file nor a folder.
    Special,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skip {
    /// Relative to the game folder, `/`-separated.
    pub path: String,
    pub reason: SkipReason,
}

/// Settings of the source that are not taken over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    JvmArgs,
    JavaPath,
    /// A memory setting outside 512 to 65536 MiB.
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPreview {
    pub format: Format,
    pub name: String,
    pub game: String,
    pub loader: Option<InstanceLoader>,
    pub memory_mb: Option<u32>,
    pub game_dir: PathBuf,
    /// Files that will be copied, and their bytes.
    pub files: u64,
    pub bytes: u64,
    /// At most `MAX_SKIPS` entries.
    pub skipped: Vec<Skip>,
    pub dropped: Vec<Dropped>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficialProfile {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Entries (files and folders) walked.
    pub files: usize,
    pub entry: u64,
    pub total: u64,
    /// Size of a metadata file.
    pub meta: u64,
}

pub(crate) const LIMITS: Limits = Limits {
    files: 200_000,
    entry: 8 * 1024 * 1024 * 1024,
    total: 64 * 1024 * 1024 * 1024,
    meta: 1024 * 1024,
};

const MAX_SKIPS: usize = 1000;
const MEMORY_MB: std::ops::RangeInclusive<u64> = 512..=65536;
const NAME_HINTS: [&str; 4] = ["account", "credential", "token", "msa"];
const TOP_EXCLUDED: [&str; 20] = [
    "versions",
    "libraries",
    "assets",
    "runtime",
    "natives",
    ".natives",
    "logs",
    "crash-reports",
    "instance.json",
    "hengst-content.json",
    "instance.cfg",
    "mmc-pack.json",
    "minecraftinstance.json",
    "backups",
    // The official launcher's embedded browser: HTTP cache, cookies, GPU cache (`webcache` in
    // older launchers, `webcache2` since the Chromium update).
    "webcache",
    "webcache2",
    // The old launcher's game jars and natives (1.5.2 and older), not game data.
    "bin",
    // The game's debug output (profiling, F3 + L recordings), not game data.
    "debug",
    // The official launcher's own logs on macOS (Windows writes them to `launcher_log.txt`).
    "nativelog.txt",
    "nativeupdaterlog.txt",
];

fn invalid(why: &str) -> Error {
    Error::ImportInvalid(why.to_string())
}

static VANILLA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:\d+\.\d+(?:\.\d+)?(?:-(?:pre|rc)\d+)?|\d\dw\d\d[a-z])$").expect("valid")
});
static XMX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-Xmx(\d{1,9})([kKmMgG]?)$").expect("valid"));

fn game_version(game: &str) -> Result<String> {
    if VANILLA.is_match(game) {
        Ok(game.to_string())
    } else {
        Err(invalid("the game version is not one the launcher knows"))
    }
}

fn with_loader(kind: LoaderKind, version: &str) -> Result<Option<InstanceLoader>> {
    validate_id(version).map_err(|_| invalid("the loader version is not valid"))?;
    Ok(Some(InstanceLoader {
        kind,
        version: Some(version.to_string()),
    }))
}

/// Fabric on a game before 1.14 is Legacy Fabric.
fn fabric_kind(game: &str) -> LoaderKind {
    let mut parts = game.split('.');
    let old = parts.next() == Some("1")
        && parts
            .next()
            .and_then(|m| m.parse::<u32>().ok())
            .is_some_and(|m| m < 14);
    if old {
        LoaderKind::LegacyFabric
    } else {
        LoaderKind::Fabric
    }
}

/// A display name from foreign text: without control and bidi characters, at most 64 characters.
fn clean_name(raw: &str, fallback: &str) -> String {
    let kept: String = raw
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
        })
        .collect();
    let short: String = kept.trim().chars().take(64).collect();
    validate_name(&short).unwrap_or_else(|_| fallback.to_string())
}

fn memory(mb: Option<u64>, dropped: &mut Vec<Dropped>) -> Option<u32> {
    match mb {
        Some(m) if MEMORY_MB.contains(&m) => u32::try_from(m).ok(),
        Some(_) => {
            dropped.push(Dropped::Memory);
            None
        }
        None => None,
    }
}

/// The `-Xmx` of JVM arguments in MiB, and whether there was anything else in them.
fn jvm_args(args: &str) -> (Option<u64>, bool) {
    let mut mb = None;
    let mut other = false;
    for arg in args.split_whitespace() {
        match XMX.captures(arg) {
            Some(c) => {
                let n: u64 = c[1].parse().unwrap_or(0);
                mb = Some(match &c[2] {
                    "k" | "K" => n / 1024,
                    "m" | "M" => n,
                    "g" | "G" => n.saturating_mul(1024),
                    _ => n / (1024 * 1024),
                });
            }
            None => other = true,
        }
    }
    (mb, other)
}

/// A plain folder (not a link).
fn plain_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_link(&m))
}

/// A metadata file of the source, at most `limits.meta` bytes.
fn read_meta(path: &Path, what: &str, limits: Limits) -> Result<Vec<u8>> {
    let file = match open_plain(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(invalid(&format!("the folder has no {what}")))
        }
        Err(_) => return Err(invalid(&format!("{what} cannot be read"))),
    };
    if file.metadata()?.len() > limits.meta {
        return Err(Error::ImportTooLarge);
    }
    let mut bytes = Vec::new();
    file.take(limits.meta + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.meta {
        return Err(Error::ImportTooLarge);
    }
    Ok(bytes)
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| invalid(&format!("{what} is not readable")))
}

/// Which format the folder `dir` has, by its metadata file.
pub fn detect(dir: &Path) -> Option<Format> {
    if !plain_dir(dir) {
        return None;
    }
    [
        ("instance.cfg", Format::Prism),
        ("minecraftinstance.json", Format::CurseForge),
        ("launcher_profiles.json", Format::Official),
    ]
    .into_iter()
    .find(|(file, _)| plain_file(&dir.join(file)))
    .map(|(_, format)| format)
}

/// What the import takes from a source, before the files are walked.
struct Meta {
    format: Format,
    name: String,
    game: String,
    loader: Option<InstanceLoader>,
    memory_mb: Option<u32>,
    game_dir: PathBuf,
    dropped: Vec<Dropped>,
}

fn source_dir(dir: &Path) -> Result<()> {
    if plain_dir(dir) {
        Ok(())
    } else {
        Err(invalid("the folder is missing or a link"))
    }
}

fn folder_name(dir: &Path) -> String {
    clean_name(
        &dir.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default(),
        "Imported",
    )
}

fn prism(dir: &Path, limits: Limits) -> Result<Meta> {
    source_dir(dir)?;
    let cfg = read_meta(&dir.join("instance.cfg"), "instance.cfg", limits)?;
    let cfg = String::from_utf8_lossy(&cfg);
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for line in cfg.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            values.insert(key.trim(), value);
        }
    }
    let yes = |key: &str| {
        values
            .get(key)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    };
    let set = |key: &str| values.get(key).is_some_and(|v| !v.is_empty());

    #[derive(Deserialize)]
    struct Pack {
        components: Vec<PackComponent>,
    }
    #[derive(Deserialize)]
    struct PackComponent {
        uid: String,
        version: Option<String>,
    }
    let pack: Pack = json(
        &read_meta(&dir.join("mmc-pack.json"), "mmc-pack.json", limits)?,
        "mmc-pack.json",
    )?;
    let version_of = |uid: &str| {
        pack.components
            .iter()
            .find(|c| c.uid == uid)
            .and_then(|c| c.version.clone())
    };
    let game = game_version(
        &version_of("net.minecraft").ok_or_else(|| invalid("mmc-pack.json names no game"))?,
    )?;
    let legacy = pack
        .components
        .iter()
        .any(|c| c.uid == "net.legacyfabric.intermediary");
    let mut loaders = Vec::new();
    for (uid, kind) in [
        (
            "net.fabricmc.fabric-loader",
            if legacy {
                LoaderKind::LegacyFabric
            } else {
                LoaderKind::Fabric
            },
        ),
        ("org.quiltmc.quilt-loader", LoaderKind::Quilt),
        ("net.minecraftforge", LoaderKind::Forge),
        ("net.neoforged", LoaderKind::NeoForge),
    ] {
        if pack.components.iter().any(|c| c.uid == uid) {
            let version = version_of(uid).ok_or_else(|| invalid("a loader has no version"))?;
            loaders.push(with_loader(kind, &version)?);
        }
    }
    if loaders.len() > 1 {
        return Err(invalid("the instance names more than one mod loader"));
    }
    let loader = loaders.pop().flatten();

    let mut dropped = Vec::new();
    if set("JvmArgs") {
        dropped.push(Dropped::JvmArgs);
    }
    if set("JavaPath") && yes("OverrideJavaLocation") {
        dropped.push(Dropped::JavaPath);
    }
    let mb = if yes("OverrideMemory") {
        values.get("MaxMemAlloc").and_then(|v| v.parse().ok())
    } else {
        None
    };
    let memory_mb = memory(mb, &mut dropped);
    let game_dir = ["minecraft", ".minecraft"]
        .into_iter()
        .map(|d| dir.join(d))
        .find(|d| plain_dir(d))
        .ok_or_else(|| invalid("the instance has no game folder"))?;
    Ok(Meta {
        format: Format::Prism,
        name: clean_name(values.get("name").copied().unwrap_or(""), &folder_name(dir)),
        game,
        loader,
        memory_mb,
        game_dir,
        dropped,
    })
}

fn curseforge(dir: &Path, limits: Limits) -> Result<Meta> {
    source_dir(dir)?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Cf {
        name: Option<String>,
        game_version: String,
        base_mod_loader: Option<CfLoader>,
        java_args_override: Option<String>,
        allocated_memory: Option<u64>,
    }
    #[derive(Deserialize)]
    struct CfLoader {
        name: String,
    }
    const FILE: &str = "minecraftinstance.json";
    let cf: Cf = json(&read_meta(&dir.join(FILE), FILE, limits)?, FILE)?;
    let game = game_version(&cf.game_version)?;
    let loader = match cf.base_mod_loader.as_ref().map(|l| l.name.as_str()) {
        None => None,
        Some(name) => {
            let fabric_like = |rest: &str, kind: LoaderKind| match rest.split_once('-') {
                Some((v, g)) if g == game => with_loader(kind, v),
                _ => Err(invalid("the loader does not fit the game version")),
            };
            if let Some(v) = name.strip_prefix("neoforge-") {
                with_loader(LoaderKind::NeoForge, v)?
            } else if let Some(v) = name.strip_prefix("forge-") {
                with_loader(LoaderKind::Forge, v)?
            } else if let Some(rest) = name.strip_prefix("fabric-") {
                fabric_like(rest, fabric_kind(&game))?
            } else if let Some(rest) = name.strip_prefix("quilt-") {
                fabric_like(rest, LoaderKind::Quilt)?
            } else {
                return Err(invalid("the mod loader is not one the launcher supports"));
            }
        }
    };
    let mut dropped = Vec::new();
    let (xmx, other) = jvm_args(cf.java_args_override.as_deref().unwrap_or(""));
    if other {
        dropped.push(Dropped::JvmArgs);
    }
    let memory_mb = memory(cf.allocated_memory.or(xmx), &mut dropped);
    Ok(Meta {
        format: Format::CurseForge,
        name: clean_name(cf.name.as_deref().unwrap_or(""), &folder_name(dir)),
        game,
        loader,
        memory_mb,
        game_dir: dir.to_path_buf(),
        dropped,
    })
}

/// Only the profiles of `launcher_profiles.json`; everything else in it (the account database
/// among it) is skipped by the parser and never kept.
#[derive(Deserialize)]
struct Profiles {
    #[serde(default)]
    profiles: BTreeMap<String, Profile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    last_version_id: Option<String>,
    game_dir: Option<String>,
    java_args: Option<String>,
    java_dir: Option<String>,
}

fn read_profiles(dir: &Path, limits: Limits) -> Result<Profiles> {
    source_dir(dir)?;
    const FILE: &str = "launcher_profiles.json";
    json(&read_meta(&dir.join(FILE), FILE, limits)?, FILE)
}

/// The profiles of the official launcher in `dir`, by id.
pub fn official_profiles(dir: &Path) -> Result<Vec<OfficialProfile>> {
    Ok(read_profiles(dir, LIMITS)?
        .profiles
        .into_iter()
        .map(|(id, p)| OfficialProfile {
            name: clean_name(p.name.as_deref().unwrap_or(""), &clean_name(&id, "Profile")),
            version: p.last_version_id.map(|v| clean_name(&v, "")),
            id,
        })
        .collect())
}

/// Game version and loader of an official launcher version id.
fn official_version(id: &str) -> Result<(String, Option<InstanceLoader>)> {
    let fabric_like = |rest: &str, kind: Option<LoaderKind>| -> Result<_> {
        let (v, game) = rest
            .split_once('-')
            .ok_or_else(|| invalid("the version is not one the launcher knows"))?;
        let game = game_version(game)?;
        let kind = kind.unwrap_or_else(|| fabric_kind(&game));
        Ok((game, with_loader(kind, v)?))
    };
    if let Some(rest) = id.strip_prefix("fabric-loader-") {
        fabric_like(rest, None)
    } else if let Some(rest) = id.strip_prefix("quilt-loader-") {
        fabric_like(rest, Some(LoaderKind::Quilt))
    } else if let Some((game, v)) = id.split_once("-forge-") {
        Ok((game_version(game)?, with_loader(LoaderKind::Forge, v)?))
    } else if let Some(v) = id.strip_prefix("neoforge-") {
        // NeoForge 20.x and 21.x: version <minor>.<patch> of the game is <major>.<minor>.
        let mut parts = v.split('.');
        let major: Option<u32> = parts.next().and_then(|p| p.parse().ok());
        let minor: Option<u32> = parts.next().and_then(|p| p.parse().ok());
        match (major, minor) {
            (Some(major @ 20..=21), Some(minor)) => {
                let game = if minor == 0 {
                    format!("1.{major}")
                } else {
                    format!("1.{major}.{minor}")
                };
                Ok((game, with_loader(LoaderKind::NeoForge, v)?))
            }
            _ => Err(invalid(
                "the NeoForge version is not one the launcher knows",
            )),
        }
    } else {
        Ok((game_version(id)?, None))
    }
}

/// An absolute, local path on a drive letter without `..`, naming a plain folder.
fn local_dir(raw: &str) -> Result<PathBuf> {
    let path = PathBuf::from(raw);
    let bad = || invalid("the profile's game folder is not a local folder");
    let mut components = path.components();
    match components.next() {
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)) => {}
        _ => return Err(bad()),
    }
    if components.next() != Some(Component::RootDir)
        || path.components().any(|c| c == Component::ParentDir)
        || raw.contains(['\0', '*', '?', '"', '<', '>', '|'])
    {
        return Err(bad());
    }
    if !plain_dir(&path) {
        return Err(bad());
    }
    Ok(path)
}

fn official(dir: &Path, profile: &str, limits: Limits) -> Result<Meta> {
    let mut profiles = read_profiles(dir, limits)?.profiles;
    let p = profiles
        .remove(profile)
        .ok_or_else(|| invalid("the launcher has no such profile"))?;
    if p.kind.as_deref().is_some_and(|k| k != "custom") {
        return Err(invalid(
            "the profile follows the latest version; import a profile with a fixed version",
        ));
    }
    let id = p
        .last_version_id
        .ok_or_else(|| invalid("the profile names no version"))?;
    let (game, loader) = official_version(&id)?;
    let game_dir = match p.game_dir.as_deref() {
        Some(raw) if !raw.is_empty() => local_dir(raw)?,
        _ => dir.to_path_buf(),
    };
    let mut dropped = Vec::new();
    let (xmx, other) = jvm_args(p.java_args.as_deref().unwrap_or(""));
    if other {
        dropped.push(Dropped::JvmArgs);
    }
    if p.java_dir.as_deref().is_some_and(|d| !d.is_empty()) {
        dropped.push(Dropped::JavaPath);
    }
    let memory_mb = memory(xmx, &mut dropped);
    Ok(Meta {
        format: Format::Official,
        name: clean_name(
            p.name.as_deref().unwrap_or(""),
            &clean_name(&id, "Imported"),
        ),
        game,
        loader,
        memory_mb,
        game_dir,
        dropped,
    })
}

fn folder(dir: &Path, game: &str, loader: &Option<InstanceLoader>) -> Result<Meta> {
    source_dir(dir)?;
    if matches!(game, "latest" | "latest-release" | "latest-snapshot") {
        return Err(invalid("name a fixed game version"));
    }
    check_id(game).map_err(|_| invalid("the game version is not valid"))?;
    if let Some(v) = loader.as_ref().and_then(|l| l.version.as_deref()) {
        validate_id(v).map_err(|_| invalid("the loader version is not valid"))?;
    }
    Ok(Meta {
        format: Format::Folder,
        name: folder_name(dir),
        game: game.to_string(),
        loader: loader.clone(),
        memory_mb: None,
        game_dir: dir.to_path_buf(),
        dropped: Vec::new(),
    })
}

/// A file to copy.
struct Item {
    rel: String,
    abs: PathBuf,
    size: u64,
}

/// Skipped by its name alone, before it is looked at.
fn excluded(top: bool, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // Logs at the top (`output-client.log`, `hs_err_pid*.log`, ...) can hold tokens in clear.
    NAME_HINTS.iter().any(|h| lower.contains(h))
        || (top
            && (TOP_EXCLUDED.contains(&lower.as_str())
                || lower.starts_with("launcher_")
                || lower.ends_with(".log")))
}

/// Whether `dir` is too broad to be a game folder: a drive root, the user profile or a folder
/// above it, `%APPDATA%`, `%LOCALAPPDATA%`, a program or system folder (or inside Windows), or
/// the launcher's own data folder or one above it (the copy would land in what is copied).
/// Also refused: `AppData` with `Roaming`, `Local` and `LocalLow` themselves (not the folders
/// in them, where other launchers keep their instances), `Documents`, `Desktop`, `Downloads`,
/// the OneDrive roots (`OneDrive`, `OneDrive - <organisation>`) with the same three folders in
/// them, and everything inside the launcher's data folder (its own instances and backups).
fn too_broad(dir: &Path, paths: &Paths) -> bool {
    too_broad_with(dir, paths, &|name| std::env::var_os(name))
}

/// `too_broad` with the environment variables from `env` (tests give their own).
pub(crate) fn too_broad_with(
    dir: &Path,
    paths: &Paths,
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> bool {
    // Compared without regard to case, as Windows does; the components drop trailing separators.
    let norm = |p: &Path| {
        std::path::absolute(p)
            .ok()
            .map(|a| PathBuf::from(a.to_string_lossy().to_lowercase()))
    };
    let Some(dir) = norm(dir) else {
        return true;
    };
    if dir.parent().is_none() {
        return true;
    }
    let var = |name: &str| {
        env(name)
            .filter(|v| !v.is_empty())
            .and_then(|v| norm(Path::new(&v)))
    };
    let above = |p: Option<PathBuf>| p.is_some_and(|p| p.starts_with(&dir));
    if above(var("USERPROFILE")) {
        return true;
    }
    // The data folder, a folder above it, and everything in it.
    if norm(paths.root()).is_some_and(|root| root.starts_with(&dir) || dir.starts_with(&root)) {
        return true;
    }
    let mut exact: Vec<PathBuf> = [
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "PUBLIC",
    ]
    .iter()
    .filter_map(|name| var(name))
    .collect();
    // `AppData` and the three folders in it, below the profile and wherever the variables
    // point.
    let profile = var("USERPROFILE");
    let appdata = ["APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(|name| var(name)?.parent().map(Path::to_path_buf))
        .chain(profile.as_ref().map(|p| p.join("appdata")));
    for a in appdata.collect::<Vec<_>>() {
        exact.extend(["roaming", "local", "locallow"].map(|n| a.join(n)));
        exact.push(a);
    }
    // The OneDrive roots: the variables, and `OneDrive` or `OneDrive - <organisation>` in the
    // profile (the dialog may name one the variables do not).
    let onedrive_name = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "onedrive" || n.starts_with("onedrive - "))
    };
    let mut roots: Vec<PathBuf> = ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
        .iter()
        .filter_map(|name| var(name))
        .collect();
    if let Some(profile) = &profile {
        roots.extend(
            [Some(dir.as_path()), dir.parent()]
                .into_iter()
                .flatten()
                .filter(|p| p.parent() == Some(profile.as_path()) && onedrive_name(p))
                .map(Path::to_path_buf),
        );
        roots.push(profile.clone());
    }
    for root in roots {
        exact.extend(["documents", "desktop", "downloads"].map(|n| root.join(n)));
        exact.push(root);
    }
    if exact.contains(&dir) {
        return true;
    }
    ["SystemRoot", "windir"]
        .iter()
        .any(|name| var(name).is_some_and(|w| dir.starts_with(w)))
}

fn walk(root: &Path, limits: Limits) -> Result<(Vec<Item>, Vec<Skip>)> {
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    let mut skip = |path: String, reason| {
        if skipped.len() < MAX_SKIPS {
            skipped.push(Skip { path, reason });
        }
    };
    let mut entries = 0usize;
    let mut total = 0u64;
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let mut list = std::fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
        list.sort_by_key(|e| e.file_name());
        for entry in list {
            entries += 1;
            if entries > limits.files {
                return Err(Error::ImportTooLarge);
            }
            let join = |name: &str| {
                if prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{prefix}/{name}")
                }
            };
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                skip(join(&file_name.to_string_lossy()), SkipReason::Unsafe);
                continue;
            };
            let rel = join(name);
            if excluded(prefix.is_empty(), name) {
                skip(rel, SkipReason::Excluded);
                continue;
            }
            if !portable_rel(&rel) {
                skip(rel, SkipReason::Unsafe);
                continue;
            }
            let meta = std::fs::symlink_metadata(entry.path())?;
            if is_link(&meta) {
                skip(rel, SkipReason::Link);
            } else if meta.is_dir() {
                stack.push((entry.path(), rel));
            } else if meta.is_file() {
                let size = meta.len();
                total = total.saturating_add(size);
                if size > limits.entry || total > limits.total {
                    return Err(Error::ImportTooLarge);
                }
                items.push(Item {
                    rel,
                    abs: entry.path(),
                    size,
                });
            } else {
                skip(rel, SkipReason::Special);
            }
        }
    }
    items.sort_by(|a, b| a.rel.cmp(&b.rel));
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((items, skipped))
}

fn inspect(paths: &Paths, src: &Source, limits: Limits) -> Result<(ImportPreview, Vec<Item>)> {
    let meta = match src {
        Source::Prism(dir) => prism(dir, limits)?,
        Source::CurseForge(dir) => curseforge(dir, limits)?,
        Source::Official { dir, profile } => official(dir, profile, limits)?,
        Source::Folder { dir, game, loader } => folder(dir, game, loader)?,
    };
    // Before anything is walked: a whole drive or profile is never an instance.
    if too_broad(&meta.game_dir, paths) {
        return Err(invalid(
            "the game folder is a drive, the user folder, a system folder or the launcher's data folder; choose the instance's own game folder",
        ));
    }
    let (items, skipped) = walk(&meta.game_dir, limits)?;
    let preview = ImportPreview {
        format: meta.format,
        name: meta.name,
        game: meta.game,
        loader: meta.loader,
        memory_mb: meta.memory_mb,
        game_dir: meta.game_dir,
        files: items.len() as u64,
        bytes: items.iter().map(|i| i.size).sum(),
        skipped,
        dropped: meta.dropped,
    };
    Ok((preview, items))
}

/// Reads and checks a source; nothing is written. `paths` is the launcher's data folder, which is
/// never taken as a game folder.
pub fn preview(paths: &Paths, src: &Source) -> Result<ImportPreview> {
    preview_with(paths, src, LIMITS)
}

pub(crate) fn preview_with(paths: &Paths, src: &Source, limits: Limits) -> Result<ImportPreview> {
    inspect(paths, src, limits).map(|(preview, _)| preview)
}

/// Makes a new instance from `src` and copies its files, when the source still reads as
/// `preview`. On any failure after the instance was made it goes to `trash`.
pub fn import(
    paths: &Paths,
    src: &Source,
    preview: &ImportPreview,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Instance> {
    import_with(paths, src, preview, trash, cancel, now, LIMITS)
}

fn copy(dir: &Path, items: &[Item], cancel: &CancelFlag) -> Result<()> {
    let changed = || invalid("a file changed while it was copied");
    for item in items {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        // Folders one level at a time, each checked to be no link, then the file create-new.
        if let Some((parent, _)) = item.rel.rsplit_once('/') {
            make_dirs_below(dir, parent)?;
        }
        let dest = join_relative(dir, &item.rel)?;
        let source = open_plain(&item.abs).map_err(|_| changed())?;
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)?;
        let n = std::io::copy(&mut source.take(item.size + 1), &mut out)?;
        if n != item.size {
            return Err(changed());
        }
    }
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(())
}

pub(crate) fn import_with(
    paths: &Paths,
    src: &Source,
    preview: &ImportPreview,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    now: u64,
    limits: Limits,
) -> Result<Instance> {
    import_seam(paths, src, preview, trash, cancel, now, limits, &|_| {})
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn import_seam(
    paths: &Paths,
    src: &Source,
    preview: &ImportPreview,
    trash: &dyn Fn(&Path) -> Result<()>,
    cancel: &CancelFlag,
    now: u64,
    limits: Limits,
    seam: &dyn Fn(&Instance),
) -> Result<Instance> {
    let (fresh, items) = inspect(paths, src, limits)?;
    if fresh != *preview {
        return Err(invalid(
            "the folder changed since it was checked; check it again",
        ));
    }
    // The instance lock is held until every file is copied: a start or a delete of the new
    // instance waits for it and then gives up (`LockTimeout`).
    let (inst, lock) = create_locked(
        paths,
        &NewInstance {
            name: fresh.name,
            game: fresh.game,
            loader: fresh.loader,
        },
        now,
        fresh.memory_mb,
    )?;
    seam(&inst);
    let done = copy(&inst.dir, &items, cancel);
    match done {
        Ok(()) => {
            drop(lock);
            load(paths, &inst.id)
        }
        Err(e) => {
            // The error of the import counts. The new instance goes to the trash; if that fails,
            // its folder (only copies, made by this import) is removed for good. The lock is let
            // go only after that, so nothing starts from or changes the half copied folder.
            let _ = delete_locked(paths, &inst.id, trash);
            if instance_dir(paths, &inst.id).is_ok() {
                let _ = std::fs::remove_dir_all(&inst.dir);
            }
            drop(lock);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests;
