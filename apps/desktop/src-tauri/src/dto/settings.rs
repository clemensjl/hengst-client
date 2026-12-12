use crate::java::{validate_java, JavaProblem};
use crate::settings::{GcSetting, LanguageCode, PrioritySetting, Settings, SettingsNotice, Theme};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A change to a value that can also be removed: keep it, set it, or clear it are three different
/// requests, so no nested `Option<Option<_>>` is needed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", content = "value", rename_all = "camelCase")]
pub enum Patch<T> {
    #[default]
    Keep,
    Set(T),
    Clear,
}

/// What the settings view may change. `dev_account`, `selected_instance`, `format` and the data
/// folder are deliberately missing: unknown fields are refused.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct SettingsPatch {
    /// A code of the wrong form is refused when the patch is read.
    #[serde(default)]
    pub language: Patch<LanguageCode>,
    #[serde(default)]
    pub theme: Option<Theme>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub java_override: Patch<String>,
    #[serde(default)]
    pub minimize_on_launch: Option<bool>,
    #[serde(default)]
    pub memory_auto: Option<bool>,
    #[serde(default)]
    pub gc: Option<GcSetting>,
    #[serde(default)]
    pub priority: Option<PrioritySetting>,
    /// `false` also removes every graphics preference Hengst wrote (and retries that when it is
    /// off already); `true` writes nothing until the next start.
    #[serde(default)]
    pub gpu_high_performance: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub language: Option<LanguageCode>,
    pub theme: Theme,
    pub memory_mb: u32,
    pub memory_auto: bool,
    pub gc: GcSetting,
    pub priority: PrioritySetting,
    pub gpu_high_performance: bool,
    pub java_override: Option<JavaOverrideDto>,
    pub minimize_on_launch: bool,
    pub selected_instance: Option<String>,
    pub dev_account: bool,
    /// Set in the first answer after a start that had to reset the file, never again.
    pub notice: Option<SettingsNotice>,
}

impl SettingsDto {
    pub fn new(s: Settings, notice: Option<SettingsNotice>) -> SettingsDto {
        SettingsDto {
            language: s.language,
            theme: s.theme,
            memory_mb: s.memory_mb,
            memory_auto: s.memory_auto,
            gc: s.gc,
            priority: s.priority,
            gpu_high_performance: s.gpu_high_performance,
            java_override: s.java_override.map(|p| JavaOverrideDto {
                problem: validate_java(&p).err(),
                path: p.display().to_string(),
            }),
            minimize_on_launch: s.minimize_on_launch,
            selected_instance: s.selected_instance,
            dev_account: s.dev_account,
            notice,
        }
    }
}

/// The stored Java path, as text for display only, and whether it can be used. Checked on every
/// answer (text first, so a UNC value is refused without touching the network); never run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JavaOverrideDto {
    pub path: String,
    pub problem: Option<JavaProblem>,
}

/// The answer of `java_choose`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum JavaChoice {
    /// The dialog was closed without a file: nothing changed.
    Cancelled,
    /// The file passed its checks and is saved; `version` is what it printed.
    Chosen {
        version: String,
        settings: SettingsDto,
    },
}

/// The answer of `gpu_status`: the switch, and how the Java files a start may run stand (the
/// managed runtimes and the chosen Java). No path is sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GpuStatusDto {
    pub enabled: bool,
    /// Java files carrying the preference Hengst wrote.
    pub ours: u32,
    /// Java files with a preference Hengst did not write ("set by Windows"); never changed.
    pub foreign: u32,
}

/// Progress of `java_choose` on its channel: `checking` once a file was picked in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum JavaPhase {
    Checking,
}
