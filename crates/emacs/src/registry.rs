//! Buffer-list ordering and removal helpers.

/// A buffer with a visit stamp for recency ordering.
pub trait VisitOrder {
    fn last_visited(&self) -> u64;
}

/// A buffer with a display name.
pub trait Named {
    fn name(&self) -> &str;
}

/// The host state shared by buffer switching and killing.
pub trait BufferHost {
    /// Program-specific data carried from `prepare_kill` to `after_remove`.
    type KillData;

    fn buffer_count(&self) -> usize;
    fn current_index(&self) -> usize;
    fn set_current_index(&mut self, idx: usize);
    fn previous_index(&self) -> usize;
    fn set_previous_index(&mut self, idx: usize);
    fn next_visit_stamp(&mut self) -> u64;
    fn set_last_visited(&mut self, idx: usize, stamp: u64);

    fn before_switch(&mut self, old: usize, new: usize);
    fn after_switch(&mut self, old: usize, new: usize);

    /// Whether switching to the already-current buffer is a complete no-op.
    fn revisiting_current_is_noop(&self) -> bool {
        false
    }

    /// Validate a kill and collect app-specific data. `Err` is shown in the
    /// echo area and aborts the kill.
    fn prepare_kill(&mut self, _idx: usize) -> Result<Self::KillData, String> {
        Err("Cannot kill this buffer".to_string())
    }

    fn set_message(&mut self, _message: String) {}

    fn before_remove(&mut self, _idx: usize, _data: &Self::KillData) {}
    fn remove_entry(&mut self, _idx: usize);
    fn after_remove(&mut self, _idx: usize, _data: Self::KillData);
}

/// Switch to buffer `idx`, updating visit order and running the host hooks.
pub fn switch_to<H: BufferHost + ?Sized>(host: &mut H, idx: usize) {
    if idx >= host.buffer_count() {
        return;
    }
    let old = host.current_index();
    if old == idx && host.revisiting_current_is_noop() {
        return;
    }
    if old != idx {
        host.before_switch(old, idx);
        host.set_previous_index(old);
    }
    host.set_current_index(idx);
    let stamp = host.next_visit_stamp();
    host.set_last_visited(idx, stamp);
    host.after_switch(old, idx);
}

/// Kill buffer `idx` through the host hooks. Returns false when the host
/// refused the kill.
pub fn kill_buffer<H: BufferHost + ?Sized>(host: &mut H, idx: usize) -> bool {
    if idx >= host.buffer_count() {
        return false;
    }
    let data = match host.prepare_kill(idx) {
        Ok(data) => data,
        Err(message) => {
            host.set_message(message);
            return false;
        }
    };
    host.before_remove(idx, &data);
    host.remove_entry(idx);
    host.after_remove(idx, data);
    true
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

/// Buffers whose names contain `input` (case-insensitive), most recently
/// visited first. `include_current` keeps the current buffer in the list.
pub fn buffer_candidates<T: Named + VisitOrder>(
    entries: &[T],
    current: usize,
    include_current: bool,
    input: &str,
    limit: usize,
) -> Vec<usize> {
    buffer_candidates_where(entries, current, include_current, input, limit, |_| true)
}

/// Like [`buffer_candidates`], but only considers indices accepted by
/// `visible`.
pub fn buffer_candidates_where<T: Named + VisitOrder>(
    entries: &[T],
    current: usize,
    include_current: bool,
    input: &str,
    limit: usize,
    visible: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let needle = input.to_lowercase();
    let mut candidates: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(i, entry)| {
            visible(*i)
                && (include_current || *i != current)
                && (needle.is_empty() || entry.name().to_lowercase().contains(&needle))
        })
        .map(|(i, _)| i)
        .collect();
    candidates.sort_by_key(|&i| std::cmp::Reverse(entries[i].last_visited()));
    candidates.truncate(limit);
    candidates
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

    #[test]
    fn candidates_match_substrings_and_recent_order() {
        let entries = entries();
        assert_eq!(buffer_candidates(&entries, 0, false, "", 5), vec![2, 1]);
        assert_eq!(buffer_candidates(&entries, 0, true, "", 2), vec![2, 1]);
        assert_eq!(buffer_candidates(&entries, 0, true, "B", 5), vec![2]);
    }
}
