//! Spell checking with an embedded Hunspell dictionary.

use std::collections::HashSet;

use crate::buffer::{Line, Pos};

const AFF: &str = include_str!("../assets/en_US/en_US.aff");
const DIC: &str = include_str!("../assets/en_US/en_US.dic");

/// The dictionary name shown in the `*Choices*` mode line.
pub const DICTIONARY_NAME: &str = "en_US";

/// The echo-area hint shown while the choices are open.
pub const INSTRUCTIONS: &str =
    "C-h or ? for more options; SPC to leave unchanged, Character to replace word";

/// A word located in a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTarget {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub word: String,
}

impl WordTarget {
    pub fn start_pos(&self) -> Pos {
        Pos::new(self.row, self.start)
    }

    pub fn end_pos(&self) -> Pos {
        Pos::new(self.row, self.end)
    }
}

/// The built-in spell checker.
pub struct Checker {
    dictionary: spellbook::Dictionary,
    accepted: HashSet<String>,
}

impl Checker {
    /// Load the embedded dictionary.
    pub fn new() -> Result<Self, String> {
        let dictionary = spellbook::Dictionary::new(AFF, DIC).map_err(|err| format!("{err:?}"))?;
        Ok(Checker {
            dictionary,
            accepted: HashSet::new(),
        })
    }

    /// Whether `word` is in the dictionary or has been accepted this session.
    pub fn check(&self, word: &str) -> bool {
        self.dictionary.check(word) || self.accepted.contains(word)
    }

    /// Up to `limit` suggestions for `word`.
    pub fn suggest(&self, word: &str, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        self.dictionary.suggest(word, &mut out);
        out.truncate(limit);
        out
    }

    /// Accept `word` for the rest of this program run.
    pub fn accept(&mut self, word: &str) {
        self.accepted.insert(word.to_string());
    }
}

/// An active M-$ choice session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellSession {
    /// The buffer containing the word being corrected.
    pub buffer: usize,
    /// Where the word starts and ends.
    pub target: WordTarget,
    /// The point to restore when the session exits with `x`.
    pub origin: Pos,
    /// Dictionary suggestions, most likely first.
    pub suggestions: Vec<String>,
    /// Whether the help text is showing in place of the choices.
    pub help: bool,
}

impl SpellSession {
    pub fn new(buffer: usize, target: WordTarget, origin: Pos, suggestions: Vec<String>) -> Self {
        SpellSession {
            buffer,
            target,
            origin,
            suggestions,
            help: false,
        }
    }

    /// The suggestion selected by a digit key.
    pub fn choice(&self, digit: char) -> Option<&str> {
        let index = digit.to_digit(10)? as usize;
        self.suggestions.get(index).map(String::as_str)
    }

    /// Lines shown in the `*Choices*` buffer.
    pub fn lines(&self, width: usize) -> Vec<Line> {
        if self.help {
            return wrap_plain(
                "Selections are:\n\
                 0-9  Replace the word with that choice.\n\
                 SPC  Accept the word this time.       a/A  Accept for this session.\n\
                 r    Replace with typed text.         ?    Show this help.\n\
                 x/X  Exit spell-checking.             q    Quit.",
                width,
            );
        }
        let choices = self
            .suggestions
            .iter()
            .take(10)
            .enumerate()
            .map(|(i, suggestion)| format!("({i}) {suggestion}"))
            .collect::<Vec<_>>()
            .join("  ");
        let text = if choices.is_empty() {
            "(no suggestions)".to_string()
        } else {
            choices
        };
        wrap_plain(&text, width)
    }

    /// The number of rows the choices pane needs, including its mode line.
    pub fn height(&self, width: usize) -> usize {
        self.lines(width).len() + 1
    }

    /// The mode-line detail for the `*Choices*` window.
    pub fn mode_line(&self) -> String {
        format!(" word: {}  dict: {DICTIONARY_NAME}", self.target.word)
    }
}

fn wrap_plain(text: &str, width: usize) -> Vec<Line> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let lines = Line::plain(paragraph).wrap(width.max(1));
        out.extend(
            lines
                .into_iter()
                .map(|line| Line::plain(line.text()).no_wrap()),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_checks_and_suggests() {
        let checker = Checker::new().unwrap();
        assert!(checker.check("hello"));
        assert!(checker.check("world"));
        assert!(!checker.check("helllo"));
        assert!(checker.suggest("helllo", 5).iter().any(|w| w == "hello"));
    }

    #[test]
    fn accepted_words_check_for_the_session() {
        let mut checker = Checker::new().unwrap();
        assert!(!checker.check("cricr"));
        checker.accept("cricr");
        assert!(checker.check("cricr"));
    }

    #[test]
    fn choices_are_numbered_and_capped() {
        let session = SpellSession::new(
            0,
            WordTarget {
                row: 0,
                start: 0,
                end: 3,
                word: "foo".to_string(),
            },
            Pos::new(0, 3),
            (0..12).map(|i| format!("word{i}")).collect(),
        );
        let text: String = session
            .lines(200)
            .iter()
            .map(|line| line.text())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(text.starts_with("(0) word0"));
        assert!(text.contains("(9) word9"));
        assert!(!text.contains("(10) word10"));
        assert_eq!(session.choice('3'), Some("word3"));
        assert_eq!(session.choice('x'), None);
    }
}
