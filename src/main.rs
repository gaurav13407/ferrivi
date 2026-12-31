//! rustvim - A Neovim-inspired modal editor in Rust.

mod completion;
mod core;
mod lsp;
mod navigation;
mod plugins;
mod tui;

use crate::core::{
    motion::Motion,
    operator::*,
    position::Position,
    register::{RegisterManager, RegisterType},
    undo::{UndoAction, UndoManager},
    window::{FocusDirection, WindowManager},
    Buffer, Cursor,
};
use crate::tui::input::{MotionKind, OperatorKind};
use crate::tui::renderer::Mode;
use crate::tui::{InputHandler, KeyAction, Renderer};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent};
use std::rc::Rc;

/// Editor mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Normal,
    Insert,
    Command,
    Visual,
    VisualLine,
    VisualBlock,
}

impl EditorMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            EditorMode::Normal => "NORMAL",
            EditorMode::Insert => "INSERT",
            EditorMode::Command => "COMMAND",
            EditorMode::Visual => "VISUAL",
            EditorMode::VisualLine => "V-LINE",
            EditorMode::VisualBlock => "V-BLOCK",
        }
    }
}

/// Main editor state.
struct Editor {
    windows: WindowManager,
    mode: EditorMode,
    renderer: Renderer,
    input_handler: InputHandler,
    quit: bool,
    command_buffer: String,
    message: Option<String>,
    keymap_help: Option<(Vec<String>, usize)>,
    // Operator state
    pending_operator: Option<OperatorKind>,
    pending_count: Option<usize>,
    operator_count: Option<usize>,
    pending_find: Option<core::find::FindKind>,
    pending_replace: Option<usize>,
    last_find: Option<(core::find::FindKind, char)>,
    // Text object state (for iw, aw, i", a" etc.)
    pending_text_object: Option<TextObjectKind>,
    // Visual mode state
    visual_anchor: Option<Cursor>, // Anchor position for visual selection
    // Register system
    registers: RegisterManager,
    selected_register: Option<RegisterType>,
    awaiting_register: bool,
    // Undo/Redo system
    undo: UndoManager,
    // Search state
    search_query: Option<String>,
    search_forward: bool,
    search_matches: Vec<(Position, Position)>,
    search_match_idx: Option<usize>,
    search_revision: Option<u64>,
    search_whole_word: bool,
    marks: std::collections::HashMap<char, Position>,
    pending_mark: Option<KeyAction>,
    last_mark_jump: Option<Position>,
    // Window command state (for Ctrl-w)
    window_command_pending: bool,
    lsp: Option<lsp::Client>,
    diagnostics: Vec<lsp_types::Diagnostic>,
    completion: completion::Popup,
    lsp_ready: bool,
    pending_navigation: Option<(u64, lsp::QueryKind, u64, usize)>,
    rename_plan: Option<Vec<navigation::FileEdit>>,
    finder: Option<navigation::Finder>,
    browser: Option<navigation::Browser>,
    pending_plugin: Option<plugins::Pending>,
    plugin_runs: Vec<PluginRun>,
    jumps: Vec<(std::path::PathBuf, Position)>,
}

struct PluginRun {
    snapshot: Rc<Buffer>,
    offset: usize,
    receiver: std::sync::mpsc::Receiver<Result<Vec<plugins::Effect>, String>>,
}

/// Text object kind for two-key sequences (iw, aw, i", a").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextObjectKind {
    Inner,
    Around,
}

impl Editor {
    /// Get the active window's buffer.
    fn active_buffer(&self) -> &Buffer {
        self.windows.active_window().unwrap().buffer.as_ref()
    }

    /// Get a mutable reference to the active window's buffer.
    fn active_buffer_mut(&mut self) -> &mut Buffer {
        let window = self.windows.active_window_mut().unwrap();
        Rc::make_mut(&mut window.buffer)
    }

    /// Get the active window's cursor.
    fn active_cursor(&self) -> &Cursor {
        &self.windows.active_window().unwrap().cursor
    }

    fn set_cursor(&mut self, position: Position) {
        let buffer = self.active_buffer_mut();
        buffer.set_cursor(position);
        let cursor = buffer.cursor();
        self.windows.active_window_mut().unwrap().cursor = cursor;
    }

    fn sync_views(&mut self, previous: Rc<Buffer>) {
        let current = self.windows.active_window().unwrap().buffer.clone();
        if !Rc::ptr_eq(&previous, &current) {
            for window in self.windows.windows_mut() {
                if Rc::ptr_eq(&window.buffer, &previous) {
                    window.buffer = current.clone();
                    window.cursor.sync_offset(window.buffer.rope());
                }
            }
        }
    }

    /// Create a new editor, optionally opening a file.
    fn new(file_path: Option<String>) -> Result<Self> {
        let buffer = if let Some(path) = file_path {
            Buffer::open(&path)?
        } else {
            Buffer::new()
        };

        let renderer = Renderer::new()?;
        let mut input_handler = InputHandler::new();
        let config_error = match tui::config::Keymaps::load(std::path::Path::new("keymaps.toml")) {
            Ok(maps) => {
                input_handler.replace_keymaps(maps);
                None
            }
            Err(error) => Some(format!("Keymap error: {error}")),
        };

        // Get terminal size for window layout
        let (width, height) = crossterm::terminal::size()?;
        let buffer_rc = Rc::new(buffer);
        let windows = WindowManager::new(buffer_rc, height as usize, width as usize);

        Ok(Self {
            windows,
            mode: EditorMode::Normal,
            renderer,
            input_handler,
            quit: false,
            command_buffer: String::new(),
            message: config_error,
            keymap_help: None,
            pending_operator: None,
            pending_count: None,
            operator_count: None,
            pending_find: None,
            pending_replace: None,
            last_find: None,
            pending_text_object: None,
            visual_anchor: None,
            registers: RegisterManager::new(),
            selected_register: None,
            awaiting_register: false,
            undo: UndoManager::new(1000),
            search_query: None,
            search_forward: true,
            search_matches: Vec::new(),
            search_match_idx: None,
            search_revision: None,
            search_whole_word: false,
            marks: std::collections::HashMap::new(),
            pending_mark: None,
            last_mark_jump: None,
            window_command_pending: false,
            lsp: None,
            diagnostics: Vec::new(),
            completion: completion::Popup::default(),
            lsp_ready: false,
            pending_navigation: None,
            rename_plan: None,
            finder: None,
            browser: None,
            pending_plugin: None,
            plugin_runs: Vec::new(),
            jumps: Vec::new(),
        })
    }

    /// Run the main editor loop.
    fn run(&mut self) -> Result<()> {
        while !self.quit {
            self.poll_lsp();
            self.poll_plugins();
            self.poll_completion();
            if self.browser.is_some() {
                self.handle_browser()?;
                continue;
            }
            if self.finder.is_some() {
                self.handle_finder()?;
                continue;
            }
            if let Some((lines, offset)) = &mut self.keymap_help {
                let (_, height) = crossterm::terminal::size()?;
                self.renderer
                    .render_keymap_help(lines, *offset, height as usize)?;
                if let Event::Key(key) = event::read()? {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => self.keymap_help = None,
                        KeyCode::Down | KeyCode::Char('j') => {
                            *offset = (*offset + 1).min(lines.len().saturating_sub(1))
                        }
                        KeyCode::Up | KeyCode::Char('k') => *offset = offset.saturating_sub(1),
                        _ => {}
                    }
                }
                continue;
            }
            let (width, height) = crossterm::terminal::size()?;
            self.windows.resize(height as usize, width as usize);
            // Render
            let command_display = if self.mode == EditorMode::Command {
                Some(self.command_buffer.as_str())
            } else {
                self.message.as_deref()
            };

            let mode = match self.mode {
                EditorMode::Normal => Mode::Normal,
                EditorMode::Insert => Mode::Insert,
                EditorMode::Command => Mode::Command,
                EditorMode::Visual => Mode::Visual,
                EditorMode::VisualLine => Mode::VisualLine,
                EditorMode::VisualBlock => Mode::VisualBlock,
            };

            let completion_labels = self.completion.shown.then(|| {
                self.completion
                    .items
                    .iter()
                    .map(|c| c.label.clone())
                    .collect::<Vec<_>>()
            });
            self.renderer.render_windows(
                &self.windows,
                mode,
                command_display,
                self.visual_anchor.as_ref(),
                (width as usize, height as usize),
                completion_labels
                    .as_deref()
                    .map(|labels| (labels, self.completion.selected)),
            )?;

            // Handle input based on mode
            match self.mode {
                EditorMode::Normal => self.handle_normal_mode()?,
                EditorMode::Insert => self.handle_insert_mode()?,
                EditorMode::Command => self.handle_command_mode()?,
                EditorMode::Visual | EditorMode::VisualLine | EditorMode::VisualBlock => {
                    self.handle_visual_mode()?
                }
            }
        }

