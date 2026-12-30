# Project: a Neovim-inspired modal editor in Rust

## Goal
A fast terminal editor that feels like Neovim for daily editing, with LSP autocomplete.

## Non-goals (for now)
Vimscript, Neovim plugin compatibility, GUI, remote UI. Ask before adding any of these.

## Stack
- `crossterm` (terminal), `ropey` (text buffer)
- `tokio` (async I/O), `lsp-types` (LSP messages)
- `tree-sitter` (highlighting)
Check current crate docs before using an API. Ask before adding other dependencies.

## Architecture
- `core`: buffers, cursor, motions, operators, undo. No terminal or async code.
- `tui`: rendering and input only.
- `lsp`: JSON-RPC client. Never blocks the input loop.
- Keys become commands, and commands act on `core`. Operators compose with motions and text objects; do not hardcode pairs like `dw`.

## Milestones (finish one before starting the next)
1. Open, move, insert, save.
2. Normal, insert and command modes.
3. Operators, motions, text objects, counts.
4. Undo/redo, search, registers, splits.
5. Tree-sitter highlighting.
6. LSP: start `rust-analyzer`, sync document changes, show diagnostics.
7. Autocomplete (below).
8. Go to definition, hover, rename. Then a fuzzy file finder.

## Autocomplete requirements
- Popup menu that appears while typing and on trigger characters such as `.` and `::`.
- `Ctrl-n` / `Ctrl-p` select, `Ctrl-y` accepts, `Ctrl-e` dismisses.
- Sources: LSP first, then words from open buffers and file paths.
- Fuzzy filtering and ranking.
- Apply the server's text edits, including extra edits such as auto-imports.
- Discard stale responses when the buffer has changed.
- Handle UTF-8 vs UTF-16 position offsets correctly.
- Snippets come later.

## How to work
- Plan before coding and wait for my approval.
- One small feature at a time, with tests.
- Before saying a task is done, run `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test`. All must pass.
- Where behaviour is meant to match Neovim, compare against `nvim --headless --clean`.
- Never delete or weaken a test to make it pass.
- No `unwrap()` on file, terminal or LSP input. Always restore the terminal, even on panic.
- After each feature, explain the design in a few lines and suggest a commit message.

## Configuration: one file
- All user settings and shortcuts live in `~/.config/<editor-name>/config.toml`. No folders, modules or plugin files.
- Format:

```toml
[keys.normal]
"space w" = "save"
"space q" = "quit"

[keys.insert]
"ctrl-s" = "save"

[keys.completion]
"ctrl-y" = "accept"
```

- Every action has a name. Default shortcuts are defined through the same action names, and the user's file overrides them. This includes the completion keys above.
- Unknown actions, bad keys or conflicting sequences show a clear error with the line number. The editor still starts with the defaults.
- Provide a command that lists all actions with their current keys, and one that reloads the config without restarting.
- Build the action and keymap layer in milestone 2, so no key is ever hardcoded. Add config file loading at the end of milestone 3.
