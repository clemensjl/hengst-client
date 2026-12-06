use crate::accounts::internal;
use crate::commands::versions::game_versions_impl;
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::dto::instances::{
    CreateInstanceRequest, InstanceDto, InstanceLoaderDto, InstanceStatus, InstancesDto,
    LoaderInfoDto, LoaderKindDto, LoaderVersionDto, LoaderVersionsDto, LOADER_ORDER,
};
use crate::dto::versions::VersionFilter;
use crate::error::{error_dto, instance_id_error, redact, strip_paths};
use crate::events::{AppEvent, DataScope, EventHub};
use crate::recycle::{failure_of, BinReason, RecycleFailure};
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::download::http_client;
use hengst_core::instances::{self, Instance, InstanceLoader, Listed, NewInstance};
use hengst_core::loaders::{list_versions, pick_version, LoaderKind};
use hengst_core::manifest::VersionManifest;
use hengst_core::Error;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::State;

fn join_error(_: tauri::Error) -> ErrorDto {
    internal("a background task failed")
}

fn changed(state: &AppState, scope: DataScope) {
    state.events.emit(AppEvent::DataChanged { scope });
}

fn busy() -> ErrorDto {
    ErrorDto {
        code: ErrorCode::Busy,
        params: BTreeMap::new(),
        action: None,
        detail: "another instance is being created or deleted".to_string(),
    }
}

/// The answer when the trasher failed and the folder was not shown to be gone.
fn trasher_error(id: &str, failure: Option<&RecycleFailure>, detail: String) -> ErrorDto {
    match failure {
        Some(RecycleFailure::StillRunning) => with_id(ErrorCode::RecycleBinPending, id, detail),
        Some(RecycleFailure::TimedOut | RecycleFailure::Aborted(_)) => {
            with_id(ErrorCode::RecycleBinUnknown, id, detail)
        }
        other => {
            let reason = other.map_or(BinReason::Other, |f| f.reason());
            with_reason(ErrorCode::RecycleBinFailed, id, reason, detail)
        }
    }
}

fn with_reason(code: ErrorCode, id: &str, reason: BinReason, detail: String) -> ErrorDto {
    let mut dto = with_id(code, id, detail);
    dto.params
        .insert("reason".to_string(), reason.key().to_string());
    dto
}

fn with_id(code: ErrorCode, id: &str, detail: String) -> ErrorDto {
    ErrorDto {
        code,
        params: BTreeMap::from([("id".to_string(), id.to_string())]),
        action: None,
        detail: strip_paths(&redact(&detail)),
    }
}

pub(crate) fn loader_dto(l: &InstanceLoader) -> InstanceLoaderDto {
    InstanceLoaderDto {
        kind: l.kind.into(),
        display_name: l.kind.display_name().to_string(),
        version: l.version.clone(),
    }
}

pub(crate) fn ready_dto(i: &Instance, selected: Option<&str>) -> InstanceDto {
    let c = &i.config;
    InstanceDto {
        id: i.id.clone(),
        name: c.name.clone(),
        game: c.game.clone(),
        loader: c.loader.as_ref().map(loader_dto),
        memory_mb: c.memory_mb,
        last_played: c.last_played,
        status: InstanceStatus::Ready,
        reason: None,
        selected: selected == Some(i.id.as_str()),
        profile: c.profile.as_deref().cloned().map(Into::into),
    }
}

fn listed_dto(l: &Listed, selected: Option<&str>) -> InstanceDto {
    let (id, status, reason) = match l {
        Listed::Ready(i) => return ready_dto(i, selected),
        Listed::TooNew { id, .. } => (id, InstanceStatus::TooNew, None),
        Listed::Broken { id, reason } => (id, InstanceStatus::Broken, Some(reason.clone())),
    };
    InstanceDto {
        id: id.clone(),
        name: id.clone(),
        game: String::new(),
        loader: None,
        memory_mb: None,
        last_played: None,
        status,
        reason,
        selected: selected == Some(id.as_str()),
        profile: None,
    }
}

