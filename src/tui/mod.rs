//! Terminal UI: rendering and input handling.

pub mod config;
pub mod input;
pub mod keymap;
pub mod renderer;

#[allow(unused_imports)]
pub use input::{InputHandler, KeyAction};
#[allow(unused_imports)]
pub use renderer::Renderer;
