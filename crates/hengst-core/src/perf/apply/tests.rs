use super::*;
use crate::content::book::{Book, BOOK_FILE};
use crate::content::curseforge::CurseForge;
use crate::content::modrinth::Modrinth;
use crate::content::VersionType;
use crate::download::http_client;
use crate::instances::{create, InstanceLoader, NewInstance};
use crate::manifest::{Latest, VersionEntry, VersionKind};
use crate::secret::Secret;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const VERSIONS: &str = include_str!("../../../tests/fixtures/modrinth/profile-versions.json");

/// A catalogue for 1.20.5 to 1.21.11 on Fabric and Quilt, with the projects of the fixture.
fn catalog_json() -> serde_json::Value {
    json!({
        "schema": 1,
        "revision": "2026-12-03",
        "projects": {
            "sodium": { "title": "Sodium", "modrinth": "SODIUM01", "curseforge": null },
            "embeddium": { "title": "Embeddium", "modrinth": "EMBEDD01", "curseforge": null },
            "lithium": { "title": "Lithium", "modrinth": "LITHIUM1", "curseforge": null },
            "starlight": { "title": "Starlight", "modrinth": "STARLIG1", "curseforge": null },
            "scalablelux": { "title": "ScalableLux", "modrinth": "SCALABL1", "curseforge": null },
            "phosphor": { "title": "Phosphor", "modrinth": "PHOSPHO1", "curseforge": null },
            "entityculling": { "title": "Entity Culling", "modrinth": "ENTITYC1", "curseforge": null },
            "moreculling": { "title": "More Culling", "modrinth": "MORECUL1", "curseforge": null },
            "krypton": { "title": "Krypton", "modrinth": "KRYPTON1", "curseforge": null },
            "cfonly": { "title": "CF Only", "modrinth": null, "curseforge": 555 },
            "cfblocked": { "title": "CF Blocked", "modrinth": null, "curseforge": 556 }
        },
        "ranges": [{
            "id": "1.20.5-1.21.11", "from": "1.20.5", "to": "1.21.11", "loaders": ["fabric", "quilt"],
            "profiles": {
                "balanced": [["sodium", "embeddium"], ["lithium"], ["starlight", "scalablelux"]],
                "max-fps": [["sodium", "embeddium"], ["lithium"], ["starlight", "scalablelux"],
                            ["entityculling"], ["moreculling"], ["krypton"]]
            }
        }],
        "conflicts": [["sodium", "embeddium"], ["starlight", "scalablelux"], ["scalablelux", "phosphor"]],
        "manualConflicts": [{ "project": "sodium", "fileNamePrefix": "optifine" }]
    })
}

fn catalog() -> Catalog {
    Catalog::from_json(&catalog_json().to_string()).unwrap()
}

fn manifest() -> VersionManifest {
    let entry = |id: &str, time: &str| VersionEntry {
        id: id.into(),
        kind: VersionKind::Release,
        url: format!("https://example.invalid/{id}.json"),
        sha1: "0".repeat(40),
        release_time: time.into(),
    };
    VersionManifest {
        latest: Latest {
            release: "1.21.11".into(),
            snapshot: "1.21.11".into(),
        },
        versions: vec![
            entry("1.21.11", "2025-12-09T12:00:00+00:00"),
            entry("1.20.5", "2024-04-23T12:00:00+00:00"),
            entry("1.8.9", "2015-12-03T12:00:00+00:00"),
        ],
    }
}

struct Env {
    _tmp: tempfile::TempDir,
    paths: Paths,
    server: MockServer,
    id: String,
}

