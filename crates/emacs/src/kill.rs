//! Kill/yank commands shared by the editor's full buffer and prompts.

use std::time::{Duration, Instant};

use crate::buffer::{Buffer, Pos};
use crate::clipboard;
use crate::killring::KillRing;
use crate::state::LastCommand;
use crate::text::snippet;

/// How long to show the other end of a copied region, like Emacs's
/// `indicate-copied-region`.
pub const COPY_FLASH: Duration = Duration::from_millis(220);

/// Kill-ring state owned by a program and shared by buffer and prompt commands.
#[derive(Debug)]
pub struct KillState {
    pub ring: KillRing,
    pub last_yank: Option<(Pos, Pos)>,
    pub clipboard: bool,
}

impl KillState {
    pub fn new(clipboard: bool) -> Self {
        KillState {
            ring: KillRing::new(),
            last_yank: None,
            clipboard,
        }
    }

    pub fn push(&mut self, text: &str, append: bool) {
        self.ring.push(text, append);
    }

    pub fn kill_new(&mut self, text: &str, append: bool) {
        kill_new(&mut self.ring, self.clipboard, text, append);
    }

    pub fn context<'a>(
        &'a mut self,
        buffer: &'a mut Buffer,
        last_command: &'a mut LastCommand,
        height: usize,
        now: Instant,
    ) -> KillContext<'a> {
        KillContext {
            buffer,
            ring: &mut self.ring,
            last_yank: &mut self.last_yank,
            last_command,
            clipboard: self.clipboard,
            height,
            now,
        }
    }

    pub fn copy_region(
        &mut self,
        buffer: &mut Buffer,
        last_command: &mut LastCommand,
        prev: LastCommand,
        height: usize,
        now: Instant,
    ) -> KillOutcome {
        copy_region(&mut self.context(buffer, last_command, height, now), prev)
    }

    pub fn kill_region(
        &mut self,
        buffer: &mut Buffer,
        last_command: &mut LastCommand,
        prev: LastCommand,
        height: usize,
        now: Instant,
    ) -> KillOutcome {
        kill_region(&mut self.context(buffer, last_command, height, now), prev)
    }

    pub fn yank(
        &mut self,
        buffer: &mut Buffer,
        last_command: &mut LastCommand,
        height: usize,
        now: Instant,
    ) -> KillOutcome {
        yank(&mut self.context(buffer, last_command, height, now))
    }

    pub fn yank_pop(
        &mut self,
        buffer: &mut Buffer,
        last_command: &mut LastCommand,
        prev: LastCommand,
        height: usize,
        now: Instant,
    ) -> KillOutcome {
        yank_pop(&mut self.context(buffer, last_command, height, now), prev)
    }
}

/// The state a kill command operates on.
pub struct KillContext<'a> {
    pub buffer: &'a mut Buffer,
    pub ring: &'a mut KillRing,
    pub last_yank: &'a mut Option<(Pos, Pos)>,
    pub last_command: &'a mut LastCommand,
    pub clipboard: bool,
    /// Height of the buffer viewport, for deciding whether the flash target is
    /// visible.
    pub height: usize,
    pub now: Instant,
}

/// The outcome of a kill/yank command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillOutcome {
    /// The command ran (or had nothing to do).
    Handled,
    /// A region was copied; `flash` is the position to restore after briefly
    /// showing the other end of the region.
    Copied { flash: Option<(Pos, Instant)> },
    /// Report this in the echo area.
    Message(String),
}

/// Add text to the kill ring and mirror the result to the system clipboard.
pub fn kill_new(ring: &mut KillRing, clipboard_enabled: bool, text: &str, append: bool) {
    ring.push(text, append);
    if let Some(top) = ring.current() {
        clipboard::set_clipboard(&top, clipboard_enabled);
    }
}

