//! The skin commands on a temp data folder. The profile service and the texture host are one
//! wiremock server on 127.0.0.1; no other address is ever contacted.

use super::*;
use crate::accounts::Accounts;
use crate::commands::servers::base64;
use crate::dto::accounts::DEV_ACCOUNT_ID;
use crate::dto::error::{ErrorAction, ErrorCode};
use crate::dto::skins::{CapeDto, SkinDto};
use hengst_core::auth::flow::LoginSession;
use hengst_core::auth::store::{AccountStore, MemorySecretStore, SecretStore};
use hengst_core::auth::{unix_now, Profile};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use hengst_core::secret::Secret;
use hengst_testkit::PLAYER_A;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CAPE: &str = "1981aad3-73b9-4b46-9ae8-7e1d8cbcc9f8";
const OTHER_CAPE: &str = "2340c0e0-3a34-4d6c-a2c3-f1b9c1a3e3a1";

struct Shared(Arc<MemorySecretStore>);

impl SecretStore for Shared {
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

struct Fx {
    dir: tempfile::TempDir,
    state: AppState,
    server: MockServer,
    store: AccountStore<Shared>,
}

/// A PNG with a valid signature and IHDR chunk (the image data is not looked at).
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(13u32.to_be_bytes());
    out.extend(b"IHDR");
    out.extend(width.to_be_bytes());
    out.extend(height.to_be_bytes());
    out.extend([8, 6, 0, 0, 0]);
    out.extend([0, 0, 0, 0]);
    out.extend(0u32.to_be_bytes());
    out.extend(b"IEND");
    out.extend([0xae, 0x42, 0x60, 0x82]);
    out
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64(bytes))
}

fn bearer() -> String {
    format!("Bearer {}", PLAYER_A.minecraft_token)
}

/// A signed-in Microsoft account (`PLAYER_A`, its token valid for a day: no renewal).
async fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let secrets = Arc::new(MemorySecretStore::default());
    let accounts = Accounts::new(
        &paths,
        Box::new(Shared(secrets.clone())),
        None,
        Arc::new(|_| Err(())),
    );
    let mut state = AppState::with_accounts(paths.clone(), Endpoints::default(), accounts);
    let server = MockServer::start().await;
    state.skins = Arc::new(SkinService::new(
        format!("{}/api", server.uri()),
        format!("{}/textures/", server.uri()),
    ));
    let store = AccountStore::new(paths.accounts_file(), Shared(secrets));
    store
        .save_session(&LoginSession {
            profile: Profile {
                id: PLAYER_A.uuid.into(),
                name: PLAYER_A.name.into(),
            },
            xuid: PLAYER_A.xuid(),
            minecraft_token: Secret::new(PLAYER_A.minecraft_token),
            minecraft_expires_at: unix_now() + 86_400,
            refresh_token: Secret::new(PLAYER_A.refresh_token),
        })
        .unwrap();
    Fx {
        dir,
        state,
        server,
        store,
    }
}

fn texture_url(name: &str) -> String {
    format!("https://textures.minecraft.net/texture/{name}")
}

fn profile_json(skins: serde_json::Value, capes: serde_json::Value) -> serde_json::Value {
    json!({ "id": PLAYER_A.uuid, "name": PLAYER_A.name, "skins": skins, "capes": capes })
}

fn active_slim_skin() -> serde_json::Value {
    json!([
        {"id": "6a6e65e5-76dd-4c3c-a625-162924514568", "state": "ACTIVE",
         "url": texture_url("skin1"), "variant": "SLIM"},
        {"id": "11111111-2222-3333-4444-555555555555", "state": "INACTIVE",
         "url": texture_url("old"), "variant": "CLASSIC"}
    ])
}

impl Fx {
    fn id(&self) -> String {
        PLAYER_A.uuid.to_string()
    }

    /// The profile service answers `route` with `method` and `answer`, only with the token.
    async fn api(&self, verb: &str, route: &str, answer: ResponseTemplate) {
        Mock::given(method(verb))
            .and(path(format!("/api/minecraft/profile{route}")))
            .and(header("Authorization", bearer().as_str()))
            .respond_with(answer)
            .mount(&self.server)
            .await;
    }

    async fn texture(&self, name: &str, answer: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path(format!("/textures/texture/{name}")))
            .respond_with(answer)
            .mount(&self.server)
            .await;
    }

    async fn requests(&self) -> Vec<wiremock::Request> {
        self.server.received_requests().await.unwrap()
    }
}

fn ok_json(v: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(v)
}

fn png_answer(bytes: Vec<u8>) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("Content-Type", "image/png")
        .set_body_bytes(bytes)
}

