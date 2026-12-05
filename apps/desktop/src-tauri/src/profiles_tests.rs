//! The profile commands against the test kit's Modrinth mock, with a small catalogue for game
//! version `9.9`. No real network.

use super::*;
use crate::content::ContentService;
use crate::dto::content::ContentEvent;
use crate::dto::error::ErrorCode;
use crate::dto::profiles::{PrereleaseDto, SkipReasonDto, SkippedSlotDto, VersionTypeDto};
use hengst_core::instances::{self, InstanceLoader, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::loaders::LoaderKind;
use hengst_core::manifest::VersionManifest;
use hengst_core::paths::Paths;
use hengst_testkit::modrinth::{content_endpoints, mount_modrinth, API_PROJECT, MOD_PROJECT};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wiremock::MockServer;

const ID: &str = "9.9-fabric";

/// Balanced: the mock mod. Max FPS: plus a project the mock does not know (left out).
fn test_catalog() -> Catalog {
    Catalog::from_json(&format!(
        r#"{{ "schema": 1, "revision": "test-1",
        "projects": {{
          "mocksod": {{ "title": "Mock Sodium", "modrinth": "{MOD_PROJECT}", "curseforge": null }},
          "gone": {{ "title": "Gone Mod", "modrinth": "MOCKgone1", "curseforge": null }} }},
        "ranges": [ {{ "id": "9.9", "from": "9.9", "to": "9.9", "loaders": ["fabric"],
          "profiles": {{ "balanced": [["mocksod"]], "max-fps": [["mocksod"], ["gone"]] }} }} ],
        "conflicts": [], "manualConflicts": [] }}"#
    ))
    .unwrap()
}

fn manifest() -> VersionManifest {
    serde_json::from_value(serde_json::json!({
        "latest": {"release": "9.9", "snapshot": "9.9"},
        "versions": [{"id": "9.9", "type": "release", "url": "http://127.0.0.1:9/9.9.json",
            "sha1": "0000000000000000000000000000000000000000",
            "releaseTime": "2099-01-04T00:00:00+00:00"}]
    }))
    .unwrap()
}

struct Fx {
    _server: MockServer,
    _dir: tempfile::TempDir,
    state: AppState,
    app_events: Arc<Mutex<Vec<AppEvent>>>,
}

