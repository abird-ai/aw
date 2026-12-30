//! aw application facade. Rust library consumers should normally depend directly
//! on `aw-agent-core` (and, when needed, `aw-providers`), not on the CLI package.
use aw_agent_core::provider::{CompletionFuture, DeltaSink, Provider};
#[cfg(feature = "durable")]
use aw_agent_core::provider::{InvocationContext, ModelFuture, TurnOptions};
use aw_agent_core::Message;
#[cfg(feature = "durable")]
use aw_agent_core::ToolSpec;
pub use aw_agent_core::{
    agent, budget, completion, conversation, error, extension, input_history, limits, retry,
};
pub use aw_agent_core::{
    AccountDescriptor, AccountOwner, BillingOwner, CredentialCustody, PrincipalId,
    ProviderAccounts, ProviderSelection, SourceKind, Tool, ToolPolicy, ToolSource,
};
pub use aw_agent_core::{
    Agent, AgentBuilder, AgentEvent, AgentExecutionBinding, AgentOptions, CancellationToken, Error,
    Extension, Hook, Result,
};
pub use aw_providers::{catalog, config, discovery, metering, provider};
#[cfg(feature = "durable")]
use aw_store::SessionStore;
pub use aw_tools_adapter::{LocalToolConcurrency, LocalToolLimits, LocalToolOptions, ToolMode};
use std::sync::Arc;
#[cfg(test)]
mod test_support;
#[cfg(feature = "durable")]
use zeroize::Zeroizing;
/// Native SQLite-writer-fenced Actor Input owner SDK. Does not open any RPC
/// listener or persist/replay queued message payloads on its own.
#[cfg(feature = "durable")]
pub mod actor_owner;
#[cfg(feature = "durable")]
pub mod agent_jobs;
#[cfg(feature = "durable")]
pub mod agent_lifecycle;
pub mod connection_keys;
pub mod context;
#[cfg(feature = "durable")]
pub mod context_flow;
#[cfg(feature = "durable")]
mod events;
pub mod extension_prompts;
#[cfg(feature = "durable")]
pub mod extension_secrets;
pub mod extension_settings;
pub mod extension_status;
#[cfg(any(feature = "workspace", all(feature = "web", feature = "surfaces")))]
pub mod file_activity;
pub mod headless;
#[cfg(feature = "jsonl")]
pub mod jsonl_compaction;
// Historical receipt/restart fixtures, never installable model Tools.
#[cfg(all(test, feature = "durable"))]
pub mod model_management;
#[cfg(feature = "oidc")]
pub mod oidc_flow;
#[cfg(feature = "durable")]
pub mod policy_runtime;
pub mod presentation;
pub mod project_resources;
pub mod prompts;
#[cfg(feature = "durable")]
pub mod provider_funding;
#[cfg(feature = "durable")]
pub mod sessions;
pub mod terminal;
#[cfg(feature = "web")]
pub mod web;
#[cfg(feature = "surfaces")]
pub use aw_surfaces as surfaces;

struct UnconfiguredProvider;
impl Provider for UnconfiguredProvider {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _model: &'a str,
        _sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async {
            Err(Error::Config(
                "configure a provider/model in Settings before sending".into(),
            ))
        })
    }
}

#[cfg(feature = "durable")]
struct SecretStoreHttpProvider {
    profile: config::Profile,
    idle_timeout: std::time::Duration,
    store: SessionStore,
    actor: PrincipalId,
    account_id: String,
    expected_version: u64,
}

#[cfg(feature = "durable")]
impl SecretStoreHttpProvider {
    fn resolve(&self, model: &str) -> Result<provider::HttpProvider> {
        let secrets = self.store.local_secret_store()?;
        let resolved = self.store.resolve_server_provider_secret(
            &self.actor,
            &self.account_id,
            model,
            &self.profile.base_url,
            "local",
            self.expected_version,
            &secrets,
        )?;
        let expected_kind = self.profile.kind.account_kind();
        if resolved.account.provider_kind != expected_kind {
            return Err(Error::Denied(
                "selected provider account kind does not match the selected profile",
            ));
        }
        let credential = std::str::from_utf8(resolved.secret.as_slice())
            .map_err(|_| Error::Config("selected server credential must be UTF-8".into()))?;
        let mut profile = self.profile.clone();
        profile.api_key_env = None;
        profile.api_key_id = None;
        provider::HttpProvider::new_with_credential(
            profile,
            Zeroizing::new(credential.to_owned()),
            self.idle_timeout,
        )
    }
}

