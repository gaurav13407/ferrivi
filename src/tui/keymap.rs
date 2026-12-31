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

pub fn resolve_action(name: &str) -> Result<KeyAction, String> {
    if let Some(plugin) = name.strip_prefix("plugin:") {
        if crate::plugins::valid_name(plugin) {
            return Ok(KeyAction::Plugin(plugin.to_owned()));
        }
        return Err("Invalid plugin name".into());
    }
    named_actions()
        .into_iter()
        .find(|action| action.name == name)
        .map(|action| action.action)
        .ok_or_else(|| format!("Unknown action: {name}"))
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
        ("delete_chars", DeleteChars),
        ("replace_char", ReplaceChar),
        ("join_lines", JoinLines),
        ("match_bracket", Move(MatchBracket)),
        ("page_down", Move(PageDown)),
        ("page_up", Move(PageUp)),
        ("find_forward", Find(crate::core::find::FindKind::Forward)),
        ("find_backward", Find(crate::core::find::FindKind::Backward)),
        (
            "till_forward",
            Find(crate::core::find::FindKind::TillForward),
        ),
        (
            "till_backward",
            Find(crate::core::find::FindKind::TillBackward),
        ),
        ("find_repeat", RepeatFind(true)),
        ("find_reverse", RepeatFind(false)),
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
        ("file_manager", FileManager),
        ("set_mark", SetMark),
        ("jump_mark_line", JumpMark(true)),
        ("jump_mark", JumpMark(false)),
        ("search_word", SearchWord(true)),
        ("search_word_back", SearchWord(false)),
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
        ("window", WindowPrefix),
        ("window_next", WindowNext),
        ("window_left", WindowLeft),
        ("window_right", WindowRight),
        ("window_up", WindowUp),
        ("window_down", WindowDown),
        ("window_split", WindowSplit),
        ("window_vsplit", WindowVsplit),
        ("window_close", WindowClose),
        ("window_only", WindowOnly),
    ]
    .into_iter()
    .map(|(name, action)| NamedAction { name, action })
    .collect()
}

