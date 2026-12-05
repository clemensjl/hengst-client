//! The Hengst mod (`crate::companion`). Security notes are there.

use crate::dto::companion::{CompanionOfferDto, CompanionPlanDto, CompanionStatusDto};
use crate::dto::error::ErrorDto;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn companion_offer(state: State<'_, AppState>) -> Result<CompanionOfferDto, ErrorDto> {
    crate::companion::offer(&state)
}

#[tauri::command]
pub async fn companion_status(
    state: State<'_, AppState>,
    instance: String,
) -> Result<CompanionStatusDto, ErrorDto> {
    crate::companion::status(&state, instance).await
}

#[tauri::command]
pub async fn companion_plan(
    state: State<'_, AppState>,
    instance: String,
) -> Result<CompanionPlanDto, ErrorDto> {
    crate::companion::plan(&state, instance).await
}
