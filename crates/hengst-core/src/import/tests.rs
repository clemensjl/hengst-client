use super::*;
use crate::instances::{load, Instance};
use crate::loaders::LoaderKind;
use crate::Error;
use std::collections::BTreeMap;

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn loader(kind: LoaderKind, version: &str) -> Option<InstanceLoader> {
    Some(InstanceLoader {
        kind,
        version: Some(version.into()),
    })
}

fn home() -> (tempfile::TempDir, Paths, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("hengst"));
    std::fs::create_dir_all(paths.root()).unwrap();
    let src = dir.path().join("source");
    std::fs::create_dir_all(&src).unwrap();
    (dir, paths, src)
}

fn no_trash(_: &Path) -> Result<()> {
    panic!("nothing may go to the trash")
}

/// Every file under `dir` with its content: the source before and after an import.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let meta = std::fs::symlink_metadata(e.path()).unwrap();
            if crate::instances::is_link(&meta) {
                continue;
            }
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                let rel = e
                    .path()
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

fn prism(src: &Path) {
    put(
        src,
        "instance.cfg",
        b"InstanceType=OneSix\nname=My Pack\nOverrideMemory=true\nMaxMemAlloc=6144\nOverrideJavaArgs=true\nJvmArgs=-XX:+UseZGC -Dfoo=bar\nOverrideJavaLocation=true\nJavaPath=C:/evil/java.exe\n",
    );
    put(
        src,
        "mmc-pack.json",
        br#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"net.fabricmc.intermediary","version":"1.20.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.15.11"}],"formatVersion":1}"#,
    );
    put(src, "minecraft/mods/sodium.jar", b"jar");
    put(src, "minecraft/options.txt", b"fov:70");
    put(src, "minecraft/saves/w/level.dat", b"level");
}

// Prism and MultiMC

#[test]
fn prism_instance_is_read_with_loader_memory_and_game_dir() {
    let (_d, paths, src) = home();
    prism(&src);
    assert_eq!(detect(&src), Some(Format::Prism));
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    assert_eq!(p.format, Format::Prism);
    assert_eq!(p.name, "My Pack");
    assert_eq!(p.game, "1.20.1");
    assert_eq!(p.loader, loader(LoaderKind::Fabric, "0.15.11"));
    assert_eq!(p.memory_mb, Some(6144));
    assert_eq!(p.game_dir, src.join("minecraft"));
    assert_eq!(p.files, 3);
    assert_eq!(p.bytes, 3 + 6 + 5);
    assert_eq!(p.dropped, [Dropped::JvmArgs, Dropped::JavaPath]);
}

#[test]
fn multimc_dot_minecraft_folder_and_other_loaders_are_found() {
    let (_d, paths, src) = home();
    put(&src, "instance.cfg", b"name=Old\n");
    put(
        &src,
        "mmc-pack.json",
        br#"{"components":[{"uid":"net.minecraft","version":"1.8.9"},{"uid":"net.legacyfabric.intermediary","version":"1.8.9"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.0"}]}"#,
    );
    put(&src, ".minecraft/options.txt", b"x");
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    assert_eq!(p.game_dir, src.join(".minecraft"));
    assert_eq!(p.loader, loader(LoaderKind::LegacyFabric, "0.16.0"));
    assert_eq!(p.memory_mb, None);
    assert!(p.dropped.is_empty());
    for (uid, kind) in [
        ("net.minecraftforge", LoaderKind::Forge),
        ("net.neoforged", LoaderKind::NeoForge),
        ("org.quiltmc.quilt-loader", LoaderKind::Quilt),
    ] {
        let pack = format!(
            r#"{{"components":[{{"uid":"net.minecraft","version":"1.20.1"}},{{"uid":"{uid}","version":"1.2.3"}}]}}"#
        );
        put(&src, "mmc-pack.json", pack.as_bytes());
        let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
        assert_eq!(p.loader, loader(kind, "1.2.3"), "{uid}");
    }
    let two = br#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"net.minecraftforge","version":"1"},{"uid":"net.fabricmc.fabric-loader","version":"2"}]}"#;
    put(&src, "mmc-pack.json", two);
    assert!(matches!(
        preview(&paths, &Source::Prism(src.clone())),
        Err(Error::ImportInvalid(_))
    ));
}

