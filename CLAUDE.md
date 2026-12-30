# Project: a Neovim-inspired modal editor in Rust

## Goal
A terminal editor that looks and behaves like Neovim, run from the shell like `nvim file.rs`.
Default keybindings match Neovim. Build toward parity step by step; the milestones come first.

## Non-goals (for now)
Running existing Neovim plugins, Vimscript, GUI, remote UI.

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

## Milestones (in order)
1. Open, move, insert, save.
2. Normal, insert and command modes.
3. Operators, motions, text objects, counts.
4. Undo/redo, search, registers, splits.
5. Tree-sitter highlighting.
6. LSP: start `rust-analyzer`, sync document changes, show diagnostics.
7. Autocomplete (below).
8. Go to definition, hover, rename. Then a fuzzy file finder.
9. More Neovim basics (below).
10. Lua plugin API with `mlua`, then the plugin manager (below).

## Default keybindings (same as Neovim)
- Move: h j k l, w b e, 0 ^ $, gg G, f F t T ; , %, Ctrl-d Ctrl-u
- Insert: i a I A o O, Esc
- Edit: d c y with motions and text objects, dd cc yy, x r p P J, u, Ctrl-r, `.`
- Visual: v, V, Ctrl-v
- Search: / ? n N * #, `:s` and `:%s`
- Commands: :w :q :wq :q! :e :bn :bp :bd :sp :vsp
- Windows: Ctrl-w with h j k l, s v q
- Marks and macros: m, ', q, @
Also: line and relative numbers, status line, command line. Each key must be tested against Neovim.
The user's config file overrides any of these.

## Plugin manager
- Built in, opened with `:Plugins` in a terminal window inside the editor.
- Plugins are listed in the single config file as Git repos, pinned to a commit.
- Install, update, remove and list, with progress and clear errors. Never block the UI.
- Plugins are Lua and use this editor's own API.
- A plugin is code that runs on the user's machine: show its source and ask before the first install.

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
- Write a short plan before each milestone, then continue without waiting for approval.
- Keep PROGRESS.md with a checklist of every milestone item; update and commit it after each feature.
- When one milestone passes all checks, start the next. If something is blocked, record why in PROGRESS.md and move on to work that does not depend on it.
- One small feature at a time, with tests.
- Before saying a task is done, run `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test`. All must pass.
- Where behaviour is meant to match Neovim, compare against `nvim --headless --clean`.
- Never delete or weaken a test to make it pass.
- No `unwrap()` on file, terminal or LSP input. Always restore the terminal, even on panic.
- After each feature, explain the design in a few lines and suggest a commit message.

## Configuration: one file
- All user settings and shortcuts live in `~/.config/<editor-name>/config.toml`. The user never has to create folders or modules. Installed plugins are downloaded automatically to a data directory.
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

## Name
Ask the user for the editor name before writing any config path.