impl Env {
    async fn new(game: &str, loader: Option<LoaderKind>) -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("root"));
        let inst = create(
            &paths,
            &NewInstance {
                name: "Test".into(),
                game: game.into(),
                loader: loader.map(|kind| InstanceLoader {
                    kind,
                    version: None,
                }),
            },
            0,
        )
        .unwrap();
        Env {
            _tmp: tmp,
            paths,
            server: MockServer::start().await,
            id: inst.id,
        }
    }

    async fn fabric() -> Env {
        Env::new("1.21.11", Some(LoaderKind::Fabric)).await
    }

    fn modrinth(&self) -> Modrinth {
        Modrinth::new(http_client(), self.server.uri())
    }

    /// Serves the version list of every fixture project; those in `empty` list nothing, those in
    /// `gone` answer 404.
    async fn serve(&self, empty: &[&str], gone: &[&str]) {
        let text = VERSIONS.replace("{{BASE}}", &self.server.uri());
        let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&text).unwrap();
        for (project, list) in map {
            let p = format!("/v2/project/{project}/version");
            let answer = if gone.contains(&project.as_str()) {
                ResponseTemplate::new(404)
            } else if empty.contains(&project.as_str()) {
                ResponseTemplate::new(200).set_body_json(json!([]))
            } else {
                ResponseTemplate::new(200).set_body_json(list)
            };
            Mock::given(method("GET"))
                .and(path(p))
                .respond_with(answer)
                .mount(&self.server)
                .await;
        }
    }

    async fn resolve(&self, catalog: &Catalog, profile: ProfileId) -> Result<ProfileResolution> {
        resolve(
            &self.paths,
            &self.id,
            catalog,
            &manifest(),
            profile,
            &self.modrinth(),
            None::<&CurseForge>,
        )
        .await
    }

    fn dir(&self) -> std::path::PathBuf {
        self.paths.instance(&self.id)
    }

    fn put_book(&self, entries: Vec<BookEntry>) {
        let mut b = Book::default();
        b.entries.extend(entries);
        book::write(&self.dir(), &self.id, &b).unwrap();
    }

    fn instance_json(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.dir().join("instance.json")).unwrap()).unwrap()
    }
}

/// Every request path a mock received, in order.
async fn requested(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| r.url.path().to_string())
        .collect()
}

fn entry(project: &str, title: &str, file: &str) -> BookEntry {
    BookEntry {
        provider: Provider::Modrinth,
        project_id: project.into(),
        version_id: format!("{project}-v"),
        title: title.into(),
        file_name: file.into(),
        sha1: None,
        sha512: None,
        enabled: true,
        explicit: true,
        installed_at: 1,
        requires: Vec::new(),
        published: None,
    }
}

fn files(plan: &InstallPlan) -> Vec<(&str, &str, bool)> {
    plan.files
        .iter()
        .map(|f| (f.version.project_id.as_str(), f.title.as_str(), f.explicit))
        .collect()
}

fn skipped(slot: &str, title: &str, reason: SkipReason) -> Skipped {
    Skipped {
        slot: slot.into(),
        title: title.into(),
        reason,
    }
}

#[tokio::test]
async fn max_fps_resolves_every_slot_to_one_plan() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let r = e.resolve(&catalog(), ProfileId::MaxFps).await.unwrap();
    assert_eq!(r.range.as_deref(), Some("1.20.5-1.21.11"));
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(r.prereleases.is_empty(), "{:?}", r.prereleases);
    assert_eq!(r.plans.len(), 1);
    assert_eq!(r.plans[0].instance, e.id);
    // Titles come from the catalogue; the shared dependency comes last, once.
    assert_eq!(
        files(&r.plans[0]),
        [
            ("SODIUM01", "Sodium", true),
            ("LITHIUM1", "Lithium", true),
            ("SCALABL1", "ScalableLux", true),
            ("ENTITYC1", "Entity Culling", true),
            ("MORECUL1", "More Culling", true),
            ("KRYPTON1", "Krypton", true),
            ("FABRICAP", "Fabric API 0.140", false),
        ]
    );
    // Planning downloads nothing: version lists and the one title lookup only.
    assert!(requested(&e.server)
        .await
        .iter()
        .all(|p| p.starts_with("/v2/project/") || p == "/v2/projects"));
}

const PROJECTS: &str = include_str!("../../../tests/fixtures/modrinth/projects.json");

