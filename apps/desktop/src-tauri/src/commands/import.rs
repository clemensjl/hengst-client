//! Importing an instance from another launcher (Prism Launcher, MultiMC, the CurseForge app, the
//! official launcher, any game folder): `import_choose` opens the folder dialog in Rust and keeps
//! the folder under a random source id, `import_preview` reads it as the core does and keeps the
//! result under a random preview id, `import_start` copies it into a new instance as a cancellable
//! operation, `import_cancel` stops that, `import_discard` forgets a source and its previews.
//!
//! Security notes (the web view is untrusted input):
//! - The web view never names a folder: the path comes only from the native dialog opened here (in
//!   an `e2e` build from `<root>/e2e-pick.txt`, which no other build reads, `packs::e2e_pick`) and
//!   stays in Rust. The web view gets ids: 128 random bits, this app run only, for 30 minutes, at
//!   most 8 sources and 8 previews kept; a preview works once.
//! - A profile of the official launcher must be one of the ids the source listed; a game version
//!   must be in the version list and a loader build in the loader service's list, as when
//!   creating an instance. A Prism folder is never read as a plain folder (its game files lie one
//!   level down; that folder is chosen itself).
//! - The preview shows the game folder as text (the user checks what is copied); it never comes
//!   back. Skipped names and the folder are shown without control characters and cut.
//! - The core reads the source again before it copies and refuses when it changed. The import
//!   holds `AppState::instance_lock` until it ended; any error or a cancel sends the new folder to
//!   the Recycle Bin (core). Cancelling sets the flag, it never aborts the task.
//! - Errors go through `error_dto` (no user path: the core's import texts name no path).

use crate::accounts::{internal, OpOut};
use crate::commands::instances::{known_game, loader_dto, ready_dto};
use crate::commands::packs::e2e_pick;
use crate::content::{blocking, invalid, random_id, ContentOp};
use crate::dto::accounts::OperationId;
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::dto::import::{
    ImportChoice, ImportDroppedDto, ImportEvent, ImportFormatDto, ImportPreviewDto, ImportSkipDto,
    ImportSkipReasonDto, ImportSourceDto, OfficialProfileDto,
};
use crate::dto::instances::LoaderRequestDto;
use crate::error::error_dto;
use crate::events::{AppEvent, DataScope, EventSink};
use crate::state::AppState;
use hengst_core::auth::unix_now;
use hengst_core::download::http_client;
use hengst_core::import::{self, Dropped, Format, ImportPreview, SkipReason, Source};
use hengst_core::instances::InstanceLoader;
use hengst_core::loaders::{list_versions, pick_version, LoaderKind};
use hengst_core::Error;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{Runtime, State, WebviewWindow};

/// How long a source or a preview stays valid, and how many of each are kept.
const TTL: Duration = Duration::from_secs(30 * 60);
pub(crate) const MAX_KEPT: usize = 8;
/// Characters of a skipped path the web view gets; of the game folder.
const MAX_PATH: usize = 300;
const MAX_DIR: usize = 1024;

/// A folder the user chose: its format, and for the official launcher the profile ids it listed.
#[derive(Clone)]
struct SourcePick {
    dir: PathBuf,
    format: Format,
    profiles: Vec<String>,
}

/// A preview of a source, with what the core needs to import it.
#[derive(Clone)]
struct PreviewPick {
    source_id: String,
    source: Source,
    preview: ImportPreview,
}

#[derive(Default)]
struct Inner {
    sources: HashMap<String, (SourcePick, Instant)>,
    previews: HashMap<String, (PreviewPick, Instant)>,
}

/// The chosen folders and their previews of this app run. Paths never leave it.
#[derive(Default)]
pub struct ImportStore {
    inner: Mutex<Inner>,
}

/// Keeps `value` under a new random id; expired entries go, and at most `MAX_KEPT` stay (the
/// oldest goes first).
fn keep<T>(map: &mut HashMap<String, (T, Instant)>, value: T) -> String {
    let now = Instant::now();
    map.retain(|_, (_, at)| now.duration_since(*at) < TTL);
    while map.len() >= MAX_KEPT {
        let oldest = map
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(k, _)| k.clone());
        match oldest {
            Some(k) => map.remove(&k),
            None => break,
        };
    }
    let id = random_id();
    map.insert(id.clone(), (value, now));
    id
}

