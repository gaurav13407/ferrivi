# ferrivi

A modal terminal text editor written in Rust, inspired by Neovim. Ferrivi combines familiar editing commands with configurable keymaps, language-server tooling, and local Lua plugins. See [PROGRESS.md](PROGRESS.md) for current limitations and remaining work.

## Install

The proposed release name is ferrivi. Crates.io publication is pending. Build from source for now.

## Run

Run `rustvim path/to/file` after building and installing the current source, or from the repository root run `cargo run --locked -- path/to/file`. A missing file opens as a new buffer. Use `:w`, `:q` or `:wq` to save or quit.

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

## Cursor and file manager

Normal mode uses a steady block cursor. Insert mode requests a blinking bar cursor. Cursor shape and blinking depend on terminal support. The status line also displays the current mode.

Press Space then f in Normal mode, or run `:explore`, to browse the current file's directory. Use j/k or arrow keys to select, Enter or l to open, Backspace or h for the parent, and q or Escape to close. The existing `f` character-search command remains available. To bind the browser directly to `f`, add `"f" = "file_manager"` under `[keys.normal]` in keymaps.toml and run `:reloadkeys`.

## Language servers

For a file-backed buffer, use `:lspstart executable [arguments]` to start an already available language server. Double quotes group arguments containing spaces. Commands are executed directly without a shell. For example, `:lspstart rust-analyzer` starts that executable if it is on your PATH.

Use `:diagnostics` to list the current document's diagnostics, `:diagnosticnext` and `:diagnosticprev` to navigate, and `:lspstop` to stop the server. The client supports UTF-16 positions and negotiates document synchronization with the server. Unversioned diagnostics cannot be checked for staleness. No server is installed automatically.

## Completion

In Insert mode, completion appears after typing a word prefix of at least two characters or after `.` or `:`. Use Ctrl-Space to request it explicitly. Use Up/Down to select, Tab or Enter to accept, and Escape to leave Insert mode. Candidates come from nearby buffer words and, when supported, the active language server. Plain-text LSP edits and additional edits are supported. Snippet completions are skipped.

## Navigation and rename

With a language server started, place the cursor on a symbol and use `:definition` or `:hover`. Use `:back` to return to a previous location. Opening another file requires saving the current buffer first and stops the current server. Restart it for the new file when needed.

Use `:rename new_name` to preview a workspace rename. Close the preview with q, then use `:applyrename` to apply or `:cancelrename` to discard. Applying writes other workspace files immediately. Save the current buffer separately. File operations and edits outside the working directory are unsupported.

Use `:files` to open the fuzzy finder. Type to filter, use Up/Down to select, Enter to open and Escape to close. The finder skips .git, target and node_modules directories and does not follow symlinks.

## Marks and word search

Use `ma` to set a buffer-local mark, `'a` to jump to its line, and `` `a `` to jump to its exact position. `*` and `#` search forward and backward for the whole word under the cursor.

## Local Lua plugins

Create a directory containing `plugin.json` and a Lua entry file. For example:

```json
{"name":"example","revision":"v1","entry":"main.lua","keymaps":["space z"]}
```

The entry can call `ferrivi.message("Hello")`, `ferrivi.get_buffer()`, `ferrivi.get_cursor()` (zero-based row and column), and `ferrivi.insert("text")`. For example, `ferrivi.message(ferrivi.get_buffer())` displays the buffer text.

Use `:Plugins install path/to/directory v1`, review the source, close the listing with q, then run `:Plugins approve` or `:Plugins cancel`. Use `:Plugins list`, `:Plugins update path/to/directory v2`, `:Plugins remove example`, or `:Plugins run example`. Updates and removals also require approval. Installed bindings are added to the working directory's keymaps.toml; conflicts are rejected.

Only the manifest and entry script are copied into the editor's user data directory. Sources are local directories with an explicit matching revision label. Labels are not cryptographic signatures. Running a plugin requires an existing LuaJIT executable on PATH, or set `RUSTVIM_LUA` to its executable path. Scripts run with your user permissions and are not sandboxed. Review scripts before running them. No runtime or plugin is downloaded automatically.

## Checks

Run `cargo fmt --check`, `cargo clippy --locked -- -D warnings` and `cargo test --locked`. CI is configured for macOS, Windows and Linux. See [TESTING.md](TESTING.md) for the scope of local verification and [PROGRESS.md](PROGRESS.md) for remaining work.
