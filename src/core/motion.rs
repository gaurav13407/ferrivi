//! Motion trait and implementations for cursor movements.

use crate::core::{buffer::Buffer, cursor::Cursor, position::Position};
use ropey::Rope;

/// Trait for cursor motions.
pub trait Motion {
    /// Apply the motion to a cursor, returning the new cursor position.
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor;

    /// Character offsets covered when this motion is used with an operator.
    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let end = self.apply(buffer, cursor).offset;
        let start = cursor.offset.min(end);
        let end = cursor.offset.max(end);
        let end = if self.inclusive() && end < buffer.rope().len_chars() {
            end + 1
        } else {
            end
        };
        (start, end)
    }

    fn inclusive(&self) -> bool {
        false
    }
    fn linewise(&self) -> bool {
        false
    }
    fn word_forward(&self) -> bool {
        false
    }
    fn needs_line_movement(&self) -> bool {
        false
    }
}

/// Repeat a motion, stopping when the cursor no longer advances.
pub struct RepeatedMotion {
    pub motion: Box<dyn Motion>,
    pub count: usize,
}

impl Motion for RepeatedMotion {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut current = *cursor;
        for _ in 0..self.count {
            let next = self.motion.apply(buffer, &current);
            if next == current {
                break;
            }
            current = next;
        }
        current
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let mut current = *cursor;
        for _ in 1..self.count {
            let next = self.motion.apply(buffer, &current);
            if next == current {
                break;
            }
            current = next;
        }
        let (start, mut end) = self.motion.operator_range(buffer, &current);
        if self.motion.word_forward()
            && cursor.position.col == 0
            && current.position.row > cursor.position.row
            && self.motion.apply(buffer, &current).position.row > current.position.row
        {
            end = buffer.rope().line_to_char(current.position.row + 1);
        }
        (cursor.offset.min(start), cursor.offset.max(end))
    }

    fn inclusive(&self) -> bool {
        self.motion.inclusive()
    }
    fn linewise(&self) -> bool {
        self.motion.linewise()
    }
    fn needs_line_movement(&self) -> bool {
        self.motion.needs_line_movement()
    }
}

/// Motion: move left by one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Left;

#[allow(dead_code)]
impl Motion for Left {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.position.col == 0 {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        new_cursor.set_offset(buffer.rope(), cursor.offset - 1);
        new_cursor
    }
}

/// Motion: move right by one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Right;

#[allow(dead_code)]
impl Motion for Right {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.position.col >= max_col_for_line(buffer.rope(), cursor.position.row) {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        new_cursor.set_offset(buffer.rope(), cursor.offset + 1);
        new_cursor
    }
}

/// Last logical line, excluding the rope's trailing empty line after a newline.
fn last_buffer_line(buffer: &Buffer) -> usize {
    let rope = buffer.rope();
    if rope.len_chars() > 0 && rope.char(rope.len_chars() - 1) == '\n' {
        rope.len_lines().saturating_sub(2)
    } else {
        rope.len_lines() - 1
    }
}

/// Helper to get max valid column for a line (excluding newline).
fn max_col_for_line(rope: &Rope, line_idx: usize) -> usize {
    crate::core::cursor::line_content_len(rope.line(line_idx))
}

/// Motion: move up by one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Up;

#[allow(dead_code)]
impl Motion for Up {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.position.row == 0 {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        let target_row = cursor.position.row - 1;
        let line_len = max_col_for_line(buffer.rope(), target_row);
        let target_col = cursor.position.col.min(line_len);
        new_cursor.set_position(buffer.rope(), Position::new(target_row, target_col));
        new_cursor
    }
    fn linewise(&self) -> bool {
        true
    }
    fn needs_line_movement(&self) -> bool {
        true
    }
}

/// Motion: move down by one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Down;

#[allow(dead_code)]
impl Motion for Down {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.position.row >= last_buffer_line(buffer) {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        let target_row = cursor.position.row + 1;
        let line_len = max_col_for_line(buffer.rope(), target_row);
        let target_col = cursor.position.col.min(line_len);
        new_cursor.set_position(buffer.rope(), Position::new(target_row, target_col));
        new_cursor
    }
    fn linewise(&self) -> bool {
        true
    }
    fn needs_line_movement(&self) -> bool {
        true
    }
}

/// Motion: move to first non-whitespace character of line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct FirstNonWhitespace;

