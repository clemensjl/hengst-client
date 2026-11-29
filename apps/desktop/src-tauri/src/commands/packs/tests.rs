//! `.mrpack` previews and imports without network: the packs carry overrides only (the core's
//! download hosts are https-only and the tests never reach the internet). The Recycle Bin is a
//! folder in the temp directory.

use super::*;
use crate::dto::error::ErrorCode;
use crate::events::{AppEvent, DataScope};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Seen<T> = Arc<Mutex<Vec<T>>>;

struct Fx {
    dir: tempfile::TempDir,
    state: AppState,
    app_events: Seen<AppEvent>,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::new(Paths::new(dir.path().join("root")), Endpoints::default());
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
    Fx {
        dir,
        state,
        app_events,
    }
}

fn index(files: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"formatVersion": 1, "game": "minecraft", "versionId": "1.0.0",
        "name": "Test Pack", "files": files,
        "dependencies": {"minecraft": "1.21.11", "fabric-loader": "0.16.10"}})
}

impl Fx {
    /// A pack at `name` in the temp folder with the index and the entries.
    fn pack(&self, name: &str, index: &serde_json::Value, entries: &[(&str, &[u8])]) -> PathBuf {
        let file = self.dir.path().join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        z.start_file("modrinth.index.json", opts).unwrap();
        z.write_all(index.to_string().as_bytes()).unwrap();
        for (n, bytes) in entries {
            z.start_file(*n, opts).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
        file
    }

    fn preview(&self, file: &std::path::Path) -> PackPreviewDto {
        match preview_from(&self.state, Some(file.to_path_buf())).unwrap() {
            PackChoice::Preview { preview } => *preview,
            other => panic!("{other:?}"),
        }
    }

    fn instances(&self) -> usize {
        hengst_core::instances::list(&self.state.paths)
            .map(|l| l.items.len())
            .unwrap_or(0)
    }

    fn changed(&self, scope: DataScope) -> bool {
        self.app_events
            .lock()
            .unwrap()
            .contains(&AppEvent::DataChanged { scope })
    }
}

fn sink() -> (Seen<PackEvent>, crate::events::EventSink<PackEvent>) {
    let seen: Seen<PackEvent> = Arc::default();
    let s = seen.clone();
    (seen, Arc::new(move |e| s.lock().unwrap().push(e)))
}

async fn ended(seen: &Seen<PackEvent>) -> PackEvent {
    let start = Instant::now();
    loop {
        let last = seen.lock().unwrap().last().cloned();
        if let Some(
            e @ (PackEvent::Imported { .. } | PackEvent::Failed { .. } | PackEvent::Cancelled),
        ) = last
        {
            return e;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no end");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn code<T: std::fmt::Debug>(r: Result<T, ErrorDto>) -> ErrorCode {
    r.unwrap_err().code
}

#[test]
fn a_closed_dialog_is_cancelled() {
    let fx = fixture();
    assert_eq!(
        preview_from(&fx.state, None).unwrap(),
        PackChoice::Cancelled
    );
}

#[test]
fn the_preview_names_what_the_pack_brings_but_no_path() {
    let fx = fixture();
    let file = fx.pack(
        "p.mrpack",
        &index(serde_json::json!([])),
        &[
            ("overrides/mods/o.jar", b"o"),
            ("overrides/config/c.txt", b"c"),
        ],
    );
    let p = fx.preview(&file);
    assert_eq!(p.name, "Test Pack");
    assert_eq!(p.game, "1.21.11");
    assert_eq!(
        p.loader.as_ref().unwrap().version.as_deref(),
        Some("0.16.10")
    );
    assert_eq!(p.override_jars, ["mods/o.jar"]);
    assert_eq!(p.preview_id.len(), 32);
    let json = serde_json::to_string(&p).unwrap();
    let dir = fx.dir.path().to_string_lossy().replace('\\', "\\\\");
    assert!(!json.contains(&dir) && !json.contains("p.mrpack"), "{json}");
}

#[test]
fn a_damaged_pack_has_its_own_code_and_no_path() {
    let fx = fixture();
    let file = fx.dir.path().join("broken.mrpack");
    std::fs::write(&file, b"not a zip").unwrap();
    let err = preview_from(&fx.state, Some(file)).unwrap_err();
    assert_eq!(err.code, ErrorCode::PackInvalid);
    let json = serde_json::to_string(&err).unwrap();
    assert!(!json.contains("broken.mrpack"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn install_needs_a_preview_id_from_this_session() {
    let fx = fixture();
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, "0".repeat(32), vec![], s).await),
        ErrorCode::InvalidInput
    );
    let file = fx.pack(
        "p.mrpack",
        &index(serde_json::json!([])),
        &[("overrides/config/c.txt", b"c")],
    );
    let p = fx.preview(&file);
    // Optional paths only from the preview's list.
    let (_, s) = sink();
    assert_eq!(
        code(
            install(
                &fx.state,
                p.preview_id.clone(),
                vec!["mods/x.jar".into()],
                s
            )
            .await
        ),
        ErrorCode::InvalidInput
    );
    let (seen, s) = sink();
    let op = install(&fx.state, p.preview_id.clone(), vec![], s)
        .await
        .unwrap();
    let end = ended(&seen).await;
    let PackEvent::Imported { instance } = end else {
        panic!("{end:?}");
    };
    assert_eq!(seen.lock().unwrap()[0], PackEvent::Started { op });
    assert_eq!(instance.name, "Test Pack");
    assert_eq!(
        std::fs::read(fx.state.paths.instance(&instance.id).join("config/c.txt")).unwrap(),
        b"c"
    );
    assert!(fx.changed(DataScope::Instances));
    assert_eq!(fx.instances(), 1);
    // Once only.
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, p.preview_id, vec![], s).await),
        ErrorCode::InvalidInput
    );
    assert!(!cancel(&fx.state, op));
}