fn fresh<T: Clone>(map: &HashMap<String, (T, Instant)>, id: &str) -> Option<T> {
    match map.get(id) {
        Some((value, at)) if at.elapsed() < TTL => Some(value.clone()),
        _ => None,
    }
}

impl ImportStore {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn keep_source(&self, pick: SourcePick) -> String {
        keep(&mut self.lock().sources, pick)
    }

    fn source(&self, id: &str) -> Option<SourcePick> {
        fresh(&self.lock().sources, id)
    }

    /// `None` when the source was discarded meanwhile.
    fn keep_preview(&self, pick: PreviewPick) -> Option<String> {
        let mut inner = self.lock();
        fresh(&inner.sources, &pick.source_id)?;
        Some(keep(&mut inner.previews, pick))
    }

    fn has_preview(&self, id: &str) -> bool {
        fresh(&self.lock().previews, id).is_some()
    }

    /// Takes the preview out: an id works once.
    fn take_preview(&self, id: &str) -> Option<PreviewPick> {
        self.lock()
            .previews
            .remove(id)
            .filter(|(_, at)| at.elapsed() < TTL)
            .map(|(pick, _)| pick)
    }

    /// Forgets a source and every preview of it; `false` when the id is unknown or expired.
    fn discard(&self, source_id: &str) -> bool {
        let mut inner = self.lock();
        inner
            .previews
            .retain(|_, (pick, _)| pick.source_id != source_id);
        inner
            .sources
            .remove(source_id)
            .is_some_and(|(_, at)| at.elapsed() < TTL)
    }
}

/// Foreign text for the web view: control characters replaced, at most `max` characters.
fn plain_max(text: &str, max: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
        .take(max)
        .collect()
}

/// A skipped path as the web view gets it.
pub(crate) fn plain(text: &str) -> String {
    plain_max(text, MAX_PATH)
}

/// The last part of the chosen folder without control and bidi characters, at most 64
/// characters; a drive root is named as it is.
pub(crate) fn folder_label(dir: &Path) -> String {
    let name: String = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
        })
        .collect();
    let name: String = name.trim().chars().take(64).collect();
    if name.is_empty() {
        plain_max(&dir.to_string_lossy(), 64)
    } else {
        name
    }
}

fn format_dto(format: Format) -> ImportFormatDto {
    match format {
        Format::Prism => ImportFormatDto::Prism,
        Format::CurseForge => ImportFormatDto::CurseForge,
        Format::Official => ImportFormatDto::Official,
        Format::Folder => ImportFormatDto::Folder,
    }
}

fn preview_dto(preview_id: String, p: &ImportPreview) -> ImportPreviewDto {
    ImportPreviewDto {
        preview_id,
        format: format_dto(p.format),
        name: p.name.clone(),
        game: p.game.clone(),
        loader: p.loader.as_ref().map(loader_dto),
        memory_mb: p.memory_mb,
        game_dir: plain_max(&p.game_dir.to_string_lossy(), MAX_DIR),
        files: p.files,
        bytes: p.bytes,
        skipped: p
            .skipped
            .iter()
            .map(|s| ImportSkipDto {
                path: plain(&s.path),
                reason: match s.reason {
                    SkipReason::Link => ImportSkipReasonDto::Link,
                    SkipReason::Excluded => ImportSkipReasonDto::Excluded,
                    SkipReason::Unsafe => ImportSkipReasonDto::Unsafe,
                    SkipReason::Special => ImportSkipReasonDto::Special,
                },
            })
            .collect(),
        dropped: p
            .dropped
            .iter()
            .map(|d| match d {
                Dropped::JvmArgs => ImportDroppedDto::JvmArgs,
                Dropped::JavaPath => ImportDroppedDto::JavaPath,
                Dropped::Memory => ImportDroppedDto::Memory,
            })
            .collect(),
    }
}

/// Recognizes the picked folder and keeps it under a new source id. `None` (the dialog was
/// closed) is `Cancelled`. Blocking: call it on a blocking thread.
pub fn choose_from(state: &AppState, picked: Option<PathBuf>) -> Result<ImportChoice, ErrorDto> {
    choose_on(&state.imports, picked)
}