#[test]
fn texture_source_maps_only_the_texture_host_onto_the_base() {
    let base = "http://127.0.0.1:1/textures/";
    assert_eq!(
        texture_source(base, "https://textures.minecraft.net/texture/ab12").as_deref(),
        Some("http://127.0.0.1:1/textures/texture/ab12")
    );
    for refused in [
        "http://textures.minecraft.net/texture/ab12",
        "https://textures.minecraft.net.evil.example/texture/ab12",
        "https://evil.example/texture/ab12",
        "https://textures.minecraft.net/",
        "https://textures.minecraft.net//evil.example/x",
        "https://textures.minecraft.net/texture/../x",
        "https://textures.minecraft.net/texture/a?b=1",
        "https://textures.minecraft.net/texture/a#b",
        "https://textures.minecraft.net/texture/a%2F..",
        "https://textures.minecraft.net/texture/a b",
        "https://textures.minecraft.net/texture/a\\b",
    ] {
        assert_eq!(texture_source(base, refused), None, "{refused}");
    }
    let long = format!("https://textures.minecraft.net/{}", "a".repeat(300));
    assert_eq!(texture_source(base, &long), None);
}

#[test]
fn texture_ok_takes_pngs_of_the_sizes_of_their_kind() {
    assert!(texture_ok(&png(64, 64), TextureKind::Skin));
    assert!(texture_ok(&png(64, 32), TextureKind::Skin));
    assert!(!texture_ok(&png(128, 128), TextureKind::Skin));
    assert!(!texture_ok(&png(64, 16), TextureKind::Skin));
    assert!(texture_ok(&png(64, 32), TextureKind::Cape));
    assert!(!texture_ok(&png(64, 64), TextureKind::Cape));
    assert!(!texture_ok(b"GIF89a not a png at all", TextureKind::Skin));
    assert!(!texture_ok(&png(64, 64)[..20], TextureKind::Skin));
    let mut big = png(64, 64);
    big.resize(MAX_TEXTURE_BYTES + 1, 0);
    assert!(!texture_ok(&big, TextureKind::Skin));
}

#[tokio::test]
async fn profile_shows_the_active_skin_and_the_capes_with_checked_textures() {
    let fx = fixture().await;
    let capes = json!([
        {"id": CAPE, "state": "ACTIVE", "url": texture_url("cape1"), "alias": "Migrator"},
        {"id": OTHER_CAPE, "state": "INACTIVE", "url": texture_url("cape2"), "alias": "Vanilla"},
        {"id": "33333333-3333-3333-3333-333333333333", "state": "INACTIVE",
         "url": texture_url("moved"), "alias": "Moved"}
    ]);
    fx.api("GET", "", ok_json(profile_json(active_slim_skin(), capes)))
        .await;
    fx.texture("skin1", png_answer(png(64, 64))).await;
    fx.texture("cape1", png_answer(png(64, 32))).await;
    // A cape texture of the wrong size and one that redirects: shown without a texture.
    fx.texture("cape2", png_answer(png(64, 64))).await;
    fx.texture(
        "moved",
        ResponseTemplate::new(302).insert_header(
            "Location",
            format!("{}/textures/texture/elsewhere", fx.server.uri()),
        ),
    )
    .await;
    fx.texture("elsewhere", png_answer(png(64, 32))).await;

    let dto = profile(&fx.state, fx.id()).await.unwrap();
    assert_eq!(dto.name, "E2EPlayer");
    assert_eq!(
        dto.skin,
        Some(SkinDto {
            variant: SkinVariantDto::Slim,
            texture: Some(data_url(&png(64, 64))),
        })
    );
    assert_eq!(
        dto.capes,
        vec![
            CapeDto {
                id: CAPE.into(),
                alias: Some("Migrator".into()),
                active: true,
                texture: Some(data_url(&png(64, 32))),
            },
            CapeDto {
                id: OTHER_CAPE.into(),
                alias: Some("Vanilla".into()),
                active: false,
                texture: None,
            },
            CapeDto {
                id: "33333333-3333-3333-3333-333333333333".into(),
                alias: Some("Moved".into()),
                active: false,
                texture: None,
            },
        ]
    );
    let requests = fx.requests().await;
    for r in &requests {
        let p = r.url.path();
        if p.starts_with("/textures/") {
            // The texture host never gets the token, and a redirect is never followed.
            assert!(!r.headers.contains_key("authorization"), "{p}");
            assert_ne!(p, "/textures/texture/elsewhere");
        } else {
            assert_eq!(p, "/api/minecraft/profile");
        }
    }
    // The old, inactive skin's texture is not fetched.
    assert!(!requests
        .iter()
        .any(|r| r.url.path() == "/textures/texture/old"));
}

