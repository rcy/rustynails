//! Configuration shared by the programs.

use std::path::PathBuf;

use serde::Deserialize;

use crate::theme::Background;

/// The default per-platform configuration path for `project`/`file`.
pub fn default_path(project: &str, file: &str) -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("", "", project) {
        proj.config_dir().join(file)
    } else {
        PathBuf::from(file)
    }
}

/// The `[ui]` section common to every program. Each program's configuration
/// embeds this type, so unfamiliar fields are simply ignored.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// Which face variant to use: `"dark"` (default) or `"light"`.
    pub background: Background,
    /// Cursor foreground color (a name like `"black"` or `#rrggbb`).
    pub cursor_fg: String,
    /// Cursor background color.
    pub cursor_bg: String,
    /// Mirror kills/copies to the system clipboard via OSC 52.
    pub clipboard: bool,
    /// `rcirc`: timestamp format for chat lines.
    pub timestamp_format: String,
    /// `rcirc`: scrollback lines kept per buffer.
    pub scrollback_lines: usize,
    /// `rcirc`: word-wrap messages at this many columns (0 disables wrapping).
    pub fill_column: usize,
    /// `rcirc`: show buffers with pending activity in the terminal title.
    pub title_badge: bool,
    /// `diredrs`: list dotfiles, like `ls -a`.
    pub show_hidden: bool,
    /// `diredrs`: show file sizes in human-readable units (K, M, G).
    pub human_sizes: bool,
    /// `diredrs`: lines kept above and below point before the view scrolls
    /// (Emacs' `scroll-margin`).
    pub scroll_margin: usize,
    /// `diredrs`: delay in milliseconds before `M-g` shows window numbers.
    pub window_number_delay_ms: u64,
    /// `diredrs`: capture mouse events, including divider dragging.
    pub mouse: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        UiConfig {
            background: Background::Dark,
            cursor_fg: "black".to_string(),
            cursor_bg: "yellow".to_string(),
            clipboard: true,
            timestamp_format: "%H:%M".to_string(),
            scrollback_lines: 100_000,
            fill_column: 80,
            title_badge: true,
            show_hidden: true,
            human_sizes: true,
            scroll_margin: 1,
            window_number_delay_ms: 250,
            mouse: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_path_uses_the_file_name() {
        let path = default_path("rust-emacs-test", "test.toml");
        assert!(path.ends_with("test.toml"));
    }

    #[test]
    fn defaults_cover_both_programs() {
        let ui = UiConfig::default();
        assert_eq!(ui.background, Background::Dark);
        assert_eq!(ui.timestamp_format, "%H:%M");
        assert_eq!(ui.scrollback_lines, 100_000);
        assert_eq!(ui.fill_column, 80);
        assert!(ui.clipboard);
        assert!(ui.title_badge);
        assert!(ui.show_hidden);
        assert!(ui.human_sizes);
        assert_eq!(ui.scroll_margin, 1);
        assert_eq!(ui.window_number_delay_ms, 250);
        assert!(ui.mouse);
        assert_eq!(ui.cursor_fg, "black");
        assert_eq!(ui.cursor_bg, "yellow");
    }
}
