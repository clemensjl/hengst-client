//! Mock of what installing the Hengst mod needs, below the mock's base URL: the Modrinth versions
//! of its API mod for game [`GAME`] with Fabric, and the mod's jar under a GitHub-shaped address
//! (`<base>/clemensjl/hengst-client/releases/download/mod-v<version>/<file>`). [`manifest_json`]
//! is a mod manifest for that jar with the addresses of the real releases; the core downloads
//! from [`prefix`] instead (its test seam), so the manifest's host rule stays as it ships.

use crate::modrinth::{file_bytes, sha512_hex};
use hengst_core::download::sha1_hex;
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The game version the mock's manifest has a jar for (with Fabric).
pub const GAME: &str = "1.21.11";
/// The Modrinth id of the API mod (Fabric API), as in the real manifest.
pub const API_PROJECT: &str = "P7dR8mSH";
pub const API_VERSION: &str = "MOCKfapiv1";
pub const API_FILE: &str = "mock-fabric-api-1.0.jar";
pub const MOD_VERSION: &str = "0.1.0";
const RELEASES: &str = "/clemensjl/hengst-client/releases/download/mod-v";

/// The jar's file name, as the manifest requires it.
pub fn jar_name() -> String {
    format!("hengst-mod-{MOD_VERSION}+{GAME}.jar")
}

/// The bytes the mock serves as the jar.
pub fn jar_bytes() -> Vec<u8> {
    file_bytes(&jar_name())
}

/// Where the core downloads the jar from for a mock at `base` (in place of the real prefix).
pub fn prefix(base: &str) -> String {
    format!("{}{RELEASES}", base.trim_end_matches('/'))
}

/// A mod manifest (schema 1) with the mock's jar for [`GAME`] and Fabric.
pub fn manifest_json() -> String {
    let jar = jar_bytes();
    let file = jar_name();
    serde_json::to_string_pretty(&json!({
        "schema": 1,
        "modVersion": MOD_VERSION,
        "entries": [{
            "game": GAME, "loader": "fabric", "file": file, "size": jar.len(),
            "sha512": sha512_hex(&jar),
            "url": format!("https://github.com{RELEASES}{MOD_VERSION}/{file}"),
            "api": API_PROJECT
        }]
    }))
    .expect("json")
}

fn api_version(base: &str) -> Value {
    let bytes = file_bytes(API_FILE);
    json!({
        "id": API_VERSION, "project_id": API_PROJECT, "name": "Mock Fabric API 1.0",
        "version_number": "1.0", "game_versions": [GAME], "loaders": ["fabric"],
        "date_published": "2099-01-01T00:00:00Z", "dependencies": [],
        "files": [{
            "hashes": {"sha1": sha1_hex(&bytes), "sha512": sha512_hex(&bytes)},
            "url": format!("{base}/modrinth/cdn/{API_FILE}"), "filename": API_FILE,
            "primary": true, "size": bytes.len()
        }]
    })
}

async fn serve(server: &MockServer, p: String, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .mount(server)
        .await;
}

/// Mounts the API mod's version list, the version by id and its file, and the jar.
pub async fn mount_companion(server: &MockServer) {
    let base = server.uri();
    let v = api_version(&base);
    let bytes = |v: &Value| serde_json::to_vec(v).expect("json");
    serve(
        server,
        format!("/modrinth/v2/project/{API_PROJECT}/version"),
        bytes(&json!([v])),
    )
    .await;
    serve(
        server,
        format!("/modrinth/v2/version/{API_VERSION}"),
        bytes(&v),
    )
    .await;
    serve(
        server,
        format!("/modrinth/cdn/{API_FILE}"),
        file_bytes(API_FILE),
    )
    .await;
    serve(
        server,
        format!("{RELEASES}{MOD_VERSION}/{}", jar_name()),
        jar_bytes(),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use hengst_core::companion::Manifest;
    use hengst_core::loaders::LoaderKind;

    #[test]
    fn the_manifest_passes_the_cores_checks() {
        let m = Manifest::from_json(&manifest_json()).unwrap();
        let e = m.entry(GAME, LoaderKind::Fabric).unwrap();
        assert_eq!(e.file, jar_name());
        assert_eq!(e.size, jar_bytes().len() as u64);
    }

    #[tokio::test]
    async fn the_jar_is_served_under_the_prefix() {
        let server = MockServer::builder().start().await;
        mount_companion(&server).await;
        let url = format!("{}{MOD_VERSION}/{}", prefix(&server.uri()), jar_name());
        let body = reqwest::get(url).await.unwrap().bytes().await.unwrap();
        assert_eq!(body.to_vec(), jar_bytes());
    }
}
