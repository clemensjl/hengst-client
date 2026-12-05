//! The Hengst mod commands against the test kit's mocks: the API mod on its Modrinth mock and the
//! jar under the mock's GitHub-shaped address, by the kit's test manifest. No real network.

use super::*;
use crate::content::ContentService;
use crate::dto::content::ContentEvent;
use crate::dto::error::ErrorCode;
use hengst_core::instances::{self, InstanceLoader, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::loaders::LoaderKind;
use hengst_testkit::companion::{jar_name, manifest_json, mount_companion, prefix, GAME};
use hengst_testkit::modrinth::{content_endpoints, mount_modrinth};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::MockServer;

const ID: &str = "1.21.11-fabric";
const OTHER: &str = "9.9-fabric";

struct Fx {
    _server: MockServer,
    _dir: tempfile::TempDir,
    state: AppState,
}

fn create(paths: &Paths, game: &str) {
    instances::create(
        paths,
        &NewInstance {
            name: format!("Mods {game}"),
            game: game.into(),
            loader: Some(InstanceLoader {
                kind: LoaderKind::Fabric,
                version: Some("0.1".into()),
            }),
        },
        1,
    )
    .unwrap();
}

async fn fixture() -> Fx {
    let server = MockServer::builder().start().await;
    mount_modrinth(&server).await;
    mount_companion(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let mut state = AppState::new(paths.clone(), Endpoints::default());
    state.content = Arc::new(ContentService::new(content_endpoints(&server.uri()), None));
    state.companion = CompanionSource {
        test: Some((
            Arc::new(Manifest::from_json(&manifest_json()).unwrap()),
            prefix(&server.uri()),
        )),
    };
    state.trasher = Arc::new(|_| {
        Err(hengst_core::Error::Io(std::io::Error::other(
            "the test has no Recycle Bin",
        )))
    });
    create(&paths, GAME);
    create(&paths, "9.9");
    Fx {
        _server: server,
        _dir: dir,
        state,
    }
}

/// Installs a plan through `content::install` and waits for its end.
async fn install_id(state: &AppState, plan_id: &str) -> ContentEvent {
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

fn mods(state: &AppState) -> std::path::PathBuf {
    instances::load(&state.paths, ID).unwrap().dir.join("mods")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_offer_names_pairs_but_no_address_or_hash() {
    let fx = fixture().await;
    let got = offer(&fx.state).unwrap();
    assert_eq!(got.version, "0.1.0");
    assert_eq!(
        got.pairs,
        vec![CompanionPairDto {
            game: GAME.into(),
            loader: crate::dto::instances::LoaderKindDto::Fabric,
        }]
    );
    let json = serde_json::to_string(&got).unwrap();
    assert!(!json.contains("http") && !json.contains(".jar"), "{json}");
    // A normal build reads the built-in manifest, which has no jar until the mod's first release.
    let mut fx = fixture().await;
    fx.state.companion = CompanionSource::default();
    let shipped = offer(&fx.state).unwrap();
    assert_eq!(
        shipped.pairs.len(),
        Manifest::shipped().unwrap().entries().len()
    );
    assert_eq!(
        status(&fx.state, ID.into()).await.unwrap(),
        if shipped.pairs.is_empty() {
            CompanionStatusDto::Unsupported
        } else {
            CompanionStatusDto::Available
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn status_follows_the_instance_and_its_book() {
    let fx = fixture().await;
    assert_eq!(
        status(&fx.state, OTHER.into()).await.unwrap(),
        CompanionStatusDto::Unsupported
    );
    assert_eq!(
        status(&fx.state, ID.into()).await.unwrap(),
        CompanionStatusDto::Available
    );
    let made = plan(&fx.state, ID.into()).await.unwrap();
    for p in &made.plans {
        assert!(matches!(
            install_id(&fx.state, &p.plan_id).await,
            ContentEvent::Installed { .. }
        ));
    }
    assert_eq!(
        status(&fx.state, ID.into()).await.unwrap(),
        CompanionStatusDto::Installed {
            version: "0.1.0".into(),
            enabled: true
        }
    );
    crate::content::set_enabled(&fx.state, ID.into(), jar_name(), false)
        .await
        .unwrap();
    assert_eq!(
        status(&fx.state, ID.into()).await.unwrap(),
        CompanionStatusDto::Installed {
            version: "0.1.0".into(),
            enabled: false
        }
    );
    // Unknown instance ids go through the core's lookup.
    for id in ["", "../x", "nope"] {
        assert!(status(&fx.state, id.into()).await.is_err(), "{id}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn companion_install_needs_a_plan_id_from_this_session() {
    let fx = fixture().await;
    for id in ["", "00000000000000000000000000000000", "../x"] {
        let e = crate::content::install(&fx.state, id.into(), Arc::new(|_| {}))
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput, "{id}");
    }
    let made = plan(&fx.state, ID.into()).await.unwrap();
    // The API mod (missing) first, the jar last.
    assert_eq!(made.plans.len(), 2);
    assert_eq!(made.plans[1].files[0].file_name, jar_name());
    assert_eq!(
        made.total_bytes,
        made.plans.iter().map(|p| p.total_bytes).sum::<u64>()
    );
    for p in &made.plans {
        assert!(matches!(
            install_id(&fx.state, &p.plan_id).await,
            ContentEvent::Installed { .. }
        ));
    }
    assert!(mods(&fx.state).join(jar_name()).is_file());
    // Used up: the same id installs nothing again.
    let e = crate::content::install(&fx.state, made.plans[1].plan_id.clone(), Arc::new(|_| {}))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    // With the API mod in the book, a new plan has only the jar.
    let again = plan(&fx.state, ID.into()).await.unwrap();
    assert_eq!(again.plans.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jar_plan_that_is_not_the_manifests_is_refused() {
    let fx = fixture().await;
    let made = plan(&fx.state, ID.into()).await.unwrap();
    // A jar plan with another hash in the store (no command can make one; the check is the
    // backstop): `content_install` sends it through the companion's field-by-field check.
    let mut forged = fx
        .state
        .content
        .peek_plan_for_tests(&made.plans[1].plan_id)
        .unwrap();
    forged.files[0].version.file.sha512 = Some("0".repeat(128));
    let id = fx.state.content.store_plan(forged).plan_id;
    let ContentEvent::Failed { error } = install_id(&fx.state, &id).await else {
        panic!("a forged jar plan installed");
    };
    assert_eq!(error.code, ErrorCode::Internal);
    assert!(!mods(&fx.state).join(jar_name()).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn plans_are_refused_for_a_copy_by_hand_and_an_unsupported_instance() {
    let fx = fixture().await;
    let e = plan(&fx.state, OTHER.into()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::CompanionUnsupported);
    assert_eq!(e.params.get("game").map(String::as_str), Some("9.9"));
    std::fs::create_dir_all(mods(&fx.state)).unwrap();
    std::fs::write(mods(&fx.state).join("hengst-mod-0.0.9+1.21.11.jar"), b"x").unwrap();
    let e = plan(&fx.state, ID.into()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::CompanionManualCopy);
    assert_eq!(
        e.params.get("file").map(String::as_str),
        Some("hengst-mod-0.0.9+1.21.11.jar")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn companion_plan_and_play_are_mutually_exclusive() {
    let fx = fixture().await;
    // The app prepares or runs this instance's game.
    *fx.state.active_instance.lock().unwrap() = Some(ID.into());
    let e = plan(&fx.state, ID.into()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::InstanceRunning);
    *fx.state.active_instance.lock().unwrap() = None;
    // Another content operation holds the instance: refused, and a start is refused meanwhile.
    let held = fx.state.content.try_claim(ID).unwrap();
    let e = plan(&fx.state, ID.into()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    let e = crate::play::play(&fx.state, ID.into(), Arc::new(|_| {}))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    drop(held);
    // Status only reads: it works while the game runs.
    *fx.state.active_instance.lock().unwrap() = Some(ID.into());
    assert_eq!(
        status(&fx.state, ID.into()).await.unwrap(),
        CompanionStatusDto::Available
    );
}
