//! Skins and capes of a signed-in Microsoft account (`hengst_core::auth::skins`):
//! `skins_profile`, `skin_choose`, `skin_upload`, `skin_reset`, `cape_show` and `cape_hide`.
//!
//! Not checked against the real service yet (no approved Microsoft sign-in): tested against
//! mocked answers only.
//!
//! Security notes (the web view is untrusted input, so is everything the services send):
//! - The web view names an account by the id `accounts_list` gave it (its UUID). Rust looks up
//!   the stored entry with exactly that UUID, renews its login like a start does and reads the
//!   token itself (`Accounts::skins_account`); the token goes only into the `Authorization`
//!   header of the core's profile client and never into a DTO, a log line or an error text.
//! - The web view never names a file: the path comes only from the native dialog opened here (in
//!   an `e2e` build from `<root>/e2e-pick.txt`, `packs::e2e_pick`) and stays in Rust. The file is
//!   read once and checked by the core (`SkinFile::read`: no link, PNG signature and IHDR, 64 x 64
//!   or 64 x 32 pixels, at most 24 KiB); the preview shows exactly those bytes and the upload
//!   sends exactly them, under a random preview id (this app run, 30 minutes, at most 8 kept).
//! - Textures: only the URLs the core let through (under `TEXTURES_PREFIX`) are fetched, the
//!   active skin and at most `MAX_CAPE_TEXTURES` capes, by a client of their own with no token,
//!   no redirects and https only (a test's loopback base aside). An answer is read up to
//!   `MAX_TEXTURE_BYTES` and must be a PNG of the kind's size; then it becomes a `data:` URL (the
//!   web view's CSP allows no other image source). A texture that fails in any way is left out.

use crate::commands::packs::e2e_pick;
use crate::commands::servers::base64;
use crate::content::{blocking, invalid, random_id};
use crate::dto::error::{ErrorCode, ErrorDto};
use crate::dto::skins::{
    CapeDto, SkinChoice, SkinDto, SkinPickDto, SkinProfileDto, SkinVariantDto,
};
use crate::error::error_dto;
use crate::events::{AppEvent, DataScope};
use crate::state::{AppState, JavaDialog};
use hengst_core::args::Account;
use hengst_core::auth::skins::{SkinFile, SkinProfile, Skins, Variant, TEXTURES_PREFIX};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{Runtime, State, WebviewWindow};

/// Largest texture read from the texture host.
pub const MAX_TEXTURE_BYTES: usize = 64 * 1024;
/// Cape textures fetched per profile; capes after these are listed without one.
const MAX_CAPE_TEXTURES: usize = 16;
/// Longest path after the texture prefix.
const MAX_TEXTURE_PATH: usize = 256;
const PICK_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_PICKS: usize = 8;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What a texture is for: its allowed sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureKind {
    /// 64 x 64 or 64 x 32 pixels.
    Skin,
    /// 64 x 32 pixels.
    Cape,
}

/// The profile service, the texture host and the picked skin files of the app.
pub struct SkinService {
    /// The base of the profile service (`AuthEndpoints::minecraft`).
    api: String,
    /// Where texture URLs under `TEXTURES_PREFIX` are fetched from: that prefix itself, or a
    /// mock in tests and the `e2e` build.
    textures: String,
    http: reqwest::Client,
    /// "Choose skin file": one dialog at a time.
    pub dialog: JavaDialog,
    picks: Mutex<HashMap<String, (SkinFile, Instant)>>,
}

impl Default for SkinService {
    fn default() -> Self {
        SkinService::new(
            hengst_core::auth::AuthEndpoints::default().minecraft,
            TEXTURES_PREFIX,
        )
    }
}

