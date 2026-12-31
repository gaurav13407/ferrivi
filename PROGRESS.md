# Progress

## Verification
- `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` pass.
- Baseline repaired to compile after the split/search changes. Split views share edits through buffer synchronization.
- Git history contains tracked build artifacts. They have been removed from the current index. A pattern scan found no common credential formats in reachable objects. This is not a guarantee that history contains no secrets.

## Milestones
- [x] 1. Open, move, insert, save: core buffer and terminal loop exist.
- [ ] 2. Normal, insert, command modes: modes exist, but named actions, configurable keymaps and full insertion variants remain incomplete.
- [ ] 3. Operators, motions, text objects, counts: basic implementations and unit tests exist. Count handling, motion semantics and config loading remain incomplete.
- [ ] 4. Undo/redo, search, registers, splits: core implementations exist. Editor integration, undo grouping, search invalidation and split layout need further verification.
- [ ] 5. Tree-sitter highlighting.
- [ ] 6. LSP startup, document synchronization, diagnostics.
- [ ] 7. Completion popup, sources, ranking, edits, stale response handling and position conversion.
- [ ] 8. Definition, hover, rename and fuzzy file finder.
- [ ] 9. Additional Neovim basics.
- [ ] 10. Lua API and plugin manager.

## Next
Complete the named action/keymap layer for milestone 2, then continue in milestone order. Compare supported behavior with headless Neovim where available.
