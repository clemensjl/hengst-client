//! Applying a performance profile to an instance: each slot of the profile is resolved to a mod
//! version for the instance's game version and loader, and the chosen projects become ordinary
//! install plans (`content::install::plan_many`). Installing goes through `content::install::install`
//! only: the same budgets, hash checks, staging, run lock and book as installing one mod. A profile
//! only adds; it never removes or replaces anything.
//!
//! What cannot be installed is reported, not hidden: a slot without a fitting version, one whose
//! project is installed already, one that conflicts with an installed mod, another slot or a file
//! added by hand, and a CurseForge file its author keeps on CurseForge.

use super::profiles::{Catalog, ProfileId};
use crate::content::book::{self, BookEntry, Origin};
use crate::content::install::{plan_with_installed, refuse_running, InstallPlan};
use crate::content::{ContentProvider, ContentVersion, Provider, VersionType};
use crate::instances::{load, update, Instance};
use crate::loaders::LoaderKind;
use crate::manifest::VersionManifest;
use crate::paths::Paths;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Why a slot of a profile was not installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "camelCase")]
pub enum SkipReason {
    /// No candidate has a version for the instance's game version and loader.
    NotAvailable,
    /// The chosen project does not work with `with` (an installed mod, another slot of the
    /// profile, or a file added by hand).
    Conflict { with: String },
    /// A candidate of the slot is installed already; it is left as it is.
    Installed,
    /// The only fitting file may be downloaded on CurseForge itself only.
    Blocked,
}

/// A slot that was not installed. `slot` is the key of the slot's first candidate (stable across
/// revisions), `title` the project the reason is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    pub slot: String,
    pub title: String,
    #[serde(flatten)]
    pub reason: SkipReason,
}

/// The profile last applied to an instance, as `instance.json` keeps it (`profile`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRecord {
    pub id: ProfileId,
    /// The revision of the profile data it was resolved from.
    pub revision: String,
    pub applied_at: u64,
    #[serde(default)]
    pub skipped: Vec<Skipped>,
}

/// A slot that is installed with a beta or alpha because its project has no release for the
/// instance's game version and loader. `slot` as in [`Skipped`], `title` the chosen project,
/// `version` the version's name as the platform sends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prerelease {
    pub slot: String,
    pub title: String,
    pub version: String,
    pub version_type: VersionType,
}

/// What applying a profile would do: one plan per provider (Modrinth first), in the order the
/// plans are to be installed, and the slots that are left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileResolution {
    pub plans: Vec<InstallPlan>,
    pub skipped: Vec<Skipped>,
    /// The planned slots that had to take a beta or alpha, in slot order.
    pub prereleases: Vec<Prerelease>,
    /// The id of the range the profile was taken from; `None` for Vanilla without a loader.
    pub range: Option<String>,
}

