use super::{
    editor::{edit_key, EditMode},
    palette::menu,
    terminal_session::{Surface, TerminalSession},
    theme::{palette_for, Palette},
};
use aw::{
    config::{FileConfig, Preset, Profile, ProfileUpdate, ProviderKind, PRESETS},
    connection_keys::ApiKey,
    Error, Result,
};
use aw_editor::Editor;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::{
    backend::CrosstermBackend,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame, Terminal,
};
use std::io::{self, IsTerminal};
use unicode_width::UnicodeWidthStr;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProviderChoice {
    ChatGptPlan,
    Builtin(&'static Preset),
    Azure,
    CustomChatCompletions,
    CustomResponses,
    Skip,
}

impl ProviderChoice {
    fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::ChatGptPlan)
            .chain(
                PRESETS
                    .iter()
                    .filter(|p| p.name != "llama")
                    .map(Self::Builtin),
            )
            .chain([
                Self::Azure,
                Self::CustomChatCompletions,
                Self::CustomResponses,
                Self::Skip,
            ])
    }

    fn title(self) -> &'static str {
        match self {
            Self::ChatGptPlan => "ChatGPT subscription",
            Self::Builtin(p) => match p.name {
                "openai" => "OpenAI API",
                "openai-responses" => "OpenAI Responses API",
                "anthropic" => "Claude API (Anthropic)",
                "gemini" => "Gemini API (Google)",
                "ollama-cloud" => "Ollama Cloud",
                "ollama" => "Ollama local",
                "llamacpp" => "llama.cpp local",
                "zerogravity" => "ZeroGravity local",
                name => name,
            },
            Self::Azure => "Azure OpenAI",
            Self::CustomChatCompletions => "Custom Chat Completions",
            Self::CustomResponses => "Custom Responses API",
            Self::Skip => "Skip for now",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::ChatGptPlan if cfg!(feature = "oidc") => "Sign in · tokens in SecretStore",
            Self::ChatGptPlan => "Sign-in needs an OIDC build",
            Self::Builtin(p) if p.adapter().tools == aw::config::ToolSupport::Disabled => {
                "Text chat · no tool calling"
            }
            Self::Builtin(p) => p.base_url,
            Self::Azure => "Resource origin + deployment name",
            Self::CustomChatCompletions => "OpenAI-compatible · /chat/completions",
            Self::CustomResponses => "OpenAI-compatible · /responses",
            Self::Skip => "Configure later in Settings",
        }
    }

    fn list_hint(self, width: u16) -> String {
        let Some(setup) = self.preset() else {
            return self.description().into();
        };
        let width = usize::from(width);
        let (hint, compact, prefix) = if cfg!(feature = "durable") {
            ("Save API key or env", "Save key / env", "Key / env ")
        } else {
            ("Environment only", "Env only", "Env only: ")
        };
        match setup.api_key_env {
            Some(name) if hint.len() + 3 + name.len() <= width => format!("{hint} · {name}"),
            Some(name) if prefix.len() + name.len() <= width => format!("{prefix}{name}"),
            None if hint.len() + " (optional)".len() <= width => format!("{hint} (optional)"),
            None if cfg!(feature = "durable") => "Key/env optional".into(),
            None => "Env optional".into(),
            _ if hint.len() <= width => hint.into(),
            _ => compact.into(),
        }
    }

    fn preset(self) -> Option<Setup> {
        match self {
            Self::ChatGptPlan => None,
            Self::Builtin(p) => Some(Setup {
                name: p.name,
                dialect: Some(p.dialect),
                kind: p.kind,
                base_url: p.base_url,
                api_key_env: p.api_key_env,
                custom_endpoint: p.editable_endpoint,
            }),
            Self::Azure => Some(Setup {
                name: "azure",
                dialect: None,
                kind: ProviderKind::Azure,
                base_url: "",
                api_key_env: Some("AZURE_API_KEY"),
                custom_endpoint: true,
            }),
            Self::CustomChatCompletions => Some(Setup {
                name: "openai-compatible",
                dialect: None,
                kind: ProviderKind::Openai,
                base_url: "http://127.0.0.1:8080/v1",
                api_key_env: None,
                custom_endpoint: true,
            }),
            Self::CustomResponses => Some(Setup {
                name: "responses-compatible",
                dialect: None,
                kind: ProviderKind::OpenaiResponses,
                base_url: "https://api.openai.com/v1",
                api_key_env: None,
                custom_endpoint: true,
            }),
            Self::Skip => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Setup {
    dialect: Option<aw::config::Dialect>,
    name: &'static str,
    kind: ProviderKind,
    base_url: &'static str,
    api_key_env: Option<&'static str>,
    custom_endpoint: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Choose,
    Name,
    Endpoint,
    Credentials,
    Discovering,
    Models,
    Model,
    Confirm,
}

struct Wizard {
    step: Step,
    // First launch selects a default. The manager only edits saved settings.
    manage: bool,
    editing: Option<Profile>,
    selected: usize,
    choice: Option<ProviderChoice>,
    profile_name: String,
    endpoint: String,
    api_key_env: String,
    key_entry: bool,
    switch_target: Rect,
    input: Zeroizing<String>,
    key: Option<ApiKey>,
    model: String,
    models: Vec<String>,
    model_selected: usize,
    review_offset: usize,
    editor: Editor,
    notice: String,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            step: Step::Choose,
            manage: false,
            editing: None,
            selected: 0,
            choice: None,
            profile_name: String::new(),
            endpoint: String::new(),
            api_key_env: String::new(),
            key_entry: false,
            switch_target: Rect::default(),
            input: Zeroizing::new(String::new()),
            key: None,
            model: String::new(),
            models: Vec::new(),
            model_selected: 0,
            review_offset: 0,
            editor: Editor::default(),
            notice: String::new(),
        }
    }
}

pub enum OnboardingOutcome {
    Save(Box<ProfileUpdate>, Option<ApiKey>),
    ChatGptPlan { profile_name: String },
    Skip,
}

fn unique_name(config: &FileConfig, base: &str) -> String {
    if !config.profiles.contains_key(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !config.profiles.contains_key(name))
        .expect("bounded configuration")
}

impl Wizard {
    fn manage(edit: Option<(&str, &Profile)>) -> Result<Self> {
        let mut wizard = Self {
            manage: true,
            ..Self::default()
        };
        if let Some((name, profile)) = edit {
            if profile.oauth_connector.is_some() {
                return Err(Error::Denied(
                    "Choose a saved ChatGPT model or disconnect to change accounts",
                ));
            }
            if !cfg!(feature = "durable") && profile.api_key_id.is_some() {
                return Err(Error::Denied("manage stored API keys in the full build"));
            }
            wizard.editing = Some(profile.clone());
            wizard.profile_name = name.into();
            wizard.endpoint = profile.base_url.clone();
            wizard.api_key_env = profile.api_key_env.clone().unwrap_or_default();
            wizard.key_entry = cfg!(feature = "durable") && profile.api_key_env.is_none();
            wizard.model = profile.model.clone().unwrap_or_default();
            wizard
                .editor
                .set(wizard.endpoint.clone())
                .map_err(|e| Error::Config(e.to_string()))?;
            wizard.step = Step::Endpoint;
        }
        Ok(wizard)
    }

