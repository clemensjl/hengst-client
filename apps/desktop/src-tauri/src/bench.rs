//! Measuring from the app (`hengst bench` behind a button): which instances can be measured, a
//! measurement as one operation with its progress, and cancelling it. A thin layer over
//! `hengst_core::perf::bench`, which the command line uses the same way (`prepare_slot`,
//! `run_series`, `Series::summary_text`).
//!
//! Security notes (the web view is untrusted input; this starts game processes):
//! - The commands take an instance id (through the core's lookup), `ProfileIdDto` values (an enum,
//!   at most three, each one the offer names) and a run count from 1 to `MAX_RUNS`. Game version
//!   and loader come from the instance; everything else is fixed: no HUD, the bench mode's
//!   defaults, automatic memory and GC, no Java choice. No path, URL, jar or hash comes from the
//!   web view: the companion jar is the one the built-in manifest names (`CompanionSource`), and
//!   only for the three pairs the bench mode covers (`check_supported`).
//! - Files change only in benchmark instances (`find_or_create`, the core refuses any instance
//!   without the marker), never in the instance the button was pressed for.
//! - One measurement at a time, and it holds the app's one game for all its runs
//!   (`play::begin_measuring`): `play` answers `busy` meanwhile, and a measurement does not start
//!   while a game is prepared or runs. Its benchmark instances are claimed like a content
//!   operation, so nothing installs into them and they cannot be played or deleted meanwhile.
//! - Each run starts through `spawn_game` like a played game (run lock, job object) and is the
//!   app's `Running` game (`play::GameStarter`). The time limit and a cancel end only that run's
//!   game (`force_stop` of its own job); a stop from the start page or the tray ends the
//!   measurement.
//! - Before each run's spawn the account the measurement took must still be signed in, as for a
//!   played game (`GameStarter`); after a sign-out no further run starts and the measurement
//!   ends with that error.
//! - Cancelling sets the operation's flag; the task is never aborted. A reload or a quit cancels
//!   it like every content operation (`ContentService::cancel_all`) and the quit waits for its
//!   end. Closing the window while a run's game runs hides the window into the tray and the
//!   measurement goes on; without a tray icon the close cancels it and waits for its end
//!   (`tray::close_without_tray`), so the run's game is force-stopped before the app exits.
//!   Between runs a close cancels it and waits likewise.
//! - Only numbers of counted runs reach the web view, as medians with their run counts; a run
//!   that does not count is reported by its reasons, a failed one by its error (`error_dto`).

use crate::accounts::{internal, OpOut};
use crate::companion::CompanionSource;
use crate::content::{blocking, busy, invalid, load_instance, ContentOp, ContentService};
use crate::dto::accounts::OperationId;
use crate::dto::bench::{BenchEvent, BenchOfferDto, BenchProblemDto, BenchReportDto, BenchRunDto};
use crate::dto::error::ErrorDto;
use crate::dto::play::GameStateDto;
use crate::dto::profiles::ProfileIdDto;
use crate::error::error_dto;
use crate::events::{AppEvent, DataScope, EventSink};
use crate::play::{begin_measuring, GameStarter};
use crate::state::{AppState, Trasher};
use hengst_core::args::Account;
use hengst_core::instances::Instance;
use hengst_core::launch::Endpoints;
use hengst_core::loaders::LoaderKind;
use hengst_core::manifest::VersionManifest;
use hengst_core::paths::Paths;
use hengst_core::perf::bench::{self, Hud, SeriesEvent, SetupEvent};
use hengst_core::perf::profiles::{Catalog, ProfileId};
use hengst_core::process::CancelFlag;
use hengst_core::Error;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// The most rounds one measurement may ask for.
pub const MAX_RUNS: u32 = 5;

/// Everything one measurement needs, taken from `AppState` before its task runs.
pub struct BenchJob {
    pub paths: Paths,
    pub game: String,
    pub loader: LoaderKind,
    pub profiles: Vec<ProfileId>,
    pub runs: u32,
    pub account: Account,
    pub catalog: Arc<Catalog>,
    pub versions: VersionManifest,
    pub content: Arc<ContentService>,
    pub companion: CompanionSource,
    pub endpoints: Endpoints,
    pub trasher: Trasher,
    pub starter: Arc<GameStarter>,
    pub on_setup: Arc<dyn Fn(SetupEvent) + Send + Sync>,
    pub on_run: Arc<dyn Fn(SeriesEvent) + Send + Sync>,
    pub cancel: CancelFlag,
}

