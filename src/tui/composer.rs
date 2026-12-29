use super::{
    agent_chrome::{activity_line, composer_placeholder, truncate_cells},
    commands::{canonical_slash_name, cycle_selection, slash_query},
    completion::Suggestion,
    editor::{edit_key, is_plain_enter, EditMode},
    palette::menu,
    theme::palette_for,
};
use aw::{Error, Result};
use aw_editor::Editor;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};
use std::time::Duration;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub workspace: bool,
    pub editing: bool,
    pub elapsed: Option<Duration>,
    pub slash: bool,
    pub recall: bool,
}

fn inset(area: Rect, ui: &aw::config::UiConfig, workspace: bool) -> Rect {
    let extra = if workspace {
        ui.workspace_editor_padding_x
    } else {
        ui.editor_padding_x
    };
    let margin = (2 + u16::from(extra)).min(area.width.saturating_sub(4) / 2);
    Rect::new(
        area.x + margin,
        area.y,
        area.width - margin * 2,
        area.height,
    )
}

/// Measure soft wraps once, using the same cell geometry as the painted
/// editor. Even a long single paragraph should grow up to five visible rows.
pub struct Draft {
    view: aw_editor::EditorView,
    empty: bool,
}

impl Draft {
    pub fn new(editor: &Editor, area: Rect, ui: &aw::config::UiConfig, workspace: bool) -> Self {
        let width = inset(area, ui, workspace).width;
        let width = if width >= 4 { width - 2 } else { width };
        Self {
            view: editor.view(width, 5),
            empty: editor.is_empty(),
        }
    }

    pub fn rows(&self) -> u16 {
        self.view.lines.len().max(1) as u16
    }
}

/// One live activity row, then the neutral editor with a blank row either side.
/// Focus and hardware cursor ownership remain with the enclosing presenter.
pub fn draw(
    frame: &mut Frame<'_>,
    mut area: Rect,
    draft: Draft,
    ui: &aw::config::UiConfig,
    options: Options,
) -> Option<(u16, u16)> {
    if area.is_empty() {
        return None;
    }
    let p = palette_for(ui);
    if let Some(elapsed) = options.elapsed.filter(|_| area.height >= 2) {
        let row = inset(Rect { height: 1, ..area }, ui, options.workspace);
        frame.render_widget(Paragraph::new(activity_line(row.width, elapsed, p)), row);
        area.y += 1;
        area.height -= 1;
    }
    frame.render_widget(Block::default().style(p.editor_style()), area);
    let mut inner = inset(area, ui, options.workspace);
    if inner.height >= 3 {
        inner.y += 1;
        inner.height -= 2;
    }
    if inner.width >= 4 {
        frame.render_widget(
            Span::styled(p.prompt_marker(), p.user_marker_style()),
            Rect::new(inner.x, inner.y, 2, 1),
        );
        inner.x += 2;
        inner.width -= 2;
    }
    let mut view = draft.view;
    let skip = (view.cursor_y + 1).saturating_sub(inner.height);
    view.cursor_y -= skip;
    let busy = options.elapsed.is_some();
    let muted = Style::default().fg(p.editor_muted);
    let slash_only = view.lines.len() == 1 && view.lines[0] == "/";
    let used = if draft.empty {
        let placeholder = composer_placeholder(inner.width, busy, options.editing);
        let cells = placeholder.width();
        frame.render_widget(Paragraph::new(Span::styled(placeholder, muted)), inner);
        cells
    } else {
        let cells = view.lines.first().map_or(0, |line| line.width());
        let lines = view
            .lines
            .into_iter()
            .skip(usize::from(skip))
            .map(Line::from)
            .collect::<Vec<_>>();
        frame.render_widget(Paragraph::new(lines), inner);
        cells.max(usize::from(view.cursor_x) + 1)
    };
    let hints: &[(&str, &str)] = if options.slash {
        if slash_only && !busy {
            &[("↑↓", "move"), ("Tab", "complete"), ("Esc", "close")]
        } else {
            &[("↑↓", "move"), ("Tab", "complete")]
        }
    } else if !draft.empty || busy {
        &[]
    } else if !options.editing {
        &[("i", "edit"), ("F1", "palette")]
    } else if options.recall {
        &[("↑", "recall")]
    } else if cfg!(feature = "workspace") && !options.workspace {
        &[
            ("/", "commands"),
            ("F1", "palette"),
            ("/sessions", ""),
            ("/center", ""),
            ("/automations", ""),
            ("/files", ""),
            ("/git", ""),
        ]
    } else {
        &[("/", "commands"), ("F1", "palette")]
    };
    let mut hint = Line::default();
    for &(key, label) in hints {
        let key = match (p.plain(), key) {
            (true, "↑↓") => "Up/Down",
            (true, "↑") => "Up",
            _ => key,
        };
        let gap = if hint.spans.is_empty() { "" } else { "   " };
        if used
            + 3
            + hint.width()
            + gap.len()
            + key.width()
            + usize::from(!label.is_empty())
            + label.len()
            > usize::from(inner.width)
        {
            break;
        }
        hint.spans
            .push(Span::styled(format!("{gap}{key}"), p.editor_style()));
        if !label.is_empty() {
            hint.spans.push(Span::styled(format!(" {label}"), muted));
        }
    }
    if !hint.spans.is_empty() {
        let width = hint.width() as u16;
        frame.render_widget(hint, Rect::new(inner.right() - width, inner.y, width, 1));
    }
    Some((inner.x + view.cursor_x, inner.y + view.cursor_y))
}

