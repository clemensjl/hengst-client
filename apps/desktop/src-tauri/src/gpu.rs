//! "High-performance graphics for Java" in the app (`Settings::gpu_high_performance`): the core's
//! rules (`hengst_core::perf::gpu`) behind one lock.
//!
//! - The store is injected. `AppState` starts with an in-memory store; only a real run of the app
//!   swaps in the per-user registry key (`startup::gpu_store`, the one desktop file that names it,
//!   compiled into no test build), and an `e2e` build a file in its data folder. So no test, and no
//!   e2e run, can read or write the real key.
//! - A start writes only for the Java it is about to run, and only if the switch is on at that
//!   moment: the setting is read again under the lock. Turning the switch off saves it under the
//!   same lock first, then removes every value Hengst wrote, so no start writes after the removal.
//! - A value Hengst did not write is never changed (the core refuses it).

use crate::dto::error::ErrorDto;
use crate::dto::settings::GpuStatusDto;
use crate::error::error_dto;
use hengst_core::paths::Paths;
use hengst_core::perf::gpu::{self, GpuState, GpuStore, Reverted};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A store of graphics preferences shared across threads.
pub type GpuBackend = Arc<dyn GpuStore + Send + Sync>;

/// The most runtime folders looked at for `status`.
const MAX_RUNTIMES: usize = 32;

pub struct GpuService {
    store: GpuBackend,
    book: PathBuf,
    lock: Mutex<()>,
}

