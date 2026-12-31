//! Cursor type handling logical position (row, col) and byte offset conversion.

use crate::core::position::Position;
use ropey::Rope;

/// Number of editable characters before a Unix or Windows line ending.
pub fn line_content_len(line: ropey::RopeSlice<'_>) -> usize {
    let len = line.len_chars();
    if len > 0 && line.char(len - 1) == '\n' {
        if len > 1 && line.char(len - 2) == '\r' {
            len - 2
        } else {
            len - 1
        }
    } else {
        len
    }
}

/// Cursor representing a position in the buffer.
/// Maintains both logical (row, col) and byte offset for efficient operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub struct Cursor {
    /// Logical position (row, column), 0-indexed.
    pub position: Position,
    /// Byte offset in the rope.
    pub offset: usize,
}

#[allow(dead_code)]
impl Cursor {
    /// Create a new cursor at the given position with offset.
    pub fn new(position: Position, offset: usize) -> Self {
        Self { position, offset }
    }

    /// Create a cursor at the origin.
    pub fn origin() -> Self {
        Self::new(Position::origin(), 0)
    }

    /// Convert a logical position to a byte offset using the rope.
    pub fn from_position(rope: &Rope, position: Position) -> Self {
        let line_idx = position.row.min(rope.len_lines().saturating_sub(1));
        let line = rope.line(line_idx);
        let max_col = line_content_len(line);
        let col = position.col.min(max_col);
        let offset = rope.line_to_char(line_idx) + col;
        Self::new(Position::new(line_idx, col), offset)
    }

    /// Convert a byte offset to a logical position using the rope.
    pub fn from_offset(rope: &Rope, offset: usize) -> Self {
        let offset = offset.min(rope.len_chars());
        let line_idx = rope.char_to_line(offset);
        let line_start = rope.line_to_char(line_idx);
        let col = offset - line_start;
        let position = Position::new(line_idx, col);
        Self::new(position, offset)
    }

    /// Update the cursor's logical position from its offset.
    pub fn sync_position(&mut self, rope: &Rope) {
        *self = Self::from_offset(rope, self.offset);
    }

    /// Update the cursor's offset from its logical position.
    pub fn sync_offset(&mut self, rope: &Rope) {
        *self = Self::from_position(rope, self.position);
    }

    /// Move cursor to a new logical position, updating offset.
    pub fn set_position(&mut self, rope: &Rope, position: Position) {
        *self = Self::from_position(rope, position);
    }

    /// Move cursor to a new byte offset, updating position.
    pub fn set_offset(&mut self, rope: &Rope, offset: usize) {
        *self = Self::from_offset(rope, offset);
    }

    /// Get the current line number (0-indexed).
    pub fn line(&self) -> usize {
        self.position.row
    }

    /// Get the current column (0-indexed).
    pub fn col(&self) -> usize {
        self.position.col
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ropey::Rope;

    fn make_rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    #[test]
    fn windows_line_endings_are_not_cursor_columns() {
        let rope = Rope::from_str("one\r\ntwo\r\n");
        assert_eq!(
            Cursor::from_position(&rope, Position::new(0, 99)).position,
            Position::new(0, 3)
        );
        assert_eq!(Cursor::from_position(&rope, Position::new(1, 0)).offset, 5);
    }

    #[test]
    fn test_cursor_origin() {
        let cursor = Cursor::origin();
        assert_eq!(cursor.position, Position::origin());
        assert_eq!(cursor.offset, 0);
    }

    #[test]
    fn test_from_position_simple() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_position(&rope, Position::new(0, 2));
        assert_eq!(cursor.position, Position::new(0, 2));
        assert_eq!(cursor.offset, 2);
    }

