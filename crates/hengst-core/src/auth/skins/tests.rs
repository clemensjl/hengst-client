use super::*;
use crate::auth::AuthError;
use crate::secret::Secret;
use crate::Error;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "mc-token-5e1f";
const UUID: &str = "069a79f444e94726a5befca90e38aaf5";
const CAPE: &str = "1981aad3-73b9-4b46-9ae8-7e1d8cbcc9f8";

fn account() -> Account {
    Account::microsoft("Steve".into(), UUID.into(), Secret::new(TOKEN), "1".into())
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

fn profile_json() -> serde_json::Value {
    json!({
        "id": UUID,
        "name": "Steve",
        "skins": [
            {"id": "6a6e65e5-76dd-4c3c-a625-162924514568", "state": "ACTIVE",
             "url": "https://textures.minecraft.net/texture/abc", "variant": "SLIM", "textureKey": "abc"},
            {"id": "11111111-2222-3333-4444-555555555555", "state": "INACTIVE",
             "url": "http://evil.example/x.png", "variant": "CLASSIC"}
        ],
        "capes": [
            {"id": CAPE, "state": "INACTIVE",
             "url": "https://textures.minecraft.net/texture/cape", "alias": "\u{feff}Migr\u{200b}ator\u{2028}\u{1b}[31m"},
            {"id": "../../x", "state": "ACTIVE", "url": "https://textures.minecraft.net/x", "alias": "Bad"}
        ]
    })
}

async fn server_with_profile() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/minecraft/profile"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(profile_json()))
        .mount(&server)
        .await;
    server
}

#[test]
fn skin_files_must_be_small_pngs_of_64_by_64_or_64_by_32() {
    let ok = SkinFile::from_bytes(png(64, 64)).unwrap();
    assert_eq!((ok.width, ok.height), (64, 64));
    assert!(SkinFile::from_bytes(png(64, 32)).is_ok());
    let mut big = png(64, 64);
    big.resize(MAX_SKIN_BYTES + 1, 0);
    let mut no_ihdr = png(64, 64);
    no_ihdr[12..16].copy_from_slice(b"tEXt");
    let mut short_ihdr = png(64, 64);
    short_ihdr[8..12].copy_from_slice(&12u32.to_be_bytes());
    for (bad, why) in [
        (png(32, 32), "32x32"),
        (png(128, 128), "128x128"),
        (png(64, 0), "64x0"),
        (big, "too large"),
        (no_ihdr, "IHDR not first"),
        (short_ihdr, "IHDR length"),
        (b"GIF89a".to_vec(), "no PNG"),
        (png(64, 64)[..20].to_vec(), "cut off"),
        (Vec::new(), "empty"),
    ] {
        assert!(
            matches!(SkinFile::from_bytes(bad), Err(Error::SkinInvalid(_))),
            "{why}"
        );
    }
}

#[test]
fn skin_files_are_read_with_a_size_limit_and_never_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("skin.png");
    std::fs::write(&good, png(64, 64)).unwrap();
    assert!(SkinFile::read(&good).is_ok());
    let large = dir.path().join("large.png");
    let mut bytes = png(64, 64);
    bytes.resize(10 * 1024 * 1024, 0);
    std::fs::write(&large, bytes).unwrap();
    assert!(matches!(SkinFile::read(&large), Err(Error::SkinInvalid(_))));
    assert!(SkinFile::read(&dir.path().join("missing.png")).is_err());
    assert!(SkinFile::read(dir.path()).is_err());
    #[cfg(windows)]
    {
        let link = dir.path().join("link.png");
        if std::os::windows::fs::symlink_file(&good, &link).is_ok() {
            assert!(SkinFile::read(&link).is_err());
        }
    }
}

#[test]
fn plain_http_texture_urls_of_the_texture_host_are_moved_to_https() {
    assert_eq!(
        texture(Some("http://textures.minecraft.net/texture/abc".into())).as_deref(),
        Some("https://textures.minecraft.net/texture/abc")
    );
    assert_eq!(
        texture(Some("https://textures.minecraft.net/texture/abc".into())).as_deref(),
        Some("https://textures.minecraft.net/texture/abc")
    );
    for foreign in [
        "http://textures.minecraft.net.evil.example/texture/abc",
        "http://textures.minecraft.net@evil.example/x",
        "HTTP://textures.minecraft.net/texture/abc",
        "http://evil.example/http://textures.minecraft.net/",
    ] {
        assert_eq!(texture(Some(foreign.into())), None, "{foreign}");
    }
}

#[tokio::test]
async fn the_profile_lists_skins_and_capes_and_hides_foreign_urls_and_odd_ids() {
    let server = server_with_profile().await;
    let p = Skins::new(server.uri()).profile(&account()).await.unwrap();
    assert_eq!(p.id, UUID);
    assert_eq!(p.name, "Steve");
    assert_eq!(p.skins.len(), 2);
    assert!(p.skins[0].active);
    assert_eq!(p.skins[0].variant, Variant::Slim);
    assert_eq!(
        p.skins[0].url.as_deref(),
        Some("https://textures.minecraft.net/texture/abc")
    );
    assert_eq!(p.skins[1].url, None);
    assert_eq!(p.skins[1].variant, Variant::Classic);
    // The cape with an unusable id is dropped; the alias is plain text.
    assert_eq!(p.capes.len(), 1);
    assert_eq!(p.capes[0].id, CAPE);
    assert!(!p.capes[0].active);
    assert_eq!(p.capes[0].alias.as_deref(), Some("Migrator[31m"));
}

