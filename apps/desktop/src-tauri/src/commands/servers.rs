//! Server lists (`hengst_core::servers`): `servers_list`, `servers_favorites`, `servers_ping`,
//! `servers_ping_cancel`, `server_favorite_add`, `server_favorite_remove` and `play_join`.
//!
//! Security notes (the web view is untrusted input, so is everything a server or a `servers.dat`
//! says):
//! - The web view names an instance by its id and a server by the address string a list gave it.
//!   A ping or a join takes only an address that is, character for character, an entry the user
//!   sees: a shown entry of the instance's `servers.dat` (never a hidden one) or a launcher
//!   favorite. Anything else is `serverNotFound` before a connection is made. Only adding a
//!   favorite takes a new address, and that one is only stored, not contacted.
//! - Nothing here pings by itself: a round is one call of the web view (it calls when its dialog
//!   opens and when the user asks). A round takes at most `MAX_ROUND` addresses, and at most
//!   `MAX_PARALLEL` pings run at once across all rounds of the app (one semaphore). Each address
//!   is pinged once per round; the core's time and size limits apply to each.
//! - A ping answer travels as plain text as the core cleaned it. The favicon is checked again
//!   (PNG signature, at most 64 KiB) before it becomes a `data:` URL; else there is none.
//! - A join goes through the normal start (`play::play_join`: account, run lock, one game at a
//!   time) with the core's join arguments as separate arguments.

use crate::accounts::{internal, OpOut};
use crate::content::{blocking, invalid, load_instance};
use crate::dto::accounts::OperationId;
use crate::dto::error::ErrorDto;
use crate::dto::play::PlayEvent;
use crate::dto::servers::{PingEvent, ServerDto, ServerStatusDto};
use crate::error::{error_dto, instance_id_error};
use crate::events::EventSink;
use crate::state::AppState;
use hengst_core::paths::Paths;
use hengst_core::process::CancelFlag;
use hengst_core::servers::{self, Address, PingResult, Server, MAX_FAVICON_BYTES};
use hengst_core::Error;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::State;
use tokio::sync::Semaphore;

/// Pings at the same time, app-wide.
pub const MAX_PARALLEL: usize = 4;
/// Addresses in one round.
pub const MAX_ROUND: usize = 40;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The ping rounds of the app: the slots all of them share and the cancel flag of each.
pub struct PingService {
    slots: Arc<Semaphore>,
    rounds: Mutex<HashMap<OperationId, CancelFlag>>,
    last: AtomicU64,
}

impl Default for PingService {
    fn default() -> Self {
        PingService {
            slots: Arc::new(Semaphore::new(MAX_PARALLEL)),
            rounds: Mutex::default(),
            last: AtomicU64::new(0),
        }
    }
}

