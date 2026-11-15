//! Minibuffer prompt editing.
//!
//! These functions implement the shared Emacs-style editing operations on a
//! prompt's input string and cursor, independent of what the prompt means.
//! Programs keep their own prompt kinds and decide what `RET` does.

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
pub fn replace_range(
    input: &mut String,
    start: usize,
    end: usize,
    text: &str,
) -> (usize, usize) {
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
}
