//! Terminal rendering using crossterm.

use crate::core::{
    highlight::{Kind, Syntax},
    window::{Window, WindowManager},
    Buffer, Cursor,
};
use crossterm::{
    cursor, execute, queue,
    style::{Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use std::hash::{Hash, Hasher};
use std::io::{self, BufWriter, Write};

/// Editor mode for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum Mode {
    Normal,
    Insert,
    Command,
    Visual,
    VisualLine,
    VisualBlock,
}

#[allow(dead_code)]
impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
            Mode::Command => "COMMAND",
            Mode::Visual => "VISUAL",
            Mode::VisualLine => "V-LINE",
            Mode::VisualBlock => "V-BLOCK",
        }
    }
}

/// Renderer handles drawing the editor to the terminal.
#[allow(dead_code)]
pub struct Renderer {
    stdout: BufWriter<io::Stdout>,
    tab_width: usize,
    show_line_numbers: bool,
    terminal_active: bool,
    syntax: Syntax,
    last_frame: Option<u64>,
    last_geometry: Option<u64>,
    last_list: Option<u64>,
    cursor_mode: Option<Mode>,
}

#[allow(dead_code)]
impl Renderer {
    /// Create a new renderer.
    pub fn new() -> io::Result<Self> {
        let mut stdout = io::stdout();
        terminal::enable_raw_mode()?;
        execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(Self {
            stdout: BufWriter::with_capacity(256 * 1024, stdout),
            tab_width: 4,
            show_line_numbers: true,
            terminal_active: true,
            syntax: Syntax::default(),
            last_frame: None,
            last_geometry: None,
            last_list: None,
            cursor_mode: None,
        })
    }

    #[cfg(test)]
    pub fn for_test() -> Self {
        Self {
            stdout: BufWriter::with_capacity(256 * 1024, io::stdout()),
            tab_width: 4,
            show_line_numbers: true,
            terminal_active: false,
            syntax: Syntax::default(),
            last_frame: None,
            last_geometry: None,
            last_list: None,
            cursor_mode: None,
        }
    }

    /// Set tab width.
    pub fn set_tab_width(&mut self, width: usize) {
        self.tab_width = width;
    }

    /// Toggle line numbers.
    pub fn set_line_numbers(&mut self, show: bool) {
        self.show_line_numbers = show;
    }

    /// Render the buffer, cursor, and status line.
    pub fn render(
        &mut self,
        buffer: &Buffer,
        cursor: &Cursor,
        mode: Mode,
        command: Option<&str>,
        visual_anchor: Option<&Cursor>,
    ) -> io::Result<()> {
        let (width, height) = terminal::size()?;
        let content_height = height.saturating_sub(2); // status line + command line

        // Clear screen
        queue!(self.stdout, Clear(ClearType::All))?;

        // Render buffer lines with visual selection
        self.render_lines(buffer, cursor, content_height as usize, visual_anchor, mode)?;

        // Render status line
        self.render_status_line(buffer, cursor, mode, width, height)?;

        // Render command line if present
        if let Some(cmd) = command {
            self.render_command_line(cmd, width, height)?;
        }

        // Move cursor to correct position
        self.position_cursor(cursor, content_height as usize)?;

        self.stdout.flush()?;
        Ok(())
    }

