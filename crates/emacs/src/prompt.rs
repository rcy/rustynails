//! Minibuffer prompt editing.
//!
//! These functions implement the shared Emacs-style editing operations on a
//! prompt's input string and cursor, independent of what the prompt means.
//! Programs keep their own prompt kinds and decide what `RET` does.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::keymap::{self, Action};
use crate::state::LastCommand;

/// How many completion candidates the minibuffer shows at once.
pub const PROMPT_CANDIDATE_ROWS: usize = 5;

/// The program-side hooks needed to route keys through an active prompt.
pub trait PromptHost {
    /// Consume the quoted-insert flag, if set.
    fn prompt_take_quoted(&mut self) -> bool;
    fn prompt_set_quoted(&mut self, quoted: bool);
    fn prompt_start_echo(&mut self, hint: &str);

    fn prompt_cx(&self) -> bool;
    fn prompt_set_cx(&mut self, cx: bool);

    fn prompt_candidate_count(&self) -> usize;
    fn prompt_move_selection(&mut self, count: usize, delta: isize);

    fn prompt_cancel(&mut self);
    fn prompt_abort(&mut self);
    fn prompt_commit(&mut self);
    fn prompt_enter_blocked(&self) -> bool {
        false
    }
    fn prompt_complete(&mut self);

    fn prompt_last_command(&self) -> LastCommand;
    fn prompt_set_last_command(&mut self, command: LastCommand);
    fn prompt_reset_dabbrev(&mut self);
    fn prompt_reset_history_navigation(&mut self);

    fn prompt_insert(&mut self, c: char);
    fn prompt_insert_str(&mut self, text: &str);
    fn prompt_delete_backward(&mut self);
    fn prompt_delete_forward(&mut self);
    fn prompt_move_cursor(&mut self, delta: isize);
    fn prompt_cursor_start(&mut self);
    fn prompt_cursor_end(&mut self);
    fn prompt_backward_word(&mut self);
    fn prompt_forward_word(&mut self);
    fn prompt_upcase_word(&mut self);
    fn prompt_downcase_word(&mut self);
    fn prompt_capitalize_word(&mut self);
    fn prompt_transpose_chars(&mut self);
    fn prompt_transpose_words(&mut self);
    fn prompt_backward_kill_word(&mut self, prev: LastCommand);
    fn prompt_kill_word(&mut self, prev: LastCommand);
    fn prompt_kill_line(&mut self, prev: LastCommand);
    fn prompt_set_mark(&mut self);
    fn prompt_kill_region(&mut self, prev: LastCommand);
    fn prompt_copy_region(&mut self, prev: LastCommand);
    fn prompt_yank(&mut self);
    fn prompt_yank_pop(&mut self, prev: LastCommand);
    fn prompt_history_prev(&mut self);
    fn prompt_history_next(&mut self);
    fn prompt_dabbrev_expand(&mut self);
    fn prompt_dabbrev_complete(&mut self) {}
    fn prompt_recenter(&mut self) {}
    fn prompt_exchange_point_and_mark(&mut self);
}

