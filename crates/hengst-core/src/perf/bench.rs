//! `hengst bench`: frame-rate measurements per performance profile with the companion mod's
//! bench mode (`docs/begleitmod-spec.md`, section 13). The launcher prepares a benchmark instance
//! per profile, writes the mod's configuration, starts the game with `-Dhengst.bench=<config>`,
//! and reads the result file the mod writes.
//!
//! Security notes:
//! - Files are written only into benchmark instances: instances with the marker `bench` in
//!   `instance.json` (`is_bench`), made by `find_or_create`. Every writing function loads the
//!   instance and refuses one without the marker, whatever its id or name.
//! - Without a local jar, the shipped companion jar comes only through `companion::plan` and
//!   `companion::install` (the address and hash of the built-in manifest); with a local jar, a
//!   shipped one is switched off (`set_enabled`), never deleted.
//! - The companion jar is a plain local file whose name ends in `+<game>.jar`; it is copied into
//!   `mods/` (`write_atomic_sync`: a unique temp file created new, then a rename), never linked. A file of that name is replaced only
//!   when this module put it there (`modJar` and `modJarSha512` in the marker, the file unchanged);
//!   a different jar it put there before is removed under the same condition, nothing else.
//! - The system property names only a path inside the instance folder (`bench_property`).
//! - The result file is untrusted input: read with a size limit, parsed strictly (no unknown
//!   fields, known problem codes, finite numbers in range), else `BenchInvalid`.
//! - A run has a hard time limit: after it, the game process this run started is killed (and no
//!   other), and the run fails.
//! - During a run the launcher only reads which process owns the foreground window
//!   (`perf::foreground`); it never moves a window.

use crate::args::Account;
use crate::auth::unix_now;
use crate::companion::{self, Manifest};
use crate::content::book::{mods_dir, plain_file};
use crate::content::curseforge::CurseForge;
use crate::content::install::InstallPlan;
use crate::content::modrinth::Modrinth;
use crate::error::{Error, Result};
use crate::instances::{self, Instance, InstanceLoader, Listed, NewInstance};
use crate::launch::{Endpoints, LaunchOptions, Prepared};
use crate::loaders::forge::processors::ProcessRunner;
use crate::loaders::{LoaderKind, LoaderRequest};
use crate::manifest::VersionManifest;
use crate::paths::{join_relative, write_atomic_sync, Paths, Replace};
use crate::perf::apply::{Prerelease, Skipped};
use crate::perf::foreground::{self, ForegroundProbe};
use crate::perf::jvm::{GcMode, Priority};
use crate::perf::memory::Memory;
use crate::perf::profiles::{Catalog, ProfileId};
use crate::process::CancelFlag;
use crate::progress::ProgressSink;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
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

/// The launcher's own problem code: the game was not in front during the measurement.
pub const NOT_FOREGROUND: &str = "notForeground";

/// Which HUD modules the mod draws while it measures (`hud` in the configuration).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Hud {
    /// No module (the baseline).
    Off,
    /// The four M0 modules at their default places.
    Default,
    /// Every HUD module the game version supports.
    All,
}

impl Hud {
    pub const ALL: [Hud; 3] = [Hud::Off, Hud::Default, Hud::All];

    pub fn slug(self) -> &'static str {
        match self {
            Hud::Off => "off",
            Hud::Default => "default",
            Hud::All => "all",
        }
    }
}

impl std::str::FromStr for Hud {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, String> {
        Hud::ALL
            .into_iter()
            .find(|h| h.slug() == s)
            .ok_or_else(|| "expected off, default or all".to_string())
    }
}

impl std::fmt::Display for Hud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.slug())
    }
}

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
    /// Ignored by jars from before this field; their results carry no `hud` (`check_hud`).
    pub hud: Hud,
    /// How long the mod waits for the window's focus before it gives up with `unfocused`.
    pub focus_wait_seconds: u32,
}

impl BenchConfig {
    /// The defaults of the spec, a fixed world and seed, `RESULT_FILE`.
    pub fn new(first_run: bool, hud: Hud) -> BenchConfig {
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
            hud,
            focus_wait_seconds: 300,
        }
    }

    /// How long a run with this configuration may take before it is stopped.
    pub fn time_limit(&self) -> Duration {
        START_ALLOWANCE
            + Duration::from_secs(u64::from(
                self.focus_wait_seconds + self.warmup_seconds + self.measure_seconds,
            ))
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
    /// Echo of the configuration's `hud`; absent in results of jars from before it.
    #[serde(default)]
    pub hud: Option<String>,
    /// Wall clock (ms since the Unix epoch) at the start and end of the measurement; absent in
    /// results of jars from before them.
    #[serde(default)]
    pub measure_start_millis: Option<u64>,
    #[serde(default)]
    pub measure_end_millis: Option<u64>,
    /// Problems the launcher found itself (`NOT_FOREGROUND`); never read from the file.
    #[serde(skip)]
    pub local_problems: Vec<String>,
}