async fn fixture(loader: bool) -> Fx {
    let server = MockServer::builder().start().await;
    mount_modrinth(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let mut state = AppState::new(paths.clone(), Endpoints::default());
    state.content = Arc::new(ContentService::new(content_endpoints(&server.uri()), None));
    state.catalog = Some(Arc::new(test_catalog()));
    state.versions.put(manifest());
    state.trasher = Arc::new(|_| {
        Err(hengst_core::Error::Io(std::io::Error::other(
            "the test has no Recycle Bin",
        )))
    });
    let app_events: Arc<Mutex<Vec<AppEvent>>> = Arc::default();
    let sink = app_events.clone();
    state
        .events
        .subscribe(Arc::new(move |e| sink.lock().unwrap().push(e)));
    instances::create(
        &paths,
        &NewInstance {
            name: "Fast".into(),
            game: "9.9".into(),
            loader: loader.then(|| InstanceLoader {
                kind: LoaderKind::Fabric,
                version: Some("0.1".into()),
            }),
        },
        1,
    )
    .unwrap();
    Fx {
        _server: server,
        _dir: dir,
        state,
        app_events,
    }
}

const VANILLA_ID: &str = "9.9";

/// Installs a plan through `content::install` and waits for its end.
async fn install(state: &AppState, plan_id: &str) -> ContentEvent {
    let seen: Arc<Mutex<Vec<ContentEvent>>> = Arc::default();
    let sink = seen.clone();
    crate::content::install(
        state,
        plan_id.to_string(),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    )
    .await
    .unwrap();
    let start = Instant::now();
    loop {
        let last = seen.lock().unwrap().last().cloned();
        if let Some(
            e @ (ContentEvent::Installed { .. }
            | ContentEvent::Failed { .. }
            | ContentEvent::Cancelled),
        ) = last
        {
            return e;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "install timed out"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn profiles_for_names_what_the_instance_can_take() {
    let fx = fixture(true).await;
    let p = profiles_for(&fx.state, ID.into()).await.unwrap();
    assert_eq!(p.range.as_deref(), Some("9.9"));
    assert_eq!(
        p.available,
        [
            ProfileIdDto::Vanilla,
            ProfileIdDto::Balanced,
            ProfileIdDto::MaxFps
        ]
    );
    assert_eq!(p.current, None);
    // Without a loader: Vanilla only.
    let fx = fixture(false).await;
    let p = profiles_for(&fx.state, VANILLA_ID.into()).await.unwrap();
    assert_eq!((p.range, p.available), (None, vec![ProfileIdDto::Vanilla]));
    // An id that is no instance.
    let e = profiles_for(&fx.state, "..\\x".into()).await.unwrap_err();
    assert_ne!(e.code, ErrorCode::Internal);
}

#[tokio::test(flavor = "multi_thread")]
async fn profile_plan_uses_the_content_plan_store() {
    let fx = fixture(true).await;
    let made = plan(&fx.state, ID.into(), ProfileIdDto::MaxFps)
        .await
        .unwrap();
    assert_eq!(made.instance, ID);
    assert_eq!(made.profile, ProfileIdDto::MaxFps);
    assert_eq!(made.range.as_deref(), Some("9.9"));
    assert_eq!(made.plans.len(), 1);
    let files: Vec<_> = made.plans[0]
        .files
        .iter()
        .map(|f| f.project_id.as_str())
        .collect();
    assert_eq!(files, [MOD_PROJECT, API_PROJECT], "with its dependency");
    assert_eq!(
        made.skipped,
        [SkippedSlotDto {
            slot: "gone".into(),
            title: "Gone Mod".into(),
            reason: SkipReasonDto::NotAvailable
        }]
    );
    // The mock's versions carry no release type, which counts as alpha: the note says so.
    assert_eq!(
        made.prereleases,
        [PrereleaseDto {
            slot: "mocksod".into(),
            title: "Mock Sodium".into(),
            version: format!("{MOD_PROJECT} 1.0"),
            version_type: VersionTypeDto::Alpha,
        }]
    );
    // Nothing is written before the install and the record.
    assert!(!fx.state.paths.instance(ID).join("mods").exists());
    // The plan is an ordinary content plan.
    assert!(matches!(
        install(&fx.state, &made.plans[0].plan_id).await,
        ContentEvent::Installed { .. }
    ));
    record(&fx.state, made.profile_plan_id.clone())
        .await
        .unwrap();
    let inst = instances::load(&fx.state.paths, ID).unwrap();
    let rec = inst.config.profile.unwrap();
    assert_eq!(rec.id, ProfileId::MaxFps);
    assert_eq!(rec.revision, "test-1");
    assert_eq!(rec.skipped.len(), 1);
    assert!(fx
        .app_events
        .lock()
        .unwrap()
        .contains(&AppEvent::DataChanged {
            scope: DataScope::Instances
        }));
    let p = profiles_for(&fx.state, ID.into()).await.unwrap();
    assert_eq!(p.current.unwrap().id, ProfileIdDto::MaxFps);
    // It works once.
    let again = record(&fx.state, made.profile_plan_id).await.unwrap_err();
    assert_eq!(again.code, ErrorCode::InvalidInput);
    // Applied again: the installed project is reported, nothing is planned.
    let smaller = plan(&fx.state, ID.into(), ProfileIdDto::Balanced)
        .await
        .unwrap();
    assert!(smaller.plans.is_empty(), "{:?}", smaller.plans);
    assert_eq!(smaller.skipped[0].reason, SkipReasonDto::Installed);
}

#[tokio::test(flavor = "multi_thread")]
async fn profile_install_needs_a_plan_id_from_this_session() {
    let fx = fixture(true).await;
    // Unknown ids.
    for id in ["", "00000000000000000000000000000000", "../x"] {
        let e = record(&fx.state, id.into()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput, "{id}");
    }
    // A real plan whose install has not run: nothing is recorded.
    let made = plan(&fx.state, ID.into(), ProfileIdDto::Balanced)
        .await
        .unwrap();
    let e = record(&fx.state, made.profile_plan_id.clone())
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert!(instances::load(&fx.state.paths, ID)
        .unwrap()
        .config
        .profile
        .is_none());
    // Once installed, the same id records.
    install(&fx.state, &made.plans[0].plan_id).await;
    record(&fx.state, made.profile_plan_id).await.unwrap();
    // Vanilla needs no install.
    let vanilla = plan(&fx.state, ID.into(), ProfileIdDto::Vanilla)
        .await
        .unwrap();
    assert!(vanilla.plans.is_empty() && vanilla.skipped.is_empty());
    record(&fx.state, vanilla.profile_plan_id).await.unwrap();
    let rec = instances::load(&fx.state.paths, ID)
        .unwrap()
        .config
        .profile
        .unwrap();
    assert_eq!(rec.id, ProfileId::Vanilla);
}

#[tokio::test(flavor = "multi_thread")]
async fn profile_plan_and_play_are_mutually_exclusive() {
    let fx = fixture(true).await;
    let made = plan(&fx.state, ID.into(), ProfileIdDto::Vanilla)
        .await
        .unwrap();
    // The app prepares or runs this instance's game.
    *fx.state.active_instance.lock().unwrap() = Some(ID.into());
    let e = plan(&fx.state, ID.into(), ProfileIdDto::MaxFps)
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::InstanceRunning);
    let e = record(&fx.state, made.profile_plan_id.clone())
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::InstanceRunning);
    *fx.state.active_instance.lock().unwrap() = None;
    // Another content operation holds the instance: refused, and a start is refused meanwhile.
    let held = fx.state.content.try_claim(ID).unwrap();
    let e = plan(&fx.state, ID.into(), ProfileIdDto::MaxFps)
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    let e = crate::play::play(&fx.state, ID.into(), Arc::new(|_| {}))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    drop(held);
    record(&fx.state, made.profile_plan_id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vanilla_instance_refuses_other_profiles() {
    let fx = fixture(false).await;
    let e = plan(&fx.state, VANILLA_ID.into(), ProfileIdDto::MaxFps)
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::ProfileNeedsLoader);
    // Without catalogue data the commands say so instead of failing silently.
    let mut fx = fixture(true).await;
    fx.state.catalog = None;
    assert_eq!(
        profiles_for(&fx.state, ID.into()).await.unwrap_err().code,
        ErrorCode::Internal
    );
}
