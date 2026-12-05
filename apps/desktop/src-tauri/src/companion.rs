//! The Hengst mod for the web view: what this build offers, its state in an instance, and a plan
//! to add it. A thin layer over `hengst_core::companion`.
//!
//! Security notes (the web view is untrusted input):
//! - The commands take an instance id (through the core's lookup) and nothing else. The jar's
//!   address, size and SHA-512 come only from the manifest built into the core
//!   (`Manifest::shipped`); the web view never sends a path, URL, file name or hash, and never a
//!   plan or a part of one.
//! - `companion_plan` keeps its plans in the content plan store (random ids, once, for 15
//!   minutes, this app run only) and returns only their ids and what they would add. They are
//!   installed through `content_install`, which runs a jar plan through `companion::install`:
//!   the plan's jar must equal the built-in manifest's entry for the instance field by field, a
//!   `hengst-mod-*` file added by hand is refused under the content lock, and a jar that was
//!   switched off stays off.
//! - Planning takes the instance like any content operation (`content::claim`): refused while the
//!   app prepares or runs its game (`instanceRunning`) or another content operation runs on it
//!   (`busy`); `play` refuses while it runs.
//! - Only this crate's tests and the `e2e` build (debug only, `compile_error` in release) can
//!   set another manifest and download prefix (`CompanionSource::test`): the `e2e` build reads it
//!   from `<root>/e2e-companion.json` and downloads from the mock. A normal build never reads a
//!   manifest from a file.

use crate::content::{blocking, claim, load_instance};
use crate::dto::companion::{
    CompanionOfferDto, CompanionPairDto, CompanionPlanDto, CompanionStatusDto,
};
use crate::dto::error::ErrorDto;
use crate::error::error_dto;
use crate::state::AppState;
use hengst_core::companion::{self, CompanionPlan, Manifest};
use hengst_core::content::book::BookEntry;
use hengst_core::content::install::{self as core_install, InstallPlan};
use hengst_core::content::Provider;
use hengst_core::download::http_client;
use hengst_core::paths::Paths;
use hengst_core::process::CancelFlag;
use hengst_core::progress::ProgressSink;
use std::path::Path;
#[cfg(any(test, feature = "e2e"))]
use std::sync::Arc;

/// Where the Hengst mod comes from: the manifest built into the core and its GitHub releases.
/// This crate's tests and the `e2e` build may put a test manifest and the mock's download prefix
/// in `test`; other builds have no such field.
#[derive(Clone, Default)]
pub struct CompanionSource {
    #[cfg(any(test, feature = "e2e"))]
    pub test: Option<(Arc<Manifest>, String)>,
}

impl CompanionSource {
    pub fn manifest(&self) -> hengst_core::Result<&Manifest> {
        #[cfg(any(test, feature = "e2e"))]
        if let Some((m, _)) = &self.test {
            return Ok(m);
        }
        Manifest::shipped()
    }
}

/// The pairs this build has a jar for; none until the mod's first release is built in.
pub fn offer(state: &AppState) -> Result<CompanionOfferDto, ErrorDto> {
    let m = state.companion.manifest().map_err(|e| error_dto(&e))?;
    Ok(CompanionOfferDto {
        version: m.mod_version().to_string(),
        pairs: m
            .entries()
            .iter()
            .map(|e| CompanionPairDto {
                game: e.game.clone(),
                loader: e.loader.into(),
            })
            .collect(),
    })
}

/// The Hengst mod in the instance. Reads the instance and its book; no network.
pub async fn status(state: &AppState, instance: String) -> Result<CompanionStatusDto, ErrorDto> {
    load_instance(state, &instance).await?;
    let manifest = state
        .companion
        .manifest()
        .map_err(|e| error_dto(&e))?
        .clone();
    let paths = state.paths.clone();
    blocking(move || companion::status(&paths, &instance, &manifest))
        .await?
        .map(Into::into)
        .map_err(|e| error_dto(&e))
}

/// Plans adding the Hengst mod to the instance and keeps the plans in the content plan store.
pub async fn plan(state: &AppState, instance: String) -> Result<CompanionPlanDto, ErrorDto> {
    load_instance(state, &instance).await?;
    let _held = claim(state, &instance).await?;
    let svc = &state.content;
    let (modrinth, _, permits) = svc.clients().await;
    let manifest = state.companion.manifest().map_err(|e| error_dto(&e))?;
    #[cfg(any(test, feature = "e2e"))]
    let planned = match &state.companion.test {
        Some((m, prefix)) => {
            companion::e2e::plan(&state.paths, &instance, m, modrinth, prefix).await
        }
        None => companion::plan(&state.paths, &instance, manifest, modrinth).await,
    };
    #[cfg(not(any(test, feature = "e2e")))]
    let planned = companion::plan(&state.paths, &instance, manifest, modrinth).await;
    let CompanionPlan { api, jar } = planned.map_err(|e| error_dto(&e))?;
    drop(permits);
    let plans: Vec<_> = api
        .into_iter()
        .chain(std::iter::once(jar))
        .map(|p| svc.store_plan(p))
        .collect();
    Ok(CompanionPlanDto {
        instance,
        total_bytes: plans.iter().map(|p| p.total_bytes).sum(),
        plans,
    })
}

/// A plan holds the Hengst mod's jar (only `plan` above makes such plans).
pub(crate) fn is_jar_plan(plan: &InstallPlan) -> bool {
    plan.files
        .iter()
        .any(|f| f.version.provider == Provider::Companion)
}

/// Installs a plan of the content plan store: a jar plan through `companion::install` (checked
/// against the manifest of `source`), any other through `content::install`.
pub(crate) async fn install(
    source: &CompanionSource,
    paths: &Paths,
    plan: &InstallPlan,
    trash: &(dyn Fn(&Path) -> hengst_core::Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> hengst_core::Result<Vec<BookEntry>> {
    let client = &http_client();
    if !is_jar_plan(plan) {
        return core_install::install(paths, plan, client, trash, progress, cancel, now).await;
    }
    let plan = CompanionPlan {
        api: None,
        jar: plan.clone(),
    };
    #[cfg(any(test, feature = "e2e"))]
    if let Some((m, prefix)) = &source.test {
        return companion::e2e::install(
            paths, &plan, m, client, trash, progress, cancel, now, prefix,
        )
        .await;
    }
    let _ = source;
    companion::install(paths, &plan, client, trash, progress, cancel, now).await
}

#[cfg(test)]
#[path = "companion_tests.rs"]
mod tests;
