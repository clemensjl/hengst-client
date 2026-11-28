//! Mock of the CurseForge Core API v1 below `<base>/curseforge`. Every route answers only requests
//! with `x-api-key: TEST_KEY` (others get no mock and so a 404). Three mods for Minecraft `9.9`
//! with Fabric: [`MOD`] needs [`LIB`]; [`BLOCKED`] forbids distribution, so its file has no URL
//! and nothing serves it.

use crate::modrinth::file_bytes;
use hengst_core::download::sha1_hex;
use serde_json::{json, Value};
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A fake key; never a real one.
pub const TEST_KEY: &str = "test-curseforge-key";
pub const MOD: u64 = 1001;
pub const LIB: u64 = 1002;
pub const BLOCKED: u64 = 1003;

fn file_id(mod_id: u64) -> u64 {
    mod_id + 1000
}

fn file_name(mod_id: u64) -> String {
    format!("cf-mod-{mod_id}-1.0.jar")
}

fn the_mod(id: u64, allow: bool) -> Value {
    json!({"id": id, "name": format!("CF Mod {id}"), "slug": format!("cf-mod-{id}"),
        "summary": "for tests", "authors": [{"name": "mock"}], "downloadCount": 7.0,
        "categories": [{"name": "Cosmetic"}], "allowModDistribution": allow})
}

fn the_file(base: &str, mod_id: u64, allow: bool) -> Value {
    let name = file_name(mod_id);
    let bytes = file_bytes(&name);
    let deps = if mod_id == MOD {
        json!([{"modId": LIB, "relationType": 3}])
    } else {
        json!([])
    };
    json!({"id": file_id(mod_id), "modId": mod_id, "displayName": format!("CF Mod {mod_id} 1.0"),
        "fileName": name, "fileDate": "2099-01-01T00:00:00Z", "fileLength": bytes.len(),
        "downloadUrl": if allow { Value::String(format!("{base}/curseforge/files/{name}")) } else { Value::Null },
        "hashes": [{"value": sha1_hex(&bytes), "algo": 1}], "dependencies": deps,
        "gameVersions": ["9.9", "Fabric"]})
}

async fn answer(server: &MockServer, verb: &str, p: String, body: Value) {
    Mock::given(method(verb))
        .and(path(p))
        .and(header("x-api-key", TEST_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

/// Mounts search (all three mods), each mod, its file list and its file by id, the categories, and
/// the files of the two mods that allow distribution.
pub async fn mount_curseforge(server: &MockServer) {
    let base = server.uri();
    let mods = [(MOD, true), (LIB, true), (BLOCKED, false)];
    let all: Vec<Value> = mods.iter().map(|(id, a)| the_mod(*id, *a)).collect();
    answer(
        server,
        "GET",
        "/curseforge/v1/mods/search".into(),
        json!({"data": all, "pagination": {"index": 0, "pageSize": 20, "resultCount": 3, "totalCount": 3}}),
    )
    .await;
    for (id, allow) in mods {
        let file = the_file(&base, id, allow);
        answer(
            server,
            "GET",
            format!("/curseforge/v1/mods/{id}"),
            json!({"data": the_mod(id, allow)}),
        )
        .await;
        answer(
            server,
            "GET",
            format!("/curseforge/v1/mods/{id}/files"),
            json!({"data": [file.clone()], "pagination": {"index": 0, "pageSize": 50, "resultCount": 1, "totalCount": 1}}),
        )
        .await;
        Mock::given(method("POST"))
            .and(path("/curseforge/v1/mods/files"))
            .and(header("x-api-key", TEST_KEY))
            .and(body_json(json!({"fileIds": [file_id(id)]})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [file]})))
            .mount(server)
            .await;
        if allow {
            let name = file_name(id);
            Mock::given(method("GET"))
                .and(path(format!("/curseforge/files/{name}")))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(file_bytes(&name)))
                .mount(server)
                .await;
        }
    }
    answer(
        server,
        "GET",
        "/curseforge/v1/categories".into(),
        json!({"data": [{"id": 424, "name": "Cosmetic", "classId": 6, "isClass": false}]}),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modrinth::content_endpoints;
    use hengst_core::content::curseforge::CurseForge;
    use hengst_core::content::ContentProvider;
    use hengst_core::loaders::LoaderKind;
    use hengst_core::secret::Secret;

    #[tokio::test]
    async fn the_core_client_reads_the_mock() {
        let server = MockServer::builder().start().await;
        mount_curseforge(&server).await;
        let ep = content_endpoints(&server.uri());
        let cf = CurseForge::new(
            hengst_core::download::http_client(),
            ep.curseforge,
            Some(Secret::new(TEST_KEY)),
        );
        let v = &cf
            .versions(&MOD.to_string(), "9.9", LoaderKind::Fabric)
            .await
            .unwrap()[0];
        assert_eq!(v.dependencies[0].project_id, Some(LIB.to_string()));
        let body = reqwest::get(v.file.url.clone().unwrap())
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(v.file.sha1.as_deref(), Some(sha1_hex(&body).as_str()));
        let blocked = cf.version(&file_id(BLOCKED).to_string()).await.unwrap();
        assert_eq!(blocked.file.url, None);
        assert_eq!(cf.categories().await.unwrap().len(), 1);
    }
}
