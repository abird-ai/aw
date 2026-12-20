//! Explicit inference destinations, not accounts or model grants. Protocol and
//! endpoint differences follow the Rig dialects listed in the crate README.
use super::{FileConfig, Profile, ProviderKind, TokenField};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub kind: ProviderKind,
    pub base_url: &'static str,
    pub api_key_env: Option<&'static str>,
    pub token_field: TokenField,
    pub include_usage: bool,
    pub adapter: Adapter,
    /// Prompt for the inference URL during setup. Not a locality or trust assertion.
    pub editable_endpoint: bool,
}

/// Wire behavior is not an account, a model grant or a credential lookup.
/// Resolve from the selected endpoint and API, never a model-name heuristic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub protocol: Protocol,
    pub tools: ToolSupport,
    pub prompt: PromptFormat,
    pub catalog: CatalogRoute,
    pub credential: CredentialHeader,
    pub(crate) headers: RequestHeaders,
    pub(crate) request_encrypted_reasoning: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Chat(ChatFormat),
    Responses(SystemPrompt),
    Messages(ThinkingSignatures),
    Gemini,
    Ollama,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptFormat {
    Native,
    TextOnly,
    Base64Audio,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFormat {
    Standard,
    TextOnly,
    ReasoningContent,
    ExtendedFinish,
    LeadingSystem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemPrompt {
    Instructions,
    Input,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThinkingSignatures {
    Required,
    Optional,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialHeader {
    Bearer,
    ApiKey,
    GoogleKey,
    AzureKey,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolSupport {
    Enabled,
    Disabled,
    WithoutSchema,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogRoute {
    Models,
    Tags,
    Public(&'static str),
    Manual,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestHeaders {
    Standard,
    Session,
    Copilot,
}

use ChatFormat::{ExtendedFinish, LeadingSystem, ReasoningContent, Standard, TextOnly};
use Protocol::{Chat, Gemini, Messages, Ollama, Responses};
use SystemPrompt::{Input, Instructions};
use ThinkingSignatures::{Optional, Required};

impl Adapter {
    const fn new(protocol: Protocol) -> Self {
        Self {
            protocol,
            tools: if matches!(protocol, Chat(TextOnly)) {
                ToolSupport::Disabled
            } else {
                ToolSupport::Enabled
            },
            prompt: if matches!(protocol, Ollama | Chat(TextOnly)) {
                PromptFormat::TextOnly
            } else {
                PromptFormat::Native
            },
            catalog: match protocol {
                Ollama => CatalogRoute::Tags,
                _ => CatalogRoute::Models,
            },
            credential: match protocol {
                Gemini => CredentialHeader::GoogleKey,
                _ => CredentialHeader::Bearer,
            },
            headers: RequestHeaders::Standard,
            request_encrypted_reasoning: false,
        }
    }

    const fn custom(kind: ProviderKind) -> Self {
        match kind {
            ProviderKind::Azure => Self {
                credential: CredentialHeader::AzureKey,
                catalog: CatalogRoute::Manual,
                ..Self::new(Chat(Standard))
            },
            ProviderKind::Openai => Self::new(Chat(Standard)),
            ProviderKind::OpenaiText => Self::new(Chat(TextOnly)),
            ProviderKind::OpenaiResponses => Self::new(Responses(Instructions)),
            // Preserve the bearer contract for user-defined Messages proxies.
            ProviderKind::Anthropic => Self::new(Messages(Required)),
            ProviderKind::Gemini => Self::new(Gemini),
            ProviderKind::Ollama => Self::new(Ollama),
        }
    }
}

impl Preset {
    const fn new(
        name: &'static str,
        protocol: Protocol,
        base_url: &'static str,
        key: &'static str,
    ) -> Self {
        let kind = match protocol {
            Chat(TextOnly) => ProviderKind::OpenaiText,
            Chat(_) => ProviderKind::Openai,
            Responses(_) => ProviderKind::OpenaiResponses,
            Messages(_) => ProviderKind::Anthropic,
            Gemini => ProviderKind::Gemini,
            Ollama => ProviderKind::Ollama,
        };
        let mut adapter = Adapter::new(protocol);
        if matches!(protocol, Messages(_)) {
            adapter.credential = CredentialHeader::ApiKey;
        }
        Self {
            name,
            kind,
            base_url,
            api_key_env: if key.is_empty() { None } else { Some(key) },
            token_field: TokenField::MaxTokens,
            include_usage: !key.is_empty() || matches!(protocol, Chat(TextOnly)),
            editable_endpoint: false,
            adapter,
        }
    }

    const fn runtime(mut self) -> Self {
        self.editable_endpoint = true;
        self
    }
    const fn bearer(mut self) -> Self {
        self.adapter.credential = CredentialHeader::Bearer;
        self
    }
    const fn prompt(mut self, format: PromptFormat) -> Self {
        self.adapter.prompt = format;
        self
    }
    const fn tools(mut self, tools: ToolSupport) -> Self {
        self.adapter.tools = tools;
        self
    }
    const fn headers(mut self, headers: RequestHeaders) -> Self {
        self.adapter.headers = headers;
        self
    }
    const fn public_catalog(mut self, path: &'static str) -> Self {
        self.adapter.catalog = CatalogRoute::Public(path);
        self
    }
    const fn encrypted_reasoning(mut self) -> Self {
        self.adapter.request_encrypted_reasoning = true;
        self
    }
    const fn no_usage_option(self) -> Self {
        Self {
            include_usage: false,
            ..self
        }
    }
    const fn completion_tokens(self) -> Self {
        Self {
            token_field: TokenField::MaxCompletionTokens,
            ..self
        }
    }

    pub fn profile(self) -> Profile {
        let mut profile = Profile::empty(
            self.kind,
            self.base_url.into(),
            self.token_field,
            self.include_usage,
        );
        profile.api_key_env = self.api_key_env.map(str::to_owned);
        profile
    }
}

impl Profile {
    /// Start from an API and endpoint, without selecting credentials or a model.
    /// Use `Preset::profile` to opt into a preset's environment reference.
    pub fn for_endpoint(kind: ProviderKind, base_url: impl Into<String>) -> Self {
        let base_url = base_url.into();
        let (token_field, include_usage) = Preset::wire_defaults(kind, &base_url);
        Self::empty(kind, base_url, token_field, include_usage)
    }

    fn empty(
        kind: ProviderKind,
        base_url: String,
        token_field: TokenField,
        include_usage: bool,
    ) -> Self {
        Self {
            kind,
            base_url,
            model: None,
            models: Vec::new(),
            api_key_env: None,
            oauth_connector: None,
            oauth_host_id: None,
            allow_insecure_http: false,
            token_field,
            max_tokens: None,
            temperature: None,
            reasoning_effort: None,
            think: None,
            ca_file: None,
            include_usage,
        }
    }
}

// Keep regional, plan and protocol choices explicit. No alias ever changes
// the endpoint, credential or API family in response to a model name.
#[rustfmt::skip]
pub static PRESETS: &[Preset] = &[
    Preset::new("anthropic", Messages(Required), "https://api.anthropic.com/v1", "ANTHROPIC_API_KEY"),
    Preset::new("gemini", Gemini, "https://generativelanguage.googleapis.com/v1beta", "GEMINI_API_KEY"),
    Preset::new("ollama-cloud", Ollama, "https://ollama.com", "OLLAMA_API_KEY").no_usage_option(),
    Preset::new("ollama", Ollama, "http://127.0.0.1:11434", "").runtime(),
    Preset::new("ollama-chat", Chat(Standard), "http://127.0.0.1:11434/v1", "").runtime(),
    Preset::new("ollama-anthropic", Messages(Optional), "http://127.0.0.1:11434/v1", "").bearer().runtime(),
    Preset::new("llama", Chat(Standard), "http://127.0.0.1:8080/v1", "").runtime(),
    Preset::new("zerogravity", Chat(TextOnly), "http://127.0.0.1:8000/v1", "").runtime(),
    Preset::new("llamacpp", Chat(Standard), "http://localhost:8080/v1", "").runtime(),
    Preset::new("openai", Chat(Standard), "https://api.openai.com/v1", "OPENAI_API_KEY").completion_tokens(),
    Preset::new("openai-responses", Responses(Instructions), "https://api.openai.com/v1", "OPENAI_API_KEY").encrypted_reasoning(),
    Preset::new("cohere", Chat(Standard), "https://api.cohere.ai/compatibility/v1", "COHERE_API_KEY"),
    Preset::new("copilot", Chat(Standard), "https://api.githubcopilot.com", "COPILOT_INFERENCE_TOKEN").headers(RequestHeaders::Copilot).no_usage_option(),
    Preset::new("copilot-responses", Responses(Input), "https://api.githubcopilot.com", "COPILOT_INFERENCE_TOKEN").headers(RequestHeaders::Copilot),
    Preset::new("deepseek", Chat(ReasoningContent), "https://api.deepseek.com/v1", "DEEPSEEK_API_KEY").prompt(PromptFormat::TextOnly),
    Preset::new("doubleword", Chat(Standard), "https://api.doubleword.ai/v1", "DOUBLEWORD_API_KEY"),
    Preset::new("groq", Chat(Standard), "https://api.groq.com/openai/v1", "GROQ_API_KEY"),
    Preset::new("huggingface", Chat(Standard), "https://router.huggingface.co/v1", "HUGGINGFACE_API_KEY"),
    Preset::new("hyperbolic", Chat(Standard), "https://api.hyperbolic.xyz/v1", "HYPERBOLIC_API_KEY").tools(ToolSupport::Disabled),
    Preset::new("minimax", Messages(Required), "https://api.minimax.io/anthropic/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-cn", Messages(Required), "https://api.minimax.cn/anthropic/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-chat", Chat(Standard), "https://api.minimax.io/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-cn-chat", Chat(Standard), "https://api.minimax.cn/v1", "MINIMAX_API_KEY"),
    Preset::new("mira", Chat(Standard), "https://api.mira.network/v1", "MIRA_API_KEY").prompt(PromptFormat::TextOnly).tools(ToolSupport::Disabled).no_usage_option(),
    Preset::new("mistral", Chat(LeadingSystem), "https://api.mistral.ai/v1", "MISTRAL_API_KEY").prompt(PromptFormat::Base64Audio).no_usage_option(),
    Preset::new("moonshot", Chat(ReasoningContent), "https://api.moonshot.ai/v1", "MOONSHOT_API_KEY"),
    Preset::new("moonshot-cn", Chat(ReasoningContent), "https://api.moonshot.cn/v1", "MOONSHOT_API_KEY"),
    Preset::new("moonshot-anthropic", Messages(Optional), "https://api.moonshot.ai/anthropic/v1", "MOONSHOT_API_KEY"),
    Preset::new("moonshot-cn-anthropic", Messages(Optional), "https://api.moonshot.cn/anthropic/v1", "MOONSHOT_API_KEY"),
    Preset::new("opencode", Chat(Standard), "https://opencode.ai/inference/openai/v1", "OPENCODE_API_KEY").public_catalog("/inference/v1/models"),
    Preset::new("opencode-responses", Responses(Instructions), "https://opencode.ai/inference/openai/v1", "OPENCODE_API_KEY").public_catalog("/inference/v1/models"),
    Preset::new("opencode-anthropic", Messages(Required), "https://opencode.ai/inference/anthropic/v1", "OPENCODE_API_KEY").public_catalog("/inference/v1/models"),
    Preset::new("opencode-go", Chat(Standard), "https://opencode.ai/inference/go/openai/v1", "OPENCODE_API_KEY").public_catalog("/inference/go/v1/models").headers(RequestHeaders::Session),
    Preset::new("opencode-go-responses", Responses(Instructions), "https://opencode.ai/inference/go/openai/v1", "OPENCODE_API_KEY").public_catalog("/inference/go/v1/models").headers(RequestHeaders::Session),
    Preset::new("opencode-go-anthropic", Messages(Required), "https://opencode.ai/inference/go/anthropic/v1", "OPENCODE_API_KEY").public_catalog("/inference/go/v1/models").headers(RequestHeaders::Session),
    Preset::new("openrouter", Chat(Standard), "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY").no_usage_option(),
    Preset::new("openrouter-responses", Responses(Input), "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY"),
    Preset::new("perplexity", Chat(Standard), "https://api.perplexity.ai", "PERPLEXITY_API_KEY").prompt(PromptFormat::TextOnly).tools(ToolSupport::Disabled).no_usage_option(),
    Preset::new("together", Chat(Standard), "https://api.together.xyz/v1", "TOGETHER_API_KEY"),
    Preset::new("venice", Chat(Standard), "https://api.venice.ai/api/v1", "VENICE_API_KEY"),
    Preset::new("xai", Chat(Standard), "https://api.x.ai/v1", "XAI_API_KEY").completion_tokens(),
    Preset::new("xai-responses", Responses(Input), "https://api.x.ai/v1", "XAI_API_KEY").tools(ToolSupport::WithoutSchema),
    Preset::new("xiaomimimo", Chat(ReasoningContent), "https://api.xiaomimimo.com/v1", "XIAOMI_MIMO_API_KEY"),
    Preset::new("xiaomimimo-anthropic", Messages(Required), "https://api.xiaomimimo.com/anthropic/v1", "XIAOMI_MIMO_API_KEY"),
    Preset::new("zai", Chat(ExtendedFinish), "https://api.z.ai/api/paas/v4", "ZAI_API_KEY"),
    Preset::new("zai-coding", Chat(ExtendedFinish), "https://api.z.ai/api/coding/paas/v4", "ZAI_API_KEY"),
    Preset::new("zai-anthropic", Messages(Required), "https://api.z.ai/api/anthropic/v1", "ZAI_API_KEY"),
];

pub fn builtins() -> BTreeMap<String, Profile> {
    PRESETS
        .iter()
        .map(|p| (p.name.into(), p.profile()))
        .collect()
}

impl FileConfig {
    /// A profile name identifies one connection, not a runtime, origin or model.
    /// Saved names take precedence over templates; listing never contacts a server.
    pub fn connections(&self) -> BTreeMap<String, Profile> {
        let mut all = builtins();
        all.extend(
            self.profiles
                .iter()
                .map(|(name, p)| (name.clone(), p.clone())),
        );
        all
    }

    pub fn connection(&self, name: &str) -> Option<Profile> {
        self.profiles
            .get(name)
            .cloned()
            .or_else(|| Preset::named(name).map(|p| p.profile()))
    }

    /// Add a named connection without replacing an existing saved one or
    /// changing the selected default. Persistence and account grants are separate.
    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        profile: Profile,
    ) -> crate::Result<()> {
        let name = name.into();
        super::validate_profile_name(&name)?;
        if name == "__unconfigured" {
            return Err(crate::Error::Config("reserved profile name".into()));
        }
        if self.profiles.contains_key(&name) {
            return Err(crate::Error::Conflict("provider connection already exists"));
        }
        profile.validate()?;
        self.profiles.insert(name, profile);
        Ok(())
    }
}

impl Profile {
    /// CLI overrides select a destination, never its credentials. Even an
    /// explicit repeat of the base URL clears an inherited credential.
    pub fn apply_api_overrides(
        &mut self,
        kind: Option<ProviderKind>,
        base_url: Option<&str>,
        key_env: Option<&str>,
    ) -> crate::Result<()> {
        let kind = kind.unwrap_or(self.kind);
        if kind == ProviderKind::Azure && self.kind != kind && base_url.is_none() {
            return Err(crate::Error::Config(
                "Azure requires --provider-base-url with the resource origin".into(),
            ));
        }
        let moved = base_url.is_some_and(|url| url != self.base_url);
        let changed = kind != self.kind || moved;
        if moved {
            self.ca_file = None;
            self.allow_insecure_http = false;
        }
        if changed || base_url.is_some() || key_env.is_some() {
            self.api_key_env = key_env.map(str::to_owned);
            self.oauth_connector = None;
            self.oauth_host_id = None;
        }
        self.kind = kind;
        if let Some(url) = base_url {
            self.base_url = url.into();
        }
        if changed {
            self.models.clear();
            (self.token_field, self.include_usage) = Preset::wire_defaults(kind, &self.base_url);
        }
        Ok(())
    }

    // Profiles can be renamed and overridden. Never infer protocol details
    // from an account name, environment variable, or substring of a hostname.
    pub fn preset(&self) -> Option<&'static Preset> {
        Preset::at(self.kind, &self.base_url)
    }

    pub fn adapter(&self) -> Adapter {
        self.preset()
            .map(|p| p.adapter)
            .unwrap_or_else(|| Adapter::custom(self.kind))
    }

    pub fn supports_tools(&self) -> bool {
        self.adapter().tools != ToolSupport::Disabled
    }
}

impl Preset {
    pub fn named(name: &str) -> Option<&'static Self> {
        PRESETS.iter().find(|p| p.name == name)
    }

    pub fn wire_defaults(kind: ProviderKind, base_url: &str) -> (TokenField, bool) {
        Self::at(kind, base_url)
            .map(|p| (p.token_field, p.include_usage))
            .unwrap_or((
                TokenField::MaxTokens,
                matches!(kind, ProviderKind::Azure | ProviderKind::OpenaiText),
            ))
    }

    pub fn at(kind: ProviderKind, base_url: &str) -> Option<&'static Self> {
        let root = base_url.trim_end_matches('/');
        PRESETS
            .iter()
            .find(|p| p.kind == kind && p.base_url == root)
    }
}
