use super::*;
use crate::content::book::{self, Book, BookEntry};
use crate::content::Provider;
use crate::instances::{create, InstanceLoader, NewInstance};
use serde_json::{json, Value};

const VALID: &str = include_str!("../../tests/fixtures/companion/valid.json");

fn valid() -> Value {
    serde_json::from_str(VALID).unwrap()
}

fn parse(v: &Value) -> Result<Manifest> {
    Manifest::from_json(&v.to_string())
}

fn refused(v: &Value) -> String {
    match parse(v) {
        Err(Error::CompanionData(why)) => why,
        other => panic!("expected CompanionData, got {other:?}"),
    }
}

/// The fixture with entry 0's `key` set to `value`.
fn with_entry(key: &str, value: Value) -> Value {
    let mut v = valid();
    v["entries"][0][key] = value;
    v
}

const URL0: &str =
    "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar";

#[test]
fn shipped_manifest_parses_and_validates() {
    let m = Manifest::shipped().unwrap();
    parse_version(m.mod_version()).unwrap();
    for e in m.entries() {
        assert!(bench::SUPPORTED.contains(&(e.game.as_str(), e.loader)));
        assert_eq!(e.file, file_name(m.mod_version(), &e.game));
        check_url(&e.url, m.mod_version(), &e.file).unwrap();
        assert_eq!(m.entry(&e.game, e.loader), Some(e));
    }
}

#[test]
fn valid_fixture_parses() {
    let m = parse(&valid()).unwrap();
    assert_eq!(m.mod_version(), "0.9.0");
    assert_eq!(m.entries().len(), 3);
    let e = m.entry("1.8.9", LoaderKind::LegacyFabric).unwrap();
    assert_eq!(e.file, "hengst-mod-0.9.0+1.8.9.jar");
    assert_eq!(e.api, "9CJED7xi");
    assert!(m.entry("1.8.9", LoaderKind::Fabric).is_none());
    assert!(m.entry("1.21.10", LoaderKind::Fabric).is_none());
}

#[test]
fn foreign_host_is_refused() {
    for url in [
        "https://github.com.evil.example/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://evil.example/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://objects.githubusercontent.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://raw.githubusercontent.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        // Another repository or owner on the right host.
        "https://github.com/someone/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/clemensjl/other/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        // Userinfo, port, case, encoding, query, fragment, extra segments.
        "https://user@github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com@evil.example/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com:443/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://GitHub.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com./clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/Clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0%2B1.21.11.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar?x=1",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar#x",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/../mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/x/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0//hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com\\clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        " https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
    ] {
        refused(&with_entry("url", url.into()));
        assert!(check_url(url, "0.9.0", "hengst-mod-0.9.0+1.21.11.jar").is_err(), "{url}");
    }
    check_url(URL0, "0.9.0", "hengst-mod-0.9.0+1.21.11.jar").unwrap();
}

#[test]
fn http_is_refused() {
    for url in [
        "http://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "HTTPS://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        "file:///C:/hengst-mod-0.9.0+1.21.11.jar",
        "//github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
    ] {
        refused(&with_entry("url", url.into()));
    }
}

#[test]
fn url_must_name_the_tag_and_file() {
    for url in [
        // Another tag than the manifest's version.
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.8.0/hengst-mod-0.9.0+1.21.11.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
        // Another file than the entry's.
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+26.3.jar",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/",
        "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0",
    ] {
        refused(&with_entry("url", url.into()));
    }
    // The file name follows the version and game exactly.
    for file in [
        "hengst-mod-0.8.0+1.21.11.jar",
        "hengst-mod-0.9.0+26.3.jar",
        "Hengst-mod-0.9.0+1.21.11.jar",
        "hengst-mod-0.9.0+1.21.11.JAR",
        "hengst-0.9.0+1.21.11.jar",
    ] {
        let mut v = with_entry("file", file.into());
        v["entries"][0]["url"] = format!(
            "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/{file}"
        )
        .into();
        refused(&v);
    }
    // The version itself: plain numbers, as in a tag.
    for version in [
        "0.9",
        "v0.9.0",
        "0.09.0",
        "0.9.0-rc1",
        "0.9.0 ",
        "99999999999.0.0",
        "",
    ] {
        let mut v = valid();
        v["modVersion"] = version.into();
        refused(&v);
    }
}

#[test]
fn bad_hash_is_refused() {
    for hash in [
        "a".repeat(127),
        "a".repeat(129),
        "A".repeat(128),
        "g".repeat(128),
        format!("{} ", "a".repeat(127)),
        String::new(),
    ] {
        refused(&with_entry("sha512", hash.into()));
    }
    let mut v = valid();
    v["entries"][0].as_object_mut().unwrap().remove("sha512");
    refused(&v);
    refused(&with_entry("sha512", Value::Null));
}