/// `M-w`: save the region to the kill ring (no deletion).
pub fn copy_region(ctx: &mut KillContext, prev: LastCommand) -> KillOutcome {
    let Some((start, end)) = ctx.buffer.region() else {
        return KillOutcome::Message("The mark is not set now, so there is no region".to_string());
    };
    let Some(text) = ctx.buffer.region_text() else {
        return KillOutcome::Handled;
    };
    if start == end {
        return KillOutcome::Handled;
    }
    kill_new(ctx.ring, ctx.clipboard, &text, prev == LastCommand::Kill);
    *ctx.last_command = LastCommand::Kill;

    // Emacs `indicate-copied-region`: flash the far end of the region, or echo
    // `Saved text until "…"` if it is off screen.
    let point = ctx.buffer.point();
    let other = if point == end { start } else { end };
    if visible_row(ctx.buffer, other.row, ctx.height) {
        ctx.buffer.set_point(other);
        KillOutcome::Copied {
            flash: Some((point, ctx.now + COPY_FLASH)),
        }
    } else {
        KillOutcome::Message(format!("Saved text until \"{}\"", snippet(&text)))
    }
}

/// `C-w`: kill the region (delete and save to the kill ring).
pub fn kill_region(ctx: &mut KillContext, prev: LastCommand) -> KillOutcome {
    let Some((start, end)) = ctx.buffer.region() else {
        return KillOutcome::Message("The mark is not set now, so there is no region".to_string());
    };
    let Some(text) = ctx.buffer.region_text() else {
        return KillOutcome::Handled;
    };
    if ctx.buffer.delete_region(start, end) {
        kill_new(ctx.ring, ctx.clipboard, &text, prev == LastCommand::Kill);
        *ctx.last_command = LastCommand::Kill;
        KillOutcome::Handled
    } else {
        KillOutcome::Message("Text is read-only".to_string())
    }
}

/// Text that `C-y` should insert: a new external selection first, otherwise
/// the top of the kill ring. This mirrors Emacs' `current-kill` calling
/// `interprogram-paste-function` when the argument is zero.
pub fn yank_text(ring: &mut KillRing, clipboard_enabled: bool) -> Option<String> {
    if clipboard_enabled {
        if let Some(text) = clipboard::take_external_selection() {
            ring.push(&text, false);
            return Some(text);
        }
    }
    ring.yank()
}

/// `C-y`: insert the most recent kill.
pub fn yank(ctx: &mut KillContext) -> KillOutcome {
    let Some(text) = yank_text(ctx.ring, ctx.clipboard) else {
        return KillOutcome::Message("Kill ring is empty".to_string());
    };
    if !ctx.buffer.editable() {
        return KillOutcome::Message("Text is read-only".to_string());
    }
    let start = ctx.buffer.point();
    ctx.buffer.insert_str(&text);
    let end = ctx.buffer.point();
    *ctx.last_yank = Some((start, end));
    *ctx.last_command = LastCommand::Yank;
    KillOutcome::Handled
}

/// `M-y`: replace the just-yanked text with the previous kill.
pub fn yank_pop(ctx: &mut KillContext, prev: LastCommand) -> KillOutcome {
    if prev != LastCommand::Yank {
        return KillOutcome::Message("Previous command was not a yank".to_string());
    }
    let Some((start, end)) = *ctx.last_yank else {
        return KillOutcome::Handled;
    };
    if !ctx.buffer.delete_region(start, end) {
        return KillOutcome::Handled;
    }
    let Some(text) = ctx.ring.yank_pop() else {
        return KillOutcome::Handled;
    };
    ctx.buffer.set_point(start);
    let start = ctx.buffer.point();
    ctx.buffer.insert_str(&text);
    let end = ctx.buffer.point();
    *ctx.last_yank = Some((start, end));
    *ctx.last_command = LastCommand::Yank;
    KillOutcome::Handled
}

