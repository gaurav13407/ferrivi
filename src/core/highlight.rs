//! Syntax spans use UTF-8 byte ranges, as returned by Tree-sitter.

use std::ops::Range;
use std::path::PathBuf;
use tree_sitter::{InputEdit, Language, Parser, Point, Query, QueryCursor, Tree};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Comment,
    String,
    Keyword,
    Type,
    Function,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub kind: Kind,
}

/// Cache highlighting until the buffer text or file type changes.
#[derive(Default)]
pub struct Syntax {
    key: Option<(u64, Option<PathBuf>)>,
    spans: Vec<Span>,
    grammar: Option<(String, TreeHighlighter)>,
}

#[allow(dead_code)]
impl Syntax {
    pub fn register(
        &mut self,
        extension: &str,
        language: Language,
        query: &str,
    ) -> anyhow::Result<()> {
        self.grammar = Some((extension.to_owned(), TreeHighlighter::new(language, query)?));
        self.key = None;
        Ok(())
    }

    pub fn update(&mut self, buffer: &crate::core::Buffer) {
        let key = (buffer.revision(), buffer.file_path().map(ToOwned::to_owned));
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let extension = buffer
            .file_path()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str());
        let source = buffer.text();
        self.spans = if let Some((_, grammar)) = self
            .grammar
            .as_mut()
            .filter(|(name, _)| Some(name.as_str()) == extension)
        {
            normalize(grammar.highlight(&source))
        } else if extension == Some("rs") {
            rust_tokens(&source)
        } else {
            Vec::new()
        };
        self.key = Some(key);
    }

    pub fn kind_at(&self, byte: usize) -> Option<Kind> {
        let index = self.spans.partition_point(|span| span.range.start <= byte);
        index.checked_sub(1).and_then(|i| {
            let span = &self.spans[i];
            span.range.contains(&byte).then_some(span.kind)
        })
    }
}

/// Resolve nested query captures in favor of the most specific range.
fn normalize(spans: Vec<Span>) -> Vec<Span> {
    use std::collections::BTreeSet;
    let mut events = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        if !span.range.is_empty() {
            events.push((span.range.start, true, index));
            events.push((span.range.end, false, index));
        }
    }
    events.sort_unstable();
    let mut active: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut result: Vec<Span> = Vec::new();
    let mut previous = 0;
    for (position, entering, index) in events {
        if previous < position {
            if let Some(&(_, current)) = active.first() {
                let kind = spans[current].kind;
                if let Some(last) = result
                    .last_mut()
                    .filter(|s| s.range.end == previous && s.kind == kind)
                {
                    last.range.end = position;
                } else {
                    result.push(Span {
                        range: previous..position,
                        kind,
                    });
                }
            }
            previous = position;
        }
        let priority = (spans[index].range.len(), index);
        if entering {
            active.insert(priority);
        } else {
            active.remove(&priority);
        }
    }
    result
}

fn capture_kind(name: &str) -> Option<Kind> {
    match name.split('.').next()? {
        "comment" => Some(Kind::Comment),
        "string" | "character" => Some(Kind::String),
        "keyword" | "operator" => Some(Kind::Keyword),
        "type" | "constructor" => Some(Kind::Type),
        "function" | "method" => Some(Kind::Function),
        "number" | "constant" => Some(Kind::Number),
        _ => None,
    }
}

fn point(text: &str, byte: usize) -> Point {
    let prefix = &text[..byte];
    Point {
        row: prefix.bytes().filter(|&b| b == b'\n').count(),
        column: prefix.rsplit('\n').next().unwrap_or("").len(),
    }
}

