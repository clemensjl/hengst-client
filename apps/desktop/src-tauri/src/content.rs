//! Mods of an instance for the web view: search, versions, install plans and installs, the
//! installed list, switching and removing, update checks and updates. A thin layer over
//! `hengst_core::content`; every network call and every file change happens in the core.
//!
//! Security notes (the web view is untrusted input):
//! - Every value from the web view is checked here before any file or network call: queries
//!   (`check_query`: text length, page size, offset, category grammar), project and version ids
//!   (`check_id`), file names (`safe_file_name`, and only names of the instance's current list),
//!   counts of names per call. Instance ids go through the core's instance lookup
//!   (`instances::load` / `instance_dir`). The web view never sends a URL, a hash or a path.
//! - Versions, plans and update candidates are only taken from what this backend handed out
//!   before: a version only from a `versions` answer for the same instance, a plan only by its
//!   random id (128 bits, once, for 15 minutes, this app run only), an update only from the last
//!   `updates_check` of that instance. The file's address and hashes never pass through the web
//!   view.
//! - One content operation per instance at a time (`Claim`), taken under
//!   `AppState::instance_lock`: never while the app prepares or runs that instance's game (its own
//!   code, `instanceRunning`), and `play` and `instance_delete` refuse (`busy`) while one runs.
//!   The core checks the run lock of a game from another session itself.
//! - Cancelling sets the operation's `CancelFlag`; the task is never aborted. The core stops at
//!   its next download step and leaves `mods/` and the book as they were; once the verified files
//!   are being moved, the cancel is no longer looked at, so `mods/` is never left half written.
//!   A closed window or a quit cancels every content operation and waits for them to end
//!   (`tray::exit_step`, `tray::close_with_content`); until a new page loads or the app turns
//!   out to stay open (`reopen`), no new operation, claim or pack preview is accepted (`busy`).
//! - At most `MAX_IN_FLIGHT` requests per platform run at a time (search, categories, versions,
//!   plans, update checks), however many the web view sends.
//! - The CurseForge key stays inside the core's `CurseForge` client: no DTO, event or error
//!   carries it, and `ContentService` has no `Debug` output of its fields.
//! - Errors go through `error_dto` (user paths cut, queries and tokens removed).

use crate::accounts::{internal, OpOut};
use crate::dto::accounts::OperationId;
use crate::dto::content::{
    CategoryDto, ContentEvent, ContentQueryDto, ContentVersionDto, InstallPlanDto,
    InstalledItemDto, OriginDto, PlannedFileDto, ProjectHitDto, ProviderDto, RemoveResultDto,
    SearchPageDto, SearchResultDto, UpdateCandidateDto, UpdateResultDto,
};
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::error::{error_dto, instance_id_error};
use crate::events::{AppEvent, DataScope, EventHub, EventSink};
use crate::play::notice_params;
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::content::book::{self, InstalledItem, Origin};
use hengst_core::content::curseforge::CurseForge;
use hengst_core::content::install::{self as core_install, InstallPlan};
use hengst_core::content::modrinth::Modrinth;
use hengst_core::content::update::{self as core_update, UpdateCandidate};
use hengst_core::content::{
    safe_file_name, ContentEndpoints, ContentProvider, ContentVersion, Provider, SearchPage,
    SearchQuery, MAX_PAGE,
};
use hengst_core::download::http_client;
use hengst_core::instances::{self, Instance};
use hengst_core::loaders::LoaderKind;
use hengst_core::process::CancelFlag;
use hengst_core::progress::{Progress, ProgressSink, Transfer};
use hengst_core::secret::Secret;
use hengst_core::Error;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The longest search text accepted.
const MAX_TEXT: usize = 200;
/// The furthest offset a search may ask for (CurseForge answers up to 10,000 deep).
const MAX_OFFSET: u32 = 10_000;
/// The most file names one call may name.
pub const MAX_NAMES: usize = 1000;
/// How long a plan stays valid, and how many are kept.
const PLAN_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_PLANS: usize = 32;
/// Bounds of the memory of issued versions and seen project titles.
const MAX_REMEMBERED: usize = 4096;

/// What kind of operation an id names, so each cancel command reaches only its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentOp {
    /// Install or updates in the mods folder of an instance.
    Mods,
    /// A `.mrpack` import into a new instance.
    Pack,
    /// A measurement (`bench.rs`) in its benchmark instances.
    Bench,
    /// Backing up or restoring an instance (`commands/backups.rs`).
    Backup,
    /// An import from another launcher into a new instance (`commands/import.rs`).
    Import,
}

