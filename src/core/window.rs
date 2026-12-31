//! Window management for splits.

use crate::core::{position::Position, Buffer, Cursor};
use std::rc::Rc;

/// A window view into a buffer.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Window {
    /// The buffer this window views.
    pub buffer: Rc<Buffer>,
    /// Cursor position in this window.
    pub cursor: Cursor,
    /// Window height (rows).
    pub height: usize,
    /// Window width (columns).
    pub width: usize,
    /// Window top-left position (row, col) in the terminal.
    pub position: (usize, usize),
    /// Whether this is the active window.
    pub active: bool,
    /// Window ID for identification.
    pub id: usize,
    pub right_separator: bool,
}

static WINDOW_ID_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[allow(dead_code)]
impl Window {
    /// Create a new window viewing a buffer.
    pub fn new(buffer: Rc<Buffer>, height: usize, width: usize, position: (usize, usize)) -> Self {
        let cursor = buffer.cursor();
        let id = WINDOW_ID_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        Self {
            buffer,
            cursor,
            height,
            width,
            position,
            active: true,
            id,
            right_separator: false,
        }
    }

    /// Create a new window with the same buffer (split).
    pub fn split(&self, height: usize, width: usize, position: (usize, usize)) -> Self {
        Self::new(self.buffer.clone(), height, width, position)
    }

    /// Set the cursor position.
    pub fn set_cursor(&mut self, position: Position) {
        self.cursor.set_position(self.buffer.rope(), position);
    }

    /// Set the cursor offset.
    pub fn set_cursor_offset(&mut self, offset: usize) {
        self.cursor.set_offset(self.buffer.rope(), offset);
    }

    /// Get the window's visible area (for scrolling).
    pub fn visible_range(&self) -> (usize, usize) {
        self.visible_range_for_height(self.height)
    }

    /// Return buffer rows visible in a viewport of the given height.
    pub fn visible_range_for_height(&self, height: usize) -> (usize, usize) {
        let lines = self.buffer.len_lines();
        let start = self
            .cursor
            .position
            .row
            .saturating_sub(height / 2)
            .min(lines.saturating_sub(height));
        (start, start.saturating_add(height).min(lines))
    }
}

/// Window manager handles multiple windows.
#[allow(dead_code)]
pub struct WindowManager {
    pub windows: Vec<Window>,
    pub active_window_idx: Option<usize>,
    pub layout: Layout,
    root: SplitNode,
    height: usize,
    width: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Layout {
    Single,
    HorizontalSplit,
    VerticalSplit,
    Mixed,
}

#[derive(Debug, Clone)]
enum SplitNode {
    Leaf(usize),
    Split(Layout, Box<SplitNode>, Box<SplitNode>),
}

impl SplitNode {
    fn split(&mut self, id: usize, new_id: usize, layout: Layout) {
        match self {
            Self::Leaf(current) if *current == id => {
                *self = Self::Split(
                    layout,
                    Box::new(Self::Leaf(id)),
                    Box::new(Self::Leaf(new_id)),
                );
            }
            Self::Split(_, first, second) => {
                first.split(id, new_id, layout);
                second.split(id, new_id, layout);
            }
            _ => {}
        }
    }

    fn remove(self, id: usize) -> Option<Self> {
        match self {
            Self::Leaf(current) => (current != id).then_some(Self::Leaf(current)),
            Self::Split(layout, first, second) => match (first.remove(id), second.remove(id)) {
                (Some(a), Some(b)) => Some(Self::Split(layout, Box::new(a), Box::new(b))),
                (a, b) => a.or(b),
            },
        }
    }

    fn layout(&self) -> Layout {
        match self {
            Self::Leaf(_) => Layout::Single,
            Self::Split(direction, first, second) => {
                let a = first.layout();
                let b = second.layout();
                if [a, b]
                    .iter()
                    .all(|v| *v == Layout::Single || v == direction)
                {
                    *direction
                } else {
                    Layout::Mixed
                }
            }
        }
    }

