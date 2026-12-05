//! CurseForge Core API v1 client for Minecraft mods (game 432, class 6).
//!
//! Security notes:
//! - The API key is a `Secret`: it only ever goes into the `x-api-key` header (marked sensitive),
//!   never into a URL, an error text, a log line or a `Debug` output. Errors name the URL only.
//! - Without a key every method fails with `ContentUnavailable` before any request.
//! - A file whose distribution is blocked (`downloadUrl: null`, or the mod has
//!   `allowModDistribution: false`) gets `RemoteFile.url = None`: the launcher never fetches it.
//! - Ids go into URL paths only as decimal numbers.
//! - The API client follows no redirect, so the key header can never travel to another host.

use super::{
    api_get, hex_hash, Category, ContentProvider, ContentVersion, Dependency, DependencyKind,
    ProjectHit, Provider, RemoteFile, SearchPage, SearchQuery, VersionType,
};
use crate::loaders::LoaderKind;
use crate::secret::Secret;
use crate::{Error, Result};
use serde::Deserialize;

/// The build-time variable (and, in debug builds only, the run-time variable) holding the key.
pub const KEY_VARIABLE: &str = "HENGST_CURSEFORGE_API_KEY";
const GAME_MINECRAFT: &str = "432";
const CLASS_MODS: u64 = 6;
/// CurseForge answers at most this far into a search (`index + pageSize`).
const MAX_SEARCH_DEPTH: u32 = 10_000;

/// The API key of this build: the one compiled in from `HENGST_CURSEFORGE_API_KEY`; in a debug
/// build without one, the variable of the running process. A release build never reads the
/// environment at run time.
pub fn curseforge_key() -> Option<Secret> {
    key_from(option_env!("HENGST_CURSEFORGE_API_KEY"), runtime_key())
}

#[cfg(debug_assertions)]
fn runtime_key() -> Option<String> {
    std::env::var(KEY_VARIABLE).ok()
}

#[cfg(not(debug_assertions))]
fn runtime_key() -> Option<String> {
    None
}

fn key_from(built: Option<&str>, runtime: Option<String>) -> Option<Secret> {
    let usable = |k: &str| !k.trim().is_empty();
    match built.filter(|k| usable(k)) {
        Some(k) => Some(Secret::new(k.trim())),
        None => runtime.filter(|k| usable(k)).map(|k| Secret::new(k.trim())),
    }
}

/// The `modLoaderType` of the CurseForge API (0 Any, 1 Forge, 2 Cauldron, 3 LiteLoader, 4 Fabric,
/// 5 Quilt, 6 NeoForge). Legacy Fabric has none.
pub fn mod_loader_type(kind: LoaderKind) -> Option<u8> {
    match kind {
        LoaderKind::Forge => Some(1),
        LoaderKind::Fabric => Some(4),
        LoaderKind::Quilt => Some(5),
        LoaderKind::NeoForge => Some(6),
        LoaderKind::LegacyFabric => None,
    }
}

#[derive(Clone, Debug)]
pub struct CurseForge {
    client: reqwest::Client,
    base: String,
    /// `Debug` of a `Secret` prints `<redacted>`.
    key: Option<Secret>,
}

/// A numeric CurseForge id from a caller, the only form that goes into a URL path.
fn numeric_id(id: &str) -> Result<u64> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::UnsafePath(id.to_string()));
    }
    id.parse().map_err(|_| Error::UnsafePath(id.to_string()))
}

/// The client of the API calls: like `download::http_client`, but it follows no redirect at all.
/// reqwest drops only `Authorization` and `Cookie` on a redirect to another host, so the
/// `x-api-key` header would go along; the API itself never redirects (a 3xx is an error).
fn api_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(crate::download::USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("static reqwest configuration is valid")
}