/// A keymap for one mode. Prefix handling remains in the input parser.
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: HashMap<(KeyCode, KeyModifiers), KeyAction>,
    sequences: HashMap<Vec<(KeyCode, KeyModifiers)>, KeyAction>,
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
            (C('x'), M::NONE, "delete_chars"),
            (C('r'), M::NONE, "replace_char"),
            (C('J'), M::SHIFT, "join_lines"),
            (C('%'), M::NONE, "match_bracket"),
            (C('f'), M::NONE, "find_forward"),
            (C('F'), M::SHIFT, "find_backward"),
            (C('t'), M::NONE, "till_forward"),
            (C('T'), M::SHIFT, "till_backward"),
            (C(';'), M::NONE, "find_repeat"),
            (C(','), M::NONE, "find_reverse"),
            (C('d'), M::CONTROL, "page_down"),
            (C('u'), M::CONTROL, "page_up"),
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
            (C('w'), M::CONTROL, "window"),
            (C('/'), M::NONE, "search_forward"),
            (C('?'), M::NONE, "search_backward"),
            (C('m'), M::NONE, "set_mark"),
            (C('\''), M::NONE, "jump_mark_line"),
            (C('`'), M::NONE, "jump_mark"),
            (C('*'), M::NONE, "search_word"),
            (C('#'), M::NONE, "search_word_back"),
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
                .insert(vec![(code, M::NONE), (code, M::NONE)], action);
        }
        map.bind_sequence(vec![(C(' '), M::NONE), (C('f'), M::NONE)], "file_manager")
            .expect("default file manager binding must be valid");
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

    pub fn window_mode() -> Self {
        let mut map = Self::empty();
        for (key, name) in [
            ('w', "window_next"),
            ('h', "window_left"),
            ('l', "window_right"),
            ('k', "window_up"),
            ('j', "window_down"),
            ('s', "window_split"),
            ('v', "window_vsplit"),
            ('q', "window_close"),
            ('c', "window_close"),
            ('o', "window_only"),
        ] {
            map.bind(KeyCode::Char(key), KeyModifiers::NONE, name)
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
        map.bindings.retain(|_, action| {
            matches!(
                action,
                KeyAction::Move(_)
                    | KeyAction::Operator(_)
                    | KeyAction::Find(_)
                    | KeyAction::RepeatFind(_)
            )
        });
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
        let action = resolve_action(name)?;
        let stroke = (code, modifiers);
        if self.bindings.get(&stroke) != Some(&action) {
            self.sequences
                .retain(|keys, _| keys.first() != Some(&stroke));
        }
        self.bindings.insert(stroke, action);
        Ok(())
    }

    /// Add a sequence with no ambiguous prefix. Operator prefixes are supported
    /// for the built-in doubled operators.
    pub fn bind_sequence(
        &mut self,
        keys: Vec<(KeyCode, KeyModifiers)>,
        name: &str,
    ) -> Result<(), String> {
        if keys.is_empty() {
            return Err("Empty key sequence".into());
        }
        if keys.len() == 1 {
            if !self.bindings.contains_key(&keys[0])
                && self
                    .sequences
                    .keys()
                    .any(|sequence| sequence.first() == Some(&keys[0]))
            {
                return Err("Key conflicts with an existing sequence".into());
            }
            return self.bind(keys[0].0, keys[0].1, name);
        }
        if self.bindings.contains_key(&keys[0])
            || self.sequences.keys().any(|existing| {
                existing != &keys && (existing.starts_with(&keys) || keys.starts_with(existing))
            })
        {
            return Err("Conflicting key sequence".into());
        }
        let action = resolve_action(name)?;
        self.sequences.insert(keys, action);
        Ok(())
    }

    pub fn conflicts(&self, keys: &[(KeyCode, KeyModifiers)]) -> bool {
        self.bindings.contains_key(&keys[0])
            || self
                .sequences
                .keys()
                .any(|existing| existing.starts_with(keys) || keys.starts_with(existing))
    }

    pub fn resolve_sequence(&self, keys: &[(KeyCode, KeyModifiers)]) -> Option<KeyAction> {
        self.sequences.get(keys).cloned()
    }

    pub fn is_prefix(&self, keys: &[(KeyCode, KeyModifiers)]) -> bool {
        self.sequences
            .keys()
            .any(|sequence| sequence.len() > keys.len() && sequence.starts_with(keys))
    }

    pub fn descriptions(&self) -> Vec<String> {
        let names = named_actions();
        let describe = |keys: Vec<(KeyCode, KeyModifiers)>, action: &KeyAction| {
            let keys = keys
                .into_iter()
                .map(format_key)
                .collect::<Vec<_>>()
                .join(" ");
            let name = names
                .iter()
                .find(|entry| &entry.action == action)
                .map(|entry| entry.name.to_owned())
                .unwrap_or_else(|| match action {
                    KeyAction::Plugin(name) => format!("plugin:{name}"),
                    _ => format!("{action:?}"),
                });
            format!("{keys} = {name}")
        };
        let mut lines: Vec<_> = self
            .bindings
            .iter()
            .map(|(&key, action)| describe(vec![key], action))
            .chain(
                self.sequences
                    .iter()
                    .map(|(keys, action)| describe(keys.clone(), action)),
            )
            .collect();
        lines.sort();
        lines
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

pub fn format_key((code, modifiers): (KeyCode, KeyModifiers)) -> String {
    let key = match code {
        KeyCode::Char(' ') => "space".into(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Enter => "enter".into(),
        other => format!("{other:?}").to_lowercase(),
    };
    if modifiers.contains(KeyModifiers::CONTROL) {
        format!("ctrl-{key}")
    } else if modifiers.contains(KeyModifiers::ALT) {
        format!("alt-{key}")
    } else {
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_manager_shortcut_preserves_find_character() {
        let map = Keymap::default();
        let plain = KeyModifiers::NONE;
        assert_eq!(
            map.resolve(KeyEvent::new(KeyCode::Char('f'), plain)),
            Some(KeyAction::Find(crate::core::find::FindKind::Forward))
        );
        assert_eq!(
            map.resolve_sequence(&[(KeyCode::Char(' '), plain), (KeyCode::Char('f'), plain)]),
            Some(KeyAction::FileManager)
        );
    }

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
