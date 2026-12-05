use crate::dto::content::InstallPlanDto;
use crate::dto::instances::LoaderKindDto;
use hengst_core::companion::Status;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A game version and loader the built-in mod manifest has a jar for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CompanionPairDto {
    pub game: String,
    pub loader: LoaderKindDto,
}

/// What this build offers of the Hengst mod (`companion_offer`): the mod version and the pairs it
/// has a jar for. No addresses or hashes; an empty `pairs` means this build has no jar at all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CompanionOfferDto {
    pub version: String,
    pub pairs: Vec<CompanionPairDto>,
}

/// The Hengst mod in one instance (`companion_status`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CompanionStatusDto {
    /// No jar for the instance's game version and loader in this build.
    Unsupported,
    /// A jar fits and is not installed.
    Available,
    Installed {
        version: String,
        enabled: bool,
    },
    /// An older jar is installed; "Check for updates" offers the newer one.
    UpdateAvailable {
        from: String,
        to: String,
    },
}

impl From<Status> for CompanionStatusDto {
    fn from(s: Status) -> CompanionStatusDto {
        match s {
            Status::Unsupported => CompanionStatusDto::Unsupported,
            Status::Available => CompanionStatusDto::Available,
            Status::Installed { version, enabled } => {
                CompanionStatusDto::Installed { version, enabled }
            }
            Status::UpdateAvailable { from, to } => {
                CompanionStatusDto::UpdateAvailable { from, to }
            }
        }
    }
}

/// The answer of `companion_plan`: install each plan in order with `content_install` (its
/// `planId`); the API mod's plan (if it is missing) comes first, the jar's last. Nothing is
/// installed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CompanionPlanDto {
    pub instance: String,
    pub plans: Vec<InstallPlanDto>,
    #[ts(type = "number")]
    pub total_bytes: u64,
}