#[test]
fn memory_out_of_range_is_dropped() {
    let (_d, paths, src) = home();
    prism(&src);
    put(
        &src,
        "instance.cfg",
        b"name=X\nOverrideMemory=true\nMaxMemAlloc=999999\n",
    );
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    assert_eq!(p.memory_mb, None);
    assert_eq!(p.dropped, [Dropped::Memory]);
}

// CurseForge app

#[test]
fn curseforge_loader_names_are_parsed() {
    let (_d, paths, src) = home();
    put(&src, "mods/a.jar", b"a");
    for (name, game, expected) in [
        (
            "forge-47.2.0",
            "1.20.1",
            loader(LoaderKind::Forge, "47.2.0"),
        ),
        (
            "neoforge-21.1.77",
            "1.21.1",
            loader(LoaderKind::NeoForge, "21.1.77"),
        ),
        (
            "fabric-0.15.11-1.20.1",
            "1.20.1",
            loader(LoaderKind::Fabric, "0.15.11"),
        ),
        (
            "quilt-0.26.0-1.20.1",
            "1.20.1",
            loader(LoaderKind::Quilt, "0.26.0"),
        ),
    ] {
        let json = format!(
            r#"{{"name":"Pack","gameVersion":"{game}","baseModLoader":{{"name":"{name}"}},"javaArgsOverride":"-Xmx8G -XX:+UseG1GC","allocatedMemory":5120}}"#
        );
        put(&src, "minecraftinstance.json", json.as_bytes());
        assert_eq!(detect(&src), Some(Format::CurseForge));
        let p = preview(&paths, &Source::CurseForge(src.clone())).unwrap();
        assert_eq!(p.loader, expected, "{name}");
        assert_eq!(p.game, game);
        assert_eq!(p.memory_mb, Some(5120));
        assert_eq!(p.dropped, [Dropped::JvmArgs]);
        assert_eq!(p.files, 1, "minecraftinstance.json is not copied");
    }
    put(
        &src,
        "minecraftinstance.json",
        br#"{"name":"Pack","gameVersion":"1.20.1","baseModLoader":{"name":"optifine-hd"}}"#,
    );
    assert!(matches!(
        preview(&paths, &Source::CurseForge(src.clone())),
        Err(Error::ImportInvalid(_))
    ));
}

// Official launcher

fn official(src: &Path, game_dir: &Path, version: &str, kind: &str) {
    let json = serde_json::json!({
        "profiles": {
            "abc": {
                "name": "Fabric",
                "type": kind,
                "lastVersionId": version,
                "gameDir": game_dir,
                "javaArgs": "-Xmx4G -XX:+UseG1GC"
            }
        },
        "authenticationDatabase": {"x": {"accessToken": "SECRET-TOKEN-123", "username": "me@example.com"}}
    });
    put(
        src,
        "launcher_profiles.json",
        &serde_json::to_vec(&json).unwrap(),
    );
}

