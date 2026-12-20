use super::{
    editor::{edit_key, EditMode},
    palette::menu,
    terminal_session::{Surface, TerminalSession},
    theme::{palette_for, Palette},
};
use aw::{
    config::{FileConfig, Preset, Profile, ProfileUpdate, ProviderKind, PRESETS},
    Error, Result,
};
use aw_editor::Editor;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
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
            Self::Builtin(p) => p.api_key_env.unwrap_or(p.base_url),
            Self::Azure => "Resource origin + deployment name",
            Self::CustomChatCompletions => "OpenAI-compatible · /chat/completions",
            Self::CustomResponses => "OpenAI-compatible · /responses",
            Self::Skip => "Configure later in Settings",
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
    ApiEnv,
    Discovering,
    Models,
    Model,
    Confirm,
}

#[derive(Debug)]
struct Wizard {
    step: Step,
    selected: usize,
    choice: Option<ProviderChoice>,
    profile_name: String,
    endpoint: String,
    api_key_env: String,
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
            selected: 0,
            choice: None,
            profile_name: String::new(),
            endpoint: String::new(),
            api_key_env: String::new(),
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
    Save(ProfileUpdate),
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
    fn select(&mut self, config: &FileConfig) -> Option<OnboardingOutcome> {
        let choice = ProviderChoice::all()
            .nth(self.selected)
            .expect("valid choice");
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

    fn requires_key(&self) -> bool {
        self.choice
            .and_then(ProviderChoice::preset)
            .is_some_and(|p| p.api_key_env.is_some())
    }

    fn input_prompt(&self) -> &'static str {
        match self.step {
            Step::Name => "Connection name (unique profile ID)",
            Step::Endpoint if self.choice == Some(ProviderChoice::Azure) => {
                "Resource origin (https://RESOURCE.openai.azure.com)"
            }
            Step::ApiEnv if self.choice == Some(ProviderChoice::Azure) => {
                "Azure API key environment variable"
            }
            Step::Model if self.choice == Some(ProviderChoice::Azure) => {
                "Azure deployment name (not the model family)"
            }
            Step::Endpoint => "Provider base URL",
            Step::ApiEnv if self.requires_key() => "API key environment variable",
            Step::ApiEnv => "API key environment variable (optional)",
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
                    let _ = self.editor.set(self.api_key_env.clone());
                    self.step = Step::ApiEnv;
                }
            }
            Step::Endpoint => {
                if value.is_empty() {
                    self.notice = "Endpoint is required.".into();
                    return Ok(());
                }
                let kind = self
                    .choice
                    .and_then(ProviderChoice::preset)
                    .expect("chosen preset")
                    .kind;
                Profile::for_endpoint(kind, &value).endpoint()?;
                if !self.endpoint.is_empty() && self.endpoint != value {
                    self.api_key_env.clear();
                }
                self.endpoint = value;
                let _ = self.editor.set(self.api_key_env.clone());
                self.step = Step::ApiEnv;
            }
            Step::ApiEnv => {
                let manual = self.choice == Some(ProviderChoice::Azure);
                if value.is_empty() && self.requires_key() {
                    self.notice = "Enter the environment variable name, not the key.".into();
                    return Ok(());
                }
                self.api_key_env = value;
                self.discovery_profile()?;
                self.editor.clear();
                self.step = if manual {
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
                if self.choice == Some(ProviderChoice::Azure) {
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
        let preset = self
            .choice
            .and_then(ProviderChoice::preset)
            .ok_or_else(|| Error::Config("provider choice missing".into()))?;
        let mut profile = Profile::for_endpoint(preset.kind, &self.endpoint);
        profile.dialect = preset.dialect;
        profile.api_key_env = self.key_reference();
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
        (!name.is_empty()).then(|| name.to_owned())
    }

    fn update(&self) -> ProfileUpdate {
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
            oauth_connector: None,
            oauth_host_id: None,
            allow_insecure_http: false,
            token_field,
            include_usage,
            make_default: true,
        }
    }

    fn back_to_credentials(&mut self) {
        let _ = self.editor.set(self.api_key_env.clone());
        self.step = Step::ApiEnv;
    }

    fn back(&mut self) {
        match self.step {
            Step::Choose => {}
            Step::Name => self.step = Step::Choose,
            Step::Endpoint => self.edit_name(),
            Step::ApiEnv => {
                let preset = self
                    .choice
                    .and_then(ProviderChoice::preset)
                    .expect("preset");
                if preset.custom_endpoint {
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
    let esc = if manual {
        "back"
    } else {
        "cancel sign-in setup"
    };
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

fn draw_providers(frame: &mut Frame<'_>, selected: usize, colors: Palette) {
    let area = menu::page(frame, colors, 25);
    if area.is_empty() {
        return;
    }
    let gap = u16::from(area.height >= 10);
    let header = u16::from(area.height >= 2);
    let footer = u16::from(area.height >= 3);
    let intro = u16::from(area.height >= 7 && area.width >= 40);
    let note = u16::from(area.height >= 6);
    let count = ProviderChoice::all().count();
    if header != 0 {
        let mut title = Vec::new();
        if area.width >= 30 {
            title.extend([
                Span::styled("aw", colors.user_marker_style()),
                Span::styled("  ·  ", colors.faint),
            ]);
        }
        title.push(Span::styled(
            "Choose a provider",
            colors.markdown_strong_style(),
        ));
        let right = format!("Setup  /  Provider    {} / {count}", selected + 1);
        menu::heading(frame, menu::row(area, 0), Line::from(title), &right, colors);
    }
    if intro != 0 {
        let text = if area.width >= 58 {
            "Pick where requests will go. You can also skip setup."
        } else {
            "Pick where requests will go."
        };
        frame.render_widget(
            Line::styled(text, colors.muted),
            menu::row(area, header + gap),
        );
    }
    let top = header + intro + gap * (1 + intro);
    let list = Rect {
        y: area.y + top,
        height: area.height - top - note - footer - 2 * gap,
        ..area
    };
    let range = menu::window(count, selected, list.height);
    let choices = ProviderChoice::all().enumerate().skip(range.start);
    for (rect, (index, choice)) in list.rows().zip(choices) {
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
            Span::styled(choice.description(), colors.muted),
        );
    }
    if note != 0 {
        let choice = ProviderChoice::all()
            .nth(selected)
            .expect("selected provider");
        let detail = match choice {
            ProviderChoice::Builtin(p) if area.width >= 40 && p.api_key_env.is_some() => p.base_url,
            _ if area.width < 40 => choice.description(),
            _ => "",
        };
        menu::cell(
            frame,
            menu::row(area, top + list.height + gap),
            detail,
            Style::default().fg(colors.muted),
        );
    }
    if footer != 0 {
        menu::hints(
            frame,
            menu::row(area, area.height - 1),
            colors,
            &[
                ("↑↓", "move"),
                ("Enter", "continue"),
                ("Esc", "skip"),
                ("PgUp/PgDn", "page"),
            ],
        );
    }
}

fn draw_review(frame: &mut Frame<'_>, area: Rect, wizard: &mut Wizard, colors: Palette) -> bool {
    let mut lines = Vec::new();
    let kind = wizard
        .choice
        .and_then(ProviderChoice::preset)
        .expect("preset")
        .kind;
    for (label, value) in [
        ("Profile", wizard.profile_name.as_str()),
        ("Provider", kind.label()),
        ("Endpoint", wizard.endpoint.as_str()),
        ("Model", wizard.model.as_str()),
        (
            "Key env",
            if wizard.api_key_env.is_empty() {
                "None"
            } else {
                wizard.api_key_env.as_str()
            },
        ),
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

fn draw(frame: &mut Frame<'_>, wizard: &mut Wizard, colors: Palette) {
    let provider = wizard.choice.map_or("", ProviderChoice::title);
    let title = match wizard.step {
        Step::Choose => return draw_providers(frame, wizard.selected, colors),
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
        Step::ApiEnv if frame.area().width < 44 => {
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
        if wizard.step == Step::Confirm { 15 } else { 11 },
    );
    if area.is_empty() {
        return;
    }
    let gap = u16::from(area.height >= 9);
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
    let mut scroll = false;
    match wizard.step {
        Step::Discovering => {
            let key = if wizard.api_key_env.is_empty() {
                "No credential"
            } else {
                "Credential via environment"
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
        _ => {
            menu::field(frame, menu::row(body, 0), colors, &wizard.editor, "", None);
            body.y += 1 + gap;
            body.height -= 1 + gap;
        }
    }
    let note = if notice {
        aw_editor::display(&wizard.notice)
    } else {
        match wizard.step {
            Step::ApiEnv if wizard.choice == Some(ProviderChoice::Azure) => {
                "Variable name only, not the key.".to_owned()
            }
            Step::ApiEnv => format!(
                "Variable name only, not the key.\nEnter loads models and may contact {}.",
                aw_editor::display(&wizard.endpoint)
            ),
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
        let mut keys = vec![("Enter", enter), ("Esc", "back"), ("Ctrl+C", "skip")];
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
    if models.is_empty() {
        return Err(Error::Config(
            "ChatGPT account returned no selectable models".into(),
        ));
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Config(
            "ChatGPT model selection requires an interactive terminal".into(),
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
        let rows = matching_models(
            models
                .iter()
                .map(|model| (model.display_name.as_str(), model.slug.as_str())),
            editor.text(),
        );
        terminal
            .draw(|frame| draw_models(frame, colors, "ChatGPT", &editor, &rows, selected, false))?;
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
    // The invoking presenter has released input. Drop the terminal before the
    // guard returns the alternate buffer to its owner, including on OAuth handoff.
    let _session = TerminalSession::enter(Surface::Alternate { mouse: false })?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let colors = palette_for(&config.ui);
    let mut wizard = Wizard::default();

    loop {
        terminal.draw(|frame| draw(frame, &mut wizard, colors))?;

        if wizard.step == Step::Discovering {
            let result = wizard.discovery_profile().and_then(|mut profile| {
                config.bind_model_policy(&wizard.profile_name, &mut profile);
                discover(&profile)
            });
            wizard.apply_discovery(result);
            continue;
        }

        let event = event::read()?;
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
                KeyCode::Home => wizard.selected = 0,
                KeyCode::End => wizard.selected = ProviderChoice::all().count() - 1,
                KeyCode::PageUp => wizard.selected = wizard.selected.saturating_sub(8),
                KeyCode::PageDown => {
                    wizard.selected = (wizard.selected + 8).min(ProviderChoice::all().count() - 1)
                }
                KeyCode::Up => wizard.selected = wizard.selected.saturating_sub(1),
                KeyCode::Down => {
                    wizard.selected =
                        (wizard.selected + 1).min(ProviderChoice::all().count().saturating_sub(1))
                }
                KeyCode::Enter => {
                    if let Some(outcome) = wizard.select(config) {
                        return Ok(outcome);
                    }
                }
                _ => {}
            },
            Step::Name | Step::Endpoint | Step::ApiEnv | Step::Model => match key.code {
                KeyCode::Esc => wizard.back(),
                KeyCode::Enter => {
                    if let Err(error) = wizard.submit_input(config) {
                        wizard.notice = crate::terminal::safe_text(&error.to_string());
                    }
                }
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
                        Ok(_) => return Ok(OnboardingOutcome::Save(update)),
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
    fn compact_setup_filters_locally_and_confirms_the_exact_catalog_id() {
        let config = FileConfig::default();
        let colors = super::super::theme::palette(aw::config::ThemeMode::Dark);
        let mut wizard = Wizard {
            selected: ProviderChoice::all()
                .position(|choice| choice.title() == "Ollama Cloud")
                .unwrap(),
            ..Default::default()
        };
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(26, 7)).unwrap();
        let render = |terminal: &mut Terminal<ratatui::backend::TestBackend>,
                      wizard: &mut Wizard| {
            terminal.draw(|frame| draw(frame, wizard, colors)).unwrap();
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let providers = render(&mut terminal, &mut wizard);
        assert!(providers.contains("› Ollama Cloud"));
        assert!(providers.contains("OLLAMA_API_KEY"));
        wizard.select(&config);
        wizard.submit_input(&config).unwrap();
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
        assert_eq!(wizard.step, Step::Name);
        wizard.submit_input(&FileConfig::default()).unwrap();
        assert_eq!(wizard.step, Step::Endpoint);
        wizard
            .editor
            .set("https://resource.openai.azure.com")
            .unwrap();
        wizard.submit_input(&FileConfig::default()).unwrap();
        assert_eq!(wizard.step, Step::ApiEnv);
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