/// A `.mrpack` the user picked in the dialog, kept for `pack_install`. The path never leaves
/// Rust; `sha256` is the file's hash when the preview was read.
#[derive(Clone)]
pub struct PackPick {
    pub file: std::path::PathBuf,
    pub preview: hengst_core::content::mrpack::PackPreview,
    pub sha256: [u8; 32],
}

/// How long a preview stays valid, and how many are kept.
const PREVIEW_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_PREVIEWS: usize = 8;

struct Op {
    kind: ContentOp,
    cancel: CancelFlag,
}

struct Issued {
    version: ContentVersion,
    title: String,
}

#[derive(Default)]
struct Inner {
    /// (instance, provider, version id) -> what `versions` answered for that instance.
    versions: HashMap<(String, Provider, String), Issued>,
    /// (provider, project id) -> title, from search hits.
    titles: HashMap<(Provider, String), String>,
    plans: HashMap<String, (InstallPlan, Instant)>,
    /// Plan ids whose install ended successfully in this run (`profile_record` asks).
    installed_plans: HashSet<String>,
    /// profile plan id -> what `profile_plan` resolved (`profiles.rs`).
    profile_plans: HashMap<String, (crate::profiles::ProfilePlanEntry, Instant)>,
    /// preview id -> the picked pack.
    previews: HashMap<String, (PackPick, Instant)>,
    /// instance -> the candidates of its last `updates_check`.
    updates: HashMap<String, Vec<UpdateCandidate>>,
    /// Instances with a content operation running.
    claimed: HashSet<String>,
    ops: HashMap<u64, Op>,
    last_op: u64,
    /// The window closes or the app quits (`cancel_all`) until `reopen`.
    closing: bool,
}

/// The platform clients and the session state of the content commands. Clones of the `Arc` share
/// everything.
pub struct ContentService {
    modrinth: Modrinth,
    curseforge: CurseForge,
    /// Bound the requests in flight per platform (search, categories, versions, plans, update
    /// checks), whatever the web view sends.
    modrinth_gate: tokio::sync::Semaphore,
    curseforge_gate: tokio::sync::Semaphore,
    inner: Mutex<Inner>,
}

/// Requests to one platform at the same time.
const MAX_IN_FLIGHT: usize = 4;

impl std::fmt::Debug for ContentService {
    /// Names nothing inside: the CurseForge client holds the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentService").finish_non_exhaustive()
    }
}

/// One content operation on an instance; dropping it frees the instance.
pub struct Claim {
    service: Arc<ContentService>,
    instance: String,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.service.lock().claimed.remove(&self.instance);
    }
}

/// A registered operation; dropping it removes it from the table (cancel then answers `false`).
pub struct OpGuard {
    service: Arc<ContentService>,
    id: u64,
}

impl Drop for OpGuard {
    fn drop(&mut self) {
        self.service.lock().ops.remove(&self.id);
    }
}

