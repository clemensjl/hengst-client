//! Measuring from the app against the test kit: the Mojang mock, the kit's companion manifest,
//! `fake-java` as the game (it never shows a window). The preparation of the benchmark instances
//! (mods, the loader) is replaced: the test runner prepares version `9.9` into each benchmark
//! instance and runs the core's `run_series` with the app's `GameStarter`. No real network, no
//! real game.

use super::*;
use crate::accounts::Accounts;
use crate::commands::play::play_impl;
use crate::dto::error::ErrorCode;
use crate::dto::play::PlayEvent;
use hengst_core::auth::flow::LoginSession;
use hengst_core::auth::store::{AccountStore, MemorySecretStore, SecretStore};
use hengst_core::auth::Profile;
use hengst_core::companion::Manifest;
use hengst_core::instances::{self, InstanceLoader, NewInstance};
use hengst_core::launch::{prepare, LaunchOptions};
use hengst_core::perf::foreground::ForegroundProbe;
use hengst_core::perf::jvm::{GcMode, Priority};
use hengst_core::perf::memory::Memory;
use hengst_core::secret::Secret;
use hengst_testkit::companion::{manifest_json, prefix, GAME};
use hengst_testkit::{endpoints, fake_java_exe, mount_mojang, PLAYER_A};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use wiremock::MockServer;

const WAIT: Duration = Duration::from_secs(60);
/// Supported by the bench mode and named by the kit's manifest.
const MEASURABLE: &str = "1.21.11-fabric";
/// A vanilla instance: no bench mode for it.
const PLAIN: &str = "9.9";

struct SharedStore(Arc<MemorySecretStore>);

impl SecretStore for SharedStore {
    fn get(&self, key: &str) -> hengst_core::Result<Option<Secret>> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: &Secret) -> hengst_core::Result<()> {
        self.0.set(key, value)
    }
    fn delete(&self, key: &str) -> hengst_core::Result<()> {
        self.0.delete(key)
    }
}

type Seen<T> = Arc<Mutex<Vec<T>>>;

struct Fx {
    _server: MockServer,
    _dir: tempfile::TempDir,
    state: AppState,
    /// How often the series runner was called.
    runs: Arc<AtomicUsize>,
}

impl Drop for Fx {
    /// End a game a failed test left running (the job has no kill-on-close).
    fn drop(&mut self) {
        let game = self.state.game.clone();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            tokio::task::block_in_place(|| {
                rt.block_on(async {
                    let stop = crate::play::force_stop(&game);
                    let _ = tokio::time::timeout(Duration::from_secs(5), stop).await;
                })
            });
        }
    }
}

