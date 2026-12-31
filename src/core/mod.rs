//! Core editor functionality: buffer, cursor, positions, motions, operators.

pub mod buffer;
pub mod cursor;
pub mod edit;
pub mod find;
pub mod highlight;
pub mod insert;
pub mod motion;
pub mod operator;
pub mod position;
pub mod put;
pub mod register;
pub mod text_object;
pub mod undo;
pub mod window;

#[allow(unused_imports)]
pub use buffer::{Buffer, BufferError, Result};
#[allow(unused_imports)]
pub use cursor::Cursor;
#[allow(unused_imports)]
pub use motion::{
    AroundQuote, AroundWord, Down, DownCount, EndOfLine, FirstLine, FirstNonWhitespace, GotoLine,
    InnerQuote, InnerWord, LastLine, Left, Motion, Right, StartOfLine, Up, UpCount, WordBackward,
    WordEnd, WordForward,
};
#[allow(unused_imports)]
pub use operator::{
    Change, ChangeLine, Delete, DeleteLine, Operator, OperatorResult, Yank, YankLine,
};
#[allow(unused_imports)]
pub use position::Position;
#[allow(unused_imports)]
pub use register::{Register, RegisterManager, RegisterType};
#[allow(unused_imports)]
pub use undo::{UndoAction, UndoManager};
#[allow(unused_imports)]
pub use window::{FocusDirection, Layout, Window, WindowManager};
