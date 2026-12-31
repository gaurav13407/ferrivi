//! Navigation results, workspace rename plans and local file discovery.

use crate::{
    completion::{self, Edit},
    core::Buffer,
};
use anyhow::{anyhow, bail, Context, Result};
use lsp_types::{
    DocumentChangeOperation, DocumentChanges, Location, OneOf, TextEdit, WorkspaceEdit,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub fn uri_path(uri: &str) -> Result<PathBuf> {
    let raw = uri
        .strip_prefix("file://")
        .context("Only file URIs are supported")?;
    #[cfg(windows)]
    let raw = if raw.starts_with('/') {
        raw.to_owned()
    } else {
        format!("//{raw}")
    };
    #[cfg(not(windows))]
    let raw = if let Some(path) = raw.strip_prefix("localhost/") {
        // Retain the leading slash.
        return decode_path(&format!("/{path}"));
    } else if raw.starts_with('/') {
        raw
    } else {
        bail!("Remote file authorities are unsupported")
    };
    let mut bytes = Vec::new();
    let mut input = raw.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let hi = input
                .next()
                .and_then(|c| (c as char).to_digit(16))
                .context("Invalid URI escape")?;
            let lo = input
                .next()
                .and_then(|c| (c as char).to_digit(16))
                .context("Invalid URI escape")?;
            bytes.push((hi * 16 + lo) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let path = String::from_utf8(bytes).context("Invalid UTF-8 file URI")?;
    #[cfg(windows)]
    let path = if path.as_bytes().get(2) == Some(&b':') {
        path[1..].to_owned()
    } else {
        path
    };
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        bail!("File URI is not absolute");
    }
    Ok(path)
}

#[cfg(not(windows))]
fn decode_path(path: &str) -> Result<PathBuf> {
    uri_path(&format!("file://{path}"))
}

pub fn definition(value: Value) -> Result<Option<(PathBuf, lsp_types::Position)>> {
    if value.is_null() {
        return Ok(None);
    }
    let item = if let Some(items) = value.as_array() {
        let Some(first) = items.first() else {
            return Ok(None);
        };
        first.clone()
    } else {
        value
    };
    if item.get("targetUri").is_some() {
        let uri = item["targetUri"].as_str().context("Missing target URI")?;
        let range: lsp_types::Range = serde_json::from_value(item["targetSelectionRange"].clone())?;
        Ok(Some((uri_path(uri)?, range.start)))
    } else {
        let location: Location = serde_json::from_value(item)?;
        Ok(Some((
            uri_path(location.uri.as_str())?,
            location.range.start,
        )))
    }
}

pub fn hover_text(value: &Value) -> Vec<String> {
    fn collect(value: &Value, lines: &mut Vec<String>) {
        match value {
            Value::String(s) => lines.extend(s.lines().map(str::to_owned)),
            Value::Array(items) => {
                for item in items {
                    collect(item, lines);
                }
            }
            Value::Object(map) => {
                if let Some(value) = map.get("value") {
                    collect(value, lines);
                }
            }
            _ => {}
        }
    }
    let mut lines = Vec::new();
    collect(&value["contents"], &mut lines);
    lines
}

pub struct FileEdit {
    pub path: PathBuf,
    pub original: String,
    pub edits: Vec<Edit>,
    pub current: bool,
}

fn absolute(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        return Ok(path.canonicalize()?);
    }
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    Ok(absolute)
}

pub fn rename_plan(
    value: Value,
    current: &Buffer,
    root: &Path,
    current_version: Option<i32>,
) -> Result<Vec<FileEdit>> {
    let edit: WorkspaceEdit = serde_json::from_value(value).context("Invalid workspace edit")?;
    let mut changes: Vec<(String, Vec<TextEdit>, Option<i32>)> = Vec::new();
    if let Some(documents) = edit.document_changes {
        let documents = match documents {
            DocumentChanges::Edits(edits) => edits,
            DocumentChanges::Operations(ops) => ops
                .into_iter()
                .map(|op| match op {
                    DocumentChangeOperation::Edit(edit) => Ok(edit),
                    DocumentChangeOperation::Op(_) => {
                        Err(anyhow!("File operations in rename are unsupported"))
                    }
                })
                .collect::<Result<Vec<_>>>()?,
        };
        for doc in documents {
            let edits = doc
                .edits
                .into_iter()
                .map(|e| match e {
                    OneOf::Left(e) => Ok(e),
                    OneOf::Right(_) => Err(anyhow!("Annotated edits are unsupported")),
                })
                .collect::<Result<Vec<_>>>()?;
            changes.push((
                doc.text_document.uri.to_string(),
                edits,
                doc.text_document.version,
            ));
        }
    } else if let Some(docs) = edit.changes {
        for (uri, edits) in docs {
            changes.push((uri.to_string(), edits, None));
        }
    }
    let root = root.canonicalize()?;
    let current_path = current.file_path().map(absolute).transpose()?;
    let mut plan = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (uri, edits, version) in changes {
        let path = absolute(&uri_path(&uri)?)?;
        let is_current = current_path.as_ref() == Some(&path);
        if version.is_some() && (!is_current || version != current_version) {
            bail!("Rename document version is unavailable or stale");
        }
        if !path.starts_with(&root) {
            bail!("Rename outside the workspace is unsupported");
        }
        if !seen.insert(path.clone()) {
            bail!("Duplicate document in rename");
        }
        let buffer = if is_current {
            current.clone()
        } else {
            if !path.is_file() {
                bail!("Rename target does not exist");
            }
            Buffer::open(&path)?
        };
        let mut converted = Vec::new();
        for edit in edits {
            let range =
                completion::range_at(&buffer, edit.range).context("Invalid UTF-16 edit range")?;
            converted.push(Edit {
                range,
                text: edit.new_text,
            });
        }
        if !completion::valid_edits(&converted) {
            bail!("Overlapping rename edits");
        }
        converted.sort_by_key(|e| std::cmp::Reverse(e.range.start));
        plan.push(FileEdit {
            path,
            original: buffer.text(),
            edits: converted,
            current: is_current,
        });
    }
    plan.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(plan)
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    absolute(a)
        .ok()
        .zip(absolute(b).ok())
        .is_some_and(|(a, b)| a == b)
}

