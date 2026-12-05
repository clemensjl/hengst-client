//! The Hengst companion mod as the launcher ships it: an embedded manifest
//! (`data/companion-mod.json`) names, per supported game version and loader, the jar of one mod
//! version with its size and SHA-512, and the API mod it needs. The jar is installed like any
//! mod, through `content::install`, as `Provider::Companion` (project id `hengst`).
//!
//! Security notes:
//! - The manifest comes only from this build (`include_str!`); nothing is fetched to replace it.
//!   `from_json` exists for tests.
//! - Every address is exactly `URL_PREFIX` + `<modVersion>/<file>`, compared as a whole string:
//!   `https` only, host `github.com` with no user info, port, other case or percent-encoding,
//!   the releases of this repository only, the tag of the manifest's version, no query or
//!   fragment. `modVersion` is plain numbers and the file name is derived from it and the game,
//!   so the address has nothing left that could be spelled two ways.
//! - Every entry has a well-formed SHA-512 (128 lower-case hex digits) and a size within
//!   `MAX_FILE_BYTES`; only the game versions and loaders of `perf::bench::SUPPORTED`, each once.
//! - Errors are fixed texts and never quote the manifest.

use crate::content::book::{self, Origin};
use crate::content::{check_remote_id, safe_file_name, Provider};
use crate::download::MAX_FILE_BYTES;
use crate::instances::load;
use crate::loaders::LoaderKind;
use crate::paths::Paths;
use crate::perf::bench;
use crate::{Error, Result};
use serde::Deserialize;

/// The project id of the companion jar's book entry.
pub const PROJECT_ID: &str = "hengst";
/// The title of the companion jar's book entry.
pub const TITLE: &str = "Hengst";
/// Every jar address starts with this, followed by `<modVersion>/<file>`.
pub const URL_PREFIX: &str = "https://github.com/clemensjl/hengst-client/releases/download/mod-v";
/// The only schema this build reads.
const SCHEMA: u32 = 1;
/// Far above a manifest with three entries; anything larger is not parsed.
const MAX_MANIFEST_BYTES: usize = 64 * 1024;

const SHIPPED: &str = include_str!("../../../data/companion-mod.json");

/// A refusal with a fixed text: never anything from the data itself.
fn bad(text: &str) -> Error {
    Error::CompanionData(text.to_string())
}

/// The jar of the companion mod for one game version and loader.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Entry {
    pub game: String,
    pub loader: LoaderKind,
    /// `hengst-mod-<modVersion>+<game>.jar`.
    pub file: String,
    pub size: u64,
    /// 128 lower-case hex digits.
    pub sha512: String,
    /// `URL_PREFIX` + `<modVersion>/<file>`.
    pub url: String,
    /// The Modrinth project id of the API mod the jar needs.
    pub api: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Data {
    schema: u32,
    mod_version: String,
    entries: Vec<Entry>,
}

/// The checked manifest. Only built by `shipped` and `from_json`, which validate it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    mod_version: String,
    entries: Vec<Entry>,
}

