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

// L2: planning, installing, updating, removing. wiremock serves the jar (under the release path,
// reached through the crate-internal `plan_from`) and the API mod.

use crate::content::install::InstallPlan;
use crate::content::modrinth::Modrinth;
use crate::download::{http_client, sha1_hex, sha512_hex};
use crate::process::CancelFlag;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const RELEASE_PATH: &str = "/clemensjl/hengst-client/releases/download/mod-v";

fn jar_bytes(version: &str) -> Vec<u8> {
    format!("PK hengst {version}").into_bytes()
}

/// A trasher that moves the file into `bin` and records the calls.
struct Bin {
    dir: PathBuf,
    calls: Mutex<Vec<PathBuf>>,
}

impl Bin {
    fn new(fx: &Fixture) -> Self {
        let dir = fx.paths.root().join("bin");
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir,
            calls: Mutex::new(Vec::new()),
        }
    }
    fn trash(&self, p: &Path) -> Result<()> {
        assert!(p.is_absolute(), "{}", p.display());
        self.calls.lock().unwrap().push(p.to_path_buf());
        std::fs::rename(p, self.dir.join(p.file_name().unwrap()))?;
        Ok(())
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

struct Env {
    fx: Fixture,
    server: MockServer,
    id: String,
}

impl Env {
    /// A 1.21.11 Fabric instance; the mock serves Fabric API `fabric-api.jar`.
    async fn new() -> Self {
        let fx = Fixture::new();
        let id = fx.instance("1.21.11", Some(LoaderKind::Fabric));
        let server = MockServer::start().await;
        let env = Self { fx, server, id };
        let api = jar_bytes("api");
        Mock::given(method("GET"))
            .and(path("/v2/project/P7dR8mSH/version"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "id": "APIV0001", "project_id": "P7dR8mSH", "name": "Fabric API 0.1",
                "version_type": "release",
                "game_versions": ["1.21.11"], "loaders": ["fabric"],
                "date_published": "2099-01-01T00:00:00Z", "dependencies": [],
                "files": [{"hashes": {"sha1": sha1_hex(&api), "sha512": sha512_hex(&api)},
                    "url": format!("{}/files/fabric-api.jar", env.server.uri()),
                    "filename": "fabric-api.jar", "primary": true, "size": api.len()}]
            }])))
            .mount(&env.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/files/fabric-api.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(api))
            .mount(&env.server)
            .await;
        env
    }

    fn modrinth(&self) -> Modrinth {
        Modrinth::new(http_client(), self.server.uri())
    }

    fn prefix(&self) -> String {
        format!("{}{RELEASE_PATH}", self.server.uri())
    }

    fn mods(&self) -> PathBuf {
        self.fx.paths.instance(&self.id).join("mods")
    }

    /// Serves the jar of `version` and returns a manifest naming it with `hash` (its real
    /// SHA-512 when `None`).
    async fn release(&self, version: &str, hash: Option<String>) -> Manifest {
        let bytes = jar_bytes(version);
        let file = file_name(version, "1.21.11");
        Mock::given(method("GET"))
            .and(path(format!("{RELEASE_PATH}{version}/{file}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
            .mount(&self.server)
            .await;
        Manifest::from_json(
            &json!({"schema": 1, "modVersion": version, "entries": [{
                "game": "1.21.11", "loader": "fabric", "file": file, "size": bytes.len(),
                "sha512": hash.unwrap_or_else(|| sha512_hex(&bytes)),
                "url": format!("{URL_PREFIX}{version}/{file}"), "api": "P7dR8mSH"}]})
            .to_string(),
        )
        .unwrap()
    }

    async fn plan(&self, m: &Manifest) -> Result<CompanionPlan> {
        plan_from(
            &self.fx.paths,
            &self.id,
            m,
            &self.modrinth(),
            &self.prefix(),
        )
        .await
    }

    async fn install(
        &self,
        m: &Manifest,
        plan: &CompanionPlan,
        bin: &Bin,
    ) -> Result<Vec<BookEntry>> {
        install_from(
            &self.fx.paths,
            plan,
            m,
            &http_client(),
            &|p: &Path| bin.trash(p),
            Arc::new(|_| {}),
            &CancelFlag::new(),
            5,
            &self.prefix(),
        )
        .await
    }

    fn companion_entries(&self) -> Vec<BookEntry> {
        book::read(&self.fx.paths.instance(&self.id), &self.id)
            .unwrap()
            .entries
            .into_iter()
            .filter(|e| e.provider == Provider::Companion)
            .collect()
    }
}

fn jar_of(plan: &InstallPlan) -> &crate::content::install::PlannedFile {
    assert_eq!(plan.files.len(), 1);
    &plan.files[0]
}

#[tokio::test]
async fn plan_has_api_and_jar() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let p = env.plan(&m).await.unwrap();
    let api = p.api.as_ref().expect("API mod planned");
    assert_eq!(api.files.len(), 1);
    assert_eq!(api.files[0].version.project_id, "P7dR8mSH");
    assert_eq!(api.instance, env.id);
    let jar = jar_of(&p.jar);
    let e = m.entry("1.21.11", LoaderKind::Fabric).unwrap();
    assert_eq!(jar.version.provider, Provider::Companion);
    assert_eq!(jar.version.project_id, PROJECT_ID);
    assert_eq!(jar.version.id, "0.9.0");
    assert_eq!(jar.title, TITLE);
    assert!(jar.explicit);
    assert_eq!(jar.version.file.file_name, e.file);
    assert_eq!(jar.version.file.sha512.as_deref(), Some(e.sha512.as_str()));
    assert_eq!(jar.version.file.sha1, None);
    assert_eq!(jar.version.file.size, e.size);
    assert_eq!(
        jar.version.file.url.as_deref(),
        Some(format!("{}0.9.0/{}", env.prefix(), e.file).as_str())
    );
    // The public entry point downloads from the release address itself.
    let real = plan(&env.fx.paths, &env.id, &m, &env.modrinth())
        .await
        .unwrap();
    assert_eq!(
        jar_of(&real.jar).version.file.url.as_deref(),
        Some(e.url.as_str())
    );
    // The public install takes only release addresses: the mock plan is refused before any
    // download.
    let bin = Bin::new(&env.fx);
    let before = env.server.received_requests().await.unwrap().len();
    let r = install(
        &env.fx.paths,
        &p,
        &http_client(),
        &|p: &Path| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        5,
    )
    .await;
    // Compared with the shipped manifest (no entries until the first release): refused either
    // as not supported or as not the manifest's jar.
    assert!(
        matches!(
            r,
            Err(Error::CompanionData(_) | Error::CompanionUnsupported { .. })
        ),
        "{r:?}"
    );
    let mut forged = p.clone();
    forged.jar.files[0].version.provider = Provider::Modrinth;
    assert!(env.install(&m, &forged, &bin).await.is_err());
    assert_eq!(env.server.received_requests().await.unwrap().len(), before);
    // Installed: the jar and the API mod are in mods/ and in the book.
    let added = env.install(&m, &p, &bin).await.unwrap();
    assert_eq!(added.len(), 2);
    assert!(env.mods().join(&e.file).is_file());
    assert!(env.mods().join("fabric-api.jar").is_file());
    assert_eq!(
        status(&env.fx.paths, &env.id, &m).unwrap(),
        Status::Installed {
            version: "0.9.0".into(),
            enabled: true
        }
    );
}

#[tokio::test]
async fn unsupported_instance_has_no_plan() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let quilt = env.fx.instance("1.21.11", Some(LoaderKind::Quilt));
    let r = plan_from(&env.fx.paths, &quilt, &m, &env.modrinth(), &env.prefix()).await;
    assert!(
        matches!(r, Err(Error::CompanionUnsupported { .. })),
        "{r:?}"
    );
}

