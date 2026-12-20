//! Transient slash-command output. Never part of the conversation or prompt history.
use super::{
    commands::cycle_selection,
    editor::{edit_key, EditMode},
    palette::menu,
    terminal_session::{Surface, TerminalSession},
    theme::{palette_for, Palette},
};
use aw::{config::ThemeMode, Error, Result};
use aw_editor::Editor;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    layout::Rect,
    text::{Line, Span},
    widgets::{Scrollbar, ScrollbarState},
    Frame, Terminal,
};
use std::{
    fmt,
    io::{self, Write},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const MAX_OUTPUT: usize = 256 * 1024;

#[derive(Default)]
pub(crate) struct Feedback {
    fullscreen: bool,
    pending: Output,
}

// Stream both formatting and pretty JSON into the same bounded prefix.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    truncated: bool,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len().min(MAX_OUTPUT - self.bytes.len());
        self.bytes.extend_from_slice(&bytes[..n]);
        self.truncated |= n < bytes.len();
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Feedback {
    pub fn set_fullscreen(&mut self, yes: bool) {
        self.fullscreen = yes;
    }

    pub(crate) fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub fn show_tui_mode(&mut self, mode: aw::config::TuiMode) {
        use aw::config::TuiMode;
        let name = match mode {
            TuiMode::Fullscreen => "fullscreen",
            TuiMode::Compat => "compat",
            TuiMode::Scrollback => "scrollback",
            TuiMode::Inline => "inline",
        };
        self.line(format_args!("TUI: {name} · {}", super::commands::TUI_USAGE));
    }

    pub fn line(&mut self, args: fmt::Arguments<'_>) {
        if !self.fullscreen {
            eprintln!("{args}");
        } else if !self.pending.truncated {
            let _ = writeln!(self.pending, "{args}");
        }
    }

    pub fn json<T: serde::Serialize>(&mut self, value: &T) -> Result<()> {
        if !self.fullscreen {
            let text = serde_json::to_string_pretty(value)
                .map_err(|_| Error::Storage("cannot render JSON"))?;
            writeln!(io::stdout().lock(), "{text}")?;
            return Ok(());
        }
        if self.pending.truncated {
            return Ok(());
        }
        let start = self.pending.bytes.len();
        match serde_json::to_writer_pretty(&mut self.pending, value) {
            Ok(()) => {
                let _ = writeln!(self.pending);
            }
            Err(_) if self.pending.truncated => {}
            Err(_) => {
                self.pending.bytes.truncate(start);
                return Err(Error::Storage("cannot render JSON"));
            }
        }
        Ok(())
    }

    pub fn present(&mut self, theme: ThemeMode) -> Result<Option<String>> {
        let Output { bytes, truncated } = std::mem::take(&mut self.pending);
        if bytes.is_empty() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        let mut text = aw_editor::display(raw.trim_matches('\n'));
        if truncated {
            text.push_str("\n[output truncated]");
        } else if text.trim().is_empty() {
            return Ok(None);
        } else if !text.contains('\n') {
            // Leave room for the Agent inset and a possible second notice row.
            let limit = crossterm::terminal::size().map_or(100, |(cols, _)| {
                (usize::from(cols.saturating_sub(4)) * 2).clamp(16, 100)
            });
            if text.width() <= limit {
                return Ok(Some(text));
            }
        }

        let _session = TerminalSession::enter(Surface::Alternate { mouse: false })?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        let colors = palette_for(&aw::config::UiConfig {
            theme,
            ..Default::default()
        });
        let mut viewer = Viewer {
            text: &text,
            truncated,
            ..Default::default()
        };
        loop {
            terminal.draw(|frame| viewer.draw(frame, colors))?;
            if viewer.handle(event::read()?) {
                return Ok(None);
            }
        }
    }
}

#[derive(Default)]
struct Viewer<'a> {
    text: &'a str,
    truncated: bool,
    // Byte offsets into the displayed text; search spans survive soft wraps.
    rows: Vec<usize>,
    width: usize,
    height: usize,
    top: usize,
    finding: bool,
    query: Editor,
    hits: Vec<usize>,
    selected: usize,
}

