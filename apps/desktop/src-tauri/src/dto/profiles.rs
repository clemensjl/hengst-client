use crate::dto::content::InstallPlanDto;
use hengst_core::content::VersionType;
use hengst_core::perf::apply::{Prerelease, ProfileRecord, SkipReason, Skipped};
use hengst_core::perf::profiles::ProfileId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A performance profile. "Vanilla" is always the empty profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProfileIdDto {
    Vanilla,
    Balanced,
    MaxFps,
}

impl From<ProfileIdDto> for ProfileId {
    fn from(p: ProfileIdDto) -> ProfileId {
        match p {
            ProfileIdDto::Vanilla => ProfileId::Vanilla,
            ProfileIdDto::Balanced => ProfileId::Balanced,
            ProfileIdDto::MaxFps => ProfileId::MaxFps,
        }
    }
}

impl From<ProfileId> for ProfileIdDto {
    fn from(p: ProfileId) -> ProfileIdDto {
        match p {
            ProfileId::Vanilla => ProfileIdDto::Vanilla,
            ProfileId::Balanced => ProfileIdDto::Balanced,
            ProfileId::MaxFps => ProfileIdDto::MaxFps,
        }
    }
}

/// Why a slot of a profile was not installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SkipReasonDto {
    /// No candidate has a version for the instance's game version and loader.
    NotAvailable,
    /// The chosen project does not work with `with` (an installed mod's title, another slot's
    /// title, or the name of a file added by hand).
    Conflict { with: String },
    /// A candidate of the slot is installed already and stays as it is.
    Installed,
    /// The only fitting file may be downloaded on CurseForge itself only.
    Blocked,
}

/// A slot that was left out ("slot skipped" note). `slot` is a stable key, `title` the project
/// the reason is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkippedSlotDto {
    pub slot: String,
    pub title: String,
    pub reason: SkipReasonDto,
}

impl From<Skipped> for SkippedSlotDto {
    fn from(s: Skipped) -> SkippedSlotDto {
        SkippedSlotDto {
            slot: s.slot,
            title: s.title,
            reason: match s.reason {
                SkipReason::NotAvailable => SkipReasonDto::NotAvailable,
                SkipReason::Conflict { with } => SkipReasonDto::Conflict { with },
                SkipReason::Installed => SkipReasonDto::Installed,
                SkipReason::Blocked => SkipReasonDto::Blocked,
            },
        }
    }
}

/// How stable a planned version is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum VersionTypeDto {
    Release,
    Beta,
    Alpha,
}

/// A slot planned with a beta or alpha because its project has no release for the instance
/// ("pre-release version used" note). `version` is the version's name as the platform sends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrereleaseDto {
    pub slot: String,
    pub title: String,
    pub version: String,
    pub version_type: VersionTypeDto,
}

impl From<Prerelease> for PrereleaseDto {
    fn from(p: Prerelease) -> PrereleaseDto {
        PrereleaseDto {
            slot: p.slot,
            title: p.title,
            version: p.version,
            version_type: match p.version_type {
                VersionType::Release => VersionTypeDto::Release,
                VersionType::Beta => VersionTypeDto::Beta,
                VersionType::Alpha => VersionTypeDto::Alpha,
            },
        }
    }
}

/// The profile last applied to an instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRecordDto {
    pub id: ProfileIdDto,
    /// The revision of the profile data it was resolved from.
    pub revision: String,
    /// Unix seconds.
    #[ts(type = "number")]
    pub applied_at: u64,
    pub skipped: Vec<SkippedSlotDto>,
}

impl From<ProfileRecord> for ProfileRecordDto {
    fn from(r: ProfileRecord) -> ProfileRecordDto {
        ProfileRecordDto {
            id: r.id.into(),
            revision: r.revision,
            applied_at: r.applied_at,
            skipped: r.skipped.into_iter().map(Into::into).collect(),
        }
    }
}

/// The answer of `profiles_for`: which profiles the instance can take and which it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesDto {
    /// The range of game versions the profiles come from; `None` without a loader or when no
    /// range covers the game version and loader (then only Vanilla is available).
    pub range: Option<String>,
    /// Always starts with `vanilla`.
    pub available: Vec<ProfileIdDto>,
    pub current: Option<ProfileRecordDto>,
}

/// The answer of `profile_plan`. Install each plan in order with `content_install` (its
/// `planId`), then call `profile_record` with `profilePlanId`. Nothing is installed or written
/// yet; an empty `plans` (Vanilla, or nothing left to add) needs only `profile_record`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePlanDto {
    /// Random, works once, for this app run only.
    pub profile_plan_id: String,
    pub instance: String,
    pub profile: ProfileIdDto,
    pub range: Option<String>,
    /// One install plan per platform, Modrinth first.
    pub plans: Vec<InstallPlanDto>,
    pub skipped: Vec<SkippedSlotDto>,
    pub prereleases: Vec<PrereleaseDto>,
}
