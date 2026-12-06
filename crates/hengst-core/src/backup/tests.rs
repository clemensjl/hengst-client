use super::*;
use crate::instances::{create as create_instance, Instance, NewInstance};
use crate::Error;
use std::cell::RefCell;
use std::io::Write;
use zip::write::SimpleFileOptions;

fn home() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    (dir, paths)
}

fn make(paths: &Paths) -> Instance {
    create_instance(
        paths,
        &NewInstance {
            name: "World".into(),
            game: "1.21.11".into(),
            loader: None,
        },
        1,
    )
    .unwrap()
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn no_cancel() -> CancelFlag {
    CancelFlag::new()
}

fn backup_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.root().join("backups").join(id)
}

/// A trash that records what it got and removes it.
fn recording_trash(log: &RefCell<Vec<PathBuf>>) -> impl Fn(&Path) -> Result<()> + '_ {
    move |p: &Path| {
        log.borrow_mut().push(p.to_path_buf());
        std::fs::remove_dir_all(p)?;
        Ok(())
    }
}

fn names_in(zip_path: &Path) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| zip.by_index_raw(i).unwrap().name().unwrap().into_owned())
        .collect()
}

fn restore_folders_left(paths: &Paths) -> Vec<String> {
    match std::fs::read_dir(paths.tmp()) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("restore-"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

enum E<'a> {
    File(&'a str, &'a [u8]),
    Link(&'a str, &'a str),
    Manifest(serde_json::Value),
}

const INSTANCE_JSON: &[u8] =
    br#"{"format":1,"name":"World","game":"1.21.11","loader":null,"createdAt":1}"#;

fn manifest(id: &str, files: u64, bytes: u64) -> serde_json::Value {
    serde_json::json!({"format": 1, "instance": id, "createdAt": 5, "files": files, "bytes": bytes})
}

/// Writes a hand-made archive as `backups/<id>/<name>`.
fn crafted(paths: &Paths, id: &str, name: &str, entries: &[E]) -> PathBuf {
    let dir = backup_dir(paths, id);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default();
    for e in entries {
        match e {
            E::File(n, b) => {
                zip.start_file(*n, opts).unwrap();
                zip.write_all(b).unwrap();
            }
            E::Link(n, t) => zip.add_symlink(*n, *t, opts).unwrap(),
            E::Manifest(v) => {
                zip.start_file(MANIFEST, opts).unwrap();
                zip.write_all(&serde_json::to_vec(v).unwrap()).unwrap();
            }
        }
    }
    zip.finish().unwrap();
    path
}

/// A valid archive for `id` with `instance.json` and the given extra files.
fn valid_with(paths: &Paths, id: &str, name: &str, extra: &[(&str, &[u8])]) -> PathBuf {
    let mut entries = vec![E::File(INSTANCE_FILE_NAME, INSTANCE_JSON)];
    let mut bytes = INSTANCE_JSON.len() as u64;
    for (n, b) in extra {
        entries.push(E::File(n, b));
        bytes += b.len() as u64;
    }
    entries.push(E::Manifest(manifest(id, entries.len() as u64, bytes)));
    crafted(paths, id, name, &entries)
}

const INSTANCE_FILE_NAME: &str = "instance.json";

fn assert_untouched(inst: &Instance) {
    assert_eq!(
        std::fs::read(inst.dir.join("marker.txt")).unwrap(),
        b"before",
        "the instance was changed"
    );
}

// Round trip

#[test]
fn create_then_list_then_restore_round_trip() {
    let (_d, paths) = home();
    let inst = make(&paths);
    put(&inst.dir, "saves/w/level.dat", b"level");
    put(&inst.dir, "mods/a.jar", b"jar");
    put(&inst.dir, "options.txt", b"fov:70");
    std::fs::create_dir_all(inst.dir.join("resourcepacks")).unwrap();

    let created = create(&paths, &inst.id, 1_700_000_000, &no_cancel()).unwrap();
    assert_eq!(created.info.name, "backup-1700000000.zip");
    assert_eq!(created.info.created_at, 1_700_000_000);
    assert_eq!(created.info.files, 4, "instance.json and three files");
    assert!(created.skipped.is_empty());
    let listed = list(&paths, &inst.id).unwrap();
    assert_eq!(listed, vec![created.info.clone()]);

    put(&inst.dir, "options.txt", b"fov:110");
    put(&inst.dir, "new.txt", b"new");
    std::fs::remove_file(inst.dir.join("mods/a.jar")).unwrap();

    let log = RefCell::new(Vec::new());
    let restored = restore(
        &paths,
        &inst.id,
        &created.info.name,
        &recording_trash(&log),
        &no_cancel(),
    )
    .unwrap();
    assert_eq!(restored.previous_kept, None);
    assert_eq!(
        std::fs::read(inst.dir.join("options.txt")).unwrap(),
        b"fov:70"
    );
    assert_eq!(std::fs::read(inst.dir.join("mods/a.jar")).unwrap(), b"jar");
    assert_eq!(
        std::fs::read(inst.dir.join("saves/w/level.dat")).unwrap(),
        b"level"
    );
    assert!(
        inst.dir.join("resourcepacks").is_dir(),
        "empty folders survive"
    );
    assert!(!inst.dir.join("new.txt").exists());
    crate::instances::load(&paths, &inst.id).unwrap();
    // The old state went to the trash, from inside the data folder.
    let trashed = log.borrow();
    assert_eq!(trashed.len(), 1);
    assert!(trashed[0].starts_with(paths.tmp()));
    assert!(restore_folders_left(&paths).is_empty());
}

#[test]
fn a_second_backup_in_the_same_second_gets_a_suffix_and_list_is_newest_first() {
    let (_d, paths) = home();
    let inst = make(&paths);
    let a = create(&paths, &inst.id, 100, &no_cancel()).unwrap();
    let b = create(&paths, &inst.id, 100, &no_cancel()).unwrap();
    let c = create(&paths, &inst.id, 200, &no_cancel()).unwrap();
    assert_eq!(a.info.name, "backup-100.zip");
    assert_eq!(b.info.name, "backup-100-2.zip");
    let names: Vec<String> = list(&paths, &inst.id)
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert_eq!(names, [c.info.name, b.info.name, a.info.name]);
}

#[test]
fn create_skips_natives_temp_files_and_a_top_level_manifest_name() {
    let (_d, paths) = home();
    let inst = make(&paths);
    put(&inst.dir, ".natives/lwjgl.dll", b"dll");
    put(&inst.dir, "mods/a.jar.4242.0.part", b"half");
    put(&inst.dir, MANIFEST, b"{}");
    put(&inst.dir, "config/hengst-backup.json", b"{}");
    let created = create(&paths, &inst.id, 1, &no_cancel()).unwrap();
    let names = names_in(&backup_dir(&paths, &inst.id).join(&created.info.name));
    assert!(
        !names.iter().any(|n| n.starts_with(".natives")),
        "{names:?}"
    );
    assert!(!names.iter().any(|n| n.ends_with(".part")), "{names:?}");
    assert_eq!(names.iter().filter(|n| *n == MANIFEST).count(), 1);
    assert!(names.contains(&"config/hengst-backup.json".to_string()));
}

#[test]
fn create_is_cancelled_without_leaving_a_file() {
    let (_d, paths) = home();
    let inst = make(&paths);
    put(&inst.dir, "options.txt", b"x");
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert!(matches!(
        create(&paths, &inst.id, 1, &cancel),
        Err(Error::Cancelled)
    ));
    let left = std::fs::read_dir(backup_dir(&paths, &inst.id))
        .map(|rd| rd.count())
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[test]
fn create_refuses_an_instance_over_the_limits() {
    let (_d, paths) = home();
    let inst = make(&paths);
    put(&inst.dir, "big.bin", &[1u8; 64]);
    let small = Limits {
        entry: 32,
        ..LIMITS
    };
    assert!(matches!(
        create_with(&paths, &inst.id, 1, &no_cancel(), small),
        Err(Error::BackupTooLarge)
    ));
    let few = Limits {
        entries: 2,
        ..LIMITS
    };
    put(&inst.dir, "b.txt", b"b");
    assert!(matches!(
        create_with(&paths, &inst.id, 1, &no_cancel(), few),
        Err(Error::BackupTooLarge)
    ));
    let left = std::fs::read_dir(backup_dir(&paths, &inst.id))
        .map(|rd| rd.count())
        .unwrap_or(0);
    assert_eq!(left, 0, "no file is left behind");
}

#[test]
fn create_refuses_an_unknown_instance() {
    let (_d, paths) = home();
    assert!(matches!(
        create(&paths, "nothing", 1, &no_cancel()),
        Err(Error::InstanceNotFound { .. })
    ));
    assert!(create(&paths, "../x", 1, &no_cancel()).is_err());
}

#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    let out = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("cmd runs");
    assert!(out.status.success(), "mklink /J failed");
}

#[cfg(windows)]
#[test]
fn create_does_not_follow_links() {
    let (d, paths) = home();
    let inst = make(&paths);
    let outside = d.path().join("outside");
    put(&outside, "secret.txt", b"secret");
    std::fs::create_dir_all(inst.dir.join("saves")).unwrap();
    junction(&inst.dir.join("saves").join("linked"), &outside);
    let created = create(&paths, &inst.id, 1, &no_cancel()).unwrap();
    let names = names_in(&backup_dir(&paths, &inst.id).join(&created.info.name));
    assert!(
        !names.iter().any(|n| n.contains("secret")),
        "followed a junction: {names:?}"
    );
    assert_eq!(created.skipped, ["saves/linked"]);
}

#[cfg(windows)]
#[test]
fn a_linked_backup_folder_is_refused_and_never_written_through() {
    let (d, paths) = home();
    let inst = make(&paths);
    let outside = d.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(paths.root().join("backups")).unwrap();
    junction(&backup_dir(&paths, &inst.id), &outside);
    assert!(create(&paths, &inst.id, 1, &no_cancel()).is_err());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert!(list(&paths, &inst.id).is_err());
}

// Restore: archive checks

fn restore_refused(paths: &Paths, inst: &Instance, name: &str) -> Error {
    let log = RefCell::new(Vec::new());
    let err = restore(paths, &inst.id, name, &recording_trash(&log), &no_cancel()).unwrap_err();
    assert!(log.borrow().is_empty(), "nothing may go to the trash");
    assert_untouched(inst);
    assert!(
        restore_folders_left(paths).is_empty(),
        "a temp folder stayed"
    );
    err
}

fn prepared(paths: &Paths) -> Instance {
    let inst = make(paths);
    put(&inst.dir, "marker.txt", b"before");
    inst
}

#[test]
fn restore_refuses_unsafe_entry_names() {
    let (d, paths) = home();
    let inst = prepared(&paths);
    for (i, bad) in [
        "../evil.txt",
        "a/../../evil.txt",
        "/evil.txt",
        "C:/evil.txt",
        "C:evil.txt",
        "\\\\server\\share\\evil.txt",
        "a\\evil.txt",
        "mods/a.jar:stream",
        "CON",
        "a/nul.txt",
        "a/evil?.txt",
        "a/evil .txt ",
        "a//evil.txt",
        "./evil.txt",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("backup-{}.zip", i + 1);
        valid_with(&paths, &inst.id, &name, &[(bad, b"evil")]);
        let err = restore_refused(&paths, &inst, &name);
        assert!(matches!(err, Error::BackupInvalid(_)), "{bad:?}: {err:?}");
    }
    assert!(!d.path().join("evil.txt").exists());
    assert!(!paths.root().join("instances").join("evil.txt").exists());
}

#[test]
fn restore_refuses_link_entries() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    crafted(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[
            E::File("instance.json", INSTANCE_JSON),
            E::Link("mods/link", "C:/Windows"),
            E::Manifest(manifest(&inst.id, 1, INSTANCE_JSON.len() as u64)),
        ],
    );
    let err = restore_refused(&paths, &inst, "backup-1.zip");
    assert!(matches!(err, Error::BackupInvalid(_)), "{err:?}");
}