impl Viewer<'_> {
    fn row_at(&self, offset: usize) -> usize {
        self.rows
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    fn reflow(&mut self, width: usize) {
        if self.width == width {
            return;
        }
        let anchor = self.rows.get(self.top).copied().unwrap_or(0);
        self.width = width;
        self.rows.clear();
        self.rows.push(0);
        let mut used = 0;
        let mut space = None;
        for (at, g) in self.text.grapheme_indices(true) {
            if g == "\n" {
                self.rows.push(at + 1);
                used = 0;
                space = None;
                continue;
            }
            let cells = g.width();
            if used > 0 && used + cells > width {
                // Prefer a nearby word boundary, but never drop indentation or long IDs.
                let (next, consumed) = space.take().unwrap_or((at, used));
                self.rows.push(next);
                used -= consumed;
            }
            used += cells;
            if g == " " && used > width / 2 {
                space = Some((at + 1, used));
            }
        }
        self.top = self.row_at(anchor);
    }

    fn search(&mut self) {
        self.hits.clear();
        self.selected = 0;
        if !self.query.is_empty() {
            // ASCII folding preserves byte offsets even in mixed Unicode output.
            let query = self.query.text().to_ascii_lowercase();
            self.hits.extend(
                self.text
                    .to_ascii_lowercase()
                    .match_indices(&query)
                    .map(|(at, _)| at),
            );
            let start = self.rows.get(self.top).copied().unwrap_or(0);
            let next = self.hits.partition_point(|&hit| hit < start);
            if next < self.hits.len() {
                self.selected = next;
            }
            self.reveal();
        }
    }

    fn step(&mut self, forward: bool) {
        self.selected = cycle_selection(self.selected, self.hits.len(), forward);
        self.reveal();
    }

    fn reveal(&mut self) {
        if let Some(&at) = self.hits.get(self.selected) {
            self.top = self.row_at(at).saturating_sub(self.height / 3);
        }
    }

    /// True returns to the existing Agent prompt. Paste is never a command.
    fn handle(&mut self, event: Event) -> bool {
        let key = match event {
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                key
            }
            Event::Paste(text) if self.finding => {
                if self
                    .query
                    .insert(&text.replace(['\n', '\r', '\t'], " "))
                    .is_ok()
                {
                    self.search();
                }
                return false;
            }
            _ => return false,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let page = self.height.saturating_sub(1).max(1);
        match key.code {
            KeyCode::Char('c') if ctrl => return true,
            KeyCode::PageUp => self.top = self.top.saturating_sub(page),
            KeyCode::PageDown => self.top += page,
            KeyCode::Esc if self.finding => {
                self.finding = false;
                self.query.clear();
                self.hits.clear();
            }
            KeyCode::Enter if self.finding => self.finding = false,
            KeyCode::Up | KeyCode::Down if self.finding => {
                self.step(key.code == KeyCode::Down);
            }
            _ if self.finding => {
                let before = self.query.text().to_owned();
                if edit_key(&mut self.query, key, EditMode::SingleLine).is_ok()
                    && self.query.text() != before
                {
                    self.search();
                }
            }
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => return true,
            KeyCode::Char('/') => self.finding = true,
            KeyCode::Char('f') if ctrl => self.finding = true,
            KeyCode::Char('n') => self.step(true),
            KeyCode::Char('N') => self.step(false),
            KeyCode::Up | KeyCode::Char('k') => self.top = self.top.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.top += 1,
            KeyCode::Char(' ') => self.top += page,
            KeyCode::Home | KeyCode::Char('g') => self.top = 0,
            KeyCode::End | KeyCode::Char('G') => self.top = self.rows.len(),
            _ => {}
        }
        self.top = self.top.min(self.rows.len().saturating_sub(self.height));
        false
    }

    fn line(&self, index: usize, p: Palette) -> Line<'_> {
        let start = self.rows[index];
        let end = self.rows.get(index + 1).copied().unwrap_or(self.text.len());
        let row = self.text[start..end].trim_end_matches('\n');
        if let Some(&hit) = self.hits.get(self.selected) {
            let a = hit.saturating_sub(start);
            let b = (hit + self.query.text().len())
                .saturating_sub(start)
                .min(row.len());
            if a < b {
                return Line::from(vec![
                    Span::raw(&row[..a]),
                    Span::styled(&row[a..b], p.selected_style()),
                    Span::raw(&row[b..]),
                ]);
            }
        }
        if row.starts_with("aw:") {
            return Line::styled(row, p.error_style());
        }
        if let Some(usage) = row.strip_prefix("  /") {
            if let Some(space) = usage.find(' ') {
                let (command, detail) = row.split_at(3 + space);
                return Line::from(vec![Span::styled(command, p.code), Span::raw(detail)]);
            }
        }
        Line::raw(row)
    }

    fn draw(&mut self, frame: &mut Frame<'_>, p: Palette) {
        let area = menu::page(frame, p, u16::MAX);
        if area.is_empty() {
            return;
        }
        let gap = u16::from(area.height >= 9);
        let head = u16::from(area.height >= 3);
        let foot = u16::from(area.height >= 2);
        let body = Rect {
            y: area.y + head + gap,
            height: area.height - head - foot - 2 * gap,
            ..area
        };
        let bar = u16::from(body.width >= 12);
        self.height = usize::from(body.height);
        self.reflow(usize::from(body.width - bar));
        let max = self.rows.len().saturating_sub(self.height);
        self.top = self.top.min(max);
        let end = (self.top + self.height).min(self.rows.len());
        if head > 0 {
            let label = if area.width >= 36 {
                "Command output"
            } else {
                "Output"
            };
            let mut title = Line::styled(label, p.user_marker_style());
            if self.truncated {
                title.push_span(Span::styled("  truncated", p.warning));
            }
            let status = if self.query.is_empty() {
                format!("{}–{} / {}", self.top + 1, end, self.rows.len())
            } else if self.hits.is_empty() {
                "No matches".to_owned()
            } else {
                format!("{} / {} matches", self.selected + 1, self.hits.len())
            };
            menu::heading(frame, menu::row(area, 0), title, &status, p);
        }
        for (rect, index) in body.rows().zip(self.top..end) {
            frame.render_widget(self.line(index, p), rect);
        }
        if max > 0 && bar != 0 {
            let mut state = ScrollbarState::new(max + 1)
                .position(self.top)
                .viewport_content_length(self.height);
            frame.render_stateful_widget(
                Scrollbar::default()
                    .begin_symbol(None)
                    .end_symbol(None)
                    .track_symbol(Some(if p.plain() { "|" } else { "│" }))
                    .thumb_symbol(if p.plain() { "#" } else { "┃" })
                    .track_style(p.faint)
                    .thumb_style(p.accent),
                body,
                &mut state,
            );
        }
        let footer = menu::row(area, area.height - 1);
        if self.finding {
            menu::field(
                frame,
                footer,
                p,
                &self.query,
                "Find in output…   Enter done   Esc clear",
                None,
            );
        } else if foot > 0 {
            menu::hints(
                frame,
                footer,
                p,
                &[
                    ("Esc", "close"),
                    ("/", "find"),
                    ("↑↓", "scroll"),
                    ("PgUp/PgDn", "page"),
                    ("n/N", "next/previous"),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;
    use ratatui::backend::TestBackend;

    #[test]
    fn notice_is_terminal_safe_and_consumed_once() {
        let mut feedback = Feedback::default();
        feedback.set_fullscreen(true);
        feedback.line(format_args!("aw:\x1b\r\n"));
        assert_eq!(
            feedback.present(ThemeMode::Dark).unwrap().as_deref(),
            Some("aw:\\u{1b}")
        );
        assert_eq!(feedback.present(ThemeMode::Dark).unwrap(), None);
    }

    #[test]
    fn diagnostics_and_pretty_json_share_one_limit() {
        let mut feedback = Feedback::default();
        feedback.set_fullscreen(true);
        feedback.line(format_args!("detail"));
        feedback.json(&[1]).unwrap();
        assert_eq!(feedback.pending.bytes, b"detail\n[\n  1\n]\n");
        feedback.json(&"x".repeat(MAX_OUTPUT)).unwrap();
        feedback.line(format_args!("extra"));
        assert!(feedback.pending.truncated);
        assert_eq!(feedback.pending.bytes.len(), MAX_OUTPUT);
    }

    #[test]
    fn find_crosses_wraps_and_scroll_reaches_the_last_row() {
        let mut viewer = Viewer {
            text: "first\nsecond\nthird\nfourth\n界界Needle\nother\nneedle\nlast",
            ..Default::default()
        };
        let mut term = Terminal::new(TestBackend::new(8, 5)).unwrap();
        let p = super::super::theme::palette(ThemeMode::Dark);
        term.draw(|frame| viewer.draw(frame, p)).unwrap();
        let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        viewer.handle(key(KeyCode::Char('/')));
        viewer.handle(Event::Paste("needle".into()));
        assert_eq!(viewer.hits.len(), 2);
        assert!(!viewer.handle(key(KeyCode::Enter)));
        term.draw(|frame| viewer.draw(frame, p)).unwrap();
        let buffer = term.backend().buffer();
        assert_eq!(buffer[(4, 2)].bg, p.selection_background);
        assert_eq!(buffer[(0, 3)].bg, p.selection_background);
        viewer.handle(key(KeyCode::Char('n')));
        assert_eq!(viewer.selected, 1);
        viewer.handle(key(KeyCode::Home));
        viewer.handle(key(KeyCode::End));
        term.draw(|frame| viewer.draw(frame, p)).unwrap();
        let buffer = term.backend().buffer();
        assert_eq!(
            (0..4).map(|x| buffer[(x, 3)].symbol()).collect::<String>(),
            "last"
        );
        assert!(viewer.handle(key(KeyCode::Esc)));
    }
}