/// Resolves `profile` for instance `id`: the range of the instance's game version and loader, then
/// per slot the first candidate with a fitting Modrinth version (its newest release; a beta, then
/// an alpha, only when it has no fitting release, named in `prereleases`), else, only when a
/// `curseforge` client is given (that is, a key is set) and the candidate has a CurseForge id, the
/// first with a CurseForge file. A slot whose candidate is in the book already is `Installed`
/// without a version list request; the version the book records is looked up by id so that its
/// missing required dependencies are planned (`plan_with_installed`), the installed file itself
/// stays as it is. A chosen project that conflicts with the book, an earlier slot or an enabled
/// file added by hand is `Conflict`. Nothing is downloaded or written. Refused while the instance
/// runs. Vanilla plans nothing (with or without a loader).
pub async fn resolve<M: ContentProvider, C: ContentProvider>(
    paths: &Paths,
    id: &str,
    catalog: &Catalog,
    manifest: &VersionManifest,
    profile: ProfileId,
    modrinth: &M,
    curseforge: Option<&C>,
) -> Result<ProfileResolution> {
    refuse_running(paths, id)?;
    let instance = load(paths, id)?;
    let game = instance.config.game.clone();
    let empty = |range: Option<String>| ProfileResolution {
        plans: Vec::new(),
        skipped: Vec::new(),
        prereleases: Vec::new(),
        range,
    };
    let Some(loader) = instance.config.loader.as_ref().map(|l| l.kind) else {
        return match profile {
            ProfileId::Vanilla => Ok(empty(None)),
            _ => Err(Error::ProfileNeedsLoader),
        };
    };
    let Some(range) = catalog.range_for(manifest, &game, loader) else {
        return match profile {
            ProfileId::Vanilla => Ok(empty(None)),
            _ => Err(Error::ProfileNoRange {
                game,
                loader: loader.slug().to_string(),
            }),
        };
    };
    let slots = catalog.slots(range, profile);
    if slots.is_empty() {
        return Ok(empty(Some(range.id.clone())));
    }

    let items = book::list(paths, id)?;
    let entries: Vec<&BookEntry> = items.iter().filter_map(|i| i.entry.as_ref()).collect();
    let manual: Vec<&str> = items
        .iter()
        .filter(|i| matches!(i.origin, Origin::Manual) && i.enabled)
        .map(|i| i.file_name.as_str())
        .collect();
    let title = |key: &str| {
        catalog
            .project(key)
            .map_or_else(|| key.to_string(), |p| p.title.clone())
    };
    // The book entry of a catalogue project, on either platform.
    let in_book = |key: &str| -> Option<&BookEntry> {
        let p = catalog.project(key)?;
        entries.iter().copied().find(|e| {
            p.modrinth
                .as_deref()
                .is_some_and(|m| e.same_project(Provider::Modrinth, m))
                || p.curseforge
                    .is_some_and(|c| e.same_project(Provider::CurseForge, &c.to_string()))
        })
    };

    let mut chosen: Vec<&str> = Vec::new();
    let mut modrinth_roots: Vec<(ContentVersion, String)> = Vec::new();
    // With the catalogue key, to compare against the Modrinth plan.
    let mut curseforge_roots: Vec<(&str, ContentVersion, String)> = Vec::new();
    // Projects of installed slots, per platform, whose missing dependencies are planned.
    let mut modrinth_installed: Vec<String> = Vec::new();
    let mut curseforge_installed: Vec<String> = Vec::new();
    let mut skipped = Vec::new();
    let mut prereleases = Vec::new();
    for slot in slots {
        let Some(first) = slot.first() else { continue };
        let skip = |title: String, reason: SkipReason| Skipped {
            slot: first.clone(),
            title,
            reason,
        };
        if let Some((key, e)) = slot.iter().find_map(|k| in_book(k).map(|e| (k, e))) {
            skipped.push(skip(title(key), SkipReason::Installed));
            // Its required dependencies are still planned when missing: an install that stopped
            // midway can leave one out.
            match e.provider {
                Provider::Modrinth => modrinth_installed.push(e.project_id.clone()),
                Provider::CurseForge => curseforge_installed.push(e.project_id.clone()),
                // `in_book` matches Modrinth and CurseForge entries only.
                Provider::Pack | Provider::Companion => {}
            }
            continue;
        }
        // An earlier slot chose this project already: it is planned once, from one platform.
        if slot.iter().any(|k| chosen.contains(&k.as_str())) {
            continue;
        }
        let (key, version) = match pick(catalog, slot, &game, loader, modrinth, curseforge).await? {
            Pick::Found(key, version) => (key, version),
            Pick::Blocked(key) => {
                skipped.push(skip(title(key), SkipReason::Blocked));
                continue;
            }
            Pick::None => {
                skipped.push(skip(title(first), SkipReason::NotAvailable));
                continue;
            }
        };
        if let Some(with) = conflict(catalog, key, &chosen, &in_book, &manual, &title) {
            skipped.push(skip(title(key), SkipReason::Conflict { with }));
            continue;
        }
        chosen.push(key);
        if version.version_type != VersionType::Release {
            prereleases.push(Prerelease {
                slot: first.clone(),
                title: title(key),
                version: version.name.clone(),
                version_type: version.version_type,
            });
        }
        // `pick` asks only these two; the plan refuses a version of another provider anyway.
        if version.provider == Provider::CurseForge {
            curseforge_roots.push((key, *version, title(key)));
        } else {
            modrinth_roots.push((*version, title(key)));
        }
    }

    // A plan that adds nothing (every installed slot has its dependencies) is left out.
    let mut plans = Vec::new();
    if !modrinth_roots.is_empty() || !modrinth_installed.is_empty() {
        let plan =
            plan_with_installed(paths, id, modrinth, modrinth_roots, modrinth_installed).await?;
        // A CurseForge slot whose project the Modrinth plan brings in (as a dependency) is not
        // planned a second time from the other platform.
        curseforge_roots.retain(|(key, _, _)| {
            let on_modrinth = catalog.project(key).and_then(|p| p.modrinth.as_deref());
            !on_modrinth.is_some_and(|m| plan.files.iter().any(|f| f.version.project_id == m))
        });
        if !plan.files.is_empty() {
            plans.push(plan);
        }
    }
    if let (Some(cf), false) = (
        curseforge,
        curseforge_roots.is_empty() && curseforge_installed.is_empty(),
    ) {
        let roots = curseforge_roots
            .into_iter()
            .map(|(_, v, t)| (v, t))
            .collect();
        let plan = plan_with_installed(paths, id, cf, roots, curseforge_installed).await?;
        if !plan.files.is_empty() {
            plans.push(plan);
        }
    }
    Ok(ProfileResolution {
        plans,
        skipped,
        prereleases,
        range: Some(range.id.clone()),
    })
}

