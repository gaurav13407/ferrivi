//! Character and line edits used by normal-mode commands.

use super::{Buffer, Cursor};

pub struct Edit {
    pub offset: usize,
    pub removed: String,
    pub inserted: String,
    pub cursor: Cursor,
}

fn replace(buffer: &mut Buffer, start: usize, end: usize, inserted: String, cursor: usize) -> Edit {
    let removed = buffer.rope().slice(start..end).to_string();
    let _ = buffer.replace_chars(start, end, &inserted);
    let cursor = Cursor::from_offset(buffer.rope(), cursor);
    buffer.set_cursor(cursor.position);
    Edit {
        offset: start,
        removed,
        inserted,
        cursor,
    }
}

pub fn characters(
    buffer: &mut Buffer,
    cursor: Cursor,
    count: usize,
    replacement: Option<char>,
) -> Option<Edit> {
    let rope = buffer.rope();
    let row = cursor.position.row;
    let end = rope.line_to_char(row) + super::cursor::line_content_len(rope.line(row));
    let start = cursor.offset.min(end);
    let amount = count.max(1).min(end - start);
    if amount == 0 || (replacement.is_some() && amount < count) {
        return None;
    }
    let inserted =
        replacement.map_or_else(String::new, |c| std::iter::repeat_n(c, amount).collect());
    Some(replace(buffer, start, start + amount, inserted, start))
}

pub fn join(buffer: &mut Buffer, cursor: Cursor, count: usize) -> Option<Edit> {
    let rope = buffer.rope();
    let row = cursor.position.row;
    let last = row
        .saturating_add(count.max(2) - 1)
        .min(rope.len_lines() - 1);
    if last == row {
        return None;
    }
    let start = rope.line_to_char(row);
    let end = rope.line_to_char(last) + super::cursor::line_content_len(rope.line(last));
    let mut joined = buffer.line(row)?;
    let join_col = joined.trim_end().chars().count();
    for line in row + 1..=last {
        let next = buffer.line(line)?;
        let next = next.trim_start();
        joined.truncate(joined.trim_end().len());
        if !joined.is_empty() && !next.is_empty() && !next.starts_with(')') {
            joined.push(' ');
        }
        joined.push_str(next);
    }
    Some(replace(buffer, start, end, joined, start + join_col))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn character_edits_respect_unicode_and_line_ends() {
        let mut buffer = Buffer::new();
        buffer.insert("aé🙂\nnext");
        let cursor = Cursor::from_offset(buffer.rope(), 1);
        characters(&mut buffer, cursor, 2, Some('x')).unwrap();
        assert_eq!(buffer.text(), "axx\nnext");
        let cursor = Cursor::from_offset(buffer.rope(), 1);
        characters(&mut buffer, cursor, 9, None).unwrap();
        assert_eq!(buffer.text(), "a\nnext");
    }

    #[test]
    fn join_respects_count_and_crlf() {
        let mut buffer = Buffer::new();
        buffer.insert("one\r\n  two\r\nthree\r\nfour");
        join(&mut buffer, Cursor::origin(), 3).unwrap();
        assert_eq!(buffer.text(), "one two three\r\nfour");
    }
}
