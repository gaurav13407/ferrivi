//! Text objects return complete ranges independent of the cursor's column.

use super::{motion::Motion, Buffer, Cursor};

#[derive(Debug, Clone, Copy)]
pub enum Object {
    Word {
        around: bool,
    },
    Quote {
        quote: char,
        around: bool,
    },
    Pair {
        open: char,
        close: char,
        around: bool,
    },
}

pub struct TextObject {
    pub object: Object,
    pub count: usize,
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

impl TextObject {
    fn range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        let rope = buffer.rope();
        let len = rope.len_chars();
        let pos = cursor.offset.min(len);
        let empty = (pos, pos);
        match self.object {
            Object::Word { around } => {
                if pos == len {
                    return empty;
                }
                let class = word_class(rope.char(pos));
                let mut start = pos;
                let mut end = pos;
                while start > 0
                    && word_class(rope.char(start - 1)) == class
                    && rope.char(start - 1) != '\n'
                {
                    start -= 1;
                }
                while end < len && word_class(rope.char(end)) == class && rope.char(end) != '\n' {
                    end += 1;
                }
                if end == start {
                    return empty;
                }
                for _ in 1..self.count {
                    let mut next = end;
                    while next < len && rope.char(next).is_whitespace() {
                        next += 1;
                    }
                    if next == len {
                        break;
                    }
                    let class = word_class(rope.char(next));
                    end = next + 1;
                    while end < len && word_class(rope.char(end)) == class {
                        end += 1;
                    }
                }
                if around && class != 0 {
                    let original_end = end;
                    while end < len && matches!(rope.char(end), ' ' | '\t') {
                        end += 1;
                    }
                    if end == original_end {
                        while start > 0 && matches!(rope.char(start - 1), ' ' | '\t') {
                            start -= 1;
                        }
                    }
                }
                (start, end)
            }
            Object::Quote { quote, around } => {
                let row = cursor.position.row.min(rope.len_lines() - 1);
                let start = rope.line_to_char(row);
                let end = start + super::cursor::line_content_len(rope.line(row));
                let mut marks = Vec::new();
                let mut escaped = false;
                for i in start..end {
                    let c = rope.char(i);
                    if c == quote && !escaped {
                        marks.push(i);
                    }
                    escaped = c == '\\' && !escaped;
                }
                for index in (0..marks.len().saturating_sub(1)).step_by(2) {
                    let (a, b) = (marks[index], marks[index + 1]);
                    if pos <= b {
                        return if around { (a, b + 1) } else { (a + 1, b) };
                    }
                }
                empty
            }
            Object::Pair {
                open,
                close,
                around,
            } => {
                let mut stack = Vec::new();
                for i in 0..len {
                    let c = rope.char(i);
                    if c == open {
                        stack.push(i);
                    }
                    if c == close {
                        if let Some(start) = stack.pop() {
                            if start <= pos && pos <= i && stack.len() + 1 >= self.count {
                                // Select the requested enclosing pair.
                                let start = if self.count == 1 {
                                    start
                                } else {
                                    stack[stack.len() + 1 - self.count]
                                };
                                if self.count == 1 {
                                    return if around {
                                        (start, i + 1)
                                    } else {
                                        (start + 1, i)
                                    };
                                }
                                // The outer closing delimiter is found on the next pass.
                                return self.pair_end(buffer, start, open, close, around);
                            }
                        }
                    }
                }
                // Vim also selects the next pair on the current line when the
                // cursor is outside any enclosing pair.
                let row = cursor.position.row.min(rope.len_lines() - 1);
                let line_end =
                    rope.line_to_char(row) + super::cursor::line_content_len(rope.line(row));
                if let Some(start) = (pos..line_end).find(|&i| rope.char(i) == open) {
                    return self.pair_end(buffer, start, open, close, around);
                }
                empty
            }
        }
    }

    fn pair_end(
        &self,
        buffer: &Buffer,
        start: usize,
        open: char,
        close: char,
        around: bool,
    ) -> (usize, usize) {
        let rope = buffer.rope();
        let mut depth = 0usize;
        for i in start..rope.len_chars() {
            if rope.char(i) == open {
                depth += 1;
            }
            if rope.char(i) == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return if around {
                        (start, i + 1)
                    } else {
                        (start + 1, i)
                    };
                }
            }
        }
        (start, start)
    }
}

impl Motion for TextObject {
    fn apply(&self, buffer: &Buffer, cursor: &Cursor) -> Cursor {
        Cursor::from_offset(buffer.rope(), self.range(buffer, cursor).1)
    }

    fn operator_range(&self, buffer: &Buffer, cursor: &Cursor) -> (usize, usize) {
        self.range(buffer, cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(text: &str, col: usize, object: Object, count: usize) -> String {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        let cursor = Cursor::from_offset(buffer.rope(), col);
        let (a, b) = TextObject { object, count }.operator_range(&buffer, &cursor);
        buffer.rope().slice(a..b).to_string()
    }

    #[test]
    fn word_objects_include_the_start_and_respect_unicode() {
        assert_eq!(
            selected("one café three", 6, Object::Word { around: false }, 1),
            "café"
        );
        assert_eq!(
            selected("one café three", 6, Object::Word { around: true }, 1),
            "café "
        );
        assert_eq!(
            selected("one two three four", 1, Object::Word { around: false }, 2),
            "one two"
        );
        assert_eq!(selected("a::b", 1, Object::Word { around: false }, 1), "::");
    }

    #[test]
    fn pair_outside_cursor_selects_next_on_line() {
        assert_eq!(
            selected(
                "a (b (c) d) e",
                0,
                Object::Pair {
                    open: '(',
                    close: ')',
                    around: false
                },
                1
            ),
            "b (c) d"
        );
        assert_eq!(
            selected(
                "a\n(b)",
                0,
                Object::Pair {
                    open: '(',
                    close: ')',
                    around: false
                },
                1
            ),
            ""
        );
    }

    #[test]
    fn quoted_and_nested_objects() {
        assert_eq!(
            selected(
                "say \"hello\" now",
                7,
                Object::Quote {
                    quote: '"',
                    around: false
                },
                1
            ),
            "hello"
        );
        assert_eq!(
            selected(
                "a (b (c) d) e",
                6,
                Object::Pair {
                    open: '(',
                    close: ')',
                    around: false
                },
                2
            ),
            "b (c) d"
        );
        assert_eq!(
            selected(
                "no quote",
                2,
                Object::Quote {
                    quote: '"',
                    around: true
                },
                1
            ),
            ""
        );
    }
}