impl CurseForge {
    /// `base` is the API origin (`ContentEndpoints::curseforge`), without `/v1`. The client is
    /// its own (no redirects, see `api_client`); file downloads go through the caller's client,
    /// which never carries the key.
    pub fn new(base: impl Into<String>, key: Option<Secret>) -> Self {
        Self {
            client: api_client(),
            base: base.into().trim_end_matches('/').to_string(),
            key,
        }
    }

    pub fn is_available(&self) -> bool {
        self.key.is_some()
    }

    fn key_header(&self) -> Result<reqwest::header::HeaderValue> {
        let unavailable = || Error::ContentUnavailable {
            provider: Provider::CurseForge,
        };
        let key = self.key.as_ref().ok_or_else(unavailable)?;
        // A key with characters a header cannot carry is no usable key; its text is not quoted.
        let mut value =
            reqwest::header::HeaderValue::from_str(key.expose()).map_err(|_| unavailable())?;
        value.set_sensitive(true);
        Ok(value)
    }

    fn url(&self, path: &str, query: &[(&str, String)]) -> Result<reqwest::Url> {
        let mut url = reqwest::Url::parse(&format!("{}/v1/{path}", self.base))
            .map_err(|_| Error::UnsafePath(path.to_string()))?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        Ok(url)
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, url: reqwest::Url) -> Result<T> {
        let key = self.key_header()?;
        let text = url.to_string();
        let body = api_get(Provider::CurseForge, &text, || {
            self.client
                .get(url.clone())
                .header("x-api-key", key.clone())
                .header(reqwest::header::ACCEPT, "application/json")
        })
        .await?;
        Ok(serde_json::from_slice(&body)?)
    }

    async fn post<T: serde::de::DeserializeOwned>(
        &self,
        url: reqwest::Url,
        body: serde_json::Value,
    ) -> Result<T> {
        let key = self.key_header()?;
        let text = url.to_string();
        let answer = api_get(Provider::CurseForge, &text, || {
            self.client
                .post(url.clone())
                .header("x-api-key", key.clone())
                .header(reqwest::header::ACCEPT, "application/json")
                .json(&body)
        })
        .await?;
        Ok(serde_json::from_slice(&answer)?)
    }