impl SkinService {
    pub fn new(api: impl Into<String>, textures: impl Into<String>) -> SkinService {
        let textures = textures.into();
        SkinService {
            http: reqwest::Client::builder()
                .user_agent(concat!("HengstClient/", env!("CARGO_PKG_VERSION")))
                // Only the real host is https; a plain base is a mock a test set up.
                .https_only(textures.starts_with("https://"))
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(15))
                .build()
                .expect("static reqwest configuration is valid"),
            api: api.into(),
            textures,
            dialog: JavaDialog::default(),
            picks: Mutex::default(),
        }
    }

    fn picks(&self) -> MutexGuard<'_, HashMap<String, (SkinFile, Instant)>> {
        self.picks.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keeps a checked file under a new random id; expired picks go, at most `MAX_PICKS` stay.
    fn keep(&self, file: SkinFile) -> String {
        let mut picks = self.picks();
        let now = Instant::now();
        picks.retain(|_, (_, at)| now.duration_since(*at) < PICK_TTL);
        while picks.len() >= MAX_PICKS {
            let oldest = picks
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => picks.remove(&k),
                None => break,
            };
        }
        let id = random_id();
        picks.insert(id.clone(), (file, now));
        id
    }

    fn pick(&self, id: &str) -> Option<SkinFile> {
        match self.picks().get(id) {
            Some((file, at)) if at.elapsed() < PICK_TTL => Some(file.clone()),
            _ => None,
        }
    }

    /// The texture behind a profile URL as a `data:` URL, or `None` for any failure.
    async fn texture(&self, url: &str, kind: TextureKind) -> Option<String> {
        let source = texture_source(&self.textures, url)?;
        let mut resp = self.http.get(&source).send().await.ok()?;
        if resp.status().as_u16() != 200 {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.ok()? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_TEXTURE_BYTES {
                return None;
            }
        }
        texture_ok(&bytes, kind).then(|| png_data_url(&bytes))
    }

    /// The web view's form of a profile, with the textures of the active skin and the capes.
    async fn dto(&self, p: SkinProfile) -> SkinProfileDto {
        let skin = match p.skins.into_iter().find(|s| s.active) {
            Some(s) => Some(SkinDto {
                variant: match s.variant {
                    Variant::Classic => SkinVariantDto::Classic,
                    Variant::Slim => SkinVariantDto::Slim,
                },
                texture: match &s.url {
                    Some(url) => self.texture(url, TextureKind::Skin).await,
                    None => None,
                },
            }),
            None => None,
        };
        let mut capes = Vec::with_capacity(p.capes.len());
        for (i, c) in p.capes.into_iter().enumerate() {
            let texture = match &c.url {
                Some(url) if i < MAX_CAPE_TEXTURES => self.texture(url, TextureKind::Cape).await,
                _ => None,
            };
            capes.push(CapeDto {
                id: c.id,
                alias: c.alias,
                active: c.active,
                texture,
            });
        }
        SkinProfileDto {
            name: p.name,
            skin,
            capes,
        }
    }
}

fn png_data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64(bytes))
}

/// Where a profile's texture URL is fetched from: its path after `TEXTURES_PREFIX`, put after
/// `textures_base`. `None` for any other URL and for a path with anything but letters, digits,
/// `-`, `_`, `.` and single `/` inside (no query, no escape, no `..`).
pub fn texture_source(textures_base: &str, url: &str) -> Option<String> {
    let rest = url.strip_prefix(TEXTURES_PREFIX)?;
    let plain = rest
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    let ok = plain
        && !rest.is_empty()
        && rest.len() <= MAX_TEXTURE_PATH
        && !rest.starts_with('/')
        && !rest.contains("//")
        && !rest.split('/').any(|part| part == ".." || part == ".");
    ok.then(|| format!("{textures_base}{rest}"))
}

/// Whether `bytes` (at most `MAX_TEXTURE_BYTES`) is a PNG (signature, then an IHDR chunk of 13
/// bytes) of a size allowed for `kind`. The image data itself is not decoded.
pub fn texture_ok(bytes: &[u8], kind: TextureKind) -> bool {
    if bytes.len() > MAX_TEXTURE_BYTES || !bytes.starts_with(PNG_SIGNATURE) {
        return false;
    }
    let Some(ihdr) = bytes.get(8..24) else {
        return false;
    };
    if ihdr[0..4] != 13u32.to_be_bytes() || &ihdr[4..8] != b"IHDR" {
        return false;
    }
    let width = u32::from_be_bytes([ihdr[8], ihdr[9], ihdr[10], ihdr[11]]);
    let height = u32::from_be_bytes([ihdr[12], ihdr[13], ihdr[14], ihdr[15]]);
    match kind {
        TextureKind::Skin => width == 64 && (height == 64 || height == 32),
        TextureKind::Cape => width == 64 && height == 32,
    }
}

/// The account behind the web view's id, with its token; when its renewal was refused it is
/// marked "sign in again" and the web view is told to read the account list again.
async fn account(state: &AppState, id: &str) -> Result<Account, ErrorDto> {
    let (account, marked) = state.accounts.skins_account(id).await;
    if marked {
        state.events.emit(AppEvent::DataChanged {
            scope: DataScope::Accounts,
        });
    }
    account.map_err(|e| error_dto(&e))
}

fn client(state: &AppState) -> Skins {
    Skins::new(state.skins.api.clone())
}

/// The account's profile with its skin and capes.
pub async fn profile(state: &AppState, account_id: String) -> Result<SkinProfileDto, ErrorDto> {
    let account = account(state, &account_id).await?;
    let p = client(state)
        .profile(&account)
        .await
        .map_err(|e| error_dto(&e))?;
    Ok(state.skins.dto(p).await)
}

