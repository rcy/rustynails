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
- `prompt` — minibuffer prompt editing
- `isearch` — incremental search
- `arg` — universal/numeric arguments
- `input`, `killring`, `search` — editor state
- `theme`, `ui` — faces and ratatui rendering helpers

Program-specific behavior stays in each binary crate.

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