#[allow(dead_code)]
impl Motion for FirstNonWhitespace {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let line = buffer.rope().line(cursor.position.row);
        let mut col = 0;
        for ch in line.chars() {
            if !ch.is_whitespace() {
                break;
            }
            col += 1;
        }
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(cursor.position.row, col));
        new_cursor
    }
}

/// Motion: move to start of line (column 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct StartOfLine;

#[allow(dead_code)]
impl Motion for StartOfLine {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(cursor.position.row, 0));
        new_cursor
    }
}

/// Motion: move to end of line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct EndOfLine;

#[allow(dead_code)]
impl Motion for EndOfLine {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let line_len = max_col_for_line(buffer.rope(), cursor.position.row);
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(cursor.position.row, line_len));
        new_cursor
    }
}

fn word_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

/// Motion: move forward by one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordForward;

#[allow(dead_code)]
impl Motion for WordForward {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let rope = buffer.rope();
        let len = rope.len_chars();
        let mut offset = cursor.offset.min(len);
        if offset < len {
            let class = word_class(rope.char(offset));
            while offset < len && word_class(rope.char(offset)) == class {
                offset += 1;
            }
            while offset < len && word_class(rope.char(offset)) == 0 {
                offset += 1;
            }
        }
        Cursor::from_offset(rope, offset)
    }

    fn word_forward(&self) -> bool {
        true
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let next = self.apply(buffer, cursor);
        let end = if next.position.row > cursor.position.row {
            let row = cursor.position.row;
            buffer.rope().line_to_char(row) + max_col_for_line(buffer.rope(), row)
        } else {
            next.offset
        };
        (cursor.offset.min(end), cursor.offset.max(end))
    }
}

/// Change through the end of the current word, without trailing whitespace.
pub struct ChangeWord(pub usize);

impl Motion for ChangeWord {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        Cursor::from_offset(buffer.rope(), self.operator_range(buffer, cursor).1)
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let rope = buffer.rope();
        let len = rope.len_chars();
        let start = cursor.offset.min(len);
        let mut end = start;
        for n in 0..self.0.max(1) {
            if n > 0 {
                while end < len && word_class(rope.char(end)) == 0 {
                    end += 1;
                }
            }
            if end == len {
                break;
            }
            let class = word_class(rope.char(end));
            while end < len && word_class(rope.char(end)) == class {
                end += 1;
            }
        }
        (start, end)
    }
}

/// Motion: move backward by one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordBackward;

#[allow(dead_code)]
impl Motion for WordBackward {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let rope = buffer.rope();
        let mut offset = cursor.offset.min(rope.len_chars());
        if offset == 0 {
            return *cursor;
        }
        offset -= 1;
        while offset > 0 && word_class(rope.char(offset)) == 0 {
            offset -= 1;
        }
        let class = word_class(rope.char(offset));
        while offset > 0 && word_class(rope.char(offset - 1)) == class {
            offset -= 1;
        }
        Cursor::from_offset(rope, offset)
    }
}

/// Motion: move to end of current word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordEnd;

#[allow(dead_code)]
impl Motion for WordEnd {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let rope = buffer.rope();
        let len = rope.len_chars();
        let mut offset = cursor.offset.min(len);
        if offset >= len {
            return *cursor;
        }
        let class = word_class(rope.char(offset));
        if class != 0 && (offset + 1 == len || word_class(rope.char(offset + 1)) != class) {
            offset += 1;
        }
        while offset < len && word_class(rope.char(offset)) == 0 {
            offset += 1;
        }
        if offset == len {
            return *cursor;
        }
        let class = word_class(rope.char(offset));
        while offset + 1 < len && word_class(rope.char(offset + 1)) == class {
            offset += 1;
        }
        Cursor::from_offset(rope, offset)
    }

    fn inclusive(&self) -> bool {
        true
    }
}

/// Motion: move to first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct FirstLine;

#[allow(dead_code)]
impl Motion for FirstLine {
    fn apply(&self, buffer: &Buffer, _cursor: &Cursor) -> Cursor {
        FirstNonWhitespace.apply(buffer, &Cursor::origin())
    }

    fn linewise(&self) -> bool {
        true
    }
}

/// Motion: move to last line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct LastLine;

#[allow(dead_code)]
impl Motion for LastLine {
    fn apply(&self, buffer: &Buffer, _cursor: &Cursor) -> Cursor {
        let cursor =
            Cursor::from_position(buffer.rope(), Position::new(last_buffer_line(buffer), 0));
        FirstNonWhitespace.apply(buffer, &cursor)
    }