#[tokio::test]
async fn api_already_installed_is_not_planned() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    // In the book (from a profile).
    let dir = env.fx.paths.instance(&env.id);
    let mut b = Book::default();
    b.entries.push(BookEntry {
        provider: Provider::Modrinth,
        project_id: "P7dR8mSH".into(),
        version_id: "OLDAPI01".into(),
        title: "Fabric API".into(),
        file_name: "fabric-api-old.jar".into(),
        sha1: None,
        sha512: None,
        enabled: true,
        explicit: false,
        installed_at: 1,
        requires: vec![],
        published: None,
    });
    book::write(&dir, &env.id, &b).unwrap();
    assert!(env.plan(&m).await.unwrap().api.is_none());
    // As a file of the same name, added by hand (also switched off).
    book::write(&dir, &env.id, &Book::default()).unwrap();
    std::fs::create_dir_all(env.mods()).unwrap();
    std::fs::write(env.mods().join("fabric-api.jar.disabled"), b"PK").unwrap();
    assert!(env.plan(&m).await.unwrap().api.is_none());
}

#[tokio::test]
async fn install_goes_through_staging_and_hash_check() {
    let env = Env::new().await;
    let m = env.release("0.9.0", Some("0".repeat(128))).await;
    let p = env.plan(&m).await.unwrap();
    let bin = Bin::new(&env.fx);
    let r = env.install(&m, &p, &bin).await;
    assert!(r.is_err(), "{r:?}");
    let jar = env.mods().join(file_name("0.9.0", "1.21.11"));
    assert!(!jar.exists());
    assert!(env.companion_entries().is_empty());
    // Nothing left in staging either.
    let tmp = env.fx.paths.tmp();
    let left: Vec<_> = std::fs::read_dir(&tmp)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn install_refused_while_the_game_runs() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let p = env.plan(&m).await.unwrap();
    let _lock = crate::runlock::RunLock::acquire(
        &crate::runlock::run_lock_path(&env.fx.paths, &env.id).unwrap(),
    )
    .unwrap()
    .expect("run lock free");
    let bin = Bin::new(&env.fx);
    let r = env.install(&m, &p, &bin).await;
    assert!(matches!(r, Err(Error::InstanceRunning { .. })), "{r:?}");
    assert!(!env.mods().join(file_name("0.9.0", "1.21.11")).exists());
}

