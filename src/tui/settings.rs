use super::{
    editor::{edit_key, is_plain_enter, EditMode},
    palette::menu,
};
#[cfg(feature = "workspace")]
use aw::config::{HostConfirmation, ShellStartup, TerminalDirectory, TerminalTarget};
use aw::config::{StatusItem, StatusLineConfig, StatusRegion, ThemeMode, TuiMode, UiConfig};
use aw_editor::Editor;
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
    #[cfg(feature = "workspace")]
    TerminalShell,
    #[cfg(feature = "workspace")]
    TerminalTarget,
    #[cfg(feature = "workspace")]
    TerminalStartup,
    #[cfg(feature = "workspace")]
    TerminalDirectory,
    #[cfg(feature = "workspace")]
    TerminalConfirm,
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
    shell: Option<ShellEditor>,
}

#[derive(Default)]
struct ShellEditor {
    path: Editor,
    error: Option<String>,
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
            label: "Connections…",
            value: "Open".into(),
            description: "Add, edit, test or remove provider profiles. Choose models and defaults.",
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
        #[cfg(feature = "workspace")]
        Row {
            key: SettingKey::TerminalShell,
            label: "Terminal shell",
            value: ui.terminal_shell.clone().unwrap_or_else(|| "Auto (user shell)".into()),
            description: "Choose a trusted host shell for new terminals. Sandboxes keep their pinned Bash. Agent tools stay unchanged.",
        },
        #[cfg(feature = "workspace")]
        Row {
            key: SettingKey::TerminalTarget,
            label: "Terminal target",
            value: match ui.terminal.target {
                TerminalTarget::Session => "Session",
                TerminalTarget::Host => "Host",
            }.into(),
            description: "Session follows execution isolation. Host runs outside the sandbox.",
        },
        #[cfg(feature = "workspace")]
        Row {
            key: SettingKey::TerminalStartup,
            label: "Terminal startup",
            value: match ui.terminal.startup {
                ShellStartup::User => "User configuration",
                ShellStartup::Login => "Login",
                ShellStartup::Clean => "Clean",
            }.into(),
            description: "User loads interactive settings. Login reads login files. Clean skips user profiles.",
        },
        #[cfg(feature = "workspace")]
        Row {
            key: SettingKey::TerminalDirectory,
            label: "Terminal directory",
            value: match ui.terminal.directory {
                TerminalDirectory::Session => "Session",
                TerminalDirectory::SelectedGit => "Selected Git",
            }.into(),
            description: "Start in the session directory or the focused local Git root. Sandboxes use /workspace.",
        },
        #[cfg(feature = "workspace")]
        Row {
            key: SettingKey::TerminalConfirm,
            label: "Terminal host confirmation",
            value: match ui.terminal.confirm_host {
                HostConfirmation::LeavingSandbox => "Leaving sandbox",
                HostConfirmation::Always => "Always",
            }.into(),
            description: "Confirm before opening a host terminal. Required when leaving a sandbox.",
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
            SettingKey::Theme | SettingKey::TuiMode => "Appearance",
            SettingKey::AgentEditorPadding
            | SettingKey::AgentOutputPadding
            | SettingKey::WorkspaceEditorPadding
            | SettingKey::WorkspaceOutputPadding => "Padding",
            #[cfg(feature = "workspace")]
            SettingKey::TerminalShell
            | SettingKey::TerminalTarget
            | SettingKey::TerminalStartup
            | SettingKey::TerminalDirectory
            | SettingKey::TerminalConfirm => "Terminal",
            SettingKey::Status(_) => "Status",
            _ => "Agent",
        }
    }

    fn options(&self) -> &'static [&'static str] {
        match self.key {
            SettingKey::ProviderSetup => &[],
            #[cfg(feature = "workspace")]
            SettingKey::TerminalShell => &[],
            #[cfg(feature = "workspace")]
            SettingKey::TerminalTarget => &["Session", "Host"],
            #[cfg(feature = "workspace")]
            SettingKey::TerminalStartup => &["User configuration", "Login", "Clean"],
            #[cfg(feature = "workspace")]
            SettingKey::TerminalDirectory => &["Session", "Selected Git"],
            #[cfg(feature = "workspace")]
            SettingKey::TerminalConfirm => &["Leaving sandbox", "Always"],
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

fn settings_area(area: Rect) -> Rect {
    let inset = if area.width >= 60 {
        2
    } else {
        u16::from(area.width >= 32)
    };
    let mut area = area.inner(Margin::new(inset, u16::from(area.height >= 28)));
    area.width = area.width.min(80);
    area
}

/// Drawing and mouse activation use the same section breaks and scroll window.
struct SettingsLayout<'a> {
    rows: &'a [Row],
    list: Rect,
    grouped: bool,
    details: Rect,
}

impl<'a> SettingsLayout<'a> {
    fn new(area: Rect, rows: &'a [Row]) -> Self {
        let h = area.height;
        let gap = u16::from(h >= 10);
        let top = u16::from(h >= 2) + gap;
        let hints = u16::from(h >= 3);
        let notes = match h {
            0..=4 => 0,
            5..=7 => 1,
            8..=11 => 2,
            _ => 3,
        };
        let available = h - top - gap - notes - hints;
        // Never scroll just to make room for whitespace.
        let breaks = rows
            .windows(2)
            .filter(|pair| pair[0].section() != pair[1].section())
            .count();
        let grouped = rows.len() + breaks <= usize::from(available);
        let lines = rows.len() + if grouped { breaks } else { 0 };
        let list = Rect {
            y: area.y + top,
            height: lines.max(1).min(usize::from(available)) as u16,
            ..area
        };
        let details = Rect {
            y: list.bottom() + gap,
            height: notes,
            ..area
        };
        Self {
            rows,
            list,
            grouped,
            details,
        }
    }

    fn visible(&self, selected: usize) -> impl Iterator<Item = (Rect, usize)> + '_ {
        let window = menu::window(self.rows.len(), selected, self.list.height);
        let mut offset = 0;
        window.map(move |index| {
            if self.grouped
                && index > 0
                && self.rows[index - 1].section() != self.rows[index].section()
            {
                offset += 1;
            }
            let rect = menu::row(self.list, offset);
            offset += 1;
            (rect, index)
        })
    }
}

