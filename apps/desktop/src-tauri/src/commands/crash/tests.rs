//! The crash commands on a temp data folder with hand-written crash files.

use super::*;
use crate::dto::crash::{CrashCauseDto, CrashFindingDto, CrashSourceDto, CrashSourceKindDto};
use crate::dto::error::{ErrorCode, ErrorDto};
use hengst_core::instances::{self, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;

const ID: &str = "9.9";
const REPORT: &str = "crash-2026-12-06_14.05.11-client.txt";
/// 6 Dec 2026, 01:00 UTC.
const NOW: u64 = 1_796_515_200 + 3600;

const FABRIC: &str = "---- Minecraft Crash Report ----\nDescription: Mod resolution failed\n\nnet.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\nA potential solution has been determined, this may resolve your problem:\n\t - Install fabric-api, any version.\n\t - Install cloth-config, version 15.0.127 or later.";

struct Fx {
    dir: tempfile::TempDir,
    state: AppState,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let made = instances::create(
        &paths,
        &NewInstance {
            name: "Mira_K world".into(),
            game: ID.into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    assert_eq!(made.id, ID);
    let state = AppState::new(paths, Endpoints::default());
    Fx { dir, state }
}

impl Fx {
    fn write(&self, rel: &str, text: &str) {
        let file = self.state.paths.instance(ID).join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn out(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join("out");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }
}

fn code<T: std::fmt::Debug>(r: Result<T, ErrorDto>) -> ErrorCode {
    r.unwrap_err().code
}

#[tokio::test(flavor = "multi_thread")]
async fn an_instance_without_crash_files_has_no_sources() {
    let fx = fixture();
    let report = analyze(&fx.state, ID.into()).await.unwrap();
    assert_eq!(
        report,
        CrashReportDto {
            sources: vec![],
            findings: vec![],
            log_file: None
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_report_gives_the_cause_its_mods_evidence_and_source() {
    let fx = fixture();
    fx.write(&format!("crash-reports/{REPORT}"), FABRIC);
    let report = analyze(&fx.state, ID.into()).await.unwrap();
    assert_eq!(report.sources.len(), 1);
    let CrashSourceDto {
        kind,
        name,
        modified,
    } = &report.sources[0];
    assert_eq!(*kind, CrashSourceKindDto::CrashReport);
    assert_eq!(name, REPORT);
    assert!(modified.is_some());
    let CrashFindingDto { cause, evidence } = &report.findings[0];
    assert_eq!(
        *cause,
        CrashCauseDto::MissingDependency {
            mods: vec!["fabric-api".into(), "cloth-config".into()]
        }
    );
    assert!(evidence.as_deref().unwrap().contains("Install fabric-api"));
    assert_eq!(report.log_file, None, "no game log was read");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_game_log_is_offered_as_a_log_file_open_location_accepts() {
    let fx = fixture();
    fx.write(
        "logs/latest.log",
        "[main/INFO]: java.lang.OutOfMemoryError: Java heap space",
    );
    let report = analyze(&fx.state, ID.into()).await.unwrap();
    assert_eq!(report.findings[0].cause, CrashCauseDto::OutOfMemory);
    assert_eq!(report.sources[0].kind, CrashSourceKindDto::GameLog);
    let log = report.log_file.unwrap();
    assert_eq!(log, "instances/9.9/logs/latest.log");
    crate::open::resolve_log_path(&fx.state.paths, &log).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_without_a_known_pattern_keeps_its_description() {
    let fx = fixture();
    fx.write(
        &format!("crash-reports/{REPORT}"),
        "---- Minecraft Crash Report ----\nDescription: Ticking entity\n\njava.lang.NullPointerException: x",
    );
    let report = analyze(&fx.state, ID.into()).await.unwrap();
    assert_eq!(
        report.findings[0].cause,
        CrashCauseDto::Unknown {
            description: Some("Ticking entity".into())
        }
    );
}

#[test]
fn causes_travel_tagged_with_their_kind() {
    let json = serde_json::to_value(CrashCauseDto::WrongJava {
        needed: Some(21),
        running: Some(17),
    })
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "wrongJava", "needed": 21, "running": 17 })
    );
    let json = serde_json::to_value(CrashCauseDto::OutOfMemory).unwrap();
    assert_eq!(json, serde_json::json!({ "kind": "outOfMemory" }));
    let json = serde_json::to_value(CrashExportResult::Saved).unwrap();
    assert_eq!(json, serde_json::json!({ "kind": "saved" }));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answer_names_no_folder_and_hides_tokens_and_user_folders() {
    let fx = fixture();
    let root = fx.state.paths.root().display().to_string();
    fx.write(
        "logs/latest.log",
        &format!(
            "[main/INFO]: args --accessToken SECRET-7f3a --uuid x\n[main/ERROR]: java.lang.OutOfMemoryError in C:\\Users\\Mira_K\\x and {root}\\instances"
        ),
    );
    let report = analyze(&fx.state, ID.into()).await.unwrap();
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("SECRET-7f3a"), "{json}");
    assert!(!json.contains("Mira_K"), "{json}");
    let escaped = root.replace('\\', "\\\\");
    assert!(!json.contains(&escaped) && !json.contains(&root), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ids_that_name_no_instance_are_refused() {
    let fx = fixture();
    for id in ["..\\x", "missing", "C:\\Windows", ""] {
        assert_eq!(
            code(analyze(&fx.state, id.into()).await),
            ErrorCode::InstanceNotFound,
            "{id}"
        );
        assert_eq!(
            code(export_to(&fx.state, id.into(), Some(fx.out("x.txt")), NOW).await),
            ErrorCode::InstanceNotFound,
            "{id}"
        );
    }
    assert!(!fx.out("x.txt").exists());
}

#[test]
fn the_suggested_name_carries_the_id_and_the_day() {
    assert_eq!(suggested_name(ID, NOW), "hengst-crash-9.9-2026-12-06.txt");
    assert_eq!(
        suggested_name("alpha", 0),
        "hengst-crash-alpha-1970-01-01.txt"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn export_writes_the_sanitized_report_to_the_picked_file() {
    let fx = fixture();
    fx.write(&format!("crash-reports/{REPORT}"), FABRIC);
    fx.write(
        "logs/latest.log",
        "[main/INFO]: --accessToken SECRET-7f3a\n[main/INFO]: done",
    );
    let file = fx.out("report.txt");
    assert_eq!(
        export_to(&fx.state, ID.into(), Some(file.clone()), NOW)
            .await
            .unwrap(),
        CrashExportResult::Saved
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with(&format!(
        "Hengst Client {} crash report",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(text.contains("Instance: 9.9"), "{text}");
    assert!(text.contains("2026-12-06 01:00 UTC"), "{text}");
    assert!(
        text.contains(REPORT) && text.contains("latest.log"),
        "{text}"
    );
    assert!(text.contains("Missing mods"), "{text}");
    assert!(text.contains("fabric-api, cloth-config"), "{text}");
    // The core's English hint and the evidence line.
    assert!(text.contains("Install them for this game version and loader."));
    assert!(
        text.contains("Evidence: - Install fabric-api, any version."),
        "{text}"
    );
    assert!(!text.contains("SECRET-7f3a"));
    let root = fx.state.paths.root().display().to_string();
    assert!(!text.contains(&root), "{text}");
    // Only the file: no temp file next to it.
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn export_says_so_when_nothing_was_found() {
    let fx = fixture();
    let file = fx.out("empty.txt");
    export_to(&fx.state, ID.into(), Some(file.clone()), NOW)
        .await
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("No crash report, game log or Java crash file was found."),
        "{text}"
    );
    fx.write("logs/latest.log", "[main/INFO]: all fine");
    export_to(&fx.state, ID.into(), Some(file.clone()), NOW)
        .await
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("No known cause was found."), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_dialog_writes_nothing() {
    let fx = fixture();
    assert_eq!(
        export_to(&fx.state, ID.into(), None, NOW).await.unwrap(),
        CrashExportResult::Cancelled
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn export_replaces_a_file_the_dialog_confirmed() {
    let fx = fixture();
    let file = fx.out("report.txt");
    std::fs::write(&file, "old").unwrap();
    export_to(&fx.state, ID.into(), Some(file.clone()), NOW)
        .await
        .unwrap();
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .starts_with("Hengst Client"));
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_write_names_no_path() {
    let fx = fixture();
    let file = fx.dir.path().join("gone").join("report.txt");
    let err = export_to(&fx.state, ID.into(), Some(file), NOW)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::FileSystem);
    let dir = fx.dir.path().display().to_string();
    assert!(!err.detail.contains(&dir), "{}", err.detail);
}
