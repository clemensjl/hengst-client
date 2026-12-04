use super::*;
use crate::content::book::{list, Book, BOOK_FILE};
use crate::content::{Provider, RemoteFile};
use crate::download::{http_client, sha1_hex, sha512_hex};
use crate::instances::{create, InstanceLoader, NewInstance};
use crate::loaders::LoaderKind;
use crate::secret::Secret;
use crate::Error;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Setup {
    _tmp: tempfile::TempDir,
    paths: Paths,
    server: MockServer,
    id: String,
}

fn body(file: &str) -> Vec<u8> {
    format!("jar {file}").into_bytes()
}

impl Setup {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("root"));
        let inst = create(
            &paths,
            &NewInstance {
                name: "Test".into(),
                game: "1.21.11".into(),
                loader: Some(InstanceLoader {
                    kind: LoaderKind::Fabric,
                    version: None,
                }),
            },
            0,
        )
        .unwrap();
        Self {
            _tmp: tmp,
            paths,
            server: MockServer::start().await,
            id: inst.id,
        }
    }

    fn mods(&self) -> PathBuf {
        self.paths.instance(&self.id).join("mods")
    }

    fn mod_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.mods())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn book_bytes(&self) -> Vec<u8> {
        std::fs::read(self.paths.instance(&self.id).join(BOOK_FILE)).unwrap()
    }

    /// Puts each entry's file into `mods/` and writes the book.
    fn seed(&self, entries: Vec<BookEntry>) {
        std::fs::create_dir_all(self.mods()).unwrap();
        for e in &entries {
            std::fs::write(self.mods().join(&e.file_name), body(&e.file_name)).unwrap();
        }
        let mut book = Book::default();
        book.entries = entries;
        book::write(&self.paths.instance(&self.id), &self.id, &book).unwrap();
    }

    fn modrinth(&self) -> Modrinth {
        Modrinth::new(http_client(), self.server.uri())
    }

    fn curseforge(&self) -> CurseForge {
        CurseForge::new(self.server.uri(), Some(Secret::new("test-key")))
    }

    fn url(&self, file: &str) -> String {
        format!("{}/files/{file}", self.server.uri())
    }

    /// A Modrinth version as the API sends it.
    fn mr_json(&self, project: &str, vid: &str, file: &str, deps: Value) -> Value {
        let b = body(file);
        json!({"id": vid, "project_id": project, "name": format!("{project} {vid}"),
            "game_versions": ["1.21.11"], "loaders": ["fabric"],
            "date_published": "2099-01-01T00:00:00Z", "dependencies": deps,
            "files": [{"hashes": {"sha1": sha1_hex(&b), "sha512": sha512_hex(&b)},
                "url": self.url(file), "filename": file, "primary": true, "size": b.len()}]})
    }

    fn mr_version(&self, project: &str, vid: &str, file: &str) -> ContentVersion {
        let b = body(file);
        ContentVersion {
            provider: Provider::Modrinth,
            project_id: project.into(),
            id: vid.into(),
            name: format!("{project} {vid}"),
            file: RemoteFile {
                url: Some(self.url(file)),
                file_name: file.into(),
                size: b.len() as u64,
                sha1: Some(sha1_hex(&b)),
                sha512: Some(sha512_hex(&b)),
            },
            dependencies: vec![],
            published: "2099-01-01T00:00:00Z".into(),
            version_type: crate::content::VersionType::Release,
        }
    }

    async fn serve(&self, file: &str, bytes: Vec<u8>) {
        Mock::given(method("GET"))
            .and(path(format!("/files/{file}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes))
            .mount(&self.server)
            .await;
    }

    async fn hash_answer(&self, answer: Value) {
        Mock::given(method("POST"))
            .and(path("/v2/version_files/update"))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .expect(1)
            .mount(&self.server)
            .await;
    }

    /// CurseForge mod `300` with one file `id` named `file`; `allow` is `allowModDistribution`.
    async fn cf_files(&self, file_id: u64, file: &str, allow: bool) {
        self.cf_files_at(file_id, file, allow, "2099-01-01T00:00:00Z")
            .await;
    }

    /// As `cf_files`, with the file's `fileDate`.
    async fn cf_files_at(&self, file_id: u64, file: &str, allow: bool, date: &str) {
        Mock::given(method("GET"))
            .and(path("/v1/mods/300"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {
                "id": 300, "name": "C", "slug": "c", "allowModDistribution": allow}})))
            .mount(&self.server)
            .await;
        let b = body(file);
        Mock::given(method("GET"))
            .and(path("/v1/mods/300/files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [{
                "id": file_id, "modId": 300, "displayName": file, "fileName": file,
                "fileDate": date, "fileLength": b.len(),
                "downloadUrl": self.url(file),
                "hashes": [{"value": sha1_hex(&b), "algo": 1}],
                "gameVersions": ["1.21.11"]}]})))
            .mount(&self.server)
            .await;
    }

    async fn apply(&self, candidates: &[UpdateCandidate], bin: &Bin) -> Vec<UpdateResult> {
        apply(
            &self.paths,
            &self.id,
            candidates,
            &self.modrinth(),
            &self.curseforge(),
            &http_client(),
            &|p| bin.trash(p),
            Arc::new(|_| {}),
            &CancelFlag::new(),
            9,
        )
        .await
        .unwrap()
    }
}

