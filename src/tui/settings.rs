use super::palette::menu;
use aw::config::{StatusItem, StatusLineConfig, StatusRegion, ThemeMode, TuiMode, UiConfig};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingKey {
    ProviderSetup,
    Theme,
    TuiMode,
    AgentEditorPadding,
    AgentOutputPadding,
    WorkspaceEditorPadding,
    WorkspaceOutputPadding,
    Autocomplete,
    Performance,
    Ttft,
    Waterfall,
    Thinking,
    ToolCalls,
    Status(StatusItem),
}

#[derive(Clone, Debug)]
struct Row {
    key: SettingKey,
    label: &'static str,
    value: String,
    description: &'static str,
}

#[derive(Default)]
pub struct SettingsState {
    selected: usize,
    filter: String,
}

pub enum SettingsInput {
    Handled,
    Close,
    ProviderSetup,
}

fn on_off(value: bool) -> String {
    if value { "On" } else { "Off" }.into()
}

fn status_enabled(ui: &UiConfig, item: StatusItem) -> bool {
    ui.status_lines
        .iter()
        .any(|line| line.items.contains(&item) || line.right_items.contains(&item))
}

fn toggle_status(ui: &mut UiConfig, item: StatusItem) {
    if status_enabled(ui, item) {
        for line in &mut ui.status_lines {
            line.items.retain(|candidate| *candidate != item);
            line.right_items.retain(|candidate| *candidate != item);
        }
        ui.status_lines
            .retain(|line| !line.items.is_empty() || !line.right_items.is_empty());
        return;
    }

    let mut inserted_below = false;
    let mut inserted_fullscreen = false;
    for line in &mut ui.status_lines {
        match line.region {
            StatusRegion::BelowComposer if !inserted_below => {
                line.items.push(item);
                inserted_below = true;
            }
            StatusRegion::FullscreenStatus if !inserted_fullscreen => {
                line.items.push(item);
                inserted_fullscreen = true;
            }
            _ => {}
        }
    }
    if !inserted_below {
        ui.status_lines.push(StatusLineConfig {
            region: StatusRegion::BelowComposer,
            items: vec![item],
            right_items: Vec::new(),
        });
    }
    if !inserted_fullscreen {
        ui.status_lines.push(StatusLineConfig {
            region: StatusRegion::FullscreenStatus,
            items: vec![item],
            right_items: Vec::new(),
        });
    }
}