/// Route one key to an active prompt.
pub fn handle_key<H: PromptHost + ?Sized>(host: &mut H, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    if host.prompt_take_quoted() {
        match key.code {
            KeyCode::Char(c) => host.prompt_insert(c),
            KeyCode::Tab => host.prompt_insert('\t'),
            _ => {}
        }
        return;
    }
    if host.prompt_cx() {
        host.prompt_set_cx(false);
        if key.code == KeyCode::Esc {
            host.prompt_cancel();
        } else if ctrl && key.code == KeyCode::Char('x') {
            host.prompt_exchange_point_and_mark();
        }
        return;
    }
    if ctrl && key.code == KeyCode::Char('x') {
        host.prompt_set_cx(true);
        return;
    }
    match key.code {
        KeyCode::Esc => {
            host.prompt_cancel();
            return;
        }
        KeyCode::Char('c') if ctrl => {
            host.prompt_cancel();
            return;
        }
        KeyCode::Enter => {
            if !host.prompt_enter_blocked() {
                host.prompt_commit();
            }
            return;
        }
        KeyCode::Tab => {
            host.prompt_complete();
            return;
        }
        _ => {}
    }

    let count = host.prompt_candidate_count();
    let action = keymap::translate(key);
    if action != Action::DabbrevExpand {
        host.prompt_reset_dabbrev();
    }
    if !matches!(action, Action::HistoryPrev | Action::HistoryNext) {
        host.prompt_reset_history_navigation();
    }
    let prev = host.prompt_last_command();
    host.prompt_set_last_command(LastCommand::Other);

    use Action::*;
    match action {
        Abort => host.prompt_abort(),
        SelfInsert(c) => host.prompt_insert(c),
        DeleteBackward => host.prompt_delete_backward(),
        DeleteForward => host.prompt_delete_forward(),
        BackwardChar => host.prompt_move_cursor(-1),
        ForwardChar => host.prompt_move_cursor(1),
        BeginningOfLine | BeginningOfBuffer => host.prompt_cursor_start(),
        EndOfLine | EndOfBuffer => host.prompt_cursor_end(),
        BackwardWord => host.prompt_backward_word(),
        ForwardWord => host.prompt_forward_word(),
        UpcaseWord => host.prompt_upcase_word(),
        DowncaseWord => host.prompt_downcase_word(),
        CapitalizeWord => host.prompt_capitalize_word(),
        TransposeChars => host.prompt_transpose_chars(),
        TransposeWords => host.prompt_transpose_words(),
        DabbrevExpand => host.prompt_dabbrev_expand(),
        DabbrevComplete => host.prompt_dabbrev_complete(),
        BackwardKillWord => host.prompt_backward_kill_word(prev),
        KillWord => host.prompt_kill_word(prev),
        KillLine => host.prompt_kill_line(prev),
        SetMark => host.prompt_set_mark(),
        KillRegion => host.prompt_kill_region(prev),
        CopyRegion => host.prompt_copy_region(prev),
        Yank => host.prompt_yank(),
        YankPop => host.prompt_yank_pop(prev),
        QuotedInsert => {
            host.prompt_set_quoted(true);
            host.prompt_start_echo("C-q-");
        }
        PrevLine => host.prompt_move_selection(count, -1),
        NextLine => host.prompt_move_selection(count, 1),
        HistoryPrev => host.prompt_history_prev(),
        HistoryNext => host.prompt_history_next(),
        Recenter => host.prompt_recenter(),
        _ => {}
    }
}

/// The shared, editable state of an active minibuffer prompt.
#[derive(Debug, Clone)]
pub struct PromptEdit<K> {
    pub kind: K,
    pub input: String,
    pub cursor: usize,
    pub selected: Option<usize>,
    pub candidates: Vec<String>,
    pub mark: Option<usize>,
    pub last_yank: Option<(usize, usize)>,
    pub cx: bool,
}

impl<K> PromptEdit<K> {
    pub fn new(kind: K) -> Self {
        PromptEdit {
            kind,
            input: String::new(),
            cursor: 0,
            selected: None,
            candidates: Vec::new(),
            mark: None,
            last_yank: None,
            cx: false,
        }
    }

    pub fn with_input(kind: K, input: String) -> Self {
        let cursor = input.chars().count();
        PromptEdit {
            kind,
            input,
            cursor,
            selected: None,
            candidates: Vec::new(),
            mark: None,
            last_yank: None,
            cx: false,
        }
    }

    pub fn insert_char(&mut self, c: char) -> bool {
        let mut buf = [0u8; 4];
        self.insert_str(c.encode_utf8(&mut buf));
        true
    }

    pub fn insert_str(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        insert(&mut self.input, &mut self.cursor, &mut self.mark, text);
        self.reset_selection();
        true
    }

    pub fn delete_backward(&mut self) -> bool {
        let removed = delete_backward(&mut self.input, &mut self.cursor, &mut self.mark);
        if removed.is_some() {
            self.reset_selection();
        }
        removed.is_some()
    }

    pub fn delete_forward(&mut self) -> bool {
        let removed = delete_forward(&mut self.input, &mut self.cursor, &mut self.mark);
        if removed.is_some() {
            self.reset_selection();
        }
        removed.is_some()
    }

    pub fn move_cursor(&mut self, delta: isize) {
        move_cursor(&self.input, &mut self.cursor, delta);
    }

    pub fn cursor_start(&mut self) {
        cursor_start(&mut self.cursor);
    }

    pub fn cursor_end(&mut self) {
        cursor_end(&self.input, &mut self.cursor);
    }

    pub fn forward_word(&mut self) {
        forward_word(&self.input, &mut self.cursor);
    }

