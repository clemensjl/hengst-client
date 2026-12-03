use super::*;
use crate::content::book::{list, Origin, BOOK_FILE};
use crate::content::Provider;
use crate::download::{http_client, sha1_hex, sha512_hex};
use crate::instances;
use crate::loaders::LoaderKind;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Reading as in production, but files may come from the local mock (http, any port).
fn local() -> Policy {
    Policy {
        limits: LIMITS,
        hosts: &["127.0.0.1"],
        https_only: false,
    }
}

fn body(name: &str) -> Vec<u8> {
    format!("file {name}").into_bytes()
}

fn fabric() -> Value {
    json!({"minecraft": "1.21.11", "fabric-loader": "0.16.10"})
}

fn index(files: Value, deps: Value) -> Value {
    json!({"formatVersion": 1, "game": "minecraft", "versionId": "1.2.0",
        "name": "Test Pack", "summary": "s", "files": files, "dependencies": deps})
}

/// A `files[]` item for `path`, fetched from `url`, with the hashes of `body(path)`.
fn item(path: &str, url: &str, client: Option<&str>) -> Value {
    let b = body(path);
    json!({"path": path, "hashes": {"sha1": sha1_hex(&b), "sha512": sha512_hex(&b)},
        "env": client.map(|c| json!({"client": c, "server": "required"})),
        "downloads": [url], "fileSize": b.len()})
}

struct Setup {
    tmp: tempfile::TempDir,
    paths: Paths,
    server: MockServer,
    n: Mutex<u32>,
}