#[tokio::test]
async fn manual_copy_blocks_the_plan() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    std::fs::create_dir_all(env.mods()).unwrap();
    for name in [
        "hengst-mod-0.8.0+1.21.11.jar",
        "Hengst-Mod-0.9.0+1.21.11.jar.disabled",
        "hengst-mod-0.9.0+1.21.11.jar",
    ] {
        std::fs::write(env.mods().join(name), b"PK").unwrap();
        let r = env.plan(&m).await;
        match r {
            Err(Error::CompanionManualCopy { file }) => {
                assert!(file.to_lowercase().starts_with("hengst-mod-"), "{file}")
            }
            other => panic!("{name}: {other:?}"),
        }
        std::fs::remove_file(env.mods().join(name)).unwrap();
    }
    // Nothing else of that kind there: planned.
    env.plan(&m).await.unwrap();
}

#[tokio::test]
async fn address_is_checked_again_before_planning() {
    let env = Env::new().await;
    let good = env.release("0.9.0", None).await;
    let mut forged = good.clone();
    forged.entries[0].url = "https://evil.example/hengst-mod-0.9.0+1.21.11.jar".into();
    let r = env.plan(&forged).await;
    assert!(matches!(r, Err(Error::CompanionData(_))), "{r:?}");
    let mut forged = good.clone();
    forged.entries[0].file = "../hengst-mod-0.9.0+1.21.11.jar".into();
    assert!(env.plan(&forged).await.is_err());
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn update_replaces_the_old_jar_to_the_trash() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let old = env.release("0.8.0", None).await;
    env.install(&old, &env.plan(&old).await.unwrap(), &bin)
        .await
        .unwrap();
    let new = env.release("0.9.0", None).await;
    assert_eq!(
        status(&env.fx.paths, &env.id, &new).unwrap(),
        Status::UpdateAvailable {
            from: "0.8.0".into(),
            to: "0.9.0".into()
        }
    );
    let p = env.plan(&new).await.unwrap();
    assert!(p.api.is_none(), "the API mod is there already");
    env.install(&new, &p, &bin).await.unwrap();
    assert!(env.mods().join(file_name("0.9.0", "1.21.11")).is_file());
    assert!(!env.mods().join(file_name("0.8.0", "1.21.11")).exists());
    assert_eq!(bin.names(), [file_name("0.8.0", "1.21.11")]);
    let entries = env.companion_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].version_id, "0.9.0");
}