fn entry(provider: Provider, project: &str, version: &str, file: &str) -> BookEntry {
    let b = body(file);
    BookEntry {
        provider,
        project_id: project.into(),
        version_id: version.into(),
        title: project.to_uppercase(),
        file_name: file.into(),
        sha1: Some(sha1_hex(&b)),
        sha512: (provider != Provider::CurseForge).then(|| sha512_hex(&b)),
        enabled: true,
        explicit: true,
        installed_at: 1,
        requires: vec![],
        published: None,
    }
}

fn hash(file: &str) -> String {
    sha512_hex(&body(file))
}

struct Bin {
    dir: PathBuf,
}

impl Bin {
    fn new(s: &Setup) -> Self {
        let dir = s.paths.root().join("bin");
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }
    fn trash(&self, p: &Path) -> Result<()> {
        assert!(p.is_absolute());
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

fn candidate(file: &str, from: &str, to: ContentVersion) -> UpdateCandidate {
    UpdateCandidate {
        file_name: file.into(),
        from_version: from.into(),
        to,
    }
}

#[tokio::test]
async fn check_sends_one_hash_request_for_modrinth() {
    let s = Setup::new().await;
    s.seed(vec![
        entry(Provider::Modrinth, "a", "a1", "a-1.jar"),
        entry(Provider::Modrinth, "b", "b1", "b-1.jar"),
        entry(Provider::CurseForge, "300", "3001", "c-1.jar"),
    ]);
    std::fs::write(s.mods().join("m.jar"), b"mine").unwrap();
    s.hash_answer(json!({
        hash("a-1.jar"): s.mr_json("a", "a2", "a-2.jar", json!([])),
        hash("b-1.jar"): s.mr_json("b", "b1", "b-1.jar", json!([])),
    }))
    .await;
    s.cf_files(3002, "c-2.jar", true).await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    let rows: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|c| {
            (
                c.file_name.as_str(),
                c.from_version.as_str(),
                c.to.id.as_str(),
            )
        })
        .collect();
    assert_eq!(rows, [("a-1.jar", "a1", "a2"), ("c-1.jar", "3001", "3002")]);
    let requests = s.server.received_requests().await.unwrap();
    let posts: Vec<&wiremock::Request> = requests
        .iter()
        .filter(|r| r.url.path() == "/v2/version_files/update")
        .collect();
    assert_eq!(posts.len(), 1);
    let sent: Value = serde_json::from_slice(&posts[0].body).unwrap();
    assert_eq!(sent["algorithm"], "sha512");
    assert_eq!(sent["loaders"], json!(["fabric"]));
    assert_eq!(sent["game_versions"], json!(["1.21.11"]));
    let mut hashes: Vec<String> = serde_json::from_value(sent["hashes"].clone()).unwrap();
    hashes.sort();
    let mut want = vec![hash("a-1.jar"), hash("b-1.jar")];
    want.sort();
    assert_eq!(
        hashes, want,
        "only book entries with a SHA-512, the manual file not"
    );
}

/// The Modrinth answer for `project` with another publish date.
fn published(mut v: Value, date: &str) -> Value {
    v["date_published"] = json!(date);
    v
}

#[tokio::test]
async fn older_candidate_is_not_an_update() {
    let s = Setup::new().await;
    let dated = |project: &str, version: &str, file: &str, date: &str| BookEntry {
        published: Some(date.into()),
        ..entry(Provider::Modrinth, project, version, file)
    };
    s.seed(vec![
        // The platform answers with an older file than the one installed: not offered.
        dated("a", "a5", "a-5.jar", "2026-06-01T00:00:00Z"),
        // Newer (fractional seconds as Modrinth sends them): offered.
        dated("b", "b1", "b-1.jar", "2026-01-01T00:00:00Z"),
        // The same second: not newer.
        dated("c", "c1", "c-1.jar", "2026-03-01T12:00:00Z"),
    ]);
    s.hash_answer(json!({
        hash("a-5.jar"): published(s.mr_json("a", "a4", "a-4.jar", json!([])), "2026-05-31T23:59:59.999999Z"),
        hash("b-1.jar"): published(s.mr_json("b", "b2", "b-2.jar", json!([])), "2026-01-01T00:00:00.000001Z"),
        hash("c-1.jar"): published(s.mr_json("c", "c2", "c-2.jar", json!([])), "2026-03-01T12:00:00Z"),
    }))
    .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    let ids: Vec<&str> = found.iter().map(|c| c.to.id.as_str()).collect();
    assert_eq!(ids, ["b2"]);
}

#[tokio::test]
async fn entry_without_date_keeps_todays_behavior() {
    let s = Setup::new().await;
    // Written before the date was kept: any other file is offered, as before.
    s.seed(vec![entry(Provider::Modrinth, "a", "a5", "a-5.jar")]);
    s.hash_answer(json!({
        hash("a-5.jar"): published(s.mr_json("a", "a4", "a-4.jar", json!([])), "2001-01-01T00:00:00Z"),
    }))
    .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].to.id, "a4");
    // An entry without the date is stored without the field (books of earlier versions read alike).
    let text = String::from_utf8(s.book_bytes()).unwrap();
    assert!(!text.contains("published"), "{text}");
}

