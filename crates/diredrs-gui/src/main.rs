#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! `diredrs-gui` — the directory editor in a winit window, rendered by
//! rat-wgpu.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use clap::Parser;
use diredrs::app::App;
use diredrs::config;
use emacs_gui::{GuiOptions, GuiShell, InputEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

/// A windowed directory editor with Emacs-style editing.
#[derive(Debug, Parser)]
#[command(name = "diredrs-gui", version, about)]
struct Cli {
    /// Path to the configuration file (defaults to the platform config dir).
    #[arg(short, long)]
    config: Option<PathBuf>,
}

struct DiredrsGui {
    app: App,
    shell: Option<GuiShell>,
    options: GuiOptions,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.config.unwrap_or_else(config::default_path);
    let cfg = config::Config::load(&path)?;

    let options = GuiOptions {
        title: "diredrs".to_string(),
        width: cfg.ui.window_width,
        height: cfg.ui.window_height,
        font_family: cfg.ui.font_family.clone(),
        font_size_px: cfg.ui.font_size_px,
        background: cfg.ui.background,
    };
    let app = App::new(cfg);

    let event_loop = EventLoop::builder().build()?;
    let mut gui = DiredrsGui {
        app,
        shell: None,
        options,
    };
    event_loop.run_app(&mut gui)?;
    Ok(())
}

impl ApplicationHandler for DiredrsGui {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        match GuiShell::create(event_loop, &self.options) {
            Ok(shell) => {
                self.shell = Some(shell);
                emacs_gui::install_native_clipboard();
                self.redraw();
            }
            Err(err) => {
                eprintln!("diredrs-gui: {err:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
            self.quit(event_loop);
            return;
        }
        if matches!(event, WindowEvent::RedrawRequested) {
            self.redraw();
            return;
        }

        let Some(shell) = self.shell.as_mut() else {
            return;
        };
        let inputs = shell.window_event(&event);
        let changed = !inputs.is_empty();
        for input in inputs {
            self.dispatch(input);
        }
        if changed {
            if let Some(shell) = self.shell.as_mut() {
                shell.request_redraw();
            }
        }
        if self.app.should_quit {
            self.quit(event_loop);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let background = self.app.poll_background();
        let changed = self.app.poll_timers(Instant::now());
        if background || changed {
            if let Some(shell) = self.shell.as_mut() {
                shell.request_redraw();
            }
        }
        if self.app.should_quit {
            self.quit(event_loop);
            return;
        }
        if let Some(deadline) = self.app.next_deadline() {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

impl DiredrsGui {
    fn dispatch(&mut self, input: InputEvent) {
        match input {
            InputEvent::Key(key) => {
                self.app
                    .handle_term_event(crossterm::event::Event::Key(key));
            }
            InputEvent::Paste(text) => {
                self.app
                    .handle_term_event(crossterm::event::Event::Paste(text));
            }
            InputEvent::Text(text) => self.app.handle_text_input(&text),
            InputEvent::Mouse(mouse) => {
                self.app
                    .handle_term_event(crossterm::event::Event::Mouse(mouse));
            }
            InputEvent::Focus(_) | InputEvent::Preedit(_) | InputEvent::Resize => {}
        }
    }

    fn redraw(&mut self) {
        let Some(shell) = self.shell.as_mut() else {
            return;
        };
        if let Err(err) = self.app.render_frame(shell.terminal_mut()) {
            eprintln!("diredrs-gui: {err:#}");
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.app.shutdown();
        event_loop.exit();
    }
}
