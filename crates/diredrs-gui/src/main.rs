#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! `diredrs-gui` — the directory editor in a winit window, rendered by
//! rat-wgpu.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use anyhow::Result;
use clap::Parser;
use diredrs::app::{App, ImagePane, Kind};
use diredrs::config;
use emacs_gui::{DecodedImage, GuiOptions, GuiShell, ImageHandle, InputEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

/// A windowed directory editor with Emacs-style editing.
#[derive(Debug, Parser)]
#[command(name = "diredrs-gui", version, about)]
struct Cli {
    /// Path to the configuration file (defaults to the platform config dir).
    #[arg(short, long)]
    config: Option<PathBuf>,
}

enum GuiEvent {
    Image(LoadedImage),
}

struct LoadedImage {
    key: ImageKey,
    path: PathBuf,
    result: Result<DecodedImage, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ImageKey {
    path: PathBuf,
    modified_nanos: Option<u128>,
    len: u64,
}

struct DiredrsGui {
    app: App,
    shell: Option<GuiShell>,
    options: GuiOptions,
    proxy: EventLoopProxy<GuiEvent>,
    images: HashMap<ImageKey, ImageHandle>,
    pending: HashSet<ImageKey>,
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
    let mut app = App::new(cfg);
    app.enable_image_mode();

    let event_loop = EventLoop::<GuiEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut gui = DiredrsGui {
        app,
        shell: None,
        options,
        proxy,
        images: HashMap::new(),
        pending: HashSet::new(),
    };
    event_loop.run_app(&mut gui)?;
    Ok(())
}

impl ApplicationHandler<GuiEvent> for DiredrsGui {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // A recreated shell has a new backend, so old texture handles are stale.
        self.images.clear();
        self.pending.clear();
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

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: GuiEvent) {
        match event {
            GuiEvent::Image(image) => self.finish_image_load(image),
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
        // Queue the panes from the previous frame before drawing text. The
        // backend consumes its image queue during the text draw, so this keeps
        // the image on screen instead of removing and re-adding it every frame.
        let before = self.app.image_panes().to_vec();
        self.queue_cached_images(&before);

        let full_repaint = {
            let Some(shell) = self.shell.as_mut() else {
                return;
            };
            match self.app.render_frame(shell.terminal_mut()) {
                Ok(full) => full,
                Err(err) => {
                    eprintln!("diredrs-gui: {err:#}");
                    false
                }
            }
        };

        let after = self.app.image_panes().to_vec();
        if full_repaint || after != before {
            let queued = self.queue_cached_images(&after);
            if queued {
                if let Some(shell) = self.shell.as_mut() {
                    if let Err(err) = shell.present_images() {
                        eprintln!("diredrs-gui: {err:#}");
                    }
                }
            }
        }
    }

    /// Queue cached images for `panes`, starting loads for uncached ones.
    /// Returns whether anything was queued.
    fn queue_cached_images(&mut self, panes: &[ImagePane]) -> bool {
        let mut queued = Vec::new();
        for pane in panes {
            if pane.area.is_empty() {
                continue;
            }
            let path = self
                .app
                .buffers
                .get(pane.buffer)
                .and_then(|buf| (buf.kind == Kind::Image).then(|| PathBuf::from(&buf.name)));
            let Some(path) = path else {
                continue;
            };
            let key = image_key(&path);
            if self.images.contains_key(&key) {
                queued.push((key, pane.area));
            } else {
                self.request_image(key, path);
            }
        }

        let Some(shell) = self.shell.as_mut() else {
            return false;
        };
        for (key, area) in &queued {
            if let Some(handle) = self.images.get(key) {
                shell.queue_image(handle, *area);
            }
        }
        !queued.is_empty()
    }

    fn request_image(&mut self, key: ImageKey, path: PathBuf) {
        if !self.pending.insert(key.clone()) {
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = DecodedImage::from_file(&path).map_err(|err| format!("{err:#}"));
            let _ = proxy.send_event(GuiEvent::Image(LoadedImage { key, path, result }));
        });
    }

    fn finish_image_load(&mut self, loaded: LoadedImage) {
        self.pending.remove(&loaded.key);
        match loaded.result {
            Ok(image) => {
                let Some(shell) = self.shell.as_mut() else {
                    return;
                };
                let handle = shell.add_image(&image);
                self.images.insert(loaded.key, handle);
                self.evict_images();
            }
            Err(err) => {
                let name = loaded.path.display().to_string();
                let idx = self
                    .app
                    .buffers
                    .iter()
                    .position(|buf| buf.kind == Kind::Image && buf.name == name);
                if let Some(idx) = idx {
                    if self.app.show_hexl_buffer(idx) {
                        self.app.message =
                            Some(format!("Cannot display {name}: {err}; showing hexl"));
                    }
                } else {
                    self.app.message = Some(format!("Cannot display {name}: {err}"));
                }
            }
        }
        if let Some(shell) = self.shell.as_mut() {
            shell.request_redraw();
        }
    }

    fn evict_images(&mut self) {
        while self.images.len() > 16 {
            let Some(key) = self.images.keys().next().cloned() else {
                break;
            };
            self.images.remove(&key);
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.app.shutdown();
        event_loop.exit();
    }
}

fn image_key(path: &Path) -> ImageKey {
    let metadata = fs::metadata(path).ok();
    let modified_nanos = metadata
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos());
    let len = metadata.map(|meta| meta.len()).unwrap_or(0);
    ImageKey {
        path: path.to_path_buf(),
        modified_nanos,
        len,
    }
}
