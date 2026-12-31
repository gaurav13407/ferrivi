//! Undo/Redo system for the editor.

use crate::core::{position::Position, Buffer, Cursor};
use std::collections::VecDeque;

/// An action that can be undone/redone.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum UndoAction {
    /// Insert text at a position.
    Insert { position: Position, text: String },
    /// Delete text from a range.
    Delete {
        start: Position,
        end: Position,
        deleted_text: String,
    },
    /// Delete a line.
    DeleteLine { line: usize, deleted_text: String },
    /// Replace exact character offsets, including line endings.
    Replace {
        offset: usize,
        removed: String,
        inserted: String,
    },
    /// Multiple actions grouped together (for compound operations).
    Group(Vec<UndoAction>),
}

/// Undo/Redo manager.
#[allow(dead_code)]
pub struct UndoManager {
    undo_stack: VecDeque<UndoAction>,
    redo_stack: VecDeque<UndoAction>,
    max_size: usize,
    /// Current group being recorded (for compound operations).
    current_group: Option<Vec<UndoAction>>,
    /// Whether we're currently recording a group.
    in_group: bool,
}

#[allow(dead_code)]
impl UndoManager {
    /// Create a new undo manager.
    pub fn new(max_size: usize) -> Self {
        Self {
            undo_stack: VecDeque::with_capacity(max_size),
            redo_stack: VecDeque::with_capacity(max_size),
            max_size,
            current_group: None,
            in_group: false,
        }
    }

    /// Record an action.
    pub fn record(&mut self, action: UndoAction) {
        if self.in_group {
            if let Some(group) = &mut self.current_group {
                group.push(action);
            }
        } else {
            self.push_undo(action);
        }
        // Clear redo stack on new action
        self.redo_stack.clear();
    }

    /// Start recording a group of actions.
    pub fn start_group(&mut self) {
        self.in_group = true;
        self.current_group = Some(Vec::new());
    }

    /// End recording a group and push it as a single action.
    pub fn end_group(&mut self) {
        if let Some(group) = self.current_group.take() {
            self.in_group = false;
            if !group.is_empty() {
                if group.len() == 1 {
                    self.push_undo(group.into_iter().next().unwrap());
                } else {
                    self.push_undo(UndoAction::Group(group));
                }
            }
        }
    }

