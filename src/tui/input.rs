//! Input handling for key events.

use crate::core::motion::{
    Down, EndOfLine, FirstLine, FirstNonWhitespace, LastLine, Left, Motion, Right, StartOfLine, Up,
    WordBackward, WordEnd, WordForward,
};
use crate::core::{Buffer, Cursor};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};

/// Motion kinds for key actions (serializable, cloneable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum MotionKind {
    Left,
    Right,
    Up,
    Down,
    WordForward,
    WordBackward,
    WordEnd,
    StartOfLine,
    EndOfLine,
    FirstNonWhitespace,
    FirstLine,
    LastLine,
}

impl MotionKind {
    /// Get the motion implementation.
    #[allow(dead_code)]
    pub fn motion(&self) -> Box<dyn Motion> {
        match self {
            MotionKind::Left => Box::new(Left),
            MotionKind::Right => Box::new(Right),
            MotionKind::Up => Box::new(Up),
            MotionKind::Down => Box::new(Down),
            MotionKind::WordForward => Box::new(WordForward),
            MotionKind::WordBackward => Box::new(WordBackward),
            MotionKind::WordEnd => Box::new(WordEnd),
            MotionKind::StartOfLine => Box::new(StartOfLine),
            MotionKind::EndOfLine => Box::new(EndOfLine),
            MotionKind::FirstNonWhitespace => Box::new(FirstNonWhitespace),
            MotionKind::FirstLine => Box::new(FirstLine),
            MotionKind::LastLine => Box::new(LastLine),
        }
    }
}

/// Actions that can be triggered by key presses.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyAction {
    /// Move cursor using a motion.
    Move(MotionKind),
    /// Enter insert mode.
    EnterInsert,
    /// Exit insert mode (Esc).
    ExitInsert,
    /// Insert a character.
    InsertChar(char),
    /// Insert newline.
    InsertNewline,
    /// Delete character before cursor (backspace).
    Backspace,
    /// Delete character at cursor.
    DeleteChar,
    /// Save file.
    Save,
    /// Quit.
    Quit,
    /// Force quit.
    ForceQuit,
    /// Save and quit.
    SaveQuit,
    /// Enter command mode.
    EnterCommand,
    /// Command input (for command line).
    CommandInput(String),
    /// No action.
    None,
}

/// Input handler processes key events into actions.
#[allow(dead_code)]
pub struct InputHandler {
    /// Buffer for command line input.
    command_buffer: String,
    /// Whether we're in command mode.
    in_command: bool,
}

#[allow(dead_code)]
impl InputHandler {
    /// Create a new input handler.
    pub fn new() -> Self {
        Self {
            command_buffer: String::new(),
            in_command: false,
        }
    }

    /// Process the next key event.
    pub fn next_action(&mut self, buffer: &Buffer, cursor: &Cursor) -> KeyAction {
        if let Ok(Event::Key(key)) = event::read() {
            self.process_key(key, buffer, cursor)
        } else {
            KeyAction::None
        }
    }

    /// Process a key event into an action.
    pub fn process_key(&mut self, key: KeyEvent, _buffer: &Buffer, _cursor: &Cursor) -> KeyAction {
        // If in command mode, handle command input
        if self.in_command {
            return self.process_command_key(key);
        }

        match (key.code, key.modifiers) {
            // Movement keys (normal mode)
            (KeyCode::Char('h'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::Left),
            (KeyCode::Char('l'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::Right),
            (KeyCode::Char('j'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::Down),
            (KeyCode::Char('k'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::Up),
            (KeyCode::Char('w'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::WordForward),
            (KeyCode::Char('b'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::WordBackward),
            (KeyCode::Char('e'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::WordEnd),
            (KeyCode::Char('0'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::StartOfLine),
            (KeyCode::Char('^'), KeyModifiers::NONE) => {
                KeyAction::Move(MotionKind::FirstNonWhitespace)
            }
            (KeyCode::Char('$'), KeyModifiers::NONE) => KeyAction::Move(MotionKind::EndOfLine),
            (KeyCode::Char('g'), KeyModifiers::NONE) => {
                // Could be gg - need to handle double key
                KeyAction::None // Simplified for now
            }
            (KeyCode::Char('G'), KeyModifiers::SHIFT) => KeyAction::Move(MotionKind::LastLine),

            // Enter insert mode
            (KeyCode::Char('i'), KeyModifiers::NONE) => KeyAction::EnterInsert,
            (KeyCode::Char('a'), KeyModifiers::NONE) => KeyAction::EnterInsert, // simplified
            (KeyCode::Char('I'), KeyModifiers::SHIFT) => KeyAction::EnterInsert,
            (KeyCode::Char('A'), KeyModifiers::SHIFT) => KeyAction::EnterInsert,
            (KeyCode::Char('o'), KeyModifiers::NONE) => KeyAction::EnterInsert,
            (KeyCode::Char('O'), KeyModifiers::SHIFT) => KeyAction::EnterInsert,

            // Command mode
            (KeyCode::Char(':'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
                self.in_command = true;
                self.command_buffer.clear();
                KeyAction::EnterCommand
            }

            _ => KeyAction::None,
        }
    }

    /// Process keys while in command mode.
    fn process_command_key(&mut self, key: KeyEvent) -> KeyAction {
        match key.code {
            KeyCode::Char(c) => {
                self.command_buffer.push(c);
                KeyAction::CommandInput(self.command_buffer.clone())
            }
            KeyCode::Backspace => {
                self.command_buffer.pop();
                KeyAction::CommandInput(self.command_buffer.clone())
            }
            KeyCode::Enter => {
                let cmd = self.command_buffer.clone();
                self.command_buffer.clear();
                self.in_command = false;
                self.process_command(&cmd)
            }
            KeyCode::Esc => {
                self.command_buffer.clear();
                self.in_command = false;
                KeyAction::ExitInsert
            }
            _ => KeyAction::None,
        }
    }

    /// Process a completed command.
    fn process_command(&self, cmd: &str) -> KeyAction {
        let cmd = cmd.trim();
        match cmd {
            "w" | "write" => KeyAction::Save,
            "q" | "quit" => KeyAction::Quit,
            "q!" | "quit!" => KeyAction::ForceQuit,
            "wq" | "x" => KeyAction::SaveQuit,
            _ => KeyAction::None,
        }
    }

    /// Handle insert mode keys.
    pub fn process_insert_key(&mut self, key: KeyEvent) -> KeyAction {
        match key.code {
            KeyCode::Esc => KeyAction::ExitInsert,
            KeyCode::Char(c) => KeyAction::InsertChar(c),
            KeyCode::Enter => KeyAction::InsertNewline,
            KeyCode::Backspace => KeyAction::Backspace,
            KeyCode::Delete => KeyAction::DeleteChar,
            _ => KeyAction::None,
        }
    }

    /// Check if currently in command mode.
    pub fn in_command_mode(&self) -> bool {
        self.in_command
    }

    /// Get current command buffer.
    pub fn command_buffer(&self) -> &str {
        &self.command_buffer
    }
}

impl Default for InputHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_input_handler_new() {
        let handler = InputHandler::new();
        assert!(!handler.in_command_mode());
        assert_eq!(handler.command_buffer(), "");
    }

    #[test]
    fn test_motion_kind_debug() {
        let kind = MotionKind::Left;
        let _ = format!("{:?}", kind);
    }
}
