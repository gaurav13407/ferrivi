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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Layout {
    Single,
    HorizontalSplit,
    VerticalSplit,
}

#[allow(dead_code)]
impl WindowManager {
    /// Create a new window manager with a single window.
    pub fn new(buffer: Rc<Buffer>, height: usize, width: usize) -> Self {
        let window = Window::new(buffer, height, width, (0, 0));
        let mut windows = vec![window];
        windows[0].active = true;
        Self {
            windows,
            active_window_idx: Some(0),
            layout: Layout::Single,
        }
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

    /// Split horizontally (new window below).
    pub fn split_horizontal(&mut self, total_height: usize, total_width: usize) {
        if let Some(active_idx) = self.active_window_idx {
            let active_window = &self.windows[active_idx];
            let new_height = total_height / 2;
            let new_position = (
                active_window.position.0 + new_height,
                active_window.position.1,
            );
            let new_window = active_window.split(new_height, total_width, new_position);
            self.windows[active_idx].active = false;
            self.windows.insert(active_idx + 1, new_window);
            self.active_window_idx = Some(active_idx + 1);
            self.layout = Layout::HorizontalSplit;
            self.recalculate_layout(total_height, total_width);
        }
    }

    /// Split vertically (new window to the right).
    pub fn split_vertical(&mut self, total_height: usize, total_width: usize) {
        if let Some(active_idx) = self.active_window_idx {
            let active_window = &self.windows[active_idx];
            let new_width = total_width / 2;
            let new_position = (
                active_window.position.0,
                active_window.position.1 + new_width,
            );
            let new_window = active_window.split(total_height, new_width, new_position);
            self.windows[active_idx].active = false;
            self.windows.insert(active_idx + 1, new_window);
            self.active_window_idx = Some(active_idx + 1);
            self.layout = Layout::VerticalSplit;
            self.recalculate_layout(total_height, total_width);
        }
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

    /// Move focus in a direction (h/j/k/l).
    pub fn move_focus(&mut self, direction: FocusDirection) {
        if self.windows.len() <= 1 {
            return;
        }
        if let Some(active_idx) = self.active_window_idx {
            let active = &self.windows[active_idx];
            let mut best_idx = None;
            let mut best_dist = usize::MAX;

            for (idx, window) in self.windows.iter().enumerate() {
                if idx == active_idx {
                    continue;
                }
                let dist = match direction {
                    FocusDirection::Left => {
                        if window.position.1 < active.position.1 {
                            active.position.1 - window.position.1
                        } else {
                            usize::MAX
                        }
                    }
                    FocusDirection::Right => {
                        if window.position.1 > active.position.1 {
                            window.position.1 - active.position.1
                        } else {
                            usize::MAX
                        }
                    }
                    FocusDirection::Up => {
                        if window.position.0 < active.position.0 {
                            active.position.0 - window.position.0
                        } else {
                            usize::MAX
                        }
                    }
                    FocusDirection::Down => {
                        if window.position.0 > active.position.0 {
                            window.position.0 - active.position.0
                        } else {
                            usize::MAX
                        }
                    }
                };
                if dist < best_dist {
                    best_dist = dist;
                    best_idx = Some(idx);
                }
            }

            if let Some(next_idx) = best_idx {
                self.windows[active_idx].active = false;
                self.active_window_idx = Some(next_idx);
                self.windows[next_idx].active = true;
            }
        }
    }

    /// Close the active window.
    pub fn close_active(&mut self) -> bool {
        if self.windows.len() <= 1 {
            return false; // Can't close last window
        }
        if let Some(active_idx) = self.active_window_idx {
            self.windows.remove(active_idx);
            if active_idx >= self.windows.len() {
                self.active_window_idx = Some(self.windows.len() - 1);
            } else {
                self.active_window_idx = Some(active_idx);
            }
            if let Some(idx) = self.active_window_idx {
                self.windows[idx].active = true;
            }
            if self.windows.len() == 1 {
                self.layout = Layout::Single;
            }
            true
        } else {
            false
        }
    }

    /// Recalculate window layout after resize or split.
    fn recalculate_layout(&mut self, total_height: usize, total_width: usize) {
        match self.layout {
            Layout::Single => {
                if let Some(w) = self.windows.get_mut(0) {
                    w.height = total_height;
                    w.width = total_width;
                    w.position = (0, 0);
                }
            }
            Layout::HorizontalSplit => {
                let win_height = total_height / self.windows.len();
                for (idx, window) in self.windows.iter_mut().enumerate() {
                    window.height = win_height;
                    window.width = total_width;
                    window.position = (idx * win_height, 0);
                }
            }
            Layout::VerticalSplit => {
                let win_width = total_width / self.windows.len();
                for (idx, window) in self.windows.iter_mut().enumerate() {
                    window.height = total_height;
                    window.width = win_width;
                    window.position = (0, idx * win_width);
                }
            }
        }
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