/// Return the registry offset of the first painted row for mouse hit testing.
pub fn draw_slash(
    frame: &mut Frame<'_>,
    area: Rect,
    matches: &[Suggestion<'_>],
    selected: usize,
    ui: &aw::config::UiConfig,
    workspace: bool,
) -> usize {
    if area.is_empty() || matches.is_empty() {
        return 0;
    }
    let area = inset(area, ui, workspace);
    let width = usize::from(area.width);
    let selected = selected.min(matches.len() - 1);
    let visible = menu::window(matches.len(), selected, area.height);
    let (start, end) = (visible.start, visible.end);
    let p = palette_for(ui);
    let quiet = p.menu_description_style();
    let column = matches[start..end]
        .iter()
        .map(|spec| spec.name.width() + 3)
        .max()
        .unwrap_or_default()
        .max(17);
    for (i, spec) in matches[start..end].iter().enumerate() {
        let active = start + i == selected;
        let label = if spec.command.is_some() {
            format!("/{}", spec.name)
        } else {
            spec.name.to_owned()
        };
        let label_width = label.width();
        // Even a one-row popup should distinguish the viewport from the full list.
        let position = (active && visible.len() < matches.len())
            .then(|| format!(" {}/{} ", selected + 1, matches.len()))
            .filter(|text| width >= 2 + label_width + 1 + text.len());
        let width = width - position.as_ref().map_or(0, |text| text.len() + 1);
        let usage = spec.command.map_or("", |command| {
            command
                .usage
                .split_once(" or ")
                .map_or(command.usage, |(_, form)| form)
        });
        let show_usage =
            active && !usage.is_empty() && usage != label && width >= column + 24 + usage.width();
        let mut row = Line::from(vec![
            Span::styled(
                if !active {
                    "  "
                } else if p.plain() {
                    "> "
                } else {
                    "▸ "
                },
                p.user_marker_style(),
            ),
            Span::styled(
                label,
                if active {
                    p.user_marker_style()
                } else {
                    p.menu_usage_style()
                },
            ),
        ]);
        let more = if position.is_some() {
            ""
        } else if start + i + 1 == end && end < matches.len() {
            if p.plain() {
                "v more"
            } else {
                "↓ more"
            }
        } else if i == 0 && start != 0 {
            if p.plain() {
                "^ more"
            } else {
                "↑ more"
            }
        } else {
            ""
        };
        let mut tail = if width >= column + 20 { more } else { "" };
        if show_usage {
            tail = usage;
        }
        let room =
            width.saturating_sub(2 + column + if tail.is_empty() { 0 } else { 3 + tail.width() });
        if room >= 6 {
            row.spans
                .push(Span::raw(" ".repeat(column.saturating_sub(label_width))));
            let mut description = aw_editor::display(spec.description).replace(['\n', '\r'], " ");
            if description.width() > room {
                description = format!("{}…", truncate_cells(&description, room - 1).trim_end());
            }
            row.spans.push(Span::styled(
                description,
                if active { p.text_style() } else { quiet },
            ));
        }
        if !tail.is_empty() {
            let gap = width.saturating_sub(row.width() + tail.width());
            row.spans.push(Span::raw(" ".repeat(gap)));
            row.spans.push(Span::styled(
                tail,
                if show_usage { p.branch } else { p.code },
            ));
        }
        if let Some(position) = position {
            row.spans.push(Span::raw(
                " ".repeat((width + 1).saturating_sub(row.width())),
            ));
            row.spans
                .push(Span::styled(position, p.menu_selected_style()));
        }
        frame.render_widget(
            Paragraph::new(row),
            Rect::new(area.x, area.y + i as u16, area.width, 1),
        );
    }
    start
}

#[derive(Clone, Debug, Default)]
pub struct Interaction {
    pub selected: usize,
    navigated: bool,
    history_at: Option<usize>,
    scratch: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Handled,
    OpenSettings,
    Submit(String),
    SubmitWhileBusy,
}

impl Interaction {
    pub fn reset_after_external_edit(&mut self) {
        self.selected = 0;
        self.navigated = false;
        self.history_at = None;
    }

    #[cfg(feature = "workspace")]
    pub fn restore_scratch(&mut self, editor: &mut Editor) -> Result<()> {
        self.history(editor, &[], false)?;
        Ok(())
    }

    pub fn handle_live(
        &mut self,
        slash: &[Suggestion<'_>],
        editor: &mut Editor,
        key: KeyEvent,
    ) -> Result<Action> {
        self.handle_key(slash, editor, key, &[], true)
    }

    pub fn handle(
        &mut self,
        slash: &[Suggestion<'_>],
        editor: &mut Editor,
        key: KeyEvent,
        history: &[String],
    ) -> Result<Action> {
        self.handle_key(slash, editor, key, history, false)
    }

    fn handle_key(
        &mut self,
        slash: &[Suggestion<'_>],
        editor: &mut Editor,
        key: KeyEvent,
        history: &[String],
        busy: bool,
    ) -> Result<Action> {
        if !busy
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::SHIFT)
            && matches!(key.code, KeyCode::Char('p') | KeyCode::Char('n'))
        {
            self.history(editor, history, key.code == KeyCode::Char('p'))?;
            self.selected = 0;
            self.navigated = false;
            return Ok(Action::Handled);
        }

        if let Some(item) = slash.get(self.selected.min(slash.len().saturating_sub(1))) {
            match key.code {
                KeyCode::Up | KeyCode::Down => {
                    self.selected =
                        cycle_selection(self.selected, slash.len(), key.code == KeyCode::Down);
                    self.navigated = true;
                    return Ok(Action::Handled);
                }
                KeyCode::Esc => {
                    if editor.text() == "/" {
                        editor.clear();
                    } else if item.command.is_none() && editor.text().ends_with(' ') {
                        editor
                            .set(editor.text().trim_end().to_owned())
                            .map_err(|e| Error::Config(e.to_string()))?;
                    }
                    self.reset_after_external_edit();
                    return Ok(Action::Handled);
                }
                KeyCode::Tab => {
                    editor
                        .set(item.complete(editor.text()))
                        .map_err(|e| Error::Config(e.to_string()))?;
                    self.reset_after_external_edit();
                    return Ok(Action::Handled);
                }
                KeyCode::Enter if !busy && is_plain_enter(&key) => {
                    // Never turn an untouched default or a manually typed ID into
                    // a different model, a provider refresh or a policy change.
                    let choose = match item.command {
                        Some(spec) => {
                            slash_query(editor.text()).and_then(canonical_slash_name)
                                != Some(spec.name)
                        }
                        None => self.navigated,
                    };
                    if choose {
                        let completed = item.complete(editor.text());
                        let more = completed.ends_with(' ');
                        editor
                            .set(completed)
                            .map_err(|e| Error::Config(e.to_string()))?;
                        self.reset_after_external_edit();
                        if more {
                            return Ok(Action::Handled);
                        }
                    }
                }
                _ => {}
            }
        }

        if is_plain_enter(&key) && editor.text().trim() == "/settings" {
            editor.clear();
            self.selected = 0;
            self.history_at = None;
            return Ok(Action::OpenSettings);
        }

        if is_plain_enter(&key) {
            if busy {
                return Ok(Action::SubmitWhileBusy);
            }
            let value = editor.text().to_owned();
            if !value.trim().is_empty() {
                return Ok(Action::Submit(value));
            }
            return Ok(Action::Handled);
        }

        self.navigated = false;
        if !busy && slash.is_empty() {
            match key.code {
                KeyCode::Up if editor.text().contains('\n') => {
                    editor.vertical(false);
                    self.history_at = None;
                    return Ok(Action::Handled);
                }
                KeyCode::Down if editor.text().contains('\n') => {
                    editor.vertical(true);
                    self.history_at = None;
                    return Ok(Action::Handled);
                }
                KeyCode::Up if !history.is_empty() => {
                    self.history(editor, history, true)?;
                    return Ok(Action::Handled);
                }
                KeyCode::Down if self.history_at.is_some() => {
                    self.history(editor, history, false)?;
                    return Ok(Action::Handled);
                }
                _ => {}
            }
        }

        edit_key(editor, key, EditMode::Composer)
            .map_err(|error| Error::Config(error.to_string()))?;
        self.selected = 0;
        self.history_at = None;
        Ok(Action::Handled)
    }

    fn history(&mut self, editor: &mut Editor, history: &[String], previous: bool) -> Result<bool> {
        if previous {
            if history.is_empty() {
                return Ok(false);
            }
            if self.history_at.is_none() {
                self.scratch = editor.text().to_owned();
                self.history_at = Some(history.len());
            }
            let next = self
                .history_at
                .unwrap_or(history.len())
                .min(history.len())
                .saturating_sub(1);
            self.history_at = Some(next);
            editor
                .set(history[next].clone())
                .map_err(|error| Error::Config(error.to_string()))?;
            return Ok(true);
        }

        let Some(at) = self.history_at else {
            return Ok(false);
        };
        if at + 1 < history.len() {
            self.history_at = Some(at + 1);
            editor
                .set(history[at + 1].clone())
                .map_err(|error| Error::Config(error.to_string()))?;
        } else {
            self.history_at = None;
            editor
                .set(self.scratch.clone())
                .map_err(|error| Error::Config(error.to_string()))?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::completion::Choices;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn editor_surface_keeps_blank_rows_and_the_caret_on_the_real_draft() {
        let ui = aw::config::UiConfig {
            theme: aw::config::ThemeMode::Dark,
            theme_accent: Some("#66aa99".into()),
            workspace_editor_padding_x: 3,
            ..Default::default()
        };
        let p = palette_for(&ui);
        let mut terminal = Terminal::new(TestBackend::new(84, 6)).unwrap();
        let mut editor = Editor::default();
        terminal
            .draw(|frame| {
                let area = Rect::new(1, 1, 80, 3);
                let options = Options {
                    editing: true,
                    ..Default::default()
                };
                assert_eq!(
                    draw(
                        frame,
                        area,
                        Draft::new(&editor, area, &ui, false),
                        &ui,
                        options
                    ),
                    Some((5, 2))
                );
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        for y in [1, 3] {
            assert!((1..81)
                .all(|x| buf[(x, y)].symbol() == " " && buf[(x, y)].bg == p.editor_background));
        }
        assert_eq!(buf[(3, 2)].symbol(), "›");
        assert_eq!(buf[(3, 2)].fg, p.accent);
        assert_eq!(buf[(5, 2)].fg, p.editor_muted);
        let row = (1..81).map(|x| buf[(x, 2)].symbol()).collect::<String>();
        assert!(row.contains("› Ask anything…") && row.contains("F1 palette"));
        if cfg!(feature = "workspace") {
            assert!(row.contains("/sessions   /center"));
        } else {
            assert!(row.ends_with("F1 palette  "));
        }
        editor.set("hi\n🐦x").unwrap();
        terminal
            .draw(|frame| {
                let options = Options {
                    workspace: true,
                    editing: true,
                    elapsed: Some(Duration::from_secs(3)),
                    ..Default::default()
                };
                assert_eq!(
                    draw(
                        frame,
                        Rect::new(1, 1, 80, 5),
                        Draft::new(&editor, Rect::new(1, 1, 80, 5), &ui, true),
                        &ui,
                        options
                    ),
                    Some((11, 4))
                );
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        assert_eq!(buf[(6, 3)].symbol(), "›");
        assert_eq!(buf[(8, 4)].symbol(), "🐦");
        assert_eq!(buf[(10, 4)].symbol(), "x");
    }

    #[test]
    fn wrapped_draft_grows_then_keeps_the_caret_in_a_constrained_editor() {
        let ui = aw::config::UiConfig::default();
        let mut editor = Editor::default();
        editor
            .set("one two three four five six seven eight nine ten")
            .unwrap();
        let mut terminal = Terminal::new(TestBackend::new(16, 3)).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                let draft = Draft::new(&editor, area, &ui, false);
                assert_eq!(draft.rows(), 5);
                assert_eq!(
                    draw(frame, area, draft, &ui, Options::default()),
                    Some((12, 1))
                );
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(11, 1)].symbol(), "n");
    }

    #[test]
    fn slash_window_follows_selection_and_keeps_command_usage_reachable() {
        let ui = aw::config::UiConfig::default();
        let choices = Choices::default();
        let matches = choices.matches("/");
        let selected = matches.len() - 1;
        let mut terminal = Terminal::new(TestBackend::new(110, 5)).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                assert_eq!(
                    draw_slash(frame, area, &matches, selected, &ui, false),
                    matches.len() - 5
                );
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let row = (0..110).map(|x| buf[(x, 4)].symbol()).collect::<String>();
        assert!(row.contains(&format!("▸ /{}", matches[selected].name)));
        assert_eq!(buf[(4, 4)].fg, palette_for(&ui).accent);
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn slash_and_history_selection_wrap_and_share_one_state_machine() {
        let mut state = Interaction::default();
        let choices = Choices::default();
        let mut editor = Editor::default();
        editor.set("/").unwrap();
        state
            .handle(
                &choices.matches(editor.text()),
                &mut editor,
                key(KeyCode::Up),
                &[],
            )
            .unwrap();
        assert_eq!(state.selected, choices.matches("/").len() - 1);
        state
            .handle(
                &choices.matches(editor.text()),
                &mut editor,
                key(KeyCode::Down),
                &[],
            )
            .unwrap();
        assert_eq!(state.selected, 0);

        editor.set("draft").unwrap();
        let history = vec!["first".into(), "second".into()];
        state
            .handle(
                &[],
                &mut editor,
                KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL),
                &history,
            )
            .unwrap();
        assert_eq!(editor.text(), "second");
        state
            .handle(
                &[],
                &mut editor,
                KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL),
                &history,
            )
            .unwrap();
        assert_eq!(editor.text(), "draft");
    }

    #[test]
    fn completing_values_preserves_manual_input_and_never_runs_an_untouched_default() {
        let mut choices = Choices::default();
        choices.add("model", || {
            ["alpha", "vendor/bravo:2", "charlie"]
                .into_iter()
                .map(|id| crate::tui::completion::Value::new(id, "Configured model"))
                .collect()
        });
        let mut state = Interaction::default();
        let mut editor = Editor::default();
        let mut press = |editor: &mut Editor, code| {
            state
                .handle(&choices.matches(editor.text()), editor, key(code), &[])
                .unwrap()
        };
        editor.set("/mo").unwrap();
        assert_eq!(press(&mut editor, KeyCode::Tab), Action::Handled);
        assert_eq!(editor.text(), "/model ");
        press(&mut editor, KeyCode::Down);
        assert_eq!(press(&mut editor, KeyCode::Tab), Action::Handled);
        assert_eq!(editor.text(), "/model vendor/bravo:2");
        editor.set("/model bra").unwrap();
        assert_eq!(
            press(&mut editor, KeyCode::Enter),
            Action::Submit("/model bra".into())
        );
        editor.set("/models ").unwrap();
        assert_eq!(
            press(&mut editor, KeyCode::Enter),
            Action::Submit("/models ".into())
        );
        editor.set("/think ").unwrap();
        press(&mut editor, KeyCode::Up);
        assert_eq!(
            press(&mut editor, KeyCode::Enter),
            Action::Submit("/think max".into())
        );
    }

    #[test]
    fn settings_and_submit_are_semantic_actions() {
        let mut state = Interaction::default();
        let choices = Choices::default();
        let mut editor = Editor::default();
        editor.set("/settings").unwrap();
        assert_eq!(
            state
                .handle(
                    &choices.matches(editor.text()),
                    &mut editor,
                    key(KeyCode::Enter),
                    &[]
                )
                .unwrap(),
            Action::OpenSettings
        );
        assert!(editor.is_empty());

        editor.set("hello").unwrap();
        assert_eq!(
            state
                .handle(
                    &choices.matches(editor.text()),
                    &mut editor,
                    key(KeyCode::Enter),
                    &[]
                )
                .unwrap(),
            Action::Submit("hello".into())
        );
    }
}
