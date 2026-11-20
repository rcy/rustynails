//! Shared winit + rat-wgpu host for the GUI programs.

pub mod clipboard;
pub mod input;
pub mod shell;

pub use clipboard::install_native_clipboard;
pub use input::InputEvent;
pub use shell::{GuiOptions, GuiShell};