    pub fn backward_word(&mut self) {
        backward_word(&self.input, &mut self.cursor);
    }

    pub fn transpose_chars(&mut self) -> bool {
        let changed = transpose_chars(&mut self.input, &mut self.cursor);
        if changed {
            self.reset_selection();
        }
        changed
    }

    pub fn transpose_words(&mut self) -> bool {
        let changed = transpose_words(&mut self.input, &mut self.cursor);
        if changed {
            self.reset_selection();
        }
        changed
    }

    pub fn case_word(&mut self, up: bool) -> bool {
        let changed = case_word(&mut self.input, &mut self.cursor, &mut self.mark, up);
        if changed.is_some() {
            self.reset_selection();
        }
        changed.is_some()
    }

    pub fn capitalize_word(&mut self) -> bool {
        let changed = capitalize_word(&mut self.input, &mut self.cursor, &mut self.mark);
        if changed.is_some() {
            self.reset_selection();
        }
        changed.is_some()
    }

    pub fn kill_line(&mut self) -> Option<String> {
        let killed = kill_line(&mut self.input, &mut self.cursor, &mut self.mark);
        if killed.is_some() {
            self.reset_selection();
        }
        killed
    }

    pub fn backward_kill_word(&mut self) -> Option<String> {
        let killed = backward_kill_word(&mut self.input, &mut self.cursor, &mut self.mark);
        if killed.is_some() {
            self.reset_selection();
        }
        killed
    }

    pub fn kill_word(&mut self) -> Option<String> {
        let killed = kill_word(&mut self.input, &mut self.cursor, &mut self.mark);
        if killed.is_some() {
            self.reset_selection();
        }
        killed
    }

    pub fn kill_region(&mut self) -> Option<String> {
        let killed = kill_region(&mut self.input, &mut self.cursor, &mut self.mark);
        if killed.is_some() {
            self.reset_selection();
        }
        killed
    }

    pub fn copy_region(&self) -> Option<String> {
        copy_region(&self.input, self.cursor, self.mark)
    }

    pub fn set_mark(&mut self) {
        set_mark(&mut self.mark, self.cursor);
    }

    pub fn exchange_point_and_mark(&mut self) -> bool {
        exchange_point_and_mark(&mut self.cursor, &mut self.mark)
    }

    pub fn yank(&mut self, text: &str) -> (usize, usize) {
        let start = self.cursor.min(self.input.chars().count());
        insert(&mut self.input, &mut self.cursor, &mut self.mark, text);
        let end = start + text.chars().count();
        self.last_yank = Some((start, end));
        self.reset_selection();
        (start, end)
    }

    pub fn yank_pop(&mut self, text: &str) -> Option<(usize, usize)> {
        let (start, end) = self.last_yank?;
        let (start, end) = replace_range(&mut self.input, start, end, text);
        self.cursor = end;
        self.last_yank = Some((start, end));
        self.mark = None;
        self.reset_selection();
        Some((start, end))
    }

    pub fn move_selection(&mut self, count: usize, delta: isize) {
        if count == 0 {
            self.selected = None;
            return;
        }
        let last = count - 1;
        let next = match self.selected {
            None => {
                if delta < 0 {
                    last
                } else {
                    0
                }
            }
            Some(selected) => (selected as isize + delta).clamp(0, last as isize) as usize,
        };
        self.selected = Some(next);
    }

    pub fn selected_index(&self, count: usize) -> usize {
        self.selected.unwrap_or(0).min(count.saturating_sub(1))
    }

    pub fn reset_selection(&mut self) {
        self.selected = None;
    }

    pub fn set_input(&mut self, text: &str) {
        self.input = text.to_string();
        self.cursor = self.input.chars().count();
        self.reset_selection();
    }

    /// Replace the typed text with a completion and move the cursor to its end.
    pub fn apply_completion(&mut self, completion: &str) {
        self.input = completion.to_string();
        self.cursor = completion.chars().count();
        self.selected = None;
    }

    pub fn clear(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.selected = None;
        self.candidates.clear();
        self.mark = None;
        self.last_yank = None;
        self.cx = false;
    }
}

