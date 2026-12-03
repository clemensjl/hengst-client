//! Memory for the game (`-Xmx`): chosen from the installed RAM and the number of enabled mods of
//! the instance, or a fixed value. Vanilla gets 2 GB, a small mod set 3 GB, larger packs 4 to
//! 8 GB; more is avoided on purpose (a larger heap only makes garbage collection pauses longer),
//! and never more than half of the installed RAM.

use crate::content::book::{mods_dir, plain_file};
use std::ops::RangeInclusive;
use std::path::Path;
use std::str::FromStr;

/// Every `-Xmx` the launcher passes lies in this range (MB).
pub const MEMORY_MB: RangeInclusive<u32> = 512..=65536;

/// How much memory a start gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Memory {
    /// `for_instance`: from the installed RAM and the enabled mods.
    #[default]
    Auto,
    /// A fixed value in MB, kept inside `MEMORY_MB`.
    Mb(u32),
}

impl FromStr for Memory {
    type Err = String;

    /// `auto`, or a whole number of MB inside `MEMORY_MB`.
    fn from_str(s: &str) -> Result<Self, String> {
        if s.eq_ignore_ascii_case("auto") {
            return Ok(Memory::Auto);
        }
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u32>().ok())
            .flatten()
            .filter(|mb| MEMORY_MB.contains(mb))
            .map(Memory::Mb)
            .ok_or_else(|| {
                format!(
                    "expected auto or a number of MB from {} to {}",
                    MEMORY_MB.start(),
                    MEMORY_MB.end()
                )
            })
    }
}

impl Memory {
    /// The `-Xmx` in MB for the instance in `dir`: `Auto` as `for_instance`, a fixed value moved
    /// into `MEMORY_MB`.
    pub fn resolve(self, dir: &Path, installed_mb: Option<u32>) -> u32 {
        match self {
            Memory::Auto => for_instance(dir, installed_mb),
            Memory::Mb(mb) => mb.clamp(*MEMORY_MB.start(), *MEMORY_MB.end()),
        }
    }
}

/// The automatic memory for `enabled_mods` enabled mods: 0 mods 2048, 1 to 40 3072, 41 to 120
/// 4096, 121 to 200 6144, more 8192; never more than half of `installed_mb` (rounded down to
/// 512), at most 4096 when the RAM is not known, never below 1024.
pub fn auto_mb(installed_mb: Option<u32>, enabled_mods: usize) -> u32 {
    let wanted = match enabled_mods {
        0 => 2048,
        1..=40 => 3072,
        41..=120 => 4096,
        121..=200 => 6144,
        _ => 8192,
    };
    let cap = installed_mb.map_or(4096, |mb| mb / 2 / 512 * 512);
    wanted.min(cap).max(1024)
}

/// The number of enabled mods of the instance in `dir`: plain `*.jar` files in `mods/` (any case
/// of the extension). Disabled files (`.jar.disabled`), folders, links and a `mods` that is a
/// link do not count.
pub fn enabled_mods(dir: &Path) -> usize {
    let Ok(Some(mods)) = mods_dir(dir) else {
        return 0;
    };
    let Ok(entries) = std::fs::read_dir(&mods) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.len() > 4
                && name
                    .get(name.len() - 4..)
                    .is_some_and(|end| end.eq_ignore_ascii_case(".jar"))
                && plain_file(&e.path())
        })
        .count()
}

/// `auto_mb` for the instance in `dir`.
pub fn for_instance(dir: &Path, installed_mb: Option<u32>) -> u32 {
    auto_mb(installed_mb, enabled_mods(dir))
}

/// The installed physical memory in MB; `None` when Windows does not say.
#[cfg(windows)]
pub fn installed_memory_mb() -> Option<u32> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a writable MEMORYSTATUSEX with `dwLength` set, as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    u32::try_from(status.ullTotalPhys / (1024 * 1024)).ok()
}

