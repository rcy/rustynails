//! System clipboard integration through OSC 52.

use base64::Engine;

/// The OSC 52 sequence that copies `text` to the system clipboard.
pub fn osc52_sequence(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let payload = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    Some(format!("\u{1b}]52;c;{payload}\u{7}"))
}

/// Write `text` to the clipboard when clipboard support is enabled.
pub fn set_clipboard(text: &str, enabled: bool) {
    if !enabled {
        return;
    }
    if let Some(sequence) = osc52_sequence(text) {
        let mut out = std::io::stdout();
        let _ = std::io::Write::write_all(&mut out, sequence.as_bytes());
        let _ = std::io::Write::flush(&mut out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_text() {
        assert_eq!(
            osc52_sequence("hi").as_deref(),
            Some("\u{1b}]52;c;aGk=\u{7}")
        );
        assert_eq!(osc52_sequence(""), None);
    }
}