#[tokio::test]
async fn disabled_jar_stays_disabled_after_update() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let old = env.release("0.8.0", None).await;
    env.install(&old, &env.plan(&old).await.unwrap(), &bin)
        .await
        .unwrap();
    crate::content::install::set_enabled(
        &env.fx.paths,
        &env.id,
        &file_name("0.8.0", "1.21.11"),
        false,
    )
    .unwrap();
    let new = env.release("0.9.0", None).await;
    let added = env
        .install(&new, &env.plan(&new).await.unwrap(), &bin)
        .await
        .unwrap();
    let name = file_name("0.9.0", "1.21.11");
    assert!(!env.mods().join(&name).exists());
    assert!(env.mods().join(format!("{name}.disabled")).is_file());
    assert!(added.iter().all(|e| !e.enabled));
    assert_eq!(
        status(&env.fx.paths, &env.id, &new).unwrap(),
        Status::Installed {
            version: "0.9.0".into(),
            enabled: false
        }
    );
}

#[tokio::test]
async fn remove_uses_the_recycle_bin_callback() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let m = env.release("0.9.0", None).await;
    env.install(&m, &env.plan(&m).await.unwrap(), &bin)
        .await
        .unwrap();
    remove(&env.fx.paths, &env.id, &|p: &Path| bin.trash(p)).unwrap();
    let name = file_name("0.9.0", "1.21.11");
    assert_eq!(bin.calls.lock().unwrap().len(), 1);
    assert_eq!(bin.names(), std::slice::from_ref(&name));
    assert!(!env.mods().join(&name).exists());
    assert!(env.companion_entries().is_empty());
    // The API mod stays (other mods may need it).
    assert!(env.mods().join("fabric-api.jar").is_file());
    assert_eq!(
        status(&env.fx.paths, &env.id, &m).unwrap(),
        Status::Available
    );
    // Nothing to remove: an error, nothing moved.
    assert!(matches!(
        remove(&env.fx.paths, &env.id, &|p: &Path| bin.trash(p)),
        Err(Error::ContentNotFound { .. })
    ));
}

#[tokio::test]
async fn update_check_offers_the_manifest_version() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let old = env.release("0.8.0", None).await;
    env.install(&old, &env.plan(&old).await.unwrap(), &bin)
        .await
        .unwrap();
    let new = env.release("0.9.0", None).await;
    let found = update_candidates(&env.fx.paths, &env.id, &new).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file_name, file_name("0.8.0", "1.21.11"));
    assert_eq!(found[0].from_version, "0.8.0");
    assert_eq!(found[0].to.provider, Provider::Companion);
    assert_eq!(found[0].to.id, "0.9.0");
    // The same version: nothing.
    assert!(update_candidates(&env.fx.paths, &env.id, &old)
        .unwrap()
        .is_empty());
}

/// `update::apply` plans a companion candidate from the shipped manifest, never from the
/// candidate's own address: a forged one downloads nothing.
#[tokio::test]
async fn forged_update_candidate_is_refused() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let old = env.release("0.8.0", None).await;
    env.install(&old, &env.plan(&old).await.unwrap(), &bin)
        .await
        .unwrap();
    let before = env.server.received_requests().await.unwrap().len();
    let mut to = jar_of(
        &env.plan(&env.release("0.9.0", None).await)
            .await
            .unwrap()
            .jar,
    )
    .version
    .clone();
    to.file.url = Some(format!("{}/files/evil.jar", env.server.uri()));
    let candidate = crate::content::update::UpdateCandidate {
        file_name: file_name("0.8.0", "1.21.11"),
        from_version: "0.8.0".into(),
        to,
    };
    let after_plan = env.server.received_requests().await.unwrap().len();
    let results = crate::content::update::apply(
        &env.fx.paths,
        &env.id,
        &[candidate],
        &env.modrinth(),
        &crate::content::curseforge::CurseForge::new(env.server.uri(), None),
        &http_client(),
        &|p: &Path| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        9,
    )
    .await
    .unwrap();
    assert!(results[0].outcome.is_err(), "{:?}", results[0].outcome);
    assert!(before <= after_plan);
    assert_eq!(
        env.server.received_requests().await.unwrap().len(),
        after_plan,
        "no download"
    );
    assert_eq!(env.companion_entries()[0].version_id, "0.8.0");
}