enum Pick<'a> {
    Found(&'a str, Box<ContentVersion>),
    /// Only a CurseForge file its author keeps on CurseForge fits.
    Blocked(&'a str),
    None,
}

/// The versions of a project; a project the platform does not know (404) or cannot serve for the
/// loader has none. Every other error is passed on.
async fn fitting<P: ContentProvider>(
    provider: &P,
    project: &str,
    game: &str,
    loader: LoaderKind,
) -> Result<Vec<ContentVersion>> {
    match provider.versions(project, game, loader).await {
        Err(Error::Status { status: 404, .. }) | Err(Error::NoCompatibleVersion { .. }) => {
            Ok(Vec::new())
        }
        other => other,
    }
}

/// The most stable fetchable version of a newest-first list: the newest release, else the newest
/// beta, else the newest alpha.
fn most_stable(versions: Vec<ContentVersion>) -> Option<ContentVersion> {
    versions
        .into_iter()
        .filter(|v| v.file.url.is_some())
        // `min_by_key` keeps the first (newest) of equally stable versions.
        .min_by_key(|v| v.version_type)
}

/// The first candidate of `slot` with a fitting version (`most_stable`): all candidates on
/// Modrinth first, then on CurseForge (only with a client and an id).
async fn pick<'a, M: ContentProvider, C: ContentProvider>(
    catalog: &Catalog,
    slot: &'a [String],
    game: &str,
    loader: LoaderKind,
    modrinth: &M,
    curseforge: Option<&C>,
) -> Result<Pick<'a>> {
    for key in slot {
        let Some(project) = catalog.project(key).and_then(|p| p.modrinth.as_deref()) else {
            continue;
        };
        if let Some(v) = most_stable(fitting(modrinth, project, game, loader).await?) {
            return Ok(Pick::Found(key, Box::new(v)));
        }
    }
    let Some(cf) = curseforge else {
        return Ok(Pick::None);
    };
    let mut blocked = None;
    for key in slot {
        let Some(project) = catalog.project(key).and_then(|p| p.curseforge) else {
            continue;
        };
        let versions = fitting(cf, &project.to_string(), game, loader).await?;
        // Listed, but no file may be fetched from here.
        if blocked.is_none() && !versions.is_empty() {
            blocked = Some(key.as_str());
        }
        if let Some(v) = most_stable(versions) {
            return Ok(Pick::Found(key, Box::new(v)));
        }
    }
    Ok(blocked.map_or(Pick::None, Pick::Blocked))
}

/// What the chosen project `key` conflicts with: an earlier chosen slot (its title), an installed
/// project (the book entry's title), or an enabled file added by hand (its file name).
fn conflict<'b>(
    catalog: &Catalog,
    key: &str,
    chosen: &[&str],
    in_book: &impl Fn(&str) -> Option<&'b BookEntry>,
    manual: &[&str],
    title: &impl Fn(&str) -> String,
) -> Option<String> {
    let partners = catalog.conflicts().iter().filter_map(|[a, b]| {
        if a == key {
            Some(b.as_str())
        } else if b == key {
            Some(a.as_str())
        } else {
            None
        }
    });
    for other in partners {
        if chosen.contains(&other) {
            return Some(title(other));
        }
        if let Some(e) = in_book(other) {
            return Some(e.title.clone());
        }
    }
    catalog
        .manual_conflicts()
        .iter()
        .filter(|m| m.project == key)
        .find_map(|m| {
            manual
                .iter()
                .find(|f| {
                    f.to_lowercase()
                        .starts_with(&m.file_name_prefix.to_lowercase())
                })
                .map(|f| f.to_string())
        })
}

/// Keeps `profile` (resolved from data `revision`, with the slots that were left out) as the
/// instance's applied profile in `instance.json`. Other fields stay as they are. Refused while the
/// instance runs.
pub fn record(
    paths: &Paths,
    id: &str,
    profile: ProfileId,
    revision: &str,
    skipped: Vec<Skipped>,
    now: u64,
) -> Result<Instance> {
    refuse_running(paths, id)?;
    update(paths, id, |c| {
        c.profile = Some(Box::new(ProfileRecord {
            id: profile,
            revision: revision.to_string(),
            applied_at: now,
            skipped,
        }));
    })
}

#[cfg(test)]
mod tests;
