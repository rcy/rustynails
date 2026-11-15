//! `diredrs` — a standalone, cross-platform TUI directory editor with
//! Emacs-style editing.

mod app;
mod buffer;
mod buffer_menu;
mod config;
mod dired;
mod disk;
mod file;
mod hexl;
mod message_log;
mod paste;
mod shell;
mod syntax;
mod ui;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use emacs::terminal::{self, TerminalOptions};

/// A TUI directory editor with Emacs-style editing.
#[derive(Debug, Parser)]
#[command(name = "diredrs", version, about)]
struct Cli {
    /// Path to the configuration file (defaults to the platform config dir).
    #[arg(short, long)]
    config: Option<PathBuf>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.config.unwrap_or_else(config::default_path);
    let cfg = config::Config::load(&path)?;
    let options = TerminalOptions {
        mouse: cfg.ui.mouse,
        focus: false,
    };
    let mut terminal = terminal::init(options)?;
    let mut app = app::App::new(cfg);
    let result = app.run(&mut terminal);
    terminal::restore(&mut terminal, options);
    result
}
