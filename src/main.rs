//! rustvim - A Neovim-inspired modal editor in Rust.

mod core;
mod tui;

use crate::core::{
    motion::{Down, Motion},
    operator::*,
    position::Position,
    register::RegisterManager,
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
    // Text object state (for iw, aw, i", a" etc.)
    pending_text_object: Option<TextObjectKind>,
    // Visual mode state
    visual_anchor: Option<Cursor>, // Anchor position for visual selection
    // Register system
    registers: RegisterManager,
    // Undo/Redo system
    undo: UndoManager,
    // Search state
    search_query: Option<String>,
    search_forward: bool,
    search_matches: Vec<(Position, Position)>,
    search_match_idx: Option<usize>,
    // Window command state (for Ctrl-w)
    window_command_pending: bool,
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
            pending_text_object: None,
            visual_anchor: None,
            registers: RegisterManager::new(),
            undo: UndoManager::new(1000),
            search_query: None,
            search_forward: true,
            search_matches: Vec::new(),
            search_match_idx: None,
            window_command_pending: false,
        })
    }

    /// Run the main editor loop.
    fn run(&mut self) -> Result<()> {
        while !self.quit {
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

            // Get terminal size for rendering
            let (width, height) = crossterm::terminal::size()?;

            self.renderer.render_windows(
                &self.windows,
                mode,
                command_display,
                self.visual_anchor.as_ref(),
                width as usize,
                height as usize,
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

    fn process_normal_key(&mut self, key: KeyEvent) {
        if self.window_command_pending {
            self.handle_window_command(key);
            return;
        }
        if let KeyCode::Char(c @ '1'..='9') = key.code {
            let digit = c as usize - '0' as usize;
            self.pending_count = Some(
                self.pending_count
                    .map_or(digit, |n| n * 10 + digit)
                    .min(9999),
            );
            return;
        }
        if let Some(kind) = self.pending_text_object.take() {
            let motion = match (kind, key.code) {
                (TextObjectKind::Inner, KeyCode::Char('w')) => Some(MotionKind::InnerWord),
                (TextObjectKind::Around, KeyCode::Char('w')) => Some(MotionKind::AroundWord),
                (TextObjectKind::Inner, KeyCode::Char('"')) => Some(MotionKind::InnerQuote),
                (TextObjectKind::Around, KeyCode::Char('"')) => Some(MotionKind::AroundQuote),
                _ => None,
            };
            if let (Some(kind), Some(op)) = (motion, self.pending_operator.take()) {
                self.apply_operator(op, kind.motion());
            }
            return;
        }
        if self.pending_operator.is_some() {
            match key.code {
                KeyCode::Char('i') => {
                    self.pending_text_object = Some(TextObjectKind::Inner);
                    return;
                }
                KeyCode::Char('a') => {
                    self.pending_text_object = Some(TextObjectKind::Around);
                    return;
                }
                _ => {}
            }
        }
        let cursor = *self.active_cursor();
        let buffer = self.windows.active_window().unwrap().buffer.clone();
        let action = self.input_handler.process_key(key, &buffer, &cursor);
        self.execute_action(action);
    }

    fn apply_operator(&mut self, op: OperatorKind, motion: Box<dyn Motion>) {
        let cursor = *self.active_cursor();
        let buffer = self.active_buffer();
        let end = motion.apply(buffer, &cursor).position;
        let (start, end) = if cursor.position > end {
            (end, cursor.position)
        } else {
            (cursor.position, end)
        };
        let from = Cursor::from_position(buffer.rope(), start).offset;
        let to = Cursor::from_position(buffer.rope(), end).offset;
        let deleted_text = buffer.rope().slice(from..to).to_string();
        if !matches!(op, OperatorKind::Yank) && from != to {
            self.undo.record(UndoAction::Delete {
                start,
                end,
                deleted_text,
            });
        }
        let buffer = self.active_buffer_mut();
        let result = match op {
            OperatorKind::Delete => Delete.apply(buffer, &cursor, motion.as_ref()),
            OperatorKind::Change => Change.apply(buffer, &cursor, motion.as_ref()),
            OperatorKind::Yank => Yank.apply(buffer, &cursor, motion.as_ref()),
        };
        self.set_cursor(result.cursor.position);
        self.registers.set_unnamed(result.text, result.linewise);
        if matches!(op, OperatorKind::Change) {
            self.undo.start_group();
            self.mode = EditorMode::Insert;
        }
    }

    fn execute_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Move(kind) => {
                let count = self.pending_count.take().unwrap_or(1);
                let motion = self.motion_with_count(kind, count);
                if let Some(op) = self.pending_operator.take() {
                    self.apply_operator(op, motion);
                } else {
                    let cursor = motion.apply(self.active_buffer(), self.active_cursor());
                    self.set_cursor(cursor.position);
                }
            }
            KeyAction::Operator(op) => self.pending_operator = Some(op),
            KeyAction::OperatorLine(op) => {
                self.pending_operator = None;
                let cursor = *self.active_cursor();
                let line = cursor.position.row;
                if !matches!(op, OperatorKind::Yank) {
                    let deleted_text = self
                        .active_buffer()
                        .line_slice(line)
                        .map(|slice| slice.to_string())
                        .unwrap_or_default();
                    self.undo
                        .record(UndoAction::DeleteLine { line, deleted_text });
                }
                let buffer = self.active_buffer_mut();
                let result = match op {
                    OperatorKind::Delete => DeleteLine.apply(buffer, &cursor, &Down),
                    OperatorKind::Change => ChangeLine.apply(buffer, &cursor, &Down),
                    OperatorKind::Yank => YankLine.apply(buffer, &cursor, &Down),
                };
                self.set_cursor(result.cursor.position);
                self.registers.set_unnamed(result.text, result.linewise);
                if matches!(op, OperatorKind::Change) {
                    self.undo.start_group();
                    self.mode = EditorMode::Insert;
                }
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
                if let Some(reg) = self.registers.unnamed() {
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
                self.set_cursor(cursor.position);
            }
            KeyAction::WindowPrefix => self.window_command_pending = true,
            KeyAction::SearchForward => self.start_search(true),
            KeyAction::SearchBackward => self.start_search(false),
            KeyAction::SearchNext => self.search_next(),
            KeyAction::SearchPrev => self.search_prev(),
            KeyAction::SearchClear => self.clear_search(),
            _ => {}
        }
    }

    fn motion_with_count(&self, kind: MotionKind, count: usize) -> Box<dyn Motion> {
        use crate::core::motion::*;
        match kind {
            MotionKind::Up => Box::new(UpCount(count)),
            MotionKind::Down => Box::new(DownCount(count)),
            _ => kind.motion(),
        }
    }

    fn handle_insert_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                self.message = None;
                let previous = self.windows.active_window().unwrap().buffer.clone();
                let action = self.input_handler.process_insert_key(key);
                self.execute_insert_action(action);
                self.sync_views(previous);
            }
        }
        Ok(())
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
                let position = kind.motion().apply(self.active_buffer(), &cursor).position;
                self.set_cursor(position);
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
                    let rope = self.active_buffer().rope();
                    if linewise {
                        start.col = 0;
                        end = if end.row + 1 < rope.len_lines() {
                            Position::new(end.row + 1, 0)
                        } else {
                            Cursor::from_offset(rope, rope.len_chars()).position
                        };
                    } else {
                        end = Cursor::from_offset(
                            rope,
                            (Cursor::from_position(rope, end).offset + 1).min(rope.len_chars()),
                        )
                        .position;
                    }
                    let from = Cursor::from_position(rope, start).offset;
                    let to = Cursor::from_position(rope, end).offset;
                    let text = rope.slice(from..to).to_string();
                    if !matches!(op, OperatorKind::Yank) {
                        self.undo.record(UndoAction::Delete {
                            start,
                            end,
                            deleted_text: text.clone(),
                        });
                        let _ = self.active_buffer_mut().delete(start, end);
                    }
                    self.registers.set_unnamed(text, linewise);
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
        match cmd.trim() {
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

    fn start_search(&mut self, forward: bool) {
        self.mode = EditorMode::Command;
        self.command_buffer = if forward { "/".into() } else { "?".into() };
        self.search_forward = forward;
    }

    fn perform_search(&mut self) {
        let Some(query) = self.search_query.as_deref() else {
            return;
        };
        self.search_matches = self.active_buffer().find_all(query, false);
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
        let len = self.search_matches.len();
        if len == 0 {
            return;
        }
        let idx = self.search_match_idx.unwrap_or(0);
        let next = if forward == self.search_forward {
            (idx + 1) % len
        } else {
            (idx + len - 1) % len
        };
        self.search_match_idx = Some(next);
        self.set_cursor(self.search_matches[next].0);
    }

    fn clear_search(&mut self) {
        self.search_query = None;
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