#[test]
fn restore_refuses_duplicate_names_in_any_case() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    valid_with(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[("options.txt", b"a"), ("OPTIONS.txt", b"b")],
    );
    let err = restore_refused(&paths, &inst, "backup-1.zip");
    assert!(matches!(err, Error::BackupInvalid(_)), "{err:?}");
}

#[test]
fn restore_refuses_archives_over_the_limits() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    let check = |name: &str, limits: Limits| {
        let log = RefCell::new(Vec::new());
        let err = restore_with(
            &paths,
            &inst.id,
            name,
            &recording_trash(&log),
            &no_cancel(),
            limits,
        )
        .unwrap_err();
        assert!(matches!(err, Error::BackupTooLarge), "{name}: {err:?}");
        assert_untouched(&inst);
        assert!(restore_folders_left(&paths).is_empty());
    };
    valid_with(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[("a.txt", b"1"), ("b.txt", b"2"), ("c.txt", b"3")],
    );
    check(
        "backup-1.zip",
        Limits {
            entries: 3,
            ..LIMITS
        },
    );
    valid_with(
        &paths,
        &inst.id,
        "backup-2.zip",
        &[("big.bin", &[7u8; 500])],
    );
    check(
        "backup-2.zip",
        Limits {
            entry: 200,
            ..LIMITS
        },
    );
    valid_with(
        &paths,
        &inst.id,
        "backup-3.zip",
        &[("a.bin", &[1u8; 150]), ("b.bin", &[2u8; 150])],
    );
    check(
        "backup-3.zip",
        Limits {
            total: 300,
            ..LIMITS
        },
    );
    // A highly compressible entry: a zip bomb in small.
    valid_with(
        &paths,
        &inst.id,
        "backup-4.zip",
        &[("zeros.bin", &[0u8; 64 * 1024])],
    );
    check(
        "backup-4.zip",
        Limits {
            ratio: 10,
            ratio_from: 1024,
            ..LIMITS
        },
    );
}

