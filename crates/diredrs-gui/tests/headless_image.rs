//! Headless render smoke test for image buffers.

use std::path::PathBuf;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use diredrs::app::{App, Kind};
use diredrs::config::Config;
use emacs_gui::DecodedImage;
use image::{Rgba, RgbaImage};
use rat_wgpu::font::{fallback_emoji_font, fallback_font, fallback_symbol_font};
use rat_wgpu::image::{ImageArg, ImageFit};
use rat_wgpu::WgpuBackend;
use rat_wgpu::WgpuBackendBuilder;
use ratatui::backend::Backend;
use ratatui::buffer::Cell;
use ratatui::Terminal;

#[test]
fn renders_image_buffer_and_toggles_to_hexl_headlessly() {
    let width = 768u32;
    let height = 600u32;

    let mut fonts = Vec::new();
    let mut fallbacks = Vec::new();
    if let Some(font) = fallback_font() {
        fonts.push(font);
    }
    if let Some(font) = fallback_symbol_font() {
        fallbacks.push(font);
    }
    if let Some(font) = fallback_emoji_font() {
        fallbacks.push(font);
    }
    let backend = WgpuBackendBuilder::new()
        .with_width_and_height(width, height)
        .with_font_size_px(18)
        .with_fonts(fonts)
        .with_fallback_fonts(fallbacks)
        .with_fg_color(ratatui::style::Color::Rgb(230, 230, 230))
        .with_bg_color(ratatui::style::Color::Rgb(0, 0, 0))
        .build_headless()
        .expect("headless wgpu backend");
    let mut terminal = Terminal::new(backend).expect("terminal");

    let dir = std::env::temp_dir().join(format!("diredrs-headless-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.png");
    let source = RgbaImage::from_pixel(64, 64, Rgba([220, 30, 30, 255]));
    source.save(&path).unwrap();

    let mut app = App::new(Config::default());
    app.enable_image_mode();
    app.open_file(path.clone());
    assert_eq!(app.current().kind, Kind::Image);

    let handles = render_images(&mut terminal, &mut app, &path);
    let rgba = capture(&terminal, width, height);
    save(&rgba, width, height, "headless-diredrs.png");
    assert!(
        reddish(&rgba) > (width * height / 100) as usize,
        "image was not visible in the headless render"
    );

    // C-c C-c switches the same buffer to hexl; the image must disappear.
    c_c_c(&mut app);
    assert_eq!(app.current().kind, Kind::Hexl);
    app.render_frame(&mut terminal).expect("hexl render");
    let hexl_rgba = capture(&terminal, width, height);
    save(&hexl_rgba, width, height, "headless-diredrs-hexl.png");
    assert!(
        reddish(&hexl_rgba) < 1000,
        "image was still visible after switching to hexl"
    );

    // And back again.
    c_c_c(&mut app);
    assert_eq!(app.current().kind, Kind::Image);
    drop(handles);
    let handles = render_images(&mut terminal, &mut app, &path);
    let back_rgba = capture(&terminal, width, height);
    assert!(
        reddish(&back_rgba) > (width * height / 100) as usize,
        "image did not return after toggling back"
    );

    // A normal key-event redraw queues the existing image before the text draw
    // and must not remove it from the surface.
    {
        let buffer = terminal.backend().image_buffer();
        let mut buffer = buffer.lock().expect("image buffer");
        for pane in app.image_panes() {
            buffer.render(
                &handles[0],
                pane.area,
                ImageArg::new()
                    .fit(ImageFit::FitCenter)
                    .clip_area(pane.area),
            );
        }
    }
    app.render_frame(&mut terminal)
        .expect("steady-state render");
    let steady_rgba = capture(&terminal, width, height);
    assert!(
        reddish(&steady_rgba) > (width * height / 100) as usize,
        "image disappeared during a normal text redraw"
    );

    app.shutdown();
    std::fs::remove_dir_all(&dir).ok();
}

fn render_images(
    terminal: &mut Terminal<WgpuBackend<'static>>,
    app: &mut App,
    path: &std::path::Path,
) -> Vec<rat_wgpu::image::ImageHandle> {
    app.render_frame(terminal).expect("app render");
    let panes = app.image_panes().to_vec();
    assert_eq!(panes.len(), 1, "one image pane");
    let decoded = DecodedImage::from_file(path).expect("decode image");
    let mut handles = Vec::new();
    for pane in &panes {
        let handle = terminal
            .backend_mut()
            .add_image(&decoded.rgba, decoded.width, decoded.height);
        let buffer = terminal.backend().image_buffer();
        buffer.lock().expect("image buffer").render(
            &handle,
            pane.area,
            ImageArg::new()
                .fit(ImageFit::FitCenter)
                .clip_area(pane.area),
        );
        handles.push(handle);
    }
    terminal
        .backend_mut()
        .draw(std::iter::empty::<(u16, u16, &Cell)>())
        .expect("draw images");
    terminal.backend_mut().flush().expect("flush images");
    handles
}

fn c_c_c(app: &mut App) {
    for _ in 0..2 {
        app.handle_term_event(Event::Key(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL,
        )));
    }
}

fn capture(terminal: &Terminal<WgpuBackend<'static>>, width: u32, height: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    {
        let view = terminal
            .backend()
            .map_headless_buffer()
            .expect("map headless buffer");
        let row_bytes = ((width * 4).div_ceil(256)) * 256;
        for y in 0..height as usize {
            let src = y * row_bytes as usize;
            let dst = y * width as usize * 4;
            rgba[dst..dst + width as usize * 4]
                .copy_from_slice(&view[src..src + width as usize * 4]);
        }
    }
    terminal.backend().unmap_headless_buffer();
    rgba
}

fn save(rgba: &[u8], width: u32, height: u32, name: &str) {
    let image = RgbaImage::from_raw(width, height, rgba.to_vec()).expect("rgba image");
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/{name}"));
    image.save(out).expect("save headless render");
}

fn reddish(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|pixel| {
            pixel[0] > pixel[1].saturating_add(50) && pixel[0] > pixel[2].saturating_add(50)
        })
        .count()
}