impl ContentService {
    /// `key` is the CurseForge key of this build (`curseforge_key`); without it CurseForge is
    /// unavailable.
    pub fn new(endpoints: ContentEndpoints, key: Option<Secret>) -> ContentService {
        ContentService {
            modrinth: Modrinth::new(http_client(), endpoints.modrinth),
            curseforge: CurseForge::new(endpoints.curseforge, key),
            modrinth_gate: tokio::sync::Semaphore::new(MAX_IN_FLIGHT),
            curseforge_gate: tokio::sync::Semaphore::new(MAX_IN_FLIGHT),
            inner: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A content operation runs on this instance.
    pub fn busy_on(&self, instance: &str) -> bool {
        self.lock().claimed.contains(instance)
    }

    /// Any content operation runs.
    pub fn is_busy(&self) -> bool {
        let inner = self.lock();
        !inner.claimed.is_empty() || !inner.ops.is_empty()
    }

    /// `None` while another operation holds the instance.
    pub fn try_claim(self: &Arc<Self>, instance: &str) -> Option<Claim> {
        let mut inner = self.lock();
        if inner.closing {
            return None;
        }
        inner.claimed.insert(instance.to_string()).then(|| Claim {
            service: self.clone(),
            instance: instance.to_string(),
        })
    }

    /// `None` while the app closes (`cancel_all`): no new operation may start then.
    pub fn register(
        self: &Arc<Self>,
        kind: ContentOp,
    ) -> Option<(OperationId, CancelFlag, OpGuard)> {
        let cancel = CancelFlag::new();
        let mut inner = self.lock();
        if inner.closing {
            return None;
        }
        inner.last_op += 1;
        let id = inner.last_op;
        inner.ops.insert(
            id,
            Op {
                kind,
                cancel: cancel.clone(),
            },
        );
        Some((
            OperationId(id),
            cancel,
            OpGuard {
                service: self.clone(),
                id,
            },
        ))
    }

    /// Asks a running operation of `kind` to stop. `false` for an unknown or ended one. An
    /// operation that is already moving its verified files finishes.
    pub fn cancel(&self, op: OperationId, kind: ContentOp) -> bool {
        match self.lock().ops.get(&op.0) {
            Some(o) if o.kind == kind => {
                o.cancel.cancel();
                true
            }
            _ => false,
        }
    }

    /// The window closes or the app quits: every operation is asked to stop.
    /// From now on nothing new starts (`try_claim`, `register`, `store_preview` refuse) until
    /// `reopen`: the app waits for the running operations to end before it closes.
    pub fn cancel_all(&self) {
        let mut inner = self.lock();
        inner.closing = true;
        for op in inner.ops.values() {
            op.cancel.cancel();
        }
    }

    /// A new page loaded, or the close turned out not to end the app: operations may start again.
    pub fn reopen(&self) {
        self.lock().closing = false;
    }

    /// One of the at most `MAX_IN_FLIGHT` requests to `provider` at a time.
    async fn permit(&self, provider: Provider) -> tokio::sync::SemaphorePermit<'_> {
        let gate = match provider {
            Provider::CurseForge => &self.curseforge_gate,
            _ => &self.modrinth_gate,
        };
        // The semaphores are never closed.
        gate.acquire().await.expect("semaphore closed")
    }

    /// Waits until no operation runs, at most `limit`; `true` when none runs any more.
    pub async fn settled(&self, limit: Duration) -> bool {
        let start = Instant::now();
        while self.is_busy() {
            if start.elapsed() >= limit {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        true
    }

    /// Keeps a picked pack under a new random id and returns the id. Expired previews go, and
    /// at most `MAX_PREVIEWS` are kept (the oldest goes first).
    /// `None` while the app closes (`cancel_all`).
    pub fn store_preview(&self, pick: PackPick) -> Option<String> {
        let id = random_id();
        let mut inner = self.lock();
        if inner.closing {
            return None;
        }
        let now = Instant::now();
        inner
            .previews
            .retain(|_, (_, at)| now.duration_since(*at) < PREVIEW_TTL);
        while inner.previews.len() >= MAX_PREVIEWS {
            let oldest = inner
                .previews
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => inner.previews.remove(&k),
                None => break,
            };
        }
        inner.previews.insert(id.clone(), (pick, now));
        Some(id)
    }

    /// The pack behind a preview id of this session, if not expired. Not taken.
    pub fn peek_preview(&self, id: &str) -> Option<PackPick> {
        match self.lock().previews.get(id) {
            Some((pick, at)) if at.elapsed() < PREVIEW_TTL => Some(pick.clone()),
            _ => None,
        }
    }

    /// Takes the preview out: an id works once. `None` when it is gone or expired.
    pub fn take_preview(&self, id: &str) -> Option<PackPick> {
        self.lock()
            .previews
            .remove(id)
            .filter(|(_, at)| at.elapsed() < PREVIEW_TTL)
            .map(|(pick, _)| pick)
    }

    fn remember_titles(&self, page: &SearchPage) {
        let mut inner = self.lock();
        if inner.titles.len() + page.hits.len() > MAX_REMEMBERED {
            inner.titles.clear();
        }
        for h in &page.hits {
            inner
                .titles
                .insert((h.provider, h.id.clone()), h.title.clone());
        }
    }
}

/// 128 random bits as 32 hex digits: the id of a plan or a preview.
pub fn random_id() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Never seen on Windows; still unpredictable to the web view, which only sees ids.
        use std::hash::{BuildHasher, Hasher};
        for chunk in bytes.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(Instant::now().elapsed().as_nanos());
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn invalid(field: &str) -> ErrorDto {
    ErrorDto {
        code: ErrorCode::InvalidInput,
        params: BTreeMap::from([("field".to_string(), field.to_string())]),
        action: None,
        detail: format!("invalid value for {field}"),
    }
}

pub(crate) fn busy() -> ErrorDto {
    ErrorDto {
        code: ErrorCode::Busy,
        params: BTreeMap::new(),
        action: None,
        detail: "another content operation runs on this instance".to_string(),
    }
}

/// A project or version id from the web view: ASCII letters, digits, `-`, `_`, 1 to 64.
fn check_id(id: &str, field: &str) -> Result<(), ErrorDto> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if ok {
        Ok(())
    } else {
        Err(invalid(field))
    }
}

/// Limits on a search before anything is asked.
fn check_query(q: &ContentQueryDto) -> Result<(), ErrorDto> {
    if q.text.chars().count() > MAX_TEXT || q.text.chars().any(char::is_control) {
        return Err(invalid("text"));
    }
    if !(1..=MAX_PAGE).contains(&q.limit) {
        return Err(invalid("limit"));
    }
    if q.offset > MAX_OFFSET {
        return Err(invalid("offset"));
    }
    if let Some(c) = &q.category {
        check_id(c, "category")?;
    }
    Ok(())
}

/// The platforms one can search and install from; `pack` and `companion` are none.
fn platform(p: ProviderDto) -> Result<Provider, ErrorDto> {
    match p {
        ProviderDto::Modrinth => Ok(Provider::Modrinth),
        ProviderDto::CurseForge => Ok(Provider::CurseForge),
        ProviderDto::Pack | ProviderDto::Companion => Err(invalid("provider")),
    }
}

/// A file name from the web view, before it is compared with the instance's list.
fn check_name(name: &str) -> Result<(), ErrorDto> {
    safe_file_name(name)
        .map(|_| ())
        .map_err(|_| invalid("file"))
}

fn check_names(names: &[String]) -> Result<(), ErrorDto> {
    if names.len() > MAX_NAMES {
        return Err(invalid("files"));
    }
    names.iter().try_for_each(|n| check_name(n))
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ErrorDto> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| internal("a background task failed"))
}