async fn fixture() -> Fx {
    let server = MockServer::builder().start().await;
    mount_mojang(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("home"));
    std::fs::create_dir_all(paths.root()).unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let store = AccountStore::new(paths.accounts_file(), SharedStore(secrets.clone()));
    store
        .save_session(&LoginSession {
            profile: Profile {
                id: PLAYER_A.uuid.into(),
                name: "Mira_K".into(),
            },
            xuid: "2535400000000001".into(),
            minecraft_token: Secret::new("test-bench-app-token"),
            minecraft_expires_at: u64::MAX,
            refresh_token: Secret::new("test-refresh-bench-app"),
        })
        .unwrap();
    store.set_default(PLAYER_A.uuid).unwrap();
    let accounts = Accounts::new(
        &paths,
        Box::new(SharedStore(secrets)),
        None,
        Arc::new(|_| Ok(())),
    );
    let mut state = AppState::with_accounts(paths.clone(), endpoints(&server.uri()), accounts);
    state.companion = crate::companion::CompanionSource {
        test: Some((
            Arc::new(Manifest::from_json(&manifest_json()).unwrap()),
            prefix(&server.uri()),
        )),
    };
    state.trasher = Arc::new(|_| {
        Err(Error::Io(std::io::Error::other(
            "the test has no Recycle Bin",
        )))
    });
    instances::create(
        &paths,
        &NewInstance {
            name: "Measured".into(),
            game: GAME.into(),
            loader: Some(InstanceLoader {
                kind: LoaderKind::Fabric,
                version: Some("0.1".into()),
            }),
        },
        1,
    )
    .unwrap();
    instances::create(
        &paths,
        &NewInstance {
            name: "Plain".into(),
            game: PLAIN.into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    Fx {
        _server: server,
        _dir: dir,
        state,
        runs: Arc::default(),
    }
}

/// A recorded result as the mod writes it (`fake-java` copies it to the result file).
fn recorded(problems: &[&str], fps: f64) -> String {
    serde_json::json!({
        "schema": 1, "valid": problems.is_empty(), "problems": problems, "firstRun": false,
        "world": "hengst-bench", "seed": 1, "warmupSeconds": 30, "measureSeconds": 60,
        "degreesPerSecond": 6.0, "pitch": 0.0, "frames": 6000, "durationMs": 60000.0,
        "avgFps": fps, "onePercentLowFps": 50.0, "medianFrameMs": 10.0, "p99FrameMs": 20.0,
        "maxFrameMs": 40.0, "focusShare": if problems.is_empty() { 1.0 } else { 0.5 },
        "gameVersion": GAME, "javaVersion": "21.0.5", "gc": ["G1 Young Generation"],
        "maxMemoryMb": 512, "modCount": 3, "renderer": "Test GPU"
    })
    .to_string()
}

/// Called with the number of the run (from 1).
type RunHook = Arc<dyn Fn(usize) + Send + Sync>;

/// What a test does around the runs of the app's starter.
#[derive(Clone, Default)]
struct Hooks {
    /// A run's game process was created (before the run is `Running`).
    spawned: Option<RunHook>,
    /// A run's game has ended and the starter returned.
    after: Option<RunHook>,
    /// Replaces the bench mode's time limit of every run.
    limit: Option<Duration>,
}

/// The app's starter, with `recorded.json` made to answer the run's configuration the way the
/// mod does (`firstRun` as asked) before each run.
struct Echo {
    inner: Arc<GameStarter>,
    result: String,
    hooks: Hooks,
    count: AtomicUsize,
}

impl bench::Starter for Echo {
    fn run<'a>(
        &'a self,
        p: &'a hengst_core::launch::Prepared,
        limit: Duration,
        cancel: &'a CancelFlag,
        started: &'a (dyn Fn(u32) + Send + Sync),
    ) -> bench::StartFuture<'a> {
        Box::pin(async move {
            let n = self.count.fetch_add(1, Ordering::SeqCst) + 1;
            let config = std::fs::read(p.game_dir.join("hengst-bench").join("config.json"))?;
            let config: serde_json::Value = serde_json::from_slice(&config)?;
            let mut result: serde_json::Value = serde_json::from_str(&self.result)?;
            result["firstRun"] = config["firstRun"].clone();
            std::fs::write(p.game_dir.join("recorded.json"), result.to_string())?;
            let spawned = self.hooks.spawned.clone();
            let started = move |pid: u32| {
                started(pid);
                if let Some(hook) = &spawned {
                    hook(n);
                }
            };
            let limit = self.hooks.limit.unwrap_or(limit);
            let out = self.inner.run(p, limit, cancel, &started).await;
            if let Some(hook) = &self.hooks.after {
                hook(n);
            }
            out
        })
    }
}

struct Front;

impl ForegroundProbe for Front {
    fn owner_pid(&self) -> Option<u32> {
        None
    }
}

impl Fx {
    /// Measurements run `script` in each benchmark instance with `fake-java`; `recorded.json`
    /// holds `result`.
    fn runner(&self, script: &'static str, result: String) {
        self.runner_with(script, result, Hooks::default());
    }

