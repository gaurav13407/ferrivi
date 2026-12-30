//! Position type representing a cursor location in the buffer.
//! Uses 0-indexed row and column internally.

use std::fmt;

/// A position in the buffer: (row, column), both 0-indexed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[allow(dead_code)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

#[allow(dead_code)]
impl Position {
    /// Create a new position.
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    /// Origin position (0, 0).
    pub const fn origin() -> Self {
        Self::new(0, 0)
    }

    /// Move to a specific row, keeping column.
    pub fn with_row(self, row: usize) -> Self {
        Self::new(row, self.col)
    }

    /// Move to a specific column, keeping row.
    pub fn with_col(self, col: usize) -> Self {
        Self::new(self.row, col)
    }

    /// Saturating addition of rows.
    pub fn saturating_add_rows(self, rows: usize) -> Self {
        Self::new(self.row.saturating_add(rows), self.col)
    }

    /// Saturating subtraction of rows.
    pub fn saturating_sub_rows(self, rows: usize) -> Self {
        Self::new(self.row.saturating_sub(rows), self.col)
    }

    /// Saturating addition of columns.
    pub fn saturating_add_cols(self, cols: usize) -> Self {
        Self::new(self.row, self.col.saturating_add(cols))
    }

    /// Saturating subtraction of columns.
    pub fn saturating_sub_cols(self, cols: usize) -> Self {
        Self::new(self.row, self.col.saturating_sub(cols))
    }
}

#[allow(dead_code)]
impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.row, self.col)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_position_new() {
        let pos = Position::new(5, 10);
        assert_eq!(pos.row, 5);
        assert_eq!(pos.col, 10);
    }

    #[test]
    fn test_position_origin() {
        let pos = Position::origin();
        assert_eq!(pos.row, 0);
        assert_eq!(pos.col, 0);
    }

    #[test]
    fn test_with_row() {
        let pos = Position::new(5, 10).with_row(20);
        assert_eq!(pos.row, 20);
        assert_eq!(pos.col, 10);
    }

    #[test]
    fn test_with_col() {
        let pos = Position::new(5, 10).with_col(30);
        assert_eq!(pos.row, 5);
        assert_eq!(pos.col, 30);
    }

    #[test]
    fn test_saturating_add_rows() {
        let pos = Position::new(5, 10).saturating_add_rows(10);
        assert_eq!(pos.row, 15);
        assert_eq!(pos.col, 10);
    }

    #[test]
    fn test_saturating_sub_rows() {
        let pos = Position::new(5, 10).saturating_sub_rows(3);
        assert_eq!(pos.row, 2);
        assert_eq!(pos.col, 10);
    }

    #[test]
    fn test_saturating_sub_rows_underflow() {
        let pos = Position::new(2, 10).saturating_sub_rows(5);
        assert_eq!(pos.row, 0);
        assert_eq!(pos.col, 10);
    }

    #[test]
    fn test_saturating_add_cols() {
        let pos = Position::new(5, 10).saturating_add_cols(10);
        assert_eq!(pos.row, 5);
        assert_eq!(pos.col, 20);
    }

    #[test]
    fn test_saturating_sub_cols() {
        let pos = Position::new(5, 10).saturating_sub_cols(3);
        assert_eq!(pos.row, 5);
        assert_eq!(pos.col, 7);
    }

    #[test]
    fn test_saturating_sub_cols_underflow() {
        let pos = Position::new(5, 2).saturating_sub_cols(5);
        assert_eq!(pos.row, 5);
        assert_eq!(pos.col, 0);
    }

    #[test]
    fn test_display() {
        let pos = Position::new(5, 10);
        assert_eq!(format!("{}", pos), "(5, 10)");
    }
}
