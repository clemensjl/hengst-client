use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use crate::dto::profiles::ProfileIdDto;
use hengst_core::perf::bench::{Environment, Series, NOT_FOREGROUND};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Whether an instance's game version and loader can be measured in this build (`bench_offer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BenchOfferDto {
    /// The companion mod has no bench mode for this game version and loader: no button.
    Unsupported,
    /// The pair is covered, but this build ships no companion jar for it yet.
    NoJar,
    /// Measurable, with these profiles (Vanilla always; the others where the catalogue has a
    /// range for the pair).
    Available { profiles: Vec<ProfileIdDto> },
}

/// Why a run does not count, as the mod or the launcher found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BenchProblemDto {
    Unfocused,
    ScreenOpened,
    PlayerDead,
    WorldLeft,
    WorldNotLoaded,
    FrameCapacity,
    NoFrames,
    /// The game window was not in front during the measurement.
    NotForeground,
}

impl BenchProblemDto {
    /// The problem behind a code of the result file or the launcher; `None` for any other text
    /// (the result file is checked against the known codes before it gets here).
    pub fn of(code: &str) -> Option<BenchProblemDto> {
        Some(match code {
            "unfocused" => BenchProblemDto::Unfocused,
            "screenOpened" => BenchProblemDto::ScreenOpened,
            "playerDead" => BenchProblemDto::PlayerDead,
            "worldLeft" => BenchProblemDto::WorldLeft,
            "worldNotLoaded" => BenchProblemDto::WorldNotLoaded,
            "frameCapacity" => BenchProblemDto::FrameCapacity,
            "noFrames" => BenchProblemDto::NoFrames,
            c if c == NOT_FOREGROUND => BenchProblemDto::NotForeground,
            _ => return None,
        })
    }
}

/// How one run ended. No figures: numbers appear only as medians of counted runs in the report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BenchRunDto {
    /// The run counts.
    Counted,
    /// The run that created the world; it never counts.
    FirstRun,
    /// The run brought a result that does not count, for these reasons.
    Invalid { problems: Vec<BenchProblemDto> },
    /// The run brought no result.
    Failed { error: ErrorDto },
}

/// One profile's medians over its counted runs; the figures are `None` without a counted run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BenchRowDto {
    pub profile: ProfileIdDto,
    pub counted: u32,
    pub invalid: u32,
    pub avg_fps: Option<f64>,
    pub one_percent_low_fps: Option<f64>,
    pub median_frame_ms: Option<f64>,
    pub p99_frame_ms: Option<f64>,
}

/// The conditions of the measurement: this machine and the game of its last accepted run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BenchEnvironmentDto {
    pub cpu: String,
    #[ts(type = "number | null")]
    pub ram_mb: Option<u64>,
    pub renderer: String,
    pub java: String,
    pub gc: Vec<String>,
    #[ts(type = "number")]
    pub max_memory_mb: u64,
}

impl From<Environment> for BenchEnvironmentDto {
    fn from(e: Environment) -> BenchEnvironmentDto {
        BenchEnvironmentDto {
            cpu: e.cpu,
            ram_mb: e.ram_mb,
            renderer: e.renderer,
            java: e.java,
            gc: e.gc,
            max_memory_mb: e.max_memory_mb,
        }
    }
}

/// The result of a measurement: a row per profile, the conditions, and the same summary as text
/// as `hengst bench` prints it (for "Copy").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BenchReportDto {
    pub rows: Vec<BenchRowDto>,
    pub environment: Option<BenchEnvironmentDto>,
    pub text: String,
}

impl BenchReportDto {
    pub fn of(series: &Series, cpu: &str, ram_mb: Option<u64>) -> BenchReportDto {
        let rows = series
            .summaries()
            .into_iter()
            .map(|s| {
                let figure = |v: f64| (s.counted > 0).then_some(v);
                BenchRowDto {
                    profile: s.profile.into(),
                    counted: u32::try_from(s.counted).unwrap_or(u32::MAX),
                    invalid: u32::try_from(s.invalid).unwrap_or(u32::MAX),
                    avg_fps: figure(s.avg_fps),
                    one_percent_low_fps: figure(s.one_percent_low_fps),
                    median_frame_ms: figure(s.median_frame_ms),
                    p99_frame_ms: figure(s.p99_frame_ms),
                }
            })
            .collect();
        BenchReportDto {
            rows,
            environment: series.environment(cpu, ram_mb).map(Into::into),
            text: series.summary_text(cpu, ram_mb),
        }
    }
}

/// The progress of one measurement, on its channel only. `Preparing` is always first; exactly
/// one of `Finished`, `Failed` and `Cancelled` ends the sequence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum BenchEvent {
    /// `totalRuns` runs will follow the preparation (the first run of each profile included).
    #[serde(rename_all = "camelCase")]
    Preparing {
        op: OperationId,
        total_runs: u32,
    },
    /// The benchmark instance of `profile` is being made ready (mods, game files).
    Setup {
        profile: ProfileIdDto,
    },
    /// Run `index` of `total` starts: the game window has to come to the front and stay there.
    RunStarted {
        index: u32,
        total: u32,
        profile: ProfileIdDto,
        first: bool,
    },
    RunEnded {
        index: u32,
        total: u32,
        profile: ProfileIdDto,
        run: BenchRunDto,
    },
    Finished {
        report: BenchReportDto,
    },
    Failed {
        error: ErrorDto,
    },
    Cancelled,
}