#[cfg(feature = "durable")]
impl Provider for SecretStoreHttpProvider {
    fn recorded_inference(
        &self,
        model: &str,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        Ok(Some(self.profile.resolve_model(model)?.model_facts()))
    }
    fn supports_tools(&self) -> bool {
        self.profile.supports_tools()
    }

    fn invoke<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.invoke_with_options(
                context,
                messages,
                model,
                tools,
                sink,
                &TurnOptions::default(),
            )
            .await
        })
    }
    fn validate_turn_options(&self, options: &TurnOptions) -> Result<()> {
        self.profile.validate_turn_options(options)
    }
    fn validate_model_options(&self, model: &str, options: &TurnOptions) -> Result<()> {
        self.profile.validate_model_options(model, options)
    }
    fn validate_model_request(
        &self,
        model: &str,
        options: &TurnOptions,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        self.profile
            .validate_model_request(model, options)
            .map(Some)
    }
    fn request_tool_limit(
        &self,
        options: &TurnOptions,
        facts: &aw_agent_core::provider::target::ModelFacts,
    ) -> aw_agent_core::provider::ToolInputLimit {
        self.profile.request_tool_limit(options, facts)
    }

    fn invoke_with_options<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile
                .validate_invocation(model, messages, tools, Some((context, options)))?;
            if context.identity.account_id != self.account_id
                || context.identity.credential_version != Some(self.expected_version)
                || context.identity.actor != self.actor
            {
                return Err(Error::Denied(
                    "provider invocation identity does not match the selected SecretStore account/version",
                ));
            }
            self.resolve(model)?
                .invoke_with_options(context, messages, model, tools, sink, options)
                .await
        })
    }

    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, tools)?;
            let provider = self.resolve(model)?;
            provider.stream_tools(messages, model, tools, sink).await
        })
    }

    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, &[])?;
            let provider = self.resolve(model)?;
            provider.stream(messages, model, sink).await
        })
    }
}

#[cfg(feature = "oidc")]
struct OAuthStoreHttpProvider {
    profile: config::Profile,
    idle_timeout: std::time::Duration,
    store: SessionStore,
    actor: PrincipalId,
    refresh_lock: tokio::sync::Mutex<()>,
}

#[cfg(feature = "oidc")]
impl OAuthStoreHttpProvider {
    fn connector_id(profile: &config::Profile) -> Result<&str> {
        let id = profile
            .oauth_connector
            .as_deref()
            .ok_or_else(|| Error::Config("OAuth-backed profile has no connector".into()))?;
        if profile.kind != config::ProviderKind::OpenaiResponses {
            return Err(Error::Config(
                "OAuth-backed ChatGPT profile must use openai-responses".into(),
            ));
        }
        Ok(id)
    }

    fn new(
        profile: &config::Profile,
        idle_timeout: std::time::Duration,
        actor: &PrincipalId,
        store: SessionStore,
    ) -> Result<Self> {
        let id = Self::connector_id(profile)?;
        profile.validate()?;
        let connector = store.oauth_connector_for_owner(actor, id)?;
        if connector.status != "active" {
            return Err(Error::Denied("selected ChatGPT connection is not active"));
        }
        Ok(Self {
            profile: profile.clone(),
            idle_timeout,
            store,
            actor: actor.clone(),
            refresh_lock: tokio::sync::Mutex::new(()),
        })
    }