#[test]
fn official_profile_versions_are_parsed() {
    let (d, paths, src) = home();
    let game_dir = d.path().join("game");
    put(&game_dir, "options.txt", b"x");
    for (version, game, expected) in [
        (
            "fabric-loader-0.15.11-1.20.1",
            "1.20.1",
            loader(LoaderKind::Fabric, "0.15.11"),
        ),
        (
            "fabric-loader-0.16.0-1.8.9",
            "1.8.9",
            loader(LoaderKind::LegacyFabric, "0.16.0"),
        ),
        (
            "quilt-loader-0.26.0-1.20.1",
            "1.20.1",
            loader(LoaderKind::Quilt, "0.26.0"),
        ),
        (
            "1.20.1-forge-47.2.0",
            "1.20.1",
            loader(LoaderKind::Forge, "47.2.0"),
        ),
        (
            "neoforge-21.1.77",
            "1.21.1",
            loader(LoaderKind::NeoForge, "21.1.77"),
        ),
        (
            "neoforge-20.4.80-beta",
            "1.20.4",
            loader(LoaderKind::NeoForge, "20.4.80-beta"),
        ),
        ("1.21.11", "1.21.11", None),
    ] {
        official(&src, &game_dir, version, "custom");
        assert_eq!(detect(&src), Some(Format::Official));
        let p = preview(
            &paths,
            &Source::Official {
                dir: src.clone(),
                profile: "abc".into(),
            },
        )
        .unwrap();
        assert_eq!(p.game, game, "{version}");
        assert_eq!(p.loader, expected, "{version}");
        assert_eq!(p.memory_mb, Some(4096));
        assert_eq!(p.dropped, [Dropped::JvmArgs]);
        assert_eq!(p.game_dir, game_dir);
    }
    let profiles = official_profiles(&src).unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, "abc");
}

