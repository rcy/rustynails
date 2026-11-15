//! Helpers for terminals that deliver pastes as individual key events.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// The text a key contributes to a paste, if any (printable characters,
/// Enter, and Tab). Modifier and navigation keys contribute nothing.
pub fn char_for(key: &KeyEvent) -> Option<char> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char(c) if !ctrl && !alt => Some(c),
        KeyCode::Enter => Some('\n'),
        KeyCode::Tab => Some('\t'),
        _ => None,
    }
}

/// Whether a drained burst is a multiline paste: it carries an Enter that is
/// not the last key press, i.e. a newline with more input after it. A typed
/// Enter is always the last key in its burst.
pub fn is_multiline_paste(batch: &[Event]) -> bool {
    let keys: Vec<&KeyEvent> = batch
        .iter()
        .filter_map(|event| match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => Some(key),
            _ => None,
        })
        .collect();
    keys.iter()
        .enumerate()
        .any(|(i, key)| key.code == KeyCode::Enter && i + 1 < keys.len())
}

/// Promote a lone plain Space to `C-SPC` when Alacritty on Windows has lost the
/// control modifier. Multi-key bursts (pastes) are left alone so their spaces
/// are inserted normally.
#[cfg(windows)]
pub fn promote_ctrl_space_in_batch(batch: &mut [Event], ctrl_down: bool) {
    if !ctrl_down {
        return;
    }
    let mut found = None;
    for (i, event) in batch.iter().enumerate() {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if found.is_some() {
                    return;
                }
                found = Some(i);
            }
            Event::Paste(_) => return,
            _ => {}
        }
    }
    let Some(i) = found else {
        return;
    };
    if let Event::Key(key) = &mut batch[i] {
        if key.code == KeyCode::Char(' ')
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            key.modifiers |= KeyModifiers::CONTROL;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn paste_chars_are_text_only() {
        assert_eq!(
            char_for(&KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
            Some('a')
        );
        assert_eq!(
            char_for(&KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            Some('\n')
        );
        assert_eq!(
            char_for(&KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
            Some('\t')
        );
        assert_eq!(
            char_for(&KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            char_for(&KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)),
            None
        );
    }

    #[test]
    fn multiline_paste_needs_input_after_enter() {
        assert!(is_multiline_paste(&[
            key(KeyCode::Char('a')),
            key(KeyCode::Enter),
            key(KeyCode::Char('b')),
        ]));
        assert!(!is_multiline_paste(&[
            key(KeyCode::Char('a')),
            key(KeyCode::Enter),
        ]));
    }

    #[cfg(windows)]
    #[test]
    fn lone_space_is_promoted_but_bursts_are_not() {
        let mut lone = vec![key(KeyCode::Char(' '))];
        promote_ctrl_space_in_batch(&mut lone, true);
        let Event::Key(pressed) = &lone[0] else {
            panic!("expected key");
        };
        assert!(pressed.modifiers.contains(KeyModifiers::CONTROL));

        let mut burst = vec![key(KeyCode::Char(' ')), key(KeyCode::Char('a'))];
        promote_ctrl_space_in_batch(&mut burst, true);
        let Event::Key(pressed) = &burst[0] else {
            panic!("expected key");
        };
        assert!(!pressed.modifiers.contains(KeyModifiers::CONTROL));
    }
}
