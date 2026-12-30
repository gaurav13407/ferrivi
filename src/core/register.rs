//! Register system for yank/delete operations.

use std::collections::HashMap;

/// Register type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum RegisterType {
    /// Unnamed register (default for yank/delete)
    Unnamed,
    /// Numbered registers "0-"9
    Numbered(usize),
    /// Named registers "a-"z
    Named(char),
    /// Black hole register "_
    BlackHole,
    /// Selection registers "+" and "*"
    Plus,
    Star,
}

/// Register content.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Register {
    content: String,
    linewise: bool,
}

impl Register {
    /// Create a new empty register.
    pub fn new() -> Self {
        Self {
            content: String::new(),
            linewise: false,
        }
    }

    /// Create a register with content.
    pub fn with_content(content: String, linewise: bool) -> Self {
        Self { content, linewise }
    }

    /// Get the content.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Check if register is linewise.
    pub fn is_linewise(&self) -> bool {
        self.linewise
    }

    /// Check if register is empty.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }
}

impl Default for Register {
    fn default() -> Self {
        Self::new()
    }
}

/// Register manager.
#[allow(dead_code)]
pub struct RegisterManager {
    registers: HashMap<RegisterType, Register>,
}

#[allow(dead_code)]
impl RegisterManager {
    /// Create a new register manager.
    pub fn new() -> Self {
        Self {
            registers: HashMap::new(),
        }
    }

    /// Get a register by type.
    pub fn get(&self, reg_type: RegisterType) -> Option<&Register> {
        self.registers.get(&reg_type)
    }

    /// Get a mutable reference to a register.
    pub fn get_mut(&mut self, reg_type: RegisterType) -> &mut Register {
        self.registers.entry(reg_type).or_default()
    }

    /// Set register content.
    pub fn set(&mut self, reg_type: RegisterType, content: String, linewise: bool) {
        self.registers
            .insert(reg_type, Register::with_content(content, linewise));
    }

    /// Get unnamed register content.
    pub fn unnamed(&self) -> Option<&Register> {
        self.get(RegisterType::Unnamed)
    }

    /// Set unnamed register.
    pub fn set_unnamed(&mut self, content: String, linewise: bool) {
        self.set(RegisterType::Unnamed, content, linewise);
    }

    /// Get named register by character.
    pub fn get_named(&self, name: char) -> Option<&Register> {
        if name.is_ascii_lowercase() {
            self.get(RegisterType::Named(name))
        } else if name.is_ascii_digit() {
            self.get(RegisterType::Numbered(name as usize - '0' as usize))
        } else {
            None
        }
    }

    /// Set named register.
    pub fn set_named(&mut self, name: char, content: String, linewise: bool) {
        if name.is_ascii_lowercase() {
            self.set(RegisterType::Named(name), content, linewise);
        } else if name.is_ascii_digit() {
            self.set(
                RegisterType::Numbered(name as usize - '0' as usize),
                content,
                linewise,
            );
        }
    }

    /// Shift numbered registers (for delete operations).
    /// Shifts: unnamed -> "0, "0 -> "1, "1 -> "2, ..., "8 -> "9, "9 is lost
    pub fn shift_numbered(&mut self) {
        // Shift "8 -> "9, "7 -> "8, ..., "0 -> "1
        for i in (0..=8).rev() {
            if let Some(reg) = self.registers.remove(&RegisterType::Numbered(i)) {
                self.registers.insert(RegisterType::Numbered(i + 1), reg);
            }
        }
        // "0 gets the previous unnamed
        if let Some(reg) = self.get(RegisterType::Unnamed).cloned() {
            self.registers.insert(RegisterType::Numbered(0), reg);
        }
    }
}

impl Default for RegisterManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_new() {
        let reg = Register::new();
        assert!(reg.is_empty());
        assert!(!reg.is_linewise());
    }

    #[test]
    fn test_register_with_content() {
        let reg = Register::with_content("hello".to_string(), true);
        assert_eq!(reg.content(), "hello");
        assert!(reg.is_linewise());
    }

    #[test]
    fn test_register_manager_new() {
        let mgr = RegisterManager::new();
        assert!(mgr.unnamed().is_none());
    }

    #[test]
    fn test_register_manager_set_get() {
        let mut mgr = RegisterManager::new();
        mgr.set_unnamed("hello".to_string(), false);
        let reg = mgr.unnamed().unwrap();
        assert_eq!(reg.content(), "hello");
    }

    #[test]
    fn test_register_manager_named() {
        let mut mgr = RegisterManager::new();
        mgr.set_named('a', "test".to_string(), false);
        let reg = mgr.get_named('a').unwrap();
        assert_eq!(reg.content(), "test");
    }

    #[test]
    fn test_register_manager_numbered() {
        let mut mgr = RegisterManager::new();
        mgr.set_named('1', "one".to_string(), false);
        let reg = mgr.get_named('1').unwrap();
        assert_eq!(reg.content(), "one");
    }

    #[test]
    fn test_register_shift_numbered() {
        let mut mgr = RegisterManager::new();
        mgr.set_unnamed("first".to_string(), false);
        // Simulate vim: shift before setting new content
        mgr.shift_numbered();
        mgr.set_unnamed("second".to_string(), false);
        mgr.shift_numbered();

        // After second shift: "0" gets current unnamed ("second"), "1" gets previous "0" ("first")
        let reg0 = mgr.get(RegisterType::Numbered(0)).unwrap();
        assert_eq!(reg0.content(), "second");

        let reg1 = mgr.get(RegisterType::Numbered(1)).unwrap();
        assert_eq!(reg1.content(), "first");

        // unnamed should have the second
        let unnamed = mgr.unnamed().unwrap();
        assert_eq!(unnamed.content(), "second");
    }
}