    async fn resolve(&self) -> Result<provider::HttpProvider> {
        let id = Self::connector_id(&self.profile)?;
        // Refresh tokens rotate. Serialize access-token refresh for one
        // registered ChatGPT account so concurrent callers cannot race and
        // invalidate each other's replacement refresh token.
        let _refresh_guard = self.refresh_lock.lock().await;
        let token = oidc_flow::chatgpt_plan_access_token(&self.store, &self.actor, id).await?;
        provider::HttpProvider::new_with_credential(self.profile.clone(), token, self.idle_timeout)
    }
}

#[cfg(feature = "oidc")]
impl Provider for OAuthStoreHttpProvider {
    fn recorded_inference(
        &self,
        model: &str,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        Ok(Some(self.profile.resolve_model(model)?.model_facts()))
    }
    fn supports_tools(&self) -> bool {
        self.profile.supports_tools()
    }

    fn invoke<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, tools)?;
            let provider = self.resolve().await?;
            provider.invoke(context, messages, model, tools, sink).await
        })
    }

    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, tools)?;
            let provider = self.resolve().await?;
            provider.stream_tools(messages, model, tools, sink).await
        })
    }

    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, &[])?;
            let provider = self.resolve().await?;
            provider.stream(messages, model, sink).await
        })
    }
}

/// Build a same-user local execution for a SecretStore-backed Sign in with
/// ChatGPT connection. Construction reads only local metadata; OAuth refresh or
/// inference network I/O is deferred until the first admitted request.
#[cfg(feature = "oidc")]
pub fn configured_oauth_execution(
    settings: &config::Settings,
    _ctx: &context::ExecutionContext,
    tool_options: &LocalToolOptions,
    store: SessionStore,
    web_owner: bool,
) -> Result<Agent> {
    Ok(
        configured_oauth_execution_with_runtime(settings, _ctx, tool_options, store, web_owner)?
            .agent,
    )
}

pub struct ConfiguredExecution {
    pub agent: Agent,
    pub job_runtime: Option<Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
}

#[derive(Clone)]
pub struct ConfiguredProviderSelection {
    pub selection: ProviderSelection,
    pub options: AgentOptions,
}

#[cfg(feature = "durable")]
fn configured_agent_options(settings: &config::Settings) -> Result<AgentOptions> {
    let model = settings
        .profile
        .model
        .clone()
        .ok_or_else(|| Error::Config("model missing".into()))?;
    let mut options = AgentOptions::new(settings.profile_name.clone(), model);
    options.system_prompt = settings.system_prompt.clone();
    options.request_timeout = settings.request_timeout;
    options.max_output_bytes = settings.max_output_bytes;
    Ok(options)
}

#[cfg(feature = "durable")]
fn local_provider_account(
    settings: &config::Settings,
    actor: &PrincipalId,
) -> Result<(AccountDescriptor, Arc<dyn Provider>)> {
    let provider: Arc<dyn Provider> = Arc::new(provider::LazyHttpProvider::new(
        settings.profile.clone(),
        settings.idle_timeout,
    )?);
    Ok((
        AccountDescriptor::personal(
            settings.profile_name.clone(),
            actor.clone(),
            "local",
            settings.profile.effective_models(),
        ),
        provider,
    ))
}

#[cfg(feature = "oidc")]
fn oauth_provider_account(
    settings: &config::Settings,
    actor: &PrincipalId,
    store: SessionStore,
) -> Result<(AccountDescriptor, Arc<dyn Provider>)> {
    let provider = Arc::new(OAuthStoreHttpProvider::new(
        &settings.profile,
        settings.idle_timeout,
        actor,
        store,
    )?);
    Ok((
        AccountDescriptor::personal(
            settings.profile_name.clone(),
            actor.clone(),
            "local",
            settings.profile.effective_models(),
        ),
        provider,
    ))
}

