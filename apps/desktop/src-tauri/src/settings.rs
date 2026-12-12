//! `<data root>/settings.json`: the desktop app's own settings file (the CLI does not read it).

use hengst_core::paths::{unique_temp, Paths};
use hengst_core::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ts_rs::TS;

pub const SETTINGS_FORMAT: u32 = 1;

/// The language of the pages Rust shows itself (the browser sign-in), as the web view resolved it.
/// Only German and English exist there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    De,
    En,
}

/// The chosen UI language: the code of a translation file of the web view (`de`, `en`, `pt-BR`).
/// Only its form is checked (`[a-z]{2,3}`, optionally `-[A-Z]{2}`, at most 8 characters); Rust does
/// not know which files exist, so an unknown code is kept and the web view falls back to the system
/// language while it has no file for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct LanguageCode(String);

impl LanguageCode {
    pub fn new(code: &str) -> Option<LanguageCode> {
        let (lang, region) = match code.split_once('-') {
            Some((lang, region)) => (lang, Some(region)),
            None => (code, None),
        };
        let valid = code.len() <= 8
            && (2..=3).contains(&lang.len())
            && lang.bytes().all(|b| b.is_ascii_lowercase())
            && region.is_none_or(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase()));
        valid.then(|| LanguageCode(code.to_string()))
    }

    /// The language part without the region: `de` for `de-AT`.
    pub fn base(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for LanguageCode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let code = String::deserialize(d)?;
        LanguageCode::new(&code).ok_or_else(|| serde::de::Error::custom("invalid language code"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// The garbage collector flags of a start (`hengst_core::perf::jvm::GcMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum GcSetting {
    /// G1 as the official launcher tunes it, until measurements say otherwise.
    #[default]
    Auto,
    G1,
    /// ZGC; needs a managed Java 21 or newer, else G1 with a notice.
    Zgc,
    /// No flags: the JVM's own choice.
    None,
}

impl From<GcSetting> for hengst_core::perf::jvm::GcMode {
    fn from(s: GcSetting) -> Self {
        use hengst_core::perf::jvm::GcMode;
        match s {
            GcSetting::Auto => GcMode::Auto,
            GcSetting::G1 => GcMode::G1,
            GcSetting::Zgc => GcMode::Zgc,
            GcSetting::None => GcMode::None,
        }
    }
}

/// The priority class of the game process (`hengst_core::perf::jvm::Priority`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PrioritySetting {
    #[default]
    Normal,
    AboveNormal,
}

impl From<PrioritySetting> for hengst_core::perf::jvm::Priority {
    fn from(s: PrioritySetting) -> Self {
        use hengst_core::perf::jvm::Priority;
        match s {
            PrioritySetting::Normal => Priority::Normal,
            PrioritySetting::AboveNormal => Priority::AboveNormal,
        }
    }
}

/// What happened to the settings file at start, reported to the web view once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SettingsNotice {
    /// The file was damaged or from a newer version, was moved aside and defaults are in use.
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub format: u32,
    /// `None` is "System". A value of the wrong form makes the file damaged (as any other value
    /// that does not parse): Hengst never writes one.
    pub language: Option<LanguageCode>,
    pub theme: Theme,
    pub memory_mb: u32,
    /// `-Xmx` from the installed memory and the enabled mods of the instance; `memory_mb` is
    /// used only when this is off. An instance's own value wins either way.
    pub memory_auto: bool,
    pub gc: GcSetting,
    pub priority: PrioritySetting,
    /// "High-performance graphics for Java": opt-in. Written only for the Java a start is about
    /// to run (`gpu.rs`); turning it off removes what Hengst wrote.
    pub gpu_high_performance: bool,
    pub java_override: Option<PathBuf>,
    pub minimize_on_launch: bool,
    pub selected_instance: Option<String>,
    pub dev_account: bool,
    /// Keys this version does not know (written by a newer or a later version of the app). They
    /// are kept when the file is saved.
    #[serde(flatten)]
    pub unknown: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            format: SETTINGS_FORMAT,
            language: None,
            theme: Theme::System,
            memory_mb: 2048,
            memory_auto: true,
            gc: GcSetting::Auto,
            priority: PrioritySetting::Normal,
            gpu_high_performance: false,
            java_override: None,
            minimize_on_launch: true,
            selected_instance: None,
            dev_account: false,
            unknown: serde_json::Map::new(),
        }
    }
}