/// Reads and checks the picked file and keeps it under a new preview id. `None` (the dialog was
/// closed) is `Cancelled`. Blocking: call it on a blocking thread.
pub fn pick_from(state: &AppState, picked: Option<PathBuf>) -> Result<SkinChoice, ErrorDto> {
    pick_on(&state.skins, picked)
}

fn pick_on(skins: &SkinService, picked: Option<PathBuf>) -> Result<SkinChoice, ErrorDto> {
    let Some(path) = picked else {
        return Ok(SkinChoice::Cancelled);
    };
    let file = SkinFile::read(&path).map_err(|e| error_dto(&e))?;
    let (texture, width, height) = (png_data_url(file.bytes()), file.width, file.height);
    let preview_id = skins.keep(file);
    Ok(SkinChoice::Picked {
        pick: SkinPickDto {
            preview_id,
            texture,
            width,
            height,
        },
    })
}

/// Uploads the picked file of `preview_id` with the arm model `variant`. The pick stays until an
/// upload of it worked, so a refused one can be tried again.
pub async fn upload(
    state: &AppState,
    account_id: String,
    preview_id: String,
    variant: SkinVariantDto,
) -> Result<SkinProfileDto, ErrorDto> {
    let file = state
        .skins
        .pick(&preview_id)
        .ok_or_else(|| invalid("previewId"))?;
    let account = account(state, &account_id).await?;
    let variant = match variant {
        SkinVariantDto::Classic => Variant::Classic,
        SkinVariantDto::Slim => Variant::Slim,
    };
    let p = client(state)
        .upload(&account, &file, variant)
        .await
        .map_err(|e| error_dto(&e))?;
    state.skins.picks().remove(&preview_id);
    Ok(state.skins.dto(p).await)
}

/// Back to the game's default skin.
pub async fn reset(state: &AppState, account_id: String) -> Result<SkinProfileDto, ErrorDto> {
    let account = account(state, &account_id).await?;
    let p = client(state)
        .reset(&account)
        .await
        .map_err(|e| error_dto(&e))?;
    Ok(state.skins.dto(p).await)
}

/// Shows the cape `cape_id` (an id of the profile's list; the core refuses any other form before
/// a request).
pub async fn show_cape(
    state: &AppState,
    account_id: String,
    cape_id: String,
) -> Result<SkinProfileDto, ErrorDto> {
    let account = account(state, &account_id).await?;
    let p = client(state)
        .show_cape(&account, &cape_id)
        .await
        .map_err(|e| error_dto(&e))?;
    Ok(state.skins.dto(p).await)
}

/// Shows no cape.
pub async fn hide_cape(state: &AppState, account_id: String) -> Result<SkinProfileDto, ErrorDto> {
    let account = account(state, &account_id).await?;
    let p = client(state)
        .hide_cape(&account)
        .await
        .map_err(|e| error_dto(&e))?;
    Ok(state.skins.dto(p).await)
}

#[tauri::command]
pub async fn skins_profile(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<SkinProfileDto, ErrorDto> {
    profile(&state, account_id).await
}

/// "Choose skin file": the Windows file dialog, opened here and owned by the app window, then
/// the check. Takes no path. `busy` while the dialog is open.
#[tauri::command]
pub async fn skin_choose<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> Result<SkinChoice, ErrorDto> {
    use tauri_plugin_dialog::DialogExt;
    let Some(claim) = state.skins.dialog.try_claim() else {
        return Err(ErrorDto {
            code: ErrorCode::Busy,
            params: BTreeMap::new(),
            action: None,
            detail: "a skin file dialog is already open".to_string(),
        });
    };
    let picked = match e2e_pick(state.paths.root()) {
        Some(path) => Some(path),
        None => {
            let dialog = window
                .dialog()
                .file()
                .set_parent(&window)
                .add_filter("PNG image", &["png"]);
            blocking(move || dialog.blocking_pick_file().and_then(|f| f.into_path().ok())).await?
        }
    };
    let skins = state.skins.clone();
    blocking(move || {
        let _claim = claim;
        pick_on(&skins, picked)
    })
    .await?
}

#[tauri::command]
pub async fn skin_upload(
    state: State<'_, AppState>,
    account_id: String,
    preview_id: String,
    variant: SkinVariantDto,
) -> Result<SkinProfileDto, ErrorDto> {
    upload(&state, account_id, preview_id, variant).await
}

#[tauri::command]
pub async fn skin_reset(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<SkinProfileDto, ErrorDto> {
    reset(&state, account_id).await
}

#[tauri::command]
pub async fn cape_show(
    state: State<'_, AppState>,
    account_id: String,
    cape_id: String,
) -> Result<SkinProfileDto, ErrorDto> {
    show_cape(&state, account_id, cape_id).await
}

#[tauri::command]
pub async fn cape_hide(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<SkinProfileDto, ErrorDto> {
    hide_cape(&state, account_id).await
}

#[cfg(test)]
mod tests;
