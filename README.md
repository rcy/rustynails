# rust_emacs

A single Rust workspace for Emacs-inspired terminal programs that share an
editor core.

This repository merges two previously separate projects:

- `cricr` — a TUI IRC client in the spirit of rcirc
- `diredrs` — a TUI directory editor in the spirit of Dired

The shared crates are being factored out of both programs as the merge
progresses. Program-specific behavior stays in each binary crate.

## Usage

```
cargo run --bin cricr
cargo run --bin diredrs
```

Each program reads its own configuration file by default and accepts
`--config <path>` to override it.

## Origins

The initial import preserves the source trees of both projects. See each
project's README for its original design notes:

- `crates/cricr/` (from the `cricr` repository)
- `crates/diredrs/` (from the `dired.rs` repository)
- `crates/cricr-irc/` — the IRC protocol crate used by `cricr`

Both programs were vibe-coded with Deepseek v4.1 flash and are
work-in-progress.
