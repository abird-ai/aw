//! Saved local connections. Presets are starting points in Add, not accounts.
use super::{
    onboarding,
    palette::menu,
    terminal_session::{Surface, TerminalSession},
    theme::{palette_for, Palette},
};
use crate::{connections::Profiles, Host};
use aw::{
    config::{self, FileConfig, Profile, ProfileUpdate},
    Result,
};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame, Terminal,
};
use std::{io, time::Duration};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Add,
    Use,
    Edit,
    Models,
    Test,
    Default,
    Remove,
    Close,
}

const ACTIONS: &[(Action, char, &str, &str)] = &[
    (
        Action::Use,
        'u',
        "Use connection",
        "Start a fresh conversation",
    ),
    (
        Action::Edit,
        'e',
        "Edit connection",
        "Endpoint, key source and model",
    ),
    (
        Action::Models,
        'm',
        "Discover models",
        "Refresh catalog and choose a model",
    ),
    (
        Action::Test,
        't',
        "Test connection",
        "Request the catalog, not inference",
    ),
    (
        Action::Default,
        'd',
        "Make default",
        "For future launches only",
    ),
    (
        Action::Remove,
        'r',
        "Remove connection",
        "Keep saved conversation history",
    ),
];

#[derive(Default)]
struct Manager {
    selected: usize,
    action: Option<usize>,
    confirm: Option<Action>,
    notice: String,
    failed: bool,
}

impl Manager {
    fn select(&mut self, config: &FileConfig, name: &str) {
        let len = config.profiles.len();
        self.selected = config
            .profiles
            .keys()
            .position(|n| n == name)
            .unwrap_or(self.selected.min(len.saturating_sub(1)));
    }