#[cfg(feature = "durable")]
fn persisted_server_provider_account(
    settings: &config::Settings,
    actor: &PrincipalId,
    store: SessionStore,
    account_id: &str,
) -> Result<(AccountDescriptor, Arc<dyn Provider>)> {
    let model = settings
        .profile
        .model
        .as_deref()
        .ok_or_else(|| Error::Config("model missing".into()))?;
    let info = store.provider_account_for_use(
        actor,
        account_id,
        model,
        &settings.profile.base_url,
        "local",
    )?;
    let version = info.secret_version.ok_or(Error::Denied(
        "selected server provider account has no active credential version",
    ))?;
    let expected_kind = settings.profile.kind.account_kind();
    if info.provider_kind != expected_kind {
        return Err(Error::Denied(
            "selected provider account kind does not match the selected profile",
        ));
    }
    settings.profile.validate()?;
    let provider: Arc<dyn Provider> = Arc::new(SecretStoreHttpProvider {
        profile: settings.profile.clone(),
        idle_timeout: settings.idle_timeout,
        store,
        actor: actor.clone(),
        account_id: info.id.clone(),
        expected_version: version,
    });
    Ok((
        AccountDescriptor {
            id: info.id,
            owner: AccountOwner::Server(info.account_owner),
            payer: BillingOwner::Shared(info.payer),
            credential_custody: CredentialCustody::Server(info.executor_id.clone()),
            credential_version: Some(version),
            inference_executor: info.executor_id,
            allowed_models: info.allowed_models,
            grants: std::collections::BTreeSet::from([actor.clone()]),
            shared_with_all_authenticated: false,
        },
        provider,
    ))
}

/// Build one trusted provider selection for an already-authenticated Agent
/// principal. The actor is never taken from model/RPC data. Personal accounts
/// remain owner-only; server accounts retain their persisted grant checks.
#[cfg(feature = "durable")]
pub fn configured_provider_selection_for_actor(
    settings: &config::Settings,
    actor: PrincipalId,
    store: SessionStore,
    account_selector: Option<&str>,
) -> Result<ConfiguredProviderSelection> {
    let mut options = configured_agent_options(settings)?;
    let (account, provider) = if let Some(account_id) = account_selector {
        persisted_server_provider_account(settings, &actor, store, account_id)?
    } else if settings.profile.oauth_connector.is_some() {
        #[cfg(feature = "oidc")]
        {
            oauth_provider_account(settings, &actor, store)?
        }
        #[cfg(not(feature = "oidc"))]
        {
            return Err(Error::Config(
                "this build disabled Sign in with ChatGPT support".into(),
            ));
        }
    } else {
        local_provider_account(settings, &actor)?
    };
    let selected_account = account.id.clone();
    options.profile = selected_account.clone();
    let accounts = ProviderAccounts::new("local")?;
    accounts.register(account, provider)?;
    let selection = accounts.select(&actor, &selected_account, &options.model)?;
    Ok(ConfiguredProviderSelection { selection, options })
}

#[cfg(feature = "oidc")]
pub fn configured_oauth_execution_with_runtime<'a>(
    settings: &config::Settings,
    _ctx: &context::ExecutionContext,
    tool_options: impl Into<aw_host::LocalTools<'a>>,
    store: SessionStore,
    web_owner: bool,
) -> Result<ConfiguredExecution> {
    let options = configured_agent_options(settings)?;
    let actor = if web_owner {
        PrincipalId::new("browser:paired")?
    } else {
        PrincipalId::new(aw_platform::local_principal()?)?
    };
    let (account, provider) = oauth_provider_account(settings, &actor, store)?;
    let builder = Agent::builder(provider, options).account(account, actor.clone(), "local");
    let configured =
        aw_host::LocalHost::new(actor, tool_options).configure_with_runtime(builder)?;
    Ok(ConfiguredExecution {
        agent: configured.builder.build()?,
        job_runtime: configured.job_runtime,
    })
}

/// Register one explicitly selected durable server/shared provider account into
/// this agent's transient registry for the current authenticated actor only.
/// Returns false when no durable account with this ID exists.
#[cfg(feature = "durable")]
pub fn register_persisted_server_account(
    agent: &Agent,
    settings: &config::Settings,
    store: SessionStore,
    account_id: &str,
) -> Result<bool> {
    if !store.provider_account_registered(account_id)? {
        return Ok(false);
    }
    let (account, provider) =
        persisted_server_provider_account(settings, agent.actor(), store, account_id)?;
    agent.register_provider_account(account, provider)?;
    Ok(true)
}