// Hardening after the L1/L2 review.

/// A plan is installed only when its jar is the manifest's entry field by field: another hash,
/// size or a file of another `mod-v*` tag of the same repository is refused before any request.
#[tokio::test]
async fn install_takes_only_the_manifest_entry() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let p = env.plan(&m).await.unwrap();
    let bin = Bin::new(&env.fx);
    let before = env.server.received_requests().await.unwrap().len();
    let mut forged = Vec::new();
    let mut hash = p.clone();
    hash.jar.files[0].version.file.sha512 = Some("b".repeat(128));
    forged.push(hash);
    let mut size = p.clone();
    size.jar.files[0].version.file.size += 1;
    forged.push(size);
    let mut sha1 = p.clone();
    sha1.jar.files[0].version.file.sha1 = Some("c".repeat(40));
    forged.push(sha1);
    // Another tag's file, consistent in itself (address, name and version agree).
    let mut tag = p.clone();
    let v = &mut tag.jar.files[0].version;
    v.id = "0.8.0".into();
    v.file.file_name = file_name("0.8.0", "1.21.11");
    v.file.url = Some(format!("{}0.8.0/{}", env.prefix(), v.file.file_name));
    forged.push(tag);
    // The file of another game version under the right tag.
    let mut game = p.clone();
    let v = &mut game.jar.files[0].version;
    v.file.file_name = file_name("0.9.0", "26.3");
    v.file.url = Some(format!("{}0.9.0/{}", env.prefix(), v.file.file_name));
    forged.push(game);
    for f in &forged {
        let r = env.install(&m, f, &bin).await;
        assert!(matches!(r, Err(Error::CompanionData(_))), "{r:?}");
    }
    assert_eq!(env.server.received_requests().await.unwrap().len(), before);
    assert!(!env.mods().exists());
    // The public install compares with the shipped manifest, which has no entries yet.
    let r = install(
        &env.fx.paths,
        &p,
        &http_client(),
        &|p: &Path| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        5,
    )
    .await;
    assert!(r.is_err(), "{r:?}");
    assert_eq!(env.server.received_requests().await.unwrap().len(), before);
}

/// The switched-off state is kept inside the locked step: the new jar is placed switched off and
/// never exists under its enabled name, not even while the old one goes to the Recycle Bin.
#[tokio::test]
async fn disabled_jar_is_never_switched_on_during_the_update() {
    let env = Env::new().await;
    let bin = Bin::new(&env.fx);
    let old = env.release("0.8.0", None).await;
    env.install(&old, &env.plan(&old).await.unwrap(), &bin)
        .await
        .unwrap();
    crate::content::install::set_enabled(
        &env.fx.paths,
        &env.id,
        &file_name("0.8.0", "1.21.11"),
        false,
    )
    .unwrap();
    let new = env.release("0.9.0", None).await;
    let plan = env.plan(&new).await.unwrap();
    let name = file_name("0.9.0", "1.21.11");
    let mods = env.mods();
    let seen = Mutex::new(Vec::new());
    let trash = |p: &Path| -> Result<()> {
        seen.lock().unwrap().push((
            mods.join(&name).exists(),
            mods.join(format!("{name}.disabled")).exists(),
        ));
        bin.trash(p)
    };
    let added = install_from(
        &env.fx.paths,
        &plan,
        &new,
        &http_client(),
        &trash,
        Arc::new(|_| {}),
        &CancelFlag::new(),
        6,
        &env.prefix(),
    )
    .await
    .unwrap();
    assert_eq!(*seen.lock().unwrap(), [(false, true)]);
    assert!(added.iter().all(|e| !e.enabled));
    let entry = &env.companion_entries()[0];
    assert!(!entry.enabled && entry.version_id == "0.9.0");
    assert!(!mods.join(&name).exists());
}

