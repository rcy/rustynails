# GUI work log

This file is the resume point for the winit + rat-wgpu GUI frontends. Update it
as work lands so a fresh agent can continue safely.

## Goal

Add two windowed programs, `cricr-gui` and `diredrs-gui`, that run the same
`App` state and ratatui UI as the TUI programs. The TUI binaries stay separate
and must keep working. Images are a later phase.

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
6. Images later
   - `WgpuBackend::add_image` + `ImageBuffer` for URL/file previews.

## Progress

- [ ] ratatui 0.30 and MSRV
- [ ] cricr/diredrs lib + bin split
- [ ] clipboard sink + external yank
- [ ] GUI app APIs
- [ ] emacs-gui host
- [ ] cricr-gui
- [ ] diredrs-gui
- [ ] tests, docs, smoke test
