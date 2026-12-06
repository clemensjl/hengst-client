//! Imports from other launchers without network except the mock on 127.0.0.1 (version list and
//! loader builds). The source folders lie in a temp folder of their own, outside the data folder;
//! the Recycle Bin is a folder in the temp directory.

use super::*;
use crate::dto::error::ErrorCode;
use crate::dto::import::{ImportDroppedDto, ImportFormatDto, ImportSkipReasonDto};
use crate::dto::instances::{LoaderKindDto, LoaderRequestDto};
use crate::events::{AppEvent, DataScope};
use hengst_core::paths::Paths;
use hengst_testkit::{endpoints, mount_mojang};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wiremock::MockServer;

type Seen<T> = Arc<Mutex<Vec<T>>>;

struct Fx {
    _server: MockServer,
    dir: tempfile::TempDir,
    state: AppState,
    app_events: Seen<AppEvent>,
}

async fn fixture() -> Fx {
    let server = MockServer::builder().start().await;
    mount_mojang(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::new(
        Paths::new(dir.path().join("home")),
        endpoints(&server.uri()),
    );
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    state.trasher = Arc::new(move |p: &Path| {
        std::fs::rename(p, bin.join(p.file_name().unwrap()))?;
        Ok(())
    });
    let app_events: Seen<AppEvent> = Arc::default();
    let sink = app_events.clone();
    state
        .events
        .subscribe(Arc::new(move |e| sink.lock().unwrap().push(e)));
    Fx {
        _server: server,
        dir,
        state,
        app_events,
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Fx {
    /// A folder in the source area (outside the data folder).
    fn src(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join("src").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A Prism Launcher instance: foreign JVM arguments, 4 GiB, two game files, a log and an
    /// account file that are skipped.
    fn prism(&self, name: &str) -> PathBuf {
        let dir = self.src(name);
        write(
            &dir.join("instance.cfg"),
            "name=Prism World\nJvmArgs=-Dfoo=bar\nOverrideMemory=true\nMaxMemAlloc=4096\n",
        );
        write(
            &dir.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.11"}]}"#,
        );
        write(&dir.join("minecraft/options.txt"), "o");
        write(&dir.join("minecraft/mods/a.jar"), "jar");
        write(&dir.join("minecraft/logs/latest.log"), "log");
        write(&dir.join("minecraft/launcher_accounts.json"), "{}");
        dir
    }

    fn choose(&self, dir: &Path) -> ImportSourceDto {
        match choose_from(&self.state, Some(dir.to_path_buf())).unwrap() {
            ImportChoice::Source { source } => *source,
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

fn sink() -> (Seen<ImportEvent>, crate::events::EventSink<ImportEvent>) {
    let seen: Seen<ImportEvent> = Arc::default();
    let s = seen.clone();
    (seen, Arc::new(move |e| s.lock().unwrap().push(e)))
}

async fn ended(seen: &Seen<ImportEvent>) -> ImportEvent {
    let start = Instant::now();
    loop {
        let last = seen.lock().unwrap().last().cloned();
        if let Some(
            e
            @ (ImportEvent::Imported { .. } | ImportEvent::Failed { .. } | ImportEvent::Cancelled),
        ) = last
        {
            return e;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no end");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn error<T: std::fmt::Debug>(r: Result<T, ErrorDto>) -> ErrorDto {
    r.unwrap_err()
}

fn fabric(version: Option<&str>) -> Option<LoaderRequestDto> {
    Some(LoaderRequestDto {
        kind: LoaderKindDto::Fabric,
        version: version.map(Into::into),
    })
}

#[tokio::test]
async fn a_closed_dialog_is_cancelled() {
    let fx = fixture().await;
    assert_eq!(
        choose_from(&fx.state, None).unwrap(),
        ImportChoice::Cancelled
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn choose_names_the_format_and_the_folder_but_no_path() {
    let fx = fixture().await;
    let dir = fx.prism("My Prism");
    let s = fx.choose(&dir);
    assert_eq!(s.format, ImportFormatDto::Prism);
    assert_eq!(s.folder_name, "My Prism");
    assert!(s.profiles.is_empty());
    assert_eq!(s.source_id.len(), 32);
    let json = serde_json::to_string(&s).unwrap();
    let parent = fx.dir.path().to_string_lossy().replace('\\', "\\\\");
    assert!(!json.contains(&parent), "{json}");

    let plain = fx.src("Modrinth World");
    write(&plain.join("options.txt"), "o");
    assert_eq!(fx.choose(&plain).format, ImportFormatDto::Folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_official_folder_lists_its_profiles() {
    let fx = fixture().await;
    let dir = fx.src(".minecraft");
    write(
        &dir.join("launcher_profiles.json"),
        r#"{"profiles":{"abc":{"name":"Fabric 1.21","type":"custom","lastVersionId":"fabric-loader-0.16.10-1.21.11"}},"authenticationDatabase":{"x":{"accessToken":"secret"}}}"#,
    );
    let s = fx.choose(&dir);
    assert_eq!(s.format, ImportFormatDto::Official);
    assert_eq!(s.profiles.len(), 1);
    assert_eq!(s.profiles[0].id, "abc");
    assert_eq!(s.profiles[0].name, "Fabric 1.21");
    assert_eq!(
        s.profiles[0].version.as_deref(),
        Some("fabric-loader-0.16.10-1.21.11")
    );
    assert!(!serde_json::to_string(&s).unwrap().contains("secret"));
}

#[test]
fn folder_names_and_skipped_paths_are_plain_text() {
    assert_eq!(
        folder_label(Path::new("C:\\games\\a\u{202E}b\u{7}c")),
        "abc"
    );
    assert_eq!(folder_label(Path::new("C:\\")), "C:\\");
    let long = "x".repeat(400);
    assert_eq!(plain(&format!("a\u{1b}[31m{long}")).chars().count(), 300);
    assert!(!plain("a\u{1b}b").contains('\u{1b}'));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_preview_of_a_prism_instance_names_what_is_dropped_and_skipped() {
    let fx = fixture().await;
    let s = fx.choose(&fx.prism("p"));
    let p = preview(&fx.state, s.source_id, None, None, None)
        .await
        .unwrap();
    assert_eq!(p.format, ImportFormatDto::Prism);
    assert_eq!(p.name, "Prism World");
    assert_eq!(p.game, "1.21.11");
    assert_eq!(p.loader, None);
    assert_eq!(p.memory_mb, Some(4096));
    assert_eq!(p.dropped, [ImportDroppedDto::JvmArgs]);
    assert_eq!(p.files, 2);
    assert_eq!(p.bytes, 4);
    assert!(p.game_dir.ends_with("minecraft"), "{}", p.game_dir);
    assert_eq!(p.preview_id.len(), 32);
    let skipped: Vec<(&str, ImportSkipReasonDto)> = p
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.reason))
        .collect();
    assert_eq!(
        skipped,
        [
            ("launcher_accounts.json", ImportSkipReasonDto::Excluded),
            ("logs", ImportSkipReasonDto::Excluded)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn preview_takes_only_what_fits_the_source() {
    let fx = fixture().await;
    assert_eq!(
        error(preview(&fx.state, "0".repeat(32), None, None, None).await).code,
        ErrorCode::InvalidInput
    );
    let prism = fx.choose(&fx.prism("p")).source_id;
    // A profile is for the official launcher, a game version not for Prism (its game folder is
    // `minecraft` inside: that one is chosen as a plain folder).
    for (profile, game) in [(Some("abc"), None), (None, Some("9.9"))] {
        let e = error(
            preview(
                &fx.state,
                prism.clone(),
                profile.map(Into::into),
                game.map(Into::into),
                None,
            )
            .await,
        );
        assert_eq!(e.code, ErrorCode::InvalidInput, "{e:?}");
    }
    let official = fx.src("official");
    write(
        &official.join("launcher_profiles.json"),
        r#"{"profiles":{"abc":{"name":"A","type":"custom","lastVersionId":"1.21.11"}}}"#,
    );
    let official = fx.choose(&official).source_id;
    for profile in [None, Some("other")] {
        let e = error(
            preview(
                &fx.state,
                official.clone(),
                profile.map(Into::into),
                None,
                None,
            )
            .await,
        );
        assert_eq!(e.code, ErrorCode::InvalidInput);
        assert_eq!(e.params["field"], "profile");
    }
    let folder = fx.src("plain");
    let folder = fx.choose(&folder).source_id;
    let e = error(preview(&fx.state, folder.clone(), None, None, None).await);
    assert_eq!(e.params["field"], "game");
    let e = error(preview(&fx.state, folder.clone(), None, None, fabric(None)).await);
    assert_eq!(e.params["field"], "game");
    // As when creating: the version list and the loader service decide.
    let e = error(preview(&fx.state, folder.clone(), None, Some("8.8".into()), None).await);
    assert_eq!(e.code, ErrorCode::UnknownVersion);
    let e = error(
        preview(
            &fx.state,
            folder,
            None,
            Some("9.9".into()),
            fabric(Some("0.0.1")),
        )
        .await,
    );
    assert_eq!(e.code, ErrorCode::UnknownLoaderVersion);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_a_loader_gets_the_recommended_build() {
    let fx = fixture().await;
    let dir = fx.src("Modrinth World");
    write(&dir.join("mods/a.jar"), "jar");
    let s = fx.choose(&dir);
    let p = preview(
        &fx.state,
        s.source_id,
        None,
        Some("9.9".into()),
        fabric(None),
    )
    .await
    .unwrap();
    assert_eq!(p.format, ImportFormatDto::Folder);
    assert_eq!(p.name, "Modrinth World");
    assert_eq!(p.game, "9.9");
    let loader = p.loader.unwrap();
    assert_eq!(loader.kind, LoaderKindDto::Fabric);
    assert_eq!(loader.version.as_deref(), Some("0.99.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_curseforge_folder_with_an_unknown_version_can_be_taken_as_a_plain_folder() {
    let fx = fixture().await;
    let dir = fx.src("CF Pack");
    write(
        &dir.join("minecraftinstance.json"),
        r#"{"name":"CF","gameVersion":"latest","baseModLoader":null}"#,
    );
    write(&dir.join("options.txt"), "o");
    let s = fx.choose(&dir);
    assert_eq!(s.format, ImportFormatDto::CurseForge);
    let e = error(preview(&fx.state, s.source_id.clone(), None, None, None).await);
    assert_eq!(e.code, ErrorCode::ImportInvalid);
    assert_eq!(e.params["reason"], "version");
    let p = preview(&fx.state, s.source_id, None, Some("9.9".into()), None)
        .await
        .unwrap();
    assert_eq!(p.format, ImportFormatDto::Folder);
    assert_eq!(p.name, "CF Pack");
    assert_eq!(p.files, 1, "the CurseForge file is not copied");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_data_folder_and_folders_in_it_are_refused_with_their_reason() {
    let fx = fixture().await;
    let root = fx.state.paths.root().to_path_buf();
    let inside = root.join("instances").join("x");
    std::fs::create_dir_all(&inside).unwrap();
    for dir in [root, inside] {
        let s = fx.choose(&dir);
        let e = error(preview(&fx.state, s.source_id, None, Some("9.9".into()), None).await);
        assert_eq!(e.code, ErrorCode::ImportInvalid);
        assert_eq!(e.params["reason"], "tooBroad");
        assert!(e.detail.contains("data folder"), "{}", e.detail);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn start_imports_once_and_announces_the_new_instance() {
    let fx = fixture().await;
    let s = fx.choose(&fx.prism("p"));
    let (_, sn) = sink();
    assert_eq!(
        error(start(&fx.state, "0".repeat(32), sn).await).code,
        ErrorCode::InvalidInput
    );
    let p = preview(&fx.state, s.source_id.clone(), None, None, None)
        .await
        .unwrap();
    let (seen, sn) = sink();
    let op = start(&fx.state, p.preview_id.clone(), sn).await.unwrap();
    let end = ended(&seen).await;
    let ImportEvent::Imported { instance } = end else {
        panic!("{end:?}");
    };
    assert_eq!(seen.lock().unwrap()[0], ImportEvent::Started { op });
    assert_eq!(instance.name, "Prism World");
    assert_eq!(instance.memory_mb, Some(4096));
    let made = fx.state.paths.instance(&instance.id);
    assert_eq!(std::fs::read(made.join("mods/a.jar")).unwrap(), b"jar");
    assert!(!made.join("logs").exists());
    assert!(fx.changed(DataScope::Instances));
    assert_eq!(fx.instances(), 1);
    // Once only; the source stays until it is discarded.
    let (_, sn) = sink();
    assert_eq!(
        error(start(&fx.state, p.preview_id, sn).await).code,
        ErrorCode::InvalidInput
    );
    assert!(!cancel(&fx.state, op));
    assert!(discard(&fx.state, &s.source_id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_changed_after_the_preview_is_refused_and_leaves_nothing() {
    let fx = fixture().await;
    let dir = fx.prism("p");
    let s = fx.choose(&dir);
    let p = preview(&fx.state, s.source_id, None, None, None)
        .await
        .unwrap();
    write(&dir.join("minecraft/options.txt"), "changed");
    let (seen, sn) = sink();
    start(&fx.state, p.preview_id, sn).await.unwrap();
    let end = ended(&seen).await;
    let ImportEvent::Failed { error } = end else {
        panic!("{end:?}");
    };
    assert_eq!(error.code, ErrorCode::ImportInvalid);
    assert_eq!(error.params["reason"], "changed");
    assert_eq!(fx.instances(), 0);
    assert!(!fx.changed(DataScope::Instances));
    assert!(!fx.state.content.is_busy());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_discarded_source_takes_its_previews_along() {
    let fx = fixture().await;
    let s = fx.choose(&fx.prism("p"));
    let p = preview(&fx.state, s.source_id.clone(), None, None, None)
        .await
        .unwrap();
    assert!(discard(&fx.state, &s.source_id));
    assert!(!discard(&fx.state, &s.source_id));
    let (_, sn) = sink();
    assert_eq!(
        error(start(&fx.state, p.preview_id, sn).await).code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        error(preview(&fx.state, s.source_id, None, None, None).await).code,
        ErrorCode::InvalidInput
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_reaches_only_imports() {
    let fx = fixture().await;
    let (op, _, _guard) = fx.state.content.register(ContentOp::Pack).unwrap();
    assert!(!cancel(&fx.state, op));
    let (op, flag, _guard) = fx.state.content.register(ContentOp::Import).unwrap();
    assert!(cancel(&fx.state, op));
    assert!(flag.is_cancelled());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_few_sources_are_kept() {
    let fx = fixture().await;
    let dir = fx.prism("p");
    let first = fx.choose(&dir).source_id;
    for _ in 0..MAX_KEPT {
        fx.choose(&dir);
    }
    assert!(!discard(&fx.state, &first), "the oldest went first");
}
