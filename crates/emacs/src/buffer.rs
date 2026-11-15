//! Buffer primitives shared by every program.
//!
//! The full buffer model is being merged here incrementally; for now this
//! module holds the position type used by search and the buffer model.

/// A position in a buffer: zero-based line (`row`) and character (`col`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub row: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(row: usize, col: usize) -> Self {
        Pos { row, col }
    }
}
