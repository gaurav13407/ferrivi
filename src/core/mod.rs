//! Core editor functionality: buffer, cursor, positions, motions.

pub mod buffer;
pub mod cursor;
pub mod motion;
pub mod position;

#[allow(unused_imports)]
pub use buffer::{Buffer, BufferError, Result};
#[allow(unused_imports)]
pub use cursor::Cursor;
#[allow(unused_imports)]
pub use motion::{
    Down, DownCount, EndOfLine, FirstLine, FirstNonWhitespace, GotoLine, LastLine, Left, Motion,
    Right, StartOfLine, Up, UpCount, WordBackward, WordEnd, WordForward,
};
#[allow(unused_imports)]
pub use position::Position;