/// The version list: the saved or loaded copy, else one download (which is then saved).
pub(crate) async fn manifest(state: &AppState) -> Result<VersionManifest, ErrorDto> {
    if let Some(m) = state
        .versions
        .get(&state.paths)
        .await
        .map_err(|e| error_dto(&e))?
    {
        return Ok(m);
    }
    let all = VersionFilter {
        release: true,
        snapshot: true,
        beta: true,
        alpha: true,
    };
    game_versions_impl(state, all).await?;
    state
        .versions
        .get(&state.paths)
        .await
        .map_err(|e| error_dto(&e))?
        .ok_or_else(|| internal("the version list is not available"))
}

pub(crate) async fn known_game(state: &AppState, game: &str) -> Result<(), ErrorDto> {
    let m = manifest(state).await?;
    if m.versions.iter().any(|v| v.id == game) {
        return Ok(());
    }
    Err(error_dto(&Error::UnknownVersion(game.to_string())))
}

pub fn loader_kinds_impl() -> Vec<LoaderInfoDto> {
    LOADER_ORDER
        .iter()
        .map(|&kind| LoaderInfoDto {
            kind,
            display_name: LoaderKind::from(kind).display_name().to_string(),
        })
        .collect()
}

/// The builds of a loader for a game version the version list knows. One request to the loader
/// service.
pub async fn loader_versions_impl(
    state: &AppState,
    kind: LoaderKindDto,
    game: &str,
) -> Result<LoaderVersionsDto, ErrorDto> {
    known_game(state, game).await?;
    let kind = LoaderKind::from(kind);
    let list = list_versions(&http_client(), &state.endpoints.loaders, kind, game)
        .await
        .map_err(|e| error_dto(&e))?;
    let recommended = pick_version(&list, None, kind, game)
        .map_err(|e| error_dto(&e))?
        .id
        .clone();
    // Owner decision (22.11.): Fabric's service flags only its current release as stable, so every
    // other build would read as unstable; Quilt is treated the same. Their builds are never shown
    // as unstable; the recommended one is the core's pick. Other loaders keep their flag.
    let shows_unstable = !matches!(kind, LoaderKind::Fabric | LoaderKind::Quilt);
    Ok(LoaderVersionsDto {
        versions: list
            .iter()
            .map(|v| LoaderVersionDto {
                id: v.id.clone(),
                stable: v.stable || !shows_unstable,
            })
            .collect(),
        recommended,
    })
}

/// The instances, newest played first. Folders the CLI made are adopted first when the version
/// list is saved (without it nothing is adopted: whether a name is a game version is unknown). It
/// waits for a running create or delete, so it never adopts a folder that is half made. A failing
/// adoption is logged and does not fail the list. Entries that could not be read make the answer
/// `incomplete`.
pub async fn instances_list_impl(state: &AppState) -> Result<InstancesDto, ErrorDto> {
    instances_list_within(state, LOCK_WAIT).await
}

/// How long `instances_list` and `instance_select` wait for the instance lock. A create or delete
/// that hangs (a dialog nobody answers, a slow disk) must not freeze them: they answer `busy`.
const LOCK_WAIT: Duration = Duration::from_secs(10);

async fn lock_within(
    state: &AppState,
    wait: Duration,
) -> Result<tokio::sync::MutexGuard<'_, ()>, ErrorDto> {
    tokio::time::timeout(wait, state.instance_lock.lock())
        .await
        .map_err(|_| busy())
}

/// Whether a list announces a change of the instances. Only a real change is: the UI reloads the
/// list on this event, so an event for "nothing changed" (a failed adoption wrote nothing) would
/// be an endless reload loop. A task that panicked (`None`) announces nothing either: it may have
/// adopted a folder first, but its answer is an error the UI shows with "Try again", while an
/// event would make it reload into the same panic again and again. The price: if that task did
/// adopt a folder before it panicked, other listeners are not told until the next reload.
pub(crate) fn list_announces_change<T, E>(adopted: Option<&Option<Result<Vec<T>, E>>>) -> bool {
    matches!(adopted, Some(Some(Ok(adopted))) if !adopted.is_empty())
}