        Ok(())
    }

    /// Handle input in normal mode.
    fn handle_normal_mode(&mut self) -> Result<()> {
        // Poll for key events with a small timeout
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                self.message = None;
                let previous = self.windows.active_window().unwrap().buffer.clone();
                self.process_normal_key(key);
                self.sync_views(previous);
            }
        }
        Ok(())
    }

    fn register_key(&mut self, key: KeyEvent) -> bool {
        if self.awaiting_register {
            self.awaiting_register = false;
            self.selected_register = match key.code {
                KeyCode::Char(name) => RegisterManager::parse(name),
                _ => None,
            };
            if self.selected_register.is_none() {
                self.message = Some("Invalid register".into());
            }
            return true;
        }
        if key.code == KeyCode::Char('"') {
            self.awaiting_register = true;
            self.input_handler.clear_prefix();
            return true;
        }
        false
    }

    fn write_register(&mut self, text: String, linewise: bool, op: OperatorKind) {
        self.registers.write_operation(
            self.selected_register.take(),
            text,
            linewise,
            matches!(op, OperatorKind::Yank),
        );
    }

    fn process_normal_key(&mut self, key: KeyEvent) {
        if self.window_command_pending {
            self.handle_window_command(key);
            return;
        }
        if key.code == KeyCode::Esc {
            self.pending_mark = None;
            self.pending_count = None;
            self.pending_operator = None;
            self.pending_text_object = None;
            self.pending_find = None;
            self.pending_replace = None;
            self.selected_register = None;
            self.awaiting_register = false;
            self.operator_count = None;
            self.input_handler.clear_prefix();
            return;
        }
        if let Some(action) = self.pending_mark.take() {
            if let KeyCode::Char(name) = key.code {
                match action {
                    KeyAction::SetMark if name.is_ascii_lowercase() => {
                        self.marks.insert(name, self.active_cursor().position);
                    }
                    KeyAction::JumpMark(linewise) => {
                        let target = if name == '\'' || name == '`' {
                            self.last_mark_jump
                        } else {
                            self.marks.get(&name).copied()
                        };
                        if let Some(mut target) = target {
                            self.last_mark_jump = Some(self.active_cursor().position);
                            if linewise {
                                target.col = 0;
                            }
                            self.set_cursor(target);
                        } else {
                            self.message = Some("Mark not set".into());
                        }
                    }
                    _ => self.message = Some("Use a lowercase mark name".into()),
                }
            }
            return;
        }
        if self.pending_operator.is_none()
            && self.pending_find.is_none()
            && self.pending_replace.is_none()
            && self.register_key(key)
        {
            return;
        }
        if let Some(count) = self.pending_replace.take() {
            if let KeyCode::Char(c) = key.code {
                let cursor = *self.active_cursor();
                let edit =
                    crate::core::edit::characters(self.active_buffer_mut(), cursor, count, Some(c));
                self.record_edit(edit);
            }
            return;
        }
        if let Some(kind) = self.pending_find.take() {
            if let KeyCode::Char(target) = key.code {
                self.last_find = Some((kind, target));
                self.apply_find(kind, target, false);
            } else {
                self.pending_operator = None;
                self.pending_count = None;
                self.operator_count = None;
            }
            return;
        }
        if self.consume_count_key(key) {
            return;
        }
        if let Some(kind) = self.pending_text_object.take() {
            use crate::core::text_object::{Object, TextObject};
            let around = kind == TextObjectKind::Around;
            let object = match key.code {
                KeyCode::Char('w') => Some(Object::Word { around }),
                KeyCode::Char(q @ ('"' | '\'' | '`')) => Some(Object::Quote { quote: q, around }),
                KeyCode::Char('(' | ')' | 'b') => Some(Object::Pair {
                    open: '(',
                    close: ')',
                    around,
                }),
                KeyCode::Char('[' | ']') => Some(Object::Pair {
                    open: '[',
                    close: ']',
                    around,
                }),
                KeyCode::Char('{' | '}' | 'B') => Some(Object::Pair {
                    open: '{',
                    close: '}',
                    around,
                }),
                _ => None,
            };
            if let (Some(object), Some(op)) = (object, self.pending_operator.take()) {
                let count = self.take_operator_count();
                self.apply_operator(op, Box::new(TextObject { object, count }));
            } else {
                self.operator_count = None;
                self.pending_count = None;
            }
            return;
        }
        if self.pending_operator.is_some() {
            match key.code {
                KeyCode::Char('i') => {
                    self.input_handler.clear_prefix();
                    self.pending_text_object = Some(TextObjectKind::Inner);
                    return;
                }
                KeyCode::Char('a') => {
                    self.input_handler.clear_prefix();
                    self.pending_text_object = Some(TextObjectKind::Around);
                    return;
                }
                _ => {}
            }
        }
        let cursor = *self.active_cursor();
        let buffer = self.windows.active_window().unwrap().buffer.clone();
        let action = self.input_handler.process_key(key, &buffer, &cursor);
        if self.pending_operator.is_some()
            && !matches!(
                action,
                KeyAction::Move(_)
                    | KeyAction::OperatorLine(_)
                    | KeyAction::Find(_)
                    | KeyAction::RepeatFind(_)
                    | KeyAction::None
            )
        {
            self.pending_operator = None;
            self.pending_count = None;
            self.operator_count = None;
            self.input_handler.clear_prefix();
            return;
        }
        if action == KeyAction::None && !self.input_handler.has_prefix() {
            self.pending_operator = None;
            self.pending_count = None;
            self.operator_count = None;
        }
        if !matches!(
            action,
            KeyAction::Operator(_)
                | KeyAction::OperatorLine(_)
                | KeyAction::PasteAfter
                | KeyAction::PasteBefore
                | KeyAction::DeleteChars
                | KeyAction::None
        ) && self.pending_operator.is_none()
        {
            self.selected_register = None;
        }
        self.execute_action(action);
    }

    fn consume_count_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers == crossterm::event::KeyModifiers::NONE {
            if let KeyCode::Char(c) = key.code {
                if c.is_ascii_digit() && (c != '0' || self.pending_count.is_some()) {
                    let digit = c as usize - '0' as usize;
                    self.pending_count = Some(
                        self.pending_count
                            .unwrap_or(0)
                            .saturating_mul(10)
                            .saturating_add(digit)
                            .min(9999),
                    );
                    return true;
                }
            }
        }
        false
    }

    fn apply_operator(&mut self, op: OperatorKind, motion: Box<dyn Motion>) {
        let cursor = *self.active_cursor();
        let buffer = self.active_buffer();
        if motion.linewise() {
            let target = motion.apply(buffer, &cursor).position.row;
            if target == cursor.position.row && motion.needs_line_movement() {
                return;
            }
            let start = cursor.position.row.min(target);
            let count = cursor.position.row.abs_diff(target) + 1;
            let cursor = Cursor::from_position(buffer.rope(), Position::new(start, 0));
            self.apply_line_operator(op, cursor, count);
            return;
        }
        let (from, to) = motion.operator_range(buffer, &cursor);
        let deleted_text = buffer.rope().slice(from..to).to_string();
        if matches!(op, OperatorKind::Change) {
            self.undo.start_group();
        }
        if !matches!(op, OperatorKind::Yank) && from != to {
            self.undo.record(UndoAction::Replace {
                offset: from,
                removed: deleted_text,
                inserted: String::new(),
            });
        }
        let buffer = self.active_buffer_mut();
        let result = match op {
            OperatorKind::Delete => Delete.apply(buffer, &cursor, motion.as_ref()),
            OperatorKind::Change => Change.apply(buffer, &cursor, motion.as_ref()),
            OperatorKind::Yank => Yank.apply(buffer, &cursor, motion.as_ref()),
        };
        self.set_cursor(result.cursor.position);
        self.write_register(result.text, result.linewise, op);
        if matches!(op, OperatorKind::Change) {
            self.mode = EditorMode::Insert;
        }
    }

    fn apply_line_operator(&mut self, op: OperatorKind, cursor: Cursor, count: usize) {
        let line_op = match op {
            OperatorKind::Delete => LineOp::Delete,
            OperatorKind::Change => LineOp::Change,
            OperatorKind::Yank => LineOp::Yank,
        };
        let Some(result) = operate_lines(self.active_buffer_mut(), cursor, count, line_op) else {
            return;
        };
        if matches!(op, OperatorKind::Change) {
            self.undo.start_group();
        }
        if let Some((offset, removed, inserted)) = result.edit {
            self.undo.record(UndoAction::Replace {
                offset,
                removed,
                inserted,
            });
        }
        self.set_cursor(result.cursor.position);
        self.write_register(result.register, true, op);
        if matches!(op, OperatorKind::Change) {
            self.mode = EditorMode::Insert;
        }
    }

    fn execute_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Move(kind) => {
                let op = self.pending_operator.take();
                let count = if op.is_some() {
                    let explicit = self.operator_count.is_some() || self.pending_count.is_some();
                    let count = self.take_operator_count();
                    explicit.then_some(count)
                } else {
                    self.pending_count.take()
                };
                let motion = if matches!(op, Some(OperatorKind::Change))
                    && kind == MotionKind::WordForward
                    && self
                        .active_buffer()
                        .rope()
                        .get_char(self.active_cursor().offset)
                        .is_some_and(|c| !c.is_whitespace())
                {
                    Box::new(crate::core::motion::ChangeWord(count.unwrap_or(1))) as Box<dyn Motion>
                } else {
                    self.motion_with_count(kind, count)
                };
                if let Some(op) = op {
                    self.apply_operator(op, motion);
                } else {
                    let cursor = motion.apply(self.active_buffer(), self.active_cursor());
                    self.set_cursor(cursor.position);
                }
            }
            KeyAction::Operator(op) => {
                self.pending_operator = Some(op);
                self.operator_count = self.pending_count.take();
            }
            KeyAction::OperatorLine(op) => {
                self.pending_operator = None;
                let count = self.take_operator_count();
                let cursor = *self.active_cursor();
                self.apply_line_operator(op, cursor, count);
            }
            KeyAction::EnterInsert
            | KeyAction::Append
            | KeyAction::InsertFirstNonWhitespace
            | KeyAction::AppendEnd
            | KeyAction::OpenBelow
            | KeyAction::OpenAbove => {
                use crate::core::insert::{prepare_insert, InsertPlacement};
                let placement = match action {
                    KeyAction::Append => InsertPlacement::AfterCursor,
                    KeyAction::InsertFirstNonWhitespace => InsertPlacement::FirstNonWhitespace,
                    KeyAction::AppendEnd => InsertPlacement::LineEnd,
                    KeyAction::OpenBelow => InsertPlacement::Below,
                    KeyAction::OpenAbove => InsertPlacement::Above,
                    _ => InsertPlacement::AtCursor,
                };
                self.input_handler.clear_prefix();
                self.undo.start_group();
                let cursor = *self.active_cursor();
                let (cursor, edit) = prepare_insert(self.active_buffer_mut(), cursor, placement);
                if let Some(position) = edit {
                    self.undo.record(UndoAction::Insert {
                        position,
                        text: "\n".into(),
                    });
                }
                self.set_cursor(cursor.position);
                self.mode = EditorMode::Insert;
            }
            KeyAction::EnterCommand => {
                self.input_handler.clear_prefix();
                self.mode = EditorMode::Command;
                self.command_buffer.clear();
            }
            KeyAction::EnterVisual | KeyAction::EnterVisualLine | KeyAction::EnterVisualBlock => {
                self.mode = match action {
                    KeyAction::EnterVisual => EditorMode::Visual,
                    KeyAction::EnterVisualLine => EditorMode::VisualLine,
                    _ => EditorMode::VisualBlock,
                };
                self.input_handler.clear_prefix();
                self.visual_anchor = Some(*self.active_cursor());
            }
            KeyAction::ExitVisual => {
                self.mode = EditorMode::Normal;
                self.visual_anchor = None;
            }
            KeyAction::Save | KeyAction::SaveQuit => match self.active_buffer_mut().save() {
                Ok(()) if matches!(action, KeyAction::SaveQuit) => self.quit = true,
                Ok(()) => (),
                Err(e) => eprintln!("Save failed: {e}"),
            },
            KeyAction::Quit => {
                if !self.active_buffer().is_modified() {
                    self.quit = true;
                }
            }
            KeyAction::ForceQuit => self.quit = true,
            KeyAction::PasteAfter | KeyAction::PasteBefore => {
                if let Some(reg) = self.registers.for_put(self.selected_register.take()) {
                    let text = reg.content().to_owned();
                    let linewise = reg.is_linewise();
                    let cursor = *self.active_cursor();
                    let after = matches!(action, KeyAction::PasteAfter);
                    let edit = crate::core::put::put(
                        self.active_buffer_mut(),
                        cursor,
                        &text,
                        linewise,
                        after,
                    );
                    self.undo.record(UndoAction::Insert {
                        position: edit.position,
                        text: edit.text,
                    });
                    self.set_cursor(edit.cursor);
                }
            }
            KeyAction::Undo | KeyAction::Redo => {
                let mut cursor = *self.active_cursor();
                let window = self.windows.active_window_mut().unwrap();
                let buffer = Rc::make_mut(&mut window.buffer);
                if matches!(action, KeyAction::Undo) {
                    self.undo.undo(buffer, &mut cursor);
                } else {
                    self.undo.redo(buffer, &mut cursor);
                }
                buffer.refresh_modified();
                self.set_cursor(cursor.position);
            }
            KeyAction::DeleteChars => {
                let count = self.pending_count.take().unwrap_or(1);
                let cursor = *self.active_cursor();
                let edit =
                    crate::core::edit::characters(self.active_buffer_mut(), cursor, count, None);
                if let Some(edit) = &edit {
                    self.write_register(edit.removed.clone(), false, OperatorKind::Delete);
                } else {
                    self.selected_register = None;
                }
                self.record_edit(edit);
            }
            KeyAction::ReplaceChar => {
                self.pending_replace = Some(self.pending_count.take().unwrap_or(1))
            }
            KeyAction::JoinLines => {
                let count = self.pending_count.take().unwrap_or(2);
                let cursor = *self.active_cursor();
                let edit = crate::core::edit::join(self.active_buffer_mut(), cursor, count);
                self.record_edit(edit);
            }
            KeyAction::Find(kind) => {
                self.input_handler.clear_prefix();
                self.pending_find = Some(kind);
            }
            KeyAction::RepeatFind(forward) => {
                if let Some((kind, target)) = self.last_find {
                    self.apply_find(if forward { kind } else { kind.reversed() }, target, true);
                } else {
                    self.pending_operator = None;
                    self.pending_count = None;
                    self.operator_count = None;
                }
            }
            KeyAction::WindowPrefix => self.window_command_pending = true,
            KeyAction::SearchForward => self.start_search(true),
            KeyAction::SearchBackward => self.start_search(false),
            KeyAction::SearchNext => self.search_next(),
            KeyAction::SearchPrev => self.search_prev(),
            KeyAction::SearchClear => self.clear_search(),
            KeyAction::FileManager => self.open_browser(),
            KeyAction::SetMark | KeyAction::JumpMark(_) => self.pending_mark = Some(action),
            KeyAction::SearchWord(forward) => self.search_word(forward),
            KeyAction::Plugin(name) => self.run_plugin(&name),
            _ => {}
        }
    }

    fn record_edit(&mut self, edit: Option<crate::core::edit::Edit>) {
        if let Some(edit) = edit {
            self.undo.record(UndoAction::Replace {
                offset: edit.offset,
                removed: edit.removed,
                inserted: edit.inserted,
            });
            self.set_cursor(edit.cursor.position);
        }
    }

    fn apply_find(&mut self, kind: core::find::FindKind, target: char, repeat: bool) {
        use crate::core::find::FindMotion;
        let op = self.pending_operator.take();
        let count = if op.is_some() {
            self.take_operator_count()
        } else {
            self.pending_count.take().unwrap_or(1)
        };
        let motion = FindMotion {
            kind,
            target,
            count,
            repeat,
        };
        let cursor = *self.active_cursor();
        if let Some(op) = op {
            let (start, end) = motion.operator_range(self.active_buffer(), &cursor);
            if start != end {
                self.apply_operator(op, Box::new(motion));
            }
        } else {
            let target = motion.apply(self.active_buffer(), &cursor);
            self.set_cursor(target.position);
        }
    }

    fn take_operator_count(&mut self) -> usize {
        let count = self
            .operator_count
            .unwrap_or(1)
            .saturating_mul(self.pending_count.take().unwrap_or(1))
            .min(9999);
        self.operator_count = None;
        count
    }

    fn motion_with_count(&self, kind: MotionKind, count: Option<usize>) -> Box<dyn Motion> {
        use crate::core::motion::*;
        match (kind, count) {
            (MotionKind::PageDown, count) => Box::new(DownCount(count.unwrap_or_else(|| {
                self.windows
                    .active_window()
                    .map_or(10, |window| (window.height / 2).max(1))
            }))),
            (MotionKind::PageUp, count) => Box::new(UpCount(count.unwrap_or_else(|| {
                self.windows
                    .active_window()
                    .map_or(10, |window| (window.height / 2).max(1))
            }))),
            (MotionKind::FirstLine | MotionKind::LastLine, Some(n)) => Box::new(GotoLine(n)),
            (MotionKind::Up, Some(n)) => Box::new(UpCount(n)),
            (MotionKind::Down, Some(n)) => Box::new(DownCount(n)),
            (_, Some(n)) if n > 1 => Box::new(RepeatedMotion {
                motion: kind.motion(),
                count: n,
            }),
            _ => kind.motion(),
        }
    }

    fn handle_insert_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                self.message = None;
                let previous = self.windows.active_window().unwrap().buffer.clone();
                if (key.code == KeyCode::Null || key.code == KeyCode::Char(' '))
                    && (key
                        .modifiers
                        .contains(crossterm::event::KeyModifiers::CONTROL)
                        || key.code == KeyCode::Null)
                {
                    self.request_completion();
                    self.sync_views(previous);
                    return Ok(());
                }
                if self.completion.shown {
                    match key.code {
                        KeyCode::Down => self.completion.move_selection(true),
                        KeyCode::Up => self.completion.move_selection(false),
                        KeyCode::Tab | KeyCode::Enter => self.accept_completion(),
                        KeyCode::Esc => {
                            self.completion.clear();
                            let action = self.input_handler.process_insert_key(key);
                            self.execute_insert_action(action);
                        }
                        _ => {
                            let action = self.input_handler.process_insert_key(key);
                            self.execute_insert_action(action);
                        }
                    }
                    self.sync_views(previous);
                    return Ok(());
                }
                let action = self.input_handler.process_insert_key(key);
                self.execute_insert_action(action);
                self.sync_views(previous);
            }
        }
        Ok(())
    }

    fn completion_signature(&self) -> (u64, usize) {
        (self.active_buffer().revision(), self.active_cursor().offset)
    }

    fn poll_completion(&mut self) {
        if self.mode != EditorMode::Insert {
            self.completion.clear();
            return;
        }
        let signature = self.completion_signature();
        if self.completion.signature != Some(signature) {
            self.completion.clear();
            self.completion.signature = Some(signature);
            self.completion.changed = Some(std::time::Instant::now());
        }
        if self
            .completion
            .changed
            .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(120))
        {
            self.completion.changed = None;
            let (_, prefix) = completion::prefix(self.active_buffer(), signature.1);
            let trigger = signature
                .1
                .checked_sub(1)
                .and_then(|i| self.active_buffer().rope().get_char(i))
                .is_some_and(|c| matches!(c, '.' | ':'));
            if prefix.chars().count() >= 2 || trigger {
                self.request_completion();
            }
        }
    }

    fn request_completion(&mut self) {
        let signature = self.completion_signature();
        let cursor = *self.active_cursor();
        let buffer = self.active_buffer();
        let line = buffer.rope().line(cursor.position.row);
        let units = line
            .chars()
            .take(cursor.position.col)
            .map(char::len_utf16)
            .sum::<usize>();
        let position = lsp_types::Position::new(cursor.position.row as u32, units as u32);
        let items = completion::candidates(buffer, cursor.offset, Vec::new());
        self.completion.signature = Some(signature);
        self.completion.changed = None;
        self.completion.selected = 0;
        self.completion.shown = !items.is_empty();
        self.completion.items = items;
        self.completion.request = if self.lsp_ready {
            self.lsp.as_mut().map(|client| client.complete(position))
        } else {
            None
        };
    }

    fn accept_completion(&mut self) {
        if self.completion.signature != Some(self.completion_signature()) {
            self.completion.clear();
            return;
        }
        let Some(candidate) = self.completion.items.get(self.completion.selected).cloned() else {
            return;
        };
        let Some(position) = completion::cursor_after(&candidate) else {
            return;
        };
        if !completion::valid_edits(&candidate.edits)
            || candidate
                .edits
                .iter()
                .any(|e| e.range.end > self.active_buffer().rope().len_chars())
        {
            return;
        }
        let mut edits = candidate.edits;
        edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
        for edit in edits {
            let removed = self
                .active_buffer()
                .rope()
                .slice(edit.range.clone())
                .to_string();
            if self
                .active_buffer_mut()
                .replace_chars(edit.range.start, edit.range.end, &edit.text)
                .is_ok()
            {
                self.undo.record(UndoAction::Replace {
                    offset: edit.range.start,
                    removed,
                    inserted: edit.text,
                });
            }
        }
        self.set_cursor(Cursor::from_offset(self.active_buffer().rope(), position).position);
        self.completion.clear();
        self.completion.signature = Some(self.completion_signature());
    }

    fn execute_insert_action(&mut self, action: KeyAction) {
        let cursor = *self.active_cursor();
        match action {
            KeyAction::InsertChar(_) | KeyAction::InsertNewline => {
                let text = match action {
                    KeyAction::InsertChar(c) => c.to_string(),
                    _ => "\n".to_string(),
                };
                self.undo.record(UndoAction::Insert {
                    position: cursor.position,
                    text: text.clone(),
                });
                let buffer = self.active_buffer_mut();
                buffer.set_cursor(cursor.position);
                buffer.insert(&text);
                let position = buffer.cursor().position;
                self.set_cursor(position);
            }
            KeyAction::Backspace | KeyAction::DeleteChar => {
                let offset = if matches!(action, KeyAction::Backspace) {
                    cursor.offset.checked_sub(1)
                } else {
                    (cursor.offset < self.active_buffer().rope().len_chars())
                        .then_some(cursor.offset)
                };
                if let Some(offset) = offset {
                    let rope = self.active_buffer().rope();
                    let start = Cursor::from_offset(rope, offset).position;
                    let end = Cursor::from_offset(rope, offset + 1).position;
                    let deleted_text = rope.char(offset).to_string();
                    self.undo.record(UndoAction::Delete {
                        start,
                        end,
                        deleted_text,
                    });
                    let _ = self.active_buffer_mut().delete(start, end);
                    self.set_cursor(start);
                }
            }
            KeyAction::Save => {
                self.message = Some(match self.active_buffer_mut().save() {
                    Ok(()) => "Saved".into(),
                    Err(error) => format!("Save failed: {error}"),
                });
            }
            KeyAction::ExitInsert => {
                self.undo.end_group();
                self.mode = EditorMode::Normal;
                let position = Cursor::from_offset(
                    self.active_buffer().rope(),
                    cursor.offset.saturating_sub(1),
                )
                .position;
                self.set_cursor(position);
            }
            _ => {}
        }
    }

    fn handle_command_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                match self.input_handler.process_command_line_key(key) {
                    KeyAction::CommandInput(text) => self.command_buffer.push_str(&text),
                    KeyAction::CommandBackspace => {
                        self.command_buffer.pop();
                    }
                    KeyAction::CommandAccept => {
                        let previous = self.windows.active_window().unwrap().buffer.clone();
                        if self.command_buffer.starts_with('/')
                            || self.command_buffer.starts_with('?')
                        {
                            self.search_query = Some(self.command_buffer[1..].to_string());
                            self.perform_search();
                        } else {
                            self.execute_command(&self.command_buffer.clone());
                        }
                        self.command_buffer.clear();
                        self.mode = EditorMode::Normal;
                        self.sync_views(previous);
                    }
                    KeyAction::CommandCancel => {
                        self.command_buffer.clear();
                        self.mode = EditorMode::Normal;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn handle_visual_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                let previous = self.windows.active_window().unwrap().buffer.clone();
                if self.register_key(key) {
                    self.sync_views(previous);
                    return Ok(());
                }
                if key.code == KeyCode::Esc {
                    self.selected_register = None;
                    self.awaiting_register = false;
                    self.pending_count = None;
                    self.pending_find = None;
                    self.input_handler.clear_prefix();
                } else if let Some(kind) = self.pending_find.take() {
                    if let KeyCode::Char(target) = key.code {
                        self.last_find = Some((kind, target));
                        self.apply_find(kind, target, false);
                    }
                    self.sync_views(previous);
                    return Ok(());
                } else if self.consume_count_key(key) {
                    self.sync_views(previous);
                    return Ok(());
                }
                let action = self.input_handler.process_visual_key(key);
                self.execute_visual_action(action);
                self.sync_views(previous);
            }
        }
        Ok(())
    }

    fn execute_visual_action(&mut self, action: KeyAction) {
        let cursor = *self.active_cursor();
        match action {
            KeyAction::Move(kind) => {
                let count = self.pending_count.take();
                let position = self
                    .motion_with_count(kind, count)
                    .apply(self.active_buffer(), &cursor)
                    .position;
                self.set_cursor(position);
            }
            KeyAction::Find(kind) => {
                self.pending_find = Some(kind);
                self.input_handler.clear_prefix();
            }
            KeyAction::RepeatFind(forward) => {
                if let Some((kind, target)) = self.last_find {
                    self.apply_find(if forward { kind } else { kind.reversed() }, target, true);
                }
            }
            KeyAction::ExitVisual => {
                self.mode = EditorMode::Normal;
                self.visual_anchor = None;
            }
            KeyAction::Operator(op) | KeyAction::OperatorLine(op) => {
                if let Some(anchor) = self.visual_anchor.take() {
                    let linewise = self.mode == EditorMode::VisualLine
                        || matches!(action, KeyAction::OperatorLine(_));
                    let (mut start, mut end) = if anchor.position > cursor.position {
                        (cursor.position, anchor.position)
                    } else {
                        (anchor.position, cursor.position)
                    };
                    if linewise {
                        let count = end.row - start.row + 1;
                        start.col = 0;
                        let cursor = Cursor::from_position(self.active_buffer().rope(), start);
                        self.mode = EditorMode::Normal;
                        self.apply_line_operator(op, cursor, count);
                        return;
                    }
                    let rope = self.active_buffer().rope();
                    end = Cursor::from_offset(
                        rope,
                        (Cursor::from_position(rope, end).offset + 1).min(rope.len_chars()),
                    )
                    .position;
                    let from = Cursor::from_position(rope, start).offset;
                    let to = Cursor::from_position(rope, end).offset;
                    let text = rope.slice(from..to).to_string();
                    if matches!(op, OperatorKind::Change) {
                        self.undo.start_group();
                    }
                    if !matches!(op, OperatorKind::Yank) && from != to {
                        self.undo.record(UndoAction::Replace {
                            offset: from,
                            removed: text.clone(),
                            inserted: String::new(),
                        });
                        let _ = self.active_buffer_mut().delete(start, end);
                    }
                    self.write_register(text, linewise, op);
                    self.set_cursor(start);
                    self.mode = if matches!(op, OperatorKind::Change) {
                        EditorMode::Insert
                    } else {
                        EditorMode::Normal
                    };
                }
            }
            _ => {}
        }
    }

    fn execute_command(&mut self, cmd: &str) {
        if cmd.trim() == "Plugins" || cmd.trim().starts_with("Plugins ") {
            self.plugin_command(cmd.trim().strip_prefix("Plugins").unwrap_or("").trim());
            return;
        }
        if let Some(arguments) = cmd.trim().strip_prefix("lspstart ") {
            self.start_lsp(arguments);
            return;
        }
        if let Some(name) = cmd.trim().strip_prefix("rename ") {
            if name.trim().is_empty() {
                self.message = Some("Usage: :rename new_name".into());
            } else {
                self.query_navigation(lsp::QueryKind::Rename, Some(name.trim().to_owned()));
            }
            return;
        }
        match cmd.trim() {
            "explore" => self.open_browser(),
            "definition" => self.query_navigation(lsp::QueryKind::Definition, None),
            "hover" => self.query_navigation(lsp::QueryKind::Hover, None),
            "rename" => self.message = Some("Usage: :rename new_name".into()),
            "files" => match std::env::current_dir() {
                Ok(root) => self.finder = Some(navigation::Finder::start(root)),
                Err(error) => self.message = Some(format!("File finder: {error}")),
            },
            "back" => {
                if let Some((path, position)) = self.jumps.last().cloned() {
                    match self.open_location(
                        &path,
                        lsp_types::Position::new(position.row as u32, position.col as u32),
                        false,
                    ) {
                        Ok(()) => {
                            self.jumps.pop();
                        }
                        Err(error) => self.message = Some(format!("Back: {error:#}")),
                    }
                }
            }
            "applyrename" => self.apply_rename(),
            "cancelrename" => {
                self.rename_plan = None;
                self.message = Some("Rename cancelled".into());
            }
            "lspstart" => self.message = Some("Usage: :lspstart executable [arguments]".into()),
            "lspstop" => {
                self.lsp = None;
                self.lsp_ready = false;
                self.completion.clear();
                self.diagnostics.clear();
                self.message = Some("Language server stopped".into());
            }
            "diagnostics" => {
                let lines = self
                    .diagnostics
                    .iter()
                    .map(|d| {
                        format!(
                            "{}:{} {:?} {}",
                            d.range.start.line + 1,
                            d.range.start.character + 1,
                            d.severity,
                            d.message.replace('\n', " ")
                        )
                    })
                    .collect::<Vec<_>>();
                self.keymap_help = Some((
                    if lines.is_empty() {
                        vec!["No diagnostics".into()]
                    } else {
                        lines
                    },
                    0,
                ));
            }
            "diagnosticnext" | "diagnosticprev" => {
                self.goto_diagnostic(cmd.trim() == "diagnosticnext");
            }
            "keymaps" => self.keymap_help = Some((self.input_handler.keymap_descriptions(), 0)),
            "reloadkeys" => {
                match tui::config::Keymaps::load(std::path::Path::new("keymaps.toml")) {
                    Ok(maps) => {
                        self.input_handler.replace_keymaps(maps);
                        self.message = Some("Keymaps reloaded".into());
                    }
                    Err(error) => self.message = Some(format!("Keymap error: {error}")),
                }
            }
            "w" | "write" => {
                if let Err(e) = self.active_buffer_mut().save() {
                    eprintln!("Save failed: {e}");
                }
            }
            "q" | "quit" => {
                if !self.active_buffer().is_modified() {
                    self.quit = true;
                }
            }
            "q!" | "quit!" => self.quit = true,
            "wq" | "x" => match self.active_buffer_mut().save() {
                Ok(()) => self.quit = true,
                Err(e) => eprintln!("Save failed: {e}"),
            },
            "sp" | "split" | "vsp" | "vsplit" => {
                let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
                if matches!(cmd.trim(), "sp" | "split") {
                    self.windows
                        .split_horizontal(height as usize, width as usize);
                } else {
                    self.windows.split_vertical(height as usize, width as usize);
                }
            }
            "close" => {
                self.windows.close_active();
            }
            _ => eprintln!("Unknown command: {cmd}"),
        }
    }

    fn plugin_manager() -> anyhow::Result<plugins::Manager> {
        Ok(plugins::Manager::new(
            plugins::data_dir()?,
            std::path::PathBuf::from("keymaps.toml"),
        ))
    }

    fn plugin_command(&mut self, args: &str) {
        let result = (|| -> anyhow::Result<()> {
            let words = lsp::command_words(args)?;
            let manager = Self::plugin_manager()?;
            match words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                [] | ["list"] => {
                    let lines = manager.list()?.into_iter().map(|m| format!("{}  {}", m.name, m.revision)).collect::<Vec<_>>();
                    self.keymap_help = Some((if lines.is_empty() { vec!["No plugins installed".into()] } else { lines }, 0));
                }
                [operation @ ("install" | "update"), source, revision] => {
                    let prepared = manager.prepare(std::path::Path::new(source), revision, *operation == "update")?;
                    self.keymap_help = Some((vec![
                        format!("{} {} at {}", operation, prepared.manifest.name, prepared.manifest.revision),
                        format!("Source {}", prepared.source.display()),
                        "Close with q, then :Plugins approve or :Plugins cancel".into(),
                        "Lua code runs with your user permissions when invoked.".into(),
                    ], 0));
                    self.pending_plugin = Some(plugins::Pending::Install(prepared));
                }
                ["remove", name] => {
                    anyhow::ensure!(manager.list()?.iter().any(|m| m.name == *name), "Plugin is not installed");
                    self.pending_plugin = Some(plugins::Pending::Remove((*name).to_owned()));
                    self.message = Some(format!("Remove {name}? Run :Plugins approve or :Plugins cancel"));
                }
                ["approve"] => {
                    let pending = self.pending_plugin.take().ok_or_else(|| anyhow::anyhow!("No pending plugin operation"))?;
                    manager.approve(pending)?;
                    let maps = tui::config::Keymaps::load(std::path::Path::new("keymaps.toml")).map_err(anyhow::Error::msg)?;
                    self.input_handler.replace_keymaps(maps);
                    self.message = Some("Plugin configuration updated".into());
                }
                ["cancel"] => {
                    self.pending_plugin = None;
                    self.message = Some("Plugin operation cancelled".into());
                }
                ["run", name] => self.run_plugin(name),
                _ => anyhow::bail!("Usage: :Plugins list | install/update path revision | remove/run name | approve | cancel"),
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.message = Some(format!("Plugins: {error:#}"));
        }
    }

    fn run_plugin(&mut self, name: &str) {
        match Self::plugin_manager().and_then(|manager| manager.entry(name)) {
            Ok(entry) => {
                let cursor = *self.active_cursor();
                let buffer = self.active_buffer();
                let receiver = plugins::run(
                    entry,
                    buffer.text(),
                    cursor.position.row,
                    cursor.position.col,
                );
                let snapshot = self.windows.active_window().unwrap().buffer.clone();
                self.plugin_runs.push(PluginRun {
                    snapshot,
                    offset: cursor.offset,
                    receiver,
                });
                self.message = Some(format!("Running plugin {name}"));
            }
            Err(error) => self.message = Some(format!("Plugin: {error:#}")),
        }
    }

    fn poll_plugins(&mut self) {
        let mut completed = Vec::new();
        self.plugin_runs.retain(
            |PluginRun {
                 snapshot,
                 offset,
                 receiver,
             }| match receiver.try_recv() {
                Ok(result) => {
                    completed.push((snapshot.clone(), *offset, result));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    completed.push((
                        snapshot.clone(),
                        *offset,
                        Err("Plugin worker stopped".into()),
                    ));
                    false
                }
            },
        );
        for (snapshot, offset, result) in completed {
            let effects = match result {
                Ok(effects) => effects,
                Err(error) => {
                    self.message = Some(format!("Plugin: {error}"));
                    continue;
                }
            };
            let previous = self.windows.active_window().unwrap().buffer.clone();
            let unchanged = self.mode == EditorMode::Normal
                && Rc::ptr_eq(&previous, &snapshot)
                && self.active_cursor().offset == offset;
            let mut insertion = offset;
            let mut grouped = false;
            for effect in effects {
                match effect {
                    plugins::Effect::Message(message) => self.message = Some(message),
                    plugins::Effect::Insert(text) if unchanged => {
                        if !grouped {
                            self.undo.start_group();
                            grouped = true;
                        }
                        if self
                            .active_buffer_mut()
                            .replace_chars(insertion, insertion, &text)
                            .is_ok()
                        {
                            self.undo.record(UndoAction::Replace {
                                offset: insertion,
                                removed: String::new(),
                                inserted: text.clone(),
                            });
                            insertion += text.chars().count();
                            let position =
                                Cursor::from_offset(self.active_buffer().rope(), insertion)
                                    .position;
                            self.set_cursor(position);
                        }
                    }
                    plugins::Effect::Insert(_) => {
                        self.message = Some(
                            "Plugin edit discarded because the buffer or cursor changed".into(),
                        )
                    }
                }
            }
            if grouped {
                self.undo.end_group();
            }
            self.sync_views(previous);
        }
    }

    fn query_navigation(&mut self, kind: lsp::QueryKind, name: Option<String>) {
        if !self.lsp_ready {
            self.message = Some("Start a language server first".into());
            return;
        }
        let cursor = *self.active_cursor();
        let line = self.active_buffer().rope().line(cursor.position.row);
        let character: usize = line
            .chars()
            .take(cursor.position.col)
            .map(char::len_utf16)
            .sum();
        let position = lsp_types::Position::new(cursor.position.row as u32, character as u32);
        let revision = self.active_buffer().revision();
        if let Some(client) = &mut self.lsp {
            let id = client.query(kind, position, name);
            self.pending_navigation = Some((id, kind, revision, cursor.offset));
            self.message = Some("Requesting language server result".into());
        }
    }

    fn open_browser(&mut self) {
        let directory = self
            .active_buffer()
            .file_path()
            .and_then(|path| path.parent())
            .filter(|path| !path.as_os_str().is_empty())
            .map(std::path::Path::to_owned)
            .or_else(|| std::env::current_dir().ok());
        match directory.map(navigation::Browser::open) {
            Some(Ok(browser)) => self.browser = Some(browser),
            Some(Err(error)) => self.message = Some(format!("File manager: {error:#}")),
            None => self.message = Some("Cannot determine current directory".into()),
        }
    }

    fn handle_browser(&mut self) -> Result<()> {
        let Some(mut browser) = self.browser.take() else {
            return Ok(());
        };
        let (_, height) = crossterm::terminal::size()?;
        let lines: Vec<_> = browser
            .entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                format!(
                    "{} {}{}",
                    if i == browser.selected { ">" } else { " " },
                    entry.path.file_name().unwrap_or_default().to_string_lossy(),
                    if entry.directory { "/" } else { "" }
                )
            })
            .collect();
        let offset = browser
            .selected
            .saturating_sub((height as usize).saturating_sub(3));
        self.renderer.render_list(
            &format!(
                "Files  Enter open  Backspace parent  q close | {}",
                browser.directory.display()
            ),
            &lines,
            offset,
            height as usize,
        )?;
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                let result = match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => return Ok(()),
                    KeyCode::Down | KeyCode::Char('j') => {
                        browser.move_selection(true);
                        Ok(())
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        browser.move_selection(false);
                        Ok(())
                    }
                    KeyCode::Backspace | KeyCode::Char('h') => browser.parent(),
                    KeyCode::Enter | KeyCode::Char('l') => {
                        if let Some(entry) = browser.entries.get(browser.selected).cloned() {
                            if entry.directory {
                                browser.chdir(entry.path)
                            } else {
                                match self.open_location(
                                    &entry.path,
                                    lsp_types::Position::new(0, 0),
                                    true,
                                ) {
                                    Ok(()) => return Ok(()),
                                    Err(error) => Err(error),
                                }
                            }
                        } else {
                            Ok(())
                        }
                    }
                    _ => Ok(()),
                };
                if let Err(error) = result {
                    self.message = Some(format!("File manager: {error:#}"));
                    return Ok(());
                }
            }
        }
        self.browser = Some(browser);
        Ok(())
    }

    fn navigation_result(
        &mut self,
        kind: lsp::QueryKind,
        result: serde_json::Value,
        version: i32,
    ) -> anyhow::Result<()> {
        match kind {
            lsp::QueryKind::Definition => {
                if let Some((path, position)) = navigation::definition(result)? {
                    self.open_location(&path, position, true)?;
                } else {
                    self.message = Some("No definition found".into());
                }
            }
            lsp::QueryKind::Hover => {
                let lines = navigation::hover_text(&result);
                self.keymap_help = Some((
                    if lines.is_empty() {
                        vec!["No hover information".into()]
                    } else {
                        lines
                    },
                    0,
                ));
            }
            lsp::QueryKind::Rename => {
                let root = std::env::current_dir()?;
                let plan =
                    navigation::rename_plan(result, self.active_buffer(), &root, Some(version))?;
                if plan.is_empty() {
                    self.message = Some("No rename edits returned".into());
                } else {
                    let mut lines = vec![
                        "Review rename. :applyrename writes other files; save this buffer separately.".into(),
                        "Close with q, then :applyrename or :cancelrename".into(),
                    ];
                    for file in &plan {
                        lines.push(format!(
                            "{}  ({} edits)",
                            file.path.display(),
                            file.edits.len()
                        ));
                        for edit in &file.edits {
                            let old: String = file
                                .original
                                .chars()
                                .skip(edit.range.start)
                                .take(edit.range.len())
                                .collect();
                            lines.push(format!(
                                "  {} → {}",
                                old.escape_default(),
                                edit.text.escape_default()
                            ));
                        }
                    }
                    self.rename_plan = Some(plan);
                    self.keymap_help = Some((lines, 0));
                }
            }
        }
        Ok(())
    }

    fn open_location(
        &mut self,
        path: &std::path::Path,
        position: lsp_types::Position,
        remember: bool,
    ) -> anyhow::Result<()> {
        let previous = self.windows.active_window().unwrap().buffer.clone();
        let same = self
            .active_buffer()
            .file_path()
            .is_some_and(|p| navigation::same_path(p, path));
        if !same && self.active_buffer().is_modified() {
            self.message = Some("Save the current buffer before opening another file".into());
            anyhow::bail!("Current buffer is modified");
        }
        if !same && !path.is_file() {
            anyhow::bail!("File not found: {}", path.display());
        }
        let next = if same {
            None
        } else {
            Some(Buffer::open(path)?)
        };
        if remember {
            if let Some(path) = self.active_buffer().file_path() {
                let cursor = self.active_cursor().position;
                let line = self.active_buffer().rope().line(cursor.row);
                let col = line.chars().take(cursor.col).map(char::len_utf16).sum();
                self.jumps
                    .push((path.to_owned(), Position::new(cursor.row, col)));
            }
        }
        if let Some(buffer) = next {
            self.windows.active_window_mut().unwrap().buffer = Rc::new(buffer);
            self.undo.clear();
            self.marks.clear();
            self.last_mark_jump = None;
            self.clear_search();
            self.lsp = None;
            self.lsp_ready = false;
            self.diagnostics.clear();
            self.completion.clear();
            self.rename_plan = None;
        }
        let target = lsp::position_to_editor(self.active_buffer().rope(), position);
        self.set_cursor(target);
        self.sync_views(previous);
        Ok(())
    }

    fn handle_finder(&mut self) -> Result<()> {
        let Some(mut finder) = self.finder.take() else {
            return Ok(());
        };
        finder.poll();
        let (_, height) = crossterm::terminal::size()?;
        let lines = finder
            .matches
            .iter()
            .enumerate()
            .map(|(index, path)| {
                format!(
                    "{} {}",
                    if index == finder.selected { ">" } else { " " },
                    path.display()
                )
            })
            .collect::<Vec<_>>();
        let offset = finder
            .selected
            .saturating_sub((height as usize).saturating_sub(3));
        self.renderer.render_list(
            &format!("Files > {}  Enter open  Esc close", finder.query),
            &lines,
            offset,
            height as usize,
        )?;
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Esc => return Ok(()),
                    KeyCode::Enter => {
                        if let Some(path) = finder.matches.get(finder.selected) {
                            if let Err(error) =
                                self.open_location(path, lsp_types::Position::new(0, 0), true)
                            {
                                self.message = Some(format!("Open: {error:#}"));
                            }
                        }
                        return Ok(());
                    }
                    KeyCode::Down => {
                        finder.selected =
                            (finder.selected + 1).min(finder.matches.len().saturating_sub(1))
                    }
                    KeyCode::Up => finder.selected = finder.selected.saturating_sub(1),
                    KeyCode::Backspace => {
                        finder.query.pop();
                        finder.filter();
                    }
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL) =>
                    {
                        finder.query.push(c);
                        finder.filter();
                    }
                    _ => {}
                }
            }
        }
        self.finder = Some(finder);
        Ok(())
    }

    fn apply_rename(&mut self) {
        let Some(plan) = self.rename_plan.take() else {
            self.message = Some("No rename to apply".into());
            return;
        };
        let result = (|| -> anyhow::Result<()> {
            for file in plan.iter().filter(|f| f.current) {
                anyhow::ensure!(
                    self.active_buffer().text() == file.original,
                    "Current buffer changed since rename preview"
                );
            }
            navigation::write_other_files(&plan)?;
            self.undo.start_group();
            for file in plan.iter().filter(|f| f.current) {
                for edit in &file.edits {
                    let removed = self
                        .active_buffer()
                        .rope()
                        .slice(edit.range.clone())
                        .to_string();
                    self.active_buffer_mut().replace_chars(
                        edit.range.start,
                        edit.range.end,
                        &edit.text,
                    )?;
                    self.undo.record(UndoAction::Replace {
                        offset: edit.range.start,
                        removed,
                        inserted: edit.text.clone(),
                    });
                }
            }
            self.undo.end_group();
            Ok(())
        })();
        self.message = Some(match result {
            Ok(()) => "Rename applied. Save the current buffer to persist its edits.".into(),
            Err(error) => format!("Rename failed: {error:#}"),
        });
    }

    fn start_lsp(&mut self, arguments: &str) {
        let words = match lsp::command_words(arguments) {
            Ok(words) if !words.is_empty() => words,
            _ => {
                self.message = Some("Usage: :lspstart executable [arguments]".into());
                return;
            }
        };
        let buffer = self.active_buffer();
        let Some(path) = buffer.file_path() else {
            self.message = Some("Save the buffer to a file before starting LSP".into());
            return;
        };
        let args = words[1..].iter().map(String::as_str).collect::<Vec<_>>();
        match lsp::Client::start(
            &words[0],
            &args,
            path,
            buffer.text(),
            buffer.revision(),
            buffer.save_generation(),
        ) {
            Ok(client) => {
                self.lsp = Some(client);
                self.lsp_ready = false;
                self.diagnostics.clear();
                self.message = Some("Starting language server".into());
            }
            Err(error) => self.message = Some(format!("LSP: {error:#}")),
        }
    }

    fn poll_lsp(&mut self) {
        let Some(mut client) = self.lsp.take() else {
            return;
        };
        let buffer = self.active_buffer();
        let events: Vec<_> = client.events().collect();
        let changed = client.sync(
            || buffer.text(),
            buffer.revision(),
            buffer.save_generation(),
        );
        if changed {
            self.diagnostics.clear();
        }
        let mut stopped = false;
        for event in events {
            match event {
                lsp::Event::Ready => {
                    self.lsp_ready = true;
                    self.completion.clear();
                    self.message = Some("Language server ready".into());
                }
                lsp::Event::Diagnostics {
                    version,
                    diagnostics,
                } => {
                    if version.is_none_or(|v| v == client.version()) {
                        self.diagnostics = diagnostics;
                    }
                }
                lsp::Event::Completion { id, items } => {
                    if self.mode == EditorMode::Insert
                        && self.completion.request == Some(id)
                        && self.completion.signature == Some(self.completion_signature())
                    {
                        self.completion.items = completion::candidates(
                            self.active_buffer(),
                            self.active_cursor().offset,
                            items,
                        );
                        self.completion.selected = 0;
                        self.completion.shown = !self.completion.items.is_empty();
                        self.completion.request = None;
                    }
                }
                lsp::Event::Query { id, kind, result } => {
                    if self.pending_navigation
                        == Some((
                            id,
                            kind,
                            self.active_buffer().revision(),
                            self.active_cursor().offset,
                        ))
                    {
                        self.pending_navigation = None;
                        match result {
                            Ok(value) => {
                                if let Err(error) =
                                    self.navigation_result(kind, value, client.version())
                                {
                                    self.message = Some(format!("Navigation: {error:#}"));
                                }
                            }
                            Err(error) => self.message = Some(format!("LSP: {error}")),
                        }
                        if !self.lsp_ready {
                            stopped = true;
                            break;
                        }
                    }
                }
                lsp::Event::Error(error) => self.message = Some(format!("LSP: {error}")),
                lsp::Event::Stopped => {
                    stopped = true;
                    self.lsp_ready = false;
                    self.completion.clear();
                    self.diagnostics.clear();
                }
            }
        }
        if !stopped {
            self.lsp = Some(client);
        }
    }

    fn goto_diagnostic(&mut self, forward: bool) {
        let cursor = self.active_cursor().position;
        let mut positions: Vec<_> = self
            .diagnostics
            .iter()
            .map(|d| lsp::position_to_editor(self.active_buffer().rope(), d.range.start))
            .collect();
        positions.sort_unstable();
        let target = if forward {
            positions
                .iter()
                .copied()
                .find(|p| *p > cursor)
                .or_else(|| positions.first().copied())
        } else {
            positions
                .iter()
                .rev()
                .copied()
                .find(|p| *p < cursor)
                .or_else(|| positions.last().copied())
        };
        if let Some(target) = target {
            self.set_cursor(target);
        }
    }

    fn start_search(&mut self, forward: bool) {
        self.search_whole_word = false;
        self.mode = EditorMode::Command;
        self.command_buffer = if forward { "/".into() } else { "?".into() };
        self.search_forward = forward;
    }

    fn search_word(&mut self, forward: bool) {
        let cursor = *self.active_cursor();
        let rope = self.active_buffer().rope();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        if rope.get_char(cursor.offset).is_none_or(|c| !is_word(c)) {
            return;
        }
        let mut start = cursor.offset;
        let mut end = cursor.offset;
        while start > 0 && is_word(rope.char(start - 1)) {
            start -= 1;
        }
        while end < rope.len_chars() && is_word(rope.char(end)) {
            end += 1;
        }
        self.search_query = Some(rope.slice(start..end).to_string());
        self.search_forward = forward;
        self.search_whole_word = true;
        self.perform_search();
    }

    fn search_results(&self, query: &str) -> Vec<(Position, Position)> {
        let buffer = self.active_buffer();
        let rope = buffer.rope();
        let matches = buffer.find_all(query, self.search_whole_word);
        if !self.search_whole_word {
            return matches;
        }
        let word = |c: char| c.is_alphanumeric() || c == '_';
        matches
            .into_iter()
            .filter(|(start, end)| {
                let a = Cursor::from_position(rope, *start).offset;
                let b = Cursor::from_position(rope, *end).offset;
                (a == 0 || !word(rope.char(a - 1))) && rope.get_char(b).is_none_or(|c| !word(c))
            })
            .collect()
    }

    fn perform_search(&mut self) {
        let Some(query) = self.search_query.as_deref() else {
            return;
        };
        self.search_matches = self.search_results(query);
        self.search_revision = Some(self.active_buffer().revision());
        let position = self.active_cursor().position;
        self.search_match_idx = if self.search_forward {
            self.search_matches
                .iter()
                .position(|(start, _)| *start > position)
                .or_else(|| (!self.search_matches.is_empty()).then_some(0))
        } else {
            self.search_matches
                .iter()
                .rposition(|(start, _)| *start < position)
                .or_else(|| self.search_matches.len().checked_sub(1))
        };
        if let Some(idx) = self.search_match_idx {
            self.set_cursor(self.search_matches[idx].0);
        }
    }

    fn search_next(&mut self) {
        self.step_search(true);
    }
    fn search_prev(&mut self) {
        self.step_search(false);
    }
    fn step_search(&mut self, forward: bool) {
        if self.search_revision != Some(self.active_buffer().revision()) {
            let Some(query) = self.search_query.as_deref() else {
                return;
            };
            self.search_matches = self.search_results(query);
            self.search_revision = Some(self.active_buffer().revision());
        }
        let len = self.search_matches.len();
        if len == 0 {
            self.search_match_idx = None;
            return;
        }
        let position = self.active_cursor().position;
        let next = if forward == self.search_forward {
            self.search_matches
                .iter()
                .position(|(start, _)| *start > position)
                .unwrap_or(0)
        } else {
            self.search_matches
                .iter()
                .rposition(|(start, _)| *start < position)
                .unwrap_or(len - 1)
        };
        self.search_match_idx = Some(next);
        self.set_cursor(self.search_matches[next].0);
    }

    fn clear_search(&mut self) {
        self.search_whole_word = false;
        self.search_query = None;
        self.search_revision = None;
        self.search_matches.clear();
        self.search_match_idx = None;
    }
    /// Handle window commands (Ctrl-w).
    fn handle_window_command(&mut self, key: KeyEvent) {
        self.window_command_pending = false;
        match self.input_handler.process_window_key(key) {
            KeyAction::WindowNext => self.windows.next_window(),
            KeyAction::WindowLeft => self.windows.move_focus(FocusDirection::Left),
            KeyAction::WindowRight => self.windows.move_focus(FocusDirection::Right),
            KeyAction::WindowUp => self.windows.move_focus(FocusDirection::Up),
            KeyAction::WindowDown => self.windows.move_focus(FocusDirection::Down),
            action @ (KeyAction::WindowSplit | KeyAction::WindowVsplit) => {
                if let Ok((width, height)) = crossterm::terminal::size() {
                    if matches!(action, KeyAction::WindowSplit) {
                        self.windows
                            .split_horizontal(height as usize, width as usize);
                    } else {
                        self.windows.split_vertical(height as usize, width as usize);
                    }
                }
            }
            KeyAction::WindowClose => {
                self.windows.close_active();
            }
            KeyAction::WindowOnly => {
                while self.windows.windows().len() > 1 {
                    self.windows.close_active();
                }
            }
            _ => {}
        }
    }
}