#[tokio::test]
async fn dependency_titles_come_from_the_project() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    Mock::given(method("GET"))
        .and(path("/v2/projects"))
        .and(query_param("ids", r#"["FABRICAP"]"#))
        .respond_with(ResponseTemplate::new(200).set_body_string(PROJECTS))
        .expect(1)
        .mount(&e.server)
        .await;
    let r = e.resolve(&catalog(), ProfileId::MaxFps).await.unwrap();
    let plan = &r.plans[0];
    let dep = plan
        .files
        .iter()
        .find(|f| f.version.project_id == "FABRICAP")
        .unwrap();
    assert_eq!(dep.title, "Fabric API");
    assert!(!dep.explicit);
    // The title is display text only: the version, its file and the other titles stay.
    assert_eq!(dep.version.name, "Fabric API 0.140");
    assert_eq!(files(plan)[0], ("SODIUM01", "Sodium", true));
    // One lookup for all dependencies, after the version lists.
    let asked = requested(&e.server).await;
    assert_eq!(
        asked.iter().filter(|p| *p == "/v2/projects").count(),
        1,
        "{asked:?}"
    );
    assert_eq!(asked.last().map(String::as_str), Some("/v2/projects"));
}

#[tokio::test]
async fn title_lookup_failure_keeps_the_version_name() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    Mock::given(method("GET"))
        .and(path("/v2/projects"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1)
        .mount(&e.server)
        .await;
    let r = e.resolve(&catalog(), ProfileId::MaxFps).await.unwrap();
    assert_eq!(
        files(&r.plans[0]).last(),
        Some(&("FABRICAP", "Fabric API 0.140", false))
    );
}

#[tokio::test]
async fn first_available_candidate_wins() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    let ids: Vec<&str> = r.plans[0]
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    // Sodium before Embeddium; Starlight has nothing for 1.21.11, so ScalableLux.
    assert_eq!(ids, ["SODIUM01", "LITHIUM1", "SCALABL1"]);
    let asked = requested(&e.server).await;
    assert!(!asked.iter().any(|p| p.contains("EMBEDD01")), "{asked:?}");
    assert!(asked.iter().any(|p| p.contains("STARLIG1")), "{asked:?}");
}

/// The fixture version of `project`, made a newer or older build of type `kind`.
fn variant(e: &Env, project: &str, id: &str, kind: &str, date: &str) -> serde_json::Value {
    let text = VERSIONS.replace("{{BASE}}", &e.server.uri());
    let map: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut v = map[project][0].clone();
    v["id"] = id.into();
    v["name"] = format!("{id} build").into();
    v["version_type"] = kind.into();
    v["date_published"] = date.into();
    v["files"][0]["filename"] = format!("{id}.jar").into();
    v
}