#[tokio::test]
async fn unreadable_or_offset_dates_decide_nothing() {
    let s = Setup::new().await;
    let dated = |project: &str, version: &str, file: &str, date: &str| BookEntry {
        published: Some(date.into()),
        ..entry(Provider::Modrinth, project, version, file)
    };
    s.seed(vec![
        // The installed file's date does not parse: any other file is offered, as before.
        dated("a", "a5", "a-5.jar", "yesterday"),
        // The offered date carries an offset instead of `Z`: it decides nothing, even though
        // it names an earlier moment than the installed file.
        dated("b", "b5", "b-5.jar", "2026-06-01T00:00:00Z"),
        // Both in an offset form: neither parses, so the other file is offered.
        dated("c", "c5", "c-5.jar", "2026-06-01T00:00:00+00:00"),
        // The control: a parsed, older date is not offered.
        dated("d", "d5", "d-5.jar", "2026-06-01T00:00:00Z"),
    ]);
    s.hash_answer(json!({
        hash("a-5.jar"): published(s.mr_json("a", "a4", "a-4.jar", json!([])), "2001-01-01T00:00:00Z"),
        hash("b-5.jar"): published(s.mr_json("b", "b4", "b-4.jar", json!([])), "2001-01-01T00:00:00+00:00"),
        hash("c-5.jar"): published(s.mr_json("c", "c4", "c-4.jar", json!([])), "2001-01-01T00:00:00+00:00"),
        hash("d-5.jar"): published(s.mr_json("d", "d4", "d-4.jar", json!([])), "2001-01-01T00:00:00Z"),
    }))
    .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    let ids: Vec<&str> = found.iter().map(|c| c.to.id.as_str()).collect();
    assert_eq!(ids, ["a4", "b4", "c4"]);
}