    /// `runner` with `hooks` around each run.
    fn runner_with(&self, script: &'static str, result: String, hooks: Hooks) {
        let calls = self.runs.clone();
        self.state.bench.set_runner(Arc::new(move |job: BenchJob| {
            calls.fetch_add(1, Ordering::SeqCst);
            let (result, hooks) = (result.clone(), hooks.clone());
            Box::pin(async move {
                let mut slots = Vec::new();
                for &profile in &job.profiles {
                    let inst =
                        bench::find_or_create(&job.paths, &job.game, job.loader, profile, 1)?;
                    let opts = LaunchOptions {
                        version: PLAIN.into(),
                        instance: Some(inst.id.clone()),
                        account: job.account.clone(),
                        java: Some(fake_java_exe()),
                        memory: Memory::Mb(512),
                        loader: None,
                        gc: GcMode::Auto,
                        priority: Priority::Normal,
                    };
                    let mut prepared = prepare(&job.paths, &opts, &job.endpoints).await?;
                    std::fs::write(prepared.game_dir.join("fake-java.txt"), script)?;
                    bench::bench_property(&mut prepared, "hengst-bench/config.json")?;
                    (job.on_setup)(SetupEvent::Instance {
                        profile,
                        id: inst.id.clone(),
                    });
                    slots.push(bench::Slot {
                        profile,
                        instance: inst.id,
                        prepared,
                    });
                }
                let starter = Echo {
                    inner: job.starter.clone(),
                    result,
                    hooks,
                    count: AtomicUsize::new(0),
                };
                bench::run_series(
                    &job.paths,
                    &slots,
                    &[Hud::Off],
                    job.runs,
                    &Front,
                    &starter,
                    &*job.on_run,
                    &job.cancel,
                )
                .await
            })
        }));
    }