fn main() -> Result<()> {
    // Get file path from args
    let args: Vec<String> = std::env::args().collect();
    let file_path = if args.len() > 1 {
        Some(args[1].clone())
    } else {
        None
    };

    let mut editor = Editor::new(file_path)?;
    editor.run()?;

    // Cleanup
    editor.renderer.cleanup()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn editor(text: &str) -> Editor {
        let mut buffer = Buffer::new();
        buffer.insert(text);
        buffer.set_cursor(Position::origin());
        Editor {
            windows: WindowManager::new(Rc::new(buffer), 24, 80),
            mode: EditorMode::Normal,
            renderer: Renderer::for_test(),
            input_handler: InputHandler::new(),
            quit: false,
            command_buffer: String::new(),
            message: None,
            keymap_help: None,
            pending_operator: None,
            pending_count: None,
            operator_count: None,
            pending_find: None,
            pending_replace: None,
            last_find: None,
            pending_text_object: None,
            visual_anchor: None,
            registers: RegisterManager::new(),
            selected_register: None,
            awaiting_register: false,
            undo: UndoManager::default(),
            search_query: None,
            search_forward: true,
            search_matches: Vec::new(),
            search_match_idx: None,
            search_revision: None,
            search_whole_word: false,
            marks: std::collections::HashMap::new(),
            pending_mark: None,
            last_mark_jump: None,
            window_command_pending: false,
            lsp: None,
            diagnostics: Vec::new(),
            completion: completion::Popup::default(),
            lsp_ready: false,
            pending_navigation: None,
            rename_plan: None,
            finder: None,
            browser: None,
            pending_plugin: None,
            plugin_runs: Vec::new(),
            jumps: Vec::new(),
        }
    }

    fn keys(editor: &mut Editor, keys: &str) {
        for c in keys.chars() {
            let code = if c == '\u{1b}' {
                KeyCode::Esc
            } else {
                KeyCode::Char(c)
            };
            let modifiers = if c.is_ascii_uppercase() {
                KeyModifiers::SHIFT
            } else {
                KeyModifiers::NONE
            };
            editor.process_normal_key(KeyEvent::new(code, modifiers));
        }
    }

    #[test]
    fn history_restores_saved_state_and_handles_branches() {
        let file = tempfile::NamedTempFile::new_in(".").unwrap();
        let mut editor = editor("alpha beta");
        editor.active_buffer_mut().save_as(file.path()).unwrap();
        keys(&mut editor, "x");
        assert!(editor.active_buffer().is_modified());
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "alpha beta");
        assert!(!editor.active_buffer().is_modified());
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(editor.active_buffer().is_modified());
        editor.active_buffer_mut().save().unwrap();
        keys(&mut editor, "u");
        assert!(editor.active_buffer().is_modified());
        keys(&mut editor, "x");
        assert!(!editor.undo.can_redo());
    }

    #[test]
    fn search_rebuilds_after_edit_and_undo() {
        let mut editor = editor("é hit\nhit\nlast hit");
        editor.search_query = Some("hit".into());
        editor.perform_search();
        assert_eq!(editor.active_cursor().position, Position::new(0, 2));
        keys(&mut editor, "3x");
        editor.search_next();
        assert_eq!(editor.active_cursor().position, Position::new(1, 0));
        keys(&mut editor, "u");
        editor.set_cursor(Position::new(1, 0));
        editor.search_prev();
        assert_eq!(editor.active_cursor().position, Position::new(0, 2));
        editor.clear_search();
        editor.search_next();
        assert!(editor.search_matches.is_empty());
    }

    #[test]
    fn named_numbered_and_blackhole_registers() {
        let mut editor = editor("one\ntwo\nthree\nfour");
        keys(&mut editor, "\"ayy");
        assert_eq!(editor.registers.get_named('a').unwrap().content(), "one\n");
        keys(&mut editor, "jdd");
        assert_eq!(editor.registers.get_named('1').unwrap().content(), "two\n");
        keys(&mut editor, "\"_dd");
        assert_eq!(editor.registers.unnamed().unwrap().content(), "two\n");
        keys(&mut editor, "\"aP");
        assert_eq!(editor.active_buffer().text(), "one\none\nfour");
        keys(&mut editor, "\"Ayy");
        assert_eq!(
            editor.registers.get_named('a').unwrap().content(),
            "one\none\n"
        );
        assert_eq!(editor.registers.get_named('0'), None);
    }

    #[test]
    fn character_deletes_use_small_or_selected_registers() {
        let mut editor = editor("abcdef");
        keys(&mut editor, "x");
        assert_eq!(
            editor
                .registers
                .for_put(Some(RegisterType::SmallDelete))
                .unwrap()
                .content(),
            "a"
        );
        keys(&mut editor, "\"bx");
        assert_eq!(editor.registers.get_named('b').unwrap().content(), "b");
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "bcdef");
    }

    #[test]
    fn split_views_share_edits_and_keep_independent_cursors() {
        let mut editor = editor("one\ntwo\nthree");
        editor.windows.split_vertical(24, 80);
        let previous = editor.windows.active_window().unwrap().buffer.clone();
        editor.set_cursor(Position::new(1, 0));
        editor.sync_views(previous);
        let previous = editor.windows.active_window().unwrap().buffer.clone();
        keys(&mut editor, "dd");
        editor.sync_views(previous);
        assert_eq!(editor.active_buffer().text(), "one\nthree");
        assert!(Rc::ptr_eq(
            &editor.windows.windows[0].buffer,
            &editor.windows.windows[1].buffer
        ));
        editor.windows.prev_window();
        assert_eq!(editor.active_cursor().position, Position::origin());
        assert_eq!(editor.active_buffer().text(), "one\nthree");
        let previous = editor.windows.active_window().unwrap().buffer.clone();
        keys(&mut editor, "u");
        editor.sync_views(previous);
        assert_eq!(editor.active_buffer().text(), "one\ntwo\nthree");
        assert!(Rc::ptr_eq(
            &editor.windows.windows[0].buffer,
            &editor.windows.windows[1].buffer
        ));
    }

    #[test]
    fn marks_and_whole_word_search() {
        let mut editor = editor("one two one_one one");
        keys(&mut editor, "maw`a");
        assert_eq!(editor.active_cursor().position, Position::origin());
        keys(&mut editor, "*");
        assert_eq!(editor.active_cursor().position, Position::new(0, 16));
        keys(&mut editor, "n");
        assert_eq!(editor.active_cursor().position, Position::origin());
    }

    #[test]
    fn completion_acceptance_groups_edits_and_rejects_stale_plans() {
        let mut editor = editor("alpha al");
        editor.set_cursor(Position::new(0, 8));
        keys(&mut editor, "i");
        editor.request_completion();
        assert!(editor.completion.shown);
        editor.accept_completion();
        assert_eq!(editor.active_buffer().text(), "alpha alpha");
        editor.execute_insert_action(KeyAction::ExitInsert);
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "alpha al");

        editor.mode = EditorMode::Insert;
        editor.set_cursor(Position::new(0, 8));
        editor.request_completion();
        editor.active_buffer_mut().insert("x");
        editor.accept_completion();
        assert_eq!(editor.active_buffer().text(), "alpha alx");
    }

    #[test]
    fn rename_preview_requires_apply_and_current_edits_undo() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let path = dir.path().canonicalize().unwrap().join("source.rs");
        std::fs::write(&path, "old old").unwrap();
        let mut editor = editor("");
        editor.windows.active_window_mut().unwrap().buffer = Rc::new(Buffer::open(&path).unwrap());
        let uri = lsp::file_uri(&path).unwrap().to_string();
        let result = serde_json::json!({"changes": {uri: [
            {"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},"newText":"new"},
            {"range":{"start":{"line":0,"character":4},"end":{"line":0,"character":7}},"newText":"new"}
        ]}});
        editor
            .navigation_result(lsp::QueryKind::Rename, result, 1)
            .unwrap();
        assert_eq!(editor.active_buffer().text(), "old old");
        editor.apply_rename();
        assert_eq!(editor.active_buffer().text(), "new new");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "old old");
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "old old");
    }

    #[test]
    fn navigation_preserves_modified_buffers_and_back_positions() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let first = dir.path().canonicalize().unwrap().join("first.rs");
        let second = dir.path().canonicalize().unwrap().join("second.rs");
        std::fs::write(&first, "🙂abc").unwrap();
        std::fs::write(&second, "next").unwrap();
        let mut editor = editor("");
        editor.windows.active_window_mut().unwrap().buffer = Rc::new(Buffer::open(&first).unwrap());
        editor.set_cursor(Position::new(0, 2));
        editor
            .open_location(&second, lsp_types::Position::new(0, 1), true)
            .unwrap();
        assert_eq!(editor.jumps[0].1, Position::new(0, 3));
        assert_eq!(editor.active_cursor().position, Position::new(0, 1));
        editor.active_buffer_mut().insert("x");
        assert!(editor
            .open_location(&first, lsp_types::Position::new(0, 0), false)
            .is_err());
        assert_eq!(editor.active_buffer().text(), "nxext");
    }

    #[test]
    fn counted_line_operators_at_eof_preserve_register_mode_and_history() {
        let original = "one\ntwo\nthree\nfour\nfive\n";
        for command in ["99dd", "99yy", "99cc", "d99d", "2c99c"] {
            let mut editor = editor(original);
            keys(&mut editor, "yyG");
            keys(&mut editor, command);
            assert_eq!(editor.active_buffer().text(), original, "{command}");
            assert_eq!(editor.mode, EditorMode::Normal, "{command}");
            assert_eq!(editor.registers.unnamed().unwrap().content(), "one\n");
            assert!(!editor.undo.can_undo(), "{command}");
            keys(&mut editor, "P");
            assert_eq!(
                editor.active_buffer().text(),
                "one\ntwo\nthree\nfour\none\nfive\n"
            );
            keys(&mut editor, "u");
            assert_eq!(editor.active_buffer().text(), original);
        }
    }

    #[test]
    fn oversized_line_count_with_room_clips_and_round_trips() {
        let original = "one\ntwo\nthree\nfour\nfive\n";
        let mut editor = editor(original);
        keys(&mut editor, "3j99dd");
        assert_eq!(editor.active_buffer().text(), "one\ntwo\nthree\n");
        assert_eq!(
            editor.registers.unnamed().unwrap().content(),
            "four\nfive\n"
        );
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), original);
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(editor.active_buffer().text(), "one\ntwo\nthree\n");
    }

    #[test]
    fn counted_line_operators_and_undo() {
        let original = "one two three four\nsecond\nthird\nfourth";
        let mut editor = editor(original);
        keys(&mut editor, "2j2dd");
        assert_eq!(editor.active_buffer().text(), "one two three four\nsecond");
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), original);
        keys(&mut editor, "gg2d2d");
        assert!(editor.active_buffer().is_empty());
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), original);
    }

    #[test]
    fn operator_and_motion_counts_compose_and_cancel() {
        let mut editor = editor("one two three four five six seven");
        keys(&mut editor, "2d2w");
        assert_eq!(editor.active_buffer().text(), "five six seven");
        keys(&mut editor, "u2d\u{1b}w");
        assert_eq!(
            editor.active_buffer().text(),
            "one two three four five six seven"
        );
        assert_eq!(editor.active_cursor().position, Position::new(0, 4));
    }

    #[test]
    fn text_objects_and_find_operators_use_full_ranges() {
        let mut editor = editor("one café three \"hello world\"");
        keys(&mut editor, "wldiw");
        assert_eq!(editor.active_buffer().text(), "one  three \"hello world\"");
        keys(&mut editor, "u2f\"di\"");
        assert_eq!(editor.active_buffer().text(), "one café three \"\"");
    }

    #[test]
    fn linewise_motions_at_boundaries_and_g() {
        let mut editor = editor("one\ntwo\nthree\n");
        keys(&mut editor, "2dk");
        assert_eq!(editor.active_buffer().text(), "one\ntwo\nthree\n");
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT));
        keys(&mut editor, "dgg");
        assert!(editor.active_buffer().is_empty());
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "one\ntwo\nthree\n");
        editor.set_cursor(Position::origin());
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT));
        assert!(editor.active_buffer().is_empty());
    }

    #[test]
    fn counted_character_edits_and_undo() {
        let mut editor = editor("abcdef\nsecond\nthird\n");
        keys(&mut editor, "2x");
        assert_eq!(editor.active_buffer().text(), "cdef\nsecond\nthird\n");
        keys(&mut editor, "u2rZ");
        assert_eq!(editor.active_buffer().text(), "ZZcdef\nsecond\nthird\n");
        keys(&mut editor, "u");
        editor.process_normal_key(KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT));
        assert_eq!(editor.active_buffer().text(), "abcdef second\nthird\n");
        keys(&mut editor, "u");
        assert_eq!(editor.active_buffer().text(), "abcdef\nsecond\nthird\n");
    }

    #[test]
    fn counted_find_and_repeat() {
        let mut editor = editor("a x b x c x");
        keys(&mut editor, "2fx;");
        assert_eq!(editor.active_cursor().offset, 10);
        keys(&mut editor, ",");
        assert_eq!(editor.active_cursor().offset, 6);
        keys(&mut editor, "0d2fx");
        assert_eq!(editor.active_buffer().text(), " c x");
    }
}
