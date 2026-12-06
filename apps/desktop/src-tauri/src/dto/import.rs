//! What the web view sees of an import from another launcher: a source and a preview under random
//! ids. The chosen folder never comes from the web view; only the game folder of a preview is
//! shown (as text), and it never goes back.

use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use crate::dto::instances::{InstanceDto, InstanceLoaderDto};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The kind of folder the core recognized by its metadata file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ImportFormatDto {
    /// Prism Launcher or MultiMC (`instance.cfg`).
    Prism,
    /// The CurseForge app (`minecraftinstance.json`).
    CurseForge,
    /// The official launcher (`launcher_profiles.json`): a profile has to be chosen.
    Official,
    /// Any other folder: game version and loader have to be named.
    Folder,
}

/// A profile of the official launcher, from its `launcher_profiles.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OfficialProfileDto {
    /// The argument `profile` of `import_preview`.
    pub id: String,
    pub name: String,
    pub version: Option<String>,
}

/// A chosen folder, kept in Rust under `source_id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportSourceDto {
    /// The argument of `import_preview` and `import_discard`: random, this app run only, for 30
    /// minutes.
    pub source_id: String,
    pub format: ImportFormatDto,
    /// The last part of the folder's path, without control and bidi characters.
    pub folder_name: String,
    /// Only for `official`: its profiles.
    pub profiles: Vec<OfficialProfileDto>,
}

/// The answer of `import_choose`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportChoice {
    /// The dialog was closed without a folder.
    Cancelled,
    Source {
        /// Boxed: much larger than `Cancelled`; the same in JSON.
        source: Box<ImportSourceDto>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ImportSkipReasonDto {
    /// A link, junction or other reparse point.
    Link,
    /// Excluded by name: account, launcher, log and cache files.
    Excluded,
    /// A name Windows or the launcher cannot take as it is.
    Unsafe,
    /// Neither a file nor a folder.
    Special,
}

/// An entry of the source that is not copied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportSkipDto {
    /// Relative to the game folder, `/`-separated, without control characters.
    pub path: String,
    pub reason: ImportSkipReasonDto,
}

/// A setting of the source that is not taken over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ImportDroppedDto {
    JvmArgs,
    JavaPath,
    /// A memory setting outside 512 to 65536 MiB.
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewDto {
    /// The argument of `import_start`: random, this app run only, once, for 30 minutes.
    pub preview_id: String,
    pub format: ImportFormatDto,
    /// The name the new instance gets.
    pub name: String,
    pub game: String,
    pub loader: Option<InstanceLoaderDto>,
    /// `None`: the launcher's default.
    pub memory_mb: Option<u32>,
    /// The folder whose files are copied, for the user to check; never an argument.
    pub game_dir: String,
    #[ts(type = "number")]
    pub files: u64,
    #[ts(type = "number")]
    pub bytes: u64,
    /// At most 1000 entries (the core's limit).
    pub skipped: Vec<ImportSkipDto>,
    pub dropped: Vec<ImportDroppedDto>,
}

/// The progress of one import, on its own channel. `started` is always first; exactly one of
/// `imported`, `failed` and `cancelled` ends it. After `failed` or `cancelled` no instance is
/// left in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum ImportEvent {
    Started { op: OperationId },
    Imported { instance: InstanceDto },
    Failed { error: ErrorDto },
    Cancelled,
}
