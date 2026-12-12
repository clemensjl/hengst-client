use crate::accounts::{Accounts, Operations};
use crate::content::ContentService;
use crate::events::EventHub;
use crate::gpu::GpuService;
use crate::log::LiveLog;
use crate::play::Game;
use crate::settings::{load_settings, SettingsHandle};
use hengst_core::auth::unix_now;
use hengst_core::content::curseforge::curseforge_key;
use hengst_core::content::ContentEndpoints;
use hengst_core::launch::Endpoints;
use hengst_core::manifest::{load_cached, VersionManifest};
use hengst_core::paths::Paths;
use hengst_core::perf::gpu::MemoryStore;
use hengst_core::perf::profiles::Catalog;
use hengst_core::Result;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Moves a folder to the Recycle Bin. The app's one way to remove an instance: it never deletes
/// permanently. Tests replace it.
pub type Trasher = Arc<dyn Fn(&Path) -> Result<()> + Send + Sync>;

pub struct AppState {
    pub paths: Paths,
    pub endpoints: Endpoints,
    pub events: EventHub,
    pub versions: VersionsCache,
    pub settings: SettingsHandle,
    pub accounts: Arc<Accounts>,
    pub operations: Operations,
    /// The one lock of `instances_list` (with its adoption of CLI folders), `instance_create` and
    /// `instance_delete`: a list never adopts a folder that a create has made but not yet filled.
    /// A `.mrpack` import holds it (owned, from its task) for the whole import, so no list shows
    /// and no command touches the half-made instance.
    pub instance_lock: Arc<tokio::sync::Mutex<()>>,
    /// The `.mrpack` file dialog: one at a time.
    pub pack_dialog: JavaDialog,
    /// The save dialog of a crash report: one at a time.
    pub crash_dialog: JavaDialog,
    /// The folder dialog of an import from another launcher: one at a time.
    pub import_dialog: JavaDialog,
    /// The folders and previews of imports from other launchers (`commands/import.rs`).
    pub imports: Arc<crate::commands::import::ImportStore>,
    /// The ping rounds of the server lists and their app-wide limit (`commands/servers.rs`).
    pub pings: Arc<crate::commands::servers::PingService>,
    /// Skins and capes: the profile service, the texture host, the picked skin files and their
    /// file dialog (`commands/skins.rs`). Tests and the `e2e` build point it at mocks.
    pub skins: Arc<crate::commands::skins::SkinService>,
    /// The instance the app is preparing or running. A game of an earlier session of the app is not
    /// in here; its run lock (`hengst_core::runlock`) covers it in `play` and `instance_delete`. A
    /// game the CLI started is invisible to the app and not covered. Only `game` changes it, together with its state; a start sets it
    /// while holding `instance_lock`: `instance_delete` reads it under that lock, so a start that
    /// set it outside the lock could be overtaken by a delete between its check and its start.
    pub active_instance: Arc<Mutex<Option<String>>>,
    /// The one game: its state, the running process and the line hand-off.
    pub game: Arc<Game>,
    /// The output of the current and the previous run (`log.rs`); the game feeds it.
    pub log: Arc<LiveLog>,
    pub trasher: Trasher,
    /// The Java file dialog: one at a time.
    pub java_dialog: JavaDialog,
    /// Mods: the platform clients (with the CurseForge key, which never leaves them) and the
    /// content operations (`content.rs`).
    pub content: Arc<ContentService>,
    /// "High-performance graphics for Java". In memory until a real run of the app swaps in the
    /// registry (`startup::run`); tests replace it with their own store.
    pub gpu: Arc<GpuService>,
    /// The profile catalogue (`Catalog::shipped`, an `e2e` build may load its own); `None` if
    /// the data could not be read, which the profile commands report.
    pub catalog: Option<Arc<Catalog>>,
    /// Where the Hengst mod comes from: the core's built-in manifest (tests and the `e2e` build
    /// may set their own, `companion.rs`).
    pub companion: crate::companion::CompanionSource,
    /// Runs the app's measurements (`bench.rs`); tests replace the runner.
    pub bench: crate::bench::BenchService,
}

/// The log line for a settings file that cannot be read; folders are cut (`strip_paths`).
fn blocked_message(reason: &str) -> String {
    format!(
        "settings: {}; the defaults are used and nothing is saved until the file can be read",
        crate::error::strip_paths(reason)
    )
}