    fn choices(&self) -> impl Iterator<Item = ProviderChoice> {
        let query = self.editor.text().trim().to_ascii_lowercase();
        let manage = self.manage;
        ProviderChoice::all().filter(move |choice| {
            if *choice == ProviderChoice::Skip && manage {
                return false;
            }
            query.is_empty()
                || choice.title().to_ascii_lowercase().contains(&query)
                || choice.preset().is_some_and(|p| p.name.contains(&query))
        })
    }

    fn select(&mut self, config: &FileConfig) -> Option<OnboardingOutcome> {
        let choice = self.choices().nth(self.selected)?;
        if choice == ProviderChoice::Skip {
            return Some(OnboardingOutcome::Skip);
        }
        if choice == ProviderChoice::ChatGptPlan {
            return Some(OnboardingOutcome::ChatGptPlan {
                profile_name: unique_name(config, "chatgpt"),
            });
        }

        let preset = choice.preset().expect("non-skip preset");
        self.choice = Some(choice);
        self.profile_name = unique_name(config, preset.name);
        self.endpoint = preset.base_url.to_owned();
        self.api_key_env = preset.api_key_env.unwrap_or("").to_owned();
        self.key_entry = cfg!(feature = "durable")
            && !std::env::var_os(&self.api_key_env).is_some_and(|v| !v.is_empty());
        self.model.clear();
        self.models.clear();
        self.model_selected = 0;
        self.edit_name();
        None
    }

    fn edit_name(&mut self) {
        let _ = self.editor.set(self.profile_name.clone());
        self.step = Step::Name;
    }

    fn kind(&self) -> Option<ProviderKind> {
        self.editing
            .as_ref()
            .map(|p| p.kind)
            .or_else(|| self.choice.and_then(ProviderChoice::preset).map(|p| p.kind))
    }

    fn requires_key(&self) -> bool {
        self.choice
            .and_then(ProviderChoice::preset)
            .is_some_and(|p| p.api_key_env.is_some())
    }

    fn stored_key(&self) -> Option<aw::config::StoredKey> {
        if !self.key_entry {
            return None;
        }
        if let Some(key) = &self.key {
            return Some(key.id(&self.profile_name));
        }
        self.editing
            .as_ref()
            .filter(|p| p.base_url == self.endpoint)?
            .api_key_id
            .clone()
    }

    fn clear_input(&mut self) {
        self.input.zeroize();
        self.key = None;
        self.notice.clear();
    }

