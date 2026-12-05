//! Content from the mod platforms: search, versions and files of Modrinth and CurseForge behind
//! one interface ([`ContentProvider`]). Every request goes to an injectable base URL
//! ([`ContentEndpoints`]); nothing here touches the disk.

pub mod book;
pub mod curseforge;
pub mod install;
pub mod modrinth;
pub mod mrpack;
pub mod update;

use crate::download::{read_limited, MAX_JSON_BYTES};
use crate::loaders::LoaderKind;
use crate::paths::is_windows_reserved;
use crate::{Error, Result};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::time::Duration;

/// A mod platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Modrinth,
    CurseForge,
    /// A file a `.mrpack` brought in from a host other than Modrinth's CDN (GitHub, GitLab): no
    /// platform project behind it, so its book entry has empty project and version ids.
    Pack,
    /// The Hengst companion mod from this launcher's embedded manifest (`companion`): never looked
    /// up on a platform.
    Companion,
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Provider::Modrinth => "Modrinth",
            Provider::CurseForge => "CurseForge",
            Provider::Pack => "Modpack",
            Provider::Companion => "Hengst Client",
        })
    }
}

/// Base URLs of the platform APIs, without a trailing slash.
#[derive(Clone, Debug)]
pub struct ContentEndpoints {
    pub modrinth: String,
    pub curseforge: String,
}

impl Default for ContentEndpoints {
    fn default() -> Self {
        Self {
            modrinth: "https://api.modrinth.com".into(),
            curseforge: "https://api.curseforge.com".into(),
        }
    }
}

/// The most results one search page may ask for (both platforms allow 50).
pub const MAX_PAGE: u32 = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery {
    pub text: String,
    /// The game version of the instance.
    pub game: String,
    /// `None` for a vanilla instance, which has no mod search (`Error::ContentNeedsLoader`).
    pub loader: Option<LoaderKind>,
    pub category: Option<String>,
    pub offset: u32,
    /// Clamped to 1..=`MAX_PAGE`.
    pub limit: u32,
}

impl SearchQuery {
    pub(crate) fn page_size(&self) -> u32 {
        self.limit.clamp(1, MAX_PAGE)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPage {
    pub hits: Vec<ProjectHit>,
    pub total: u64,
    pub offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectHit {
    pub provider: Provider,
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub downloads: u64,
    pub categories: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// What a search filters by: the Modrinth tag name, the CurseForge category id.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentVersion {
    pub provider: Provider,
    pub project_id: String,
    pub id: String,
    pub name: String,
    pub file: RemoteFile,
    pub dependencies: Vec<Dependency>,
    /// As the platform sends it (ISO 8601).
    pub published: String,
    /// How stable its author calls the version. Informational for searching and installing one
    /// mod; profile resolution prefers releases (`perf::apply`).
    pub version_type: VersionType,
}

/// The stability a platform gives a version. A type the platform does not send, or one this
/// build does not know, is `Alpha`, the least stable. Ordered from most to least stable.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum VersionType {
    Release,
    Beta,
    Alpha,
}

impl fmt::Display for VersionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            VersionType::Release => "release",
            VersionType::Beta => "beta",
            VersionType::Alpha => "alpha",
        })
    }
}

/// The file of a version. Hashes are lower-case hex and only kept when well formed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    /// `None` when the platform does not allow the file to be fetched by a launcher.
    pub url: Option<String>,
    /// As the platform sends it; checked with `safe_file_name` before it becomes a path.
    pub file_name: String,
    pub size: u64,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// Modrinth may name only the version; then this is `None`.
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub kind: DependencyKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyKind {
    Required,
    Optional,
    Incompatible,
    Embedded,
}

/// One mod platform. Implemented by [`modrinth::Modrinth`] and `curseforge::CurseForge`.
pub trait ContentProvider: Send + Sync {
    fn provider(&self) -> Provider;
    fn search(&self, query: &SearchQuery) -> impl Future<Output = Result<SearchPage>> + Send;
    /// The versions of a project for one game version and loader, newest first.
    fn versions(
        &self,
        project_id: &str,
        game: &str,
        loader: LoaderKind,
    ) -> impl Future<Output = Result<Vec<ContentVersion>>> + Send;
    fn version(&self, version_id: &str) -> impl Future<Output = Result<ContentVersion>> + Send;
    fn categories(&self) -> impl Future<Output = Result<Vec<Category>>> + Send;
    /// The titles of projects as the platform sends them (display text, unchecked), keyed by
    /// project id, in one request. Projects the platform does not know are missing; answers for
    /// projects not asked about are dropped. No ids: no request.
    fn project_titles(
        &self,
        project_ids: &[String],
    ) -> impl Future<Output = Result<HashMap<String, String>>> + Send;
}

/// The most characters of a project title taken from a platform.
const MAX_TITLE: usize = 64;

/// A project title from a platform as display text: control characters dropped, trimmed, at most
/// 64 characters; `None` when nothing is left.
pub(crate) fn display_title(raw: &str) -> Option<String> {
    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
    let short: String = clean.trim().chars().take(MAX_TITLE).collect();
    let short = short.trim_end().to_string();
    (!short.is_empty()).then_some(short)
}