pub fn edited_text(file: &FileEdit) -> Result<String> {
    let mut chars: Vec<char> = file.original.chars().collect();
    for edit in &file.edits {
        if edit.range.end > chars.len() || edit.range.start > edit.range.end {
            bail!("Invalid edit range");
        }
        chars.splice(edit.range.clone(), edit.text.chars());
    }
    Ok(chars.into_iter().collect())
}

/// Validate all snapshots before writing. Restore prior files on a write failure.
pub fn write_other_files(plan: &[FileEdit]) -> Result<()> {
    let mut writes = Vec::new();
    for file in plan.iter().filter(|f| !f.current) {
        if std::fs::read_to_string(&file.path)? != file.original {
            bail!("File changed since rename preview: {}", file.path.display());
        }
        writes.push((file, edited_text(file)?));
    }
    for (index, (file, text)) in writes.iter().enumerate() {
        if let Err(error) = std::fs::write(&file.path, text) {
            let mut failed = Vec::new();
            for (previous, _) in writes.iter().take(index + 1) {
                if std::fs::write(&previous.path, &previous.original).is_err() {
                    failed.push(previous.path.display().to_string());
                }
            }
            return Err(anyhow!(
                "Rename write failed: {error}; rollback failures: {}",
                failed.join(", ")
            ));
        }
    }
    Ok(())
}

pub struct Finder {
    pub query: String,
    pub selected: usize,
    pub paths: Vec<PathBuf>,
    pub matches: Vec<PathBuf>,
    receiver: mpsc::Receiver<Vec<PathBuf>>,
}

