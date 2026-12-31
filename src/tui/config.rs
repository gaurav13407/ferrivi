//! Project-local keymap configuration. Supports quoted key/action pairs in
//! [keys.normal], [keys.insert], [keys.visual] and [keys.command] sections.

use super::input::KeyAction;
use super::keymap::{named_actions, Keymap};
use crossterm::event::{KeyCode, KeyModifiers};
use std::collections::HashSet;
use std::path::Path;

pub struct Keymaps {
    pub normal: Keymap,
    pub insert: Keymap,
    pub visual: Keymap,
    pub command: Keymap,
    pub window: Keymap,
}

impl Default for Keymaps {
    fn default() -> Self {
        Self {
            normal: Keymap::default(),
            insert: Keymap::insert_mode(),
            visual: Keymap::visual_mode(),
            command: Keymap::command_mode(),
            window: Keymap::window_mode(),
        }
    }
}

impl Keymaps {
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut maps = Self::default();
        let mut section = "";
        let mut seen = HashSet::new();
        for (index, raw) in text.lines().enumerate() {
            let line = raw.trim();
            let result = (|| -> Result<(), String> {
                if line.is_empty() || line.starts_with('#') {
                    return Ok(());
                }
                if line.starts_with('[') {
                    section = line.split('#').next().unwrap_or("").trim();
                    if !matches!(
                        section,
                        "[keys.normal]"
                            | "[keys.insert]"
                            | "[keys.visual]"
                            | "[keys.command]"
                            | "[keys.window]"
                    ) {
                        return Err("Unknown section".into());
                    }
                    return Ok(());
                }
                let (key, rest) = quoted(line)?;
                let rest = rest.trim_start().strip_prefix('=').ok_or("Expected =")?;
                let (action, tail) = quoted(rest.trim_start())?;
                if !tail.trim().is_empty() && !tail.trim_start().starts_with('#') {
                    return Err("Unexpected text after action".into());
                }
                let keys = parse_keys(key)?;
                if !seen.insert((section.to_owned(), keys.clone())) {
                    return Err("Duplicate key sequence".into());
                }
                let map = match section {
                    "[keys.normal]" => &mut maps.normal,
                    "[keys.insert]" => &mut maps.insert,
                    "[keys.visual]" => &mut maps.visual,
                    "[keys.command]" => &mut maps.command,
                    "[keys.window]" => &mut maps.window,
                    _ => return Err("Binding outside a key section".into()),
                };
                if keys.len() > 1
                    && matches!(
                        section,
                        "[keys.insert]" | "[keys.command]" | "[keys.window]"
                    )
                {
                    return Err("Text-entry modes require single-key bindings".into());
                }
                let resolved = named_actions()
                    .into_iter()
                    .find(|entry| entry.name == action)
                    .ok_or_else(|| format!("Unknown action: {action}"))?
                    .action;
                let valid = match section {
                    "[keys.insert]" => matches!(
                        resolved,
                        KeyAction::ExitInsert
                            | KeyAction::InsertNewline
                            | KeyAction::Backspace
                            | KeyAction::DeleteChar
                            | KeyAction::Save
                    ),
                    "[keys.command]" => matches!(
                        resolved,
                        KeyAction::CommandAccept
                            | KeyAction::CommandCancel
                            | KeyAction::CommandBackspace
                    ),
                    "[keys.visual]" => matches!(
                        resolved,
                        KeyAction::Move(_)
                            | KeyAction::Operator(_)
                            | KeyAction::Find(_)
                            | KeyAction::RepeatFind(_)
                            | KeyAction::ExitVisual
                    ),
                    "[keys.window]" => matches!(
                        resolved,
                        KeyAction::WindowNext
                            | KeyAction::WindowLeft
                            | KeyAction::WindowRight
                            | KeyAction::WindowUp
                            | KeyAction::WindowDown
                            | KeyAction::WindowSplit
                            | KeyAction::WindowVsplit
                            | KeyAction::WindowClose
                            | KeyAction::WindowOnly
                    ),
                    "[keys.normal]" => !matches!(
                        resolved,
                        KeyAction::ExitInsert
                            | KeyAction::InsertNewline
                            | KeyAction::Backspace
                            | KeyAction::DeleteChar
                            | KeyAction::ExitVisual
                            | KeyAction::CommandAccept
                            | KeyAction::CommandCancel
                            | KeyAction::CommandBackspace
                            | KeyAction::WindowNext
                            | KeyAction::WindowLeft
                            | KeyAction::WindowRight
                            | KeyAction::WindowUp
                            | KeyAction::WindowDown
                            | KeyAction::WindowSplit
                            | KeyAction::WindowVsplit
                            | KeyAction::WindowClose
                            | KeyAction::WindowOnly
                    ),
                    _ => false,
                };
                if !valid {
                    return Err(format!("Action {action} is unavailable in {section}"));
                }
                map.bind_sequence(keys, action)
            })();
            result.map_err(|error| format!("line {}: {error}", index + 1))?;
        }
        Ok(maps)
    }

    pub fn descriptions(&self) -> Vec<String> {
        let mut result = Vec::new();
        for (mode, map) in [
            ("normal", &self.normal),
            ("insert", &self.insert),
            ("visual", &self.visual),
            ("command", &self.command),
            ("window", &self.window),
        ] {
            result.push(format!("[{mode}]"));
            result.extend(map.descriptions());
        }
        result
    }
}