/// The instance behind an id from the web view, through the core's lookup (id grammar, no link).
pub(crate) async fn load_instance(state: &AppState, id: &str) -> Result<Instance, ErrorDto> {
    let (paths, wanted) = (state.paths.clone(), id.to_string());
    blocking(move || instances::load(&paths, &wanted))
        .await?
        .map_err(|e| instance_id_error(&e, id))
}

fn loader_of(i: &Instance) -> Result<LoaderKind, ErrorDto> {
    i.config
        .loader
        .as_ref()
        .map(|l| l.kind)
        .ok_or_else(|| error_dto(&Error::ContentNeedsLoader))
}

/// Takes the instance for one operation, under the instance lock that `play` and
/// `instance_delete` take too.
pub(crate) async fn claim(state: &AppState, id: &str) -> Result<Claim, ErrorDto> {
    let _instances = state.instance_lock.lock().await;
    // The app prepares or runs this instance's game: refused with its own code.
    let active = state
        .active_instance
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    if active.as_deref() == Some(id) {
        return Err(error_dto(&Error::InstanceRunning { id: id.to_string() }));
    }
    state.content.try_claim(id).ok_or_else(busy)
}

fn changed(events: &EventHub) {
    events.emit(AppEvent::DataChanged {
        scope: DataScope::Content,
    });
}

fn hit_dto(h: hengst_core::content::ProjectHit) -> ProjectHitDto {
    ProjectHitDto {
        provider: h.provider.into(),
        id: h.id,
        slug: h.slug,
        title: h.title,
        summary: h.summary,
        author: h.author,
        downloads: h.downloads,
        categories: h.categories,
    }
}

fn version_dto(v: &ContentVersion) -> ContentVersionDto {
    ContentVersionDto {
        provider: v.provider.into(),
        project_id: v.project_id.clone(),
        id: v.id.clone(),
        name: v.name.clone(),
        file_name: v.file.file_name.clone(),
        size: v.file.size,
        published: v.published.clone(),
        blocked: v.file.url.is_none(),
    }
}

fn plan_dto(plan_id: String, plan: &InstallPlan) -> InstallPlanDto {
    InstallPlanDto {
        plan_id,
        instance: plan.instance.clone(),
        total_bytes: plan.total_bytes(),
        files: plan
            .files
            .iter()
            .map(|f| PlannedFileDto {
                provider: f.version.provider.into(),
                project_id: f.version.project_id.clone(),
                version_id: f.version.id.clone(),
                title: f.title.clone(),
                version_name: f.version.name.clone(),
                file_name: f.version.file.file_name.clone(),
                size: f.version.file.size,
                explicit: f.explicit,
                requires: f.requires.clone(),
            })
            .collect(),
    }
}

