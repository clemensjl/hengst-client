//! The content commands against the test kit's Modrinth and CurseForge mocks. No real network,
//! the Recycle Bin is a folder in the temp directory.

use super::*;
use crate::dto::content::{ContentEvent, ContentQueryDto, ProviderDto, SearchResultDto};
use crate::dto::error::ErrorCode;
use crate::events::{AppEvent, DataScope};
use crate::state::AppState;
use hengst_core::instances::{self, InstanceLoader, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::loaders::LoaderKind;
use hengst_core::paths::Paths;
use hengst_core::secret::Secret;
use hengst_testkit::curseforge::{mount_curseforge, TEST_KEY};
use hengst_testkit::modrinth::{content_endpoints, mount_modrinth, MOD_PROJECT, MOD_VERSION};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ID: &str = "9.9-fabric";

type Seen<T> = Arc<Mutex<Vec<T>>>;

struct Fx {
    server: MockServer,
    dir: tempfile::TempDir,
    state: AppState,
    app_events: Seen<AppEvent>,
}

async fn fixture(key: Option<&str>) -> Fx {
    let server = MockServer::builder().start().await;
    mount_modrinth(&server).await;
    mount_curseforge(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let mut state = AppState::new(paths.clone(), Endpoints::default());
    state.content = Arc::new(ContentService::new(
        content_endpoints(&server.uri()),
        key.map(Secret::new),
    ));
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    state.trasher = Arc::new(move |p: &std::path::Path| {
        std::fs::rename(p, bin.join(p.file_name().unwrap()))?;
        Ok(())
    });
    let app_events: Seen<AppEvent> = Arc::default();
    let sink = app_events.clone();
    state
        .events
        .subscribe(Arc::new(move |e| sink.lock().unwrap().push(e)));
    let made = instances::create(
        &paths,
        &NewInstance {
            name: "Mods".into(),
            game: "9.9".into(),
            loader: Some(InstanceLoader {
                kind: LoaderKind::Fabric,
                version: Some("0.1".into()),
            }),
        },
        1,
    )
    .unwrap();
    assert_eq!(made.id, ID);
    Fx {
        server,
        dir,
        state,
        app_events,
    }
}

fn query() -> ContentQueryDto {
    ContentQueryDto {
        text: "sodium".into(),
        category: None,
        offset: 0,
        limit: 20,
    }
}

fn sink() -> (Seen<ContentEvent>, crate::events::EventSink<ContentEvent>) {
    let seen: Seen<ContentEvent> = Arc::default();
    let s = seen.clone();
    (seen, Arc::new(move |e| s.lock().unwrap().push(e)))
}

fn terminal(e: &ContentEvent) -> bool {
    matches!(
        e,
        ContentEvent::Installed { .. }
            | ContentEvent::Updated { .. }
            | ContentEvent::Failed { .. }
            | ContentEvent::Cancelled
    )
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "timed out: {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn ended(seen: &Seen<ContentEvent>) -> ContentEvent {
    until("a terminal event", || {
        seen.lock().unwrap().last().is_some_and(terminal)
    })
    .await;
    seen.lock().unwrap().last().cloned().unwrap()
}

impl Fx {
    fn mods(&self) -> std::path::PathBuf {
        self.state.paths.instance(ID).join("mods")
    }

    async fn plan(&self) -> crate::dto::content::InstallPlanDto {
        versions(
            &self.state,
            ID.into(),
            ProviderDto::Modrinth,
            MOD_PROJECT.into(),
        )
        .await
        .unwrap();
        plan_install(
            &self.state,
            ID.into(),
            ProviderDto::Modrinth,
            MOD_VERSION.into(),
        )
        .await
        .unwrap()
    }

    fn content_changed(&self) -> usize {
        self.app_events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    AppEvent::DataChanged {
                        scope: DataScope::Content
                    }
                )
            })
            .count()
    }

    /// The main mod's file answers only after `delay`.
    async fn slow_file(&self, delay: Duration) {
        Mock::given(method("GET"))
            .and(path("/modrinth/cdn/mock-sodium-1.0.jar"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(hengst_testkit::modrinth::file_bytes("mock-sodium-1.0.jar"))
                    .set_delay(delay),
            )
            .with_priority(1)
            .mount(&self.server)
            .await;
    }
}

