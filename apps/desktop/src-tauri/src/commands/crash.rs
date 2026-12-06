//! Crash analysis of an instance (`hengst_core::crash`): `crash_analyze` reads the instance's
//! newest crash report, game log and JVM crash file and returns the causes; `crash_export` saves
//! the same analysis as a text file the user picks in a save dialog.
//!
//! Security notes (the web view is untrusted input):
//! - The web view names an instance by its id only; the core finds the files by fixed name
//!   patterns in that instance's folder (no link followed, bounded reads). No path comes in.
//! - Everything sent and written is the core's sanitized text: the general redaction (values
//!   after `--accessToken`, `token:<..>:` session arguments, JWT-shaped strings, the data folder,
//!   user folders) always applies. No secret of a run is passed: the app does not keep the
//!   access token after a start (`play.rs` drops the prepared launch once the game spawned), and a
//!   Microsoft access token is JWT-shaped, so it is hidden by the general rule.
//! - Sources travel as file names only. The game log travels as its path relative to the data
//!   folder (`log_file`), made here from the checked id; `open_location` checks it again
//!   (`open::resolve_log_path`) before anything is opened.
//! - `crash_export` takes no path and no report: Rust opens the save dialog (in an `e2e` build the
//!   pick file stands in, `packs::e2e_pick`), analyzes again and writes the text through a temp
//!   file next to the target and a rename. The answer is `saved` or `cancelled`, never the path.
//!   Nothing is sent anywhere.
//! - Errors go through `error_dto` (no path: the detail is cut by `strip_paths`).

use crate::content::blocking;
use crate::dto::crash::{
    CrashCauseDto, CrashExportResult, CrashFindingDto, CrashReportDto, CrashSourceDto,
    CrashSourceKindDto,
};
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::error::{error_dto, instance_id_error};
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::crash::{self, Cause, Report, SourceKind};
use hengst_core::instances;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{Runtime, State, WebviewWindow};

fn cause_dto(c: Cause) -> CrashCauseDto {
    match c {
        Cause::WrongJava { needed, running } => CrashCauseDto::WrongJava { needed, running },
        Cause::MissingDependency { mods } => CrashCauseDto::MissingDependency { mods },
        Cause::IncompatibleMods { mods } => CrashCauseDto::IncompatibleMods { mods },
        Cause::DuplicateMod { mods } => CrashCauseDto::DuplicateMod { mods },
        Cause::MixinConflict { mods } => CrashCauseDto::MixinConflict { mods },
        Cause::OutOfMemory => CrashCauseDto::OutOfMemory,
        Cause::GraphicsDriver => CrashCauseDto::GraphicsDriver,
        Cause::JvmCrash => CrashCauseDto::JvmCrash,
        Cause::Unknown { description } => CrashCauseDto::Unknown { description },
    }
}

fn kind_dto(k: SourceKind) -> CrashSourceKindDto {
    match k {
        SourceKind::CrashReport => CrashSourceKindDto::CrashReport,
        SourceKind::GameLog => CrashSourceKindDto::GameLog,
        SourceKind::JvmCrash => CrashSourceKindDto::JvmCrash,
    }
}

/// The core's analysis of instance `id`, without secrets of a run (see the notes above).
async fn run(state: &AppState, id: &str) -> Result<Report, ErrorDto> {
    let (paths, wanted) = (state.paths.clone(), id.to_string());
    blocking(move || crash::analyze(&paths, &wanted, &[]))
        .await?
        .map_err(|e| instance_id_error(&e, id))
}

fn report_dto(report: Report, id: &str) -> CrashReportDto {
    let has_log = report.sources.iter().any(|s| s.kind == SourceKind::GameLog);
    CrashReportDto {
        sources: report
            .sources
            .into_iter()
            .map(|s| CrashSourceDto {
                kind: kind_dto(s.kind),
                name: s.name,
                modified: s.modified,
            })
            .collect(),
        findings: report
            .findings
            .into_iter()
            .map(|f| CrashFindingDto {
                cause: cause_dto(f.cause),
                evidence: f.evidence,
            })
            .collect(),
        // The id passed the core's check; `open_location` checks the whole path again.
        log_file: has_log.then(|| format!("instances/{id}/logs/latest.log")),
    }
}

/// The analysis of the instance's crash files.
pub async fn analyze(state: &AppState, instance: String) -> Result<CrashReportDto, ErrorDto> {
    let report = run(state, &instance).await?;
    Ok(report_dto(report, &instance))
}