fn quoted(input: &str) -> Result<(&str, &str), String> {
    let quote = input.chars().next().ok_or("Expected quoted string")?;
    if quote != '"' && quote != '\'' {
        return Err("Expected quoted string".into());
    }
    let rest = &input[quote.len_utf8()..];
    let end = rest.find(quote).ok_or("Unterminated quoted string")?;
    Ok((&rest[..end], &rest[end + quote.len_utf8()..]))
}

fn parse_keys(input: &str) -> Result<Vec<(KeyCode, KeyModifiers)>, String> {
    let mut keys = Vec::new();
    for token in input.split_whitespace() {
        let (name, modifiers) = if let Some(name) = token.strip_prefix("ctrl-") {
            (name, KeyModifiers::CONTROL)
        } else if let Some(name) = token.strip_prefix("alt-") {
            (name, KeyModifiers::ALT)
        } else if let Some(name) = token.strip_prefix("shift-") {
            (name, KeyModifiers::SHIFT)
        } else {
            (token, KeyModifiers::NONE)
        };
        let code = match name {
            "space" => KeyCode::Char(' '),
            "esc" => KeyCode::Esc,
            "enter" => KeyCode::Enter,
            "backspace" => KeyCode::Backspace,
            "delete" => KeyCode::Delete,
            "tab" => KeyCode::Tab,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            _ if name.chars().count() == 1 => {
                KeyCode::Char(name.chars().next().ok_or("Empty key")?)
            }
            _ => return Err(format!("Unknown key: {token}")),
        };
        keys.push((code, modifiers));
    }
    if keys.is_empty() {
        return Err("Empty key sequence".into());
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;
    #[test]
    fn overrides_and_sequences_load() {
        let maps = Keymaps::parse("[keys.normal]\n\"space w\" = \"save\"\n[ keys ]").err();
        assert!(maps.is_some());
        let maps = Keymaps::parse("[keys.normal]\n\"space w\" = \"save\"\n[ keys.insert ]").err();
        assert!(maps.is_some());
        let maps = Keymaps::parse("[keys.normal]\n\"space w\" = \"save\"\n[ keys ]").err();
        assert!(maps.is_some());
        let maps = Keymaps::parse(
            "[keys.normal]\n\"space w\" = \"save\"\n[keys.insert]\n\"ctrl-s\" = \"exit_insert\"",
        )
        .unwrap();
        assert!(maps
            .normal
            .is_prefix(&[(KeyCode::Char(' '), KeyModifiers::NONE)]));
        assert!(maps
            .insert
            .resolve(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
            .is_some());
    }

    #[test]
    fn conflicting_prefix_is_rejected_without_partial_reload() {
        let result = Keymaps::parse(
            r#"[keys.normal]
"space w" = "save"
"space" = "quit""#,
        );
        assert!(result.err().unwrap().contains("line 3"));
    }

    #[test]
    fn errors_include_line_and_reject_duplicates() {
        for text in [
            "[keys.normal]\n\"h\" = \"missing\"",
            "[keys.normal]\n\"h\" = \"left\"\n\"h\" = \"right\"",
            "[keys.normal]\n\"space nonsense\" = \"save\"",
        ] {
            assert!(Keymaps::parse(text).err().unwrap().contains("line "));
        }
    }
}
