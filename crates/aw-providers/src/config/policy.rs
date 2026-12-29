//! Data-only model defaults. Binding a scope does no I/O and grants no authority.
use super::{
    validate_model, validate_profile_name, Capabilities, CompactionDefaults, FileConfig,
    GenerationOptions, OptionSource, Profile, ReasoningEffort,
};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

mod rules;
mod scheduled_retry;
pub use rules::{ModelConstraints, ModelExplanation, ModelField, OverrideScope};
pub use scheduled_retry::{ScheduledRetry, ScheduledRetrySettings, ScheduledRetrySource};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiscoveryMode {
    #[default]
    Online,
    Cached,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PolicySource {
    Provider,
    Organization,
    Workspace,
    Project,
    User,
    UserWorkspace,
    UserProject,
    Session,
    Request,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reset {
    Capabilities,
    MaxTokens,
    Temperature,
    Reasoning,
    Options,
    Compaction,
    All,
}

/// Sparse preferences. Reset applies before new values. Limits survive every reset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelSettings {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub reset: BTreeSet<Reset>,
    #[serde(skip_serializing_if = "Capabilities::empty")]
    pub capabilities: Capabilities,
    #[serde(skip_serializing_if = "Capabilities::empty")]
    pub limits: Capabilities,
    #[serde(skip_serializing_if = "ModelConstraints::empty")]
    pub constraints: ModelConstraints,
    /// Optional field-specific delegation from a shared owner.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<ModelField, BTreeSet<OverrideScope>>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub options: Option<GenerationOptions>,
    pub compaction: Option<CompactionDefaults>,
}

/// A single operation may change generation, never selection, grants or model facts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RequestOptions {
    /// Exact native codec for a separately supplied final answer schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_protocol: Option<super::Protocol>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub options: Option<GenerationOptions>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub reset: BTreeSet<Reset>,
}

fn generation_resets(reset: &BTreeSet<Reset>) -> BTreeSet<Reset> {
    use Reset::*;
    let all = reset.contains(&All);
    [MaxTokens, Temperature, Reasoning, Options]
        .into_iter()
        .filter(|field| all || reset.contains(field))
        .collect()
}

impl RequestOptions {
    pub(super) fn patch(&self) -> Result<ModelSettings> {
        use Reset::*;
        if self.reset.contains(&Capabilities) || self.reset.contains(&Compaction) {
            return Err(Error::Denied(
                "a request can reset only generation settings",
            ));
        }
        Ok(ModelSettings {
            max_tokens: self.max_tokens,
            temperature: self.temperature,
            reasoning_effort: self.reasoning_effort,
            options: self.options,
            reset: generation_resets(&self.reset),
            ..Default::default()
        })
    }
}

/// The same contract at every scope, including a single named provider.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelPolicy {
    /// Startup preference among already-configured models; never a grant.
    pub default_model: Option<String>,
    pub discovery: Option<DiscoveryMode>,
    /// Complete local listing, never an account allow-list.
    pub catalog: Option<Vec<String>>,
    /// Exact, cumulative restrictions on both discovery and use.
    pub include: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(skip_serializing_if = "ModelSettings::empty")]
    pub defaults: ModelSettings,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, ModelSettings>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelLayer {
    /// Host preference for proven non-dispatch. Zero explicitly disables retries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_dispatch_retries: Option<u8>,
    /// First wait inside the same Turn; zero requests an immediate retry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_dispatch_delay_ms: Option<u32>,
    /// All applicable ceilings bind, including for explicit command-line requests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_pre_dispatch_retries: Option<u8>,
    /// Preferences for a new, separately accounted opening-step attempt.
    #[serde(skip_serializing_if = "ScheduledRetry::empty")]
    pub scheduled_retry: ScheduledRetry,
    /// Matching ceilings only restrict preferences; they never opt in.
    #[serde(skip_serializing_if = "ScheduledRetry::empty")]
    pub scheduled_retry_limits: ScheduledRetry,
    #[serde(skip_serializing_if = "ModelPolicy::empty")]
    pub all: ModelPolicy,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<super::ProviderKind, ModelPolicy>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub providers: BTreeMap<String, ModelPolicy>,
}

