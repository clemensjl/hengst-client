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

use crate::content::book::{self, BookEntry, InstalledItem, Origin};
use crate::content::install::{self, plan_many, InstallPlan, PlannedFile};
use crate::content::modrinth::Modrinth;
use crate::content::update::UpdateCandidate;
use crate::content::{
    check_remote_id, safe_file_name, ContentProvider, ContentVersion, Provider, RemoteFile,
    VersionType,
};
use crate::download::MAX_FILE_BYTES;
use crate::instances::load;
use crate::loaders::LoaderKind;
use crate::paths::Paths;
use crate::perf::bench;
use crate::process::CancelFlag;
use crate::progress::ProgressSink;
use crate::{Error, Result};
use serde::Deserialize;
use std::path::Path;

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

/// What installing the companion mod adds: the API mod (unless it is there) and the jar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompanionPlan {
    pub api: Option<InstallPlan>,
    pub jar: InstallPlan,
}

/// The companion item of an instance's list: the book entry `Provider::Companion`, `PROJECT_ID`.
fn companion_item(paths: &Paths, id: &str) -> Result<Option<InstalledItem>> {
    Ok(book::list(paths, id)?.into_iter().find(|i| {
        i.entry
            .as_ref()
            .is_some_and(|e| e.same_project(Provider::Companion, PROJECT_ID))
    }))
}

/// Refuses a `hengst-mod-*` file in `mods/` (also switched off, any case) that is not the book's
/// companion entry: two companion mods must never load together.
pub(crate) fn refuse_manual_copy(paths: &Paths, id: &str) -> Result<()> {
    for i in book::list(paths, id)? {
        let ours = i
            .entry
            .as_ref()
            .is_some_and(|e| e.same_project(Provider::Companion, PROJECT_ID));
        if !ours && !i.missing && i.file_name.to_lowercase().starts_with("hengst-mod-") {
            return Err(Error::CompanionManualCopy { file: i.file_name });
        }
    }
    Ok(())
}

/// The jar of `entry` as a version to install, downloaded from `prefix` + `<modVersion>/<file>`.
fn jar_version(manifest: &Manifest, entry: &Entry, prefix: &str) -> ContentVersion {
    let v = manifest.mod_version();
    ContentVersion {
        provider: Provider::Companion,
        project_id: PROJECT_ID.into(),
        id: v.into(),
        name: format!("{TITLE} {v}"),
        file: RemoteFile {
            url: Some(format!("{prefix}{v}/{}", entry.file)),
            file_name: entry.file.clone(),
            size: entry.size,
            sha1: None,
            sha512: Some(entry.sha512.clone()),
        },
        dependencies: Vec::new(),
        published: String::new(),
        version_type: VersionType::Release,
    }
}

/// The manifest's entry for instance `id`, its address and file name checked once more.
fn checked_entry<'m>(
    manifest: &'m Manifest,
    game: &str,
    loader: Option<LoaderKind>,
) -> Result<&'m Entry> {
    let entry = loader
        .and_then(|l| manifest.entry(game, l))
        .ok_or_else(|| Error::CompanionUnsupported {
            game: game.to_string(),
            loader: loader.map_or("no loader".to_string(), |l| l.to_string()),
        })?;
    // Defence in depth: a manifest built in a test that slipped through is still refused here.
    if entry.file != file_name(manifest.mod_version(), game) || safe_file_name(&entry.file).is_err()
    {
        return Err(bad("an entry has an unexpected file name"));
    }
    check_url(&entry.url, manifest.mod_version(), &entry.file)?;
    Ok(entry)
}

/// Plans the companion mod for instance `id` by `manifest`: the API mod through `plan_many`
/// (skipped when the book records its project or a file of its name is in `mods/`) and the jar
/// as one file of `Provider::Companion`. Refused for an unsupported instance
/// (`CompanionUnsupported`) and while another `hengst-mod-*` file lies in `mods/`
/// (`CompanionManualCopy`).
pub async fn plan(
    paths: &Paths,
    id: &str,
    manifest: &Manifest,
    modrinth: &Modrinth,
) -> Result<CompanionPlan> {
    plan_from(paths, id, manifest, modrinth, URL_PREFIX).await
}

/// `plan` downloading from `prefix` instead of `URL_PREFIX`: only tests pass another (their mock),
/// the manifest's addresses are checked against `URL_PREFIX` all the same.
pub(crate) async fn plan_from(
    paths: &Paths,
    id: &str,
    manifest: &Manifest,
    modrinth: &Modrinth,
    prefix: &str,
) -> Result<CompanionPlan> {
    let instance = load(paths, id)?;
    let game = instance.config.game.clone();
    let loader = instance.config.loader.as_ref().map(|l| l.kind);
    let entry = checked_entry(manifest, &game, loader)?;
    let loader = loader.expect("checked_entry found an entry for the loader");
    refuse_manual_copy(paths, id)?;
    let book = book::read(&instance.dir, id)?;
    let api = if book
        .entries
        .iter()
        .any(|e| e.same_project(Provider::Modrinth, &entry.api))
    {
        None
    } else {
        let versions = modrinth.versions(&entry.api, &game, loader).await?;
        let v = versions
            .iter()
            .find(|v| v.version_type == VersionType::Release)
            .or(versions.first())
            .cloned()
            .ok_or_else(|| Error::NoCompatibleVersion {
                project: entry.api.clone(),
            })?;
        let name = safe_file_name(&v.file.file_name)?;
        let mods = book::mods_dir(&instance.dir)?;
        let present = book.find(&name).is_some()
            || mods.is_some_and(|m| {
                book::taken(&m.join(&name)) || book::taken(&m.join(book::disabled_name(&name)))
            });
        if present {
            None
        } else {
            let title = v.name.clone();
            Some(plan_many(paths, id, modrinth, vec![(v, title)]).await?)
        }
    };
    let jar = InstallPlan {
        instance: id.to_string(),
        files: vec![PlannedFile {
            version: jar_version(manifest, entry, prefix),
            title: TITLE.into(),
            explicit: true,
            requires: Vec::new(),
        }],
    };
    Ok(CompanionPlan { api, jar })
}

