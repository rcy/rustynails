//! The window, rat-wgpu backend, and platform-input translation.

use std::sync::Arc;

use anyhow::{Context, Result};
use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
use emacs::theme::Background;
use rat_wgpu::cursor::CursorStyle;
use rat_wgpu::event::{winit_to_crossterm_event, WindowEventState};
use rat_wgpu::font::{
    fallback_emoji_font, fallback_font, fallback_symbol_font, load_font_by_family, Font,
};
use rat_wgpu::image::{ImageArg, ImageFit, ImageHandle};
use rat_wgpu::{WgpuBackend, WgpuBackendBuilder};
use ratatui::backend::Backend;
use ratatui::buffer::Cell;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Terminal;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

use crate::image::DecodedImage;
use crate::input::{ime_text, text_from_key, InputEvent};

/// Options shared by the GUI binaries.
#[derive(Debug, Clone)]
pub struct GuiOptions {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub font_family: Option<String>,
    pub font_size_px: u32,
    pub background: Background,
}

impl GuiOptions {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
}

pub struct GuiShell {
    window: Arc<Window>,
    terminal: Terminal<WgpuBackend<'static>>,
    state: WindowEventState,
    logical_font_size: u32,
    scale_factor: f64,
    ime_active: bool,
    wheel_y: f32,
    last_title: String,
}

impl GuiShell {
    pub fn create(event_loop: &ActiveEventLoop, options: &GuiOptions) -> Result<Self> {
        let attributes = WindowAttributes::default()
            .with_title(&options.title)
            .with_inner_size(LogicalSize::new(
                options.width as f64,
                options.height as f64,
            ))
            .with_min_inner_size(LogicalSize::new(400.0, 240.0));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .context("creating the application window")?,
        );

        let scale_factor = window.scale_factor();
        let font_size_px = scaled_font_size(options.font_size_px, scale_factor);
        let size = window.inner_size();
        let (fg, bg) = theme_colors(options.background);

        let (fonts, fallbacks) = fonts(options.font_family.as_deref());
        let backend = WgpuBackendBuilder::new()
            .with_fonts(fonts)
            .with_fallback_fonts(fallbacks)
            .with_font_size_px(font_size_px)
            .with_width_and_height(size.width.max(1), size.height.max(1))
            .with_fg_color(fg)
            .with_bg_color(bg)
            .with_cursor_style(CursorStyle::Bar)
            .build_with_target(window.clone())
            .map_err(|err| anyhow::anyhow!("creating the wgpu backend: {err:?}"))?;

        let mut terminal = Terminal::new(backend)
            .map_err(|err| anyhow::anyhow!("creating the terminal: {err:?}"))?;
        terminal.hide_cursor().ok();

