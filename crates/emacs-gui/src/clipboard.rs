//! Native clipboard backend for the GUI programs.

use std::sync::{Arc, Mutex};

use emacs::clipboard::{install_clipboard_sink, ClipboardSink};

struct NativeClipboard {
    clipboard: Mutex<arboard::Clipboard>,
}

impl ClipboardSink for NativeClipboard {
    fn set(&self, text: &str) {
        if let Ok(mut clipboard) = self.clipboard.lock() {
            let _ = clipboard.set_text(text.to_string());
        }
    }

    fn get(&self) -> Option<String> {
        self.clipboard
            .lock()
            .ok()
            .and_then(|mut clipboard| clipboard.get_text().ok())
    }
}

/// Install the OS clipboard. Returns false when the platform clipboard could
/// not be opened (for example a headless session).
pub fn install_native_clipboard() -> bool {
    match arboard::Clipboard::new() {
        Ok(clipboard) => {
            install_clipboard_sink(Arc::new(NativeClipboard {
                clipboard: Mutex::new(clipboard),
            }));
            true
        }
        Err(err) => {
            log::warn!("cannot open the system clipboard: {err}");
            false
        }
    }
}
