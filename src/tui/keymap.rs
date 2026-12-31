//! Named actions and normal-mode key bindings.

use super::input::{KeyAction, MotionKind, OperatorKind};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;

/// A named action can be bound to a key in the normal mode.
#[derive(Debug, Clone)]
pub struct NamedAction {
    pub name: &'static str,
    pub action: KeyAction,
}

/// Default actions are also the vocabulary available to configuration.
pub fn named_actions() -> Vec<NamedAction> {
    use KeyAction::*;
    use MotionKind::*;
    vec![
        ("left", Move(Left)),
        ("right", Move(Right)),
        ("down", Move(Down)),
        ("up", Move(Up)),
        ("word_forward", Move(WordForward)),
        ("word_backward", Move(WordBackward)),
        ("word_end", Move(WordEnd)),
        ("line_start", Move(StartOfLine)),
        ("line_end", Move(EndOfLine)),
        ("first_non_whitespace", Move(FirstNonWhitespace)),
        ("first_line", Move(FirstLine)),
        ("last_line", Move(LastLine)),
        ("delete", Operator(OperatorKind::Delete)),
        ("change", Operator(OperatorKind::Change)),
        ("yank", Operator(OperatorKind::Yank)),
        ("insert", EnterInsert),
        ("append", Append),
        ("insert_first_nonwhitespace", InsertFirstNonWhitespace),
        ("append_end", AppendEnd),
        ("open_below", OpenBelow),
        ("open_above", OpenAbove),
        ("command", EnterCommand),
        ("visual", EnterVisual),
        ("visual_line", EnterVisualLine),
        ("visual_block", EnterVisualBlock),
        ("paste_after", PasteAfter),
        ("paste_before", PasteBefore),
        ("undo", Undo),
        ("redo", Redo),
        ("search_forward", SearchForward),
        ("search_backward", SearchBackward),
        ("search_next", SearchNext),
        ("search_prev", SearchPrev),
        ("save", Save),
        ("quit", Quit),
        ("exit_insert", ExitInsert),
        ("insert_newline", InsertNewline),
        ("backspace", Backspace),
        ("delete_char", DeleteChar),
        ("exit_visual", ExitVisual),
        ("command_accept", CommandAccept),
        ("command_cancel", CommandCancel),
        ("command_backspace", CommandBackspace),
    ]
    .into_iter()
    .map(|(name, action)| NamedAction { name, action })
    .collect()
}

/// A keymap for one mode. Prefix handling remains in the input parser.
#[derive(Debug)]
pub struct Keymap {
    bindings: HashMap<(KeyCode, KeyModifiers), KeyAction>,
    sequences: HashMap<[(KeyCode, KeyModifiers); 2], KeyAction>,
}

impl Default for Keymap {
    fn default() -> Self {
        let mut map = Self {
            bindings: HashMap::new(),
            sequences: HashMap::new(),
        };
        use KeyCode::Char as C;
        use KeyModifiers as M;
        for (key, modifiers, name) in [
            (C('h'), M::NONE, "left"),
            (C('l'), M::NONE, "right"),
            (C('j'), M::NONE, "down"),
            (C('k'), M::NONE, "up"),
            (C('w'), M::NONE, "word_forward"),
            (C('b'), M::NONE, "word_backward"),
            (C('e'), M::NONE, "word_end"),
            (C('0'), M::NONE, "line_start"),
            (C('$'), M::NONE, "line_end"),
            (C('^'), M::NONE, "first_non_whitespace"),
            (C('G'), M::SHIFT, "last_line"),
            (C('d'), M::NONE, "delete"),
            (C('c'), M::NONE, "change"),
            (C('y'), M::NONE, "yank"),
            (C('i'), M::NONE, "insert"),
            (C('a'), M::NONE, "append"),
            (C('I'), M::SHIFT, "insert_first_nonwhitespace"),
            (C('A'), M::SHIFT, "append_end"),
            (C('o'), M::NONE, "open_below"),
            (C('O'), M::SHIFT, "open_above"),
            (C(':'), M::NONE, "command"),
            (C('v'), M::NONE, "visual"),
            (C('V'), M::SHIFT, "visual_line"),
            (C('v'), M::CONTROL, "visual_block"),
            (C('p'), M::NONE, "paste_after"),
            (C('P'), M::SHIFT, "paste_before"),
            (C('u'), M::NONE, "undo"),
            (C('r'), M::CONTROL, "redo"),
            (C('/'), M::NONE, "search_forward"),
            (C('?'), M::NONE, "search_backward"),
            (C('n'), M::NONE, "search_next"),
            (C('N'), M::SHIFT, "search_prev"),
        ] {
            map.bind(key, modifiers, name)
                .expect("default action must exist");
        }
        for (code, action) in [
            (C('d'), KeyAction::OperatorLine(OperatorKind::Delete)),
            (C('c'), KeyAction::OperatorLine(OperatorKind::Change)),
            (C('y'), KeyAction::OperatorLine(OperatorKind::Yank)),
            (C('g'), KeyAction::Move(MotionKind::FirstLine)),
        ] {
            map.sequences
                .insert([(code, M::NONE), (code, M::NONE)], action);
        }
        map
    }
}