/// Year, month, day of a day count since 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn day_of(secs: u64) -> String {
    let (y, m, d) = civil(i64::try_from(secs / 86_400).unwrap_or(0));
    format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-12-06 14:05 UTC`: the report is read anywhere, so it names its zone.
fn utc(secs: u64) -> String {
    let minutes = secs % 86_400 / 60;
    format!(
        "{} {:02}:{:02} UTC",
        day_of(secs),
        minutes / 60,
        minutes % 60
    )
}

/// The name the save dialog suggests: `hengst-crash-<id>-<day>.txt`.
pub fn suggested_name(id: &str, now: u64) -> String {
    format!("hengst-crash-{id}-{}.txt", day_of(now))
}

fn title(c: &Cause) -> &'static str {
    match c {
        Cause::WrongJava { .. } => "Unsuitable Java version",
        Cause::MissingDependency { .. } => "Missing mods",
        Cause::IncompatibleMods { .. } => "Incompatible mods",
        Cause::DuplicateMod { .. } => "Mod installed twice",
        Cause::MixinConflict { .. } => "A mod failed to change the game",
        Cause::OutOfMemory => "Out of memory",
        Cause::GraphicsDriver => "Graphics driver",
        Cause::JvmCrash => "Java crashed",
        Cause::Unknown { .. } => "Unknown cause",
    }
}

fn kind_text(k: SourceKind) -> &'static str {
    match k {
        SourceKind::CrashReport => "crash report",
        SourceKind::GameLog => "game log",
        SourceKind::JvmCrash => "Java crash file",
    }
}

/// The report as plain text, in English (it is meant to be shared): the app version, the
/// instance id, the files read (names only) and per cause its title, mods, the core's hint and
/// the evidence. Every line from the files is the core's sanitized text.
fn report_text(report: &Report, id: &str, now: u64) -> String {
    let mut out = format!(
        "Hengst Client {} crash report\nInstance: {id}\nCreated: {}\n\n",
        env!("CARGO_PKG_VERSION"),
        utc(now)
    );
    if report.sources.is_empty() {
        out.push_str("No crash report, game log or Java crash file was found.\n");
        return out;
    }
    out.push_str("Files read:\n");
    for s in &report.sources {
        let changed = s
            .modified
            .map(|m| format!(", changed {}", utc(m)))
            .unwrap_or_default();
        out.push_str(&format!("- {} ({}{changed})\n", s.name, kind_text(s.kind)));
    }
    out.push('\n');
    if report.findings.is_empty() {
        out.push_str("No known cause was found. Look at the crash report or the log.\n");
        return out;
    }
    out.push_str("Causes, likeliest first:\n");
    for (i, f) in report.findings.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, title(&f.cause)));
        match &f.cause {
            Cause::MissingDependency { mods }
            | Cause::IncompatibleMods { mods }
            | Cause::DuplicateMod { mods }
            | Cause::MixinConflict { mods }
                if !mods.is_empty() =>
            {
                out.push_str(&format!("   Mods: {}\n", mods.join(", ")));
            }
            Cause::Unknown {
                description: Some(d),
            } => out.push_str(&format!("   Description: {d}\n")),
            _ => {}
        }
        out.push_str(&format!("   Hint: {}\n", f.cause.hint()));
        if let Some(e) = &f.evidence {
            out.push_str(&format!("   Evidence: {e}\n"));
        }
    }
    out
}

/// Writes `text` to `file` through a temp file next to it and a rename, so the target is never
/// half written. The save dialog asked before replacing a file that is there.
fn write_replacing(file: &Path, text: &str) -> std::io::Result<()> {
    let name = file
        .file_name()
        .ok_or_else(|| std::io::Error::other("the chosen path names no file"))?;
    let mut tmp_name = name.to_os_string();
    tmp_name.push(format!(".{}.part", std::process::id()));
    let tmp = file.with_file_name(tmp_name);
    let written = (|| {
        let mut f = std::fs::File::create_new(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, file)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Analyzes instance `instance` again and writes the report to `picked`, the file the save dialog
/// returned; `None` (the dialog was closed) is `Cancelled` and writes nothing.
pub async fn export_to(
    state: &AppState,
    instance: String,
    picked: Option<PathBuf>,
    now: u64,
) -> Result<CrashExportResult, ErrorDto> {
    let Some(file) = picked else {
        return Ok(CrashExportResult::Cancelled);
    };
    let report = run(state, &instance).await?;
    let text = report_text(&report, &instance, now);
    blocking(move || write_replacing(&file, &text))
        .await?
        .map_err(|e| error_dto(&hengst_core::Error::Io(e)))?;
    Ok(CrashExportResult::Saved)
}

#[tauri::command]
pub async fn crash_analyze(
    state: State<'_, AppState>,
    instance: String,
) -> Result<CrashReportDto, ErrorDto> {
    analyze(&state, instance).await
}

/// "Save report…": checks the instance, opens the Windows save dialog owned by the app window
/// (`.txt`, the suggested name), then analyzes again and writes. Takes no path. `busy` while a
/// save dialog is open.
#[tauri::command]
pub async fn crash_export<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
    instance: String,
) -> Result<CrashExportResult, ErrorDto> {
    use tauri_plugin_dialog::DialogExt;
    // An unknown id is refused before any dialog opens.
    let (paths, id) = (state.paths.clone(), instance.clone());
    blocking(move || instances::instance_dir(&paths, &id))
        .await?
        .map_err(|e| instance_id_error(&e, &instance))?;
    let Some(_claim) = state.crash_dialog.try_claim() else {
        return Err(ErrorDto {
            code: ErrorCode::Busy,
            params: BTreeMap::new(),
            action: None,
            detail: "a save dialog is already open".to_string(),
        });
    };
    let picked = match crate::commands::packs::e2e_pick(state.paths.root()) {
        Some(path) => Some(path),
        None => {
            let dialog = window
                .dialog()
                .file()
                .set_parent(&window)
                .set_file_name(suggested_name(&instance, unix_now()))
                .add_filter("Text", &["txt"]);
            blocking(move || dialog.blocking_save_file().and_then(|f| f.into_path().ok())).await?
        }
    };
    export_to(&state, instance, picked, unix_now()).await
}

#[cfg(test)]
mod tests;
