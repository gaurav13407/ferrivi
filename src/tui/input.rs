//! Input handling for key events.

use super::{config::Keymaps, keymap::Keymap};
use crate::core::motion::{
    AroundQuote, AroundWord, Down, EndOfLine, FirstLine, FirstNonWhitespace, InnerQuote, InnerWord,
    LastLine, Left, Motion, Right, StartOfLine, Up, WordBackward, WordEnd, WordForward,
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
    MatchBracket,
    PageDown,
    PageUp,
    // Text objects
    InnerWord,
    AroundWord,
    InnerQuote,
    AroundQuote,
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
            MotionKind::MatchBracket => Box::new(crate::core::find::MatchBracket),
            MotionKind::PageDown => Box::new(crate::core::motion::DownCount(10)),
            MotionKind::PageUp => Box::new(crate::core::motion::UpCount(10)),
            MotionKind::InnerWord => Box::new(InnerWord),
            MotionKind::AroundWord => Box::new(AroundWord),
            MotionKind::InnerQuote => Box::new(InnerQuote),
            MotionKind::AroundQuote => Box::new(AroundQuote),
        }
    }
}

/// Operator kinds for key actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum OperatorKind {
    Delete,
    Change,
    Yank,
}

/// Actions that can be triggered by key presses.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyAction {
    /// Move cursor using a motion.
    Move(MotionKind),
    /// Operator waiting for motion (d, c, y).
    Operator(OperatorKind),
    /// Line-wise operator (dd, cc, yy).
    OperatorLine(OperatorKind),
    /// Enter insert mode.
    EnterInsert,
    /// Enter insert mode after the cursor.
    Append,
    /// Enter insert mode at the first nonblank character.
    InsertFirstNonWhitespace,
    /// Enter insert mode at the end of the line.
    AppendEnd,
    /// Open a line below the cursor.
    OpenBelow,
    /// Open a line above the cursor.
    OpenAbove,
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
    CommandAccept,
    CommandCancel,
    CommandBackspace,
    /// Command input (for command line).
    CommandInput(String),
    /// Enter visual mode (v).
    EnterVisual,
    /// Enter visual line mode (V).
    EnterVisualLine,
    /// Enter visual block mode (Ctrl-v).
    EnterVisualBlock,
    /// Exit visual mode (Esc).
    ExitVisual,
    /// Paste after cursor (p).
    PasteAfter,
    /// Paste before cursor (P).
    PasteBefore,
    /// Undo (u).
    Undo,
    /// Redo (Ctrl-r).
    Redo,
    /// Search forward (/).
    SearchForward,
    /// Search backward (?).
    SearchBackward,
    /// Next search match (n).
    SearchNext,
    /// Previous search match (N).
    SearchPrev,
    /// Clear search highlight.
    SearchClear,
    FileManager,
    SetMark,
    JumpMark(bool),
    SearchWord(bool),
    Plugin(String),
    DeleteChars,
    ReplaceChar,
    JoinLines,
    Find(crate::core::find::FindKind),
    RepeatFind(bool),
    WindowPrefix,
    WindowNext,
    WindowLeft,
    WindowRight,
    WindowUp,
    WindowDown,
    WindowSplit,
    WindowVsplit,
    WindowClose,
    WindowOnly,
    /// No action.
    None,
}

/// Input handler processes key events into actions.
#[allow(dead_code)]
pub struct InputHandler {
    keymap: Keymap,
    insert_keymap: Keymap,
    visual_keymap: Keymap,
    command_keymap: Keymap,
    window_keymap: Keymap,
    /// Buffer for command line input.
    command_buffer: String,
    /// Whether we're in command mode.
    in_command: bool,
    /// Last key pressed (for double-tap detection).
    pending_keys: Vec<(KeyCode, KeyModifiers)>,
}

#[allow(dead_code)]
impl InputHandler {
    /// Create a new input handler.
    pub fn new() -> Self {
        Self {
            keymap: Keymap::default(),
            insert_keymap: Keymap::insert_mode(),
            visual_keymap: Keymap::visual_mode(),
            command_keymap: Keymap::command_mode(),
            window_keymap: Keymap::window_mode(),
            command_buffer: String::new(),
            in_command: false,
            pending_keys: Vec::new(),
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

        Self::resolve_keys(&self.keymap, &mut self.pending_keys, key)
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
        self.insert_keymap
            .resolve(key)
            .unwrap_or_else(|| match key.code {
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
                    KeyAction::InsertChar(c)
                }
                _ => KeyAction::None,
            })
    }

    /// Handle visual mode keys.
    pub fn process_visual_key(&mut self, key: KeyEvent) -> KeyAction {
        Self::resolve_keys(&self.visual_keymap, &mut self.pending_keys, key)
    }

