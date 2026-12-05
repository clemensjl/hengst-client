//! `hengst bench`: frame-rate measurements per performance profile with the companion mod's
//! bench mode (`docs/begleitmod-spec.md`, section 13). The launcher prepares a benchmark instance
//! per profile, writes the mod's configuration, starts the game with `-Dhengst.bench=<config>`,
//! and reads the result file the mod writes.
//!
//! Security notes:
//! - Files are written only into benchmark instances: instances with the marker `bench` in
//!   `instance.json` (`is_bench`), made by `find_or_create`. Every writing function loads the
//!   instance and refuses one without the marker, whatever its id or name.
//! - The companion jar is a plain local file whose name ends in `+<game>.jar`; it is copied into
//!   `mods/` (`write_atomic_sync`: a unique temp file created new, then a rename), never linked. A file of that name is replaced only
//!   when this module put it there (`modJar` in the marker); a different jar it put there before is
//!   removed, nothing else.
//! - The system property names only a path inside the instance folder (`bench_property`).
//! - The result file is untrusted input: read with a size limit, parsed strictly (no unknown
//!   fields, known problem codes, finite numbers in range), else `BenchInvalid`.
//! - A run has a hard time limit: after it, the game process this run started is killed (and no
//!   other), and the run fails.

use crate::content::book::{mods_dir, plain_file};
use crate::error::{Error, Result};
use crate::instances::{self, Instance, InstanceLoader, Listed, NewInstance};
use crate::launch::Prepared;
use crate::loaders::LoaderKind;
use crate::paths::{join_relative, write_atomic_sync, Paths, Replace};
use crate::perf::profiles::ProfileId;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

/// The game versions and loaders the companion mod has a bench mode for.
pub const SUPPORTED: [(&str, LoaderKind); 3] = [
    ("1.21.11", LoaderKind::Fabric),
    ("26.3", LoaderKind::Fabric),
    ("1.8.9", LoaderKind::LegacyFabric),
];

/// The key of the marker in `instance.json`.
pub const MARKER: &str = "bench";
/// Folder inside the instance for the configuration and the result files.
pub const BENCH_DIR: &str = "hengst-bench";
/// The configuration file inside `BENCH_DIR`.
pub const CONFIG_FILE: &str = "config.json";
/// The result file inside `BENCH_DIR`, as the configuration names it.
pub const RESULT_FILE: &str = "result.json";
/// Largest result file read (the mod writes well under 2 KB).
pub const MAX_RESULT_BYTES: u64 = 64 * 1024;
/// Largest `options.txt` read for merging.
const MAX_OPTIONS_BYTES: u64 = 1024 * 1024;
/// Title screen plus world loading (spec: at most 600 s), and time to close the game.
const START_ALLOWANCE: Duration = Duration::from_secs(600 + 120);

/// The problem codes of the spec.
pub const PROBLEMS: [&str; 7] = [
    "unfocused",
    "screenOpened",
    "playerDead",
    "worldLeft",
    "worldNotLoaded",
    "frameCapacity",
    "noFrames",
];

/// The API mod the companion mod needs, as its Modrinth project id (as in the catalogue's
/// `projects`): versions are kept only when their project id is the one asked for.
pub fn api_project(loader: LoaderKind) -> &'static str {
    match loader {
        // legacy-fabric-api
        LoaderKind::LegacyFabric => "9CJED7xi",
        // fabric-api
        _ => "P7dR8mSH",
    }
}

/// Refuses a game version and loader the bench mode does not cover.
pub fn check_supported(game: &str, loader: LoaderKind) -> Result<()> {
    if SUPPORTED.contains(&(game, loader)) {
        return Ok(());
    }
    Err(Error::BenchUnsupported {
        game: game.to_string(),
        loader: loader.to_string(),
    })
}

fn bad(why: impl Into<String>) -> Error {
    Error::BenchInvalid(why.into())
}

/// The configuration the companion mod reads (spec section 13).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchConfig {
    pub schema: u32,
    pub world: String,
    pub seed: i64,
    pub result_file: String,
    pub warmup_seconds: u32,
    pub measure_seconds: u32,
    pub degrees_per_second: f64,
    pub pitch: f64,
    pub first_run: bool,
}

impl BenchConfig {
    /// The defaults of the spec, a fixed world and seed, `RESULT_FILE`.
    pub fn new(first_run: bool) -> BenchConfig {
        BenchConfig {
            schema: 1,
            world: "hengst-bench".into(),
            seed: 20_261_203,
            result_file: RESULT_FILE.into(),
            warmup_seconds: 30,
            measure_seconds: 60,
            degrees_per_second: 6.0,
            pitch: 0.0,
            first_run,
        }
    }