#[test]
fn restore_refuses_a_backup_of_another_instance() {
    let (_d, paths) = home();
    let a = make(&paths);
    let b = prepared(&paths);
    let created = create(&paths, &a.id, 1, &no_cancel()).unwrap();
    std::fs::create_dir_all(backup_dir(&paths, &b.id)).unwrap();
    std::fs::copy(
        backup_dir(&paths, &a.id).join(&created.info.name),
        backup_dir(&paths, &b.id).join(&created.info.name),
    )
    .unwrap();
    assert!(list(&paths, &b.id).unwrap().is_empty());
    let err = restore_refused(&paths, &b, &created.info.name);
    assert!(matches!(err, Error::BackupNotFound { .. }), "{err:?}");
}

#[test]
fn restore_refuses_a_missing_or_too_new_instance_json() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    crafted(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[
            E::File("options.txt", b"x"),
            E::Manifest(manifest(&inst.id, 1, 1)),
        ],
    );
    assert!(matches!(
        restore_refused(&paths, &inst, "backup-1.zip"),
        Error::BackupInvalid(_)
    ));
    let newer = br#"{"format":99,"name":"World","game":"1.21.11","createdAt":1}"#;
    crafted(
        &paths,
        &inst.id,
        "backup-2.zip",
        &[
            E::File("instance.json", newer),
            E::Manifest(manifest(&inst.id, 1, newer.len() as u64)),
        ],
    );
    assert!(matches!(
        restore_refused(&paths, &inst, "backup-2.zip"),
        Error::BackupInvalid(_)
    ));
}