/// Personal preferences can follow the user or just one shared target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PersonalModels {
    #[serde(flatten)]
    pub base: ModelLayer,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub workspaces: BTreeMap<String, ModelLayer>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<PathBuf, ModelLayer>,
}

/// The embedding host supplies the current organization's and user's layers.
/// Workspace IDs and project roots are exact owner-selected identities.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelPolicies {
    #[serde(skip_serializing_if = "ModelLayer::empty")]
    pub organization: ModelLayer,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub organizations: BTreeMap<String, ModelLayer>,
    #[serde(skip_serializing_if = "PersonalModels::empty")]
    pub user: PersonalModels,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub users: BTreeMap<String, PersonalModels>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub workspaces: BTreeMap<String, ModelLayer>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<PathBuf, ModelLayer>,
}

/// No directory traversal, project config loading or implicit trust.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelScope {
    pub organization: Option<String>,
    pub user: Option<aw_agent_core::PrincipalId>,
    pub workspace: Option<String>,
    pub project: Option<PathBuf>,
}

impl ModelSettings {
    fn empty(&self) -> bool {
        self == &Self::default()
    }
    fn validate(&self) -> Result<()> {
        self.limits.validate()?;
        if [
            self.limits.tools,
            self.limits.thinking,
            self.limits.image_input,
            self.limits.audio_input,
            self.limits.video_input,
        ]
        .contains(&Some(true))
        {
            return Err(Error::Config(
                "limits can disable capabilities, not assert support; use capabilities for claims"
                    .into(),
            ));
        }
        self.capabilities.validate()?;
        self.constraints.validate(self)?;
        if self.max_tokens == Some(0)
            || self
                .temperature
                .is_some_and(|t| !t.is_finite() || !(0.0..=2.0).contains(&t))
            || self.compaction.is_some_and(|c| {
                c.keep_recent.is_some_and(|k| !(1..=64).contains(&k))
                    || c.compact_threshold == Some(0)
            })
        {
            return Err(Error::Config("invalid model policy bounds".into()));
        }
        Ok(())
    }
}

impl ModelPolicy {
    /// Same API, new destination. Keep the sparse generation preferences,
    /// never a resolved model or values detached from managed defaults.
    pub(super) fn portable_defaults(&self) -> Self {
        let d = &self.defaults;
        if !d.constraints.empty() || !d.overrides.is_empty() || !d.limits.empty() {
            return Self::default();
        }
        Self {
            defaults: ModelSettings {
                max_tokens: d.max_tokens,
                temperature: d.temperature,
                reasoning_effort: d.reasoning_effort,
                options: d.options,
                reset: generation_resets(&d.reset),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub(super) fn empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(model) = &self.default_model {
            validate_model(model)?;
        }
        for list in [
            self.catalog.as_ref(),
            self.include.as_ref(),
            Some(&self.exclude),
        ]
        .into_iter()
        .flatten()
        {
            if list.len() > 2048 {
                return Err(Error::Limit("model scope exceeds 2048 names"));
            }
            let mut seen = BTreeSet::new();
            for id in list {
                validate_model(id)?;
                if !seen.insert(id) {
                    return Err(Error::Config("duplicate model in policy list".into()));
                }
            }
        }
        if self.models.len() > 128 {
            return Err(Error::Limit("too many exact model policies"));
        }
        self.defaults.validate()?;
        for (id, settings) in &self.models {
            validate_model(id)?;
            settings.validate()?;
            if settings.overrides.contains_key(&ModelField::DefaultModel)
                || settings.overrides.contains_key(&ModelField::Catalog)
            {
                return Err(Error::Config(
                    "default_model and catalog delegation apply to the entire connection".into(),
                ));
            }
        }
        Ok(())
    }

    fn permits(&self, id: &str) -> bool {
        self.include
            .as_ref()
            .is_none_or(|ids| ids.iter().any(|m| m == id))
            && !self.exclude.iter().any(|m| m == id)
    }
}

impl ModelLayer {
    fn empty(&self) -> bool {
        self.pre_dispatch_retries.is_none()
            && self.pre_dispatch_delay_ms.is_none()
            && self.max_pre_dispatch_retries.is_none()
            && self.scheduled_retry.empty()
            && self.scheduled_retry_limits.empty()
            && self.all.empty()
            && self.kinds.is_empty()
            && self.providers.is_empty()
    }
    fn validate(&self) -> Result<()> {
        aw_agent_core::PreDispatchRetryPolicy {
            initial_delay_ms: self.pre_dispatch_delay_ms.unwrap_or_default(),
            pre_dispatch_retries: self.pre_dispatch_retries.unwrap_or_default(),
        }
        .validate()?;
        if let Some(value) = self.max_pre_dispatch_retries {
            aw_agent_core::PreDispatchRetryPolicy::new(value)?;
        }
        self.scheduled_retry.validate()?;
        self.scheduled_retry_limits.validate()?;
        self.all.validate()?;
        for policy in self.kinds.values() {
            policy.validate()?;
        }
        if self.providers.len() > 128 {
            return Err(Error::Limit("too many provider policies"));
        }
        for (name, policy) in &self.providers {
            validate_profile_name(name)?;
            policy.validate()?;
        }
        Ok(())
    }
}

fn validate_scope_id(id: &str) -> Result<()> {
    if id.trim().is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
        return Err(Error::Config("invalid model policy scope ID".into()));
    }
    Ok(())
}

fn validate_targets(
    workspaces: &BTreeMap<String, ModelLayer>,
    projects: &BTreeMap<PathBuf, ModelLayer>,
    personal: bool,
) -> Result<()> {
    if workspaces.len() > 128 || projects.len() > 128 {
        return Err(Error::Limit("too many model policy scopes"));
    }
    for id in workspaces.keys() {
        validate_scope_id(id)?;
    }
    for path in projects.keys() {
        if !path.is_absolute() || path.as_os_str().len() > 4096 {
            return Err(Error::Config(
                "model policy requires an absolute project root".into(),
            ));
        }
    }
    for layer in workspaces.values().chain(projects.values()) {
        layer.validate()?;
        if personal {
            layer.validate_personal()?;
        }
    }
    Ok(())
}

impl PersonalModels {
    fn empty(&self) -> bool {
        self.base.empty() && self.workspaces.is_empty() && self.projects.is_empty()
    }