    fn key(&mut self, key: KeyEvent, len: usize) -> Option<Action> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(Action::Close);
        }
        if self.confirm.is_some() {
            return match key.code {
                KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                    self.confirm = None;
                    None
                }
                KeyCode::Char('y' | 'Y') if key.kind == KeyEventKind::Press => self.confirm.take(),
                _ => None,
            };
        }
        let (cursor, count) = match &mut self.action {
            Some(cursor) => (cursor, ACTIONS.len()),
            None => (&mut self.selected, len),
        };
        let last = count.saturating_sub(1);
        match key.code {
            KeyCode::Up => *cursor = cursor.saturating_sub(1),
            KeyCode::Down => *cursor = (*cursor + 1).min(last),
            KeyCode::PageUp => *cursor = cursor.saturating_sub(8),
            KeyCode::PageDown => *cursor = (*cursor + 8).min(last),
            KeyCode::Home => *cursor = 0,
            KeyCode::End => *cursor = last,
            KeyCode::Esc if self.action.take().is_none() => return Some(Action::Close),
            KeyCode::Esc => (),
            KeyCode::Char('a' | 'A') => return Some(Action::Add),
            KeyCode::Enter if len == 0 => return Some(Action::Add),
            KeyCode::Enter if self.action.is_none() => self.action = Some(0),
            code if len != 0 && key.kind == KeyEventKind::Press => {
                let action = match code {
                    KeyCode::Enter => ACTIONS[self.action?].0,
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        ACTIONS
                            .iter()
                            .find(|(_, k, _, _)| *k == c.to_ascii_lowercase())?
                            .0
                    }
                    _ => return None,
                };
                if matches!(
                    action,
                    Action::Remove | Action::Use | Action::Test | Action::Models
                ) {
                    self.confirm = Some(action);
                } else {
                    return Some(action);
                }
            }
            _ => return None,
        }
        self.notice.clear();
        self.failed = false;
        None
    }

    fn next(&mut self, config: &FileConfig, active: &str) -> Result<Action> {
        let _input = TerminalSession::enter(Surface::Alternate { mouse: false })?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        loop {
            let mut ready = false;
            terminal.draw(|f| ready = self.draw(f, config, active))?;
            if let Event::Key(key) = event::read()? {
                // A clipped confirmation must not authorize a hidden target.
                if !ready && matches!(key.code, KeyCode::Char('y' | 'Y')) {
                    continue;
                }
                if let Some(action) = self.key(key, config.profiles.len()) {
                    self.action = None;
                    self.notice.clear();
                    self.failed = false;
                    return Ok(action);
                }
            }
        }
    }

    fn draw(&self, frame: &mut Frame<'_>, config: &FileConfig, active: &str) -> bool {
        let p = palette_for(&config.ui);
        let rows = if self.confirm.is_some() {
            frame.area().height
        } else if self.action.is_some() {
            10 + ACTIONS.len() as u16
        } else {
            let list = config.profiles.len().min(13) as u16;
            let base = if list == 0 { 7 } else { 9 + list };
            base + if self.notice.is_empty() { 0 } else { 3 }
        };
        let area = menu::page(frame, p, rows);
        if area.is_empty() {
            return false;
        }
        let row = |n| menu::row(area, n);
        let selected = config.profiles.iter().nth(self.selected);
        if let (Some(action), Some((name, profile))) = (self.confirm, selected) {
            let (title, note) = match action {
                Action::Use => ("Use connection?", "Start a new conversation. Old messages will not be sent. Unsaved history will be left behind."),
                Action::Remove if profile.oauth_connector.is_some() => ("Disconnect ChatGPT?", "Remove the profile and revoke its OAuth connection. Saved history stays on disk."),
                Action::Remove if profile.api_key_id.is_some() => ("Remove connection?", "Remove this profile and delete its key from the local SecretStore. History stays on disk. This does not revoke the key at the provider."),
                Action::Remove => ("Remove connection?", "Remove the saved profile and its default selection. History and environment variables are not deleted."),
                Action::Test => ("Test connection?", "Request the model catalog. This does not send a prompt or verify inference access."),
                Action::Models => ("Refresh models?", "Request a fresh catalog. Only an explicitly selected model will be saved."),
                _ => unreachable!(),
            };
            return confirm(frame, area, p, title, name, profile, note);
        }
        let heading = Line::from(vec![
            Span::styled("Connections", p.markdown_strong_style()),
            Span::styled(format!("   {} saved", config.profiles.len()), p.muted),
        ]);
        menu::heading(frame, row(0), heading, "A   Add connection", p);
        let gap = u16::from(area.height >= 10);
        let top = 1 + gap;
        let bottom = area.height.saturating_sub(1);
        let footer = if selected.is_none() {
            &[("A", "add"), ("Esc", "close")][..]
        } else if self.action.is_some() {
            &[("Enter", "choose"), ("Esc", "back"), ("↑↓", "move")][..]
        } else {
            &[
                ("Enter", "manage"),
                ("A", "add"),
                ("Esc", "close"),
                ("U", "use"),
                ("E", "edit"),
                ("M", "models"),
                ("T", "test"),
                ("D", "default"),
                ("R", "remove"),
            ][..]
        };
        if bottom > 0 {
            menu::hints(frame, row(bottom), p, footer);
        }
        let notice_rows = if self.notice.is_empty() {
            0
        } else {
            3.min(bottom.saturating_sub(top + 1))
        };
        let content_end = bottom.saturating_sub(notice_rows + gap);
        if notice_rows > 0 {
            frame.render_widget(
                Paragraph::new(aw_editor::display(&self.notice))
                    .style(if self.failed {
                        p.error_style()
                    } else {
                        p.user_marker_style()
                    })
                    .wrap(Wrap { trim: true }),
                Rect {
                    height: notice_rows,
                    ..row(bottom - notice_rows)
                },
            );
        }
        let Some((name, profile)) = selected else {
            frame.render_widget(
                Line::styled("No saved connections", p.text_style()),
                row(top),
            );
            if content_end > top + 2 {
                frame.render_widget(
                    Line::styled(
                        "Press A to choose a provider or configure a custom endpoint.",
                        p.muted,
                    ),
                    row(top + 2),
                );
            }
            return true;
        };
        // Keep the list usable before devoting space to details.
        let visible = if self.action.is_some() {
            7
        } else {
            config.profiles.len().min(3) as u16
        };
        let detail_rows = if content_end >= top + visible + 5 {
            5
        } else {
            0
        };
        let height = content_end.saturating_sub(top + detail_rows);
        if let Some(cursor) = self.action {
            if height > 1 {
                menu::cell(frame, row(top), name, p.user_marker_style());
            }
            let start = top + u16::from(height > 1);
            for (n, i) in
                menu::window(ACTIONS.len(), cursor, height.saturating_sub(start - top)).enumerate()
            {
                let (action, key, mut label, mut detail) = ACTIONS[i];
                if profile.oauth_connector.is_some() {
                    match action {
                        Action::Remove => {
                            label = "Disconnect ChatGPT";
                            detail = "Revoke account access";
                        }
                        Action::Edit => {
                            label = "Saved models";
                            detail = "Choose a model offline";
                        }
                        _ => (),
                    }
                }
                menu::choice(
                    frame,
                    row(start + n as u16),
                    p,
                    cursor == i,
                    &format!("{}   {label}", key.to_ascii_uppercase()),
                    if area.width >= 48 { 30 } else { 0 },
                    Span::styled(detail, p.muted),
                );
            }
        } else {
            let range = menu::window(config.profiles.len(), self.selected, height);
            for (n, (id, item)) in config
                .profiles
                .iter()
                .skip(range.start)
                .take(range.len())
                .enumerate()
            {
                let i = range.start + n;
                let here = active == id;
                let default = config.default_profile.as_ref() == Some(id);
                let tag = match (here, default) {
                    (true, true) => "Selected · Default",
                    (true, false) => "Selected",
                    (false, true) => "Default",
                    _ => "",
                };
                let mut line = row(top + n as u16);
                let show_tag = line.width >= 52 && !tag.is_empty();
                if show_tag {
                    if i == self.selected {
                        frame.buffer_mut().set_style(line, p.selected_style());
                    }
                    frame.render_widget(Line::styled(tag, p.accent).right_aligned(), line);
                    line.width -= tag.width() as u16 + 2;
                }
                let label = if !show_tag && !tag.is_empty() {
                    format!("{id} · {tag}")
                } else {
                    id.clone()
                };
                let column = if line.width >= 32 {
                    (line.width / 2).min(30)
                } else {
                    0
                };
                menu::choice(
                    frame,
                    line,
                    p,
                    i == self.selected,
                    &label,
                    column,
                    Span::styled(item.model.as_deref().unwrap_or("No model"), p.muted),
                );
            }
        }
        if detail_rows > 0 {
            let start = content_end - detail_rows + 1;
            let auth = if profile.oauth_connector.is_some() {
                "ChatGPT · SecretStore".to_owned()
            } else if profile.api_key_id.is_some() {
                if !cfg!(feature = "durable") {
                    "Stored API key · full build required".into()
                } else if aw::connection_keys::available(name, profile) {
                    "API key · local SecretStore".into()
                } else {
                    "Local key unavailable · E to replace".into()
                }
            } else if let Some(key) = &profile.api_key_env {
                let status = if aw::connection_keys::available(name, profile) {
                    "set"
                } else {
                    "not set"
                };
                format!("Env only · {key} · {status}")
            } else {
                "No credential".into()
            };
            for (index, (label, value)) in [
                ("Provider", profile.kind.label()),
                ("Endpoint", &profile.base_url),
                ("Credential", &auth),
                ("Model", profile.model.as_deref().unwrap_or("Not set")),
            ]
            .iter()
            .enumerate()
            {
                let rect = row(start + index as u16);
                frame.render_widget(Line::styled(*label, p.muted), rect);
                let dx = 13.min(rect.width);
                menu::cell(
                    frame,
                    Rect {
                        x: rect.x + dx,
                        width: rect.width - dx,
                        ..rect
                    },
                    value,
                    p.text_style(),
                );
            }
        }
        true
    }
}

