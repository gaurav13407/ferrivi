# Progress

## Verification
- `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` pass.
- Baseline repaired to compile after the split/search changes. Split views share edits through buffer synchronization.
- Git history contains tracked build artifacts. They have been removed from the current index. A pattern scan found no common credential formats in reachable objects. This is not a guarantee that history contains no secrets.

## Milestones
- [x] 1. Open, move, insert, save: core buffer and terminal loop exist.
- [ ] 2. Normal, insert, command modes: named normal-mode actions and default bindings now use a keymap with tested rebinding. Multi-key prefixes, other modes and insertion variants remain incomplete.
- [ ] 3. Operators, motions, text objects, counts: basic implementations and unit tests exist. Count handling, motion semantics and config loading remain incomplete.
- [ ] 4. Undo/redo, search, registers, splits: core implementations exist. Editor integration, undo grouping, search invalidation and split layout need further verification.
- [ ] 5. Tree-sitter highlighting.
- [ ] 6. LSP startup, document synchronization, diagnostics.
- [ ] 7. Completion popup, sources, ranking, edits, stale response handling and position conversion.
- [ ] 8. Definition, hover, rename and fuzzy file finder.
- [ ] 9. Additional Neovim basics.
- [ ] 10. Lua API and plugin manager.

## Next
Extend milestone 2 with insertion variants and keymap support across modes, then continue in milestone order. Compare supported behavior with headless Neovim where available.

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
- [ ] Complete configurable mode keymaps, listing and reload commands.
- [ ] Implement the Rust plugin installer with project-local fixtures and automatic plugin keymap registration.

Manual observations and their limitations are recorded in [TESTING.md](TESTING.md).
- [x] Fix linewise yank/put adding an extra blank line. Put now normalizes line endings and records undo; regression covers V j y P content.
