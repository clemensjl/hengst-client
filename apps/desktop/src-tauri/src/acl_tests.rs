//! The real capability (`capabilities/main.json` compiled into the context) is enforced by the
//! mock runtime too, so these tests exercise Tauri's access control, not just the JSON file.

use crate::state::AppState;
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindowBuilder};

/// Not in `command_list.rs`, so no permission names it.
#[tauri::command]
fn not_in_the_list() -> &'static str {
    "reached"
}

fn call(
    app: &tauri::App<tauri::test::MockRuntime>,
    window: &str,
    cmd: &str,
) -> Result<serde_json::Value, serde_json::Value> {
    call_with(app, window, cmd, InvokeBody::default())
}

fn call_with(
    app: &tauri::App<tauri::test::MockRuntime>,
    window: &str,
    cmd: &str,
    body: InvokeBody,
) -> Result<serde_json::Value, serde_json::Value> {
    let webview = app.get_webview_window(window).unwrap();
    get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "http://tauri.localhost".parse().unwrap(),
            body,
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize().unwrap())
    .map_err(|e| serde_json::to_value(e).unwrap())
}

fn app() -> (tauri::App<tauri::test::MockRuntime>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::new(Paths::new(dir.path()), Endpoints::default());
    // A delete reaching the command must never reach the real Recycle Bin.
    state.trasher = std::sync::Arc::new(|_| {
        Err(hengst_core::Error::Io(std::io::Error::other(
            "the test has no Recycle Bin",
        )))
    });
    // The opener plugin is registered, so a denied call proves the ACL, not a missing plugin.
    let app = mock_builder()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            crate::commands::app::app_info,
            // `app_quit` is left out on purpose: the mock runtime cannot exit (see the quit test).
            crate::commands::open::open_url,
            crate::commands::accounts::accounts_list,
            crate::commands::accounts::account_select,
            crate::commands::accounts::account_remove,
            crate::commands::accounts::login_start,
            crate::commands::accounts::login_cancel,
            crate::commands::accounts::login_reopen_browser,
            crate::commands::instances::loader_kinds,
            crate::commands::instances::loader_versions,
            crate::commands::instances::instances_list,
            crate::commands::instances::instance_create,
            crate::commands::instances::instance_select,
            crate::commands::instances::instance_delete,
            crate::commands::open::open_location,
            crate::commands::play::play,
            crate::commands::play::play_cancel,
            crate::commands::play::game_stop,
            crate::commands::play::game_force_stop,
            crate::commands::play::game_state,
            crate::commands::log::log_runs,
            crate::commands::log::log_attach,
            crate::commands::log::log_ack,
            crate::commands::log::log_detach,
            crate::commands::log::log_copy,
            crate::commands::content::content_search,
            crate::commands::content::content_categories,
            crate::commands::content::content_versions,
            crate::commands::content::content_plan_install,
            crate::commands::content::content_install,
            crate::commands::content::content_list,
            crate::commands::content::content_set_enabled,
            crate::commands::content::content_remove,
            crate::commands::content::content_updates_check,
            crate::commands::content::content_updates_apply,
            crate::commands::content::content_cancel,
            crate::commands::packs::pack_install,
            crate::commands::packs::pack_cancel,
            crate::commands::packs::pack_discard,
            crate::commands::backups::backups_list,
            crate::commands::backups::backup_create,
            crate::commands::backups::backup_cancel,
            crate::commands::backups::backup_restore,
            crate::commands::backups::backup_delete,
            crate::commands::crash::crash_analyze,
            crate::commands::import::import_preview,
            crate::commands::import::import_start,
            crate::commands::import::import_cancel,
            crate::commands::import::import_discard,
            crate::commands::servers::servers_list,
            crate::commands::servers::servers_favorites,
            crate::commands::servers::servers_ping,
            crate::commands::servers::servers_ping_cancel,
            crate::commands::servers::server_favorite_add,
            crate::commands::servers::server_favorite_remove,
            crate::commands::servers::play_join,
            crate::commands::skins::skins_profile,
            crate::commands::skins::skin_upload,
            crate::commands::skins::skin_reset,
            crate::commands::skins::cape_show,
            crate::commands::skins::cape_hide,
            not_in_the_list
        ])
        .build(tauri::generate_context!())
        .unwrap();
    for label in ["main", "other"] {
        WebviewWindowBuilder::new(&app, label, Default::default())
            .build()
            .unwrap();
    }
    (app, dir)
}