fn confirm(
    frame: &mut Frame<'_>,
    mut area: Rect,
    colors: Palette,
    title: &str,
    name: &str,
    profile: &Profile,
    note: &str,
) -> bool {
    let mut lines = vec![
        Line::styled(title, colors.markdown_strong_style()),
        Line::default(),
    ];
    for (value, color) in [
        (name, colors.accent),
        (profile.base_url.as_str(), colors.foreground),
        (
            profile.model.as_deref().unwrap_or("No model"),
            colors.foreground,
        ),
        (note, colors.muted),
    ] {
        lines.extend(super::markdown::wrap_with_prefix(
            Vec::new(),
            vec![Span::styled(aw_editor::display(value), color)],
            area.width.into(),
            false,
        ));
    }
    let ready = lines.len() < usize::from(area.height);
    let height = (lines.len() + 2).min(usize::from(area.height)) as u16;
    area.y += (area.height - height) / 2;
    area.height = height;
    frame.render_widget(Paragraph::new(lines), area);
    let footer = menu::row(area, area.height - 1);
    if ready {
        menu::hints(
            frame,
            footer,
            colors,
            &[("Y", "confirm"), ("Esc", "cancel")],
        );
    } else {
        frame.render_widget(
            Line::styled("Resize to confirm · Esc cancels", colors.warning),
            footer,
        );
    }
    ready
}

