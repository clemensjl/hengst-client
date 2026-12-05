//! Modrinth API v2 client: search, project versions, single versions, project titles and the
//! category tags.
//! Requests carry the core's `USER_AGENT` (with the project's contact), as Modrinth asks.

use super::{
    api_get, check_remote_id, hex_hash, Category, ContentProvider, ContentVersion, Dependency,
    DependencyKind, ProjectHit, Provider, RemoteFile, SearchPage, SearchQuery, VersionType,
};
use crate::loaders::LoaderKind;
use crate::{Error, Result};
use serde::Deserialize;

/// The Modrinth loader tags a search or version filter uses for an instance loader. Quilt also
/// loads Fabric mods. Legacy Fabric has its own tag (`legacy-fabric`, listed by `/v2/tag/loader`).
pub fn modrinth_loaders(kind: LoaderKind) -> &'static [&'static str] {
    match kind {
        LoaderKind::Fabric => &["fabric"],
        LoaderKind::Quilt => &["quilt", "fabric"],
        LoaderKind::LegacyFabric => &["legacy-fabric"],
        LoaderKind::Forge => &["forge"],
        LoaderKind::NeoForge => &["neoforge"],
    }
}

#[derive(Clone, Debug)]
pub struct Modrinth {
    client: reqwest::Client,
    base: String,
}

impl Modrinth {
    /// `base` is the API origin (`ContentEndpoints::modrinth`), without `/v2`.
    pub fn new(client: reqwest::Client, base: impl Into<String>) -> Self {
        Self {
            client,
            base: base.into().trim_end_matches('/').to_string(),
        }
    }

    fn url(&self, path: &str, query: &[(&str, String)]) -> Result<reqwest::Url> {
        let mut url = reqwest::Url::parse(&format!("{}/v2/{path}", self.base))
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
        let text = url.to_string();
        let body = api_get(Provider::Modrinth, &text, || self.client.get(url.clone())).await?;
        Ok(serde_json::from_slice(&body)?)
    }

    /// The newest version for `game` and `loader` of the project behind each file hash (SHA-512,
    /// lower-case hex), in one `POST /v2/version_files/update`. Keyed by the hash as sent; hashes
    /// Modrinth does not know are missing. Without hashes no request is made.
    pub async fn version_files_update(
        &self,
        hashes: &[String],
        game: &str,
        loader: LoaderKind,
    ) -> Result<std::collections::HashMap<String, ContentVersion>> {
        if hashes.is_empty() {
            return Ok(Default::default());
        }
        let loaders = modrinth_loaders(loader);
        let url = self.url("version_files/update", &[])?;
        let text = url.to_string();
        let body = serde_json::json!({
            "hashes": hashes,
            "algorithm": "sha512",
            "loaders": loaders,
            "game_versions": [game],
        });
        let answer = api_get(Provider::Modrinth, &text, || {
            self.client.post(url.clone()).json(&body)
        })
        .await?;
        let map: std::collections::HashMap<String, Version> = serde_json::from_slice(&answer)?;
        Ok(map
            .into_iter()
            // Only answers for hashes that were asked about, and versions that fit.
            .filter(|(h, v)| hashes.contains(h) && v.fits(game, loaders))
            .filter_map(|(h, v)| Some((h, v.into_content()?)))
            .collect())
    }
}

#[derive(Deserialize)]
struct SearchAnswer {
    hits: Vec<Hit>,
    #[serde(default)]
    offset: u32,
    #[serde(default)]
    total_hits: u64,
}

#[derive(Deserialize)]
struct Hit {
    project_id: String,
    slug: Option<String>,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    categories: Vec<String>,
}

#[derive(Deserialize)]
struct Version {
    id: String,
    project_id: String,
    name: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    date_published: String,
    /// `release`, `beta` or `alpha`.
    #[serde(default)]
    version_type: Option<String>,
    #[serde(default)]
    dependencies: Vec<Dep>,
    #[serde(default)]
    files: Vec<File>,
}

#[derive(Deserialize)]
struct Dep {
    version_id: Option<String>,
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    hashes: Hashes,
    url: Option<String>,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    size: u64,
}

#[derive(Default, Deserialize)]
struct Hashes {
    sha1: Option<String>,
    sha512: Option<String>,
}

