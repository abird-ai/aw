//! Native browser handoff. Only the dedicated OAuth callback supplies a link.
use super::{
    palette::menu,
    terminal_session::{Surface, TerminalSession},
    theme::{palette_for, Palette},
};
use aw::{config::UiConfig, Error, Result};
use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::{
    backend::CrosstermBackend, layout::Rect, style::Modifier, text::Line, Frame, Terminal,
};
use std::{future::Future, io, process::Stdio, time::Duration};
use tokio::{
    process::{Child, Command},
    sync::oneshot,
};
use zeroize::Zeroizing;

pub(crate) struct Screen {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
    _session: TerminalSession,
    colors: Palette,
}

impl Screen {
    pub(crate) fn enter(ui: &UiConfig) -> Result<Self> {
        let session = TerminalSession::enter(Surface::Alternate { mouse: true })?;
        let mut screen = Self {
            terminal: Terminal::new(CrosstermBackend::new(io::stdout()))?,
            _session: session,
            colors: palette_for(ui),
        };
        screen.progress("Preparing sign-in…")?;
        Ok(screen)
    }

    pub(crate) fn loading_models(&mut self) -> Result<()> {
        self.progress("Loading models…")
    }

    fn progress(&mut self, message: &'static str) -> Result<()> {
        self.terminal.draw(|frame| {
            draw(frame, self.colors, Page::Progress(message));
        })?;
        Ok(())
    }

    pub(crate) async fn wait<T>(
        &mut self,
        authorize: impl Future<Output = Result<T>>,
        link: oneshot::Receiver<Zeroizing<String>>,
    ) -> Result<bool> {
        // Never treat an already committed connector as an abandoned wait.
        let result = tokio::select! {
            biased;
            result = authorize => result.map(|_| true),
            cancel = self.interact(link) => cancel.map(|()| false),
        };
        // The app can retain the alternate buffer between presenters.
        if !matches!(result, Ok(true)) {
            let _ = self.terminal.clear();
        }
        result
    }

    async fn interact(&mut self, link: oneshot::Receiver<Zeroizing<String>>) -> Result<()> {
        let url = link
            .await
            .map_err(|_| Error::Denied("Sign-in link unavailable"))?;
        if !url.starts_with("https://") || !url.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Denied("Invalid sign-in link"));
        }
        let mut browser = open_browser(&url);
        let mut failed = browser.is_none();
        let mut reveal = None;
        let mut target = Rect::default();
        let mut redraw = true;
        loop {
            if let Some(child) = &mut browser {
                match child.try_wait() {
                    Ok(None) => {}
                    status => {
                        browser = None;
                        failed = !matches!(status, Ok(Some(exit)) if exit.success());
                        redraw |= failed;
                    }
                }
            }
            if redraw {
                self.terminal.draw(|frame| {
                    target = match &mut reveal {
                        Some(offset) => {
                            draw_link(frame, self.colors, &url, offset);
                            Rect::default()
                        }
                        None => draw(frame, self.colors, Page::Browser { failed }),
                    };
                })?;
                redraw = false;
            }
            // Drain mouse motion without starving the loopback listener.
            for _ in 0..32 {
                if !event::poll(Duration::ZERO)? {
                    break;
                }
                match event::read()? {
                    Event::Resize(..) => (),
                    input if browser.is_none() && activates(&input, target) => {
                        browser = open_browser(&url);
                        failed = browser.is_none();
                    }
                    Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                        KeyCode::Esc => return Ok(()),
                        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            return Ok(())
                        }
                        KeyCode::Char('l' | 'L') if KeyModifiers::SHIFT.contains(key.modifiers) => {
                            reveal = reveal.is_none().then_some(0);
                        }
                        KeyCode::Up => reveal = reveal.map(|n| n.saturating_sub(1)),
                        KeyCode::Down => reveal = reveal.map(|n| n.saturating_add(1)),
                        _ => continue,
                    },
                    _ => continue,
                }
                redraw = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(32)).await;
        }
    }
}

fn activates(input: &Event, target: Rect) -> bool {
    if target.is_empty() {
        return false;
    }
    match input {
        Event::Key(key) => key.kind == KeyEventKind::Press && key.code == KeyCode::Enter,
        Event::Mouse(mouse) => {
            mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && target.contains((mouse.column, mouse.row).into())
        }
        _ => false,
    }
}