fn item_dto(i: InstalledItem) -> InstalledItemDto {
    let (origin, provider) = match i.origin {
        Origin::Platform(p) => (OriginDto::Platform, Some(p.into())),
        Origin::Manual => (OriginDto::Manual, None),
    };
    InstalledItemDto {
        file_name: i.file_name,
        enabled: i.enabled,
        origin,
        provider,
        missing: i.missing,
        title: i.entry.as_ref().map(|e| e.title.clone()),
        project_id: i
            .entry
            .as_ref()
            .map(|e| e.project_id.clone())
            .filter(|p| !p.is_empty()),
        version_id: i
            .entry
            .as_ref()
            .map(|e| e.version_id.clone())
            .filter(|v| !v.is_empty()),
        explicit: i.entry.as_ref().is_some_and(|e| e.explicit),
    }
}

fn candidate_dto(c: &UpdateCandidate) -> UpdateCandidateDto {
    UpdateCandidateDto {
        file_name: c.file_name.clone(),
        provider: c.to.provider.into(),
        from_version: c.from_version.clone(),
        to_version: c.to.id.clone(),
        to_name: c.to.name.clone(),
        to_file_name: c.to.file.file_name.clone(),
        size: c.to.file.size,
    }
}

/// The core's progress of a content operation as its events; other kinds are not sent.
fn progress_sink(out: OpOut<ContentEvent>) -> ProgressSink {
    Arc::new(move |p| {
        let event = match p {
            Progress::Downloading {
                what: Transfer::Content,
                count,
            } => ContentEvent::Downloading {
                count: u32::try_from(count).unwrap_or(u32::MAX),
            },
            Progress::Downloaded {
                what: Transfer::Content,
            } => ContentEvent::Downloaded,
            Progress::Notice { kind, params } => ContentEvent::Notice {
                key: kind.into(),
                params: notice_params(params),
            },
            _ => return,
        };
        out.progress(event);
    })
}

/// Sends `Failed` if the task ends without its terminal event (a panic). `OpOut::end` sends only
/// the first terminal event, so after a normal end this does nothing.
struct EndGuard(OpOut<ContentEvent>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.end(ContentEvent::Failed {
            error: internal("the content task ended without a result"),
        });
    }
}

// ---- commands ----

/// One page of search hits from one platform for the instance's game version and loader.
/// CurseForge without a key is `Unavailable` (no request is made).
pub async fn search(
    state: &AppState,
    instance: String,
    provider: ProviderDto,
    query: ContentQueryDto,
) -> Result<SearchResultDto, ErrorDto> {
    check_query(&query)?;
    let platform = platform(provider)?;
    let inst = load_instance(state, &instance).await?;
    let q = SearchQuery {
        text: query.text,
        game: inst.config.game.clone(),
        loader: Some(loader_of(&inst)?),
        category: query.category,
        offset: query.offset,
        limit: query.limit,
    };
    let svc = &state.content;
    let _permit = svc.permit(platform).await;
    let page = match platform {
        Provider::CurseForge if !svc.curseforge.is_available() => {
            return Ok(SearchResultDto::Unavailable)
        }
        Provider::CurseForge => svc.curseforge.search(&q).await,
        _ => svc.modrinth.search(&q).await,
    }
    .map_err(|e| error_dto(&e))?;
    svc.remember_titles(&page);
    Ok(SearchResultDto::Results {
        page: SearchPageDto {
            total: page.total,
            offset: page.offset,
            hits: page.hits.into_iter().map(hit_dto).collect(),
        },
    })
}

/// The mod categories of a platform; empty when it is unavailable.
pub async fn categories(
    state: &AppState,
    provider: ProviderDto,
) -> Result<Vec<CategoryDto>, ErrorDto> {
    let svc = &state.content;
    let platform = platform(provider)?;
    let _permit = svc.permit(platform).await;
    let list = match platform {
        Provider::CurseForge if !svc.curseforge.is_available() => return Ok(Vec::new()),
        Provider::CurseForge => svc.curseforge.categories().await,
        _ => svc.modrinth.categories().await,
    }
    .map_err(|e| error_dto(&e))?;
    Ok(list
        .into_iter()
        .map(|c| CategoryDto {
            id: c.id,
            name: c.name,
        })
        .collect())
}

