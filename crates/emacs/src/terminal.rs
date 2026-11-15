//! Terminal setup and teardown shared by the programs.

use std::io::Stdout;

use anyhow::Result;
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

/// Which optional terminal features a program wants.
#[derive(Debug, Clone, Copy)]
pub struct TerminalOptions {
    pub mouse: bool,
    pub focus: bool,
}

/// Enter raw mode and the alternate screen, enabling the requested features.
pub fn init(options: TerminalOptions) -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut out = std::io::stdout();
    execute!(out, EnterAlternateScreen, EnableBracketedPaste)?;
    if options.focus {
        execute!(out, EnableFocusChange)?;
    }
    if options.mouse {
        execute!(out, EnableMouseCapture)?;
    }
    let backend = CrosstermBackend::new(out);
    Ok(Terminal::new(backend)?)
}

/// Undo [`init`], restoring the terminal even if the app failed.
pub fn restore(terminal: &mut Terminal<CrosstermBackend<Stdout>>, options: TerminalOptions) {
    disable_raw_mode().ok();
    if options.mouse {
        execute!(terminal.backend_mut(), DisableMouseCapture).ok();
    }
    if options.focus {
        execute!(terminal.backend_mut(), DisableFocusChange).ok();
    }
    execute!(
        terminal.backend_mut(),
        DisableBracketedPaste,
        LeaveAlternateScreen
    )
    .ok();
    terminal.show_cursor().ok();
}