impl GpuService {
    /// `store` behind the book of `paths` (`<root>/gpu-preferences.json`).
    pub fn new(store: GpuBackend, paths: &Paths) -> GpuService {
        GpuService {
            store,
            book: gpu::book_path(paths),
            lock: Mutex::new(()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Before a start of `exe`: if `enabled()` (the current setting, asked under the lock) says
    /// so, makes sure "high performance" is set for it. `None` when the switch is off. Blocking.
    pub fn before_start(
        &self,
        exe: &Path,
        enabled: impl FnOnce() -> bool,
    ) -> hengst_core::Result<Option<GpuState>> {
        let _held = self.lock();
        if !enabled() {
            return Ok(None);
        }
        gpu::ensure_high_performance(&*self.store, &self.book, exe).map(Some)
    }

    /// Turns the switch off: `save` stores it as off (under the lock, so no start writes after
    /// it), then every value Hengst wrote and nobody changed is removed. An error of `save`
    /// changes nothing; an error of the removal comes after the switch is off, and turning it
    /// off again retries. Blocking.
    pub fn turn_off<T>(
        &self,
        save: impl FnOnce() -> Result<T, ErrorDto>,
    ) -> Result<(T, Reverted), ErrorDto> {
        let _held = self.lock();
        let saved = save()?;
        let reverted = gpu::revert_all(&*self.store, &self.book).map_err(|e| error_dto(&e))?;
        Ok((saved, reverted))
    }

    /// How the Java files a start may run stand: the managed runtimes in `<root>/java` and
    /// `java_override`. Nothing is written. Blocking.
    pub fn status(
        &self,
        paths: &Paths,
        java_override: Option<&Path>,
        enabled: bool,
    ) -> Result<GpuStatusDto, ErrorDto> {
        let _held = self.lock();
        let mut dto = GpuStatusDto {
            enabled,
            ours: 0,
            foreign: 0,
        };
        for exe in known_javas(paths, java_override) {
            match gpu::status(&*self.store, &self.book, &exe) {
                Ok(GpuState::Ours | GpuState::Set) => dto.ours += 1,
                Ok(GpuState::Foreign) => dto.foreign += 1,
                Ok(GpuState::Unset) => {}
                // Not a path a preference can be kept for (relative): nothing to report.
                Err(hengst_core::Error::GpuPreference(_)) if !exe.is_absolute() => {}
                Err(e) => return Err(error_dto(&e)),
            }
        }
        Ok(dto)
    }
}

/// `java.exe` and `javaw.exe` of every managed runtime that has them, then `java_override`.
fn known_javas(paths: &Paths, java_override: Option<&Path>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(paths.root().join("java")) {
        for entry in entries.flatten().take(MAX_RUNTIMES) {
            for name in ["java.exe", "javaw.exe"] {
                let exe = entry.path().join("bin").join(name);
                // A plain file only, no link.
                if std::fs::symlink_metadata(&exe).is_ok_and(|m| m.is_file()) {
                    found.push(exe);
                }
            }
        }
    }
    if let Some(java) = java_override {
        if !found.iter().any(|f| f == java) {
            found.push(java.to_path_buf());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use hengst_core::perf::gpu::MemoryStore;

    const OTHER: &str = "GpuPreference=1;";

    fn java_in(paths: &Paths, component: &str, name: &str) -> PathBuf {
        let bin = paths.java_runtime(component).join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(name);
        std::fs::write(&exe, b"").unwrap();
        exe
    }

    fn service(dir: &Path) -> (Paths, Arc<MemoryStore>, GpuService) {
        let paths = Paths::new(dir);
        let store = Arc::new(MemoryStore::new());
        let svc = GpuService::new(store.clone(), &paths);
        (paths, store, svc)
    }

    fn key(p: &Path) -> String {
        p.to_str().unwrap().to_string()
    }

    #[test]
    fn a_start_writes_only_with_the_switch_on() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, store, svc) = service(dir.path());
        let java = java_in(&paths, "java-runtime-delta", "java.exe");
        assert_eq!(svc.before_start(&java, || false).unwrap(), None);
        assert!(store.values().is_empty());
        assert_eq!(
            svc.before_start(&java, || true).unwrap(),
            Some(GpuState::Set)
        );
        assert_eq!(
            store.values().get(&key(&java)).map(String::as_str),
            Some(gpu::HIGH_PERFORMANCE)
        );
        // A value Hengst did not write stays as it is.
        let other = java_in(&paths, "jre-legacy", "java.exe");
        store.set(&key(&other), OTHER).unwrap();
        assert_eq!(
            svc.before_start(&other, || true).unwrap(),
            Some(GpuState::Foreign)
        );
        assert_eq!(
            store.values().get(&key(&other)).map(String::as_str),
            Some(OTHER)
        );
    }

    #[test]
    fn turning_off_saves_first_then_removes_only_our_values() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, store, svc) = service(dir.path());
        let ours = java_in(&paths, "java-runtime-delta", "java.exe");
        let foreign = java_in(&paths, "jre-legacy", "java.exe");
        store.set(&key(&foreign), OTHER).unwrap();
        svc.before_start(&ours, || true).unwrap();
        let ((), reverted) = svc
            .turn_off(|| {
                // Saved before anything is removed.
                assert!(store.values().contains_key(&key(&ours)));
                Ok(())
            })
            .unwrap();
        assert_eq!(reverted.removed, [key(&ours)]);
        assert_eq!(
            store.values(),
            std::collections::BTreeMap::from([(key(&foreign), OTHER.to_string())])
        );
        // A failed save removes nothing.
        svc.before_start(&ours, || true).unwrap();
        let refused = svc.turn_off::<()>(|| Err(crate::accounts::internal("save failed")));
        assert!(refused.is_err());
        assert!(store.values().contains_key(&key(&ours)));
    }

    #[test]
    fn status_counts_the_known_javas() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, store, svc) = service(dir.path());
        let delta = java_in(&paths, "java-runtime-delta", "java.exe");
        let legacy = java_in(&paths, "jre-legacy", "javaw.exe");
        let custom = dir.path().join("jdk").join("bin").join("java.exe");
        std::fs::create_dir_all(custom.parent().unwrap()).unwrap();
        std::fs::write(&custom, b"").unwrap();
        // A folder without Java and a stray file in the runtime folder are not Java files.
        std::fs::create_dir_all(paths.java_runtime("empty")).unwrap();
        std::fs::write(paths.root().join("java").join("note.txt"), b"").unwrap();
        let st = svc.status(&paths, Some(&custom), true).unwrap();
        assert_eq!((st.enabled, st.ours, st.foreign), (true, 0, 0));
        svc.before_start(&delta, || true).unwrap();
        store.set(&key(&legacy), OTHER).unwrap();
        store.set(&key(&custom), OTHER).unwrap();
        let st = svc.status(&paths, Some(&custom), false).unwrap();
        assert_eq!((st.enabled, st.ours, st.foreign), (false, 1, 2));
        let mut found = known_javas(&paths, Some(&custom));
        found.sort();
        let mut expected = vec![delta, legacy, custom];
        expected.sort();
        assert_eq!(found, expected);
    }
}