impl Keymap {
    pub fn empty() -> Self {
        Self {
            bindings: HashMap::new(),
            sequences: HashMap::new(),
        }
    }

    pub fn insert_mode() -> Self {
        let mut map = Self::empty();
        for (code, name) in [
            (KeyCode::Esc, "exit_insert"),
            (KeyCode::Enter, "insert_newline"),
            (KeyCode::Backspace, "backspace"),
            (KeyCode::Delete, "delete_char"),
        ] {
            map.bind(code, KeyModifiers::NONE, name)
                .expect("default action must exist");
        }
        map
    }

    pub fn command_mode() -> Self {
        let mut map = Self::empty();
        for (code, name) in [
            (KeyCode::Enter, "command_accept"),
            (KeyCode::Esc, "command_cancel"),
            (KeyCode::Backspace, "command_backspace"),
        ] {
            map.bind(code, KeyModifiers::NONE, name)
                .expect("default action must exist");
        }
        map
    }

    pub fn visual_mode() -> Self {
        let mut map = Self::default();
        map.sequences
            .retain(|_, action| matches!(action, KeyAction::Move(_)));
        map.bindings
            .retain(|_, action| matches!(action, KeyAction::Move(_) | KeyAction::Operator(_)));
        for (code, modifiers) in [
            (KeyCode::Esc, KeyModifiers::NONE),
            (KeyCode::Char('v'), KeyModifiers::NONE),
            (KeyCode::Char('V'), KeyModifiers::SHIFT),
        ] {
            map.bind(code, modifiers, "exit_visual")
                .expect("default action must exist");
        }
        map
    }

    /// Bind a named action, returning an error for an unknown name.
    pub fn bind(
        &mut self,
        code: KeyCode,
        modifiers: KeyModifiers,
        name: &str,
    ) -> Result<(), String> {
        let action = named_actions()
            .into_iter()
            .find(|action| action.name == name)
            .ok_or_else(|| format!("Unknown action: {name}"))?;
        self.bindings.insert((code, modifiers), action.action);
        Ok(())
    }

    /// Resolve a two-key binding after the first key has been read.
    pub fn resolve_pair(&self, first: KeyCode, second: KeyEvent) -> Option<KeyAction> {
        self.sequences
            .get(&[(first, KeyModifiers::NONE), (second.code, second.modifiers)])
            .cloned()
    }

    pub fn resolve(&self, key: KeyEvent) -> Option<KeyAction> {
        self.bindings
            .get(&(key.code, key.modifiers))
            .cloned()
            .or_else(|| {
                // Terminals may report Shift for punctuation and uppercase characters.
                if key.modifiers == KeyModifiers::SHIFT {
                    self.bindings.get(&(key.code, KeyModifiers::NONE)).cloned()
                } else {
                    None
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_rebinding() {
        let mut map = Keymap::default();
        let key = KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE);
        assert_eq!(map.resolve(key), Some(KeyAction::Move(MotionKind::Left)));
        map.bind(key.code, key.modifiers, "undo").unwrap();
        assert_eq!(map.resolve(key), Some(KeyAction::Undo));
        assert!(map.bind(key.code, key.modifiers, "missing").is_err());
        assert_eq!(map.resolve(key), Some(KeyAction::Undo));
    }

    #[test]
    fn shifted_punctuation_resolves() {
        let key = KeyEvent::new(KeyCode::Char(':'), KeyModifiers::SHIFT);
        assert_eq!(
            Keymap::default().resolve(key),
            Some(KeyAction::EnterCommand)
        );
    }
}