    /// How long a run with this configuration may take before it is stopped.
    pub fn time_limit(&self) -> Duration {
        START_ALLOWANCE + Duration::from_secs(u64::from(self.warmup_seconds + self.measure_seconds))
    }
}

/// The result the companion mod writes (spec section 13), checked by `parse_result`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BenchResult {
    pub schema: u32,
    pub valid: bool,
    pub problems: Vec<String>,
    pub first_run: bool,
    pub world: String,
    pub seed: i64,
    pub warmup_seconds: u32,
    pub measure_seconds: u32,
    pub degrees_per_second: f64,
    pub pitch: f64,
    pub frames: u64,
    pub duration_ms: f64,
    pub avg_fps: f64,
    pub one_percent_low_fps: f64,
    pub median_frame_ms: f64,
    pub p99_frame_ms: f64,
    pub max_frame_ms: f64,
    pub focus_share: f64,
    pub game_version: String,
    pub java_version: String,
    pub gc: Vec<String>,
    pub max_memory_mb: u64,
    pub mod_count: u32,
    pub renderer: String,
}

impl BenchResult {
    /// Counted in the summary: valid, and not the run that created the world.
    pub fn counted(&self) -> bool {
        self.valid && !self.first_run
    }
}

/// Parses and checks a result file's bytes. Anything outside the contract is `BenchInvalid`.
pub fn parse_result(bytes: &[u8]) -> Result<BenchResult> {
    // serde's messages quote file content: fixed texts only.
    let r: BenchResult = serde_json::from_slice(bytes)
        .map_err(|_| bad("the result file does not match the expected format"))?;
    if r.schema != 1 {
        return Err(bad("the result file has an unknown schema"));
    }
    if r.problems.len() > PROBLEMS.len() || r.problems.iter().any(|p| !PROBLEMS.contains(&&**p)) {
        return Err(bad("the result file names an unknown problem"));
    }
    if r.valid != r.problems.is_empty() {
        return Err(bad(
            "the result file's validity does not match its problems",
        ));
    }
    let measures = [
        r.duration_ms,
        r.avg_fps,
        r.one_percent_low_fps,
        r.median_frame_ms,
        r.p99_frame_ms,
        r.max_frame_ms,
        r.focus_share,
    ];
    if measures.iter().any(|v| !v.is_finite() || *v < 0.0) || r.focus_share > 1.0 {
        return Err(bad("the result file has a number out of range"));
    }
    if !(-360.0..=360.0).contains(&r.degrees_per_second)
        || !(-90.0..=90.0).contains(&r.pitch)
        || r.warmup_seconds > 600
        || !(1..=600).contains(&r.measure_seconds)
    {
        return Err(bad("the result file has a setting out of range"));
    }
    let short = |s: &str, max: usize| s.len() <= max && !s.chars().any(char::is_control);
    if !short(&r.world, 32)
        || !short(&r.game_version, 32)
        || !short(&r.java_version, 64)
        || !short(&r.renderer, 256)
        || r.gc.len() > 8
        || !r.gc.iter().all(|g| short(g, 64))
    {
        return Err(bad("the result file has a text field out of range"));
    }
    Ok(r)
}