pub type SeriesFuture = Pin<Box<dyn Future<Output = hengst_core::Result<bench::Series>> + Send>>;
/// Runs a measurement. The real one prepares every profile's benchmark instance and runs the
/// series (`core_runner`); tests replace it to run `fake-java` without the preparation.
pub type SeriesRunner = Arc<dyn Fn(BenchJob) -> SeriesFuture + Send + Sync>;

/// The runner of the measurements (replaceable in tests).
pub struct BenchService {
    runner: Mutex<SeriesRunner>,
}

impl Default for BenchService {
    fn default() -> Self {
        BenchService {
            runner: Mutex::new(core_runner()),
        }
    }
}

impl BenchService {
    pub fn set_runner(&self, runner: SeriesRunner) {
        *self.runner.lock().unwrap_or_else(|p| p.into_inner()) = runner;
    }

    fn runner(&self) -> SeriesRunner {
        self.runner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

/// The core's preparation (`prepare_slot` per profile, with the shipped companion jar) and
/// `run_series` with the app's `GameStarter`.
pub fn core_runner() -> SeriesRunner {
    Arc::new(|job: BenchJob| {
        Box::pin(async move {
            let trasher = job.trasher.clone();
            let trash_for = move |_: &str| -> hengst_core::Result<bench::Trash> {
                let trasher = trasher.clone();
                Ok(Box::new(move |p: &std::path::Path| trasher(p)))
            };
            let manifest = job.companion.manifest()?;
            #[cfg(any(test, feature = "e2e"))]
            let shipped = match &job.companion.test {
                Some((m, prefix)) => bench::ShippedJar::from_prefix(m, &trash_for, prefix),
                None => bench::ShippedJar::new(manifest, &trash_for),
            };
            #[cfg(not(any(test, feature = "e2e")))]
            let shipped = bench::ShippedJar::new(manifest, &trash_for);
            let client = hengst_core::download::http_client();
            let (modrinth, curseforge, permits) = job.content.clients().await;
            let setup = bench::Setup {
                game: &job.game,
                loader: job.loader,
                catalog: &job.catalog,
                versions: &job.versions,
                modrinth,
                curseforge,
                client: &client,
                jar: bench::JarSource::Shipped(shipped),
                account: job.account.clone(),
                gc: hengst_core::perf::jvm::GcMode::Auto,
                endpoints: &job.endpoints,
                runner: Arc::new(hengst_core::process::JobRunner::new(job.cancel.clone())),
                progress: Arc::new(|_| {}),
            };
            let mut slots = Vec::new();
            for &profile in &job.profiles {
                slots.push(
                    bench::prepare_slot(&job.paths, &setup, profile, &*job.on_setup, &job.cancel)
                        .await?,
                );
            }
            // The platform permits are for the downloads only, not for the runs.
            drop(permits);
            bench::run_series(
                &job.paths,
                &slots,
                &[Hud::Off],
                job.runs,
                &hengst_core::perf::foreground::SystemProbe,
                &*job.starter,
                &*job.on_run,
                &job.cancel,
            )
            .await
        })
    })
}

/// The pair of an instance, if the bench mode covers it.
fn pair(inst: &Instance) -> Option<(String, LoaderKind)> {
    let loader = inst.config.loader.as_ref()?.kind;
    bench::check_supported(&inst.config.game, loader).ok()?;
    Some((inst.config.game.clone(), loader))
}

async fn offer_for(state: &AppState, inst: &Instance) -> Result<BenchOfferDto, ErrorDto> {
    let Some((game, loader)) = pair(inst) else {
        return Ok(BenchOfferDto::Unsupported);
    };
    let shipped = state.companion.manifest().map_err(|e| error_dto(&e))?;
    if shipped.entry(&game, loader).is_none() {
        return Ok(BenchOfferDto::NoJar);
    }
    let catalog = crate::profiles::catalog(state)?;
    let versions = crate::commands::instances::manifest(state).await?;
    let profiles = if catalog.range_for(&versions, &game, loader).is_some() {
        vec![
            ProfileIdDto::Vanilla,
            ProfileIdDto::Balanced,
            ProfileIdDto::MaxFps,
        ]
    } else {
        vec![ProfileIdDto::Vanilla]
    };
    Ok(BenchOfferDto::Available { profiles })
}

/// Whether the instance can be measured in this build, and with which profiles.
pub async fn offer(state: &AppState, instance: String) -> Result<BenchOfferDto, ErrorDto> {
    let inst = load_instance(state, &instance).await?;
    offer_for(state, &inst).await
}

/// This machine for the conditions line. Tests never read the registry.
#[cfg(not(test))]
fn machine() -> (String, Option<u64>) {
    (
        bench::system_cpu(),
        hengst_core::perf::memory::installed_memory_mb().map(u64::from),
    )
}

#[cfg(test)]
fn machine() -> (String, Option<u64>) {
    ("Test CPU".to_string(), Some(16384))
}

fn run_event(e: SeriesEvent) -> BenchEvent {
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    match e {
        SeriesEvent::RunStarted {
            index,
            total,
            profile,
            first,
            ..
        } => BenchEvent::RunStarted {
            index: n(index),
            total: n(total),
            profile: profile.into(),
            first,
        },
        SeriesEvent::RunEnded {
            index,
            total,
            profile,
            outcome,
            ..
        } => BenchEvent::RunEnded {
            index: n(index),
            total: n(total),
            profile: profile.into(),
            run: match outcome {
                Ok(r) if r.counted() => BenchRunDto::Counted,
                // Accepted but not counted: the run that created the world.
                Ok(r) if r.accepted() => BenchRunDto::FirstRun,
                Ok(r) => BenchRunDto::Invalid {
                    problems: r
                        .problems
                        .iter()
                        .chain(&r.local_problems)
                        .filter_map(|p| BenchProblemDto::of(p))
                        .collect(),
                },
                Err(e) => BenchRunDto::Failed {
                    error: error_dto(&e),
                },
            },
        },
    }
}

/// Sends `Failed` if the task ends without its terminal event (a panic).
struct EndGuard {
    out: OpOut<BenchEvent>,
}

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.out.end(BenchEvent::Failed {
            error: internal("the measurement ended without a result"),
        });
    }
}

