//! What the web view sees of the backups of an instance: the backup's file name (its handle for
//! restore and delete), dates and sizes, never a path.

use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BackupDto {
    /// The file name in the instance's backup folder; the argument of `backup_restore` and
    /// `backup_delete`.
    pub name: String,
    /// Unix seconds.
    #[ts(type = "number")]
    pub created_at: u64,
    /// Files in the backup (folders not counted).
    #[ts(type = "number")]
    pub files: u64,
    /// Their uncompressed bytes.
    #[ts(type = "number")]
    pub bytes: u64,
    /// The size of the archive.
    #[ts(type = "number")]
    pub size: u64,
    /// Made of an earlier instance with the same id (deleted and made again since): restoring it
    /// needs its own confirmation (`backup_restore` with `otherInstance`).
    pub other_instance: bool,
}

/// The progress of one backup, on its own channel. `started` is always first; exactly one of
/// `created`, `failed` and `cancelled` ends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum BackupEvent {
    Started {
        op: OperationId,
    },
    Created {
        backup: BackupDto,
        /// Entries left out (links, reparse points, special files, names that cannot be stored);
        /// only their number travels.
        skipped: u32,
    },
    Failed {
        error: ErrorDto,
    },
    Cancelled,
}

/// A setting of the restored instance that was not taken from the backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BackupResetDto {
    /// The Java path: back to the automatic choice.
    JavaPath,
    /// A memory setting out of range: back to the default.
    Memory,
}

/// The answer of `backup_restore`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoredDto {
    /// The Recycle Bin did not take the previous state: it stays in the data folder's `tmp`
    /// folder (the path stays in Rust).
    pub previous_kept: bool,
    pub reset: Vec<BackupResetDto>,
}
