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
        Rc::get_mut(&mut window.buffer).unwrap()
    }

    /// Get the active window's cursor.
    fn active_cursor(&self) -> &Cursor {
        &self.windows.active_window().unwrap().cursor
    }

    /// Get a mutable reference to the active window's cursor.
    fn active_cursor_mut(&mut self) -> &mut Cursor {
        &mut self.windows.active_window_mut().unwrap().cursor
    }

    /// Create a new editor, optionally opening a file.
    fn new(file_path: Option<String>) -> Result<Self> {
        let buffer = if let Some(path) = file_path {
            Buffer::open(&path)?
        } else {
            Buffer::new()
        };

        let renderer = Renderer::new()?;
        let input_handler = InputHandler::new();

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
            // Render
            let command_display = if self.mode == EditorMode::Command {
                Some(self.command_buffer.as_str())
            } else {
                None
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
                self.process_normal_key(key);
            }
        }
        Ok(())
    }

    /// Process a key in normal mode.
    fn process_normal_key(&mut self, key: KeyEvent) {
        // Handle window command prefix (Ctrl-w)
        if self.window_command_pending {
            self.handle_window_command(key);
            return;
        }

        // Handle Ctrl-w for window commands
        if key.code == KeyCode::Char('w') && key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) {
            self.window_command_pending = true;
            return;
        }

        // Handle count input (digits 1-9)
        if let KeyCode::Char(c @ '1'..='9') = key.code {
            let digit = c as usize - '0' as usize;
            self.pending_count = Some(
                self.pending_count
                    .map_or(digit, |c| c * 10 + digit)
                    .min(9999),
            );
            return;
        }

        let action = self
            .input_handler
            .process_key(key, self.active_buffer(), self.active_cursor());

        // Handle text object sequences (iw, aw, i", a")
        if let KeyAction::Move(_) = action {
            // This is a regular motion, handle normally below
        } else if self.pending_operator.is_some() && self.pending_text_object.is_none() {
            // Check for text object start keys (i, a)
            if let KeyCode::Char('i') = key.code {
                self.pending_text_object = Some(TextObjectKind::Inner);
                return;
            } else if let KeyCode::Char('a') = key.code {
                self.pending_text_object = Some(TextObjectKind::Around);
                return;
            }
        } else if let Some(text_obj_kind) = self.pending_text_object.take() {
            // We have a pending text object, check for completion keys
            let motion_kind = match (text_obj_kind, key.code) {
                (TextObjectKind::Inner, KeyCode::Char('w')) => Some(MotionKind::InnerWord),
                (TextObjectKind::Around, KeyCode::Char('w')) => Some(MotionKind::AroundWord),
                (TextObjectKind::Inner, KeyCode::Char('"')) => Some(MotionKind::InnerQuote),
                (TextObjectKind::Around, KeyCode::Char('"')) => Some(MotionKind::AroundQuote),
                _ => None,
            };

            if let Some(motion_kind) = motion_kind {
                let count = self.pending_count.take().unwrap_or(1);
                let motion = self.motion_with_count(motion_kind, count);

                if let Some(op_kind) = self.pending_operator.take() {
                    self.apply_operator(op_kind, motion);
                    return;
                }
            }
            // If we get here, the text object wasn't completed, clear the pending operator too
            self.pending_operator = None;
        }

        // If we have a pending operator and get a motion, apply it
        if let KeyAction::Move(motion_kind) = action {
            let count = self.pending_count.take().unwrap_or(1);
            let motion = self.motion_with_count(motion_kind, count);

            if let Some(op_kind) = self.pending_operator.take() {
                self.apply_operator(op_kind, motion);
            } else {
                // Regular move with optional count
                let cursor = self.active_cursor_mut();
                let buffer = self.active_buffer();
                *cursor = motion.apply(buffer, cursor);
                buffer.set_cursor(cursor.position);
            }
        } else {
            self.execute_action(action);
        }
    }

    /// Apply an operator with a motion.
    fn apply_operator(&mut self, op_kind: OperatorKind, motion: Box<dyn Motion>) {
        // Record undo action before applying
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer();
        let start = cursor.position;
        let end_cursor = motion.apply(buffer, cursor);
        let end = end_cursor.position;
        let (start_pos, end_pos) = if start > end {
            (end, start)
        } else {
            (start, end)
        };

        let start_offset = Cursor::from_position(buffer.rope(), start_pos).offset;
        let end_offset = Cursor::from_position(buffer.rope(), end_pos).offset;
        let deleted_text = buffer
            .rope()
            .slice(start_offset..end_offset)
            .to_string();

        let result = match op_kind {
            OperatorKind::Delete => {
                self.undo.record(UndoAction::Delete {
                    start: start_pos,
                    end: end_pos,
                    deleted_text,
                });
                Delete.apply(&mut self.active_buffer_mut(), cursor, motion.as_ref())
            }
            OperatorKind::Change => {
                self.undo.record(UndoAction::Delete {
                    start: start_pos,
                    end: end_pos,
                    deleted_text,
                });
                Change.apply(&mut self.active_buffer_mut(), cursor, motion.as_ref())
            }
            OperatorKind::Yank => {
                // Yank doesn't modify buffer, no undo needed
                Yank.apply(&mut self.active_buffer_mut(), cursor, motion.as_ref())
            }
        };
        // Store in unnamed register
        self.registers.set_unnamed(result.text, result.linewise);
        *cursor = result.cursor;
    }

    /// Execute an action.
    fn execute_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Move(motion_kind) => {
                let count = self.pending_count.take().unwrap_or(1);
                let motion = self.motion_with_count(motion_kind, count);
                let cursor = self.active_cursor_mut();
                let buffer = self.active_buffer();
                *cursor = motion.apply(buffer, cursor);
                buffer.set_cursor(cursor.position);
            }
            KeyAction::Operator(op_kind) => {
                self.pending_operator = Some(op_kind);
            }
            KeyAction::OperatorLine(op_kind) => {
                // Line-wise operator: apply immediately with line motion
                self.apply_operator_line(op_kind);
            }
            KeyAction::EnterInsert => {
                self.mode = EditorMode::Insert;
            }
            KeyAction::EnterCommand => {
                self.mode = EditorMode::Command;
                self.command_buffer.clear();
            }
            KeyAction::EnterVisual => {
                self.mode = EditorMode::Visual;
                self.visual_anchor = Some(*self.active_cursor());
            }
            KeyAction::EnterVisualLine => {
                self.mode = EditorMode::VisualLine;
                self.visual_anchor = Some(*self.active_cursor());
            }
            KeyAction::EnterVisualBlock => {
                self.mode = EditorMode::VisualBlock;
                self.visual_anchor = Some(*self.active_cursor());
            }
            KeyAction::ExitVisual => {
                self.mode = EditorMode::Normal;
                self.visual_anchor = None;
            }
            KeyAction::Save => {
                if let Err(e) = self.active_buffer_mut().save() {
                    eprintln!("Save failed: {}", e);
                }
            }
            KeyAction::Quit => {
                if self.active_buffer().is_modified() {
                    eprintln!("Buffer modified. Use :q! to force quit.");
                } else {
                    self.quit = true;
                }
            }
            KeyAction::ForceQuit => {
                self.quit = true;
            }
            KeyAction::SaveQuit => {
                if let Err(e) = self.active_buffer_mut().save() {
                    eprintln!("Save failed: {}", e);
                } else {
                    self.quit = true;
                }
            }
            KeyAction::PasteAfter => {
                if let Some(reg) = self.registers.unnamed() {
                    let text = reg.content();
                    let linewise = reg.is_linewise();
                    let cursor = self.active_cursor_mut();
                    let buffer = self.active_buffer_mut();
                    if linewise {
                        // Insert as new line after current line
                        let line = cursor.position.row + 1;
                        buffer.insert_at(Position::new(line, 0), text);
                        buffer.insert_at(Position::new(line, 0), "\n");
                        cursor.set_position(buffer.rope(), Position::new(line, 0));
                    } else {
                        // Insert after cursor
                        let offset = cursor.offset + text.len();
                        buffer.insert_at(cursor.position, text);
                        cursor.set_offset(buffer.rope(), offset);
                    }
                    buffer.set_cursor(cursor.position);
                }
            }
            KeyAction::PasteBefore => {
                if let Some(reg) = self.registers.unnamed() {
                    let text = reg.content();
                    let linewise = reg.is_linewise();
                    let cursor = self.active_cursor_mut();
                    let buffer = self.active_buffer_mut();
                    if linewise {
                        // Insert as new line before current line
                        let line = cursor.position.row;
                        buffer.insert_at(Position::new(line, 0), text);
                        buffer.insert_at(Position::new(line, 0), "\n");
                        cursor.set_position(buffer.rope(), Position::new(line, 0));
                    } else {
                        // Insert before cursor
                        buffer.insert_at(cursor.position, text);
                        // Cursor stays at same position (before pasted text)
                    }
                    buffer.set_cursor(cursor.position);
                }
            }
            KeyAction::CommandInput(_) => {
                // Count input handled in process_normal_key
            }
            KeyAction::Undo => {
                self.undo.undo(self.active_buffer_mut(), self.active_cursor_mut());
            }
            KeyAction::Redo => {
                self.undo.redo(self.active_buffer_mut(), self.active_cursor_mut());
            }
            KeyAction::SearchForward => {
                self.start_search(true);
            }
            KeyAction::SearchBackward => {
                self.start_search(false);
            }
            KeyAction::SearchNext => {
                self.search_next();
            }
            KeyAction::SearchPrev => {
                self.search_prev();
            }
            KeyAction::SearchClear => {
                self.clear_search();
            }
            _ => {}
        }
    }

    /// Create a motion with count applied.
    fn motion_with_count(&self, motion_kind: MotionKind, count: usize) -> Box<dyn Motion> {
        use crate::core::motion::*;
        match motion_kind {
            MotionKind::Up => Box::new(UpCount(count)),
            MotionKind::Down => Box::new(DownCount(count)),
            MotionKind::Left => Box::new(Left), // Count for left/right not implemented yet
            MotionKind::Right => Box::new(Right),
            MotionKind::WordForward => Box::new(WordForward),
            MotionKind::WordBackward => Box::new(WordBackward),
            MotionKind::WordEnd => Box::new(WordEnd),
            MotionKind::StartOfLine => Box::new(StartOfLine),
            MotionKind::EndOfLine => Box::new(EndOfLine),
            MotionKind::FirstNonWhitespace => Box::new(FirstNonWhitespace),
            MotionKind::FirstLine => Box::new(FirstLine),
            MotionKind::LastLine => Box::new(LastLine),
            // Text objects (count doesn't apply the same way, but we include them)
            MotionKind::InnerWord => Box::new(InnerWord),
            MotionKind::AroundWord => Box::new(AroundWord),
            MotionKind::InnerQuote => Box::new(InnerQuote),
            MotionKind::AroundQuote => Box::new(AroundQuote),
        }
    }

    /// Apply line-wise operator (dd, cc, yy).
    fn apply_operator_line(&mut self, op_kind: OperatorKind) {
        // Record undo action before applying
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer_mut();
        let line = cursor.position.row;
        let line_text = buffer.line(line).unwrap_or_default();

        let result = match op_kind {
            OperatorKind::Delete => {
                self.undo.record(UndoAction::DeleteLine {
                    line,
                    deleted_text: line_text,
                });
                DeleteLine.apply(buffer, cursor, &Down)
            }
            OperatorKind::Change => {
                self.undo.record(UndoAction::DeleteLine {
                    line,
                    deleted_text: line_text,
                });
                ChangeLine.apply(buffer, cursor, &Down)
            }
            OperatorKind::Yank => {
                // Yank doesn't modify buffer, no undo needed
                YankLine.apply(buffer, cursor, &Down)
            }
        };
        // Store in unnamed register
        self.registers.set_unnamed(result.text, result.linewise);
        *cursor = result.cursor;
    }

    /// Handle input in insert mode.
    fn handle_insert_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                let action = self.input_handler.process_insert_key(key);
                self.execute_insert_action(action);
            }
        }
        Ok(())
    }

    /// Execute an insert mode action.
    fn execute_insert_action(&mut self, action: KeyAction) {
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer_mut();
        match action {
            KeyAction::InsertChar(c) => {
                let pos = cursor.position;
                self.undo.record(UndoAction::Insert {
                    position: pos,
                    text: c.to_string(),
                });
                buffer.insert(&c.to_string());
                *cursor = buffer.cursor();
            }
            KeyAction::InsertNewline => {
                let pos = cursor.position;
                self.undo.record(UndoAction::Insert {
                    position: pos,
                    text: "\n".to_string(),
                });
                buffer.insert("\n");
                *cursor = buffer.cursor();
            }
            KeyAction::Backspace => {
                if cursor.offset > 0 {
                    let pos = cursor.position;
                    let deleted = buffer.rope().char(cursor.offset - 1).to_string();
                    self.undo.record(UndoAction::Delete {
                        start: pos,
                        end: Position::new(pos.row, pos.col + 1),
                        deleted_text: deleted,
                    });
                    buffer.delete_chars(1);
                    *cursor = buffer.cursor();
                }
            }
            KeyAction::DeleteChar => {
                if cursor.offset < buffer.rope().len_chars() {
                    let pos = cursor.position;
                    let deleted = buffer.rope().char(cursor.offset).to_string();
                    self.undo.record(UndoAction::Delete {
                        start: pos,
                        end: Position::new(pos.row, pos.col + 1),
                        deleted_text: deleted,
                    });
                    buffer.delete_chars(1);
                    *cursor = buffer.cursor();
                }
            }
            KeyAction::ExitInsert => {
                self.mode = EditorMode::Normal;
                // Move cursor left if not at start
                if cursor.offset > 0 {
                    cursor.set_offset(buffer.rope(), cursor.offset - 1);
                    buffer.set_cursor(cursor.position);
                }
            }
            _ => {}
        }
    }

    /// Handle input in command mode.
    fn handle_command_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char(c) => {
                        self.command_buffer.push(c);
                    }
                    KeyCode::Backspace => {
                        self.command_buffer.pop();
                    }
                    KeyCode::Enter => {
                        // Check if we're in search mode (command_buffer starts with / or ?)
                        if self.command_buffer.starts_with('/')
                            || self.command_buffer.starts_with('?')
                        {
                            let query = self.command_buffer[1..].to_string();
                            self.search_query = Some(query);
                            self.perform_search();
                        } else {
                            self.execute_command(&self.command_buffer.clone());
                        }
                        self.command_buffer.clear();
                        self.mode = EditorMode::Normal;
                    }
                    KeyCode::Esc => {
                        self.command_buffer.clear();
                        self.mode = EditorMode::Normal;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Handle input in visual mode.
    fn handle_visual_mode(&mut self) -> Result<()> {
        if event::poll(std::time::Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                let action = self.input_handler.process_visual_key(key);
                self.execute_visual_action(action);
            }
        }
        Ok(())
    }

    /// Execute a visual mode action.
    fn execute_visual_action(&mut self, action: KeyAction) {
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer_mut();
        match action {
            KeyAction::Move(motion_kind) => {
                let count = self.pending_count.take().unwrap_or(1);
                let motion = self.motion_with_count(motion_kind, count);
                // In visual mode, extend the selection
                *cursor = motion.apply(buffer, cursor);
                buffer.set_cursor(cursor.position);
            }
            KeyAction::ExitVisual => {
                self.mode = EditorMode::Normal;
                self.visual_anchor = None;
            }
            KeyAction::Operator(op_kind) => {
                // Apply operator to visual selection
                if let Some(anchor) = self.visual_anchor.take() {
                    // Create a motion from anchor to cursor
                    let start = anchor.position;
                    let end = cursor.position;
                    let (start_pos, end_pos) = if start > end {
                        (end, start)
                    } else {
                        (start, end)
                    };

                    // Get text before deleting
                    let start_offset = Cursor::from_position(buffer.rope(), start_pos).offset;
                    let end_offset = Cursor::from_position(buffer.rope(), end_pos).offset;
                    let text = buffer
                        .rope()
                        .slice(start_offset..end_offset)
                        .to_string();

                    // Delete the selection
                    let _ = buffer.delete(start_pos, end_pos);

                    // Store in register
                    match op_kind {
                        OperatorKind::Delete | OperatorKind::Change => {
                            self.registers.set_unnamed(text, false);
                        }
                        OperatorKind::Yank => {
                            self.registers.set_unnamed(text, false);
                        }
                    }

                    // For change, enter insert mode
                    if matches!(op_kind, OperatorKind::Change) {
                        self.mode = EditorMode::Insert;
                    } else {
                        self.mode = EditorMode::Normal;
                    }
                    *cursor = buffer.cursor();
                }
            }
            KeyAction::OperatorLine(op_kind) => {
                // Line-wise operator on visual line selection
                if let Some(anchor) = self.visual_anchor.take() {
                    let start = anchor.position;
                    let end = cursor.position;
                    let (start_line, end_line) = if start.row > end.row {
                        (end.row, start.row)
                    } else {
                        (start.row, end.row)
                    };

                    // Collect line texts
                    let mut texts = Vec::new();
                    for line in start_line..=end_line {
                        if let Some(line_text) = buffer.line(line) {
                            texts.push(line_text);
                        }
                    }
                    let text = texts.join("\n") + "\n";

                    // Delete lines
                    for line in start_line..=end_line {
                        let _ = self.buffer.delete_line(line);
                    }

                    // Store in register
                    match op_kind {
                        OperatorKind::Delete | OperatorKind::Change => {
                            self.registers.set_unnamed(text, true);
                        }
                        OperatorKind::Yank => {
                            self.registers.set_unnamed(text, true);
                        }
                    }

                    // For change, enter insert mode
                    if matches!(op_kind, OperatorKind::Change) {
                        self.mode = EditorMode::Insert;
                    } else {
                        self.mode = EditorMode::Normal;
                    }
                    *cursor = buffer.cursor();
                }
            }
            _ => {}
        }
    }

    /// Execute a command.
    fn execute_command(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        match cmd {
            "w" | "write" => {
                if let Err(e) = self.active_buffer_mut().save() {
                    eprintln!("Save failed: {}", e);
                }
            }
            "q" | "quit" => {
                if self.active_buffer().is_modified() {
                    eprintln!("Buffer modified. Use :q! to force quit.");
                } else {
                    self.quit = true;
                }
            }
            "q!" | "quit!" => {
                self.quit = true;
            }
            "wq" | "x" => {
                if let Err(e) = self.active_buffer_mut().save() {
                    eprintln!("Save failed: {}", e);
                } else {
                    self.quit = true;
                }
            }
            "sp" | "split" => {
                let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
                self.windows.split_horizontal(height as usize, width as usize);
                self.mode = EditorMode::Normal;
            }
            "vsp" | "vsplit" => {
                let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
                self.windows.split_vertical(height as usize, width as usize);
                self.mode = EditorMode::Normal;
            }
            "close" => {
                self.windows.close_active();
                self.mode = EditorMode::Normal;
            }
            "e" | "edit" => {
                // TODO: open file
            }
            _ => {
                eprintln!("Unknown command: {}", cmd);
            }
        }
    }

    /// Start a search (forward or backward).
    fn start_search(&mut self, forward: bool) {
        self.mode = EditorMode::Command;
        self.command_buffer.clear();
        self.search_forward = forward;
        if forward {
            self.command_buffer.push('/');
        } else {
            self.command_buffer.push('?');
        }
    }

    /// Perform the search with the current query.
    fn perform_search(&mut self) {
        if let Some(query) = &self.search_query {
            if query.is_empty() {
                return;
            }
            let buffer = self.active_buffer();
            let cursor = self.active_cursor();
            if self.search_forward {
                self.search_matches = buffer.find_all(query, false);
                // Find the first match after cursor
                self.search_match_idx = self
                    .search_matches
                    .iter()
                    .position(|(start, _)| *start > cursor.position);
            } else {
                self.search_matches = buffer.find_all(query, false);
                // Find the last match before cursor
                self.search_match_idx = self
                    .search_matches
                    .iter()
                    .rposition(|(start, _)| *start < cursor.position);
            }
            if let Some(idx) = self.search_match_idx {
                let (start, _) = self.search_matches[idx];
                let cursor = self.active_cursor_mut();
                let buffer = self.active_buffer_mut();
                cursor.set_position(buffer.rope(), start);
                buffer.set_cursor(start);
            }
        }
    }

    /// Go to next search match.
    fn search_next(&mut self) {
        if self.search_matches.is_empty() {
            return;
        }
        let idx = self.search_match_idx.unwrap_or(0);
        let next_idx = (idx + 1) % self.search_matches.len();
        self.search_match_idx = Some(next_idx);
        let (start, _) = self.search_matches[next_idx];
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer_mut();
        cursor.set_position(buffer.rope(), start);
        buffer.set_cursor(start);
    }

    /// Go to previous search match.
    fn search_prev(&mut self) {
        if self.search_matches.is_empty() {
            return;
        }
        let idx = self.search_match_idx.unwrap_or(0);
        let prev_idx = if idx == 0 {
            self.search_matches.len() - 1
        } else {
            idx - 1
        };
        self.search_match_idx = Some(prev_idx);
        let (start, _) = self.search_matches[prev_idx];
        let cursor = self.active_cursor_mut();
        let buffer = self.active_buffer_mut();
        cursor.set_position(buffer.rope(), start);
        buffer.set_cursor(start);
    }

    /// Clear search highlight.
    fn clear_search(&mut self) {
        self.search_query = None;
        self.search_matches.clear();
        self.search_match_idx = None;
    }

    /// Handle window commands (Ctrl-w).
    fn handle_window_command(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('w') | KeyCode::Char('W') => {
                // Ctrl-w w - cycle to next window
                self.windows.next_window();
            }
            KeyCode::Char('h') | KeyCode::Char('H') => {
                // Ctrl-w h - move focus left
                self.windows.move_focus(FocusDirection::Left);
            }
            KeyCode::Char('j') | KeyCode::Char('J') => {
                // Ctrl-w j - move focus down
                self.windows.move_focus(FocusDirection::Down);
            }
            KeyCode::Char('k') | KeyCode::Char('K') => {
                // Ctrl-w k - move focus up
                self.windows.move_focus(FocusDirection::Up);
            }
            KeyCode::Char('l') | KeyCode::Char('L') => {
                // Ctrl-w l - move focus right
                self.windows.move_focus(FocusDirection::Right);
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                // Ctrl-w s - split horizontally
                let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
                self.windows.split_horizontal(height as usize, width as usize);
            }
            KeyCode::Char('v') | KeyCode::Char('V') => {
                // Ctrl-w v - split vertically
                let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
                self.windows.split_vertical(height as usize, width as usize);
            }
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                // Ctrl-w q - close window
                self.windows.close_active();
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                // Ctrl-w c - close window (same as q)
                self.windows.close_active();
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                // Ctrl-w o - close other windows (only keep current)
                while self.windows.windows().len() > 1 {
                    self.windows.close_active();
                }
            }
            _ => {}
        }
        self.window_command_pending = false;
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
