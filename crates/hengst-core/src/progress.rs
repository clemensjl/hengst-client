//! Progress events a launch preparation reports to its caller. The core never prints: the CLI
//! turns each event into a line, the desktop app will show them in its window.
//!
//! Events carry no secret and no account data. The only absolute path is the install log.

use crate::loaders::LoaderKind;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// What a batch of downloads is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// Libraries, the client jar and, with a loader, the loader's libraries.
    GameFiles,
    Assets,
    /// The managed Java runtime.
    Java,
    /// Mods installed into an instance.
    Content,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// A loader build is being picked (version list, profile).
    ResolvingLoader {
        kind: LoaderKind,
        game: String,
    },
    /// The Forge or NeoForge installer is not on disk yet and is being fetched.
    DownloadingInstaller {
        kind: LoaderKind,
    },
    /// `count` files are missing and are being fetched. Not sent when nothing is missing.
    Downloading {
        what: Transfer,
        count: usize,
    },
    /// The batch announced by `Downloading` is complete.
    Downloaded {
        what: Transfer,
    },
    /// The installer's steps are about to run (first start of a Forge or NeoForge build).
    InstallStarted {
        kind: LoaderKind,
        version: String,
        game: String,
    },
    /// Where the output of the installer steps goes.
    InstallLog {
        path: PathBuf,
    },
    /// Step `index` of `total` (1-based) starts; `name` is the step's artifact id.
    InstallStep {
        index: usize,
        total: usize,
        name: String,
    },
    /// The produced files are being checked and the install state recorded.
    VerifyingInstall,
    InstallFinished {
        elapsed: Duration,
    },
    /// The recorded install is still valid; the installer steps are skipped.
    InstallReused,
    /// A fact the user should know (for example a lock wait). The key names it, the params fill
    /// its text; the CLI prints `NoticeKey::english`, the desktop app translates by key.
    Notice {
        kind: NoticeKey,
        params: BTreeMap<String, String>,
    },
}

/// What a `Progress::Notice` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKey {
    /// Another install of the same loader build holds the lock; params `loader` and `game`.
    InstallLockWait,
    /// ZGC was chosen, but the Java of this start is older than 21 or its version is unknown (a
    /// Java of the user's own): G1 is used instead. No params.
    ZgcNeedsJava21,
    /// "High-performance graphics for Java" is on, but the Windows setting could not be written;
    /// the game starts anyway. No params.
    GpuPreferenceFailed,
}

impl NoticeKey {
    /// Every key, for the check that the desktop app translates all of them.
    pub const ALL: &'static [NoticeKey] = &[
        NoticeKey::InstallLockWait,
        NoticeKey::ZgcNeedsJava21,
        NoticeKey::GpuPreferenceFailed,
    ];

    /// The English text, with the params filled in (a missing param stays empty).
    pub fn english(self, params: &BTreeMap<String, String>) -> String {
        let param = |name: &str| params.get(name).map_or("", String::as_str);
        match self {
            NoticeKey::InstallLockWait => format!(
                "another install of {} for Minecraft {} is running; waiting for it to finish",
                param("loader"),
                param("game")
            ),
            NoticeKey::ZgcNeedsJava21 => {
                "ZGC needs a Java 21 or newer that the launcher manages; the game starts with G1"
                    .to_string()
            }
            NoticeKey::GpuPreferenceFailed => {
                "the Windows graphics preference for Java could not be set; the game starts without it"
                    .to_string()
            }
        }
    }
}

/// Receives events. Called from the preparing task and from a blocking worker thread.
pub type ProgressSink = Arc<dyn Fn(Progress) + Send + Sync>;

/// A sink that drops every event.
pub(crate) fn silent() -> ProgressSink {
    Arc::new(|_| {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_notice_has_an_english_text() {
        assert_eq!(
            NoticeKey::ALL,
            &[
                NoticeKey::InstallLockWait,
                NoticeKey::ZgcNeedsJava21,
                NoticeKey::GpuPreferenceFailed
            ]
        );
        let none = BTreeMap::new();
        assert_eq!(
            NoticeKey::ZgcNeedsJava21.english(&none),
            "ZGC needs a Java 21 or newer that the launcher manages; the game starts with G1"
        );
        assert_eq!(
            NoticeKey::GpuPreferenceFailed.english(&none),
            "the Windows graphics preference for Java could not be set; the game starts without it"
        );
    }
}
