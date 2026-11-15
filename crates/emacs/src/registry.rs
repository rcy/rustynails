//! Buffer-list ordering and removal helpers.

/// A buffer with a visit stamp for recency ordering.
pub trait VisitOrder {
    fn last_visited(&self) -> u64;
}

/// A buffer with a display name.
pub trait Named {
    fn name(&self) -> &str;
}

/// The index a buffer has after `removed` is deleted from the buffer vector.
/// `None` means the index referred to the removed buffer.
pub fn index_after_removing(index: usize, removed: usize) -> Option<usize> {
    match index.cmp(&removed) {
        std::cmp::Ordering::Less => Some(index),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(index - 1),
    }
}

/// The most recently visited buffer other than `exclude`. Ties (buffers that
/// have never been visited) fall back to creation order.
pub fn most_recent_excluding<T: VisitOrder>(entries: &[T], exclude: usize) -> Option<usize> {
    entries
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != exclude)
        .max_by_key(|(i, entry)| (entry.last_visited(), std::cmp::Reverse(*i)))
        .map(|(i, _)| i)
}

/// The buffer to show after killing `idx`: the one the user came from,
/// falling back to the most recently visited buffer.
pub fn replacement_after_kill<T: VisitOrder>(
    entries: &[T],
    previous: usize,
    idx: usize,
) -> Option<usize> {
    if previous != idx && previous < entries.len() {
        return Some(previous);
    }
    most_recent_excluding(entries, idx)
}

/// The name of the buffer at `previous`, or the empty string.
pub fn previous_buffer_name<T: Named>(entries: &[T], previous: usize) -> String {
    entries
        .get(previous)
        .map(|entry| entry.name().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Entry {
        name: &'static str,
        visited: u64,
    }

    impl VisitOrder for Entry {
        fn last_visited(&self) -> u64 {
            self.visited
        }
    }

    impl Named for Entry {
        fn name(&self) -> &str {
            self.name
        }
    }

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                name: "scratch",
                visited: 0,
            },
            Entry {
                name: "a",
                visited: 3,
            },
            Entry {
                name: "b",
                visited: 5,
            },
        ]
    }

    #[test]
    fn shifts_indices_after_removal() {
        assert_eq!(index_after_removing(0, 1), Some(0));
        assert_eq!(index_after_removing(1, 1), None);
        assert_eq!(index_after_removing(2, 1), Some(1));
    }

    #[test]
    fn recency_ignores_the_excluded_entry() {
        assert_eq!(most_recent_excluding(&entries(), 2), Some(1));
        assert_eq!(replacement_after_kill(&entries(), 0, 2), Some(0));
        assert_eq!(previous_buffer_name(&entries(), 1), "a");
    }
}
