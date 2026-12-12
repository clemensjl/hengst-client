//! No token type can be serialized, and nothing the web view receives contains a token.

use hengst_core::auth::flow::LoginSession;
use hengst_core::auth::store::{AccountStore, MemorySecretStore};
use hengst_core::auth::{AuthError, MicrosoftAuth, MsaTokens, Profile};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use hengst_core::secret::Secret;
use hengst_core::Error;
use hengst_desktop_lib::accounts::{Accounts, BrowserOpener, Operations};
use hengst_desktop_lib::commands::app::app_info_impl;
use hengst_desktop_lib::commands::instances::{instances_list_impl, loader_kinds_impl};
use hengst_desktop_lib::commands::play::play_impl;
use hengst_desktop_lib::dto::accounts::{LoginEvent, LoginMethod};
use hengst_desktop_lib::dto::log::{LogBatch, LogFilter};
use hengst_desktop_lib::dto::play::{GameStateDto, PlayEvent};
use hengst_desktop_lib::dto::settings::{JavaChoice, SettingsDto};
use hengst_desktop_lib::error::error_dto;
use hengst_desktop_lib::events::AppEvent;
use hengst_desktop_lib::play::{force_stop, stop};
use hengst_desktop_lib::settings::{Settings, SettingsHandle};
use hengst_desktop_lib::state::AppState;
use hengst_testkit::{auth_endpoints, browser_visit, mount_auth, AuthScenario, MockAccount};
use static_assertions::assert_not_impl_any;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::MockServer;

const FAKE: &str = "FAKE-ACCESS-TOKEN-7f3a";

#[test]
fn token_types_do_not_implement_serialize() {
    assert_not_impl_any!(Secret: serde::Serialize);
    assert_not_impl_any!(MsaTokens: serde::Serialize);
    assert_not_impl_any!(LoginSession: serde::Serialize);
}

/// A mock player whose tokens all contain `FAKE`.
fn fake_player() -> MockAccount {
    MockAccount {
        name: "FakeTokenPlayer",
        uuid: "aabbccddeeff00112233445566778899",
        minecraft_token: FAKE,
        refresh_token: "FAKE-ACCESS-TOKEN-7f3a-refresh",
    }
}

