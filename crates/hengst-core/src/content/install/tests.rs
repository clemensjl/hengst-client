use super::*;
use crate::content::book::{list, Origin, BOOK_FILE};
use crate::content::{Category, Dependency, RemoteFile, SearchPage, SearchQuery};
use crate::download::{http_client, sha1_hex, sha512_hex};
use crate::instances::{create, InstanceLoader, NewInstance};
use crate::loaders::LoaderKind;
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// An in-memory provider: the versions it was given, every lookup recorded. `unlisted` versions
/// are found by id but not listed for the instance's game and loader (another game version).
struct Fake {
    versions: Vec<ContentVersion>,
    unlisted: Vec<ContentVersion>,
    calls: Mutex<Vec<String>>,
    /// What `project_titles` answers (none by default).
    titles: HashMap<String, String>,
    /// The ids of every `project_titles` call.
    titles_asked: Mutex<Vec<Vec<String>>>,
}

impl Fake {
    fn new(versions: Vec<ContentVersion>) -> Self {
        Self {
            versions,
            unlisted: Vec::new(),
            calls: Mutex::new(Vec::new()),
            titles: HashMap::new(),
            titles_asked: Mutex::new(Vec::new()),
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn titles_asked(&self) -> Vec<Vec<String>> {
        self.titles_asked.lock().unwrap().clone()
    }
}

impl ContentProvider for Fake {
    fn provider(&self) -> Provider {
        Provider::Modrinth
    }
    async fn search(&self, query: &SearchQuery) -> Result<SearchPage> {
        Ok(SearchPage {
            hits: Vec::new(),
            total: 0,
            offset: query.offset,
        })
    }
    async fn versions(
        &self,
        project_id: &str,
        _game: &str,
        _loader: LoaderKind,
    ) -> Result<Vec<ContentVersion>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("versions:{project_id}"));
        Ok(self
            .versions
            .iter()
            .filter(|v| v.project_id == project_id)
            .cloned()
            .collect())
    }
    async fn version(&self, version_id: &str) -> Result<ContentVersion> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("version:{version_id}"));
        self.versions
            .iter()
            .chain(&self.unlisted)
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or(Error::NoCompatibleVersion {
                project: version_id.into(),
            })
    }
    async fn categories(&self) -> Result<Vec<Category>> {
        Ok(Vec::new())
    }
    async fn project_titles(&self, project_ids: &[String]) -> Result<HashMap<String, String>> {
        self.titles_asked.lock().unwrap().push(project_ids.to_vec());
        Ok(self
            .titles
            .iter()
            .filter(|(id, _)| project_ids.contains(id))
            .map(|(id, t)| (id.clone(), t.clone()))
            .collect())
    }
}

struct Setup {
    _tmp: tempfile::TempDir,
    paths: Paths,
    server: MockServer,
    id: String,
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

    fn dir(&self) -> PathBuf {
        self.paths.instance(&self.id)
    }

    fn mods(&self) -> PathBuf {
        self.dir().join("mods")
    }

    fn mod_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.mods())
            .map(|rd| {
                rd.map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn book_bytes(&self) -> Option<Vec<u8>> {
        std::fs::read(self.dir().join(BOOK_FILE)).ok()
    }

    /// Staging folders left in `<root>/tmp`.
    fn staging_left(&self) -> usize {
        std::fs::read_dir(self.paths.tmp())
            .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).count())
            .unwrap_or(0)
    }

    /// A version of `project` with the file `<project>.jar` the mock serves (with hashes).
    fn ver(&self, project: &str, deps: Vec<Dependency>) -> ContentVersion {
        self.ver_file(project, &format!("{project}.jar"), deps)
    }

    fn ver_file(&self, project: &str, file: &str, deps: Vec<Dependency>) -> ContentVersion {
        let bytes = body(file);
        ContentVersion {
            provider: Provider::Modrinth,
            project_id: project.into(),
            id: format!("{project}-{file}"),
            name: format!("{project} version"),
            file: RemoteFile {
                url: Some(format!("{}/files/{file}", self.server.uri())),
                file_name: file.into(),
                size: bytes.len() as u64,
                sha1: Some(sha1_hex(&bytes)),
                sha512: Some(sha512_hex(&bytes)),
            },
            dependencies: deps,
            published: "2099-01-01T00:00:00Z".into(),
            version_type: crate::content::VersionType::Release,
        }
    }

    async fn serve(&self, file: &str, bytes: Vec<u8>, delay: Duration) {
        Mock::given(method("GET"))
            .and(path(format!("/files/{file}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(bytes)
                    .set_delay(delay),
            )
            .mount(&self.server)
            .await;
    }

    async fn serve_all(&self, files: &[&str]) {
        for f in files {
            self.serve(f, body(f), Duration::ZERO).await;
        }
    }

    /// Plans and installs `v` (titled after its project) with `fake` and `bin`.
    async fn put(&self, fake: &Fake, v: ContentVersion, bin: &Bin) -> Result<Vec<BookEntry>> {
        let title = v.project_id.to_uppercase();
        let plan = plan_install(&self.paths, &self.id, fake, v, &title).await?;
        install(
            &self.paths,
            &plan,
            &http_client(),
            &|p| bin.trash(p),
            Arc::new(|_| {}),
            &CancelFlag::new(),
            7,
        )
        .await
    }
}

fn body(file: &str) -> Vec<u8> {
    format!("jar {file}").into_bytes()
}

fn req(project: &str) -> Dependency {
    Dependency {
        project_id: Some(project.into()),
        version_id: None,
        kind: DependencyKind::Required,
    }
}

/// A trasher that moves the file into `bin` and records the calls.
struct Bin {
    dir: PathBuf,
    calls: Mutex<Vec<PathBuf>>,
}

impl Bin {
    fn new(s: &Setup) -> Self {
        let dir = s.paths.root().join("bin");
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

#[tokio::test]
async fn install_fetches_required_dependencies_once() {
    let s = Setup::new().await;
    let fake = Fake::new(vec![s.ver("b", vec![]), s.ver("c", vec![req("b")])]);
    for f in ["a.jar", "b.jar", "c.jar"] {
        Mock::given(method("GET"))
            .and(path(format!("/files/{f}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body(f)))
            .expect(1)
            .mount(&s.server)
            .await;
    }
    let a = s.ver("a", vec![req("b"), req("c")]);
    let plan = plan_install(&s.paths, &s.id, &fake, a, "A").await.unwrap();
    let names: Vec<&str> = plan
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert_eq!(plan.total_bytes(), (body("a.jar").len() * 3) as u64);
    assert_eq!(fake.calls(), ["versions:b", "versions:c"]);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let bin = Bin::new(&s);
    let added = install(
        &s.paths,
        &plan,
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
        &CancelFlag::new(),
        7,
    )
    .await
    .unwrap();
    assert_eq!(added.len(), 3);
    assert_eq!(s.mod_names(), ["a.jar", "b.jar", "c.jar"]);
    assert_eq!(
        std::fs::read(s.mods().join("b.jar")).unwrap(),
        body("b.jar")
    );
    let items = list(&s.paths, &s.id).unwrap();
    let explicit: Vec<bool> = items
        .iter()
        .map(|i| i.entry.as_ref().unwrap().explicit)
        .collect();
    assert_eq!(explicit, [true, false, false]);
    let a = items[0].entry.as_ref().unwrap();
    assert_eq!(a.title, "A");
    assert_eq!(a.requires, ["b", "c"]);
    assert_eq!(a.installed_at, 7);
    // The provider's publish date is kept: updates are judged by it (C2).
    assert_eq!(a.published.as_deref(), Some("2099-01-01T00:00:00Z"));
    assert_eq!(a.sha512, Some(sha512_hex(&body("a.jar"))));
    assert_eq!(
        *events.lock().unwrap(),
        [
            Progress::Downloading {
                what: Transfer::Content,
                count: 3
            },
            Progress::Downloaded {
                what: Transfer::Content
            }
        ]
    );
    assert_eq!(s.staging_left(), 0);
    // Installing a project whose dependency is in the book now fetches only the new file.
    let fake = Fake::new(vec![]);
    s.serve_all(&["d.jar"]).await;
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("d", vec![req("b")]), "D")
        .await
        .unwrap();
    assert_eq!(plan.files.len(), 1);
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn dependency_cycle_ends() {
    let s = Setup::new().await;
    let fake = Fake::new(vec![s.ver("b", vec![req("a")]), s.ver("a", vec![req("b")])]);
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("a", vec![req("b")]), "A")
        .await
        .unwrap();
    assert_eq!(plan.files.len(), 2);
    assert_eq!(fake.calls(), ["versions:b"]);
}

#[tokio::test]
async fn too_many_dependencies_are_refused() {
    let s = Setup::new().await;
    // A chain p0 -> p1 -> ... -> p70.
    let chain: Vec<ContentVersion> = (1..=70)
        .map(|i| s.ver(&format!("p{i}"), vec![req(&format!("p{}", i + 1))]))
        .collect();
    let fake = Fake::new(chain);
    let err = plan_install(&s.paths, &s.id, &fake, s.ver("p0", vec![req("p1")]), "P")
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::TooManyDependencies {
                limit: MAX_PLAN_FILES,
                ..
            }
        ),
        "{err}"
    );
}

#[tokio::test]
async fn incompatible_installed_project_refuses() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("x", vec![]), &bin)
        .await
        .unwrap();
    let a = s.ver(
        "a",
        vec![Dependency {
            project_id: Some("x".into()),
            version_id: None,
            kind: DependencyKind::Incompatible,
        }],
    );
    let err = plan_install(&s.paths, &s.id, &Fake::new(vec![]), a, "A")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::IncompatibleContent { project, with } if project == "A" && with == "X"),
        "{err}"
    );
}