/// Trim a completion list to the visible rows around `selected`, keeping the
/// highlight centered until it reaches either end of the list. The returned
/// selection is an index into the trimmed list; `usize::MAX` means none.
pub fn visible_candidates(candidates: Vec<String>, selected: usize) -> (Vec<String>, usize) {
    if candidates.len() <= PROMPT_CANDIDATE_ROWS {
        return (candidates, selected);
    }
    let index = (selected != usize::MAX && selected < candidates.len()).then_some(selected);
    let offset = index
        .map(|i| {
            i.saturating_sub(PROMPT_CANDIDATE_ROWS / 2)
                .min(candidates.len() - PROMPT_CANDIDATE_ROWS)
        })
        .unwrap_or(0);
    let selected = index.map(|i| i - offset).unwrap_or(usize::MAX);
    (
        candidates[offset..offset + PROMPT_CANDIDATE_ROWS].to_vec(),
        selected,
    )
}

/// Format an active prompt as `(prompt line, cursor column, candidates,
/// selected index)`.
pub fn view<K>(
    prefix: &str,
    edit: &PromptEdit<K>,
    candidates: Vec<String>,
    selected: usize,
) -> (String, usize, Vec<String>, usize) {
    (
        format!("{prefix}{}", edit.input),
        prefix.chars().count() + edit.cursor,
        candidates,
        selected,
    )
}

/// The mark and point as an ordered, non-empty character range.
pub fn region(mark: Option<usize>, cursor: usize) -> Option<(usize, usize)> {
    let mark = mark?;
    Some(if mark <= cursor {
        (mark, cursor)
    } else {
        (cursor, mark)
    })
}

/// Set the prompt mark at the cursor.
pub fn set_mark(mark: &mut Option<usize>, cursor: usize) {
    *mark = Some(cursor);
}

pub fn insert(input: &mut String, cursor: &mut usize, mark: &mut Option<usize>, text: &str) {
    if text.is_empty() {
        return;
    }
    let idx = (*cursor).min(input.chars().count());
    input.insert_str(char_to_byte(input, idx), text);
    let len = text.chars().count();
    *cursor = idx + len;
    adjust_mark_insert(mark, idx, len);
}

