//! What the web view sees of a crash analysis (`hengst_core::crash`): the causes with their data,
//! a line of evidence each and the file names that were read. Everything shown is already
//! sanitized by the core (secrets, token shapes, the data folder and user folders hidden, cut).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A cause the analysis knows; the web view words it through its own i18n keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CrashCauseDto {
    /// `needed`: the Java version the game or a mod needs; `running`: the one that ran.
    WrongJava {
        needed: Option<u32>,
        running: Option<u32>,
    },
    MissingDependency {
        mods: Vec<String>,
    },
    IncompatibleMods {
        mods: Vec<String>,
    },
    DuplicateMod {
        mods: Vec<String>,
    },
    MixinConflict {
        mods: Vec<String>,
    },
    OutOfMemory,
    GraphicsDriver,
    JvmCrash,
    /// A crash without a known pattern; the crash report's own description.
    Unknown {
        description: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CrashFindingDto {
    pub cause: CrashCauseDto,
    /// The line that showed it.
    pub evidence: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CrashSourceKindDto {
    /// `crash-reports/crash-*.txt`
    CrashReport,
    /// `logs/latest.log`
    GameLog,
    /// `hs_err_pid*.log`
    JvmCrash,
}

/// A file the analysis read: its name only, never its folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CrashSourceDto {
    pub kind: CrashSourceKindDto,
    pub name: String,
    /// Last change, unix seconds.
    #[ts(type = "number | null")]
    pub modified: Option<u64>,
}

/// The answer of `crash_analyze`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CrashReportDto {
    /// Empty: the instance has no crash report, game log or JVM crash file.
    pub sources: Vec<CrashSourceDto>,
    /// Likeliest first; empty when the files show no known cause.
    pub findings: Vec<CrashFindingDto>,
    /// The game log that was read, relative to the data folder
    /// (`instances/<id>/logs/latest.log`), for `open_location` with `logFile`, which checks it
    /// again. `None` when no game log was read.
    pub log_file: Option<String>,
}

/// The answer of `crash_export`. The chosen file's path stays in Rust.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CrashExportResult {
    Saved,
    /// The save dialog was closed without a file.
    Cancelled,
}
