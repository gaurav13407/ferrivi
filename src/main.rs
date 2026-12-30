//! rustvim - A Neovim-inspired modal editor in Rust.

mod core;
mod tui;

#[allow(unused_imports)]
use core::*;
#[allow(unused_imports)]
use tui::*;

fn main() -> anyhow::Result<()> {
    println!("rustvim starting...");
    Ok(())
}