fn open_browser(url: &str) -> Option<Child> {
    let mut command = match std::env::consts::OS {
        "linux" => Command::new("xdg-open"),
        "macos" => Command::new("open"),
        "windows" => {
            let mut command = Command::new("rundll32");
            command.arg("url.dll,FileProtocolHandler");
            command
        }
        _ => return None,
    };
    // Never let the launcher echo a private link or read the presenter's input.
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

enum Page {
    Progress(&'static str),
    Browser { failed: bool },
}

fn draw(frame: &mut Frame<'_>, colors: Palette, page: Page) -> Rect {
    let area = menu::page(frame, colors, 8);
    if area.is_empty() {
        return Rect::default();
    }
    let row = |n| menu::row(area, n);
    let header = area.height >= 3;
    if header {
        let title = if area.width >= 20 {
            "ChatGPT subscription"
        } else {
            "ChatGPT"
        };
        menu::heading(
            frame,
            row(0),
            Line::styled(title, colors.markdown_strong_style()),
            "Sign in",
            colors,
        );
    }
    let top = u16::from(header) + u16::from(area.height >= 6);
    let failed = match page {
        Page::Progress(message) => {
            frame.render_widget(Line::styled(message, colors.user_marker_style()), row(top));
            return Rect::default();
        }
        Page::Browser { failed } => failed,
    };
    let label = match area.width {
        30.. => "Open ChatGPT in your browser",
        15.. => "Open in browser",
        _ => "Open",
    };
    let link = Line::styled(
        label,
        colors
            .user_marker_style()
            .add_modifier(Modifier::UNDERLINED),
    );
    let target = Rect {
        width: row(top).width.min(link.width() as u16),
        ..row(top)
    };
    frame.render_widget(link, target);
    if (23..30).contains(&area.width) {
        let key = Rect::new(area.right() - 5, target.y, 5, 1);
        frame.render_widget(Line::styled("Enter", colors.muted), key);
    }
    if area.height >= 4 {
        let status = top + 1 + u16::from(area.height >= 7);
        let message = if failed {
            Line::styled("Browser unavailable", colors.warning)
        } else {
            Line::styled("Waiting for approval…", colors.text_style())
        };
        frame.render_widget(message, row(status));
        if area.height >= 5 {
            let tip = match (failed, area.width) {
                (true, 46..) => "Press L, then copy the link into your browser.",
                (true, _) => "L shows the link.",
                (false, 48..) => "Return here after sign-in to choose a model.",
                (false, _) => "Next: choose a model.",
            };
            frame.render_widget(Line::styled(tip, colors.muted), row(status + 1));
        }
    }
    if area.height >= 2 {
        let keys: &[(&str, &str)] = match area.width {
            43.. => &[
                ("Enter", "open browser"),
                ("L", "show link"),
                ("Esc", "cancel"),
            ],
            30.. => &[("Enter", "open"), ("L", "link"), ("Esc", "cancel")],
            23.. => &[("L", "show link"), ("Esc", "cancel")],
            _ => &[("L", "link"), ("Esc", "cancel")],
        };
        menu::hints(frame, row(area.height - 1), colors, keys);
    }
    target
}

// Explicit reveal only. Use the full width without indents, ellipses or word breaks
// so terminal selection can recover the exact ASCII link, even on a narrow screen.
fn draw_link(frame: &mut Frame<'_>, colors: Palette, url: &str, offset: &mut usize) {
    let area = frame.area();
    if area.is_empty() {
        return;
    }
    frame.buffer_mut().set_style(area, colors.base_style());
    let width = usize::from(area.width);
    let lines = url.len().div_ceil(width);
    let header = u16::from(area.height >= 3);
    let footer = u16::from(area.height >= 2);
    let height = area.height - header - footer;
    let visible = usize::from(height);
    *offset = (*offset).min(lines.saturating_sub(visible));
    if header != 0 {
        let position = if lines > visible {
            format!("{}–{}/{lines}", *offset + 1, *offset + visible)
        } else {
            "Private one-time link".to_owned()
        };
        let hint = if width < 34 {
            "Shift+drag"
        } else {
            "Shift+drag to select"
        };
        menu::heading(
            frame,
            menu::row(area, 0),
            Line::styled(hint, colors.markdown_strong_style()),
            &position,
            colors,
        );
    }
    for n in 0..height {
        let start = (*offset + usize::from(n)) * width;
        if start >= url.len() {
            break;
        }
        let part = &url[start..url.len().min(start + width)];
        frame.render_widget(
            Line::styled(part, colors.markdown_code_style()),
            menu::row(area, header + n),
        );
    }
    if footer != 0 {
        let keys: &[(&str, &str)] = if lines > visible {
            &[("L", "hide"), ("↑↓", "scroll"), ("Esc", "cancel")]
        } else {
            &[("L", "hide"), ("Esc", "cancel")]
        };
        menu::hints(frame, menu::row(area, area.height - 1), colors, keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, MouseEvent};
    use ratatui::backend::TestBackend;

    #[test]
    fn chatgpt_handoff_replaces_list_and_only_reveals_link_on_request() {
        let colors = super::super::theme::palette(aw::config::ThemeMode::Dark);
        let fixture = "https://signin.invalid/continue?fixture=offline";
        let text = |terminal: &Terminal<TestBackend>| {
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };
        for (width, height) in [(80, 20), (24, 4)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| frame.render_widget(Line::raw("Add connection"), frame.area()))
                .unwrap();
            let mut target = Rect::default();
            terminal
                .draw(|frame| target = draw(frame, colors, Page::Browser { failed: false }))
                .unwrap();
            let screen = text(&terminal);
            assert!(screen.contains("ChatGPT subscription") && screen.contains("L show link"));
            assert!(!screen.contains("Add connection") && !screen.contains("signin.invalid"));
            let cell = &terminal.backend().buffer()[(target.x, target.y)];
            assert_eq!(cell.fg, colors.accent);
            assert!(cell.modifier.contains(Modifier::UNDERLINED));
            let click = |column| {
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    row: target.y,
                    column,
                    modifiers: KeyModifiers::NONE,
                })
            };
            assert!(activates(&click(target.right() - 1), target));
            assert!(!activates(&click(target.right()), target));
            assert!(activates(
                &Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
                target
            ));

            terminal
                .draw(|frame| draw_link(frame, colors, fixture, &mut 0))
                .unwrap();
            assert!(text(&terminal).contains(fixture));
            terminal
                .draw(|frame| {
                    draw(frame, colors, Page::Progress("Loading models…"));
                })
                .unwrap();
            assert!(!text(&terminal).contains("signin.invalid"));
        }
    }
}