    fn switch_source(&mut self, event: &Event) -> bool {
        if self.step != Step::Credentials || !cfg!(feature = "durable") {
            return false;
        }
        let switch = match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Tab | KeyCode::BackTab => true,
                KeyCode::Up => !self.key_entry,
                KeyCode::Down => self.key_entry,
                _ => false,
            },
            Event::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => self
                .switch_target
                .contains((mouse.column, mouse.row).into()),
            _ => false,
        };
        if !switch {
            return false;
        }
        self.clear_input();
        self.key_entry = !self.key_entry;
        self.back_to_credentials();
        true
    }

    fn paste(&mut self, text: String) {
        let text = Zeroizing::new(text);
        if self.step == Step::Credentials {
            if self.key_entry {
                self.append_secret(&text);
                return;
            }
            // Keep non-name pastes out of the visible editor and its undo history.
            if !text.bytes().enumerate().all(|(i, b)| {
                b == b'_'
                    || b.is_ascii_alphabetic()
                    || ((i > 0 || self.editor.cursor() > 0) && b.is_ascii_digit())
            }) {
                self.notice = "Variable name only. Do not paste a key here.".into();
                return;
            }
            self.notice.clear();
        }
        if !matches!(self.step, Step::Confirm | Step::Discovering) {
            if text.chars().any(char::is_control) || self.editor.insert(&text).is_err() {
                self.notice = "Paste a single line within the input limit.".into();
            }
            self.selected = 0;
            self.model_selected = 0;
        }
    }

    fn append_secret(&mut self, text: &str) {
        if self.input.len() + text.len() > ApiKey::MAX_LEN
            || !text.bytes().all(|c| c.is_ascii_graphic())
        {
            self.clear_input();
            self.notice =
                "Enter one key without spaces (up to 8192 bytes), or Ctrl+U to clear.".into();
            return;
        }
        self.notice.clear();
        self.key = None;
        // Don't leave partial keys behind when the string grows.
        if self.input.is_empty() {
            self.input.reserve_exact(ApiKey::MAX_LEN);
        }
        self.input.push_str(text);
    }

    fn input_prompt(&self) -> &'static str {
        match self.step {
            Step::Name => "Connection name (unique profile ID)",
            Step::Endpoint if self.kind() == Some(ProviderKind::Azure) => {
                "Resource origin (https://RESOURCE.openai.azure.com)"
            }
            Step::Credentials if self.key_entry && self.stored_key().is_some() => {
                "Replace API key (blank keeps it)"
            }
            Step::Credentials if self.key_entry && self.requires_key() => "API key",
            Step::Credentials if self.key_entry => "API key (optional)",
            Step::Credentials if self.kind() == Some(ProviderKind::Azure) => {
                "Azure API key environment variable"
            }
            Step::Model if self.kind() == Some(ProviderKind::Azure) => {
                "Azure deployment name (not the model family)"
            }
            Step::Endpoint => "Provider base URL",
            Step::Credentials if self.requires_key() => "API key environment variable",
            Step::Credentials => "API key environment variable (optional)",
            Step::Model => "Enter a model ID",
            _ => "",
        }
    }

    fn submit_input(&mut self, config: &FileConfig) -> Result<()> {
        let value = self.editor.text().trim().to_owned();
        match self.step {
            Step::Name => {
                if aw::config::validate_profile_name(&value).is_err() || value == "__unconfigured" {
                    self.notice = "Use a short name with letters, digits or . _ - @ :".into();
                    return Ok(());
                }
                if config.profiles.contains_key(&value) {
                    self.notice = "That connection already exists. Choose another name.".into();
                    return Ok(());
                }
                self.profile_name = value;
                let preset = self
                    .choice
                    .and_then(ProviderChoice::preset)
                    .expect("chosen preset");
                if preset.custom_endpoint {
                    let _ = self.editor.set(self.endpoint.clone());
                    self.step = Step::Endpoint;
                } else {
                    self.back_to_credentials();
                }
            }
            Step::Endpoint => {
                if value.is_empty() {
                    self.notice = "Endpoint is required.".into();
                    return Ok(());
                }
                let kind = self.kind().expect("chosen provider");
                if value != self.endpoint || self.editing.is_none() {
                    Profile::for_endpoint(kind, &value).endpoint()?;
                }
                if !self.endpoint.is_empty() && self.endpoint != value {
                    self.clear_input();
                    self.key_entry = cfg!(feature = "durable");
                    self.api_key_env.clear();
                    self.model.clear();
                    self.models.clear();
                }
                self.endpoint = value;
                self.back_to_credentials();
            }
            Step::Credentials => {
                let manual = self.manage || self.kind() == Some(ProviderKind::Azure);
                // A rejected paste must not submit the previous credential on Enter.
                if !self.notice.is_empty() {
                    return Ok(());
                }
                if self.key_entry {
                    if !self.input.is_empty() {
                        self.key = Some(ApiKey::new(std::mem::take(&mut self.input))?);
                    }
                    if self.requires_key() && self.stored_key().is_none() {
                        self.notice =
                            "Paste an API key or press Tab for an environment variable.".into();
                        return Ok(());
                    }
                } else if value.is_empty() && self.requires_key() {
                    self.notice = "Enter the environment variable name, not the key.".into();
                    return Ok(());
                } else {
                    self.api_key_env = value;
                }
                self.discovery_profile()?;
                self.editor.clear();
                self.step = if manual {
                    let _ = self.editor.set(self.model.clone());
                    Step::Model
                } else {
                    Step::Discovering
                };
            }
            Step::Model => {
                if value.is_empty() {
                    self.notice = "Enter a model ID, or go back and retry discovery.".into();
                    return Ok(());
                }
                aw::config::validate_model(&value)?;
                if self.kind() == Some(ProviderKind::Azure) {
                    self.discovery_profile()?.inference_endpoint(&value)?;
                }
                self.model = value;
                self.editor.clear();
                self.review_offset = 0;
                self.step = Step::Confirm;
            }
            _ => {}
        }
        self.notice.clear();
        Ok(())
    }

    fn discovery_profile(&self) -> Result<Profile> {
        let mut profile = if let Some(original) = &self.editing {
            let mut profile = original.clone();
            if self.endpoint != original.base_url {
                profile.apply_api_overrides(None, Some(&self.endpoint), None)?;
            }
            profile
        } else {
            let preset = self
                .choice
                .and_then(ProviderChoice::preset)
                .ok_or_else(|| Error::Config("provider choice missing".into()))?;
            let mut profile = Profile::for_endpoint(preset.kind, &self.endpoint);
            profile.dialect = preset.dialect;
            profile
        };
        profile.api_key_env = self.key_reference();
        profile.api_key_id = self.stored_key();
        profile.validate()?;
        Ok(profile)
    }

    fn apply_discovery(&mut self, result: Result<Vec<String>>) {
        match result {
            Ok(models) if !models.is_empty() => {
                self.models = models;
                self.model_selected = 0;
                self.notice.clear();
                self.step = Step::Models;
            }
            Ok(_) => {
                self.models.clear();
                self.editor.clear();
                self.notice =
                    "Automatic model discovery returned no usable models. Enter a model ID manually."
                        .into();
                self.step = Step::Model;
            }
            Err(error) => {
                self.models.clear();
                self.editor.clear();
                self.notice = format!(
                    "Automatic model discovery unavailable: {}. Enter a model ID manually.",
                    crate::terminal::safe_text(&error.to_string())
                );
                self.step = Step::Model;
            }
        }
    }

    fn model_rows(&self) -> Vec<(&str, &str)> {
        matching_models(
            self.models.iter().map(|id| (id.as_str(), id.as_str())),
            self.editor.text(),
        )
    }

    fn choose_discovered_model(&mut self) {
        let model = self
            .model_rows()
            .get(self.model_selected)
            .map(|&(_, id)| id.to_owned());
        self.editor.clear();
        self.notice.clear();
        if let Some(model) = model {
            self.model = model;
            self.review_offset = 0;
            self.step = Step::Confirm;
        } else {
            self.step = Step::Model;
        }
    }

    fn key_reference(&self) -> Option<String> {
        let name = self.api_key_env.trim();
        (!self.key_entry && !name.is_empty()).then(|| name.to_owned())
    }

    fn update(&self) -> ProfileUpdate {
        if let Some(original) = &self.editing {
            let mut update = ProfileUpdate::from_profile(&self.profile_name, original);
            if self.endpoint != original.base_url {
                update.base_url.clone_from(&self.endpoint);
                update.allow_insecure_http = false;
                update.models.clear();
                (update.token_field, update.include_usage) =
                    Preset::wire_defaults(original.kind, &self.endpoint);
            }
            update.default_model = Some(self.model.clone());
            update.api_key_env = self.key_reference();
            update.api_key_id = self.stored_key();
            return update;
        }
        let preset = self
            .choice
            .and_then(ProviderChoice::preset)
            .expect("chosen preset");
        let (token_field, include_usage) = Preset::wire_defaults(preset.kind, &self.endpoint);
        ProfileUpdate {
            dialect: preset.dialect,
            name: self.profile_name.clone(),
            kind: preset.kind,
            base_url: self.endpoint.clone(),
            default_model: Some(self.model.clone()),
            // A discovered catalog is not an allowlist. Only the confirmed ID is selected.
            models: Vec::new(),
            api_key_env: self.key_reference(),
            api_key_id: self.stored_key(),
            oauth_connector: None,
            oauth_host_id: None,
            allow_insecure_http: false,
            token_field,
            include_usage,
            make_default: !self.manage,
        }
    }

    fn back_to_credentials(&mut self) {
        self.switch_target = Rect::default();
        self.editor.clear();
        if !self.key_entry {
            let _ = self.editor.set(self.api_key_env.clone());
        }
        self.step = Step::Credentials;
    }

    fn back(&mut self) {
        match self.step {
            Step::Choose => {}
            Step::Name => {
                self.selected = 0;
                self.editor.clear();
                self.step = Step::Choose;
            }
            Step::Endpoint => self.edit_name(),
            Step::Credentials => {
                self.clear_input();
                if self.editing.is_some()
                    || self
                        .choice
                        .and_then(ProviderChoice::preset)
                        .is_some_and(|p| p.custom_endpoint)
                {
                    let _ = self.editor.set(self.endpoint.clone());
                    self.step = Step::Endpoint;
                } else {
                    self.edit_name();
                }
            }
            Step::Discovering => self.back_to_credentials(),
            Step::Models => self.back_to_credentials(),
            Step::Model => {
                if self.models.is_empty() {
                    self.back_to_credentials();
                } else {
                    self.editor.clear();
                    self.model_selected = self
                        .models
                        .iter()
                        .position(|model| model == &self.model)
                        .unwrap_or(0);
                    self.step = Step::Models;
                }
            }
            Step::Confirm => {
                if let Some(index) = self.models.iter().position(|model| model == &self.model) {
                    self.model_selected = index;
                    self.step = Step::Models;
                } else {
                    let _ = self.editor.set(self.model.clone());
                    self.step = Step::Model;
                }
            }
        }
        self.notice.clear();
    }
}