fn rows(ui: &UiConfig) -> Vec<Row> {
    vec![
        Row {
            key: SettingKey::ProviderSetup,
            label: "Provider & model…",
            value: "Open".into(),
            description: "Set up a provider and model. Secrets stay in the environment or SecretStore.",
        },
        Row {
            key: SettingKey::Theme,
            label: "Theme",
            value: match ui.theme {
                ThemeMode::System => "System",
                ThemeMode::Light => "Light",
                ThemeMode::Dark => "Dark",
            }
            .into(),
            description: "System uses terminal colors. Light and Dark use the aw palette.",
        },
        Row {
            key: SettingKey::TuiMode,
            label: "Presentation",
            value: match ui.tui_mode {
                TuiMode::Fullscreen => "Fullscreen",
                TuiMode::Compat => "Compat",
                TuiMode::Inline => "Inline",
                TuiMode::Scrollback => "Scrollback",
            }.into(),
            description: match ui.tui_mode {
                TuiMode::Inline | TuiMode::Scrollback => "Legacy Agent TUI mode. Change to Fullscreen or use /tui to choose a legacy mode.",
                _ => "Agent TUI mode. Fullscreen uses the alternate screen. Compat keeps terminal scrollback.",
            },
        },
        Row {
            key: SettingKey::AgentEditorPadding,
            label: "Agent editor padding",
            value: ui.editor_padding_x.to_string(),
            description: "Horizontal prompt padding (0–3) in standalone Agent modes.",
        },
        Row {
            key: SettingKey::AgentOutputPadding,
            label: "Agent output padding",
            value: ui.output_padding.to_string(),
            description: "Horizontal transcript padding (0–3) in standalone Agent modes.",
        },
        Row {
            key: SettingKey::WorkspaceEditorPadding,
            label: "Workspace editor padding",
            value: ui.workspace_editor_padding_x.to_string(),
            description: "Horizontal Agent-composer padding (0–3) inside Workspace.",
        },
        Row {
            key: SettingKey::WorkspaceOutputPadding,
            label: "Workspace output padding",
            value: ui.workspace_output_padding.to_string(),
            description: "Horizontal content/transcript padding (0–3) inside Workspace.",
        },
        Row {
            key: SettingKey::Autocomplete,
            label: "Command suggestions",
            value: format!("{} rows", ui.autocomplete_max_visible),
            description: "Maximum visible slash-command autocomplete suggestions (3–20).",
        },
        Row {
            key: SettingKey::Performance,
            label: "Performance stats",
            value: on_off(ui.show_performance),
            description: "Show throughput and token timing after completed turns.",
        },
        Row {
            key: SettingKey::Ttft,
            label: "Show TTFT",
            value: on_off(ui.show_ttft),
            description: "Show first-token latency when it was measured for the live invocation.",
        },
        Row {
            key: SettingKey::Waterfall,
            label: "Per-turn waterfall",
            value: on_off(ui.show_waterfall),
            description: "Detailed per-invocation timing bar. Off by default.",
        },
        Row {
            key: SettingKey::Thinking,
            label: "Thinking activity",
            value: on_off(ui.show_thinking),
            description: "Show thinking activity and timing, not provider-private reasoning.",
        },
        Row {
            key: SettingKey::ToolCalls,
            label: "Tool call details",
            value: on_off(ui.show_tool_calls),
            description: "Expand tool calls and results. Off collapses current and future activity to labels.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Model),
            label: "Status · model",
            value: on_off(status_enabled(ui, StatusItem::Model)),
            description: "Show the selected model in the footer.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Directory),
            label: "Status · directory",
            value: on_off(status_enabled(ui, StatusItem::Directory)),
            description: "Show the current execution directory.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Branch),
            label: "Status · branch",
            value: on_off(status_enabled(ui, StatusItem::Branch)),
            description: "Show the current durable branch.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Agent),
            label: "Status · agent",
            value: on_off(status_enabled(ui, StatusItem::Agent)),
            description: "Show the current Agent title/identity.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Provider),
            label: "Status · provider",
            value: on_off(status_enabled(ui, StatusItem::Provider)),
            description: "Show the provider kind (OpenAI, Responses, Ollama).",
        },
        Row {
            key: SettingKey::Status(StatusItem::Profile),
            label: "Status · profile",
            value: on_off(status_enabled(ui, StatusItem::Profile)),
            description: "Show the active provider profile/account label.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Effort),
            label: "Status · thinking effort",
            value: on_off(status_enabled(ui, StatusItem::Effort)),
            description: "Show the selected reasoning effort when configured.",
        },
        Row {
            key: SettingKey::Status(StatusItem::SessionTps),
            label: "Status · run average TPS",
            value: on_off(status_enabled(ui, StatusItem::SessionTps)),
            description: "Show measured current-process model generation throughput when trustworthy.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Tools),
            label: "Status · tools",
            value: on_off(status_enabled(ui, StatusItem::Tools)),
            description: "Show the current local tool mode.",
        },
        Row {
            key: SettingKey::Status(StatusItem::Session),
            label: "Status · session",
            value: on_off(status_enabled(ui, StatusItem::Session)),
            description: "Show the durable session identifier.",
        },
        Row {
            key: SettingKey::Status(StatusItem::State),
            label: "Status · state",
            value: on_off(status_enabled(ui, StatusItem::State)),
            description: "Show ready/running/inspection state.",
        },
    ]
}