/// A Hengst mod copied by hand between planning and installing is found again under the lock.
#[tokio::test]
async fn manual_copy_is_checked_again_at_install() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let p = env.plan(&m).await.unwrap();
    std::fs::create_dir_all(env.mods()).unwrap();
    std::fs::write(env.mods().join("hengst-mod-0.7.0+1.21.11.jar"), b"PK").unwrap();
    let bin = Bin::new(&env.fx);
    let r = env.install(&m, &p, &bin).await;
    assert!(matches!(r, Err(Error::CompanionManualCopy { .. })), "{r:?}");
    assert!(!env.mods().join(file_name("0.9.0", "1.21.11")).exists());
    assert!(env.companion_entries().is_empty());
    assert!(bin.names().is_empty());
}

/// Pins today's behaviour for a book edited by hand: a `companion` entry naming a user's jar is
/// trusted as far as the status goes, and on an update that file goes to the Recycle Bin through
/// the callback and the verified jar of the manifest takes its place. The user's bytes are never
/// installed or recorded with the manifest's hash.
#[tokio::test]
async fn hand_edited_companion_entry_is_replaced_by_the_verified_jar() {
    let env = Env::new().await;
    let m = env.release("0.9.0", None).await;
    let dir = env.fx.paths.instance(&env.id);
    std::fs::create_dir_all(env.mods()).unwrap();
    std::fs::write(env.mods().join("my-hud.jar"), b"user bytes").unwrap();
    let mut b = Book::default();
    b.entries.push(BookEntry {
        provider: Provider::Companion,
        project_id: PROJECT_ID.into(),
        version_id: "0.8.0".into(),
        title: TITLE.into(),
        file_name: "my-hud.jar".into(),
        sha1: None,
        sha512: Some("d".repeat(128)),
        enabled: true,
        explicit: true,
        installed_at: 1,
        requires: vec![],
        published: None,
    });
    book::write(&dir, &env.id, &b).unwrap();
    assert_eq!(
        status(&env.fx.paths, &env.id, &m).unwrap(),
        Status::UpdateAvailable {
            from: "0.8.0".into(),
            to: "0.9.0".into()
        }
    );
    let bin = Bin::new(&env.fx);
    env.install(&m, &env.plan(&m).await.unwrap(), &bin)
        .await
        .unwrap();
    assert_eq!(bin.names(), ["my-hud.jar"]);
    let name = file_name("0.9.0", "1.21.11");
    assert_eq!(
        std::fs::read(env.mods().join(&name)).unwrap(),
        jar_bytes("0.9.0")
    );
    let entries = env.companion_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].file_name, name);
    assert_eq!(
        entries[0].sha512.as_deref(),
        Some(sha512_hex(&jar_bytes("0.9.0")).as_str())
    );
}

/// A book with a `companion` entry is written and read back by the current parser unchanged.
#[test]
fn book_with_a_companion_entry_round_trips() {
    let fx = Fixture::new();
    let id = fx.instance("1.21.11", Some(LoaderKind::Fabric));
    fx.seed(&id, "1.21.11", "0.9.0", false);
    let dir = fx.paths.instance(&id);
    let raw = std::fs::read_to_string(dir.join(book::BOOK_FILE)).unwrap();
    assert!(raw.contains("\"companion\""), "{raw}");
    let read = book::read(&dir, &id).unwrap();
    assert_eq!(read.entries.len(), 1);
    assert_eq!(read.entries[0].provider, Provider::Companion);
    book::write(&dir, &id, &read).unwrap();
    assert_eq!(book::read(&dir, &id).unwrap().entries, read.entries);
}