    /// Push an action to the undo stack.
    fn push_undo(&mut self, action: UndoAction) {
        if self.undo_stack.len() >= self.max_size {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(action);
    }

    /// Undo the last action.
    pub fn undo(&mut self, buffer: &mut Buffer, cursor: &mut Cursor) -> bool {
        if let Some(action) = self.undo_stack.pop_back() {
            self.apply_inverse(buffer, cursor, &action);
            if self.redo_stack.len() >= self.max_size {
                self.redo_stack.pop_front();
            }
            self.redo_stack.push_back(action);
            true
        } else {
            false
        }
    }

    /// Redo the last undone action.
    pub fn redo(&mut self, buffer: &mut Buffer, cursor: &mut Cursor) -> bool {
        if let Some(action) = self.redo_stack.pop_back() {
            self.apply(buffer, cursor, &action);
            if self.undo_stack.len() >= self.max_size {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(action);
            true
        } else {
            false
        }
    }

    /// Apply an action.
    fn apply(&self, buffer: &mut Buffer, cursor: &mut Cursor, action: &UndoAction) {
        match action {
            UndoAction::Insert { position, text } => {
                buffer.insert_at(*position, text);
                cursor.set_position(buffer.rope(), *position);
                let new_offset =
                    Cursor::from_position(buffer.rope(), *position).offset + text.chars().count();
                cursor.set_offset(buffer.rope(), new_offset);
            }
            UndoAction::Delete {
                start,
                end,
                deleted_text: _,
            } => {
                let _ = buffer.delete(*start, *end);
                cursor.set_position(buffer.rope(), *start);
            }
            UndoAction::DeleteLine {
                line,
                deleted_text: _,
            } => {
                let _ = buffer.delete_line(*line);
                let new_line = *line.min(&buffer.len_lines().saturating_sub(1));
                cursor.set_position(buffer.rope(), Position::new(new_line, 0));
            }
            UndoAction::Replace {
                offset,
                removed,
                inserted,
            } => {
                let _ = buffer.replace_chars(*offset, offset + removed.chars().count(), inserted);
                cursor.set_offset(buffer.rope(), *offset + inserted.chars().count());
            }
            UndoAction::Group(actions) => {
                for action in actions {
                    self.apply(buffer, cursor, action);
                }
            }
        }
    }

    /// Apply the inverse of an action (for undo).
    fn apply_inverse(&self, buffer: &mut Buffer, cursor: &mut Cursor, action: &UndoAction) {
        match action {
            UndoAction::Insert { position, text } => {
                // Inverse of insert is delete
                let start_offset = Cursor::from_position(buffer.rope(), *position).offset;
                let end_offset = start_offset + text.chars().count();
                let start = *position;
                let end = Cursor::from_offset(buffer.rope(), end_offset).position;
                let _ = buffer.delete(start, end);
                cursor.set_position(buffer.rope(), *position);
            }
            UndoAction::Delete {
                start,
                end: _,
                deleted_text,
            } => {
                // Inverse of delete is insert
                buffer.insert_at(*start, deleted_text);
                cursor.set_position(buffer.rope(), *start);
            }
            UndoAction::DeleteLine { line, deleted_text } => {
                // Inverse of delete line is insert line
                buffer.insert_at(Position::new(*line, 0), deleted_text);
                cursor.set_position(buffer.rope(), Position::new(*line, 0));
            }
            UndoAction::Replace {
                offset,
                removed,
                inserted,
            } => {
                let _ = buffer.replace_chars(*offset, offset + inserted.chars().count(), removed);
                cursor.set_offset(buffer.rope(), *offset);
            }
            UndoAction::Group(actions) => {
                // Apply inverse in reverse order
                for action in actions.iter().rev() {
                    self.apply_inverse(buffer, cursor, action);
                }
            }
        }
    }

    /// Check if undo is available.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Check if redo is available.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Clear all history.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

impl Default for UndoManager {
    fn default() -> Self {
        Self::new(1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Buffer, Cursor};

    fn make_buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        buffer
    }

    #[test]
    fn delete_middle_line_round_trips() {
        let mut buffer = make_buffer("one two\nthree four\nfive six");
        let mut cursor = buffer.cursor();
        let mut undo = UndoManager::default();
        let deleted_text = buffer.line_slice(1).unwrap().to_string();
        undo.record(UndoAction::DeleteLine {
            line: 1,
            deleted_text,
        });
        buffer.delete_line(1).unwrap();
        assert_eq!(buffer.text(), "one two\nfive six");
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "one two\nthree four\nfive six");
        undo.redo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "one two\nfive six");
    }

    #[test]
    fn insert_session_undoes_all_unicode_characters() {
        let mut buffer = make_buffer("alpha beta");
        let mut cursor = Cursor::origin();
        let mut undo = UndoManager::default();
        undo.start_group();
        for (col, ch) in ['X', 'Y', 'é'].into_iter().enumerate() {
            let position = Position::new(0, col);
            let text = ch.to_string();
            buffer.insert_at(position, &text);
            undo.record(UndoAction::Insert { position, text });
        }
        undo.end_group();
        assert_eq!(buffer.text(), "XYéalpha beta");
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "alpha beta");
        undo.redo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "XYéalpha beta");
    }

    #[test]
    fn test_undo_insert() {
        let mut buffer = make_buffer("hello");
        let mut cursor = buffer.cursor();
        let mut undo = UndoManager::new(100);

        // Insert " world" at position 5
        undo.record(UndoAction::Insert {
            position: Position::new(0, 5),
            text: " world".to_string(),
        });
        buffer.insert_at(Position::new(0, 5), " world");
        cursor.set_position(buffer.rope(), Position::new(0, 11));

        assert_eq!(buffer.text(), "hello world");

        // Undo
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "hello");
        assert_eq!(cursor.position, Position::new(0, 5));
    }

    #[test]
    fn test_undo_delete() {
        let mut buffer = make_buffer("hello world");
        let mut cursor = buffer.cursor();
        let mut undo = UndoManager::new(100);

        // Delete " world"
        let deleted_text = buffer.rope().slice(5..11).to_string();
        undo.record(UndoAction::Delete {
            start: Position::new(0, 5),
            end: Position::new(0, 11),
            deleted_text,
        });
        buffer
            .delete(Position::new(0, 5), Position::new(0, 11))
            .unwrap();
        cursor.set_position(buffer.rope(), Position::new(0, 5));

        assert_eq!(buffer.text(), "hello");

        // Undo
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "hello world");
        assert_eq!(cursor.position, Position::new(0, 5));
    }

    #[test]
    fn test_redo() {
        let mut buffer = make_buffer("hello");
        let mut cursor = buffer.cursor();
        let mut undo = UndoManager::new(100);

        undo.record(UndoAction::Insert {
            position: Position::new(0, 5),
            text: " world".to_string(),
        });
        buffer.insert_at(Position::new(0, 5), " world");
        cursor.set_position(buffer.rope(), Position::new(0, 11));

        // Undo
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "hello");

        // Redo
        undo.redo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "hello world");
        assert_eq!(cursor.position, Position::new(0, 11));
    }

    #[test]
    fn test_group() {
        let mut buffer = make_buffer("hello");
        let mut cursor = buffer.cursor();
        let mut undo = UndoManager::new(100);

        undo.start_group();
        undo.record(UndoAction::Insert {
            position: Position::new(0, 5),
            text: " ".to_string(),
        });
        undo.record(UndoAction::Insert {
            position: Position::new(0, 6),
            text: "world".to_string(),
        });
        buffer.insert_at(Position::new(0, 5), " world");
        cursor.set_position(buffer.rope(), Position::new(0, 11));
        undo.end_group();

        assert_eq!(buffer.text(), "hello world");

        // Undo should undo the whole group
        undo.undo(&mut buffer, &mut cursor);
        assert_eq!(buffer.text(), "hello");
    }

    #[test]
    fn test_max_size() {
        let mut undo = UndoManager::new(3);

        undo.record(UndoAction::Insert {
            position: Position::new(0, 0),
            text: "a".to_string(),
        });
        undo.record(UndoAction::Insert {
            position: Position::new(0, 0),
            text: "b".to_string(),
        });
        undo.record(UndoAction::Insert {
            position: Position::new(0, 0),
            text: "c".to_string(),
        });
        undo.record(UndoAction::Insert {
            position: Position::new(0, 0),
            text: "d".to_string(),
        });

        // Should only keep last 3
        assert_eq!(undo.undo_stack.len(), 3);
    }
}
