//! Performance profiles (`crate::profiles`). Security notes are there.

use crate::dto::error::ErrorDto;
use crate::dto::profiles::{ProfileIdDto, ProfilePlanDto, ProfilesDto};
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn profiles_for(
    state: State<'_, AppState>,
    instance: String,
) -> Result<ProfilesDto, ErrorDto> {
    crate::profiles::profiles_for(&state, instance).await
}

#[tauri::command]
pub async fn profile_plan(
    state: State<'_, AppState>,
    instance: String,
    profile: ProfileIdDto,
) -> Result<ProfilePlanDto, ErrorDto> {
    crate::profiles::plan(&state, instance, profile).await
}

#[tauri::command]
pub async fn profile_record(
    state: State<'_, AppState>,
    profile_plan_id: String,
) -> Result<(), ErrorDto> {
    crate::profiles::record(&state, profile_plan_id).await
}