    /// Render buffer lines with line numbers and visual selection.
    fn render_lines(
        &mut self,
        buffer: &Buffer,
        cursor: &Cursor,
        max_lines: usize,
        visual_anchor: Option<&Cursor>,
        mode: Mode,
    ) -> io::Result<()> {
        let line_count = buffer.len_lines().min(max_lines);
        let line_num_width = if self.show_line_numbers {
            (line_count.max(1)).to_string().len() + 1
        } else {
            0
        };

        // Determine visual selection range if in visual mode
        let visual_range = if matches!(mode, Mode::Visual | Mode::VisualLine | Mode::VisualBlock) {
            visual_anchor.map(|anchor| {
                let start = anchor.position;
                let end = cursor.position;
                // Ensure start <= end
                if start > end {
                    (end, start)
                } else {
                    (start, end)
                }
            })
        } else {
            None
        };

        for row in 0..line_count {
            let line = buffer.line(row).unwrap_or_default();

            // Line number
            if self.show_line_numbers {
                let is_current = row == cursor.position.row;
                let color = if is_current {
                    crossterm::style::Color::Cyan
                } else {
                    crossterm::style::Color::DarkGrey
                };
                queue!(
                    self.stdout,
                    cursor::MoveTo(0, row as u16),
                    SetForegroundColor(color),
                    Print(format!("{:>width$} ", row + 1, width = line_num_width - 1)),
                    ResetColor,
                )?;
            }

            // Line content with visual selection highlighting
            let is_visual = matches!(mode, Mode::Visual | Mode::VisualLine | Mode::VisualBlock);
            let in_selection = visual_range
                .map(|(start, end)| row >= start.row && row <= end.row)
                .unwrap_or(false);

            if is_visual && in_selection {
                // Render with visual selection highlighting
                let line_chars: Vec<char> = line.chars().collect();
                let start_col = if row == visual_range.unwrap().0.row {
                    visual_range.unwrap().0.col
                } else {
                    0
                };
                let end_col = if row == visual_range.unwrap().1.row {
                    visual_range.unwrap().1.col.min(line_chars.len())
                } else {
                    line_chars.len()
                };

                // Render before selection
                if start_col > 0 {
                    let before: String = line_chars[..start_col].iter().collect();
                    queue!(
                        self.stdout,
                        cursor::MoveTo(line_num_width as u16, row as u16),
                        Print(&before),
                    )?;
                }

                // Render selection with reverse video
                if end_col > start_col {
                    let selected: String = line_chars[start_col..end_col].iter().collect();
                    queue!(
                        self.stdout,
                        cursor::MoveTo((line_num_width + start_col) as u16, row as u16),
                        crossterm::style::SetBackgroundColor(crossterm::style::Color::White),
                        crossterm::style::SetForegroundColor(crossterm::style::Color::Black),
                        Print(&selected),
                        ResetColor,
                    )?;
                }

                // Render after selection
                if end_col < line_chars.len() {
                    let after: String = line_chars[end_col..].iter().collect();
                    queue!(
                        self.stdout,
                        cursor::MoveTo((line_num_width + end_col) as u16, row as u16),
                        Print(&after),
                    )?;
                }
            } else {
                // Normal rendering
                queue!(
                    self.stdout,
                    cursor::MoveTo(line_num_width as u16, row as u16),
                    Print(&line),
                )?;
            }
        }

        // Fill remaining lines with ~
        for row in line_count..max_lines {
            if self.show_line_numbers {
                queue!(
                    self.stdout,
                    cursor::MoveTo(0, row as u16),
                    SetForegroundColor(crossterm::style::Color::DarkGrey),
                    Print(format!("{:>width$} ", "~", width = line_num_width - 1)),
                    ResetColor,
                )?;
            } else {
                queue!(
                    self.stdout,
                    cursor::MoveTo(0, row as u16),
                    SetForegroundColor(crossterm::style::Color::DarkGrey),
                    Print("~"),
                    ResetColor,
                )?;
            }
        }

        Ok(())
    }

    /// Render the status line.
    fn render_status_line(
        &mut self,
        buffer: &Buffer,
        cursor: &Cursor,
        mode: Mode,
        width: u16,
        _height: u16,
    ) -> io::Result<()> {
        let status_row = terminal::size()?.1.saturating_sub(2);

        let mode_str = mode.as_str();
        let file_name = buffer
            .file_path()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("[No Name]");
        let modified = if buffer.is_modified() { "[+]" } else { "" };
        let position = format!("{}:{}", cursor.position.row + 1, cursor.position.col + 1);
        let line_info = format!("{}/{}", cursor.position.row + 1, buffer.len_lines());

        let right = clip_to_width(&format!(" {} {} ", position, line_info), width as usize);
        let right_width = unicode_width::UnicodeWidthStr::width(right.as_str());
        let left = clip_to_width(
            &format!(" {} {} {} ", mode_str, file_name, modified),
            (width as usize).saturating_sub(right_width),
        );
        let padding = (width as usize)
            .saturating_sub(unicode_width::UnicodeWidthStr::width(left.as_str()) + right_width);
        let middle = if padding > 0 {
            " ".repeat(padding)
        } else {
            String::new()
        };

        queue!(
            self.stdout,
            cursor::MoveTo(0, status_row),
            Clear(ClearType::CurrentLine),
            crossterm::style::SetBackgroundColor(crossterm::style::Color::DarkGrey),
            crossterm::style::SetForegroundColor(crossterm::style::Color::White),
            Print(&left),
            Print(&middle),
            Print(&right),
            ResetColor,
        )?;

        Ok(())
    }