/// The versions of a project that fit the instance, newest first. Each is remembered for this
/// instance: `plan_install` takes only these.
pub async fn versions(
    state: &AppState,
    instance: String,
    provider: ProviderDto,
    project: String,
) -> Result<Vec<ContentVersionDto>, ErrorDto> {
    check_id(&project, "project")?;
    let platform = platform(provider)?;
    let inst = load_instance(state, &instance).await?;
    let (game, loader) = (inst.config.game.clone(), loader_of(&inst)?);
    let svc = &state.content;
    let permit = svc.permit(platform).await;
    let found = match platform {
        Provider::CurseForge => svc.curseforge.versions(&project, &game, loader).await,
        _ => svc.modrinth.versions(&project, &game, loader).await,
    }
    .map_err(|e| error_dto(&e))?;
    drop(permit);
    let mut inner = svc.lock();
    if inner.versions.len() + found.len() > MAX_REMEMBERED {
        inner.versions.clear();
    }
    let title = inner.titles.get(&(platform, project.clone())).cloned();
    for v in &found {
        inner.versions.insert(
            (instance.clone(), platform, v.id.clone()),
            Issued {
                version: v.clone(),
                title: title.clone().unwrap_or_else(|| v.name.clone()),
            },
        );
    }
    Ok(found.iter().map(version_dto).collect())
}

/// Plans installing a version `versions` handed out for this instance, with its required
/// dependencies. The plan is kept under a random id for `install`.
pub async fn plan_install(
    state: &AppState,
    instance: String,
    provider: ProviderDto,
    version: String,
) -> Result<InstallPlanDto, ErrorDto> {
    check_id(&version, "version")?;
    let platform = platform(provider)?;
    let issued = {
        let inner = state.content.lock();
        inner
            .versions
            .get(&(instance.clone(), platform, version))
            .map(|i| (i.version.clone(), i.title.clone()))
    };
    // Only a version this backend listed for this instance.
    let (v, title) = issued.ok_or_else(|| invalid("version"))?;
    load_instance(state, &instance).await?;
    let svc = &state.content;
    let permit = svc.permit(platform).await;
    let plan = match platform {
        Provider::CurseForge => {
            core_install::plan_install(&state.paths, &instance, &svc.curseforge, v, &title).await
        }
        _ => core_install::plan_install(&state.paths, &instance, &svc.modrinth, v, &title).await,
    }
    .map_err(|e| error_dto(&e))?;
    drop(permit);
    Ok(svc.store_plan(plan))
}

/// Keeps `map` below `MAX_PLANS` entries younger than `PLAN_TTL`, dropping the oldest first.
fn make_room<T>(map: &mut HashMap<String, (T, Instant)>, now: Instant) {
    map.retain(|_, (_, at)| now.duration_since(*at) < PLAN_TTL);
    while map.len() >= MAX_PLANS {
        let oldest = map
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(k, _)| k.clone());
        match oldest {
            Some(k) => map.remove(&k),
            None => break,
        };
    }
}

impl ContentService {
    /// Keeps a plan under a new random id for `install` and returns its answer.
    pub(crate) fn store_plan(&self, plan: InstallPlan) -> InstallPlanDto {
        let id = random_id();
        let dto = plan_dto(id.clone(), &plan);
        let mut inner = self.lock();
        let now = Instant::now();
        make_room(&mut inner.plans, now);
        inner.plans.insert(id, (plan, now));
        dto
    }

    /// Keeps a resolved profile under a new random id for `profile_record`.
    pub(crate) fn store_profile_plan(&self, entry: crate::profiles::ProfilePlanEntry) -> String {
        let id = random_id();
        let mut inner = self.lock();
        let now = Instant::now();
        make_room(&mut inner.profile_plans, now);
        inner.profile_plans.insert(id.clone(), (entry, now));
        id
    }

    /// The resolved profile behind an id of this run, if not expired. Not taken.
    pub(crate) fn peek_profile_plan(&self, id: &str) -> Option<crate::profiles::ProfilePlanEntry> {
        match self.lock().profile_plans.get(id) {
            Some((entry, at)) if at.elapsed() < PLAN_TTL => Some(entry.clone()),
            _ => None,
        }
    }

    /// Takes the resolved profile out (it works once) and forgets its installed plans.
    pub(crate) fn take_profile_plan(&self, id: &str) -> Option<crate::profiles::ProfilePlanEntry> {
        let mut inner = self.lock();
        let (entry, _) = inner.profile_plans.remove(id)?;
        for plan in &entry.plan_ids {
            inner.installed_plans.remove(plan);
        }
        Some(entry)
    }

    /// A stored plan as it is, for tests that tamper with one.
    #[cfg(test)]
    pub(crate) fn peek_plan_for_tests(&self, id: &str) -> Option<InstallPlan> {
        self.lock().plans.get(id).map(|(p, _)| p.clone())
    }

    /// The plan with this id was installed successfully in this run.
    pub(crate) fn plan_installed(&self, plan_id: &str) -> bool {
        self.lock().installed_plans.contains(plan_id)
    }