    fn linewise(&self) -> bool {
        true
    }
}

/// Motion: move to specific line number (1-indexed for user, 0-indexed internally).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct GotoLine(pub usize);

#[allow(dead_code)]
impl Motion for GotoLine {
    fn apply(&self, buffer: &Buffer, _cursor: &Cursor) -> Cursor {
        let row = self.0.saturating_sub(1).min(last_buffer_line(buffer));
        let cursor = Cursor::from_position(buffer.rope(), Position::new(row, 0));
        FirstNonWhitespace.apply(buffer, &cursor)
    }

    fn linewise(&self) -> bool {
        true
    }
}

/// Motion: move by count lines up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct UpCount(pub usize);

#[allow(dead_code)]
impl Motion for UpCount {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let row = cursor.position.row.saturating_sub(self.0);
        Cursor::from_position(buffer.rope(), Position::new(row, cursor.position.col))
    }

    fn linewise(&self) -> bool {
        true
    }
    fn needs_line_movement(&self) -> bool {
        true
    }
}

/// Motion: move by count lines down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct DownCount(pub usize);

#[allow(dead_code)]
impl Motion for DownCount {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let row = cursor
            .position
            .row
            .saturating_add(self.0)
            .min(last_buffer_line(buffer));
        Cursor::from_position(buffer.rope(), Position::new(row, cursor.position.col))
    }

    fn linewise(&self) -> bool {
        true
    }
    fn needs_line_movement(&self) -> bool {
        true
    }
}

/// Motion: inner word (iw) - word without surrounding whitespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct InnerWord;

#[allow(dead_code)]
impl Motion for InnerWord {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let mut start = cursor.offset;
        let mut end = cursor.offset;

        if start >= len {
            return new_cursor;
        }

        // Find start of word (move back to beginning of word)
        while start > 0 {
            let ch = buffer.rope().char(start - 1);
            if ch.is_whitespace() {
                break;
            }
            start -= 1;
        }

        // Find end of word (move forward to end of word)
        while end < len {
            let ch = buffer.rope().char(end);
            if ch.is_whitespace() {
                break;
            }
            end += 1;
        }

        new_cursor.set_offset(buffer.rope(), end);
        new_cursor
    }
}

/// Motion: around word (aw) - word with surrounding whitespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct AroundWord;

#[allow(dead_code)]
impl Motion for AroundWord {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let mut start = cursor.offset;
        let mut end = cursor.offset;

        if start >= len {
            return new_cursor;
        }

        // Find start of word (move back to beginning of word)
        while start > 0 {
            let ch = buffer.rope().char(start - 1);
            if ch.is_whitespace() {
                break;
            }
            start -= 1;
        }

        // Find end of word (move forward to end of word)
        while end < len {
            let ch = buffer.rope().char(end);
            if ch.is_whitespace() {
                break;
            }
            end += 1;
        }

        // Include trailing whitespace
        while end < len {
            let ch = buffer.rope().char(end);
            if !ch.is_whitespace() || ch == '\n' {
                break;
            }
            end += 1;
        }

        new_cursor.set_offset(buffer.rope(), end);
        new_cursor
    }
}

/// Motion: inner quotes (i") - content inside quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct InnerQuote;

#[allow(dead_code)]
impl Motion for InnerQuote {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let start = cursor.offset;

        if start >= len {
            return new_cursor;
        }

        let quote_char = buffer.rope().char(start);
        if quote_char != '"' && quote_char != '\'' && quote_char != '`' {
            return new_cursor;
        }

        // Move past opening quote
        let mut end = start + 1;

        // Find closing quote
        while end < len {
            let ch = buffer.rope().char(end);
            if ch == quote_char {
                break;
            }
            end += 1;
        }

        // If we found closing quote, end is at the quote, not past it
        if end < len && buffer.rope().char(end) == quote_char {
            // end is at closing quote, we want to select up to it
        } else {
            // No closing quote found, just return cursor
            return new_cursor;
        }

        new_cursor.set_offset(buffer.rope(), end);
        new_cursor
    }
}

/// Motion: around quotes (a") - content including quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct AroundQuote;

#[allow(dead_code)]
impl Motion for AroundQuote {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let start = cursor.offset;
        let mut end = cursor.offset;