/// Build the local control plane before any provider/model exists. The
/// placeholder account is revoked before returning and can never be selected.
pub fn unconfigured_execution(
    settings: &config::Settings,
    ctx: &context::ExecutionContext,
    tool_options: &LocalToolOptions,
) -> Result<Agent> {
    Ok(unconfigured_execution_with_runtime(settings, ctx, tool_options)?.agent)
}

pub fn unconfigured_execution_with_runtime<'a>(
    settings: &config::Settings,
    _ctx: &context::ExecutionContext,
    tool_options: impl Into<aw_host::LocalTools<'a>>,
) -> Result<ConfiguredExecution> {
    unconfigured_for_actor(
        settings,
        tool_options,
        PrincipalId::new(aw_platform::local_principal()?)?,
    )
}

/// Network browsers can pair before a model is configured, but never as the
/// local Settings owner or with an implicit provider grant.
#[cfg(feature = "durable")]
pub fn unconfigured_browser_execution_with_runtime<'a>(
    settings: &config::Settings,
    ctx: &context::ExecutionContext,
    tool_options: impl Into<aw_host::LocalTools<'a>>,
) -> Result<ConfiguredExecution> {
    unconfigured_for_actor(settings, tool_options, sessions::actor(ctx, true)?)
}

fn unconfigured_for_actor<'a>(
    settings: &config::Settings,
    tool_options: impl Into<aw_host::LocalTools<'a>>,
    actor: PrincipalId,
) -> Result<ConfiguredExecution> {
    let mut options = AgentOptions::new(settings.profile_name.clone(), "__unconfigured");
    options.system_prompt = settings.system_prompt.clone();
    options.request_timeout = settings.request_timeout;
    options.max_output_bytes = settings.max_output_bytes;
    let account = AccountDescriptor::personal(
        "__unconfigured",
        actor.clone(),
        "local",
        ["__unconfigured".into()],
    );
    let builder = Agent::builder(Arc::new(UnconfiguredProvider), options).account(
        account,
        actor.clone(),
        "local",
    );
    let configured =
        aw_host::LocalHost::new(actor, tool_options).configure_with_runtime(builder)?;
    let agent = configured.builder.build()?;
    agent.provider_accounts().revoke("__unconfigured")?;
    Ok(ConfiguredExecution {
        agent,
        job_runtime: configured.job_runtime,
    })
}

/// Builds the default SDK host without contacting a provider. Both frontends
/// call this factory. Custom consumers can register extensions on AgentBuilder.
pub fn configured_agent_builder(settings: &config::Settings) -> Result<AgentBuilder> {
    let model = settings.profile.model.clone().ok_or_else(|| {
        Error::Config("set --model-id / AW_MODEL / profile.model explicitly".into())
    })?;
    let provider = std::sync::Arc::new(provider::LazyHttpProvider::new(
        settings.profile.clone(),
        settings.idle_timeout,
    )?);
    let mut options = AgentOptions::new(settings.profile_name.clone(), model);
    options.system_prompt = settings.system_prompt.clone();
    options.request_timeout = settings.request_timeout;
    options.max_output_bytes = settings.max_output_bytes;
    Ok(Agent::builder(provider, options))
}

/// Default composition with no extra native extension registrations.
pub fn configured_agent(settings: &config::Settings) -> Result<Agent> {
    configured_agent_builder(settings)?.build()
}

/// Explicit native CLI or paired-browser composition. The browser principal is
/// not the server's Unix login; using a server account is an explicit owner grant.
pub fn configured_execution(
    settings: &config::Settings,
    _ctx: &context::ExecutionContext,
    tool_options: &LocalToolOptions,
    web_owner: bool,
) -> Result<Agent> {
    Ok(configured_execution_with_runtime(settings, _ctx, tool_options, web_owner)?.agent)
}