#[test]
fn restore_refuses_a_manifest_that_does_not_match_the_content() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    crafted(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[
            E::File("instance.json", INSTANCE_JSON),
            E::File("extra.txt", b"x"),
            E::Manifest(manifest(&inst.id, 1, INSTANCE_JSON.len() as u64)),
        ],
    );
    assert!(matches!(
        restore_refused(&paths, &inst, "backup-1.zip"),
        Error::BackupInvalid(_)
    ));
    crafted(
        &paths,
        &inst.id,
        "backup-2.zip",
        &[
            E::File("instance.json", INSTANCE_JSON),
            E::Manifest(serde_json::json!({"format": 2, "instance": inst.id})),
        ],
    );
    assert!(matches!(
        restore_refused(&paths, &inst, "backup-2.zip"),
        Error::BackupNotFound { .. } | Error::BackupInvalid(_)
    ));
}

#[test]
fn a_restore_that_fails_while_unpacking_leaves_the_instance_untouched() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    // Passes every check, then fails on disk: `a` is a file and a folder at once.
    valid_with(
        &paths,
        &inst.id,
        "backup-1.zip",
        &[("a", b"file"), ("a/b.txt", b"inside")],
    );
    let err = restore_refused(&paths, &inst, "backup-1.zip");
    assert!(!matches!(err, Error::BackupNotFound { .. }), "{err:?}");
}