impl BenchResult {
    /// Counted in the summary: valid, without a problem of the launcher's own, and not the run
    /// that created the world.
    pub fn counted(&self) -> bool {
        self.valid && self.local_problems.is_empty() && !self.first_run
    }

    /// Valid by the mod and by the launcher's own checks.
    pub fn accepted(&self) -> bool {
        self.valid && self.local_problems.is_empty()
    }

    /// The mean frame time in ms (`durationMs / frames`), `None` without frames.
    pub fn mean_frame_ms(&self) -> Option<f64> {
        (self.frames > 0).then(|| self.duration_ms / self.frames as f64)
    }
}

/// Refuses a result whose HUD echo is not the case asked for. A result without the echo comes
/// from a jar that only measures without HUD.
pub fn check_hud(r: &BenchResult, asked: Hud) -> Result<()> {
    if r.hud.as_deref().unwrap_or(Hud::Off.slug()) == asked.slug() {
        return Ok(());
    }
    Err(bad(
        "the companion jar does not support the HUD case; build a newer one",
    ))
}

/// Marks the run `NOT_FOREGROUND` when one of the moments the game was not in front (`gaps`, ms
/// since the Unix epoch) lies in the measure window. A result without the window (a jar from
/// before it) is left to the mod's own focus check.
pub fn mark_foreground(r: &mut BenchResult, gaps: &[u64]) {
    if let (Some(start), Some(end)) = (r.measure_start_millis, r.measure_end_millis) {
        if gaps.iter().any(|g| (start..=end).contains(g))
            && !r.local_problems.iter().any(|p| p == NOT_FOREGROUND)
        {
            r.local_problems.push(NOT_FOREGROUND.to_string());
        }
    }
}