#[tokio::test]
async fn a_release_is_preferred_over_newer_prereleases() {
    let e = Env::fabric().await;
    // Sodium: a newer beta and an older release. ScalableLux: a newer alpha and an older beta,
    // no release. These answers take precedence over the fixture's.
    let lists = [
        (
            "SODIUM01",
            vec![
                variant(&e, "SODIUM01", "SODbeta1", "beta", "2025-12-01T00:00:00Z"),
                variant(
                    &e,
                    "SODIUM01",
                    "SODrel01",
                    "release",
                    "2025-10-01T00:00:00Z",
                ),
            ],
        ),
        (
            "SCALABL1",
            vec![
                variant(&e, "SCALABL1", "SCLalph1", "alpha", "2025-12-01T00:00:00Z"),
                variant(&e, "SCALABL1", "SCLbeta1", "beta", "2025-10-01T00:00:00Z"),
            ],
        ),
    ];
    for (project, list) in &lists {
        Mock::given(method("GET"))
            .and(path(format!("/v2/project/{project}/version")))
            .respond_with(ResponseTemplate::new(200).set_body_json(list))
            .with_priority(1)
            .mount(&e.server)
            .await;
    }
    e.serve(&[], &[]).await;

    // The ordinary content listing is unchanged: newest first, whatever its type.
    let listed = e
        .modrinth()
        .versions("SODIUM01", "1.21.11", LoaderKind::Fabric)
        .await
        .unwrap();
    assert_eq!(listed[0].id, "SODbeta1");

    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    let picked: Vec<&str> = r.plans[0]
        .files
        .iter()
        .map(|f| f.version.id.as_str())
        .collect();
    assert_eq!(picked, ["SODrel01", "LITv0001", "SCLbeta1"]);
    // Only the slot that had to fall back carries a note.
    assert_eq!(
        r.prereleases,
        [Prerelease {
            slot: "starlight".into(),
            title: "ScalableLux".into(),
            version: "SCLbeta1 build".into(),
            version_type: VersionType::Beta,
        }]
    );
    assert_eq!(
        serde_json::to_value(&r.prereleases[0]).unwrap(),
        json!({ "slot": "starlight", "title": "ScalableLux", "version": "SCLbeta1 build",
                "versionType": "beta" })
    );

    // Only an alpha left: it is taken, and named as an alpha.
    let e = Env::fabric().await;
    let only_alpha = vec![variant(
        &e,
        "SCALABL1",
        "SCLalph1",
        "alpha",
        "2025-12-01T00:00:00Z",
    )];
    Mock::given(method("GET"))
        .and(path("/v2/project/SCALABL1/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(only_alpha))
        .with_priority(1)
        .mount(&e.server)
        .await;
    e.serve(&[], &[]).await;
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(r.prereleases.len(), 1);
    assert_eq!(r.prereleases[0].version_type, VersionType::Alpha);
    assert!(r.plans[0].files.iter().any(|f| f.version.id == "SCLalph1"));
}

#[tokio::test]
async fn missing_slot_is_skipped_with_a_reason() {
    let e = Env::fabric().await;
    // Krypton lists nothing for this game; Lithium's project is gone (404).
    e.serve(&["KRYPTON1"], &["LITHIUM1"]).await;
    let r = e.resolve(&catalog(), ProfileId::MaxFps).await.unwrap();
    assert_eq!(
        r.skipped,
        [
            skipped("lithium", "Lithium", SkipReason::NotAvailable),
            skipped("krypton", "Krypton", SkipReason::NotAvailable),
        ]
    );
    let ids: Vec<&str> = r.plans[0]
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["SODIUM01", "SCALABL1", "ENTITYC1", "MORECUL1", "FABRICAP"]
    );
    // A slot whose every candidate is missing names its first candidate.
    let mut v = catalog_json();
    v["ranges"][0]["profiles"]["balanced"][2] = json!(["starlight", "embeddium"]);
    let e = Env::fabric().await;
    e.serve(&["EMBEDD01"], &[]).await;
    let r = e
        .resolve(
            &Catalog::from_json(&v.to_string()).unwrap(),
            ProfileId::Balanced,
        )
        .await
        .unwrap();
    assert_eq!(
        r.skipped,
        [skipped("starlight", "Starlight", SkipReason::NotAvailable)]
    );
}

/// A CurseForge mock: project 555 with one file, project 556 whose author allows no third-party
/// downloads.
async fn curseforge_mock() -> MockServer {
    let server = MockServer::start().await;
    for (id, allow) in [(555u64, true), (556, false)] {
        Mock::given(method("GET"))
            .and(path(format!("/v1/mods/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": {
                "id": id, "name": format!("Mod {id}"), "slug": format!("mod-{id}"),
                "allowModDistribution": allow
            }})))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/v1/mods/{id}/files")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{
                "id": id * 10, "modId": id, "displayName": format!("Mod {id} 1.0"),
                "fileName": format!("mod-{id}-1.0.jar"), "fileDate": "2025-11-01T00:00:00.000Z",
                "fileLength": 100, "downloadUrl": format!("https://edge.forgecdn.net/files/{id}/mod.jar"),
                "hashes": [{ "value": "9".repeat(40), "algo": 1 }],
                "dependencies": [], "gameVersions": ["1.21.11", "Fabric"]
            }]})))
            .mount(&server)
            .await;
    }
    server
}