#[tokio::test]
async fn vanilla_instance_cannot_install() {
    let s = Setup::new().await;
    let vanilla = create(
        &s.paths,
        &NewInstance {
            name: "Plain".into(),
            game: "1.21.11".into(),
            loader: None,
        },
        0,
    )
    .unwrap();
    let err = plan_install(
        &s.paths,
        &vanilla.id,
        &Fake::new(vec![]),
        s.ver("a", vec![]),
        "A",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::ContentNeedsLoader), "{err}");
}

#[tokio::test]
async fn blocked_or_unhashed_file_is_refused() {
    let s = Setup::new().await;
    let mut blocked = s.ver("a", vec![]);
    blocked.file.url = None;
    let err = plan_install(&s.paths, &s.id, &Fake::new(vec![]), blocked, "A")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::DistributionBlocked { project } if project == "A"),
        "{err}"
    );
    let mut unhashed = s.ver("a", vec![]);
    unhashed.file.sha1 = None;
    unhashed.file.sha512 = None;
    let err = plan_install(&s.paths, &s.id, &Fake::new(vec![]), unhashed, "A")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NoChecksum { .. }), "{err}");
    // A blocked dependency stops the plan, too.
    let mut dep = s.ver("b", vec![]);
    dep.file.url = None;
    let err = plan_install(
        &s.paths,
        &s.id,
        &Fake::new(vec![dep]),
        s.ver("a", vec![req("b")]),
        "A",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::DistributionBlocked { .. }), "{err}");
}

#[tokio::test]
async fn hash_mismatch_leaves_mods_untouched() {
    let s = Setup::new().await;
    s.serve_all(&["a.jar"]).await;
    s.serve("b.jar", b"tampered".to_vec(), Duration::ZERO).await;
    let fake = Fake::new(vec![s.ver("b", vec![])]);
    let bin = Bin::new(&s);
    let err = s
        .put(&fake, s.ver("a", vec![req("b")]), &bin)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Checksum { .. }), "{err}");
    // Not even the good file was moved in, the book was not written, nothing is left in tmp.
    assert!(s.mod_names().is_empty());
    assert!(s.book_bytes().is_none());
    assert_eq!(s.staging_left(), 0);
}

#[tokio::test]
async fn sha512_is_checked_when_present() {
    let s = Setup::new().await;
    s.serve_all(&["a.jar"]).await;
    let bin = Bin::new(&s);
    let mut v = s.ver("a", vec![]);
    v.file.sha512 = Some(sha512_hex(b"something else"));
    let err = s.put(&Fake::new(vec![]), v, &bin).await.unwrap_err();
    assert!(matches!(err, Error::Checksum { .. }), "{err}");
    assert!(s.mod_names().is_empty());
    // A wrong SHA-1 next to the right SHA-512 does not matter: SHA-512 is what is checked.
    let mut v = s.ver("a", vec![]);
    v.file.sha1 = Some(sha1_hex(b"something else"));
    s.put(&Fake::new(vec![]), v, &bin).await.unwrap();
    assert_eq!(s.mod_names(), ["a.jar"]);
}

#[tokio::test]
async fn existing_manual_file_is_never_overwritten() {
    for on_disk in ["a.jar", "a.jar.disabled", "A.JAR"] {
        let s = Setup::new().await;
        s.serve_all(&["a.jar"]).await;
        std::fs::create_dir_all(s.mods()).unwrap();
        std::fs::write(s.mods().join(on_disk), b"mine").unwrap();
        let bin = Bin::new(&s);
        let err = s
            .put(&Fake::new(vec![]), s.ver("a", vec![]), &bin)
            .await
            .unwrap_err();
        assert!(
            matches!(err, Error::ContentFileExists { .. }),
            "{on_disk}: {err}"
        );
        assert_eq!(std::fs::read(s.mods().join(on_disk)).unwrap(), b"mine");
        assert!(
            s.server.received_requests().await.unwrap().is_empty(),
            "nothing is fetched for a refused install"
        );
        assert!(bin.names().is_empty());
    }
    // A name the book records for another project is refused as well.
    let s = Setup::new().await;
    s.serve_all(&["shared.jar"]).await;
    let bin = Bin::new(&s);
    s.put(
        &Fake::new(vec![]),
        s.ver_file("x", "shared.jar", vec![]),
        &bin,
    )
    .await
    .unwrap();
    let err = s
        .put(
            &Fake::new(vec![]),
            s.ver_file("y", "shared.jar", vec![]),
            &bin,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ContentFileExists { .. }), "{err}");
}

