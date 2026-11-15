# rust_emacs

A single Rust workspace for Emacs-inspired terminal programs that share an
editor core.

This repository merges two previously separate projects:

- `cricr` — a TUI IRC client in the spirit of rcirc
- `diredrs` — a TUI directory editor in the spirit of Dired

## Layout

```
crates/emacs/       shared editor core
crates/cricr/       IRC client binary
crates/cricr-irc/   IRC protocol library used by cricr
crates/diredrs/     directory editor binary
```

The shared `emacs` crate owns the program-agnostic pieces:

- `buffer` — styled lines, point/mark/mark ring, visual-row scrolling,
  prompt-aware and read-only buffers
- `keymap` — Emacs key translation
- `edit` — shared text-editing commands
- `prompt` — minibuffer prompt state and key routing
- `isearch` — incremental search
- `arg` — universal/numeric arguments
- `kill`, `killring` — kill/yank commands, kill state, and clipboard mirroring
- `input`, `search`, `state` — editor state
- `window` — window layout tree, `WindowSet`, splits, focus, and drag state
- `registry` — buffer ordering plus host hooks for switching and killing
- `config` — the shared `[ui]` section, config paths, and template loading
- `theme`, `ui`, `text`, `clipboard` — faces, frame/pane/minibuffer rendering,
  and small helpers
- `terminal`, `paste` — terminal setup, full-frame repaint, and paste helpers

Both programs support Emacs-style windows: `C-x 2`, `C-x 3`, `C-x 0`,
`C-x 1`, `C-x o`, `C-x 4 b`, directional movement with
`M-g M-f/b/p/n`, numeric focus with `M-g 1-9/0`, and mouse divider
dragging.

The programs remain separate binaries. Their own `App` state, buffer
metadata, configuration sections, event loops, and content rendering stay in
the binary crates. IRC protocol and Dired/hexl/shell behavior are likewise
program-specific.

## Usage

```
cargo run --bin cricr
cargo run --bin diredrs
```

Each program reads its own configuration file by default and accepts
`--config <path>` to override it.

## Origins

The initial import preserves the source trees of both projects. See each
program's README for its original design notes:

- `crates/cricr/README.md`
- `crates/diredrs/README.md`

Both programs were vibe-coded with Deepseek v4.1 flash and are
work-in-progress.
