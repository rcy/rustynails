# GUI work log

This file is the resume point for the winit + rat-wgpu GUI frontends. Update it
as work lands so a fresh agent can continue safely.

## Goal

Add two windowed programs, `cricr-gui` and `diredrs-gui`, that run the same
`App` state and ratatui UI as the TUI programs. The TUI binaries stay separate
and must keep working. `diredrs-gui` now displays image files; URL previews in
`cricr-gui` are still a later phase.

## Decisions

- Renderer: `winit` + `rat-wgpu`.
- Delivery: two separate GUI binaries, separate from the TUI binaries.
- Paste semantics follow Emacs: `C-y` yanks. If the system clipboard has text
  that Emacs/this process has not already seen (see `interprogram-paste-function`
  in `contrib/elisp/simple.el` and `gui-selection-value` in
  `contrib/elisp/select.el`), `C-y` adds it to the kill ring and inserts it.
  Otherwise `C-y` uses the kill ring.
- `C-v` stays page-down. There is **no** `Ctrl+Shift+V` paste shortcut in the
  GUI. IME commits insert text directly.
- Fonts: embedded Cascadia Mono plus the rat-wgpu fallback symbol/emoji fonts;
  a system font family may be configured.
- IME preedit is not rendered in the first version; commits are inserted.
- Ratatui must move to 0.30 (`rat-wgpu` uses `ratatui-core ^0.1`), and the
  workspace MSRV becomes 1.87 (`wgpu` 30).
- Dired image files open in a GUI-only `Kind::Image` buffer. `C-c C-c` toggles
  that same buffer between Image and Hexl; Wdired keeps its existing
  `C-c C-c` commit behavior. The TUI still opens image files in Hexl.
- Image decoding and GPU upload live in `emacs-gui`, not in `diredrs`.
  `diredrs-gui` loads files off the UI thread and caches textures by
  path + mtime + size. Images are fitted and centred in their window area.

## Plan

1. Dependency/structure prep
   - ratatui 0.29 -> 0.30; `rust-version = "1.87"`.
   - Convert `cricr` and `diredrs` to lib + bin so GUI binaries can reuse
     `App`.
   - Add `emacs-gui`, `cricr-gui`, `diredrs-gui`.
2. Shared clipboard sink and Emacs-style yank
   - `emacs::clipboard` gets a replaceable `ClipboardSink` (get/set).
   - `C-y` / prompt yank consult a new external selection before the kill ring.
3. GUI-facing app APIs
   - `render`, `handle_term_event`, `handle_text_input`, `poll_timers`,
     `next_deadline`, `window_title`, `should_quit`, `shutdown`.
   - cricr stores its tokio `Handle` instead of relying on ambient runtime.
4. winit/rat-wgpu host
   - `GuiShell`: window, `WgpuBackend`, font/DPI, resize, title, clipboard.
   - Input adapter: IME commit, multi-char text, resize, focus, mouse,
     line/pixel scroll. No paste shortcut interception.
   - `ApplicationHandler` per app with timer deadlines and redraws.
   - cricr forwards network events via `EventLoopProxy`.
5. Verify
   - `cargo fmt --check`, `cargo clippy`, `cargo test`.
   - Manual Windows smoke test; then macOS/Linux as available.
6. Dired image buffers
   - `Kind::Image`; image detection/open; `C-c C-c` image/hexl toggle.
   - `emacs-gui` image decode/upload; `diredrs-gui` cache and render.
7. Later
   - `cricr` URL previews.
   - Inline images and animated GIF playback.

## Progress

- [x] ratatui 0.30 and MSRV
- [x] cricr/diredrs lib + bin split
- [x] clipboard sink + external yank
- [x] GUI app APIs
- [x] emacs-gui host
- [x] cricr-gui
- [x] diredrs-gui
- [x] tests, docs, smoke test
- [x] diredrs image buffers and `C-c C-c` toggle
- [x] headless image-render smoke test
- [ ] cricr URL previews (later)
- [ ] inline images / animated GIFs (later)