fn choose_on(store: &ImportStore, picked: Option<PathBuf>) -> Result<ImportChoice, ErrorDto> {
    let Some(dir) = picked else {
        return Ok(ImportChoice::Cancelled);
    };
    // No metadata file the core knows: any game folder (also a missing one, which the preview
    // then refuses).
    let format = import::detect(&dir).unwrap_or(Format::Folder);
    let profiles = if format == Format::Official {
        import::official_profiles(&dir).map_err(|e| error_dto(&e))?
    } else {
        Vec::new()
    };
    let source_id = store.keep_source(SourcePick {
        dir: dir.clone(),
        format,
        profiles: profiles.iter().map(|p| p.id.clone()).collect(),
    });
    Ok(ImportChoice::Source {
        source: Box::new(ImportSourceDto {
            source_id,
            format: format_dto(format),
            folder_name: folder_label(&dir),
            profiles: profiles
                .into_iter()
                .map(|p| OfficialProfileDto {
                    id: p.id,
                    name: p.name,
                    version: p.version,
                })
                .collect(),
        }),
    })
}

/// A plain game folder with a game version and loader checked as when creating an instance: the
/// version list knows the game, the loader service the build (the recommended one when none is
/// named). That is one request to the loader service.
async fn folder_source(
    state: &AppState,
    dir: PathBuf,
    game: String,
    loader: Option<LoaderRequestDto>,
) -> Result<Source, ErrorDto> {
    known_game(state, &game).await?;
    let loader = match loader {
        None => None,
        Some(l) => {
            let kind = LoaderKind::from(l.kind);
            let list = list_versions(&http_client(), &state.endpoints.loaders, kind, &game)
                .await
                .map_err(|e| error_dto(&e))?;
            let picked = pick_version(&list, l.version.as_deref(), kind, &game)
                .map_err(|e| error_dto(&e))?;
            Some(InstanceLoader {
                kind,
                version: Some(picked.id.clone()),
            })
        }
    };
    Ok(Source::Folder { dir, game, loader })
}

/// Reads a source of this session and keeps the result under a new preview id. `profile` only
/// for the official launcher; `game` (and `loader`) for a plain folder, or for a CurseForge or
/// official folder taken as a plain one (their metadata files are not copied).
pub async fn preview(
    state: &AppState,
    source_id: String,
    profile: Option<String>,
    game: Option<String>,
    loader: Option<LoaderRequestDto>,
) -> Result<ImportPreviewDto, ErrorDto> {
    let pick = state
        .imports
        .source(&source_id)
        .ok_or_else(|| invalid("sourceId"))?;
    let has_loader = loader.is_some();
    let no_loader = |src: Source| {
        if has_loader {
            Err(invalid("loader"))
        } else {
            Ok(src)
        }
    };
    let dir = pick.dir.clone();
    let src = match (pick.format, profile, game) {
        (Format::Official, Some(p), None) => {
            if !pick.profiles.contains(&p) {
                return Err(invalid("profile"));
            }
            no_loader(Source::Official { dir, profile: p })?
        }
        (_, Some(_), _) => return Err(invalid("profile")),
        (Format::Prism, None, Some(_)) => return Err(invalid("game")),
        (_, None, Some(game)) => folder_source(state, dir, game, loader).await?,
        (Format::Folder, None, None) => return Err(invalid("game")),
        (Format::Official, None, None) => return Err(invalid("profile")),
        (Format::Prism, None, None) => no_loader(Source::Prism(dir))?,
        (Format::CurseForge, None, None) => no_loader(Source::CurseForge(dir))?,
    };
    let (paths, checked) = (state.paths.clone(), src.clone());
    let read = blocking(move || import::preview(&paths, &checked))
        .await?
        .map_err(|e| error_dto(&e))?;
    let preview_id = state
        .imports
        .keep_preview(PreviewPick {
            source_id,
            source: src,
            preview: read.clone(),
        })
        .ok_or_else(|| invalid("sourceId"))?;
    Ok(preview_dto(preview_id, &read))
}

/// Sends `Failed` if the task ends without its terminal event (a panic).
struct EndGuard(OpOut<ImportEvent>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.end(ImportEvent::Failed {
            error: internal("the import task ended without a result"),
        });
    }
}