/// Search only the supplied catalog. The second field is always the provider ID.
fn matching_models<'a>(
    models: impl Iterator<Item = (&'a str, &'a str)>,
    query: &str,
) -> Vec<(&'a str, &'a str)> {
    let query = query.trim().to_lowercase();
    models
        .filter(|(name, id)| {
            query.is_empty()
                || name.to_lowercase().contains(&query)
                || (name != id && id.to_lowercase().contains(&query))
        })
        .collect()
}

fn model_key(key: KeyEvent, selected: &mut usize, editor: &mut Editor, len: usize) -> Result<()> {
    let last = len.saturating_sub(1);
    match key.code {
        KeyCode::Up => *selected = selected.saturating_sub(1),
        KeyCode::Down => *selected = (*selected + 1).min(last),
        KeyCode::PageUp => *selected = selected.saturating_sub(8),
        KeyCode::PageDown => *selected = (*selected + 8).min(last),
        KeyCode::Home => *selected = 0,
        KeyCode::End => *selected = last,
        _ => {
            let before = editor.text().to_owned();
            edit_key(editor, key, EditMode::SingleLine)
                .map_err(|error| Error::Config(error.to_string()))?;
            if editor.text() != before {
                *selected = 0;
            }
        }
    }
    Ok(())
}

fn draw_models(
    frame: &mut Frame<'_>,
    colors: Palette,
    provider: &str,
    editor: &Editor,
    models: &[(&str, &str)],
    selected: usize,
    manual: bool,
) {
    let area = menu::page(frame, colors, 23);
    let title = Line::from(vec![
        Span::styled("Choose model", colors.markdown_strong_style()),
        Span::styled(format!("  ·  {provider}"), colors.muted),
    ]);
    let note = match models.get(selected) {
        Some(&(_, id)) if id.width() > usize::from(area.width) => {
            format!(
                "…{}",
                menu::tail(id, usize::from(area.width.saturating_sub(1)))
            )
        }
        Some(&(name, id)) if name != id || id.width() + 2 > usize::from(area.width) => {
            id.to_owned()
        }
        _ => "Choosing a model does not send a prompt.".to_owned(),
    };
    let esc = if manual { "back" } else { "cancel" };
    let list = menu::search_page(
        frame,
        area,
        colors,
        (
            title,
            &format!(
                "{} {}",
                models.len(),
                if models.len() == 1 { "model" } else { "models" }
            ),
        ),
        (editor, "Filter models…"),
        &note,
        &[
            ("↑↓", "move"),
            ("Enter", "select"),
            ("Esc", esc),
            ("PgUp/PgDn", "page"),
        ],
    );
    let visible = menu::window(models.len() + usize::from(manual), selected, list.height);
    for (rect, index) in list.rows().zip(visible) {
        let (name, id) = models
            .get(index)
            .copied()
            .unwrap_or(("Enter model ID manually…", ""));
        let column = if name != id && rect.width >= 40 {
            rect.width / 2
        } else {
            0
        };
        menu::choice(
            frame,
            rect,
            colors,
            index == selected,
            name,
            column,
            Span::styled(id, colors.muted),
        );
    }
    if models.is_empty() && !manual {
        frame.render_widget(Line::styled("No matching models", colors.muted), list);
    }
}

fn draw_providers(frame: &mut Frame<'_>, wizard: &Wizard, colors: Palette) {
    let area = menu::page(frame, colors, 25);
    let selected = wizard.selected;
    let count = wizard.choices().count();
    let title = if wizard.manage {
        "Add connection"
    } else {
        "Choose a provider"
    };
    let note = match wizard.choices().nth(selected) {
        Some(choice) if area.width < 40 => choice.list_hint(area.width),
        Some(choice) => choice.description().to_owned(),
        None => String::new(),
    };
    let list = menu::search_page(
        frame,
        area,
        colors,
        (
            Line::styled(title, colors.markdown_strong_style()),
            &format!("{count} choices"),
        ),
        (&wizard.editor, "Search providers or APIs…"),
        &note,
        &[
            ("↑↓", "move"),
            ("Enter", "continue"),
            ("Esc", if wizard.manage { "cancel" } else { "skip" }),
            ("PgUp/PgDn", "page"),
        ],
    );
    let range = menu::window(count, selected, list.height);
    for (rect, (index, choice)) in list
        .rows()
        .zip(wizard.choices().enumerate().skip(range.start))
    {
        let column = if rect.width >= 40 {
            (rect.width / 2).clamp(26, 34)
        } else {
            0
        };
        menu::choice(
            frame,
            rect,
            colors,
            index == selected,
            choice.title(),
            column,
            Span::styled(choice.list_hint(rect.width - column), colors.muted),
        );
    }
    if count == 0 {
        frame.render_widget(Line::styled("No matching providers", colors.muted), list);
    }
}

fn draw_review(frame: &mut Frame<'_>, area: Rect, wizard: &mut Wizard, colors: Palette) -> bool {
    let mut lines = Vec::new();
    let kind = wizard.kind().expect("provider selected");
    let auth = if wizard.key.is_some() {
        ("Auth", "Save API key · local SecretStore")
    } else if wizard.stored_key().is_some() {
        ("Auth", "Keep API key · local SecretStore")
    } else if wizard.key_entry || wizard.api_key_env.is_empty() {
        ("Auth", "None")
    } else {
        ("Env only", wizard.api_key_env.as_str())
    };
    for (label, value) in [
        ("Profile", wizard.profile_name.as_str()),
        ("Provider", kind.label()),
        ("Endpoint", wizard.endpoint.as_str()),
        ("Model", wizard.model.as_str()),
        auth,
    ] {
        let mut prefix = vec![Span::styled(format!("{label:<10}"), colors.muted)];
        if area.width < 20 {
            lines.push(Line::from(std::mem::take(&mut prefix)));
        }
        lines.extend(super::markdown::wrap_with_prefix(
            prefix,
            vec![Span::styled(aw_editor::display(value), colors.foreground)],
            usize::from(area.width),
            true,
        ));
    }
    let max = lines.len().saturating_sub(usize::from(area.height));
    wizard.review_offset = wizard.review_offset.min(max);
    frame.render_widget(
        Paragraph::new(
            lines
                .into_iter()
                .skip(wizard.review_offset)
                .collect::<Vec<_>>(),
        ),
        area,
    );
    max > 0
}

