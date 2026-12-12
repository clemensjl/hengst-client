//! Which process owns the foreground window, for `hengst bench`: a run counts only when the game
//! it started stayed in front during the measurement (`docs/begleitmod-spec.md`, section 13). The
//! launcher only looks; it never brings a window to the front.

/// Answers which process owns the foreground window now.
pub trait ForegroundProbe: Send + Sync {
    /// The process id of the foreground window's owner, `None` without a foreground window.
    fn owner_pid(&self) -> Option<u32>;
}

/// The real foreground window, read with `GetForegroundWindow` and `GetWindowThreadProcessId`
/// (read only).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemProbe;

#[cfg(windows)]
impl ForegroundProbe for SystemProbe {
    fn owner_pid(&self) -> Option<u32> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };
        // SAFETY: no arguments; returns a window handle or null.
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return None;
        }
        let mut pid = 0u32;
        // SAFETY: `window` came from the system just now (a stale handle only makes the call
        // fail); `pid` is a valid place for one u32.
        let thread = unsafe { GetWindowThreadProcessId(window, &mut pid) };
        (thread != 0 && pid != 0).then_some(pid)
    }
}

#[cfg(not(windows))]
impl ForegroundProbe for SystemProbe {
    fn owner_pid(&self) -> Option<u32> {
        None
    }
}

/// How often a run asks the probe.
pub const INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// Asks the probe once; when `game` is not in front, keeps `now_ms` (wall clock, ms since the
/// Unix epoch, the same clock as the mod's `measureStartMillis`).
pub fn sample(probe: &dyn ForegroundProbe, game: u32, now_ms: u64, gaps: &mut Vec<u64>) {
    if probe.owner_pid() != Some(game) {
        gaps.push(now_ms);
    }
}

/// A probe that answers from a list, one entry per question, `None` past its end.
#[cfg(test)]
pub struct ListProbe(std::sync::Mutex<std::collections::VecDeque<Option<u32>>>);

#[cfg(test)]
impl ListProbe {
    pub fn new(answers: impl IntoIterator<Item = Option<u32>>) -> Self {
        Self(std::sync::Mutex::new(answers.into_iter().collect()))
    }
}

#[cfg(test)]
impl ForegroundProbe for ListProbe {
    fn owner_pid(&self) -> Option<u32> {
        self.0.lock().unwrap().pop_front().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_where_the_game_is_not_in_front_are_kept() {
        let probe = ListProbe::new([Some(7), None, Some(9), Some(7), Some(8)]);
        let mut gaps = Vec::new();
        for now in [100, 350, 600, 850, 1100] {
            sample(&probe, 7, now, &mut gaps);
        }
        // No foreground window counts as "not in front" as well.
        assert_eq!(gaps, [350, 600, 1100]);
        // Past the end of the list: the probe has nothing, which is a gap.
        sample(&probe, 7, 1350, &mut gaps);
        assert_eq!(gaps.last(), Some(&1350));
    }
}
