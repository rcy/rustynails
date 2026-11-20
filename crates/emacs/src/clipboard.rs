//! System clipboard integration.
//!
//! The TUI writes OSC 52 sequences. The GUI installs a native
//! [`ClipboardSink`] instead. Yanking follows Emacs' `current-kill`: a new
//! external selection is added to the kill ring before the ring's own top.

use std::sync::{Arc, RwLock};

use base64::Engine;

/// The OSC 52 sequence that copies `text` to the system clipboard.
pub fn osc52_sequence(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let payload = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    Some(format!("\u{1b}]52;c;{payload}\u{7}"))
}

/// A native clipboard used by windowed frontends.
pub trait ClipboardSink: Send + Sync {
    fn set(&self, text: &str);
    fn get(&self) -> Option<String>;
}

#[derive(Default)]
struct ClipboardState {
    sink: Option<Arc<dyn ClipboardSink>>,
    /// The selection value last copied by us or last yanked from outside.
    last_seen: Option<String>,
}

static CLIPBOARD: RwLock<ClipboardState> = RwLock::new(ClipboardState {
    sink: None,
    last_seen: None,
});

/// Install (or replace) the native clipboard backend.
pub fn install_clipboard_sink(sink: Arc<dyn ClipboardSink>) {
    CLIPBOARD.write().unwrap().sink = Some(sink);
}

/// Remove the native clipboard backend, restoring OSC 52 behaviour.
pub fn clear_clipboard_sink() {
    CLIPBOARD.write().unwrap().sink = None;
}

/// Forget the last selection value, so the next yank treats the clipboard as
/// externally supplied. Used by tests.
pub fn reset_selection_tracking() {
    CLIPBOARD.write().unwrap().last_seen = None;
}

/// Write `text` to the clipboard when clipboard support is enabled.
pub fn set_clipboard(text: &str, enabled: bool) {
    if !enabled || text.is_empty() {
        return;
    }
    let mut state = CLIPBOARD.write().unwrap();
    if let Some(sink) = &state.sink {
        sink.set(text);
    } else if let Some(sequence) = osc52_sequence(text) {
        let mut out = std::io::stdout();
        let _ = std::io::Write::write_all(&mut out, sequence.as_bytes());
        let _ = std::io::Write::flush(&mut out);
    }
    state.last_seen = Some(text.to_string());
}

/// Return the current external selection when it is new since the last yank.
///
/// This mirrors Emacs' `interprogram-paste-function`: copying our own text (or
/// yanking the same external text twice) must not keep adding duplicate entries
/// to the kill ring.
pub fn take_external_selection() -> Option<String> {
    let text = {
        let state = CLIPBOARD.read().unwrap();
        state.sink.as_ref()?.get()?
    };
    if text.is_empty() {
        return None;
    }
    let mut state = CLIPBOARD.write().unwrap();
    if state.last_seen.as_deref() == Some(text.as_str()) {
        return None;
    }
    state.last_seen = Some(text.clone());
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    struct MemoryClipboard {
        text: Mutex<Option<String>>,
    }

    impl ClipboardSink for MemoryClipboard {
        fn set(&self, text: &str) {
            *self.text.lock().unwrap() = Some(text.to_string());
        }

        fn get(&self) -> Option<String> {
            self.text.lock().unwrap().clone()
        }
    }

    fn memory(text: Option<&str>) -> Arc<MemoryClipboard> {
        Arc::new(MemoryClipboard {
            text: Mutex::new(text.map(str::to_string)),
        })
    }

    #[test]
    fn encodes_text() {
        assert_eq!(
            osc52_sequence("hi").as_deref(),
            Some("\u{1b}]52;c;aGk=\u{7}")
        );
        assert_eq!(osc52_sequence(""), None);
    }

    #[test]
    fn a_new_selection_is_only_returned_once() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear_clipboard_sink();
        reset_selection_tracking();
        let clipboard = memory(Some("outside"));
        install_clipboard_sink(clipboard.clone());

        assert_eq!(take_external_selection().as_deref(), Some("outside"));
        assert_eq!(take_external_selection(), None);

        clipboard.set("newer");
        assert_eq!(take_external_selection().as_deref(), Some("newer"));
        clear_clipboard_sink();
        reset_selection_tracking();
    }

    #[test]
    fn our_own_copy_is_not_seen_as_new() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear_clipboard_sink();
        reset_selection_tracking();
        install_clipboard_sink(memory(None));

        set_clipboard("ours", true);
        assert_eq!(take_external_selection(), None);
        clear_clipboard_sink();
        reset_selection_tracking();
    }
}