fn file(paths: &Paths) -> PathBuf {
    paths.root().join("settings.json")
}

/// The result of reading the settings file at start.
#[derive(Debug)]
pub struct Loaded {
    pub settings: Settings,
    pub notice: Option<SettingsNotice>,
    /// `Some(reason)`: the file must not be written (it could not be read, or a damaged file could
    /// not be moved aside), so the defaults in `settings` are in memory only.
    pub blocked: Option<String>,
}

/// Missing file: defaults. A file that was read and does not parse, or is of a newer `format`, is
/// damaged: it is moved to `settings.json.broken-<now>` (never overwritten, never deleted),
/// defaults are used and the notice says so. A read error other than "not found" (a sharing
/// violation, missing permission) says nothing about the content: the file stays untouched, no
/// notice is given, and `blocked` forbids saving over it. If moving a damaged file aside fails,
/// it is blocked too.
pub fn load_settings(paths: &Paths, now: u64) -> Loaded {
    let path = file(paths);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded {
                settings: Settings::default(),
                notice: None,
                blocked: None,
            };
        }
        Err(e) => {
            return Loaded {
                settings: Settings::default(),
                notice: None,
                blocked: Some(format!("could not read {}: {e}", path.display())),
            };
        }
    };
    if let Some(mut s) = serde_json::from_slice::<Settings>(&bytes)
        .ok()
        .filter(|s| s.format <= SETTINGS_FORMAT)
    {
        // A file from before `memoryAuto`: a memory value other than the old default was chosen
        // on purpose and stays in force; otherwise the choice becomes automatic.
        let has_auto = serde_json::from_slice::<serde_json::Value>(&bytes)
            .is_ok_and(|v| v.get("memoryAuto").is_some());
        if !has_auto {
            s.memory_auto = s.memory_mb == 2048;
        }
        return Loaded {
            settings: s,
            notice: None,
            blocked: None,
        };
    }
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".broken-{now}"));
    let blocked = std::fs::rename(&path, &aside)
        .err()
        .map(|e| format!("could not move the damaged settings file aside, it stays as it is: {e}"));
    Loaded {
        settings: Settings::default(),
        notice: Some(SettingsNotice::Reset),
        blocked,
    }
}