/// Allows one file dialog of a kind at a time: a second "Choose Java" (or "Import modpack") while
/// one is open is `busy`.
#[derive(Default)]
pub struct JavaDialog(Arc<AtomicBool>);

/// Held while the dialog and the check run; dropping it allows the next one.
pub struct JavaDialogClaim(Arc<AtomicBool>);

impl JavaDialog {
    pub fn try_claim(&self) -> Option<JavaDialogClaim> {
        (!self.0.swap(true, Ordering::SeqCst)).then(|| JavaDialogClaim(self.0.clone()))
    }
}

impl Drop for JavaDialogClaim {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl AppState {
    /// Without a secret store and without sign-in: for tests and tools that do not use accounts.
    pub fn new(paths: Paths, endpoints: Endpoints) -> AppState {
        let accounts = Accounts::without_secret_store(
            &paths,
            "no secret store configured".to_string(),
            None,
            Arc::new(|_| Err(())),
        );
        AppState::with_accounts(paths, endpoints, accounts)
    }

    pub fn with_accounts(paths: Paths, endpoints: Endpoints, accounts: Accounts) -> AppState {
        let loaded = load_settings(&paths, unix_now());
        if let Some(reason) = &loaded.blocked {
            eprintln!("{}", blocked_message(reason));
        }
        let events = EventHub::default();
        let active_instance: Arc<Mutex<Option<String>>> = Arc::default();
        let game = Arc::new(Game::new(events.clone(), active_instance.clone()));
        AppState {
            settings: SettingsHandle::from_loaded(paths.clone(), loaded),
            endpoints,
            log: game.log().clone(),
            game,
            events,
            versions: VersionsCache::default(),
            accounts: Arc::new(accounts),
            operations: Operations::default(),
            instance_lock: Arc::new(tokio::sync::Mutex::new(())),
            pack_dialog: JavaDialog::default(),
            crash_dialog: JavaDialog::default(),
            import_dialog: JavaDialog::default(),
            imports: Arc::default(),
            pings: Arc::default(),
            skins: Arc::default(),
            active_instance,
            trasher: Arc::new(crate::recycle::move_to_recycle_bin),
            java_dialog: JavaDialog::default(),
            content: Arc::new(ContentService::new(
                ContentEndpoints::default(),
                curseforge_key(),
            )),
            gpu: Arc::new(GpuService::new(Arc::new(MemoryStore::new()), &paths)),
            catalog: Catalog::shipped().ok().map(|c| Arc::new(c.clone())),
            companion: crate::companion::CompanionSource::default(),
            bench: crate::bench::BenchService::default(),
            paths,
        }
    }
}

#[derive(Default)]
struct Inner {
    memory: Mutex<Option<VersionManifest>>,
    refresh_started: AtomicBool,
}

/// The version list in memory, backed by the saved copy. Clones share the same data, so a
/// background refresh can update what the commands read.
#[derive(Clone, Default)]
pub struct VersionsCache {
    inner: Arc<Inner>,
}

impl VersionsCache {
    /// The list from memory, otherwise the saved copy (which then stays in memory).
    pub async fn get(&self, paths: &Paths) -> Result<Option<VersionManifest>> {
        let held = self
            .inner
            .memory
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if held.is_some() {
            return Ok(held);
        }
        // Read outside the lock; a list stored meanwhile by `put` wins over the saved copy.
        let loaded = load_cached(paths).await?;
        let mut memory = self.inner.memory.lock().unwrap_or_else(|p| p.into_inner());
        if memory.is_none() {
            *memory = loaded;
        }
        Ok(memory.clone())
    }

    pub fn put(&self, m: VersionManifest) {
        *self.inner.memory.lock().unwrap_or_else(|p| p.into_inner()) = Some(m);
    }

    /// `true` exactly once per app run.
    pub fn claim_refresh(&self) -> bool {
        !self.inner.refresh_started.swap(true, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocked_settings_message_names_no_folder() {
        let message = blocked_message(
            r"could not read C:\Users\Mira_K\AppData\Roaming\HengstClient\settings.json: Access is denied. (os error 5)",
        );
        assert!(!message.contains("Mira_K"), "{message}");
        assert!(message.contains("settings.json"), "{message}");
        assert!(message.contains("os error 5"), "{message}");
    }
}
