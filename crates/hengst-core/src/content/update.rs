//! Checking the mods of an instance for updates and applying them all at once.
//!
//! Security notes:
//! - Only files in the book are ever candidates or replaced; a file added by hand is never
//!   touched (`ContentNotFound` for a candidate naming one).
//! - Applying goes through `install::plan_install` and `install::install`: the new file passes
//!   `safe_file_name`, is downloaded into staging and verified against its hash before it is
//!   moved into `mods/`, and only then does the old file go to the `trash` callback (never deleted
//!   directly).
//! - A CurseForge update whose file may not be distributed (no URL) is not offered by `check`, and
//!   `apply` refuses it before any download (`DistributionBlocked`).
//! - Nothing changes while the game of the instance runs (`InstanceRunning`, checked first and
//!   again by `install` right before files move).
//! - The companion jar is offered from the launcher's embedded manifest (`companion`) and applied
//!   through `companion::plan` and `companion::install`, never looked up on a platform.

use super::book::{self, BookEntry};
use super::curseforge::CurseForge;
use super::install::{install, plan_install, refuse_running};
use super::modrinth::Modrinth;
use super::{ContentVersion, Provider};
use crate::instances::{instance_dir, load};
use crate::paths::Paths;
use crate::process::CancelFlag;
use crate::progress::ProgressSink;
use crate::{Error, Result};
use std::path::Path;

/// A book entry with a newer version available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCandidate {
    /// The file in the book (enabled name).
    pub file_name: String,
    /// The version id in the book (empty for a pack file without a platform project).
    pub from_version: String,
    pub to: ContentVersion,
}

/// What `apply` did with one candidate.
#[derive(Debug)]
pub struct UpdateResult {
    pub file_name: String,
    /// The book entries written (the new version and new dependencies), or why it failed.
    pub outcome: Result<Vec<BookEntry>>,
}

/// Whether `to` is another file than the one the entry records (by version id and hash).
fn differs(entry: &BookEntry, to: &ContentVersion) -> bool {
    let same_hash = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
    to.id != entry.version_id
        && !same_hash(&entry.sha512, &to.file.sha512)
        && !same_hash(&entry.sha1, &to.file.sha1)
}

/// A UTC RFC 3339 time (`2026-01-01T00:00:00Z`, with or without fractional seconds) as a key that
/// orders like the time: the seconds part and the fraction padded to nine digits. `None` for
/// anything else (another offset, another shape): such a date decides nothing.
fn time_key(s: &str) -> Option<(&str, String)> {
    let s = s.strip_suffix('Z')?;
    let (secs, frac) = s.split_once('.').unwrap_or((s, ""));
    let shape = secs.len() == 19
        && secs.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            _ => b.is_ascii_digit(),
        });
    let frac_ok = frac.len() <= 9 && frac.bytes().all(|b| b.is_ascii_digit());
    (shape && frac_ok).then(|| (secs, format!("{frac:0<9}")))
}

/// `to` may replace the entry's file: published later than it, judged by the provider's dates.
/// An entry without a date (written before dates were kept) or a date that does not parse keeps
/// the behaviour from before: any other file is an update.
fn newer(entry: &BookEntry, to: &ContentVersion) -> bool {
    match (
        entry.published.as_deref().and_then(time_key),
        time_key(&to.published),
    ) {
        (Some(have), Some(offered)) => offered > have,
        _ => true,
    }
}

/// The updates for the files in the book of instance `id` (never for files added by hand).
/// Every entry with a SHA-512 that is not from CurseForge (Modrinth files and pack files) is
/// looked up in one Modrinth request by its hash; each CurseForge entry by its project, only when
/// CurseForge is available. A CurseForge file that may not be distributed is not offered. Sorted
/// by file name.
pub async fn check(
    paths: &Paths,
    id: &str,
    modrinth: &Modrinth,
    curseforge: &CurseForge,
) -> Result<Vec<UpdateCandidate>> {
    let instance = load(paths, id)?;
    let loader = instance
        .config
        .loader
        .as_ref()
        .ok_or(Error::ContentNeedsLoader)?
        .kind;
    let game = instance.config.game.clone();
    let book = book::read(&instance.dir, id)?;
    let candidate = |e: &BookEntry, to: ContentVersion| UpdateCandidate {
        file_name: e.file_name.clone(),
        from_version: e.version_id.clone(),
        to,
    };
    let mut out = Vec::new();

    let hashed: Vec<&BookEntry> = book
        .entries
        .iter()
        // The companion jar is never looked up on a platform (its updates come with the
        // launcher's manifest).
        .filter(|e| matches!(e.provider, Provider::Modrinth | Provider::Pack) && e.sha512.is_some())
        .collect();
    let mut hashes: Vec<String> = hashed.iter().filter_map(|e| e.sha512.clone()).collect();
    hashes.sort();
    hashes.dedup();
    let found = modrinth
        .version_files_update(&hashes, &game, loader)
        .await?;
    for e in hashed {
        let Some(to) = e.sha512.as_ref().and_then(|h| found.get(h)) else {
            continue;
        };
        // A Modrinth entry only updates within its project; a pack file takes the project its
        // hash belongs to.
        let fits = e.provider == Provider::Pack || e.same_project(to.provider, &to.project_id);
        if fits && differs(e, to) && newer(e, to) {
            out.push(candidate(e, to.clone()));
        }
    }

    if curseforge.is_available() {
        for e in book
            .entries
            .iter()
            .filter(|e| e.provider == Provider::CurseForge)
        {
            let Some(to) = curseforge.latest_for(&e.project_id, &game, loader).await? else {
                continue;
            };
            // Blocked distribution (no URL): skipped, never offered for download.
            if to.file.url.is_some() && differs(e, &to) && newer(e, &to) {
                out.push(candidate(e, to));
            }
        }
    }
    // The companion jar: from the manifest built into this launcher, no request.
    out.extend(crate::companion::update_candidates(
        paths,
        id,
        crate::companion::Manifest::shipped()?,
    )?);
    out.sort_by_key(|c| c.file_name.to_lowercase());
    Ok(out)
}

