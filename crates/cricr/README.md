# Intro

In the spirit of DHH's proclamation that Rust is a great language to
write code in as long as you don't have to read it, I present a
vibe-coded clone of rcirc in Rust.

# Usage

You run it in a terminal.

It clones a shallow set of emacs keybindings and attempts to be a full
clone of rcirc within that scope. I've diverged in a few ways from
rcirc.el where I thought it made sense.

Windows split with `C-x 2`, `C-x 3`, `C-x 0`, and `C-x 1`; move focus with
`C-x o`, `M-g M-f/b/p/n`, or by number with `M-g 1-9/0`. Dividers can be
dragged with the mouse, and `C-x 4 b` switches a buffer in the other window.

It's a work-in-progress.

# Model Used

I'm using Deepseek v4.1 flash.
