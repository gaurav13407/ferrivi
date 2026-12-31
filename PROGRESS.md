# Progress

## Verification
- `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` pass.
- Baseline repaired to compile after the split/search changes. Split views share edits through buffer synchronization.
- Git history contains tracked build artifacts. They have been removed from the current index. A pattern scan found no common credential formats in reachable objects. This is not a guarantee that history contains no secrets.

## Milestones
- [x] 1. Open, move, insert, save.
- [x] 2. Modes and keymaps checkpoint. Named bindings for normal, insert, visual, command and window actions; project-local overrides, sequence validation, listing and reload. Independently verified and pushed as 2bb32fa.
- [x] 3. Operators, motions, text objects, counts. Independently verified and pushed as 23a65c0. Counted line operators, composed counts, character edits, word/line/find motions and text objects have regression coverage.
- [x] 4. Undo/redo, search, registers, splits. Local checks passed and checkpoint pushed as 4756dc4.
- [ ] 5. Tree-sitter highlighting. Query engine and rendering groundwork are in place. Rust currently uses a local tokenizer. A linked grammar and integration tests remain pending.
- [x] 6. LSP startup, document synchronization, diagnostics. Local protocol and process smoke checks passed. Real language-server and Windows/Linux verification remain pending.
- [x] 7. Completion popup, sources, ranking, edits, stale response handling and position conversion. Local tests passed. Production language-server and Windows/Linux verification remain pending.
- [x] 8. Definition, hover, rename and fuzzy file finder. Local protocol fixtures and terminal checks passed. Production language-server and Windows/Linux verification remain pending.
- [x] 9. Buffer-local marks, exact and linewise jumps, and whole-word search.
- [x] 10. Local Lua API and VS Code-like plugin manager. See limitations below.

## Next checkpoint

Milestone 5 still needs a linked Tree-sitter grammar and real query integration tests. Fetching the grammar requires approval.

## Release plan

After the checkpoint is tested, validate a distinct crates.io package name. `ferrivi` is tentative. The existing `rustvim` crate belongs to another owner according to the user. Prepare versioned release packaging with an explicit minimal file list and inspect the package contents. Plan an update notification that checks available versions and offers an explicit user-triggered update command. Never install updates silently. No publication, credentials, license selection, commit or push is authorized by this plan.

## Plugin installer plan

Implement the manager in Rust with a project-local fixture source for tests. Provide list, install, update and remove commands through :Plugins, with progress and errors delivered without blocking input. Pin sources to explicit revisions, show the source and request approval before first installation. Keep installed files in the editor's data directory. Store plugin metadata and declared keybindings in the configuration, and add installed plugin bindings to the keymaps file using a validated, atomic update. Detect conflicts before activation and preserve user bindings. Test installation, failure, update, removal and keymap registration against local fixtures without downloading or executing third-party plugins. Lua integration remains a separate milestone item.

## Feature log
- Normal-mode named actions and keymap added. Input resolves defaults through the map; tests cover rebinding and shifted punctuation.
- Implemented i/a/I/A/o/O placement through named actions. Tests cover Unicode columns, opening lines and unterminated buffers. Automatic indentation and grouped insert undo remain unfinished.
- Insert and visual keys now resolve through independent named keymaps. Text entry retains Unicode character fallback. Rebinding tests pass. Command-line bindings and prefix handling remain unfinished.
- Command-line editing keys now use a named keymap with tests. Configuration loading remains pending until milestone 3.
- Default two-key bindings for gg, dd, cc and yy now live in the keymap. General configurable sequences and conflict handling remain pending.

## Regression repair plan
- [x] Open nonexistent paths as new buffers, preserving the save path.
- [x] Fix middle-line undo and group insert sessions, with Unicode coverage.
- [x] Render the viewport around the active cursor and test far-line navigation.
- [x] Implement counted line operators, including the reported 2dd case.
- [x] Complete configurable mode keymaps, listing and reload commands.
- [x] Implement the Rust plugin installer with project-local fixtures and automatic plugin keymap registration.

Manual observations and their limitations are recorded in [TESTING.md](TESTING.md).
- [x] Fix linewise yank/put adding an extra blank line. Put now normalizes line endings and records undo; regression covers V j y P content.

## Milestone 2 verification
- [x] Project-local keymaps.toml overrides and named actions.
- [x] Sequence resolution, prefix conflict errors and line-numbered diagnostics.
- [x] :keymaps listing and :reloadkeys with atomic fallback.
- [x] macOS arm64 offline checks and PTY save smoke test.
- [x] Three-platform CI matrix configured.
- [ ] Windows and Linux CI results await a remote run.
- [ ] Plugin keymap registration belongs to milestone 10.

