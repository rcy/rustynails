//! Standalone TOML configuration.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;

use crate::shell::ShellProgram;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub ui: UiConfig,
    pub spell: SpellConfig,
    pub shell: ShellConfig,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ShellConfig {
    /// The shell profile used by `M-!`: `"cmd"`, `"powershell"`, `"unix"`,
    /// or `"gitbash"`.
    pub program: ShellProgram,
}

pub use emacs::config::{SpellConfig, UiConfig};

/// Default configuration file contents written when none exists.
pub const TEMPLATE: &str = r##"# diredrs configuration

[ui]
background = "dark"     # or "light"
show_hidden = true      # list dotfiles, like ls -a
human_sizes = true      # sizes as K/M/G like ls -h; false for exact bytes
scroll_margin = 1       # lines kept above/below point before the view scrolls
window_number_delay_ms = 250  # M-g overlay delay in milliseconds
mouse = true            # capture mouse events for divider dragging
cursor_fg = "black"     # cursor text color (name or #rrggbb)
cursor_bg = "yellow"    # cursor background color
# GUI only: font family (installed name) and size; omit the family to use the
# embedded monospace font.
# font_family = "Cascadia Mono"
font_size_px = 18
window_width = 1100
window_height = 720

# Built-in spell-check dictionaries: en_US, en_GB. To use another language,
# download its Hunspell .aff and .dic files, put them in one directory as
# <language>.aff and <language>.dic, and set dictionary_dir to that directory.
[spell]
language = "en_US"
# dictionary_dir = "/path/to/dictionaries"

# Shell used by M-! (defaults to "powershell" on Windows, "unix" elsewhere).
# [shell]
# program = "powershell"  # "cmd", "powershell", "unix", or "gitbash"
"##;

impl Config {
    /// Load configuration from `path`, writing a template if it does not exist.
    pub fn load(path: &Path) -> Result<Config> {
        emacs::config::load_or_create(path, TEMPLATE)
    }
}

/// The default location of the configuration file for this platform.
pub fn default_path() -> PathBuf {
    emacs::config::default_path("diredrs", "diredrs.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use emacs::theme::Background;

    #[test]
    fn parses_template() {
        let cfg: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(cfg.ui.background, Background::Dark);
        assert!(cfg.ui.show_hidden);
        assert!(cfg.ui.human_sizes);
        assert_eq!(cfg.ui.scroll_margin, 1);
        assert_eq!(cfg.ui.window_number_delay_ms, 250);
        assert!(cfg.ui.mouse);
        assert_eq!(cfg.ui.cursor_fg, "black");
        assert_eq!(cfg.ui.cursor_bg, "yellow");
        assert_eq!(cfg.shell.program, default_shell_program());
        assert!(TEMPLATE.contains("window_number_delay_ms"));
        assert!(TEMPLATE.contains("mouse"));
        assert!(TEMPLATE.contains("cursor_bg"));
        assert!(TEMPLATE.contains("[shell]"));
        assert!(TEMPLATE.contains("program = \"powershell\""));
        assert_eq!(cfg.spell.language, "en_US");
        assert!(cfg.spell.dictionary_dir.is_none());
        assert!(TEMPLATE.contains("Built-in spell-check dictionaries: en_US, en_GB"));
    }

    #[test]
    fn spell_dictionary_is_configurable() {
        let cfg: Config =
            toml::from_str("[spell]\nlanguage = \"de-DE\"\ndictionary_dir = \"C:/dicts\"\n")
                .unwrap();
        assert_eq!(cfg.spell.language, "de-DE");
        assert_eq!(
            cfg.spell.dictionary_dir.as_deref(),
            Some(Path::new("C:/dicts"))
        );
    }

    #[test]
    fn defaults_apply() {
        let cfg: Config = toml::from_str("").unwrap();
        assert_eq!(cfg.ui.background, Background::Dark);
        assert!(cfg.ui.show_hidden);
        assert!(cfg.ui.human_sizes);
        assert_eq!(cfg.ui.scroll_margin, 1);
        assert_eq!(cfg.ui.window_number_delay_ms, 250);
        assert!(cfg.ui.mouse);
        assert_eq!(cfg.ui.cursor_fg, "black");
        assert_eq!(cfg.ui.cursor_bg, "yellow");
        assert_eq!(cfg.shell.program, default_shell_program());
        assert!(TEMPLATE.contains("window_number_delay_ms"));
    }

    fn default_shell_program() -> ShellProgram {
        if cfg!(windows) {
            ShellProgram::Powershell
        } else {
            ShellProgram::Unix
        }
    }

    #[test]
    fn shell_profile_is_configurable() {
        for (name, expected) in [
            ("cmd", ShellProgram::Cmd),
            ("powershell", ShellProgram::Powershell),
            ("unix", ShellProgram::Unix),
            ("gitbash", ShellProgram::GitBash),
        ] {
            let cfg: Config = toml::from_str(&format!("[shell]\nprogram = \"{name}\"\n")).unwrap();
            assert_eq!(cfg.shell.program, expected);
        }
        assert!(toml::from_str::<Config>("[shell]\nprogram = \"bash\"\n").is_err());
    }

    #[test]
    fn cursor_colors_are_configurable() {
        let cfg: Config =
            toml::from_str("[ui]\ncursor_fg = \"#ffffff\"\ncursor_bg = \"blue\"\n").unwrap();
        assert_eq!(cfg.ui.cursor_fg, "#ffffff");
        assert_eq!(cfg.ui.cursor_bg, "blue");
    }

    #[test]
    fn overrides_apply() {
        let cfg: Config = toml::from_str(
            "[ui]\nbackground = \"light\"\nshow_hidden = false\nwindow_number_delay_ms = 600\nmouse = false\n",
        )
        .unwrap();
        assert_eq!(cfg.ui.background, Background::Light);
        assert!(!cfg.ui.show_hidden);
        assert_eq!(cfg.ui.window_number_delay_ms, 600);
        assert!(!cfg.ui.mouse);
    }
}