    fn place(&self, windows: &mut [Window], rect: (usize, usize, usize, usize), separator: bool) {
        let (row, col, height, width) = rect;
        match self {
            Self::Leaf(id) => {
                if let Some(window) = windows.iter_mut().find(|w| w.id == *id) {
                    window.position = (row, col);
                    window.height = height;
                    window.width = width;
                    window.right_separator = separator;
                }
            }
            Self::Split(Layout::HorizontalSplit, first, second) => {
                let top = height.div_ceil(2);
                first.place(windows, (row, col, top, width), separator);
                second.place(windows, (row + top, col, height - top, width), separator);
            }
            Self::Split(_, first, second) => {
                let gap = usize::from(width >= 3);
                let left = (width - gap).div_ceil(2);
                first.place(windows, (row, col, height, left), gap != 0);
                second.place(
                    windows,
                    (row, col + left + gap, height, width - left - gap),
                    separator,
                );
            }
        }
    }
}

#[allow(dead_code)]
impl WindowManager {
    /// Create a new window manager with a single window.
    pub fn new(buffer: Rc<Buffer>, height: usize, width: usize) -> Self {
        let window = Window::new(buffer, height, width, (0, 0));
        let root = SplitNode::Leaf(window.id);
        let mut manager = Self {
            windows: vec![window],
            active_window_idx: Some(0),
            layout: Layout::Single,
            root,
            height,
            width,
        };
        manager.recalculate_layout(height, width);
        manager
    }

    /// Get the active window.
    pub fn active_window(&self) -> Option<&Window> {
        self.active_window_idx.and_then(|idx| self.windows.get(idx))
    }

    /// Get a mutable reference to the active window.
    pub fn active_window_mut(&mut self) -> Option<&mut Window> {
        self.active_window_idx
            .and_then(|idx| self.windows.get_mut(idx))
    }

    /// Get all windows.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// Get mutable reference to all windows.
    pub fn windows_mut(&mut self) -> &mut [Window] {
        &mut self.windows
    }

    /// Split the active view below.
    pub fn split_horizontal(&mut self, total_height: usize, total_width: usize) {
        self.split_active(Layout::HorizontalSplit, total_height, total_width);
    }

    /// Split the active view to the right.
    pub fn split_vertical(&mut self, total_height: usize, total_width: usize) {
        self.split_active(Layout::VerticalSplit, total_height, total_width);
    }

    fn split_active(&mut self, direction: Layout, height: usize, width: usize) {
        self.recalculate_layout(height, width);
        let Some(idx) = self.active_window_idx else {
            return;
        };
        let active = &self.windows[idx];
        if (direction == Layout::HorizontalSplit && active.height < 2)
            || (direction == Layout::VerticalSplit && active.width < 3)
        {
            return;
        }
        let id = active.id;
        let new_window = active.split(active.height, active.width, active.position);
        self.root.split(id, new_window.id, direction);
        self.windows[idx].active = false;
        self.windows.insert(idx + 1, new_window);
        self.active_window_idx = Some(idx + 1);
        self.recalculate_layout(height, width);
    }

    /// Move focus to the next window.
    pub fn next_window(&mut self) {
        if self.windows.len() > 1 {
            if let Some(idx) = self.active_window_idx {
                self.windows[idx].active = false;
                let next_idx = (idx + 1) % self.windows.len();
                self.active_window_idx = Some(next_idx);
                self.windows[next_idx].active = true;
            }
        }
    }

    /// Move focus to the previous window.
    pub fn prev_window(&mut self) {
        if self.windows.len() > 1 {
            if let Some(idx) = self.active_window_idx {
                self.windows[idx].active = false;
                let prev_idx = if idx == 0 {
                    self.windows.len() - 1
                } else {
                    idx - 1
                };
                self.active_window_idx = Some(prev_idx);
                self.windows[prev_idx].active = true;
            }
        }
    }

