//! Performance profiles for the web view: which profiles an instance can take, a plan for one,
//! and keeping the applied profile in `instance.json`. A thin layer over
//! `hengst_core::perf::apply`.
//!
//! Security notes (the web view is untrusted input):
//! - The commands take an instance id (through the core's lookup) and a `ProfileIdDto` (an
//!   enum); nothing else. The profile data are the shipped catalogue.
//! - A profile is installed only as ordinary install plans in the content plan store: the web view
//!   gets their random ids and installs each through `content_install`, the same checked way as a
//!   single mod (hashes, budgets, staging, run lock, book).
//! - `profile_record` writes the applied profile only for a profile plan of this run, after every
//!   one of its install plans ended successfully in this run; it works once.
//! - Planning and recording take the instance like any content operation (`content::claim`):
//!   refused while the app prepares or runs its game (`instanceRunning`) or another content
//!   operation runs on it (`busy`); `play` refuses while they run.

use crate::content::{blocking, claim, invalid, load_instance};
use crate::dto::error::ErrorDto;
use crate::dto::profiles::{ProfileIdDto, ProfilePlanDto, ProfilesDto};
use crate::error::error_dto;
use crate::events::{AppEvent, DataScope};
use crate::state::AppState;
use hengst_core::perf::apply::Skipped;
use hengst_core::perf::profiles::{Catalog, ProfileId};
use std::sync::Arc;

/// What `profile_plan` resolved, kept for `profile_record`.
#[derive(Clone, Debug)]
pub struct ProfilePlanEntry {
    pub instance: String,
    pub profile: ProfileId,
    pub revision: String,
    pub skipped: Vec<Skipped>,
    /// The ids of its install plans in the content plan store.
    pub plan_ids: Vec<String>,
}

pub(crate) fn catalog(state: &AppState) -> Result<Arc<Catalog>, ErrorDto> {
    state.catalog.clone().ok_or_else(|| {
        error_dto(&hengst_core::Error::ProfileData(
            "the profile data could not be read".into(),
        ))
    })
}

/// The profiles the instance can take, and the one it has.
pub async fn profiles_for(state: &AppState, instance: String) -> Result<ProfilesDto, ErrorDto> {
    let catalog = catalog(state)?;
    let inst = load_instance(state, &instance).await?;
    let current = inst.config.profile.as_deref().cloned().map(Into::into);
    let range = match inst.config.loader.as_ref().map(|l| l.kind) {
        Some(loader) => {
            let manifest = crate::commands::instances::manifest(state).await?;
            catalog
                .range_for(&manifest, &inst.config.game, loader)
                .map(|r| r.id.clone())
        }
        None => None,
    };
    let available = if range.is_some() {
        vec![
            ProfileIdDto::Vanilla,
            ProfileIdDto::Balanced,
            ProfileIdDto::MaxFps,
        ]
    } else {
        vec![ProfileIdDto::Vanilla]
    };
    Ok(ProfilesDto {
        range,
        available,
        current,
    })
}

/// Resolves `profile` for the instance and keeps its install plans in the content plan store.
pub async fn plan(
    state: &AppState,
    instance: String,
    profile: ProfileIdDto,
) -> Result<ProfilePlanDto, ErrorDto> {
    let catalog = catalog(state)?;
    load_instance(state, &instance).await?;
    let manifest = crate::commands::instances::manifest(state).await?;
    let _held = claim(state, &instance).await?;
    let svc = &state.content;
    let (modrinth, curseforge, permits) = svc.clients().await;
    let resolved = hengst_core::perf::apply::resolve(
        &state.paths,
        &instance,
        &catalog,
        &manifest,
        profile.into(),
        modrinth,
        curseforge,
    )
    .await
    .map_err(|e| error_dto(&e))?;
    drop(permits);
    let plans: Vec<_> = resolved
        .plans
        .into_iter()
        .map(|p| svc.store_plan(p))
        .collect();
    let profile_plan_id = svc.store_profile_plan(ProfilePlanEntry {
        instance: instance.clone(),
        profile: profile.into(),
        revision: catalog.revision().to_string(),
        skipped: resolved.skipped.clone(),
        plan_ids: plans.iter().map(|p| p.plan_id.clone()).collect(),
    });
    Ok(ProfilePlanDto {
        profile_plan_id,
        instance,
        profile,
        range: resolved.range,
        plans,
        skipped: resolved.skipped.into_iter().map(Into::into).collect(),
        prereleases: resolved.prereleases.into_iter().map(Into::into).collect(),
    })
}

/// Keeps the profile of a profile plan as the instance's applied profile, once every one of its
/// install plans was installed successfully in this run. The id works once.
pub async fn record(state: &AppState, profile_plan_id: String) -> Result<(), ErrorDto> {
    let svc = &state.content;
    let entry = svc
        .peek_profile_plan(&profile_plan_id)
        .ok_or_else(|| invalid("profilePlanId"))?;
    if !entry.plan_ids.iter().all(|p| svc.plan_installed(p)) {
        return Err(ErrorDto {
            detail: "the profile's plans are not all installed".to_string(),
            ..invalid("profilePlanId")
        });
    }
    let held = claim(state, &entry.instance).await?;
    // Taken once: a second record of the same id finds nothing.
    let entry = svc
        .take_profile_plan(&profile_plan_id)
        .ok_or_else(|| invalid("profilePlanId"))?;
    let paths = state.paths.clone();
    blocking(move || {
        let _held = held;
        hengst_core::perf::apply::record(
            &paths,
            &entry.instance,
            entry.profile,
            &entry.revision,
            entry.skipped,
            hengst_core::auth::unix_now(),
        )
    })
    .await?
    .map_err(|e| error_dto(&e))?;
    state.events.emit(AppEvent::DataChanged {
        scope: DataScope::Instances,
    });
    Ok(())
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