    fn validate(&self) -> Result<()> {
        self.base.validate()?;
        self.base.validate_personal()?;
        validate_targets(&self.workspaces, &self.projects, true)
    }
}

impl ModelLayer {
    fn validate_personal(&self) -> Result<()> {
        for policy in std::iter::once(&self.all)
            .chain(self.kinds.values())
            .chain(self.providers.values())
        {
            policy.validate_personal()?;
        }
        Ok(())
    }
}

impl ModelPolicies {
    pub(super) fn empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        self.organization.validate()?;
        self.user.validate()?;
        if self.organizations.len() > 128 || self.users.len() > 128 {
            return Err(Error::Limit("too many model policy scopes"));
        }
        for (id, layer) in &self.users {
            aw_agent_core::PrincipalId::new(id)?;
            layer.validate()?;
        }
        for (id, layer) in &self.organizations {
            validate_scope_id(id)?;
            layer.validate()?;
        }
        validate_targets(&self.workspaces, &self.projects, false)
    }
}

type Policies = Vec<(PolicySource, Option<super::ProviderKind>, ModelPolicy)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bound {
    layers: Arc<Policies>,
    session: Option<Arc<ModelPolicy>>,
}

/// Source of the effective retry preference and its narrowest ceiling.
/// Neither authorizes retries after possible dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetrySettings {
    pub policy: aw_agent_core::PreDispatchRetryPolicy,
    pub delay_source: Option<PolicySource>,
    pub source: Option<PolicySource>,
    pub ceiling: u8,
    pub limited_by: Option<PolicySource>,
}