    /// Move to the nearest view sharing an edge in the requested direction.
    pub fn move_focus(&mut self, direction: FocusDirection) {
        let Some(active_idx) = self.active_window_idx else {
            return;
        };
        let active = &self.windows[active_idx];
        let (r, c) = active.position;
        let mut best = None;
        for (idx, candidate) in self.windows.iter().enumerate() {
            if idx == active_idx || candidate.height == 0 || candidate.width == 0 {
                continue;
            }
            let (cr, cc) = candidate.position;
            let vertical_overlap = r < cr + candidate.height && cr < r + active.height;
            let horizontal_overlap = c < cc + candidate.width && cc < c + active.width;
            let distance = match direction {
                FocusDirection::Left if vertical_overlap && cc + candidate.width <= c => {
                    Some(c - (cc + candidate.width))
                }
                FocusDirection::Right if vertical_overlap && cc >= c + active.width => {
                    Some(cc - (c + active.width))
                }
                FocusDirection::Up if horizontal_overlap && cr + candidate.height <= r => {
                    Some(r - (cr + candidate.height))
                }
                FocusDirection::Down if horizontal_overlap && cr >= r + active.height => {
                    Some(cr - (r + active.height))
                }
                _ => None,
            };
            if let Some(distance) = distance {
                let alignment = match direction {
                    FocusDirection::Left | FocusDirection::Right => {
                        (2 * r + active.height).abs_diff(2 * cr + candidate.height)
                    }
                    _ => (2 * c + active.width).abs_diff(2 * cc + candidate.width),
                };
                let rank = (distance, alignment, idx);
                if best.is_none_or(|previous| rank < previous) {
                    best = Some(rank);
                }
            }
        }
        if let Some((_, _, idx)) = best {
            self.windows[active_idx].active = false;
            self.windows[idx].active = true;
            self.active_window_idx = Some(idx);
        }
    }

    /// Close the active window.
    pub fn close_active(&mut self) -> bool {
        if self.windows.len() <= 1 {
            return false; // Can't close last window
        }
        if let Some(active_idx) = self.active_window_idx {
            let removed = self.windows.remove(active_idx);
            self.root = self
                .root
                .clone()
                .remove(removed.id)
                .expect("remaining window");
            if active_idx >= self.windows.len() {
                self.active_window_idx = Some(self.windows.len() - 1);
            } else {
                self.active_window_idx = Some(active_idx);
            }
            if let Some(idx) = self.active_window_idx {
                self.windows[idx].active = true;
            }
            self.recalculate_layout(self.height, self.width);
            true
        } else {
            false
        }
    }

    /// Recalculate the split tree within the editor area.
    fn recalculate_layout(&mut self, total_height: usize, total_width: usize) {
        self.height = total_height;
        self.width = total_width;
        self.layout = self.root.layout();
        self.root.place(
            &mut self.windows,
            (0, 0, total_height.saturating_sub(2), total_width),
            false,
        );
    }

    /// Handle terminal resize.
    pub fn resize(&mut self, height: usize, width: usize) {
        self.recalculate_layout(height, width);
    }