    #[test]
    fn test_from_position_second_line() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_position(&rope, Position::new(1, 3));
        assert_eq!(cursor.position, Position::new(1, 3));
        assert_eq!(cursor.offset, 6 + 3); // "hello\n" = 6 chars, +3
    }

    #[test]
    fn test_from_position_clamp_row() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_position(&rope, Position::new(10, 0));
        assert_eq!(cursor.position.row, 1); // clamped to last line
        assert_eq!(cursor.position.col, 0);
    }

    #[test]
    fn test_from_position_clamp_col() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_position(&rope, Position::new(0, 100));
        assert_eq!(cursor.position.row, 0);
        assert_eq!(cursor.position.col, 5); // clamped to line length
    }

    #[test]
    fn test_from_offset_simple() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_offset(&rope, 2);
        assert_eq!(cursor.position, Position::new(0, 2));
        assert_eq!(cursor.offset, 2);
    }

    #[test]
    fn test_from_offset_second_line() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_offset(&rope, 9); // "hello\nwor" = 9 chars
        assert_eq!(cursor.position, Position::new(1, 3));
        assert_eq!(cursor.offset, 9);
    }

    #[test]
    fn test_from_offset_clamp() {
        let rope = make_rope("hello\nworld");
        let cursor = Cursor::from_offset(&rope, 100);
        assert_eq!(cursor.offset, 11); // clamped to rope length
        assert_eq!(cursor.position, Position::new(1, 5)); // end of "world"
    }

    #[test]
    fn test_sync_position() {
        let rope = make_rope("hello\nworld");
        let mut cursor = Cursor::new(Position::new(0, 2), 100); // invalid offset
        cursor.sync_position(&rope);
        assert_eq!(cursor.offset, 11); // clamped
        assert_eq!(cursor.position, Position::new(1, 5));
    }

    #[test]
    fn test_sync_offset() {
        let rope = make_rope("hello\nworld");
        let mut cursor = Cursor::new(Position::new(1, 3), 0); // invalid position
        cursor.sync_offset(&rope);
        assert_eq!(cursor.position, Position::new(1, 3));
        assert_eq!(cursor.offset, 9);
    }

    #[test]
    fn test_set_position() {
        let rope = make_rope("hello\nworld");
        let mut cursor = Cursor::origin();
        cursor.set_position(&rope, Position::new(1, 2));
        assert_eq!(cursor.position, Position::new(1, 2));
        assert_eq!(cursor.offset, 8);
    }

    #[test]
    fn test_set_offset() {
        let rope = make_rope("hello\nworld");
        let mut cursor = Cursor::origin();
        cursor.set_offset(&rope, 8);
        assert_eq!(cursor.offset, 8);
        assert_eq!(cursor.position, Position::new(1, 2));
    }

    #[test]
    fn test_line_and_col() {
        let cursor = Cursor::new(Position::new(5, 10), 100);
        assert_eq!(cursor.line(), 5);
        assert_eq!(cursor.col(), 10);
    }

    #[test]
    fn test_unicode_position() {
        let rope = make_rope("hello\n世界"); // "世界" = 2 chars, 6 bytes
        let cursor = Cursor::from_position(&rope, Position::new(1, 1));
        assert_eq!(cursor.position, Position::new(1, 1));
        assert_eq!(cursor.offset, 7); // "hello\n" = 6 + 1 char
    }

    #[test]
    fn test_unicode_offset() {
        let rope = make_rope("hello\n世界");
        let cursor = Cursor::from_offset(&rope, 7); // after first char of "世界"
        assert_eq!(cursor.offset, 7);
        assert_eq!(cursor.position, Position::new(1, 1));
    }

    #[test]
    fn test_empty_buffer() {
        let rope = make_rope("");
        let cursor = Cursor::from_position(&rope, Position::new(0, 0));
        assert_eq!(cursor.position, Position::origin());
        assert_eq!(cursor.offset, 0);

        let cursor = Cursor::from_offset(&rope, 0);
        assert_eq!(cursor.position, Position::origin());
        assert_eq!(cursor.offset, 0);
    }

    #[test]
    fn test_position_offset_roundtrip() {
        let rope = make_rope("line1\nline2\nline3");
        let positions = vec![
            Position::new(0, 0),
            Position::new(0, 5),
            Position::new(1, 0),
            Position::new(1, 3),
            Position::new(2, 5),
        ];

        for pos in positions {
            let cursor1 = Cursor::from_position(&rope, pos);
            let cursor2 = Cursor::from_offset(&rope, cursor1.offset);
            assert_eq!(
                cursor1.position, cursor2.position,
                "Failed for position {:?}",
                pos
            );
            assert_eq!(
                cursor1.offset, cursor2.offset,
                "Failed for position {:?}",
                pos
            );
        }
    }
}
