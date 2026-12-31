//! Put register contents into a buffer.

use super::{Buffer, Cursor, Position};

/// The inserted text and its position, for undo history.
pub struct PutEdit {
    pub position: Position,
    pub text: String,
    pub cursor: Position,
}

pub fn put(
    buffer: &mut Buffer,
    cursor: Cursor,
    text: &str,
    linewise: bool,
    after: bool,
) -> PutEdit {
    let rope = buffer.rope();
    let row = cursor.position.row.min(rope.len_lines() - 1);
    let (offset, inserted, cursor_offset) = if linewise {
        let mut line_text = text.to_owned();
        if !line_text.ends_with('\n') {
            line_text.push('\n');
        }
        if after && row + 1 >= rope.len_lines() {
            let offset = rope.len_chars();
            if offset == 0 {
                (0, line_text.trim_end_matches('\n').to_owned(), 0)
            } else {
                let inserted = format!("\n{}", line_text.strip_suffix('\n').unwrap_or(&line_text));
                (offset, inserted, offset + 1)
            }
        } else {
            let offset = rope.line_to_char(row + usize::from(after));
            (offset, line_text, offset)
        }
    } else {
        let offset = (cursor.offset + usize::from(after)).min(rope.len_chars());
        (offset, text.to_owned(), offset)
    };
    let position = Cursor::from_offset(buffer.rope(), offset).position;
    buffer.set_cursor_offset(offset);
    buffer.insert(&inserted);
    let cursor = Cursor::from_offset(buffer.rope(), cursor_offset).position;
    PutEdit {
        position,
        text: inserted,
        cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linewise_visual_yank_put_before_has_no_extra_blank() {
        let mut buffer = Buffer::new();
        buffer.insert("first\nsecond\nthird");
        let text = buffer.rope().slice(..13).to_string();
        assert_eq!(text, "first\nsecond\n");
        let edit = put(&mut buffer, Cursor::origin(), &text, true, false);
        assert_eq!(buffer.text(), "first\nsecond\nfirst\nsecond\nthird");
        assert_eq!(edit.cursor, Position::origin());
    }

    #[test]
    fn linewise_put_after_unterminated_last_line() {
        let mut buffer = Buffer::new();
        buffer.insert("first");
        let edit = put(&mut buffer, Cursor::origin(), "second\n", true, true);
        assert_eq!(buffer.text(), "first\nsecond");
        assert_eq!(edit.cursor, Position::new(1, 0));
    }
}
