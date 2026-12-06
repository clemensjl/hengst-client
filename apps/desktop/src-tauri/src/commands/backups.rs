//! Backups of an instance (`hengst_core::backup`): `backups_list`, `backup_create` as a
//! cancellable operation, `backup_cancel`, `backup_restore` and `backup_delete`.
//!
//! Security notes (the web view is untrusted input):
//! - The web view names an instance by its id and a backup by the file name `backups_list` gave
//!   it, never a path. The name is checked here for length and characters (no separator, so no
//!   path) and then by the core, which takes only a provably own backup of that instance
//!   (`backup::own`: the exact name grammar, directly in `backups/<id>/`, no link, a valid
//!   manifest naming the instance). There is no file dialog: backups are only the app's own files.
//! - Backing up and restoring are refused while this app prepares or runs the instance's game
//!   (`active_instance`, as content operations); the core checks the run lock as well, which
//!   covers a game of another session. One operation per instance at a time (the content claim),
//!   so a restore never runs under a running backup or mod install.
//! - A restore holds `AppState::instance_lock` until it ended (as a modpack import): no list
//!   shows and no create, delete or start touches the instance while its folder is swapped. The
//!   previous state goes to the Recycle Bin through `AppState::trasher`; where it stayed instead
//!   is never sent (only that it stayed).
//! - A backup of an earlier instance with the same id is restored only with `other_instance`,
//!   which the web view sends after its own confirmation; the core refuses it otherwise.
//! - Both operations are registered (`ContentOp::Backup`), so closing the app cancels them and
//!   waits for them to end. Cancelling sets the flag, it never aborts the task.
//! - Errors go through `error_dto` (no path: the core's messages are cut by `strip_paths`).

use crate::accounts::{internal, OpOut};
use crate::content::{blocking, busy, claim, invalid, load_instance, ContentOp};
use crate::dto::accounts::OperationId;
use crate::dto::backups::{BackupDto, BackupEvent, BackupResetDto, RestoredDto};
use crate::dto::error::ErrorDto;
use crate::error::{error_dto, instance_id_error};
use crate::events::{AppEvent, DataScope, EventSink};
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::backup::{self, BackupInfo, Reset};
use hengst_core::Error;
use std::path::Path;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

/// Longer than any name the core makes (`backup-<20 digits>-<3 digits>.zip` is 36).
const MAX_NAME: usize = 64;

/// A backup name from the web view: ASCII letters, digits, `-` and `.`, so never a path. Whether
/// it is one of the instance's own backups is the core's check.
fn check_name(name: &str) -> Result<(), ErrorDto> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'));
    if ok {
        Ok(())
    } else {
        Err(invalid("name"))
    }
}

fn backup_dto(b: BackupInfo) -> BackupDto {
    BackupDto {
        name: b.name,
        created_at: b.created_at,
        files: b.files,
        bytes: b.bytes,
        size: b.size,
        other_instance: b.other_instance,
    }
}

fn reset_dto(r: Reset) -> BackupResetDto {
    match r {
        Reset::JavaPath => BackupResetDto::JavaPath,
        Reset::Memory => BackupResetDto::Memory,
    }
}

/// Sends `Failed` if the task ends without its terminal event (a panic).
struct EndGuard(OpOut<BackupEvent>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.end(BackupEvent::Failed {
            error: internal("the backup task ended without a result"),
        });
    }
}

/// The instance's own backups, newest first.
pub async fn list(state: &AppState, instance: String) -> Result<Vec<BackupDto>, ErrorDto> {
    let (paths, id) = (state.paths.clone(), instance.clone());
    let found = blocking(move || backup::list(&paths, &id))
        .await?
        .map_err(|e| instance_id_error(&e, &instance))?;
    Ok(found.into_iter().map(backup_dto).collect())
}