/// Applies `candidates` one after the other (all at once for the user, one call): for each, the
/// new version is planned with its required dependencies (`plan_install`) and installed
/// (`install`: download and verify first, then the new file into `mods/`, the old one to `trash`,
/// the book written). A failing candidate does not stop the others; the result names, per
/// candidate, what was written or why not. The whole call fails only when the game of the
/// instance runs. After `cancel`, the remaining candidates end with `Cancelled`.
#[allow(clippy::too_many_arguments)]
pub async fn apply(
    paths: &Paths,
    id: &str,
    candidates: &[UpdateCandidate],
    modrinth: &Modrinth,
    curseforge: &CurseForge,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Vec<UpdateResult>> {
    instance_dir(paths, id)?;
    refuse_running(paths, id)?;
    let mut results = Vec::with_capacity(candidates.len());
    for c in candidates {
        let outcome = if cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            apply_one(
                paths,
                id,
                c,
                modrinth,
                curseforge,
                client,
                trash,
                progress.clone(),
                cancel,
                now,
            )
            .await
        };
        results.push(UpdateResult {
            file_name: c.file_name.clone(),
            outcome,
        });
    }
    Ok(results)
}

#[allow(clippy::too_many_arguments)]
async fn apply_one(
    paths: &Paths,
    id: &str,
    c: &UpdateCandidate,
    modrinth: &Modrinth,
    curseforge: &CurseForge,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Vec<BookEntry>> {
    let dir = instance_dir(paths, id)?;
    let book = book::read(&dir, id)?;
    // Only a file the book records: a file added by hand is never replaced.
    let entry = book
        .find(&c.file_name)
        .cloned()
        .ok_or_else(|| Error::ContentNotFound {
            file: c.file_name.clone(),
        })?;
    let to = &c.to;
    let adopt = entry.provider == Provider::Pack && to.provider == Provider::Modrinth;
    if !adopt && !entry.same_project(to.provider, &to.project_id) {
        return Err(Error::UnsafePath(to.id.clone()));
    }
    let plan = match to.provider {
        Provider::Modrinth => plan_install(paths, id, modrinth, to.clone(), &entry.title).await?,
        Provider::CurseForge => {
            plan_install(paths, id, curseforge, to.clone(), &entry.title).await?
        }
        Provider::Companion => {
            // Planned from the shipped manifest, never from the candidate's own address or hash.
            let manifest = crate::companion::Manifest::shipped()?;
            if to.id != manifest.mod_version() {
                return Err(Error::UnsafePath(to.id.clone()));
            }
            let plan = crate::companion::plan(paths, id, manifest, modrinth).await?;
            return crate::companion::install(paths, &plan, client, trash, progress, cancel, now)
                .await;
        }
        Provider::Pack => return Err(Error::UnsafePath(to.id.clone())),
    };
    if adopt {
        // The pack file becomes an entry of the project its hash belongs to, so `install` takes
        // it for the older version and moves it to the trash once the new file is in place.
        adopt_pack_entry(paths, id, &entry.file_name, to)?;
    }
    install(paths, &plan, client, trash, progress, cancel, now).await
}

fn adopt_pack_entry(paths: &Paths, id: &str, file_name: &str, to: &ContentVersion) -> Result<()> {
    let dir = instance_dir(paths, id)?;
    let _lock = book::lock(paths, id)?;
    let mut book = book::read(&dir, id)?;
    book.ensure_writable(id)?;
    if let Some(e) = book
        .entries
        .iter_mut()
        .find(|e| e.names(file_name) && e.provider == Provider::Pack)
    {
        e.provider = to.provider;
        e.project_id = to.project_id.clone();
        book::write(&dir, id, &book)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