#[tokio::test]
async fn curseforge_update_respects_the_publish_date() {
    let dated = |date: &str| BookEntry {
        published: Some(date.into()),
        ..entry(Provider::CurseForge, "300", "3001", "c-1.jar")
    };
    // CurseForge names a file published before the installed one: not offered.
    let s = Setup::new().await;
    s.seed(vec![dated("2026-06-01T00:00:00Z")]);
    s.cf_files_at(3002, "c-2.jar", true, "2026-05-01T00:00:00Z")
        .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    // A later file of the same project is offered.
    let s = Setup::new().await;
    s.seed(vec![dated("2026-06-01T00:00:00Z")]);
    s.cf_files_at(3002, "c-2.jar", true, "2026-06-02T08:00:00.5Z")
        .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    let ids: Vec<&str> = found.iter().map(|c| c.to.id.as_str()).collect();
    assert_eq!(ids, ["3002"]);
    // The same file as installed (same id) is never an update, whatever its date.
    let s = Setup::new().await;
    s.seed(vec![dated("2001-01-01T00:00:00Z")]);
    s.cf_files_at(3001, "c-1.jar", true, "2026-06-02T08:00:00Z")
        .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[tokio::test]
async fn pack_files_with_sha512_get_updates() {
    let s = Setup::new().await;
    s.seed(vec![entry(Provider::Pack, "", "", "p.jar")]);
    s.hash_answer(json!({hash("p.jar"): s.mr_json("PPP", "p2", "p-2.jar", json!([]))}))
        .await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file_name, "p.jar");
    assert_eq!(found[0].from_version, "");
    assert_eq!(found[0].to.project_id, "PPP");
    // Applied, the pack file becomes the Modrinth project and the old file goes to the bin.
    s.serve("p-2.jar", body("p-2.jar")).await;
    let bin = Bin::new(&s);
    let done = s.apply(&found, &bin).await;
    assert!(done[0].outcome.is_ok(), "{:?}", done[0].outcome);
    assert_eq!(s.mod_names(), ["p-2.jar"]);
    assert_eq!(bin.names(), ["p.jar"]);
    let items = list(&s.paths, &s.id).unwrap();
    let e = items[0].entry.as_ref().unwrap();
    assert_eq!(
        (e.provider, e.project_id.as_str(), e.version_id.as_str()),
        (Provider::Modrinth, "PPP", "p2")
    );
}

#[tokio::test]
async fn manual_files_are_never_candidates() {
    let s = Setup::new().await;
    std::fs::create_dir_all(s.mods()).unwrap();
    std::fs::write(s.mods().join("m.jar"), b"mine").unwrap();
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert!(found.is_empty());
    assert!(
        s.server.received_requests().await.unwrap().is_empty(),
        "nothing to ask about"
    );
    // A candidate built by hand for the manual file is refused, the file stays.
    let bin = Bin::new(&s);
    let done = s
        .apply(
            &[candidate("m.jar", "", s.mr_version("m", "m2", "m.jar"))],
            &bin,
        )
        .await;
    assert!(
        matches!(done[0].outcome, Err(Error::ContentNotFound { .. })),
        "{:?}",
        done[0].outcome
    );
    assert_eq!(std::fs::read(s.mods().join("m.jar")).unwrap(), b"mine");
    assert!(s.server.received_requests().await.unwrap().is_empty());
    assert!(bin.names().is_empty());
}

#[tokio::test]
async fn apply_replaces_only_after_verification() {
    let s = Setup::new().await;
    s.seed(vec![entry(Provider::Modrinth, "a", "a1", "a-1.jar")]);
    let book_before = s.book_bytes();
    s.serve("a-2.jar", b"tampered".to_vec()).await;
    let bin = Bin::new(&s);
    let done = s
        .apply(
            &[candidate(
                "a-1.jar",
                "a1",
                s.mr_version("a", "a2", "a-2.jar"),
            )],
            &bin,
        )
        .await;
    assert!(
        matches!(done[0].outcome, Err(Error::Checksum { .. })),
        "{:?}",
        done[0].outcome
    );
    assert_eq!(s.mod_names(), ["a-1.jar"]);
    assert_eq!(s.book_bytes(), book_before);
    assert!(bin.names().is_empty());
}

#[tokio::test]
async fn old_file_goes_to_trash() {
    let s = Setup::new().await;
    let mut a = entry(Provider::Modrinth, "a", "a1", "a-1.jar");
    a.enabled = false;
    s.seed(vec![a]);
    std::fs::rename(s.mods().join("a-1.jar"), s.mods().join("a-1.jar.disabled")).unwrap();
    // The new version needs a project that is not installed yet: it comes along.
    let mut to = s.mr_version("a", "a2", "a-2.jar");
    to.dependencies = vec![crate::content::Dependency {
        project_id: Some("dd".into()),
        version_id: None,
        kind: crate::content::DependencyKind::Required,
    }];
    Mock::given(method("GET"))
        .and(path("/v2/project/dd/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([s.mr_json(
            "dd",
            "dd1",
            "dd-1.jar",
            json!([])
        )])))
        .mount(&s.server)
        .await;
    s.serve("a-2.jar", body("a-2.jar")).await;
    s.serve("dd-1.jar", body("dd-1.jar")).await;
    let bin = Bin::new(&s);
    let done = s.apply(&[candidate("a-1.jar", "a1", to)], &bin).await;
    let added = done[0].outcome.as_ref().unwrap();
    assert_eq!(added.len(), 2);
    assert_eq!(s.mod_names(), ["a-2.jar", "dd-1.jar"]);
    assert_eq!(bin.names(), ["a-1.jar.disabled"]);
    let items = list(&s.paths, &s.id).unwrap();
    let a = items[0].entry.as_ref().unwrap();
    assert_eq!((a.version_id.as_str(), a.explicit), ("a2", true));
    assert_eq!(a.installed_at, 9);
}

