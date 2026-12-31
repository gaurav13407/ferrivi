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

The sequence was open, G, gg, search and quit. Neovim used `-u NONE -i NONE -n` (and the first run also specified `--clean`). The baseline rustvim viewport stayed at the top while Neovim followed the match. Rendering, incremental search and available features differed. Wall time includes human dwell. These observations do not establish startup latency, interactive latency or a speed ranking.