#[tokio::test(flavor = "multi_thread")]
async fn changed_file_between_preview_and_install_is_refused() {
    let fx = fixture();
    let idx = index(serde_json::json!([]));
    let file = fx.pack("p.mrpack", &idx, &[("overrides/config/c.txt", b"one")]);
    let p = fx.preview(&file);
    // Same index, other override content: only the file's hash tells.
    let other = fx.pack("q.mrpack", &idx, &[("overrides/config/c.txt", b"two")]);
    std::fs::copy(&other, &file).unwrap();
    let (seen, s) = sink();
    install(&fx.state, p.preview_id, vec![], s).await.unwrap();
    let end = ended(&seen).await;
    let PackEvent::Failed { error } = end else {
        panic!("{end:?}");
    };
    assert_eq!(error.code, ErrorCode::PackInvalid);
    assert_eq!(fx.instances(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_import_leaves_no_instance_in_the_list() {
    let fx = fixture();
    // `config` as a file and as a folder: the second write fails after the instance exists.
    let file = fx.pack(
        "p.mrpack",
        &index(serde_json::json!([])),
        &[
            ("overrides/config", b"file"),
            ("overrides/config/c.txt", b"c"),
        ],
    );
    let p = fx.preview(&file);
    let (seen, s) = sink();
    install(&fx.state, p.preview_id, vec![], s).await.unwrap();
    assert!(matches!(ended(&seen).await, PackEvent::Failed { .. }));
    assert_eq!(fx.instances(), 0, "the half instance went to the bin");
    assert_eq!(
        std::fs::read_dir(fx.dir.path().join("bin"))
            .unwrap()
            .count(),
        1
    );
    assert!(!fx.state.content.is_busy());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_discarded_preview_cannot_be_installed() {
    let fx = fixture();
    let file = fx.pack("p.mrpack", &index(serde_json::json!([])), &[]);
    let p = fx.preview(&file);
    assert!(discard(&fx.state, &p.preview_id));
    assert!(!discard(&fx.state, &p.preview_id));
    let (_, s) = sink();
    assert_eq!(
        code(install(&fx.state, p.preview_id, vec![], s).await),
        ErrorCode::InvalidInput
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_optional_file_named_twice_is_refused() {
    let fx = fixture();
    let item = serde_json::json!({"path": "mods/opt.jar",
        "hashes": {"sha1": "a".repeat(40), "sha512": "b".repeat(128)},
        "env": {"client": "optional", "server": "optional"},
        "downloads": ["https://cdn.modrinth.com/data/AANobbMI/versions/abc123/opt.jar"],
        "fileSize": 3});
    let file = fx.pack("o.mrpack", &index(serde_json::json!([item])), &[]);
    let p = fx.preview(&file);
    assert_eq!(p.optional_files, ["mods/opt.jar"]);
    let (_, s) = sink();
    let twice = vec!["mods/opt.jar".to_string(), "mods/opt.jar".to_string()];
    assert_eq!(
        code(install(&fx.state, p.preview_id.clone(), twice, s).await),
        ErrorCode::InvalidInput
    );
    // Refused before anything started: the preview is still there.
    assert!(fx.state.content.peek_preview(&p.preview_id).is_some());
}

/// The pick file is read only by an `e2e` build; any other build never looks at it.
#[test]
fn e2e_pick_file_is_ignored_without_the_feature() {
    let dir = tempfile::tempdir().unwrap();
    let pick = dir.path().join("e2e-pick.txt");
    std::fs::write(&pick, "C:\\x\\p.mrpack\n").unwrap();
    let got = e2e_pick(dir.path());
    if cfg!(feature = "e2e") {
        assert_eq!(got, Some(PathBuf::from("C:\\x\\p.mrpack")));
        assert!(!pick.exists(), "taken once");
    } else {
        assert_eq!(got, None);
        assert!(pick.exists(), "not even read");
    }
}