        Ok(Self {
            last_title: options.title.clone(),
            window,
            terminal,
            state: WindowEventState::default(),
            logical_font_size: options.font_size_px,
            scale_factor,
            ime_active: false,
            wheel_y: 0.0,
        })
    }

    pub fn window(&self) -> &Arc<Window> {
        &self.window
    }

    pub fn terminal_mut(&mut self) -> &mut Terminal<WgpuBackend<'static>> {
        &mut self.terminal
    }

    pub fn draw(&mut self, draw: impl FnOnce(&mut ratatui::Frame)) -> Result<()> {
        self.terminal
            .draw(draw)
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        Ok(())
    }

    /// Upload a decoded image and return its GPU handle.
    pub fn add_image(&mut self, image: &DecodedImage) -> ImageHandle {
        self.terminal
            .backend_mut()
            .add_image(&image.rgba, image.width, image.height)
    }

    /// Queue an image for the next backend draw.
    pub fn queue_image(&self, handle: &ImageHandle, area: Rect) {
        if area.is_empty() {
            return;
        }
        let buffer = self.terminal.backend().image_buffer();
        let mut buffer = buffer.lock().expect("image buffer");
        buffer.render(
            handle,
            area,
            ImageArg::new().fit(ImageFit::FitCenter).clip_area(area),
        );
    }

    /// Draw queued images over the text that has already been rendered.
    ///
    /// rat-wgpu consumes its image queue during `Backend::draw`, so a flush
    /// alone is not enough. The app's text draw has already cleared the image
    /// panes, leaving blank cells for the image to occupy.
    pub fn present_images(&mut self) -> Result<()> {
        self.terminal
            .backend_mut()
            .draw(std::iter::empty::<(u16, u16, &Cell)>())
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        self.terminal
            .backend_mut()
            .flush()
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        Ok(())
    }

    pub fn set_title(&mut self, title: &str) {
        if title == self.last_title {
            return;
        }
        self.window.set_title(title);
        self.last_title = title.to_string();
    }

    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// Translate one winit event into app input. Resize and scale changes are
    /// applied to the backend here.
    pub fn window_event(&mut self, event: &WindowEvent) -> Vec<InputEvent> {
        self.state.update_state(event, self.terminal.backend());

        let mut out = Vec::new();
        match event {
            WindowEvent::Resized(size) => {
                self.resize(*size);
                out.push(InputEvent::Resize);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = *scale_factor;
                self.apply_font_size();
                out.push(InputEvent::Resize);
            }
            WindowEvent::Ime(Ime::Enabled) => {
                self.ime_active = true;
            }
            WindowEvent::Ime(Ime::Disabled) => {
                self.ime_active = false;
            }
            WindowEvent::Ime(_) => {
                if let Some(event) = ime_text(event) {
                    out.push(event);
                }
            }
            WindowEvent::KeyboardInput { event: key, .. } => {
                if key.state == ElementState::Pressed && !self.ime_active {
                    if let Some(text) = text_from_key(key) {
                        out.push(InputEvent::Text(text));
                    } else if let Ok(event) = winit_to_crossterm_event((event, &self.state)) {
                        if let Some(input) = InputEvent::from_crossterm(event) {
                            out.push(input);
                        }
                    }
                }
            }
            WindowEvent::MouseWheel {
                delta: MouseScrollDelta::PixelDelta(delta),
                ..
            } => {
                self.push_pixel_scroll(delta.y as f32, &mut out);
            }
            WindowEvent::Focused(focused) => {
                out.push(InputEvent::Focus(*focused));
            }
            _ => {
                if let Ok(event) = winit_to_crossterm_event((event, &self.state)) {
                    if let Some(input) = InputEvent::from_crossterm(event) {
                        out.push(input);
                    }
                }
            }
        }
        out
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        let window_size = self.terminal.backend_mut().resize(size.width, size.height);
        let _ = self.terminal.resize(Rect::from(window_size.columns_rows));
        self.state
            .update_window_size(window_size, self.terminal.backend());
    }

    fn apply_font_size(&mut self) {
        let font_size = scaled_font_size(self.logical_font_size, self.scale_factor);
        let window_size = self.terminal.backend_mut().update_font_size(font_size);
        let _ = self.terminal.resize(Rect::from(window_size.columns_rows));
        self.state
            .update_window_size(window_size, self.terminal.backend());
    }

    fn push_pixel_scroll(&mut self, dy: f32, out: &mut Vec<InputEvent>) {
        let cell_height = self.terminal.backend().cell_box().height.max(1) as f32;
        self.wheel_y += dy;
        while self.wheel_y >= cell_height {
            out.push(InputEvent::Mouse(self.scroll_event(true)));
            self.wheel_y -= cell_height;
        }
        while self.wheel_y <= -cell_height {
            out.push(InputEvent::Mouse(self.scroll_event(false)));
            self.wheel_y += cell_height;
        }
    }

    fn scroll_event(&self, up: bool) -> MouseEvent {
        MouseEvent {
            kind: if up {
                MouseEventKind::ScrollUp
            } else {
                MouseEventKind::ScrollDown
            },
            column: self.state.mouse().x,
            row: self.state.mouse().y,
            modifiers: crossterm_modifiers(&self.state),
        }
    }
}

impl InputEvent {
    pub fn from_crossterm(event: crossterm::event::Event) -> Option<Self> {
        match event {
            crossterm::event::Event::Key(key) => Some(InputEvent::Key(key)),
            crossterm::event::Event::Mouse(mouse) => Some(InputEvent::Mouse(mouse)),
            crossterm::event::Event::Paste(text) => Some(InputEvent::Paste(text)),
            crossterm::event::Event::FocusGained => Some(InputEvent::Focus(true)),
            crossterm::event::Event::FocusLost => Some(InputEvent::Focus(false)),
            crossterm::event::Event::Resize(_, _) => Some(InputEvent::Resize),
        }
    }
}

fn scaled_font_size(logical: u32, scale_factor: f64) -> u32 {
    ((logical as f64) * scale_factor).round().max(8.0) as u32
}

fn theme_colors(background: Background) -> (Color, Color) {
    match background {
        Background::Dark => (Color::Rgb(0xe6, 0xe6, 0xe6), Color::Rgb(0, 0, 0)),
        Background::Light => (Color::Rgb(0, 0, 0), Color::Rgb(0xff, 0xff, 0xff)),
    }
}

fn fonts(family: Option<&str>) -> (Vec<Font>, Vec<Font>) {
    let mut primary = family.map(load_font_by_family).unwrap_or_default();
    let mut fallbacks = Vec::new();
    match fallback_font() {
        Some(font) if primary.is_empty() => primary.push(font),
        Some(font) => fallbacks.push(font),
        None => {}
    }
    if let Some(font) = fallback_symbol_font() {
        fallbacks.push(font);
    }
    if let Some(font) = fallback_emoji_font() {
        fallbacks.push(font);
    }
    (primary, fallbacks)
}

fn crossterm_modifiers(state: &WindowEventState) -> KeyModifiers {
    let mut modifiers = KeyModifiers::NONE;
    if state.ctrl_pressed() {
        modifiers |= KeyModifiers::CONTROL;
    }
    if state.shift_pressed() {
        modifiers |= KeyModifiers::SHIFT;
    }
    if state.alt_pressed() {
        modifiers |= KeyModifiers::ALT;
    }
    if state.super_pressed() {
        modifiers |= KeyModifiers::SUPER;
    }
    modifiers
}