## Milestone 3 feature log
- Counted operators and motions compose their counts, including doubled line operators and cancellation.
- Operator ranges now support inclusive word ends, complete word/quote/pair text objects, and linewise vertical motions.
- Added counted character deletion/replacement, joining, character find/till and repeat, bracket matching and page motions.
- Exact character replacements preserve undo/redo and line endings. Added editor-level tests and checked selected commands against headless Neovim.
- Local offline locked checks pass. Independent testing found an EOF discrepancy addressed in the follow-up below. Three-platform CI for this milestone remains pending.

## Milestone 3 independent follow-up
- Independent macOS arm64 testing passed 147 tests with 1 ignored, release build, formatting and all-targets Clippy. Terminal comparisons passed the commands listed in TESTING.md, with one counted EOF discrepancy.
- Fixed counted dd, cc and yy at the final logical line to preserve the buffer, register, mode and undo history. Added regression tests for EOF, clipping and undo/redo.
- The independent macOS arm64 retest passed after the EOF fix. Formatting, all-targets Clippy, offline locked tests (151 passed, 1 ignored) and release build passed. The ignored renderer test passed separately in a terminal. Release TUI comparisons confirmed the EOF fix and counted operations as recorded in TESTING.md. Windows and Linux milestone 3 verification remains pending CI.

## Milestone 4 implementation
- Undo/redo reconciles modified state with the last saved buffer contents. Visual changes group deletion and insertion.
- Search refreshes after edits and history traversal. Unicode searches use character positions, including lowercase expansions.
- Register selection supports named and appended registers, numbered registers, small deletes and the black hole register.
- Mixed horizontal and vertical splits retain their layout on resize and close. Views share edits while retaining separate cursors.
- Local macOS arm64 offline checks passed 159 tests with 1 ignored, formatting, all-targets Clippy and the release build. Independent testing and Windows/Linux CI remain pending.

## Milestone 5 groundwork
- Added a Tree-sitter query adapter with UTF-8 edit coordinates, capture mapping and overlap resolution.
- Added cached syntax rendering and an offline Rust tokenizer. Other file types remain plain text without a registered grammar.
- No grammar is linked or registered. The Tree-sitter parsing path has not been exercised against a real grammar.
- Offline macOS arm64 checks passed 164 tests with 1 ignored, formatting, all-targets Clippy and release build. A PTY smoke test confirmed color escape sequences and clean quit for a Rust file with color enabled. Windows and Linux remain unverified.

## Milestone 6 implementation
- Explicit :lspstart and :lspstop manage a local language server without a shell or automatic installation.
- Background JSON-RPC transport negotiates document synchronization, sends open/change/save/close and handles shutdown.
- Diagnostics are listed and navigable, with UTF-16 conversion and version filtering. Unversioned diagnostics cannot be checked for staleness.
- Offline protocol tests and a project-local fixture process passed on macOS arm64. No real language server or Windows/Linux execution has been verified.

## Milestone 7 implementation
- Added an Insert-mode popup with explicit Ctrl-Space requests and debounced automatic requests.
- Ranked nearby buffer words and LSP candidates. Plain-text primary and additional edits are grouped with Insert-mode undo.
- Converted UTF-16 positions to editor offsets, rejected overlapping or invalid edits and discarded stale responses.
- Local offline checks passed on macOS arm64. A PTY smoke test accepted a local completion and saved the expected bytes. Production server and Windows/Linux execution remain unverified.

## Milestone 8 implementation
- Added definition navigation, hover display and a return-location history.
- Added rename previews and explicit application with UTF-16 range validation, workspace bounds and changed-file checks. Other files are written on apply; current-buffer edits remain undoable and require saving.
- Added a background file finder with fuzzy ranking and keyboard selection.
- Local offline checks and fixture-server terminal tests passed on macOS arm64. Production server and Windows/Linux execution remain unverified.

## Terminal usability follow-up
- Normal mode requests a steady block and Insert mode a blinking bar. The status line continues to identify the mode.
- Rendering skips unchanged frames, batches output and clears the screen only when layout or overlay geometry changes.
- Space f and :explore open a directory browser. The file finder remains available through :files.

## Milestones 9 and 10

- Added buffer-local lowercase marks, line and exact-position jumps, and forward/backward whole-word search.
- Added a Rust local plugin manager with explicit revision matching and approval for installation, update and removal. It stages files in the user data directory and updates the managed keymaps block after conflict validation.
- Added a Lua process API for reading the buffer and cursor, displaying messages and inserting text. Plugin edits are discarded if the active buffer, cursor or mode changes before completion.
- Plugins require an existing LuaJIT runtime and execute with user permissions. Only the entry script and manifest are installed. Remote sources, a sandbox and a bundled runtime are not provided.