/// The processor's model name from the registry value `ProcessorNameString`, else
/// `PROCESSOR_IDENTIFIER` (family and stepping), else "unknown".
pub fn cpu_name(registry: Option<String>, identifier: Option<String>) -> String {
    [registry, identifier]
        .into_iter()
        .flatten()
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString`, read only. Not
/// compiled into this crate's tests, so no test reaches the registry.
#[cfg(all(windows, not(test)))]
pub fn processor_name_string() -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (
        wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
        wide("ProcessorNameString"),
    );
    let mut buf = [0u16; 256];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: key and value are NUL-terminated UTF-16; `buf` is writable for `bytes` bytes and the
    // call writes at most that many (a longer value fails with ERROR_MORE_DATA).
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if code != ERROR_SUCCESS {
        return None;
    }
    let len = (bytes as usize / 2).saturating_sub(1).min(buf.len());
    String::from_utf16(&buf[..len]).ok()
}

/// Without Windows there is no such registry value.
#[cfg(all(not(windows), not(test)))]
pub fn processor_name_string() -> Option<String> {
    None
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
    if r.hud.as_deref().is_some_and(|h| h.parse::<Hud>().is_err()) {
        return Err(bad("the result file names an unknown HUD case"));
    }
    match (r.measure_start_millis, r.measure_end_millis) {
        (None, None) => {}
        (Some(start), Some(end)) if start <= end => {}
        _ => return Err(bad("the result file has an inconsistent measure window")),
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

/// The shipped companion jar's book entry in instance `id`: its (enabled) file name, whether it is
/// switched on, and its SHA-512 if the book has one.
fn shipped_jar_item(paths: &Paths, id: &str) -> Result<Option<(String, bool, Option<String>)>> {
    Ok(crate::content::book::list(paths, id)?
        .into_iter()
        .find(|i| {
            !i.missing
                && i.entry.as_ref().is_some_and(|e| {
                    e.same_project(crate::content::Provider::Companion, companion::PROJECT_ID)
                })
        })
        .map(|i| {
            let sha = i.entry.and_then(|e| e.sha512);
            (i.file_name, i.enabled, sha)
        }))
}

/// The manifest's jar for `game` and `loader`; without one the error asks for `--mod-jar`.
pub fn shipped_jar_entry<'m>(
    manifest: &'m Manifest,
    game: &str,
    loader: LoaderKind,
) -> Result<&'m companion::Entry> {
    manifest.entry(game, loader).ok_or_else(|| {
        bad(format!(
            "this build ships no companion jar for {loader} on {game}; pass --mod-jar with a locally built one"
        ))
    })
}

/// Puts the shipped companion jar into benchmark instance `id` (never another instance): drops
/// the local build an earlier `--mod-jar` run copied there, then installs the jar of the manifest
/// built into this build through `companion::plan` and `companion::install` (staging, hash check, run lock), or switches
/// an installed one on again. An older companion jar goes to `trash`. Returns the jar's SHA-512.
#[allow(clippy::too_many_arguments)]
pub async fn install_shipped_jar(
    paths: &Paths,
    id: &str,
    modrinth: &Modrinth,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<String> {
    install_shipped_jar_from(
        paths,
        id,
        Manifest::shipped()?,
        modrinth,
        client,
        trash,
        progress,
        cancel,
        now,
        companion::URL_PREFIX,
    )
    .await
}

/// `install_shipped_jar` downloading from `prefix` (tests: their mock).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn install_shipped_jar_from(
    paths: &Paths,
    id: &str,
    manifest: &Manifest,
    modrinth: &Modrinth,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
    prefix: &str,
) -> Result<String> {
    let inst = bench_instance(paths, id)?;
    let game = inst.config.game.clone();
    let loader = inst
        .config
        .loader
        .as_ref()
        .map(|l| l.kind)
        .ok_or_else(|| bad(format!("{id} has no loader")))?;
    let sha = shipped_jar_entry(manifest, &game, loader)?.sha512.clone();
    // The local build of an earlier `--mod-jar` run: two companion mods must never load. Only the
    // file this module placed goes; a changed one stays and the run fails (`ContentFileExists`).
    if let Some(old) = inst.config.extra[MARKER]["modJar"].as_str() {
        if jar_name(Path::new(old), &game).is_ok() {
            if let Some(mods) = mods_dir(&inst.dir)? {
                let file = mods.join(old);
                if placed_by_bench(&inst, &file) {
                    std::fs::remove_file(file)?;
                } else if std::fs::symlink_metadata(&file).is_ok() {
                    return Err(Error::ContentFileExists {
                        file: old.to_string(),
                    });
                }
            }
        }
        instances::update(paths, id, |c| {
            c.extra.insert(
                MARKER.into(),
                serde_json::json!({ "profile": c.extra[MARKER]["profile"].clone(), "modJar": null }),
            );
        })?;
    }
    match companion::status(paths, id, manifest)? {
        companion::Status::Installed { .. } => {
            let (file, enabled, installed_sha) =
                shipped_jar_item(paths, id)?.expect("status found the book entry");
            if !enabled {
                crate::content::install::set_enabled(paths, id, &file, true)?;
            }
            Ok(installed_sha.unwrap_or(sha))
        }
        _ => {
            let plan = companion::plan_from(paths, id, manifest, modrinth, prefix).await?;
            companion::install_from(
                paths, &plan, manifest, client, trash, progress, cancel, now, prefix,
            )
            .await?;
            Ok(sha)
        }
    }
}

/// Whether `file` is the jar `copy_mod_jar` put into this benchmark instance: a plain file whose
/// SHA-512 is the one the marker recorded (`modJarSha512`). Without a record, never.
fn placed_by_bench(inst: &Instance, file: &Path) -> bool {
    let Some(recorded) = inst.config.extra[MARKER]["modJarSha512"].as_str() else {
        return false;
    };
    plain_file(file)
        && std::fs::read(file).is_ok_and(|b| crate::download::sha512_hex(&b) == recorded)
}

/// Copies the companion jar into the benchmark instance's `mods/`. A shipped companion jar there
/// is switched off first (`set_enabled`, undone by `install_shipped_jar`), never deleted. Returns
/// the copied jar's SHA-512 (hex).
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
    let ours = inst.config.extra[MARKER]["modJar"]
        .as_str()
        .map(str::to_string);
    // The jar this module put there before, under another name, goes below (two companion mods
    // would clash), but only if it is still the file it placed.
    let old = ours
        .clone()
        .filter(|o| *o != name && jar_name(Path::new(o), &inst.config.game).is_ok());
    if let (Some(old), Some(mods)) = (&old, mods_dir(&inst.dir)?) {
        let file = mods.join(old);
        if std::fs::symlink_metadata(&file).is_ok() && !placed_by_bench(&inst, &file) {
            return Err(bad(format!(
                "mods/{old} changed after hengst bench put it there; remove it by hand"
            )));
        }
    }
    if let Some((file, true, _)) = shipped_jar_item(paths, id)? {
        crate::content::install::set_enabled(paths, id, &file, false)?;
    }
    let bytes = std::fs::read(jar)?;
    let mods = match mods_dir(&inst.dir)? {
        Some(m) => m,
        None => {
            std::fs::create_dir(inst.dir.join("mods"))?;
            inst.dir.join("mods")
        }
    };
    let target = mods.join(&name);
    if std::fs::symlink_metadata(&target).is_ok()
        && !(ours.as_deref() == Some(name.as_str()) && placed_by_bench(&inst, &target))
    {
        return Err(bad(format!(
            "mods/{name} exists and was not put there by hengst bench"
        )));
    }
    let sha: String = Sha512::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // A unique temp name created new (never through something placed there), then a rename.
    write_atomic_sync(&target, &bytes, Replace::Always)?;
    instances::update(paths, id, |c| {
        c.extra.insert(
            MARKER.into(),
            serde_json::json!({
                "profile": c.extra[MARKER]["profile"].clone(),
                "modJar": name,
                "modJarSha512": sha,
            }),
        );
    })?;
    if let Some(old) = old {
        let old = mods.join(old);
        if placed_by_bench(&inst, &old) {
            std::fs::remove_file(old)?;
        }
    }
    Ok(sha)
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
/// result file `result` (relative to the game folder). Meanwhile `probe` is asked every
/// `foreground::INTERVAL` whether the started process owns the foreground window; a moment
/// without it inside the measure window marks the run `NOT_FOREGROUND`. A result for another HUD
/// case than `hud` fails the run (`check_hud`).
pub async fn run_once(
    p: &Prepared,
    result: &str,
    limit: Duration,
    hud: Hud,
    probe: &dyn ForegroundProbe,
) -> Result<BenchResult> {
    run_once_with(
        p,
        result,
        limit,
        hud,
        probe,
        &DirectStarter,
        &CancelFlag::new(),
    )
    .await
}

/// What a game start of a measuring run returns: the exit code, or `None` when the time limit
/// ended the game.
pub type StartFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<i32>>> + Send + 'a>>;

/// Starts the prepared game of one measuring run and waits for it: tells `started` the id of the
/// process it started, kills that game (and no other) after `limit` and then answers `None`.
/// A starter that sees `cancel` set may end its game early.
pub trait Starter: Send + Sync {
    fn run<'a>(
        &'a self,
        p: &'a Prepared,
        limit: Duration,
        cancel: &'a CancelFlag,
        started: &'a (dyn Fn(u32) + Send + Sync),
    ) -> StartFuture<'a>;
}

/// The command line's starter: `launch::run_until_with`, the console's own child process. It does
/// not look at the cancel flag (the command line is ended with Ctrl+C).
pub struct DirectStarter;

impl Starter for DirectStarter {
    fn run<'a>(
        &'a self,
        p: &'a Prepared,
        limit: Duration,
        _cancel: &'a CancelFlag,
        started: &'a (dyn Fn(u32) + Send + Sync),
    ) -> StartFuture<'a> {
        Box::pin(crate::launch::run_until_with(p, Some(limit), started))
    }
}

/// `run_once` through `starter`. A run whose `cancel` is set when its game has ended reports
/// nothing (`Cancelled`): its result file is not read.
pub async fn run_once_with(
    p: &Prepared,
    result: &str,
    limit: Duration,
    hud: Hud,
    probe: &dyn ForegroundProbe,
    starter: &dyn Starter,
    cancel: &CancelFlag,
) -> Result<BenchResult> {
    let file = join_relative(&p.game_dir, result)?;
    let pid = std::sync::atomic::AtomicU32::new(0);
    let mut gaps = Vec::new();
    let started = |id| pid.store(id, std::sync::atomic::Ordering::Relaxed);
    let run = starter.run(p, limit, cancel, &started);
    let watch = async {
        let mut tick = tokio::time::interval(foreground::INTERVAL);
        loop {
            tick.tick().await;
            let id = pid.load(std::sync::atomic::Ordering::Relaxed);
            if id != 0 {
                foreground::sample(probe, id, unix_millis(), &mut gaps);
            }
        }
    };
    let ended = tokio::select! {
        ended = run => ended,
        never = watch => never,
    };
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let mut r = match ended? {
        None => {
            return Err(bad(format!(
                "the game did not end within {} s and was stopped",
                limit.as_secs()
            )))
        }
        Some(code) => read_result(&file).map_err(|e| match e {
            Error::BenchInvalid(why) => bad(format!("{why} (game exit code {code})")),
            other => other,
        })?,
    };
    check_hud(&r, hud)?;
    mark_foreground(&mut r, &gaps);
    Ok(r)
}

fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A profile measured with a HUD case.
pub type Case = (ProfileId, Hud);

/// The order of the runs: per round each profile, within it each HUD case
/// (A-off A-default B-off B-default, then again), `runs` rounds.
pub fn run_order(profiles: &[ProfileId], huds: &[Hud], runs: u32) -> Vec<Case> {
    (0..runs)
        .flat_map(|_| {
            profiles
                .iter()
                .flat_map(|&p| huds.iter().map(move |&h| (p, h)))
        })
        .collect()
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

/// Medians over the counted runs of one profile and HUD case.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub profile: ProfileId,
    pub hud: Hud,
    pub counted: usize,
    pub invalid: usize,
    pub avg_fps: f64,
    pub one_percent_low_fps: f64,
    pub median_frame_ms: f64,
    pub p99_frame_ms: f64,
}

fn counted_of(runs: &[(Case, BenchResult)], case: Case) -> Vec<&BenchResult> {
    runs.iter()
        .filter(|(c, r)| *c == case && r.counted())
        .map(|(_, r)| r)
        .collect()
}

/// One `Summary` per case, in the order of `cases`.
pub fn summarize(cases: &[Case], runs: &[(Case, BenchResult)]) -> Vec<Summary> {
    cases
        .iter()
        .map(|&(profile, hud)| {
            let mine: Vec<&BenchResult> = runs
                .iter()
                .filter(|(c, _)| *c == (profile, hud))
                .map(|(_, r)| r)
                .collect();
            let counted = counted_of(runs, (profile, hud));
            let of = |f: fn(&BenchResult) -> f64| median(counted.iter().map(|r| f(r)).collect());
            Summary {
                profile,
                hud,
                counted: counted.len(),
                invalid: mine.iter().filter(|r| !r.accepted()).count(),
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
        "| Profile | HUD | Runs | Avg FPS | 1% low FPS | Median frame ms | p99 frame ms |\n|---|---|---|---|---|---|---|\n",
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
            "| {} | {} | {} | {} | {} | {} | {} |\n",
            s.profile.slug(),
            s.hud.slug(),
            s.counted,
            cell(s.avg_fps, 1),
            cell(s.one_percent_low_fps, 1),
            cell(s.median_frame_ms, 2),
            cell(s.p99_frame_ms, 2)
        ));
    }
    t
}

/// The frame time a HUD case adds to its profile without HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub profile: ProfileId,
    pub hud: Hud,
    /// Median mean frame time of the case minus the same median without HUD, in µs; NaN when
    /// either side has no counted run.
    pub micros: f64,
    pub counted: usize,
    pub counted_off: usize,
}

/// One `Added` per case other than `Hud::Off`, in the order of `cases`.
pub fn added_frame_times(cases: &[Case], runs: &[(Case, BenchResult)]) -> Vec<Added> {
    let mean = |rs: &[&BenchResult]| median(rs.iter().filter_map(|r| r.mean_frame_ms()).collect());
    cases
        .iter()
        .filter(|(_, hud)| *hud != Hud::Off)
        .map(|&(profile, hud)| {
            let case = counted_of(runs, (profile, hud));
            let off = counted_of(runs, (profile, Hud::Off));
            Added {
                profile,
                hud,
                micros: (mean(&case) - mean(&off)) * 1000.0,
                counted: case.len(),
                counted_off: off.len(),
            }
        })
        .collect()
}

/// "<profile> <hud>: +12.3 us added frame time (3 runs, 3 off runs)".
pub fn added_line(a: &Added) -> String {
    let head = format!("{} {}", a.profile.slug(), a.hud.slug());
    if a.micros.is_nan() {
        return format!("{head}: added frame time unknown, no counted runs");
    }
    format!(
        "{head}: {:+.1} us added frame time ({} runs, {} off runs)",
        a.micros, a.counted, a.counted_off
    )
}

/// Removes an older companion jar while the shipped one is installed (see `ShippedJar`).
pub type Trash = Box<dyn Fn(&Path) -> Result<()> + Send + Sync>;
/// Makes the `Trash` for one benchmark instance, before anything in it changes.
pub type TrashFor<'a> = dyn Fn(&str) -> Result<Trash> + Sync + 'a;

/// The shipped companion jar: the entry of `manifest`, downloaded from its release address.
pub struct ShippedJar<'a> {
    manifest: &'a Manifest,
    prefix: &'a str,
    trash_for: &'a TrashFor<'a>,
}

impl<'a> ShippedJar<'a> {
    pub fn new(manifest: &'a Manifest, trash_for: &'a TrashFor<'a>) -> ShippedJar<'a> {
        ShippedJar {
            manifest,
            prefix: companion::URL_PREFIX,
            trash_for,
        }
    }

    /// Downloading from `prefix` (the desktop app's tests and `e2e` build: their mock). No
    /// shipped binary turns the feature on.
    #[cfg(any(test, feature = "e2e"))]
    pub fn from_prefix(
        manifest: &'a Manifest,
        trash_for: &'a TrashFor<'a>,
        prefix: &'a str,
    ) -> ShippedJar<'a> {
        ShippedJar {
            manifest,
            prefix,
            trash_for,
        }
    }
}

/// Where a benchmark instance's companion jar comes from.
pub enum JarSource<'a> {
    /// A local build (`--mod-jar`, command line only): `copy_mod_jar`.
    Local(&'a Path),
    /// The jar this build ships: `install_shipped_jar`.
    Shipped(ShippedJar<'a>),
}

/// What every benchmark instance of a series is prepared with.
pub struct Setup<'a> {
    pub game: &'a str,
    pub loader: LoaderKind,
    pub catalog: &'a Catalog,
    pub versions: &'a VersionManifest,
    pub modrinth: &'a Modrinth,
    /// Only with a key (`CurseForge::is_available`).
    pub curseforge: Option<&'a CurseForge>,
    pub client: &'a reqwest::Client,
    pub jar: JarSource<'a>,
    pub account: Account,
    pub gc: GcMode,
    pub endpoints: &'a Endpoints,
    pub runner: Arc<dyn ProcessRunner>,
    pub progress: ProgressSink,
}

/// What `prepare_slot` reports while it prepares.
#[derive(Debug)]
pub enum SetupEvent {
    Instance {
        profile: ProfileId,
        id: String,
    },
    Installing {
        title: String,
        file: String,
    },
    Prerelease(Prerelease),
    Skipped(Skipped),
    /// The companion jar is in place: a local build or the shipped one, and its SHA-512.
    Jar {
        local: bool,
        sha512: String,
    },
}

/// Installs `plan`, reporting each file first. Nothing is replaced: a file of the same name that
/// is not the planned one fails the install.
async fn install_reporting(
    paths: &Paths,
    plan: &InstallPlan,
    s: &Setup<'_>,
    events: &(dyn Fn(SetupEvent) + Sync),
    cancel: &CancelFlag,
) -> Result<()> {
    for f in &plan.files {
        events(SetupEvent::Installing {
            title: f.title.clone(),
            file: f.version.file.file_name.clone(),
        });
    }
    let no_trash = |path: &Path| -> Result<()> {
        Err(Error::Io(std::io::Error::other(format!(
            "{} would be replaced; a measurement never replaces mods",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))))
    };
    crate::content::install::install(
        paths,
        plan,
        s.client,
        &no_trash,
        s.progress.clone(),
        cancel,
        unix_now(),
    )
    .await?;
    Ok(())
}

/// Prepares the benchmark instance of `profile` (`find_or_create`, never another instance): the
/// API mod the companion mod needs, the profile's mods (`perf::apply`), the companion jar
/// (`jar`), the options (`write_options`) and the game start with the bench property.
pub async fn prepare_slot(
    paths: &Paths,
    s: &Setup<'_>,
    profile: ProfileId,
    events: &(dyn Fn(SetupEvent) + Sync),
    cancel: &CancelFlag,
) -> Result<Slot> {
    use crate::content::{ContentProvider, VersionType};
    check_supported(s.game, s.loader)?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let inst = find_or_create(paths, s.game, s.loader, profile, unix_now())?;
    events(SetupEvent::Instance {
        profile,
        id: inst.id.clone(),
    });
    // The companion mod needs the API mod, also in Vanilla.
    let api = s
        .modrinth
        .versions(api_project(s.loader), s.game, s.loader)
        .await?;
    let api = api
        .iter()
        .find(|v| v.version_type == VersionType::Release)
        .or(api.first())
        .cloned()
        .ok_or_else(|| bad(format!("no {} for {}", api_project(s.loader), s.game)))?;
    let has_api = crate::content::book::list(paths, &inst.id)?
        .iter()
        .any(|i| {
            i.entry
                .as_ref()
                .is_some_and(|e| e.project_id == api.project_id)
        });
    // The API mod first: the profile is resolved afterwards, so its mods' dependency on the API
    // mod finds it in the book instead of planning the same file a second time.
    if !has_api {
        let plan = crate::content::install::plan_install(
            paths,
            &inst.id,
            s.modrinth,
            api.clone(),
            &api.name,
        )
        .await?;
        install_reporting(paths, &plan, s, events, cancel).await?;
    }
    let r = crate::perf::apply::resolve(
        paths,
        &inst.id,
        s.catalog,
        s.versions,
        profile,
        s.modrinth,
        s.curseforge,
    )
    .await?;
    for p in r.prereleases {
        events(SetupEvent::Prerelease(p));
    }
    for skipped in &r.skipped {
        events(SetupEvent::Skipped(skipped.clone()));
    }
    for plan in &r.plans {
        install_reporting(paths, plan, s, events, cancel).await?;
    }
    crate::perf::apply::record(
        paths,
        &inst.id,
        profile,
        s.catalog.revision(),
        r.skipped,
        unix_now(),
    )?;
    let (local, sha512) = match &s.jar {
        JarSource::Local(jar) => (true, copy_mod_jar(paths, &inst.id, jar)?),
        JarSource::Shipped(shipped) => {
            let trash = (shipped.trash_for)(&inst.id)?;
            let sha = install_shipped_jar_from(
                paths,
                &inst.id,
                shipped.manifest,
                s.modrinth,
                s.client,
                &*trash,
                s.progress.clone(),
                cancel,
                unix_now(),
                shipped.prefix,
            )
            .await?;
            (false, sha)
        }
    };
    events(SetupEvent::Jar { local, sha512 });
    write_options(paths, &inst.id)?;
    let opts = LaunchOptions {
        version: s.game.to_string(),
        instance: Some(inst.id.clone()),
        account: s.account.clone(),
        java: None,
        memory: Memory::Auto,
        loader: Some(LoaderRequest {
            kind: s.loader,
            version: None,
        }),
        gc: s.gc,
        priority: Priority::Normal,
    };
    let mut prepared = crate::launch::prepare_with_progress(
        paths,
        &opts,
        s.endpoints,
        s.runner.clone(),
        s.progress.clone(),
    )
    .await?;
    bench_property(&mut prepared, &format!("{BENCH_DIR}/{CONFIG_FILE}"))?;
    Ok(Slot {
        profile,
        instance: inst.id,
        prepared,
    })
}

/// A profile's benchmark instance with its start prepared (`prepare_slot`).
pub struct Slot {
    pub profile: ProfileId,
    pub instance: String,
    pub prepared: Prepared,
}

/// What `run_series` reports while it runs. `index` counts from 1 up to `total`.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)] // two events per run, minutes apart
pub enum SeriesEvent {
    /// A run starts: the game window has to come to the front and stay there.
    RunStarted {
        index: usize,
        total: usize,
        profile: ProfileId,
        hud: Hud,
        first: bool,
    },
    /// A run ended: its result (counted or not, see `BenchResult::counted`) or why it failed.
    RunEnded {
        index: usize,
        total: usize,
        profile: ProfileId,
        hud: Hud,
        first: bool,
        outcome: Result<BenchResult>,
    },
}

/// The results of a series: each run that brought a result, with its case.
#[derive(Clone, Debug)]
pub struct Series {
    /// Every profile with every HUD case, in the order of the summary.
    pub cases: Vec<Case>,
    pub results: Vec<(Case, BenchResult)>,
}

/// The conditions of a series: the machine and the game of its last accepted run.
#[derive(Clone, Debug, PartialEq)]
pub struct Environment {
    pub cpu: String,
    pub ram_mb: Option<u64>,
    pub renderer: String,
    pub java: String,
    pub gc: Vec<String>,
    pub max_memory_mb: u64,
}

impl Environment {
    /// "CPU: ..., RAM: ... MB, renderer: ..., Java ..., GC: ..., max memory ... MB".
    pub fn line(&self) -> String {
        format!(
            "CPU: {}, RAM: {} MB, renderer: {}, Java {}, GC: {}, max memory {} MB",
            self.cpu,
            self.ram_mb.map_or("unknown".to_string(), |m| m.to_string()),
            self.renderer,
            self.java,
            self.gc.join(", "),
            self.max_memory_mb
        )
    }
}

impl Series {
    pub fn summaries(&self) -> Vec<Summary> {
        summarize(&self.cases, &self.results)
    }

    pub fn added(&self) -> Vec<Added> {
        added_frame_times(&self.cases, &self.results)
    }

    /// The conditions of the last accepted run; `None` without one.
    pub fn environment(&self, cpu: &str, ram_mb: Option<u64>) -> Option<Environment> {
        self.results
            .iter()
            .rev()
            .find(|(_, r)| r.accepted())
            .map(|(_, r)| Environment {
                cpu: cpu.to_string(),
                ram_mb,
                renderer: r.renderer.clone(),
                java: r.java_version.clone(),
                gc: r.gc.clone(),
                max_memory_mb: r.max_memory_mb,
            })
    }

    /// The summary the command line prints and the app copies: the table, one line per added
    /// frame time, then the conditions after an empty line.
    pub fn summary_text(&self, cpu: &str, ram_mb: Option<u64>) -> String {
        let mut text = table(&self.summaries());
        for a in self.added() {
            text.push_str(&added_line(&a));
            text.push('\n');
        }
        if let Some(env) = self.environment(cpu, ram_mb) {
            text.push('\n');
            text.push_str(&env.line());
            text.push('\n');
        }
        text
    }
}

/// This machine's processor name (`cpu_name`).
#[cfg(not(test))]
pub fn system_cpu() -> String {
    cpu_name(
        processor_name_string(),
        std::env::var("PROCESSOR_IDENTIFIER").ok(),
    )
}

/// The runs of a series over prepared `slots`: first one run per profile that creates the world
/// (without HUD, not counted), then `runs` rounds of every profile with every HUD case
/// (`run_order`). Each run gets its configuration (`write_config`, benchmark instances only) and
/// goes through `run_once_with`. A failed run is reported and the series goes on; `cancel` ends it
/// before the next run and, through the starter, during one, with `Cancelled` (the cancelled run
/// reports nothing).
#[allow(clippy::too_many_arguments)]
pub async fn run_series(
    paths: &Paths,
    slots: &[Slot],
    huds: &[Hud],
    runs: u32,
    probe: &dyn ForegroundProbe,
    starter: &dyn Starter,
    events: &(dyn Fn(SeriesEvent) + Sync),
    cancel: &CancelFlag,
) -> Result<Series> {
    let profiles: Vec<ProfileId> = slots.iter().map(|s| s.profile).collect();
    let order: Vec<(Case, bool)> = profiles
        .iter()
        .map(|&p| ((p, Hud::Off), true))
        .chain(
            run_order(&profiles, huds, runs)
                .into_iter()
                .map(|c| (c, false)),
        )
        .collect();
    let result = format!("{BENCH_DIR}/{RESULT_FILE}");
    let total = order.len();
    let mut results = Vec::new();
    for (n, ((profile, hud), first)) in order.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let slot = slots
            .iter()
            .find(|s| s.profile == profile)
            .expect("the order names only the slots' profiles");
        let config = BenchConfig::new(first, hud);
        write_config(paths, &slot.instance, &config)?;
        let index = n + 1;
        events(SeriesEvent::RunStarted {
            index,
            total,
            profile,
            hud,
            first,
        });
        let outcome = run_once_with(
            &slot.prepared,
            &result,
            config.time_limit(),
            hud,
            probe,
            starter,
            cancel,
        )
        .await;
        if matches!(outcome, Err(Error::Cancelled)) {
            return Err(Error::Cancelled);
        }
        if let Ok(r) = &outcome {
            results.push(((profile, hud), r.clone()));
        }
        events(SeriesEvent::RunEnded {
            index,
            total,
            profile,
            hud,
            first,
            outcome,
        });
    }
    Ok(Series {
        cases: profiles
            .iter()
            .flat_map(|&p| huds.iter().map(move |&h| (p, h)))
            .collect(),
        results,
    })
}

#[cfg(test)]
#[path = "bench_tests.rs"]
mod tests;