#[tokio::test]
async fn an_account_without_a_skin_shows_the_default_and_no_capes() {
    let fx = fixture().await;
    fx.api("GET", "", ok_json(profile_json(json!([]), json!([]))))
        .await;
    let dto = profile(&fx.state, fx.id()).await.unwrap();
    assert_eq!(dto.skin, None);
    assert!(dto.capes.is_empty());
}

#[tokio::test]
async fn a_texture_that_does_not_load_leaves_only_the_texture_out() {
    let fx = fixture().await;
    fx.api(
        "GET",
        "",
        ok_json(profile_json(active_slim_skin(), json!([]))),
    )
    .await;
    let mut big = png(64, 64);
    big.resize(MAX_TEXTURE_BYTES + 10, 0);
    fx.texture("skin1", png_answer(big)).await;
    let dto = profile(&fx.state, fx.id()).await.unwrap();
    assert_eq!(
        dto.skin,
        Some(SkinDto {
            variant: SkinVariantDto::Slim,
            texture: None,
        })
    );
}

#[tokio::test]
async fn the_development_account_and_unknown_ids_are_refused_before_any_request() {
    let fx = fixture().await;
    let dev = profile(&fx.state, DEV_ACCOUNT_ID.into()).await.unwrap_err();
    assert_eq!(dev.code, ErrorCode::SkinsNeedMicrosoft);
    for id in ["ffffffffffffffffffffffffffffffff", "E2EPlayer", "..\\x", ""] {
        let err = profile(&fx.state, id.into()).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::AccountNotFound, "{id}");
    }
    let err = reset(&fx.state, DEV_ACCOUNT_ID.into()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::SkinsNeedMicrosoft);
    assert!(fx.requests().await.is_empty());
}

#[tokio::test]
async fn an_account_that_must_sign_in_again_is_refused_with_sign_in() {
    let fx = fixture().await;
    fx.store.mark_sign_in_required(PLAYER_A.uuid).unwrap();
    let err = profile(&fx.state, fx.id()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::LoginExpired);
    assert_eq!(err.action, Some(ErrorAction::SignIn));
    assert_eq!(
        err.params.get("name").map(String::as_str),
        Some("E2EPlayer")
    );
    assert!(fx.requests().await.is_empty());
}

#[tokio::test]
async fn service_refusals_map_to_their_codes_without_the_token() {
    for (status, code, action) in [
        (429, ErrorCode::SkinsRateLimited, Some(ErrorAction::Retry)),
        (401, ErrorCode::LoginExpired, Some(ErrorAction::SignIn)),
        (500, ErrorCode::ServerError, Some(ErrorAction::Retry)),
    ] {
        let fx = fixture().await;
        fx.api("GET", "", ResponseTemplate::new(status)).await;
        let err = profile(&fx.state, fx.id()).await.unwrap_err();
        assert_eq!(err.code, code, "{status}");
        assert_eq!(err.action, action, "{status}");
        let json = serde_json::to_string(&err).unwrap();
        assert!(!json.contains(PLAYER_A.minecraft_token), "{json}");
    }
}

