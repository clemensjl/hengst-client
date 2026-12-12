//! What the web view sees of the server lists: names and addresses as plain text (the address is
//! the handle for ping, join and the favorites), the status a server sent about itself, never a
//! path.

use crate::dto::error::ErrorDto;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One entry of the launcher's favorites or of an instance's `servers.dat`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ServerDto {
    /// Plain text, at most 64 characters.
    pub name: String,
    /// As written in the list (plain text); the argument of `servers_ping`, `play_join` and
    /// `server_favorite_remove`.
    pub address: String,
    /// The address is one the launcher can connect to. An entry of a `servers.dat` that is not is
    /// listed, but it cannot be pinged or joined.
    pub valid: bool,
}

/// What a server said about itself, as plain text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatusDto {
    pub version: Option<String>,
    pub online: Option<u32>,
    pub max: Option<u32>,
    /// A sample of player names (at most 12).
    pub players: Vec<String>,
    /// At most two lines.
    pub motd: Vec<String>,
    /// `data:image/png;base64,…`, only for a checked PNG of at most 64 KiB.
    pub favicon: Option<String>,
    pub latency_ms: u32,
}

/// The answers of one ping round, on its own channel: one `answered` or `failed` per address that
/// was pinged, then `done`. A cancelled round ends with `done` without pinging the rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum PingEvent {
    Answered {
        address: String,
        status: ServerStatusDto,
    },
    Failed {
        address: String,
        error: ErrorDto,
    },
    Done,
}