    /// The newest file of a project for `game` and `loader`; `None` when there is none (also for
    /// Legacy Fabric, which CurseForge has no loader type for).
    pub async fn latest_for(
        &self,
        project_id: &str,
        game: &str,
        loader: LoaderKind,
    ) -> Result<Option<ContentVersion>> {
        match self.versions(project_id, game, loader).await {
            Ok(list) => Ok(list.into_iter().next()),
            Err(Error::NoCompatibleVersion { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn get_mod(&self, id: u64) -> Result<Mod> {
        let answer: Data<Mod> = self.get(self.url(&format!("mods/{id}"), &[])?).await?;
        Ok(answer.data)
    }
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct SearchAnswer {
    data: Vec<Mod>,
    pagination: Pagination,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    #[serde(default)]
    index: u32,
    #[serde(default)]
    total_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mod {
    id: u64,
    name: String,
    slug: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    authors: Vec<Named>,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    categories: Vec<Named>,
    /// `false` means: only CurseForge itself may serve the files.
    allow_mod_distribution: Option<bool>,
}

/// The part of a mod `POST /v1/mods` answers with that a plan uses.
#[derive(Deserialize)]
struct ModTitle {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    id: u64,
    mod_id: u64,
    display_name: String,
    file_name: String,
    #[serde(default)]
    file_date: String,
    #[serde(default)]
    file_length: u64,
    download_url: Option<String>,
    #[serde(default)]
    hashes: Vec<Hash>,
    #[serde(default)]
    dependencies: Vec<Dep>,
    #[serde(default)]
    game_versions: Vec<String>,
    /// 1 release, 2 beta, 3 alpha.
    #[serde(default)]
    release_type: Option<u8>,
}

#[derive(Deserialize)]
struct Hash {
    value: String,
    algo: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Dep {
    mod_id: u64,
    relation_type: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CategoryEntry {
    id: u64,
    name: String,
    class_id: Option<u64>,
    #[serde(default)]
    is_class: Option<bool>,
}

impl File {
    fn into_content(self, allow_distribution: Option<bool>) -> ContentVersion {
        let sha1 = self
            .hashes
            .iter()
            .find(|h| h.algo == 1)
            .and_then(|h| hex_hash(Some(&h.value), 40));
        // Blocked distribution: no URL, so nothing can ever fetch the file.
        let url = match allow_distribution {
            Some(false) => None,
            _ => self.download_url.filter(|u| !u.is_empty()),
        };
        let dependencies = self
            .dependencies
            .iter()
            .filter_map(|d| {
                // 1 EmbeddedLibrary, 2 OptionalDependency, 3 RequiredDependency, 4 Tool,
                // 5 Incompatible, 6 Include.
                let kind = match d.relation_type {
                    3 => DependencyKind::Required,
                    2 => DependencyKind::Optional,
                    5 => DependencyKind::Incompatible,
                    1 | 6 => DependencyKind::Embedded,
                    _ => return None,
                };
                Some(Dependency {
                    project_id: Some(d.mod_id.to_string()),
                    version_id: None,
                    kind,
                })
            })
            .collect();
        ContentVersion {
            provider: Provider::CurseForge,
            project_id: self.mod_id.to_string(),
            id: self.id.to_string(),
            name: self.display_name,
            file: RemoteFile {
                url,
                file_name: self.file_name,
                size: self.file_length,
                sha1,
                sha512: None,
            },
            dependencies,
            published: self.file_date,
            version_type: match self.release_type {
                Some(1) => VersionType::Release,
                Some(2) => VersionType::Beta,
                _ => VersionType::Alpha,
            },
        }
    }
}

impl ContentProvider for CurseForge {
    fn provider(&self) -> Provider {
        Provider::CurseForge
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchPage> {
        self.key_header()?;
        let loader = query.loader.ok_or(Error::ContentNeedsLoader)?;
        let size = query.page_size();
        let empty = SearchPage {
            hits: Vec::new(),
            total: 0,
            offset: query.offset,
        };
        let Some(loader_type) = mod_loader_type(loader) else {
            return Ok(empty);
        };
        if query.offset.saturating_add(size) > MAX_SEARCH_DEPTH {
            return Ok(empty);
        }
        let mut params = vec![
            ("gameId", GAME_MINECRAFT.to_string()),
            ("classId", CLASS_MODS.to_string()),
            ("gameVersion", query.game.clone()),
            ("modLoaderType", loader_type.to_string()),
            ("index", query.offset.to_string()),
            ("pageSize", size.to_string()),
        ];
        if !query.text.trim().is_empty() {
            params.push(("searchFilter", query.text.trim().to_string()));
        }
        if let Some(category) = &query.category {
            params.push(("categoryId", numeric_id(category)?.to_string()));
        }
        let answer: SearchAnswer = self.get(self.url("mods/search", &params)?).await?;
        Ok(SearchPage {
            hits: answer
                .data
                .into_iter()
                .map(|m| ProjectHit {
                    provider: Provider::CurseForge,
                    id: m.id.to_string(),
                    slug: m.slug,
                    title: m.name,
                    summary: m.summary,
                    author: m
                        .authors
                        .into_iter()
                        .next()
                        .map(|a| a.name)
                        .unwrap_or_default(),
                    downloads: m.download_count.max(0.0) as u64,
                    categories: m.categories.into_iter().map(|c| c.name).collect(),
                })
                .collect(),
            total: answer.pagination.total_count,
            offset: answer.pagination.index,
        })
    }

    async fn versions(
        &self,
        project_id: &str,
        game: &str,
        loader: LoaderKind,
    ) -> Result<Vec<ContentVersion>> {
        self.key_header()?;
        let id = numeric_id(project_id)?;
        let Some(loader_type) = mod_loader_type(loader) else {
            return Err(Error::NoCompatibleVersion {
                project: project_id.to_string(),
            });
        };
        let allow = self.get_mod(id).await?.allow_mod_distribution;
        let url = self.url(
            &format!("mods/{id}/files"),
            &[
                ("gameVersion", game.to_string()),
                ("modLoaderType", loader_type.to_string()),
                ("pageSize", "50".to_string()),
            ],
        )?;
        let mut files: Vec<File> = self.get::<Data<Vec<File>>>(url).await?.data;
        // The server filters already; a file for another game version is still never offered.
        files.retain(|f| f.mod_id == id && f.game_versions.iter().any(|g| g == game));
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files.into_iter().map(|f| f.into_content(allow)).collect())
    }

    async fn version(&self, version_id: &str) -> Result<ContentVersion> {
        self.key_header()?;
        let id = numeric_id(version_id)?;
        let files: Vec<File> = self
            .post::<Data<Vec<File>>>(
                self.url("mods/files", &[])?,
                serde_json::json!({ "fileIds": [id] }),
            )
            .await?
            .data;
        let file =
            files
                .into_iter()
                .find(|f| f.id == id)
                .ok_or_else(|| Error::NoCompatibleVersion {
                    project: version_id.to_string(),
                })?;
        let allow = self.get_mod(file.mod_id).await?.allow_mod_distribution;
        Ok(file.into_content(allow))
    }

    async fn categories(&self) -> Result<Vec<Category>> {
        let url = self.url(
            "categories",
            &[
                ("gameId", GAME_MINECRAFT.to_string()),
                ("classId", CLASS_MODS.to_string()),
            ],
        )?;
        let list: Vec<CategoryEntry> = self.get::<Data<Vec<CategoryEntry>>>(url).await?.data;
        Ok(list
            .into_iter()
            .filter(|c| c.is_class != Some(true) && c.class_id == Some(CLASS_MODS))
            .map(|c| Category {
                id: c.id.to_string(),
                name: c.name,
            })
            .collect())
    }

    async fn project_titles(
        &self,
        project_ids: &[String],
    ) -> Result<std::collections::HashMap<String, String>> {
        self.key_header()?;
        let ids = project_ids
            .iter()
            .map(|id| numeric_id(id))
            .collect::<Result<Vec<u64>>>()?;
        if ids.is_empty() {
            return Ok(Default::default());
        }
        // `POST /v1/mods` with `modIds`: one request for all of them.
        let list: Vec<ModTitle> = self
            .post::<Data<Vec<ModTitle>>>(
                self.url("mods", &[])?,
                serde_json::json!({ "modIds": ids }),
            )
            .await?
            .data;
        Ok(list
            .into_iter()
            .filter(|m| ids.contains(&m.id))
            .map(|m| (m.id.to_string(), m.name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const KEY: &str = "test-cf-key-$2a$10$abcdefghijklmnop";
    const SEARCH: &str = include_str!("../../tests/fixtures/curseforge/search.json");
    const FILES: &str = include_str!("../../tests/fixtures/curseforge/files.json");
    const CATEGORIES: &str = include_str!("../../tests/fixtures/curseforge/categories.json");
    const MODS: &str = include_str!("../../tests/fixtures/curseforge/mods.json");

    fn cf(server: &MockServer) -> CurseForge {
        CurseForge::new(server.uri(), Some(Secret::new(KEY)))
    }

    fn query(loader: LoaderKind) -> SearchQuery {
        SearchQuery {
            text: "sodium".into(),
            game: "1.21.11".into(),
            loader: Some(loader),
            category: None,
            offset: 20,
            limit: 20,
        }
    }

    fn mod_json(allow: Value) -> String {
        json!({"data": {"id": 394468, "name": "Sodium", "slug": "sodium", "summary": "s",
            "authors": [{"name": "a"}], "downloadCount": 1.0, "categories": [],
            "allowModDistribution": allow}})
        .to_string()
    }

    async fn mount_files(server: &MockServer, allow: Value) {
        Mock::given(method("GET"))
            .and(path("/v1/mods/394468"))
            .respond_with(ResponseTemplate::new(200).set_body_string(mod_json(allow)))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/mods/394468/files"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FILES))
            .mount(server)
            .await;
    }

    #[test]
    fn the_key_comes_from_the_build_then_in_debug_from_the_environment() {
        let k = |s: Option<Secret>| s.map(|s| s.expose().to_string());
        assert_eq!(
            k(key_from(Some("built"), Some("env".into()))).as_deref(),
            Some("built")
        );
        assert_eq!(
            k(key_from(None, Some(" env ".into()))).as_deref(),
            Some("env")
        );
        assert_eq!(
            k(key_from(Some(""), Some("env".into()))).as_deref(),
            Some("env")
        );
        assert_eq!(k(key_from(Some("  "), Some("".into()))), None);
        assert_eq!(k(key_from(None, None)), None);
    }

    #[test]
    fn loader_types_follow_the_api_enum() {
        assert_eq!(mod_loader_type(LoaderKind::Forge), Some(1));
        assert_eq!(mod_loader_type(LoaderKind::Fabric), Some(4));
        assert_eq!(mod_loader_type(LoaderKind::Quilt), Some(5));
        assert_eq!(mod_loader_type(LoaderKind::NeoForge), Some(6));
        assert_eq!(mod_loader_type(LoaderKind::LegacyFabric), None);
    }

    #[tokio::test]
    async fn no_key_means_unavailable_without_a_request() {
        let server = MockServer::start().await;
        let c = CurseForge::new(server.uri(), None);
        assert!(!c.is_available());
        let unavailable = |r: Result<()>| {
            matches!(
                r,
                Err(Error::ContentUnavailable {
                    provider: Provider::CurseForge
                })
            )
        };
        assert!(unavailable(
            c.search(&query(LoaderKind::Fabric)).await.map(|_| ())
        ));
        assert!(unavailable(
            c.versions("394468", "1.21.11", LoaderKind::Fabric)
                .await
                .map(|_| ())
        ));
        assert!(unavailable(c.version("5000002").await.map(|_| ())));
        assert!(unavailable(c.categories().await.map(|_| ())));
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn project_titles_come_in_one_request() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/mods"))
            .and(header("x-api-key", KEY))
            .and(body_json(json!({ "modIds": [306612, 404] })))
            .respond_with(ResponseTemplate::new(200).set_body_string(MODS))
            .expect(1)
            .mount(&server)
            .await;
        let c = cf(&server);
        let titles = c
            .project_titles(&["306612".into(), "404".into()])
            .await
            .unwrap();
        // A mod CurseForge does not know is missing; one that was not asked about is dropped.
        assert_eq!(
            titles,
            std::collections::HashMap::from([("306612".to_string(), "Fabric API".to_string())])
        );
        // Nothing to ask: no request. Only decimal ids are sent.
        assert!(c.project_titles(&[]).await.unwrap().is_empty());
        assert!(matches!(
            c.project_titles(&["1,2".into()]).await,
            Err(Error::UnsafePath(_))
        ));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        // Without a key: unavailable, nothing sent.
        let none = CurseForge::new(server.uri(), None);
        assert!(matches!(
            none.project_titles(&["306612".into()]).await,
            Err(Error::ContentUnavailable { .. })
        ));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn key_goes_in_the_header_only() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/mods/search"))
            .and(header("x-api-key", KEY))
            .and(query_param("gameId", "432"))
            .and(query_param("classId", "6"))
            .and(query_param("gameVersion", "1.21.11"))
            .and(query_param("modLoaderType", "4"))
            .and(query_param("searchFilter", "sodium"))
            .and(query_param("index", "20"))
            .and(query_param("pageSize", "20"))
            .respond_with(ResponseTemplate::new(200).set_body_string(SEARCH))
            .expect(1)
            .mount(&server)
            .await;
        let c = cf(&server);
        let page = c.search(&query(LoaderKind::Fabric)).await.unwrap();
        assert_eq!(page.total, 321);
        assert_eq!(page.offset, 20);
        assert_eq!(
            page.hits[0],
            ProjectHit {
                provider: Provider::CurseForge,
                id: "394468".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                summary: "Modern rendering engine and client-side optimization mod.".into(),
                author: "jellysquid3_".into(),
                downloads: 12345678,
                categories: vec!["Cosmetic".into()],
            }
        );
        for r in server.received_requests().await.unwrap() {
            assert!(!r.url.as_str().contains(KEY), "{}", r.url);
        }
        assert!(!format!("{c:?}").contains(KEY));
    }

    #[tokio::test]
    async fn error_text_never_contains_the_key() {
        for status in [403, 500] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(status).set_body_string(KEY))
                .mount(&server)
                .await;
            let err = cf(&server)
                .search(&query(LoaderKind::Fabric))
                .await
                .unwrap_err();
            assert!(
                matches!(err, Error::Status { status: s, .. } if s == status),
                "{err}"
            );
            assert!(!err.to_string().contains(KEY), "{err}");
            assert!(!format!("{err:?}").contains(KEY), "{err:?}");
        }
        // A transport error (nobody listens) names the URL, not the key either.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let c = CurseForge::new(format!("http://127.0.0.1:{port}"), Some(Secret::new(KEY)));
        let err = c.categories().await.unwrap_err();
        assert!(matches!(err, Error::Http { .. }), "{err}");
        assert!(!err.to_string().contains(KEY), "{err}");
        assert!(!format!("{err:?}").contains(KEY), "{err:?}");
    }

    #[tokio::test]
    async fn the_key_does_not_follow_a_redirect() {
        let other = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(CATEGORIES))
            .mount(&other)
            .await;
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", format!("{}/v1/categories", other.uri())),
            )
            .mount(&server)
            .await;
        let err = cf(&server).categories().await.unwrap_err();
        assert!(matches!(err, Error::Status { status: 302, .. }), "{err}");
        assert!(other.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn blocked_file_has_no_url() {
        // The mod forbids distribution: no file gets a URL.
        let server = MockServer::start().await;
        mount_files(&server, json!(false)).await;
        let list = cf(&server)
            .versions("394468", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        assert!(!list.is_empty());
        assert!(list.iter().all(|v| v.file.url.is_none()));

        // Distribution allowed (or not stated): files with a download URL keep it.
        let server = MockServer::start().await;
        mount_files(&server, Value::Null).await;
        let list = cf(&server)
            .versions("394468", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        // Newest first; the file for 1.21.10 (with `downloadUrl: null`) is filtered out.
        let ids: Vec<&str> = list.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["5000002", "5000001"]);
        assert_eq!(
            list[0].file.url.as_deref(),
            Some("https://edge.forgecdn.net/files/5000/2/sodium-fabric-0.8.0+mc1.21.11.jar")
        );
        assert_eq!(list[0].file.sha1.as_deref(), Some("c".repeat(40).as_str()));
        assert_eq!(list[0].file.sha512, None);
        assert_eq!(list[1].file.sha1.as_deref(), Some("a".repeat(40).as_str()));

        // `downloadUrl: null` on a file of a mod that allows distribution: still no URL.
        let server = MockServer::start().await;
        let files = json!({"data": [{"id": 7, "modId": 394468, "displayName": "x",
            "fileName": "x.jar", "fileDate": "2025-01-01T00:00:00Z", "fileLength": 1,
            "downloadUrl": null, "hashes": [], "gameVersions": ["1.21.11"]}]});
        Mock::given(method("POST"))
            .and(path("/v1/mods/files"))
            .and(body_json(json!({"fileIds": [7]})))
            .respond_with(ResponseTemplate::new(200).set_body_json(files))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/mods/394468"))
            .respond_with(ResponseTemplate::new(200).set_body_string(mod_json(json!(true))))
            .mount(&server)
            .await;
        let v = cf(&server).version("7").await.unwrap();
        assert_eq!(v.file.url, None);
        assert_eq!(v.project_id, "394468");
    }

    #[tokio::test]
    async fn release_types_map_to_version_types() {
        let server = MockServer::start().await;
        let file = |id: u64, release: Value| {
            json!({"id": id, "modId": 394468, "displayName": format!("x {id}"),
                "fileName": format!("x-{id}.jar"), "fileDate": format!("2025-01-0{id}T00:00:00Z"),
                "fileLength": 1, "downloadUrl": "https://edge.forgecdn.net/files/x.jar",
                "hashes": [], "gameVersions": ["1.21.11"], "releaseType": release})
        };
        // 1 release, 2 beta, 3 alpha; anything else counts as the least stable one.
        let files = json!({"data": [
            file(1, json!(1)), file(2, json!(2)), file(3, json!(3)), file(4, json!(9)),
            file(5, Value::Null)
        ]});
        Mock::given(method("GET"))
            .and(path("/v1/mods/394468"))
            .respond_with(ResponseTemplate::new(200).set_body_string(mod_json(json!(true))))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/mods/394468/files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(files))
            .mount(&server)
            .await;
        let list = cf(&server)
            .versions("394468", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        let types: Vec<(&str, VersionType)> = list
            .iter()
            .map(|v| (v.id.as_str(), v.version_type))
            .collect();
        assert_eq!(
            types,
            [
                ("5", VersionType::Alpha),
                ("4", VersionType::Alpha),
                ("3", VersionType::Alpha),
                ("2", VersionType::Beta),
                ("1", VersionType::Release),
            ]
        );
    }

    #[tokio::test]
    async fn relation_types_map_to_dependency_kinds() {
        let server = MockServer::start().await;
        mount_files(&server, json!(true)).await;
        let list = cf(&server)
            .versions("394468", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        let deps: Vec<(Option<&str>, DependencyKind)> = list[0]
            .dependencies
            .iter()
            .map(|d| (d.project_id.as_deref(), d.kind))
            .collect();
        assert_eq!(
            deps,
            [
                (Some("306612"), DependencyKind::Required),
                (Some("455508"), DependencyKind::Optional),
                (Some("361579"), DependencyKind::Incompatible),
                (Some("100001"), DependencyKind::Embedded),
                (Some("100003"), DependencyKind::Embedded),
            ]
        );
    }

    #[tokio::test]
    async fn legacy_fabric_has_no_files() {
        let server = MockServer::start().await;
        let c = cf(&server);
        let err = c
            .versions("394468", "1.8.9", LoaderKind::LegacyFabric)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::NoCompatibleVersion { .. }), "{err}");
        let page = c.search(&query(LoaderKind::LegacyFabric)).await.unwrap();
        assert!(page.hits.is_empty());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn ids_and_categories_are_numbers_only() {
        let server = MockServer::start().await;
        let c = cf(&server);
        for bad in ["../x", "1/2", "abc", ""] {
            assert!(matches!(
                c.versions(bad, "1.21.11", LoaderKind::Fabric).await,
                Err(Error::UnsafePath(_))
            ));
            assert!(matches!(c.version(bad).await, Err(Error::UnsafePath(_))));
        }
        let mut q = query(LoaderKind::Fabric);
        q.category = Some("1&gameId=1".into());
        assert!(matches!(c.search(&q).await, Err(Error::UnsafePath(_))));
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn categories_are_the_mod_categories() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/categories"))
            .and(query_param("gameId", "432"))
            .and(query_param("classId", "6"))
            .respond_with(ResponseTemplate::new(200).set_body_string(CATEGORIES))
            .mount(&server)
            .await;
        let ids: Vec<String> = cf(&server)
            .categories()
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["424", "421"]);
    }
}