#[tokio::test]
async fn curseforge_is_tried_only_with_key_and_id() {
    let mut v = catalog_json();
    v["ranges"][0]["profiles"]["balanced"] =
        json!([["cfonly"], ["cfblocked"], ["lithium"], ["krypton"]]);
    let catalog = Catalog::from_json(&v.to_string()).unwrap();
    let e = Env::fabric().await;
    // Krypton has no Modrinth version and no CurseForge id.
    e.serve(&["KRYPTON1"], &[]).await;
    let cf_server = curseforge_mock().await;

    // Without a key (no client passed): CurseForge is never asked.
    let r = e.resolve(&catalog, ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [
            skipped("cfonly", "CF Only", SkipReason::NotAvailable),
            skipped("cfblocked", "CF Blocked", SkipReason::NotAvailable),
            skipped("krypton", "Krypton", SkipReason::NotAvailable),
        ]
    );
    assert!(requested(&cf_server).await.is_empty());

    // With a key: only the projects with a CurseForge id are asked; a blocked file is named.
    let cf = CurseForge::new(cf_server.uri(), Some(Secret::new("test-key")));
    let r = resolve(
        &e.paths,
        &e.id,
        &catalog,
        &manifest(),
        ProfileId::Balanced,
        &e.modrinth(),
        Some(&cf),
    )
    .await
    .unwrap();
    assert_eq!(
        r.skipped,
        [
            skipped("cfblocked", "CF Blocked", SkipReason::Blocked),
            skipped("krypton", "Krypton", SkipReason::NotAvailable),
        ]
    );
    // Modrinth first, then CurseForge: two plans that run one after the other.
    assert_eq!(r.plans.len(), 2);
    assert_eq!(files(&r.plans[0]), [("LITHIUM1", "Lithium", true)]);
    assert_eq!(files(&r.plans[1]), [("555", "CF Only", true)]);
    assert_eq!(r.plans[1].files[0].version.provider, Provider::CurseForge);
    let asked = requested(&cf_server).await;
    assert!(
        asked
            .iter()
            .all(|p| p.contains("/555") || p.contains("/556")),
        "{asked:?}"
    );
}

#[tokio::test]
async fn a_project_is_planned_once_across_slots_and_platforms() {
    // The same project in two slots: looked up and planned once, nothing reported as left out.
    let mut v = catalog_json();
    v["ranges"][0]["profiles"]["balanced"] = json!([["lithium"], ["krypton"], ["lithium"]]);
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let r = e
        .resolve(
            &Catalog::from_json(&v.to_string()).unwrap(),
            ProfileId::Balanced,
        )
        .await
        .unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(
        files(&r.plans[0]),
        [("LITHIUM1", "Lithium", true), ("KRYPTON1", "Krypton", true)]
    );
    let asked = requested(&e.server).await;
    assert_eq!(
        asked
            .iter()
            .filter(|p| p.as_str() == "/v2/project/LITHIUM1/version")
            .count(),
        1
    );

    // A slot taken from CurseForge whose project the Modrinth plan brings in already (as a
    // dependency): it is not planned a second time from the other platform.
    let mut v = catalog_json();
    v["projects"]["fabricapi"] =
        json!({ "title": "Fabric API", "modrinth": "FABRICAP", "curseforge": 777 });
    v["ranges"][0]["profiles"]["balanced"] = json!([["fabricapi"], ["entityculling"]]);
    let catalog = Catalog::from_json(&v.to_string()).unwrap();
    let e = Env::fabric().await;
    // Modrinth lists nothing for Fabric API on the first look, its version on the second.
    Mock::given(method("GET"))
        .and(path("/v2/project/FABRICAP/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&e.server)
        .await;
    e.serve(&[], &[]).await;
    let cf_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/mods/777"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": {
            "id": 777, "name": "Fabric API", "slug": "fabric-api", "allowModDistribution": true
        }})))
        .mount(&cf_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/mods/777/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{
            "id": 7770, "modId": 777, "displayName": "Fabric API (CF)",
            "fileName": "fabric-api-cf.jar", "fileDate": "2025-11-01T00:00:00.000Z",
            "fileLength": 100, "downloadUrl": "https://edge.forgecdn.net/files/777/fabric-api-cf.jar",
            "hashes": [{ "value": "9".repeat(40), "algo": 1 }],
            "dependencies": [], "gameVersions": ["1.21.11", "Fabric"], "releaseType": 1
        }]})))
        .mount(&cf_server)
        .await;
    let cf = CurseForge::new(cf_server.uri(), Some(Secret::new("test-key")));
    let r = resolve(
        &e.paths,
        &e.id,
        &catalog,
        &manifest(),
        ProfileId::Balanced,
        &e.modrinth(),
        Some(&cf),
    )
    .await
    .unwrap();
    assert_eq!(r.plans.len(), 1, "{:?}", r.plans);
    assert_eq!(
        files(&r.plans[0]),
        [
            ("ENTITYC1", "Entity Culling", true),
            ("FABRICAP", "Fabric API 0.140", false)
        ]
    );
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
}