    /// Render the command line.
    fn render_command_line(&mut self, command: &str, width: u16, height: u16) -> io::Result<()> {
        let cmd_row = height.saturating_sub(1);
        let display = format!(":{}", command);
        let truncated = clip_to_width(&display, width as usize);

        queue!(
            self.stdout,
            cursor::MoveTo(0, cmd_row),
            Clear(ClearType::CurrentLine),
            crossterm::style::SetBackgroundColor(crossterm::style::Color::DarkGrey),
            crossterm::style::SetForegroundColor(crossterm::style::Color::White),
            Print(truncated),
            ResetColor,
        )?;

        Ok(())
    }

    /// Position the terminal cursor at the editor cursor location.
    fn position_cursor(&mut self, cursor: &Cursor, _max_lines: usize) -> io::Result<()> {
        let (_, height) = terminal::size()?;
        let content_height = height.saturating_sub(2) as usize;

        if cursor.position.row < content_height {
            let line_num_width = if self.show_line_numbers {
                (content_height.max(1)).to_string().len() + 1
            } else {
                0
            };

            // Calculate visual column accounting for tabs
            let visual_col = buffer_visual_col(cursor, line_num_width);

            queue!(
                self.stdout,
                cursor::MoveTo(visual_col as u16, cursor.position.row as u16),
                cursor::Show,
            )?;
        } else {
            queue!(self.stdout, cursor::Hide)?;
        }

        Ok(())
    }

    /// Clean up terminal on exit.
    pub fn cleanup(&mut self) -> io::Result<()> {
        if !self.terminal_active {
            return Ok(());
        }
        execute!(
            self.stdout,
            cursor::SetCursorStyle::DefaultUserShape,
            terminal::LeaveAlternateScreen,
            cursor::Show,
            ResetColor,
        )?;
        terminal::disable_raw_mode()?;
        self.terminal_active = false;
        Ok(())
    }

    /// Display the scrollable keymap listing.
    pub fn render_keymap_help(
        &mut self,
        lines: &[String],
        offset: usize,
        height: usize,
    ) -> io::Result<()> {
        self.render_list("j/k scroll  q close", lines, offset, height)
    }

    pub fn render_list(
        &mut self,
        title: &str,
        lines: &[String],
        offset: usize,
        height: usize,
    ) -> io::Result<()> {
        let (width, _) = terminal::size()?;
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (title, lines, offset, width, height).hash(&mut hash);
        let fingerprint = hash.finish();
        if self.last_list == Some(fingerprint) {
            return Ok(());
        }
        self.last_frame = None;
        self.last_geometry = None;
        self.cursor_mode = None;
        queue!(
            self.stdout,
            Clear(ClearType::All),
            cursor::Hide,
            cursor::MoveTo(0, 0),
            Print(clip_to_width(title, width as usize))
        )?;
        for (row, line) in lines
            .iter()
            .skip(offset)
            .take(height.saturating_sub(1))
            .enumerate()
        {
            let line = clip_to_width(line, width as usize);
            queue!(
                self.stdout,
                cursor::MoveTo(0, (row + 1) as u16),
                Print(line)
            )?;
        }
        self.stdout.flush()?;
        self.last_list = Some(fingerprint);
        Ok(())
    }