fn refresh(host: &mut Host, profile: &Profile) -> Result<Option<Vec<String>>> {
    let _input = TerminalSession::enter(Surface::Alternate { mouse: false })?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let colors = palette_for(&host.ui);
    crate::runtime()?.block_on(async {
        let request = host.check_catalog(profile);
        tokio::pin!(request);
        let mut redraw = true;
        loop {
            if redraw {
                terminal.draw(|frame| {
                    let area = menu::page(frame, colors, 4);
                    frame.render_widget(
                        Line::styled("Requesting model catalog…", colors.user_marker_style()),
                        menu::row(area, 0),
                    );
                    menu::cell(
                        frame,
                        menu::row(area, 1),
                        &profile.base_url,
                        colors.text_style(),
                    );
                    menu::hints(frame, menu::row(area, 3), colors, &[("Esc", "cancel")]);
                })?;
                redraw = false;
            }
            tokio::select! {
                result = &mut request => return result.map(Some),
                _ = tokio::time::sleep(Duration::from_millis(40)) => {
                    if event::poll(Duration::ZERO)? {
                        match event::read()? {
                            Event::Resize(..) => redraw = true,
                            Event::Key(key) if key.code == KeyCode::Esc ||
                                (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)) => return Ok(None),
                            _ => ()
                        }
                    }
                }
            }
        }
    })
}

