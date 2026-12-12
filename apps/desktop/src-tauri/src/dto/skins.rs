//! What the web view sees of an account's skin and capes: the arm model, ids, cape names as plain
//! text and textures as checked `data:` URLs. Never a token, a texture address or a path.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The arm model of a skin: classic arms are 4 pixels wide, slim ones 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SkinVariantDto {
    Classic,
    Slim,
}

/// The skin the account shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkinDto {
    pub variant: SkinVariantDto,
    /// `data:image/png;base64,…` of a checked PNG of 64 x 64 or 64 x 32 pixels; `None` when the
    /// texture could not be loaded or checked.
    pub texture: Option<String>,
}

/// One cape the account owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CapeDto {
    /// The argument of `cape_show`.
    pub id: String,
    /// Plain text, at most 32 characters.
    pub alias: Option<String>,
    pub active: bool,
    /// `data:image/png;base64,…` of a checked PNG of 64 x 32 pixels, or `None`.
    pub texture: Option<String>,
}

/// The answer of `skins_profile` and of every change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkinProfileDto {
    /// The player name.
    pub name: String,
    /// `None`: the account shows the game's default skin.
    pub skin: Option<SkinDto>,
    pub capes: Vec<CapeDto>,
}

/// A skin file the user picked, checked and kept in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkinPickDto {
    /// The argument of `skin_upload`: random, this app run only, for 30 minutes.
    pub preview_id: String,
    /// `data:image/png;base64,…` of the checked bytes that would be uploaded.
    pub texture: String,
    pub width: u32,
    pub height: u32,
}

/// The answer of `skin_choose`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SkinChoice {
    /// The dialog was closed without a file.
    Cancelled,
    Picked {
        pick: SkinPickDto,
    },
}