    /// Render multiple windows.
    pub fn render_windows(
        &mut self,
        windows: &WindowManager,
        mode: Mode,
        command: Option<&str>,
        visual_anchor: Option<&Cursor>,
        size: (usize, usize),
        completion: Option<(&[String], usize)>,
    ) -> io::Result<()> {
        let (width, height) = size;
        let mut geometry = std::collections::hash_map::DefaultHasher::new();
        size.hash(&mut geometry);
        self.show_line_numbers.hash(&mut geometry);
        for window in windows.windows() {
            (window.id, window.position, window.width, window.height).hash(&mut geometry);
        }
        let geometry = geometry.finish();
        let mut frame = std::collections::hash_map::DefaultHasher::new();
        (geometry, mode, command, self.tab_width).hash(&mut frame);
        visual_anchor.map(|cursor| cursor.position).hash(&mut frame);
        completion.hash(&mut frame);
        for window in windows.windows() {
            (
                window.active,
                window.cursor.position,
                window.buffer.revision(),
                window.buffer.is_modified(),
                window.buffer.file_path(),
            )
                .hash(&mut frame);
        }
        let frame = frame.finish();
        if self.last_frame == Some(frame) {
            return Ok(());
        }
        self.last_list = None;
        if let Some(window) = windows.active_window() {
            self.syntax.update(&window.buffer);
        }
        let content_height = height.saturating_sub(2); // status line + command line

        if self.last_geometry != Some(geometry) {
            queue!(self.stdout, Clear(ClearType::All))?;
        }
        if self.cursor_mode != Some(mode) {
            let style = if mode == Mode::Insert {
                cursor::SetCursorStyle::BlinkingBar
            } else {
                cursor::SetCursorStyle::SteadyBlock
            };
            queue!(self.stdout, style)?;
        }

        // Render each window
        for window in windows.windows() {
            self.render_window(window, mode, visual_anchor, content_height, width)?;
        }
        if let (Some(window), Some((labels, selected))) = (windows.active_window(), completion) {
            self.render_completion(window, labels, selected, content_height, width)?;
        }

        // Render status line (for active window)
        if let Some(active_window) = windows.active_window() {
            self.render_status_line(
                active_window.buffer.as_ref(),
                &active_window.cursor,
                mode,
                width as u16,
                height as u16,
            )?;
        }

        // Render command line if present
        if let Some(cmd) = command {
            self.render_command_line(cmd, width as u16, height as u16)?;
        } else if height > 0 {
            queue!(
                self.stdout,
                cursor::MoveTo(0, (height - 1) as u16),
                Clear(ClearType::CurrentLine)
            )?;
        }

        // Position cursor in active window
        if let Some(active_window) = windows.active_window() {
            self.position_cursor_in_window(active_window, content_height)?;
        }

        self.stdout.flush()?;
        self.last_frame = Some(frame);
        self.last_geometry = Some(geometry);
        self.cursor_mode = Some(mode);
        Ok(())
    }

    fn render_completion(
        &mut self,
        window: &Window,
        labels: &[String],
        selected: usize,
        max_rows: usize,
        terminal_width: usize,
    ) -> io::Result<()> {
        let (first, _) = window.visible_range_for_height(window.height);
        let row = window.position.0 + window.cursor.position.row.saturating_sub(first);
        let col = window.position.1
            + (window.buffer.len_lines().to_string().len() + 1)
            + window
                .buffer
                .visual_col(window.cursor.position, self.tab_width.max(1));
        let width = window
            .position
            .1
            .saturating_add(window.width)
            .min(terminal_width)
            .saturating_sub(col);
        if width == 0 || row >= max_rows || labels.is_empty() {
            return Ok(());
        }
        let count = labels.len().min(8).min(max_rows);
        let below = max_rows.saturating_sub(row + 1);
        let (top, count) = if below >= count {
            (row + 1, count)
        } else if row >= count {
            (row - count, count)
        } else {
            (row + 1, below.min(count))
        };
        let start = selected
            .saturating_sub(count.saturating_sub(1))
            .min(labels.len().saturating_sub(count));
        for (index, label) in labels.iter().enumerate().skip(start).take(count) {
            let mut text = String::new();
            let mut used = 0;
            for ch in label.chars().filter(|c| !c.is_control()) {
                let size = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                if used + size > width {
                    break;
                }
                text.push(ch);
                used += size;
            }
            text.push_str(&" ".repeat(width.saturating_sub(used)));
            let background = if index == selected {
                crossterm::style::Color::DarkBlue
            } else {
                crossterm::style::Color::DarkGrey
            };
            queue!(
                self.stdout,
                cursor::MoveTo(col as u16, (top + index - start) as u16),
                crossterm::style::SetBackgroundColor(background),
                SetForegroundColor(crossterm::style::Color::White),
                Print(text),
                ResetColor
            )?;
        }
        Ok(())
    }

