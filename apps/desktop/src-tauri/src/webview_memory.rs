//! Less memory for the web view while the game runs and the window is hidden (Phase 6, Task 9).
//!
//! WebView2 can be told that its content is not in use (`ICoreWebView2_19`,
//! `MemoryUsageTargetLevel`): `LOW` lets it trim caches and page out what it can; `NORMAL` undoes
//! that. The level follows two facts only: the window is hidden and a game runs (`LOW`), anything
//! else (`NORMAL`). An older WebView2 runtime without the interface is left alone with one log
//! line.
//!
//! Switchable for the measurement that decides whether it stays (plan W5):
//! `HENGST_WEBVIEW_MEMORY=normal` in the app's environment turns it off. Measure the summed
//! Private Bytes of the `msedgewebview2.exe` processes under the app with a game running and the
//! window hidden, once with and once without the variable.

/// The memory level asked of the web view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryTarget {
    Normal,
    Low,
}

/// `LOW` only while the window is hidden and a game runs; off by `enabled`, always `NORMAL`.
pub fn memory_target(hidden: bool, running: bool, enabled: bool) -> MemoryTarget {
    if enabled && hidden && running {
        MemoryTarget::Low
    } else {
        MemoryTarget::Normal
    }
}

/// Whatever can take the level: the web view's `ICoreWebView2_19`, a fake in tests.
pub trait MemoryTargetSink {
    fn set(&self, target: MemoryTarget) -> Result<(), String>;
}

/// Sets `target` on `sink`; without one (an older runtime) nothing happens but a log line.
/// `true` when the level was set.
pub fn apply_target(sink: Option<&dyn MemoryTargetSink>, target: MemoryTarget) -> bool {
    match sink {
        Some(sink) => match sink.set(target) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("webview: the memory target could not be set: {e}");
                false
            }
        },
        None => {
            eprintln!("webview: this WebView2 runtime has no memory target; left as it is");
            false
        }
    }
}

/// The switch of the module doc: on unless `HENGST_WEBVIEW_MEMORY=normal`.
pub fn enabled() -> bool {
    std::env::var("HENGST_WEBVIEW_MEMORY").map_or(true, |v| !v.eq_ignore_ascii_case("normal"))
}

/// Asks the window's web view for the level that fits `hidden` and `running`.
#[cfg(windows)]
pub fn follow<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, hidden: bool, running: bool) {
    let target = memory_target(hidden, running, enabled());
    let result = window.with_webview(move |webview| {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_19;
        use windows_core::Interface;
        // SAFETY: the controller belongs to this web view and is used on its own (main) thread,
        // where `with_webview` runs this closure.
        let view = unsafe { webview.controller().CoreWebView2() }
            .ok()
            .and_then(|v| v.cast::<ICoreWebView2_19>().ok());
        let sink = view.map(WebView2Sink);
        apply_target(sink.as_ref().map(|s| s as &dyn MemoryTargetSink), target);
    });
    if let Err(e) = result {
        eprintln!("webview: the web view could not be reached: {e}");
    }
}

#[cfg(not(windows))]
pub fn follow<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>, _hidden: bool, _running: bool) {
}

#[cfg(windows)]
struct WebView2Sink(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_19);

#[cfg(windows)]
impl MemoryTargetSink for WebView2Sink {
    fn set(&self, target: MemoryTarget) -> Result<(), String> {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        let level = match target {
            MemoryTarget::Low => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            MemoryTarget::Normal => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        // SAFETY: a plain property setter on a live interface, on the web view's thread.
        unsafe { self.0.SetMemoryUsageTargetLevel(level) }.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn memory_target_follows_hidden_and_running() {
        assert_eq!(memory_target(true, true, true), MemoryTarget::Low);
        for (hidden, running) in [(false, true), (true, false), (false, false)] {
            assert_eq!(
                memory_target(hidden, running, true),
                MemoryTarget::Normal,
                "hidden {hidden}, running {running}"
            );
        }
        // Switched off: never low.
        assert_eq!(memory_target(true, true, false), MemoryTarget::Normal);
    }

    struct Fake(RefCell<Vec<MemoryTarget>>, bool);
    impl MemoryTargetSink for Fake {
        fn set(&self, target: MemoryTarget) -> Result<(), String> {
            self.0.borrow_mut().push(target);
            if self.1 {
                Err("refused".into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn missing_interface_is_ignored() {
        assert!(!apply_target(None, MemoryTarget::Low));
        let refusing = Fake(RefCell::new(vec![]), true);
        assert!(!apply_target(Some(&refusing), MemoryTarget::Low));
        let fake = Fake(RefCell::new(vec![]), false);
        assert!(apply_target(Some(&fake), MemoryTarget::Low));
        assert!(apply_target(Some(&fake), MemoryTarget::Normal));
        assert_eq!(*fake.0.borrow(), [MemoryTarget::Low, MemoryTarget::Normal]);
    }
}