pub async fn instances_list_within(
    state: &AppState,
    wait: Duration,
) -> Result<InstancesDto, ErrorDto> {
    let _guard = lock_within(state, wait).await?;
    let manifest = match state.versions.get(&state.paths).await {
        Ok(m) => m,
        Err(e) => {
            eprintln!(
                "instances: the saved version list is unreadable, no folder is adopted: {}",
                error_dto(&e).detail
            );
            None
        }
    };
    let selected = state.settings.get().selected_instance;
    let paths = state.paths.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let adopted = manifest.map(|m| {
            let games: HashSet<&str> = m.versions.iter().map(|v| v.id.as_str()).collect();
            instances::adopt(&paths, |g| games.contains(g), unix_now())
        });
        (adopted, instances::list(&paths))
    })
    .await;
    if list_announces_change(done.as_ref().ok().map(|(adopted, _)| adopted)) {
        changed(state, DataScope::Instances);
    }
    let (adopted, listing) = done.map_err(join_error)?;
    if let Some(Err(e)) = adopted {
        eprintln!(
            "instances: adopting folders failed: {}",
            error_dto(&e).detail
        );
    }
    let listing = listing.map_err(|e| error_dto(&e))?;
    if listing.incomplete {
        eprintln!("instances: some entries of the instances folder could not be read");
    }
    Ok(InstancesDto {
        instances: listing
            .items
            .iter()
            .map(|l| listed_dto(l, selected.as_deref()))
            .collect(),
        incomplete: listing.incomplete,
    })
}

/// Makes an instance and selects it. The game version must be in the version list, the loader
/// version (the recommended one when none is named) in the loader service's list: that is one
/// request to the service, and it fails offline. No other network call.
pub async fn instance_create_impl(
    state: &AppState,
    req: CreateInstanceRequest,
) -> Result<InstanceDto, ErrorDto> {
    let Ok(_guard) = state.instance_lock.try_lock() else {
        return Err(busy());
    };
    let name = instances::validate_name(&req.name).map_err(|e| error_dto(&e))?;
    known_game(state, &req.game).await?;
    let loader = match &req.loader {
        None => None,
        Some(l) => {
            let kind = LoaderKind::from(l.kind);
            let list = list_versions(&http_client(), &state.endpoints.loaders, kind, &req.game)
                .await
                .map_err(|e| error_dto(&e))?;
            let picked = pick_version(&list, l.version.as_deref(), kind, &req.game)
                .map_err(|e| error_dto(&e))?;
            Some(InstanceLoader {
                kind,
                version: Some(picked.id.clone()),
            })
        }
    };
    let new = NewInstance {
        name,
        game: req.game.clone(),
        loader,
    };
    let paths = state.paths.clone();
    let made =
        tauri::async_runtime::spawn_blocking(move || instances::create(&paths, &new, unix_now()))
            .await;
    // A refused create changed nothing; a failed task may have made the folder.
    if !matches!(made, Ok(Err(_))) {
        changed(state, DataScope::Instances);
    }
    let made = made.map_err(join_error)?.map_err(|e| error_dto(&e))?;

    let (settings, id) = (state.settings.clone(), made.id.clone());
    let selected = tauri::async_runtime::spawn_blocking(move || {
        settings.update(|s| {
            s.selected_instance = Some(id);
            Ok(())
        })
    })
    .await;
    let selected = match selected {
        Ok(Ok(_)) => {
            changed(state, DataScope::Settings);
            true
        }
        // The instance exists; only the selection could not be saved.
        Ok(Err(e)) => {
            eprintln!(
                "instances: the new instance could not be selected: {}",
                error_dto(&e).detail
            );
            false
        }
        Err(_) => false,
    };
    Ok(ready_dto(&made, selected.then_some(made.id.as_str())))
}