impl Row {
    fn section(&self) -> &'static str {
        match self.key {
            SettingKey::ProviderSetup => "Provider & model",
            SettingKey::WorkspaceEditorPadding | SettingKey::WorkspaceOutputPadding => "Workspace",
            SettingKey::AgentEditorPadding
            | SettingKey::AgentOutputPadding
            | SettingKey::Thinking
            | SettingKey::ToolCalls => "Agent",
            SettingKey::Status(_) => "Status",
            _ => "Terminal",
        }
    }

    fn options(&self) -> &'static [&'static str] {
        match self.key {
            SettingKey::ProviderSetup => &[],
            SettingKey::Theme => &["System", "Light", "Dark"],
            SettingKey::TuiMode => &["Fullscreen", "Compat"],
            SettingKey::AgentEditorPadding
            | SettingKey::AgentOutputPadding
            | SettingKey::WorkspaceEditorPadding
            | SettingKey::WorkspaceOutputPadding => &["0", "1", "2", "3"],
            SettingKey::Autocomplete => &[
                "3 rows", "5 rows", "7 rows", "10 rows", "15 rows", "20 rows",
            ],
            _ => &["On", "Off"],
        }
    }
}

/// Drawing and mouse activation must agree even between spaced rows and after scrolling.
struct SettingsLayout {
    area: Rect,
    list: Rect,
    stride: u16,
    details: Rect,
}

impl SettingsLayout {
    fn new(area: Rect) -> Self {
        let area = area.inner(Margin::new(
            if area.width >= 60 {
                2
            } else {
                u16::from(area.width >= 32)
            },
            u16::from(area.height >= 28),
        ));
        let h = area.height;
        let top = u16::from(h >= 2) + u16::from(h >= 10);
        let bottom = u16::from(h >= 3) + u16::from(h >= 12);
        let notes = match h {
            0..=4 => 0,
            5..=7 => 1,
            8..=11 => 2,
            _ => 3,
        };
        let list = Rect {
            y: area.y + top,
            height: h - top - bottom - notes - u16::from(h >= 10),
            ..area
        };
        let details = Rect {
            y: area.bottom() - bottom - notes,
            height: notes,
            ..area
        };
        Self {
            area,
            list,
            stride: if h >= 26 { 2 } else { 1 },
            details,
        }
    }

    fn rows(&self, len: usize, selected: usize) -> impl Iterator<Item = (Rect, usize)> {
        let window = menu::window(len, selected, self.list.height.div_ceil(self.stride));
        self.list
            .rows()
            .step_by(usize::from(self.stride))
            .zip(window)
    }
}

impl SettingsState {
    fn filtered(&self, ui: &UiConfig) -> Vec<Row> {
        let query = self.filter.to_ascii_lowercase();
        rows(ui)
            .into_iter()
            .filter(|row| {
                query.is_empty()
                    || row.label.to_ascii_lowercase().contains(&query)
                    || row.description.to_ascii_lowercase().contains(&query)
                    || row.value.to_ascii_lowercase().contains(&query)
            })
            .collect()
    }

    fn clamp(&mut self, len: usize) {
        self.selected = self.selected.min(len.saturating_sub(1));
    }