impl FileConfig {
    /// Use the same trusted identities and precedence as model selection.
    /// Explicit requests above a ceiling fail instead of silently changing.
    pub fn retry_settings(&self, requested: Option<u8>) -> Result<RetrySettings> {
        let mut result = RetrySettings {
            policy: aw_agent_core::PreDispatchRetryPolicy {
                initial_delay_ms: 2_000,
                ..Default::default()
            },
            delay_source: None,
            source: None,
            ceiling: aw_agent_core::MAX_PRE_DISPATCH_RETRIES,
            limited_by: None,
        };
        for (source, layer) in self.model_policy.for_scope(&self.model_scope) {
            if let Some(delay) = layer.pre_dispatch_delay_ms {
                result.policy.initial_delay_ms = delay;
                result.delay_source = Some(source);
            }
            if let Some(value) = layer.pre_dispatch_retries {
                result.policy.pre_dispatch_retries = value;
                result.source = Some(source);
            }
            if let Some(cap) = layer
                .max_pre_dispatch_retries
                .filter(|cap| *cap < result.ceiling)
            {
                result.ceiling = cap;
                result.limited_by = Some(source);
            }
        }
        if let Some(value) = requested {
            aw_agent_core::PreDispatchRetryPolicy::new(value)?;
            if value > result.ceiling {
                return Err(Error::Denied(
                    "requested pre-dispatch retries exceed the configured ceiling",
                ));
            }
            result.policy.pre_dispatch_retries = value;
            result.source = Some(PolicySource::Request);
        } else {
            result.policy.pre_dispatch_retries =
                result.policy.pre_dispatch_retries.min(result.ceiling);
        }
        result.policy.validate()?;
        Ok(result)
    }

    /// Bind both saved profiles and unsaved chooser candidates by exact name.
    /// Session overrides are deliberately not inherited by another binding.
    pub fn bind_model_policy(&self, name: &str, profile: &mut Profile) {
        self.model_policy.bind(&self.model_scope, name, profile);
    }
}

impl ModelPolicies {
    pub fn needs_workspace(&self) -> bool {
        !self.workspaces.is_empty()
            || !self.organizations.is_empty()
            || !self.user.workspaces.is_empty()
            || self.users.values().any(|u| !u.workspaces.is_empty())
    }

    /// Resolve a raw connection for a trusted owner-supplied context without a
    /// FileConfig. One immutable result per Session and named provider.
    pub fn resolve(
        &self,
        scope: &ModelScope,
        name: &str,
        mut profile: Profile,
        session: Option<ModelPolicy>,
    ) -> Result<Profile> {
        validate_profile_name(name)?;
        self.validate()?;
        self.bind(scope, name, &mut profile);
        profile.bound.session = session.map(Arc::new);
        profile.validate()?;
        Ok(profile)
    }

    fn for_scope<'a>(
        &'a self,
        scope: &'a ModelScope,
    ) -> impl Iterator<Item = (PolicySource, &'a ModelLayer)> {
        use PolicySource::*;
        let organization = scope
            .organization
            .as_ref()
            .and_then(|id| self.organizations.get(id));
        let workspace = scope.workspace.as_ref();
        let project = scope.project.as_ref();
        let personal = std::iter::once(&self.user).chain(
            scope
                .user
                .as_ref()
                .and_then(|id| self.users.get(id.as_str())),
        );
        [
            (Organization, Some(&self.organization)),
            (Organization, organization),
            (Workspace, workspace.and_then(|id| self.workspaces.get(id))),
            (Project, project.and_then(|root| self.projects.get(root))),
        ]
        .into_iter()
        .filter_map(|(source, layer)| Some((source, layer?)))
        .chain(personal.clone().map(|user| (User, &user.base)))
        .chain(
            personal
                .clone()
                .filter_map(move |user| Some((UserWorkspace, user.workspaces.get(workspace?)?))),
        )
        .chain(personal.filter_map(move |user| Some((UserProject, user.projects.get(project?)?))))
    }

    fn bind(&self, scope: &ModelScope, name: &str, profile: &mut Profile) {
        let mut layers = Vec::new();
        for (source, layer) in self.for_scope(scope) {
            // A CLI API override can change the kind after binding the connection.
            for (kind, p) in std::iter::once((None, &layer.all))
                .chain(layer.kinds.iter().map(|(&kind, p)| (Some(kind), p)))
                .chain(layer.providers.get(name).map(|p| (None, p)))
            {
                if !p.empty() {
                    layers.push((source, kind, p.clone()));
                }
            }
        }
        profile.bound = Bound {
            layers: Arc::new(layers),
            session: None,
        };
    }
}

