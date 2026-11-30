//! Incremental search driven by a buffer and shared [`Search`] state.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::buffer::{Buffer, Pos};
use crate::keymap::Action;
use crate::search::{Search, SearchDirection};

/// What the app should do after a key was handled during isearch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKey {
    /// The key was consumed by isearch.
    Handled,
    /// `C-g`: isearch was canceled; the app may report "Quit".
    Quit,
}

/// Begin a search from the buffer's current point.
pub fn start(buffer: &Buffer, search: &mut Search, direction: SearchDirection) {
    let origin = buffer.point();
    search.start(direction, origin);
}

/// Run the current query. When `advance` is set, begin just past the current
/// match (used for repeated `C-s` / `C-r`).
pub fn run(buffer: &mut Buffer, search: &mut Search, advance: bool) {
    let query = search.query.clone();
    if query.is_empty() {
        return;
    }
    let direction = search.direction;
    let point = buffer.point();
    let mut from = if advance {
        step_point(point, direction)
    } else if let Some(origin) = search.origin {
        if point == origin && search.failed {
            origin
        } else {
            point
        }
    } else {
        point
    };
    if !advance && direction == SearchDirection::Backward {
        let needle_len = query.to_lowercase().chars().count();
        from = Pos::new(from.row, from.col + needle_len);
    }
    let forward = direction == SearchDirection::Forward;
    match buffer.search(&query, from, forward) {
        Some((pos, len)) => {
            buffer.set_point(pos);
            search.match_end = Some(Pos::new(pos.row, pos.col + len));
            search.failed = false;
        }
        None => search.failed = true,
    }
}

/// Handle one key while isearch is active. Motion keys bypass this and are
/// detected with [`is_motion`].
pub fn handle_key(buffer: &mut Buffer, search: &mut Search, key: KeyEvent) -> SearchKey {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char('g') if ctrl => {
            cancel(buffer, search);
            SearchKey::Quit
        }
        KeyCode::Char('s') if ctrl => {
            search.remember(buffer.point());
            search.direction = SearchDirection::Forward;
            if search.query.is_empty() {
                if let Some(last) = search.last_query.clone() {
                    search.query = last;
                }
            }
            run(buffer, search, true);
            SearchKey::Handled
        }
        KeyCode::Char('r') if ctrl => {
            search.remember(buffer.point());
            search.direction = SearchDirection::Backward;
            if search.query.is_empty() {
                if let Some(last) = search.last_query.clone() {
                    search.query = last;
                }
            }
            run(buffer, search, true);
            SearchKey::Handled
        }
        KeyCode::Char('w') if ctrl => {
            yank_word_or_char(buffer, search);
            SearchKey::Handled
        }
        KeyCode::Char(c) if !ctrl && !alt => {
            search.remember(buffer.point());
            search.query.push(c);
            run(buffer, search, false);
            SearchKey::Handled
        }
        KeyCode::Backspace => {
            if let Some(point) = search.undo() {
                buffer.set_point(point);
            }
            SearchKey::Handled
        }
        KeyCode::Enter => {
            let end = if search.direction == SearchDirection::Forward {
                search.match_end
            } else {
                None
            };
            search.accept();
            if let Some(end) = end {
                buffer.set_point(end);
            }
            SearchKey::Handled
        }
        KeyCode::Esc => {
            cancel(buffer, search);
            SearchKey::Handled
        }
        _ => SearchKey::Handled,
    }
}

/// Cancel the search, restoring the position it started from.
pub fn cancel(buffer: &mut Buffer, search: &mut Search) {
    if let Some(origin) = search.cancel() {
        buffer.set_point(origin);
    }
}

/// `C-w`: pull the next word or character from the buffer into the query,
/// like Emacs' `isearch-yank-word-or-char`. Yanked text is downcased to match
/// the default `search-upper-case` value of `not-yanks`.
fn yank_word_or_char(buffer: &mut Buffer, search: &mut Search) {
    let start = search.match_end.unwrap_or_else(|| buffer.point());
    let text = buffer.next_word_or_char(start);
    if text.is_empty() {
        return;
    }
    search.remember(buffer.point());
    search.query.push_str(&text.to_lowercase());
    run(buffer, search, false);
}

/// Whether a key is a motion command that should exit isearch and then move.
pub fn is_motion(key: KeyEvent) -> bool {
    use Action::*;
    matches!(
        crate::keymap::translate(key),
        ForwardChar
            | BackwardChar
            | NextLine
            | PrevLine
            | BeginningOfLine
            | EndOfLine
            | ForwardWord
            | BackwardWord
            | BeginningOfBuffer
            | EndOfBuffer
            | PageUp
            | PageDown
    )
}