    async fn start(
        &self,
        instance: &str,
        profiles: &[ProfileIdDto],
        runs: u32,
    ) -> Result<(OperationId, Seen<BenchEvent>), ErrorDto> {
        let events: Seen<BenchEvent> = Arc::default();
        let sink = events.clone();
        let op = start(
            &self.state,
            instance.into(),
            profiles.to_vec(),
            runs,
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await?;
        Ok((op, events))
    }

    /// The instance of the running game.
    async fn running(&self) -> String {
        until("Running", || {
            matches!(self.state.game.state(), GameStateDto::Running { .. })
        })
        .await;
        match self.state.game.state() {
            GameStateDto::Running { instance, .. } => instance,
            other => panic!("{other:?}"),
        }
    }

    /// A game of the instance runs (its run lock is held by the game process).
    fn alive(&self, instance: &str) -> bool {
        hengst_core::runlock::is_running(&self.state.paths, instance).unwrap()
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "no {what} within {WAIT:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn terminal(e: &BenchEvent) -> bool {
    matches!(
        e,
        BenchEvent::Finished { .. } | BenchEvent::Failed { .. } | BenchEvent::Cancelled
    )
}

/// The one terminal event, after which nothing follows.
async fn ended(events: &Seen<BenchEvent>) -> BenchEvent {
    until("a terminal bench event", || {
        events.lock().unwrap().iter().any(terminal)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let events = events.lock().unwrap();
    assert_eq!(
        events.iter().filter(|e| terminal(e)).count(),
        1,
        "{events:?}"
    );
    let last = events.last().unwrap().clone();
    assert!(terminal(&last), "{events:?}");
    last
}

#[tokio::test(flavor = "multi_thread")]
async fn bench_refuses_unsupported_pairs() {
    let fx = fixture().await;
    fx.runner("exit 0\n", recorded(&[], 100.0));
    // No bench mode for a vanilla instance: no button, and a start is refused.
    assert_eq!(
        offer(&fx.state, PLAIN.into()).await.unwrap(),
        BenchOfferDto::Unsupported
    );
    let e = fx
        .start(PLAIN, &[ProfileIdDto::Vanilla], 3)
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal, "{e:?}");
    // Covered and in the manifest: offered.
    assert!(matches!(
        offer(&fx.state, MEASURABLE.into()).await.unwrap(),
        BenchOfferDto::Available { .. }
    ));
    // Run counts outside 1 to 5, no profile, an unknown instance: refused before anything.
    for runs in [0, 6, 100] {
        let e = fx
            .start(MEASURABLE, &[ProfileIdDto::Vanilla], runs)
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput, "{runs}");
    }
    assert_eq!(
        fx.start(MEASURABLE, &[], 3).await.unwrap_err().code,
        ErrorCode::InvalidInput
    );
    assert!(fx.start("../x", &[ProfileIdDto::Vanilla], 3).await.is_err());
    assert_eq!(fx.runs.load(Ordering::SeqCst), 0);
    // A normal build ships no jar for the pair yet: covered, but not offered.
    let mut fx = fx;
    fx.state.companion = crate::companion::CompanionSource::default();
    let state = &fx.state;
    let without = Manifest::shipped().unwrap();
    if without.entry(GAME, LoaderKind::Fabric).is_none() {
        assert_eq!(
            offer(state, MEASURABLE.into()).await.unwrap(),
            BenchOfferDto::NoJar
        );
        let events: Seen<BenchEvent> = Arc::default();
        let sink = events.clone();
        assert!(start(
            state,
            MEASURABLE.into(),
            vec![ProfileIdDto::Vanilla],
            3,
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        )
        .await
        .is_err());
    }
    assert_eq!(fx.runs.load(Ordering::SeqCst), 0);
    // The refused starts made no benchmark instance.
    assert_eq!(instances::list(&state.paths).unwrap().items.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn bench_blocks_play_and_install() {
    let fx = fixture().await;
    fx.runner("wait never-there\n", recorded(&[], 100.0));
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    let bench_id = fx.running().await;
    // The measured instance itself is untouched; the runs happen in a benchmark instance.
    assert_ne!(bench_id, MEASURABLE);
    // No other game while it measures.
    let played = play_impl(&fx.state, PLAIN.into(), Arc::new(|_: PlayEvent| {})).await;
    assert_eq!(played.unwrap_err().code, ErrorCode::Busy);
    // Nothing installs into its benchmark instance.
    assert!(crate::content::claim(&fx.state, &bench_id).await.is_err());
    // No second measurement.
    assert_eq!(
        fx.start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
            .await
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    assert!(cancel(&fx.state, op));
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    until("Idle", || {
        matches!(fx.state.game.state(), GameStateDto::Idle { .. })
    })
    .await;
    // Free again.
    let held = crate::content::claim(&fx.state, &bench_id).await;
    assert!(held.is_ok());
    drop(held);
    // A cancelled measurement reports no figures.
    assert!(!events
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e, BenchEvent::Finished { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_kills_only_the_bench_process() {
    let fx = fixture().await;
    // Another process of the same program, not started by the measurement.
    let other_dir = tempfile::tempdir().unwrap();
    std::fs::write(other_dir.path().join("fake-java.txt"), "wait never-there\n").unwrap();
    let mut other = std::process::Command::new(fake_java_exe())
        .current_dir(other_dir.path())
        .spawn()
        .unwrap();
    fx.runner("wait never-there\n", recorded(&[], 100.0));
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 2)
        .await
        .unwrap();
    let bench_id = fx.running().await;
    assert!(fx.alive(&bench_id));
    assert!(cancel(&fx.state, op));
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    until("the bench game to end", || !fx.alive(&bench_id)).await;
    // Back to idle, with no exit to report (the measurement reports its runs).
    until("Idle", || {
        matches!(fx.state.game.state(), GameStateDto::Idle { .. })
    })
    .await;
    assert_eq!(
        fx.state.game.state(),
        GameStateDto::Idle { last_exit: None }
    );
    assert!(fx.state.active_instance.lock().unwrap().is_none());
    // Nothing after the cancelled run started.
    let started = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, BenchEvent::RunStarted { .. }))
        .count();
    assert_eq!(started, 1);
    // The other process runs on.
    assert!(other.try_wait().unwrap().is_none());
    other.kill().unwrap();
    let _ = other.wait();
    // A second cancel finds nothing.
    assert!(!cancel(&fx.state, op));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_from_the_start_page_ends_the_measurement() {
    let fx = fixture().await;
    fx.runner("wait never-there\n", recorded(&[], 100.0));
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 3)
        .await
        .unwrap();
    let bench_id = fx.running().await;
    assert!(crate::play::force_stop(&fx.state.game).await.unwrap());
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    until("the bench game to end", || !fx.alive(&bench_id)).await;
    until("Idle", || {
        matches!(fx.state.game.state(), GameStateDto::Idle { .. })
    })
    .await;
    let started = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, BenchEvent::RunStarted { .. }))
        .count();
    assert_eq!(started, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_measurement_reports_medians_of_counted_runs_only() {
    let fx = fixture().await;
    fx.runner("bench recorded.json\nexit 0\n", recorded(&[], 100.0));
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 2)
        .await
        .unwrap();
    let report = match ended(&events).await {
        BenchEvent::Finished { report } => report,
        other => panic!("{other:?}"),
    };
    let seen = events.lock().unwrap().clone();
    assert_eq!(
        seen[0],
        BenchEvent::Preparing { op, total_runs: 3 },
        "{seen:?}"
    );
    // The first run creates the world and never counts; then two counted runs.
    let runs: Vec<BenchRunDto> = seen
        .iter()
        .filter_map(|e| match e {
            BenchEvent::RunEnded { run, .. } => Some(run.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        runs,
        [
            BenchRunDto::FirstRun,
            BenchRunDto::Counted,
            BenchRunDto::Counted
        ]
    );
    assert_eq!(report.rows.len(), 1);
    let row = &report.rows[0];
    assert_eq!(
        (row.profile, row.counted, row.invalid),
        (ProfileIdDto::Vanilla, 2, 0)
    );
    assert_eq!(row.avg_fps, Some(100.0));
    let env = report.environment.unwrap();
    assert_eq!((env.cpu.as_str(), env.ram_mb), ("Test CPU", Some(16384)));
    assert_eq!(env.renderer, "Test GPU");
    assert!(report.text.contains("CPU: Test CPU"), "{}", report.text);
    // The game is free again, and no exit of a measuring run is shown as the last game's.
    assert_eq!(
        fx.state.game.state(),
        GameStateDto::Idle { last_exit: None }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_runs_come_with_reasons_and_no_numbers() {
    let fx = fixture().await;
    fx.runner(
        "bench recorded.json\nexit 0\n",
        recorded(&["unfocused", "playerDead"], 999.0),
    );
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    let report = match ended(&events).await {
        BenchEvent::Finished { report } => report,
        other => panic!("{other:?}"),
    };
    let last_run = events
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|e| match e {
            BenchEvent::RunEnded { run, .. } => Some(run.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        last_run,
        BenchRunDto::Invalid {
            problems: vec![BenchProblemDto::Unfocused, BenchProblemDto::PlayerDead]
        }
    );
    let row = &report.rows[0];
    // The first run brought the same problems; like on the command line it counts as invalid.
    assert_eq!((row.counted, row.invalid), (0, 2));
    assert_eq!(row.avg_fps, None);
    assert_eq!(row.one_percent_low_fps, None);
    // The figure of a run that did not count appears nowhere.
    let json = serde_json::to_string(&*events.lock().unwrap()).unwrap();
    assert!(!json.contains("999"), "{json}");
}

/// A hook that counts its calls.
fn counter() -> (Arc<AtomicUsize>, RunHook) {
    let n = Arc::new(AtomicUsize::new(0));
    let seen = n.clone();
    (
        n,
        Arc::new(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
        }),
    )
}

/// The Vanilla benchmark instance of the measured pair (the one the runs use).
fn bench_instance(fx: &Fx) -> String {
    bench::find_or_create(
        &fx.state.paths,
        GAME,
        LoaderKind::Fabric,
        ProfileId::Vanilla,
        1,
    )
    .unwrap()
    .id
}

fn count(events: &Seen<BenchEvent>, what: impl Fn(&BenchEvent) -> bool) -> usize {
    events.lock().unwrap().iter().filter(|e| what(e)).count()
}

/// The measurement has let go of everything: the game is idle without an exit to report, no
/// instance is active, no content operation runs and its benchmark instance can be claimed.
async fn freed(fx: &Fx, bench_id: &str) {
    until("Idle", || {
        matches!(fx.state.game.state(), GameStateDto::Idle { .. })
    })
    .await;
    assert_eq!(
        fx.state.game.state(),
        GameStateDto::Idle { last_exit: None }
    );
    assert!(!fx.state.game.measuring());
    assert!(fx.state.active_instance.lock().unwrap().is_none());
    until("no content operation", || !fx.state.content.is_busy()).await;
    let held = crate::content::claim(&fx.state, bench_id).await;
    assert!(held.is_ok());
}

/// Signed out between two runs: the next run does not start with the old token. The measurement
/// ends with the error a played game gets in the same case, and lets go of everything.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_out_between_runs_ends_the_measurement() {
    let fx = fixture().await;
    let (spawned, on_spawn) = counter();
    let accounts = fx.state.accounts.clone();
    fx.runner_with(
        "bench recorded.json\nexit 0\n",
        recorded(&[], 100.0),
        Hooks {
            spawned: Some(on_spawn),
            after: Some(Arc::new(move |n| {
                if n == 1 {
                    accounts.remove(PLAYER_A.uuid).unwrap();
                }
            })),
            ..Hooks::default()
        },
    );
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 2)
        .await
        .unwrap();
    let BenchEvent::Failed { error } = ended(&events).await else {
        panic!("{:?}", events.lock().unwrap());
    };
    assert_eq!(error.code, ErrorCode::AccountNotFound, "{error:?}");
    // Only the first run's game was started.
    assert_eq!(spawned.load(Ordering::SeqCst), 1);
    assert_eq!(
        count(&events, |e| matches!(e, BenchEvent::RunEnded { .. })),
        1
    );
    freed(&fx, &bench_instance(&fx)).await;
}

/// A run that does not end within the time limit is force-stopped (its own game only), counts as
/// failed, and the series goes on with the next run.
#[tokio::test(flavor = "multi_thread")]
async fn the_time_limit_force_stops_the_runs_game() {
    let fx = fixture().await;
    let (spawned, on_spawn) = counter();
    fx.runner_with(
        "wait never-there\n",
        recorded(&[], 100.0),
        Hooks {
            spawned: Some(on_spawn),
            limit: Some(Duration::from_secs(1)),
            ..Hooks::default()
        },
    );
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    let report = match ended(&events).await {
        BenchEvent::Finished { report } => report,
        other => panic!("{other:?}"),
    };
    // Both runs (the world run and one round) were started and stopped by the limit.
    assert_eq!(spawned.load(Ordering::SeqCst), 2);
    let runs: Vec<BenchRunDto> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            BenchEvent::RunEnded { run, .. } => Some(run.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 2);
    for run in &runs {
        let BenchRunDto::Failed { error } = run else {
            panic!("{runs:?}");
        };
        assert!(error.detail.contains("did not end within"), "{error:?}");
    }
    assert_eq!((report.rows[0].counted, report.rows[0].avg_fps), (0, None));
    let bench_id = bench_instance(&fx);
    assert!(!fx.alive(&bench_id));
    freed(&fx, &bench_id).await;
}

/// A cancel that arrives after a run's game has ended and before the next run: no further game
/// starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_between_two_runs_starts_no_further_run() {
    let fx = fixture().await;
    let (spawned, on_spawn) = counter();
    let op_cell: Arc<std::sync::OnceLock<OperationId>> = Arc::default();
    let (content, cell) = (fx.state.content.clone(), op_cell.clone());
    fx.runner_with(
        "bench recorded.json\nexit 0\n",
        recorded(&[], 100.0),
        Hooks {
            spawned: Some(on_spawn),
            after: Some(Arc::new(move |n| {
                if n == 1 {
                    let start = Instant::now();
                    while cell.get().is_none() {
                        assert!(start.elapsed() < WAIT, "the operation id never arrived");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    assert!(content.cancel(*cell.get().unwrap(), ContentOp::Bench));
                }
            })),
            ..Hooks::default()
        },
    );
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 2)
        .await
        .unwrap();
    op_cell.set(op).unwrap();
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    assert_eq!(spawned.load(Ordering::SeqCst), 1);
    assert_eq!(
        count(&events, |e| matches!(e, BenchEvent::RunStarted { .. })),
        1
    );
    freed(&fx, &bench_instance(&fx)).await;
}

/// A cancel that arrives while a run's game is being created: that game is force-stopped and
/// nothing is left running.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_during_the_spawn_leaves_no_game_running() {
    let fx = fixture().await;
    let (spawned, on_spawn) = counter();
    let op_cell: Arc<std::sync::OnceLock<OperationId>> = Arc::default();
    let (content, cell) = (fx.state.content.clone(), op_cell.clone());
    fx.runner_with(
        "wait never-there\n",
        recorded(&[], 100.0),
        Hooks {
            spawned: Some(Arc::new(move |n| {
                on_spawn(n);
                let start = Instant::now();
                while cell.get().is_none() {
                    assert!(start.elapsed() < WAIT, "the operation id never arrived");
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(content.cancel(*cell.get().unwrap(), ContentOp::Bench));
            })),
            ..Hooks::default()
        },
    );
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 2)
        .await
        .unwrap();
    op_cell.set(op).unwrap();
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    assert_eq!(spawned.load(Ordering::SeqCst), 1);
    let bench_id = bench_instance(&fx);
    until("the bench game to end", || !fx.alive(&bench_id)).await;
    freed(&fx, &bench_id).await;
}

/// A measurement that fails for another reason than a cancel ends with its error and lets go of
/// its instances and the game; a new one can start.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_measurement_frees_its_instances_and_the_game() {
    let fx = fixture().await;
    let entered = Arc::new(AtomicUsize::new(0));
    let calls = entered.clone();
    fx.state.bench.set_runner(Arc::new(move |_job: BenchJob| {
        calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            Err(Error::Io(std::io::Error::other("the test runner failed")))
        })
    }));
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    // While it runs, the game is held.
    assert!(fx.state.game.measuring());
    let BenchEvent::Failed { error } = ended(&events).await else {
        panic!("{:?}", events.lock().unwrap());
    };
    assert_ne!(error.code, ErrorCode::Busy);
    let bench_id = bench_instance(&fx);
    freed(&fx, &bench_id).await;
    // Free for the next one.
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    assert!(matches!(ended(&events).await, BenchEvent::Failed { .. }));
    assert_eq!(entered.load(Ordering::SeqCst), 2);
}

/// `bench_cancel` cancels measurements only: the id of another content operation (or an unknown
/// one) answers `false` and cancels nothing.
#[tokio::test(flavor = "multi_thread")]
async fn bench_cancel_ignores_other_operations() {
    let fx = fixture().await;
    let (mods, mods_flag, _mods_guard) = fx.state.content.register(ContentOp::Mods).unwrap();
    assert!(!cancel(&fx.state, mods));
    assert!(!mods_flag.is_cancelled());
    assert!(!cancel(&fx.state, OperationId(999)));
    // With a measurement running, too: it goes on.
    fx.runner("wait never-there\n", recorded(&[], 100.0));
    let (op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 1)
        .await
        .unwrap();
    let bench_id = fx.running().await;
    assert!(!cancel(&fx.state, mods));
    assert!(!mods_flag.is_cancelled());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(fx.alive(&bench_id));
    assert_eq!(count(&events, terminal), 0);
    assert!(cancel(&fx.state, op));
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    assert!(!mods_flag.is_cancelled());
}

/// Only the profiles the offer names can be measured.
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_the_offer_does_not_name_is_refused() {
    let fx = fixture().await;
    fx.runner("exit 0\n", recorded(&[], 100.0));
    // The mock's versions do not reach the catalog's ranges: Vanilla only.
    assert_eq!(
        offer(&fx.state, MEASURABLE.into()).await.unwrap(),
        BenchOfferDto::Available {
            profiles: vec![ProfileIdDto::Vanilla]
        }
    );
    for profiles in [
        vec![ProfileIdDto::Balanced],
        vec![ProfileIdDto::Vanilla, ProfileIdDto::MaxFps],
    ] {
        let e = fx.start(MEASURABLE, &profiles, 1).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput, "{profiles:?}");
    }
    assert_eq!(fx.runs.load(Ordering::SeqCst), 0);
    // Refused before any benchmark instance was made.
    assert_eq!(instances::list(&fx.state.paths).unwrap().items.len(), 2);
}