impl Setup {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("root"));
        Self {
            tmp,
            paths,
            server: MockServer::start().await,
            n: Mutex::new(0),
        }
    }

    fn url(&self, name: &str) -> String {
        format!("{}/files/{name}", self.server.uri())
    }

    /// A `files[]` item served by the mock.
    fn local_item(&self, path: &str, client: Option<&str>) -> Value {
        item(path, &self.url(path.rsplit('/').next().unwrap()), client)
    }

    async fn serve(&self, path: &str, bytes: Vec<u8>) {
        Mock::given(method("GET"))
            .and(wiremock::matchers::path(format!(
                "/files/{}",
                path.rsplit('/').next().unwrap()
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes))
            .mount(&self.server)
            .await;
    }

    /// Writes a pack with `index` and the extra entries (name, bytes) and returns its path.
    fn pack(&self, index: &Value, extra: &[(&str, &[u8])]) -> PathBuf {
        let mut n = self.n.lock().unwrap();
        *n += 1;
        let file = self.tmp.path().join(format!("p{n}.mrpack"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        z.start_file("modrinth.index.json", opts).unwrap();
        z.write_all(index.to_string().as_bytes()).unwrap();
        for (name, bytes) in extra {
            z.start_file(*name, opts).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
        file
    }

    fn instances(&self) -> Vec<String> {
        instances::list(&self.paths)
            .map(|l| {
                l.items
                    .iter()
                    .map(|i| match i {
                        instances::Listed::Ready(i) => i.id.clone(),
                        instances::Listed::TooNew { id, .. }
                        | instances::Listed::Broken { id, .. } => id.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn bin(&self) -> PathBuf {
        let dir = self.tmp.path().join("bin");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn import(
        &self,
        file: &Path,
        optional: &[String],
        cancel: &CancelFlag,
    ) -> Result<Instance> {
        let preview = read_with(file, &local())?;
        let bin = self.bin();
        install_with(
            &self.paths,
            &preview,
            file,
            optional,
            &http_client(),
            &move |p: &Path| {
                assert!(p.is_absolute());
                std::fs::rename(p, bin.join(p.file_name().unwrap()))?;
                Ok(())
            },
            Arc::new(|_| {}),
            cancel,
            5,
            &local(),
        )
        .await
    }
}

#[tokio::test]
async fn reads_index_and_loader_dependencies() {
    let s = Setup::new().await;
    let files = json!([
        s.local_item("mods/a.jar", None),
        s.local_item("mods/b.jar", Some("optional")),
        s.local_item("mods/server.jar", Some("unsupported")),
        s.local_item("config/c.toml", Some("required")),
    ]);
    let file = s.pack(
        &index(files, fabric()),
        &[
            ("overrides/config/x.txt", b"x"),
            ("overrides/mods/o.jar", b"o"),
            ("client-overrides/mods/P.JAR", b"p"),
            ("server-overrides/mods/s.jar", b"s"),
        ],
    );
    let p = read_with(&file, &local()).unwrap();
    assert_eq!(p.name, "Test Pack");
    assert_eq!(p.version_id, "1.2.0");
    assert_eq!(p.game, "1.21.11");
    assert_eq!(
        p.loader,
        Some(InstanceLoader {
            kind: LoaderKind::Fabric,
            version: Some("0.16.10".into())
        })
    );
    let paths: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["mods/a.jar", "mods/b.jar", "config/c.toml"]);
    assert_eq!(p.file_count(), 3);
    assert_eq!(
        p.total_bytes(),
        (body("mods/a.jar").len() + body("mods/b.jar").len() + body("config/c.toml").len()) as u64
    );
    assert_eq!(p.optional_files(), ["mods/b.jar"]);
    assert_eq!(p.skipped_server_only, ["mods/server.jar"]);
    assert_eq!(p.files[0].sha512, sha512_hex(&body("mods/a.jar")));
    // Every loader key maps.
    for (key, kind) in [
        ("quilt-loader", LoaderKind::Quilt),
        ("forge", LoaderKind::Forge),
        ("neoforge", LoaderKind::NeoForge),
    ] {
        let f = s.pack(
            &index(json!([]), json!({"minecraft": "1.20.1", key: "47.3.0"})),
            &[],
        );
        assert_eq!(read_with(&f, &local()).unwrap().loader.unwrap().kind, kind);
    }
    // Vanilla pack: no loader.
    let f = s.pack(&index(json!([]), json!({"minecraft": "1.21.11"})), &[]);
    assert_eq!(read_with(&f, &local()).unwrap().loader, None);
}

#[tokio::test]
async fn override_jars_are_counted_in_preview() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(json!([]), fabric()),
        &[
            ("overrides/config/x.txt", b"x"),
            ("overrides/mods/o.jar", b"o"),
            ("client-overrides/mods/P.JAR", b"p"),
            ("server-overrides/mods/s.jar", b"s"),
        ],
    );
    let p = read_with(&file, &local()).unwrap();
    assert_eq!(p.override_jars, ["mods/P.JAR", "mods/o.jar"]);
}

#[tokio::test]
async fn two_loaders_are_refused() {
    let s = Setup::new().await;
    let f = s.pack(
        &index(
            json!([]),
            json!({"minecraft": "1.21.11", "fabric-loader": "0.16.10", "quilt-loader": "0.29.2"}),
        ),
        &[],
    );
    let err = read_with(&f, &local()).unwrap_err();
    assert!(matches!(err, Error::PackUnsupportedLoader { .. }), "{err}");
}

#[tokio::test]
async fn unknown_dependency_is_refused() {
    let s = Setup::new().await;
    let f = s.pack(
        &index(
            json!([]),
            json!({"minecraft": "1.21.11", "liteloader": "1.0"}),
        ),
        &[],
    );
    let err = read_with(&f, &local()).unwrap_err();
    assert!(
        matches!(&err, Error::PackUnsupportedLoader { name } if name == "liteloader"),
        "{err}"
    );
    // No game version, a wrong format or game: invalid.
    for bad in [
        index(json!([]), json!({"fabric-loader": "0.16.10"})),
        json!({"formatVersion": 2, "game": "minecraft", "versionId": "1", "name": "n",
            "files": [], "dependencies": {"minecraft": "1.21.11"}}),
        json!({"formatVersion": 1, "game": "other", "versionId": "1", "name": "n",
            "files": [], "dependencies": {"minecraft": "1.21.11"}}),
    ] {
        let f = s.pack(&bad, &[]);
        let err = read_with(&f, &local()).unwrap_err();
        assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    }
    // Not a zip, no index.
    let junk = s.tmp.path().join("junk.mrpack");
    std::fs::write(&junk, b"not a zip").unwrap();
    assert!(matches!(
        read_with(&junk, &local()),
        Err(Error::PackInvalid(_))
    ));
}

#[tokio::test]
async fn path_traversal_in_files_and_overrides_is_refused() {
    let s = Setup::new().await;
    let bad_paths = [
        "../x",
        "mods/../../x",
        "/x",
        "C:/x",
        "c:x",
        "a\\b",
        "mods/x.jar:ads",
        "CON",
        "mods/nul.jar",
        "mods/x.jar.",
        "instance.json",
        "Instance.JSON",
        BOOK_FILE,
        ".natives/x.dll",
        "",
    ];
    for bad in bad_paths {
        let f = s.pack(&index(json!([s.local_item(bad, None)]), fabric()), &[]);
        let err = read_with(&f, &local()).unwrap_err();
        assert!(
            matches!(err, Error::UnsafePath(_) | Error::PackInvalid(_)),
            "files[] {bad:?}: {err}"
        );
        if bad.is_empty() {
            continue;
        }
        for layer in ["overrides/", "client-overrides/"] {
            let name = format!("{layer}{bad}");
            let f = s.pack(&index(json!([]), fabric()), &[(name.as_str(), b"x")]);
            let err = read_with(&f, &local()).unwrap_err();
            assert!(
                matches!(err, Error::UnsafePath(_) | Error::PackInvalid(_)),
                "override {name:?}: {err}"
            );
        }
    }
    // Two names NTFS takes for one file are refused, inside files[] and against an override.
    let f = s.pack(
        &index(
            json!([
                s.local_item("mods/\u{c9}.jar", None),
                s.local_item("mods/\u{e9}.jar", None)
            ]),
            fabric(),
        ),
        &[],
    );
    assert!(matches!(
        read_with(&f, &local()),
        Err(Error::PackInvalid(_))
    ));
    let f = s.pack(
        &index(json!([s.local_item("mods/a.jar", None)]), fabric()),
        &[("overrides/MODS/A.jar", b"x")],
    );
    assert!(matches!(
        read_with(&f, &local()),
        Err(Error::PackInvalid(_))
    ));
    // Nothing was created anywhere.
    assert!(s.instances().is_empty());
    assert!(!s.tmp.path().join("x").exists());
}

#[tokio::test]
async fn jars_in_mods_that_the_list_could_not_show_are_refused() {
    let s = Setup::new().await;
    // Each passes `join_relative`, but the installed list skips it (`safe_file_name`), so the
    // game would load a jar the user never sees.
    for bad in [
        "mods/.hidden.jar",
        "mods/ space.jar",
        "mods/sub/x.jar",
        "MODS/Sub/X.JAR",
        "mods/.hidden.jar.disabled",
        "mods/sub/x.JAR.Disabled",
    ] {
        let f = s.pack(&index(json!([s.local_item(bad, None)]), fabric()), &[]);
        let err = read_with(&f, &local()).unwrap_err();
        assert!(
            matches!(err, Error::UnsafePath(_)),
            "files[] {bad:?}: {err}"
        );
        for layer in ["overrides/", "client-overrides/"] {
            let name = format!("{layer}{bad}");
            let f = s.pack(&index(json!([]), fabric()), &[(name.as_str(), b"x")]);
            let err = read_with(&f, &local()).unwrap_err();
            assert!(
                matches!(err, Error::UnsafePath(_)),
                "override {name:?}: {err}"
            );
        }
    }
    // Other files in `mods/` (no jar ending) and listable jars stay allowed.
    let f = s.pack(
        &index(json!([s.local_item("mods/a.jar.disabled", None)]), fabric()),
        &[
            ("overrides/mods/config/.x.toml", b"x"),
            ("overrides/mods/readme.txt", b"x"),
            ("overrides/mods/b.jar", b"x"),
        ],
    );
    read_with(&f, &local()).unwrap();
    assert!(s.instances().is_empty());
}

#[tokio::test]
async fn foreign_host_and_http_are_refused() {
    let s = Setup::new().await;
    let cases = [
        ("https://evil.example/x.jar", "evil.example"),
        (
            "https://cdn.modrinth.com.evil.example/x.jar",
            "cdn.modrinth.com.evil.example",
        ),
        (
            "http://cdn.modrinth.com/data/AANobbMI/versions/a/x.jar",
            "http://cdn.modrinth.com",
        ),
        ("https://user@github.com/x.jar", "github.com"),
        ("https://cdn.modrinth.com:8443/x.jar", "cdn.modrinth.com"),
    ];
    for (url, host) in cases {
        let f = s.pack(
            &index(json!([item("mods/x.jar", url, None)]), fabric()),
            &[],
        );
        let err = read(&f).unwrap_err();
        assert!(
            matches!(&err, Error::PackHostRefused { host: h } if h == host),
            "{url}: {err}"
        );
    }
    // The first allowed URL is taken; production accepts the four hosts over https.
    let mut ok = item("mods/x.jar", "https://evil.example/x.jar", None);
    ok["downloads"] = json!([
        "https://evil.example/x.jar",
        "https://cdn.modrinth.com/data/AANobbMI/versions/abc123/x.jar"
    ]);
    let f = s.pack(&index(json!([ok]), fabric()), &[]);
    assert_eq!(
        read(&f).unwrap().files[0].url,
        "https://cdn.modrinth.com/data/AANobbMI/versions/abc123/x.jar"
    );
    for host in ["github.com", "raw.githubusercontent.com", "gitlab.com"] {
        let f = s.pack(
            &index(
                json!([item("mods/x.jar", &format!("https://{host}/a/x.jar"), None)]),
                fabric(),
            ),
            &[],
        );
        read(&f).unwrap();
    }
    // A file without SHA-512 is refused.
    let mut unhashed = item("mods/x.jar", "https://github.com/x.jar", None);
    unhashed["hashes"] = json!({"sha1": "a".repeat(40)});
    let f = s.pack(&index(json!([unhashed]), fabric()), &[]);
    assert!(matches!(read(&f), Err(Error::PackInvalid(_))));
}

#[test]
fn modrinth_cdn_urls_name_project_and_version() {
    assert_eq!(
        modrinth_ids("https://cdn.modrinth.com/data/AANobbMI/versions/abc123/sodium.jar"),
        Some(("AANobbMI".into(), "abc123".into()))
    );
    for other in [
        "https://github.com/data/AANobbMI/versions/abc123/x.jar",
        "https://cdn.modrinth.com/data/AANobbMI/x.jar",
        "https://cdn.modrinth.com/data/a%2Fb/versions/abc/x.jar",
    ] {
        assert_eq!(modrinth_ids(other), None, "{other}");
    }
}

#[tokio::test]
async fn import_creates_a_startable_instance_with_book_entries() {
    let s = Setup::new().await;
    let files = json!([
        s.local_item("mods/a.jar", None),
        s.local_item("mods/b.jar", Some("optional")),
        s.local_item("config/c.toml", None),
    ]);
    let file = s.pack(
        &index(files, fabric()),
        &[
            ("overrides/config/x.txt", b"x"),
            ("overrides/mods/o.jar", b"o"),
        ],
    );
    for p in ["mods/a.jar", "config/c.toml"] {
        s.serve(p, body(p)).await;
    }
    // The optional file is left out: it is never fetched.
    let inst = s.import(&file, &[], &CancelFlag::new()).await.unwrap();
    assert_eq!(inst.config.name, "Test Pack");
    assert_eq!(inst.config.game, "1.21.11");
    assert_eq!(
        inst.config.loader.as_ref().unwrap().version.as_deref(),
        Some("0.16.10")
    );
    assert_eq!(
        std::fs::read(inst.dir.join("mods/a.jar")).unwrap(),
        body("mods/a.jar")
    );
    assert_eq!(std::fs::read(inst.dir.join("config/x.txt")).unwrap(), b"x");
    assert!(!inst.dir.join("mods/b.jar").exists());
    let items = list(&s.paths, &inst.id).unwrap();
    let rows: Vec<(&str, &Origin)> = items
        .iter()
        .map(|i| (i.file_name.as_str(), &i.origin))
        .collect();
    assert_eq!(
        rows,
        [
            ("a.jar", &Origin::Platform(Provider::Pack)),
            ("o.jar", &Origin::Manual)
        ]
    );
    let a = items[0].entry.as_ref().unwrap();
    assert_eq!(a.sha512, Some(sha512_hex(&body("mods/a.jar"))));
    assert_eq!((a.project_id.as_str(), a.installed_at), ("", 5));
    assert_eq!(s.instances(), std::slice::from_ref(&inst.id));
    // Chosen optional files are fetched.
    s.serve("mods/b.jar", body("mods/b.jar")).await;
    let again = s
        .import(&file, &["mods/b.jar".to_string()], &CancelFlag::new())
        .await
        .unwrap();
    assert!(again.dir.join("mods/b.jar").exists());
    assert_ne!(again.id, inst.id);
}

#[tokio::test]
async fn hash_mismatch_aborts_and_leaves_no_instance() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(
            json!([
                s.local_item("mods/a.jar", None),
                s.local_item("mods/b.jar", None)
            ]),
            fabric(),
        ),
        &[("overrides/config/x.txt", b"x")],
    );
    s.serve("mods/a.jar", body("mods/a.jar")).await;
    s.serve("mods/b.jar", b"tampered".to_vec()).await;
    let err = s.import(&file, &[], &CancelFlag::new()).await.unwrap_err();
    assert!(matches!(err, Error::Checksum { .. }), "{err}");
    assert!(s.instances().is_empty(), "{:?}", s.instances());
    // The discarded folder went to the bin; no staging folder is left.
    assert_eq!(std::fs::read_dir(s.bin()).unwrap().count(), 1);
    let staging = std::fs::read_dir(s.paths.tmp())
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);
    assert_eq!(staging, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_leaves_no_instance() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(json!([s.local_item("mods/a.jar", None)]), fabric()),
        &[],
    );
    Mock::given(method("GET"))
        .and(path("/files/a.jar"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(body("mods/a.jar"))
                .set_delay(Duration::from_secs(30)),
        )
        .mount(&s.server)
        .await;
    let cancel = CancelFlag::new();
    let flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        flag.cancel();
    });
    let err = s.import(&file, &[], &cancel).await.unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err}");
    assert!(s.instances().is_empty());
}

#[tokio::test]
async fn zip_limits_apply_before_writing() {
    let s = Setup::new().await;
    let small = |limits: Limits| Policy {
        limits,
        hosts: &["127.0.0.1"],
        https_only: false,
    };
    let base = Limits {
        pack_bytes: 1024 * 1024,
        entries: 5,
        unpacked: 4096,
        entry: 2048,
        ratio: 50,
        // The ratio is looked at in its own case below.
        ratio_from: u64::MAX,
    };
    let big = vec![b'a'; 3000];
    let cases: Vec<(&str, PathBuf)> = vec![
        (
            "entry count",
            s.pack(
                &index(json!([]), fabric()),
                &[
                    ("overrides/1", b"1"),
                    ("overrides/2", b"2"),
                    ("overrides/3", b"3"),
                    ("overrides/4", b"4"),
                    ("overrides/5", b"5"),
                ],
            ),
        ),
        (
            "entry size",
            s.pack(&index(json!([]), fabric()), &[("overrides/big", &big)]),
        ),
        (
            "unpacked total",
            s.pack(
                &index(json!([]), fabric()),
                &[
                    ("overrides/1", &big[..2000]),
                    ("overrides/2", &big[..2000]),
                    ("overrides/3", &big[..2000]),
                ],
            ),
        ),
    ];
    for (what, file) in &cases {
        let err = read_with(file, &small(base)).unwrap_err();
        assert!(matches!(err, Error::PackTooLarge), "{what}: {err}");
    }
    // Compression ratio: 2000 equal bytes deflate to a few dozen.
    let ratio = s.pack(
        &index(json!([]), fabric()),
        &[("overrides/r", &big[..2000])],
    );
    read_with(&ratio, &small(base)).unwrap();
    let err = read_with(
        &ratio,
        &small(Limits {
            ratio_from: 1024,
            ..base
        }),
    )
    .unwrap_err();
    assert!(matches!(err, Error::PackTooLarge), "ratio: {err}");
    // The pack file itself.
    let err = read_with(
        &ratio,
        &small(Limits {
            pack_bytes: 10,
            ..base
        }),
    )
    .unwrap_err();
    assert!(matches!(err, Error::PackTooLarge), "pack size: {err}");
    // Downloads count against the total as well.
    let mut huge = s.local_item("mods/a.jar", None);
    huge["fileSize"] = json!(5000);
    let f = s.pack(&index(json!([huge]), fabric()), &[]);
    let err = read_with(&f, &small(base)).unwrap_err();
    assert!(matches!(err, Error::PackTooLarge), "downloads: {err}");
    assert!(s.instances().is_empty());
    assert!(s.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn client_overrides_win() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(json!([]), fabric()),
        &[
            ("overrides/options.txt", b"overrides"),
            ("client-overrides/options.txt", b"client"),
            ("server-overrides/options.txt", b"server"),
            ("overrides/only.txt", b"only"),
        ],
    );
    let inst = s.import(&file, &[], &CancelFlag::new()).await.unwrap();
    assert_eq!(
        std::fs::read(inst.dir.join("options.txt")).unwrap(),
        b"client"
    );
    assert_eq!(std::fs::read(inst.dir.join("only.txt")).unwrap(), b"only");
}

#[tokio::test]
async fn server_only_files_are_skipped() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(
            json!([s.local_item("mods/server.jar", Some("unsupported"))]),
            fabric(),
        ),
        &[],
    );
    let inst = s.import(&file, &[], &CancelFlag::new()).await.unwrap();
    assert!(!inst.dir.join("mods/server.jar").exists());
    assert!(s.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_changed_file_between_read_and_install_is_refused() {
    let s = Setup::new().await;
    let file = s.pack(&index(json!([]), fabric()), &[("overrides/a.txt", b"a")]);
    let preview = read_with(&file, &local()).unwrap();
    let other = s.pack(
        &index(json!([]), json!({"minecraft": "1.20.1", "forge": "47.3.0"})),
        &[],
    );
    std::fs::copy(&other, &file).unwrap();
    let err = install_with(
        &s.paths,
        &preview,
        &file,
        &[],
        &http_client(),
        &|_| Ok(()),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        0,
        &local(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    assert!(s.instances().is_empty());
}

#[tokio::test]
async fn a_long_or_odd_pack_name_is_cut_to_a_valid_instance_name() {
    let s = Setup::new().await;
    let mut idx = index(json!([]), fabric());
    idx["name"] = json!(format!("{}\u{7}end", "N".repeat(80)));
    let inst = s
        .import(&s.pack(&idx, &[]), &[], &CancelFlag::new())
        .await
        .unwrap();
    assert_eq!(inst.config.name, "N".repeat(64));
    idx["name"] = json!("  ");
    let inst = s
        .import(&s.pack(&idx, &[]), &[], &CancelFlag::new())
        .await
        .unwrap();
    assert_eq!(inst.config.name, "Modpack");
}

/// An entry of a hand-made pack.
enum Raw<'a> {
    Dir(&'a str),
    File(&'a str, &'a [u8]),
    Link(&'a str, &'a str),
}

impl Setup {
    /// A pack with `index` and the raw entries, stored (not compressed).
    fn raw_pack(&self, index: &Value, entries: &[Raw]) -> PathBuf {
        let mut n = self.n.lock().unwrap();
        *n += 1;
        let file = self.tmp.path().join(format!("r{n}.mrpack"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        z.start_file("modrinth.index.json", opts).unwrap();
        z.write_all(index.to_string().as_bytes()).unwrap();
        for e in entries {
            match e {
                Raw::Dir(name) => z.add_directory(*name, opts).unwrap(),
                Raw::File(name, bytes) => {
                    z.start_file(*name, opts).unwrap();
                    z.write_all(bytes).unwrap();
                }
                Raw::Link(name, target) => z.add_symlink(*name, *target, opts).unwrap(),
            }
        }
        z.finish().unwrap();
        file
    }
}

#[tokio::test]
async fn a_missing_or_zero_file_size_is_refused() {
    let s = Setup::new().await;
    let mut zero = s.local_item("mods/a.jar", None);
    zero["fileSize"] = json!(0);
    let mut missing = s.local_item("mods/a.jar", None);
    missing.as_object_mut().unwrap().remove("fileSize");
    for item in [zero, missing] {
        let file = s.pack(&index(json!([item]), fabric()), &[]);
        let err = read_with(&file, &local()).unwrap_err();
        assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    }
}

#[tokio::test]
async fn a_server_sending_more_than_declared_is_cut_off() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(json!([s.local_item("mods/a.jar", None)]), fabric()),
        &[],
    );
    let mut more = body("mods/a.jar");
    more.extend_from_slice(&[b'x'; 4096]);
    s.serve("mods/a.jar", more).await;
    let err = s.import(&file, &[], &CancelFlag::new()).await.unwrap_err();
    assert!(matches!(err, Error::TooLarge { .. }), "{err}");
    assert!(s.instances().is_empty());
}

#[tokio::test]
async fn downloads_and_overrides_share_the_unpacked_budget() {
    let s = Setup::new().await;
    let policy = Policy {
        limits: Limits {
            pack_bytes: 1024 * 1024,
            entries: 50,
            unpacked: 4096,
            entry: 2048,
            ratio: 50,
            ratio_from: u64::MAX,
        },
        hosts: &["127.0.0.1"],
        https_only: false,
    };
    let mut item = s.local_item("mods/a.jar", None);
    item["fileSize"] = json!(2000);
    let big = vec![b'a'; 2000];
    let file = s.raw_pack(
        &index(json!([item]), fabric()),
        &[Raw::File("overrides/big", &big)],
    );
    let err = read_with(&file, &policy).unwrap_err();
    assert!(matches!(err, Error::PackTooLarge), "{err}");
}

#[tokio::test]
async fn multi_byte_names_in_mods_do_not_panic_the_import() {
    let s = Setup::new().await;
    let file = s.pack(
        &index(json!([item("mods/x€€", &s.url("xeuro"), None)]), fabric()),
        &[("overrides/mods/y€€", b"y")],
    );
    s.serve("xeuro", body("mods/x€€")).await;
    let inst = s.import(&file, &[], &CancelFlag::new()).await.unwrap();
    assert!(inst.dir.join("mods/x€€").is_file());
    // Not a mod name: neither in the book nor in the list, and no panic.
    assert!(list(&s.paths, &inst.id).unwrap().is_empty());
}

#[tokio::test]
async fn directory_entries_are_skipped() {
    let s = Setup::new().await;
    let file = s.raw_pack(
        &index(json!([]), fabric()),
        &[
            Raw::Dir("overrides/"),
            Raw::Dir("overrides/config/"),
            Raw::File("overrides/config/x.txt", b"x"),
            Raw::Dir("client-overrides/"),
        ],
    );
    read_with(&file, &local()).unwrap();
    let inst = s.import(&file, &[], &CancelFlag::new()).await.unwrap();
    assert_eq!(std::fs::read(inst.dir.join("config/x.txt")).unwrap(), b"x");
}

#[tokio::test]
async fn pack_versions_with_a_trailing_dot_or_only_dots_are_refused() {
    let s = Setup::new().await;
    for deps in [
        json!({"minecraft": "1.21.", "fabric-loader": "0.16.10"}),
        json!({"minecraft": "...", "fabric-loader": "0.16.10"}),
        json!({"minecraft": "1.21.11", "fabric-loader": "0.16."}),
        json!({"minecraft": "1.21.11", "fabric-loader": ".."}),
    ] {
        let file = s.pack(&index(json!([]), deps.clone()), &[]);
        let err = read_with(&file, &local()).unwrap_err();
        assert!(matches!(err, Error::UnsafePath(_)), "{deps}: {err}");
    }
}

#[tokio::test]
async fn link_entries_are_refused_in_the_directory_check_and_while_extracting() {
    let s = Setup::new().await;
    let file = s.raw_pack(
        &index(json!([]), fabric()),
        &[Raw::Link("overrides/l", "../../x")],
    );
    let err = read_with(&file, &local()).unwrap_err();
    assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    // The extraction checks again on its own.
    let mut zip = open(&file, &local()).unwrap();
    let dir = s.tmp.path().join("out");
    std::fs::create_dir_all(&dir).unwrap();
    let err = extract_layer(
        &mut zip,
        &dir,
        "overrides/",
        &mut 0,
        &mut HashSet::new(),
        LIMITS,
        &CancelFlag::new(),
    )
    .unwrap_err();
    assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[tokio::test]
async fn an_override_twice_in_another_case_is_refused() {
    let s = Setup::new().await;
    let file = s.raw_pack(
        &index(json!([]), fabric()),
        &[
            Raw::File("overrides/config/a.txt", b"1"),
            Raw::File("overrides/CONFIG/A.txt", b"2"),
        ],
    );
    let err = read_with(&file, &local()).unwrap_err();
    assert!(matches!(err, Error::PackInvalid(_)), "{err}");
    // The same path in both layers is the documented replacement, not a duplicate.
    let file = s.raw_pack(
        &index(json!([]), fabric()),
        &[
            Raw::File("overrides/a.txt", b"1"),
            Raw::File("client-overrides/a.txt", b"2"),
        ],
    );
    read_with(&file, &local()).unwrap();
}

/// Sets the uncompressed size of every entry named `name` in the local and central headers.
fn lie_about_size(file: &Path, name: &str, size: u32) {
    let mut bytes = std::fs::read(file).unwrap();
    let name = name.as_bytes();
    let mut patched = 0;
    for i in 0..bytes.len().saturating_sub(46) {
        let sig = &bytes[i..i + 4];
        let (size_at, name_len_at, name_at) = match sig {
            [0x50, 0x4b, 0x03, 0x04] => (i + 22, i + 26, i + 30),
            [0x50, 0x4b, 0x01, 0x02] => (i + 24, i + 28, i + 46),
            _ => continue,
        };
        let len = u16::from_le_bytes([bytes[name_len_at], bytes[name_len_at + 1]]) as usize;
        if bytes.get(name_at..name_at + len) == Some(name) {
            bytes[size_at..size_at + 4].copy_from_slice(&size.to_le_bytes());
            patched += 1;
        }
    }
    assert_eq!(patched, 2, "local and central header");
    std::fs::write(file, bytes).unwrap();
}

#[tokio::test]
async fn a_zip_that_lies_about_a_size_is_cut_off_by_the_bytes_read() {
    let s = Setup::new().await;
    let policy = Policy {
        limits: Limits {
            pack_bytes: 1024 * 1024,
            entries: 50,
            unpacked: 1024 * 1024,
            entry: 2048,
            ratio: 50,
            ratio_from: u64::MAX,
        },
        hosts: &["127.0.0.1"],
        https_only: false,
    };
    let big = vec![b'a'; 3000];
    let file = s.raw_pack(
        &index(json!([]), fabric()),
        &[Raw::File("overrides/big", &big)],
    );
    lie_about_size(&file, "overrides/big", 100);
    // The directory claims 100 bytes: the preview accepts it.
    let preview = read_with(&file, &policy).unwrap();
    let err = install_with(
        &s.paths,
        &preview,
        &file,
        &[],
        &http_client(),
        &|_| Ok(()),
        Arc::new(|_| {}),
        &CancelFlag::new(),
        0,
        &policy,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, Error::PackTooLarge | Error::Io(_) | Error::Zip(_)),
        "{err}"
    );
    // Nothing larger than the entry limit was ever written.
    for e in walk(&s.paths.root().to_path_buf()) {
        let len = std::fs::metadata(&e).unwrap().len();
        assert!(len <= 2048, "{} has {len} bytes", e.display());
    }
}

fn walk(dir: &PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
