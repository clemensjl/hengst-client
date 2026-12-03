//! Garbage collector flags per Java major version, and the process priority of the game.
//!
//! Only the fixed texts in this file reach the command line: no flag is ever taken from a file,
//! a setting or the user.

use crate::progress::NoticeKey;
use std::str::FromStr;

/// Which garbage collector flags a start gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GcMode {
    /// G1 as tuned by the official launcher (`G1_FLAGS`) until measurements show ZGC is better.
    #[default]
    Auto,
    G1,
    /// ZGC; needs a managed Java of version 21 or newer, else G1 and `NoticeKey::ZgcNeedsJava21`.
    Zgc,
    /// No GC flags: the JVM's own choice.
    None,
}

impl FromStr for GcMode {
    type Err = String;

    /// `auto`, `g1`, `zgc` or `none` (any case).
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(GcMode::Auto),
            "g1" => Ok(GcMode::G1),
            "zgc" => Ok(GcMode::Zgc),
            "none" => Ok(GcMode::None),
            _ => Err("expected auto, g1, zgc or none".into()),
        }
    }
}

/// The priority class of the game process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    #[default]
    Normal,
    /// `ABOVE_NORMAL_PRIORITY_CLASS`. Nothing higher ("high", "realtime") is offered.
    AboveNormal,
}

impl FromStr for Priority {
    type Err = String;

    /// `normal` or `above-normal` (any case).
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "normal" => Ok(Priority::Normal),
            "above-normal" => Ok(Priority::AboveNormal),
            _ => Err("expected normal or above-normal".into()),
        }
    }
}

/// `ABOVE_NORMAL_PRIORITY_CLASS` (`windows_sys::Win32::System::Threading`), spelled out so the
/// flag exists on every target; a test compares it on Windows.
const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;

impl Priority {
    /// The creation flag that sets the class: none for `Normal`.
    pub(crate) fn creation_flags(self) -> u32 {
        match self {
            Priority::Normal => 0,
            Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        }
    }
}

/// The G1 flags the official launcher passes for every version, valid from Java 8 to 25.
pub const G1_FLAGS: &[&str] = &[
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];

/// The GC flags for a start with Java `major` (`None`: a Java of the user's own, version unknown)
/// in `mode`, and a notice when the mode could not be honoured. `version_jvm_args` are the JVM
/// arguments the version itself brings: when one of them chooses a collector (`-XX:+Use...GC`),
/// no flags are added (two collectors stop the JVM from starting).
pub fn flags(
    major: Option<u32>,
    mode: GcMode,
    version_jvm_args: &[String],
) -> (Vec<String>, Option<NoticeKey>) {
    let own_collector = version_jvm_args
        .iter()
        .any(|a| a.starts_with("-XX:+Use") && a.ends_with("GC"));
    if own_collector {
        return (Vec::new(), None);
    }
    let fixed = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match (mode, major) {
        (GcMode::None, _) => (Vec::new(), None),
        (GcMode::Auto | GcMode::G1, _) => (fixed(G1_FLAGS), None),
        // Java 21 and 22 have generational ZGC behind a flag (JEP 439); from 23 it is the default
        // (JEP 474) and from 24 the flag is obsolete (JEP 490).
        (GcMode::Zgc, Some(21 | 22)) => (fixed(&["-XX:+UseZGC", "-XX:+ZGenerational"]), None),
        (GcMode::Zgc, Some(m)) if m >= 23 => (fixed(&["-XX:+UseZGC"]), None),
        (GcMode::Zgc, _) => (fixed(G1_FLAGS), Some(NoticeKey::ZgcNeedsJava21)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g1() -> Vec<String> {
        G1_FLAGS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn g1_flags_for_java_8_17_21_25() {
        for major in [Some(8), Some(17), Some(21), Some(25), None] {
            for mode in [GcMode::Auto, GcMode::G1] {
                assert_eq!(flags(major, mode, &[]), (g1(), None), "{major:?} {mode:?}");
            }
        }
        assert_eq!(
            g1(),
            [
                "-XX:+UnlockExperimentalVMOptions",
                "-XX:+UseG1GC",
                "-XX:G1NewSizePercent=20",
                "-XX:G1ReservePercent=20",
                "-XX:MaxGCPauseMillis=50",
                "-XX:G1HeapRegionSize=32M"
            ]
        );
    }

    #[test]
    fn zgc_generational_flag_only_on_21_and_22() {
        let zgc = |m| flags(Some(m), GcMode::Zgc, &[]);
        for m in [21, 22] {
            assert_eq!(
                zgc(m),
                (
                    vec!["-XX:+UseZGC".into(), "-XX:+ZGenerational".into()],
                    None
                ),
                "{m}"
            );
        }
        // Generational by default from 23 (JEP 474); the option is gone from 24 (JEP 490).
        for m in [23, 24, 25, 30] {
            assert_eq!(zgc(m), (vec!["-XX:+UseZGC".into()], None), "{m}");
        }
    }

    #[test]
    fn zgc_without_known_java_falls_back_to_g1_with_notice() {
        for major in [None, Some(8), Some(16), Some(17), Some(20)] {
            assert_eq!(
                flags(major, GcMode::Zgc, &[]),
                (g1(), Some(NoticeKey::ZgcNeedsJava21)),
                "{major:?}"
            );
        }
    }

    #[test]
    fn none_sets_nothing() {
        for major in [None, Some(8), Some(21)] {
            assert_eq!(flags(major, GcMode::None, &[]), (Vec::new(), None));
        }
    }

    #[test]
    fn version_gc_flag_wins() {
        let own = vec!["-Xss1M".to_string(), "-XX:+UseConcMarkSweepGC".to_string()];
        for mode in [GcMode::Auto, GcMode::G1, GcMode::Zgc, GcMode::None] {
            assert_eq!(flags(Some(21), mode, &own), (Vec::new(), None), "{mode:?}");
        }
        // Other -XX flags of a version do not count.
        let other = vec![
            "-XX:HeapDumpPath=x".to_string(),
            "-XX:-UseAdaptiveSizePolicy".into(),
        ];
        assert_eq!(flags(Some(8), GcMode::Auto, &other), (g1(), None));
    }

    #[test]
    fn modes_and_priorities_parse() {
        for (s, m) in [
            ("auto", GcMode::Auto),
            ("G1", GcMode::G1),
            ("zgc", GcMode::Zgc),
            ("none", GcMode::None),
        ] {
            assert_eq!(s.parse::<GcMode>(), Ok(m));
        }
        assert_eq!(
            "shenandoah".parse::<GcMode>().unwrap_err(),
            "expected auto, g1, zgc or none"
        );
        assert_eq!("normal".parse::<Priority>(), Ok(Priority::Normal));
        assert_eq!(
            "Above-Normal".parse::<Priority>(),
            Ok(Priority::AboveNormal)
        );
        for bad in ["high", "realtime", "above_normal", ""] {
            assert_eq!(
                bad.parse::<Priority>().unwrap_err(),
                "expected normal or above-normal",
                "{bad:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn priority_adds_only_above_normal() {
        use windows_sys::Win32::System::Threading::ABOVE_NORMAL_PRIORITY_CLASS;
        assert_eq!(Priority::Normal.creation_flags(), 0);
        assert_eq!(
            Priority::AboveNormal.creation_flags(),
            ABOVE_NORMAL_PRIORITY_CLASS
        );
    }
}