impl Profile {
    pub(super) fn policies(&self) -> impl DoubleEndedIterator<Item = (PolicySource, &ModelPolicy)> {
        std::iter::once((PolicySource::Provider, &self.policy))
            .chain(
                self.bound.layers.iter().filter_map(|(s, kind, p)| {
                    kind.is_none_or(|k| k == self.kind).then_some((*s, p))
                }),
            )
            .chain(
                self.bound
                    .session
                    .as_deref()
                    .map(|p| (PolicySource::Session, p)),
            )
    }

    /// Produce an isolated validated snapshot. No mutation of other Sessions,
    /// no change to account/model grants, no file or network reads.
    pub fn with_session_policy(&self, policy: Option<ModelPolicy>) -> Result<Self> {
        let mut next = self.clone();
        next.bound.session = policy.map(Arc::new);
        next.validate()?;
        Ok(next)
    }

    pub fn session_policy(&self) -> Option<&ModelPolicy> {
        self.bound.session.as_deref()
    }

    pub fn policy_sources(&self, model: &str) -> Vec<PolicySource> {
        let mut applied = Vec::new();
        for (source, p) in self.policies() {
            if (!p.defaults.empty()
                || p.models.contains_key(model)
                || p.default_model.is_some()
                || p.discovery.is_some()
                || p.catalog.is_some()
                || p.include.is_some()
                || !p.exclude.is_empty())
                && applied.last() != Some(&source)
            {
                applied.push(source);
            }
        }
        applied
    }

    /// Only on explicit fresh activation. Swapping the two entries preserves
    /// the exact set of configured IDs, even with a separate default.
    pub fn select_policy_default(&mut self) -> Result<()> {
        let selection = self.controls(None, Capabilities::default());
        selection.check()?;
        let Some(id) = selection.default_model.map(str::to_owned) else {
            return Ok(());
        };
        self.resolve_model(&id)?;
        if self.model.as_ref() == Some(&id) {
            return Ok(());
        }
        let index = self
            .models
            .iter()
            .position(|m| m == &id)
            .ok_or(Error::Denied(
                "policy default must be an already configured model",
            ))?;
        self.models.remove(index);
        if let Some(previous) = self.model.replace(id) {
            if !self.models.contains(&previous) {
                self.models.push(previous);
            }
        }
        Ok(())
    }

    pub fn discovery_mode(&self) -> DiscoveryMode {
        if self.catalog_override().is_some() {
            return DiscoveryMode::Manual;
        }
        self.policies()
            .filter_map(|(_, p)| p.discovery)
            .max()
            .unwrap_or_default()
    }

    pub fn catalog_override(&self) -> Option<&[String]> {
        if !self.policies().any(|(_, p)| p.catalog.is_some()) {
            return None;
        }
        self.controls(None, Capabilities::default()).catalog
    }

    pub fn model_allowed(&self, id: &str) -> bool {
        self.policies().all(|(_, p)| p.permits(id))
    }
}

/// Shared result for catalog projection and the wire codec. The ordinary
/// unmanaged path needs no allocation for rules or provenance.
#[derive(Default)]
pub(super) struct Controls<'a> {
    default_model: Option<&'a str>,
    catalog: Option<&'a [String]>,
    report: ModelExplanation,
    trace: bool,
    refused: Option<(ModelField, PolicySource)>,
    default_temperature: Option<f64>,
    session_max_tokens: bool,
    session_temperature: bool,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub think: Option<bool>,
    pub options: Option<GenerationOptions>,
    pub model_options: bool,
    pub compaction: Option<CompactionDefaults>,
    pub capabilities: Capabilities,
    limits: Capabilities,
}