/// Selects an instance that can be read. One that cannot is refused with its own code.
pub async fn instance_select_impl(state: &AppState, id: String) -> Result<(), ErrorDto> {
    instance_select_within(state, id, LOCK_WAIT).await
}

/// Under the instance lock: a select never lands after the delete of the same instance and leaves
/// a selection that names nothing.
pub async fn instance_select_within(
    state: &AppState,
    id: String,
    wait: Duration,
) -> Result<(), ErrorDto> {
    let _guard = lock_within(state, wait).await?;
    let (paths, wanted) = (state.paths.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || instances::load(&paths, &wanted))
        .await
        .map_err(join_error)?
        .map_err(|e| instance_id_error(&e, &id))?;
    let settings = state.settings.clone();
    tauri::async_runtime::spawn_blocking(move || {
        settings.update(|s| {
            s.selected_instance = Some(id);
            Ok(())
        })
    })
    .await
    .map_err(join_error)?
    .map_err(|e| error_dto(&e))?;
    changed(state, DataScope::Settings);
    Ok(())
}

/// Moves an instance's folder to the Recycle Bin (`AppState::trasher`). Never deletes on purpose.
///
/// - The instance the app is preparing or running is refused (`InstanceRunning`), and so is one
///   whose game an earlier session of the app started (the core checks the run lock, which the
///   game holds). A game the CLI started holds the run lock as well and is covered. Task 15 sets
///   `active_instance`; it must do that while holding `instance_lock`, or a delete can slip in
///   between the check and the start.
/// - If the trasher fails with the folder untouched, the error is `RecycleBinFailed` with a
///   `reason` param, nothing changed and no event is sent. Only the trasher's own failure gets
///   that code.
/// - If it fails after the folder is gone, the instance is gone: success. The one exception is
///   the trasher's own "gone, but not found in the bin" (`RecycleFailure::Unconfirmed`): the
///   folder is gone, the selection is cleared and the list refreshes, but the answer is
///   `RecycleBinUnconfirmed`, never "in the Recycle Bin". The same holds for every other typed
///   failure of the trasher with the folder gone (`RecycleBinUnknown` after a time-out or a
///   stopped call). A time-out or stopped call with the folder still there is `RecycleBinUnknown`
///   too (the list reloads), and an earlier call still running is `RecycleBinPending` (nothing
///   was started). If it fails halfway, the error is `RecycleBinPartial`.
pub async fn instance_delete_impl(state: &AppState, id: String) -> Result<(), ErrorDto> {
    let Ok(_guard) = state.instance_lock.try_lock() else {
        return Err(busy());
    };
    let active = state
        .active_instance
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    if active.as_deref() == Some(id.as_str()) {
        return Err(with_id(
            ErrorCode::InstanceRunning,
            &id,
            format!("instance {id} is being prepared or runs"),
        ));
    }
    // A content operation writes into this instance right now.
    if state.content.busy_on(&id) {
        return Err(crate::content::busy());
    }
    let (paths, trasher, wanted) = (state.paths.clone(), state.trasher.clone(), id.clone());
    // What the trasher itself reported, if it failed: its typed failure (if it is one of ours) and
    // its text.
    type Recorded = Option<(Option<RecycleFailure>, String)>;
    let recorded: Arc<Mutex<Recorded>> = Arc::default();
    let seen = recorded.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        instances::delete(&paths, &wanted, &|folder| {
            trasher(folder).inspect_err(|e| {
                *seen.lock().unwrap_or_else(|p| p.into_inner()) =
                    Some((failure_of(e).cloned(), e.to_string()));
            })
        })
    })
    .await;
    let recorded = recorded.lock().unwrap_or_else(|p| p.into_inner()).take();
    let result = done.map_err(|e| {
        // The task may have moved the folder before it failed. The selection is left as it is:
        // whether the folder is gone is not known here, and a list without it falls back anyway.
        changed(state, DataScope::Instances);
        join_error(e)
    })?;
    if matches!(&recorded, Some((Some(RecycleFailure::TimedOut), _))) {
        // The shell call goes on after the time-out; once it ends the folder may have changed.
        announce_when_shell_ends(state.events.clone(), Duration::from_millis(500), || {
            crate::recycle::shell_running()
        });
    }
    match result {
        Ok(()) => {}
        Err(e @ (Error::InstancePartlyMoved { .. } | Error::InstanceMoveUnknown { .. })) => {
            changed(state, DataScope::Instances);
            return Err(error_dto(&e));
        }
        Err(e) => {
            return Err(match recorded {
                Some((failure, detail)) => {
                    let unknown = matches!(
                        failure,
                        Some(RecycleFailure::TimedOut | RecycleFailure::Aborted(_))
                    );
                    if unknown {
                        // The folder may have changed: the list must look again.
                        changed(state, DataScope::Instances);
                    }
                    trasher_error(&id, failure.as_ref(), detail)
                }
                None => instance_id_error(&e, &id),
            });
        }
    }
    let (settings, gone) = (state.settings.clone(), id.clone());
    let cleared = tauri::async_runtime::spawn_blocking(move || {
        settings.update(|s| {
            if s.selected_instance.as_deref() == Some(gone.as_str()) {
                s.selected_instance = None;
            }
            Ok(())
        })
    })
    .await;
    changed(state, DataScope::Instances);
    match cleared {
        Ok(Ok(_)) => changed(state, DataScope::Settings),
        // The instance is gone either way; a selection that names nothing is handled by the list.
        Ok(Err(e)) => eprintln!(
            "instances: the selection could not be cleared: {}",
            error_dto(&e).detail
        ),
        Err(_) => {}
    }
    // The folder is gone. A trasher that failed with a typed failure first has not shown that the
    // folder is in the bin (it may have been removed for good): never claim it. An untyped error
    // from a trasher that is not ours is taken as the core takes it: gone is gone.
    if let Some((Some(failure), detail)) = recorded {
        let unknown = matches!(
            failure,
            RecycleFailure::TimedOut | RecycleFailure::Aborted(_)
        );
        let code = if unknown {
            ErrorCode::RecycleBinUnknown
        } else {
            ErrorCode::RecycleBinUnconfirmed
        };
        return Err(with_id(code, &id, detail));
    }
    Ok(())
}