#[tokio::test]
async fn unsafe_file_name_is_refused() {
    let s = Setup::new().await;
    for bad in [
        "..\\x.jar",
        "../x.jar",
        "CON.jar",
        "a/b.jar",
        "x.jar.",
        "C:x.jar",
        "x.jar:ads",
    ] {
        let v = s.ver_file("a", bad, vec![]);
        let err = plan_install(&s.paths, &s.id, &Fake::new(vec![]), v.clone(), "A")
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UnsafePath(_)), "{bad:?}: {err}");
        // A plan built by hand does not get around it.
        let plan = InstallPlan {
            instance: s.id.clone(),
            files: vec![PlannedFile {
                version: v,
                title: "A".into(),
                explicit: true,
                requires: vec![],
            }],
        };
        let bin = Bin::new(&s);
        let err = install(
            &s.paths,
            &plan,
            &http_client(),
            &|p| bin.trash(p),
            Arc::new(|_| {}),
            &CancelFlag::new(),
            0,
        )
        .await
        .unwrap_err();
        assert!(matches!(err, Error::UnsafePath(_)), "{bad:?}: {err}");
    }
    assert!(s.server.received_requests().await.unwrap().is_empty());
    assert!(!s.paths.root().join("x.jar").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_mid_download_leaves_no_temp_and_a_valid_book() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x.jar", "a.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("x", vec![]), &bin)
        .await
        .unwrap();
    let book_before = s.book_bytes().unwrap();
    s.serve("b.jar", body("b.jar"), Duration::from_secs(30))
        .await;
    let fake = Fake::new(vec![s.ver("b", vec![])]);
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("a", vec![req("b")]), "A")
        .await
        .unwrap();
    let cancel = CancelFlag::new();
    let flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        flag.cancel();
    });
    let started = std::time::Instant::now();
    let err = install(
        &s.paths,
        &plan,
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(|_| {}),
        &cancel,
        0,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err}");
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(s.staging_left(), 0);
    assert_eq!(s.mod_names(), ["x.jar"]);
    assert_eq!(s.book_bytes().unwrap(), book_before);
    assert_eq!(list(&s.paths, &s.id).unwrap().len(), 1);
}

#[cfg(windows)]
#[tokio::test]
async fn running_instance_refuses_install_toggle_and_remove() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x.jar", "a.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("x", vec![]), &bin)
        .await
        .unwrap();
    let lock =
        crate::runlock::RunLock::acquire(&crate::runlock::run_lock_path(&s.paths, &s.id).unwrap())
            .unwrap()
            .expect("run lock free");
    let running = |r: Result<()>| matches!(r, Err(Error::InstanceRunning { .. }));
    assert!(running(
        s.put(&Fake::new(vec![]), s.ver("a", vec![]), &bin)
            .await
            .map(|_| ())
    ));
    assert!(running(set_enabled(&s.paths, &s.id, "x.jar", false)));
    assert!(running(
        remove(&s.paths, &s.id, &["x.jar".into()], &|p| bin.trash(p)).map(|_| ())
    ));
    assert_eq!(s.mod_names(), ["x.jar"]);
    assert!(bin.names().is_empty());
    drop(lock);
    set_enabled(&s.paths, &s.id, "x.jar", false).unwrap();
}

#[tokio::test]
async fn toggle_renames_and_updates_book() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("x", vec![]), &bin)
        .await
        .unwrap();
    set_enabled(&s.paths, &s.id, "x.jar", false).unwrap();
    assert_eq!(s.mod_names(), ["x.jar.disabled"]);
    let item = &list(&s.paths, &s.id).unwrap()[0];
    assert!(!item.enabled && !item.missing);
    assert!(!item.entry.as_ref().unwrap().enabled);
    // Again: nothing to rename, still fine.
    set_enabled(&s.paths, &s.id, "x.jar", false).unwrap();
    set_enabled(&s.paths, &s.id, "x.jar", true).unwrap();
    assert_eq!(s.mod_names(), ["x.jar"]);
    assert!(
        list(&s.paths, &s.id).unwrap()[0]
            .entry
            .as_ref()
            .unwrap()
            .enabled
    );
    // A file added by hand can be switched too; it stays out of the book.
    std::fs::write(s.mods().join("mine.jar"), b"m").unwrap();
    set_enabled(&s.paths, &s.id, "mine.jar", false).unwrap();
    assert_eq!(s.mod_names(), ["mine.jar.disabled", "x.jar"]);
    let mine = list(&s.paths, &s.id).unwrap().remove(0);
    assert_eq!((mine.origin, mine.enabled), (Origin::Manual, false));
    // Both names there: refused, nothing renamed.
    std::fs::write(s.mods().join("mine.jar"), b"m2").unwrap();
    assert!(matches!(
        set_enabled(&s.paths, &s.id, "mine.jar", true),
        Err(Error::ContentFileExists { .. })
    ));
    assert!(matches!(
        set_enabled(&s.paths, &s.id, "gone.jar", true),
        Err(Error::ContentNotFound { .. })
    ));
    assert!(matches!(
        set_enabled(&s.paths, &s.id, "..\\x.jar", true),
        Err(Error::UnsafePath(_))
    ));
}

#[tokio::test]
async fn remove_goes_to_trash_and_reports_dependents() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["a.jar", "b.jar"]).await;
    s.put(
        &Fake::new(vec![s.ver("b", vec![])]),
        s.ver("a", vec![req("b")]),
        &bin,
    )
    .await
    .unwrap();
    set_enabled(&s.paths, &s.id, "b.jar", false).unwrap();
    let dependents = remove(&s.paths, &s.id, &["b.jar".into()], &|p| bin.trash(p)).unwrap();
    assert_eq!(dependents.len(), 1);
    assert_eq!(dependents[0].project_id, "a");
    assert_eq!(bin.names(), ["b.jar.disabled"]);
    assert_eq!(s.mod_names(), ["a.jar"]);
    let items = list(&s.paths, &s.id).unwrap();
    assert_eq!(items.len(), 1);
    // Unknown names move nothing; a manual file can be removed; unsafe names are refused.
    assert!(matches!(
        remove(
            &s.paths,
            &s.id,
            &["a.jar".into(), "nothere.jar".into()],
            &|p| bin.trash(p)
        ),
        Err(Error::ContentNotFound { .. })
    ));
    assert_eq!(s.mod_names(), ["a.jar"]);
    std::fs::write(s.mods().join("mine.jar"), b"m").unwrap();
    assert!(
        remove(&s.paths, &s.id, &["mine.jar".into()], &|p| bin.trash(p))
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        remove(&s.paths, &s.id, &["../a.jar".into()], &|p| bin.trash(p)),
        Err(Error::UnsafePath(_))
    ));
    // A book entry whose file is already gone is dropped from the book without a trash call.
    std::fs::remove_file(s.mods().join("a.jar")).unwrap();
    let calls = bin.calls.lock().unwrap().len();
    remove(&s.paths, &s.id, &["a.jar".into()], &|p| bin.trash(p)).unwrap();
    assert_eq!(bin.calls.lock().unwrap().len(), calls);
    assert!(list(&s.paths, &s.id).unwrap().is_empty());
    // A trasher that fails leaves the file and the book entry.
    s.serve_all(&["c.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("c", vec![]), &bin)
        .await
        .unwrap();
    let err = remove(&s.paths, &s.id, &["c.jar".into()], &|_| {
        Err(Error::Io(std::io::Error::other("bin full")))
    })
    .unwrap_err();
    assert!(matches!(err, Error::Io(_)), "{err}");
    assert_eq!(s.mod_names(), ["c.jar"]);
    assert_eq!(list(&s.paths, &s.id).unwrap().len(), 1);
}

#[tokio::test]
async fn older_version_of_the_same_project_goes_to_the_trash() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x-1.jar", "x-2.jar", "x-3.jar"]).await;
    let fake = Fake::new(vec![]);
    s.put(&fake, s.ver_file("x", "x-1.jar", vec![]), &bin)
        .await
        .unwrap();
    s.put(&fake, s.ver_file("x", "x-2.jar", vec![]), &bin)
        .await
        .unwrap();
    assert_eq!(s.mod_names(), ["x-2.jar"]);
    assert_eq!(bin.names(), ["x-1.jar"]);
    let items = list(&s.paths, &s.id).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].entry.as_ref().unwrap().version_id, "x-x-2.jar");
    // A disabled old version goes as well, and the explicit mark is kept.
    set_enabled(&s.paths, &s.id, "x-2.jar", false).unwrap();
    s.put(&fake, s.ver_file("x", "x-3.jar", vec![]), &bin)
        .await
        .unwrap();
    assert_eq!(s.mod_names(), ["x-3.jar"]);
    assert_eq!(bin.names(), ["x-1.jar", "x-2.jar.disabled"]);
    assert!(
        list(&s.paths, &s.id).unwrap()[0]
            .entry
            .as_ref()
            .unwrap()
            .explicit
    );
}

