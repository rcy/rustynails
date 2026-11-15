//! Program-independent text-editing commands.

use crate::buffer::Buffer;
use crate::keymap::Action;

/// The result of a shared editing command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditOutcome {
    /// The command is not handled here; the program should try its own arms.
    Unhandled,
    /// The command ran.
    Handled,
    /// The buffer refused an edit (read-only, or an IRC scrollback line).
    ReadOnly,
    /// A kill command produced text; the program should add it to the kill
    /// ring and mirror it to the clipboard.
    Kill(String),
    /// `Undo` ran (or had nothing to undo).
    Undo(bool),
    /// `Redo` ran (or had nothing to redo).
    Redo(bool),
}

/// Run a shared text-editing command. `n` is the signed numeric argument.
pub fn perform(action: Action, n: i32, buffer: &mut Buffer) -> EditOutcome {
    use Action::*;
    match action {
        SelfInsert(c) => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            for _ in 0..n.max(0) {
                buffer.insert_char(c);
            }
            EditOutcome::Handled
        }
        ForwardChar => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.forward_char();
                } else {
                    buffer.backward_char();
                }
            }
            EditOutcome::Handled
        }
        BackwardChar => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.backward_char();
                } else {
                    buffer.forward_char();
                }
            }
            EditOutcome::Handled
        }
        NextLine => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.next_line();
                } else {
                    buffer.prev_line();
                }
            }
            EditOutcome::Handled
        }
        PrevLine => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.prev_line();
                } else {
                    buffer.next_line();
                }
            }
            EditOutcome::Handled
        }
        BeginningOfLine => {
            buffer.beginning_of_line();
            EditOutcome::Handled
        }
        EndOfLine => {
            buffer.end_of_line();
            EditOutcome::Handled
        }
        ForwardWord => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.forward_word();
                } else {
                    buffer.backward_word();
                }
            }
            EditOutcome::Handled
        }
        BackwardWord => {
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.backward_word();
                } else {
                    buffer.forward_word();
                }
            }
            EditOutcome::Handled
        }
        BeginningOfBuffer => {
            buffer.beginning_of_buffer();
            EditOutcome::Handled
        }
        EndOfBuffer => {
            buffer.end_of_buffer();
            EditOutcome::Handled
        }
        UpcaseWord | DowncaseWord | CapitalizeWord => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            for _ in 0..n.abs() {
                match (n >= 0, action) {
                    (true, UpcaseWord) => buffer.upcase_word(),
                    (true, DowncaseWord) => buffer.downcase_word(),
                    (true, CapitalizeWord) => buffer.capitalize_word(),
                    (false, UpcaseWord) => buffer.backward_upcase_word(),
                    (false, DowncaseWord) => buffer.backward_downcase_word(),
                    (false, CapitalizeWord) => buffer.backward_capitalize_word(),
                    _ => {}
                }
            }
            EditOutcome::Handled
        }
        TransposeChars => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            buffer.transpose_chars();
            EditOutcome::Handled
        }
        TransposeWords => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            buffer.transpose_words();
            EditOutcome::Handled
        }
        DeleteBackward => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.delete_backward();
                } else {
                    buffer.delete_forward();
                }
            }
            EditOutcome::Handled
        }
        DeleteForward => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            for _ in 0..n.abs() {
                if n >= 0 {
                    buffer.delete_forward();
                } else {
                    buffer.delete_backward();
                }
            }
            EditOutcome::Handled
        }
        BackwardKillWord => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            EditOutcome::Kill(buffer.backward_kill_word())
        }
        KillWord => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            EditOutcome::Kill(buffer.kill_word())
        }
        KillLine => {
            if !buffer.editable() {
                return EditOutcome::ReadOnly;
            }
            EditOutcome::Kill(buffer.kill_line())
        }
        Undo => EditOutcome::Undo(buffer.undo()),
        Redo => EditOutcome::Redo(buffer.redo()),
        _ => EditOutcome::Unhandled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{Line, Pos};

    fn buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::read_only_from(text.split('\n').map(Line::plain).collect());
        buffer.set_read_only(false);
        buffer
    }

    #[test]
    fn motions_honor_the_argument() {
        let mut b = buffer("abcdef");
        assert_eq!(
            perform(Action::ForwardChar, 3, &mut b),
            EditOutcome::Handled
        );
        assert_eq!(b.point(), Pos::new(0, 3));
        perform(Action::BackwardChar, 2, &mut b);
        assert_eq!(b.point(), Pos::new(0, 1));
    }

    #[test]
    fn case_and_delete_commands() {
        let mut b = buffer("hello world");
        b.beginning_of_buffer();
        perform(Action::UpcaseWord, 1, &mut b);
        assert_eq!(b.line_text(0), "HELLO world");
        b.end_of_buffer();
        perform(Action::DeleteBackward, 6, &mut b);
        assert_eq!(b.line_text(0), "HELLO");
    }

    #[test]
    fn kill_returns_the_text() {
        let mut b = buffer("hello world");
        assert_eq!(
            perform(Action::KillLine, 1, &mut b),
            EditOutcome::Kill("hello world".to_string())
        );
        assert_eq!(b.line_text(0), "");
    }

    #[test]
    fn read_only_is_reported() {
        let mut b = Buffer::read_only_from(vec![Line::plain("abc")]);
        assert_eq!(
            perform(Action::SelfInsert('x'), 1, &mut b),
            EditOutcome::ReadOnly
        );
    }
}