#[tokio::test]
async fn a_picked_file_is_checked_and_previewed_from_its_own_bytes() {
    let fx = fixture().await;
    assert_eq!(pick_from(&fx.state, None).unwrap(), SkinChoice::Cancelled);
    let file = fx.dir.path().join("Mira_K skin.png");
    std::fs::write(&file, png(64, 64)).unwrap();
    let choice = pick_from(&fx.state, Some(file.clone())).unwrap();
    let SkinChoice::Picked { pick } = &choice else {
        panic!("not picked: {choice:?}");
    };
    assert_eq!(pick.preview_id.len(), 32);
    assert!(pick.preview_id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(pick.texture, data_url(&png(64, 64)));
    assert_eq!((pick.width, pick.height), (64, 64));
    // The path stays in Rust.
    let json = serde_json::to_string(&choice).unwrap();
    assert!(!json.contains("Mira_K"), "{json}");

    std::fs::write(&file, png(64, 16)).unwrap();
    let err = pick_from(&fx.state, Some(file.clone())).unwrap_err();
    assert_eq!(err.code, ErrorCode::SkinInvalid);
    assert!(err.detail.contains("64 x 64"), "{}", err.detail);
    let mut big = png(64, 64);
    big.resize(25 * 1024, 0);
    std::fs::write(&file, big).unwrap();
    let err = pick_from(&fx.state, Some(file.clone())).unwrap_err();
    assert_eq!(err.code, ErrorCode::SkinInvalid);
    let err = pick_from(&fx.state, Some(fx.dir.path().join("missing.png"))).unwrap_err();
    assert_eq!(err.code, ErrorCode::FileSystem);
    assert!(!err.detail.contains(&*fx.dir.path().to_string_lossy()));
    assert!(fx.requests().await.is_empty());
}

#[tokio::test]
async fn upload_sends_the_picked_bytes_with_the_model_and_keeps_the_pick_until_it_worked() {
    let fx = fixture().await;
    let file = fx.dir.path().join("skin.png");
    let mut bytes = png(64, 32);
    bytes.extend(b"pixels-of-the-picked-file");
    // The core reads only the header: the extra bytes travel along unchanged.
    std::fs::write(&file, &bytes).unwrap();
    let SkinChoice::Picked { pick } = pick_from(&fx.state, Some(file.clone())).unwrap() else {
        panic!("not picked");
    };
    // The file changes after the pick: the checked bytes of the pick are uploaded.
    std::fs::write(&file, png(64, 64)).unwrap();
    Mock::given(method("POST"))
        .and(path("/api/minecraft/profile/skins"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .mount(&fx.server)
        .await;
    let answer = profile_json(
        json!([{"id": "6a6e65e5-76dd-4c3c-a625-162924514568", "state": "ACTIVE",
                "url": texture_url("new"), "variant": "SLIM"}]),
        json!([]),
    );
    fx.api("POST", "/skins", ok_json(answer)).await;
    fx.texture("new", png_answer(png(64, 32))).await;

    let err = upload(
        &fx.state,
        fx.id(),
        pick.preview_id.clone(),
        SkinVariantDto::Slim,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::SkinsRateLimited);
    let dto = upload(
        &fx.state,
        fx.id(),
        pick.preview_id.clone(),
        SkinVariantDto::Slim,
    )
    .await
    .unwrap();
    assert_eq!(
        dto.skin,
        Some(SkinDto {
            variant: SkinVariantDto::Slim,
            texture: Some(data_url(&png(64, 32))),
        })
    );
    let posted: Vec<_> = fx
        .requests()
        .await
        .into_iter()
        .filter(|r| r.method.as_str() == "POST")
        .collect();
    assert_eq!(posted.len(), 2);
    let body = &posted[1].body;
    let has = |needle: &[u8]| body.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"name=\"variant\"\r\n\r\nslim\r\n"));
    assert!(has(&bytes));
    // Used up once it worked.
    let err = upload(&fx.state, fx.id(), pick.preview_id, SkinVariantDto::Slim)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
}

#[tokio::test]
async fn an_unknown_preview_is_refused_before_any_request() {
    let fx = fixture().await;
    let err = upload(&fx.state, fx.id(), "nope".into(), SkinVariantDto::Classic)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert_eq!(
        err.params.get("field").map(String::as_str),
        Some("previewId")
    );
    assert!(fx.requests().await.is_empty());
}

#[tokio::test]
async fn reset_and_the_cape_choice_call_their_routes() {
    let fx = fixture().await;
    let no_cape = profile_json(json!([]), json!([{"id": CAPE, "state": "INACTIVE"}]));
    let with_cape = profile_json(
        json!([]),
        json!([{"id": CAPE, "state": "ACTIVE", "alias": "Migrator"}]),
    );
    fx.api("DELETE", "/skins/active", ok_json(no_cape.clone()))
        .await;
    fx.api("DELETE", "/capes/active", ok_json(no_cape)).await;
    Mock::given(method("PUT"))
        .and(path("/api/minecraft/profile/capes/active"))
        .and(header("Authorization", bearer().as_str()))
        .and(body_json(json!({ "capeId": CAPE })))
        .respond_with(ok_json(with_cape))
        .mount(&fx.server)
        .await;

    let dto = reset(&fx.state, fx.id()).await.unwrap();
    assert_eq!(dto.skin, None);
    let dto = show_cape(&fx.state, fx.id(), CAPE.into()).await.unwrap();
    assert!(dto.capes[0].active);
    assert_eq!(dto.capes[0].alias.as_deref(), Some("Migrator"));
    let dto = hide_cape(&fx.state, fx.id()).await.unwrap();
    assert!(!dto.capes[0].active);
    assert_eq!(fx.requests().await.len(), 3);

    let err = show_cape(&fx.state, fx.id(), "../x".into())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::SkinInvalid);
    assert_eq!(fx.requests().await.len(), 3);
}