/// Step one character in `direction`, clamped at the start of the line.
pub fn step_point(pos: Pos, direction: SearchDirection) -> Pos {
    match direction {
        SearchDirection::Forward => Pos::new(pos.row, pos.col + 1),
        SearchDirection::Backward => Pos::new(pos.row, pos.col.saturating_sub(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Line;

    fn buffer(text: &str) -> Buffer {
        Buffer::read_only_from(text.split('\n').map(Line::plain).collect())
    }

    #[test]
    fn finds_and_advances() {
        let mut buf = buffer("alpha beta alpha");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "alpha".to_string();
        run(&mut buf, &mut search, false);
        assert_eq!(buf.point(), Pos::new(0, 0));
        assert_eq!(search.match_end, Some(Pos::new(0, 5)));
        run(&mut buf, &mut search, true);
        assert_eq!(buf.point(), Pos::new(0, 11));
    }

    #[test]
    fn cancel_restores_the_origin() {
        let mut buf = buffer("one two");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "two".to_string();
        run(&mut buf, &mut search, false);
        assert_eq!(buf.point(), Pos::new(0, 4));
        cancel(&mut buf, &mut search);
        assert_eq!(buf.point(), Pos::new(0, 0));
        assert!(!search.active);
    }

    #[test]
    fn enter_accepts_at_the_match_end_for_forward_search() {
        let mut buf = buffer("find me");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "find".to_string();
        run(&mut buf, &mut search, false);
        let key = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(handle_key(&mut buf, &mut search, key), SearchKey::Handled);
        assert_eq!(buf.point(), Pos::new(0, 4));
        assert!(!search.active);
    }

    #[test]
    fn ctrl_g_reports_quit() {
        let mut buf = buffer("abc");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        let key = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL);
        assert_eq!(handle_key(&mut buf, &mut search, key), SearchKey::Quit);
        assert!(!search.active);
    }

    #[test]
    fn ctrl_w_yanks_the_next_word() {
        let mut buf = buffer("alpha beta gamma");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "alpha".to_string();
        run(&mut buf, &mut search, false);
        let key = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(handle_key(&mut buf, &mut search, key), SearchKey::Handled);
        assert_eq!(search.query, "alpha beta");
        assert_eq!(search.match_end, Some(Pos::new(0, 10)));
    }

    #[test]
    fn repeated_ctrl_w_extends_a_word_at_a_time() {
        let mut buf = buffer("alpha beta gamma");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "alpha".to_string();
        run(&mut buf, &mut search, false);
        let key = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        handle_key(&mut buf, &mut search, key);
        handle_key(&mut buf, &mut search, key);
        assert_eq!(search.query, "alpha beta gamma");
    }

    #[test]
    fn ctrl_w_yanks_a_single_char_between_punctuation() {
        let mut buf = buffer("a--b");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "a".to_string();
        run(&mut buf, &mut search, false);
        let key = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        handle_key(&mut buf, &mut search, key);
        assert_eq!(search.query, "a-");
    }

    #[test]
    fn ctrl_w_downcases_yanked_text() {
        let mut buf = buffer("Alpha Beta");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "alpha".to_string();
        run(&mut buf, &mut search, false);
        let key = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        handle_key(&mut buf, &mut search, key);
        assert_eq!(search.query, "alpha beta");
    }

    #[test]
    fn backspace_restores_the_previous_match_point() {
        let mut buf = buffer("web xx emb yy");
        buf.end_of_buffer();
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Backward);

        let type_key = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let backspace = || KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE);

        handle_key(&mut buf, &mut search, type_key('e'));
        assert_eq!(buf.point(), Pos::new(0, 7));

        handle_key(&mut buf, &mut search, type_key('b'));
        assert_eq!(buf.point(), Pos::new(0, 1));

        handle_key(&mut buf, &mut search, backspace());
        assert_eq!(search.query, "e");
        assert_eq!(buf.point(), Pos::new(0, 7));

        handle_key(&mut buf, &mut search, type_key('m'));
        assert_eq!(search.query, "em");
        assert_eq!(buf.point(), Pos::new(0, 7));
        assert_eq!(search.match_end, Some(Pos::new(0, 9)));
    }

    #[test]
    fn backspace_walks_back_through_input_items() {
        let mut buf = buffer("abc");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        for c in ['a', 'b', 'c'] {
            handle_key(
                &mut buf,
                &mut search,
                KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            );
        }
        assert_eq!(search.query, "abc");

        let backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE);
        handle_key(&mut buf, &mut search, backspace);
        assert_eq!(search.query, "ab");
        handle_key(&mut buf, &mut search, backspace);
        assert_eq!(search.query, "a");
        handle_key(&mut buf, &mut search, backspace);
        assert_eq!(search.query, "");
        handle_key(&mut buf, &mut search, backspace);
        assert_eq!(search.query, "");
    }

    #[test]
    fn backspace_undoes_a_ctrl_w_yank_as_one_item() {
        let mut buf = buffer("alpha beta");
        let mut search = Search::default();
        start(&buf, &mut search, SearchDirection::Forward);
        search.query = "alpha".to_string();
        run(&mut buf, &mut search, false);

        handle_key(
            &mut buf,
            &mut search,
            KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL),
        );
        assert_eq!(search.query, "alpha beta");

        handle_key(
            &mut buf,
            &mut search,
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
        );
        assert_eq!(search.query, "alpha");
        assert_eq!(buf.point(), Pos::new(0, 0));
    }
}