/// Announces a change of the instance list once `running` says the shell call is over, checking
/// every `poll` on a thread of its own. Used after a time-out: the call the app gave up on may still
/// move the folder.
fn announce_when_shell_ends(
    events: EventHub,
    poll: Duration,
    running: impl Fn() -> bool + Send + 'static,
) {
    std::thread::spawn(move || {
        while running() {
            std::thread::sleep(poll);
        }
        events.emit(AppEvent::DataChanged {
            scope: DataScope::Instances,
        });
    });
}

#[tauri::command]
pub fn loader_kinds() -> Result<Vec<LoaderInfoDto>, ErrorDto> {
    Ok(loader_kinds_impl())
}

#[tauri::command]
pub async fn loader_versions(
    state: State<'_, AppState>,
    kind: LoaderKindDto,
    game: String,
) -> Result<LoaderVersionsDto, ErrorDto> {
    loader_versions_impl(&state, kind, &game).await
}

#[tauri::command]
pub async fn instances_list(state: State<'_, AppState>) -> Result<InstancesDto, ErrorDto> {
    instances_list_impl(&state).await
}

#[tauri::command]
pub async fn instance_create(
    state: State<'_, AppState>,
    req: CreateInstanceRequest,
) -> Result<InstanceDto, ErrorDto> {
    instance_create_impl(&state, req).await
}

#[tauri::command]
pub async fn instance_select(state: State<'_, AppState>, id: String) -> Result<(), ErrorDto> {
    instance_select_impl(&state, id).await
}

#[tauri::command]
pub async fn instance_delete(state: State<'_, AppState>, id: String) -> Result<(), ErrorDto> {
    instance_delete_impl(&state, id).await
}

#[cfg(test)]
mod tests;