    /// Render a single window.
    fn render_window(
        &mut self,
        window: &Window,
        mode: Mode,
        visual_anchor: Option<&Cursor>,
        max_lines: usize,
        term_width: usize,
    ) -> io::Result<()> {
        let buffer = window.buffer.as_ref();
        let cursor = &window.cursor;
        let win_height = window.height.min(max_lines);
        let win_width = window.width;
        let (win_row, win_col) = window.position;

        let (first_line, last_line) = window.visible_range_for_height(win_height);
        let line_count = last_line - first_line;
        let line_num_width = if self.show_line_numbers {
            (buffer.len_lines().to_string().len() + 1).min(win_width)
        } else {
            0
        };
        if win_width == 0 || win_height == 0 {
            return Ok(());
        }
        let visual_range = if matches!(mode, Mode::Visual | Mode::VisualLine | Mode::VisualBlock)
            && window.active
        {
            visual_anchor.map(|anchor| {
                let a = anchor.position;
                let b = cursor.position;
                (a.min(b), a.max(b))
            })
        } else {
            None
        };
        for row in 0..line_count {
            let buffer_row = first_line + row;
            let screen_row = win_row + row;
            if screen_row >= max_lines {
                break;
            }
            if line_num_width > 0 {
                let color = if buffer_row == cursor.position.row && window.active {
                    crossterm::style::Color::Cyan
                } else {
                    crossterm::style::Color::DarkGrey
                };
                let number = format!("{:>width$} ", buffer_row + 1, width = line_num_width - 1);
                let number: String = number
                    .chars()
                    .rev()
                    .take(line_num_width)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                queue!(
                    self.stdout,
                    cursor::MoveTo(win_col as u16, screen_row as u16),
                    SetForegroundColor(color),
                    Print(number),
                    ResetColor
                )?;
            }
            let available = win_width.saturating_sub(line_num_width);
            if available == 0 {
                continue;
            }
            queue!(
                self.stdout,
                cursor::MoveTo((win_col + line_num_width) as u16, screen_row as u16)
            )?;
            let line = buffer.line(buffer_row).unwrap_or_default();
            let mut used = 0;
            let mut runs: Vec<(bool, Option<Kind>, String)> = Vec::new();
            let mut byte = buffer.rope().line_to_byte(buffer_row);
            for (col, ch) in line.chars().enumerate() {
                let width = if ch == '\t' {
                    self.tab_width.max(1) - used % self.tab_width.max(1)
                } else {
                    unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0)
                };
                if used + width > available {
                    break;
                }
                let point = crate::core::Position::new(buffer_row, col);
                let highlighted = visual_range.is_some_and(|(a, b)| {
                    if mode == Mode::VisualLine {
                        a.row <= buffer_row && buffer_row <= b.row
                    } else {
                        a <= point && point <= b
                    }
                });
                let kind = if highlighted {
                    None
                } else {
                    self.syntax.kind_at(byte)
                };
                byte += ch.len_utf8();
                let piece = if ch == '\t' {
                    " ".repeat(width)
                } else {
                    ch.to_string()
                };
                if let Some((state, style, text)) = runs.last_mut() {
                    if *state == highlighted && *style == kind {
                        text.push_str(&piece);
                    } else {
                        runs.push((highlighted, kind, piece));
                    }
                } else {
                    runs.push((highlighted, kind, piece));
                }
                used += width;
            }
            for (highlighted, kind, text) in runs {
                if highlighted {
                    queue!(
                        self.stdout,
                        crossterm::style::SetBackgroundColor(crossterm::style::Color::White),
                        SetForegroundColor(crossterm::style::Color::Black)
                    )?;
                } else if let Some(kind) = kind {
                    let color = match kind {
                        Kind::Comment => crossterm::style::Color::DarkGrey,
                        Kind::String => crossterm::style::Color::Green,
                        Kind::Keyword => crossterm::style::Color::Magenta,
                        Kind::Type => crossterm::style::Color::Cyan,
                        Kind::Function => crossterm::style::Color::Blue,
                        Kind::Number => crossterm::style::Color::Yellow,
                    };
                    queue!(self.stdout, SetForegroundColor(color))?;
                }
                queue!(self.stdout, Print(text), ResetColor)?;
            }
            if used < available {
                queue!(self.stdout, Print(" ".repeat(available - used)))?;
            }
        }