    /// The Modrinth client and, with a key, the CurseForge client, each with a request permit
    /// (Modrinth first, the order every caller takes them in).
    pub(crate) async fn clients(
        &self,
    ) -> (
        &Modrinth,
        Option<&CurseForge>,
        (
            tokio::sync::SemaphorePermit<'_>,
            tokio::sync::SemaphorePermit<'_>,
        ),
    ) {
        let permits = (
            self.permit(Provider::Modrinth).await,
            self.permit(Provider::CurseForge).await,
        );
        let cf = self.curseforge.is_available().then_some(&self.curseforge);
        (&self.modrinth, cf, permits)
    }
}

/// The plan behind an id, if it is one of this session's and not expired. Not taken yet.
fn peek_plan(state: &AppState, plan_id: &str) -> Result<InstallPlan, ErrorDto> {
    let inner = state.content.lock();
    match inner.plans.get(plan_id) {
        Some((plan, at)) if at.elapsed() < PLAN_TTL => Ok(plan.clone()),
        _ => Err(invalid("planId")),
    }
}

/// Installs a plan as an operation and returns its id at once; `sink` gets `started` first.
/// The plan is used up only once the operation starts.
pub async fn install(
    state: &AppState,
    plan_id: String,
    sink: EventSink<ContentEvent>,
) -> Result<OperationId, ErrorDto> {
    let plan = peek_plan(state, &plan_id)?;
    let held = claim(state, &plan.instance).await?;
    // Taken once: a second install of the same id finds nothing.
    if state.content.lock().plans.remove(&plan_id).is_none() {
        return Err(invalid("planId"));
    }
    let (op, cancel, guard) = state.content.register(ContentOp::Mods).ok_or_else(busy)?;
    let (out, _forwarder) = OpOut::new(sink);
    out.progress(ContentEvent::Started { op });
    let (paths, trasher, events, svc, source) = (
        state.paths.clone(),
        state.trasher.clone(),
        state.events.clone(),
        state.content.clone(),
        state.companion.clone(),
    );
    tokio::spawn(async move {
        let end = EndGuard(out.clone());
        let trash = move |p: &Path| trasher(p);
        // A plan of the Hengst mod's jar goes through the companion's checks (`companion.rs`).
        let result = crate::companion::install(
            &source,
            &paths,
            &plan,
            &trash,
            progress_sink(out.clone()),
            &cancel,
            unix_now(),
        )
        .await;
        if result.is_ok() {
            let mut inner = svc.lock();
            if inner.installed_plans.len() >= MAX_REMEMBERED {
                inner.installed_plans.clear();
            }
            inner.installed_plans.insert(plan_id);
        }
        // Free the instance before the end is told, so the next operation can start at once.
        drop((guard, held));
        changed(&events);
        end.0.end(match result {
            Ok(added) => ContentEvent::Installed {
                files: added.into_iter().map(|e| e.file_name).collect(),
            },
            Err(Error::Cancelled) => ContentEvent::Cancelled,
            Err(e) => ContentEvent::Failed {
                error: error_dto(&e),
            },
        });
    });
    Ok(op)
}

/// The mods folder and the book of the instance: platform files, files added by hand, missing
/// ones.
pub async fn list(state: &AppState, instance: String) -> Result<Vec<InstalledItemDto>, ErrorDto> {
    load_instance(state, &instance).await?;
    let paths = state.paths.clone();
    let items = blocking(move || book::list(&paths, &instance))
        .await?
        .map_err(|e| error_dto(&e))?;
    Ok(items.into_iter().map(item_dto).collect())
}

/// Refuses a name that is not in the instance's current list (exact spelling, as `list` gives
/// it). Blocking.
fn listed(paths: &hengst_core::paths::Paths, id: &str, names: &[String]) -> Result<(), ErrorDto> {
    let items = book::list(paths, id).map_err(|e| error_dto(&e))?;
    for n in names {
        if !items.iter().any(|i| &i.file_name == n) {
            return Err(error_dto(&Error::ContentNotFound { file: n.clone() }));
        }
    }
    Ok(())
}

/// Switches a listed mod on or off.
pub async fn set_enabled(
    state: &AppState,
    instance: String,
    file: String,
    enabled: bool,
) -> Result<(), ErrorDto> {
    check_name(&file)?;
    load_instance(state, &instance).await?;
    let held = claim(state, &instance).await?;
    let paths = state.paths.clone();
    let done = blocking(move || {
        let _held = held;
        listed(&paths, &instance, std::slice::from_ref(&file))?;
        core_install::set_enabled(&paths, &instance, &file, enabled).map_err(|e| error_dto(&e))
    })
    .await?;
    changed(&state.events);
    done
}