impl Controls<'_> {
    pub(super) fn check(&self) -> Result<()> {
        if let Some((field, source)) = self.refused {
            return Err(Error::Config(format!(
                "{source:?} cannot override {field:?} under the active model policy"
            )));
        }
        let bounds = self.report.constraints;
        if !bounds.accepts_tokens(self.max_tokens) {
            return Err(Error::Config(
                "max_tokens exceeds the active model limit".into(),
            ));
        }
        if !bounds.accepts_temperature(self.temperature)
            || bounds
                .temperature
                .is_some_and(|[lo, hi]| lo > hi || self.temperature.is_none())
        {
            return Err(Error::Config(
                "active model policy requires an in-range temperature".into(),
            ));
        }
        Ok(())
    }

    /// An inactive personal preference must not disable another workspace.
    /// A direct Session request or contradictory managed setting is an error.
    fn accept(&mut self, source: PolicySource, field: ModelField, valid: bool) -> bool {
        if valid && self.report.permits(source, field) {
            if self.trace {
                self.report.sources.insert(field, source);
            }
            true
        } else {
            if source.personal() {
                if self.trace {
                    self.report.inactive.push((field, source));
                }
            } else {
                self.refused.get_or_insert((field, source));
            }
            false
        }
    }

    fn apply(
        &mut self,
        profile: &Profile,
        source: PolicySource,
        patch: &ModelSettings,
        exact: bool,
    ) {
        use ModelField::*;
        let reset = |field| patch.reset.contains(&Reset::All) || patch.reset.contains(&field);
        let bounds = self.report.constraints;
        // An inherited range may be tighter than a saved preference.
        let preference =
            source.personal() || matches!(source, PolicySource::Session | PolicySource::Request);
        let clear = reset(Reset::MaxTokens);
        if (clear || patch.max_tokens.is_some())
            && self.accept(
                source,
                MaxTokens,
                !preference || bounds.accepts_tokens(patch.max_tokens),
            )
        {
            self.max_tokens = patch.max_tokens;
            self.session_max_tokens = source == PolicySource::Session;
        }
        let clear = reset(Reset::Temperature);
        // A reset must satisfy the range with what the adapter will send.
        let temperature = patch.temperature.or(self.default_temperature);
        if (clear || patch.temperature.is_some())
            && self.accept(
                source,
                Temperature,
                !preference
                    || (bounds.accepts_temperature(temperature)
                        && (bounds.temperature.is_none() || temperature.is_some())),
            )
        {
            self.temperature = patch.temperature;
            self.session_temperature = source == PolicySource::Session;
        }
        let clear = reset(Reset::Capabilities);
        if (clear || !patch.capabilities.empty()) && self.accept(source, Capabilities, true) {
            if clear {
                self.capabilities = Default::default();
            }
            self.capabilities = self.capabilities.overlay(patch.capabilities);
        }
        self.limits = self.limits.constrain(patch.limits);
        if (reset(Reset::Reasoning) || patch.reasoning_effort.is_some())
            && self.accept(source, Reasoning, true)
        {
            self.think = None;
            self.reasoning_effort = patch.reasoning_effort;
        }
        if reset(Reset::Options) || patch.options.is_some() {
            // Native reasoning is also governed by the reasoning setting.
            let native_reasoning = |options| {
                matches!(
                    options,
                    Some(
                        GenerationOptions::Deepseek { .. }
                            | GenerationOptions::Openrouter { .. }
                            | GenerationOptions::Anthropic { .. }
                            | GenerationOptions::Gemini { .. }
                    )
                )
            };
            let permitted = !(native_reasoning(patch.options) || native_reasoning(self.options))
                || self.report.permits(source, Reasoning);
            let over_ceiling = source.personal()
                && bounds
                    .max_tokens
                    .is_some_and(|max| profile.inactive_budget(patch, max));
            if self.accept(source, Options, permitted && !over_ceiling) {
                self.options = patch.options;
                self.model_options = exact && self.options.is_some();
            }
        }
        let clear = reset(Reset::Compaction);
        if (clear || patch.compaction.is_some()) && self.accept(source, Compaction, true) {
            if clear {
                self.compaction = None;
            }
            if let Some(next) = patch.compaction {
                let prior = self.compaction.unwrap_or_default();
                self.compaction = Some(CompactionDefaults {
                    method: next.method.or(prior.method),
                    keep_recent: next.keep_recent.or(prior.keep_recent),
                    compact_threshold: next.compact_threshold.or(prior.compact_threshold),
                });
            }
        }
    }

    /// Only advisory tuning may be omitted. Session edits are explicit,
    /// even on a profile without shared constraints or writer restrictions.
    pub(super) fn requires_tuning(&self) -> bool {
        let restricted = |field| {
            self.report
                .overrides
                .get(&field)
                .is_some_and(|writers| writers.len() < OverrideScope::ALL.len())
        };
        !self.report.constraints.empty()
            || (self.max_tokens.is_some()
                && (self.session_max_tokens || restricted(ModelField::MaxTokens)))
            || (self.temperature.is_some()
                && (self.session_temperature || restricted(ModelField::Temperature)))
    }

    pub(super) fn option_source(&self) -> OptionSource {
        if self.model_options {
            OptionSource::Model
        } else if self.options.is_some() || self.reasoning_effort.is_some() || self.think.is_some()
        {
            OptionSource::Connection
        } else {
            OptionSource::ProviderDefault
        }
    }
}

