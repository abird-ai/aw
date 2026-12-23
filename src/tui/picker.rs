use super::{
    commands::cycle_selection,
    editor::{edit_key, EditMode},
    palette::menu,
    terminal_session::{Surface, TerminalSession},
};
use aw::{Error, Result};
use aw_editor::Editor;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    text::{Line, Span},
    Frame, Terminal,
};
use std::io;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub autonomous: bool,
}

pub fn choose(
    title: &str,
    choices: &[Choice],
    theme: aw::config::ThemeMode,
) -> Result<Option<String>> {
    if choices.is_empty() {
        return Ok(None);
    }
    let _session = TerminalSession::enter(Surface::Alternate { mouse: false })?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut query = Editor::default();
    let mut selected = 0usize;
    let palette = super::theme::palette_for(&aw::config::UiConfig {
        theme,
        ..Default::default()
    });
    loop {
        let filtered = filtered_indices(choices, query.text());
        selected = selected.min(filtered.len().saturating_sub(1));
        terminal.draw(|frame| draw(frame, title, choices, &filtered, selected, &query, palette))?;
        match event::read()? {
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                match key.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Enter => {
                        if let Some(index) = filtered.get(selected).copied() {
                            return Ok(Some(choices[index].id.clone()));
                        }
                    }
                    KeyCode::Up => {
                        selected = cycle_selection(selected, filtered.len(), false);
                    }
                    KeyCode::Down => {
                        selected = cycle_selection(selected, filtered.len(), true);
                    }
                    KeyCode::Char('k') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        selected = cycle_selection(selected, filtered.len(), false);
                    }
                    KeyCode::Char('j') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        selected = cycle_selection(selected, filtered.len(), true);
                    }
                    _ => {
                        edit_key(&mut query, key, EditMode::SingleLine)
                            .map_err(|error| Error::Config(error.to_string()))?;
                        selected = 0;
                    }
                }
            }
            Event::Paste(text) => {
                query
                    .insert(&text)
                    .map_err(|error| Error::Config(error.to_string()))?;
                selected = 0;
            }
            _ => {}
        }
    }
}

/// Match a whole tag, not a title, substring or id prefix.
pub(crate) fn automation_query(query: &str) -> Option<&str> {
    let query = query.trim();
    let tag = query.split_whitespace().next()?;
    tag.eq_ignore_ascii_case("#automation")
        .then(|| query[tag.len()..].trim_start())
}

fn filtered_indices(choices: &[Choice], query: &str) -> Vec<usize> {
    let automation = automation_query(query);
    let query = automation.unwrap_or(query).trim().to_lowercase();
    choices
        .iter()
        .enumerate()
        .filter_map(|(index, choice)| {
            if choice.autonomous != automation.is_some() {
                return None;
            }
            (query.is_empty()
                || choice.label.to_lowercase().contains(&query)
                || choice.detail.to_lowercase().contains(&query)
                || choice.id.to_lowercase().contains(&query))
            .then_some(index)
        })
        .collect()
}

fn draw(
    frame: &mut Frame<'_>,
    title: &str,
    choices: &[Choice],
    filtered: &[usize],
    selected: usize,
    query: &Editor,
    palette: super::theme::Palette,
) {
    let area = menu::page(frame, palette, 9 + choices.len().clamp(3, 14) as u16);
    let count = format!("{} / {} saved", filtered.len(), choices.len());
    let note = filtered.get(selected).map_or("", |&i| {
        if area.width >= 32 {
            choices[i].id.as_str()
        } else {
            choices[i].detail.as_str()
        }
    });
    let list = menu::search_page(
        frame,
        area,
        palette,
        (Line::styled(title, palette.markdown_strong_style()), &count),
        (
            query,
            if choices.iter().any(|c| c.autonomous) {
                "Filter sessions… · #automation for automated work"
            } else {
                "Filter sessions…"
            },
        ),
        note,
        &[
            ("↑↓", "move"),
            ("Enter", "resume"),
            ("Esc", "cancel"),
            ("Type", "to filter"),
        ],
    );
    if filtered.is_empty() {
        frame.render_widget(Line::styled("No matching Sessions", palette.muted), list);
    }
    let visible = menu::window(filtered.len(), selected, list.height);
    for (rect, index) in list.rows().zip(visible) {
        let choice = &choices[filtered[index]];
        let column = if area.width >= 32 { area.width / 2 } else { 0 };
        menu::choice(
            frame,
            rect,
            palette,
            index == selected,
            &choice.label,
            column,
            Span::styled(choice.detail.as_str(), palette.muted),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_resume_page_keeps_filtered_selection_and_its_directory_visible() {
        let choices: Vec<_> = (0..24)
            .map(|i| Choice {
                id: format!("session-{i}"),
                label: format!("Draft {i}"),
                detail: format!("/repo/{i}"),
                autonomous: false,
            })
            .collect();
        let mut query = Editor::default();
        query.set("draft").unwrap();
        let filtered = filtered_indices(&choices, query.text());
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(25, 7)).unwrap();
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    "Resume Session",
                    &choices,
                    &filtered,
                    23,
                    &query,
                    super::super::theme::palette(aw::config::ThemeMode::Dark),
                )
            })
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("› Draft 23"));
        assert!(text.contains("/repo/23"));
    }

    #[test]
    fn filter_matches_title_detail_and_id() {
        let choices = vec![
            Choice {
                id: "s_1".into(),
                label: "Alpha".into(),
                detail: "/repo/main".into(),
                autonomous: false,
            },
            Choice {
                id: "s_2".into(),
                label: "Beta".into(),
                detail: "/other".into(),
                autonomous: false,
            },
            Choice {
                id: "s_3".into(),
                label: "Alpha".into(),
                detail: "/repo/nightly".into(),
                autonomous: true,
            },
        ];
        assert_eq!(filtered_indices(&choices, "alpha"), vec![0]);
        assert_eq!(filtered_indices(&choices, "repo"), vec![0]);
        assert_eq!(filtered_indices(&choices, "s_2"), vec![1]);
        assert_eq!(filtered_indices(&choices, ""), vec![0, 1]);
        assert_eq!(filtered_indices(&choices, "#automation"), vec![2]);
        assert_eq!(filtered_indices(&choices, "#Automation nightly"), vec![2]);
        assert!(filtered_indices(&choices, "#automation main").is_empty());
    }
}