impl Finder {
    pub fn start(root: PathBuf) -> Self {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut paths = Vec::new();
            let mut dirs = vec![root.clone()];
            while let Some(dir) = dirs.pop() {
                let Ok(entries) = std::fs::read_dir(dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    let Ok(kind) = entry.file_type() else {
                        continue;
                    };
                    if kind.is_symlink() {
                        continue;
                    }
                    if kind.is_dir() {
                        if !matches!(
                            entry.file_name().to_str(),
                            Some(".git" | "target" | "node_modules")
                        ) {
                            dirs.push(path);
                        }
                    } else if kind.is_file() {
                        paths.push(path.strip_prefix(&root).unwrap_or(&path).to_owned());
                        if paths.len() >= 20_000 {
                            break;
                        }
                    }
                }
                if paths.len() >= 20_000 {
                    break;
                }
            }
            paths.sort();
            let _ = sender.send(paths);
        });
        Self {
            query: String::new(),
            selected: 0,
            paths: Vec::new(),
            matches: Vec::new(),
            receiver,
        }
    }

    pub fn poll(&mut self) {
        if let Ok(paths) = self.receiver.try_recv() {
            self.paths = paths;
            self.filter();
        }
    }

    pub fn filter(&mut self) {
        let query = self.query.to_lowercase();
        let mut ranked: Vec<_> = self
            .paths
            .iter()
            .filter_map(|path| {
                let text = path.to_string_lossy().to_lowercase();
                let mut chars = text.chars();
                let mut gaps = 0;
                for wanted in query.chars() {
                    loop {
                        match chars.next() {
                            Some(c) if c == wanted => break,
                            Some(_) => gaps += 1,
                            None => return None,
                        }
                    }
                }
                Some((gaps, text.len(), path.clone()))
            })
            .collect();
        ranked.sort();
        self.matches = ranked.into_iter().take(200).map(|(_, _, p)| p).collect();
        self.selected = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_and_hover_support_protocol_shapes() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let path = dir.path().canonicalize().unwrap().join("é file.rs");
        std::fs::write(&path, "").unwrap();
        let uri = crate::lsp::file_uri(&path).unwrap().to_string();
        assert!(same_path(&uri_path(&uri).unwrap(), &path));
        let value = serde_json::json!([{"targetUri":uri,"targetSelectionRange":{
            "start":{"line":2,"character":3},"end":{"line":2,"character":4}
        }}]);
        let (target, position) = definition(value).unwrap().unwrap();
        assert!(same_path(&target, &path));
        assert_eq!(position, lsp_types::Position::new(2, 3));
        assert_eq!(
            hover_text(
                &serde_json::json!({"contents":[{"language":"rust","value":"fn x()"},"docs"]})
            ),
            vec!["fn x()", "docs"]
        );
        assert!(uri_path("https://example.com").is_err());
    }

    #[test]
    fn rename_previews_validates_and_detects_disk_changes() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let root = dir.path().canonicalize().unwrap();
        let first = root.join("first.rs");
        let second = root.join("second.rs");
        std::fs::write(&first, "🙂 old").unwrap();
        std::fs::write(&second, "old").unwrap();
        let current = Buffer::open(&first).unwrap();
        let a = crate::lsp::file_uri(&first).unwrap().to_string();
        let b = crate::lsp::file_uri(&second).unwrap().to_string();
        let edit = serde_json::json!({"changes":{
            a:[{"range":{"start":{"line":0,"character":3},"end":{"line":0,"character":6}},"newText":"new"}],
            b:[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},"newText":"new"}]
        }});
        let plan = rename_plan(edit, &current, &root, None).unwrap();
        assert_eq!(plan.len(), 2);
        assert!(plan
            .iter()
            .any(|f| f.current && edited_text(f).unwrap() == "🙂 new"));
        std::fs::write(&second, "changed").unwrap();
        assert!(write_other_files(&plan).is_err());
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "changed");
        std::fs::write(&second, "old").unwrap();
        write_other_files(&plan).unwrap();
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "🙂 old");
    }

    #[test]
    fn finder_ranks_and_filters_subsequences() {
        let (_tx, rx) = mpsc::channel();
        let mut finder = Finder {
            query: "mrl".into(),
            selected: 4,
            paths: vec![
                "src/main.rs".into(),
                "src/mod.rs".into(),
                "my_readme_list".into(),
            ],
            matches: Vec::new(),
            receiver: rx,
        };
        finder.filter();
        assert_eq!(finder.matches, vec![PathBuf::from("my_readme_list")]);
        assert_eq!(finder.selected, 0);
    }
}

#[derive(Debug, Clone)]
pub struct BrowserEntry {
    pub path: PathBuf,
    pub directory: bool,
}

pub struct Browser {
    pub directory: PathBuf,
    pub entries: Vec<BrowserEntry>,
    pub selected: usize,
}

impl Browser {
    pub fn open(directory: PathBuf) -> Result<Self> {
        let directory = directory.canonicalize()?;
        let mut browser = Self {
            directory: directory.clone(),
            entries: Vec::new(),
            selected: 0,
        };
        browser.chdir(directory)?;
        Ok(browser)
    }

    pub fn chdir(&mut self, directory: PathBuf) -> Result<()> {
        let entries = std::fs::read_dir(&directory)
            .with_context(|| format!("Reading {}", directory.display()))?;
        let mut next = Vec::new();
        for entry in entries {
            let entry = entry?;
            let directory = entry.file_type()?.is_dir();
            next.push(BrowserEntry {
                path: entry.path(),
                directory,
            });
        }
        next.sort_by(|a, b| {
            b.directory
                .cmp(&a.directory)
                .then_with(|| {
                    a.path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_lowercase())
                        .cmp(
                            &b.path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_lowercase()),
                        )
                })
                .then_with(|| a.path.cmp(&b.path))
        });
        self.directory = directory;
        self.entries = next;
        self.selected = 0;
        Ok(())
    }

    pub fn move_selection(&mut self, down: bool) {
        if down {
            self.selected = (self.selected + 1).min(self.entries.len().saturating_sub(1));
        } else {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    pub fn parent(&mut self) -> Result<()> {
        if let Some(parent) = self.directory.parent() {
            self.chdir(parent.to_owned())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod browser_tests {
    use super::*;

    #[test]
    fn browser_sorts_navigates_and_preserves_directory_on_error() {
        let dir = tempfile::tempdir_in(".").unwrap();
        std::fs::create_dir(dir.path().join("folder")).unwrap();
        std::fs::write(dir.path().join("a.rs"), "").unwrap();
        let mut browser = Browser::open(dir.path().to_owned()).unwrap();
        assert!(browser.entries[0].directory);
        browser.move_selection(true);
        assert_eq!(browser.selected, 1);
        let folder = browser.entries[0].path.clone();
        browser.chdir(folder.clone()).unwrap();
        assert!(browser.entries.is_empty());
        assert!(browser.chdir(folder.join("missing")).is_err());
        assert_eq!(browser.directory, folder);
        browser.parent().unwrap();
        assert_eq!(browser.entries.len(), 2);
    }
}
