//! Cursor positioning for entering insert mode.

use super::{Buffer, Cursor, Position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertPlacement {
    AtCursor,
    AfterCursor,
    FirstNonWhitespace,
    LineEnd,
    Below,
    Above,
}

/// Position the cursor and, for open-line commands, insert a newline.
/// The returned edit describes the insertion for undo history.
pub fn prepare_insert(
    buffer: &mut Buffer,
    cursor: Cursor,
    placement: InsertPlacement,
) -> (Cursor, Option<Position>) {
    let rope = buffer.rope();
    let row = cursor.position.row.min(rope.len_lines() - 1);
    let line = rope.line(row);
    let length = line.chars().take_while(|&c| c != '\n' && c != '\r').count();
    let start = rope.line_to_char(row);
    let offset = match placement {
        InsertPlacement::AtCursor => cursor.offset,
        InsertPlacement::AfterCursor => start + (cursor.position.col + 1).min(length),
        InsertPlacement::FirstNonWhitespace => {
            start
                + line
                    .chars()
                    .take(length)
                    .take_while(|c| c.is_whitespace())
                    .count()
        }
        InsertPlacement::LineEnd => start + length,
        InsertPlacement::Above => start,
        InsertPlacement::Below => {
            if row + 1 < rope.len_lines() {
                rope.line_to_char(row + 1)
            } else {
                rope.len_chars()
            }
        }
    };
    let below_at_eof = placement == InsertPlacement::Below && row + 1 >= rope.len_lines();
    let open = matches!(placement, InsertPlacement::Above | InsertPlacement::Below);
    let edit = if open {
        let position = Cursor::from_offset(buffer.rope(), offset).position;
        buffer.insert_at(position, "\n");
        Some(position)
    } else {
        None
    };
    let cursor_offset = if below_at_eof { offset + 1 } else { offset };
    buffer.set_cursor_offset(cursor_offset);
    (buffer.cursor(), edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        buffer
    }

    #[test]
    fn insert_positions_use_character_offsets() {
        let mut buffer = buffer("  café\nnext");
        let cursor = Cursor::from_position(buffer.rope(), Position::new(0, 3));
        for (placement, col) in [
            (InsertPlacement::AtCursor, 3),
            (InsertPlacement::AfterCursor, 4),
            (InsertPlacement::FirstNonWhitespace, 2),
            (InsertPlacement::LineEnd, 6),
        ] {
            let (result, edit) = prepare_insert(&mut buffer, cursor, placement);
            assert_eq!(result.position, Position::new(0, col));
            assert_eq!(edit, None);
        }
    }

    #[test]
    fn open_lines_preserves_existing_text() {
        let mut text = buffer("one\ntwo");
        let cursor = Cursor::from_position(text.rope(), Position::new(0, 1));
        let (cursor, _) = prepare_insert(&mut text, cursor, InsertPlacement::Below);
        assert_eq!(text.text(), "one\n\ntwo");
        assert_eq!(cursor.position, Position::new(1, 0));
        let (cursor, _) = prepare_insert(&mut text, cursor, InsertPlacement::Above);
        assert_eq!(text.text(), "one\n\n\ntwo");
        assert_eq!(cursor.position, Position::new(1, 0));
    }

    #[test]
    fn open_below_unterminated_and_empty_lines() {
        for initial in ["", "hello"] {
            let mut text = buffer(initial);
            let cursor = Cursor::origin();
            let (cursor, _) = prepare_insert(&mut text, cursor, InsertPlacement::Below);
            assert_eq!(text.text(), format!("{initial}\n"));
            assert_eq!(cursor.position, Position::new(1, 0));
        }
    }
}