/// The longest file name accepted from metadata.
const MAX_FILE_NAME: usize = 200;

/// A mod file name from platform metadata, accepted only as one plain component that stays in the
/// mods folder: no path separators or drive colons (`/`, `\`, `:`), no characters Windows refuses
/// in names, no control characters, nothing Windows reinterprets (`is_windows_reserved`: device
/// names, a trailing dot or space), no leading space, at most 200 bytes, ending in `.jar`.
pub fn safe_file_name(name: &str) -> Result<String> {
    let bad = || Error::UnsafePath(name.to_string());
    let ok = !name.is_empty()
        && name.len() <= MAX_FILE_NAME
        && !name.starts_with([' ', '.'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        && !is_windows_reserved(name)
        && name.len() > 4
        // `get`, not slicing: the last four bytes may not start on a char boundary (`x€€`).
        && name
            .get(name.len() - 4..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".jar"));
    if ok {
        Ok(name.to_string())
    } else {
        Err(bad())
    }
}

/// An id from the platform or a caller that goes into a URL path: ASCII letters, digits, `-` and
/// `_`, 1 to 64 characters, so it can never add a path segment or a query.
pub(crate) fn check_remote_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if ok {
        Ok(id)
    } else {
        Err(Error::UnsafePath(id.to_string()))
    }
}

/// A hash from metadata, lower-cased, or `None` when it is not `len` hex digits.
pub(crate) fn hex_hash(value: Option<&str>, len: usize) -> Option<String> {
    value
        .filter(|h| h.len() == len && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
}

/// The longest wait a `Retry-After` may ask for.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(10);
/// The wait when a 429 names none (or a date).
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(1);

fn retry_after(resp: &reqwest::Response) -> Duration {
    resp.headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or(DEFAULT_RETRY_AFTER)
        .min(MAX_RETRY_AFTER)
}

/// Sends the request `make` builds (twice at most) and returns the body, at most `MAX_JSON_BYTES`.
/// HTTP 429 is answered by one wait of `Retry-After` (at most 10 s) and one more try; a second 429
/// is `Error::RateLimited`. `url` is what errors name: never anything secret (the CurseForge key
/// travels in a header, not in the URL).
pub(crate) async fn api_get(
    provider: Provider,
    url: &str,
    make: impl Fn() -> reqwest::RequestBuilder,
) -> Result<Vec<u8>> {
    let mut waited = false;
    loop {
        let resp = make().send().await.map_err(|source| Error::Http {
            url: url.to_string(),
            source,
        })?;
        let status = resp.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            if waited {
                return Err(Error::RateLimited { provider });
            }
            waited = true;
            tokio::time::sleep(retry_after(&resp)).await;
            continue;
        }
        if !status.is_success() {
            return Err(Error::Status {
                url: url.to_string(),
                status: status.as_u16(),
            });
        }
        return read_limited(resp, url, MAX_JSON_BYTES).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_file_name_accepts_plain_jar_names_only() {
        for ok in [
            "sodium-fabric-0.6.0+mc1.21.1.jar",
            "a b.jar",
            "X.JAR",
            "mod_1.2.jar",
        ] {
            assert_eq!(safe_file_name(ok).unwrap(), ok);
        }
        let long = format!("{}.jar", "a".repeat(200));
        for bad in [
            "",
            ".jar",
            "..\\x.jar",
            "../x.jar",
            "a/b.jar",
            "a\\b.jar",
            "C:x.jar",
            "x.jar:ads",
            "CON.jar",
            "nul.jar",
            "x.jar.",
            "x.jar ",
            " x.jar",
            ".hidden.jar",
            "x.zip",
            "x.jar.disabled",
            "x\u{0}.jar",
            "x?.jar",
            "x|.jar",
            // Multi-byte and short names: refused, never a panic on a char boundary.
            "x€€",
            "€€",
            "a€",
            "€",
            "x.ja€",
            "jar",
            &long,
        ] {
            assert!(
                matches!(safe_file_name(bad), Err(Error::UnsafePath(_))),
                "{bad:?} must be refused"
            );
        }
    }

    #[test]
    fn remote_ids_cannot_leave_their_path_segment() {
        for ok in ["AANobbMI", "sodium", "fabric-api", "238222", "a_b"] {
            check_remote_id(ok).unwrap();
        }
        for bad in [
            "",
            "a/b",
            "..",
            "a?b=1",
            "a#b",
            "a b",
            "a%2Fb",
            &"a".repeat(65),
        ] {
            assert!(check_remote_id(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn hashes_must_be_well_formed() {
        assert_eq!(hex_hash(Some(&"AB".repeat(20)), 40), Some("ab".repeat(20)));
        assert_eq!(hex_hash(Some("abc"), 40), None);
        assert_eq!(hex_hash(Some(&"g".repeat(40)), 40), None);
        assert_eq!(hex_hash(None, 40), None);
    }
}