        if start >= len {
            return new_cursor;
        }

        let quote_char = buffer.rope().char(start);
        if quote_char != '"' && quote_char != '\'' && quote_char != '`' {
            return new_cursor;
        }

        // Find closing quote
        while end < len {
            let ch = buffer.rope().char(end);
            if ch == quote_char && end != start {
                break;
            }
            end += 1;
        }

        // If we found closing quote, include it
        if end < len && buffer.rope().char(end) == quote_char {
            end += 1; // Include the closing quote
        } else {
            // No closing quote found, just return cursor
            return new_cursor;
        }

        new_cursor.set_offset(buffer.rope(), end);
        new_cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::buffer::Buffer;

    fn make_buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        buffer
    }

    #[test]
    fn counted_vertical_motion_preserves_column_across_short_lines() {
        let buffer = make_buffer("abcdef\nx\nabcdef\n");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 4));
        assert_eq!(
            DownCount(2).apply(&buffer, &cursor).position,
            Position::new(2, 4)
        );
        assert_eq!(
            LastLine.apply(&buffer, &cursor).position,
            Position::new(2, 0)
        );
        assert_eq!(
            GotoLine(999).apply(&buffer, &cursor).position,
            Position::new(2, 0)
        );
    }

    #[test]
    fn word_motions_distinguish_punctuation_and_unicode() {
        let buffer = make_buffer("café::next word");
        let cursor = Cursor::origin();
        let punctuation = WordForward.apply(&buffer, &cursor);
        assert_eq!(punctuation.offset, 4);
        let next = WordForward.apply(&buffer, &punctuation);
        assert_eq!(next.offset, 6);
        assert_eq!(WordBackward.apply(&buffer, &next).offset, 4);
        assert_eq!(WordEnd.apply(&buffer, &punctuation).offset, 5);
    }

    #[test]
    fn test_left() {
        let buffer = make_buffer("hello");
        let cursor = Cursor::from_offset(buffer.rope(), 3);
        let new_cursor = Left.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 2);
    }

    #[test]
    fn test_left_at_start() {
        let buffer = make_buffer("hello");
        let cursor = Cursor::from_offset(buffer.rope(), 0);
        let new_cursor = Left.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 0);
    }

    #[test]
    fn test_right() {
        let buffer = make_buffer("hello");
        let cursor = Cursor::from_offset(buffer.rope(), 2);
        let new_cursor = Right.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 3);
    }

    #[test]
    fn test_right_at_end() {
        let buffer = make_buffer("hello");
        let cursor = Cursor::from_offset(buffer.rope(), 5);
        let new_cursor = Right.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 5);
    }

    #[test]
    fn test_up() {
        let buffer = make_buffer("line1\nline2\nline3");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(1, 2));
        let new_cursor = Up.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 2));
    }

    #[test]
    fn test_up_at_top() {
        let buffer = make_buffer("line1\nline2");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 2));
        let new_cursor = Up.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 2));
    }

    #[test]
    fn test_down() {
        let buffer = make_buffer("line1\nline2\nline3");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 2));
        let new_cursor = Down.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(1, 2));
    }

    #[test]
    fn test_down_at_bottom() {
        let buffer = make_buffer("line1\nline2");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(1, 2));
        let new_cursor = Down.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(1, 2));
    }

    #[test]
    fn test_up_down_clamp_col() {
        let buffer = make_buffer("long line here\nshort\nmedium line");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 10));
        let new_cursor = Down.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(1, 5));
    }

    #[test]
    fn test_first_non_whitespace() {
        let buffer = make_buffer("  \thello");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = FirstNonWhitespace.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.col, 3);
    }

    #[test]
    fn test_start_of_line() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = StartOfLine.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 0));
    }

    #[test]
    fn test_end_of_line() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 3));
        let new_cursor = EndOfLine.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.col, 11);
    }

    #[test]
    fn test_word_forward() {
        let buffer = make_buffer("hello world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = WordForward.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 6));
    }

    #[test]
    fn test_word_forward_from_middle() {
        let buffer = make_buffer("hello world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 2));
        let new_cursor = WordForward.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 6));
    }

    #[test]
    fn test_word_forward_at_end() {
        let buffer = make_buffer("hello");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 5));
        let new_cursor = WordForward.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 5);
    }

    #[test]
    fn test_word_backward() {
        let buffer = make_buffer("hello world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 12));
        let new_cursor = WordBackward.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 6));
    }

    #[test]
    fn test_word_backward_at_start() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = WordBackward.apply(&buffer, &cursor);
        assert_eq!(new_cursor.offset, 0);
    }

    #[test]
    fn test_word_end() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = WordEnd.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 4));
    }

    #[test]
    fn test_word_end_from_middle() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 2));
        let new_cursor = WordEnd.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 4));
    }

    #[test]
    fn test_first_line() {
        let buffer = make_buffer("line1\nline2\nline3");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(2, 0));
        let new_cursor = FirstLine.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 0);
    }

    #[test]
    fn test_last_line() {
        let buffer = make_buffer("line1\nline2\nline3");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = LastLine.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 2);
    }

    #[test]
    fn test_goto_line() {
        let buffer = make_buffer("line1\nline2\nline3\nline4");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = GotoLine(3).apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 2);
    }

    #[test]
    fn test_goto_line_out_of_range() {
        let buffer = make_buffer("line1\nline2");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = GotoLine(10).apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 1);
    }

    #[test]
    fn test_up_count() {
        let buffer = make_buffer("line1\nline2\nline3\nline4\nline5");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(4, 0));
        let new_cursor = UpCount(2).apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 2);
    }

    #[test]
    fn test_down_count() {
        let buffer = make_buffer("line1\nline2\nline3\nline4\nline5");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = DownCount(3).apply(&buffer, &cursor);
        assert_eq!(new_cursor.position.row, 3);
    }

    #[test]
    fn test_unicode_motions() {
        let buffer = make_buffer("hello\n世界\ntest");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(1, 0));
        let new_cursor = Right.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(1, 1));
    }

    #[test]
    fn test_inner_word() {
        let buffer = make_buffer("hello world test");
        // Cursor in the middle of "world"
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 8));
        let new_cursor = InnerWord.apply(&buffer, &cursor);
        // Should move to end of "world" (position 11)
        assert_eq!(new_cursor.position, Position::new(0, 11));
    }

    #[test]
    fn test_inner_word_at_start() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 0));
        let new_cursor = InnerWord.apply(&buffer, &cursor);
        // Should move to end of "hello" (position 5)
        assert_eq!(new_cursor.position, Position::new(0, 5));
    }

    #[test]
    fn test_around_word() {
        let buffer = make_buffer("hello world test");
        // Cursor in the middle of "world"
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 8));
        let new_cursor = AroundWord.apply(&buffer, &cursor);
        // Should move to end of "world " (position 12, including trailing space)
        assert_eq!(new_cursor.position, Position::new(0, 12));
    }

    #[test]
    fn test_around_word_at_end() {
        let buffer = make_buffer("hello world");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 8));
        let new_cursor = AroundWord.apply(&buffer, &cursor);
        // Should move to end of "world" (position 11, no trailing space at end)
        assert_eq!(new_cursor.position, Position::new(0, 11));
    }

    #[test]
    fn test_inner_quote() {
        let buffer = make_buffer("hello \"world\" test");
        // Cursor on opening quote
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = InnerQuote.apply(&buffer, &cursor);
        // Should move to closing quote (position 12)
        assert_eq!(new_cursor.position, Position::new(0, 12));
    }

    #[test]
    fn test_inner_quote_single() {
        let buffer = make_buffer("hello 'world' test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = InnerQuote.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 12));
    }

    #[test]
    fn test_inner_quote_backtick() {
        let buffer = make_buffer("hello `world` test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = InnerQuote.apply(&buffer, &cursor);
        assert_eq!(new_cursor.position, Position::new(0, 12));
    }

    #[test]
    fn test_inner_quote_no_closing() {
        let buffer = make_buffer("hello \"world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = InnerQuote.apply(&buffer, &cursor);
        // Should not move if no closing quote
        assert_eq!(new_cursor.position, Position::new(0, 6));
    }

    #[test]
    fn test_around_quote() {
        let buffer = make_buffer("hello \"world\" test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = AroundQuote.apply(&buffer, &cursor);
        // Should move past closing quote (position 13)
        assert_eq!(new_cursor.position, Position::new(0, 13));
    }

    #[test]
    fn test_around_quote_no_closing() {
        let buffer = make_buffer("hello \"world test");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 6));
        let new_cursor = AroundQuote.apply(&buffer, &cursor);
        // Should not move if no closing quote
        assert_eq!(new_cursor.position, Position::new(0, 6));
    }
}