## Implementation notes

- `crates/emacs-gui` owns the winit window, `WgpuBackend`, DPI/font sizing,
  resize, title, native clipboard, and input translation.
- Rat-wgpu's `winit_to_crossterm_event` is used for ordinary keys/mouse/focus.
  The adapter handles the gaps itself:
  - `Ime::Commit` -> `InputEvent::Text` (`App::handle_text_input`).
  - `Ime::Preedit` is ignored for now; commits only.
  - Multi-character `Key::Character` -> text.
  - Pixel mouse-wheel deltas are accumulated into line scrolls.
  - Resize and scale-factor changes update the backend and font size.
- There is deliberately **no paste shortcut**. `C-y` consults
  `emacs::clipboard::take_external_selection()` before the kill ring, matching
  `current-kill`/`gui-selection-value`. `C-w`/`M-w`/`C-k` write through the
  native clipboard sink. `C-v` remains page-down; `Ctrl+Shift+V` is not bound.
- `emacs::clipboard` has a replaceable `ClipboardSink`; TUI keeps OSC 52.
- cricr records its tokio `Handle` in `App` so reconnects work when the winit
  loop owns the main thread. Network events arrive through an
  `EventLoopProxy`.
- The GUI renders in `WindowEvent::RedrawRequested`; input/timers request a
  redraw. `App::poll_timers` is shared by the TUI and GUI.
- `diredrs` image buffers are `Kind::Image` with one blank read-only line.
  `find_or_create_file` avoids reading the image bytes when image mode is
  enabled. `C-c C-c` builds the Hexl view on demand and switches back without
  creating a second buffer.
- `App::image_panes()` reports the window rectangle for every image buffer
  painted in the last frame. `diredrs-gui` queues cached images **before** the
  text draw so key repeats do not flash; it only does the extra
  `Backend::draw`/flush pass when panes change or a full repaint dropped the
  image.
- `GuiShell` supplies an ANSI palette matching the host terminal (Windows
  Terminal Campbell on Windows, xterm elsewhere). This keeps named colors such
  as the yellow cursor from using rat-wgpu's much darker VGA defaults.
- `emacs-gui::image` limits encoded size, source dimensions/pixels, and texture
  size; animated GIFs show the first frame. Decode failures fall back to Hexl
  with an echo-area message.
- The headless smoke test builds a real `WgpuBackend` without a window, renders
  an image buffer, toggles to Hexl, checks a steady-state redraw, and writes
  `target/headless-diredrs*.png` for inspection.
- Known limitation: IME preedit is not drawn in-window yet. Rat-wgpu does not
  provide accessibility or native text selection.
- The GUI binaries hide the Windows console in release builds. Debug builds
  keep it so startup errors are visible.

## Verification

Run:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Manual Windows smoke tests completed:

- both GUI binaries open and render the same UI as the TUI;
- typing and dired navigation work;
- `C-y` inserts a new external clipboard value;
- `C-k` writes the killed text to the system clipboard;
- `C-v` pages down and `Ctrl+Shift+V` does not paste.
- release builds (`cargo build --release -p cricr-gui -p diredrs-gui`)
  also launch; release binaries hide the Windows console.

Headless image checks:

```
cargo test -p diredrs-gui --test headless_image -- --nocapture
```

This writes `target/headless-diredrs.png` (image mode) and
`target/headless-diredrs-hexl.png` (after `C-c C-c`). The test asserts that the
image is visible, disappears in Hexl mode, returns when toggled back, and
survives a normal text redraw without being removed from the surface.

Still to check on real hardware: macOS, Linux X11/Wayland, HiDPI changes, IME
commit/preedit on a CJK keyboard, and mouse divider dragging/URL hover in the
GUI.

## Next: cricr URLs

Use the same image primitives for URL previews in `cricr-gui`: fetch on demand,
cache by URL, and keep the preview overlay separate from `diredrs` image
buffers.