#[tokio::test]
async fn an_answer_for_another_project_is_not_taken() {
    let e = Env::fabric().await;
    // Asked for Lithium's versions, the answer holds a version of another project only.
    let mut other = variant(
        &e,
        "LITHIUM1",
        "EVILv001",
        "release",
        "2025-12-01T00:00:00Z",
    );
    other["project_id"] = "EVILPROJ".into();
    Mock::given(method("GET"))
        .and(path("/v2/project/LITHIUM1/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([other])))
        .with_priority(1)
        .mount(&e.server)
        .await;
    e.serve(&[], &[]).await;
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [skipped("lithium", "Lithium", SkipReason::NotAvailable)]
    );
    assert!(r.plans[0]
        .files
        .iter()
        .all(|f| f.version.project_id != "EVILPROJ"));
}

#[tokio::test]
async fn installed_project_is_skipped_not_replaced() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    e.put_book(vec![
        entry("LITHIUM1", "Lithium (installed)", "lithium-old.jar"),
        // An installed alternative counts for its slot too.
        entry("EMBEDD01", "Embeddium", "embeddium-old.jar"),
    ]);
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [
            skipped("sodium", "Embeddium", SkipReason::Installed),
            skipped("lithium", "Lithium", SkipReason::Installed),
        ]
    );
    let ids: Vec<&str> = r.plans[0]
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(ids, ["SCALABL1"]);
    // Their version lists were not even looked up; the installed versions are asked by id only,
    // for their dependencies (the mock does not know them: nothing to walk).
    let asked = requested(&e.server).await;
    assert!(!asked
        .iter()
        .any(|p| p.starts_with("/v2/project/LITHIUM1") || p.contains("SODIUM01")));
    assert!(
        asked.iter().any(|p| p == "/v2/version/LITHIUM1-v"),
        "{asked:?}"
    );
}

/// The fixture's More Culling version (requires Fabric API) served by id, as the book records it.
async fn serve_installed_more_culling(e: &Env) {
    let text = VERSIONS.replace("{{BASE}}", &e.server.uri());
    let map: serde_json::Value = serde_json::from_str(&text).unwrap();
    Mock::given(method("GET"))
        .and(path("/v2/version/MORv0001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(map["MORECUL1"][0].clone()))
        .mount(&e.server)
        .await;
}

#[tokio::test]
async fn reapplying_plans_a_missing_dependency_of_an_installed_slot() {
    // An install that stopped midway: More Culling is in the book, its Fabric API is not.
    let mut v = catalog_json();
    v["ranges"][0]["profiles"]["balanced"] = json!([["moreculling"], ["lithium"]]);
    let catalog = Catalog::from_json(&v.to_string()).unwrap();
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    serve_installed_more_culling(&e).await;
    let mut more = entry("MORECUL1", "More Culling", "moreculling-old.jar");
    more.version_id = "MORv0001".into();
    e.put_book(vec![more]);
    let r = e.resolve(&catalog, ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [skipped(
            "moreculling",
            "More Culling",
            SkipReason::Installed
        )]
    );
    // The missing dependency is planned; the installed file is not planned again.
    assert_eq!(r.plans.len(), 1);
    assert_eq!(
        files(&r.plans[0]),
        [
            ("LITHIUM1", "Lithium", true),
            ("FABRICAP", "Fabric API 0.140", false)
        ]
    );
    // The installed version is asked by the id the book records; its version list is not.
    let asked = requested(&e.server).await;
    assert!(
        asked.iter().any(|p| p == "/v2/version/MORv0001"),
        "{asked:?}"
    );
    assert!(
        !asked.iter().any(|p| p == "/v2/project/MORECUL1/version"),
        "{asked:?}"
    );

    // Only installed slots, one dependency missing: a plan with just that dependency.
    let mut v = catalog_json();
    v["ranges"][0]["profiles"]["balanced"] = json!([["moreculling"]]);
    let catalog = Catalog::from_json(&v.to_string()).unwrap();
    let r = e.resolve(&catalog, ProfileId::Balanced).await.unwrap();
    assert_eq!(r.plans.len(), 1);
    assert_eq!(
        files(&r.plans[0]),
        [("FABRICAP", "Fabric API 0.140", false)]
    );

    // Nothing missing: no plan.
    let mut more = entry("MORECUL1", "More Culling", "moreculling-old.jar");
    more.version_id = "MORv0001".into();
    e.put_book(vec![
        more,
        entry("FABRICAP", "Fabric API", "fabric-api.jar"),
    ]);
    let r = e.resolve(&catalog, ProfileId::Balanced).await.unwrap();
    assert!(r.plans.is_empty(), "{:?}", r.plans);
}

#[tokio::test]
async fn conflict_with_book_entry_skips_the_slot() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    e.put_book(vec![entry("PHOSPHO1", "Phosphor", "phosphor.jar")]);
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [skipped(
            "starlight",
            "ScalableLux",
            SkipReason::Conflict {
                with: "Phosphor".into()
            }
        )]
    );
    let ids: Vec<&str> = r.plans[0]
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(ids, ["SODIUM01", "LITHIUM1"]);

    // Two slots of the same profile that conflict: the earlier one wins.
    let mut v = catalog_json();
    v["conflicts"] = json!([["lithium", "krypton"]]);
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let r = e
        .resolve(
            &Catalog::from_json(&v.to_string()).unwrap(),
            ProfileId::MaxFps,
        )
        .await
        .unwrap();
    assert_eq!(
        r.skipped,
        [skipped(
            "krypton",
            "Krypton",
            SkipReason::Conflict {
                with: "Lithium".into()
            }
        )]
    );
}