#[cfg(not(windows))]
pub fn installed_memory_mb() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_memory_table() {
        let plenty = Some(64 * 1024);
        for (mods, mb) in [
            (0, 2048),
            (1, 3072),
            (40, 3072),
            (41, 4096),
            (120, 4096),
            (121, 6144),
            (200, 6144),
            (201, 8192),
            (5000, 8192),
        ] {
            assert_eq!(auto_mb(plenty, mods), mb, "{mods} mods");
        }
    }

    #[test]
    fn never_more_than_half_of_installed() {
        // 16 GB: half is 8192, the table stays below.
        assert_eq!(auto_mb(Some(16 * 1024), 300), 8192);
        // 8 GB: half is 4096.
        assert_eq!(auto_mb(Some(8 * 1024), 300), 4096);
        assert_eq!(auto_mb(Some(8 * 1024), 10), 3072);
        // 7.9 GB as Windows reports it: half rounded down to 512.
        assert_eq!(auto_mb(Some(8090), 300), 3584);
        // Little RAM: never below 1024, even when that is more than half.
        assert_eq!(auto_mb(Some(1500), 0), 1024);
        assert_eq!(auto_mb(Some(0), 0), 1024);
    }

    #[test]
    fn unknown_ram_caps_at_4096() {
        assert_eq!(auto_mb(None, 0), 2048);
        assert_eq!(auto_mb(None, 30), 3072);
        assert_eq!(auto_mb(None, 300), 4096);
    }

    #[test]
    fn counts_only_enabled_jars() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(enabled_mods(dir.path()), 0, "no mods folder");
        let mods = dir.path().join("mods");
        std::fs::create_dir_all(mods.join("folder.jar")).unwrap();
        for f in ["a.jar", "B.JAR", "c.jar.disabled", "d.zip", "readme.txt"] {
            std::fs::write(mods.join(f), b"x").unwrap();
        }
        assert_eq!(enabled_mods(dir.path()), 2);
        assert_eq!(for_instance(dir.path(), Some(64 * 1024)), 3072);
    }

    #[cfg(windows)]
    #[test]
    fn a_linked_mods_folder_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("x.jar"), b"x").unwrap();
        let inst = dir.path().join("inst");
        std::fs::create_dir_all(&inst).unwrap();
        // A junction needs no rights.
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(inst.join("mods"))
            .arg(&elsewhere)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(enabled_mods(&inst), 0);
    }

    #[test]
    fn memory_parses_auto_or_a_number_in_range() {
        assert_eq!("auto".parse::<Memory>(), Ok(Memory::Auto));
        assert_eq!("AUTO".parse::<Memory>(), Ok(Memory::Auto));
        assert_eq!("4096".parse::<Memory>(), Ok(Memory::Mb(4096)));
        assert_eq!("512".parse::<Memory>(), Ok(Memory::Mb(512)));
        assert_eq!("65536".parse::<Memory>(), Ok(Memory::Mb(65536)));
        for bad in ["", "511", "65537", "-1", "4g", "4096M", "1e3", " 4096"] {
            let err = bad.parse::<Memory>().unwrap_err();
            assert_eq!(
                err, "expected auto or a number of MB from 512 to 65536",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn fixed_memory_stays_in_range_and_auto_counts_mods() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Memory::Mb(4096).resolve(dir.path(), None), 4096);
        assert_eq!(Memory::Mb(1).resolve(dir.path(), None), 512);
        assert_eq!(Memory::Mb(u32::MAX).resolve(dir.path(), None), 65536);
        assert_eq!(Memory::Auto.resolve(dir.path(), Some(64 * 1024)), 2048);
        std::fs::create_dir_all(dir.path().join("mods")).unwrap();
        std::fs::write(dir.path().join("mods").join("a.jar"), b"x").unwrap();
        assert_eq!(Memory::Auto.resolve(dir.path(), Some(64 * 1024)), 3072);
    }
}