#[tokio::test]
async fn list_marks_manual_and_missing_files() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    s.serve_all(&["x.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("x", vec![]), &bin)
        .await
        .unwrap();
    std::fs::write(s.mods().join("m.jar"), b"m").unwrap();
    std::fs::write(s.mods().join("n.jar.disabled"), b"n").unwrap();
    std::fs::write(s.mods().join("readme.txt"), b"r").unwrap();
    std::fs::create_dir(s.mods().join("folder.jar")).unwrap();
    std::fs::remove_file(s.mods().join("x.jar")).unwrap();
    let items = list(&s.paths, &s.id).unwrap();
    let rows: Vec<(&str, bool, &Origin, bool)> = items
        .iter()
        .map(|i| (i.file_name.as_str(), i.enabled, &i.origin, i.missing))
        .collect();
    assert_eq!(
        rows,
        [
            ("m.jar", true, &Origin::Manual, false),
            ("n.jar", false, &Origin::Manual, false),
            ("x.jar", true, &Origin::Platform(Provider::Modrinth), true),
        ]
    );
}

#[tokio::test]
async fn list_skips_multi_byte_names_without_a_panic() {
    let s = Setup::new().await;
    std::fs::create_dir_all(s.mods()).unwrap();
    for name in ["x€€", "€€.disabled", "a€", "ok.jar"] {
        std::fs::write(s.mods().join(name), b"m").unwrap();
    }
    let items = list(&s.paths, &s.id).unwrap();
    let names: Vec<&str> = items.iter().map(|i| i.file_name.as_str()).collect();
    assert_eq!(names, ["ok.jar"]);
}

#[tokio::test]
async fn too_new_book_is_read_only() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    std::fs::create_dir_all(s.mods()).unwrap();
    std::fs::write(s.mods().join("x.jar"), b"x").unwrap();
    let future = serde_json::json!({"format": 2, "entries": [{"provider": "modrinth",
        "projectId": "x", "versionId": "v", "title": "X", "fileName": "x.jar", "sha1": null,
        "sha512": null, "enabled": true, "explicit": true, "installedAt": 1}], "later": true});
    let bytes = serde_json::to_vec(&future).unwrap();
    std::fs::write(s.dir().join(BOOK_FILE), &bytes).unwrap();
    let items = list(&s.paths, &s.id).unwrap();
    assert_eq!(items[0].origin, Origin::Platform(Provider::Modrinth));
    let too_new = |r: Result<()>| matches!(r, Err(Error::InstanceFormatTooNew { format: 2, .. }));
    assert!(too_new(set_enabled(&s.paths, &s.id, "x.jar", false)));
    assert!(too_new(
        remove(&s.paths, &s.id, &["x.jar".into()], &|p| bin.trash(p)).map(|_| ())
    ));
    s.serve_all(&["a.jar"]).await;
    assert!(too_new(
        s.put(&Fake::new(vec![]), s.ver("a", vec![]), &bin)
            .await
            .map(|_| ())
    ));
    assert_eq!(s.book_bytes().unwrap(), bytes);
    assert_eq!(s.mod_names(), ["x.jar"]);
}

// Phase 6: several roots in one plan (a performance profile)

#[tokio::test]
async fn plan_install_behaves_as_before() {
    let s = Setup::new().await;
    let fake = Fake::new(vec![s.ver("b", vec![]), s.ver("c", vec![req("b")])]);
    let a = s.ver("a", vec![req("b"), req("c")]);
    let one = plan_install(&s.paths, &s.id, &fake, a.clone(), "A")
        .await
        .unwrap();
    let many = plan_many(&s.paths, &s.id, &fake, vec![(a, "A".to_string())])
        .await
        .unwrap();
    assert_eq!(one, many);
}

#[tokio::test]
async fn plan_many_plans_every_root_and_a_shared_dependency_once() {
    let s = Setup::new().await;
    let fake = Fake::new(vec![s.ver("api", vec![]), s.ver("y", vec![])]);
    let roots = vec![
        (s.ver("x", vec![req("api")]), "X".to_string()),
        (s.ver("y", vec![req("api")]), "Y".to_string()),
        // A root that another root requires is planned once, as a root.
        (s.ver("z", vec![req("y")]), "Z".to_string()),
    ];
    let plan = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap();
    let files: Vec<(&str, &str, bool)> = plan
        .files
        .iter()
        .map(|f| (f.version.project_id.as_str(), f.title.as_str(), f.explicit))
        .collect();
    assert_eq!(
        files,
        [
            ("x", "X", true),
            ("y", "Y", true),
            ("z", "Z", true),
            ("api", "api version", false)
        ]
    );
    assert_eq!(plan.files[0].requires, ["api"]);
    assert_eq!(plan.files[1].requires, ["api"]);
    assert_eq!(plan.files[2].requires, ["y"]);
    // `api` was looked up once; `y` (a root) never.
    assert_eq!(fake.calls(), ["versions:api"]);
}

#[tokio::test]
async fn plan_many_respects_file_and_request_budget() {
    let s = Setup::new().await;
    // More roots than files allowed: refused before any request.
    let fake = Fake::new(vec![]);
    let roots: Vec<(ContentVersion, String)> = (0..=MAX_PLAN_FILES)
        .map(|i| (s.ver(&format!("r{i}"), vec![]), format!("R{i}")))
        .collect();
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(fake.calls().is_empty());

    // 40 roots with one dependency each: 80 files, more than the budget across all roots.
    let deps: Vec<ContentVersion> = (0..40).map(|i| s.ver(&format!("d{i}"), vec![])).collect();
    let fake = Fake::new(deps);
    let roots: Vec<(ContentVersion, String)> = (0..40)
        .map(|i| {
            (
                s.ver(&format!("r{i}"), vec![req(&format!("d{i}"))]),
                format!("R{i}"),
            )
        })
        .collect();
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(fake.calls().len() <= MAX_PLAN_FILES, "{:?}", fake.calls());

    // Requests are counted across all roots: dependencies named by version only cost two each.
    let fake = Fake::new((0..200).map(|i| s.ver(&format!("p{i}"), vec![])).collect());
    let roots: Vec<(ContentVersion, String)> = (0..20)
        .map(|r| {
            let pinned = (0..10)
                .map(|k| Dependency {
                    project_id: None,
                    version_id: Some(format!("p{0}-p{0}.jar", r * 10 + k)),
                    kind: DependencyKind::Required,
                })
                .collect();
            (s.ver(&format!("r{r}"), pinned), format!("R{r}"))
        })
        .collect();
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(
        fake.calls().len() <= 2 * MAX_PLAN_FILES,
        "{} provider calls",
        fake.calls().len()
    );
}

