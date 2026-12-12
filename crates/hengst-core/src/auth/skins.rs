//! Skins and capes of the signed-in account through the profile API of the game's services
//! (`GET /minecraft/profile`, `POST /minecraft/profile/skins`, `DELETE .../skins/active`,
//! `PUT` and `DELETE .../capes/active`).
//!
//! Not checked against the real service yet: there is no approved Microsoft sign-in for this
//! launcher (the Azure app awaits Mojang's approval), so everything here is tested against
//! mocked answers only.
//!
//! The token goes only into the `Authorization` header of requests to the configured base URL;
//! redirects are not followed at all, so it never travels to another host. Answers are read with
//! a size limit, ids and names are checked, texture URLs outside `TEXTURES_PREFIX` are dropped.

use super::AuthError;
use crate::args::{Account, AccountKind};
use crate::download::{read_limited, USER_AGENT};
use crate::instances::open_plain;
use crate::{Error, Result};
use serde::Deserialize;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// Texture URLs outside this prefix are never shown.
pub const TEXTURES_PREFIX: &str = "https://textures.minecraft.net/";
/// Largest skin file accepted.
pub const MAX_SKIN_BYTES: usize = 24 * 1024;
/// Largest profile answer read.
const MAX_PROFILE_BYTES: usize = 256 * 1024;
/// Skins and capes looked at per answer.
const MAX_ITEMS: usize = 64;
const ID_CHARS: usize = 64;
const ALIAS_CHARS: usize = 32;
const URL_CHARS: usize = 512;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Classic,
    Slim,
}