impl PingService {
    fn rounds(&self) -> std::sync::MutexGuard<'_, HashMap<OperationId, CancelFlag>> {
        self.rounds.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Standard base64 with padding (the favicon's `data:` URL, the skin textures').
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ABC[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The web view's form of a ping answer. The favicon is checked again here: a PNG of at most
/// 64 KiB, else none.
fn status_dto(r: PingResult) -> ServerStatusDto {
    let favicon = r
        .favicon
        .filter(|png| png.len() <= MAX_FAVICON_BYTES && png.starts_with(PNG_SIGNATURE))
        .map(|png| format!("data:image/png;base64,{}", base64(&png)));
    ServerStatusDto {
        version: r.version,
        online: r.online,
        max: r.max,
        players: r.players,
        motd: r.motd,
        favicon,
        latency_ms: r.latency_ms,
    }
}

fn server_dto(s: Server) -> ServerDto {
    ServerDto {
        valid: s.address.parse::<Address>().is_ok(),
        name: s.name,
        address: s.address,
    }
}

/// The addresses the user sees for this instance: its shown `servers.dat` entries and the
/// favorites. A list that cannot be read adds nothing.
fn shown_addresses(paths: &Paths, instance: &str) -> Vec<String> {
    let listed = servers::list(paths, instance)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.hidden);
    let favorites = servers::favorites(paths).unwrap_or_default();
    listed.chain(favorites).map(|s| s.address).collect()
}

/// `addresses` as connectable addresses, each one a shown entry of the instance's lists.
async fn known(
    state: &AppState,
    instance: &str,
    addresses: Vec<String>,
) -> Result<Vec<(String, Address)>, ErrorDto> {
    load_instance(state, instance).await?;
    let (paths, id) = (state.paths.clone(), instance.to_string());
    let shown = blocking(move || shown_addresses(&paths, &id)).await?;
    addresses
        .into_iter()
        .map(|a| {
            if !shown.contains(&a) {
                return Err(error_dto(&Error::ServerNotFound { address: a }));
            }
            let parsed = a.parse::<Address>().map_err(|e| error_dto(&e))?;
            Ok((a, parsed))
        })
        .collect()
}

/// The instance's `servers.dat` in the game's order, without the entries the game hides.
pub async fn list(state: &AppState, instance: String) -> Result<Vec<ServerDto>, ErrorDto> {
    let (paths, id) = (state.paths.clone(), instance.clone());
    let found = blocking(move || servers::list(&paths, &id))
        .await?
        .map_err(|e| instance_id_error(&e, &instance))?;
    Ok(found
        .into_iter()
        .filter(|s| !s.hidden)
        .map(server_dto)
        .collect())
}

/// The launcher's favorites, in the order they were added.
pub async fn favorites(state: &AppState) -> Result<Vec<ServerDto>, ErrorDto> {
    let paths = state.paths.clone();
    let found = blocking(move || servers::favorites(&paths))
        .await?
        .map_err(|e| error_dto(&e))?;
    Ok(found.into_iter().map(server_dto).collect())
}

/// Pings `addresses` (each a shown entry of the instance's lists, at most `MAX_ROUND`) and
/// returns the round's id at once; `sink` gets one answer per address, then `done`.
pub async fn ping(
    state: &AppState,
    instance: String,
    addresses: Vec<String>,
    sink: EventSink<PingEvent>,
) -> Result<OperationId, ErrorDto> {
    if addresses.is_empty() || addresses.len() > MAX_ROUND {
        return Err(invalid("addresses"));
    }
    let mut unique: Vec<String> = Vec::with_capacity(addresses.len());
    for a in addresses {
        if !unique.contains(&a) {
            unique.push(a);
        }
    }
    let targets = known(state, &instance, unique).await?;
    let service = state.pings.clone();
    let op = OperationId(service.last.fetch_add(1, Ordering::SeqCst) + 1);
    let cancel = CancelFlag::new();
    service.rounds().insert(op, cancel.clone());
    let (out, _forwarder) = OpOut::new(sink);
    tokio::spawn(async move {
        let mut running = tokio::task::JoinSet::new();
        // In list order, each one only once a slot is free.
        for (shown, address) in targets {
            let Ok(slot) = service.slots.clone().acquire_owned().await else {
                break;
            };
            if cancel.is_cancelled() {
                break;
            }
            let out = out.clone();
            running.spawn(async move {
                let _slot = slot;
                out.progress(match servers::ping(&address).await {
                    Ok(r) => PingEvent::Answered {
                        address: shown,
                        status: status_dto(r),
                    },
                    Err(e) => PingEvent::Failed {
                        address: shown,
                        error: error_dto(&e),
                    },
                });
            });
        }
        while running.join_next().await.is_some() {}
        service.rounds().remove(&op);
        out.end(PingEvent::Done);
    });
    Ok(op)
}

/// `true` if the round was running: the addresses not yet pinged are left out; it ends with
/// `done`.
pub fn ping_cancel(state: &AppState, op: OperationId) -> bool {
    match state.pings.rounds().get(&op) {
        Some(cancel) => {
            cancel.cancel();
            true
        }
        None => false,
    }
}

/// Adds a launcher favorite (an address already there is returned as it is). The address is
/// stored, not contacted.
pub async fn favorite_add(
    state: &AppState,
    name: String,
    address: String,
) -> Result<ServerDto, ErrorDto> {
    let address: Address = address.parse().map_err(|e| error_dto(&e))?;
    let paths = state.paths.clone();
    let added = blocking(move || servers::add_favorite(&paths, &name, &address))
        .await?
        .map_err(|e| error_dto(&e))?;
    Ok(server_dto(added))
}

/// Removes a launcher favorite; the instances' `servers.dat` stay as they are.
pub async fn favorite_remove(state: &AppState, address: String) -> Result<(), ErrorDto> {
    let address: Address = address.parse().map_err(|e| error_dto(&e))?;
    let paths = state.paths.clone();
    blocking(move || servers::remove_favorite(&paths, &address))
        .await?
        .map(|_| ())
        .map_err(|e| error_dto(&e))
}

/// Starts the instance and joins `address` (a shown entry of its lists) right after the start.
pub async fn join(
    state: &AppState,
    instance: String,
    address: String,
    sink: EventSink<PlayEvent>,
) -> Result<OperationId, ErrorDto> {
    let (_, address) = known(state, &instance, vec![address])
        .await?
        .pop()
        .ok_or_else(|| internal("no address"))?;
    crate::play::play_join(state, instance, address, sink).await
}

#[tauri::command]
pub async fn servers_list(
    state: State<'_, AppState>,
    instance: String,
) -> Result<Vec<ServerDto>, ErrorDto> {
    list(&state, instance).await
}

#[tauri::command]
pub async fn servers_favorites(state: State<'_, AppState>) -> Result<Vec<ServerDto>, ErrorDto> {
    favorites(&state).await
}

#[tauri::command]
pub async fn servers_ping(
    state: State<'_, AppState>,
    instance: String,
    addresses: Vec<String>,
    channel: Channel<PingEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<PingEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    ping(&state, instance, addresses, sink).await
}

#[tauri::command]
pub fn servers_ping_cancel(state: State<'_, AppState>, op: OperationId) -> Result<bool, ErrorDto> {
    Ok(ping_cancel(&state, op))
}

#[tauri::command]
pub async fn server_favorite_add(
    state: State<'_, AppState>,
    name: String,
    address: String,
) -> Result<ServerDto, ErrorDto> {
    favorite_add(&state, name, address).await
}

#[tauri::command]
pub async fn server_favorite_remove(
    state: State<'_, AppState>,
    address: String,
) -> Result<(), ErrorDto> {
    favorite_remove(&state, address).await
}

#[tauri::command]
pub async fn play_join(
    state: State<'_, AppState>,
    instance_id: String,
    address: String,
    channel: Channel<PlayEvent>,
) -> Result<OperationId, ErrorDto> {
    let sink: EventSink<PlayEvent> = Arc::new(move |e| {
        let _ = channel.send(e);
    });
    join(&state, instance_id, address, sink).await
}

#[cfg(test)]
mod tests;
