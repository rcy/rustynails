//! Delayed echo of incomplete key prefixes (`C-x-`, `C-c-`, `C-u`).

use std::time::{Duration, Instant};

/// A pending prefix hint and the time it becomes visible.
pub type PrefixEcho = Option<(String, Instant)>;

/// Arrange for `hint` to be shown once `delay` has elapsed.
pub fn arm(slot: &mut PrefixEcho, hint: &str, delay: Duration) {
    *slot = Some((hint.to_string(), Instant::now() + delay));
}

/// Show the pending hint if its deadline has passed, consuming it.
pub fn take_due(slot: &mut PrefixEcho, now: Instant) -> Option<String> {
    let (hint, deadline) = slot.as_ref()?;
    if *deadline <= now {
        let hint = hint.clone();
        *slot = None;
        Some(hint)
    } else {
        None
    }
}

/// When the pending hint is due, if one is armed.
pub fn deadline(slot: &PrefixEcho) -> Option<Instant> {
    slot.as_ref().map(|(_, deadline)| *deadline)
}

pub fn clear(slot: &mut PrefixEcho) {
    *slot = None;
}

pub fn is_pending(slot: &PrefixEcho) -> bool {
    slot.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_appears_when_due() {
        let mut slot = None;
        arm(&mut slot, "C-x-", Duration::from_secs(1));
        assert!(is_pending(&slot));
        assert_eq!(take_due(&mut slot, Instant::now()), None);
        assert_eq!(
            take_due(&mut slot, Instant::now() + Duration::from_secs(2)),
            Some("C-x-".to_string())
        );
        assert!(!is_pending(&slot));
    }

    #[test]
    fn clear_drops_the_hint() {
        let mut slot = None;
        arm(&mut slot, "C-c-", Duration::ZERO);
        clear(&mut slot);
        assert_eq!(take_due(&mut slot, Instant::now()), None);
    }
}
