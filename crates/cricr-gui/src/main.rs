#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! `cricr-gui` — the IRC client in a winit window, rendered by rat-wgpu.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use clap::Parser;
use cricr::app::App;
use cricr::config;
use emacs_gui::{GuiOptions, GuiShell, InputEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

/// A windowed IRC client with Emacs-style editing.
#[derive(Debug, Parser)]
#[command(name = "cricr-gui", version, about)]
struct Cli {
    /// Path to the configuration file (defaults to the platform config dir).
    #[arg(short, long)]
    config: Option<PathBuf>,
}

enum GuiEvent {
    Net(usize, cricr_irc::Event),
}

struct CricrGui {
    app: App,
    shell: Option<GuiShell>,
    options: GuiOptions,
    _runtime: tokio::runtime::Runtime,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let path = cli.config.unwrap_or_else(config::default_path);
    let cfg = config::Config::load(&path)?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let event_loop = EventLoop::<GuiEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let (net_tx, net_rx) = tokio::sync::mpsc::unbounded_channel();
    runtime.handle().spawn(forward_net(net_rx, proxy));

    let app = {
        let _guard = runtime.enter();
        App::new(cfg.clone(), net_tx)
    };

    let options = GuiOptions {
        title: "cricr".to_string(),
        width: cfg.ui.window_width,
        height: cfg.ui.window_height,
        font_family: cfg.ui.font_family.clone(),
        font_size_px: cfg.ui.font_size_px,
        background: cfg.ui.background,
    };

    let mut gui = CricrGui {
        app,
        shell: None,
        options,
        _runtime: runtime,
    };
    event_loop.run_app(&mut gui)?;
    Ok(())
}

async fn forward_net(
    mut rx: tokio::sync::mpsc::UnboundedReceiver<(usize, cricr_irc::Event)>,
    proxy: EventLoopProxy<GuiEvent>,
) {
    while let Some((server, event)) = rx.recv().await {
        if proxy.send_event(GuiEvent::Net(server, event)).is_err() {
            break;
        }
    }
}

impl ApplicationHandler<GuiEvent> for CricrGui {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        match GuiShell::create(event_loop, &self.options) {
            Ok(shell) => {
                self.shell = Some(shell);
                emacs_gui::install_native_clipboard();
                self.redraw();
                self.update_title();
            }
            Err(err) => {
                eprintln!("cricr-gui: {err:#}");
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
        if self.app.should_quit() {
            self.quit(event_loop);
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: GuiEvent) {
        match event {
            GuiEvent::Net(server, event) => self.app.handle_event(server, event),
        }
        self.update_title();
        if let Some(shell) = self.shell.as_mut() {
            shell.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let changed = self.app.poll_timers(Instant::now());
        if changed {
            if let Some(shell) = self.shell.as_mut() {
                shell.request_redraw();
            }
        }
        if self.app.should_quit() {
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

impl CricrGui {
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
            InputEvent::Focus(focused) => {
                let event = if focused {
                    crossterm::event::Event::FocusGained
                } else {
                    crossterm::event::Event::FocusLost
                };
                self.app.handle_term_event(event);
            }
            InputEvent::Preedit(_) | InputEvent::Resize => {}
        }
    }

    fn redraw(&mut self) {
        let Some(shell) = self.shell.as_mut() else {
            return;
        };
        if let Err(err) = self.app.render(shell.terminal_mut()) {
            eprintln!("cricr-gui: {err:#}");
        }
        let title = self.app.window_title();
        shell.set_title(&title);
    }

    fn update_title(&mut self) {
        let title = self.app.window_title();
        if let Some(shell) = self.shell.as_mut() {
            shell.set_title(&title);
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.app.shutdown();
        event_loop.exit();
    }
}