    fn change(ui: &mut UiConfig, key: SettingKey) {
        match key {
            SettingKey::ProviderSetup => {}
            SettingKey::Theme => {
                ui.theme = match ui.theme {
                    ThemeMode::System => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::System,
                }
            }
            SettingKey::TuiMode => {
                ui.tui_mode = match ui.tui_mode {
                    TuiMode::Fullscreen => TuiMode::Compat,
                    TuiMode::Compat | TuiMode::Inline | TuiMode::Scrollback => TuiMode::Fullscreen,
                }
            }
            SettingKey::AgentEditorPadding => ui.editor_padding_x = (ui.editor_padding_x + 1) % 4,
            SettingKey::AgentOutputPadding => ui.output_padding = (ui.output_padding + 1) % 4,
            SettingKey::WorkspaceEditorPadding => {
                ui.workspace_editor_padding_x = (ui.workspace_editor_padding_x + 1) % 4
            }
            SettingKey::WorkspaceOutputPadding => {
                ui.workspace_output_padding = (ui.workspace_output_padding + 1) % 4
            }
            SettingKey::Autocomplete => {
                const VALUES: [u8; 6] = [3, 5, 7, 10, 15, 20];
                let next = VALUES
                    .iter()
                    .position(|value| *value == ui.autocomplete_max_visible)
                    .map_or(1, |index| (index + 1) % VALUES.len());
                ui.autocomplete_max_visible = VALUES[next];
            }
            SettingKey::Performance => ui.show_performance = !ui.show_performance,
            SettingKey::Ttft => ui.show_ttft = !ui.show_ttft,
            SettingKey::Waterfall => ui.show_waterfall = !ui.show_waterfall,
            SettingKey::Thinking => ui.show_thinking = !ui.show_thinking,
            SettingKey::ToolCalls => ui.show_tool_calls = !ui.show_tool_calls,
            SettingKey::Status(item) => toggle_status(ui, item),
        }
    }

    #[cfg(feature = "workspace")]
    pub fn click(&mut self, area: Rect, y: u16, ui: &mut UiConfig) -> SettingsInput {
        let visible = self.filtered(ui);
        self.clamp(visible.len());
        let layout = SettingsLayout::new(area);
        let Some((_, index)) = layout
            .rows(visible.len(), self.selected)
            .find(|(rect, _)| rect.y == y)
        else {
            return SettingsInput::Handled;
        };
        let row = &visible[index];
        self.selected = index;
        if row.key == SettingKey::ProviderSetup {
            return SettingsInput::ProviderSetup;
        }
        Self::change(ui, row.key);
        SettingsInput::Handled
    }