#[test]
fn a_restore_whose_trash_fails_keeps_the_previous_state_and_says_where() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    let created = create(&paths, &inst.id, 1, &no_cancel()).unwrap();
    put(&inst.dir, "marker.txt", b"after");
    let restored = restore(
        &paths,
        &inst.id,
        &created.info.name,
        &|_| Err(Error::Io(std::io::Error::other("bin full"))),
        &no_cancel(),
    )
    .unwrap();
    let kept = restored.previous_kept.expect("the old state is kept");
    assert_eq!(std::fs::read(kept.join("marker.txt")).unwrap(), b"after");
    assert_untouched(&inst);
}

#[test]
fn restore_refuses_names_that_are_not_backups() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    for bad in [
        "../x.zip",
        "notes.txt",
        "backup-.zip",
        "backup-1.zip.part",
        "",
    ] {
        let err = restore_refused(&paths, &inst, bad);
        assert!(matches!(err, Error::BackupNotFound { .. }), "{bad:?}");
    }
}

// Delete and list

#[test]
fn delete_takes_only_own_backups() {
    let (_d, paths) = home();
    let inst = make(&paths);
    let created = create(&paths, &inst.id, 1, &no_cancel()).unwrap();
    let dir = backup_dir(&paths, &inst.id);
    std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
    std::fs::write(dir.join("backup-2.zip"), b"not a zip").unwrap();
    crafted(
        &paths,
        &inst.id,
        "backup-3.zip",
        &[E::File("instance.json", INSTANCE_JSON)],
    );
    for name in [
        "notes.txt",
        "backup-2.zip",
        "backup-3.zip",
        "../backup-1.zip",
    ] {
        assert!(
            matches!(
                delete(&paths, &inst.id, name),
                Err(Error::BackupNotFound { .. })
            ),
            "{name}"
        );
    }
    assert!(dir.join("notes.txt").exists());
    assert!(dir.join("backup-2.zip").exists());
    assert!(dir.join("backup-3.zip").exists());
    let names: Vec<String> = list(&paths, &inst.id)
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert_eq!(
        names,
        std::slice::from_ref(&created.info.name),
        "list skips foreign files"
    );
    delete(&paths, &inst.id, &created.info.name).unwrap();
    assert!(!dir.join(&created.info.name).exists());
    assert!(list(&paths, &inst.id).unwrap().is_empty());
}

#[test]
fn list_of_an_instance_without_backups_is_empty() {
    let (_d, paths) = home();
    let inst = make(&paths);
    assert!(list(&paths, &inst.id).unwrap().is_empty());
}

// Run lock

#[cfg(windows)]
#[test]
fn a_running_game_blocks_create_and_restore() {
    let (_d, paths) = home();
    let inst = prepared(&paths);
    let created = create(&paths, &inst.id, 1, &no_cancel()).unwrap();
    std::fs::create_dir_all(paths.tmp()).unwrap();
    let _held =
        crate::runlock::RunLock::acquire(&crate::runlock::run_lock_path(&paths, &inst.id).unwrap())
            .unwrap()
            .unwrap();
    assert!(matches!(
        create(&paths, &inst.id, 2, &no_cancel()),
        Err(Error::InstanceRunning { .. })
    ));
    let err = restore_refused(&paths, &inst, &created.info.name);
    assert!(matches!(err, Error::InstanceRunning { .. }), "{err:?}");
}