/// The part of a project `GET /v2/projects` answers with that a plan uses.
#[derive(Deserialize)]
struct ProjectTitle {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
    project_type: String,
    #[serde(default)]
    header: String,
}

impl Version {
    /// The version with its primary file (else the first); `None` without any file.
    fn into_content(self) -> Option<ContentVersion> {
        let pick = self
            .files
            .iter()
            .position(|f| f.primary)
            .unwrap_or_default();
        let file = self.files.into_iter().nth(pick)?;
        let dependencies = self
            .dependencies
            .into_iter()
            .filter_map(|d| {
                let kind = match d.dependency_type.as_str() {
                    "required" => DependencyKind::Required,
                    "optional" => DependencyKind::Optional,
                    "incompatible" => DependencyKind::Incompatible,
                    "embedded" => DependencyKind::Embedded,
                    _ => return None,
                };
                Some(Dependency {
                    project_id: d.project_id,
                    version_id: d.version_id,
                    kind,
                })
            })
            .collect();
        Some(ContentVersion {
            provider: Provider::Modrinth,
            project_id: self.project_id,
            id: self.id,
            name: self.name,
            file: RemoteFile {
                url: file.url,
                file_name: file.filename,
                size: file.size,
                sha1: hex_hash(file.hashes.sha1.as_deref(), 40),
                sha512: hex_hash(file.hashes.sha512.as_deref(), 128),
            },
            dependencies,
            published: self.date_published,
            version_type: match self.version_type.as_deref() {
                Some("release") => VersionType::Release,
                Some("beta") => VersionType::Beta,
                _ => VersionType::Alpha,
            },
        })
    }

    fn fits(&self, game: &str, loaders: &[&str]) -> bool {
        self.game_versions.iter().any(|g| g == game)
            && self.loaders.iter().any(|l| loaders.contains(&l.as_str()))
    }
}

