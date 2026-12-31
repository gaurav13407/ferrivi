# rustvim

A Rust terminal editor inspired by Neovim. The current checkpoint covers the modal input and keymap layer. Later milestones remain in progress.

## Run

From the repository root, run `cargo run -- path/to/file`. A missing file opens as a new buffer. Use `:w`, `:q` or `:wq` to save or quit.

## Keymaps

Edit [keymaps.toml](keymaps.toml) in the working directory. The file overrides built-in bindings. Use `:reloadkeys` to apply changes atomically and `:keymaps` to browse current bindings. In the listing, use j/k to scroll and q or Escape to close.

```toml
[keys.normal]
"space w" = "save"

[keys.insert]
"ctrl-s" = "save"

[keys.visual]
"ctrl-x" = "delete"

[keys.command]
"ctrl-c" = "command_cancel"

[keys.window]
"x" = "window_close"
```

Normal and visual mappings support space-separated sequences. Insert, command and window mappings use single strokes. Supported named keys include space, esc, enter, backspace, delete, tab and arrows. Prefix a key with ctrl-, alt- or shift- for modifiers. Use `:keymaps` to discover action names. Invalid actions, duplicate bindings and conflicting prefixes produce a line-numbered error. A failed reload keeps the previous mappings. The parser supports the quoted string and section subset shown here, without TOML escape sequences.

## Language servers

For a file-backed buffer, use `:lspstart executable [arguments]` to start an already available language server. Double quotes group arguments containing spaces. Commands are executed directly without a shell. For example, `:lspstart rust-analyzer` starts that executable if it is on your PATH.

Use `:diagnostics` to list the current document's diagnostics, `:diagnosticnext` and `:diagnosticprev` to navigate, and `:lspstop` to stop the server. The client supports UTF-16 positions and negotiates document synchronization with the server. Unversioned diagnostics cannot be checked for staleness. No server is installed automatically.

## Completion

In Insert mode, completion appears after typing a word prefix of at least two characters or after `.` or `:`. Use Ctrl-Space to request it explicitly. Use Up/Down to select, Tab or Enter to accept, and Escape to leave Insert mode. Candidates come from nearby buffer words and, when supported, the active language server. Plain-text LSP edits and additional edits are supported. Snippet completions are skipped.

## Checks

Run `cargo fmt --check`, `cargo clippy --locked -- -D warnings` and `cargo test --locked`. CI is configured for macOS, Windows and Linux. See [TESTING.md](TESTING.md) for the scope of local verification and [PROGRESS.md](PROGRESS.md) for remaining work.