impl SettingsState {
    #[cfg(feature = "workspace")]
    pub(crate) fn terminal() -> Self {
        Self {
            filter: "terminal".into(),
            ..Self::default()
        }
    }
    fn filtered(&self, ui: &UiConfig) -> Vec<Row> {
        let query = self.filter.to_ascii_lowercase();
        rows(ui)
            .into_iter()
            .filter(|row| {
                if query == "terminal" {
                    return row.label.starts_with("Terminal ");
                }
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

    fn change(&mut self, ui: &mut UiConfig, key: SettingKey) -> SettingsInput {
        match key {
            SettingKey::ProviderSetup => return SettingsInput::ProviderSetup,
            #[cfg(feature = "workspace")]
            SettingKey::TerminalShell => {
                let mut shell = ShellEditor::default();
                if let Some(path) = &ui.terminal_shell {
                    shell.error = shell.path.set(path).err().map(|e| e.to_string());
                }
                self.shell = Some(shell);
            }
            #[cfg(feature = "workspace")]
            SettingKey::TerminalTarget => {
                ui.terminal.target = match ui.terminal.target {
                    TerminalTarget::Session => TerminalTarget::Host,
                    TerminalTarget::Host => TerminalTarget::Session,
                }
            }
            #[cfg(feature = "workspace")]
            SettingKey::TerminalStartup => {
                ui.terminal.startup = match ui.terminal.startup {
                    ShellStartup::User => ShellStartup::Login,
                    ShellStartup::Login => ShellStartup::Clean,
                    ShellStartup::Clean => ShellStartup::User,
                }
            }
            #[cfg(feature = "workspace")]
            SettingKey::TerminalDirectory => {
                ui.terminal.directory = match ui.terminal.directory {
                    TerminalDirectory::Session => TerminalDirectory::SelectedGit,
                    TerminalDirectory::SelectedGit => TerminalDirectory::Session,
                }
            }
            #[cfg(feature = "workspace")]
            SettingKey::TerminalConfirm => {
                ui.terminal.confirm_host = match ui.terminal.confirm_host {
                    HostConfirmation::LeavingSandbox => HostConfirmation::Always,
                    HostConfirmation::Always => HostConfirmation::LeavingSandbox,
                }
            }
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
        SettingsInput::Handled
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(shell) = &mut self.shell {
            let text = text.trim_end_matches(['\r', '\n']);
            shell.error = if text.chars().any(char::is_control) {
                Some("Paste one executable path, without line breaks.".into())
            } else {
                shell.path.insert(text).err().map(|e| e.to_string())
            };
        }
    }

    fn edit_shell(&mut self, key: KeyEvent, ui: &mut UiConfig) {
        let Some(shell) = self.shell.as_mut() else {
            return;
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => self.shell = None,
            KeyCode::Char('c') if ctrl => self.shell = None,
            KeyCode::Char('u') if ctrl => {
                shell.path.clear();
                shell.error = None;
            }
            _ if is_plain_enter(&key) => {
                let path = shell.path.text();
                let path = (!path.is_empty()).then_some(path);
                if let Err(error) = path.map(UiConfig::validate_terminal_shell).transpose() {
                    shell.error = Some(error.to_string());
                    return;
                }
                ui.terminal_shell = path.map(str::to_owned);
                self.shell = None;
            }
            _ => {
                shell.error = edit_key(&mut shell.path, key, EditMode::SingleLine)
                    .err()
                    .map(|error| error.to_string());
            }
        }
    }

    #[cfg(feature = "workspace")]
    pub fn click(&mut self, area: Rect, point: (u16, u16), ui: &mut UiConfig) -> SettingsInput {
        if self.shell.is_some() {
            return SettingsInput::Handled;
        }
        let visible = self.filtered(ui);
        self.clamp(visible.len());
        let layout = SettingsLayout::new(settings_area(area), &visible);
        let Some((_, index)) = layout
            .visible(self.selected)
            .find(|(rect, _)| rect.contains(point.into()))
        else {
            return SettingsInput::Handled;
        };
        let row = &visible[index];
        self.selected = index;
        self.change(ui, row.key)
    }

    pub fn handle(&mut self, key: KeyEvent, ui: &mut UiConfig) -> SettingsInput {
        if self.shell.is_some() {
            self.edit_shell(key, ui);
            return SettingsInput::Handled;
        }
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
                    return self.change(ui, row.key);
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
        if area.is_empty() {
            return;
        }
        frame.buffer_mut().set_style(area, palette.base_style());
        let area = settings_area(area);
        if let Some(shell) = &self.shell {
            let body = menu::search_page(
                frame,
                area,
                palette,
                (
                    Line::styled("Terminal shell", palette.markdown_strong_style()),
                    "Workspace",
                ),
                (&shell.path, "Auto (user shell)"),
                "Leave empty to use Auto. Existing terminals and Agent tools are unchanged.",
                &[("Enter", "save"), ("Ctrl+U", "clear"), ("Esc", "cancel")],
            );
            let (text, color) = match &shell.error {
                Some(message) => (message.as_str(), palette.warning),
                None => ("Enter the absolute path to a trusted shell executable, without arguments. New terminals run it with your user permissions.", palette.muted),
            };
            frame.render_widget(
                Paragraph::new(text)
                    .style(Style::default().fg(color))
                    .wrap(Wrap { trim: true }),
                body,
            );
            return;
        }
        let visible = self.filtered(ui);
        self.clamp(visible.len());
        let layout = SettingsLayout::new(area, &visible);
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
        let column = area.width.saturating_sub(10).max(area.width / 2).min(30);
        for (rect, index) in layout.visible(self.selected) {
            let row = &visible[index];
            let label = if area.width < 36 {
                match row.key {
                    SettingKey::AgentEditorPadding => "Agent input",
                    SettingKey::AgentOutputPadding => "Agent output",
                    SettingKey::WorkspaceEditorPadding => "WS input",
                    SettingKey::WorkspaceOutputPadding => "WS output",
                    #[cfg(feature = "workspace")]
                    SettingKey::TerminalShell => "Shell",
                    SettingKey::Autocomplete => "Suggestions",
                    SettingKey::ProviderSetup => "Connections…",
                    _ => row.label.strip_prefix("Status · ").unwrap_or(row.label),
                }
            } else {
                row.label
            };
            menu::choice(
                frame,
                rect,
                palette,
                index == self.selected,
                label,
                column,
                Span::raw(row.value.as_str()),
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
                menu::row(area, layout.details.bottom() - area.y),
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
            settings.change(&mut ui, SettingKey::TuiMode);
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
    fn wide_settings_keep_sections_together_and_clicks_inside_the_form() {
        let mut settings = SettingsState::default();
        let mut ui = UiConfig::default();
        let area = Rect::new(0, 0, 176, 50);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(area.width, area.height))
                .unwrap();
        terminal
            .draw(|frame| settings.draw(frame, area, &ui))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let lines: Vec<String> = area
            .rows()
            .map(|r| (0..area.width).map(|x| buffer[(x, r.y)].symbol()).collect())
            .collect();
        let y = |needle: &str| lines.iter().position(|row| row.contains(needle)).unwrap() as u16;
        let first = y("Connections…");
        let theme = y("Theme");
        assert_eq!(theme, first + 2);
        assert_eq!(y("Presentation"), theme + 1);
        assert_eq!(y("Workspace output padding"), y("Agent editor padding") + 3);
        assert_eq!(y("Terminal shell"), y("Workspace output padding") + 2);
        assert_eq!(y("Add, edit"), y("Status · state") + 2);
        assert_eq!(buffer[(4, first)].fg, buffer[(32, first)].fg);

        let before = ui.clone();
        settings.click(area, (4, theme - 1), &mut ui);
        settings.click(area, (area.right() - 1, theme), &mut ui);
        assert_eq!(ui, before);
        settings.click(area, (4, theme), &mut ui);
        assert_ne!(ui.theme, before.theme);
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
        settings.click(area, (area.x + 4, y + 1), &mut ui);
        assert_eq!(ui, before);
        settings.click(area, (area.x + 4, y), &mut ui);
        assert_ne!(
            status_enabled(&ui, StatusItem::State),
            status_enabled(&before, StatusItem::State)
        );
    }

    #[cfg(feature = "workspace")]
    #[test]
    fn shell_edits_require_an_absolute_path_and_explicit_save() {
        let mut settings = SettingsState {
            filter: "shell".into(),
            ..Default::default()
        };
        let mut ui = UiConfig::default();
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let clear = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        settings.handle(enter, &mut ui);
        settings.paste("relative/bash");
        settings.handle(enter, &mut ui);
        assert!(settings.shell.as_ref().unwrap().error.is_some());
        assert_eq!(ui.terminal_shell, None);
        settings.handle(clear, &mut ui);
        let path = std::env::current_exe().unwrap();
        let path = path.to_str().unwrap();
        settings.paste(path);
        settings.handle(enter, &mut ui);
        assert_eq!(ui.terminal_shell.as_deref(), Some(path));
        settings.handle(enter, &mut ui);
        settings.handle(clear, &mut ui);
        settings.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &mut ui);
        assert_eq!(ui.terminal_shell.as_deref(), Some(path));
        settings.handle(enter, &mut ui);
        settings.handle(clear, &mut ui);
        settings.handle(enter, &mut ui);
        assert_eq!(ui, UiConfig::default());
    }

    #[test]
    fn theme_cycles_system_light_dark_without_touching_execution_settings() {
        let mut ui = UiConfig::default();
        let mut settings = SettingsState::default();
        settings.change(&mut ui, SettingKey::Theme);
        assert_eq!(ui.theme, ThemeMode::Light);
        settings.change(&mut ui, SettingKey::Theme);
        assert_eq!(ui.theme, ThemeMode::Dark);
        settings.change(&mut ui, SettingKey::Theme);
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
        SettingsState::default().change(&mut ui, SettingKey::Status(StatusItem::Agent));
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
