# Verification notes

## Baseline observations

At commit 14af1c6, offline cargo tests passed 118 tests with one ignored. Manual TUI exercises covered basic insert, Unicode, movement, search, yank/paste, visual delete, save and quit.

Reported regressions included opening a nonexistent file failing, middle-line deletion followed by undo inserting a misplaced newline, and the viewport remaining at the top after G or search. Insert-session undo removed only the last character after typing XYZ. On four lines, 2j moved to line 3 while 2dd deleted only that line. Regression tests for file creation, line undo, insert grouping and viewport following were added. Operator counts remain a tracked item.

## Manual resource observations

The following measurements were supplied from single real-terminal runs on Darwin arm64. They are not controlled benchmarks.

| Synthetic file | Editor | User CPU | System CPU | Maximum RSS |
| --- | --- | --- | --- | --- |
| 588,895 bytes | rustvim release | 0.01 s | 0.02 s | 4,243,456 bytes |
| 588,895 bytes | Neovim 0.12.6 | 0.04 s | 0.01 s | 13,729,792 bytes |
| 1,000,001 lines, 6,888,900 bytes | rustvim | 0.01 s | 0.02 s | 26,017,792 bytes |
| 1,000,001 lines, 6,888,900 bytes | Neovim 0.12.6 | 0.12 s | 0.05 s | 24,100,864 bytes |

The sequence was open, G, gg, search and quit. Neovim used `-u NONE -i NONE -n`. The baseline rustvim viewport stayed at the top while Neovim followed the match. Rendering, incremental search and available features differed. Wall time includes human dwell. These observations do not establish startup latency, interactive latency or a speed ranking.

## Milestone 2 checkpoint

Locally verified on macOS arm64 with Rust 1.99.0. Formatting, Clippy and the offline test suite passed with 130 tests passed and one ignored terminal test. A PTY smoke test opened a new file, inserted text and saved through the configured space-w mapping. Tests use project-local temporary paths. Dependency trees resolved offline for aarch64-apple-darwin, x86_64-pc-windows-msvc and x86_64-unknown-linux-gnu. Only the macOS target was installed and compiled locally.

The GitHub Actions matrix in .github/workflows/ci.yml runs formatting, Clippy and tests on macOS, Windows and Linux. It has not been run remotely for this checkpoint. Windows and Linux execution, terminal behavior and compilation remain unverified.

The direct dependencies use portable Rust APIs or platform backends supplied by their crates. Crossterm selects terminal backends per OS. Tree-sitter requires a C compiler when building. Windows CRLF cursor and display handling has unit coverage on macOS. The window ID counter uses an atomic instead of unsafe global mutation.

## Independent milestone 2 verification

An independent test run verified the checkpoint on macOS arm64 with an isolated offline locked run. Cargo tests reported 130 passed, 0 failed and 1 ignored. The release build, formatting check and Clippy with warnings denied passed. The test build emitted an unused `Buffer` import warning in the renderer tests, which was subsequently removed. Two additional unused test variables found during the local rerun were used in assertions.

The independent real-terminal checks passed for missing-file creation and save, grouped insert undo/redo, middle-line dd/undo with exact-byte comparison, visual-line yank/put, viewport following G and search on 100,000 lines, keymap listing, save/quit bindings, and reload to a changed binding. These results describe the macOS checkpoint and do not verify Windows or Linux.

The local follow-up reran offline locked formatting, Clippy, tests and the release build on macOS arm64. All passed with 130 tests passed, 0 failed and 1 ignored, with no test-build warnings.

The independent retest also confirmed that reloading a conflicting key prefix produced a line-numbered error and preserved the old mappings. The local follow-up moved `format_key` above the test module and passed formatting, all-targets Clippy with warnings denied, offline locked tests and the offline locked release build on macOS arm64.