    pub fn handle(&mut self, key: KeyEvent, ui: &mut UiConfig) -> SettingsInput {
        let visible = self.filtered(ui);
        self.clamp(visible.len());
        match key.code {
            KeyCode::Esc => return SettingsInput::Close,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return SettingsInput::Close
            }
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => {
                self.selected = (self.selected + 1).min(visible.len().saturating_sub(1))
            }
            KeyCode::Enter | KeyCode::Char(' ')
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(row) = visible.get(self.selected) {
                    if row.key == SettingKey::ProviderSetup {
                        return SettingsInput::ProviderSetup;
                    }
                    Self::change(ui, row.key);
                }
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.selected = 0;
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter.clear();
                self.selected = 0;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.filter.push(c);
                self.selected = 0;
            }
            _ => {}
        }
        SettingsInput::Handled
    }

    pub fn draw(&mut self, frame: &mut Frame<'_>, area: Rect, ui: &UiConfig) {
        let palette = crate::tui::theme::palette_for(ui);
        let visible = self.filtered(ui);
        self.clamp(visible.len());
        if area.is_empty() {
            return;
        }
        frame.buffer_mut().set_style(area, palette.base_style());
        let layout = SettingsLayout::new(area);
        let area = layout.area;
        let current = visible.get(self.selected);
        if area.height >= 2 {
            let mut title = vec![Span::styled("Settings", palette.markdown_strong_style())];
            if self.filter.is_empty() {
                if let Some(row) = current {
                    title.extend([
                        Span::styled("  /  ", palette.faint),
                        Span::styled(row.section(), palette.user_marker_style()),
                    ]);
                }
            } else {
                if area.width < 26 {
                    title.clear();
                }
                if !title.is_empty() {
                    title.push(Span::raw("  "));
                }
                title.push(Span::styled(palette.prompt_marker(), palette.accent));
                let used = title.iter().map(Span::width).sum::<usize>() as u16;
                let query = aw_editor::display(&self.filter);
                let suffix = menu::tail(&query, usize::from(area.width.saturating_sub(used)));
                title.push(Span::styled(suffix.to_owned(), palette.foreground));
            }
            let count = format!(
                "{} / {}",
                (self.selected + 1).min(visible.len()),
                visible.len()
            );
            menu::heading(
                frame,
                menu::row(area, 0),
                Line::from(title),
                &count,
                palette,
            );
        }
        if current.is_none() {
            frame.render_widget(
                Line::styled("No matching settings", palette.muted),
                layout.list,
            );
        }
        let column = area.width.saturating_sub(10).max(area.width / 2).min(35);
        for (rect, index) in layout.rows(visible.len(), self.selected) {
            let row = &visible[index];
            let selected = index == self.selected;
            let style = if selected {
                palette.user_marker_style()
            } else {
                palette.text_style()
            };
            let label = if area.width < 36 {
                match row.key {
                    SettingKey::AgentEditorPadding => "Agent input",
                    SettingKey::AgentOutputPadding => "Agent output",
                    SettingKey::WorkspaceEditorPadding => "WS input",
                    SettingKey::WorkspaceOutputPadding => "WS output",
                    SettingKey::Autocomplete => "Suggestions",
                    SettingKey::ProviderSetup => "Provider…",
                    _ => row.label.strip_prefix("Status · ").unwrap_or(row.label),
                }
            } else {
                row.label
            };
            menu::choice(
                frame,
                rect,
                palette,
                selected,
                label,
                column,
                Span::styled(row.value.as_str(), style),
            );
        }
        if let Some(row) = current {
            let mut details = layout.details;
            if details.height >= 2 && !row.options().is_empty() {
                let mut options = Vec::new();
                for &option in row.options() {
                    if !options.is_empty() {
                        options.push(Span::styled("  ·  ", palette.faint));
                    }
                    let style = if option == row.value {
                        palette.user_marker_style()
                    } else {
                        Style::default().fg(palette.muted)
                    };
                    options.push(Span::styled(option, style));
                }
                let options = Line::from(options);
                if options.width() <= usize::from(details.width) {
                    frame.render_widget(options, menu::row(details, 0));
                    details.y += 1;
                    details.height -= 1;
                }
            }
            frame.render_widget(
                Paragraph::new(row.description)
                    .style(Style::default().fg(palette.muted))
                    .wrap(Wrap { trim: true }),
                details,
            );
        }
        if area.height >= 3 {
            let change = if current.is_some_and(|row| row.key == SettingKey::ProviderSetup) {
                "open"
            } else {
                "change"
            };
            let enter = if area.width >= 44 {
                "Enter/Space"
            } else {
                "Enter"
            };
            let search = if self.filter.is_empty() {
                ("Type", "to search")
            } else {
                ("Ctrl+U", "clear")
            };
            menu::hints(
                frame,
                menu::row(area, area.height - 1),
                palette,
                &[("↑↓", "move"), (enter, change), ("Esc", "back"), search],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_defaults_match_minimal_pi_like_contract() {
        let ui = UiConfig::default();
        assert_eq!(ui.theme, ThemeMode::System);
        assert_eq!(ui.editor_padding_x, 0);
        assert_eq!(ui.output_padding, 0);
        assert_eq!(ui.workspace_editor_padding_x, 1);
        assert_eq!(ui.workspace_output_padding, 1);
        assert_eq!(ui.autocomplete_max_visible, 5);
        assert!(ui.show_performance);
        assert!(!ui.show_ttft);
        assert!(!ui.show_waterfall);
        assert!(ui.show_thinking);
        assert!(ui.show_tool_calls);
    }

    #[test]
    fn presentation_cycles_primary_modes_and_respects_explicit_legacy_modes() {
        let mut ui = UiConfig::default();
        assert_eq!(ui.tui_mode, TuiMode::Fullscreen);
        let mut settings = SettingsState {
            filter: "tui".into(),
            ..Default::default()
        };
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            settings.handle(KeyEvent::new(key, KeyModifiers::NONE), &mut ui);
            assert_eq!(
                ui.tui_mode,
                if key == KeyCode::Enter {
                    TuiMode::Compat
                } else {
                    TuiMode::Fullscreen
                }
            );
        }
        for legacy in [TuiMode::Scrollback, TuiMode::Inline] {
            ui.tui_mode = legacy;
            assert_eq!(settings.filtered(&ui)[0].value, format!("{legacy:?}"));
            assert_eq!(ui.tui_mode, legacy);
            SettingsState::change(&mut ui, SettingKey::TuiMode);
            assert_eq!(ui.tui_mode, TuiMode::Fullscreen);
        }
    }

    #[test]
    fn filtered_presentation_keeps_its_value_visible_in_a_short_pane() {
        let mut settings = SettingsState::default();
        let mut ui = UiConfig {
            theme: ThemeMode::Dark,
            ..Default::default()
        };
        for ch in "presentation".chars() {
            settings.handle(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                &mut ui,
            );
        }
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(30, 5)).unwrap();
        terminal
            .draw(|frame| settings.draw(frame, Rect::new(2, 1, 26, 3), &ui))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let text = (2..28).map(|x| buffer[(x, 2)].symbol()).collect::<String>();
        assert!(text.starts_with("› Presentation"));
        assert!(text.ends_with("Fullscreen"));
        settings.handle(
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &mut ui,
        );
        assert!(settings.filter.is_empty());
        assert_eq!(settings.selected, 0);
    }

    #[cfg(feature = "workspace")]
    #[test]
    fn clicks_follow_scrolled_settings_rows_and_ignore_spacing() {
        let mut settings = SettingsState {
            selected: usize::MAX,
            ..Default::default()
        };
        let mut ui = UiConfig {
            theme: ThemeMode::Light,
            ..Default::default()
        };
        let area = Rect::new(2, 1, 70, 28);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(74, 30)).unwrap();
        terminal
            .draw(|frame| settings.draw(frame, area, &ui))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let y = (area.y..area.bottom())
            .find(|&y| {
                (area.x..area.right())
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .contains("› Status · state")
            })
            .unwrap();
        let before = ui.clone();
        settings.click(area, y - 1, &mut ui);
        assert_eq!(ui, before);
        settings.click(area, y, &mut ui);
        assert_ne!(
            status_enabled(&ui, StatusItem::State),
            status_enabled(&before, StatusItem::State)
        );
    }

    #[test]
    fn theme_cycles_system_light_dark_without_touching_execution_settings() {
        let mut ui = UiConfig::default();
        SettingsState::change(&mut ui, SettingKey::Theme);
        assert_eq!(ui.theme, ThemeMode::Light);
        SettingsState::change(&mut ui, SettingKey::Theme);
        assert_eq!(ui.theme, ThemeMode::Dark);
        SettingsState::change(&mut ui, SettingKey::Theme);
        assert_eq!(ui.theme, ThemeMode::System);
    }

    #[test]
    fn provider_setup_is_a_typed_action_not_a_ui_toggle() {
        let mut ui = UiConfig::default();
        let before = ui.clone();
        let mut settings = SettingsState::default();
        assert!(matches!(
            settings.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &mut ui,),
            SettingsInput::ProviderSetup
        ));
        assert_eq!(ui, before);
    }

    #[test]
    fn changing_status_item_preserves_rows_and_order_of_remaining_items() {
        let mut ui = UiConfig::default();
        let before = ui.status_lines.clone();
        SettingsState::change(&mut ui, SettingKey::Status(StatusItem::Agent));
        assert!(!status_enabled(&ui, StatusItem::Agent));

        let expected = before
            .into_iter()
            .filter_map(|mut line| {
                line.items.retain(|item| *item != StatusItem::Agent);
                line.right_items.retain(|item| *item != StatusItem::Agent);
                (!line.items.is_empty() || !line.right_items.is_empty()).then_some(line)
            })
            .collect::<Vec<_>>();
        assert_eq!(ui.status_lines, expected);
    }
}
