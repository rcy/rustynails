//! Platform-input translation.

use crossterm::event::{KeyEvent, MouseEvent};
use winit::event::{Ime, WindowEvent};
use winit::keyboard::Key;

/// One input event the GUI host hands to an app.
#[derive(Debug, Clone)]
pub enum InputEvent {
    Key(KeyEvent),
    Paste(String),
    /// Text from an IME commit or a multi-character key event.
    Text(String),
    Mouse(MouseEvent),
    Focus(bool),
    /// In-progress IME composition. The first version does not display it.
    Preedit(String),
    /// The window was resized or its scale factor changed.
    Resize,
}

/// A multi-character `Key::Character` is text, not a single keystroke.
pub fn text_from_key(key: &winit::event::KeyEvent) -> Option<String> {
    text_from_logical(&key.logical_key)
}

/// The text carried by a logical key, when it is not a single character.
pub fn text_from_logical(logical: &Key) -> Option<String> {
    match logical {
        Key::Character(text) if text.chars().count() > 1 => Some(text.to_string()),
        _ => None,
    }
}

/// A committed or in-progress IME string.
pub fn ime_text(event: &WindowEvent) -> Option<InputEvent> {
    match event {
        WindowEvent::Ime(Ime::Commit(text)) => Some(InputEvent::Text(text.clone())),
        WindowEvent::Ime(Ime::Preedit(text, _)) => Some(InputEvent::Preedit(text.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::{Key, NamedKey};

    #[test]
    fn only_multi_character_keys_are_text() {
        assert_eq!(text_from_logical(&Key::Character("a".into())), None);
        assert_eq!(
            text_from_logical(&Key::Character("ab".into())),
            Some("ab".to_string())
        );
        assert_eq!(text_from_logical(&Key::Named(NamedKey::Enter)), None);
    }

    #[test]
    fn ime_commits_are_text_and_preedits_stay_separate() {
        assert!(matches!(
            ime_text(&WindowEvent::Ime(Ime::Commit("日本".into()))),
            Some(InputEvent::Text(text)) if text == "日本"
        ));
        assert!(matches!(
            ime_text(&WindowEvent::Ime(Ime::Preedit("にほ".into(), None))),
            Some(InputEvent::Preedit(text)) if text == "にほ"
        ));
    }
}