impl Profile {
    pub(super) fn controls(&self, model: Option<&str>, observed: Capabilities) -> Controls<'_> {
        self.resolve_controls(model, observed, None, false)
    }

    pub(super) fn request_controls(
        &self,
        model: Option<&str>,
        request: Option<&RequestOptions>,
        trace: bool,
    ) -> Result<Controls<'_>> {
        let patch = request.map(RequestOptions::patch).transpose()?;
        let mut controls =
            self.resolve_controls(model, Capabilities::default(), patch.as_ref(), trace);
        if let Some(protocol) = request.and_then(|r| r.schema_protocol) {
            self.check_schema_protocol(protocol)?;
            controls.accept(PolicySource::Request, ModelField::Options, true);
        }
        Ok(controls)
    }

    fn resolve_controls(
        &self,
        model: Option<&str>,
        observed: Capabilities,
        request: Option<&ModelSettings>,
        trace: bool,
    ) -> Controls<'_> {
        let report = ModelExplanation::collect(self, model);
        let mut result = Controls {
            capabilities: observed,
            default_temperature: (report.constraints.temperature.is_some()
                && self.adapter().dialect == super::Dialect::DeterministicText)
                .then_some(0.0),
            report,
            trace,
            ..Default::default()
        };
        result.apply(
            self,
            PolicySource::Provider,
            &ModelSettings {
                max_tokens: self.max_tokens,
                temperature: self.temperature,
                reasoning_effort: self.reasoning_effort,
                options: self.options,
                compaction: self.compaction,
                ..Default::default()
            },
            false,
        );
        result.think = self.think;
        for (source, policy) in self.policies() {
            if let Some(id) = &policy.default_model {
                let available = !source.personal()
                    || (self.model_allowed(id)
                        && (self.model.as_ref() == Some(id) || self.models.contains(id)));
                if result.accept(source, ModelField::DefaultModel, available) {
                    result.default_model = Some(id);
                }
            }
            if let Some(catalog) = &policy.catalog {
                if result.accept(source, ModelField::Catalog, true) {
                    result.catalog = Some(catalog);
                }
            }
            result.apply(self, source, &policy.defaults, false);
            if let Some(id) = model {
                if source == PolicySource::Provider {
                    if let Some(options) = self.model_options.get(id) {
                        result.options = Some(*options);
                        result.model_options = true;
                        if trace {
                            result.report.sources.insert(ModelField::Options, source);
                        }
                    }
                }
                if let Some(patch) = policy.models.get(id) {
                    result.apply(self, source, patch, true);
                }
            }
        }
        if let Some(request) = request {
            result.apply(self, PolicySource::Request, request, false);
        }
        if result.max_tokens.is_none() {
            if let Some(max) = result.report.constraints.max_tokens {
                result.max_tokens = Some(if self.kind == super::ProviderKind::Anthropic {
                    max.min(4096)
                } else {
                    max
                });
            }
        }
        result.temperature = result.temperature.or(result.default_temperature);
        let mut limits = self.adapter_limits().constrain(result.limits);
        if let Some(local) = model.and_then(|id| self.model_capabilities.get(id)) {
            limits = limits.constrain(*local);
        }
        result.capabilities = limits.constrain(result.capabilities);
        result
    }

    pub fn project_capabilities(&self, model: &str, observed: Capabilities) -> Capabilities {
        self.controls(Some(model), observed).capabilities
    }

    pub fn selected_reasoning_effort(&self) -> Option<ReasoningEffort> {
        self.controls(self.model.as_deref(), Capabilities::default())
            .reasoning_effort
    }

    pub fn selected_compaction(&self) -> Option<CompactionDefaults> {
        self.controls(self.model.as_deref(), Capabilities::default())
            .compaction
    }
}

#[cfg(test)]
mod tests;
