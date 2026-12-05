//! Measuring from the app (`crate::bench`). Security notes are there.

use crate::dto::accounts::OperationId;
use crate::dto::bench::{BenchEvent, BenchOfferDto};
use crate::dto::error::ErrorDto;
use crate::dto::profiles::ProfileIdDto;
use crate::events::EventSink;
use crate::state::AppState;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

#[tauri::command]
pub async fn bench_offer(
    state: State<'_, AppState>,
    instance: String,
) -> Result<BenchOfferDto, ErrorDto> {
    crate::bench::offer(&state, instance).await
}

#[tauri::command]
pub async fn bench_start(
    state: State<'_, AppState>,
    instance: String,
    profiles: Vec<ProfileIdDto>,
    runs: u32,
    channel: Channel<BenchEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<BenchEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    crate::bench::start(&state, instance, profiles, runs, sink).await
}

#[tauri::command]
pub fn bench_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(crate::bench::cancel(&state, op))
}
