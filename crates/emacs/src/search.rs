//! Incremental search (isearch) state for `C-s` / `C-r`.

use crate::buffer::Pos;

/// The direction isearch moves in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchDirection {
    #[default]
    Forward,
    Backward,
}

/// A snapshot of the search used to undo the last input item with `DEL`,
/// like Emacs' `isearch-cmds` stack.
#[derive(Debug, Clone)]
struct SearchState {
    query: String,
    direction: SearchDirection,
    point: Pos,
    match_end: Option<Pos>,
    failed: bool,
}

/// Incremental search state. The application consults this and the buffer to
/// move point and highlight matches.
#[derive(Debug, Clone, Default)]
pub struct Search {
    pub active: bool,
    pub query: String,
    pub direction: SearchDirection,
    pub origin: Option<Pos>,
    /// End (exclusive) of the current match, if there is one.
    pub match_end: Option<Pos>,
    pub failed: bool,
    /// The last accepted search string, reused by `C-s C-s` / `C-r C-r`.
    pub last_query: Option<String>,
    history: Vec<SearchState>,
}

/// Cap on the search undo stack so it cannot grow without bound.
const HISTORY_LIMIT: usize = 64;

impl Search {
    /// Begin a new search from `origin`.
    pub fn start(&mut self, direction: SearchDirection, origin: Pos) {
        self.active = true;
        self.query.clear();
        self.direction = direction;
        self.origin = Some(origin);
        self.match_end = None;
        self.failed = false;
        self.history.clear();
    }

    /// Record the current state and `point` before an input item, so `DEL`
    /// can undo it and restore the previous match position.
    pub fn remember(&mut self, point: Pos) {
        self.history.push(SearchState {
            query: self.query.clone(),
            direction: self.direction,
            point,
            match_end: self.match_end,
            failed: self.failed,
        });
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
    }

    /// Undo the last input item, returning the point to restore.
    pub fn undo(&mut self) -> Option<Pos> {
        let state = self.history.pop()?;
        self.query = state.query;
        self.direction = state.direction;
        self.match_end = state.match_end;
        self.failed = state.failed;
        Some(state.point)
    }

    /// Abandon the search, returning the position to restore (if any).
    pub fn cancel(&mut self) -> Option<Pos> {
        let origin = self.origin;
        self.reset();
        origin
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.query.clear();
        self.failed = false;
        self.origin = None;
        self.match_end = None;
        self.history.clear();
    }

    /// Keep the current position and end the search.
    pub fn accept(&mut self) {
        if !self.query.is_empty() {
            self.last_query = Some(self.query.clone());
        }
        self.active = false;
        self.query.clear();
        self.failed = false;
        self.origin = None;
        self.match_end = None;
        self.history.clear();
    }
}
