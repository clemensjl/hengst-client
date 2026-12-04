//! Mock of the Modrinth API v2 below `<base>/modrinth`: two mod projects for Minecraft `9.9` with
//! Fabric, the second required by the first, with downloadable files whose hashes match. Point the
//! core at it with [`content_endpoints`].

use hengst_core::content::ContentEndpoints;
use hengst_core::download::sha1_hex;
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The project that needs [`API_PROJECT`].
pub const MOD_PROJECT: &str = "MOCKsod1";
pub const MOD_VERSION: &str = "MOCKsodv1";
pub const API_PROJECT: &str = "MOCKapi1";
pub const API_VERSION: &str = "MOCKapiv1";

/// The bytes the mock serves for a file name.
pub fn file_bytes(file_name: &str) -> Vec<u8> {
    format!("mock jar {file_name}").into_bytes()
}

pub fn sha512_hex(data: &[u8]) -> String {
    Sha512::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn version(base: &str, project: &str, id: &str, file: &str, deps: Value) -> Value {
    let bytes = file_bytes(file);
    json!({
        "id": id, "project_id": project, "name": format!("{project} 1.0"),
        "version_number": "1.0", "game_versions": ["9.9"], "loaders": ["fabric"],
        "date_published": "2099-01-01T00:00:00Z", "dependencies": deps,
        "files": [{
            "hashes": {"sha1": sha1_hex(&bytes), "sha512": sha512_hex(&bytes)},
            "url": format!("{base}/modrinth/cdn/{file}"), "filename": file,
            "primary": true, "size": bytes.len()
        }]
    })
}

fn hit(id: &str, slug: &str, title: &str) -> Value {
    json!({"project_id": id, "slug": slug, "title": title, "description": format!("{title} for tests"),
        "author": "mock", "downloads": 42, "categories": ["optimization", "fabric"]})
}

async fn serve(server: &MockServer, p: String, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .mount(server)
        .await;
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).expect("json")
}

/// Mounts search (always both projects), the project titles, the version lists of both projects,
/// both versions by id, the category tags, the two files and an update check that finds nothing.
pub async fn mount_modrinth(server: &MockServer) {
    let base = server.uri();
    let api = version(
        &base,
        API_PROJECT,
        API_VERSION,
        "mock-api-1.0.jar",
        json!([]),
    );
    let main = version(
        &base,
        MOD_PROJECT,
        MOD_VERSION,
        "mock-sodium-1.0.jar",
        json!([{"project_id": API_PROJECT, "version_id": null, "dependency_type": "required"}]),
    );
    let search = json!({"hits": [hit(MOD_PROJECT, "mock-sodium", "Mock Sodium"),
        hit(API_PROJECT, "mock-api", "Mock API")], "offset": 0, "limit": 20, "total_hits": 2});
    serve(server, "/modrinth/v2/search".into(), bytes(&search)).await;
    // `GET /v2/projects?ids=[..]` (dependency titles): both projects, whatever was asked; the
    // core keeps only the ids it asked about.
    let projects = json!([{"id": MOD_PROJECT, "slug": "mock-sodium", "title": "Mock Sodium"},
        {"id": API_PROJECT, "slug": "mock-api", "title": "Mock API"}]);
    serve(server, "/modrinth/v2/projects".into(), bytes(&projects)).await;
    for (project, id, v) in [
        (MOD_PROJECT, MOD_VERSION, &main),
        (API_PROJECT, API_VERSION, &api),
    ] {
        serve(
            server,
            format!("/modrinth/v2/project/{project}/version"),
            bytes(&json!([v])),
        )
        .await;
        serve(server, format!("/modrinth/v2/version/{id}"), bytes(v)).await;
    }
    let tags = json!([{"name": "optimization", "project_type": "mod", "header": "categories"},
        {"name": "utility", "project_type": "mod", "header": "categories"}]);
    serve(server, "/modrinth/v2/tag/category".into(), bytes(&tags)).await;
    for file in ["mock-sodium-1.0.jar", "mock-api-1.0.jar"] {
        serve(server, format!("/modrinth/cdn/{file}"), file_bytes(file)).await;
    }
    // The update check: every mock file is the newest.
    Mock::given(method("POST"))
        .and(path("/modrinth/v2/version_files/update"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server)
        .await;
}

/// The content endpoints for a mock at `base`: Modrinth below `/modrinth`, CurseForge below
/// `/curseforge` (see `curseforge::mount_curseforge`).
pub fn content_endpoints(base: &str) -> ContentEndpoints {
    let base = base.trim_end_matches('/');
    ContentEndpoints {
        modrinth: format!("{base}/modrinth"),
        curseforge: format!("{base}/curseforge"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hengst_core::content::modrinth::Modrinth;
    use hengst_core::content::{ContentProvider, DependencyKind, SearchQuery};
    use hengst_core::loaders::LoaderKind;

    #[tokio::test]
    async fn the_core_client_reads_the_mock() {
        let server = MockServer::builder().start().await;
        mount_modrinth(&server).await;
        let ep = content_endpoints(&server.uri());
        let m = Modrinth::new(hengst_core::download::http_client(), ep.modrinth);
        let page = m
            .search(&SearchQuery {
                text: String::new(),
                game: "9.9".into(),
                loader: Some(LoaderKind::Fabric),
                category: None,
                offset: 0,
                limit: 20,
            })
            .await
            .unwrap();
        assert_eq!(page.hits.len(), 2);
        let v = &m
            .versions(MOD_PROJECT, "9.9", LoaderKind::Fabric)
            .await
            .unwrap()[0];
        assert_eq!(v.dependencies[0].kind, DependencyKind::Required);
        let url = v.file.url.clone().unwrap();
        let body = reqwest::get(url).await.unwrap().bytes().await.unwrap();
        assert_eq!(v.file.sha512.as_deref(), Some(sha512_hex(&body).as_str()));
        assert_eq!(m.version(API_VERSION).await.unwrap().id, API_VERSION);
        // Dependencies are titled by their project (C1): both titles in one request.
        let titles = m
            .project_titles(&[API_PROJECT.into(), MOD_PROJECT.into()])
            .await
            .unwrap();
        assert_eq!(
            titles.get(API_PROJECT).map(String::as_str),
            Some("Mock API")
        );
        assert_eq!(
            titles.get(MOD_PROJECT).map(String::as_str),
            Some("Mock Sodium")
        );
    }
}