/// Temp file next to the target, flushed to disk, then renamed over it.
pub fn save_settings(paths: &Paths, s: &Settings) -> Result<()> {
    use std::io::Write;
    let target = file(paths);
    std::fs::create_dir_all(paths.root())?;
    let tmp = unique_temp(&target);
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = hengst_core::paths::replace_file(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

struct Inner {
    paths: Paths,
    settings: Settings,
    /// See `Loaded::blocked`. While set, `update` reads the file again first.
    blocked: Option<String>,
    /// The "damaged and reset" notice, from the start or from an update that found the file
    /// damaged when it read it again. `take_notice` hands it out once.
    notice: Option<SettingsNotice>,
}

/// The settings in memory. Every writer goes through `update`; there is no second way to write.
///
/// Two locks: `state` guards the values and is only ever held for a copy or a commit, never across
/// file I/O, so `get` (the window's theme handler runs on the event loop) cannot be held up by a
/// save; `save` serializes whole updates (copy, change, save, commit).
#[derive(Clone)]
pub struct SettingsHandle {
    state: Arc<Mutex<Inner>>,
    save: Arc<Mutex<()>>,
}

impl SettingsHandle {
    pub fn new(paths: Paths, settings: Settings) -> SettingsHandle {
        SettingsHandle::from_loaded(
            paths,
            Loaded {
                settings,
                notice: None,
                blocked: None,
            },
        )
    }

    pub fn from_loaded(paths: Paths, loaded: Loaded) -> SettingsHandle {
        SettingsHandle {
            state: Arc::new(Mutex::new(Inner {
                paths,
                settings: loaded.settings,
                blocked: loaded.blocked,
                notice: loaded.notice,
            })),
            save: Arc::new(Mutex::new(())),
        }
    }

    pub fn get(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// The pending "damaged and reset" notice, once.
    pub fn take_notice(&self) -> Option<SettingsNotice> {
        self.lock().notice.take()
    }

    /// Changes a copy, saves it and only then takes it over. An error from `f` or from saving
    /// changes neither the file nor the settings in memory. Blocking (file I/O under the save
    /// lock): call it from a blocking thread, never across an await.
    ///
    /// If the start could not read the file, the defaults in memory are not saved over it: the
    /// file is read again here, and only a successful read (or a missing file) unblocks and
    /// replaces the defaults; otherwise this fails and the file stays as it is. A file found
    /// damaged on that read is moved aside and its notice is kept for `take_notice`.
    pub fn update(&self, f: impl FnOnce(&mut Settings) -> Result<()>) -> Result<Settings> {
        let _saving = self.save.lock().unwrap_or_else(|p| p.into_inner());
        let (paths, blocked, mut copy) = {
            let guard = self.lock();
            (
                guard.paths.clone(),
                guard.blocked.clone(),
                guard.settings.clone(),
            )
        };
        if let Some(reason) = blocked {
            let again = load_settings(&paths, hengst_core::auth::unix_now());
            if again.blocked.is_some() {
                return Err(hengst_core::Error::Io(std::io::Error::other(reason)));
            }
            copy = again.settings.clone();
            let mut guard = self.lock();
            guard.settings = again.settings;
            guard.blocked = None;
            if again.notice.is_some() {
                guard.notice = again.notice;
            }
        }
        f(&mut copy)?;
        save_settings(&paths, &copy)?;
        self.lock().settings = copy.clone();
        Ok(copy)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// The native window theme for a setting: `System` is "follow the system" (`None`).
pub fn window_theme(setting: Theme) -> Option<tauri::Theme> {
    match setting {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hengst_core::paths::Paths;

    #[test]
    fn missing_settings_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let Loaded {
            settings: s,
            notice,
            ..
        } = load_settings(&Paths::new(dir.path()), 1700);
        assert_eq!(s, Settings::default());
        assert_eq!(s.memory_mb, 2048);
        assert_eq!(s.theme, Theme::System);
        assert!(s.minimize_on_launch);
        assert_eq!(s.language, None);
        assert_eq!(notice, None);
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let s = Settings {
            language: LanguageCode::new("de"),
            theme: Theme::Dark,
            memory_mb: 4096,
            java_override: Some(r"C:\java\bin\java.exe".into()),
            minimize_on_launch: false,
            selected_instance: Some("1.20.1".into()),
            dev_account: true,
            ..Settings::default()
        };
        save_settings(&paths, &s).unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(text.contains("\"format\": 1"), "{text}");
        assert!(text.contains("\"memoryMb\""), "{text}");
        assert!(text.contains("\"language\": \"de\""), "{text}");
        assert_eq!(load_settings(&paths, 1).settings, s);
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temp file stays behind");
    }

    #[test]
    fn broken_settings_are_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{").unwrap();
        let Loaded {
            settings: s,
            notice,
            ..
        } = load_settings(&Paths::new(dir.path()), 1700);
        assert_eq!(s, Settings::default());
        assert_eq!(notice, Some(SettingsNotice::Reset));
        let moved = dir.path().join("settings.json.broken-1700");
        assert_eq!(std::fs::read_to_string(moved).unwrap(), "{");
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn too_new_settings_are_moved_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let text = r#"{"format":2,"theme":"sepia"}"#;
        std::fs::write(dir.path().join("settings.json"), text).unwrap();
        let Loaded {
            settings: s,
            notice,
            ..
        } = load_settings(&Paths::new(dir.path()), 1700);
        assert_eq!(s, Settings::default());
        assert_eq!(notice, Some(SettingsNotice::Reset));
        let moved = dir.path().join("settings.json.broken-1700");
        assert_eq!(std::fs::read_to_string(moved).unwrap(), text);
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn a_file_missing_fields_keeps_the_defaults_for_them() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"format":1,"theme":"dark"}"#,
        )
        .unwrap();
        let Loaded {
            settings: s,
            notice,
            ..
        } = load_settings(&Paths::new(dir.path()), 1);
        assert_eq!(notice, None);
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.memory_mb, 2048);
    }

    #[test]
    fn language_codes_are_checked_by_their_form_only() {
        for good in ["de", "en", "fil", "pt-BR", "de-AT", "zzz-ZZ"] {
            let code = LanguageCode::new(good);
            assert_eq!(
                code.as_ref().map(LanguageCode::as_str),
                Some(good),
                "{good}"
            );
        }
        for bad in [
            "",
            "d",
            "deut",
            "DE",
            "De",
            "de-at",
            "de_AT",
            "de-",
            "-AT",
            "de-AT-x",
            "de-ATT",
            "de-A",
            "abc-DEF",
            "../x",
            "de\\..",
            "e n",
            " de",
            "de ",
            "\u{fc}b",
            "d\u{e9}",
            "de\u{200f}",
            "1e",
            "de-1A",
        ] {
            assert_eq!(LanguageCode::new(bad), None, "{bad:?}");
        }
        assert!(serde_json::from_str::<LanguageCode>(r#""fr""#).is_ok());
        assert!(serde_json::from_str::<LanguageCode>(r#""fr/../x""#).is_err());
        assert!(serde_json::from_str::<LanguageCode>("5").is_err());
        assert_eq!(
            serde_json::to_string(&LanguageCode::new("pt-BR").unwrap()).unwrap(),
            r#""pt-BR""#
        );
    }

    #[test]
    fn an_old_file_with_de_or_en_keeps_its_language() {
        let dir = tempfile::tempdir().unwrap();
        for code in ["de", "en"] {
            std::fs::write(
                dir.path().join("settings.json"),
                format!(r#"{{"format":1,"language":"{code}","theme":"dark"}}"#),
            )
            .unwrap();
            let loaded = load_settings(&Paths::new(dir.path()), 1);
            assert_eq!(loaded.notice, None, "{code}");
            assert_eq!(loaded.settings.language, LanguageCode::new(code));
            assert_eq!(loaded.settings.theme, Theme::Dark);
        }
    }

    #[test]
    fn a_well_formed_code_without_a_file_is_kept_through_a_save() {
        // A newer version offered a language this one has no file for: the choice stays, the web
        // view shows the system language meanwhile.
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"format":1,"language":"pt-BR"}"#,
        )
        .unwrap();
        let loaded = load_settings(&paths, 1);
        assert_eq!(loaded.notice, None);
        assert_eq!(loaded.settings.language, LanguageCode::new("pt-BR"));
        let handle = SettingsHandle::from_loaded(paths.clone(), loaded);
        handle
            .update(|s| {
                s.theme = Theme::Dark;
                Ok(())
            })
            .unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(text.contains(r#""language": "pt-BR""#), "{text}");
    }

    #[test]
    fn a_malformed_language_is_a_damaged_file() {
        let dir = tempfile::tempdir().unwrap();
        for (i, text) in [
            r#"{"format":1,"language":"../../x","memoryMb":4096}"#,
            r#"{"format":1,"language":"DE"}"#,
            r#"{"format":1,"language":5}"#,
        ]
        .into_iter()
        .enumerate()
        {
            std::fs::write(dir.path().join("settings.json"), text).unwrap();
            let now = 1700 + i as u64;
            let loaded = load_settings(&Paths::new(dir.path()), now);
            assert_eq!(loaded.notice, Some(SettingsNotice::Reset), "{text}");
            assert_eq!(loaded.settings, Settings::default(), "{text}");
            let moved = dir.path().join(format!("settings.json.broken-{now}"));
            assert_eq!(std::fs::read_to_string(moved).unwrap(), text);
        }
    }

    #[test]
    fn window_theme_follows_the_setting() {
        assert_eq!(window_theme(Theme::System), None);
        assert_eq!(window_theme(Theme::Light), Some(tauri::Theme::Light));
        assert_eq!(window_theme(Theme::Dark), Some(tauri::Theme::Dark));
    }

    #[test]
    fn a_failed_save_changes_neither_file_nor_memory() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let handle = SettingsHandle::new(paths.clone(), Settings::default());
        // A folder where the file belongs: the rename cannot replace it.
        std::fs::create_dir(dir.path().join("settings.json")).unwrap();
        let result = handle.update(|s| {
            s.theme = Theme::Dark;
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(handle.get().theme, Theme::System);
        assert!(dir.path().join("settings.json").is_dir());
    }

    #[test]
    fn a_failing_closure_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let handle = SettingsHandle::new(Paths::new(dir.path()), Settings::default());
        let result = handle.update(|s| {
            s.theme = Theme::Dark;
            Err(hengst_core::Error::UnknownVersion("x".into()))
        });
        assert!(result.is_err());
        assert_eq!(handle.get(), Settings::default());
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn a_read_error_is_not_a_damaged_file() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file belongs: reading it fails with something other than "not found".
        std::fs::create_dir(dir.path().join("settings.json")).unwrap();
        let loaded = load_settings(&Paths::new(dir.path()), 1700);
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.notice, None, "no 'damaged' message for a read error");
        assert!(loaded.blocked.is_some());
        assert!(dir.path().join("settings.json").is_dir(), "left untouched");
        assert!(!dir.path().join("settings.json.broken-1700").exists());
    }

    #[test]
    fn a_damaged_file_found_when_reread_during_an_update_keeps_its_reset_notice() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        // Unreadable at start (a folder where the file belongs): no notice yet, saving blocked.
        std::fs::create_dir(dir.path().join("settings.json")).unwrap();
        let handle = SettingsHandle::from_loaded(paths.clone(), load_settings(&paths, 1));
        assert_eq!(handle.take_notice(), None);
        // Then it becomes readable, but damaged: the update moves it aside and starts from the
        // defaults, and the user must still hear about it, once.
        std::fs::remove_dir(dir.path().join("settings.json")).unwrap();
        std::fs::write(dir.path().join("settings.json"), "{").unwrap();
        let saved = handle
            .update(|s| {
                s.memory_mb = 4096;
                Ok(())
            })
            .unwrap();
        assert_eq!(saved.memory_mb, 4096);
        assert_eq!(handle.take_notice(), Some(SettingsNotice::Reset));
        assert_eq!(handle.take_notice(), None, "handed out once");
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("settings.json.broken-")
            })
            .collect();
        assert_eq!(aside.len(), 1, "the damaged file is kept aside");
    }

    #[test]
    fn a_pending_start_notice_survives_an_update_and_is_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::write(dir.path().join("settings.json"), "{").unwrap();
        let handle = SettingsHandle::from_loaded(paths.clone(), load_settings(&paths, 1));
        handle.update(|_| Ok(())).unwrap();
        assert_eq!(handle.take_notice(), Some(SettingsNotice::Reset));
        assert_eq!(handle.take_notice(), None);
    }

    #[test]
    fn reading_the_settings_does_not_wait_for_a_save_in_progress() {
        // The window's theme handler runs on the event loop and calls `get`; a save must not be
        // able to block it. The closure of `update` runs inside the save, so asking from another
        // thread there proves `get` needs no lock that the save holds.
        let dir = tempfile::tempdir().unwrap();
        let handle = SettingsHandle::new(Paths::new(dir.path()), Settings::default());
        let reader = handle.clone();
        handle
            .update(|_| {
                let (tx, rx) = std::sync::mpsc::channel();
                let reader = reader.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(reader.get());
                });
                assert!(
                    rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok(),
                    "get() waited for the save"
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn saves_are_still_serialized() {
        let dir = tempfile::tempdir().unwrap();
        let handle = SettingsHandle::new(Paths::new(dir.path()), Settings::default());
        let start = handle.get().memory_mb;
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    handle
                        .update(|s| {
                            s.memory_mb += 1;
                            Ok(())
                        })
                        .unwrap();
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(handle.get().memory_mb, start + 8, "no update was lost");
        assert_eq!(
            load_settings(&Paths::new(dir.path()), 1).settings.memory_mb,
            start + 8
        );
    }

    #[test]
    fn nothing_is_saved_over_an_unreadable_file_until_a_read_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::create_dir(dir.path().join("settings.json")).unwrap();
        let handle = SettingsHandle::from_loaded(paths.clone(), load_settings(&paths, 1));
        let set_memory = |h: &SettingsHandle| {
            h.update(|s| {
                s.memory_mb = 4096;
                Ok(())
            })
        };
        assert!(set_memory(&handle).is_err());
        assert!(dir.path().join("settings.json").is_dir());
        // The file becomes readable (the sharing violation is over): its content is adopted, not
        // replaced by the defaults, and only then is it written.
        std::fs::remove_dir(dir.path().join("settings.json")).unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"format":1,"theme":"dark"}"#,
        )
        .unwrap();
        let saved = set_memory(&handle).unwrap();
        assert_eq!(saved.theme, Theme::Dark);
        assert_eq!(saved.memory_mb, 4096);
        assert_eq!(load_settings(&paths, 2).settings, saved);
    }

    #[test]
    fn a_damaged_file_that_cannot_be_moved_aside_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::write(dir.path().join("settings.json"), "{").unwrap();
        // Another program has the file open for reading without allowing a rename (Windows share
        // mode FILE_SHARE_READ): it can be read, but not moved aside.
        use std::os::windows::fs::OpenOptionsExt;
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.path().join("settings.json"))
            .unwrap();
        let loaded = load_settings(&paths, 1700);
        assert!(loaded.blocked.is_some());
        let handle = SettingsHandle::from_loaded(paths, loaded);
        assert!(handle.update(|_| Ok(())).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("settings.json")).unwrap(),
            "{"
        );
    }

    #[test]
    fn an_old_file_gets_the_performance_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"format":1,"theme":"dark","memoryMb":2048}"#,
        )
        .unwrap();
        let loaded = load_settings(&Paths::new(dir.path()), 1);
        assert_eq!(loaded.notice, None);
        let s = loaded.settings;
        assert!(s.memory_auto);
        assert_eq!(s.gc, GcSetting::Auto);
        assert_eq!(s.priority, PrioritySetting::Normal);
        assert!(!s.gpu_high_performance);
        assert!(s.unknown.is_empty(), "{:?}", s.unknown);
        let d = Settings::default();
        assert!(d.memory_auto && !d.gpu_high_performance);
        assert_eq!(
            (d.gc, d.priority),
            (GcSetting::Auto, PrioritySetting::Normal)
        );
    }

    #[test]
    fn memory_auto_migration_keeps_a_chosen_value() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let file = dir.path().join("settings.json");
        // Without `memoryAuto`: a value other than the old default was chosen on purpose.
        for (text, auto, mb) in [
            (r#"{"format":1,"memoryMb":6144}"#, false, 6144),
            (r#"{"format":1,"memoryMb":2048}"#, true, 2048),
            (r#"{"format":1}"#, true, 2048),
            // Written by this build: the stored choice wins either way.
            (
                r#"{"format":1,"memoryMb":6144,"memoryAuto":true}"#,
                true,
                6144,
            ),
            (
                r#"{"format":1,"memoryMb":2048,"memoryAuto":false}"#,
                false,
                2048,
            ),
        ] {
            std::fs::write(&file, text).unwrap();
            let s = load_settings(&paths, 1).settings;
            assert_eq!((s.memory_auto, s.memory_mb), (auto, mb), "{text}");
        }
        // Saved once, the migrated choice is in the file.
        std::fs::write(&file, r#"{"format":1,"memoryMb":6144}"#).unwrap();
        let handle = SettingsHandle::from_loaded(paths.clone(), load_settings(&paths, 1));
        handle.update(|_| Ok(())).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(json["memoryAuto"], false);
    }

    #[test]
    fn performance_settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let s = Settings {
            memory_auto: false,
            gc: GcSetting::Zgc,
            priority: PrioritySetting::AboveNormal,
            gpu_high_performance: true,
            ..Settings::default()
        };
        save_settings(&paths, &s).unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        for part in [
            r#""memoryAuto": false"#,
            r#""gc": "zgc""#,
            r#""priority": "aboveNormal""#,
            r#""gpuHighPerformance": true"#,
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(load_settings(&paths, 1).settings, s);
    }

    #[test]
    fn unknown_keys_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"format":1,"futureKey":{"a":[1,2]},"theme":"light"}"#,
        )
        .unwrap();
        let loaded = load_settings(&paths, 1);
        assert_eq!(loaded.notice, None);
        let handle = SettingsHandle::from_loaded(paths, loaded);
        handle
            .update(|s| {
                s.theme = Theme::Dark;
                Ok(())
            })
            .unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["futureKey"]["a"][1], 2);
        assert_eq!(json["theme"], "dark");
    }
}