/// Quitting the app (or closing the window without a tray icon) cancels every content operation
/// and waits for them (`tray::exit_app`, `startup`): a measurement whose run's game is running
/// force-stops that game before it lets go, so the app never exits with it running unwatched.
#[tokio::test(flavor = "multi_thread")]
async fn an_exit_during_a_run_stops_its_game_first() {
    let fx = fixture().await;
    fx.runner("wait never-there\n", recorded(&[], 100.0));
    let (_op, events) = fx
        .start(MEASURABLE, &[ProfileIdDto::Vanilla], 3)
        .await
        .unwrap();
    let bench_id = fx.running().await;
    fx.state.content.cancel_all();
    // The exit waits for the measurement (and only then quits).
    assert_eq!(
        crate::tray::exit_step(false, fx.state.content.is_busy()),
        crate::tray::ExitStep::WaitForContent
    );
    assert!(
        fx.state
            .content
            .settled(crate::tray::CONTENT_SHUTDOWN_WAIT)
            .await
    );
    // Once it let go, its game is gone.
    assert!(!fx.alive(&bench_id));
    assert_eq!(ended(&events).await, BenchEvent::Cancelled);
    assert_eq!(
        count(&events, |e| matches!(e, BenchEvent::RunStarted { .. })),
        1
    );
}
