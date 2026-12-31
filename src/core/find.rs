//! Character searches and delimiter matching within motions.

use super::{motion::Motion, Buffer, Cursor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindKind {
    Forward,
    Backward,
    TillForward,
    TillBackward,
}

impl FindKind {
    pub fn reversed(self) -> Self {
        match self {
            Self::Forward => Self::Backward,
            Self::Backward => Self::Forward,
            Self::TillForward => Self::TillBackward,
            Self::TillBackward => Self::TillForward,
        }
    }
}

pub struct FindMotion {
    pub kind: FindKind,
    pub target: char,
    pub count: usize,
    pub repeat: bool,
}

impl FindMotion {
    fn found(&self, buffer: &Buffer, cursor: &Cursor) -> Option<usize> {
        let rope = buffer.rope();
        let row = cursor.position.row.min(rope.len_lines() - 1);
        let start = rope.line_to_char(row);
        let end = start + super::cursor::line_content_len(rope.line(row));
        let pos = cursor.offset.clamp(start, end);
        let forward = matches!(self.kind, FindKind::Forward | FindKind::TillForward);
        let till = matches!(self.kind, FindKind::TillForward | FindKind::TillBackward);
        let mut remaining = self.count.max(1);
        if forward {
            let skip = usize::from(self.repeat && till);
            for i in pos.saturating_add(1 + skip)..end {
                if rope.char(i) == self.target {
                    remaining -= 1;
                    if remaining == 0 {
                        return Some(i);
                    }
                }
            }
        } else {
            let skip = usize::from(self.repeat && till);
            for i in (start..pos.saturating_sub(skip)).rev() {
                if rope.char(i) == self.target {
                    remaining -= 1;
                    if remaining == 0 {
                        return Some(i);
                    }
                }
            }
        }
        None
    }
}

impl Motion for FindMotion {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let Some(found) = self.found(buffer, cursor) else {
            return *cursor;
        };
        let offset = match self.kind {
            FindKind::Forward | FindKind::Backward => found,
            FindKind::TillForward => found.saturating_sub(1),
            FindKind::TillBackward => found + 1,
        };
        Cursor::from_offset(buffer.rope(), offset)
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let Some(found) = self.found(buffer, cursor) else {
            return (cursor.offset, cursor.offset);
        };
        match self.kind {
            FindKind::Forward => (cursor.offset, found + 1),
            FindKind::TillForward => (cursor.offset, found),
            FindKind::Backward => (found, cursor.offset),
            FindKind::TillBackward => (found + 1, cursor.offset),
        }
    }
}

pub struct MatchBracket;

impl Motion for MatchBracket {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        let rope = buffer.rope();
        let row = cursor.position.row.min(rope.len_lines() - 1);
        let end = rope.line_to_char(row) + super::cursor::line_content_len(rope.line(row));
        let brackets = "()[]{}";
        let Some(start) = (cursor.offset..end).find(|&i| brackets.contains(rope.char(i))) else {
            return *cursor;
        };
        let (open, close, forward) = match rope.char(start) {
            '(' => ('(', ')', true),
            ')' => ('(', ')', false),
            '[' => ('[', ']', true),
            ']' => ('[', ']', false),
            '{' => ('{', '}', true),
            '}' => ('{', '}', false),
            _ => return *cursor,
        };
        let mut depth = 0usize;
        if forward {
            for i in start..rope.len_chars() {
                if rope.char(i) == open {
                    depth += 1;
                }
                if rope.char(i) == close {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Cursor::from_offset(rope, i);
                    }
                }
            }
        } else {
            for i in (0..=start).rev() {
                if rope.char(i) == close {
                    depth += 1;
                }
                if rope.char(i) == open {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Cursor::from_offset(rope, i);
                    }
                }
            }
        }
        *cursor
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let target = self.apply(buffer, cursor).offset;
        if target == cursor.offset {
            return (target, target);
        }
        (target.min(cursor.offset), target.max(cursor.offset) + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_counts_till_repeat_and_operator_ranges() {
        let mut buffer = Buffer::new();
        buffer.insert("aébéxé\nnext");
        let cursor = Cursor::origin();
        let find = FindMotion {
            kind: FindKind::Forward,
            target: 'é',
            count: 2,
            repeat: false,
        };
        assert_eq!(find.apply(&buffer, &cursor).offset, 3);
        assert_eq!(find.operator_range(&buffer, &cursor), (0, 4));
        let till = FindMotion {
            kind: FindKind::TillForward,
            target: 'é',
            count: 1,
            repeat: true,
        };
        assert_eq!(
            till.apply(&buffer, &Cursor::from_offset(buffer.rope(), 0))
                .offset,
            2
        );
        let missing = FindMotion {
            kind: FindKind::Forward,
            target: 'z',
            count: 1,
            repeat: false,
        };
        assert_eq!(missing.operator_range(&buffer, &cursor), (0, 0));
    }

    #[test]
    fn bracket_matching_handles_nesting_and_reverse() {
        let mut buffer = Buffer::new();
        buffer.insert("a (b [c] d) z");
        let first = Cursor::from_offset(buffer.rope(), 0);
        let end = MatchBracket.apply(&buffer, &first);
        assert_eq!(end.offset, 10);
        assert_eq!(MatchBracket.apply(&buffer, &end).offset, 2);
    }
}