#[test]
fn official_profiles_without_a_fixed_or_known_version_are_refused() {
    let (d, paths, src) = home();
    let game_dir = d.path().join("game");
    std::fs::create_dir_all(&game_dir).unwrap();
    for (version, kind) in [
        ("1.21.11", "latest-release"),
        ("OptiFine 1.20.1_HD_U_I6", "custom"),
        ("neoforge-99.1.1", "custom"),
    ] {
        official(&src, &game_dir, version, kind);
        let err = preview(
            &paths,
            &Source::Official {
                dir: src.clone(),
                profile: "abc".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(err, Error::ImportInvalid(_)), "{version}: {err:?}");
    }
    assert!(preview(
        &paths,
        &Source::Official {
            dir: src.clone(),
            profile: "nope".into()
        }
    )
    .is_err());
}

#[test]
fn official_auth_database_is_never_kept_or_shown() {
    let (d, paths, src) = home();
    let game_dir = d.path().join("game");
    std::fs::create_dir_all(&game_dir).unwrap();
    official(&src, &game_dir, "1.21.11", "custom");
    let p = preview(
        &paths,
        &Source::Official {
            dir: src.clone(),
            profile: "abc".into(),
        },
    )
    .unwrap();
    let shown = format!("{p:?} {:?}", official_profiles(&src).unwrap());
    assert!(!shown.contains("SECRET-TOKEN"), "{shown}");
    assert!(!shown.contains("example.com"), "{shown}");
    let err = preview(
        &paths,
        &Source::Official {
            dir: src.clone(),
            profile: "nope".into(),
        },
    )
    .unwrap_err();
    assert!(!format!("{err} {err:?}").contains("SECRET"));
}

#[test]
fn unc_relative_and_linked_game_dirs_are_refused() {
    let (_d, paths, src) = home();
    for bad in [
        "\\\\server\\share\\mc",
        "\\\\?\\C:\\mc",
        "relative\\mc",
        "C:mc",
    ] {
        official(&src, Path::new(bad), "1.21.11", "custom");
        let err = preview(
            &paths,
            &Source::Official {
                dir: src.clone(),
                profile: "abc".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(err, Error::ImportInvalid(_)), "{bad}: {err:?}");
    }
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
fn a_linked_game_dir_is_refused() {
    let (d, paths, src) = home();
    let real = d.path().join("real");
    std::fs::create_dir_all(&real).unwrap();
    let link = d.path().join("link");
    junction(&link, &real);
    official(&src, &link, "1.21.11", "custom");
    assert!(matches!(
        preview(
            &paths,
            &Source::Official {
                dir: src.clone(),
                profile: "abc".into()
            }
        ),
        Err(Error::ImportInvalid(_))
    ));
}

// What is copied

#[cfg(windows)]
fn hold_exclusively(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[test]
fn account_launcher_log_and_protected_files_are_never_copied() {
    let (_d, paths, src) = home();
    prism(&src);
    let mc = src.join("minecraft");
    for rel in [
        "launcher_accounts.json",
        "launcher_msa_credentials.bin",
        "launcher_profiles.json",
        "accounts.json",
        "config/ias-accounts.json",
        "config/AuthToken.txt",
        "config/credentials.dat",
        "logs/latest.log",
        "crash-reports/crash-1.txt",
        "versions/1.20.1/1.20.1.jar",
        "libraries/x.jar",
        "assets/indexes/5.json",
        "instance.json",
        "hengst-content.json",
        ".natives/lwjgl.dll",
    ] {
        put(&mc, rel, b"secret");
    }
    #[cfg(windows)]
    let _held = [
        hold_exclusively(&mc.join("launcher_accounts.json")),
        hold_exclusively(&mc.join("launcher_msa_credentials.bin")),
        hold_exclusively(&mc.join("accounts.json")),
    ];
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    assert_eq!(p.files, 3, "{:?}", p.skipped);
    let inst = import(
        &paths,
        &Source::Prism(src.clone()),
        &p,
        &no_trash,
        &CancelFlag::new(),
        7,
    )
    .unwrap();
    let copied = snapshot(&inst.dir);
    let names: Vec<&String> = copied.keys().collect();
    for content in copied.values() {
        assert_ne!(content, b"secret", "an excluded file was copied: {names:?}");
    }
    assert!(copied.keys().any(|k| k.ends_with("sodium.jar")));
    // instance.json is the launcher's own, not the source's.
    let loaded = load(&paths, &inst.id).unwrap();
    assert_eq!(loaded.config.name, "My Pack");
}

#[test]
fn an_import_copies_sets_memory_and_never_writes_the_source() {
    let (_d, paths, src) = home();
    prism(&src);
    let before = snapshot(&src);
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    let inst = import(
        &paths,
        &Source::Prism(src.clone()),
        &p,
        &no_trash,
        &CancelFlag::new(),
        7,
    )
    .unwrap();
    assert_eq!(snapshot(&src), before, "the source was changed");
    assert_eq!(
        std::fs::read(inst.dir.join("options.txt")).unwrap(),
        b"fov:70"
    );
    assert_eq!(
        std::fs::read(inst.dir.join("saves/w/level.dat")).unwrap(),
        b"level"
    );
    let loaded = load(&paths, &inst.id).unwrap();
    assert_eq!(loaded.config.game, "1.20.1");
    assert_eq!(loaded.config.loader, loader(LoaderKind::Fabric, "0.15.11"));
    assert_eq!(loaded.config.memory_mb, Some(6144));
    assert_eq!(
        loaded.config.java, None,
        "the foreign Java path is not taken over"
    );
}

#[cfg(windows)]
#[test]
fn links_in_the_source_are_not_followed() {
    let (d, paths, src) = home();
    prism(&src);
    let outside = d.path().join("outside");
    put(&outside, "secret.txt", b"secret");
    junction(&src.join("minecraft").join("linked"), &outside);
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    assert!(p.skipped.contains(&Skip {
        path: "linked".into(),
        reason: SkipReason::Link
    }));
    let inst = import(
        &paths,
        &Source::Prism(src.clone()),
        &p,
        &no_trash,
        &CancelFlag::new(),
        7,
    )
    .unwrap();
    assert!(!inst.dir.join("linked").exists());
}

#[test]
fn limits_are_kept() {
    let (_d, paths, src) = home();
    prism(&src);
    let few = Limits { files: 2, ..LIMITS };
    assert!(matches!(
        preview_with(&paths, &Source::Prism(src.clone()), few),
        Err(Error::ImportTooLarge)
    ));
    let small = Limits { entry: 4, ..LIMITS };
    assert!(matches!(
        preview_with(&paths, &Source::Prism(src.clone()), small),
        Err(Error::ImportTooLarge)
    ));
    let tight = Limits {
        total: 10,
        ..LIMITS
    };
    assert!(matches!(
        preview_with(&paths, &Source::Prism(src.clone()), tight),
        Err(Error::ImportTooLarge)
    ));
    put(&src, "mmc-pack.json", &vec![b' '; 2048]);
    let meta = Limits {
        meta: 1024,
        ..LIMITS
    };
    assert!(matches!(
        preview_with(&paths, &Source::Prism(src.clone()), meta),
        Err(Error::ImportTooLarge)
    ));
}

#[test]
fn a_changed_source_is_refused_and_a_failed_import_trashes_the_new_instance() {
    let (_d, paths, src) = home();
    prism(&src);
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    put(&src, "minecraft/new.txt", b"new");
    let err = import(
        &paths,
        &Source::Prism(src.clone()),
        &p,
        &no_trash,
        &CancelFlag::new(),
        7,
    )
    .unwrap_err();
    assert!(matches!(err, Error::ImportInvalid(_)), "{err:?}");
    assert!(crate::instances::list(&paths).unwrap().items.is_empty());

    // A cancel after the instance was made: it goes to the trash.
    let p = preview(&paths, &Source::Prism(src.clone())).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    let trashed = std::cell::RefCell::new(Vec::new());
    let err = import(
        &paths,
        &Source::Prism(src.clone()),
        &p,
        &|dir: &Path| {
            trashed.borrow_mut().push(dir.to_path_buf());
            std::fs::remove_dir_all(dir)?;
            Ok(())
        },
        &cancel,
        7,
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err:?}");
    assert_eq!(trashed.borrow().len(), 1);
    assert!(crate::instances::list(&paths).unwrap().items.is_empty());
}

#[test]
fn a_folder_import_takes_the_given_version() {
    let (_d, paths, src) = home();
    put(&src, "mods/a.jar", b"a");
    put(&src, "logs/latest.log", b"secret");
    let source = Source::Folder {
        dir: src.clone(),
        game: "1.21.11".into(),
        loader: loader(LoaderKind::Fabric, "0.17.3"),
    };
    let p = preview(&paths, &source).unwrap();
    assert_eq!(p.name, "source");
    assert_eq!(p.files, 1);
    let inst = import(&paths, &source, &p, &no_trash, &CancelFlag::new(), 7).unwrap();
    assert!(inst.dir.join("mods/a.jar").exists());
    let bad = Source::Folder {
        dir: src.clone(),
        game: "../1.21".into(),
        loader: None,
    };
    assert!(preview(&paths, &bad).is_err());
}

#[test]
fn browser_caches_launcher_logs_and_debug_output_are_not_copied() {
    let (_d, paths, src) = home();
    // The official launcher's folder without a gameDir: the whole folder is the game folder.
    put(
        &src,
        "launcher_profiles.json",
        br#"{"profiles":{"p":{"name":"Mine","type":"custom","lastVersionId":"1.21.11"}}}"#,
    );
    put(&src, "saves/w/level.dat", b"level");
    put(&src, "options.txt", b"fov:70");
    for rel in [
        "webcache/Cookies",
        "webcache/Cache/data_0",
        "webcache2/Default/Cache/data_0",
        "webcache2/Default/Network/Cookies",
        "bin/minecraft.jar",
        "debug/profiling.txt",
        "output-client.log",
        "output-server.log",
        "nativelog.txt",
        "nativeUpdaterLog.txt",
        "launcher_log.txt",
        "launcher_cef_log.txt",
        "hs_err_pid4242.log",
    ] {
        put(&src, rel, b"secret");
    }
    let source = Source::Official {
        dir: src.clone(),
        profile: "p".into(),
    };
    let p = preview(&paths, &source).unwrap();
    assert_eq!(p.files, 2, "{:?}", p.skipped);
    let inst = import(&paths, &source, &p, &no_trash, &CancelFlag::new(), 7).unwrap();
    for content in snapshot(&inst.dir).values() {
        assert_ne!(content, b"secret");
    }
}

#[test]
fn very_deep_paths_are_skipped() {
    let (_d, paths, src) = home();
    let deep = vec!["d"; crate::paths::MAX_REL_DEPTH].join("/");
    put(&src, &format!("{deep}/x.txt"), b"x");
    put(&src, "options.txt", b"x");
    let source = Source::Folder {
        dir: src.clone(),
        game: "1.21.11".into(),
        loader: None,
    };
    let p = preview(&paths, &source).unwrap();
    assert_eq!(p.files, 1);
    assert!(
        p.skipped
            .iter()
            .any(|s| s.reason == SkipReason::Unsafe && s.path.ends_with("/x.txt")),
        "{:?}",
        p.skipped
    );
}

#[test]
fn drives_user_and_system_folders_and_the_data_folder_are_refused_as_game_folders() {
    let (d, paths, src) = home();
    let mut broad = vec![
        PathBuf::from("C:\\"),
        paths.root().to_path_buf(),
        d.path().to_path_buf(),
    ];
    for var in ["USERPROFILE", "SystemRoot", "ProgramData"] {
        if let Some(v) = std::env::var_os(var) {
            broad.push(PathBuf::from(v));
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        // A folder above the profile (C:\Users) holds it.
        broad.push(PathBuf::from(profile).parent().unwrap().to_path_buf());
    }
    for dir in &broad {
        official(&src, dir, "1.21.11", "custom");
        let err = preview(
            &paths,
            &Source::Official {
                dir: src.clone(),
                profile: "abc".into(),
            },
        )
        .unwrap_err();
        assert!(
            matches!(err, Error::ImportInvalid(_)),
            "{}: {err:?}",
            dir.display()
        );
        let err = preview(
            &paths,
            &Source::Folder {
                dir: dir.clone(),
                game: "1.21.11".into(),
                loader: None,
            },
        )
        .unwrap_err();
        assert!(
            matches!(err, Error::ImportInvalid(_)),
            "{}: {err:?}",
            dir.display()
        );
    }
    // An ordinary folder is fine.
    let game = d.path().join("game");
    put(&game, "options.txt", b"x");
    official(&src, &game, "1.21.11", "custom");
    preview(
        &paths,
        &Source::Official {
            dir: src.clone(),
            profile: "abc".into(),
        },
    )
    .unwrap();
}

#[test]
fn folders_between_the_profile_and_appdata_user_folders_onedrive_and_the_data_folder_are_too_broad()
{
    let (d, paths, _) = home();
    let profile = d.path().join("Users").join("alex");
    let env = {
        let profile = profile.clone();
        let windows = d.path().join("Windows");
        move |name: &str| -> Option<std::ffi::OsString> {
            let p = match name {
                "USERPROFILE" => profile.clone(),
                "APPDATA" => profile.join("AppData").join("Roaming"),
                "LOCALAPPDATA" => profile.join("AppData").join("Local"),
                "OneDrive" | "OneDriveCommercial" => profile.join("OneDrive - Contoso"),
                "OneDriveConsumer" => profile.join("OneDrive"),
                "SystemRoot" | "windir" => windows.clone(),
                _ => return None,
            };
            Some(p.into_os_string())
        }
    };
    let broad = |rel: &str| too_broad_with(&profile.join(rel), &paths, &env);
    for rel in [
        "AppData",
        "appdata",
        "AppData\\Roaming",
        "AppData\\Local",
        "AppData\\LocalLow",
        "APPDATA\\LOCALLOW\\",
        "Documents",
        "Desktop",
        "Downloads",
        "OneDrive",
        "OneDrive - Contoso",
        "OneDrive - Another Org",
        "OneDrive\\Documents",
        "OneDrive - Contoso\\Desktop",
        "OneDrive - Another Org\\Downloads",
    ] {
        assert!(broad(rel), "{rel}");
    }
    for rel in [
        "AppData\\Roaming\\.minecraft",
        "AppData\\Roaming\\PrismLauncher\\instances\\Pack",
        "AppData\\Local\\Packages\\Game",
        "AppData\\LocalLow\\Game",
        "Documents\\Minecraft",
        "OneDrive - Contoso\\Games\\mc",
        "OneDriveBackup",
        "Games\\mc",
    ] {
        assert!(!broad(rel), "{rel}");
    }
    // The launcher's own data folder and everything in it.
    for dir in [
        paths.root().to_path_buf(),
        paths.root().join("instances"),
        paths.root().join("instances").join("1.21.11"),
        paths.root().join("backups").join("x"),
    ] {
        assert!(too_broad_with(&dir, &paths, &env), "{}", dir.display());
    }
    // Without the variables only the fixed rules apply.
    assert!(!too_broad_with(&profile.join("Documents"), &paths, &|_| {
        None
    }));
}

#[test]
fn the_new_instance_is_locked_while_its_files_are_copied() {
    let (_d, paths, src) = home();
    prism(&src);
    let source = Source::Prism(src.clone());
    let p = preview(&paths, &source).unwrap();
    let seen = std::cell::Cell::new(false);
    let inst = import_seam(
        &paths,
        &source,
        &p,
        &no_trash,
        &CancelFlag::new(),
        7,
        LIMITS,
        &|inst: &Instance| {
            seen.set(true);
            assert!(
                crate::instances::try_lock_instance(&paths, &inst.id)
                    .unwrap()
                    .is_none(),
                "the instance is locked"
            );
            // A start waits a moment for the lock, then gives up.
            assert!(matches!(
                crate::instances::wait_unlocked(&paths, &inst.id),
                Err(Error::LockTimeout { .. })
            ));
        },
    )
    .unwrap();
    assert!(seen.get());
    assert!(crate::instances::try_lock_instance(&paths, &inst.id)
        .unwrap()
        .is_some());
    assert_eq!(load(&paths, &inst.id).unwrap().config.memory_mb, Some(6144));
}

#[test]
fn a_failed_import_keeps_the_instance_locked_until_its_folder_is_gone() {
    let (_d, paths, src) = home();
    prism(&src);
    let source = Source::Prism(src.clone());
    let p = preview(&paths, &source).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    let locked = std::cell::Cell::new(None);
    let err = import(
        &paths,
        &source,
        &p,
        &|dir: &Path| {
            let id = dir.file_name().unwrap().to_str().unwrap();
            locked.set(Some(
                crate::instances::try_lock_instance(&paths, id)
                    .unwrap()
                    .is_none(),
            ));
            std::fs::remove_dir_all(dir)?;
            Ok(())
        },
        &cancel,
        7,
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err:?}");
    assert_eq!(
        locked.get(),
        Some(true),
        "locked while it goes to the trash"
    );
    assert!(crate::instances::list(&paths).unwrap().items.is_empty());
}

#[test]
fn a_failed_import_leaves_no_folder_even_when_the_trash_fails() {
    let (_d, paths, src) = home();
    prism(&src);
    let source = Source::Prism(src.clone());
    let p = preview(&paths, &source).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    let err = import(
        &paths,
        &source,
        &p,
        &|_| Err(Error::Io(std::io::Error::other("bin full"))),
        &cancel,
        7,
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err:?}");
    assert!(crate::instances::list(&paths).unwrap().items.is_empty());
    let left = std::fs::read_dir(paths.root().join("instances"))
        .map(|rd| rd.count())
        .unwrap_or(0);
    assert_eq!(left, 0, "no folder is left in instances/");
}

#[test]
fn detect_knows_nothing_of_an_empty_folder() {
    let (_d, paths, src) = home();
    assert_eq!(detect(&src), None);
    assert!(matches!(
        preview(&paths, &Source::Prism(src.clone())),
        Err(Error::ImportInvalid(_))
    ));
}
