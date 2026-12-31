//! Completion candidates and edit plans use editor character offsets.

use crate::core::Buffer;
use lsp_types::{CompletionItem, CompletionTextEdit, InsertTextFormat, Range as LspRange};
use std::ops::Range;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub label: String,
    pub edits: Vec<Edit>,
    pub main: usize,
}

#[derive(Default)]
pub struct Popup {
    pub signature: Option<(u64, usize)>,
    pub changed: Option<Instant>,
    pub request: Option<u64>,
    pub items: Vec<Candidate>,
    pub selected: usize,
    pub shown: bool,
}

impl Popup {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn move_selection(&mut self, down: bool) {
        if self.items.is_empty() {
            return;
        }
        self.selected = if down {
            (self.selected + 1) % self.items.len()
        } else {
            (self.selected + self.items.len() - 1) % self.items.len()
        };
    }
}

fn word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

pub fn prefix(buffer: &Buffer, offset: usize) -> (Range<usize>, String) {
    let rope = buffer.rope();
    let end = offset.min(rope.len_chars());
    let mut start = end;
    while start > 0 && word(rope.char(start - 1)) {
        start -= 1;
    }
    (start..end, rope.slice(start..end).to_string())
}

fn score(label: &str, prefix: &str) -> Option<(u8, usize)> {
    let label = label.to_lowercase();
    let prefix = prefix.to_lowercase();
    if label.starts_with(&prefix) {
        return Some((0, label.chars().count()));
    }
    let mut chars = label.chars();
    let mut gaps = 0;
    for wanted in prefix.chars() {
        loop {
            match chars.next() {
                Some(c) if c == wanted => break,
                Some(_) => gaps += 1,
                None => return None,
            }
        }
    }
    Some((1, gaps))
}

fn offset_at(buffer: &Buffer, p: lsp_types::Position) -> Option<usize> {
    let rope = buffer.rope();
    let row = p.line as usize;
    if row >= rope.len_lines() {
        return None;
    }
    let line = rope.line(row);
    let mut units = 0;
    let mut chars = 0;
    for ch in line
        .chars()
        .take(crate::core::cursor::line_content_len(line))
    {
        if units == p.character as usize {
            break;
        }
        units += ch.len_utf16();
        chars += 1;
    }
    (units == p.character as usize).then(|| rope.line_to_char(row) + chars)
}

pub fn range_at(buffer: &Buffer, range: LspRange) -> Option<Range<usize>> {
    let start = offset_at(buffer, range.start)?;
    let end = offset_at(buffer, range.end)?;
    (start <= end).then_some(start..end)
}

pub fn valid_edits(edits: &[Edit]) -> bool {
    for (i, a) in edits.iter().enumerate() {
        for b in &edits[i + 1..] {
            if a.range.start == b.range.start
                || (a.range.start < b.range.end && b.range.start < a.range.end)
            {
                return false;
            }
        }
    }
    true
}

fn from_lsp(buffer: &Buffer, prefix: Range<usize>, item: CompletionItem) -> Option<Candidate> {
    if item.insert_text_format == Some(InsertTextFormat::SNIPPET) {
        return None;
    }
    let (range, text) = match item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => (range_at(buffer, edit.range)?, edit.new_text),
        Some(CompletionTextEdit::InsertAndReplace(edit)) => {
            (range_at(buffer, edit.replace)?, edit.new_text)
        }
        None => (
            prefix,
            item.insert_text.unwrap_or_else(|| item.label.clone()),
        ),
    };
    let mut edits = vec![Edit { range, text }];
    for edit in item.additional_text_edits.unwrap_or_default() {
        edits.push(Edit {
            range: range_at(buffer, edit.range)?,
            text: edit.new_text,
        });
    }
    valid_edits(&edits).then_some(Candidate {
        label: item.label,
        edits,
        main: 0,
    })
}

pub fn candidates(buffer: &Buffer, offset: usize, remote: Vec<CompletionItem>) -> Vec<Candidate> {
    let (range, prefix) = prefix(buffer, offset);
    let mut ranked = Vec::new();
    for item in remote {
        let sort = item.sort_text.clone().unwrap_or_else(|| item.label.clone());
        if let Some(rank) = score(item.filter_text.as_deref().unwrap_or(&item.label), &prefix) {
            if let Some(candidate) = from_lsp(buffer, range.clone(), item) {
                ranked.push((rank, 0u8, sort, candidate));
            }
        }
    }
    let mut words = std::collections::HashSet::new();
    let mut current = String::new();
    let end = buffer.rope().len_chars().min(offset.saturating_add(64_000));
    let start = offset.saturating_sub(64_000).min(end);
    for ch in buffer
        .rope()
        .slice(start..end)
        .chars()
        .chain(std::iter::once(' '))
    {
        if word(ch) {
            current.push(ch);
        } else if !current.is_empty() {
            let value = std::mem::take(&mut current);
            if value != prefix && words.insert(value.clone()) {
                if let Some(rank) = score(&value, &prefix) {
                    let candidate = Candidate {
                        label: value.clone(),
                        edits: vec![Edit {
                            range: range.clone(),
                            text: value.clone(),
                        }],
                        main: 0,
                    };
                    ranked.push((rank, 1u8, value, candidate));
                }
            }
        }
    }
    ranked.sort_by(|a, b| (&a.0, a.1, &a.2).cmp(&(&b.0, b.1, &b.2)));
    let mut seen = std::collections::HashSet::new();
    ranked
        .into_iter()
        .filter_map(|(_, _, _, c)| seen.insert(c.label.clone()).then_some(c))
        .take(100)
        .collect()
}

/// Apply edits from the end so all ranges refer to the original snapshot.
/// Returns the cursor offset after the primary edit and preceding additions.
pub fn cursor_after(candidate: &Candidate) -> Option<usize> {
    let main = candidate.edits.get(candidate.main)?;
    let mut position = main.range.start.checked_add(main.text.chars().count())? as isize;
    for (i, edit) in candidate.edits.iter().enumerate() {
        if i != candidate.main && edit.range.end <= main.range.start {
            position += edit.text.chars().count() as isize - edit.range.len() as isize;
        }
    }
    usize::try_from(position).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranks_sources_and_rejects_overlapping_edits() {
        let mut buffer = Buffer::new();
        buffer.insert("alpha alphabet alpine al");
        let items = candidates(&buffer, buffer.rope().len_chars(), vec![]);
        assert_eq!(items[0].label, "alpha");
        assert!(items.iter().any(|c| c.label == "alpine"));
        assert!(!valid_edits(&[
            Edit {
                range: 1..4,
                text: "".into()
            },
            Edit {
                range: 3..5,
                text: "".into()
            },
        ]));
    }
    #[test]
    fn utf16_ranges_and_additional_edits() {
        let mut buffer = Buffer::new();
        buffer.insert("🙂\nfo");
        let item: CompletionItem = serde_json::from_value(serde_json::json!({
            "label":"format", "textEdit":{"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":2}},"newText":"format"},
            "additionalTextEdits":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"newText":"use;\n"}]
        })).unwrap();
        let candidate = from_lsp(&buffer, 2..4, item).unwrap();
        assert_eq!(candidate.edits[0].range, 2..4);
        assert_eq!(cursor_after(&candidate), Some(13));
        assert_eq!(offset_at(&buffer, lsp_types::Position::new(0, 1)), None);
    }
}
