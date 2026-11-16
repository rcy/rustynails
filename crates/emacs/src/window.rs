//! Window layout: a binary tree of splits, per-window views, and helpers.

use ratatui::layout::Rect;

use crate::buffer::{Buffer, Pos, RowMap};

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

/// How many previous buffers each window remembers.
const WINDOW_HISTORY_DEPTH: usize = 16;

/// A complete window layout: the window list, active window, split tree, and
/// mouse-drag state.
#[derive(Debug, Clone)]
pub struct WindowSet {
    windows: Vec<Window>,
    active: WindowId,
    tree: WindowTree,
    next_id: WindowId,
    areas: Vec<(WindowId, Rect)>,
    dividers: Vec<Divider>,
    drag: Option<DividerDrag>,
    show_numbers: bool,
}

impl WindowSet {
    /// An empty set, for constructing an app before its buffers exist.
    pub fn empty() -> Self {
        WindowSet {
            windows: Vec::new(),
            active: 0,
            tree: WindowTree::Leaf(0),
            next_id: 1,
            areas: Vec::new(),
            dividers: Vec::new(),
            drag: None,
            show_numbers: false,
        }
    }

    /// A one-window layout showing `buffer`.
    pub fn new(buffer: usize, view: WindowView) -> Self {
        let mut set = WindowSet::empty();
        let id = set.next_id;
        set.next_id += 1;
        set.windows.push(Window {
            id,
            buffer,
            view,
            prev_buffers: Vec::new(),
        });
        set.active = id;
        set.tree = WindowTree::Leaf(id);
        set
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn active_id(&self) -> WindowId {
        self.active
    }

    pub fn tree(&self) -> &WindowTree {
        &self.tree
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|window| window.id == id)
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|window| window.id == id)
    }

    pub fn find_buffer_window(&self, buffer: usize) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|window| window.buffer == buffer)
            .map(|window| window.id)
    }

    pub fn areas(&self) -> &[(WindowId, Rect)] {
        &self.areas
    }

    pub fn set_areas(&mut self, areas: Vec<(WindowId, Rect)>) {
        self.areas = areas;
    }

    pub fn area_width(&self, id: WindowId) -> Option<usize> {
        self.areas
            .iter()
            .find(|(window, _)| *window == id)
            .map(|(_, area)| usize::from(area.width))
    }

    pub fn dividers(&self) -> &[Divider] {
        &self.dividers
    }

    pub fn set_dividers(&mut self, dividers: Vec<Divider>) {
        self.dividers = dividers;
    }

    pub fn show_numbers(&self) -> bool {
        self.show_numbers
    }

    pub fn set_show_numbers(&mut self, show: bool) {
        self.show_numbers = show;
    }

    pub fn ids(&self) -> Vec<WindowId> {
        let mut ids = Vec::with_capacity(self.windows.len());
        window_ids(&self.tree, &mut ids);
        ids
    }

    pub fn number(&self, id: WindowId) -> Option<u8> {
        let index = self.ids().iter().position(|window| *window == id)?;
        display_number(index)
    }

    /// Save the active window's current buffer and view before switching.
    pub fn save_active_view(&mut self, current: usize, view: WindowView) {
        if let Some(window) = self.window_mut(self.active) {
            window.buffer = current;
            window.view = view;
        }
    }

    pub fn set_window_view(&mut self, id: WindowId, view: WindowView) {
        if let Some(window) = self.window_mut(id) {
            window.view = view;
        }
    }

    pub fn set_buffer_view(&mut self, buffer: usize, view: WindowView) {
        for window in &mut self.windows {
            if window.buffer == buffer {
                window.view = view;
            }
        }
    }

    /// Translate every stored view of `buffer` through a rewrap's row map.
    pub fn remap_buffer_views(&mut self, buffer: usize, source: &Buffer, map: &RowMap) {
        let remap = |view: &mut WindowView| {
            let last = source.last_row();
            let row = map.get(view.point.row).min(last);
            let col = view.point.col.min(source.line(row).char_len());
            view.point = Pos::new(row, col);
            view.scroll = map.get(view.scroll).min(last);
            view.scroll_sub = 0;
        };
        for window in &mut self.windows {
            if window.buffer == buffer {
                remap(&mut window.view);
            }
            for entry in &mut window.prev_buffers {
                if entry.buffer == buffer {
                    remap(&mut entry.view);
                }
            }
        }
    }

    /// Show `idx` in a window, recording the buffer it was showing before.
    pub fn set_window_buffer(&mut self, id: WindowId, idx: usize, view: WindowView) {
        let Some(pos) = self.windows.iter().position(|window| window.id == id) else {
            return;
        };
        if self.windows[pos].buffer == idx {
            self.windows[pos].view = view;
            return;
        }
        let (buffer, old_view) = (self.windows[pos].buffer, self.windows[pos].view);
        let history = &mut self.windows[pos].prev_buffers;
        history.retain(|entry| entry.buffer != buffer);
        history.insert(
            0,
            WindowHistoryEntry {
                buffer,
                view: old_view,
            },
        );
        history.truncate(WINDOW_HISTORY_DEPTH);
        let window = &mut self.windows[pos];
        window.buffer = idx;
        window.view = view;
    }

    /// Select `id`, saving the old active view. Returns the selected buffer and
    /// view for the app to restore into its own buffer state.
    pub fn select(
        &mut self,
        id: WindowId,
        current: usize,
        current_view: WindowView,
    ) -> Option<(usize, WindowView)> {
        if id == self.active {
            return None;
        }
        let pos = self.windows.iter().position(|window| window.id == id)?;
        self.save_active_view(current, current_view);
        let (buffer, view) = (self.windows[pos].buffer, self.windows[pos].view);
        self.active = id;
        Some((buffer, view))
    }

    /// Split the active window. Returns the new window id.
    pub fn split(
        &mut self,
        axis: SplitAxis,
        columns: usize,
        rows: usize,
        current: usize,
        current_view: WindowView,
    ) -> Result<WindowId, &'static str> {
        let too_small = match axis {
            SplitAxis::Below => rows < 3,
            SplitAxis::Right => columns < 4,
        };
        if too_small {
            return Err("Window too small to split");
        }
        self.save_active_view(current, current_view);
        let old = self.active;
        let new_id = self.next_id;
        self.next_id += 1;
        self.windows.push(Window {
            id: new_id,
            buffer: current,
            view: current_view,
            prev_buffers: Vec::new(),
        });
        if !split_leaf(&mut self.tree, old, axis, new_id) {
            self.windows.pop();
            return Err("Window too small to split");
        }
        Ok(new_id)
    }

    /// Insert an inactive window above the active window and keep the active
    /// window selected. `rows` is the active pane's total height including its
    /// mode line; `first_rows` is the new pane's total height including its
    /// mode line.
    pub fn insert_above(
        &mut self,
        buffer: usize,
        view: WindowView,
        rows: usize,
        first_rows: usize,
        current: usize,
        current_view: WindowView,
    ) -> Result<WindowId, &'static str> {
        let used = first_rows.max(2);
        if rows <= used + 2 {
            return Err("Window too small for spell choices");
        }
        self.save_active_view(current, current_view);
        let old = self.active;
        let new_id = self.next_id;
        self.next_id += 1;
        self.windows.push(Window {
            id: new_id,
            buffer,
            view,
            prev_buffers: Vec::new(),
        });
        let rest = rows - used;
        if !split_leaf_first(
            &mut self.tree,
            old,
            SplitAxis::Below,
            new_id,
            used as u16,
            rest as u16,
        ) {
            self.windows.pop();
            return Err("Window too small for spell choices");
        }
        Ok(new_id)
    }

    /// Remove a non-active window and collapse its parent split.
    pub fn remove_window(&mut self, id: WindowId) -> bool {
        if id == self.active || self.windows.len() <= 1 {
            return false;
        }
        let old_tree = self.tree.clone();
        match remove_leaf(old_tree, id) {
            Some(tree) => {
                self.tree = tree;
                self.windows.retain(|window| window.id != id);
                true
            }
            None => false,
        }
    }

    /// Resize a window's parent split. The target must be the first child.
    pub fn resize_window(&mut self, id: WindowId, rows: usize, first_rows: usize) -> bool {
        let used = first_rows.max(2);
        if rows <= used + 2 {
            return false;
        }
        resize_leaf_split(&mut self.tree, id, used as u16, (rows - used) as u16)
    }

    /// Delete the active window, returning the newly active buffer and view.
    pub fn delete_active(&mut self) -> Option<(usize, WindowView)> {
        if self.windows.len() <= 1 {
            return None;
        }
        let old = self.active;
        let before = self.ids();
        let pos = before.iter().position(|id| *id == old).unwrap_or(0);
        let tree = std::mem::replace(&mut self.tree, WindowTree::Leaf(old));
        self.tree = remove_leaf(tree, old).unwrap_or(WindowTree::Leaf(old));
        self.windows.retain(|window| window.id != old);
        let after = self.ids();
        let new_id = after.get(pos).copied().or_else(|| after.last().copied())?;
        let (buffer, view) = {
            let window = self.windows.iter().find(|window| window.id == new_id)?;
            (window.buffer, window.view)
        };
        self.active = new_id;
        Some((buffer, view))
    }

    /// Keep only the active window. Returns false when there is nothing to do.
    pub fn delete_others(&mut self, current: usize, current_view: WindowView) -> bool {
        if self.windows.len() <= 1 {
            return false;
        }
        let active = self.active;
        self.save_active_view(current, current_view);
        self.windows.retain(|window| window.id == active);
        self.tree = WindowTree::Leaf(active);
        true
    }

    /// The next window in tree order, if there is more than one.
    pub fn next_id(&self) -> Option<WindowId> {
        let ids = self.ids();
        if ids.len() <= 1 {
            return None;
        }
        let pos = ids.iter().position(|id| *id == self.active).unwrap_or(0);
        Some(ids[(pos + 1) % ids.len()])
    }

    pub fn focus_number(&self, number: u8) -> Option<WindowId> {
        let index = if number == 0 {
            9
        } else {
            usize::from(number.saturating_sub(1))
        };
        self.ids().get(index).copied()
    }

    pub fn focus_direction(&self, direction: WindowDirection) -> Option<WindowId> {
        neighbor(self.active, &self.areas, direction)
    }

    /// Per-window kill replacements, chosen from each window's own history
    /// before buffer indices shift.
    pub fn kill_replacements(
        &self,
        idx: usize,
        buffer_count: usize,
    ) -> Vec<(WindowId, Option<WindowHistoryEntry>)> {
        self.windows
            .iter()
            .filter(|window| window.buffer == idx)
            .map(|window| {
                let entry = window
                    .prev_buffers
                    .iter()
                    .find(|entry| entry.buffer != idx && entry.buffer < buffer_count)
                    .copied();
                (window.id, entry)
            })
            .collect()
    }

    /// Shift window buffers and history after `idx` is removed, applying each
    /// window's chosen replacement. Returns the active window's new selection.
    pub fn remove_buffer(
        &mut self,
        idx: usize,
        fallback: usize,
        fallback_view: WindowView,
        replacements: Vec<(WindowId, Option<WindowHistoryEntry>)>,
    ) -> Option<(usize, WindowView)> {
        for window in &mut self.windows {
            if let Some(buffer) = crate::registry::index_after_removing(window.buffer, idx) {
                window.buffer = buffer;
            }
            window.prev_buffers.retain(|entry| entry.buffer != idx);
            for entry in &mut window.prev_buffers {
                if entry.buffer > idx {
                    entry.buffer -= 1;
                }
            }
        }
        let mut active_replacement = None;
        for (id, entry) in replacements {
            let (buffer, view) = match entry {
                Some(entry) => (
                    crate::registry::index_after_removing(entry.buffer, idx).unwrap_or(fallback),
                    entry.view,
                ),
                None => (fallback, fallback_view),
            };
            if let Some(window) = self.windows.iter_mut().find(|window| window.id == id) {
                window.buffer = buffer;
                window.view = view;
            }
            if id == self.active {
                active_replacement = Some((buffer, view));
            }
        }
        if active_replacement.is_none() {
            if let Some(window) = self.window_mut(self.active) {
                if window.buffer == idx {
                    window.buffer = fallback;
                    window.view = fallback_view;
                    active_replacement = Some((fallback, fallback_view));
                }
            }
        }
        active_replacement
    }

    /// The active window's previous buffer, excluding `current`.
    pub fn active_history_previous(&self, current: usize) -> Option<usize> {
        self.window(self.active)?
            .prev_buffers
            .iter()
            .find(|entry| entry.buffer != current)
            .map(|entry| entry.buffer)
    }

    pub fn set_active_buffer(&mut self, buffer: usize) {
        if let Some(window) = self.window_mut(self.active) {
            window.buffer = buffer;
        }
    }

    /// Start a divider drag at `(column, row)`, returning whether one was hit.
    pub fn start_drag_at(&mut self, column: u16, row: u16) -> bool {
        self.drag = divider_drag_at(&self.dividers, column, row);
        self.drag.is_some()
    }

    pub fn drag_to(&mut self, column: u16, row: u16) -> bool {
        let Some(drag) = self.drag.clone() else {
            return false;
        };
        drag.resize(&mut self.tree, column, row)
    }

    pub fn end_drag(&mut self) {
        self.drag = None;
    }
}