/// Describe a single replacement between two snapshots, on UTF-8 boundaries.
fn edit_between(old: &str, new: &str) -> InputEdit {
    let mut start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let mut suffix = old[start..]
        .bytes()
        .rev()
        .zip(new[start..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1;
    }
    let old_end = old.len() - suffix;
    let new_end = new.len() - suffix;
    InputEdit {
        start_byte: start,
        old_end_byte: old_end,
        new_end_byte: new_end,
        start_position: point(old, start),
        old_end_position: point(old, old_end),
        new_end_position: point(new, new_end),
    }
}

/// A grammar and query can be supplied by a future language registration.
#[allow(dead_code)]
pub struct TreeHighlighter {
    parser: Parser,
    query: Query,
    tree: Option<Tree>,
    source: String,
}

#[allow(dead_code)]
impl TreeHighlighter {
    pub fn new(language: Language, query: &str) -> anyhow::Result<Self> {
        let mut parser = Parser::new();
        parser.set_language(&language)?;
        let query = Query::new(&language, query)?;
        Ok(Self {
            parser,
            query,
            tree: None,
            source: String::new(),
        })
    }

    pub fn highlight(&mut self, source: &str) -> Vec<Span> {
        if self.source != source {
            if let Some(tree) = &mut self.tree {
                tree.edit(&edit_between(&self.source, source));
            }
        }
        self.tree = self.parser.parse(source, self.tree.as_ref());
        self.source = source.to_owned();
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut cursor = QueryCursor::new();
        let mut spans = Vec::new();
        for (matched, index) in cursor.captures(&self.query, tree.root_node(), source.as_bytes()) {
            let capture = matched.captures[index];
            if let Some(kind) = capture_kind(self.query.capture_names()[capture.index as usize]) {
                spans.push(Span {
                    range: capture.node.byte_range(),
                    kind,
                });
            }
        }
        spans.sort_by_key(|span| (span.range.start, span.range.len()));
        spans
    }
}

/// Offline Rust token coloring used until a Tree-sitter grammar is registered.
pub fn rust_tokens(source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < source.len() {
        let start = i;
        let rest = &source[i..];
        let ch = rest.chars().next().unwrap();
        let kind = if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
            Some(Kind::Comment)
        } else if rest.starts_with("/*") {
            i += 2;
            let mut depth = 1;
            while i < source.len() && depth > 0 {
                if source[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                } else if source[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += source[i..].chars().next().unwrap().len_utf8();
                }
            }
            Some(Kind::Comment)
        } else if ch == '"' {
            i += 1;
            while i < source.len() {
                let next = source[i..].chars().next().unwrap();
                i += next.len_utf8();
                if next == '"' {
                    break;
                }
                if next == '\\' && i < source.len() {
                    i += source[i..].chars().next().unwrap().len_utf8();
                }
            }
            Some(Kind::String)
        } else if ch.is_ascii_digit() {
            i += 1;
            while let Some(next) = source[i..].chars().next() {
                if !(next.is_ascii_alphanumeric() || next == '_') {
                    break;
                }
                i += next.len_utf8();
            }
            Some(Kind::Number)
        } else if ch == '_' || ch.is_alphabetic() {
            i += ch.len_utf8();
            while let Some(next) = source[i..].chars().next() {
                if !(next == '_' || next.is_alphanumeric()) {
                    break;
                }
                i += next.len_utf8();
            }
            match &source[start..i] {
                "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn"
                | "else" | "enum" | "extern" | "false" | "fn" | "for" | "if" | "impl" | "in"
                | "let" | "loop" | "match" | "mod" | "move" | "mut" | "pub" | "ref" | "return"
                | "self" | "Self" | "static" | "struct" | "super" | "trait" | "true" | "type"
                | "unsafe" | "use" | "where" | "while" => Some(Kind::Keyword),
                _ if ch.is_uppercase() => Some(Kind::Type),
                _ => None,
            }
        } else {
            i += ch.len_utf8();
            None
        };
        if let Some(kind) = kind {
            spans.push(Span {
                range: start..i,
                kind,
            });
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_captures_choose_the_most_specific_span() {
        let spans = normalize(vec![
            Span {
                range: 0..10,
                kind: Kind::String,
            },
            Span {
                range: 3..5,
                kind: Kind::Number,
            },
        ]);
        assert_eq!(
            spans,
            vec![
                Span {
                    range: 0..3,
                    kind: Kind::String
                },
                Span {
                    range: 3..5,
                    kind: Kind::Number
                },
                Span {
                    range: 5..10,
                    kind: Kind::String
                },
            ]
        );
    }

    #[test]
    fn syntax_refreshes_after_edits_and_ignores_unknown_files() {
        let mut buffer = crate::core::Buffer::open("highlight-fixture.rs").unwrap();
        buffer.insert("let café = 42;");
        let mut syntax = Syntax::default();
        syntax.update(&buffer);
        assert_eq!(syntax.kind_at(0), Some(Kind::Keyword));
        assert_eq!(syntax.kind_at(12), Some(Kind::Number));
        buffer.insert(" // comment");
        syntax.update(&buffer);
        assert_eq!(syntax.kind_at(16), Some(Kind::Comment));
        let mut plain = crate::core::Buffer::open("highlight-fixture.txt").unwrap();
        plain.insert("let x = 1;");
        syntax.update(&plain);
        assert_eq!(syntax.kind_at(0), None);
    }

    #[test]
    fn edits_respect_utf8_and_byte_columns() {
        let edit = edit_between("é\nabc", "é\na🙂c");
        assert_eq!(edit.start_byte, 4);
        assert_eq!(edit.old_end_byte, 5);
        assert_eq!(edit.new_end_byte, 8);
        assert_eq!(edit.start_position, Point { row: 1, column: 1 });
        assert_eq!(edit.new_end_position, Point { row: 1, column: 5 });
    }

    #[test]
    fn rust_tokens_handle_nested_comments_and_strings() {
        let source = "let café = \"// hi\"; /* a /* b */ c */ 42";
        let spans = rust_tokens(source);
        let tokens: Vec<_> = spans
            .iter()
            .map(|s| (&source[s.range.clone()], s.kind))
            .collect();
        assert_eq!(
            tokens,
            vec![
                ("let", Kind::Keyword),
                ("\"// hi\"", Kind::String),
                ("/* a /* b */ c */", Kind::Comment),
                ("42", Kind::Number)
            ]
        );
    }

    #[test]
    fn maps_query_capture_names() {
        assert_eq!(capture_kind("function.method"), Some(Kind::Function));
        assert_eq!(capture_kind("unknown"), None);
    }
}
