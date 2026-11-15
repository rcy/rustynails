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

/// A direction for `M-g M-f/b/p/n` window movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowDirection {
    Left,
    Right,
    Up,
    Down,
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

/// A divider drag in progress.
#[derive(Debug, Clone)]
pub struct DividerDrag {
    pub axis: SplitAxis,
    pub container: Rect,
    pub path: Vec<usize>,
}

impl DividerDrag {
    pub fn from_divider(divider: &Divider) -> Self {
        DividerDrag {
            axis: divider.axis,
            container: divider.container,
            path: divider.path.clone(),
        }
    }

    /// Move the divider under the pointer, clamping to the split's usable
    /// range. Returns whether the tree was resized.
    pub fn resize(&self, tree: &mut WindowTree, column: u16, row: u16) -> bool {
        let (first_weight, second_weight) = match self.axis {
            SplitAxis::Right => {
                if self.container.width < 3 {
                    return false;
                }
                let content = u32::from(self.container.width) - 1;
                let x = u32::from(column).clamp(
                    u32::from(self.container.x) + 1,
                    u32::from(self.container.x) + content - 1,
                );
                let first = x - u32::from(self.container.x);
                (first as u16, (content - first) as u16)
            }
            SplitAxis::Below => {
                if self.container.height < 4 {
                    return false;
                }
                let total = u32::from(self.container.height);
                let y = u32::from(row).clamp(
                    u32::from(self.container.y) + 1,
                    u32::from(self.container.y) + total - 3,
                );
                let first = y - u32::from(self.container.y) + 1;
                (first as u16, (total - first) as u16)
            }
        };
        resize_split(tree, &self.path, first_weight, second_weight)
    }
}

/// The divider under `(column, row)`, ready to drag.
pub fn divider_drag_at(dividers: &[Divider], column: u16, row: u16) -> Option<DividerDrag> {
    dividers
        .iter()
        .find(|divider| divider_contains(divider.rect, column, row))
        .map(DividerDrag::from_divider)
}

/// The displayed number for a window: 1-9, then 0 for the tenth window.
pub fn display_number(index: usize) -> Option<u8> {
    match index {
        0..=8 => Some(index as u8 + 1),
        9 => Some(0),
        _ => None,
    }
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

/// The window in `direction` from the active one, preferring alignment over
/// distance.
pub fn neighbor(
    active: WindowId,
    areas: &[(WindowId, Rect)],
    direction: WindowDirection,
) -> Option<WindowId> {
    let active_id = active;
    let active = areas
        .iter()
        .find(|(id, _)| *id == active_id)
        .map(|(_, area)| *area)?;
    let active_left = u32::from(active.x);
    let active_top = u32::from(active.y);
    let active_right = active_left + u32::from(active.width);
    let active_bottom = active_top + u32::from(active.height);

    let mut best: Option<(u32, WindowId)> = None;
    for (id, area) in areas {
        if *id == active_id {
            continue;
        }
        let left = u32::from(area.x);
        let top = u32::from(area.y);
        let right = left + u32::from(area.width);
        let bottom = top + u32::from(area.height);
        let (in_direction, primary, perpendicular) = match direction {
            WindowDirection::Right if left >= active_right => (
                true,
                left - active_right,
                interval_gap(top, bottom, active_top, active_bottom),
            ),
            WindowDirection::Left if right <= active_left => (
                true,
                active_left - right,
                interval_gap(top, bottom, active_top, active_bottom),
            ),
            WindowDirection::Down if top >= active_bottom => (
                true,
                top - active_bottom,
                interval_gap(left, right, active_left, active_right),
            ),
            WindowDirection::Up if bottom <= active_top => (
                true,
                active_top - bottom,
                interval_gap(left, right, active_left, active_right),
            ),
            _ => (false, 0, 0),
        };
        if !in_direction {
            continue;
        }
        let score = primary + perpendicular * 2;
        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, *id));
        }
    }
    best.map(|(_, id)| id)
}

/// Split side-by-side when the screen is wider than it is tall.
pub fn sensible_split_axis(columns: usize, rows: usize) -> SplitAxis {
    if columns > rows {
        SplitAxis::Right
    } else {
        SplitAxis::Below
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
    fn display_number_maps_the_tenth_window_to_zero() {
        assert_eq!(display_number(0), Some(1));
        assert_eq!(display_number(8), Some(9));
        assert_eq!(display_number(9), Some(0));
        assert_eq!(display_number(10), None);
    }

    #[test]
    fn neighbor_finds_windows_in_each_direction() {
        let areas = vec![
            (1, Rect::new(0, 0, 10, 10)),
            (2, Rect::new(11, 0, 10, 10)),
            (3, Rect::new(0, 11, 10, 10)),
        ];
        assert_eq!(neighbor(1, &areas, WindowDirection::Right), Some(2));
        assert_eq!(neighbor(1, &areas, WindowDirection::Down), Some(3));
        assert_eq!(neighbor(1, &areas, WindowDirection::Left), None);
        assert_eq!(neighbor(1, &areas, WindowDirection::Up), None);
    }

    #[test]
    fn divider_drag_clamps_and_resizes() {
        let mut tree = WindowTree::Split {
            axis: SplitAxis::Right,
            first_weight: 1,
            second_weight: 1,
            first: Box::new(WindowTree::Leaf(1)),
            second: Box::new(WindowTree::Leaf(2)),
        };
        let drag = DividerDrag {
            axis: SplitAxis::Right,
            container: Rect::new(0, 0, 21, 10),
            path: Vec::new(),
        };
        assert!(drag.resize(&mut tree, 6, 0));
        let WindowTree::Split {
            first_weight,
            second_weight,
            ..
        } = tree
        else {
            panic!("expected split");
        };
        assert_eq!((first_weight, second_weight), (6, 14));

        let mut stacked = WindowTree::Split {
            axis: SplitAxis::Below,
            first_weight: 1,
            second_weight: 1,
            first: Box::new(WindowTree::Leaf(1)),
            second: Box::new(WindowTree::Leaf(2)),
        };
        let drag = DividerDrag {
            axis: SplitAxis::Below,
            container: Rect::new(0, 0, 10, 11),
            path: Vec::new(),
        };
        assert!(drag.resize(&mut stacked, 0, 4));
        let WindowTree::Split {
            first_weight,
            second_weight,
            ..
        } = stacked
        else {
            panic!("expected split");
        };
        assert_eq!((first_weight, second_weight), (5, 6));
    }

    #[test]
    fn divider_drag_rejects_containers_that_are_too_small() {
        let mut tree = WindowTree::Leaf(1);
        let drag = DividerDrag {
            axis: SplitAxis::Right,
            container: Rect::new(0, 0, 2, 1),
            path: Vec::new(),
        };
        assert!(!drag.resize(&mut tree, 1, 0));
        let drag = DividerDrag {
            axis: SplitAxis::Below,
            container: Rect::new(0, 0, 1, 3),
            path: Vec::new(),
        };
        assert!(!drag.resize(&mut tree, 0, 1));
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