    /// Get the active window index.
    pub fn active_index(&self) -> Option<usize> {
        self.active_window_idx
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FocusDirection {
    Left,
    Right,
    Up,
    Down,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Buffer;

    #[test]
    fn mixed_splits_preserve_geometry_on_resize_and_close() {
        let mut mgr = WindowManager::new(Rc::new(Buffer::new()), 26, 81);
        mgr.split_vertical(26, 81);
        mgr.split_horizontal(26, 81);
        assert_eq!(mgr.layout, Layout::Mixed);
        assert_eq!(
            (mgr.windows[0].position, mgr.windows[0].width),
            ((0, 0), 40)
        );
        assert!(mgr.windows[0].right_separator);
        assert_eq!(
            (mgr.windows[1].position, mgr.windows[1].height),
            ((0, 41), 12)
        );
        assert_eq!(
            (mgr.windows[2].position, mgr.windows[2].height),
            ((12, 41), 12)
        );
        mgr.move_focus(FocusDirection::Left);
        assert_eq!(mgr.active_index(), Some(0));
        mgr.move_focus(FocusDirection::Right);
        assert_eq!(mgr.active_index(), Some(1));
        mgr.resize(20, 61);
        assert_eq!(
            (mgr.windows[2].position, mgr.windows[2].height),
            ((9, 31), 9)
        );
        assert!(mgr.close_active());
        assert_eq!(mgr.layout, Layout::VerticalSplit);
        assert_eq!(mgr.windows[1].height, 18);
        assert!(mgr.close_active());
        assert_eq!(mgr.layout, Layout::Single);
        assert_eq!(mgr.windows[0].width, 61);
    }

    #[test]
    fn tiny_terminal_does_not_create_unusable_splits() {
        let mut mgr = WindowManager::new(Rc::new(Buffer::new()), 3, 2);
        mgr.split_horizontal(3, 2);
        mgr.split_vertical(3, 2);
        assert_eq!(mgr.windows.len(), 1);
    }

    #[test]
    fn viewport_follows_far_cursor() {
        let mut buffer = Buffer::new();
        buffer.insert(&"line\n".repeat(100_000));
        let mut window = Window::new(Rc::new(buffer), 24, 80, (0, 0));
        window.set_cursor(Position::new(99_998, 0));
        let (start, end) = window.visible_range_for_height(22);
        assert!(start <= 99_998 && 99_998 < end);
        assert!(start > 99_970);
        window.set_cursor(Position::origin());
        assert_eq!(window.visible_range_for_height(22), (0, 22));
    }

    #[test]
    fn test_window_new() {
        let buffer = Rc::new(Buffer::new());
        let window = Window::new(buffer.clone(), 24, 80, (0, 0));
        assert_eq!(window.height, 24);
        assert_eq!(window.width, 80);
        assert_eq!(window.position, (0, 0));
        assert!(window.active);
    }

    #[test]
    fn test_window_split() {
        let buffer = Rc::new(Buffer::new());
        let window = Window::new(buffer.clone(), 24, 80, (0, 0));
        let split = window.split(12, 80, (12, 0));
        assert_eq!(split.height, 12);
        assert_eq!(split.width, 80);
        assert_eq!(split.position, (12, 0));
        // Should share the same buffer
        assert!(Rc::ptr_eq(&window.buffer, &split.buffer));
    }

    #[test]
    fn test_window_manager_new() {
        let buffer = Rc::new(Buffer::new());
        let mgr = WindowManager::new(buffer, 24, 80);
        assert_eq!(mgr.windows.len(), 1);
        assert_eq!(mgr.active_window_idx, Some(0));
        assert!(mgr.active_window().unwrap().active);
    }

    #[test]
    fn test_window_manager_split_horizontal() {
        let buffer = Rc::new(Buffer::new());
        let mut mgr = WindowManager::new(buffer, 24, 80);
        mgr.split_horizontal(24, 80);
        assert_eq!(mgr.windows.len(), 2);
        assert_eq!(mgr.active_window_idx, Some(1));
        assert_eq!(mgr.layout, Layout::HorizontalSplit);
    }

    #[test]
    fn test_window_manager_split_vertical() {
        let buffer = Rc::new(Buffer::new());
        let mut mgr = WindowManager::new(buffer, 24, 80);
        mgr.split_vertical(24, 80);
        assert_eq!(mgr.windows.len(), 2);
        assert_eq!(mgr.active_window_idx, Some(1));
        assert_eq!(mgr.layout, Layout::VerticalSplit);
    }

    #[test]
    fn test_window_manager_next_prev() {
        let buffer = Rc::new(Buffer::new());
        let mut mgr = WindowManager::new(buffer, 24, 80);
        mgr.split_horizontal(24, 80);
        assert_eq!(mgr.active_window_idx, Some(1));
        mgr.next_window();
        assert_eq!(mgr.active_window_idx, Some(0));
        mgr.prev_window();
        assert_eq!(mgr.active_window_idx, Some(1));
    }

    #[test]
    fn test_window_manager_close_active() {
        let buffer = Rc::new(Buffer::new());
        let mut mgr = WindowManager::new(buffer, 24, 80);
        // Can't close last window
        assert!(!mgr.close_active());
        assert_eq!(mgr.windows.len(), 1);

        mgr.split_horizontal(24, 80);
        assert_eq!(mgr.windows.len(), 2);
        assert!(mgr.close_active());
        assert_eq!(mgr.windows.len(), 1);
        assert_eq!(mgr.layout, Layout::Single);
    }

    #[test]
    fn test_window_manager_move_focus() {
        let buffer = Rc::new(Buffer::new());
        let mut mgr = WindowManager::new(buffer, 24, 80);
        mgr.split_horizontal(24, 80); // window 1 below window 0
        mgr.move_focus(FocusDirection::Up);
        assert_eq!(mgr.active_window_idx, Some(0));
        mgr.move_focus(FocusDirection::Down);
        assert_eq!(mgr.active_window_idx, Some(1));
    }
}