#[tokio::test]
async fn manual_optifine_file_skips_sodium() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let mods = e.dir().join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("OptiFine_1.21.11_HD_U_J7.jar"), b"x").unwrap();
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(
        r.skipped,
        [skipped(
            "sodium",
            "Sodium",
            SkipReason::Conflict {
                with: "OptiFine_1.21.11_HD_U_J7.jar".into()
            }
        )]
    );
    // A disabled OptiFine is not loaded by the game: no conflict.
    std::fs::rename(
        mods.join("OptiFine_1.21.11_HD_U_J7.jar"),
        mods.join("OptiFine_1.21.11_HD_U_J7.jar.disabled"),
    )
    .unwrap();
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    // The file added by hand is never touched.
    assert!(mods.join("OptiFine_1.21.11_HD_U_J7.jar.disabled").is_file());
}

#[tokio::test]
async fn shared_dependency_is_planned_once() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let r = e.resolve(&catalog(), ProfileId::MaxFps).await.unwrap();
    let plan = &r.plans[0];
    let api: Vec<_> = plan
        .files
        .iter()
        .filter(|f| f.version.project_id == "FABRICAP")
        .collect();
    assert_eq!(api.len(), 1);
    for f in plan
        .files
        .iter()
        .filter(|f| ["ENTITYC1", "MORECUL1"].contains(&f.version.project_id.as_str()))
    {
        assert_eq!(f.requires, ["FABRICAP"]);
    }
    let asked = requested(&e.server).await;
    assert_eq!(
        asked
            .iter()
            .filter(|p| p.as_str() == "/v2/project/FABRICAP/version")
            .count(),
        1
    );
}

#[tokio::test]
async fn vanilla_profile_plans_nothing_and_is_recorded() {
    let e = Env::fabric().await;
    let r = e.resolve(&catalog(), ProfileId::Vanilla).await.unwrap();
    assert!(r.plans.is_empty() && r.skipped.is_empty());
    assert_eq!(r.range.as_deref(), Some("1.20.5-1.21.11"));
    assert!(requested(&e.server).await.is_empty());
    let inst = record(
        &e.paths,
        &e.id,
        ProfileId::Vanilla,
        "2026-12-03",
        r.skipped,
        42,
    )
    .unwrap();
    assert_eq!(
        inst.config.profile.as_deref(),
        Some(&ProfileRecord {
            id: ProfileId::Vanilla,
            revision: "2026-12-03".into(),
            applied_at: 42,
            skipped: Vec::new(),
        })
    );
    assert_eq!(
        e.instance_json()["profile"],
        json!({ "id": "vanilla", "revision": "2026-12-03", "appliedAt": 42, "skipped": [] })
    );
    // A vanilla instance can have Vanilla too; it has no range.
    let v = Env::new("1.21.11", None).await;
    let r = v.resolve(&catalog(), ProfileId::Vanilla).await.unwrap();
    assert_eq!(r.range, None);
    assert!(r.plans.is_empty());
}

