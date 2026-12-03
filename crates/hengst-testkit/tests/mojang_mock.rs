//! The Mojang fixtures are complete enough for the core to prepare a version from them.
#![cfg(windows)]

use hengst_core::args::Account;
use hengst_core::launch::{prepare, prepare_with_progress, LaunchOptions};
use hengst_core::paths::Paths;
use hengst_core::perf::jvm::{GcMode, Priority, G1_FLAGS};
use hengst_core::perf::memory::Memory;
use hengst_core::process::SystemRunner;
use hengst_core::progress::{NoticeKey, Progress, ProgressSink};
use hengst_testkit::{endpoints, mount_mojang};
use std::sync::{Arc, Mutex};
use wiremock::MockServer;

#[tokio::test]
async fn the_core_prepares_every_listed_version_from_the_mock() {
    let server = MockServer::builder().start().await;
    mount_mojang(&server).await;
    let ep = endpoints(&server.uri());
    for id in ["9.9", "9.9-snap", "b9.9", "a9.9"] {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let opts = LaunchOptions {
            version: id.into(),
            instance: None,
            account: Account::offline("Dev"),
            java: None,
            memory: Memory::Mb(1024),
            loader: None,
            gc: GcMode::Auto,
            priority: Priority::Normal,
        };
        let p = prepare(&paths, &opts, &ep).await.unwrap();
        assert_eq!(p.version_id, id);
        assert!(paths.client_jar(id).is_file(), "{id}");
    }
}

/// The flags a preparation puts in front of the version's own JVM arguments: memory, then the
/// collector for the managed Java of the version (the mock's is 21), and the notices it sends.
#[tokio::test]
async fn prepare_adds_memory_and_collector_flags() {
    let server = MockServer::builder().start().await;
    mount_mojang(&server).await;
    let ep = endpoints(&server.uri());
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink: ProgressSink = {
        let notices = notices.clone();
        Arc::new(move |p| {
            if let Progress::Notice { kind, .. } = p {
                notices.lock().unwrap().push(kind);
            }
        })
    };
    let run = |memory, gc, java: Option<std::path::PathBuf>| {
        let (paths, ep, sink) = (paths.clone(), ep.clone(), sink.clone());
        async move {
            let opts = LaunchOptions {
                version: "9.9".into(),
                instance: Some("flags".into()),
                account: Account::offline("Dev"),
                java,
                memory,
                loader: None,
                gc,
                priority: Priority::AboveNormal,
            };
            prepare_with_progress(&paths, &opts, &ep, Arc::new(SystemRunner), sink)
                .await
                .unwrap()
        }
    };
    let own = |p: &hengst_core::launch::Prepared| {
        p.args
            .iter()
            .position(|a| a.starts_with("-Djava.library.path="))
            .unwrap()
    };

    // Managed Java 21, ZGC: the generational flag; nothing else between memory and the version.
    let p = run(Memory::Mb(4096), GcMode::Zgc, None).await;
    assert_eq!(
        p.args[..own(&p)],
        ["-Xmx4096M", "-Xms512M", "-XX:+UseZGC", "-XX:+ZGenerational"]
    );
    assert_eq!(p.priority, Priority::AboveNormal);
    assert!(format!("{p:?}").contains("AboveNormal"));
    assert!(notices.lock().unwrap().is_empty());

    // Auto: G1 as the official launcher tunes it; the memory from the instance's enabled mods.
    let mods = paths.instance("flags").join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("a.jar"), b"x").unwrap();
    let p = run(Memory::Auto, GcMode::Auto, None).await;
    let auto = hengst_core::perf::memory::for_instance(
        &paths.instance("flags"),
        hengst_core::perf::memory::installed_memory_mb(),
    );
    let mut expected = vec![format!("-Xmx{auto}M"), format!("-Xms{}M", auto.min(512))];
    expected.extend(G1_FLAGS.iter().map(|s| s.to_string()));
    assert_eq!(p.args[..own(&p)], expected);

    // A Java of the user's own: its version is unknown, so ZGC falls back to G1 with a notice.
    let java = paths
        .java_runtime("java-runtime-delta")
        .join("bin")
        .join("java.exe");
    let p = run(Memory::Mb(2048), GcMode::Zgc, Some(java)).await;
    assert_eq!(p.args[2..own(&p)], *G1_FLAGS);
    assert_eq!(*notices.lock().unwrap(), [NoticeKey::ZgcNeedsJava21]);

    // None: no collector flags at all.
    let p = run(Memory::Mb(2048), GcMode::None, None).await;
    assert_eq!(own(&p), 2);
}