fn draw_sources(frame: &mut Frame<'_>, area: Rect, wizard: &Wizard, colors: Palette) -> Rect {
    let variable = wizard
        .choice
        .and_then(ProviderChoice::preset)
        .and_then(|preset| preset.api_key_env);
    let env = match variable {
        Some(name) => format!("Save name only · e.g. {name}"),
        None => "Save name only".into(),
    };
    let save = if area.width < 40 {
        "Save API key locally"
    } else {
        "Save API key"
    };
    let mut target = Rect::default();
    for (index, (direct, label, detail)) in [
        (true, save, "Local SecretStore · masked input"),
        (false, "Environment variable", env.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        let row = menu::row(area, index as u16);
        let selected = wizard.key_entry == direct;
        menu::choice(
            frame,
            row,
            colors,
            selected,
            label,
            if row.width >= 40 { 25 } else { 0 },
            Span::styled(detail, colors.muted),
        );
        if !selected {
            target = row;
        }
    }
    target
}

fn draw(frame: &mut Frame<'_>, wizard: &mut Wizard, colors: Palette) {
    wizard.switch_target = Rect::default();
    let provider = if wizard.editing.is_some() {
        wizard.profile_name.as_str()
    } else {
        wizard.choice.map_or("", ProviderChoice::title)
    };
    let title = match wizard.step {
        Step::Choose => return draw_providers(frame, wizard, colors),
        Step::Models => {
            return draw_models(
                frame,
                colors,
                provider,
                &wizard.editor,
                &wizard.model_rows(),
                wizard.model_selected,
                true,
            )
        }
        Step::Confirm => "Save this profile?",
        Step::Discovering => "Discovering available models…",
        Step::Credentials if !wizard.key_entry && frame.area().width < 44 => {
            if wizard.requires_key() {
                "Key variable name"
            } else {
                "Key variable (optional)"
            }
        }
        _ => wizard.input_prompt(),
    };
    let area = menu::page(
        frame,
        colors,
        match wizard.step {
            Step::Confirm => 15,
            Step::Credentials => 13,
            _ => 11,
        },
    );
    if area.is_empty() {
        return;
    }
    let gap =
        u16::from(area.height >= 9 && (wizard.step != Step::Credentials || area.height >= 12));
    let header = u16::from(area.height >= 2 || wizard.step == Step::Discovering);
    let notice = !wizard.notice.is_empty();
    let footer =
        u16::from(area.height >= 3 + u16::from(notice) && wizard.step != Step::Discovering);
    if header != 0 {
        menu::heading(
            frame,
            menu::row(area, 0),
            Line::styled(title, colors.markdown_strong_style()),
            provider,
            colors,
        );
    }
    let top = header + gap;
    let mut body = Rect {
        y: area.y + top,
        height: area.height - top - footer - gap,
        ..area
    };
    if wizard.step == Step::Credentials && cfg!(feature = "durable") && body.height >= 4 {
        wizard.switch_target = draw_sources(frame, body, wizard, colors);
        body.y += 2 + gap;
        body.height -= 2 + gap;
    }
    let mut scroll = false;
    match wizard.step {
        Step::Discovering => {
            let key = if wizard.key.is_some() {
                "API key draft · not saved yet"
            } else if wizard.stored_key().is_some() {
                "API key · local SecretStore"
            } else if wizard.key_entry || wizard.api_key_env.is_empty() {
                "No credential"
            } else {
                "Environment variable only"
            };
            frame.render_widget(
                Paragraph::new(format!("{}\n{key}", aw_editor::display(&wizard.endpoint)))
                    .style(Style::default().fg(colors.muted))
                    .wrap(Wrap { trim: true }),
                body,
            );
            return;
        }
        Step::Confirm => {
            let notes = if notice {
                2.min(body.height.saturating_sub(1))
            } else {
                u16::from(body.height >= 7)
            };
            body.height -= notes;
            scroll = draw_review(frame, body, wizard, colors);
            body = Rect {
                y: body.bottom(),
                height: notes,
                ..body
            };
        }
        Step::Credentials if wizard.key_entry => {
            let masked = if !wizard.input.is_empty() {
                "••••••••"
            } else if wizard.key.is_some() {
                "New API key entered"
            } else if wizard.stored_key().is_some() {
                "Stored key · type to replace"
            } else {
                "Paste or type a key…"
            };
            menu::cell(
                frame,
                menu::row(body, 0),
                masked,
                colors.user_marker_style(),
            );
            body.y += 1 + gap;
            body.height = body.height.saturating_sub(1 + gap);
        }
        _ => {
            let placeholder = if wizard.step == Step::Credentials {
                "Variable name, not a key"
            } else {
                ""
            };
            menu::field(
                frame,
                menu::row(body, 0),
                colors,
                &wizard.editor,
                placeholder,
                None,
            );
            body.y += 1 + gap;
            body.height -= 1 + gap;
        }
    }
    let note = if notice {
        aw_editor::display(&wizard.notice)
    } else {
        match wizard.step {
            Step::Credentials => {
                let source = if wizard.key_entry {
                    "Encrypted on save. Master key stored alongside. Ctrl+U clears the draft."
                } else if !cfg!(feature = "durable") {
                    "Environment only in this build. Enter the variable name, not the key."
                } else if wizard
                    .editing
                    .as_ref()
                    .is_some_and(|p| p.api_key_id.is_some())
                {
                    "Name only, or blank for no auth. Saving removes the stored key."
                } else {
                    "Enter the variable name, not the key. Only the name is saved."
                };
                if wizard.manage || wizard.kind() == Some(ProviderKind::Azure) {
                    format!("{source}\nEnter continues offline.")
                } else {
                    format!(
                        "Enter may load models from {}.\n{source}",
                        aw_editor::display(&wizard.endpoint)
                    )
                }
            }
            Step::Endpoint if wizard.editing.is_some() => {
                "Changing servers clears credentials, model settings and custom CA.".to_owned()
            }
            Step::Model if wizard.manage && wizard.kind() != Some(ProviderKind::Azure) => {
                format!(
                    "Enter a model ID or press Ctrl+R to load models from {}.",
                    aw_editor::display(&wizard.endpoint)
                )
            }
            Step::Confirm if wizard.manage => {
                "Saves this connection only. Use it or make it default separately.".to_owned()
            }
            Step::Confirm => {
                "Saving sets the default. No provider request is made while saving.".to_owned()
            }
            _ => String::new(),
        }
    };
    let style = if notice {
        colors.error_style()
    } else {
        Style::default().fg(colors.muted)
    };
    frame.render_widget(
        Paragraph::new(note).style(style).wrap(Wrap { trim: true }),
        body,
    );
    if footer != 0 {
        let enter = if wizard.step == Step::Confirm {
            "save"
        } else {
            "continue"
        };
        let back = if wizard.editing.is_some() && wizard.step == Step::Endpoint {
            "cancel"
        } else {
            "back"
        };
        let mut keys = vec![
            ("Enter", enter),
            ("Esc", back),
            ("Ctrl+C", if wizard.manage { "cancel" } else { "skip" }),
        ];
        if wizard.step == Step::Credentials && cfg!(feature = "durable") {
            let action = if wizard.key_entry {
                "use env"
            } else {
                "use key"
            };
            keys.insert(0, ("Tab", action));
        }
        if scroll {
            keys.insert(0, ("↑↓", "review"));
        }
        menu::hints(frame, menu::row(area, area.height - 1), colors, &keys);
    }
}

#[cfg(feature = "oidc")]
pub fn choose_chatgpt_model(
    models: &[aw::oidc_flow::ChatGptPlanModel],
    theme_mode: aw::config::ThemeMode,
) -> Result<Option<String>> {
    let rows: Vec<_> = models
        .iter()
        .map(|m| (m.display_name.as_str(), m.slug.as_str()))
        .collect();
    choose_model("ChatGPT", &rows, theme_mode)
}

pub(super) fn choose_model(
    title: &str,
    models: &[(&str, &str)],
    theme_mode: aw::config::ThemeMode,
) -> Result<Option<String>> {
    if models.is_empty() {
        return Err(Error::Config("No selectable models in this catalog".into()));
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Config(
            "Model selection requires an interactive terminal".into(),
        ));
    }
    let _session = TerminalSession::enter(Surface::Alternate { mouse: false })?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut selected = 0usize;
    let mut editor = Editor::default();
    let colors = palette_for(&aw::config::UiConfig {
        theme: theme_mode,
        ..Default::default()
    });
    loop {
        let rows = matching_models(models.iter().copied(), editor.text());
        terminal
            .draw(|frame| draw_models(frame, colors, title, &editor, &rows, selected, false))?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            continue;
        }
        match key.code {
            KeyCode::Enter => {
                if let Some(&(_, id)) = rows.get(selected) {
                    return Ok(Some(id.to_owned()));
                }
            }
            KeyCode::Esc => return Ok(None),
            _ => model_key(key, &mut selected, &mut editor, rows.len())?,
        }
    }
}

