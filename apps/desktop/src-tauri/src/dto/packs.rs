//! What the web view sees of a `.mrpack` import: a preview under a random id, never the path of
//! the file.

use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use crate::dto::instances::{InstanceDto, InstanceLoaderDto};
use crate::dto::play::NoticeKeyDto;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PackPreviewDto {
    /// The argument of `pack_install` and `pack_discard`: random, this app run only, once, for
    /// 30 minutes.
    pub preview_id: String,
    pub name: String,
    pub version_id: String,
    pub game: String,
    pub loader: Option<InstanceLoaderDto>,
    /// Files to download (required and optional).
    pub file_count: u32,
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// Paths (inside the instance) the user may leave out; `pack_install` takes a subset.
    pub optional_files: Vec<String>,
    /// Files only for the dedicated server: not installed.
    pub skipped_server_only: Vec<String>,
    /// `.jar` files in the pack's overrides: no platform origin.
    pub override_jars: Vec<String>,
}

/// The answer of `pack_choose`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PackChoice {
    /// The dialog was closed without a file.
    Cancelled,
    Preview {
        /// Boxed: much larger than `Cancelled`; the same in JSON.
        preview: Box<PackPreviewDto>,
    },
}

/// The progress of one import, on its own channel. `started` is always first; exactly one of
/// `imported`, `failed` and `cancelled` ends it. After `failed` or `cancelled` no instance is
/// left in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum PackEvent {
    Started {
        op: OperationId,
    },
    /// `count` files of the pack are being fetched.
    Downloading {
        count: u32,
    },
    Downloaded,
    /// A fact the user should know; the web view translates it by key.
    Notice {
        key: NoticeKeyDto,
        params: BTreeMap<String, String>,
    },
    Imported {
        instance: InstanceDto,
    },
    Failed {
        error: ErrorDto,
    },
    Cancelled,
}
