//! Importing a `.mrpack` into a new instance: `pack_choose` opens the file dialog in Rust and
//! returns a preview under a random id, `pack_install` imports it as a cancellable operation,
//! `pack_discard` forgets a preview, `pack_cancel` stops an import.
//!
//! Security notes (the web view is untrusted input):
//! - The web view never names a file: the path comes only from the native dialog opened here (in
//!   an `e2e` build from `<root>/e2e-pick.txt`, which no other build reads, `e2e_pick`) and stays
//!   in Rust. The web view gets a preview id: 128 random bits, this app run only, once
//!   (`take_preview`), for 30 minutes, at most 8 kept.
//! - The optional files to include are compared with the preview's own list; they are names in
//!   the pack, never used as a path here.
//! - The file is not chosen again between preview and import, and its SHA-256 is checked again
//!   before the import (the core then also reads it anew and compares with the preview).
//! - The import holds `AppState::instance_lock` until it ended, so no list shows and no command
//!   touches the half-made instance; any error or a cancel moves the new folder to the Recycle
//!   Bin (core), so no instance is left in the list. Cancelling sets the flag, it never aborts
//!   the task (an abort would skip that clean-up).
//! - Errors go through `error_dto` (no user path: the dialog's path is never in a message).

use crate::accounts::{internal, OpOut};
use crate::commands::instances::{loader_dto, ready_dto};
use crate::content::{blocking, invalid, ContentOp, PackPick};
use crate::dto::accounts::OperationId;
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::dto::packs::{PackChoice, PackEvent, PackPreviewDto};
use crate::error::{error_dto, redact, strip_paths};
use crate::events::{AppEvent, DataScope, EventSink};
use crate::play::notice_params;
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::content::mrpack;
use hengst_core::download::http_client;
use hengst_core::progress::{Progress, ProgressSink, Transfer};
use hengst_core::Error;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{Runtime, State, WebviewWindow};

/// A pack error in the words of a pack: a zip error from the core is a damaged pack here, not a
/// damaged loader installer.
fn pack_error(e: &Error) -> ErrorDto {
    match e {
        Error::Zip(_) => ErrorDto {
            detail: strip_paths(&redact(&e.to_string())),
            ..error_dto(&Error::PackInvalid(
                "the file is not a valid zip archive".into(),
            ))
        },
        other => error_dto(other),
    }
}

fn sha256_of(file: &Path) -> hengst_core::Result<[u8; 32]> {
    use std::io::Read;
    let mut f = std::fs::File::open(file)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// The path the `e2e` harness put into `<root>/e2e-pick.txt` instead of the dialog (also the
/// target of `crash_export`'s save dialog).
#[cfg(feature = "e2e")]
pub(crate) fn e2e_pick(root: &Path) -> Option<PathBuf> {
    crate::e2e_hook::take_pick(root)
}

/// Any other build never reads the pick file.
#[cfg(not(feature = "e2e"))]
pub(crate) fn e2e_pick(_root: &Path) -> Option<PathBuf> {
    None
}

/// Reads the picked pack and keeps it under a new preview id. `None` (the dialog was closed) is
/// `Cancelled`. Blocking: call it on a blocking thread.
pub fn preview_from(state: &AppState, picked: Option<PathBuf>) -> Result<PackChoice, ErrorDto> {
    preview_on(&state.content, picked)
}

fn preview_on(
    content: &crate::content::ContentService,
    picked: Option<PathBuf>,
) -> Result<PackChoice, ErrorDto> {
    let Some(file) = picked else {
        return Ok(PackChoice::Cancelled);
    };
    let preview = mrpack::read(&file).map_err(|e| pack_error(&e))?;
    let sha256 = sha256_of(&file).map_err(|e| pack_error(&e))?;
    let dto = |preview_id: String, p: &mrpack::PackPreview| PackPreviewDto {
        preview_id,
        name: p.name.clone(),
        version_id: p.version_id.clone(),
        game: p.game.clone(),
        loader: p.loader.as_ref().map(loader_dto),
        file_count: u32::try_from(p.file_count()).unwrap_or(u32::MAX),
        total_bytes: p.total_bytes(),
        optional_files: p.optional_files(),
        skipped_server_only: p.skipped_server_only.clone(),
        override_jars: p.override_jars.clone(),
    };
    let id = content
        .store_preview(PackPick {
            file,
            preview: preview.clone(),
            sha256,
        })
        .ok_or_else(crate::content::busy)?;
    Ok(PackChoice::Preview {
        preview: Box::new(dto(id, &preview)),
    })
}

fn progress_sink(out: OpOut<PackEvent>) -> ProgressSink {
    Arc::new(move |p| {
        let event = match p {
            Progress::Downloading {
                what: Transfer::Content,
                count,
            } => PackEvent::Downloading {
                count: u32::try_from(count).unwrap_or(u32::MAX),
            },
            Progress::Downloaded {
                what: Transfer::Content,
            } => PackEvent::Downloaded,
            Progress::Notice { kind, params } => PackEvent::Notice {
                key: kind.into(),
                params: notice_params(params),
            },
            _ => return,
        };
        out.progress(event);
    })
}

/// Sends `Failed` if the task ends without its terminal event (a panic).
struct EndGuard(OpOut<PackEvent>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.end(PackEvent::Failed {
            error: internal("the import task ended without a result"),
        });
    }
}