fn code(r: Result<impl std::fmt::Debug, ErrorDto>) -> ErrorCode {
    r.unwrap_err().code
}

#[tokio::test(flavor = "multi_thread")]
async fn search_without_curseforge_key_returns_modrinth_and_a_notice() {
    let fx = fixture(None).await;
    let modrinth = search(&fx.state, ID.into(), ProviderDto::Modrinth, query())
        .await
        .unwrap();
    let SearchResultDto::Results { page } = modrinth else {
        panic!("{modrinth:?}");
    };
    assert_eq!(page.hits.len(), 2);
    assert_eq!(page.hits[0].provider, ProviderDto::Modrinth);
    let cf = search(&fx.state, ID.into(), ProviderDto::CurseForge, query())
        .await
        .unwrap();
    assert_eq!(cf, SearchResultDto::Unavailable);
    assert!(categories(&fx.state, ProviderDto::CurseForge)
        .await
        .unwrap()
        .is_empty());
    // No request went to CurseForge.
    let reqs = fx.server.received_requests().await.unwrap();
    assert!(reqs
        .iter()
        .all(|r| !r.url.path().starts_with("/curseforge")));
}

#[tokio::test(flavor = "multi_thread")]
async fn search_with_a_key_reaches_curseforge() {
    let fx = fixture(Some(TEST_KEY)).await;
    let cf = search(&fx.state, ID.into(), ProviderDto::CurseForge, query())
        .await
        .unwrap();
    let SearchResultDto::Results { page } = cf else {
        panic!("{cf:?}");
    };
    assert_eq!(page.hits.len(), 3);
    assert_eq!(
        categories(&fx.state, ProviderDto::CurseForge)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn queries_and_ids_from_the_web_view_are_checked() {
    let fx = fixture(None).await;
    let s = &fx.state;
    let with = |f: fn(&mut ContentQueryDto)| {
        let mut q = query();
        f(&mut q);
        q
    };
    for bad in [
        with(|q| q.text = "x".repeat(201)),
        with(|q| q.limit = 0),
        with(|q| q.limit = 51),
        with(|q| q.offset = 10_001),
        with(|q| q.category = Some("a/b".into())),
        with(|q| q.category = Some("x".repeat(65))),
    ] {
        let r = search(s, ID.into(), ProviderDto::Modrinth, bad.clone()).await;
        assert_eq!(code(r), ErrorCode::InvalidInput, "{bad:?}");
    }
    // Pack is no platform to search.
    assert_eq!(
        code(search(s, ID.into(), ProviderDto::Pack, query()).await),
        ErrorCode::InvalidInput
    );
    for bad in ["", "a/b", "..", "a?b", &"a".repeat(65)] {
        let r = versions(s, ID.into(), ProviderDto::Modrinth, bad.into()).await;
        assert_eq!(code(r), ErrorCode::InvalidInput, "{bad:?}");
    }
    // Instance ids go through the instance lookup.
    for bad in ["..\\x", "nope", "a/b"] {
        let r = search(s, bad.into(), ProviderDto::Modrinth, query()).await;
        assert_eq!(code(r), ErrorCode::InstanceNotFound, "{bad:?}");
        let r = list(s, bad.into()).await;
        assert_eq!(code(r), ErrorCode::InstanceNotFound, "{bad:?}");
    }
    assert!(fx.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vanilla_instance_has_its_own_code() {
    let fx = fixture(None).await;
    let vanilla = instances::create(
        &fx.state.paths,
        &NewInstance {
            name: "Plain".into(),
            game: "9.9".into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    let r = search(&fx.state, vanilla.id, ProviderDto::Modrinth, query()).await;
    assert_eq!(code(r), ErrorCode::ContentNeedsLoader);
}

#[tokio::test(flavor = "multi_thread")]
async fn install_needs_a_plan_id_from_this_session() {
    let fx = fixture(None).await;
    // A version this session never listed.
    let r = plan_install(
        &fx.state,
        ID.into(),
        ProviderDto::Modrinth,
        MOD_VERSION.into(),
    )
    .await;
    assert_eq!(code(r), ErrorCode::InvalidInput);
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, "made-up".into(), s).await),
        ErrorCode::InvalidInput
    );
    let plan = fx.plan().await;
    assert_eq!(plan.files.len(), 2, "the mod and its required dependency");
    assert!(plan.plan_id.len() >= 32, "{}", plan.plan_id);
    let (seen, s) = sink();
    let op = install(&fx.state, plan.plan_id.clone(), s).await.unwrap();
    let end = ended(&seen).await;
    assert_eq!(seen.lock().unwrap()[0], ContentEvent::Started { op });
    let ContentEvent::Installed { files } = end else {
        panic!("{end:?}");
    };
    assert_eq!(files.len(), 2);
    assert!(fx.mods().join("mock-sodium-1.0.jar").is_file());
    assert!(fx.mods().join("mock-api-1.0.jar").is_file());
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e, ContentEvent::Downloading { count: 2 })));
    until("the change event", || fx.content_changed() > 0).await;
    // Once only.
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, plan.plan_id, s).await),
        ErrorCode::InvalidInput
    );
    let items = list(&fx.state, ID.into()).await.unwrap();
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|i| i.provider == Some(ProviderDto::Modrinth)));
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_file_name_is_refused() {
    let fx = fixture(None).await;
    std::fs::create_dir_all(fx.mods()).unwrap();
    std::fs::write(fx.mods().join("mine.jar"), b"m").unwrap();
    for bad in [
        "other.jar",
        "..\\mine.jar",
        "mods/mine.jar",
        "CON.jar",
        "x€€",
    ] {
        let r = set_enabled(&fx.state, ID.into(), bad.into(), false).await;
        assert!(
            matches!(
                code(r),
                ErrorCode::ContentNotFound | ErrorCode::InvalidInput
            ),
            "{bad}"
        );
        let r = remove(&fx.state, ID.into(), vec![bad.into()]).await;
        assert!(
            matches!(
                code(r),
                ErrorCode::ContentNotFound | ErrorCode::InvalidInput
            ),
            "{bad}"
        );
    }
    assert!(fx.mods().join("mine.jar").is_file());
    // The listed name works: off, on, then to the bin.
    set_enabled(&fx.state, ID.into(), "mine.jar".into(), false)
        .await
        .unwrap();
    assert!(fx.mods().join("mine.jar.disabled").is_file());
    set_enabled(&fx.state, ID.into(), "mine.jar".into(), true)
        .await
        .unwrap();
    let removed = remove(&fx.state, ID.into(), vec!["mine.jar".into()])
        .await
        .unwrap();
    assert!(removed.dependents.is_empty());
    assert!(!fx.mods().join("mine.jar").exists());
    assert!(fx.dir.path().join("bin/mine.jar").is_file());
    assert!(fx.content_changed() >= 3);
    // Too many names at once.
    let many: Vec<String> = (0..1001).map(|i| format!("m{i}.jar")).collect();
    assert_eq!(
        code(remove(&fx.state, ID.into(), many).await),
        ErrorCode::InvalidInput
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn install_and_play_are_mutually_exclusive() {
    let fx = fixture(None).await;
    let plan = fx.plan().await;
    // The app prepares or runs the game of this instance: its own code, nothing starts.
    *fx.state.active_instance.lock().unwrap() = Some(ID.into());
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, plan.plan_id.clone(), s).await),
        ErrorCode::InstanceRunning
    );
    std::fs::create_dir_all(fx.mods()).unwrap();
    std::fs::write(fx.mods().join("mine.jar"), b"m").unwrap();
    assert_eq!(
        code(set_enabled(&fx.state, ID.into(), "mine.jar".into(), false).await),
        ErrorCode::InstanceRunning
    );
    assert_eq!(
        code(remove(&fx.state, ID.into(), vec!["mine.jar".into()]).await),
        ErrorCode::InstanceRunning
    );
    let (_, s) = sink();
    assert_eq!(
        code(updates_apply(&fx.state, ID.into(), vec![], s).await),
        ErrorCode::InstanceRunning
    );
    *fx.state.active_instance.lock().unwrap() = None;
    // A refused install did not use up the plan.
    fx.slow_file(Duration::from_secs(20)).await;
    let (seen, s) = sink();
    let op = install(&fx.state, plan.plan_id, s).await.unwrap();
    assert!(fx.state.content.busy_on(ID));
    let r = crate::play::play(&fx.state, ID.into(), Arc::new(|_| {})).await;
    assert_eq!(code(r), ErrorCode::Busy);
    let r = crate::commands::instances::instance_delete_impl(&fx.state, ID.into()).await;
    assert_eq!(code(r), ErrorCode::Busy);
    assert!(cancel(&fx.state, op));
    assert_eq!(ended(&seen).await, ContentEvent::Cancelled);
    until("the claim to go", || !fx.state.content.busy_on(ID)).await;
    assert!(!fx.mods().join("mock-sodium-1.0.jar").exists());
    assert!(!fx.mods().join("mock-api-1.0.jar").exists());
    assert!(!cancel(&fx.state, op), "ended: nothing to cancel");
}

