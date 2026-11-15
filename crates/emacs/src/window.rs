//! Window layout: a binary tree of splits, per-window views, and helpers.

use ratatui::layout::Rect;

use crate::buffer::{Buffer, Pos};

/// A window's saved view of its buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowView {
    pub point: Pos,
    pub scroll: usize,
    pub scroll_sub: usize,
    pub width: usize,
}

/// A stable identifier for a window.
pub type WindowId = u64;

/// A buffer previously shown in a window, with the view it had there.
#[derive(Debug, Clone, Copy)]
pub struct WindowHistoryEntry {
    pub buffer: usize,
    pub view: WindowView,
}

/// One window: a buffer plus its saved view and previous-buffer history.
#[derive(Debug, Clone)]
pub struct Window {
    pub id: WindowId,
    pub buffer: usize,
    pub view: WindowView,
    pub prev_buffers: Vec<WindowHistoryEntry>,
}

/// How a window is divided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Top and bottom.
    Below,
    /// Left and right.
    Right,
}

/// The binary tree describing the window layout.
#[derive(Debug, Clone)]
pub enum WindowTree {
    Leaf(WindowId),
    Split {
        axis: SplitAxis,
        first_weight: u16,
        second_weight: u16,
        first: Box<WindowTree>,
        second: Box<WindowTree>,
    },
}

/// A split boundary that can be dragged with the mouse.
#[derive(Debug, Clone)]
pub struct Divider {
    pub axis: SplitAxis,
    pub rect: Rect,
    pub container: Rect,
    pub path: Vec<usize>,
}

pub fn capture_view(buffer: &Buffer) -> WindowView {
    WindowView {
        point: buffer.point(),
        scroll: buffer.scroll(),
        scroll_sub: buffer.scroll_sub(),
        width: buffer.width(),
    }
}

pub fn restore_view(buffer: &mut Buffer, view: WindowView) {
    buffer.set_width(view.width);
    buffer.set_point(view.point);
    buffer.set_view_top(view.scroll, view.scroll_sub);
}

/// Emacs's `buffer-size`: text characters plus the newline between lines.
pub fn buffer_char_size(buffer: &Buffer) -> usize {
    let text: usize = (0..buffer.len())
        .map(|row| buffer.line(row).char_len())
        .sum();
    text + buffer.len().saturating_sub(1)
}

pub fn divider_contains(rect: Rect, column: u16, row: u16) -> bool {
    let column = u32::from(column);
    let row = u32::from(row);
    let left = u32::from(rect.x);
    let top = u32::from(rect.y);
    column >= left
        && column < left + u32::from(rect.width)
        && row >= top
        && row < top + u32::from(rect.height)
}

/// The gap between two horizontal intervals.
pub fn interval_gap(start: u32, end: u32, other_start: u32, other_end: u32) -> u32 {
    if end <= other_start {
        other_start - end
    } else {
        start.saturating_sub(other_end)
    }
}

/// The window ids in tree order.
pub fn window_ids(tree: &WindowTree, out: &mut Vec<WindowId>) {
    match tree {
        WindowTree::Leaf(id) => out.push(*id),
        WindowTree::Split { first, second, .. } => {
            window_ids(first, out);
            window_ids(second, out);
        }
    }
}

/// Split the leaf `target` in two, adding `new_id` as the second window.
pub fn split_leaf(
    tree: &mut WindowTree,
    target: WindowId,
    axis: SplitAxis,
    new_id: WindowId,
) -> bool {
    match tree {
        WindowTree::Leaf(id) if *id == target => {
            *tree = WindowTree::Split {
                axis,
                first_weight: 1,
                second_weight: 1,
                first: Box::new(WindowTree::Leaf(*id)),
                second: Box::new(WindowTree::Leaf(new_id)),
            };
            true
        }
        WindowTree::Leaf(_) => false,
        WindowTree::Split { first, second, .. } => {
            split_leaf(first, target, axis, new_id) || split_leaf(second, target, axis, new_id)
        }
    }
}

/// Resize the split at `path` to the given weights.
pub fn resize_split(
    tree: &mut WindowTree,
    path: &[usize],
    first_weight: u16,
    second_weight: u16,
) -> bool {
    let WindowTree::Split {
        first_weight: current_first,
        second_weight: current_second,
        first,
        second,
        ..
    } = tree
    else {
        return false;
    };
    match path.first() {
        None => {
            *current_first = first_weight;
            *current_second = second_weight;
            true
        }
        Some(0) => resize_split(first, &path[1..], first_weight, second_weight),
        Some(1) => resize_split(second, &path[1..], first_weight, second_weight),
        Some(_) => false,
    }
}

/// Remove `target`, collapsing its parent. `None` means the whole tree was the
/// removed leaf.
pub fn remove_leaf(tree: WindowTree, target: WindowId) -> Option<WindowTree> {
    match tree {
        WindowTree::Leaf(id) if id == target => None,
        WindowTree::Leaf(_) => Some(tree),
        WindowTree::Split {
            axis,
            first_weight,
            second_weight,
            first,
            second,
        } => {
            let first = remove_leaf(*first, target);
            let second = remove_leaf(*second, target);
            match (first, second) {
                (None, None) => None,
                (Some(first), None) => Some(first),
                (None, Some(second)) => Some(second),
                (Some(first), Some(second)) => Some(WindowTree::Split {
                    axis,
                    first_weight,
                    second_weight,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_remove_round_trip() {
        let mut tree = WindowTree::Leaf(1);
        assert!(split_leaf(&mut tree, 1, SplitAxis::Right, 2));
        let mut ids = Vec::new();
        window_ids(&tree, &mut ids);
        assert_eq!(ids, vec![1, 2]);
        let tree = remove_leaf(tree, 2).unwrap();
        assert!(matches!(tree, WindowTree::Leaf(1)));
    }

    #[test]
    fn resize_walks_the_path() {
        let mut tree = WindowTree::Split {
            axis: SplitAxis::Right,
            first_weight: 1,
            second_weight: 1,
            first: Box::new(WindowTree::Leaf(1)),
            second: Box::new(WindowTree::Leaf(2)),
        };
        assert!(resize_split(&mut tree, &[], 3, 7));
        let WindowTree::Split {
            first_weight,
            second_weight,
            ..
        } = tree
        else {
            panic!("expected split");
        };
        assert_eq!((first_weight, second_weight), (3, 7));
    }
}