impl Variant {
    /// The form value the upload takes.
    pub fn as_str(self) -> &'static str {
        match self {
            Variant::Classic => "classic",
            Variant::Slim => "slim",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skin {
    pub id: String,
    pub active: bool,
    pub variant: Variant,
    /// Only under `TEXTURES_PREFIX`.
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cape {
    pub id: String,
    pub active: bool,
    /// Plain text, at most 32 characters.
    pub alias: Option<String>,
    /// Only under `TEXTURES_PREFIX`.
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinProfile {
    pub id: String,
    pub name: String,
    pub skins: Vec<Skin>,
    pub capes: Vec<Cape>,
}

/// A checked skin image: a PNG (signature, then an IHDR chunk of 13 bytes) of 64 x 64 or
/// 64 x 32 pixels and at most `MAX_SKIN_BYTES`. The image data itself is not decoded.
#[derive(Clone, Debug)]
pub struct SkinFile {
    bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn skin_invalid(reason: &str) -> Error {
    Error::SkinInvalid(reason.to_string())
}

impl SkinFile {
    /// Reads a skin file: a plain file (no link), at most `MAX_SKIN_BYTES`.
    pub fn read(path: &Path) -> Result<SkinFile> {
        let mut bytes = Vec::new();
        open_plain(path)?
            .take(MAX_SKIN_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        SkinFile::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<SkinFile> {
        if bytes.len() > MAX_SKIN_BYTES {
            return Err(skin_invalid("the file is larger than 24 KiB"));
        }
        if !bytes.starts_with(PNG_SIGNATURE) {
            return Err(skin_invalid("not a PNG image"));
        }
        let ihdr = bytes
            .get(8..24)
            .ok_or_else(|| skin_invalid("not a PNG image"))?;
        if ihdr[0..4] != 13u32.to_be_bytes() || &ihdr[4..8] != b"IHDR" {
            return Err(skin_invalid("not a PNG image"));
        }
        let width = u32::from_be_bytes(ihdr[8..12].try_into().expect("4 bytes"));
        let height = u32::from_be_bytes(ihdr[12..16].try_into().expect("4 bytes"));
        if width != 64 || !(height == 64 || height == 32) {
            return Err(skin_invalid("a skin must be 64 x 64 or 64 x 32 pixels"));
        }
        Ok(SkinFile {
            bytes,
            width,
            height,
        })
    }

    /// The checked bytes, as they would be uploaded (the app's preview shows exactly these).
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Skin and cape ids: letters, digits and hyphens, 1 to 64 characters.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_CHARS
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The profile service may name textures with plain `http://` on the texture host; those are moved
/// to `https://` on the same host, everything else outside `TEXTURES_PREFIX` is dropped.
fn texture(url: Option<String>) -> Option<String> {
    const PLAIN: &str = "http://textures.minecraft.net/";
    url.map(|u| match u.strip_prefix(PLAIN) {
        Some(rest) => format!("{TEXTURES_PREFIX}{rest}"),
        None => u,
    })
    .filter(|u| {
        u.len() <= URL_CHARS
            && u.starts_with(TEXTURES_PREFIX)
            && u.bytes().all(|b| b.is_ascii_graphic())
    })
}

#[derive(Deserialize)]
struct RawProfile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<RawItem>,
    #[serde(default)]
    capes: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    id: String,
    #[serde(default)]
    state: String,
    url: Option<String>,
    variant: Option<String>,
    alias: Option<String>,
}

fn profile_from(raw: RawProfile) -> Result<SkinProfile> {
    let id_ok = raw.id.len() == 32 && raw.id.bytes().all(|b| b.is_ascii_hexdigit());
    let name_ok = (1..=16).contains(&raw.name.len())
        && raw
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !id_ok || !name_ok {
        return Err(Error::Auth(AuthError::BadResponse("profile")));
    }
    let skins = raw
        .skins
        .into_iter()
        .take(MAX_ITEMS)
        .filter(|s| valid_id(&s.id))
        .map(|s| Skin {
            active: s.state == "ACTIVE",
            variant: if s.variant.as_deref() == Some("SLIM") {
                Variant::Slim
            } else {
                Variant::Classic
            },
            url: texture(s.url),
            id: s.id,
        })
        .collect();
    let capes = raw
        .capes
        .into_iter()
        .take(MAX_ITEMS)
        .filter(|c| valid_id(&c.id))
        .map(|c| Cape {
            active: c.state == "ACTIVE",
            alias: c
                .alias
                .map(|a| crate::text::plain(&a, ALIAS_CHARS))
                .filter(|a| !a.is_empty()),
            url: texture(c.url),
            id: c.id,
        })
        .collect();
    Ok(SkinProfile {
        id: raw.id.to_ascii_lowercase(),
        name: raw.name,
        skins,
        capes,
    })
}

/// Whether `base` names this computer: `localhost` or a loopback address.
fn loopback(base: &str) -> bool {
    let Some(host) = reqwest::Url::parse(base)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
    else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.eq_ignore_ascii_case("localhost")
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The profile API of the game's services at a base URL (`AuthEndpoints::minecraft`).
pub struct Skins {
    http: reqwest::Client,
    base: String,
}

impl Skins {
    pub fn new(base: impl Into<String>) -> Skins {
        let base = base.into();
        Skins {
            http: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                // The token travels only over TLS; plain http only to this computer (mocked
                // services in tests). A refused URL fails before any connection or lookup.
                .https_only(!loopback(&base))
                // The token must never follow a redirect.
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(30))
                .build()
                .expect("static reqwest configuration is valid"),
            base,
        }
    }

    async fn send(
        &self,
        account: &Account,
        method: reqwest::Method,
        route: &str,
        body: Option<(String, Vec<u8>)>,
    ) -> Result<SkinProfile> {
        if account.kind() != AccountKind::Microsoft {
            return Err(Error::SkinsNeedMicrosoft);
        }
        let url = format!("{}/minecraft/profile{route}", self.base);
        let mut req = self
            .http
            .request(method, &url)
            .header("Accept", "application/json")
            .bearer_auth(account.access_token().expose());
        if let Some((content_type, bytes)) = body {
            req = req.header("Content-Type", content_type).body(bytes);
        }
        let resp = req.send().await.map_err(|source| Error::Http {
            url: url.clone(),
            source,
        })?;
        match resp.status().as_u16() {
            200..=299 => {}
            401 => {
                return Err(Error::Auth(AuthError::LoginExpired {
                    name: account.name().to_string(),
                }))
            }
            429 => return Err(Error::SkinsRateLimited),
            status => return Err(Error::Status { url, status }),
        }
        let bytes = read_limited(resp, &url, MAX_PROFILE_BYTES).await?;
        // serde's messages quote the answer: a fixed text instead.
        let raw: RawProfile = serde_json::from_slice(&bytes)
            .map_err(|_| Error::Auth(AuthError::BadResponse("profile")))?;
        profile_from(raw)
    }

    /// The account's profile with its skins and capes.
    pub async fn profile(&self, account: &Account) -> Result<SkinProfile> {
        self.send(account, reqwest::Method::GET, "", None).await
    }

    /// Uploads `file` as the account's skin with the arm model `variant`.
    pub async fn upload(
        &self,
        account: &Account,
        file: &SkinFile,
        variant: Variant,
    ) -> Result<SkinProfile> {
        let boundary = boundary(&file.bytes)?;
        let mut body = Vec::with_capacity(file.bytes.len() + 512);
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n",
                variant.as_str()
            )
            .as_bytes(),
        );
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend(&file.bytes);
        body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
        let content_type = format!("multipart/form-data; boundary={boundary}");
        self.send(
            account,
            reqwest::Method::POST,
            "/skins",
            Some((content_type, body)),
        )
        .await
    }

    /// Back to the default skin.
    pub async fn reset(&self, account: &Account) -> Result<SkinProfile> {
        self.send(account, reqwest::Method::DELETE, "/skins/active", None)
            .await
    }

    /// Shows the cape `id` (one of the profile's capes). An id outside the id grammar is refused
    /// before any request.
    pub async fn show_cape(&self, account: &Account, id: &str) -> Result<SkinProfile> {
        if !valid_id(id) {
            return Err(skin_invalid("unknown cape id"));
        }
        let body = serde_json::to_vec(&serde_json::json!({ "capeId": id }))?;
        self.send(
            account,
            reqwest::Method::PUT,
            "/capes/active",
            Some(("application/json".into(), body)),
        )
        .await
    }

    /// Hides the cape.
    pub async fn hide_cape(&self, account: &Account) -> Result<SkinProfile> {
        self.send(account, reqwest::Method::DELETE, "/capes/active", None)
            .await
    }
}

/// A random multipart boundary that does not occur in `data`.
fn boundary(data: &[u8]) -> Result<String> {
    loop {
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|e| std::io::Error::other(e.to_string()))?;
        let b = format!("hengst-{}", hex::encode(raw));
        if !data.windows(b.len()).any(|w| w == b.as_bytes()) {
            return Ok(b);
        }
    }
}

#[cfg(test)]
mod tests;