/// Reads the result file: a plain file of at most `MAX_RESULT_BYTES`, then `parse_result`.
pub fn read_result(file: &Path) -> Result<BenchResult> {
    use std::io::Read;
    if !plain_file(file) {
        return Err(bad("the game wrote no result file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)?
        .take(MAX_RESULT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RESULT_BYTES {
        return Err(bad("the result file is too large"));
    }
    parse_result(&bytes)
}

/// Whether the instance carries the benchmark marker.
pub fn is_bench(instance: &Instance) -> bool {
    instance
        .config
        .extra
        .get(MARKER)
        .is_some_and(|m| m.get("profile").is_some_and(|p| p.is_string()))
}

/// The benchmark instance for `game`, `loader` and `profile`: one with a matching marker, or a new
/// one named "Benchmark <game> <profile>". Never an instance without the marker.
pub fn find_or_create(
    paths: &Paths,
    game: &str,
    loader: LoaderKind,
    profile: ProfileId,
    now: u64,
) -> Result<Instance> {
    check_supported(game, loader)?;
    let fits = |i: &Instance| {
        is_bench(i)
            && i.config.game == game
            && i.config.loader.as_ref().map(|l| l.kind) == Some(loader)
            && i.config.extra[MARKER]["profile"] == profile.slug()
    };
    for item in instances::list(paths)?.items {
        if let Listed::Ready(i) = item {
            if fits(&i) {
                return Ok(i);
            }
        }
    }
    let made = instances::create(
        paths,
        &NewInstance {
            name: format!("Benchmark {game} {}", profile.slug()),
            game: game.to_string(),
            loader: Some(InstanceLoader {
                kind: loader,
                version: None,
            }),
        },
        now,
    )?;
    instances::update(paths, &made.id, |c| {
        c.extra.insert(
            MARKER.into(),
            serde_json::json!({ "profile": profile.slug(), "modJar": null }),
        );
    })
}

/// Loads `id` and refuses it unless it is a benchmark instance.
fn bench_instance(paths: &Paths, id: &str) -> Result<Instance> {
    let i = instances::load(paths, id)?;
    if !is_bench(&i) {
        return Err(bad(format!("{id} is not a benchmark instance")));
    }
    Ok(i)
}

/// The jar name: plain characters, ending in `+<game>.jar`.
fn jar_name(jar: &Path, game: &str) -> Result<String> {
    let name = jar
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| bad("the companion jar has no usable file name"))?;
    let plain = name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        && !name.starts_with('.');
    if !plain || !name.ends_with(&format!("+{game}.jar")) {
        return Err(bad(format!(
            "the companion jar must be named like hengst-<version>+{game}.jar"
        )));
    }
    Ok(name.to_string())
}

/// Copies the companion jar into the benchmark instance's `mods/`. Returns its SHA-512 (hex).
pub fn copy_mod_jar(paths: &Paths, id: &str, jar: &Path) -> Result<String> {
    use sha2::{Digest, Sha512};
    let inst = bench_instance(paths, id)?;
    let name = jar_name(jar, &inst.config.game)?;
    // A UNC path in either slash form (`\\server\share`, `//server/share`, mixed) is refused
    // before anything touches it.
    if jar.to_string_lossy().starts_with(['\\', '/']) || !plain_file(jar) {
        return Err(bad(
            "the companion jar must be a plain file on a local drive",
        ));
    }
    let bytes = std::fs::read(jar)?;
    let mods = match mods_dir(&inst.dir)? {
        Some(m) => m,
        None => {
            std::fs::create_dir(inst.dir.join("mods"))?;
            inst.dir.join("mods")
        }
    };
    let ours = inst.config.extra[MARKER]["modJar"]
        .as_str()
        .map(str::to_string);
    let target = mods.join(&name);
    if std::fs::symlink_metadata(&target).is_ok() && ours.as_deref() != Some(name.as_str()) {
        return Err(bad(format!(
            "mods/{name} exists and was not put there by hengst bench"
        )));
    }
    // A unique temp name created new (never through something placed there), then a rename.
    write_atomic_sync(&target, &bytes, Replace::Always)?;
    instances::update(paths, id, |c| {
        c.extra.insert(
            MARKER.into(),
            serde_json::json!({ "profile": c.extra[MARKER]["profile"].clone(), "modJar": name }),
        );
    })?;
    // The jar this module put there before, under another name: two companion mods would clash.
    if let Some(old) =
        ours.filter(|o| *o != name && jar_name(Path::new(o), &inst.config.game).is_ok())
    {
        let old = mods.join(old);
        if plain_file(&old) {
            std::fs::remove_file(old)?;
        }
    }
    Ok(Sha512::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The options a comparable measurement needs. Keys as 1.21.11 and 26.3 write them into
/// `options.txt` (compared with files the games wrote); 1.8.9 uses the same names and ignores
/// `onboardAccessibility`, which on the modern versions keeps the accessibility onboarding from
/// standing in front of the title screen on a fresh instance, and `inactivityFpsLimit` (default
/// "afk": the frame rate drops when nobody touches mouse or keyboard, as in every measuring run).
const OPTIONS: [(&str, &str); 8] = [
    ("maxFps", "260"),
    ("enableVsync", "false"),
    ("pauseOnLostFocus", "false"),
    ("fullscreen", "false"),
    ("renderDistance", "12"),
    ("soundCategory_master", "0.0"),
    ("onboardAccessibility", "false"),
    ("inactivityFpsLimit", "\"minimized\""),
];

/// Sets the game options a comparable measurement needs in the benchmark instance's
/// `options.txt` (no frame limit, no vsync, no pause without focus), keeping every other line.
pub fn write_options(paths: &Paths, id: &str) -> Result<()> {
    use std::io::Read;
    let inst = bench_instance(paths, id)?;
    let file = inst.dir.join("options.txt");
    let mut text = String::new();
    if std::fs::symlink_metadata(&file).is_ok() {
        if !plain_file(&file) {
            return Err(bad("options.txt is not a plain file"));
        }
        std::fs::File::open(&file)?
            .take(MAX_OPTIONS_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|_| bad("options.txt cannot be read"))?;
        if text.len() as u64 > MAX_OPTIONS_BYTES {
            return Err(bad("options.txt is too large"));
        }
    }
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| {
            let key = l.split_once(':').map_or(*l, |(k, _)| k);
            !OPTIONS.iter().any(|(k, _)| *k == key)
        })
        .map(str::to_string)
        .collect();
    lines.extend(OPTIONS.iter().map(|(k, v)| format!("{k}:{v}")));
    let mut out = lines.join("\n");
    out.push('\n');
    write_atomic_sync(&file, out.as_bytes(), Replace::Always)?;
    Ok(())
}

/// Writes the configuration into the benchmark instance and removes an old result. Returns the
/// configuration's path relative to the instance folder (for `bench_property`).
pub fn write_config(paths: &Paths, id: &str, config: &BenchConfig) -> Result<String> {
    let inst = bench_instance(paths, id)?;
    let dir = join_relative(&inst.dir, BENCH_DIR)?;
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir() || m.file_type().is_symlink()) {
        return Err(bad(format!("{BENCH_DIR} is not a plain folder")));
    }
    std::fs::create_dir_all(&dir)?;
    let result = join_relative(&dir, &config.result_file)?;
    if plain_file(&result) {
        std::fs::remove_file(&result)?;
    }
    write_atomic_sync(
        &dir.join(CONFIG_FILE),
        &serde_json::to_vec_pretty(config)?,
        Replace::Always,
    )?;
    Ok(format!("{BENCH_DIR}/{CONFIG_FILE}"))
}

/// Adds `-Dhengst.bench=<config>` to a prepared start, `config` relative to its game folder.
pub fn bench_property(p: &mut Prepared, config: &str) -> Result<()> {
    let file = join_relative(&p.game_dir, config)?;
    p.args.retain(|a| !a.starts_with("-Dhengst.bench="));
    p.args
        .insert(0, format!("-Dhengst.bench={}", file.display()));
    Ok(())
}

/// Starts the prepared game, waits at most `limit` (then kills this game and fails) and reads the
/// result file `result` (relative to the game folder).
pub async fn run_once(p: &Prepared, result: &str, limit: Duration) -> Result<BenchResult> {
    let file = join_relative(&p.game_dir, result)?;
    match crate::launch::run_until(p, Some(limit)).await? {
        None => Err(bad(format!(
            "the game did not end within {} s and was stopped",
            limit.as_secs()
        ))),
        Some(code) => read_result(&file).map_err(|e| match e {
            Error::BenchInvalid(why) => bad(format!("{why} (game exit code {code})")),
            other => other,
        }),
    }
}

/// The order of the runs: the profiles in turn, `runs` rounds (A B C A B C).
pub fn run_order(profiles: &[ProfileId], runs: u32) -> Vec<ProfileId> {
    (0..runs).flat_map(|_| profiles.iter().copied()).collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => f64::NAN,
        _ if n % 2 == 1 => v[n / 2],
        _ => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// Medians over the counted runs of one profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub profile: ProfileId,
    pub counted: usize,
    pub invalid: usize,
    pub avg_fps: f64,
    pub one_percent_low_fps: f64,
    pub median_frame_ms: f64,
    pub p99_frame_ms: f64,
}

/// One `Summary` per profile, in the order of `profiles`.
pub fn summarize(profiles: &[ProfileId], runs: &[(ProfileId, BenchResult)]) -> Vec<Summary> {
    profiles
        .iter()
        .map(|&profile| {
            let mine: Vec<&BenchResult> = runs
                .iter()
                .filter(|(p, _)| *p == profile)
                .map(|(_, r)| r)
                .collect();
            let counted: Vec<&&BenchResult> = mine.iter().filter(|r| r.counted()).collect();
            let of = |f: fn(&BenchResult) -> f64| median(counted.iter().map(|r| f(r)).collect());
            Summary {
                profile,
                counted: counted.len(),
                invalid: mine.iter().filter(|r| !r.valid).count(),
                avg_fps: of(|r| r.avg_fps),
                one_percent_low_fps: of(|r| r.one_percent_low_fps),
                median_frame_ms: of(|r| r.median_frame_ms),
                p99_frame_ms: of(|r| r.p99_frame_ms),
            }
        })
        .collect()
}

/// The summary as a Markdown table (medians; `-` without counted runs).
pub fn table(summaries: &[Summary]) -> String {
    let mut t = String::from(
        "| Profile | Runs | Avg FPS | 1% low FPS | Median frame ms | p99 frame ms |\n|---|---|---|---|---|---|\n",
    );
    for s in summaries {
        let cell = |v: f64, digits: usize| {
            if s.counted == 0 {
                "-".to_string()
            } else {
                format!("{v:.digits$}")
            }
        };
        t.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            s.profile.slug(),
            s.counted,
            cell(s.avg_fps, 1),
            cell(s.one_percent_low_fps, 1),
            cell(s.median_frame_ms, 2),
            cell(s.p99_frame_ms, 2)
        ));
    }
    t
}

#[cfg(test)]
#[path = "bench_tests.rs"]
mod tests;