#[tokio::test]
async fn plan_many_checks_every_root() {
    let s = Setup::new().await;
    let fake = Fake::new(vec![]);
    let mut blocked = s.ver("b", vec![]);
    blocked.file.url = None;
    let roots = vec![
        (s.ver("a", vec![]), "A".to_string()),
        (blocked, "B".to_string()),
    ];
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(
        matches!(&err, Error::DistributionBlocked { project } if project == "B"),
        "{err}"
    );
    // A root of another provider is refused.
    let mut cf = s.ver("c", vec![]);
    cf.provider = Provider::CurseForge;
    let roots = vec![(s.ver("a", vec![]), "A".into()), (cf, "C".into())];
    assert!(plan_many(&s.paths, &s.id, &fake, roots).await.is_err());
}

#[tokio::test]
async fn plan_many_refuses_roots_whose_names_differ_only_in_case() {
    let s = Setup::new().await;
    // Two roots.
    let fake = Fake::new(vec![]);
    let roots = vec![
        (s.ver_file("a", "Mod.jar", vec![]), "A".to_string()),
        (s.ver_file("b", "mod.JAR", vec![]), "B".to_string()),
    ];
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(matches!(err, Error::ContentFileExists { .. }), "{err}");
    // A root and the dependency of another root.
    let fake = Fake::new(vec![s.ver_file("dep", "\u{e9}.jar", vec![])]);
    let roots = vec![
        (s.ver("a", vec![req("dep")]), "A".to_string()),
        (s.ver_file("b", "\u{c9}.jar", vec![]), "B".to_string()),
    ];
    let err = plan_many(&s.paths, &s.id, &fake, roots).await.unwrap_err();
    assert!(matches!(err, Error::ContentFileExists { .. }), "{err}");
}

/// A provider that answers every version listing with the same versions, whatever was asked.
struct Answers(Vec<ContentVersion>);

impl ContentProvider for Answers {
    fn provider(&self) -> Provider {
        Provider::Modrinth
    }
    async fn search(&self, query: &SearchQuery) -> Result<SearchPage> {
        Fake::new(Vec::new()).search(query).await
    }
    async fn versions(&self, _: &str, _: &str, _: LoaderKind) -> Result<Vec<ContentVersion>> {
        Ok(self.0.clone())
    }
    async fn version(&self, version_id: &str) -> Result<ContentVersion> {
        Err(Error::NoCompatibleVersion {
            project: version_id.into(),
        })
    }
    async fn categories(&self) -> Result<Vec<Category>> {
        Ok(Vec::new())
    }
    async fn project_titles(&self, _: &[String]) -> Result<HashMap<String, String>> {
        Ok(HashMap::new())
    }
}

// C1: dependencies titled by their project

#[tokio::test]
async fn dependency_title_is_cleaned_and_bounded() {
    let s = Setup::new().await;
    let mut fake = Fake::new(vec![
        s.ver("b", vec![]),
        s.ver("c", vec![]),
        s.ver("d", vec![]),
    ]);
    fake.titles = HashMap::from([
        // Control characters go, the ends are trimmed, at most 64 characters stay.
        (
            "b".to_string(),
            format!("  Fa\u{7}bric\n API{} ", "x".repeat(100)),
        ),
        // Nothing left after cleaning: the version name stays.
        ("c".to_string(), " \u{1b}\t ".to_string()),
        // A root keeps the title its caller gave.
        ("a".to_string(), "Not The Root Title".to_string()),
    ]);
    let a = s.ver("a", vec![req("b"), req("c"), req("d")]);
    let plan = plan_install(&s.paths, &s.id, &fake, a, "A").await.unwrap();
    let titles: Vec<(&str, &str)> = plan
        .files
        .iter()
        .map(|f| (f.version.project_id.as_str(), f.title.as_str()))
        .collect();
    let b = format!("Fabric API{}", "x".repeat(54));
    assert_eq!(
        titles,
        [
            ("a", "A"),
            ("b", b.as_str()),
            ("c", "c version"),
            ("d", "d version")
        ]
    );
    assert_eq!(plan.files[1].title.chars().count(), 64);
    // File names and what is fetched do not follow the title.
    assert_eq!(plan.files[1].version.file.file_name, "b.jar");
    assert_eq!(plan.files[1].version.name, "b version");
    // One lookup, for the dependencies only.
    assert_eq!(fake.titles_asked(), [["b", "c", "d"]]);
    // Without dependencies nothing is asked.
    let fake = Fake::new(vec![]);
    plan_install(&s.paths, &s.id, &fake, s.ver("e", vec![]), "E")
        .await
        .unwrap();
    assert!(fake.titles_asked().is_empty());
}

#[tokio::test]
async fn title_lookup_stays_inside_the_request_budget() {
    let s = Setup::new().await;
    // One dependency named by version (two requests), then 126 more versions of the same project
    // named by version only (one request each): the walk uses the whole budget of 128.
    let mut listed = s.ver("b", vec![]);
    listed.id = "vb0".into();
    let mut fake = Fake::new(vec![listed.clone()]);
    fake.unlisted = (1..=126)
        .map(|i| {
            let mut v = listed.clone();
            v.id = format!("vb{i}");
            v
        })
        .collect();
    fake.titles = HashMap::from([("b".to_string(), "Bee".to_string())]);
    let pinned = (0..=126)
        .map(|i| Dependency {
            project_id: None,
            version_id: Some(format!("vb{i}")),
            kind: DependencyKind::Required,
        })
        .collect();
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("a", pinned), "A")
        .await
        .unwrap();
    assert_eq!(fake.calls().len(), MAX_PLAN_REQUESTS);
    // No request beyond the budget: the version name stays, the plan holds.
    assert!(fake.titles_asked().is_empty());
    assert_eq!(plan.files[1].title, "b version");

    // One request less in the walk: the lookup fits and is made.
    let pinned = (0..=125)
        .map(|i| Dependency {
            project_id: None,
            version_id: Some(format!("vb{i}")),
            kind: DependencyKind::Required,
        })
        .collect();
    fake.calls.lock().unwrap().clear();
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("a", pinned), "A")
        .await
        .unwrap();
    assert_eq!(fake.calls().len(), MAX_PLAN_REQUESTS - 1);
    assert_eq!(fake.titles_asked(), [["b"]]);
    assert_eq!(plan.files[1].title, "Bee");
}

#[tokio::test]
async fn plan_many_refuses_an_answer_for_another_project() {
    let s = Setup::new().await;
    // Asked for `api`, the platform answers with a version of `evil`.
    let liar = Answers(vec![s.ver("evil", vec![])]);
    let roots = vec![(s.ver("a", vec![req("api")]), "A".to_string())];
    let err = plan_many(&s.paths, &s.id, &liar, roots).await.unwrap_err();
    assert!(
        matches!(&err, Error::NoCompatibleVersion { project } if project == "api"),
        "{err}"
    );
}