        // Fill remaining lines in window with ~
        for row in line_count..win_height {
            let screen_row = win_row + row;
            if screen_row >= max_lines {
                break;
            }
            if line_num_width > 0 {
                queue!(
                    self.stdout,
                    cursor::MoveTo(win_col as u16, screen_row as u16),
                    SetForegroundColor(crossterm::style::Color::DarkGrey),
                    Print(format!("{:>width$} ", "~", width = line_num_width - 1)),
                    ResetColor,
                )?;
                queue!(
                    self.stdout,
                    Print(" ".repeat(win_width.saturating_sub(line_num_width)))
                )?;
            } else {
                queue!(
                    self.stdout,
                    cursor::MoveTo(win_col as u16, screen_row as u16),
                    SetForegroundColor(crossterm::style::Color::DarkGrey),
                    Print("~"),
                    ResetColor,
                )?;
                queue!(self.stdout, Print(" ".repeat(win_width.saturating_sub(1))))?;
            }
        }

        // Draw window separator if not the last window
        if window.right_separator {
            // Draw a vertical separator for vertical splits
            let sep_col = win_col + win_width;
            if sep_col < term_width {
                for row in win_row..(win_row + win_height).min(max_lines) {
                    queue!(
                        self.stdout,
                        cursor::MoveTo(sep_col as u16, row as u16),
                        SetForegroundColor(crossterm::style::Color::DarkGrey),
                        Print("│"),
                        ResetColor,
                    )?;
                }
            }
        }

        Ok(())
    }

    /// Position the terminal cursor at the editor cursor location in the active window.
    fn position_cursor_in_window(&mut self, window: &Window, max_lines: usize) -> io::Result<()> {
        let cursor = &window.cursor;
        let win_height = window.height.min(max_lines);
        let (win_row, win_col) = window.position;

        let (first_line, last_line) = window.visible_range_for_height(win_height);
        if cursor.position.row >= first_line && cursor.position.row < last_line {
            let line_num_width = if self.show_line_numbers {
                window.buffer.len_lines().to_string().len() + 1
            } else {
                0
            };
            let visual_col = win_col
                + line_num_width.min(window.width.saturating_sub(1))
                + window
                    .buffer
                    .visual_col(cursor.position, self.tab_width.max(1));
            let screen_row = win_row + cursor.position.row - first_line;
            queue!(
                self.stdout,
                cursor::MoveTo(
                    visual_col.min(win_col + window.width.saturating_sub(1)) as u16,
                    screen_row as u16
                ),
                cursor::Show
            )?;
        } else {
            queue!(self.stdout, cursor::Hide)?;
        }

        Ok(())
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new().unwrap()
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

/// Calculate visual column for cursor position.
fn clip_to_width(text: &str, width: usize) -> String {
    let mut used = 0;
    text.chars()
        .filter(|ch| !ch.is_control())
        .take_while(|ch| {
            let next = unicode_width::UnicodeWidthChar::width(*ch).unwrap_or(0);
            if used + next > width {
                return false;
            }
            used += next;
            true
        })
        .collect()
}

/// Calculate visual column for cursor.
fn buffer_visual_col(cursor: &Cursor, line_num_width: usize) -> usize {
    // Simplified: just use logical column for now
    // TODO: Account for tabs and wide characters
    line_num_width + cursor.position.col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_respects_unicode_terminal_width() {
        assert_eq!(clip_to_width("a🙂é", 3), "a🙂");
        assert_eq!(clip_to_width("é\nabc", 2), "éa");
    }

    #[test]
    #[ignore] // Requires a real terminal
    fn test_renderer_new() {
        let renderer = Renderer::new();
        assert!(renderer.is_ok());
    }
}