pub fn run_with_discovery(
    config: &FileConfig,
    discover: &mut dyn FnMut(&Profile) -> Result<Vec<String>>,
) -> Result<OnboardingOutcome> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Config(
            "first-run onboarding requires a terminal; use explicit CLI/config options instead"
                .into(),
        ));
    }
    run(config, Wizard::default(), discover)
}

pub(super) fn manage(
    config: &FileConfig,
    edit: Option<(&str, &Profile)>,
) -> Result<OnboardingOutcome> {
    run(config, Wizard::manage(edit)?, &mut |profile| {
        crate::runtime()?.block_on(aw::discovery::discover_models(profile))
    })
}

fn run(
    config: &FileConfig,
    mut wizard: Wizard,
    discover: &mut dyn FnMut(&Profile) -> Result<Vec<String>>,
) -> Result<OnboardingOutcome> {
    // The invoking presenter has released input. Drop the terminal before the
    // guard returns the alternate buffer to its owner, including on OAuth handoff.
    let _session = TerminalSession::enter(Surface::Alternate {
        mouse: cfg!(feature = "durable"),
    })?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let colors = palette_for(&config.ui);

    loop {
        terminal.draw(|frame| draw(frame, &mut wizard, colors))?;

        if wizard.step == Step::Discovering {
            let result = wizard.discovery_profile().and_then(|mut profile| {
                config.bind_model_policy(&wizard.profile_name, &mut profile);
                if let Some(key) = &wizard.key {
                    crate::runtime()?.block_on(key.models(&profile))
                } else {
                    discover(&profile)
                }
            });
            wizard.apply_discovery(result);
            continue;
        }

        let event = event::read()?;
        if wizard.switch_source(&event) {
            continue;
        }
        if let Event::Paste(text) = event {
            wizard.paste(text);
            continue;
        }
        let Event::Key(key) = event else {
            continue;
        };
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(OnboardingOutcome::Skip);
        }

        match wizard.step {
            Step::Choose => match key.code {
                KeyCode::Esc => return Ok(OnboardingOutcome::Skip),
                KeyCode::Enter => {
                    if let Some(outcome) = wizard.select(config) {
                        return Ok(outcome);
                    }
                }
                _ => {
                    let len = wizard.choices().count();
                    model_key(key, &mut wizard.selected, &mut wizard.editor, len)?;
                }
            },
            Step::Name | Step::Endpoint | Step::Credentials | Step::Model => match key.code {
                KeyCode::Esc if wizard.step == Step::Endpoint && wizard.editing.is_some() => {
                    return Ok(OnboardingOutcome::Skip)
                }
                KeyCode::Esc => wizard.back(),
                KeyCode::Char('r')
                    if key.modifiers.contains(KeyModifiers::CONTROL)
                        && wizard.step == Step::Model
                        && wizard.kind() != Some(ProviderKind::Azure) =>
                {
                    wizard.editor.clear();
                    wizard.step = Step::Discovering;
                }
                KeyCode::Enter => {
                    if let Err(error) = wizard.submit_input(config) {
                        wizard.notice = crate::terminal::safe_text(&error.to_string());
                    }
                }
                code if wizard.step == Step::Credentials && wizard.key_entry => match code {
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        wizard.clear_input()
                    }
                    KeyCode::Backspace => {
                        wizard.input.pop();
                    }
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        wizard.append_secret(c.encode_utf8(&mut [0; 4]))
                    }
                    _ => {}
                },
                _ => {
                    edit_key(&mut wizard.editor, key, EditMode::SingleLine)
                        .map_err(|error| Error::Config(error.to_string()))?;
                    wizard.notice.clear();
                }
            },
            Step::Models => match key.code {
                KeyCode::Esc => wizard.back(),
                KeyCode::Enter => wizard.choose_discovered_model(),
                _ => {
                    let len = wizard.model_rows().len() + 1;
                    model_key(key, &mut wizard.model_selected, &mut wizard.editor, len)?;
                }
            },
            Step::Discovering => unreachable!("discovery is handled before reading input"),
            Step::Confirm => match key.code {
                KeyCode::Esc => wizard.back(),
                KeyCode::Up => wizard.review_offset = wizard.review_offset.saturating_sub(1),
                KeyCode::Down => wizard.review_offset = wizard.review_offset.saturating_add(1),
                KeyCode::Enter => {
                    let update = wizard.update();
                    match aw::config::apply_profile_update(config, update.clone()) {
                        Ok(_) => return Ok(OnboardingOutcome::Save(Box::new(update), wizard.key)),
                        Err(error) => {
                            wizard.notice = error.to_string();
                        }
                    }
                }
                _ => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_names_do_not_overwrite_existing_profile() {
        let mut cfg = FileConfig::default();
        cfg.profiles.insert(
            "ollama".into(),
            aw::config::builtins().remove("ollama").unwrap(),
        );
        assert_eq!(unique_name(&cfg, "ollama"), "ollama-2");
    }

    fn builtin(name: &str) -> Setup {
        ProviderChoice::all()
            .filter_map(ProviderChoice::preset)
            .find(|p| p.name == name)
            .unwrap()
    }

    #[test]
    fn native_anthropic_setup_uses_api_credential_reference_not_consumer_oauth() {
        let preset = builtin("anthropic");
        assert_eq!(preset.kind, ProviderKind::Anthropic);
        assert_eq!(preset.base_url, "https://api.anthropic.com/v1");
        assert_eq!(preset.api_key_env, Some("ANTHROPIC_API_KEY"));
        assert!(!preset.custom_endpoint);
    }

    #[test]
    fn native_gemini_setup_uses_google_ai_studio_credential_reference() {
        let preset = builtin("gemini");
        assert_eq!(preset.kind, ProviderKind::Gemini);
        assert_eq!(
            preset.base_url,
            "https://generativelanguage.googleapis.com/v1beta"
        );
        assert_eq!(preset.api_key_env, Some("GEMINI_API_KEY"));
        assert!(!preset.custom_endpoint);
    }

    #[test]
    fn cloud_preset_uses_env_reference_not_secret() {
        let preset = builtin("ollama-cloud");
        assert_eq!(preset.base_url, "https://ollama.com");
        assert_eq!(preset.api_key_env, Some("OLLAMA_API_KEY"));
        assert_eq!(preset.kind, ProviderKind::Ollama);
    }

    #[test]
    fn editing_is_offline_and_moving_does_not_carry_credentials_or_models() {
        let mut config = FileConfig::default();
        let mut profile = config.connection("ollama").unwrap();
        profile.model = Some("old".into());
        profile.models.push("allowed".into());
        profile.api_key_env = Some("LOCAL_TOKEN".into());
        profile.max_tokens = Some(256);
        config.add_connection("desk", profile.clone()).unwrap();
        let mut wizard = Wizard::manage(Some(("desk", &profile))).unwrap();
        for _ in 0..3 {
            wizard.submit_input(&config).unwrap();
        }
        assert_eq!(wizard.step, Step::Confirm);
        assert!(!wizard.update().make_default);
        let (_, same) = aw::config::apply_profile_update(&config, wizard.update()).unwrap();
        assert_eq!(same.max_tokens, Some(256));
        assert_eq!(same.api_key_env, profile.api_key_env);
        assert_eq!(same.models, profile.models);

        let mut wizard = Wizard::manage(Some(("desk", &profile))).unwrap();
        wizard.editor.set("http://127.0.0.1:9191").unwrap();
        wizard.submit_input(&config).unwrap();
        assert!(wizard.editor.is_empty());
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Model);
        assert!(wizard.editor.is_empty());
        wizard.editor.set("new").unwrap();
        wizard.submit_input(&config).unwrap();
        let (_, moved) = aw::config::apply_profile_update(&config, wizard.update()).unwrap();
        assert!(moved.api_key_env.is_none());
        assert!(moved.models.is_empty());
        assert!(moved.max_tokens.is_none());
        assert_eq!(moved.model.as_deref(), Some("new"));
    }

    fn render(
        terminal: &mut Terminal<ratatui::backend::TestBackend>,
        wizard: &mut Wizard,
    ) -> String {
        let colors = super::super::theme::palette(aw::config::ThemeMode::Dark);
        terminal.draw(|frame| draw(frame, wizard, colors)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn key_provider_hints_match_build_capabilities() {
        for choice in ProviderChoice::all() {
            let Some(name) = choice.preset().and_then(|p| p.api_key_env) else {
                continue;
            };
            let hint = choice.list_hint(66);
            assert!(hint.contains(name));
            assert_eq!(
                hint.contains("Save API key or env"),
                cfg!(feature = "durable")
            );
            assert_eq!(
                hint.contains("Environment only"),
                !cfg!(feature = "durable")
            );
        }
    }

    #[test]
    fn stored_key_edits_keep_the_reference_or_require_the_full_build() {
        let config = FileConfig::default();
        let mut profile = config.connection("openai").unwrap();
        profile.model = Some("fixture".into());
        profile.api_key_env = None;
        profile.api_key_id = Some(aw::config::StoredKey::fresh().unwrap());
        let edit = Wizard::manage(Some(("desk", &profile)));
        if !cfg!(feature = "durable") {
            assert!(edit.is_err());
            return;
        }
        let mut wizard = edit.unwrap();
        for _ in 0..3 {
            wizard.submit_input(&config).unwrap();
        }
        assert_eq!(wizard.step, Step::Confirm);
        let update = wizard.update();
        assert_eq!(update.api_key_id, profile.api_key_id);
        assert!(update.api_key_env.is_none());
        assert!(wizard.key.is_none());
    }

    #[cfg(feature = "durable")]
    #[test]
    fn source_switch_masks_and_discards_drafts_without_falling_back() {
        let config = FileConfig::default();
        let mut profile = config.connection("anthropic").unwrap();
        profile.model = Some("fixture".into());
        let mut wizard = Wizard::manage(Some(("desk", &profile))).unwrap();
        wizard.submit_input(&config).unwrap();
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
        let screen = render(&mut terminal, &mut wizard);
        assert!(screen.contains("› Environment variable"));
        assert!(screen.contains("Save API key"));
        assert!(screen.contains("Local SecretStore"));
        assert!(screen.contains("ANTHROPIC_API_KEY"));

        let target = wizard.switch_target;
        let click = |row| {
            Event::Mouse(event::MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: target.x + 2,
                row,
                modifiers: KeyModifiers::NONE,
            })
        };
        assert!(!wizard.switch_source(&click(target.y + 1)));
        assert!(wizard.switch_source(&click(target.y)));
        let secret = "fixture-private-key";
        wizard.paste(secret.into());
        assert!(wizard.editor.is_empty());
        let screen = render(&mut terminal, &mut wizard);
        assert!(screen.contains("› Save API key"));
        assert!(screen.contains("••••••••"));
        assert!(!screen.contains(secret));
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Model);
        let preview = wizard.discovery_profile().unwrap();
        assert!(preview.api_key_env.is_none());
        assert_eq!(
            preview.api_key_id,
            Some(wizard.key.as_ref().unwrap().id("desk"))
        );
        wizard.submit_input(&config).unwrap();
        let review = render(&mut terminal, &mut wizard);
        assert!(review.contains("local SecretStore"));
        assert!(!review.contains(secret));
        let update = wizard.update();
        assert_eq!(update.api_key_id, preview.api_key_id);
        assert!(update.api_key_env.is_none());

        wizard.back();
        wizard.back();
        let tab = Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert!(wizard.switch_source(&tab));
        assert!(wizard.key.is_none() && wizard.input.is_empty());
        assert_eq!(wizard.editor.text(), "ANTHROPIC_API_KEY");
        wizard.paste(secret.into());
        assert!(!render(&mut terminal, &mut wizard).contains(secret));
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Credentials);
        wizard.editor.clear();
        wizard.paste("FIXTURE_NAME".into());
        wizard.submit_input(&config).unwrap();
        wizard.submit_input(&config).unwrap();
        let review = render(&mut terminal, &mut wizard);
        assert!(review.contains("Env only"));
        assert!(!review.contains("SecretStore"));
        let update = wizard.update();
        assert_eq!(update.api_key_env.as_deref(), Some("FIXTURE_NAME"));
        assert!(update.api_key_id.is_none());
    }

    #[test]
    fn compact_setup_filters_locally_and_confirms_the_exact_catalog_id() {
        let config = FileConfig::default();
        let mut wizard = Wizard {
            selected: ProviderChoice::all()
                .position(|choice| choice.title() == "Ollama Cloud")
                .unwrap(),
            ..Default::default()
        };
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(26, 7)).unwrap();
        let providers = render(&mut terminal, &mut wizard);
        assert!(providers.contains("› Ollama Cloud"));
        assert!(providers.contains("OLLAMA_API_KEY"));
        wizard.select(&config);
        wizard.key_entry = false; // Simulate a preset with a populated variable.
        wizard.submit_input(&config).unwrap();
        let screen = render(&mut terminal, &mut wizard);
        assert!(screen.contains("OLLAMA_API_KEY"));
        assert_eq!(screen.contains("Save API key"), cfg!(feature = "durable"));
        let tab = Event::Key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(wizard.switch_source(&tab), cfg!(feature = "durable"));
        if cfg!(feature = "durable") {
            wizard.submit_input(&config).unwrap();
            assert_eq!(wizard.step, Step::Credentials); // No fallback to the preset variable.
            wizard.paste("discarded-draft".into());
            assert!(wizard.switch_source(&tab));
            assert!(wizard.input.is_empty());
        }
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Discovering);
        wizard.apply_discovery(Ok(vec!["first".into(), "second".into()]));
        let key = KeyEvent::new(KeyCode::Char('C'), KeyModifiers::NONE);
        model_key(key, &mut wizard.model_selected, &mut wizard.editor, 3).unwrap();
        let models = render(&mut terminal, &mut wizard);
        assert!(models.contains("› second"));
        assert!(!models.contains("first"));
        assert!(!models.contains("Cached"));
        wizard.choose_discovered_model();
        assert_eq!(wizard.step, Step::Confirm);
        assert_eq!(wizard.update().default_model.as_deref(), Some("second"));
        wizard.review_offset = usize::MAX;
        assert!(render(&mut terminal, &mut wizard).contains("OLLAMA_API_KEY"));
        wizard.back();
        assert_eq!(wizard.model_selected, 1);
        assert!(wizard.editor.is_empty());
        model_key(
            KeyEvent::new(KeyCode::End, KeyModifiers::NONE),
            &mut wizard.model_selected,
            &mut wizard.editor,
            3,
        )
        .unwrap();
        wizard.choose_discovered_model();
        assert_eq!(wizard.step, Step::Model);
    }

    #[test]
    fn add_local_listener_without_replacing_a_sibling_or_selecting_a_key() {
        let mut config = FileConfig::default();
        config
            .add_connection("ollama", config.connection("ollama").unwrap())
            .unwrap();
        let mut wizard = Wizard {
            selected: ProviderChoice::all()
                .position(|c| c.title() == "Ollama local")
                .unwrap(),
            ..Default::default()
        };
        wizard.select(&config);
        assert_eq!(wizard.editor.text(), "ollama-2");
        wizard.editor.set("ollama").unwrap();
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Name);
        wizard.editor.set("lab").unwrap();
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Endpoint);
        wizard.submit_input(&config).unwrap();
        wizard.editor.set("DESK_KEY").unwrap();
        wizard.submit_input(&config).unwrap();
        wizard.back();
        wizard.back();
        assert_eq!(wizard.step, Step::Endpoint);
        wizard.editor.set("http://127.0.0.1:11435").unwrap();
        wizard.submit_input(&config).unwrap();
        wizard.submit_input(&config).unwrap();
        assert_eq!(wizard.step, Step::Discovering);
        let profile = wizard.discovery_profile().unwrap();
        assert!(profile.api_key_env.is_none());
        assert_eq!(
            profile.endpoint().unwrap().as_str(),
            "http://127.0.0.1:11435/api/chat"
        );
        wizard.apply_discovery(Ok((0..150).map(|i| format!("model-{i}")).collect()));
        wizard.model_selected = 132;
        wizard.choose_discovered_model();
        let update = wizard.update();
        assert_eq!(update.name, "lab");
        let (_, saved) = aw::config::apply_profile_update(&config, update).unwrap();
        assert_eq!(saved.effective_models(), ["model-132".to_owned()].into());
    }

    #[test]
    fn azure_setup_requests_an_explicit_deployment_without_discovery() {
        let mut wizard = Wizard {
            selected: ProviderChoice::all()
                .position(|c| c == ProviderChoice::Azure)
                .unwrap(),
            ..Default::default()
        };
        wizard.select(&FileConfig::default());
        wizard.key_entry = false;
        assert_eq!(wizard.step, Step::Name);
        wizard.submit_input(&FileConfig::default()).unwrap();
        assert_eq!(wizard.step, Step::Endpoint);
        wizard
            .editor
            .set("https://resource.openai.azure.com")
            .unwrap();
        wizard.submit_input(&FileConfig::default()).unwrap();
        assert_eq!(wizard.step, Step::Credentials);
        wizard.submit_input(&FileConfig::default()).unwrap();
        assert_eq!(wizard.step, Step::Model);
        wizard.editor.set("deployment-one").unwrap();
        wizard.submit_input(&FileConfig::default()).unwrap();
        let update = wizard.update();
        assert_eq!(update.kind, ProviderKind::Azure);
        assert_eq!(update.api_key_env.as_deref(), Some("AZURE_API_KEY"));
    }

    #[test]
    fn custom_openai_wire_choices_are_explicit() {
        let chat = ProviderChoice::CustomChatCompletions.preset().unwrap();
        assert_eq!(chat.kind, ProviderKind::Openai);
        let responses = ProviderChoice::CustomResponses.preset().unwrap();
        assert_eq!(responses.kind, ProviderKind::OpenaiResponses);
    }

    #[test]
    fn chatgpt_plan_uses_the_dedicated_oauth_path() {
        assert_eq!(ProviderChoice::ChatGptPlan.title(), "ChatGPT subscription");
        assert!(ProviderChoice::ChatGptPlan.preset().is_none());
        let mut wizard = Wizard::default();
        assert!(matches!(
            wizard.select(&FileConfig::default()),
            Some(OnboardingOutcome::ChatGptPlan { .. })
        ));
    }
}
