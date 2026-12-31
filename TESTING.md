# Verification notes

## Milestones 9 and 10 local checks

On macOS arm64, offline locked tests passed 182 with 0 failed and 2 ignored. Formatting, all-targets Clippy with warnings denied, and the offline locked release build passed. The ignored Lua API fixture was run separately with the already available LuaJIT runtime and passed. The other ignored test is the terminal renderer test.

Project-local fixtures cover plugin installation, update, removal, keymap registration and conflicts, changed sources and unsafe paths. Editor tests cover marks and whole-word search. Windows and Linux execution and interactive plugin workflows have not been verified for this checkpoint.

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

## Milestone 2 CI result

The user reported GitHub Actions run 52908036066 on commit 2bb32fa succeeded on macos-latest, windows-latest and ubuntu-latest. Windows and Ubuntu logs each reported 130 passed, 0 failed and 1 ignored, with formatting and Clippy passing. This was automated milestone 2 CI only. It did not include interactive TUI testing or verify milestone 3.

## Milestone 3 checkpoint

Local macOS arm64 checks passed offline with locked dependencies. The suite reported 147 passed, 0 failed and 1 ignored, and formatting, all-targets Clippy with warnings denied and the release build passed.

Project-local PTY runs compared saved bytes with headless Neovim using `-u NONE -i NONE -n`. Comparisons covered counted line and word operators, text objects, find/till, line motions, joins, replacements and changes. Initial comparisons exposed boundary issues with dG and 2dk and selection of the next pair. These cases passed after correction. Windows and Linux milestone 3 compilation and runtime await CI.

## Independent milestone 3 verification and EOF follow-up

The independent macOS arm64 run passed 147 tests with 1 ignored, an offline locked release build, formatting and all-targets Clippy with warnings denied. Real-terminal saved bytes matched Neovim 0.12.6 for 2dd with undo/redo, 2d2w, dG, jj2dk, 2yyP, 2cc, nested fbdi(, Escape count cancellation, Unicode wdw, 3J, 3rZ and 3x.

The independent run also found that a huge j count reached line five safely, but subsequent 99dd deleted that line while Neovim G99dd retained all five lines. Local Neovim comparisons showed counted dd, cc and yy at the last logical line leave the buffer and register unchanged. Starting before the last line clips an oversized count to the remaining lines. A trailing newline does not create an additional logical line for this operation. Regression tests cover all three operators, terminated and unterminated files, clipping, register and mode preservation, and undo/redo.

These follow-up checks are local to macOS arm64. Milestone 3 Windows and Linux execution remains unverified pending CI.

After the EOF fix, local macOS arm64 offline locked tests passed 151 with 0 failed and 1 ignored. Formatting, all-targets Clippy with warnings denied and the release build also passed. These results do not establish Windows or Linux compatibility for milestone 3.

## Final independent milestone 3 retest

The independent macOS arm64 retest passed formatting, all-targets Clippy with warnings denied, offline locked tests (151 passed, 0 failed, 1 ignored) and the release build. The ignored renderer construction test passed separately in a real terminal. Release TUI saved bytes matched Neovim 0.12.6 for G99dd, 2cc with REPLACED, 2yyP, yy then G99yy then P, and 2d2w. G99cc remained in Normal mode and left the buffer unchanged.

Windows and Linux milestone 3 remain unverified pending CI.

## Milestone 4 local verification

On macOS arm64, offline locked tests passed 159 with 0 failed and 1 ignored. Formatting, all-targets Clippy with warnings denied, and the offline locked release build passed. Tests cover saved-state undo/redo, search after edits and undo, Unicode search positions, register selection and rotation, shared split edits and mixed layout resizing and closing. These checks do not verify Windows or Linux execution. Independent verification remains pending.

## Milestone 5 groundwork

On macOS arm64, offline locked tests passed 164 with 0 failed and 1 ignored. Formatting, all-targets Clippy with warnings denied and the release build passed. A project-local PTY smoke test opened a Rust file with color enabled, observed color escape sequences and quit successfully. The active Rust coloring uses the local tokenizer. Unit tests cover UTF-8 edit coordinates, capture mapping, overlap resolution and cache invalidation. The Tree-sitter parser and query adapter still need testing with a linked grammar. Windows and Linux remain unverified.

## Milestone 6 verification

Offline locked tests use an in-memory protocol peer for initialization, incremental synchronization, stale diagnostics and shutdown. Tests also cover framing limits, URI encoding and UTF-16 positions. A macOS arm64 PTY smoke test launched a project-local Python fixture server, displayed its diagnostic and quit cleanly. This does not verify a production language server or Windows/Linux process behavior.

## Milestone 7 verification

On macOS arm64, offline locked tests passed 171 with 1 ignored, along with formatting, all-targets Clippy and the release build. Tests cover ranking, UTF-16 edit conversion, overlap rejection, grouped undo, stale plans and an in-memory LSP completion exchange. A project-local PTY smoke test accepted a buffer completion and saved the expected bytes. Production language-server completion and Windows/Linux execution remain unverified.

## Milestone 8 verification

Offline locked tests cover navigation result formats, UTF-16 rename edits, changed-file rejection, undo, file discovery ranking and an in-memory LSP query. A macOS arm64 PTY test with a project-local fixture server exercised hover, definition, back, rename preview, apply and save. Another exercised fuzzy filtering, opening and returning. Production language servers and Windows/Linux execution remain unverified.

## Terminal usability follow-up

On macOS arm64, a project-local PTY smoke test confirmed block and blinking-bar cursor escape sequences, zero output during idle periods in Normal and Insert modes, and opening the directory browser with Space f. Actual cursor appearance depends on the terminal. Windows and Linux terminal behavior remains unverified.