    fn resolve_keys(
        map: &Keymap,
        pending: &mut Vec<(KeyCode, KeyModifiers)>,
        key: KeyEvent,
    ) -> KeyAction {
        let stroke = (key.code, key.modifiers);
        if !pending.is_empty() {
            pending.push(stroke);
            if let Some(action) = map.resolve_sequence(pending) {
                pending.clear();
                return action;
            }
            if map.is_prefix(pending) {
                return KeyAction::None;
            }
            pending.clear();
        }
        let single = map.resolve(key).unwrap_or(KeyAction::None);
        if map.is_prefix(&[stroke]) {
            pending.push(stroke);
            // Operators begin immediately so their motion can follow.
            if !matches!(single, KeyAction::Operator(_)) {
                return KeyAction::None;
            }
        }
        single
    }

    pub fn replace_keymaps(&mut self, maps: Keymaps) {
        self.keymap = maps.normal;
        self.insert_keymap = maps.insert;
        self.visual_keymap = maps.visual;
        self.command_keymap = maps.command;
        self.window_keymap = maps.window;
        self.pending_keys.clear();
    }

    pub fn has_prefix(&self) -> bool {
        !self.pending_keys.is_empty()
    }

    pub fn clear_prefix(&mut self) {
        self.pending_keys.clear();
    }

    pub fn keymap_descriptions(&self) -> Vec<String> {
        Keymaps {
            normal: self.keymap.clone(),
            insert: self.insert_keymap.clone(),
            visual: self.visual_keymap.clone(),
            command: self.command_keymap.clone(),
            window: self.window_keymap.clone(),
        }
        .descriptions()
    }

    pub fn process_window_key(&self, key: KeyEvent) -> KeyAction {
        self.window_keymap.resolve(key).unwrap_or(KeyAction::None)
    }

    /// Resolve command-line editing keys.
    pub fn process_command_line_key(&self, key: KeyEvent) -> KeyAction {
        self.command_keymap
            .resolve(key)
            .unwrap_or_else(|| match key.code {
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
                    KeyAction::CommandInput(c.to_string())
                }
                _ => KeyAction::None,
            })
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
    fn insert_and_visual_bindings_are_independent() {
        let mut handler = InputHandler::new();
        let key = KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL);
        handler
            .insert_keymap
            .bind(key.code, key.modifiers, "exit_insert")
            .unwrap();
        handler
            .visual_keymap
            .bind(key.code, key.modifiers, "exit_visual")
            .unwrap();
        assert_eq!(handler.process_insert_key(key), KeyAction::ExitInsert);
        assert_eq!(handler.process_visual_key(key), KeyAction::ExitVisual);
        assert_eq!(
            handler.process_insert_key(KeyEvent::new(KeyCode::Char('é'), KeyModifiers::NONE)),
            KeyAction::InsertChar('é')
        );
    }

    #[test]
    fn repeated_operators_and_first_line_resolve_as_pairs() {
        let mut handler = InputHandler::new();
        let buffer = Buffer::new();
        let cursor = Cursor::origin();
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        assert_eq!(
            handler.process_key(key('d'), &buffer, &cursor),
            KeyAction::Operator(OperatorKind::Delete)
        );
        assert_eq!(
            handler.process_key(key('d'), &buffer, &cursor),
            KeyAction::OperatorLine(OperatorKind::Delete)
        );
        assert_eq!(
            handler.process_key(key('d'), &buffer, &cursor),
            KeyAction::Operator(OperatorKind::Delete)
        );
        assert_eq!(
            handler.process_key(key('g'), &buffer, &cursor),
            KeyAction::None
        );
        assert_eq!(
            handler.process_key(key('g'), &buffer, &cursor),
            KeyAction::Move(MotionKind::FirstLine)
        );
    }

    #[test]
    fn command_line_resolves_editing_and_text() {
        let handler = InputHandler::new();
        for (code, action) in [
            (KeyCode::Enter, KeyAction::CommandAccept),
            (KeyCode::Esc, KeyAction::CommandCancel),
            (KeyCode::Backspace, KeyAction::CommandBackspace),
            (KeyCode::Char('é'), KeyAction::CommandInput("é".into())),
        ] {
            assert_eq!(
                handler.process_command_line_key(KeyEvent::new(code, KeyModifiers::NONE)),
                action
            );
        }
    }

    #[test]
    fn configured_multi_key_sequences_execute_and_reset() {
        let mut handler = InputHandler::new();
        handler.replace_keymaps(
            Keymaps::parse(
                r#"[keys.normal]
"space w" = "save""#,
            )
            .unwrap(),
        );
        let buffer = Buffer::new();
        let cursor = Cursor::origin();
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        assert_eq!(
            handler.process_key(key(' '), &buffer, &cursor),
            KeyAction::None
        );
        assert_eq!(
            handler.process_key(key('w'), &buffer, &cursor),
            KeyAction::Save
        );
        assert_eq!(
            handler.process_key(key('h'), &buffer, &cursor),
            KeyAction::Move(MotionKind::Left)
        );
    }

    #[test]
    fn test_motion_kind_debug() {
        let kind = MotionKind::Left;
        let _ = format!("{:?}", kind);
    }
}