/// Signs `fake_player` in through `method` and returns every event as serialized for the web view.
async fn run_mock_login_with_token(method: LoginMethod) -> Vec<String> {
    let server = MockServer::builder().start().await;
    let mock = mount_auth(&server, AuthScenario::Ok, &[fake_player()]).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let opener: BrowserOpener = Arc::new(|url| {
        let url = url.to_string();
        tokio::spawn(async move {
            let _ = browser_visit(&url).await;
        });
        Ok(())
    });
    let auth = MicrosoftAuth::new("e2e-client".into(), auth_endpoints(&server.uri()));
    let accounts = Arc::new(Accounts::new(
        &paths,
        Box::new(MemorySecretStore::default()),
        Some(auth),
        opener,
    ));
    let events: Arc<Mutex<Vec<LoginEvent>>> = Arc::default();
    let sink = {
        let events = events.clone();
        Arc::new(move |e| events.lock().unwrap().push(e))
    };
    let pages = hengst_core::auth::browser::BrowserLoginPages {
        success_title: "Done".into(),
        success_body: "You can return to the launcher.".into(),
        failure_title: "Not done".into(),
        failure_body: "Go back to the launcher.".into(),
    };
    let state = AppState::new(paths.clone(), Endpoints::default());
    accounts.start_login(
        &Operations::default(),
        &state.events,
        method,
        pages,
        SettingsHandle::new(paths.clone(), Settings::default()),
        sink,
    );
    let start = Instant::now();
    loop {
        let done = events.lock().unwrap().last().is_some_and(|e| {
            matches!(
                e,
                LoginEvent::SignedIn { .. } | LoginEvent::Failed { .. } | LoginEvent::Cancelled
            )
        });
        if done {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "sign-in timed out"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let seen = events.lock().unwrap();
    assert!(
        matches!(seen.last(), Some(LoginEvent::SignedIn { .. })),
        "{seen:?}"
    );
    // The check below is only meaningful if the chain really carried the fake token.
    assert!(mock.issued_secrets().iter().any(|s| s.contains(FAKE)));
    seen.iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect()
}

struct SharedStore(Arc<MemorySecretStore>);

impl hengst_core::auth::store::SecretStore for SharedStore {
    fn get(&self, key: &str) -> hengst_core::Result<Option<Secret>> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: &Secret) -> hengst_core::Result<()> {
        self.0.set(key, value)
    }
    fn delete(&self, key: &str) -> hengst_core::Result<()> {
        self.0.delete(key)
    }
}

/// Starts an instance for an account whose token is `FAKE` (mock Mojang, `fake-java` printing its
/// arguments twice) and returns every play event, game state and stop answer as serialized for the
/// web view, plus the output lines and what the live log sends: the batches of an attach (its
/// backfill holds the first printout, its live part the second) and a copy of the whole log.
async fn run_mock_play_with_token() -> Vec<String> {
    let server = MockServer::builder().start().await;
    hengst_testkit::mount_mojang(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("home"));
    std::fs::create_dir_all(paths.root()).unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let store = AccountStore::new(paths.accounts_file(), SharedStore(secrets.clone()));
    store
        .save_session(&LoginSession {
            profile: Profile {
                id: "0123456789abcdef0123456789abcdef".into(),
                name: "Mira_K".into(),
            },
            xuid: "2535".into(),
            minecraft_token: Secret::new(FAKE),
            minecraft_expires_at: u64::MAX,
            refresh_token: Secret::new(format!("{FAKE}-refresh")),
        })
        .unwrap();
    store
        .set_default("0123456789abcdef0123456789abcdef")
        .unwrap();
    let accounts = Accounts::new(
        &paths,
        Box::new(SharedStore(secrets)),
        None,
        Arc::new(|_| Err(())),
    );
    let state = AppState::with_accounts(
        paths.clone(),
        hengst_testkit::endpoints(&server.uri()),
        accounts,
    );
    state
        .settings
        .update(|s| {
            s.java_override = Some(hengst_testkit::fake_java_exe());
            Ok(())
        })
        .unwrap();
    let app_events: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = app_events.clone();
    state.events.subscribe(Arc::new(move |e: AppEvent| {
        kept.lock()
            .unwrap()
            .push(serde_json::to_string(&e).unwrap())
    }));
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = lines.clone();
    state
        .game
        .set_line_handler(Arc::new(move |_, l| kept.lock().unwrap().push(l.message)));
    let inst = hengst_core::instances::create(
        &paths,
        &hengst_core::instances::NewInstance {
            name: "Mira_K world".into(),
            game: "9.9".into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    std::fs::write(
        inst.dir.join("fake-java.txt"),
        "args\nwait go\nargs\nsleep 60000\n",
    )
    .unwrap();
    let events: Arc<Mutex<Vec<PlayEvent>>> = Arc::default();
    let sink = events.clone();
    play_impl(
        &state,
        inst.id.clone(),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    )
    .await
    .unwrap();
    let start = Instant::now();
    let printed = |n: usize| {
        lines
            .lock()
            .unwrap()
            .iter()
            .filter(|l| *l == "ARG --accessToken")
            .count()
            >= n
    };
    while !printed(1) {
        assert!(start.elapsed() < Duration::from_secs(60), "no game output");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let GameStateDto::Running { run_id, .. } = state.game.state() else {
        panic!("not running: {:?}", state.game.state());
    };
    // The live log: backfill of the first printout, then the second one live.
    let batches: Arc<Mutex<Vec<LogBatch>>> = Arc::default();
    let (kept, log) = (batches.clone(), Arc::downgrade(&state.log));
    state
        .log
        .attach(
            run_id,
            0,
            Arc::new(move |b: LogBatch| {
                let ack = b.ack;
                kept.lock().unwrap().push(b);
                if let Some(log) = log.upgrade() {
                    log.ack(ack);
                }
                Ok(())
            }),
        )
        .unwrap();
    let redacted_from = |from: usize| {
        let batches = batches.lock().unwrap();
        batches
            .iter()
            .skip(from)
            .flat_map(|b| b.lines.iter())
            .filter(|l| l.message == "ARG <redacted>")
            .count()
    };
    while redacted_from(0) == 0 {
        assert!(start.elapsed() < Duration::from_secs(60), "no backfill");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let backfilled = batches.lock().unwrap().len();
    std::fs::write(inst.dir.join("go"), "").unwrap();
    while !printed(2) || redacted_from(backfilled) == 0 {
        assert!(start.elapsed() < Duration::from_secs(60), "no live lines");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let all = LogFilter {
        error: true,
        warning: true,
        info: true,
        debug: true,
        other: true,
        text: String::new(),
    };
    let copy = state.log.copy(run_id, all).await.unwrap();
    assert!(copy.text.contains("ARG <redacted>"), "{}", copy.text);
    let mut seen = vec![serde_json::to_string(&state.game.state()).unwrap()];
    seen.push(serde_json::to_string(&copy).unwrap());
    seen.push(serde_json::to_string(&stop(&state.game).await.unwrap()).unwrap());
    assert!(force_stop(&state.game).await.unwrap());
    while !matches!(state.game.state(), GameStateDto::Idle { .. }) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the game did not end"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    seen.push(serde_json::to_string(&state.game.state()).unwrap());
    seen.extend(
        events
            .lock()
            .unwrap()
            .iter()
            .map(|e| serde_json::to_string(e).unwrap()),
    );
    seen.extend(app_events.lock().unwrap().iter().cloned());
    assert!(
        seen.iter().any(|s| s.contains("lastExit")),
        "the exit is covered"
    );
    seen.extend(
        batches
            .lock()
            .unwrap()
            .iter()
            .map(|b| serde_json::to_string(b).unwrap()),
    );
    let lines = lines.lock().unwrap().clone();
    // The game really got the token: the core replaced it in the output.
    assert!(lines.iter().any(|l| l == "ARG <redacted>"), "{lines:?}");
    seen.extend(lines);
    seen
}

/// The skin commands for an account whose token is `FAKE`, against a mocked profile service and
/// texture host on 127.0.0.1 (the profile echoes the token in fields the app does not read, the
/// refusals carry it in their bodies): every answer and error as serialized for the web view.
async fn run_mock_skins_with_token() -> Vec<String> {
    use hengst_desktop_lib::commands::skins::{self, SkinService};
    use hengst_desktop_lib::dto::skins::{SkinChoice, SkinVariantDto};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, ResponseTemplate};
    let server = MockServer::builder().start().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("home"));
    std::fs::create_dir_all(paths.root()).unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let id = "0123456789abcdef0123456789abcdef";
    AccountStore::new(paths.accounts_file(), SharedStore(secrets.clone()))
        .save_session(&LoginSession {
            profile: Profile {
                id: id.into(),
                name: "Mira_K".into(),
            },
            xuid: "2535".into(),
            minecraft_token: Secret::new(FAKE),
            minecraft_expires_at: u64::MAX,
            refresh_token: Secret::new(format!("{FAKE}-refresh")),
        })
        .unwrap();
    let accounts = Accounts::new(
        &paths,
        Box::new(SharedStore(secrets)),
        None,
        Arc::new(|_| Err(())),
    );
    let mut state = AppState::with_accounts(paths.clone(), Endpoints::default(), accounts);
    state.skins = Arc::new(SkinService::new(
        format!("{}/api", server.uri()),
        format!("{}/textures/", server.uri()),
    ));
    let png = |w: u32, h: u32| {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend(13u32.to_be_bytes());
        out.extend(b"IHDR");
        out.extend(w.to_be_bytes());
        out.extend(h.to_be_bytes());
        out.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        out
    };
    let profile = serde_json::json!({
        "id": id, "name": "Mira_K", "token": FAKE,
        "skins": [{"id": "6a6e65e5-76dd-4c3c-a625-162924514568", "state": "ACTIVE",
                   "url": "https://textures.minecraft.net/texture/skin1", "variant": "SLIM",
                   "textureKey": FAKE}],
        "capes": [{"id": "1981aad3-73b9-4b46-9ae8-7e1d8cbcc9f8", "state": "ACTIVE",
                   "url": "https://textures.minecraft.net/texture/cape1", "alias": "Mira_K cape"}]
    });
    let bearer = format!("Bearer {FAKE}");
    for (verb, route) in [
        ("GET", ""),
        ("POST", "/skins"),
        ("DELETE", "/skins/active"),
        ("PUT", "/capes/active"),
        ("DELETE", "/capes/active"),
    ] {
        Mock::given(method(verb))
            .and(path(format!("/api/minecraft/profile{route}")))
            .and(header("Authorization", bearer.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_json(profile.clone()))
            .mount(&server)
            .await;
    }
    for (name, w, h) in [("skin1", 64, 64), ("cape1", 64, 32)] {
        Mock::given(method("GET"))
            .and(path(format!("/textures/texture/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png(w, h)))
            .mount(&server)
            .await;
    }
    let mut seen = Vec::new();
    let mut push = |s: String| seen.push(s);
    let shown = skins::profile(&state, id.into()).await.unwrap();
    assert!(
        shown.skin.as_ref().is_some_and(|s| s.texture.is_some()),
        "the texture is covered: {shown:?}"
    );
    push(serde_json::to_string(&shown).unwrap());
    let file = dir.path().join("skin.png");
    std::fs::write(&file, png(64, 32)).unwrap();
    let choice = skins::pick_from(&state, Some(file)).unwrap();
    push(serde_json::to_string(&choice).unwrap());
    let SkinChoice::Picked { pick } = choice else {
        panic!("not picked");
    };
    let uploaded = skins::upload(&state, id.into(), pick.preview_id, SkinVariantDto::Slim)
        .await
        .unwrap();
    push(serde_json::to_string(&uploaded).unwrap());
    push(serde_json::to_string(&skins::reset(&state, id.into()).await.unwrap()).unwrap());
    push(
        serde_json::to_string(
            &skins::show_cape(
                &state,
                id.into(),
                "1981aad3-73b9-4b46-9ae8-7e1d8cbcc9f8".into(),
            )
            .await
            .unwrap(),
        )
        .unwrap(),
    );
    push(serde_json::to_string(&skins::hide_cape(&state, id.into()).await.unwrap()).unwrap());
    // The checks are only meaningful if the token really travelled.
    let requests = server.received_requests().await.unwrap();
    assert!(requests.iter().any(|r| r
        .headers
        .get("authorization")
        .is_some_and(|v| v.to_str().unwrap_or("").contains(FAKE))));
    // Refusals whose bodies quote the token.
    for status in [401, 429, 500] {
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(status).set_body_string(format!("bad {bearer}")))
            .mount(&server)
            .await;
        let err = skins::profile(&state, id.into()).await.unwrap_err();
        push(serde_json::to_string(&err).unwrap());
    }
    seen
}

/// Errors whose message can carry a token in a form a log or an HTTP library produces: a URL with
/// the token in its query, an `Authorization` header or a bearer token in the text, a JSON error
/// that quotes the offending value. (A token pasted into a free-text field with no such marker,
/// say a player name, cannot be recognized by anyone; the sign-in code never puts one there.)
fn every_error_with_message_containing(token: &str) -> Vec<Error> {
    let url = format!("https://example.invalid/path?access_token={token}&x=1");
    let bearer = format!("request failed, Authorization: Bearer {token}");
    let json = serde_json::from_str::<u64>(&format!("\"{token}\"")).unwrap_err();
    vec![
        Error::Status {
            url: url.clone(),
            status: 401,
        },
        Error::TooLarge {
            url: url.clone(),
            limit: 1,
        },
        Error::InvalidChecksumFile { url: url.clone() },
        Error::NoChecksum { url },
        Error::Installer(bearer.clone()),
        Error::InstallFailed(bearer.clone()),
        Error::CredentialStore(bearer.clone()),
        Error::Io(std::io::Error::other(bearer)),
        Error::Json(json),
        Error::Auth(AuthError::BadResponse("the Microsoft token endpoint")),
        Error::Auth(AuthError::AppNotApproved),
        Error::Auth(AuthError::LoginDeclined),
        Error::Auth(AuthError::MissingClientId),
    ]
}

/// Searches, lists, plans and installs from both platforms with a CurseForge key, and returns
/// every answer and event as serialized for the web view.
async fn run_mock_content_with_key() -> Vec<String> {
    use hengst_core::instances::{InstanceLoader, NewInstance};
    use hengst_desktop_lib::content::{self, ContentService};
    use hengst_desktop_lib::dto::content::{ContentEvent, ContentQueryDto, ProviderDto};
    use hengst_testkit::curseforge::{mount_curseforge, MOD, TEST_KEY};
    use hengst_testkit::modrinth::{content_endpoints, mount_modrinth, MOD_PROJECT};
    let server = MockServer::builder().start().await;
    mount_modrinth(&server).await;
    mount_curseforge(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let mut state = AppState::new(paths.clone(), Endpoints::default());
    state.content = Arc::new(ContentService::new(
        content_endpoints(&server.uri()),
        Some(Secret::new(TEST_KEY)),
    ));
    state.trasher = Arc::new(|_| Err(Error::Io(std::io::Error::other("no bin in this test"))));
    let id = hengst_core::instances::create(
        &paths,
        &NewInstance {
            name: "Mods".into(),
            game: "9.9".into(),
            loader: Some(InstanceLoader {
                kind: hengst_core::loaders::LoaderKind::Fabric,
                version: Some("0.1".into()),
            }),
        },
        1,
    )
    .unwrap()
    .id;
    let query = ContentQueryDto {
        text: String::new(),
        category: None,
        offset: 0,
        limit: 20,
    };
    let mut seen = Vec::new();
    let json = |v: &dyn erased::Ser| v.json();
    for (provider, project) in [
        (ProviderDto::Modrinth, MOD_PROJECT.to_string()),
        (ProviderDto::CurseForge, MOD.to_string()),
    ] {
        let page = content::search(&state, id.clone(), provider, query.clone())
            .await
            .unwrap();
        seen.push(json(&page));
        seen.push(json(&content::categories(&state, provider).await.unwrap()));
        let versions = content::versions(&state, id.clone(), provider, project)
            .await
            .unwrap();
        seen.push(json(&versions));
        let plan = content::plan_install(&state, id.clone(), provider, versions[0].id.clone())
            .await
            .unwrap();
        seen.push(json(&plan));
        let events: Arc<Mutex<Vec<ContentEvent>>> = Arc::default();
        let sink = events.clone();
        content::install(
            &state,
            plan.plan_id,
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .unwrap();
        let start = Instant::now();
        while !events.lock().unwrap().iter().any(|e| {
            matches!(
                e,
                ContentEvent::Installed { .. } | ContentEvent::Failed { .. }
            )
        }) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "install timed out"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let events = events.lock().unwrap().clone();
        assert!(
            matches!(events.last(), Some(ContentEvent::Installed { .. })),
            "{events:?}"
        );
        seen.extend(events.iter().map(|e| json(e)));
    }
    seen.push(json(&content::list(&state, id.clone()).await.unwrap()));
    seen.push(json(
        &content::updates_check(&state, id.clone()).await.unwrap(),
    ));
    // The key is the test kit's fake one: the check below only means something if it was used.
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|r| r.headers.get("x-api-key").is_some_and(|v| v == TEST_KEY)));
    for s in &seen {
        assert!(!s.contains(TEST_KEY), "the CurseForge key leaked into: {s}");
    }
    seen
}

/// `serde_json::to_string` behind one object-safe call, for answers of different types.
mod erased {
    pub trait Ser {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap()
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_dto_or_event_contains_a_token() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    // accounts.json with an account whose tokens (in a secret store of their own) contain FAKE.
    let store = AccountStore::new(paths.accounts_file(), MemorySecretStore::default());
    store
        .save_session(&LoginSession {
            profile: Profile {
                id: "0123456789abcdef0123456789abcdef".into(),
                name: "Mira_K".into(),
            },
            xuid: "2535".into(),
            minecraft_token: Secret::new(FAKE),
            minecraft_expires_at: 1,
            refresh_token: Secret::new(format!("{FAKE}-refresh")),
        })
        .unwrap();
    // An instance whose file carries the fake token in fields the app does not know (at the top
    // level and inside "loader") and in its Java path, plus an unreadable one that quotes it.
    let folder = paths.instance("9.9");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("instance.json"),
        serde_json::json!({
            "format": 1, "name": "Mira_K world", "game": "9.9",
            "loader": {"kind": "fabric", "version": "0.99.0", "token": FAKE},
            "java": format!("C:\\{FAKE}\\javaw.exe"), "createdAt": 1, "notes": FAKE,
            "nested": {"deep": FAKE},
            "profile": {"id": "balanced", "revision": "r1", "appliedAt": 1, "token": FAKE,
                "skipped": [{"slot": "s", "title": "Mod", "reason": "notAvailable"}]}
        })
        .to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(paths.instance("broken")).unwrap();
    std::fs::write(
        paths.instance("broken").join("instance.json"),
        format!("{{ \"notes\": \"{FAKE}\" "),
    )
    .unwrap();
    let mut state = AppState::new(paths.clone(), Endpoints::default());
    // A restore below moves the previous state here, never to the real Recycle Bin.
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    state.trasher = Arc::new(move |p: &std::path::Path| {
        std::fs::rename(p, bin.join(p.file_name().unwrap()))?;
        Ok(())
    });

    let mut seen: Vec<String> = Vec::new();
    let list = instances_list_impl(&state).await.unwrap().instances;
    assert_eq!(list.len(), 2);
    assert!(
        list.iter().any(|i| i.profile.is_some()),
        "the profile is covered"
    );
    seen.push(serde_json::to_string(&list).unwrap());
    seen.push(
        serde_json::to_string(
            &hengst_desktop_lib::commands::settings::gpu_status_impl(&state).unwrap(),
        )
        .unwrap(),
    );
    seen.push(serde_json::to_string(&loader_kinds_impl()).unwrap());
    let accounts = state.accounts.list(&state.settings.get()).unwrap();
    seen.push(serde_json::to_string(&accounts).unwrap());
    seen.push(serde_json::to_string(&app_info_impl(&state)).unwrap());
    seen.push(serde_json::to_string(&SettingsDto::new(state.settings.get(), None)).unwrap());
    seen.push(
        serde_json::to_string(&JavaChoice::Chosen {
            version: "21.0.5".into(),
            settings: SettingsDto::new(state.settings.get(), None),
        })
        .unwrap(),
    );
    seen.extend(run_mock_login_with_token(LoginMethod::Browser).await);
    seen.extend(run_mock_login_with_token(LoginMethod::DeviceCode).await);
    seen.extend(run_mock_play_with_token().await);
    // A modpack whose index carries the fake token in fields the app does not know.
    let pack = dir.path().join("p.mrpack");
    {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::fs::File::create(&pack).unwrap());
        z.start_file(
            "modrinth.index.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let index = serde_json::json!({"formatVersion": 1, "game": "minecraft",
            "versionId": "1", "name": "Mira_K pack", "summary": FAKE, "token": FAKE,
            "files": [], "dependencies": {"minecraft": "1.21.11"}});
        z.write_all(index.to_string().as_bytes()).unwrap();
        z.finish().unwrap();
    }
    let choice =
        hengst_desktop_lib::commands::packs::preview_from(&state, Some(pack.clone())).unwrap();
    let preview = serde_json::to_string(&choice).unwrap();
    assert!(preview.contains("Mira_K pack"), "{preview}");
    assert!(!preview.contains("p.mrpack"), "no path: {preview}");
    seen.push(preview);
    // The Hengst mod: what the build offers and the state of the instance with the fake token.
    seen.push(
        serde_json::to_string(&hengst_desktop_lib::companion::offer(&state).unwrap()).unwrap(),
    );
    seen.push(
        serde_json::to_string(
            &hengst_desktop_lib::companion::status(&state, "9.9".into())
                .await
                .unwrap(),
        )
        .unwrap(),
    );
    // Measuring: the offer for the instance with the fake token and a refused start of it.
    seen.push(
        serde_json::to_string(
            &hengst_desktop_lib::bench::offer(&state, "9.9".into())
                .await
                .unwrap(),
        )
        .unwrap(),
    );
    let refused = hengst_desktop_lib::bench::start(
        &state,
        "9.9".into(),
        vec![hengst_desktop_lib::dto::profiles::ProfileIdDto::Vanilla],
        3,
        Arc::new(|_| {}),
    )
    .await
    .unwrap_err();
    seen.push(serde_json::to_string(&refused).unwrap());
    // Backups of the instance with the fake token: the events, the list and a restore.
    {
        use hengst_desktop_lib::commands::backups;
        use hengst_desktop_lib::dto::backups::BackupEvent;
        let events: Arc<Mutex<Vec<BackupEvent>>> = Arc::default();
        let sink = events.clone();
        backups::create(
            &state,
            "9.9".into(),
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .unwrap();
        let start = Instant::now();
        while !matches!(
            events.lock().unwrap().last(),
            Some(BackupEvent::Created { .. } | BackupEvent::Failed { .. })
        ) {
            assert!(start.elapsed() < Duration::from_secs(30), "no end");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for e in events.lock().unwrap().iter() {
            seen.push(serde_json::to_string(e).unwrap());
        }
        let list = backups::list(&state, "9.9".into()).await.unwrap();
        assert_eq!(list.len(), 1, "the backup is covered");
        seen.push(serde_json::to_string(&list).unwrap());
        let restored = backups::restore(&state, "9.9".into(), list[0].name.clone(), false)
            .await
            .unwrap();
        assert!(!restored.reset.is_empty(), "the Java path is covered");
        seen.push(serde_json::to_string(&restored).unwrap());
    }
    // The crash analysis of the instance, whose files quote the fake token in the shapes the
    // game and the launchers write it, and the exported report.
    {
        use hengst_desktop_lib::commands::crash;
        let folder = paths.instance("9.9");
        std::fs::create_dir_all(folder.join("logs")).unwrap();
        std::fs::create_dir_all(folder.join("crash-reports")).unwrap();
        std::fs::write(
            folder.join("logs").join("latest.log"),
            format!("[main/INFO]: --accessToken {FAKE} --version 9.9\n[main/ERROR]: java.lang.OutOfMemoryError: --accessToken {FAKE}"),
        )
        .unwrap();
        std::fs::write(
            folder.join("crash-reports").join("crash-2026-12-06_14.05.11-client.txt"),
            format!("---- Minecraft Crash Report ----\nDescription: session token:{FAKE}:aabb\n\njava.lang.IllegalStateException: token:{FAKE}:aabb"),
        )
        .unwrap();
        let report = crash::analyze(&state, "9.9".into()).await.unwrap();
        assert_eq!(report.sources.len(), 2, "the crash files are covered");
        seen.push(serde_json::to_string(&report).unwrap());
        let out = dir.path().join("crash-report.txt");
        let saved = crash::export_to(&state, "9.9".into(), Some(out.clone()), 1)
            .await
            .unwrap();
        seen.push(serde_json::to_string(&saved).unwrap());
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("Out of memory"), "the report is covered");
        seen.push(text);
    }
    // An import from a Prism instance whose settings, account file and log carry the fake token:
    // the source, the preview and the events of the import.
    {
        use hengst_desktop_lib::commands::import;
        use hengst_desktop_lib::dto::import::{ImportChoice, ImportEvent};
        let src = tempfile::tempdir().unwrap();
        let prism = src.path().join("Mira_K prism");
        std::fs::create_dir_all(prism.join("minecraft").join("logs")).unwrap();
        std::fs::write(
            prism.join("instance.cfg"),
            format!("name=Mira_K import\nJvmArgs=-Dtoken={FAKE}\nJavaPath=C:\\{FAKE}\\java.exe\nOverrideJavaLocation=true\n"),
        )
        .unwrap();
        std::fs::write(
            prism.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.11"}]}"#,
        )
        .unwrap();
        std::fs::write(prism.join("minecraft").join("options.txt"), "o").unwrap();
        std::fs::write(
            prism.join("minecraft").join("launcher_accounts.json"),
            format!("{{\"accessToken\": \"{FAKE}\"}}"),
        )
        .unwrap();
        std::fs::write(
            prism.join("minecraft").join("logs").join("latest.log"),
            format!("--accessToken {FAKE}"),
        )
        .unwrap();
        let choice = import::choose_from(&state, Some(prism)).unwrap();
        seen.push(serde_json::to_string(&choice).unwrap());
        let ImportChoice::Source { source } = choice else {
            panic!("{choice:?}");
        };
        let preview = import::preview(&state, source.source_id.clone(), None, None, None)
            .await
            .unwrap();
        assert_eq!(preview.dropped.len(), 2, "the settings are covered");
        assert_eq!(preview.skipped.len(), 2, "the skipped files are covered");
        seen.push(serde_json::to_string(&preview).unwrap());
        let events: Arc<Mutex<Vec<ImportEvent>>> = Arc::default();
        let sink = events.clone();
        import::start(
            &state,
            preview.preview_id.clone(),
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .unwrap();
        let start = Instant::now();
        while !matches!(
            events.lock().unwrap().last(),
            Some(ImportEvent::Imported { .. } | ImportEvent::Failed { .. })
        ) {
            assert!(start.elapsed() < Duration::from_secs(30), "no end");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let events = events.lock().unwrap().clone();
        assert!(
            matches!(events.last(), Some(ImportEvent::Imported { .. })),
            "the import is covered: {events:?}"
        );
        for e in &events {
            seen.push(serde_json::to_string(e).unwrap());
        }
    }
    // The server lists of the instance with the fake token, a ping of a local mock and a join of
    // it (its start fails before any download: no network).
    {
        state.game.set_preparer(Arc::new(|_| {
            Box::pin(async { Err(hengst_core::Error::UnknownVersion("9.9".into())) })
        }));
        use hengst_desktop_lib::commands::servers;
        use hengst_desktop_lib::dto::play::PlayEvent;
        use hengst_desktop_lib::dto::servers::PingEvent;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut got = [0u8; 512];
            let _ = sock.read(&mut got).await;
            let json = r#"{"description":"Mira_K server","players":{"max":20,"online":1}}"#;
            let mut packet = vec![json.len() as u8 + 2, 0, json.len() as u8];
            packet.extend(json.as_bytes());
            let _ = sock.write_all(&packet).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        let added = servers::favorite_add(&state, "Mira_K fav".into(), address.clone())
            .await
            .unwrap();
        seen.push(serde_json::to_string(&added).unwrap());
        seen.push(serde_json::to_string(&servers::favorites(&state).await.unwrap()).unwrap());
        seen.push(
            serde_json::to_string(&servers::list(&state, "9.9".into()).await.unwrap()).unwrap(),
        );
        let pings: Arc<Mutex<Vec<PingEvent>>> = Arc::default();
        let sink = pings.clone();
        servers::ping(
            &state,
            "9.9".into(),
            vec![address.clone()],
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .unwrap();
        let start = Instant::now();
        while pings.lock().unwrap().last() != Some(&PingEvent::Done) {
            assert!(start.elapsed() < Duration::from_secs(30), "no end");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pings = pings.lock().unwrap().clone();
        assert!(
            matches!(&pings[0], PingEvent::Answered { status, .. } if status.motd == ["Mira_K server"]),
            "the ping is covered: {pings:?}"
        );
        for e in &pings {
            seen.push(serde_json::to_string(e).unwrap());
        }
        let events: Arc<Mutex<Vec<PlayEvent>>> = Arc::default();
        let sink = events.clone();
        servers::join(
            &state,
            "9.9".into(),
            address,
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .unwrap();
        let start = Instant::now();
        while !matches!(
            events.lock().unwrap().last(),
            Some(PlayEvent::Failed { .. })
        ) {
            assert!(start.elapsed() < Duration::from_secs(30), "no end");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for e in events.lock().unwrap().iter() {
            seen.push(serde_json::to_string(e).unwrap());
        }
    }
    let shown = run_mock_skins_with_token().await;
    assert!(
        shown.iter().any(|s| s.contains("Mira_K cape")),
        "the skins are covered"
    );
    seen.extend(shown);
    let content = run_mock_content_with_key().await;
    assert!(
        content.iter().any(|s| s.contains("CF Mod 1001")),
        "CurseForge is covered"
    );
    seen.extend(content);
    for err in every_error_with_message_containing(FAKE) {
        seen.push(serde_json::to_string(&error_dto(&err)).unwrap());
    }
    assert!(seen.len() > 12);
    assert!(seen.iter().any(|s| s.contains("Mira_K")));
    assert!(seen.iter().any(|s| s.contains("FakeTokenPlayer")));
    assert!(
        seen.iter().any(|s| s.contains("Mira_K world")),
        "the instance row is covered"
    );
    for s in &seen {
        assert!(!s.contains(FAKE), "token leaked into: {s}");
    }
}