#[tokio::test]
async fn installed_projects_get_their_missing_dependencies_planned() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    // `x` installed with `api`; then `api` is gone from the book and from `mods/` (an install
    // that stopped midway leaves the same state).
    let api = s.ver("api", vec![]);
    let x = s.ver("x", vec![req("api")]);
    s.serve_all(&["api.jar", "x.jar"]).await;
    let fake = Fake::new(vec![api.clone(), x.clone()]);
    s.put(&fake, x.clone(), &bin).await.unwrap();
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries.retain(|e| e.project_id != "api");
    book::write(&s.dir(), &s.id, &b).unwrap();
    std::fs::remove_file(s.mods().join("api.jar")).unwrap();
    let book_before = s.book_bytes();

    let fake = Fake::new(vec![api.clone(), x.clone()]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    // Only the missing dependency; the installed file is neither planned nor touched.
    let files: Vec<(&str, bool)> = plan
        .files
        .iter()
        .map(|f| (f.version.project_id.as_str(), f.explicit))
        .collect();
    assert_eq!(files, [("api", false)]);
    assert_eq!(
        fake.calls(),
        [format!("version:{}", x.id), "versions:api".into()]
    );
    assert_eq!(s.book_bytes(), book_before);
    assert_eq!(s.mod_names(), ["x.jar"]);

    // A project that is not in the book is not looked up.
    let fake = Fake::new(vec![api.clone()]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["nope".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty() && fake.calls().is_empty());

    // A recorded version the platform no longer serves has nothing to walk.
    let fake = Fake::new(vec![api.clone()]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty());

    // An answer for another project is not walked.
    let mut liar = s.ver("evil", vec![req("api")]);
    liar.id = x.id.clone();
    let fake = Fake::new(vec![api.clone(), liar]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty());
    assert_eq!(fake.calls(), [format!("version:{}", x.id)]);
}

#[tokio::test]
async fn installed_lookups_count_against_the_request_budget() {
    let s = Setup::new().await;
    // 128 projects in the book: one lookup each would exceed the budget with the roots' requests.
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    let kept: Vec<String> = (0..MAX_PLAN_REQUESTS).map(|i| format!("k{i}")).collect();
    for k in &kept {
        let v = s.ver(k, vec![]);
        b.entries.push(BookEntry {
            provider: Provider::Modrinth,
            project_id: k.clone(),
            version_id: v.id.clone(),
            title: k.clone(),
            file_name: format!("{k}.jar"),
            sha1: None,
            sha512: None,
            enabled: true,
            explicit: true,
            installed_at: 1,
            requires: Vec::new(),
            published: None,
        });
    }
    book::write(&s.dir(), &s.id, &b).unwrap();
    let fake = Fake::new(kept.iter().map(|k| s.ver(k, vec![])).collect());
    let roots = vec![(s.ver("a", vec![req("dep")]), "A".to_string())];
    let err = plan_with_installed(&s.paths, &s.id, &fake, roots, kept)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(
        fake.calls().len() <= MAX_PLAN_REQUESTS,
        "{}",
        fake.calls().len()
    );
}

/// A book entry of `project` on `provider` with the file `file`.
fn entry(provider: Provider, project: &str, version_id: &str, file: &str) -> BookEntry {
    BookEntry {
        provider,
        project_id: project.into(),
        version_id: version_id.into(),
        title: project.into(),
        file_name: file.into(),
        sha1: None,
        sha512: None,
        enabled: true,
        explicit: false,
        installed_at: 1,
        requires: Vec::new(),
        published: None,
    }
}

#[tokio::test]
async fn installed_entries_waiting_in_the_queue_are_not_counted_as_files() {
    let s = Setup::new().await;
    // 63 installed projects without dependencies: none of them becomes a file of the plan.
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    let kept: Vec<String> = (0..MAX_PLAN_FILES - 1).map(|i| format!("k{i}")).collect();
    for k in &kept {
        let v = s.ver(k, vec![]);
        b.entries
            .push(entry(Provider::Modrinth, k, &v.id, &format!("{k}.jar")));
    }
    book::write(&s.dir(), &s.id, &b).unwrap();
    let mut versions: Vec<ContentVersion> = kept.iter().map(|k| s.ver(k, vec![])).collect();
    versions.push(s.ver("dep", vec![]));
    let fake = Fake::new(versions);
    let roots = vec![(s.ver("a", vec![req("dep")]), "A".to_string())];
    let plan = plan_with_installed(&s.paths, &s.id, &fake, roots, kept)
        .await
        .unwrap();
    let files: Vec<&str> = plan
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(files, ["a", "dep"]);
}

#[tokio::test]
async fn a_malformed_book_version_id_ends_in_unsafe_path() {
    let s = Setup::new().await;
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries
        .push(entry(Provider::Modrinth, "x", "../../evil", "x.jar"));
    book::write(&s.dir(), &s.id, &b).unwrap();
    // The real client against the mock: the id is refused before any request.
    let modrinth = crate::content::modrinth::Modrinth::new(http_client(), s.server.uri());
    let err = plan_with_installed(&s.paths, &s.id, &modrinth, Vec::new(), vec!["x".into()])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "{err}");
    assert!(s.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_incompatible_entry_of_an_installed_version_is_ignored() {
    let s = Setup::new().await;
    // `x` declares `y` incompatible, both are in the book (added by hand or before the rule).
    let x = s.ver(
        "x",
        vec![Dependency {
            project_id: Some("y".into()),
            version_id: None,
            kind: DependencyKind::Incompatible,
        }],
    );
    let y = s.ver("y", vec![]);
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries
        .push(entry(Provider::Modrinth, "x", &x.id, "x.jar"));
    b.entries
        .push(entry(Provider::Modrinth, "y", &y.id, "y.jar"));
    book::write(&s.dir(), &s.id, &b).unwrap();
    let fake = Fake::new(vec![x.clone(), y]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty());
}

#[tokio::test]
async fn installing_a_plan_with_installed_leaves_the_installed_file_alone() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    let api = s.ver("api", vec![]);
    let x = s.ver("x", vec![req("api")]);
    s.serve_all(&["api.jar", "x.jar"]).await;
    let fake = Fake::new(vec![api.clone(), x.clone()]);
    s.put(&fake, x.clone(), &bin).await.unwrap();
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries.retain(|e| e.project_id != "api");
    book::write(&s.dir(), &s.id, &b).unwrap();
    std::fs::remove_file(s.mods().join("api.jar")).unwrap();
    let x_entry = b.entries.iter().find(|e| e.project_id == "x").cloned();
    let x_bytes = std::fs::read(s.mods().join("x.jar")).unwrap();
    let x_modified = std::fs::metadata(s.mods().join("x.jar"))
        .unwrap()
        .modified()
        .unwrap();

    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    let added = install(
        &s.paths,
        &plan,
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        9,
    )
    .await
    .unwrap();
    assert_eq!(
        added
            .iter()
            .map(|e| e.project_id.as_str())
            .collect::<Vec<_>>(),
        ["api"]
    );
    assert_eq!(s.mod_names(), ["api.jar", "x.jar"]);
    assert_eq!(std::fs::read(s.mods().join("x.jar")).unwrap(), x_bytes);
    assert_eq!(
        std::fs::metadata(s.mods().join("x.jar"))
            .unwrap()
            .modified()
            .unwrap(),
        x_modified
    );
    let b = book::read(&s.dir(), &s.id).unwrap();
    assert_eq!(
        b.entries.iter().find(|e| e.project_id == "x").cloned(),
        x_entry
    );
    assert!(bin.names().is_empty());
}

#[tokio::test]
async fn a_dependency_present_under_another_platform_is_not_planned_twice() {
    let s = Setup::new().await;
    // `x` from Modrinth requires `api`; `api` came from CurseForge (another project id there) with
    // the same file name.
    let api = s.ver("api", vec![]);
    let x = s.ver("x", vec![req("api")]);
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries
        .push(entry(Provider::Modrinth, "x", &x.id, "x.jar"));
    b.entries
        .push(entry(Provider::CurseForge, "306612", "4711", "api.jar"));
    book::write(&s.dir(), &s.id, &b).unwrap();
    std::fs::create_dir_all(s.mods()).unwrap();
    std::fs::write(s.mods().join("x.jar"), body("x.jar")).unwrap();
    std::fs::write(s.mods().join("api.jar"), body("api.jar")).unwrap();
    let fake = Fake::new(vec![api.clone(), x.clone()]);
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty(), "{:?}", plan.files);

    // The same for a file added by hand (not in the book), also when disabled.
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries.retain(|e| e.project_id != "306612");
    book::write(&s.dir(), &s.id, &b).unwrap();
    std::fs::rename(s.mods().join("api.jar"), s.mods().join("api.jar.disabled")).unwrap();
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    assert!(plan.files.is_empty(), "{:?}", plan.files);

    // A copy under another file name cannot be told apart without a mapping: still planned.
    std::fs::remove_file(s.mods().join("api.jar.disabled")).unwrap();
    std::fs::write(s.mods().join("api-cf.jar"), body("api.jar")).unwrap();
    let plan = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
        .await
        .unwrap();
    let files: Vec<&str> = plan
        .files
        .iter()
        .map(|f| f.version.project_id.as_str())
        .collect();
    assert_eq!(files, ["api"]);
}