impl ContentProvider for Modrinth {
    fn provider(&self) -> Provider {
        Provider::Modrinth
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchPage> {
        let loader = query.loader.ok_or(Error::ContentNeedsLoader)?;
        // Facets: the outer list is AND, each inner list OR. serde_json quotes the values.
        let mut facets = vec![
            vec!["project_type:mod".to_string()],
            vec![format!("versions:{}", query.game)],
            modrinth_loaders(loader)
                .iter()
                .map(|l| format!("categories:{l}"))
                .collect(),
        ];
        if let Some(category) = &query.category {
            facets.push(vec![format!("categories:{category}")]);
        }
        let url = self.url(
            "search",
            &[
                ("query", query.text.clone()),
                ("facets", serde_json::to_string(&facets)?),
                ("offset", query.offset.to_string()),
                ("limit", query.page_size().to_string()),
            ],
        )?;
        let answer: SearchAnswer = self.get(url).await?;
        Ok(SearchPage {
            hits: answer
                .hits
                .into_iter()
                .map(|h| ProjectHit {
                    provider: Provider::Modrinth,
                    slug: h.slug.unwrap_or_else(|| h.project_id.clone()),
                    id: h.project_id,
                    title: h.title,
                    summary: h.description,
                    author: h.author,
                    downloads: h.downloads,
                    categories: h.categories,
                })
                .collect(),
            total: answer.total_hits,
            offset: answer.offset,
        })
    }

    async fn versions(
        &self,
        project_id: &str,
        game: &str,
        loader: LoaderKind,
    ) -> Result<Vec<ContentVersion>> {
        let id = check_remote_id(project_id)?;
        let loaders = modrinth_loaders(loader);
        let url = self.url(
            &format!("project/{id}/version"),
            &[
                ("loaders", serde_json::to_string(loaders)?),
                ("game_versions", serde_json::to_string(&[game])?),
            ],
        )?;
        let mut list: Vec<Version> = self.get(url).await?;
        // The server filters already; a version that does not fit, or belongs to another
        // project, is still never offered.
        list.retain(|v| v.project_id == id && v.fits(game, loaders));
        list.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        Ok(list.into_iter().filter_map(Version::into_content).collect())
    }

    async fn version(&self, version_id: &str) -> Result<ContentVersion> {
        let id = check_remote_id(version_id)?;
        let v: Version = self.get(self.url(&format!("version/{id}"), &[])?).await?;
        let project = v.project_id.clone();
        v.into_content()
            .ok_or(Error::NoCompatibleVersion { project })
    }

    async fn categories(&self) -> Result<Vec<Category>> {
        let tags: Vec<Tag> = self.get(self.url("tag/category", &[])?).await?;
        Ok(tags
            .into_iter()
            .filter(|t| t.project_type == "mod" && t.header == "categories")
            .map(|t| Category {
                id: t.name.clone(),
                name: t.name,
            })
            .collect())
    }

    async fn project_titles(
        &self,
        project_ids: &[String],
    ) -> Result<std::collections::HashMap<String, String>> {
        let ids = project_ids
            .iter()
            .map(|id| check_remote_id(id))
            .collect::<Result<Vec<&str>>>()?;
        if ids.is_empty() {
            return Ok(Default::default());
        }
        // `GET /v2/projects?ids=["a","b"]`: one request for all of them.
        let url = self.url("projects", &[("ids", serde_json::to_string(&ids)?)])?;
        let list: Vec<ProjectTitle> = self.get(url).await?;
        Ok(list
            .into_iter()
            .filter(|p| ids.contains(&p.id.as_str()))
            .map(|p| (p.id, p.title))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::{http_client, MAX_JSON_BYTES, USER_AGENT};
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SEARCH: &str = include_str!("../../tests/fixtures/modrinth/search.json");
    const VERSIONS: &str = include_str!("../../tests/fixtures/modrinth/versions.json");
    const NO_HASHES: &str = include_str!("../../tests/fixtures/modrinth/version-no-hashes.json");
    const CATEGORIES: &str = include_str!("../../tests/fixtures/modrinth/categories.json");
    const PROJECTS: &str = include_str!("../../tests/fixtures/modrinth/projects.json");

    fn query(loader: Option<LoaderKind>) -> SearchQuery {
        SearchQuery {
            text: "sodium".into(),
            game: "1.21.11".into(),
            loader,
            category: None,
            offset: 0,
            limit: 20,
        }
    }

    async fn serve(server: &MockServer, p: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(p.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(server)
            .await;
    }

    fn client(server: &MockServer) -> Modrinth {
        Modrinth::new(http_client(), server.uri())
    }

    fn facets(server_request: &wiremock::Request) -> Vec<Vec<String>> {
        let (_, v) = server_request
            .url
            .query_pairs()
            .find(|(k, _)| k == "facets")
            .expect("facets sent");
        serde_json::from_str(&v).unwrap()
    }

    #[tokio::test]
    async fn search_sends_facets_for_game_loader_and_category() {
        let server = MockServer::start().await;
        serve(&server, "/v2/search", SEARCH).await;
        let mut q = query(Some(LoaderKind::Fabric));
        q.category = Some("optimization".into());
        q.offset = 40;
        q.limit = 500;
        client(&server).search(&q).await.unwrap();
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        let r = &requests[0];
        assert_eq!(
            facets(r),
            vec![
                vec!["project_type:mod".to_string()],
                vec!["versions:1.21.11".to_string()],
                vec!["categories:fabric".to_string()],
                vec!["categories:optimization".to_string()],
            ]
        );
        let get = |k: &str| {
            r.url
                .query_pairs()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string())
        };
        assert_eq!(get("query").as_deref(), Some("sodium"));
        assert_eq!(get("offset").as_deref(), Some("40"));
        assert_eq!(get("limit").as_deref(), Some("50"), "the page is capped");
    }

    #[tokio::test]
    async fn search_maps_hits() {
        let server = MockServer::start().await;
        serve(&server, "/v2/search", SEARCH).await;
        let page = client(&server)
            .search(&query(Some(LoaderKind::Fabric)))
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.offset, 0);
        assert_eq!(
            page.hits[0],
            ProjectHit {
                provider: Provider::Modrinth,
                id: "AANobbMI".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                summary:
                    "The fastest and most compatible rendering optimization mod for Minecraft."
                        .into(),
                author: "jellysquid3".into(),
                downloads: 61234567,
                categories: vec![
                    "optimization".into(),
                    "fabric".into(),
                    "neoforge".into(),
                    "quilt".into()
                ],
            }
        );
        assert_eq!(page.hits[1].slug, "fabric-api");
    }

    #[tokio::test]
    async fn quilt_searches_quilt_and_fabric() {
        let server = MockServer::start().await;
        serve(&server, "/v2/search", SEARCH).await;
        client(&server)
            .search(&query(Some(LoaderKind::Quilt)))
            .await
            .unwrap();
        let r = &server.received_requests().await.unwrap()[0];
        assert_eq!(
            facets(r)[2],
            vec![
                "categories:quilt".to_string(),
                "categories:fabric".to_string()
            ]
        );
        assert_eq!(
            modrinth_loaders(LoaderKind::LegacyFabric),
            ["legacy-fabric"]
        );
    }

    #[tokio::test]
    async fn versions_are_newest_first_and_filtered() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/project/AANobbMI/version"))
            .and(query_param("loaders", r#"["fabric"]"#))
            .and(query_param("game_versions", r#"["1.21.11"]"#))
            .respond_with(ResponseTemplate::new(200).set_body_string(VERSIONS))
            .expect(1)
            .mount(&server)
            .await;
        let list = client(&server)
            .versions("AANobbMI", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        // The NeoForge build the fixture also holds is left out; the newest comes first.
        let ids: Vec<&str> = list.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["NEWv0002", "OLDv0001"]);
        let newest = &list[0];
        assert_eq!(newest.file.file_name, "sodium-fabric-0.8.0+mc1.21.11.jar");
        assert_eq!(newest.file.sha1.as_deref(), Some("3".repeat(40).as_str()));
        assert_eq!(
            newest.file.sha512.as_deref(),
            Some("3".repeat(128).as_str())
        );
        assert_eq!(newest.file.size, 1100000);
        assert_eq!(
            newest.dependencies,
            vec![
                Dependency {
                    project_id: Some("P7dR8mSH".into()),
                    version_id: None,
                    kind: DependencyKind::Required
                },
                Dependency {
                    project_id: Some("YL57xq9U".into()),
                    version_id: Some("IRISv001".into()),
                    kind: DependencyKind::Optional
                },
                Dependency {
                    project_id: Some("OptiFine".into()),
                    version_id: None,
                    kind: DependencyKind::Incompatible
                },
                Dependency {
                    project_id: Some("EMBEDDED".into()),
                    version_id: None,
                    kind: DependencyKind::Embedded
                },
            ]
        );
        assert!(matches!(
            client(&server)
                .versions("../search", "1.21.11", LoaderKind::Fabric)
                .await,
            Err(Error::UnsafePath(_))
        ));
    }

    #[tokio::test]
    async fn versions_of_another_project_are_dropped() {
        let server = MockServer::start().await;
        let mut list: Vec<serde_json::Value> = serde_json::from_str(VERSIONS).unwrap();
        list[0]["project_id"] = "SOMEONEX".into();
        let first = list[0]["id"].as_str().unwrap().to_string();
        serve(
            &server,
            "/v2/project/AANobbMI/version",
            &serde_json::to_string(&list).unwrap(),
        )
        .await;
        let got = client(&server)
            .versions("AANobbMI", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        assert!(!got.is_empty());
        assert!(got.iter().all(|v| v.project_id == "AANobbMI"));
        assert!(got.iter().all(|v| v.id != first));
    }

    #[tokio::test]
    async fn versions_carry_their_type_and_keep_their_order() {
        let server = MockServer::start().await;
        let mut list: Vec<serde_json::Value> = serde_json::from_str(VERSIONS).unwrap();
        // The newest build becomes an alpha: the list stays newest first, nothing is preferred.
        for v in list.iter_mut().filter(|v| v["id"] == "NEWv0002") {
            v["version_type"] = "alpha".into();
        }
        serve(
            &server,
            "/v2/project/AANobbMI/version",
            &serde_json::to_string(&list).unwrap(),
        )
        .await;
        serve(&server, "/v2/version/NOHASH01", NO_HASHES).await;
        let c = client(&server);
        let got = c
            .versions("AANobbMI", "1.21.11", LoaderKind::Fabric)
            .await
            .unwrap();
        let types: Vec<(&str, VersionType)> = got
            .iter()
            .map(|v| (v.id.as_str(), v.version_type))
            .collect();
        assert_eq!(
            types,
            [
                ("NEWv0002", VersionType::Alpha),
                ("OLDv0001", VersionType::Release)
            ]
        );
        assert_eq!(
            c.version("NOHASH01").await.unwrap().version_type,
            VersionType::Beta
        );
        // A missing or unknown type counts as the least stable one.
        let mut one: serde_json::Value = serde_json::from_str(NO_HASHES).unwrap();
        for (id, value) in [("MISSING1", None), ("UNKNOWN1", Some("nightly"))] {
            one["id"] = id.into();
            match value {
                Some(v) => one["version_type"] = v.into(),
                None => {
                    one.as_object_mut().unwrap().remove("version_type");
                }
            }
            serve(&server, &format!("/v2/version/{id}"), &one.to_string()).await;
            assert_eq!(
                c.version(id).await.unwrap().version_type,
                VersionType::Alpha,
                "{id}"
            );
        }
    }

    #[tokio::test]
    async fn version_without_hashes_keeps_none() {
        let server = MockServer::start().await;
        serve(&server, "/v2/version/NOHASH01", NO_HASHES).await;
        let v = client(&server).version("NOHASH01").await.unwrap();
        assert_eq!(v.file.sha1, None);
        assert_eq!(v.file.sha512, None);
        assert_eq!(v.file.file_name, "sodium.jar");
    }

    #[tokio::test]
    async fn categories_are_the_mod_categories() {
        let server = MockServer::start().await;
        serve(&server, "/v2/tag/category", CATEGORIES).await;
        let names: Vec<String> = client(&server)
            .categories()
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(names, ["adventure", "optimization"]);
    }

    #[tokio::test]
    async fn project_titles_come_in_one_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/projects"))
            .and(query_param("ids", r#"["FABRICAP","GONE0001"]"#))
            .respond_with(ResponseTemplate::new(200).set_body_string(PROJECTS))
            .expect(1)
            .mount(&server)
            .await;
        let c = client(&server);
        let titles = c
            .project_titles(&["FABRICAP".into(), "GONE0001".into()])
            .await
            .unwrap();
        // A project Modrinth does not know is missing; one that was not asked about is dropped.
        assert_eq!(
            titles,
            std::collections::HashMap::from([("FABRICAP".to_string(), "Fabric API".to_string())])
        );
        // Nothing to ask: no request. An id that could leave its query value: refused unsent.
        assert!(c.project_titles(&[]).await.unwrap().is_empty());
        assert!(matches!(
            c.project_titles(&["a\"]".into()]).await,
            Err(Error::UnsafePath(_))
        ));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn rate_limit_waits_once_then_fails() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
            .mount(&server)
            .await;
        let started = std::time::Instant::now();
        let err = client(&server)
            .search(&query(Some(LoaderKind::Fabric)))
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                Error::RateLimited {
                    provider: Provider::Modrinth
                }
            ),
            "{err}"
        );
        assert!(started.elapsed() >= std::time::Duration::from_secs(1));
        assert_eq!(server.received_requests().await.unwrap().len(), 2);

        // One 429, then an answer: the wait is honoured and the second try succeeds. A huge
        // Retry-After is capped (not waited here: the mock asks for 0 s).
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        serve(&server, "/v2/search", SEARCH).await;
        let page = client(&server)
            .search(&query(Some(LoaderKind::Fabric)))
            .await
            .unwrap();
        assert_eq!(page.hits.len(), 2);
    }

    #[tokio::test]
    async fn oversized_answer_is_refused() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_JSON_BYTES + 1]))
            .mount(&server)
            .await;
        let err = client(&server)
            .search(&query(Some(LoaderKind::Fabric)))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::TooLarge { .. }), "{err}");
    }

    #[tokio::test]
    async fn vanilla_instance_has_no_mod_search() {
        let server = MockServer::start().await;
        let err = client(&server).search(&query(None)).await.unwrap_err();
        assert!(matches!(err, Error::ContentNeedsLoader), "{err}");
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn user_agent_names_the_project() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/tag/category"))
            .and(header("user-agent", USER_AGENT))
            .respond_with(ResponseTemplate::new(200).set_body_string(CATEGORIES))
            .expect(1)
            .mount(&server)
            .await;
        client(&server).categories().await.unwrap();
        assert!(USER_AGENT.contains("github.com/clemensjl/hengst-client"));
    }
}