/// Installs `plan` through `content::install`: the API mod first, then the jar (staging, hash
/// check in memory, run lock, an older companion jar to `trash`). The jar must be exactly the
/// entry of the manifest built into this build for the instance (address, file name, size,
/// SHA-512), whoever made the plan. Under the content lock the jar step looks again for a
/// `hengst-mod-*` file added by hand, and a companion jar that was switched off is placed
/// switched off (the user's choice is kept).
#[allow(clippy::too_many_arguments)]
pub async fn install(
    paths: &Paths,
    plan: &CompanionPlan,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Vec<BookEntry>> {
    install_from(
        paths,
        plan,
        Manifest::shipped()?,
        client,
        trash,
        progress,
        cancel,
        now,
        URL_PREFIX,
    )
    .await
}

/// `install` against `manifest`, for jars downloaded from `prefix` (tests: their mock).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn install_from(
    paths: &Paths,
    plan: &CompanionPlan,
    manifest: &Manifest,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
    prefix: &str,
) -> Result<Vec<BookEntry>> {
    let id = plan.jar.instance.as_str();
    let instance = load(paths, id)?;
    let entry = checked_entry(
        manifest,
        &instance.config.game,
        instance.config.loader.as_ref().map(|l| l.kind),
    )?;
    let version = manifest.mod_version();
    // The plan's fields are public: the jar part must be the manifest's entry field by field,
    // the API part plain Modrinth files of the same instance.
    let jar_ok = plan.jar.files.len() == 1
        && plan.jar.files.iter().all(|f| {
            let v = &f.version;
            v.provider == Provider::Companion
                && v.project_id == PROJECT_ID
                && v.id == version
                && v.file.file_name == entry.file
                && v.file.url.as_deref()
                    == Some(format!("{prefix}{version}/{}", entry.file).as_str())
                && v.file.size == entry.size
                && v.file.sha512.as_deref() == Some(entry.sha512.as_str())
                && v.file.sha1.is_none()
        });
    let api_ok = plan.api.as_ref().is_none_or(|a| {
        a.instance == id
            && a.files
                .iter()
                .all(|f| f.version.provider == Provider::Modrinth)
    });
    if !jar_ok || !api_ok {
        return Err(bad("the install plan is not a plan of the Hengst mod"));
    }
    let mut added = Vec::new();
    if let Some(api) = &plan.api {
        added.extend(
            install::install(paths, api, client, trash, progress.clone(), cancel, now).await?,
        );
    }
    added.extend(
        install::install_companion_jar(paths, &plan.jar, client, trash, progress, cancel, now)
            .await?,
    );
    Ok(added)
}

/// The test seam of the desktop app's tests and its `e2e` build: `plan` and `install` by
/// `manifest` (from `Manifest::from_json`, so checked like the shipped one) with the jar
/// downloaded from `prefix` (the mock). No shipped binary turns the feature on.
#[cfg(feature = "e2e")]
pub mod e2e {
    use super::*;

    pub async fn plan(
        paths: &Paths,
        id: &str,
        manifest: &Manifest,
        modrinth: &Modrinth,
        prefix: &str,
    ) -> Result<CompanionPlan> {
        plan_from(paths, id, manifest, modrinth, prefix).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn install(
        paths: &Paths,
        plan: &CompanionPlan,
        manifest: &Manifest,
        client: &reqwest::Client,
        trash: &(dyn Fn(&Path) -> Result<()> + Sync),
        progress: ProgressSink,
        cancel: &CancelFlag,
        now: u64,
        prefix: &str,
    ) -> Result<Vec<BookEntry>> {
        install_from(
            paths, plan, manifest, client, trash, progress, cancel, now, prefix,
        )
        .await
    }
}

/// Removes the companion jar of instance `id` through `content::install::remove` (to `trash`,
/// the Recycle Bin in the app) and drops its book entry. The API mod stays. Without a companion
/// entry: `ContentNotFound`.
pub fn remove(paths: &Paths, id: &str, trash: &(dyn Fn(&Path) -> Result<()> + Sync)) -> Result<()> {
    let item = companion_item(paths, id)?.ok_or_else(|| Error::ContentNotFound {
        file: file_name("*", "*"),
    })?;
    install::remove(paths, id, &[item.file_name], trash)?;
    Ok(())
}

/// The update `update::check` offers for the companion jar: one candidate when the book records
/// an older version than `manifest`'s. No network.
pub fn update_candidates(
    paths: &Paths,
    id: &str,
    manifest: &Manifest,
) -> Result<Vec<UpdateCandidate>> {
    let Status::UpdateAvailable { from, .. } = status(paths, id, manifest)? else {
        return Ok(Vec::new());
    };
    let instance = load(paths, id)?;
    let entry = checked_entry(
        manifest,
        &instance.config.game,
        instance.config.loader.as_ref().map(|l| l.kind),
    )?;
    let Some(item) = companion_item(paths, id)? else {
        return Ok(Vec::new());
    };
    Ok(vec![UpdateCandidate {
        file_name: item.file_name,
        from_version: from,
        to: jar_version(manifest, entry, URL_PREFIX),
    }])
}

#[cfg(test)]
mod tests;