#[tokio::test]
async fn upload_is_multipart_with_the_variant_and_the_token_only_in_the_header() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/minecraft/profile/skins"))
        .respond_with(ResponseTemplate::new(200).set_body_json(profile_json()))
        .expect(1)
        .mount(&server)
        .await;
    let file = SkinFile::from_bytes(png(64, 64)).unwrap();
    Skins::new(server.uri())
        .upload(&account(), &file, Variant::Slim)
        .await
        .unwrap();
    let reqs = server.received_requests().await.unwrap();
    let req = &reqs[0];
    assert_eq!(
        req.headers.get("authorization").unwrap(),
        &format!("Bearer {TOKEN}")
    );
    assert!(!req.url.as_str().contains(TOKEN));
    let ct = req.headers.get("content-type").unwrap().to_str().unwrap();
    let boundary = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
    let has = |needle: &[u8]| req.body.windows(needle.len()).any(|w| w == needle);
    assert!(has(
        b"Content-Disposition: form-data; name=\"variant\"\r\n\r\nslim\r\n"
    ));
    assert!(has(b"Content-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"));
    assert!(has(&png(64, 64)));
    assert!(req.body.ends_with(format!("--{boundary}--\r\n").as_bytes()));
    assert!(!has(TOKEN.as_bytes()));
}

#[tokio::test]
async fn reset_and_capes_send_the_documented_requests() {
    let server = MockServer::start().await;
    let ok = || ResponseTemplate::new(200).set_body_json(profile_json());
    Mock::given(method("DELETE"))
        .and(path("/minecraft/profile/skins/active"))
        .respond_with(ok())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/minecraft/profile/capes/active"))
        .and(body_json(json!({"capeId": CAPE})))
        .respond_with(ok())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/minecraft/profile/capes/active"))
        .respond_with(ok())
        .expect(1)
        .mount(&server)
        .await;
    let s = Skins::new(server.uri());
    s.reset(&account()).await.unwrap();
    s.show_cape(&account(), CAPE).await.unwrap();
    s.hide_cape(&account()).await.unwrap();
}

#[tokio::test]
async fn odd_cape_ids_and_offline_accounts_send_nothing() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(200).set_body_json(profile_json()))
        .expect(0)
        .mount(&server)
        .await;
    let s = Skins::new(server.uri());
    for id in ["", "../x", "a b", &"a".repeat(65), "x\u{0}"] {
        assert!(
            matches!(
                s.show_cape(&account(), id).await,
                Err(Error::SkinInvalid(_))
            ),
            "{id:?}"
        );
    }
    let offline = Account::offline("Dev");
    assert!(matches!(
        s.profile(&offline).await,
        Err(Error::SkinsNeedMicrosoft)
    ));
    let file = SkinFile::from_bytes(png(64, 64)).unwrap();
    assert!(matches!(
        s.upload(&offline, &file, Variant::Classic).await,
        Err(Error::SkinsNeedMicrosoft)
    ));
}

#[tokio::test]
async fn failures_map_to_clear_errors_without_the_token() {
    let cases: Vec<(ResponseTemplate, &str)> = vec![
        (ResponseTemplate::new(401), "401"),
        (ResponseTemplate::new(429), "429"),
        (ResponseTemplate::new(500), "500"),
        (
            ResponseTemplate::new(200).set_body_bytes(vec![b' '; 256 * 1024 + 1]),
            "large",
        ),
        (
            ResponseTemplate::new(200).set_body_json(json!({"id": "../x", "name": "Steve"})),
            "bad id",
        ),
        (
            ResponseTemplate::new(200).set_body_string(format!("not json {TOKEN}")),
            "no json",
        ),
        (
            ResponseTemplate::new(302).insert_header("location", "http://127.0.0.1:9/steal"),
            "redirect",
        ),
    ];
    for (resp, label) in cases {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(resp)
            .mount(&server)
            .await;
        let err = Skins::new(server.uri())
            .profile(&account())
            .await
            .unwrap_err();
        let shown = format!("{err} {err:?}");
        assert!(!shown.contains(TOKEN), "{label}: {shown}");
        match label {
            "401" => assert!(
                matches!(&err, Error::Auth(AuthError::LoginExpired { name }) if name == "Steve"),
                "{shown}"
            ),
            "429" => assert!(matches!(err, Error::SkinsRateLimited), "{shown}"),
            "500" => assert!(matches!(err, Error::Status { status: 500, .. }), "{shown}"),
            "redirect" => assert!(matches!(err, Error::Status { status: 302, .. }), "{shown}"),
            "large" => assert!(matches!(err, Error::TooLarge { .. }), "{shown}"),
            _ => assert!(
                matches!(err, Error::Auth(AuthError::BadResponse(_))),
                "{label}: {shown}"
            ),
        }
    }
}

#[tokio::test]
async fn the_service_is_reached_only_over_https_except_on_this_computer() {
    // Plain http to any other host is refused before a request is made.
    for base in ["http://example.invalid", "http://192.0.2.1:8080"] {
        let started = std::time::Instant::now();
        let err = Skins::new(base).profile(&account()).await.unwrap_err();
        let shown = format!("{err} {err:?}");
        assert!(!shown.contains(TOKEN), "{shown}");
        assert!(
            matches!(&err, Error::Http { source, .. } if source.is_builder()),
            "{base}: {shown}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }
    // Loopback stays allowed (the tests' mock services run there).
    let server = server_with_profile().await;
    let port = server.address().port();
    for base in [server.uri(), format!("http://localhost:{port}")] {
        Skins::new(base).profile(&account()).await.unwrap();
    }
}