impl Manager {
    fn perform(
        &mut self,
        action: Action,
        host: &mut Host,
        profiles: &mut Profiles,
    ) -> Result<bool> {
        let name = host
            .file_config
            .profiles
            .keys()
            .nth(self.selected)
            .cloned()
            .unwrap_or_default();
        let mut key = None;
        let update = match action {
            Action::Edit if profiles[&name].oauth_connector.is_some() => {
                let profile = &profiles[&name];
                let ids = profile.effective_models().into_iter().collect::<Vec<_>>();
                let Some(update) = pick_model(&name, profile, &ids, &host.ui)? else {
                    return Ok(false);
                };
                update
            }
            Action::Add | Action::Edit => {
                let existing = (action == Action::Edit)
                    .then(|| (name.as_str(), &host.file_config.profiles[&name]));
                let outcome = onboarding::manage(&host.file_config, existing)?;
                let Some((mut update, draft)) = host.onboarding_update(outcome)? else {
                    return Ok(false);
                };
                key = draft;
                update.make_default = false;
                update
            }
            Action::Use => {
                if profiles[&name].model.is_none() {
                    return Err(aw::Error::Config(
                        "Choose a model before using this connection.".into(),
                    ));
                }
                host.select_connection(&name, profiles)?;
                return Ok(true);
            }
            Action::Default => {
                host.save_connections(
                    profiles,
                    host.file_config.with_default_profile(&name)?,
                    None,
                )?;
                self.notice =
                    format!("{name} is the startup default. Current conversation unchanged.");
                return Ok(false);
            }
            Action::Remove => {
                let notice = host.remove_connection(profiles, &name)?;
                self.select(&host.file_config, &name);
                self.notice = notice.unwrap_or_else(|| format!("Removed {name}."));
                return Ok(false);
            }
            Action::Test | Action::Models => {
                let profile = &profiles[&name];
                let Some(ids) = refresh(host, profile)? else {
                    return Ok(false);
                };
                if action == Action::Test {
                    self.notice = format!(
                        "Catalog reached · {} models · inference not tested",
                        ids.len()
                    );
                    return Ok(false);
                }
                let Some(mut update) = pick_model(&name, profile, &ids, &host.ui)? else {
                    return Ok(false);
                };
                if profile.oauth_connector.is_some() {
                    update.models = ids;
                }
                update
            }
            Action::Close => unreachable!(),
        };
        let name = update.name.clone();
        host.apply_connection(profiles, update, key.as_ref())?;
        self.select(&host.file_config, &name);
        self.notice = format!("Saved {name} · U use now · D make default");
        Ok(false)
    }
}

fn pick_model(
    name: &str,
    profile: &Profile,
    ids: &[String],
    ui: &config::UiConfig,
) -> Result<Option<ProfileUpdate>> {
    let rows: Vec<_> = ids.iter().map(|id| (id.as_str(), id.as_str())).collect();
    Ok(
        onboarding::choose_model(&format!("Save for {name}"), &rows, ui.theme)?.map(|model| {
            let mut update = ProfileUpdate::from_profile(name, profile);
            update.default_model = Some(model);
            update
        }),
    )
}

/// Return true if the live context changed. The caller retains the draft.
pub(crate) fn run(host: &mut Host, profiles: &mut Profiles) -> Result<bool> {
    let initial = host.settings.profile_name.clone();
    let mut manager = Manager::default();
    manager.select(&host.file_config, &host.settings.profile_name);
    loop {
        let name = &host.settings.profile_name;
        let live = &host.settings.profile;
        // A CLI override or saved edit can differ from the running Agent.
        let active = match host.file_config.profiles.get(name) {
            Some(saved)
                if saved.model == live.model
                    && config::destination_fingerprint(saved)?
                        == config::destination_fingerprint(live)? =>
            {
                name.as_str()
            }
            _ => "",
        };
        let action = manager.next(&host.file_config, active)?;
        if action == Action::Close {
            return Ok(initial != host.settings.profile_name);
        }
        match manager.perform(action, host, profiles) {
            Ok(true) => return Ok(true),
            Ok(false) => (),
            Err(error) => {
                manager.failed = true;
                manager.notice = error.to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_needs_a_visible_target_and_can_be_cancelled() {
        let mut config = FileConfig::default();
        config
            .add_connection("desk", config.connection("ollama").unwrap())
            .unwrap();
        let mut manager = Manager::default();
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        assert_eq!(manager.key(key('t'), 1), None);
        assert_eq!(manager.confirm, Some(Action::Test));
        let mut ready = false;
        for (width, height, fits) in [(24, 4, false), (80, 20, true)] {
            let mut terminal =
                Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| ready = manager.draw(frame, &config, "desk"))
                .unwrap();
            assert_eq!(ready, fits);
        }
        assert_eq!(manager.key(key('n'), 1), None);
        assert_eq!(manager.key(key('y'), 1), None);
        assert_eq!(manager.key(key('r'), 1), None);
        assert_eq!(manager.key(key('y'), 1), Some(Action::Remove));
    }
}
