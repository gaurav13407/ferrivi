# Progress

## Verification
- `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` pass.
- Baseline repaired to compile after the split/search changes. Split views share edits through buffer synchronization.
- Git history contains tracked build artifacts. They have been removed from the current index. A pattern scan found no common credential formats in reachable objects. This is not a guarantee that history contains no secrets.

## Milestones
- [x] 1. Open, move, insert, save.
- [x] 2. Modes and keymaps checkpoint. Named bindings for normal, insert, visual, command and window actions; project-local overrides, sequence validation, listing and reload. Awaiting independent review and user commit/push.
- [ ] 3. Operators, motions, text objects, counts. Counted line operators remain broken, including 2dd. Motion semantics, text objects and count composition need further tests against Neovim.
- [ ] 4. Undo/redo, search, registers, splits. Basic implementations exist; search invalidation, register semantics and mixed split layouts need verification.
- [ ] 5. Tree-sitter highlighting.
- [ ] 6. LSP startup, document synchronization, diagnostics.
- [ ] 7. Completion popup, sources, ranking, edits, stale response handling and position conversion.
- [ ] 8. Definition, hover, rename and fuzzy file finder.
- [ ] 9. Additional Neovim basics.
- [ ] 10. Lua API and VS Code-like plugin manager.

## Next checkpoint

After independent testing and the user's authorized commit and push, begin milestone 3 with counted operators. Cover 2dd, multiplied operator/motion counts and count cancellation. Compare behavior with headless Neovim.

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
- [ ] Implement counted line operators, including the reported 2dd case.
- [x] Complete configurable mode keymaps, listing and reload commands.
- [ ] Implement the Rust plugin installer with project-local fixtures and automatic plugin keymap registration.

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