/// Moves listed mods to the Recycle Bin and drops them from the book. The answer names installed
/// mods that require one of them.
pub async fn remove(
    state: &AppState,
    instance: String,
    files: Vec<String>,
) -> Result<RemoveResultDto, ErrorDto> {
    if files.is_empty() {
        return Err(invalid("files"));
    }
    check_names(&files)?;
    load_instance(state, &instance).await?;
    let held = claim(state, &instance).await?;
    let (paths, trasher) = (state.paths.clone(), state.trasher.clone());
    let done = blocking(move || {
        let _held = held;
        listed(&paths, &instance, &files)?;
        let trash = move |p: &Path| trasher(p);
        core_install::remove(&paths, &instance, &files, &trash).map_err(|e| error_dto(&e))
    })
    .await?;
    changed(&state.events);
    Ok(RemoveResultDto {
        dependents: done?.into_iter().map(|e| e.title).collect(),
    })
}

/// The updates for the platform files of the instance; remembered for `updates_apply`.
pub async fn updates_check(
    state: &AppState,
    instance: String,
) -> Result<Vec<UpdateCandidateDto>, ErrorDto> {
    load_instance(state, &instance).await?;
    let svc = &state.content;
    // Both platforms may be asked; always in this order, so two checks never wait on each other.
    let permits = (
        svc.permit(Provider::Modrinth).await,
        svc.permit(Provider::CurseForge).await,
    );
    let found = core_update::check(&state.paths, &instance, &svc.modrinth, &svc.curseforge)
        .await
        .map_err(|e| error_dto(&e))?;
    drop(permits);
    let dtos = found.iter().map(candidate_dto).collect();
    svc.lock().updates.insert(instance, found);
    Ok(dtos)
}

/// Applies the named candidates of the last `updates_check` as one operation; `sink` gets
/// `started` first and `updated` with the result per file at the end.
pub async fn updates_apply(
    state: &AppState,
    instance: String,
    file_names: Vec<String>,
    sink: EventSink<ContentEvent>,
) -> Result<OperationId, ErrorDto> {
    check_names(&file_names)?;
    load_instance(state, &instance).await?;
    let held = claim(state, &instance).await?;
    let chosen: Vec<UpdateCandidate> = {
        let mut inner = state.content.lock();
        let offered = inner.updates.get(&instance).cloned().unwrap_or_default();
        let mut chosen = Vec::new();
        for name in &file_names {
            // Only what the backend offered for this instance.
            match offered.iter().find(|c| &c.file_name == name) {
                Some(c) if !chosen.contains(c) => chosen.push(c.clone()),
                _ => return Err(invalid("fileNames")),
            }
        }
        if chosen.is_empty() {
            return Err(invalid("fileNames"));
        }
        if let Some(list) = inner.updates.get_mut(&instance) {
            list.retain(|c| !chosen.contains(c));
        }
        chosen
    };
    let (op, cancel, guard) = state.content.register(ContentOp::Mods).ok_or_else(busy)?;
    let (out, _forwarder) = OpOut::new(sink);
    out.progress(ContentEvent::Started { op });
    let (paths, trasher, events, svc) = (
        state.paths.clone(),
        state.trasher.clone(),
        state.events.clone(),
        state.content.clone(),
    );
    tokio::spawn(async move {
        let end = EndGuard(out.clone());
        let trash = move |p: &Path| trasher(p);
        let result = core_update::apply(
            &paths,
            &instance,
            &chosen,
            &svc.modrinth,
            &svc.curseforge,
            &http_client(),
            &trash,
            progress_sink(out.clone()),
            &cancel,
            unix_now(),
        )
        .await;
        drop((guard, held));
        changed(&events);
        end.0.end(match result {
            Ok(results) => ContentEvent::Updated {
                results: results
                    .into_iter()
                    .map(|r| UpdateResultDto {
                        file_name: r.file_name,
                        error: r.outcome.err().map(|e| error_dto(&e)),
                    })
                    .collect(),
            },
            Err(Error::Cancelled) => ContentEvent::Cancelled,
            Err(e) => ContentEvent::Failed {
                error: error_dto(&e),
            },
        });
    });
    Ok(op)
}

/// `true` if the operation was running and is asked to stop; it ends with `cancelled` unless its
/// verified files were already being moved.
pub fn cancel(state: &AppState, op: OperationId) -> bool {
    state.content.cancel(op, ContentOp::Mods)
}

#[cfg(test)]
#[path = "content_tests.rs"]
mod tests;