/// A version `x.y.z` of plain numbers (no leading zeros, at most 9 digits each) as numbers.
pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.split('.').map(|p| {
        let plain = !p.is_empty()
            && p.len() <= 9
            && p.bytes().all(|b| b.is_ascii_digit())
            && (p == "0" || !p.starts_with('0'));
        plain.then(|| p.parse::<u32>().ok()).flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Whether version `a` is newer than `b`, compared by number (`0.10.0` is newer than `0.9.0`). A
/// version that does not parse is never newer.
pub fn newer(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The jar's file name for a mod version and game version.
pub fn file_name(mod_version: &str, game: &str) -> String {
    format!("hengst-mod-{mod_version}+{game}.jar")
}

/// Refuses every address other than exactly `URL_PREFIX` + `<mod_version>/<file>`.
pub fn check_url(url: &str, mod_version: &str, file: &str) -> Result<()> {
    if parse_version(mod_version).is_none() || url != format!("{URL_PREFIX}{mod_version}/{file}") {
        return Err(bad(
            "a download address is not a release of the Hengst Client repository",
        ));
    }
    Ok(())
}

impl Manifest {
    /// The manifest built into this build, parsed and checked once.
    pub fn shipped() -> Result<&'static Manifest> {
        static SHIPPED_MANIFEST: std::sync::OnceLock<std::result::Result<Manifest, String>> =
            std::sync::OnceLock::new();
        SHIPPED_MANIFEST
            .get_or_init(|| {
                Manifest::from_json(SHIPPED).map_err(|e| match e {
                    Error::CompanionData(text) => text,
                    other => other.to_string(),
                })
            })
            .as_ref()
            .map_err(|text| Error::CompanionData(text.clone()))
    }

    /// Parses and checks a manifest (see the module's security notes). Any failure is
    /// `CompanionData` with a fixed text.
    pub fn from_json(text: &str) -> Result<Manifest> {
        if text.len() > MAX_MANIFEST_BYTES {
            return Err(bad("the manifest is too large"));
        }
        // serde quotes the offending value in its messages: only a fixed text leaves.
        let data: Data =
            serde_json::from_str(text).map_err(|_| bad("not valid JSON of the expected shape"))?;
        if data.schema != SCHEMA {
            return Err(bad("unsupported schema"));
        }
        if parse_version(&data.mod_version).is_none() {
            return Err(bad("invalid mod version"));
        }
        let mut seen: Vec<(&str, LoaderKind)> = Vec::new();
        for e in &data.entries {
            let pair = (e.game.as_str(), e.loader);
            if !bench::SUPPORTED.contains(&pair) {
                return Err(bad("an entry names an unsupported game version or loader"));
            }
            if seen.contains(&pair) {
                return Err(bad("a game version and loader are listed twice"));
            }
            seen.push(pair);
            if e.file != file_name(&data.mod_version, &e.game) || safe_file_name(&e.file).is_err() {
                return Err(bad("an entry has an unexpected file name"));
            }
            check_url(&e.url, &data.mod_version, &e.file)?;
            let hash_ok = e.sha512.len() == 128
                && e.sha512
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !hash_ok {
                return Err(bad("an entry has no well-formed SHA-512"));
            }
            if e.size == 0 || e.size > MAX_FILE_BYTES as u64 {
                return Err(bad("an entry has a size out of range"));
            }
            check_remote_id(&e.api).map_err(|_| bad("an entry has an invalid API mod id"))?;
        }
        Ok(Manifest {
            mod_version: data.mod_version,
            entries: data.entries,
        })
    }

    pub fn mod_version(&self) -> &str {
        &self.mod_version
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The jar for a game version and loader, if the manifest has one.
    pub fn entry(&self, game: &str, loader: LoaderKind) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| e.game == game && e.loader == loader)
    }
}

/// The companion mod in one instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No jar for the instance's game version and loader (or no loader).
    Unsupported,
    /// A jar fits and the book records none.
    Available,
    /// The book records the jar of `version`, and it is not older than the manifest's.
    Installed { version: String, enabled: bool },
    /// The book records an older version than the manifest's.
    UpdateAvailable { from: String, to: String },
}

/// The status of the companion mod in instance `id` by `manifest`: from the instance's game
/// version and loader and its book entry (`Provider::Companion`, project `PROJECT_ID`). A jar in
/// `mods/` without that entry does not count; a book entry whose file is gone is `Available`.
pub fn status(paths: &Paths, id: &str, manifest: &Manifest) -> Result<Status> {
    let instance = load(paths, id)?;
    let Some(loader) = instance.config.loader.as_ref().map(|l| l.kind) else {
        return Ok(Status::Unsupported);
    };
    if manifest.entry(&instance.config.game, loader).is_none() {
        return Ok(Status::Unsupported);
    }
    let ours = book::list(paths, id)?.into_iter().find(|i| {
        i.origin == Origin::Platform(Provider::Companion)
            && !i.missing
            && i.entry
                .as_ref()
                .is_some_and(|e| e.same_project(Provider::Companion, PROJECT_ID))
    });
    let Some(item) = ours else {
        return Ok(Status::Available);
    };
    let version = item.entry.map(|e| e.version_id).unwrap_or_default();
    let to = manifest.mod_version();
    // A version that does not parse is replaced by the manifest's.
    if newer(to, &version) || parse_version(&version).is_none() {
        return Ok(Status::UpdateAvailable {
            from: version,
            to: to.to_string(),
        });
    }
    Ok(Status::Installed {
        version,
        enabled: item.enabled,
    })
}

#[cfg(test)]
mod tests;
