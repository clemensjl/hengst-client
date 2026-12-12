//! What the web view sees of mods: search hits, versions, install plans, the installed list and
//! update candidates. No URL of a file, no hash, no local path and never the CurseForge key: the
//! web view names things by ids the backend handed out before.

use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use crate::dto::play::NoticeKeyDto;
use hengst_core::content::Provider;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// A mod platform. `pack` (a file a `.mrpack` brought in from another host than Modrinth) and
/// `companion` (the Hengst mod from the launcher's own manifest) only appear in the installed
/// list; a search or install with them is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProviderDto {
    Modrinth,
    CurseForge,
    Pack,
    Companion,
}

impl From<Provider> for ProviderDto {
    fn from(p: Provider) -> ProviderDto {
        match p {
            Provider::Modrinth => ProviderDto::Modrinth,
            Provider::CurseForge => ProviderDto::CurseForge,
            Provider::Pack => ProviderDto::Pack,
            Provider::Companion => ProviderDto::Companion,
        }
    }
}

impl From<ProviderDto> for Provider {
    fn from(p: ProviderDto) -> Provider {
        match p {
            ProviderDto::Modrinth => Provider::Modrinth,
            ProviderDto::CurseForge => Provider::CurseForge,
            ProviderDto::Pack => Provider::Pack,
            ProviderDto::Companion => Provider::Companion,
        }
    }
}

/// A search as the web view sends it. Game version and loader are not in here: they come from
/// the instance, in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContentQueryDto {
    /// At most 200 characters.
    pub text: String,
    /// The `id` of an entry of `content_categories`.
    pub category: Option<String>,
    /// At most 10,000.
    pub offset: u32,
    /// 1 to 50.
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHitDto {
    pub provider: ProviderDto,
    /// The argument of `content_versions`.
    pub id: String,
    /// For the project page (`UrlTarget::projectPage`).
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    #[ts(type = "number")]
    pub downloads: u64,
    pub categories: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SearchPageDto {
    pub hits: Vec<ProjectHitDto>,
    #[ts(type = "number")]
    pub total: u64,
    pub offset: u32,
}

/// The answer of `content_search` for one provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SearchResultDto {
    Results {
        page: SearchPageDto,
    },
    /// This build has no access to the provider (CurseForge without an API key): a notice, not
    /// an error.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CategoryDto {
    /// What `ContentQueryDto::category` takes.
    pub id: String,
    pub name: String,
}

/// One version of a project that fits the instance. The file's address and hashes stay in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContentVersionDto {
    pub provider: ProviderDto,
    pub project_id: String,
    /// The argument of `content_plan_install`; only ids this list handed out are accepted.
    pub id: String,
    pub name: String,
    pub file_name: String,
    #[ts(type = "number")]
    pub size: u64,
    pub published: String,
    /// The platform does not let launchers fetch the file: "only on CurseForge".
    pub blocked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFileDto {
    pub provider: ProviderDto,
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    pub version_name: String,
    pub file_name: String,
    #[ts(type = "number")]
    pub size: u64,
    /// The chosen project, not a dependency.
    pub explicit: bool,
    /// Project ids this file requires.
    pub requires: Vec<String>,
}

/// What an install would do, for the user to confirm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlanDto {
    /// The argument of `content_install`: random, valid for this app run only, once, and for
    /// 15 minutes.
    pub plan_id: String,
    pub instance: String,
    pub files: Vec<PlannedFileDto>,
    #[ts(type = "number")]
    pub total_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum OriginDto {
    /// Installed by the launcher (or a modpack); `provider` names from where.
    Platform,
    /// In `mods/`, not in the launcher's book: added by hand.
    Manual,
}

/// A row of the installed list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstalledItemDto {
    /// The enabled name (`x.jar`), also while disabled; the argument of `content_set_enabled`
    /// and `content_remove`.
    pub file_name: String,
    pub enabled: bool,
    pub origin: OriginDto,
    pub provider: Option<ProviderDto>,
    /// In the book, but the file is gone from `mods/`.
    pub missing: bool,
    pub title: Option<String>,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    /// Installed by the user's choice, not only as a dependency.
    pub explicit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResultDto {
    /// Titles of installed mods that require one of the removed ones: a warning, nothing blocked.
    pub dependents: Vec<String>,
}

/// A newer version of an installed file. `content_updates_apply` takes the `file_name`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCandidateDto {
    pub file_name: String,
    pub provider: ProviderDto,
    pub from_version: String,
    pub to_version: String,
    pub to_name: String,
    pub to_file_name: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResultDto {
    pub file_name: String,
    /// `None`: updated.
    pub error: Option<ErrorDto>,
}

/// The progress of one content operation (install or updates), on its own channel. `started` is
/// always first; exactly one of `installed`, `updated`, `failed` and `cancelled` ends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum ContentEvent {
    Started {
        op: OperationId,
    },
    /// `count` mod files are being fetched.
    Downloading {
        count: u32,
    },
    /// All files are fetched and verified; they are being moved into the mods folder. From here
    /// on a cancel no longer stops the operation.
    Downloaded,
    /// A fact the user should know (a lock wait); the web view translates it by key.
    Notice {
        key: NoticeKeyDto,
        params: BTreeMap<String, String>,
    },
    Installed {
        files: Vec<String>,
    },
    Updated {
        results: Vec<UpdateResultDto>,
    },
    Failed {
        error: ErrorDto,
    },
    Cancelled,
}