/// Whether `row` is currently within the buffer viewport.
fn visible_row(buffer: &Buffer, row: usize, height: usize) -> bool {
    let height = height.max(1);
    let point = buffer.point();
    let mut top = buffer.scroll();
    if point.row < top {
        top = point.row;
    }
    if point.row >= top + height {
        top = point.row + 1 - height;
    }
    row >= top && row < top + height
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Line;

    fn setup(text: &str) -> (Buffer, KillRing, Option<(Pos, Pos)>, LastCommand) {
        let mut buffer = Buffer::read_only_from(vec![Line::plain(text)]);
        buffer.set_read_only(false);
        (buffer, KillRing::new(), None, LastCommand::Other)
    }

    fn ctx<'a>(
        buffer: &'a mut Buffer,
        ring: &'a mut KillRing,
        last_yank: &'a mut Option<(Pos, Pos)>,
        last_command: &'a mut LastCommand,
    ) -> KillContext<'a> {
        KillContext {
            buffer,
            ring,
            last_yank,
            last_command,
            clipboard: false,
            height: 10,
            now: Instant::now(),
        }
    }

    #[test]
    fn kill_state_owns_the_ring_and_last_yank() {
        let mut state = KillState::new(false);
        let mut buffer = Buffer::read_only_from(vec![Line::plain("abcdef")]);
        buffer.set_read_only(false);
        let mut last_command = LastCommand::Other;
        buffer.set_point(Pos::new(0, 1));
        buffer.set_mark();
        buffer.set_point(Pos::new(0, 4));
        assert!(matches!(
            state.kill_region(
                &mut buffer,
                &mut last_command,
                LastCommand::Other,
                10,
                Instant::now()
            ),
            KillOutcome::Handled
        ));
        assert_eq!(state.ring.current().as_deref(), Some("bcd"));
        assert_eq!(last_command, LastCommand::Kill);

        assert!(matches!(
            state.yank(&mut buffer, &mut last_command, 10, Instant::now()),
            KillOutcome::Handled
        ));
        assert_eq!(buffer.line_text(0), "abcdef");
        assert_eq!(last_command, LastCommand::Yank);
        assert!(state.last_yank.is_some());
    }

    #[test]
    fn copy_region_flashes_when_visible() {
        let (mut buffer, mut ring, mut last_yank, mut last_command) = setup("abcdef");
        buffer.set_point(Pos::new(0, 1));
        buffer.set_mark();
        buffer.set_point(Pos::new(0, 4));
        let mut c = ctx(&mut buffer, &mut ring, &mut last_yank, &mut last_command);
        let outcome = copy_region(&mut c, LastCommand::Other);
        assert!(matches!(outcome, KillOutcome::Copied { flash: Some(_) }));
        assert_eq!(c.buffer.point(), Pos::new(0, 1));
        assert_eq!(c.ring.current().as_deref(), Some("bcd"));
        assert_eq!(*c.last_command, LastCommand::Kill);
    }

    #[test]
    fn kill_region_deletes_and_saves() {
        let (mut buffer, mut ring, mut last_yank, mut last_command) = setup("abcdef");
        buffer.set_point(Pos::new(0, 1));
        buffer.set_mark();
        buffer.set_point(Pos::new(0, 4));
        let mut c = ctx(&mut buffer, &mut ring, &mut last_yank, &mut last_command);
        assert_eq!(
            kill_region(&mut c, LastCommand::Other),
            KillOutcome::Handled
        );
        assert_eq!(c.buffer.line_text(0), "aef");
        assert_eq!(c.ring.current().as_deref(), Some("bcd"));
    }

    #[test]
    fn yank_and_yank_pop_cycle_the_ring() {
        let (mut buffer, mut ring, mut last_yank, mut last_command) = setup("");
        ring.push("one", false);
        ring.push("two", false);
        let mut c = ctx(&mut buffer, &mut ring, &mut last_yank, &mut last_command);
        assert_eq!(yank(&mut c), KillOutcome::Handled);
        assert_eq!(c.buffer.line_text(0), "two");
        assert_eq!(yank_pop(&mut c, LastCommand::Yank), KillOutcome::Handled);
        assert_eq!(c.buffer.line_text(0), "one");
    }

    #[test]
    fn read_only_buffers_report_it() {
        let mut buffer = Buffer::read_only_from(vec![Line::plain("abc")]);
        let mut ring = KillRing::new();
        ring.push("x", false);
        let mut last_yank = None;
        let mut last_command = LastCommand::Other;
        let mut c = ctx(&mut buffer, &mut ring, &mut last_yank, &mut last_command);
        assert_eq!(
            yank(&mut c),
            KillOutcome::Message("Text is read-only".to_string())
        );
    }
}