#[tokio::test(flavor = "multi_thread")]
async fn second_install_on_same_instance_is_refused() {
    let fx = fixture(None).await;
    let first = fx.plan().await;
    let second = fx.plan().await;
    fx.slow_file(Duration::from_secs(20)).await;
    let (seen, s) = sink();
    let op = install(&fx.state, first.plan_id, s).await.unwrap();
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, second.plan_id.clone(), s).await),
        ErrorCode::Busy
    );
    assert_eq!(
        code(set_enabled(&fx.state, ID.into(), "x.jar".into(), false).await),
        ErrorCode::Busy
    );
    // The window closes: every content operation is cancelled, and the app waits for them.
    assert!(fx.state.content.is_busy());
    fx.state.content.cancel_all();
    assert!(fx.state.content.settled(Duration::from_secs(10)).await);
    assert_eq!(ended(&seen).await, ContentEvent::Cancelled);
    assert!(!cancel(&fx.state, op));
    assert!(!fx.state.content.is_busy());
    // The refused plan is still usable.
    let (seen, s) = sink();
    fx.server.reset().await;
    mount_modrinth(&fx.server).await;
    install(&fx.state, second.plan_id, s).await.unwrap();
    assert!(matches!(ended(&seen).await, ContentEvent::Installed { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn updates_apply_only_offered_candidates() {
    let fx = fixture(None).await;
    // An empty book asks nothing.
    assert!(updates_check(&fx.state, ID.into())
        .await
        .unwrap()
        .is_empty());
    let (_, s) = sink();
    assert_eq!(
        code(updates_apply(&fx.state, ID.into(), vec!["mock-sodium-1.0.jar".into()], s).await),
        ErrorCode::InvalidInput
    );
}

#[test]
fn plan_ids_are_random_and_long() {
    let a = random_id();
    let b = random_id();
    assert_ne!(a, b);
    assert_eq!(a.len(), 32);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn the_service_never_shows_the_key() {
    let service = ContentService::new(Default::default(), Some(Secret::new(TEST_KEY)));
    assert!(!format!("{service:?}").contains(TEST_KEY));
}