/// Imports the pack of a preview of this session as an operation and returns its id at once;
/// `sink` gets `started` first. `include_optional` names optional files of the preview to fetch
/// too. The preview is used up when the import starts.
pub async fn install(
    state: &AppState,
    preview_id: String,
    include_optional: Vec<String>,
    sink: EventSink<PackEvent>,
) -> Result<OperationId, ErrorDto> {
    let pick = state
        .content
        .peek_preview(&preview_id)
        .ok_or_else(|| invalid("previewId"))?;
    // Only optional files the preview offered, each once.
    let offered = pick.preview.optional_files();
    let mut seen = std::collections::HashSet::new();
    if include_optional
        .iter()
        .any(|p| !offered.contains(p) || !seen.insert(p.as_str()))
    {
        return Err(invalid("includeOptional"));
    }
    // Held by the import until it ended: lists, creates, deletes, starts and content operations
    // wait, so nobody sees or touches the half-made instance.
    let instances = state.instance_lock.clone().lock_owned().await;
    // Before the preview is taken: refused while the app closes, the preview stays.
    let (op, cancel, guard) = state
        .content
        .register(ContentOp::Pack)
        .ok_or_else(crate::content::busy)?;
    let pick = state
        .content
        .take_preview(&preview_id)
        .ok_or_else(|| invalid("previewId"))?;
    let (out, _forwarder) = OpOut::new(sink);
    out.progress(PackEvent::Started { op });
    let (paths, trasher, events, selected) = (
        state.paths.clone(),
        state.trasher.clone(),
        state.events.clone(),
        state.settings.get().selected_instance,
    );
    tokio::spawn(async move {
        let end = EndGuard(out.clone());
        let file = pick.file.clone();
        // The file as it is now must be the one the user confirmed.
        let same = blocking(move || sha256_of(&file)).await;
        let event = match same {
            Ok(Ok(hash)) if hash == pick.sha256 => {
                let trash = move |p: &Path| trasher(p);
                let imported = mrpack::install(
                    &paths,
                    &pick.preview,
                    &pick.file,
                    &include_optional,
                    &http_client(),
                    &trash,
                    progress_sink(out.clone()),
                    &cancel,
                    unix_now(),
                )
                .await;
                match imported {
                    Ok(instance) => PackEvent::Imported {
                        instance: ready_dto(&instance, selected.as_deref()),
                    },
                    Err(Error::Cancelled) => PackEvent::Cancelled,
                    Err(e) => PackEvent::Failed {
                        error: pack_error(&e),
                    },
                }
            }
            Ok(Ok(_)) => PackEvent::Failed {
                error: error_dto(&Error::PackInvalid(
                    "the modpack file changed since it was read".into(),
                )),
            },
            Ok(Err(e)) => PackEvent::Failed {
                error: pack_error(&e),
            },
            Err(error) => PackEvent::Failed { error },
        };
        drop((guard, instances));
        if matches!(event, PackEvent::Imported { .. }) {
            events.emit(AppEvent::DataChanged {
                scope: DataScope::Instances,
            });
        }
        end.0.end(event);
    });
    Ok(op)
}

/// `true` if the import was running and is asked to stop; it ends with `cancelled` and its
/// folder goes to the Recycle Bin.
pub fn cancel(state: &AppState, op: OperationId) -> bool {
    state.content.cancel(op, ContentOp::Pack)
}

/// Forgets a preview; `false` when the id is unknown (or used or expired).
pub fn discard(state: &AppState, preview_id: &str) -> bool {
    state.content.take_preview(preview_id).is_some()
}

/// "Import modpack": the Windows file dialog, opened here and owned by the app window, then the
/// preview. Takes no path: the web view cannot name the file. `busy` while a dialog is open.
#[tauri::command]
pub async fn pack_choose<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> Result<PackChoice, ErrorDto> {
    use tauri_plugin_dialog::DialogExt;
    let Some(claim) = state.pack_dialog.try_claim() else {
        return Err(ErrorDto {
            code: ErrorCode::Busy,
            params: BTreeMap::new(),
            action: None,
            detail: "a modpack file dialog is already open".to_string(),
        });
    };
    let picked = match e2e_pick(state.paths.root()) {
        Some(path) => Some(path),
        None => {
            let dialog = window
                .dialog()
                .file()
                .set_parent(&window)
                .add_filter("Modrinth modpack", &["mrpack"]);
            blocking(move || dialog.blocking_pick_file().and_then(|f| f.into_path().ok())).await?
        }
    };
    // Reading the zip is file work: off the async worker.
    let content = state.content.clone();
    blocking(move || {
        let _claim = claim;
        preview_on(&content, picked)
    })
    .await?
}

#[tauri::command]
pub async fn pack_install(
    state: State<'_, AppState>,
    preview_id: String,
    include_optional: Vec<String>,
    channel: Channel<PackEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<PackEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    install(&state, preview_id, include_optional, sink).await
}

#[tauri::command]
pub fn pack_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(cancel(&state, op))
}

#[tauri::command]
pub fn pack_discard(state: State<'_, AppState>, preview_id: String) -> Result<bool, ErrorDto> {
    Ok(discard(&state, &preview_id))
}

#[cfg(test)]
mod tests;