/// Backs the instance up as an operation and returns its id at once; `sink` gets `started` first,
/// then one of `created`, `failed` and `cancelled`.
pub async fn create(
    state: &AppState,
    instance: String,
    sink: EventSink<BackupEvent>,
) -> Result<OperationId, ErrorDto> {
    load_instance(state, &instance).await?;
    let held = claim(state, &instance).await?;
    let (op, cancel, guard) = state.content.register(ContentOp::Backup).ok_or_else(busy)?;
    let (out, _forwarder) = OpOut::new(sink);
    out.progress(BackupEvent::Started { op });
    let paths = state.paths.clone();
    tokio::spawn(async move {
        let end = EndGuard(out.clone());
        let id = instance.clone();
        let made = blocking(move || backup::create(&paths, &id, unix_now(), &cancel)).await;
        // Free the instance before the end is told, so the next operation can start at once.
        drop((guard, held));
        end.0.end(match made {
            Ok(Ok(created)) => BackupEvent::Created {
                backup: backup_dto(created.info),
                skipped: u32::try_from(created.skipped.len()).unwrap_or(u32::MAX),
            },
            Ok(Err(Error::Cancelled)) => BackupEvent::Cancelled,
            Ok(Err(e)) => BackupEvent::Failed {
                error: instance_id_error(&e, &instance),
            },
            Err(error) => BackupEvent::Failed { error },
        });
    });
    Ok(op)
}

/// `true` if the backup was running and is asked to stop; it ends with `cancelled` and leaves no
/// file.
pub fn cancel(state: &AppState, op: OperationId) -> bool {
    state.content.cancel(op, ContentOp::Backup)
}

/// Replaces the instance with its backup `name`; the previous state goes to the Recycle Bin.
/// `other_instance` is the user's yes to a backup of an earlier instance with the same id.
pub async fn restore(
    state: &AppState,
    instance: String,
    name: String,
    other_instance: bool,
) -> Result<RestoredDto, ErrorDto> {
    check_name(&name)?;
    // Held until the restore ended: lists, creates, deletes and starts wait.
    let instances = state.instance_lock.clone().lock_owned().await;
    let active = state
        .active_instance
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    if active.as_deref() == Some(instance.as_str()) {
        return Err(error_dto(&Error::InstanceRunning { id: instance }));
    }
    let held = state.content.try_claim(&instance).ok_or_else(busy)?;
    let (_op, cancel, guard) = state.content.register(ContentOp::Backup).ok_or_else(busy)?;
    let (paths, trasher, id) = (state.paths.clone(), state.trasher.clone(), instance.clone());
    let done = blocking(move || {
        let _held = (held, guard, instances);
        let trash = move |p: &Path| trasher(p);
        backup::restore(&paths, &id, &name, other_instance, &trash, &cancel)
    })
    .await?;
    // Whatever the end, the lists look again (a failed swap may have changed the folder).
    for scope in [DataScope::Instances, DataScope::Content] {
        state.events.emit(AppEvent::DataChanged { scope });
    }
    let restored = done.map_err(|e| instance_id_error(&e, &instance))?;
    Ok(RestoredDto {
        previous_kept: restored.previous_kept.is_some(),
        reset: restored.reset.into_iter().map(reset_dto).collect(),
    })
}

/// Deletes the backup file `name` (permanently: it is the app's own copy, not the instance).
/// Allowed while the game runs: the instance is not touched.
pub async fn delete(state: &AppState, instance: String, name: String) -> Result<(), ErrorDto> {
    check_name(&name)?;
    let held = state.content.try_claim(&instance).ok_or_else(busy)?;
    let (paths, id) = (state.paths.clone(), instance.clone());
    blocking(move || {
        let _held = held;
        backup::delete(&paths, &id, &name)
    })
    .await?
    .map_err(|e| instance_id_error(&e, &instance))
}

#[tauri::command]
pub async fn backups_list(
    state: State<'_, AppState>,
    instance: String,
) -> Result<Vec<BackupDto>, ErrorDto> {
    list(&state, instance).await
}

#[tauri::command]
pub async fn backup_create(
    state: State<'_, AppState>,
    instance: String,
    channel: Channel<BackupEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<BackupEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    create(&state, instance, sink).await
}

#[tauri::command]
pub fn backup_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(cancel(&state, op))
}

#[tauri::command]
pub async fn backup_restore(
    state: State<'_, AppState>,
    instance: String,
    name: String,
    other_instance: bool,
) -> Result<RestoredDto, ErrorDto> {
    restore(&state, instance, name, other_instance).await
}

#[tauri::command]
pub async fn backup_delete(
    state: State<'_, AppState>,
    instance: String,
    name: String,
) -> Result<(), ErrorDto> {
    delete(&state, instance, name).await
}

#[cfg(test)]
mod tests;