#[tokio::test]
async fn one_failure_does_not_stop_the_rest() {
    let s = Setup::new().await;
    s.seed(vec![
        entry(Provider::Modrinth, "a", "a1", "a-1.jar"),
        entry(Provider::Modrinth, "b", "b1", "b-1.jar"),
    ]);
    s.serve("a-2.jar", b"tampered".to_vec()).await;
    s.serve("b-2.jar", body("b-2.jar")).await;
    let bin = Bin::new(&s);
    let done = s
        .apply(
            &[
                candidate("a-1.jar", "a1", s.mr_version("a", "a2", "a-2.jar")),
                candidate("b-1.jar", "b1", s.mr_version("b", "b2", "b-2.jar")),
            ],
            &bin,
        )
        .await;
    assert_eq!(done.len(), 2);
    assert_eq!(done[0].file_name, "a-1.jar");
    assert!(done[0].outcome.is_err());
    assert_eq!(done[1].file_name, "b-1.jar");
    assert!(done[1].outcome.is_ok(), "{:?}", done[1].outcome);
    assert_eq!(s.mod_names(), ["a-1.jar", "b-2.jar"]);
    assert_eq!(bin.names(), ["b-1.jar"]);
}

#[tokio::test]
async fn blocked_curseforge_update_is_skipped() {
    let s = Setup::new().await;
    s.seed(vec![entry(Provider::CurseForge, "300", "3001", "c-1.jar")]);
    s.cf_files(3002, "c-2.jar", false).await;
    let found = check(&s.paths, &s.id, &s.modrinth(), &s.curseforge())
        .await
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
    // Handed in anyway: refused before anything is fetched.
    let mut to = s.mr_version("300", "3002", "c-2.jar");
    to.provider = Provider::CurseForge;
    to.file.url = None;
    to.file.sha512 = None;
    let bin = Bin::new(&s);
    let done = s.apply(&[candidate("c-1.jar", "3001", to)], &bin).await;
    assert!(
        matches!(done[0].outcome, Err(Error::DistributionBlocked { .. })),
        "{:?}",
        done[0].outcome
    );
    let fetched = s
        .server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|r| r.url.path().starts_with("/files/"));
    assert!(!fetched);
    assert_eq!(s.mod_names(), ["c-1.jar"]);
}

#[tokio::test]
async fn a_candidate_of_another_project_is_refused() {
    let s = Setup::new().await;
    s.seed(vec![entry(Provider::Modrinth, "a", "a1", "a-1.jar")]);
    s.serve("x-2.jar", body("x-2.jar")).await;
    let bin = Bin::new(&s);
    let done = s
        .apply(
            &[candidate(
                "a-1.jar",
                "a1",
                s.mr_version("x", "x2", "x-2.jar"),
            )],
            &bin,
        )
        .await;
    assert!(done[0].outcome.is_err());
    assert_eq!(s.mod_names(), ["a-1.jar"]);
    assert!(bin.names().is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn running_instance_refuses_apply() {
    let s = Setup::new().await;
    s.seed(vec![entry(Provider::Modrinth, "a", "a1", "a-1.jar")]);
    s.serve("a-2.jar", body("a-2.jar")).await;
    let _lock =
        crate::runlock::RunLock::acquire(&crate::runlock::run_lock_path(&s.paths, &s.id).unwrap())
            .unwrap()
            .expect("run lock free");
    let bin = Bin::new(&s);
    let err = apply(
        &s.paths,
        &s.id,
        &[candidate(
            "a-1.jar",
            "a1",
            s.mr_version("a", "a2", "a-2.jar"),
        )],
        &s.modrinth(),
        &s.curseforge(),
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        0,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::InstanceRunning { .. }), "{err}");
    assert_eq!(s.mod_names(), ["a-1.jar"]);
    assert!(s.server.received_requests().await.unwrap().is_empty());
}