#[test]
fn other_bad_data_is_refused() {
    refused(&with_entry("size", 0.into()));
    refused(&with_entry(
        "size",
        (crate::download::MAX_FILE_BYTES as u64 + 1).into(),
    ));
    refused(&with_entry("api", "../x".into()));
    refused(&with_entry("api", "".into()));
    let mut v = valid();
    v["schema"] = 2.into();
    refused(&v);
    let mut v = valid();
    v["extra"] = true.into();
    refused(&v);
    let mut v = valid();
    v["entries"][0]["mirror"] = "https://evil.example/x.jar".into();
    refused(&v);
    // Larger than any real manifest: not parsed.
    let big = format!("{}{}", " ".repeat(MAX_MANIFEST_BYTES + 1), VALID);
    assert!(matches!(
        Manifest::from_json(&big),
        Err(Error::CompanionData(_))
    ));
    assert!(matches!(
        Manifest::from_json("not json"),
        Err(Error::CompanionData(_))
    ));
}

#[test]
fn unsupported_pair_is_refused() {
    for (game, loader) in [
        ("1.21.10", "fabric"),
        ("1.8.9", "fabric"),
        ("1.21.11", "quilt"),
        ("26.3", "neoforge"),
    ] {
        let mut v = with_entry("game", game.into());
        v["entries"][0]["loader"] = loader.into();
        v["entries"][0]["file"] = format!("hengst-mod-0.9.0+{game}.jar").into();
        v["entries"][0]["url"] = format!(
            "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+{game}.jar"
        )
        .into();
        refused(&v);
    }
    // The same pair twice.
    let mut v = valid();
    let first = v["entries"][0].clone();
    v["entries"].as_array_mut().unwrap().push(first);
    refused(&v);
}

#[test]
fn error_text_quotes_no_file_content() {
    // Not a valid value for any field (a dot is no part of an API mod id either).
    let marker = "SECRET.MARKER.123";
    let cases = [
        with_entry(
            "url",
            format!("https://{marker}.example/hengst-mod-0.9.0+1.21.11.jar").into(),
        ),
        with_entry("sha512", marker.into()),
        with_entry("game", marker.into()),
        with_entry("api", marker.into()),
        with_entry("size", marker.into()),
        {
            let mut v = valid();
            v[marker] = 1.into();
            v
        },
        {
            let mut v = valid();
            v["modVersion"] = marker.into();
            v
        },
    ];
    for v in cases {
        let err = parse(&v).unwrap_err().to_string();
        assert!(!err.contains(marker), "{err}");
        assert!(!err.contains("SECRET"), "{err}");
    }
    let err = check_url(&format!("https://{marker}/x"), "0.9.0", "x.jar")
        .unwrap_err()
        .to_string();
    assert!(!err.contains(marker), "{err}");
}

#[test]
fn versions_compare_by_number() {
    assert!(newer("0.10.0", "0.9.0"));
    assert!(newer("1.0.0", "0.99.99"));
    assert!(newer("0.9.1", "0.9.0"));
    assert!(!newer("0.9.0", "0.9.0"));
    assert!(!newer("0.9.0", "0.10.0"));
    assert_eq!(parse_version("0.10.2"), Some((0, 10, 2)));
    assert_eq!(parse_version("0.1"), None);
    assert_eq!(parse_version("01.0.0"), None);
}

#[test]
fn provider_companion_has_its_names() {
    assert_eq!(Provider::Companion.to_string(), "Hengst Client");
    assert_eq!(
        serde_json::to_value(Provider::Companion).unwrap(),
        json!("companion")
    );
}

struct Fixture {
    _tmp: tempfile::TempDir,
    paths: Paths,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("root"));
        std::fs::create_dir_all(paths.root()).unwrap();
        Self { _tmp: tmp, paths }
    }

    fn instance(&self, game: &str, loader: Option<LoaderKind>) -> String {
        create(
            &self.paths,
            &NewInstance {
                name: format!("I {game} {loader:?}"),
                game: game.into(),
                loader: loader.map(|kind| InstanceLoader {
                    kind,
                    version: None,
                }),
            },
            0,
        )
        .unwrap()
        .id
    }

    /// A companion book entry of `version`, its file in `mods/` (switched off if `!enabled`).
    fn seed(&self, id: &str, game: &str, version: &str, enabled: bool) {
        let dir = self.paths.instance(id);
        let mods = dir.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let name = file_name(version, game);
        let on_disk = if enabled {
            name.clone()
        } else {
            format!("{name}.disabled")
        };
        std::fs::write(mods.join(on_disk), b"PK").unwrap();
        let mut b = Book::default();
        b.entries.push(BookEntry {
            provider: Provider::Companion,
            project_id: PROJECT_ID.into(),
            version_id: version.into(),
            title: TITLE.into(),
            file_name: name,
            sha1: None,
            sha512: Some("a".repeat(128)),
            enabled,
            explicit: true,
            installed_at: 1,
            requires: vec![],
            published: None,
        });
        book::write(&dir, id, &b).unwrap();
    }
}