#[tokio::test]
async fn vanilla_instance_refuses_other_profiles() {
    let v = Env::new("1.21.11", None).await;
    for p in [ProfileId::Balanced, ProfileId::MaxFps] {
        let err = v.resolve(&catalog(), p).await.unwrap_err();
        assert!(matches!(err, Error::ProfileNeedsLoader), "{err}");
    }
    // A loader and version no range covers.
    let old = Env::new("1.8.9", Some(LoaderKind::Fabric)).await;
    let err = old
        .resolve(&catalog(), ProfileId::Balanced)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::ProfileNoRange { game, loader } if game == "1.8.9" && loader == "fabric"),
        "{err}"
    );
    let forge = Env::new("1.21.11", Some(LoaderKind::Forge)).await;
    assert!(matches!(
        forge.resolve(&catalog(), ProfileId::MaxFps).await,
        Err(Error::ProfileNoRange { .. })
    ));
    assert!(requested(&old.server).await.is_empty());
}

#[tokio::test]
async fn record_keeps_unknown_fields_of_instance_json() {
    let e = Env::fabric().await;
    let file = e.dir().join("instance.json");
    let mut doc = e.instance_json();
    doc["fromTheFuture"] = json!({ "keep": [1, 2] });
    std::fs::write(&file, serde_json::to_vec(&doc).unwrap()).unwrap();
    let skipped_slots = vec![
        skipped("krypton", "Krypton", SkipReason::NotAvailable),
        skipped(
            "sodium",
            "Sodium",
            SkipReason::Conflict {
                with: "OptiFine.jar".into(),
            },
        ),
    ];
    record(
        &e.paths,
        &e.id,
        ProfileId::MaxFps,
        "2026-12-03",
        skipped_slots.clone(),
        7,
    )
    .unwrap();
    let doc = e.instance_json();
    assert_eq!(doc["fromTheFuture"], json!({ "keep": [1, 2] }));
    assert_eq!(doc["name"], "Test");
    assert_eq!(
        doc["profile"],
        json!({ "id": "max-fps", "revision": "2026-12-03", "appliedAt": 7, "skipped": [
            { "slot": "krypton", "title": "Krypton", "reason": "notAvailable" },
            { "slot": "sodium", "title": "Sodium", "reason": "conflict", "with": "OptiFine.jar" }
        ]})
    );
    let loaded = load(&e.paths, &e.id).unwrap();
    assert_eq!(loaded.config.profile.unwrap().skipped, skipped_slots);

    // A record a newer build wrote in a shape this one does not know: the instance still loads,
    // and the record stays on disk when something else is saved.
    let mut doc = e.instance_json();
    doc["profile"] = json!({ "id": "ultra", "revision": 3, "skipped": [{ "reason": "new" }] });
    std::fs::write(&file, serde_json::to_vec(&doc).unwrap()).unwrap();
    let loaded = load(&e.paths, &e.id).unwrap();
    assert_eq!(loaded.config.profile, None);
    update(&e.paths, &e.id, |c| c.name = "Renamed".into()).unwrap();
    let doc = e.instance_json();
    assert_eq!(doc["profile"]["id"], "ultra");
    assert_eq!(doc["name"], "Renamed");
}

#[cfg(windows)]
#[tokio::test]
async fn running_instance_refuses_apply() {
    let e = Env::fabric().await;
    e.serve(&[], &[]).await;
    let lock =
        crate::runlock::RunLock::acquire(&crate::runlock::run_lock_path(&e.paths, &e.id).unwrap())
            .unwrap()
            .expect("run lock free");
    for p in [ProfileId::Vanilla, ProfileId::MaxFps] {
        let err = e.resolve(&catalog(), p).await.unwrap_err();
        assert!(matches!(err, Error::InstanceRunning { .. }), "{err}");
    }
    let err = record(&e.paths, &e.id, ProfileId::MaxFps, "r", Vec::new(), 1).unwrap_err();
    assert!(matches!(err, Error::InstanceRunning { .. }), "{err}");
    assert!(e.instance_json().get("profile").is_none());
    assert!(requested(&e.server).await.is_empty());
    drop(lock);
    // Installing goes through `install::install`, which checks the run lock itself as well.
    let r = e.resolve(&catalog(), ProfileId::Balanced).await.unwrap();
    assert_eq!(r.plans.len(), 1);
    assert!(!e.dir().join(BOOK_FILE).exists());
}