pub fn configured_execution_with_runtime<'a>(
    settings: &config::Settings,
    _ctx: &context::ExecutionContext,
    tool_options: impl Into<aw_host::LocalTools<'a>>,
    web_owner: bool,
) -> Result<ConfiguredExecution> {
    use std::collections::BTreeSet;
    let mut builder = configured_agent_builder(settings)?;
    let actor = if web_owner {
        PrincipalId::new("browser:paired")?
    } else {
        PrincipalId::new(aw_platform::local_principal()?)?
    };
    let model = settings
        .profile
        .model
        .clone()
        .ok_or_else(|| Error::Config("model missing".into()))?;
    let account = if web_owner {
        AccountDescriptor {
            id: settings.profile_name.clone(),
            owner: AccountOwner::Server("local-web-owner".into()),
            payer: BillingOwner::Shared("server-default".into()),
            credential_custody: CredentialCustody::Server("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            allowed_models: BTreeSet::from([model]),
            grants: BTreeSet::from([actor.clone()]),
            shared_with_all_authenticated: false,
        }
    } else {
        AccountDescriptor::personal(
            settings.profile_name.clone(),
            actor.clone(),
            "local",
            [model],
        )
    };
    builder = builder.account(account, actor.clone(), "local");
    let configured =
        aw_host::LocalHost::new(actor, tool_options).configure_with_runtime(builder)?;
    Ok(ConfiguredExecution {
        agent: configured.builder.build()?,
        job_runtime: configured.job_runtime,
    })
}

/// Register or replace one same-user OAuth-backed ChatGPT plan profile in the
/// live account registry. Token resolution/refresh remains lazy until dispatch.
#[cfg(feature = "oidc")]
pub fn register_oauth_profile(
    agent: &Agent,
    name: &str,
    profile: &config::Profile,
    idle_timeout: std::time::Duration,
    store: SessionStore,
) -> Result<bool> {
    let models = profile.effective_models();
    if models.is_empty() {
        // Withdrawal needs an OAuth profile, not a usable connector.
        OAuthStoreHttpProvider::connector_id(profile)?;
        agent.provider_accounts().revoke(name)?;
        return Ok(false);
    }
    let provider = Arc::new(OAuthStoreHttpProvider::new(
        profile,
        idle_timeout,
        agent.actor(),
        store,
    )?);
    agent.register_provider_account(
        AccountDescriptor::personal(name, agent.actor().clone(), "local", models),
        provider,
    )?;
    Ok(true)
}

/// Register or replace one local same-user provider profile in the live account
/// registry. A profile with no allowed models is deliberately not executable.
pub fn register_local_profile(
    agent: &Agent,
    name: &str,
    profile: &config::Profile,
    idle_timeout: std::time::Duration,
) -> Result<bool> {
    if profile.oauth_connector.is_some() {
        return Err(Error::Config(
            "OAuth-backed profiles require register_oauth_profile".into(),
        ));
    }
    let models = profile.effective_models();
    if models.is_empty() {
        agent.provider_accounts().revoke(name)?;
        return Ok(false);
    }
    let provider: Arc<dyn Provider> = Arc::new(provider::LazyHttpProvider::new(
        profile.clone(),
        idle_timeout,
    )?);
    agent.register_provider_account(
        AccountDescriptor::personal(name, agent.actor().clone(), "local", models),
        provider,
    )?;
    Ok(true)
}

/// Optional presentation data only. Prefer depending on aw-workspace directly
/// when embedding the reducer/editor without application/provider machinery.
#[cfg(feature = "workspace")]
pub use aw_workspace as workspace_model;

#[cfg(feature = "workspace")]
pub use aw_git as git;
#[cfg(feature = "workspace")]
pub use aw_terminal as terminal_service;

/// Optional local-owner client; has no provider configuration or state database.
#[cfg(feature = "client")]
pub use aw_client as client;

/// Optional personal-executor bridge. No transport is started by importing it.
#[cfg(feature = "device")]
pub use aw_inference as inference;

/// Optional stable internal participant directory; no authentication by naming.
#[cfg(feature = "team")]
pub use aw_identity as identity;

#[cfg(test)]
mod execution_policy_tests {
    use super::*;

    #[test]
    fn tools_off_keeps_local_adapter_noop_but_stock_execution_policy_is_global() {
        let mut options = LocalToolOptions::new(".", ToolMode::Off);
        options.execution_site = "fixture-site".into();
        options.concurrency = LocalToolConcurrency {
            graph_width: 1,
            parallelism: aw_agent_core::ToolParallelism {
                max_parallel_reads: 1,
                allow_parallel_shell: false,
                max_parallel_shell: 1,
            },
        };
        // Local-only limits are deliberately irrelevant while local tools are off.
        options.limits.result_bytes = 1;
        let builder = Agent::builder(
            Arc::new(UnconfiguredProvider),
            AgentOptions::new("fixture", "model"),
        );
        let actor = PrincipalId::new("local").unwrap();
        let agent = aw_host::configure_local(builder, actor, &options)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(agent.tool_execution_site(), "fixture-site");
        assert_eq!(
            agent.tool_parallelism(),
            aw_agent_core::ToolParallelism {
                max_parallel_reads: 1,
                allow_parallel_shell: false,
                max_parallel_shell: 1,
            }
        );
        assert!(agent.tool_specs().is_empty());
    }

    #[cfg(feature = "oidc")]
    #[test]
    fn oauth_registration_validates_before_replacing_a_live_account() -> Result<()> {
        use aw_store::{MemorySecretStore, OAuthTokenSet};
        use config::{GenerationOptions, Profile, ProviderKind, Verbosity};

        let agent = Agent::builder(
            Arc::new(UnconfiguredProvider),
            AgentOptions::new("base", "writer"),
        )
        .build()?;
        let actor = agent.actor();
        let store = SessionStore::in_memory()?;
        let secrets = MemorySecretStore::default();
        store.create_oauth_connector(
            actor,
            &secrets,
            "fixture",
            "https://auth.invalid/authorize",
            "https://auth.invalid/token",
            "client",
            "none",
            ["read".into()].into(),
            None,
        )?;
        store.store_oauth_token_set(
            actor,
            &secrets,
            "fixture",
            &OAuthTokenSet {
                access_token: "fixture-only".into(),
                refresh_token: None,
                id_token: None,
                oidc_issuer: None,
                oidc_subject: None,
                token_type: "Bearer".into(),
                scopes: ["read".into()].into(),
                access_expires_at: None,
            },
        )?;
        drop(secrets); // Registration needs only the connector metadata.

        let mut plan =
            Profile::for_endpoint(ProviderKind::OpenaiResponses, "https://plan.invalid/v1");
        plan.model = Some("writer".into());
        plan.oauth_connector = Some("fixture".into());
        plan.oauth_host_id = Some("urn:uuid:00000000-0000-4000-8000-000000000001".into());
        let register = |profile: &Profile| {
            register_oauth_profile(
                &agent,
                "plan",
                profile,
                std::time::Duration::from_secs(2),
                store.clone(),
            )
        };
        assert!(register(&plan)?);
        let selected = agent.provider_accounts().select(actor, "plan", "writer")?;

        let mut mixed = plan.clone();
        mixed.api_key_env = Some("AW_UNUSED_FIXTURE".into());
        let mut unpaired = plan.clone();
        unpaired.oauth_host_id = None;
        let mut sibling = plan.clone();
        sibling.model_options.insert(
            "reader".into(),
            GenerationOptions::Responses {
                verbosity: Verbosity::Low,
            },
        );
        let checks = [mixed, unpaired, sibling].map(|profile| {
            assert!(matches!(profile.validate(), Err(Error::Config(_))));
            register(&profile)
        });
        assert!(
            checks.iter().all(|r| matches!(r, Err(Error::Config(_)))),
            "{checks:?}"
        );
        selected.revalidate()?;

        plan.model = None;
        plan.oauth_connector = None;
        assert!(matches!(register(&plan), Err(Error::Config(_))));
        selected.revalidate()?;
        plan.oauth_connector = Some("absent".into());
        assert!(!register(&plan)?);
        assert!(matches!(selected.revalidate(), Err(Error::Denied(_))));
        Ok(())
    }

    #[cfg(feature = "durable")]
    #[test]
    fn server_registration_validates_before_replacing_a_live_account() -> Result<()> {
        use aw_store::MemorySecretStore;
        use config::{GenerationOptions, Profile, ProviderKind, Settings, Verbosity};
        use std::time::Duration;

        let agent = Agent::builder(
            Arc::new(UnconfiguredProvider),
            AgentOptions::new("base", "writer"),
        )
        .build()?;
        let actor = agent.actor();
        let store = SessionStore::in_memory()?;
        let mut profile = Profile::for_endpoint(ProviderKind::Openai, "https://fixture.invalid/v1");
        profile.model = Some("writer".into());
        profile.models.push("reader".into());
        profile.api_key_env = Some("AW_UNUSED_FIXTURE".into());
        store.create_server_provider_account(
            actor,
            &MemorySecretStore::default(),
            "shared",
            profile.kind.account_kind(),
            &profile.base_url,
            "team",
            "local",
            profile.effective_models(),
            b"fixture-only",
        )?;
        let mut settings = Settings {
            profile_name: "fixture".into(),
            profile,
            system_prompt: String::new(),
            request_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(2),
            max_output_bytes: config::MAX_OUTPUT_BYTES,
        };
        let register = |settings: &Settings, id: &str| {
            register_persisted_server_account(&agent, settings, store.clone(), id)
        };
        assert!(register(&settings, "shared")?);
        let selected = agent
            .provider_accounts()
            .select(actor, "shared", "writer")?;

        settings.profile.model_options.insert(
            "reader".into(),
            GenerationOptions::Responses {
                verbosity: Verbosity::Low,
            },
        );
        settings.profile.resolve_model("writer")?;
        assert!(matches!(
            configured_provider_selection_for_actor(
                &settings,
                actor.clone(),
                store.clone(),
                Some("shared"),
            ),
            Err(Error::Config(_))
        ));
        assert!(matches!(
            register(&settings, "shared"),
            Err(Error::Config(_))
        ));
        selected.revalidate()?;

        settings.profile.base_url = "https://other.invalid/v1".into();
        assert!(matches!(
            register(&settings, "shared"),
            Err(Error::Denied(_))
        ));
        assert!(!register(&settings, "absent")?);
        selected.revalidate()?;

        // Explicit server selection does not consult a local OAuth connector.
        let mut plan =
            Profile::for_endpoint(ProviderKind::OpenaiResponses, "https://fixture.invalid/v1");
        plan.model = Some("writer".into());
        plan.oauth_connector = Some("absent".into());
        plan.oauth_host_id = Some("urn:uuid:00000000-0000-4000-8000-000000000001".into());
        settings.profile = plan;
        settings.profile.api_key_env = Some("AW_UNUSED_FIXTURE".into());
        assert!(matches!(
            register(&settings, "shared"),
            Err(Error::Config(_))
        ));
        selected.revalidate()?;
        settings.profile.api_key_env = None;
        assert!(register(&settings, "shared")?);
        assert!(matches!(selected.revalidate(), Err(Error::Denied(_))));
        Ok(())
    }

    #[cfg(feature = "durable")]
    #[test]
    fn configured_child_provider_selection_keeps_canonical_stable_user_ownership() {
        let mut profile = config::builtins().remove("openai").unwrap();
        profile.model = Some("fixture-model".into());
        let settings = config::Settings {
            profile_name: "fixture-account".into(),
            profile,
            system_prompt: "fixture".into(),
            request_timeout: std::time::Duration::from_secs(5),
            idle_timeout: std::time::Duration::from_secs(5),
            max_output_bytes: config::MAX_OUTPUT_BYTES,
        };
        let actor = PrincipalId::new("user:usr_fixture").unwrap();
        let selected = configured_provider_selection_for_actor(
            &settings,
            actor.clone(),
            SessionStore::in_memory().unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(selected.selection.identity().actor, actor);
        assert_eq!(
            selected.selection.identity().account_owner,
            AccountOwner::User(actor.clone())
        );
        assert_eq!(
            selected.selection.identity().payer,
            BillingOwner::User(actor)
        );
        assert_eq!(selected.options.profile, "fixture-account");
        assert_eq!(selected.options.model, "fixture-model");
    }
}