impl std::ops::Deref for WindowSet {
    type Target = [Window];

    fn deref(&self) -> &Self::Target {
        &self.windows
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

/// Split the leaf `target` in two, adding `new_id` as the first window.
pub fn split_leaf_first(
    tree: &mut WindowTree,
    target: WindowId,
    axis: SplitAxis,
    new_id: WindowId,
    first_weight: u16,
    second_weight: u16,
) -> bool {
    match tree {
        WindowTree::Leaf(id) if *id == target => {
            *tree = WindowTree::Split {
                axis,
                first_weight,
                second_weight,
                first: Box::new(WindowTree::Leaf(new_id)),
                second: Box::new(WindowTree::Leaf(*id)),
            };
            true
        }
        WindowTree::Leaf(_) => false,
        WindowTree::Split { first, second, .. } => {
            split_leaf_first(first, target, axis, new_id, first_weight, second_weight)
                || split_leaf_first(second, target, axis, new_id, first_weight, second_weight)
        }
    }
}

/// Resize the split that directly contains `target`, when `target` is its
/// first child.
pub fn resize_leaf_split(
    tree: &mut WindowTree,
    target: WindowId,
    first_weight: u16,
    second_weight: u16,
) -> bool {
    match tree {
        WindowTree::Leaf(_) => false,
        WindowTree::Split {
            first_weight: current_first,
            second_weight: current_second,
            first,
            second,
            ..
        } => {
            if matches!(first.as_ref(), WindowTree::Leaf(id) if *id == target) {
                *current_first = first_weight;
                *current_second = second_weight;
                return true;
            }
            resize_leaf_split(first, target, first_weight, second_weight)
                || resize_leaf_split(second, target, first_weight, second_weight)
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

    fn view(scroll: usize) -> WindowView {
        WindowView {
            point: Pos::new(0, 0),
            scroll,
            scroll_sub: 0,
            width: 80,
        }
    }

    #[test]
    fn remap_buffer_views_follows_a_rewrap() {
        use crate::buffer::Line;

        let line = Line::plain("word ".repeat(10).trim_end().to_string());
        let mut source = Buffer::read_only_from(line.wrap(20));
        let map = source.rewrap_lines(80);

        let mut set = WindowSet::new(
            0,
            WindowView {
                point: Pos::new(2, 3),
                scroll: 2,
                scroll_sub: 1,
                width: 20,
            },
        );
        let id = set.active_id();
        set.remap_buffer_views(0, &source, &map);

        let view = set.window(id).unwrap().view;
        assert_eq!(view.point.row, 0);
        assert!(view.point.col <= source.line(0).char_len());
        assert_eq!(view.scroll, 0);
        assert_eq!(view.scroll_sub, 0);
    }

    #[test]
    fn insert_above_keeps_the_source_active_and_removes_cleanly() {
        let mut set = WindowSet::new(0, view(0));
        let source = set.active_id();
        let choices = set.insert_above(1, view(0), 21, 3, 0, view(0)).unwrap();
        assert_eq!(set.ids(), vec![choices, source]);
        assert_eq!(set.active_id(), source);
        assert!(set.resize_window(choices, 21, 5));
        assert!(set.remove_window(choices));
        assert_eq!(set.ids(), vec![source]);
        assert_eq!(set.active_id(), source);
    }

    #[test]
    fn insert_above_rejects_a_window_that_is_too_short() {
        let mut set = WindowSet::new(0, view(0));
        assert_eq!(
            set.insert_above(1, view(0), 5, 3, 0, view(0)),
            Err("Window too small for spell choices")
        );
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn window_set_splits_selects_and_deletes() {
        let mut set = WindowSet::new(0, view(0));
        let first = set.active_id();
        let second = set.split(SplitAxis::Right, 80, 24, 0, view(0)).unwrap();
        assert_eq!(set.ids(), vec![first, second]);
        assert_eq!(set.next_id(), Some(second));
        assert_eq!(set.number(second), Some(2));

        assert_eq!(set.select(second, 0, view(0)), Some((0, view(0))));
        assert_eq!(set.active_id(), second);
        assert_eq!(set.delete_active(), Some((0, view(0))));
        assert_eq!(set.ids(), vec![first]);
        assert!(set.delete_active().is_none());
    }

    #[test]
    fn window_set_rejects_tiny_splits_and_keeps_other_windows() {
        let mut set = WindowSet::new(0, view(0));
        assert_eq!(
            set.split(SplitAxis::Below, 80, 2, 0, view(0)),
            Err("Window too small to split")
        );
        assert!(!set.delete_others(0, view(0)));
        let second = set.split(SplitAxis::Below, 80, 24, 0, view(0)).unwrap();
        assert_eq!(set.len(), 2);
        assert!(set.delete_others(0, view(0)));
        assert_eq!(set.ids(), vec![set.active_id()]);
        assert_ne!(set.active_id(), second);
    }

    #[test]
    fn window_set_repairs_each_window_from_its_own_history() {
        let mut set = WindowSet::new(0, view(0));
        set.set_window_buffer(set.active_id(), 1, view(1));
        let second = set.split(SplitAxis::Right, 80, 24, 1, view(1)).unwrap();
        set.select(second, 1, view(1));
        set.set_window_buffer(second, 2, view(2));
        set.set_window_buffer(second, 1, view(1));

        let replacements = set.kill_replacements(1, 3);
        assert_eq!(replacements.len(), 2);
        let active_replacement = set.remove_buffer(1, 0, view(0), replacements);
        assert_eq!(active_replacement, Some((1, view(2))));
        let first = set.ids()[0];
        assert_eq!(set.window(first).unwrap().buffer, 0);
        assert_eq!(set.window(second).unwrap().buffer, 1);
        assert_eq!(set.window(second).unwrap().view, view(2));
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
