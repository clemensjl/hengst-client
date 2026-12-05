//! `perf::bench::run_once` with `fake-java` in place of java: the property reaches the process,
//! the recorded result comes back through the file, and the hard time limit ends only the game
//! this run started. No real game.
#![cfg(windows)]

use hengst_core::auth::flow::{launch_account, LoginSession};
use hengst_core::auth::store::{AccountStore, MemorySecretStore};
use hengst_core::auth::{unix_now, Profile};
use hengst_core::launch::{prepare, LaunchOptions, Prepared};
use hengst_core::paths::Paths;
use hengst_core::perf::bench::{bench_property, run_once, BENCH_DIR, CONFIG_FILE, RESULT_FILE};
use hengst_core::perf::jvm::{GcMode, Priority};
use hengst_core::perf::memory::Memory;
use hengst_core::secret::Secret;
use hengst_core::Error;
use hengst_testkit::{endpoints, mount_mojang, PLAYER_A};
use std::time::{Duration, Instant};
use wiremock::MockServer;

const CONFIG: &str = "hengst-bench/config.json";

/// Version `9.9` prepared with `fake-java`, its script `script`, and a bench configuration in the
/// game folder (written by hand: `write_config` only writes into benchmark instances).
async fn prepared(script: &str) -> (tempfile::TempDir, Prepared) {
    let server = MockServer::builder().start().await;
    mount_mojang(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("data"));
    std::fs::create_dir_all(paths.root()).unwrap();
    let store = AccountStore::new(paths.accounts_file(), MemorySecretStore::default());
    store
        .save_session(&LoginSession {
            profile: Profile {
                id: PLAYER_A.uuid.into(),
                name: "Mira_K".into(),
            },
            xuid: "2535400000000001".into(),
            minecraft_token: Secret::new("test-bench-token"),
            minecraft_expires_at: u64::MAX,
            refresh_token: Secret::new("test-refresh-bench"),
        })
        .unwrap();
    let account = launch_account(&store, None, None, unix_now())
        .await
        .unwrap();
    let opts = LaunchOptions {
        version: "9.9".into(),
        instance: Some("bench-9.9".into()),
        account,
        java: Some(env!("CARGO_BIN_EXE_fake-java").into()),
        memory: Memory::Mb(512),
        loader: None,
        gc: GcMode::Auto,
        priority: Priority::Normal,
    };
    let mut p = prepare(&paths, &opts, &endpoints(&server.uri()))
        .await
        .unwrap();
    std::fs::write(p.game_dir.join("fake-java.txt"), script).unwrap();
    std::fs::create_dir_all(p.game_dir.join(BENCH_DIR)).unwrap();
    std::fs::write(
        p.game_dir.join(BENCH_DIR).join(CONFIG_FILE),
        serde_json::json!({"world": "hengst-bench", "seed": 1, "resultFile": RESULT_FILE})
            .to_string(),
    )
    .unwrap();
    bench_property(&mut p, CONFIG).unwrap();
    (dir, p)
}

fn recorded(problems: &[&str]) -> String {
    serde_json::json!({
        "schema": 1, "valid": problems.is_empty(), "problems": problems, "firstRun": false,
        "world": "hengst-bench", "seed": 1, "warmupSeconds": 30, "measureSeconds": 60,
        "degreesPerSecond": 6.0, "pitch": 0.0, "frames": 6000, "durationMs": 60000.0,
        "avgFps": 100.0, "onePercentLowFps": 50.0, "medianFrameMs": 10.0, "p99FrameMs": 20.0,
        "maxFrameMs": 40.0, "focusShare": if problems.is_empty() { 1.0 } else { 0.5 },
        "gameVersion": "1.21.11", "javaVersion": "21.0.5", "gc": ["G1 Young Generation"],
        "maxMemoryMb": 512, "modCount": 3, "renderer": "Test GPU"
    })
    .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_result_the_game_writes_is_read() {
    let (_dir, p) = prepared("bench recorded.json\nexit 0\n").await;
    std::fs::write(p.game_dir.join("recorded.json"), recorded(&[])).unwrap();
    let r = run_once(&p, "hengst-bench/result.json", Duration::from_secs(60))
        .await
        .unwrap();
    assert!(r.counted());
    assert_eq!(r.avg_fps, 100.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_run_comes_back_with_its_problems() {
    let (_dir, p) = prepared("bench recorded.json\nexit 0\n").await;
    std::fs::write(p.game_dir.join("recorded.json"), recorded(&["unfocused"])).unwrap();
    let r = run_once(&p, "hengst-bench/result.json", Duration::from_secs(60))
        .await
        .unwrap();
    assert!(!r.counted());
    assert_eq!(r.problems, ["unfocused"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_without_a_result_fails_the_run() {
    let (_dir, p) = prepared("exit 3\n").await;
    match run_once(&p, "hengst-bench/result.json", Duration::from_secs(60)).await {
        Err(Error::BenchInvalid(why)) => assert!(why.contains("exit code 3"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_time_limit_kills_only_this_game() {
    let (_dir, p) = prepared("wait never-there\n").await;
    let start = Instant::now();
    match run_once(&p, "hengst-bench/result.json", Duration::from_secs(2)).await {
        Err(Error::BenchInvalid(why)) => assert!(why.contains("stopped"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(start.elapsed() < Duration::from_secs(30), "not left to run");
    // The killed game gave the instance's run lock back: the next run of the instance starts.
    std::fs::write(
        p.game_dir.join("fake-java.txt"),
        "bench recorded.json\nexit 0\n",
    )
    .unwrap();
    std::fs::write(p.game_dir.join("recorded.json"), recorded(&[])).unwrap();
    run_once(&p, "hengst-bench/result.json", Duration::from_secs(60))
        .await
        .unwrap();
}