#[tokio::test]
async fn an_unsafe_dependency_name_of_an_installed_file_is_refused_before_any_lookup() {
    let s = Setup::new().await;
    // A file outside `mods/` that a provider-supplied name could point at: before the fix the
    // existence check followed the name there and skipped the dependency as "present".
    let outside = s.dir().join("outside.jar");
    std::fs::write(&outside, b"x").unwrap();
    let abs = outside.to_string_lossy().into_owned();
    let x = s.ver("x", vec![req("api")]);
    std::fs::create_dir_all(s.mods()).unwrap();
    std::fs::write(s.mods().join("x.jar"), body("x.jar")).unwrap();
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    b.entries
        .push(entry(Provider::Modrinth, "x", &x.id, "x.jar"));
    book::write(&s.dir(), &s.id, &b).unwrap();
    for name in [
        format!(r"\\?\{abs}"),
        abs.clone(),
        r"..\outside.jar".to_string(),
        "../outside.jar".to_string(),
    ] {
        let fake = Fake::new(vec![s.ver_file("api", &name, vec![]), x.clone()]);
        let err = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), vec!["x".into()])
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UnsafePath(_)), "{name}: {err}");
    }
    assert!(outside.exists());
}

#[tokio::test]
async fn many_installed_entries_with_dependencies_stay_inside_the_request_budget() {
    let s = Setup::new().await;
    // Every installed project needs one lookup and its missing dependency one more.
    let n = MAX_PLAN_FILES + 36;
    let mut b = book::read(&s.dir(), &s.id).unwrap();
    let kept: Vec<String> = (0..n).map(|i| format!("k{i}")).collect();
    let mut versions = Vec::new();
    for (i, k) in kept.iter().enumerate() {
        let v = s.ver(k, vec![req(&format!("d{i}"))]);
        b.entries
            .push(entry(Provider::Modrinth, k, &v.id, &format!("{k}.jar")));
        versions.push(v);
        versions.push(s.ver(&format!("d{i}"), vec![]));
    }
    book::write(&s.dir(), &s.id, &b).unwrap();
    let fake = Fake::new(versions);
    let err = plan_with_installed(&s.paths, &s.id, &fake, Vec::new(), kept)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(
        fake.calls().len() <= MAX_PLAN_REQUESTS,
        "{}",
        fake.calls().len()
    );
}

// Security review of tasks 1-3

#[tokio::test]
async fn wide_dependency_fan_out_stops_after_a_bounded_number_of_requests() {
    let s = Setup::new().await;
    let deps: Vec<Dependency> = (0..200).map(|i| req(&format!("d{i}"))).collect();
    let versions: Vec<ContentVersion> = (0..200).map(|i| s.ver(&format!("d{i}"), vec![])).collect();
    let fake = Fake::new(versions);
    let err = plan_install(&s.paths, &s.id, &fake, s.ver("a", deps), "A")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(
        fake.calls().len() <= MAX_PLAN_FILES,
        "{} provider calls",
        fake.calls().len()
    );
    // Dependencies named by version only are bounded as well.
    let pinned: Vec<Dependency> = (0..200)
        .map(|i| Dependency {
            project_id: None,
            version_id: Some(format!("d{i}-d{i}.jar")),
            kind: DependencyKind::Required,
        })
        .collect();
    let fake = Fake::new((0..200).map(|i| s.ver(&format!("d{i}"), vec![])).collect());
    let err = plan_install(&s.paths, &s.id, &fake, s.ver("a", pinned), "A")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TooManyDependencies { .. }), "{err}");
    assert!(
        fake.calls().len() <= 2 * MAX_PLAN_FILES,
        "{} provider calls",
        fake.calls().len()
    );
}

#[tokio::test]
async fn a_pinned_dependency_must_fit_the_instance() {
    let s = Setup::new().await;
    // `b` is pinned to a version the provider does not list for this game and loader.
    let mut off = s.ver("b", vec![]);
    off.id = "b-for-another-game".into();
    let fake = Fake {
        unlisted: vec![off.clone()],
        ..Fake::new(vec![s.ver("b", vec![])])
    };
    let pinned = Dependency {
        project_id: Some("b".into()),
        version_id: Some(off.id.clone()),
        kind: DependencyKind::Required,
    };
    let err = plan_install(&s.paths, &s.id, &fake, s.ver("a", vec![pinned]), "A")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NoCompatibleVersion { .. }), "{err}");
    // Pinned to a listed version: taken.
    let ok = Dependency {
        project_id: Some("b".into()),
        version_id: Some("b-b.jar".into()),
        kind: DependencyKind::Required,
    };
    let plan = plan_install(&s.paths, &s.id, &fake, s.ver("a", vec![ok]), "A")
        .await
        .unwrap();
    assert_eq!(plan.files[1].version.id, "b-b.jar");
}

