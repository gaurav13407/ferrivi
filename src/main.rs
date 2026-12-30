//! rustvim - A Neovim-inspired modal editor in Rust.

mod core;
mod tui;

use crate::core::{Buffer, Cursor};
use crate::tui::renderer::Mode;
use crate::tui::{InputHandler, KeyAction, Renderer};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};

/// Editor mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Normal,
    Insert,
    Command,
}

impl EditorMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            EditorMode::Normal => "NORMAL",
            EditorMode::Insert => "INSERT",
            EditorMode::Command => "COMMAND",
        }
    }
}

/// Main editor state.
struct Editor {
    buffer: Buffer,
    cursor: Cursor,
    mode: EditorMode,
    renderer: Renderer,
    input_handler: InputHandler,
    quit: bool,
    command_buffer: String,
}

impl Editor {
    /// Create a new editor, optionally opening a file.
    fn new(file_path: Option<String>) -> Result<Self> {
        let buffer = if let Some(path) = file_path {
            Buffer::open(&path)?
        } else {
            Buffer::new()
        };

        let cursor = buffer.cursor();
        let renderer = Renderer::new()?;
        let input_handler = InputHandler::new();

        Ok(Self {
            buffer,
            cursor,
            mode: EditorMode::Normal,
            renderer,
            input_handler,
            quit: false,
            command_buffer: String::new(),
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
            };

            self.renderer
                .render(&self.buffer, &self.cursor, mode, command_display)?;

            // Handle input based on mode
            match self.mode {
                EditorMode::Normal => self.handle_normal_mode()?,
                EditorMode::Insert => self.handle_insert_mode()?,
                EditorMode::Command => self.handle_command_mode()?,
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
        // Check for double-tap 'g' for gg
        if key.code == KeyCode::Char('g') && key.modifiers == KeyModifiers::NONE {
            // We need to peek at the next key - simplified for now
            // Just handle single keys for now
        }

        let action = self
            .input_handler
            .process_key(key, &self.buffer, &self.cursor);
        self.execute_action(action);
    }

    /// Execute an action.
    fn execute_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Move(motion_kind) => {
                let motion = motion_kind.motion();
                self.cursor = motion.apply(&self.buffer, &self.cursor);
                self.buffer.set_cursor(self.cursor.position);
            }
            KeyAction::EnterInsert => {
                self.mode = EditorMode::Insert;
            }
            KeyAction::EnterCommand => {
                self.mode = EditorMode::Command;
                self.command_buffer.clear();
            }
            KeyAction::Save => {
                if let Err(e) = self.buffer.save() {
                    eprintln!("Save failed: {}", e);
                }
            }
            KeyAction::Quit => {
                if self.buffer.is_modified() {
                    eprintln!("Buffer modified. Use :q! to force quit.");
                } else {
                    self.quit = true;
                }
            }
            KeyAction::ForceQuit => {
                self.quit = true;
            }
            KeyAction::SaveQuit => {
                if let Err(e) = self.buffer.save() {
                    eprintln!("Save failed: {}", e);
                } else {
                    self.quit = true;
                }
            }
            _ => {}
        }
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
        match action {
            KeyAction::InsertChar(c) => {
                self.buffer.insert(&c.to_string());
                self.cursor = self.buffer.cursor();
            }
            KeyAction::InsertNewline => {
                self.buffer.insert("\n");
                self.cursor = self.buffer.cursor();
            }
            KeyAction::Backspace => {
                if self.cursor.offset > 0 {
                    self.buffer.delete_chars(1);
                    self.cursor = self.buffer.cursor();
                }
            }
            KeyAction::DeleteChar => {
                self.buffer.delete_chars(1);
                self.cursor = self.buffer.cursor();
            }
            KeyAction::ExitInsert => {
                self.mode = EditorMode::Normal;
                // Move cursor left if not at start
                if self.cursor.offset > 0 {
                    self.cursor
                        .set_offset(self.buffer.rope(), self.cursor.offset - 1);
                    self.buffer.set_cursor(self.cursor.position);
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
                        self.execute_command(&self.command_buffer.clone());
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

    /// Execute a command.
    fn execute_command(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        match cmd {
            "w" | "write" => {
                if let Err(e) = self.buffer.save() {
                    eprintln!("Save failed: {}", e);
                }
            }
            "q" | "quit" => {
                if self.buffer.is_modified() {
                    eprintln!("Buffer modified. Use :q! to force quit.");
                } else {
                    self.quit = true;
                }
            }
            "q!" | "quit!" => {
                self.quit = true;
            }
            "wq" | "x" => {
                if let Err(e) = self.buffer.save() {
                    eprintln!("Save failed: {}", e);
                } else {
                    self.quit = true;
                }
            }
            "e" | "edit" => {
                // TODO: open file
            }
            _ => {
                eprintln!("Unknown command: {}", cmd);
            }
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
