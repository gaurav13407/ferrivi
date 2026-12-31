//! Operator trait and implementations (d, c, y, etc.).

use crate::core::{motion::Motion, position::Position, Buffer, Cursor};

/// Result of an operator application.
#[allow(dead_code)]
pub struct OperatorResult {
    /// New cursor position after the operation.
    pub cursor: Cursor,
    /// Text that was deleted/yanked (empty for change).
    pub text: String,
    /// Whether the operation was linewise.
    pub linewise: bool,
}

/// Trait for operators that act on a range of text.
#[allow(dead_code)]
pub trait Operator {
    /// Apply the operator to the buffer using the given motion.
    /// Returns the result including new cursor position and deleted/yanked text.
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, motion: &dyn Motion) -> OperatorResult;
}

/// Delete operator (d).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Delete;

impl Operator for Delete {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, motion: &dyn Motion) -> OperatorResult {
        let end_cursor = motion.apply(buffer, cursor);
        let start = cursor.position.min(end_cursor.position);
        let end = cursor.position.max(end_cursor.position);

        // Get the text before deleting
        let start_offset = Cursor::from_position(buffer.rope(), start).offset;
        let end_offset = Cursor::from_position(buffer.rope(), end).offset;
        let text = buffer.rope().slice(start_offset..end_offset).to_string();

        // Delete the range
        let _ = buffer.delete(start, end);

        // Return cursor at start of deleted range
        let new_cursor = Cursor::from_position(buffer.rope(), start);
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text,
            linewise: false,
        }
    }
}

/// Change operator (c) - delete and enter insert mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Change;

impl Operator for Change {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, motion: &dyn Motion) -> OperatorResult {
        let end_cursor = motion.apply(buffer, cursor);
        let start = cursor.position.min(end_cursor.position);
        let end = cursor.position.max(end_cursor.position);

        // Get the text before deleting
        let start_offset = Cursor::from_position(buffer.rope(), start).offset;
        let end_offset = Cursor::from_position(buffer.rope(), end).offset;
        let text = buffer.rope().slice(start_offset..end_offset).to_string();

        // Delete the range
        let _ = buffer.delete(start, end);

        // Return cursor at start of changed range (will enter insert mode)
        let new_cursor = Cursor::from_position(buffer.rope(), start);
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text,
            linewise: false,
        }
    }
}

/// Yank operator (y) - copy to register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Yank;

impl Operator for Yank {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, motion: &dyn Motion) -> OperatorResult {
        let end_cursor = motion.apply(buffer, cursor);
        let start = cursor.position.min(end_cursor.position);
        let end = cursor.position.max(end_cursor.position);

        // Get the text in the range
        let start_offset = Cursor::from_position(buffer.rope(), start).offset;
        let end_offset = Cursor::from_position(buffer.rope(), end).offset;
        let text = buffer.rope().slice(start_offset..end_offset).to_string();

        // Return cursor at start (yank doesn't move cursor in vim, but we do for simplicity)
        let new_cursor = Cursor::from_position(buffer.rope(), start);
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text,
            linewise: false,
        }
    }
}

/// Delete line operator (dd).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct DeleteLine;

impl Operator for DeleteLine {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, _motion: &dyn Motion) -> OperatorResult {
        let line = cursor.position.row;
        let line_text = buffer.line(line).unwrap_or_default();

        let _ = buffer.delete_line(line);

        // Move to next line or previous if at end
        let new_row = line.min(buffer.len_lines().saturating_sub(1));
        let new_cursor = Cursor::from_position(buffer.rope(), Position::new(new_row, 0));
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text: line_text,
            linewise: true,
        }
    }
}

/// Change line operator (cc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct ChangeLine;

impl Operator for ChangeLine {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, _motion: &dyn Motion) -> OperatorResult {
        let line = cursor.position.row;
        let line_text = buffer.line(line).unwrap_or_default();

        let _ = buffer.delete_line(line);

        let new_cursor = Cursor::from_position(buffer.rope(), Position::new(line, 0));
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text: line_text,
            linewise: true,
        }
    }
}

/// Yank line operator (yy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct YankLine;

impl Operator for YankLine {
    fn apply(&self, buffer: &mut Buffer, cursor: &Cursor, _motion: &dyn Motion) -> OperatorResult {
        let line = cursor.position.row;
        let line_text = buffer.line(line).unwrap_or_default();

        let new_cursor = *cursor;
        buffer.set_cursor(new_cursor.position);

        OperatorResult {
            cursor: new_cursor,
            text: line_text,
            linewise: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{motion::*, position::Position, Buffer, Cursor};

    fn make_buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        buffer
    }

    #[test]
    fn test_delete_operator() {
        let mut buffer = make_buffer("hello world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        buffer.set_cursor(cursor.position);

        let end_cursor = WordForward.apply(&buffer, &cursor);
        assert_eq!(end_cursor.position, Position::new(0, 6));
        Delete.apply(&mut buffer, &cursor, &WordForward);

        // Should delete "hello "
        assert_eq!(buffer.text(), "world test");
    }

    #[test]
    fn test_delete_line_operator() {
        let mut buffer = make_buffer("line1\nline2\nline3");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(1, 0));
        buffer.set_cursor(cursor.position);

        DeleteLine.apply(&mut buffer, &cursor, &Down);

        // Should delete line2
        assert_eq!(buffer.text(), "line1\nline3");
        assert_eq!(buffer.len_lines(), 2);
    }

    #[test]
    fn test_yank_operator() {
        let mut buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        buffer.set_cursor(cursor.position);

        Yank.apply(&mut buffer, &cursor, &WordForward);
        // Buffer unchanged
        assert_eq!(buffer.text(), "hello world");
    }
}
