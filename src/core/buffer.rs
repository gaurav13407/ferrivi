//! Text buffer using ropey for efficient string operations.

use crate::core::{cursor::Cursor, position::Position};
use ropey::Rope;
use std::path::Path;

/// Errors that can occur during buffer operations.
#[derive(Debug, thiserror::Error)]
#[allow(dead_code)]
pub enum BufferError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid position: {0}")]
    InvalidPosition(String),
    #[error("Invalid range: start {start} > end {end}")]
    InvalidRange { start: Position, end: Position },
}

#[allow(dead_code)]
pub type Result<T> = std::result::Result<T, BufferError>;

/// Text buffer backed by a ropey Rope.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Buffer {
    rope: Rope,
    cursor: Cursor,
    file_path: Option<std::path::PathBuf>,
    modified: bool,
    saved: Rope,
    revision: u64,
    save_generation: u64,
}

#[allow(dead_code)]
impl Buffer {
    /// Create a new empty buffer.
    pub fn new() -> Self {
        Self {
            rope: Rope::new(),
            cursor: Cursor::origin(),
            file_path: None,
            modified: false,
            saved: Rope::new(),
            revision: 0,
            save_generation: 0,
        }
    }

    /// Open a file into a new buffer.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let content = match std::fs::read_to_string(path) {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        let rope = Rope::from_str(&content);
        Ok(Self {
            saved: rope.clone(),
            rope,
            cursor: Cursor::origin(),
            file_path: Some(path.to_path_buf()),
            modified: false,
            revision: 0,
            save_generation: 0,
        })
    }

    /// Get the current cursor.
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Get a mutable reference to the cursor.
    pub fn cursor_mut(&mut self) -> &mut Cursor {
        &mut self.cursor
    }

    /// Set the cursor position.
    pub fn set_cursor(&mut self, position: Position) {
        self.cursor.set_position(&self.rope, position);
    }

    /// Set the cursor offset.
    pub fn set_cursor_offset(&mut self, offset: usize) {
        self.cursor.set_offset(&self.rope, offset);
    }

    /// Get the file path if any.
    pub fn file_path(&self) -> Option<&std::path::Path> {
        self.file_path.as_deref()
    }

    /// Check if the buffer is modified.
    pub fn is_modified(&self) -> bool {
        self.modified
    }

    /// Reconcile the dirty flag after history traversal.
    pub fn refresh_modified(&mut self) {
        self.modified = self.rope != self.saved;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn save_generation(&self) -> u64 {
        self.save_generation
    }

    /// Get the number of lines in the buffer.
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Check if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    /// Get a line as a string (without trailing newline).
    pub fn line(&self, idx: usize) -> Option<String> {
        if idx < self.rope.len_lines() {
            Some(
                self.rope
                    .line(idx)
                    .to_string()
                    .trim_end_matches(['\r', '\n'])
                    .to_string(),
            )
        } else {
            None
        }
    }

    /// Get a line as a rope slice.
    pub fn line_slice(&self, idx: usize) -> Option<ropey::RopeSlice<'_>> {
        if idx < self.rope.len_lines() {
            Some(self.rope.line(idx))
        } else {
            None
        }
    }

    /// Get all lines as a vector of strings.
    pub fn lines(&self) -> Vec<String> {
        self.rope.lines().map(|l| l.to_string()).collect()
    }

    /// Get the full text of the buffer.
    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Get the rope reference for advanced operations.
    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Insert text at the cursor position.
    pub fn insert(&mut self, text: &str) {
        let offset = self.cursor.offset;
        let char_count = text.chars().count();
        self.rope.insert(offset, text);
        self.cursor.offset = offset + char_count;
        self.cursor.sync_position(&self.rope);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Insert text at a specific position.
    pub fn insert_at(&mut self, position: Position, text: &str) {
        let offset = Cursor::from_position(&self.rope, position).offset;
        self.rope.insert(offset, text);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Delete a range of text.
    pub fn delete(&mut self, start: Position, end: Position) -> Result<()> {
        if start > end {
            return Err(BufferError::InvalidRange { start, end });
        }
        let start_offset = Cursor::from_position(&self.rope, start).offset;
        let end_offset = Cursor::from_position(&self.rope, end).offset;
        self.rope.remove(start_offset..end_offset);
        self.cursor.sync_position(&self.rope);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Replace a character range, preserving exact line endings.
    pub fn replace_chars(&mut self, start: usize, end: usize, text: &str) -> Result<()> {
        if start > end || end > self.rope.len_chars() {
            return Err(BufferError::InvalidPosition(format!(
                "Invalid character range {start}..{end}"
            )));
        }
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        self.cursor.sync_position(&self.rope);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Delete from cursor position by character count.
    pub fn delete_chars(&mut self, count: usize) {
        let start = self.cursor.offset;
        let end = (start + count).min(self.rope.len_chars());
        self.rope.remove(start..end);
        self.cursor.sync_position(&self.rope);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Delete the current line.
    pub fn delete_line(&mut self, line: usize) -> Result<()> {
        if line >= self.rope.len_lines() {
            return Err(BufferError::InvalidPosition(format!(
                "Line {} out of range",
                line
            )));
        }
        let start = self.rope.line_to_char(line);
        let end = self.rope.line_to_char(line + 1);
        self.rope.remove(start..end);
        self.cursor.sync_position(&self.rope);
        self.modified = true;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Get a character at a position.
    pub fn char_at(&self, position: Position) -> Option<char> {
        let offset = Cursor::from_position(&self.rope, position).offset;
        if offset >= self.rope.len_chars() {
            return None;
        }
        Some(self.rope.char(offset))
    }

    /// Get the character at the cursor.
    pub fn cursor_char(&self) -> Option<char> {
        if self.cursor.offset >= self.rope.len_chars() {
            return None;
        }
        Some(self.rope.char(self.cursor.offset))
    }

    /// Save the buffer to its file path.
    pub fn save(&mut self) -> Result<()> {
        let path = self
            .file_path
            .clone()
            .ok_or_else(|| BufferError::Io(std::io::Error::other("No file path set")))?;
        self.save_as(path)
    }

    /// Save the buffer to a new path.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let content = self.rope.to_string();
        std::fs::write(path, content)?;
        self.file_path = Some(path.to_path_buf());
        self.saved = self.rope.clone();
        self.modified = false;
        self.save_generation = self.save_generation.wrapping_add(1);
        Ok(())
    }

    /// Get the visual column of a position (accounting for tabs).
    pub fn visual_col(&self, position: Position, tab_width: usize) -> usize {
        let line_idx = position.row.min(self.rope.len_lines().saturating_sub(1));
        let line = self.rope.line(line_idx);
        let mut col = 0;
        for ch in line.chars().take(position.col) {
            if ch == '\t' {
                col += tab_width - (col % tab_width);
            } else {
                col += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
            }
        }
        col
    }

    /// Get the visual column of the cursor.
    pub fn cursor_visual_col(&self, tab_width: usize) -> usize {
        self.visual_col(self.cursor.position, tab_width)
    }

    /// Search forward from a position, including that position.
    pub fn search_forward(
        &self,
        pattern: &str,
        start: Position,
        case_sensitive: bool,
    ) -> Option<(Position, Position)> {
        self.find_all(pattern, case_sensitive)
            .into_iter()
            .find(|(from, _)| *from >= start)
    }

    /// Search backward for a match ending at or before the position.
    pub fn search_backward(
        &self,
        pattern: &str,
        start: Position,
        case_sensitive: bool,
    ) -> Option<(Position, Position)> {
        self.find_all(pattern, case_sensitive)
            .into_iter()
            .rev()
            .find(|(_, end)| *end <= start)
    }

    /// Find matches using character offsets, including for Unicode case folding.
    pub fn find_all(&self, pattern: &str, case_sensitive: bool) -> Vec<(Position, Position)> {
        if pattern.is_empty() {
            return Vec::new();
        }
        let original = self.rope.to_string();
        if original.is_ascii() && pattern.is_ascii() {
            let haystack = if case_sensitive {
                original
            } else {
                original.to_ascii_lowercase()
            };
            let needle = if case_sensitive {
                pattern.to_owned()
            } else {
                pattern.to_ascii_lowercase()
            };
            let mut results = Vec::new();
            let mut offset = 0;
            while let Some(found) = haystack[offset..].find(&needle) {
                let start = offset + found;
                results.push((
                    Cursor::from_offset(&self.rope, start).position,
                    Cursor::from_offset(&self.rope, start + needle.len()).position,
                ));
                offset = start + 1;
            }
            return results;
        }
        let mut needle = String::new();
        for ch in pattern.chars() {
            if case_sensitive {
                needle.push(ch);
            } else {
                needle.extend(ch.to_lowercase());
            }
        }
        let mut haystack = String::new();
        let mut boundaries = vec![Some(0)];
        for (index, ch) in original.chars().enumerate() {
            if case_sensitive {
                haystack.push(ch);
            } else {
                haystack.extend(ch.to_lowercase());
            }
            boundaries.resize(haystack.len() + 1, None);
            boundaries[haystack.len()] = Some(index + 1);
        }
        let mut results = Vec::new();
        let mut offset = 0;
        while let Some(found) = haystack[offset..].find(&needle) {
            let start = offset + found;
            let end = start + needle.len();
            if let (Some(from), Some(to)) = (boundaries[start], boundaries[end]) {
                results.push((
                    Cursor::from_offset(&self.rope, from).position,
                    Cursor::from_offset(&self.rope, to).position,
                ));
            }
            offset = start + haystack[start..].chars().next().unwrap().len_utf8();
        }
        results
    }
}

#[allow(dead_code)]
impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unicode_search_uses_character_positions() {
        let mut buffer = Buffer::new();
        buffer.insert("é🙂 É\nİx i");
        assert_eq!(
            buffer.find_all("é", false),
            vec![
                (Position::new(0, 0), Position::new(0, 1)),
                (Position::new(0, 3), Position::new(0, 4)),
            ]
        );
        assert_eq!(
            buffer.find_all("i\u{307}", false),
            vec![(Position::new(1, 0), Position::new(1, 1))]
        );
        assert_eq!(buffer.find_all("i", false).len(), 1);
        assert_eq!(
            buffer
                .search_backward("é", Position::new(0, 4), false)
                .unwrap()
                .0,
            Position::new(0, 3)
        );
    }

    fn make_temp_file(content: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new_in(".").unwrap();
        file.write_all(content.as_bytes()).unwrap();
        file.flush().unwrap();
        file
    }

    #[test]
    fn windows_line_endings_are_hidden_but_preserved() {
        let mut buffer = Buffer::new();
        buffer.insert("one\r\ntwo\r\n");
        assert_eq!(buffer.line(0).as_deref(), Some("one"));
        assert_eq!(buffer.text(), "one\r\ntwo\r\n");
    }

    #[test]
    fn opening_new_file_preserves_path_for_save() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let path = dir.path().join("new.txt");
        let mut buffer = Buffer::open(&path).unwrap();
        assert!(buffer.is_empty());
        assert_eq!(buffer.file_path(), Some(path.as_path()));
        buffer.insert("hello");
        buffer.save().unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "hello");
    }

    #[test]
    fn test_buffer_new() {
        let buffer = Buffer::new();
        assert_eq!(buffer.len_lines(), 1); // ropey starts with 1 empty line
        assert!(buffer.is_empty());
        assert!(!buffer.is_modified());
        assert_eq!(buffer.cursor().position, Position::origin());
    }

    #[test]
    fn test_buffer_open() {
        let file = make_temp_file("hello\nworld\n");
        let buffer = Buffer::open(file.path()).unwrap();
        assert_eq!(buffer.len_lines(), 3); // "hello", "world", ""
        assert_eq!(buffer.line(0), Some("hello".to_string()));
        assert_eq!(buffer.line(1), Some("world".to_string()));
        assert_eq!(buffer.line(2), Some("".to_string()));
        assert!(!buffer.is_modified());
    }

    #[test]
    fn test_buffer_insert() {
        let mut buffer = Buffer::new();
        buffer.insert("hello");
        assert_eq!(buffer.text(), "hello");
        assert_eq!(buffer.cursor().offset, 5);
        assert!(buffer.is_modified());
    }

    #[test]
    fn test_buffer_insert_at() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world");
        buffer.set_cursor(Position::new(0, 6));
        buffer.insert("beautiful ");
        assert_eq!(buffer.text(), "hello beautiful world");
    }

    #[test]
    fn test_buffer_insert_newline() {
        let mut buffer = Buffer::new();
        buffer.insert("line1\nline2");
        assert_eq!(buffer.len_lines(), 2);
        assert_eq!(buffer.line(0), Some("line1".to_string()));
        assert_eq!(buffer.line(1), Some("line2".to_string()));
    }

    #[test]
    fn test_buffer_delete() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world");
        buffer
            .delete(Position::new(0, 5), Position::new(0, 11))
            .unwrap();
        assert_eq!(buffer.text(), "hello");
    }

    #[test]
    fn test_buffer_delete_invalid_range() {
        let mut buffer = Buffer::new();
        buffer.insert("hello");
        let result = buffer.delete(Position::new(0, 3), Position::new(0, 1));
        assert!(result.is_err());
    }

    #[test]
    fn test_buffer_delete_chars() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world");
        buffer.set_cursor(Position::new(0, 5));
        buffer.delete_chars(6);
        assert_eq!(buffer.text(), "hello");
    }

    #[test]
    fn test_buffer_delete_line() {
        let mut buffer = Buffer::new();
        buffer.insert("line1\nline2\nline3");
        buffer.delete_line(1).unwrap();
        assert_eq!(buffer.text(), "line1\nline3");
        assert_eq!(buffer.len_lines(), 2);
    }

    #[test]
    fn test_buffer_delete_line_out_of_range() {
        let mut buffer = Buffer::new();
        buffer.insert("line1");
        let result = buffer.delete_line(5);
        assert!(result.is_err());
    }

    #[test]
    fn test_buffer_char_at() {
        let mut buffer = Buffer::new();
        buffer.insert("hello");
        assert_eq!(buffer.char_at(Position::new(0, 1)), Some('e'));
        assert_eq!(buffer.char_at(Position::new(0, 10)), None);
    }

    #[test]
    fn test_buffer_save() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let path = dir.path().join("saved.txt");

        let mut buffer = Buffer::new();
        buffer.insert("saved content");
        buffer.save_as(&path).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert_eq!(content, "saved content");
        assert!(!buffer.is_modified());
    }

    #[test]
    fn test_buffer_save_as() {
        let mut buffer = Buffer::open("Cargo.toml").unwrap(); // exists
        let original_path = buffer.file_path().unwrap().to_path_buf();

        let dir = tempfile::tempdir_in(".").unwrap();
        let new_path = dir.path().join("saved.txt");
        assert_ne!(original_path, new_path);

        buffer.save_as(&new_path).unwrap();
        assert_eq!(buffer.file_path(), Some(new_path.as_path()));

        let content = std::fs::read_to_string(&new_path).unwrap();
        assert!(content.contains("[package]"));
    }

    #[test]
    fn test_buffer_save_no_path() {
        let mut buffer = Buffer::new();
        buffer.insert("test");
        let result = buffer.save();
        assert!(result.is_err());
    }

    #[test]
    fn test_buffer_visual_col() {
        let mut buffer = Buffer::new();
        buffer.insert("hello\tworld");
        // tab at col 5, tab_width=4 -> visual col 8
        assert_eq!(buffer.visual_col(Position::new(0, 6), 4), 8);
        // after tab
        assert_eq!(buffer.visual_col(Position::new(0, 7), 4), 9);
    }

    #[test]
    fn test_buffer_unicode() {
        let mut buffer = Buffer::new();
        buffer.insert("hello 世界");
        assert_eq!(buffer.len_lines(), 1);
        assert_eq!(buffer.char_at(Position::new(0, 6)), Some('世'));
        assert_eq!(buffer.char_at(Position::new(0, 7)), Some('界'));
    }

    #[test]
    fn test_buffer_cursor_movement_after_edit() {
        let mut buffer = Buffer::new();
        buffer.insert("hello");
        buffer.set_cursor(Position::new(0, 3));
        buffer.insert("X");
        assert_eq!(buffer.text(), "helXlo");
        assert_eq!(buffer.cursor().position, Position::new(0, 4));
    }

    #[test]
    fn test_buffer_search_forward() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world hello universe");

        let result = buffer.search_forward("hello", Position::new(0, 0), true);
        assert_eq!(result, Some((Position::new(0, 0), Position::new(0, 5))));

        let result = buffer.search_forward("hello", Position::new(0, 6), true);
        assert_eq!(result, Some((Position::new(0, 12), Position::new(0, 17))));

        let result = buffer.search_forward("hello", Position::new(0, 18), true);
        assert_eq!(result, None);
    }

    #[test]
    fn test_buffer_search_backward() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world hello universe");

        let result = buffer.search_backward("hello", Position::new(0, 22), true);
        assert_eq!(result, Some((Position::new(0, 12), Position::new(0, 17))));

        let result = buffer.search_backward("hello", Position::new(0, 10), true);
        assert_eq!(result, Some((Position::new(0, 0), Position::new(0, 5))));

        let result = buffer.search_backward("hello", Position::new(0, 3), true);
        assert_eq!(result, None);
    }

    #[test]
    fn test_buffer_search_case_insensitive() {
        let mut buffer = Buffer::new();
        buffer.insert("Hello World HELLO universe");

        let result = buffer.search_forward("hello", Position::new(0, 0), false);
        assert_eq!(result, Some((Position::new(0, 0), Position::new(0, 5))));

        let result = buffer.search_forward("HELLO", Position::new(0, 6), false);
        assert_eq!(result, Some((Position::new(0, 12), Position::new(0, 17))));
    }

    #[test]
    fn test_buffer_find_all() {
        let mut buffer = Buffer::new();
        buffer.insert("hello world hello universe hello");

        let results = buffer.find_all("hello", true);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0], (Position::new(0, 0), Position::new(0, 5)));
        assert_eq!(results[1], (Position::new(0, 12), Position::new(0, 17)));
        assert_eq!(results[2], (Position::new(0, 27), Position::new(0, 32)));
    }
}
