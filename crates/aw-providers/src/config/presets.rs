//! A preset selects a wire recipe and a destination. Only the recipe travels.
use super::{FileConfig, Profile, ProviderKind, TokenField};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ProviderKind::{Anthropic, Gemini, Ollama, Openai, OpenaiResponses, OpenaiText};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub kind: ProviderKind,
    pub base_url: &'static str,
    pub api_key_env: Option<&'static str>,
    pub token_field: TokenField,
    pub include_usage: bool,
    pub dialect: Dialect,
    pub endpoint: EndpointPolicy,
    /// Prompt for the inference URL during setup. Not a locality or trust assertion.
    pub editable_endpoint: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    Chat,
    Responses,
    Messages,
    Gemini,
    Ollama,
}

impl ProviderKind {
    pub const fn protocol(self) -> Protocol {
        match self {
            Openai | OpenaiText | Self::Azure => Protocol::Chat,
            OpenaiResponses => Protocol::Responses,
            Anthropic => Protocol::Messages,
            Gemini => Protocol::Gemini,
            Ollama => Protocol::Ollama,
        }
    }

    // Keep the original openai-text destination identity for saved accounts.
    const fn default_dialect(self) -> Dialect {
        match self {
            OpenaiText => Dialect::DeterministicText,
            _ => Dialect::Standard,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dialect {
    Standard,
    DeterministicText,
    Deepseek,
    ReasoningContent,
    Mistral,
    Zai,
    Openrouter,
    ResponsesInput,
    EncryptedResponses,
    OptionalSignatures,
}

impl Dialect {
    pub const fn for_api(kind: ProviderKind) -> &'static [Self] {
        match kind {
            Openai => &[
                Self::Standard,
                Self::DeterministicText,
                Self::Deepseek,
                Self::Mistral,
                Self::Openrouter,
                Self::ReasoningContent,
                Self::Zai,
            ],
            OpenaiText => &[Self::DeterministicText],
            OpenaiResponses => &[
                Self::Standard,
                Self::EncryptedResponses,
                Self::Openrouter,
                Self::ResponsesInput,
            ],
            Anthropic => &[Self::Standard, Self::OptionalSignatures],
            ProviderKind::Azure | Gemini | Ollama => &[Self::Standard],
        }
    }

    pub(crate) fn reasoning_content(self) -> bool {
        matches!(self, Self::Deepseek | Self::ReasoningContent)
    }
}

/// Resolved codec and constraints. A dialect never chooses a destination,
/// authentication scheme, header set or alternate catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub protocol: Protocol,
    pub dialect: Dialect,
    pub tools: ToolSupport,
    pub prompt: PromptFormat,
    pub endpoint: EndpointPolicy,
}

impl Adapter {
    fn resolve(protocol: Protocol, dialect: Dialect, endpoint: EndpointPolicy) -> Self {
        let tools = if dialect == Dialect::DeterministicText {
            ToolSupport::Disabled
        } else {
            endpoint.tools
        };
        let prompt = if endpoint.prompt == PromptFormat::TextOnly
            || matches!(dialect, Dialect::DeterministicText | Dialect::Deepseek)
        {
            PromptFormat::TextOnly
        } else if dialect == Dialect::Mistral {
            PromptFormat::Base64Audio
        } else {
            PromptFormat::Native
        };
        Self {
            protocol,
            dialect,
            tools,
            prompt,
            endpoint,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndpointPolicy {
    pub catalog: CatalogRoute,
    pub credential: CredentialHeader,
    pub(crate) headers: RequestHeaders,
    tools: ToolSupport,
    pub(super) strict_schema: bool,
    prompt: PromptFormat,
}

impl EndpointPolicy {
    const fn custom(kind: ProviderKind) -> Self {
        Self {
            catalog: match kind {
                Ollama => CatalogRoute::Tags,
                ProviderKind::Azure => CatalogRoute::Manual,
                _ => CatalogRoute::Models,
            },
            credential: match kind {
                Gemini => CredentialHeader::GoogleKey,
                ProviderKind::Azure => CredentialHeader::AzureKey,
                _ => CredentialHeader::Bearer,
            },
            headers: RequestHeaders::Standard,
            tools: match kind {
                Gemini | Ollama => ToolSupport::WithoutSchema,
                _ => ToolSupport::Enabled,
            },
            strict_schema: true,
            prompt: PromptFormat::Native,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptFormat {
    Native,
    TextOnly,
    Base64Audio,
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
    OpenRouter,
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

impl Preset {
    const fn new(
        name: &'static str,
        kind: ProviderKind,
        base_url: &'static str,
        key: &'static str,
    ) -> Self {
        let mut endpoint = EndpointPolicy::custom(kind);
        if matches!(kind, Anthropic) {
            endpoint.credential = CredentialHeader::ApiKey;
        }
        Self {
            name,
            kind,
            base_url,
            api_key_env: if key.is_empty() { None } else { Some(key) },
            token_field: TokenField::MaxTokens,
            include_usage: !key.is_empty() || matches!(kind, OpenaiText),
            editable_endpoint: false,
            dialect: kind.default_dialect(),
            endpoint,
        }
    }

    const fn dialect(mut self, dialect: Dialect) -> Self {
        self.dialect = dialect;
        self
    }

    const fn runtime(mut self) -> Self {
        self.editable_endpoint = true;
        self
    }
    const fn bearer(mut self) -> Self {
        self.endpoint.credential = CredentialHeader::Bearer;
        self
    }
    const fn prompt(mut self, format: PromptFormat) -> Self {
        self.endpoint.prompt = format;
        self
    }
    const fn tools(mut self, tools: ToolSupport) -> Self {
        self.endpoint.tools = tools;
        self
    }
    const fn no_strict_schema(mut self) -> Self {
        self.endpoint.strict_schema = false;
        self
    }
    const fn headers(mut self, headers: RequestHeaders) -> Self {
        self.endpoint.headers = headers;
        self
    }
    const fn catalog(mut self, route: CatalogRoute) -> Self {
        self.endpoint.catalog = route;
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

    pub fn adapter(&self) -> Adapter {
        Adapter::resolve(self.kind.protocol(), self.dialect, self.endpoint)
    }

    pub fn profile(self) -> Profile {
        let mut profile = Profile::empty(
            self.kind,
            self.base_url.into(),
            self.dialect,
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
        let dialect = Preset::default_dialect(kind, &base_url);
        Self::empty(kind, base_url, dialect, token_field, include_usage)
    }

    fn empty(
        kind: ProviderKind,
        base_url: String,
        dialect: Dialect,
        token_field: TokenField,
        include_usage: bool,
    ) -> Self {
        Self {
            kind,
            dialect: Some(dialect),
            options: None,
            policy: Default::default(),
            bound: Default::default(),
            model_options: BTreeMap::new(),
            compaction: None,
            base_url,
            capabilities: Default::default(),
            model_capabilities: Default::default(),
            model: None,
            models: Vec::new(),
            api_key_env: None,
            api_key_id: None,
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
    Preset::new("anthropic", Anthropic, "https://api.anthropic.com/v1", "ANTHROPIC_API_KEY"),
    Preset::new("gemini", Gemini, "https://generativelanguage.googleapis.com/v1beta", "GEMINI_API_KEY"),
    Preset::new("ollama-cloud", Ollama, "https://ollama.com", "OLLAMA_API_KEY").no_usage_option().no_strict_schema().prompt(PromptFormat::TextOnly),
    Preset::new("ollama", Ollama, "http://127.0.0.1:11434", "").runtime(),
    Preset::new("ollama-chat", Openai, "http://127.0.0.1:11434/v1", "").runtime(),
    Preset::new("ollama-anthropic", Anthropic, "http://127.0.0.1:11434/v1", "").dialect(Dialect::OptionalSignatures).bearer().runtime(),
    Preset::new("llama", Openai, "http://127.0.0.1:8080/v1", "").runtime(),
    Preset::new("zerogravity", OpenaiText, "http://127.0.0.1:8000/v1", "").runtime(),
    Preset::new("llamacpp", Openai, "http://localhost:8080/v1", "").runtime(),
    Preset::new("openai", Openai, "https://api.openai.com/v1", "OPENAI_API_KEY").completion_tokens(),
    Preset::new("openai-responses", OpenaiResponses, "https://api.openai.com/v1", "OPENAI_API_KEY").dialect(Dialect::EncryptedResponses),
    Preset::new("cohere", Openai, "https://api.cohere.ai/compatibility/v1", "COHERE_API_KEY"),
    Preset::new("copilot", Openai, "https://api.githubcopilot.com", "COPILOT_INFERENCE_TOKEN").headers(RequestHeaders::Copilot).no_usage_option(),
    Preset::new("copilot-responses", OpenaiResponses, "https://api.githubcopilot.com", "COPILOT_INFERENCE_TOKEN").dialect(Dialect::ResponsesInput).headers(RequestHeaders::Copilot),
    Preset::new("deepseek", Openai, "https://api.deepseek.com/v1", "DEEPSEEK_API_KEY").dialect(Dialect::Deepseek),
    Preset::new("doubleword", Openai, "https://api.doubleword.ai/v1", "DOUBLEWORD_API_KEY"),
    Preset::new("groq", Openai, "https://api.groq.com/openai/v1", "GROQ_API_KEY"),
    Preset::new("huggingface", Openai, "https://router.huggingface.co/v1", "HUGGINGFACE_API_KEY"),
    Preset::new("hyperbolic", Openai, "https://api.hyperbolic.xyz/v1", "HYPERBOLIC_API_KEY").tools(ToolSupport::Disabled),
    Preset::new("minimax", Anthropic, "https://api.minimax.io/anthropic/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-cn", Anthropic, "https://api.minimax.cn/anthropic/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-chat", Openai, "https://api.minimax.io/v1", "MINIMAX_API_KEY"),
    Preset::new("minimax-cn-chat", Openai, "https://api.minimax.cn/v1", "MINIMAX_API_KEY"),
    Preset::new("mira", Openai, "https://api.mira.network/v1", "MIRA_API_KEY").prompt(PromptFormat::TextOnly).tools(ToolSupport::Disabled).no_usage_option(),
    Preset::new("mistral", Openai, "https://api.mistral.ai/v1", "MISTRAL_API_KEY").dialect(Dialect::Mistral).no_usage_option(),
    Preset::new("moonshot", Openai, "https://api.moonshot.ai/v1", "MOONSHOT_API_KEY").dialect(Dialect::ReasoningContent),
    Preset::new("moonshot-cn", Openai, "https://api.moonshot.cn/v1", "MOONSHOT_API_KEY").dialect(Dialect::ReasoningContent),
    Preset::new("moonshot-anthropic", Anthropic, "https://api.moonshot.ai/anthropic/v1", "MOONSHOT_API_KEY").dialect(Dialect::OptionalSignatures),
    Preset::new("moonshot-cn-anthropic", Anthropic, "https://api.moonshot.cn/anthropic/v1", "MOONSHOT_API_KEY").dialect(Dialect::OptionalSignatures),
    Preset::new("opencode", Openai, "https://opencode.ai/inference/openai/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/v1/models")),
    Preset::new("opencode-responses", OpenaiResponses, "https://opencode.ai/inference/openai/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/v1/models")),
    Preset::new("opencode-anthropic", Anthropic, "https://opencode.ai/inference/anthropic/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/v1/models")),
    Preset::new("opencode-go", Openai, "https://opencode.ai/inference/go/openai/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/go/v1/models")).headers(RequestHeaders::Session),
    Preset::new("opencode-go-responses", OpenaiResponses, "https://opencode.ai/inference/go/openai/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/go/v1/models")).headers(RequestHeaders::Session),
    Preset::new("opencode-go-anthropic", Anthropic, "https://opencode.ai/inference/go/anthropic/v1", "OPENCODE_API_KEY").catalog(CatalogRoute::Public("/inference/go/v1/models")).headers(RequestHeaders::Session),
    Preset::new("openrouter", Openai, "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY").dialect(Dialect::Openrouter).catalog(CatalogRoute::OpenRouter).no_usage_option(),
    Preset::new("openrouter-responses", OpenaiResponses, "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY").dialect(Dialect::Openrouter).catalog(CatalogRoute::OpenRouter),
    Preset::new("perplexity", Openai, "https://api.perplexity.ai", "PERPLEXITY_API_KEY").prompt(PromptFormat::TextOnly).tools(ToolSupport::Disabled).no_usage_option(),
    Preset::new("together", Openai, "https://api.together.xyz/v1", "TOGETHER_API_KEY"),
    Preset::new("venice", Openai, "https://api.venice.ai/api/v1", "VENICE_API_KEY"),
    Preset::new("xai", Openai, "https://api.x.ai/v1", "XAI_API_KEY").completion_tokens(),
    Preset::new("xai-responses", OpenaiResponses, "https://api.x.ai/v1", "XAI_API_KEY").dialect(Dialect::ResponsesInput).tools(ToolSupport::WithoutSchema),
    Preset::new("xiaomimimo", Openai, "https://api.xiaomimimo.com/v1", "XIAOMI_MIMO_API_KEY").dialect(Dialect::ReasoningContent),
    Preset::new("xiaomimimo-anthropic", Anthropic, "https://api.xiaomimimo.com/anthropic/v1", "XIAOMI_MIMO_API_KEY"),
    Preset::new("zai", Openai, "https://api.z.ai/api/paas/v4", "ZAI_API_KEY").dialect(Dialect::Zai),
    Preset::new("zai-coding", Openai, "https://api.z.ai/api/coding/paas/v4", "ZAI_API_KEY").dialect(Dialect::Zai),
    Preset::new("zai-anthropic", Anthropic, "https://api.z.ai/api/anthropic/v1", "ZAI_API_KEY"),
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
        for (name, profile) in &mut all {
            self.bind_model_policy(name, profile);
        }
        all
    }

    pub fn connection(&self, name: &str) -> Option<Profile> {
        let mut profile = self
            .profiles
            .get(name)
            .cloned()
            .or_else(|| Preset::named(name).map(|p| p.profile()))?;
        self.bind_model_policy(name, &mut profile);
        Some(profile)
    }

    /// A startup preference, never a request to switch a running Agent.
    pub fn with_default_profile(&self, name: &str) -> crate::Result<Self> {
        let profile = self
            .connection(name)
            .ok_or_else(|| crate::Error::Config("unknown profile".into()))?;
        if profile.model.is_none() {
            return Err(crate::Error::Config(
                "profile has no explicit default model".into(),
            ));
        }
        profile.validate()?;
        let mut next = self.clone();
        next.default_profile = Some(name.to_owned());
        Ok(next)
    }

    /// Removing an override reveals the preset, not another saved account.
    /// The owner must disconnect the returned OAuth connector before publication.
    pub fn without_profile(&self, name: &str) -> crate::Result<(Self, Option<String>)> {
        let mut next = self.clone();
        let profile = next
            .profiles
            .remove(name)
            .ok_or_else(|| crate::Error::Config("only saved connections can be removed".into()))?;
        if let Some(id) = profile.oauth_connector.as_deref() {
            if next
                .profiles
                .values()
                .any(|p| p.oauth_connector.as_deref() == Some(id))
            {
                return Err(crate::Error::Conflict(
                    "another profile uses this OAuth connector",
                ));
            }
        }
        if next.default_profile.as_deref() == Some(name) {
            next.default_profile = None;
        }
        Ok((next, profile.oauth_connector))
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
            self.api_key_id = None;
            self.oauth_connector = None;
            self.oauth_host_id = None;
        }
        if kind != self.kind {
            self.dialect = None;
            self.options = None;
            self.think = None;
            self.reasoning_effort = None;
            self.policy = Default::default();
        } else if moved {
            self.dialect = Some(self.adapter().dialect);
            self.policy = self.policy.portable_defaults();
        }
        self.kind = kind;
        if let Some(url) = base_url {
            self.base_url = url.into();
        }
        if changed {
            self.capabilities = Default::default();
            self.model_capabilities.clear();
            self.model_options.clear();
            self.compaction = None;
            self.model = None;
            self.models.clear();
            if self.dialect.is_none() {
                self.dialect = Some(Preset::default_dialect(kind, &self.base_url));
                (self.token_field, self.include_usage) =
                    Preset::wire_defaults(kind, &self.base_url);
            }
        }
        Ok(())
    }

    // Profiles can be renamed and overridden. Never infer protocol details
    // from an account name, environment variable, or substring of a hostname.
    pub fn preset(&self) -> Option<&'static Preset> {
        Preset::at(self.kind, &self.base_url)
    }

    pub fn adapter(&self) -> Adapter {
        let preset = self.preset();
        let dialect = self
            .dialect
            .unwrap_or_else(|| preset.map_or(self.kind.default_dialect(), |p| p.dialect));
        let endpoint = preset.map_or_else(|| EndpointPolicy::custom(self.kind), |p| p.endpoint);
        Adapter::resolve(self.kind.protocol(), dialect, endpoint)
    }

    pub fn supports_tools(&self) -> bool {
        // Only hard adapter/connection limits apply without a selected model.
        // An exact model can override a soft connection preference.
        self.adapter_limits().tools != Some(false)
    }
}

impl Preset {
    pub fn named(name: &str) -> Option<&'static Self> {
        PRESETS.iter().find(|p| p.name == name)
    }

    pub fn default_dialect(kind: ProviderKind, base_url: &str) -> Dialect {
        Self::at(kind, base_url).map_or(kind.default_dialect(), |p| p.dialect)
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