/// Starts a measurement of the instance's game version and loader and returns its id at once;
/// the progress arrives on `sink`, `Preparing` first. Refused (`busy`) while a game is prepared
/// or runs, while another measurement runs, or while a content operation holds one of its
/// benchmark instances.
pub async fn start(
    state: &AppState,
    instance: String,
    profiles: Vec<ProfileIdDto>,
    runs: u32,
    sink: EventSink<BenchEvent>,
) -> Result<OperationId, ErrorDto> {
    if !(1..=MAX_RUNS).contains(&runs) {
        return Err(invalid("runs"));
    }
    if profiles.is_empty() || profiles.len() > 3 {
        return Err(invalid("profiles"));
    }
    let inst = load_instance(state, &instance).await?;
    let offered = match offer_for(state, &inst).await? {
        BenchOfferDto::Available { profiles } => profiles,
        BenchOfferDto::Unsupported | BenchOfferDto::NoJar => {
            return Err(error_dto(&Error::BenchUnsupported {
                game: inst.config.game.clone(),
                loader: inst
                    .config
                    .loader
                    .as_ref()
                    .map_or("vanilla".to_string(), |l| l.kind.to_string()),
            }))
        }
    };
    if profiles.iter().any(|p| !offered.contains(p)) {
        return Err(invalid("profiles"));
    }
    let mut wanted: Vec<ProfileId> = Vec::new();
    for p in profiles {
        if !wanted.contains(&p.into()) {
            wanted.push(p.into());
        }
    }
    let (game, loader) = pair(&inst).expect("the offer covers the pair");
    let catalog = crate::profiles::catalog(state)?;
    let versions = crate::commands::instances::manifest(state).await?;
    // The account as a start of the game takes it (it may renew over the network), before
    // anything is held.
    let (account, marked) = state.accounts.play_account(&state.settings.get()).await;
    if marked {
        state.events.emit(AppEvent::DataChanged {
            scope: DataScope::Accounts,
        });
    }
    let (account, chosen) = account.map_err(|e| error_dto(&e))?;

    let instances_held = state.instance_lock.lock().await;
    if !matches!(state.game.state(), GameStateDto::Idle { .. }) {
        return Err(crate::content::busy());
    }
    let (paths, g, profile_list) = (state.paths.clone(), game.clone(), wanted.clone());
    let ids = blocking(move || {
        profile_list
            .iter()
            .map(|&p| {
                bench::find_or_create(&paths, &g, loader, p, hengst_core::auth::unix_now())
                    .map(|i| i.id)
            })
            .collect::<hengst_core::Result<Vec<String>>>()
    })
    .await?
    .map_err(|e| error_dto(&e))?;
    state.events.emit(AppEvent::DataChanged {
        scope: DataScope::Instances,
    });
    let mut claims = Vec::new();
    for id in &ids {
        claims.push(state.content.try_claim(id).ok_or_else(busy)?);
    }
    let (op, cancel, op_guard) = state.content.register(ContentOp::Bench).ok_or_else(busy)?;
    let hold = begin_measuring(&state.game, &ids[0])?;
    drop(instances_held);

    let (out, _forwarder) = OpOut::<BenchEvent>::new(sink);
    let total = wanted.len() * (1 + runs as usize);
    out.progress(BenchEvent::Preparing {
        op,
        total_runs: u32::try_from(total).unwrap_or(u32::MAX),
    });
    let on_setup: Arc<dyn Fn(SetupEvent) + Send + Sync> = {
        let out = out.clone();
        Arc::new(move |e| {
            if let SetupEvent::Instance { profile, .. } = e {
                out.progress(BenchEvent::Setup {
                    profile: profile.into(),
                });
            }
        })
    };
    let on_run: Arc<dyn Fn(SeriesEvent) + Send + Sync> = {
        let out = out.clone();
        Arc::new(move |e| {
            out.progress(run_event(e));
        })
    };
    let starter = Arc::new(GameStarter {
        game: state.game.clone(),
        account: chosen.map(|c| (state.accounts.clone(), c)),
        refused: Mutex::default(),
    });
    let job = BenchJob {
        paths: state.paths.clone(),
        game,
        loader,
        profiles: wanted,
        runs,
        account,
        catalog,
        versions,
        content: state.content.clone(),
        companion: state.companion.clone(),
        endpoints: state.endpoints.clone(),
        trasher: state.trasher.clone(),
        starter: starter.clone(),
        on_setup,
        on_run,
        cancel: cancel.clone(),
    };
    let runner = state.bench.runner();
    tokio::spawn(async move {
        let _held = (claims, op_guard, hold);
        let _guard = EndGuard { out: out.clone() };
        let result = runner(job).await;
        let event = match (result, starter.take_refused()) {
            // A run was refused (a sign-out): the error a played game gets.
            (_, Some(error)) => BenchEvent::Failed { error },
            (Ok(series), None) => {
                let (cpu, ram) = machine();
                BenchEvent::Finished {
                    report: BenchReportDto::of(&series, &cpu, ram),
                }
            }
            // Whatever a cancelled step failed with (a stopped download, a killed game).
            (Err(_), None) if cancel.is_cancelled() => BenchEvent::Cancelled,
            (Err(e), None) => BenchEvent::Failed {
                error: error_dto(&e),
            },
        };
        out.end(event);
    });
    Ok(op)
}

/// Asks a running measurement to stop: the game of its current run is ended, nothing further
/// runs, and its channel gets `Cancelled`. `false` for an unknown or ended one.
pub fn cancel(state: &AppState, op: OperationId) -> bool {
    state.content.cancel(op, ContentOp::Bench)
}

#[cfg(test)]
#[path = "bench_tests.rs"]
mod tests;
