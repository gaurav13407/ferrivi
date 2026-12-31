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
        let (start, end) = motion.operator_range(buffer, cursor);
        let text = buffer.rope().slice(start..end).to_string();
        let _ = buffer.replace_chars(start, end, "");
        let new_cursor = Cursor::from_offset(buffer.rope(), start);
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
        let (start, end) = motion.operator_range(buffer, cursor);
        let text = buffer.rope().slice(start..end).to_string();
        let _ = buffer.replace_chars(start, end, "");
        let new_cursor = Cursor::from_offset(buffer.rope(), start);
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
        let (start, end) = motion.operator_range(buffer, cursor);
        let text = buffer.rope().slice(start..end).to_string();

        let new_cursor = Cursor::from_offset(buffer.rope(), start);
        buffer.set_cursor(new_cursor.position);
        OperatorResult {
            cursor: new_cursor,
            text,
            linewise: false,
        }
    }
}

/// A linewise operation and the exact edit needed for undo.
#[derive(Debug)]
pub struct LineOperation {
    pub cursor: Cursor,
    pub register: String,
    pub edit: Option<(usize, String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOp {
    Delete,
    Change,
    Yank,
}

/// Apply a count of whole lines starting at the cursor. A count greater than
/// one needs at least one following line. Once movement is possible, counts
/// extending past EOF are clipped, matching Vim's doubled operators.
pub fn operate_lines(
    buffer: &mut Buffer,
    cursor: Cursor,
    count: usize,
    op: LineOp,
) -> Option<LineOperation> {
    let rope = buffer.rope();
    let row = cursor.position.row.min(rope.len_lines() - 1);
    // A trailing line break terminates the preceding line.
    let logical_lines = if rope.len_chars() > 0 && rope.char(rope.len_chars() - 1) == '\n' {
        rope.len_lines().saturating_sub(1).max(1)
    } else {
        rope.len_lines()
    };
    let row = row.min(logical_lines - 1);
    if count > 1 && row + 1 >= logical_lines {
        return None;
    }
    let last = row.saturating_add(count.max(1)).min(logical_lines);
    let start = rope.line_to_char(row);
    let end = if last < rope.len_lines() {
        rope.line_to_char(last)
    } else {
        rope.len_chars()
    };
    let selected = rope.slice(start..end).to_string();
    let mut register = selected.clone();
    if !register.ends_with('\n') {
        register.push('\n');
    }
    if op == LineOp::Yank {
        return Some(LineOperation {
            cursor,
            register,
            edit: None,
        });
    }
    let (offset, removed, inserted) = if op == LineOp::Delete
        && end == rope.len_chars()
        && !selected.ends_with('\n')
        && start > 0
    {
        // Deleting the final unterminated line also removes the preceding separator.
        let separator = if start >= 2 && rope.char(start - 2) == '\r' {
            2
        } else {
            1
        };
        (
            start - separator,
            rope.slice(start - separator..end).to_string(),
            String::new(),
        )
    } else {
        let inserted = if op == LineOp::Change && selected.ends_with("\r\n") {
            "\r\n".into()
        } else if op == LineOp::Change && selected.ends_with('\n') {
            "\n".into()
        } else {
            String::new()
        };
        (start, selected, inserted)
    };
    let _ = buffer.replace_chars(offset, offset + removed.chars().count(), &inserted);
    let target = if offset < start {
        buffer
            .rope()
            .len_lines()
            .saturating_sub(1)
            .min(row.saturating_sub(1))
    } else {
        row
    };
    let cursor = Cursor::from_position(buffer.rope(), Position::new(target, 0));
    buffer.set_cursor(cursor.position);
    Some(LineOperation {
        cursor,
        register,
        edit: Some((offset, removed, inserted)),
    })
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
    fn counted_line_operations_round_trip() {
        use crate::core::undo::{UndoAction, UndoManager};
        let original = "one two three four\nsecond\nthird\nfourth";
        for (row, count, expected) in [
            (1, 2, "one two three four\nfourth"),
            (2, 9, "one two three four\nsecond"),
            (0, 2, "third\nfourth"),
        ] {
            let mut buffer = make_buffer(original);
            let cursor = Cursor::from_position(buffer.rope(), Position::new(row, 0));
            let result = operate_lines(&mut buffer, cursor, count, LineOp::Delete).unwrap();
            assert_eq!(buffer.text(), expected);
            let (offset, removed, inserted) = result.edit.unwrap();
            let mut undo = UndoManager::default();
            undo.record(UndoAction::Replace {
                offset,
                removed,
                inserted,
            });
            let mut cursor = result.cursor;
            assert!(undo.undo(&mut buffer, &mut cursor));
            assert_eq!(buffer.text(), original);
            assert!(undo.redo(&mut buffer, &mut cursor));
            assert_eq!(buffer.text(), expected);
        }
    }

    #[test]
    fn counted_line_operations_require_a_following_line() {
        for text in [
            "one\ntwo\nthree\nfour\nfive\n",
            "one\ntwo\nthree\nfour\nfive",
            "single",
        ] {
            for op in [LineOp::Delete, LineOp::Change, LineOp::Yank] {
                let mut buffer = make_buffer(text);
                let row = if text == "single" { 0 } else { 4 };
                let cursor = Cursor::from_position(buffer.rope(), Position::new(row, 0));
                let modified = buffer.is_modified();
                assert!(operate_lines(&mut buffer, cursor, 99, op).is_none());
                assert_eq!(buffer.text(), text);
                assert_eq!(buffer.is_modified(), modified);
                assert!(operate_lines(&mut buffer, cursor, 1, op).is_some());
            }
        }
    }

    #[test]
    fn counted_line_operations_clip_when_a_following_line_exists() {
        for op in [LineOp::Delete, LineOp::Change, LineOp::Yank] {
            let mut buffer = make_buffer("one\ntwo\nthree\nfour\nfive\n");
            let cursor = Cursor::from_position(buffer.rope(), Position::new(3, 0));
            let result = operate_lines(&mut buffer, cursor, 99, op).unwrap();
            assert_eq!(result.register, "four\nfive\n");
            let expected = match op {
                LineOp::Delete => "one\ntwo\nthree\n",
                LineOp::Change => "one\ntwo\nthree\n\n",
                LineOp::Yank => "one\ntwo\nthree\nfour\nfive\n",
            };
            assert_eq!(buffer.text(), expected);
        }
    }

    #[test]
    fn counted_yank_and_change_preserve_line_boundaries() {
        let mut buffer = make_buffer("one\r\ntwo\r\nthree");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let yank = operate_lines(&mut buffer, cursor, 2, LineOp::Yank).unwrap();
        assert_eq!(yank.register, "one\r\ntwo\r\n");
        assert!(yank.edit.is_none());
        let change = operate_lines(&mut buffer, cursor, 2, LineOp::Change).unwrap();
        assert_eq!(buffer.text(), "\r\nthree");
        assert_eq!(change.cursor.position, Position::origin());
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
