//! The content commands: thin wrappers over `crate::content`, which checks every argument.

use crate::dto::accounts::OperationId;
use crate::dto::content::{
    CategoryDto, ContentEvent, ContentQueryDto, ContentVersionDto, InstallPlanDto,
    InstalledItemDto, ProviderDto, RemoveResultDto, SearchResultDto, UpdateCandidateDto,
};
use crate::dto::error::ErrorDto;
use crate::events::EventSink;
use crate::state::AppState;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

fn sink(channel: Channel<ContentEvent>) -> EventSink<ContentEvent> {
    Arc::new(move |e| {
        let _ = channel.send(e);
    })
}

/// One page of hits from one platform for the instance's game version and loader.
#[tauri::command]
pub async fn content_search(
    state: State<'_, AppState>,
    instance: String,
    provider: ProviderDto,
    query: ContentQueryDto,
) -> Result<SearchResultDto, ErrorDto> {
    crate::content::search(&state, instance, provider, query).await
}

#[tauri::command]
pub async fn content_categories(
    state: State<'_, AppState>,
    provider: ProviderDto,
) -> Result<Vec<CategoryDto>, ErrorDto> {
    crate::content::categories(&state, provider).await
}

#[tauri::command]
pub async fn content_versions(
    state: State<'_, AppState>,
    instance: String,
    provider: ProviderDto,
    project: String,
) -> Result<Vec<ContentVersionDto>, ErrorDto> {
    crate::content::versions(&state, instance, provider, project).await
}

#[tauri::command]
pub async fn content_plan_install(
    state: State<'_, AppState>,
    instance: String,
    provider: ProviderDto,
    version: String,
) -> Result<InstallPlanDto, ErrorDto> {
    crate::content::plan_install(&state, instance, provider, version).await
}

/// Starts the install of a plan and returns the operation id at once; `channel` gets `started`
/// first, then progress and one terminal event.
#[tauri::command]
pub async fn content_install(
    state: State<'_, AppState>,
    plan_id: String,
    channel: Channel<ContentEvent>,
) -> Result<OperationId, ErrorDto> {
    crate::content::install(&state, plan_id, sink(channel)).await
}

#[tauri::command]
pub async fn content_list(
    state: State<'_, AppState>,
    instance: String,
) -> Result<Vec<InstalledItemDto>, ErrorDto> {
    crate::content::list(&state, instance).await
}

#[tauri::command]
pub async fn content_set_enabled(
    state: State<'_, AppState>,
    instance: String,
    file: String,
    enabled: bool,
) -> Result<(), ErrorDto> {
    crate::content::set_enabled(&state, instance, file, enabled).await
}

#[tauri::command]
pub async fn content_remove(
    state: State<'_, AppState>,
    instance: String,
    files: Vec<String>,
) -> Result<RemoveResultDto, ErrorDto> {
    crate::content::remove(&state, instance, files).await
}

#[tauri::command]
pub async fn content_updates_check(
    state: State<'_, AppState>,
    instance: String,
) -> Result<Vec<UpdateCandidateDto>, ErrorDto> {
    crate::content::updates_check(&state, instance).await
}

#[tauri::command]
pub async fn content_updates_apply(
    state: State<'_, AppState>,
    instance: String,
    file_names: Vec<String>,
    channel: Channel<ContentEvent>,
) -> Result<OperationId, ErrorDto> {
    crate::content::updates_apply(&state, instance, file_names, sink(channel)).await
}

/// `true` if the operation was running and is asked to stop.
#[tauri::command]
pub fn content_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(crate::content::cancel(&state, op))
}