#[test]
fn the_main_window_may_call_a_granted_command() {
    let (app, _dir) = app();
    assert!(call(&app, "main", "app_info").is_ok());
}

#[test]
fn a_window_without_a_capability_may_call_nothing() {
    let (app, _dir) = app();
    let err = call(&app, "other", "app_info").unwrap_err();
    assert!(err.to_string().contains("not allowed"), "{err}");
}

#[test]
fn a_command_that_no_permission_names_is_rejected_for_the_main_window() {
    let (app, _dir) = app();
    let err = call(&app, "main", "not_in_the_list").unwrap_err();
    assert!(err.to_string().contains("not allowed"), "{err}");
}

#[test]
fn plugin_commands_are_not_granted_to_the_main_window() {
    let (app, _dir) = app();
    for cmd in [
        "plugin:opener|open_url",
        "plugin:window|inner_size",
        // The dialog plugin is registered but used from Rust only (the Java choice).
        "plugin:dialog|open",
        "plugin:dialog|save",
        "plugin:dialog|message",
        "plugin:dialog|ask",
        "plugin:dialog|confirm",
    ] {
        let err = call(&app, "main", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

#[test]
fn open_url_refuses_a_free_url_from_the_web_view() {
    let (app, _dir) = app();
    for body in [
        serde_json::json!({ "target": "https://evil.example/" }),
        serde_json::json!({ "url": "https://evil.example/" }),
    ] {
        let err = call_with(&app, "main", "open_url", InvokeBody::Json(body)).unwrap_err();
        // Granted to the window, but the argument is not a `UrlTarget`: nothing is opened.
        assert!(!err.to_string().contains("not allowed"), "{err}");
    }
}

#[test]
fn the_main_window_may_call_all_six_account_commands_and_others_may_not() {
    let (app, _dir) = app();
    let list = call(&app, "main", "accounts_list").unwrap();
    // The development account is the only possible entry (builds with `dev-offline`).
    let microsoft = list["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["kind"] == "microsoft")
        .count();
    assert_eq!(microsoft, 0);
    assert_eq!(list["canSignIn"], false);
    let cancelled = call_with(
        &app,
        "main",
        "login_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    // An operation that does not run has no address to open again: a typed error, not a panic.
    let err = call_with(
        &app,
        "main",
        "login_reopen_browser",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    )
    .unwrap_err();
    assert_eq!(err["code"], "invalidInput");
    // The other three are granted to the main window too: the call gets as far as its arguments.
    for (cmd, body) in [
        ("account_select", serde_json::json!({ "id": "nobody" })),
        ("account_remove", serde_json::json!({ "id": "nobody" })),
        (
            "login_start",
            serde_json::json!({ "method": "browser", "language": "en" }),
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert!(!err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
    for cmd in [
        "accounts_list",
        "account_select",
        "account_remove",
        "login_start",
        "login_cancel",
        "login_reopen_browser",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

#[test]
fn the_main_window_may_call_the_instance_commands_and_others_may_not() {
    let (app, _dir) = app();
    // Granted: the call gets as far as its arguments and the data (no network is reached with
    // these values).
    let kinds = call(&app, "main", "loader_kinds").unwrap();
    assert_eq!(kinds.as_array().unwrap().len(), 5);
    assert_eq!(
        call(&app, "main", "instances_list").unwrap(),
        serde_json::json!({ "instances": [], "incomplete": false })
    );
    for (cmd, body) in [
        ("instance_select", serde_json::json!({ "id": "nobody" })),
        ("instance_delete", serde_json::json!({ "id": "..\\x" })),
        (
            "open_location",
            serde_json::json!({ "target": { "kind": "instance", "id": "nobody" } }),
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "instanceNotFound", "{cmd}: {err}");
    }
    for cmd in [
        "loader_kinds",
        "loader_versions",
        "instances_list",
        "instance_create",
        "instance_select",
        "instance_delete",
        "open_location",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

#[test]
fn open_location_refuses_a_path_from_the_web_view() {
    let (app, _dir) = app();
    for body in [
        serde_json::json!({ "target": { "kind": "path", "path": "C:\\Windows" } }),
        serde_json::json!({ "target": "C:\\Windows" }),
        serde_json::json!({ "path": "C:\\Windows" }),
    ] {
        let err = call_with(&app, "main", "open_location", InvokeBody::Json(body)).unwrap_err();
        // Granted to the window, but the argument is not an `OpenTarget`: nothing is opened.
        assert!(!err.to_string().contains("not allowed"), "{err}");
        assert!(
            err.get("code").is_none(),
            "an argument error, not a command result: {err}"
        );
    }
}

#[test]
fn open_location_refuses_a_log_path_outside_the_logs_folders() {
    let (app, dir) = app();
    std::fs::write(dir.path().join("settings.log"), "x").unwrap();
    for path in [
        "settings.log",
        "logs/../settings.log",
        "C:\\Windows\\System32\\drivers\\etc\\hosts",
        "\\\\server\\share\\x.log",
        "logs/x.log:stream",
        "logs/missing.log",
    ] {
        let body = serde_json::json!({ "target": { "kind": "logFile", "path": path } });
        let err = call_with(&app, "main", "open_location", InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "openFailed", "{path}: {err}");
        assert!(err["action"].is_null(), "{path}: {err}");
        let detail = err["detail"].as_str().unwrap();
        assert!(!detail.contains("Windows\\System32"), "{detail}");
    }
}

/// Only the main window may quit the app. The command is not in this app's handler (the mock
/// runtime panics on exit), so the main window's call passes the capability check and then finds
/// no handler, while the other window's call is stopped by the check itself.
#[test]
fn only_the_main_window_may_quit_the_app() {
    let (app, _dir) = app();
    let main = call(&app, "main", "app_quit").unwrap_err();
    assert!(!main.to_string().contains("not allowed"), "{main}");
    assert!(main.to_string().contains("app_quit"), "{main}");
    let err = call(&app, "other", "app_quit").unwrap_err();
    assert!(err.to_string().contains("not allowed"), "{err}");
    assert!(crate::commands::app::app_quit_allowed(
        &app.state::<AppState>()
    ));
}

#[test]
fn the_main_window_may_call_the_play_commands_and_others_may_not() {
    let (app, _dir) = app();
    assert_eq!(
        call(&app, "main", "game_state").unwrap(),
        serde_json::json!({ "state": "idle", "data": { "lastExit": null } })
    );
    assert_eq!(
        call(&app, "main", "game_stop").unwrap(),
        serde_json::json!("notRunning")
    );
    assert_eq!(
        call(&app, "main", "game_force_stop").unwrap(),
        serde_json::json!(false)
    );
    let cancelled = call_with(
        &app,
        "main",
        "play_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in [
        "play",
        "play_cancel",
        "game_stop",
        "game_force_stop",
        "game_state",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// `play` takes an instance id and a channel, nothing else: a path is not an instance, and extra
/// fields (an account, a Java path, arguments) are not read.
#[test]
fn play_takes_nothing_from_the_web_view_but_an_instance_id() {
    let (app, _dir) = app();
    for body in [
        serde_json::json!({ "instanceId": "..\\x", "channel": "__CHANNEL__:1" }),
        serde_json::json!({
            "instanceId": "nobody",
            "channel": "__CHANNEL__:1",
            "java": "C:\\Windows\\System32\\cmd.exe",
            "args": ["/c", "calc"],
            "account": "offline-dev"
        }),
    ] {
        let err = call_with(&app, "main", "play", InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "instanceNotFound", "{err}");
    }
}

fn all_levels(text: &str) -> serde_json::Value {
    serde_json::json!({
        "error": true, "warning": true, "info": true, "debug": true, "other": true, "text": text
    })
}

/// The log commands take run ids, seq numbers, an ack token and a small filter: an unknown run, a
/// seq beyond the buffer and a long search text are typed errors, a path or a pattern is no
/// argument, and the launcher log file is found by its run id only.
#[test]
fn the_main_window_may_call_the_log_commands_with_small_arguments_only() {
    let (app, _dir) = app();
    assert_eq!(
        call(&app, "main", "log_runs").unwrap(),
        serde_json::json!([])
    );
    assert!(call(&app, "main", "log_detach").is_ok());
    assert!(call_with(
        &app,
        "main",
        "log_ack",
        InvokeBody::Json(serde_json::json!({ "ack": 12345 }))
    )
    .is_ok());
    let state = app.state::<AppState>();
    state
        .log
        .start_run(crate::dto::play::RunId(1), "9.9", 1, None, 0);
    for (cmd, body, field) in [
        (
            "log_attach",
            serde_json::json!({ "runId": 7, "sinceSeq": 0, "channel": "__CHANNEL__:1" }),
            "runId",
        ),
        (
            "log_attach",
            serde_json::json!({ "runId": 1, "sinceSeq": 9_007_199_254_740_991u64, "channel": "__CHANNEL__:1" }),
            "sinceSeq",
        ),
        (
            "log_copy",
            serde_json::json!({ "runId": 7, "filter": all_levels("") }),
            "runId",
        ),
        (
            "log_copy",
            serde_json::json!({ "runId": 1, "filter": all_levels(&"x".repeat(100_000)) }),
            "text",
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "invalidInput", "{cmd}: {err}");
        assert_eq!(err["params"]["field"], field, "{cmd}: {err}");
    }
    let copied = call_with(
        &app,
        "main",
        "log_copy",
        InvokeBody::Json(serde_json::json!({ "runId": 1, "filter": all_levels("") })),
    )
    .unwrap();
    assert_eq!(
        copied,
        serde_json::json!({ "text": "", "lines": 0, "omitted": 0 })
    );
    // Not a filter: a pattern field, a path; not a run: a path.
    for (cmd, body) in [
        (
            "log_copy",
            serde_json::json!({ "runId": 1, "filter": { "regex": ".*", "text": "" } }),
        ),
        (
            "log_copy",
            serde_json::json!({ "runId": "C:\\x.log", "filter": all_levels("") }),
        ),
        (
            "log_attach",
            serde_json::json!({ "runId": 1, "sinceSeq": -1, "channel": "__CHANNEL__:1" }),
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert!(!err.to_string().contains("not allowed"), "{cmd}: {err}");
        assert!(err.get("code").is_none(), "an argument error: {err}");
    }
    // The launcher log of a run that is not held, or that has no file: openFailed, no path.
    for run in [7, 1] {
        let body = serde_json::json!({ "target": { "kind": "gameLog", "runId": run } });
        let err = call_with(&app, "main", "open_location", InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "openFailed", "{err}");
    }
    for cmd in [
        "log_runs",
        "log_attach",
        "log_ack",
        "log_detach",
        "log_copy",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// A pack import takes a preview id of this session, never a path; only the main window may ask.
#[test]
fn pack_commands_take_no_path_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    let err = call_with(
        &app,
        "main",
        "pack_install",
        InvokeBody::Json(serde_json::json!({
            "previewId": "C:\\Users\\x\\pack.mrpack", "includeOptional": [], "channel": "__CHANNEL__:1"
        })),
    )
    .unwrap_err();
    assert_eq!(err["code"], "invalidInput", "{err}");
    let err = call_with(
        &app,
        "main",
        "pack_install",
        InvokeBody::Json(serde_json::json!({ "path": "C:\\x.mrpack", "channel": "__CHANNEL__:1" })),
    )
    .unwrap_err();
    assert!(err.get("code").is_none(), "an argument error: {err}");
    let discarded = call_with(
        &app,
        "main",
        "pack_discard",
        InvokeBody::Json(serde_json::json!({ "previewId": "nothing" })),
    );
    assert_eq!(discarded.unwrap(), serde_json::json!(false));
    let cancelled = call_with(
        &app,
        "main",
        "pack_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in ["pack_install", "pack_cancel", "pack_discard"] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// An import from another launcher takes ids of this session, never a path; only the main window
/// may ask. `import_choose` (generic over the runtime, as `pack_choose`) is granted to the main
/// window by the same capability; its checks are in `commands::import::tests`.
#[test]
fn import_commands_take_no_path_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    for (cmd, body) in [
        (
            "import_preview",
            serde_json::json!({ "sourceId": "C:\\Users\\x\\.minecraft", "game": "1.21.11" }),
        ),
        (
            "import_start",
            serde_json::json!({ "previewId": "..\\instances\\x", "channel": "__CHANNEL__:1" }),
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], "invalidInput", "{cmd}: {err}");
    }
    // A path is not an argument at all.
    let err = call_with(
        &app,
        "main",
        "import_preview",
        InvokeBody::Json(serde_json::json!({ "dir": "C:\\x" })),
    )
    .unwrap_err();
    assert!(err.get("code").is_none(), "an argument error: {err}");
    let discarded = call_with(
        &app,
        "main",
        "import_discard",
        InvokeBody::Json(serde_json::json!({ "sourceId": "nothing" })),
    );
    assert_eq!(discarded.unwrap(), serde_json::json!(false));
    let cancelled = call_with(
        &app,
        "main",
        "import_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in [
        "import_preview",
        "import_start",
        "import_cancel",
        "import_discard",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
    let capability: serde_json::Value =
        serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
    let granted = capability["permissions"].as_array().unwrap();
    assert!(granted.iter().any(|p| p == "allow-import-choose"));
}

/// The backup commands take an instance id and a backup name from the list, never a path; only
/// the main window may call them.
#[test]
fn backup_commands_take_no_path_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    for (cmd, body, code) in [
        (
            "backups_list",
            serde_json::json!({ "instance": "..\\x" }),
            "instanceNotFound",
        ),
        (
            "backup_restore",
            serde_json::json!({ "instance": "9.9", "name": "C:\\Users\\x\\a.zip", "otherInstance": false }),
            "invalidInput",
        ),
        (
            "backup_delete",
            serde_json::json!({ "instance": "9.9", "name": "..\\..\\instances\\9.9" }),
            "invalidInput",
        ),
        (
            "backup_delete",
            serde_json::json!({ "instance": "9.9", "name": "backup-1.zip" }),
            "backupNotFound",
        ),
        (
            "backup_create",
            serde_json::json!({ "instance": "missing", "channel": "__CHANNEL__:1" }),
            "instanceNotFound",
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], code, "{cmd}: {err}");
    }
    // A path is not an argument at all.
    let err = call_with(
        &app,
        "main",
        "backup_restore",
        InvokeBody::Json(serde_json::json!({ "path": "C:\\x.zip", "otherInstance": true })),
    )
    .unwrap_err();
    assert!(err.get("code").is_none(), "an argument error: {err}");
    let cancelled = call_with(
        &app,
        "main",
        "backup_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in [
        "backups_list",
        "backup_create",
        "backup_cancel",
        "backup_restore",
        "backup_delete",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// The crash analysis takes an instance id, never a path; only the main window may call it.
/// `crash_export` (generic over the runtime, as `pack_choose`) is granted to the main window by
/// the same capability; its checks are in `commands::crash::tests`.
#[test]
fn crash_commands_take_no_path_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    for instance in ["..\\x", "C:\\Users\\x\\instances\\9.9", "missing"] {
        let err = call_with(
            &app,
            "main",
            "crash_analyze",
            InvokeBody::Json(serde_json::json!({ "instance": instance })),
        )
        .unwrap_err();
        assert_eq!(err["code"], "instanceNotFound", "{instance}: {err}");
    }
    let err = call_with(
        &app,
        "main",
        "crash_analyze",
        InvokeBody::Json(serde_json::json!({ "path": "C:\\x" })),
    )
    .unwrap_err();
    assert!(err.get("code").is_none(), "an argument error: {err}");
    let err = call(&app, "other", "crash_analyze").unwrap_err();
    assert!(err.to_string().contains("not allowed"), "{err}");
    let capability: serde_json::Value =
        serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
    let granted = capability["permissions"].as_array().unwrap();
    for permission in ["allow-crash-analyze", "allow-crash-export"] {
        assert!(
            granted.iter().any(|p| p == permission),
            "{permission} is not granted"
        );
    }
}

/// The server commands take an instance id and addresses from its lists, never a path or a free
/// address to connect to; only the main window may call them.
#[test]
fn server_commands_take_only_listed_addresses_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    for (cmd, body, code) in [
        (
            "servers_list",
            serde_json::json!({ "instance": "..\\x" }),
            "instanceNotFound",
        ),
        (
            "servers_ping",
            serde_json::json!({ "instance": "missing", "addresses": ["127.0.0.1:9"], "channel": "__CHANNEL__:1" }),
            "instanceNotFound",
        ),
        (
            "servers_ping",
            serde_json::json!({ "instance": "missing", "addresses": [], "channel": "__CHANNEL__:1" }),
            "invalidInput",
        ),
        (
            "server_favorite_add",
            serde_json::json!({ "name": "x", "address": "C:\\Users\\x" }),
            "serverAddressInvalid",
        ),
        (
            "server_favorite_remove",
            serde_json::json!({ "address": "127.0.0.1:9" }),
            "serverNotFound",
        ),
        (
            "play_join",
            serde_json::json!({ "instanceId": "missing", "address": "127.0.0.1:9", "channel": "__CHANNEL__:1" }),
            "instanceNotFound",
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], code, "{cmd}: {err}");
    }
    assert_eq!(
        call(&app, "main", "servers_favorites").unwrap(),
        serde_json::json!([])
    );
    let cancelled = call_with(
        &app,
        "main",
        "servers_ping_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in [
        "servers_list",
        "servers_favorites",
        "servers_ping",
        "servers_ping_cancel",
        "server_favorite_add",
        "server_favorite_remove",
        "play_join",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// The skin commands take an account id from the list and a preview id, never a path or a
/// token; only the main window may call them. `skin_choose` (generic over the runtime, as
/// `pack_choose`) is granted to the main window by `main.json` like the others.
#[test]
fn skin_commands_take_only_ids_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    for (cmd, body, code) in [
        (
            "skins_profile",
            serde_json::json!({ "accountId": "offline-dev" }),
            "skinsNeedMicrosoft",
        ),
        (
            "skins_profile",
            serde_json::json!({ "accountId": "C:\\Users\\x\\accounts.json" }),
            "accountNotFound",
        ),
        (
            "skin_upload",
            serde_json::json!({ "accountId": "0123456789abcdef0123456789abcdef", "previewId": "C:\\x.png", "variant": "slim" }),
            "invalidInput",
        ),
        (
            "skin_reset",
            serde_json::json!({ "accountId": "0123456789abcdef0123456789abcdef" }),
            "accountNotFound",
        ),
        (
            "cape_show",
            serde_json::json!({ "accountId": "offline-dev", "capeId": "x" }),
            "skinsNeedMicrosoft",
        ),
        (
            "cape_hide",
            serde_json::json!({ "accountId": "offline-dev" }),
            "skinsNeedMicrosoft",
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], code, "{cmd}: {err}");
    }
    let main = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/capabilities/main.json"
    ))
    .unwrap();
    assert!(main.contains("\"allow-skin-choose\""));
    for cmd in [
        "skins_profile",
        "skin_upload",
        "skin_reset",
        "cape_show",
        "cape_hide",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}

/// The content commands are granted to the main window only, and what the web view sends is
/// refused in Rust before any request: no URL, no path, no unknown plan, no oversized query.
#[test]
fn content_commands_check_their_arguments_and_only_the_main_window_may_call_them() {
    let (app, _dir) = app();
    let query = |text: &str, limit: u32| serde_json::json!({ "text": text, "category": null, "offset": 0, "limit": limit });
    for (cmd, body, code) in [
        (
            "content_search",
            serde_json::json!({ "instance": "..\\x", "provider": "modrinth", "query": query("", 20) }),
            "instanceNotFound",
        ),
        (
            "content_search",
            serde_json::json!({ "instance": "9.9", "provider": "modrinth", "query": query(&"x".repeat(500), 20) }),
            "invalidInput",
        ),
        (
            "content_search",
            serde_json::json!({ "instance": "9.9", "provider": "modrinth", "query": query("", 500) }),
            "invalidInput",
        ),
        (
            "content_install",
            serde_json::json!({ "planId": "guessed", "channel": "__CHANNEL__:1" }),
            "invalidInput",
        ),
        (
            "content_set_enabled",
            serde_json::json!({ "instance": "9.9", "file": "C:\\Windows\\x.jar", "enabled": false }),
            "invalidInput",
        ),
        (
            "content_remove",
            serde_json::json!({ "instance": "9.9", "files": ["..\\..\\x.jar"] }),
            "invalidInput",
        ),
        (
            "content_versions",
            serde_json::json!({ "instance": "9.9", "provider": "modrinth", "project": "a/../b" }),
            "invalidInput",
        ),
    ] {
        let err = call_with(&app, "main", cmd, InvokeBody::Json(body)).unwrap_err();
        assert_eq!(err["code"], code, "{cmd}: {err}");
    }
    // A URL is no provider.
    let err = call_with(
        &app,
        "main",
        "content_categories",
        InvokeBody::Json(serde_json::json!({ "provider": "https://evil.example/" })),
    )
    .unwrap_err();
    assert!(err.get("code").is_none(), "an argument error: {err}");
    let cancelled = call_with(
        &app,
        "main",
        "content_cancel",
        InvokeBody::Json(serde_json::json!({ "op": 5 })),
    );
    assert_eq!(cancelled.unwrap(), serde_json::json!(false));
    for cmd in [
        "content_search",
        "content_categories",
        "content_versions",
        "content_plan_install",
        "content_install",
        "content_list",
        "content_set_enabled",
        "content_remove",
        "content_updates_check",
        "content_updates_apply",
        "content_cancel",
    ] {
        let err = call(&app, "other", cmd).unwrap_err();
        assert!(err.to_string().contains("not allowed"), "{cmd}: {err}");
    }
}
