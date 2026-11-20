//! Shared winit + rat-wgpu host for the GUI programs.

pub mod clipboard;
pub mod image;
pub mod input;
pub mod shell;

pub use clipboard::install_native_clipboard;
pub use image::DecodedImage;
pub use input::InputEvent;
pub use rat_wgpu::image::ImageHandle;
pub use shell::{GuiOptions, GuiShell};
