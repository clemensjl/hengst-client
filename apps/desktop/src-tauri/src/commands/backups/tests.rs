//! Backups through the app's commands on a temp data folder. The Recycle Bin is a folder in the
//! temp directory (or a trasher that refuses).

use super::*;
use crate::dto::error::ErrorCode;
use crate::events::{AppEvent, DataScope};
use hengst_core::instances::{self, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Seen<T> = Arc<Mutex<Vec<T>>>;

const ID: &str = "9.9";

struct Fx {
    dir: tempfile::TempDir,
    state: AppState,
    app_events: Seen<AppEvent>,
}

fn make_instance(paths: &Paths, now: u64) {
    let made = instances::create(
        paths,
        &NewInstance {
            name: "Mira_K world".into(),
            game: ID.into(),
            loader: None,
        },
        now,
    )
    .unwrap();
    assert_eq!(made.id, ID);
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let mut state = AppState::new(paths.clone(), Endpoints::default());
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
    make_instance(&paths, 1);
    Fx {
        dir,
        state,
        app_events,
    }
}

impl Fx {
    fn file(&self, rel: &str) -> std::path::PathBuf {
        self.state.paths.instance(ID).join(rel)
    }

    fn changed(&self, scope: DataScope) -> bool {
        self.app_events
            .lock()
            .unwrap()
            .contains(&AppEvent::DataChanged { scope })
    }

    fn bin_count(&self) -> usize {
        std::fs::read_dir(self.dir.path().join("bin"))
            .unwrap()
            .count()
    }

    /// Backs the instance up and returns the backup.
    async fn backup(&self) -> BackupDto {
        let (seen, s) = sink();
        let op = create(&self.state, ID.into(), s).await.unwrap();
        let end = ended(&seen).await;
        assert_eq!(seen.lock().unwrap()[0], BackupEvent::Started { op });
        match end {
            BackupEvent::Created { backup, skipped } => {
                assert_eq!(skipped, 0);
                backup
            }
            other => panic!("{other:?}"),
        }
    }
}

fn sink() -> (Seen<BackupEvent>, crate::events::EventSink<BackupEvent>) {
    let seen: Seen<BackupEvent> = Arc::default();
    let s = seen.clone();
    (seen, Arc::new(move |e| s.lock().unwrap().push(e)))
}

async fn ended(seen: &Seen<BackupEvent>) -> BackupEvent {
    let start = Instant::now();
    loop {
        let last = seen.lock().unwrap().last().cloned();
        if let Some(
            e @ (BackupEvent::Created { .. } | BackupEvent::Failed { .. } | BackupEvent::Cancelled),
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

fn set_active(state: &AppState, id: Option<&str>) {
    *state.active_instance.lock().unwrap() = id.map(str::to_string);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_instance_without_backups_lists_none() {
    let fx = fixture();
    assert_eq!(list(&fx.state, ID.into()).await.unwrap(), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_is_made_as_an_operation_and_listed_newest_first() {
    let fx = fixture();
    std::fs::write(fx.file("options.txt"), b"fov:70").unwrap();
    let first = fx.backup().await;
    assert!(first.name.starts_with("backup-") && first.name.ends_with(".zip"));
    assert_eq!(first.files, 2, "instance.json and options.txt");
    assert!(first.size > 0);
    assert!(!first.other_instance);
    let second = fx.backup().await;
    let listed = list(&fx.state, ID.into()).await.unwrap();
    assert_eq!(listed, vec![second, first]);
    assert!(!fx.state.content.is_busy(), "the operation is gone");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answers_name_no_path() {
    let fx = fixture();
    fx.backup().await;
    let json = serde_json::to_string(&list(&fx.state, ID.into()).await.unwrap()).unwrap();
    let dir = fx.dir.path().to_string_lossy().replace('\\', "\\\\");
    assert!(!json.contains(&dir) && !json.contains("backups"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn backing_up_or_restoring_is_refused_while_the_app_runs_the_game() {
    let fx = fixture();
    let made = fx.backup().await;
    set_active(&fx.state, Some(ID));
    let (seen, s) = sink();
    assert_eq!(
        code(create(&fx.state, ID.into(), s).await),
        ErrorCode::InstanceRunning
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing started");
    assert_eq!(
        code(restore(&fx.state, ID.into(), made.name.clone(), false).await),
        ErrorCode::InstanceRunning
    );
    // Deleting a backup file does not touch the instance.
    delete(&fx.state, ID.into(), made.name).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn restore_puts_the_backup_back_and_the_previous_state_into_the_bin() {
    let fx = fixture();
    std::fs::write(fx.file("options.txt"), b"before").unwrap();
    let made = fx.backup().await;
    std::fs::write(fx.file("options.txt"), b"after").unwrap();
    std::fs::write(fx.file("new.txt"), b"new").unwrap();
    let done = restore(&fx.state, ID.into(), made.name, false)
        .await
        .unwrap();
    assert_eq!(
        done,
        RestoredDto {
            previous_kept: false,
            reset: vec![]
        }
    );
    assert_eq!(std::fs::read(fx.file("options.txt")).unwrap(), b"before");
    assert!(!fx.file("new.txt").exists());
    assert_eq!(fx.bin_count(), 1);
    assert!(fx.changed(DataScope::Instances));
    assert!(fx.changed(DataScope::Content));
    assert!(!fx.state.content.is_busy());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_previous_state_the_bin_refused_is_reported_without_its_path() {
    let mut fx = fixture();
    let made = fx.backup().await;
    fx.state.trasher = Arc::new(|_| Err(hengst_core::Error::Io(std::io::Error::other("no bin"))));
    let done = restore(&fx.state, ID.into(), made.name, false)
        .await
        .unwrap();
    assert!(done.previous_kept);
    let json = serde_json::to_string(&done).unwrap();
    assert!(!json.contains("restore-old"), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_java_path_of_a_backup_is_not_restored() {
    let fx = fixture();
    let config = fx.file("instance.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
    json["java"] = serde_json::json!("C:\\x\\javaw.exe");
    std::fs::write(&config, json.to_string()).unwrap();
    let made = fx.backup().await;
    let done = restore(&fx.state, ID.into(), made.name, false)
        .await
        .unwrap();
    assert_eq!(done.reset, vec![BackupResetDto::JavaPath]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_of_an_earlier_instance_needs_its_own_yes() {
    let fx = fixture();
    let made = fx.backup().await;
    // The instance is deleted and made again with the same id.
    std::fs::remove_dir_all(fx.state.paths.instance(ID)).unwrap();
    make_instance(&fx.state.paths, 5);
    let listed = list(&fx.state, ID.into()).await.unwrap();
    assert!(listed[0].other_instance);
    assert_eq!(
        code(restore(&fx.state, ID.into(), made.name.clone(), false).await),
        ErrorCode::BackupOtherInstance
    );
    assert_eq!(fx.bin_count(), 0, "nothing was replaced");
    restore(&fx.state, ID.into(), made.name, true)
        .await
        .unwrap();
    assert_eq!(fx.bin_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_removes_only_the_named_backup() {
    let fx = fixture();
    let a = fx.backup().await;
    let b = fx.backup().await;
    delete(&fx.state, ID.into(), a.name.clone()).await.unwrap();
    assert_eq!(list(&fx.state, ID.into()).await.unwrap(), vec![b]);
    assert_eq!(
        code(delete(&fx.state, ID.into(), a.name).await),
        ErrorCode::BackupNotFound
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn names_and_ids_that_are_no_backup_of_the_list_are_refused() {
    let fx = fixture();
    fx.backup().await;
    for name in [
        "..\\..\\instances\\9.9\\instance.json",
        "C:\\Windows\\win.ini",
        "backup-1.zip\\..\\x",
        "",
        &"9".repeat(500),
    ] {
        let refused = code(delete(&fx.state, ID.into(), name.to_string()).await);
        assert!(
            matches!(refused, ErrorCode::InvalidInput | ErrorCode::BackupNotFound),
            "{name}: {refused:?}"
        );
        let refused = code(restore(&fx.state, ID.into(), name.to_string(), false).await);
        assert!(
            matches!(refused, ErrorCode::InvalidInput | ErrorCode::BackupNotFound),
            "{name}: {refused:?}"
        );
    }
    assert_eq!(
        code(list(&fx.state, "..\\x".into()).await),
        ErrorCode::InstanceNotFound
    );
    let (_, s) = sink();
    assert_eq!(
        code(create(&fx.state, "missing".into(), s).await),
        ErrorCode::InstanceNotFound
    );
    assert_eq!(list(&fx.state, ID.into()).await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_operation_on_the_instance_is_busy() {
    let fx = fixture();
    let made = fx.backup().await;
    let held = fx.state.content.try_claim(ID).unwrap();
    let (_, s) = sink();
    assert_eq!(code(create(&fx.state, ID.into(), s).await), ErrorCode::Busy);
    assert_eq!(
        code(restore(&fx.state, ID.into(), made.name.clone(), false).await),
        ErrorCode::Busy
    );
    assert_eq!(
        code(delete(&fx.state, ID.into(), made.name).await),
        ErrorCode::Busy
    );
    drop(held);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_reaches_only_a_running_backup() {
    let fx = fixture();
    fx.backup().await;
    assert!(!cancel(&fx.state, OperationId(1)));
    // A content operation's id is not a backup's.
    let (op, _flag, _guard) = fx.state.content.register(ContentOp::Mods).unwrap();
    assert!(!cancel(&fx.state, op));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_backup_starts_while_the_app_closes() {
    let fx = fixture();
    // The app closes: every operation is asked to stop and no new one starts.
    fx.state.content.cancel_all();
    let (_, s) = sink();
    assert_eq!(code(create(&fx.state, ID.into(), s).await), ErrorCode::Busy);
    fx.state.content.reopen();
    assert_eq!(list(&fx.state, ID.into()).await.unwrap(), vec![]);
}