/// Copies the source of a preview of this session into a new instance as an operation and
/// returns its id at once; `sink` gets `started` first. The preview is used up when it starts.
pub async fn start(
    state: &AppState,
    preview_id: String,
    sink: EventSink<ImportEvent>,
) -> Result<OperationId, ErrorDto> {
    if !state.imports.has_preview(&preview_id) {
        return Err(invalid("previewId"));
    }
    // Held by the import until it ended: lists, creates, deletes, starts and content operations
    // wait, so nobody sees or touches the half-made instance.
    let instances = state.instance_lock.clone().lock_owned().await;
    // Before the preview is taken: refused while the app closes, the preview stays.
    let (op, cancel, guard) = state
        .content
        .register(ContentOp::Import)
        .ok_or_else(crate::content::busy)?;
    let pick = state
        .imports
        .take_preview(&preview_id)
        .ok_or_else(|| invalid("previewId"))?;
    let (out, _forwarder) = OpOut::new(sink);
    out.progress(ImportEvent::Started { op });
    let (paths, trasher, events, selected) = (
        state.paths.clone(),
        state.trasher.clone(),
        state.events.clone(),
        state.settings.get().selected_instance,
    );
    tokio::spawn(async move {
        let end = EndGuard(out.clone());
        let done = blocking(move || {
            import::import(
                &paths,
                &pick.source,
                &pick.preview,
                &*trasher,
                &cancel,
                unix_now(),
            )
        })
        .await;
        let event = match done {
            Ok(Ok(instance)) => ImportEvent::Imported {
                instance: ready_dto(&instance, selected.as_deref()),
            },
            Ok(Err(Error::Cancelled)) => ImportEvent::Cancelled,
            Ok(Err(e)) => ImportEvent::Failed {
                error: error_dto(&e),
            },
            Err(error) => ImportEvent::Failed { error },
        };
        drop((guard, instances));
        if matches!(event, ImportEvent::Imported { .. }) {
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
    state.content.cancel(op, ContentOp::Import)
}

/// Forgets a source and its previews; `false` when the id is unknown (or expired).
pub fn discard(state: &AppState, source_id: &str) -> bool {
    state.imports.discard(source_id)
}

/// "From another launcher…", "Choose folder…": the Windows folder dialog, opened here and owned
/// by the app window, then the recognition. Takes no path: the web view cannot name the folder.
/// `busy` while a folder dialog is open.
#[tauri::command]
pub async fn import_choose<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> Result<ImportChoice, ErrorDto> {
    use tauri_plugin_dialog::DialogExt;
    let Some(claim) = state.import_dialog.try_claim() else {
        return Err(ErrorDto {
            code: ErrorCode::Busy,
            params: BTreeMap::new(),
            action: None,
            detail: "a folder dialog is already open".to_string(),
        });
    };
    let picked = match e2e_pick(state.paths.root()) {
        Some(path) => Some(path),
        None => {
            let dialog = window.dialog().file().set_parent(&window);
            blocking(move || {
                dialog
                    .blocking_pick_folder()
                    .and_then(|f| f.into_path().ok())
            })
            .await?
        }
    };
    // Reading the launcher's profiles is file work: off the async worker.
    let store = state.imports.clone();
    blocking(move || {
        let _claim = claim;
        choose_on(&store, picked)
    })
    .await?
}

#[tauri::command]
pub async fn import_preview(
    state: State<'_, AppState>,
    source_id: String,
    profile: Option<String>,
    game: Option<String>,
    loader: Option<LoaderRequestDto>,
) -> Result<ImportPreviewDto, ErrorDto> {
    preview(&state, source_id, profile, game, loader).await
}

#[tauri::command]
pub async fn import_start(
    state: State<'_, AppState>,
    preview_id: String,
    channel: Channel<ImportEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<ImportEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    start(&state, preview_id, sink).await
}

#[tauri::command]
pub fn import_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(cancel(&state, op))
}

#[tauri::command]
pub fn import_discard(state: State<'_, AppState>, source_id: String) -> Result<bool, ErrorDto> {
    Ok(discard(&state, &source_id))
}

#[cfg(test)]
mod tests;