#[test]
fn status_of_vanilla_and_quilt_is_unsupported() {
    let fx = Fixture::new();
    let m = parse(&valid()).unwrap();
    for (game, loader) in [
        ("1.21.11", None),
        ("1.21.11", Some(LoaderKind::Quilt)),
        ("1.8.9", Some(LoaderKind::Fabric)),
        ("1.21.10", Some(LoaderKind::Fabric)),
    ] {
        let id = fx.instance(game, loader);
        assert_eq!(status(&fx.paths, &id, &m).unwrap(), Status::Unsupported);
    }
    // A supported pair the manifest has no file for (the shipped one before the first release).
    let id = fx.instance("26.3", Some(LoaderKind::Fabric));
    let empty = Manifest::from_json(r#"{"schema":1,"modVersion":"0.1.0","entries":[]}"#).unwrap();
    assert_eq!(status(&fx.paths, &id, &empty).unwrap(), Status::Unsupported);
    assert_eq!(status(&fx.paths, &id, &m).unwrap(), Status::Available);
}

#[test]
fn status_reads_the_book_entry() {
    let fx = Fixture::new();
    let m = parse(&valid()).unwrap();
    let id = fx.instance("1.21.11", Some(LoaderKind::Fabric));
    assert_eq!(status(&fx.paths, &id, &m).unwrap(), Status::Available);
    fx.seed(&id, "1.21.11", "0.9.0", true);
    assert_eq!(
        status(&fx.paths, &id, &m).unwrap(),
        Status::Installed {
            version: "0.9.0".into(),
            enabled: true
        }
    );
    let off = fx.instance("1.8.9", Some(LoaderKind::LegacyFabric));
    fx.seed(&off, "1.8.9", "0.9.0", false);
    assert_eq!(
        status(&fx.paths, &off, &m).unwrap(),
        Status::Installed {
            version: "0.9.0".into(),
            enabled: false
        }
    );
    // A jar of that name without a book entry is no companion install.
    let manual = fx.instance("26.3", Some(LoaderKind::Fabric));
    let mods = fx.paths.instance(&manual).join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("hengst-mod-0.9.0+26.3.jar"), b"PK").unwrap();
    assert_eq!(status(&fx.paths, &manual, &m).unwrap(), Status::Available);
}

#[test]
fn newer_manifest_version_is_an_update() {
    let fx = Fixture::new();
    let m = parse(&valid()).unwrap();
    let id = fx.instance("26.3", Some(LoaderKind::Fabric));
    fx.seed(&id, "26.3", "0.8.0", true);
    assert_eq!(
        status(&fx.paths, &id, &m).unwrap(),
        Status::UpdateAvailable {
            from: "0.8.0".into(),
            to: "0.9.0".into()
        }
    );
    // Numbers, not text: 0.10.0 is newer than the manifest's 0.9.0, no downgrade offered.
    let newer_id = fx.instance("1.21.11", Some(LoaderKind::Fabric));
    fx.seed(&newer_id, "1.21.11", "0.10.0", true);
    assert_eq!(
        status(&fx.paths, &newer_id, &m).unwrap(),
        Status::Installed {
            version: "0.10.0".into(),
            enabled: true
        }
    );
}

/// `update::check` never sends a companion entry's hash to Modrinth: there is no request at all
/// for a book with only the companion jar.
#[tokio::test]
async fn companion_entries_never_reach_the_modrinth_hash_lookup() {
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let fx = Fixture::new();
    let id = fx.instance("1.21.11", Some(LoaderKind::Fabric));
    fx.seed(&id, "1.21.11", "0.8.0", true);
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(0)
        .mount(&server)
        .await;
    let modrinth =
        crate::content::modrinth::Modrinth::new(crate::download::http_client(), server.uri());
    let curseforge = crate::content::curseforge::CurseForge::new(server.uri(), None);
    let found = crate::content::update::check(&fx.paths, &id, &modrinth, &curseforge)
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    server.verify().await;
}
