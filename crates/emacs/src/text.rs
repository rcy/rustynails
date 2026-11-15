//! Small text formatting helpers.

/// A one-line, length-limited rendering of text for the echo area.
pub fn snippet(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > 40 {
        joined.chars().take(40).collect::<String>() + "."
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_single_line_and_limited() {
        assert_eq!(snippet("a\nb   c"), "a b c");
        let long = "x".repeat(100);
        assert!(snippet(&long).chars().count() <= 41);
    }
}