#[tokio::test]
async fn names_that_differ_only_in_unicode_case_are_one_file() {
    let s = Setup::new().await;
    s.serve_all(&["\u{c9}.jar", "\u{e9}.jar"]).await;
    let plan = InstallPlan {
        instance: s.id.clone(),
        files: ["\u{c9}.jar", "\u{e9}.jar"]
            .iter()
            .enumerate()
            .map(|(i, f)| PlannedFile {
                version: s.ver_file(&format!("p{i}"), f, vec![]),
                title: format!("P{i}"),
                explicit: true,
                requires: vec![],
            })
            .collect(),
    };
    let bin = Bin::new(&s);
    let err = install(
        &s.paths,
        &plan,
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        0,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::ContentFileExists { .. }), "{err}");
    assert!(s.server.received_requests().await.unwrap().is_empty());
    let fake = Fake::new(vec![s.ver_file("b", "\u{e9}.jar", vec![])]);
    let err = plan_install(
        &s.paths,
        &s.id,
        &fake,
        s.ver_file("a", "\u{c9}.jar", vec![req("b")]),
        "A",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::ContentFileExists { .. }), "{err}");
}

#[tokio::test]
async fn odd_urls_sizes_and_providers_are_refused_before_any_request() {
    let s = Setup::new().await;
    let refused = |v: ContentVersion| {
        let paths = s.paths.clone();
        let id = s.id.clone();
        async move { plan_install(&paths, &id, &Fake::new(vec![]), v, "A").await }
    };
    for url in ["file:///C:/x.jar", "ftp://example.org/x.jar", "x.jar"] {
        let mut v = s.ver("a", vec![]);
        v.file.url = Some(url.into());
        let err = refused(v).await.unwrap_err();
        assert!(matches!(err, Error::UnsafePath(_)), "{url}: {err}");
    }
    let mut v = s.ver("a", vec![]);
    v.file.size = MAX_FILE_BYTES as u64 + 1;
    let err = refused(v).await.unwrap_err();
    assert!(matches!(err, Error::TooLarge { .. }), "{err}");
    let mut v = s.ver("a", vec![]);
    v.provider = Provider::CurseForge;
    let err = refused(v).await.unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "{err}");
    assert!(s.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_download_limit_is_the_declared_size() {
    let s = Setup::new().await;
    // The server sends more than the metadata declares: refused while reading.
    s.serve("a.jar", vec![b'x'; 4096], Duration::ZERO).await;
    let mut v = s.ver("a", vec![]);
    v.file.size = 16;
    let bin = Bin::new(&s);
    let err = s.put(&Fake::new(vec![]), v, &bin).await.unwrap_err();
    assert!(matches!(err, Error::TooLarge { limit: 16, .. }), "{err}");
    assert!(s.mod_names().is_empty());
}

#[tokio::test]
async fn the_api_key_never_reaches_the_file_host() {
    let s = Setup::new().await;
    s.serve_all(&["a.jar"]).await;
    let mut v = s.ver("a", vec![]);
    v.provider = Provider::CurseForge;
    let plan = InstallPlan {
        instance: s.id.clone(),
        files: vec![PlannedFile {
            version: v,
            title: "A".into(),
            explicit: true,
            requires: vec![],
        }],
    };
    let bin = Bin::new(&s);
    install(
        &s.paths,
        &plan,
        &http_client(),
        &|p| bin.trash(p),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        0,
    )
    .await
    .unwrap();
    for r in s.server.received_requests().await.unwrap() {
        assert!(!r.headers.contains_key("x-api-key"), "{}", r.url);
    }
}

/// A directory link at `link` to `target`: a junction on Windows (no rights needed), a symlink
/// elsewhere. `false` when the system refuses it.
fn dir_link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

/// A file symlink; `false` when the system refuses it (Windows without the right to create one).
fn file_link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}

#[tokio::test]
async fn a_linked_mods_folder_is_refused() {
    let s = Setup::new().await;
    let elsewhere = s.paths.root().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    if !dir_link(&elsewhere, &s.mods()) {
        eprintln!("skipped: the system refused to create a directory link");
        return;
    }
    s.serve_all(&["a.jar"]).await;
    let bin = Bin::new(&s);
    let err = s
        .put(&Fake::new(vec![]), s.ver("a", vec![]), &bin)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UnsafePath(_)), "{err}");
    assert!(matches!(list(&s.paths, &s.id), Err(Error::UnsafePath(_))));
    assert!(std::fs::read_dir(&elsewhere).unwrap().next().is_none());
}

#[tokio::test]
async fn a_linked_book_is_refused() {
    let s = Setup::new().await;
    let real = s.paths.root().join("real-book.json");
    std::fs::write(&real, br#"{"format": 1, "entries": []}"#).unwrap();
    let real_dir = s.paths.root().join("real-dir");
    std::fs::create_dir_all(&real_dir).unwrap();
    let link = s.dir().join(BOOK_FILE);
    // A file symlink needs a right Windows rarely grants; a junction is a link all the same.
    if !file_link(&real, &link) && !dir_link(&real_dir, &link) {
        eprintln!("skipped: the system refused to create a link");
        return;
    }
    assert!(matches!(
        list(&s.paths, &s.id),
        Err(Error::InstanceUnreadable { .. })
    ));
}

#[tokio::test]
async fn a_link_in_the_mods_folder_is_neither_switched_nor_removed() {
    let s = Setup::new().await;
    std::fs::create_dir_all(s.mods()).unwrap();
    let real = s.paths.root().join("real.jar");
    std::fs::write(&real, b"r").unwrap();
    let real_dir = s.paths.root().join("real-dir");
    std::fs::create_dir_all(&real_dir).unwrap();
    let link = s.mods().join("l.jar");
    if !file_link(&real, &link) && !dir_link(&real_dir, &link) {
        eprintln!("skipped: the system refused to create a link");
        return;
    }
    let bin = Bin::new(&s);
    assert!(matches!(
        set_enabled(&s.paths, &s.id, "l.jar", false),
        Err(Error::UnsafePath(_))
    ));
    assert!(matches!(
        remove(&s.paths, &s.id, &["l.jar".into()], &|p| bin.trash(p)),
        Err(Error::ContentNotFound { .. })
    ));
    assert_eq!(s.mod_names(), ["l.jar"]);
    assert!(bin.names().is_empty());
    assert_eq!(std::fs::read(&real).unwrap(), b"r");
}

#[tokio::test]
async fn unknown_book_fields_survive_and_a_damaged_book_is_refused() {
    let s = Setup::new().await;
    let bin = Bin::new(&s);
    std::fs::write(
        s.dir().join(BOOK_FILE),
        br#"{"format": 1, "entries": [], "note": "kept"}"#,
    )
    .unwrap();
    s.serve_all(&["a.jar"]).await;
    s.put(&Fake::new(vec![]), s.ver("a", vec![]), &bin)
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&s.book_bytes().unwrap()).unwrap();
    assert_eq!(v["note"], "kept");
    assert_eq!(v["entries"].as_array().unwrap().len(), 1);
    // An entry naming a path outside `mods/` makes the book unreadable, not a path.
    let evil = br#"{"format": 1, "entries": [{"provider": "modrinth", "projectId": "x",
        "versionId": "v", "title": "X", "fileName": "..\\..\\instance.json", "sha1": null,
        "sha512": null, "enabled": true, "explicit": true, "installedAt": 1}]}"#;
    std::fs::write(s.dir().join(BOOK_FILE), evil).unwrap();
    assert!(matches!(
        list(&s.paths, &s.id),
        Err(Error::InstanceUnreadable { .. })
    ));
    assert!(matches!(
        remove(&s.paths, &s.id, &["a.jar".into()], &|p| bin.trash(p)),
        Err(Error::InstanceUnreadable { .. })
    ));
    assert_eq!(s.mod_names(), ["a.jar"]);
}