pub fn delete_backward(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<(usize, usize)> {
    if *cursor == 0 {
        return None;
    }
    let start = *cursor - 1;
    let end = *cursor;
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    input.replace_range(from..to, "");
    *cursor = start;
    adjust_mark_delete(mark, start, end);
    Some((start, end))
}

pub fn delete_forward(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<(usize, usize)> {
    if *cursor >= input.chars().count() {
        return None;
    }
    let start = *cursor;
    let end = *cursor + 1;
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    input.replace_range(from..to, "");
    adjust_mark_delete(mark, start, end);
    Some((start, end))
}

pub fn move_cursor(input: &str, cursor: &mut usize, delta: isize) {
    let len = input.chars().count();
    *cursor = (*cursor as isize + delta).clamp(0, len as isize) as usize;
}

pub fn cursor_start(cursor: &mut usize) {
    *cursor = 0;
}

pub fn cursor_end(input: &str, cursor: &mut usize) {
    *cursor = input.chars().count();
}

pub fn forward_word(input: &str, cursor: &mut usize) {
    *cursor = word_forward(input, *cursor);
}

pub fn backward_word(input: &str, cursor: &mut usize) {
    *cursor = word_backward(input, *cursor);
}

pub fn transpose_chars(input: &mut String, cursor: &mut usize) -> bool {
    let mut chars: Vec<char> = input.chars().collect();
    let Some(new_cursor) = crate::buffer::transpose_chars_at(&mut chars, *cursor) else {
        return false;
    };
    *input = chars.into_iter().collect();
    *cursor = new_cursor;
    true
}

pub fn transpose_words(input: &mut String, cursor: &mut usize) -> bool {
    let mut chars: Vec<char> = input.chars().collect();
    let Some(new_cursor) = crate::buffer::transpose_words_at(&mut chars, *cursor) else {
        return false;
    };
    *input = chars.into_iter().collect();
    *cursor = new_cursor;
    true
}

/// Change the case of the word after the cursor, moving the cursor past it.
/// Returns the replaced range and its new length.
pub fn case_word(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
    up: bool,
) -> Option<(usize, usize, usize)> {
    let transform = |c: char| {
        if up {
            c.to_uppercase().collect::<String>()
        } else {
            c.to_lowercase().collect::<String>()
        }
    };
    case_word_with(input, cursor, mark, transform)
}

/// Capitalize the word after the cursor, moving the cursor past it.
pub fn capitalize_word(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<(usize, usize, usize)> {
    let first = std::cell::Cell::new(true);
    case_word_with(input, cursor, mark, move |c| {
        if first.replace(false) {
            c.to_uppercase().collect::<String>()
        } else {
            c.to_lowercase().collect::<String>()
        }
    })
}

fn case_word_with(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
    transform: impl Fn(char) -> String,
) -> Option<(usize, usize, usize)> {
    let chars: Vec<char> = input.chars().collect();
    let mut start = (*cursor).min(chars.len());
    while start < chars.len() && !is_word_char(chars[start]) {
        start += 1;
    }
    if start == chars.len() {
        *cursor = start;
        return None;
    }
    let mut end = start;
    while end < chars.len() && is_word_char(chars[end]) {
        end += 1;
    }
    let changed: String = chars[start..end].iter().map(|c| transform(*c)).collect();
    let new_len = changed.chars().count();
    let mut out: Vec<char> = chars[..start].to_vec();
    out.extend(changed.chars());
    out.extend_from_slice(&chars[end..]);
    *input = out.into_iter().collect();
    *cursor = start + new_len;
    adjust_mark_replace(mark, start, end, new_len);
    Some((start, end, new_len))
}

/// Kill from the cursor to the end of the input (`C-k`).
pub fn kill_line(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<String> {
    let start = (*cursor).min(input.chars().count());
    let at = char_to_byte(input, start);
    let killed = input[at..].to_string();
    if killed.is_empty() {
        return None;
    }
    input.truncate(at);
    adjust_mark_delete(mark, start, start + killed.chars().count());
    Some(killed)
}

/// Kill the word before the cursor (`M-DEL`).
pub fn backward_kill_word(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<String> {
    let end = (*cursor).min(input.chars().count());
    let start = word_backward(input, end);
    if start == end {
        return None;
    }
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    let text = input[from..to].to_string();
    input.replace_range(from..to, "");
    *cursor = start;
    adjust_mark_delete(mark, start, end);
    Some(text)
}

/// Kill from the cursor to the end of the next word (`M-d`).
pub fn kill_word(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<String> {
    let start = (*cursor).min(input.chars().count());
    let end = word_forward(input, start);
    if start == end {
        return None;
    }
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    let text = input[from..to].to_string();
    input.replace_range(from..to, "");
    adjust_mark_delete(mark, start, end);
    Some(text)
}

/// Kill the marked region, clearing the mark.
pub fn kill_region(
    input: &mut String,
    cursor: &mut usize,
    mark: &mut Option<usize>,
) -> Option<String> {
    let (start, end) = region(*mark, *cursor)?;
    if start == end {
        return None;
    }
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    let text = input[from..to].to_string();
    input.replace_range(from..to, "");
    *cursor = start;
    *mark = None;
    Some(text)
}

/// Save the marked region without deleting it.
pub fn copy_region(input: &str, cursor: usize, mark: Option<usize>) -> Option<String> {
    let (start, end) = region(mark, cursor)?;
    if start == end {
        return None;
    }
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    Some(input[from..to].to_string())
}

/// Swap point and mark.
pub fn exchange_point_and_mark(cursor: &mut usize, mark: &mut Option<usize>) -> bool {
    let Some(old_mark) = *mark else {
        return false;
    };
    *mark = Some(*cursor);
    *cursor = old_mark;
    true
}

/// Replace `[start, end)` with `text`, returning the inserted range.
pub fn replace_range(input: &mut String, start: usize, end: usize, text: &str) -> (usize, usize) {
    let from = char_to_byte(input, start);
    let to = char_to_byte(input, end);
    input.replace_range(from..to, text);
    let new_end = start + text.chars().count();
    (start, new_end)
}

pub fn adjust_mark_insert(mark: &mut Option<usize>, at: usize, len: usize) {
    if let Some(mark) = mark {
        if *mark >= at {
            *mark += len;
        }
    }
}

pub fn adjust_mark_delete(mark: &mut Option<usize>, start: usize, end: usize) {
    if let Some(m) = *mark {
        *mark = Some(if m <= start {
            m
        } else if m <= end {
            start
        } else {
            m - (end - start)
        });
    }
}

pub fn adjust_mark_replace(mark: &mut Option<usize>, start: usize, end: usize, new_len: usize) {
    if let Some(m) = *mark {
        *mark = Some(if m <= start {
            m
        } else if m >= end {
            m - (end - start) + new_len
        } else {
            start + new_len.min(m - start)
        });
    }
}

/// The next word boundary at or after `start`.
pub fn word_forward(input: &str, start: usize) -> usize {
    let chars: Vec<char> = input.chars().collect();
    let mut i = start.min(chars.len());
    while i < chars.len() && !is_word_char(chars[i]) {
        i += 1;
    }
    while i < chars.len() && is_word_char(chars[i]) {
        i += 1;
    }
    i
}

/// The previous word boundary at or before `start`.
pub fn word_backward(input: &str, start: usize) -> usize {
    let chars: Vec<char> = input.chars().collect();
    let mut i = start.min(chars.len());
    while i > 0 && !is_word_char(chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word_char(chars[i - 1]) {
        i -= 1;
    }
    i
}

pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte offset of character index `idx` in `s`.
pub fn char_to_byte(s: &str, idx: usize) -> usize {
    s.char_indices()
        .nth(idx)
        .map(|(byte, _)| byte)
        .unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(text: &str) -> (String, usize, Option<usize>) {
        (text.to_string(), text.chars().count(), None)
    }

    #[test]
    fn insert_and_delete_adjust_the_mark() {
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "hello");
        assert_eq!(input, "hello");
        assert_eq!(cursor, 5);
        set_mark(&mut mark, 2);
        move_cursor(&input, &mut cursor, -3);
        insert(&mut input, &mut cursor, &mut mark, "X");
        assert_eq!(input, "heXllo");
        assert_eq!(mark, Some(3));
        delete_backward(&mut input, &mut cursor, &mut mark);
        assert_eq!(input, "hello");
        assert_eq!(mark, Some(2));
    }

    #[test]
    fn word_motion_and_case() {
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "hello world");
        cursor_start(&mut cursor);
        case_word(&mut input, &mut cursor, &mut mark, true).unwrap();
        assert_eq!(input, "HELLO world");
        assert_eq!(cursor, 5);
        backward_word(&input, &mut cursor);
        assert_eq!(cursor, 0);
        forward_word(&input, &mut cursor);
        assert_eq!(cursor, 5);
    }

    #[test]
    fn kill_and_yank_region() {
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "abcdef");
        set_mark(&mut mark, 2);
        cursor_start(&mut cursor);
        move_cursor(&input, &mut cursor, 4);
        let killed = kill_region(&mut input, &mut cursor, &mut mark).unwrap();
        assert_eq!(killed, "cd");
        assert_eq!(input, "abef");
        assert_eq!(cursor, 2);
        assert_eq!(mark, None);
    }

    #[test]
    fn kill_word_forward_and_backward() {
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "one two three");
        cursor_start(&mut cursor);
        let killed = kill_word(&mut input, &mut cursor, &mut mark).unwrap();
        assert_eq!(killed, "one");
        assert_eq!(input, " two three");
        cursor_end(&input, &mut cursor);
        let killed = backward_kill_word(&mut input, &mut cursor, &mut mark).unwrap();
        assert_eq!(killed, "three");
        assert_eq!(input, " two ");
    }

    #[test]
    fn transpose_functions_round_trip() {
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "teh");
        assert!(transpose_chars(&mut input, &mut cursor));
        assert_eq!(input, "the");
        let (mut input, mut cursor, mut mark) = prompt("");
        insert(&mut input, &mut cursor, &mut mark, "hello world");
        assert!(transpose_words(&mut input, &mut cursor));
        assert_eq!(input, "world hello");
    }

    #[test]
    fn visible_candidates_centers_and_clamps_the_selection() {
        let all: Vec<String> = (0..12).map(|i| format!("c{i}")).collect();

        let (shown, selected) = visible_candidates(all.clone(), 0);
        assert_eq!(shown, all[0..PROMPT_CANDIDATE_ROWS]);
        assert_eq!(selected, 0);

        let (shown, selected) = visible_candidates(all.clone(), 6);
        assert_eq!(shown, all[4..9]);
        assert_eq!(selected, 2);

        let (shown, selected) = visible_candidates(all.clone(), 11);
        assert_eq!(shown, all[7..12]);
        assert_eq!(selected, 4);

        let (shown, selected) = visible_candidates(all, usize::MAX);
        assert_eq!(shown.len(), PROMPT_CANDIDATE_ROWS);
        assert_eq!(selected, usize::MAX);
    }
}
