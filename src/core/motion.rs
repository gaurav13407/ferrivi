//! Motion trait and implementations for cursor movements.

use crate::core::{buffer::Buffer, cursor::Cursor, position::Position};
use ropey::Rope;

/// Trait for cursor motions.
pub trait Motion {
    /// Apply the motion to a cursor, returning the new cursor position.
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor;
}

/// Motion: move left by one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Left;

#[allow(dead_code)]
impl Motion for Left {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.offset == 0 {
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
        if cursor.offset >= buffer.rope().len_chars() {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        new_cursor.set_offset(buffer.rope(), cursor.offset + 1);
        new_cursor
    }
}

/// Helper to get max valid column for a line (excluding newline).
fn max_col_for_line(rope: &Rope, line_idx: usize) -> usize {
    let line = rope.line(line_idx);
    let line_len = line.len_chars();
    if line_len > 0 {
        let last_char = line.char(line_len - 1);
        if last_char == '\n' {
            line_len - 1
        } else {
            line_len
        }
    } else {
        line_len
    }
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
}

/// Motion: move down by one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Down;

#[allow(dead_code)]
impl Motion for Down {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        if cursor.position.row >= buffer.rope().len_lines().saturating_sub(1) {
            return *cursor;
        }
        let mut new_cursor = *cursor;
        let target_row = cursor.position.row + 1;
        let line_len = max_col_for_line(buffer.rope(), target_row);
        let target_col = cursor.position.col.min(line_len);
        new_cursor.set_position(buffer.rope(), Position::new(target_row, target_col));
        new_cursor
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
        let line_len = buffer.rope().line(cursor.position.row).len_chars();
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(cursor.position.row, line_len));
        new_cursor
    }
}

/// Motion: move forward by one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordForward;

#[allow(dead_code)]
impl Motion for WordForward {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let mut offset = cursor.offset;

        // Skip current word (non-whitespace)
        while offset < len {
            let ch = buffer.rope().char(offset);
            if ch.is_whitespace() {
                break;
            }
            offset += 1;
        }

        // Skip whitespace
        while offset < len {
            let ch = buffer.rope().char(offset);
            if !ch.is_whitespace() {
                break;
            }
            offset += 1;
        }

        new_cursor.set_offset(buffer.rope(), offset);
        new_cursor
    }
}

/// Motion: move backward by one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordBackward;

#[allow(dead_code)]
impl Motion for WordBackward {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let mut offset = cursor.offset;

        if offset == 0 {
            return new_cursor;
        }

        // Move back one to avoid being at boundary
        offset -= 1;

        // Skip whitespace backward
        while offset > 0 {
            let ch = buffer.rope().char(offset);
            if !ch.is_whitespace() {
                break;
            }
            offset -= 1;
        }

        // Skip word backward
        while offset > 0 {
            let ch = buffer.rope().char(offset);
            if ch.is_whitespace() {
                offset += 1;
                break;
            }
            offset -= 1;
        }

        // If we're at 0 and it's whitespace, find first non-whitespace
        if offset == 0 {
            let ch = buffer.rope().char(0);
            if ch.is_whitespace() {
                while offset < buffer.rope().len_chars() {
                    let ch = buffer.rope().char(offset);
                    if !ch.is_whitespace() {
                        break;
                    }
                    offset += 1;
                }
            }
        }

        new_cursor.set_offset(buffer.rope(), offset);
        new_cursor
    }
}

/// Motion: move to end of current word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct WordEnd;

#[allow(dead_code)]
impl Motion for WordEnd {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let len = buffer.rope().len_chars();
        let mut offset = cursor.offset;

        if offset >= len {
            return new_cursor;
        }

        // If on whitespace, skip to next word first
        let ch = buffer.rope().char(offset);
        if ch.is_whitespace() {
            while offset < len {
                let ch = buffer.rope().char(offset);
                if !ch.is_whitespace() {
                    break;
                }
                offset += 1;
            }
        }

        // Move to end of word
        while offset + 1 < len {
            let ch = buffer.rope().char(offset + 1);
            if ch.is_whitespace() {
                break;
            }
            offset += 1;
        }

        new_cursor.set_offset(buffer.rope(), offset);
        new_cursor
    }
}

/// Motion: move to first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct FirstLine;

#[allow(dead_code)]
impl Motion for FirstLine {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(0, cursor.position.col));
        new_cursor
    }
}

/// Motion: move to last line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct LastLine;

#[allow(dead_code)]
impl Motion for LastLine {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let last_line = buffer.rope().len_lines().saturating_sub(1);
        let line_len = buffer.rope().line(last_line).len_chars();
        let col = cursor.position.col.min(line_len);
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(last_line, col));
        new_cursor
    }
}

/// Motion: move to specific line number (1-indexed for user, 0-indexed internally).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct GotoLine(pub usize);

#[allow(dead_code)]
impl Motion for GotoLine {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let line = self
            .0
            .saturating_sub(1)
            .min(buffer.rope().len_lines().saturating_sub(1));
        let line_len = buffer.rope().line(line).len_chars();
        let col = cursor.position.col.min(line_len);
        let mut new_cursor = *cursor;
        new_cursor.set_position(buffer.rope(), Position::new(line, col));
        new_cursor
    }
}

/// Motion: move by count lines up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct UpCount(pub usize);

#[allow(dead_code)]
impl Motion for UpCount {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        for _ in 0..self.0 {
            new_cursor = Up.apply(buffer, &new_cursor);
            if new_cursor.position.row == 0 {
                break;
            }
        }
        new_cursor
    }
}

/// Motion: move by count lines down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct DownCount(pub usize);

#[allow(dead_code)]
impl Motion for DownCount {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let mut new_cursor = *cursor;
        let max_row = buffer.rope().len_lines().saturating_sub(1);
        for _ in 0..self.0 {
            if new_cursor.position.row >= max_row {
                break;
            }
            new_cursor = Down.apply(buffer, &new_cursor);
        }
        new_cursor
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
