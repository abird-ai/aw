//! Identity and credential-placement metadata. NO API keys, tokens, endpoints,
//! cookies or environment-variable names occur in these records.
//!
//! The authenticated host selects the principal. A submitted prompt, model tool
//! call, or browser JSON must never be allowed to choose an arbitrary principal.
use crate::{publication, registry, ComponentVersion, Error, Provider, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct PrincipalId(String);
impl PrincipalId {
    pub fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        valid_id(&id)?;
        Ok(Self(id))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl<'de> Deserialize<'de> for PrincipalId {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}
fn valid_id(s: &str) -> Result<()> {
    if s.is_empty()
        || s.len() > 128
        || !s
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b":._-@".contains(&c))
    {
        return Err(Error::Config(
            "identity/account/executor IDs must be portable 1..128 byte labels".into(),
        ));
    }
    Ok(())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum AccountOwner {
    User(PrincipalId),
    Server(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum BillingOwner {
    User(PrincipalId),
    Shared(String),
}
/// Custody and inference location are different from the collaboration server.
/// BrowserMemory is a descriptor for a future trusted client adapter; the
/// supplied HTTP provider runs in Rust, never automatically in browser JS.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum CredentialCustody {
    UserDevice(String),
    Server(String),
    BrowserMemory(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDescriptor {
    pub id: String,
    pub owner: AccountOwner,
    pub payer: BillingOwner,
    pub credential_custody: CredentialCustody,
    /// Secret-free provenance for a versioned server/shared credential. Personal
    /// and legacy environment-backed accounts remain None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_version: Option<u64>,
    /// The executor allowed to use this opaque provider handle. Never an URL.
    pub inference_executor: String,
    pub allowed_models: BTreeSet<String>,
    /// Explicit grant for using a common account; empty means owner-only.
    pub grants: BTreeSet<PrincipalId>,
    /// Only valid for a server-owned common account, never implicit default.
    pub shared_with_all_authenticated: bool,
}
impl AccountDescriptor {
    pub fn personal(
        id: impl Into<String>,
        user: PrincipalId,
        device: impl Into<String>,
        models: impl IntoIterator<Item = String>,
    ) -> Self {
        let device = device.into();
        Self {
            id: id.into(),
            owner: AccountOwner::User(user.clone()),
            payer: BillingOwner::User(user),
            credential_custody: CredentialCustody::UserDevice(device.clone()),
            credential_version: None,
            inference_executor: device,
            allowed_models: models.into_iter().collect(),
            grants: BTreeSet::new(),
            shared_with_all_authenticated: false,
        }
    }
    fn validate(&self) -> Result<()> {
        valid_id(&self.id)?;
        valid_id(&self.inference_executor)?;
        match &self.owner {
            AccountOwner::User(p) => valid_id(p.as_str())?,
            AccountOwner::Server(id) => valid_id(id)?,
        }
        match &self.payer {
            BillingOwner::User(p) => valid_id(p.as_str())?,
            BillingOwner::Shared(id) => valid_id(id)?,
        }
        match (&self.owner,&self.credential_custody) {
            (AccountOwner::User(_),CredentialCustody::UserDevice(_)|CredentialCustody::BrowserMemory(_))=>{},
            (AccountOwner::Server(_),CredentialCustody::Server(_))=>{},
            _=>return Err(Error::Denied("personal credentials stay on their user executor; server custody must be an explicit server-owned account")),
        }
        if self.credential_version == Some(0) {
            return Err(Error::Config("credential_version must be positive".into()));
        }
        if matches!(self.owner, AccountOwner::User(_)) && self.credential_version.is_some() {
            return Err(Error::Denied(
                "personal account descriptors never carry server credential versions",
            ));
        }
        if self.credential_version.is_some()
            && !matches!(self.credential_custody, CredentialCustody::Server(_))
        {
            return Err(Error::Denied(
                "credential versions are reserved for server SecretStore custody",
            ));
        }
        let site = match &self.credential_custody {
            CredentialCustody::UserDevice(s)
            | CredentialCustody::Server(s)
            | CredentialCustody::BrowserMemory(s) => s,
        };
        valid_id(site)?;
        if site != &self.inference_executor {
            return Err(Error::Denied("credential custody and this executor must match; use a delegated adapter instead of forwarding a key"));
        }
        if self.allowed_models.is_empty() || self.allowed_models.len() > 128 {
            return Err(Error::Config(
                "account needs 1..128 explicitly allowed models".into(),
            ));
        }
        for model in &self.allowed_models {
            if model.is_empty() || model.len() > 256 || model.chars().any(char::is_control) {
                return Err(Error::Config("invalid allowed model".into()));
            }
        }
        if self.grants.len() > 1024 {
            return Err(Error::Limit("too many account grants"));
        }
        for p in &self.grants {
            valid_id(p.as_str())?;
        }
        if let AccountOwner::User(owner) = &self.owner {
            if self.payer != BillingOwner::User(owner.clone()) {
                return Err(Error::Denied("personal account billing must belong to its owner; use an explicit shared account otherwise"));
            }
        }
        if matches!(self.owner, AccountOwner::User(_))
            && (self.shared_with_all_authenticated || !self.grants.is_empty())
        {
            return Err(Error::Denied("personal accounts are owner-only; register an explicit server-owned common account to share"));
        }
        Ok(())
    }
    fn allows(&self, actor: &PrincipalId) -> bool {
        match &self.owner {
            AccountOwner::User(owner) => owner == actor,
            AccountOwner::Server(_) => {
                self.shared_with_all_authenticated || self.grants.contains(actor)
            }
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InvocationIdentity {
    pub actor: PrincipalId,
    pub account_id: String,
    pub account_owner: AccountOwner,
    pub payer: BillingOwner,
    pub credential_custody: CredentialCustody,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_version: Option<u64>,
    pub inference_executor: String,
    pub model: String,
    pub grant_revision: u64,
}
/// Host-issued identity of a native adapter, not an account, model or inference revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderComponent {
    pub owner: String,
    pub id: String,
    pub version: ComponentVersion,
}

#[derive(Clone)]
struct Entry {
    descriptor: AccountDescriptor,
    provider: Arc<dyn Provider>,
    component: Option<Arc<ProviderComponent>>,
    revision: u64,
}
#[derive(Clone, Default)]
struct PoolState {
    entries: BTreeMap<String, Arc<Entry>>,
    revision: u64,
}
/// Trusted owner-managed registry. Concrete providers stay at their executing
/// host; explicit delegated adapters reference permitted personal devices without
/// importing their provider configuration. No fallback path.
#[derive(Clone)]
pub struct ProviderAccounts {
    executor: String,
    state: Arc<publication::Publisher<PoolState>>,
    readers: publication::ReaderFactory<PoolState>,
}
impl ProviderAccounts {
    pub fn new(executor: impl Into<String>) -> Result<Self> {
        let executor = executor.into();
        valid_id(&executor)?;
        let (publisher, readers) = publication::channel(PoolState::default());
        Ok(Self {
            executor,
            state: Arc::new(publisher),
            readers,
        })
    }
    /// Registration never reads a secret or contacts a provider. Handles may be
    /// lazy. Updating a descriptor invalidates existing selected leases.
    pub fn register(
        &self,
        descriptor: AccountDescriptor,
        provider: Arc<dyn Provider>,
    ) -> Result<()> {
        self.register_local(descriptor, provider, None, None)
            .map(|_| ())
    }

    /// Register a local adapter with an exact implementation pin. The pin changes
    /// neither the account descriptor nor the authorization required for selection.
    pub fn register_versioned(
        &self,
        descriptor: AccountDescriptor,
        provider: Arc<dyn Provider>,
        component: ProviderComponent,
    ) -> Result<()> {
        registry::validate_token(&component.owner, 128)?;
        registry::validate_token(&component.id, 128)?;
        self.register_local(descriptor, provider, Some(Arc::new(component)), None)
            .map(|_| ())
    }

    /// Only the original local registration may add a configured model.
    pub(crate) fn extend_local_model(
        &self,
        account: &mut AccountDescriptor,
        revision: u64,
        provider: Arc<dyn Provider>,
        model: String,
    ) -> Result<u64> {
        let mut next = account.clone();
        next.allowed_models.insert(model.clone());
        let revision = self.register_local(next, provider, None, Some(revision))?;
        account.allowed_models.insert(model);
        Ok(revision)
    }

    fn register_local(
        &self,
        descriptor: AccountDescriptor,
        provider: Arc<dyn Provider>,
        component: Option<Arc<ProviderComponent>>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        descriptor.validate()?;
        if descriptor.inference_executor != self.executor || provider.delegated_binding().is_some()
        {
            return Err(Error::Denied("this account belongs to another inference executor; use explicit delegated registration, never forward credentials"));
        }
        // Local registration can replace an account in place. Do not pin its
        // old adapter in the inactive slot until an unrelated account update.
        self.state
            .update_if(None, true, move |state| {
                let prior = state.entries.get(&descriptor.id);
                if expected_revision.is_some()
                    && prior.map(|entry| entry.revision) != expected_revision
                {
                    return Err(Error::Denied(
                        "provider grant changed during model selection",
                    ));
                }
                if state.entries.len() >= 128 && prior.is_none() {
                    return Err(Error::Limit("account registry full"));
                }
                let revision = state
                    .revision
                    .checked_add(1)
                    .ok_or(Error::Limit("account revision exhausted"))?;
                let mut next = state.clone();
                next.revision = revision;
                next.entries.insert(
                    descriptor.id.clone(),
                    Arc::new(Entry {
                        descriptor,
                        provider,
                        component,
                        revision,
                    }),
                );
                Ok((next, revision))
            })
            .map(|(_, revision)| revision)
            .map_err(registry_error)
    }

    /// Explicit host-only registration of a personal-device adapter. Keeps the
    /// normal local-registration location check intact. Never invoked from JSON.
    pub fn register_delegated(
        &self,
        descriptor: AccountDescriptor,
        provider: Arc<dyn Provider>,
    ) -> Result<()> {
        descriptor.validate()?;
        let binding = provider.delegated_binding().ok_or(Error::Denied(
            "provider is not a declared delegated adapter",
        ))?;
        if !matches!(&descriptor.owner, AccountOwner::User(_))
            || !matches!(
                &descriptor.credential_custody,
                CredentialCustody::UserDevice(_)
            )
            || descriptor.inference_executor == self.executor
            || binding.account_id != descriptor.id
            || binding.executor_id != descriptor.inference_executor
        {
            return Err(Error::Denied(
                "delegated registration does not match this personal device account",
            ));
        }
        self.state
            .update(move |state| {
                if state.entries.contains_key(&descriptor.id) {
                    return Err(Error::Denied(
                        "delegated account cannot replace an existing account",
                    ));
                }
                if state.entries.len() >= 128 {
                    return Err(Error::Limit("account registry full"));
                }
                let revision = state
                    .revision
                    .checked_add(1)
                    .ok_or(Error::Limit("account revision exhausted"))?;
                let mut next = state.clone();
                next.revision = revision;
                next.entries.insert(
                    descriptor.id.clone(),
                    Arc::new(Entry {
                        descriptor,
                        provider,
                        component: None,
                        revision,
                    }),
                );
                Ok((next, ()))
            })
            .map_err(registry_error)?;
        Ok(())
    }
    pub fn revoke(&self, account: &str) -> Result<()> {
        // Release the revoked adapter from both publication slots. Actual
        // selections still pin it, even though they can no longer execute.
        self.state
            .update_if(None, true, |state| {
                let mut next = state.clone();
                next.entries.remove(account);
                Ok((next, ()))
            })
            .map_err(registry_error)?;
        Ok(())
    }
    pub fn visible_accounts(&self, actor: &PrincipalId) -> Result<Vec<AccountDescriptor>> {
        let current = self
            .readers
            .reader()
            .map_err(registry_error)?
            .snapshot()
            .map_err(registry_error)?;
        Ok(current
            .value
            .entries
            .values()
            .filter(|entry| entry.descriptor.allows(actor))
            .map(|entry| entry.descriptor.clone())
            .collect())
    }
    /// Call only with an actor established by the host authentication boundary,
    /// not an actor field from an untrusted request. This is capability selection,
    /// not an identity authenticator or a full shared-session ACL service.
    pub fn select(
        &self,
        actor: &PrincipalId,
        account: &str,
        model: &str,
    ) -> Result<ProviderSelection> {
        let current = self
            .readers
            .reader()
            .map_err(registry_error)?
            .snapshot()
            .map_err(registry_error)?;
        let state = &current.value;
        {
            let e = state
                .entries
                .get(account)
                .filter(|e| {
                    e.descriptor.allows(actor) && e.descriptor.allowed_models.contains(model)
                })
                .ok_or(Error::Denied(
                    "provider account or model not permitted; no fallback was used",
                ))?;
            let d = &e.descriptor;
            Ok(ProviderSelection {
                pool: self.clone(),
                provider: e.provider.clone(),
                identity: InvocationIdentity {
                    actor: actor.clone(),
                    account_id: d.id.clone(),
                    account_owner: d.owner.clone(),
                    payer: d.payer.clone(),
                    credential_custody: d.credential_custody.clone(),
                    credential_version: d.credential_version,
                    inference_executor: d.inference_executor.clone(),
                    model: model.into(),
                    grant_revision: e.revision,
                },
            })
        }
    }

    /// Re-select one host-captured invocation identity under current account
    /// authority. Full identity equality includes owner, payer, custody/version,
    /// executor, model and grant revision; there is never account fallback.
    pub fn select_exact(
        &self,
        actor: &PrincipalId,
        identity: &InvocationIdentity,
    ) -> Result<ProviderSelection> {
        if &identity.actor != actor {
            return Err(Error::Denied(
                "provider invocation actor differs from authenticated caller",
            ));
        }
        let selected = self.select(actor, &identity.account_id, &identity.model)?;
        if selected.identity() != identity {
            return Err(Error::Denied(
                "provider/account/payer authority changed; select again explicitly",
            ));
        }
        Ok(selected)
    }
}
/// No secret fields and no public constructor. Selected for ONE caller/run;
/// not stored as a shared conversation-global provider preference.
#[derive(Clone)]
pub struct ProviderSelection {
    pool: ProviderAccounts,
    provider: Arc<dyn Provider>,
    identity: InvocationIdentity,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TurnToolChecks {
    model_allows: Option<bool>,
    input_limit: crate::provider::ToolInputLimit,
    requires_tool_continuation: bool,
}

impl TurnToolChecks {
    /// Check a known nonempty offer without copying its declarations or
    /// preparing the private messages. History still needs `check_input`.
    pub fn require_declarations(self, selected: &ProviderSelection) -> Result<()> {
        let allowed = match self.model_allows {
            Some(allowed) => allowed,
            None => selected
                .recorded_inference()?
                .is_none_or(|f| f.supports_tools != Some(false)),
        };
        if !allowed {
            return Err(Error::Protocol(
                "selected provider does not support configured tool protocol",
            ));
        }
        if self.input_limit != crate::provider::ToolInputLimit::Unrestricted {
            return Err(Error::Unavailable(
                "projected tool input conflicts with the selected request",
            ));
        }
        Ok(())
    }

    pub fn check_input(self, messages: &[crate::Message], specs: &[crate::ToolSpec]) -> Result<()> {
        if !self.input_limit.accepts(messages, specs)
            || (self.requires_tool_continuation
                && crate::provider::missing_tool_continuation(messages, specs))
        {
            return Err(Error::Unavailable(
                "projected tool input conflicts with the selected request",
            ));
        }
        Ok(())
    }
}

impl ProviderSelection {
    pub fn identity(&self) -> &InvocationIdentity {
        &self.identity
    }
    fn shares_registration(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pool.state, &other.pool.state)
            && Arc::ptr_eq(&self.provider, &other.provider)
    }

    /// Compare the original native registration and full invocation identity, including model.
    /// This is an identity check; call `revalidate` to check the current grant.
    pub fn same_selection(&self, other: &Self) -> bool {
        self.shares_registration(other) && self.identity == other.identity
    }

    /// Compare the exact original account registration, allowing only model to differ.
    /// This is native identity evidence, not a current grant or provider invocation.
    pub fn same_account_registration(&self, other: &Self) -> bool {
        if !self.shares_registration(other) {
            return false;
        }
        let InvocationIdentity {
            actor,
            account_id,
            account_owner,
            payer,
            credential_custody,
            credential_version,
            inference_executor,
            model: _,
            grant_revision,
        } = &self.identity;
        let other = &other.identity;
        actor == &other.actor
            && account_id == &other.account_id
            && account_owner == &other.account_owner
            && payer == &other.payer
            && credential_custody == &other.credential_custody
            && credential_version == &other.credential_version
            && inference_executor == &other.inference_executor
            && grant_revision == &other.grant_revision
    }

    /// Validate a model-only change within the original account registration.
    /// Both leases must remain authorized in one current owner snapshot. This
    /// publishes no permissions and invokes no provider method.
    pub fn validate_model_change_from(&self, original: &Self) -> Result<()> {
        let current = original.pool.state.current().map_err(registry_error)?;
        self.validate_model_pair(original, &current.value)
    }

    /// Change this caller's run-local choice under the original live grant.
    /// No Agent default, other selection, account or provider is changed.
    pub fn try_change_model(&mut self, target: &Self) -> Result<()> {
        target.pool.state.try_with_latest(|current| {
            target.validate_model_pair(self, &current.value)?;
            self.identity.model.clone_from(&target.identity.model);
            Ok(())
        })
    }

    fn validate_model_pair(&self, original: &Self, state: &PoolState) -> Result<()> {
        if !self.same_account_registration(original) {
            return Err(Error::Denied(
                "native route requires the original account registration",
            ));
        }
        validate_selection(state, &original.identity)?;
        validate_selection(state, &self.identity)?;
        Ok(())
    }

    pub(crate) fn provider_arc(&self) -> Arc<dyn Provider> {
        self.provider.clone()
    }
    pub(crate) fn pool(&self) -> ProviderAccounts {
        self.pool.clone()
    }
    /// Choose a model within this registration; never recreate an account or
    /// substitute a replacement that happens to have the same name.
    pub(crate) fn select_model(&self, model: &str) -> Result<Self> {
        if model == self.identity.model {
            self.revalidate()?;
            return Ok(self.clone());
        }
        let selected = self
            .pool
            .select(&self.identity.actor, &self.identity.account_id, model)?;
        selected.validate_model_change_from(self)?;
        Ok(selected)
    }
    /// Register once for a task or streaming callback; repeated checks neither
    /// register handles nor mutate a shared snapshot Arc reference count.
    pub fn reader(&self) -> Result<SelectionReader> {
        Ok(SelectionReader {
            reader: self.pool.readers.reader().map_err(registry_error)?,
            identity: self.identity.clone(),
        })
    }
    /// Compatibility convenience for isolated checks. Hot invocation paths own
    /// a SelectionReader instead of registering a new handle for every check.
    pub fn revalidate(&self) -> Result<()> {
        self.reader()?.revalidate()
    }
    /// Fence a short trusted owner's commit to this exact live grant. Never
    /// wait on a contending writer or call the provider inside the commit.
    pub fn try_while_authorized<R>(&self, commit: impl FnOnce() -> Result<R>) -> Result<R> {
        self.pool.state.try_with_latest(|current| {
            validate_selection(&current.value, &self.identity)?;
            commit()
        })
    }
    /// Inspect the selected adapter's optional pin under the current account grant.
    /// Reads one registry snapshot; never calls the provider or resolves a model.
    pub fn authorized_component(&self) -> Result<Option<Arc<ProviderComponent>>> {
        self.reader()?.inspect(|entry| entry.component.clone())
    }
    /// Inspect recorded facts for this selection, explicitly and without inference.
    /// Check the original grant on both sides of the trusted adapter callback;
    /// no registry guard is held across it. Normal preparation does not call this.
    pub fn recorded_inference(&self) -> Result<Option<crate::provider::target::ModelFacts>> {
        let mut reader = self.reader()?;
        reader.revalidate()?;
        let facts = self.provider.recorded_inference(&self.identity.model);
        reader.revalidate()?;
        facts
    }

    /// Check the selected adapter and its recorded model capabilities locally.
    /// Applications can use this before choosing a media conversion or another
    /// explicit selection. Unknown model facts still permit a provider refusal.
    pub fn validate_turn_options(&self, options: &crate::TurnOptions) -> Result<()> {
        self.preflight_turn_options(options).map(|_| ())
    }

    /// Return effective tool checks, if supplied. Otherwise defer
    /// the metadata read until the Agent knows which tools are visible.
    pub(crate) fn preflight_turn_options(
        &self,
        options: &crate::TurnOptions,
    ) -> Result<TurnToolChecks> {
        let mut reader = self.reader()?;
        reader.revalidate()?;
        options.validate_input_parts()?;
        let model = &self.identity.model;
        let result = self
            .provider
            .preflight(crate::ModelIntent::new(model, options));
        reader.revalidate()?;
        let support = result?;
        if !options.output.is_text() && !support.rich_output {
            return Err(Error::Unavailable(
                "selected provider does not support requested output",
            ));
        }
        let facts = support.facts.as_ref();
        let checks = TurnToolChecks {
            model_allows: if support.tools {
                facts.map(|f| f.supports_tools != Some(false))
            } else {
                Some(false)
            },
            input_limit: support.limit,
            requires_tool_continuation: facts
                .is_some_and(|f| f.requires_tool_continuation == Some(true)),
        };
        #[cfg(feature = "prompt-image")]
        if options.image.is_some() || options.media().next().is_some() {
            if let Some(facts) = facts {
                options.check_model_input(facts)?;
            } else if let Some(facts) = self.recorded_inference()? {
                options.check_model_input(&facts)?;
            }
        }
        Ok(checks)
    }

    pub fn supports_tools(&self) -> Result<bool> {
        let mut reader = self.reader()?;
        reader.revalidate()?;
        let result = self
            .provider
            .model_supports_tools_checked(&self.identity.model, || reader.revalidate());
        reader.revalidate()?;
        result
    }

    pub(crate) fn provider(&self) -> &dyn Provider {
        self.provider.as_ref()
    }
}

/// One task-owned current-grant reader. Send, deliberately !Sync; use one per
/// concurrent invocation/callback and release its internal guard before effects.
pub struct SelectionReader {
    reader: publication::Reader<PoolState>,
    identity: InvocationIdentity,
}
fn registry_error(error: Error) -> Error {
    match error {
        Error::Storage(_) => Error::Denied("provider registry unavailable"),
        error => error,
    }
}
fn validate_selection<'a>(
    state: &'a PoolState,
    identity: &InvocationIdentity,
) -> Result<&'a Entry> {
    validate_entry(
        state.entries.get(&identity.account_id).map(Arc::as_ref),
        identity,
    )
}
fn validate_entry<'a>(
    entry: Option<&'a Entry>,
    identity: &InvocationIdentity,
) -> Result<&'a Entry> {
    let entry = entry.ok_or(Error::Denied("provider grant revoked"))?;
    if entry.revision != identity.grant_revision
        || !entry.descriptor.allows(&identity.actor)
        || !entry.descriptor.allowed_models.contains(&identity.model)
    {
        return Err(Error::Denied(
            "provider grant changed; select again explicitly",
        ));
    }
    Ok(entry)
}
impl SelectionReader {
    fn inspect<R>(&mut self, read: impl FnOnce(&Entry) -> R) -> Result<R> {
        self.reader
            .inspect(|state| validate_selection(state, &self.identity).map(read))
            .map_err(registry_error)?
    }
    pub fn revalidate(&mut self) -> Result<()> {
        self.inspect(|_| ())
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use std::{
        sync::{mpsc, Barrier, RwLock},
        time::{Duration, Instant},
    };

    struct Unused;
    impl Provider for Unused {
        fn invoke<'a>(
            &'a self,
            _: crate::ModelCall<'a>,
            _: &'a mut crate::ModelOutput<'_>,
        ) -> crate::ModelFuture<'a> {
            Box::pin(async { Err(Error::Denied("fixture provider must not run")) })
        }
    }
    fn fixture() -> (
        ProviderAccounts,
        AccountDescriptor,
        PrincipalId,
        ProviderSelection,
    ) {
        let actor = PrincipalId::new("alice").unwrap();
        let descriptor = AccountDescriptor::personal("main", actor.clone(), "local", ["m".into()]);
        let pool = ProviderAccounts::new("local").unwrap();
        pool.register(descriptor.clone(), Arc::new(Unused)).unwrap();
        let selected = pool.select(&actor, "main", "m").unwrap();
        (pool, descriptor, actor, selected)
    }

    #[test]
    fn native_route_requires_exact_registration_and_only_changes_model() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct Probe(AtomicUsize);
        impl Provider for Probe {
            fn delegated_binding(&self) -> Option<crate::DelegatedBinding> {
                self.0.fetch_add(1, Ordering::Relaxed);
                None
            }

            fn preflight(&self, _: crate::ModelIntent<'_>) -> crate::Result<crate::RequestSupport> {
                panic!("route preparation must not query provider capabilities")
            }

            fn invoke<'a>(
                &'a self,
                _: crate::ModelCall<'a>,
                _: &'a mut crate::ModelOutput<'_>,
            ) -> crate::ModelFuture<'a> {
                panic!("route preparation must not invoke the provider")
            }
        }
        let actor = PrincipalId::new("alice").unwrap();
        let descriptor =
            AccountDescriptor::personal("main", actor.clone(), "local", ["m".into(), "n".into()]);
        let provider = Arc::new(Probe(AtomicUsize::new(0)));
        let pool = ProviderAccounts::new("local").unwrap();
        pool.register(descriptor.clone(), provider.clone()).unwrap();
        let generation = pool.state.current().unwrap().generation;
        let callbacks = provider.0.load(Ordering::Relaxed);
        let original = pool.select(&actor, "main", "m").unwrap();
        let next = pool.select(&actor, "main", "n").unwrap();
        assert!(original.same_selection(&pool.select(&actor, "main", "m").unwrap()));
        assert!(!next.same_selection(&original));
        assert!(next.same_account_registration(&original));
        next.validate_model_change_from(&original).unwrap();
        original.validate_model_change_from(&next).unwrap();
        assert_eq!(pool.state.current().unwrap().generation, generation);
        assert_eq!(provider.0.load(Ordering::Relaxed), callbacks);

        // Equal metadata and even the same provider allocation cannot substitute
        // another owner. Ordinary revalidation alone accepts both genuine leases.
        let foreign = ProviderAccounts::new("local").unwrap();
        foreign.register(descriptor, provider.clone()).unwrap();
        let foreign = foreign.select(&actor, "main", "n").unwrap();
        assert_eq!(foreign.identity(), next.identity());
        foreign.revalidate().unwrap();
        assert!(!foreign.same_selection(&next));
        assert!(!foreign.same_account_registration(&next));
        assert!(foreign.validate_model_change_from(&original).is_err());

        let identity = next.identity().clone();
        let changed = [
            InvocationIdentity {
                actor: PrincipalId::new("bob").unwrap(),
                ..identity.clone()
            },
            InvocationIdentity {
                account_id: "other".into(),
                ..identity.clone()
            },
            InvocationIdentity {
                account_owner: AccountOwner::Server("server".into()),
                ..identity.clone()
            },
            InvocationIdentity {
                payer: BillingOwner::Shared("team".into()),
                ..identity.clone()
            },
            InvocationIdentity {
                credential_custody: CredentialCustody::BrowserMemory("local".into()),
                ..identity.clone()
            },
            InvocationIdentity {
                credential_version: Some(1),
                ..identity.clone()
            },
            InvocationIdentity {
                inference_executor: "other".into(),
                ..identity.clone()
            },
            InvocationIdentity {
                grant_revision: identity.grant_revision + 1,
                ..identity.clone()
            },
        ];
        for identity in changed {
            let changed = ProviderSelection {
                identity,
                ..next.clone()
            };
            assert!(!changed.same_account_registration(&original));
            assert!(changed.validate_model_change_from(&original).is_err());
        }
        let other_provider = ProviderSelection {
            provider: Arc::new(Unused),
            ..next
        };
        assert!(!other_provider.same_account_registration(&original));
        assert!(other_provider
            .validate_model_change_from(&original)
            .is_err());
    }

    #[test]
    fn native_route_requires_both_current_model_leases_without_publishing_grants() {
        let actor = PrincipalId::new("alice").unwrap();
        let descriptor =
            AccountDescriptor::personal("main", actor.clone(), "local", ["m".into(), "n".into()]);
        let provider: Arc<dyn Provider> = Arc::new(Unused);
        let pool = ProviderAccounts::new("local").unwrap();
        pool.register(descriptor.clone(), provider.clone()).unwrap();
        let original = pool.select(&actor, "main", "m").unwrap();
        let next = pool.select(&actor, "main", "n").unwrap();
        let generation = pool.state.current().unwrap().generation;
        let mut unauthorized = next.clone();
        unauthorized.identity.model = "not-authorized".into();
        assert!(unauthorized.same_account_registration(&original));
        assert!(unauthorized.validate_model_change_from(&original).is_err());
        assert!(next.validate_model_change_from(&unauthorized).is_err());
        let mut running = original.clone();
        assert!(running.try_change_model(&unauthorized).is_err());
        assert!(running.same_selection(&original));
        running.try_change_model(&next).unwrap();
        assert!(running.same_selection(&next));
        assert_eq!(pool.state.current().unwrap().generation, generation);
        assert!(pool.select(&actor, "main", "not-authorized").is_err());

        pool.revoke("main").unwrap();
        assert!(next.validate_model_change_from(&original).is_err());
        pool.register(descriptor, provider).unwrap();
        let fresh_original = pool.select(&actor, "main", "m").unwrap();
        let fresh_next = pool.select(&actor, "main", "n").unwrap();
        assert!(next.validate_model_change_from(&original).is_err());
        assert!(next.validate_model_change_from(&fresh_original).is_err());
        assert!(fresh_next.validate_model_change_from(&original).is_err());
        assert!(running.try_change_model(&original).is_err());
        assert!(running.try_change_model(&fresh_original).is_err());
        assert!(running.same_selection(&next));
        fresh_next
            .validate_model_change_from(&fresh_original)
            .unwrap();
    }

    // Preserve the original owned Entry map in the RwLock reference, including
    // its original update allocation cost; only the published catalog shares entries.
    struct LegacyState {
        entries: BTreeMap<String, Entry>,
        revision: u64,
    }
    fn legacy_state(pool: &ProviderAccounts) -> LegacyState {
        let current = pool.state.current().unwrap();
        LegacyState {
            entries: current
                .value
                .entries
                .iter()
                .map(|(key, entry)| (key.clone(), entry.as_ref().clone()))
                .collect(),
            revision: current.value.revision,
        }
    }

    #[test]
    fn task_reader_observes_completed_revocation_and_re_registration() {
        let (pool, descriptor, actor, selected) = fixture();
        let mut reader = selected.reader().unwrap();
        let (ready, entered) = mpsc::channel();
        let (check, after) = mpsc::channel();
        let (done, result) = mpsc::channel();
        let task = std::thread::spawn(move || {
            reader.revalidate().unwrap();
            ready.send(()).unwrap();
            after.recv_timeout(Duration::from_secs(5)).unwrap();
            done.send(reader.revalidate().is_err()).unwrap();
        });
        entered.recv_timeout(Duration::from_secs(5)).unwrap();
        pool.revoke("main").unwrap();
        assert!(pool.select(&actor, "main", "m").is_err());
        assert!(pool.select_exact(&actor, selected.identity()).is_err());
        check.send(()).unwrap();
        assert!(result.recv_timeout(Duration::from_secs(5)).unwrap());
        task.join().unwrap();
        pool.register(descriptor, Arc::new(Unused)).unwrap();
        assert!(selected.reader().unwrap().revalidate().is_err());
        let fresh = pool.select(&actor, "main", "m").unwrap();
        assert!(fresh.identity().grant_revision > selected.identity().grant_revision);
        assert!(pool.select_exact(&actor, selected.identity()).is_err());
        assert_eq!(
            pool.select_exact(&actor, fresh.identity())
                .unwrap()
                .identity(),
            fresh.identity()
        );
        fresh.reader().unwrap().revalidate().unwrap();
    }

    #[test]
    fn failed_registration_and_revision_overflow_preserve_visible_grant() {
        let (pool, mut descriptor, _, selected) = fixture();
        let generation = pool.state.current().unwrap().generation;
        descriptor.inference_executor = "other".into();
        assert!(pool.register(descriptor.clone(), Arc::new(Unused)).is_err());
        assert_eq!(pool.state.current().unwrap().generation, generation);
        selected.reader().unwrap().revalidate().unwrap();
        pool.state
            .update(|old| {
                let mut next = old.clone();
                next.revision = u64::MAX;
                Ok((next, ()))
            })
            .unwrap();
        descriptor.inference_executor = "local".into();
        let generation = pool.state.current().unwrap().generation;
        assert!(matches!(
            pool.register(descriptor, Arc::new(Unused)),
            Err(Error::Limit(_))
        ));
        assert_eq!(pool.state.current().unwrap().generation, generation);
        selected.reader().unwrap().revalidate().unwrap();
    }

    #[test]
    fn writer_panic_denies_existing_readers_and_shared_types_remain_sync() {
        fn shared<T: Send + Sync>() {}
        fn movable<T: Send>() {}
        shared::<ProviderAccounts>();
        shared::<ProviderSelection>();
        movable::<SelectionReader>();
        let (pool, _, actor, selected) = fixture();
        let mut reader = selected.reader().unwrap();
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = pool
                .state
                .update::<()>(|_| panic!("fixture registry failure"));
        }));
        assert!(panic.is_err());
        assert!(matches!(reader.revalidate(), Err(Error::Denied(_))));
        assert!(matches!(selected.revalidate(), Err(Error::Denied(_))));
        assert!(matches!(
            pool.select(&actor, "main", "m"),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            pool.visible_accounts(&actor),
            Err(Error::Denied(_))
        ));
    }

    /// Actual bounded account lookups: same revision/actor/model checks, no
    /// providers. Run explicitly in release profile; report cold setup honestly.
    #[test]
    #[ignore = "explicit account contention measurement"]
    fn account_publication_contention_workloads() {
        const READS: usize = 20_000;
        const SAMPLE_STRIDE: usize = 32;
        fn percentiles(mut samples: Vec<u128>) -> [u128; 3] {
            if samples.is_empty() {
                return [0; 3];
            }
            samples.sort_unstable();
            [50, 95, 99].map(|p| samples[(samples.len() - 1) * p / 100])
        }
        for catalog_size in [32, 128] {
            for threads in [1, 2, 4, 8] {
                for per_thousand in [0, 1, 10, 100] {
                    let writes = threads * READS * per_thousand / 1000;
                    let mut timings = Vec::new();
                    for published in [false, true] {
                        let (pool, descriptor, _, selected) = fixture();
                        for index in 1..catalog_size {
                            let mut extra = descriptor.clone();
                            extra.id = if index == 1 {
                                "unrelated".into()
                            } else {
                                format!("account{index}")
                            };
                            pool.register(extra, Arc::new(Unused)).unwrap();
                        }
                        let baseline = Arc::new(RwLock::new(legacy_state(&pool)));
                        let barrier =
                            Arc::new(Barrier::new(threads + 1 + usize::from(writes != 0)));
                        let (observed, samples) = mpsc::channel();
                        let mut tasks = Vec::new();
                        for _ in 0..threads {
                            let selected = selected.clone();
                            let baseline = baseline.clone();
                            let barrier = barrier.clone();
                            let observed = observed.clone();
                            tasks.push(std::thread::spawn(move || {
                                let mut reader = selected.reader().unwrap();
                                let mut latencies = Vec::new();
                                barrier.wait();
                                for index in 0..READS {
                                    let started = (index % SAMPLE_STRIDE == 0).then(Instant::now);
                                    if published {
                                        std::hint::black_box(reader.revalidate()).unwrap();
                                    } else {
                                        std::hint::black_box(validate_entry(
                                            baseline
                                                .read()
                                                .unwrap()
                                                .entries
                                                .get(&selected.identity.account_id),
                                            &selected.identity,
                                        ))
                                        .unwrap();
                                    }
                                    if let Some(started) = started {
                                        latencies.push(started.elapsed().as_nanos());
                                    }
                                }
                                observed.send((false, latencies)).unwrap();
                            }));
                        }
                        if writes != 0 {
                            let barrier = barrier.clone();
                            let baseline = baseline.clone();
                            let observed = observed.clone();
                            let mut unrelated = descriptor;
                            unrelated.id = "unrelated".into();
                            tasks.push(std::thread::spawn(move || {
                                let mut latencies = Vec::new();
                                barrier.wait();
                                for _ in 0..writes {
                                    let started = Instant::now();
                                    if published {
                                        pool.register(unrelated.clone(), Arc::new(Unused)).unwrap();
                                    } else {
                                        let descriptor = unrelated.clone();
                                        descriptor.validate().unwrap();
                                        let provider: Arc<dyn Provider> = Arc::new(Unused);
                                        assert!(
                                            descriptor.inference_executor == "local"
                                                && provider.delegated_binding().is_none()
                                        );
                                        let mut state = baseline.write().unwrap();
                                        assert!(
                                            state.entries.len() < 128
                                                || state.entries.contains_key(&descriptor.id)
                                        );
                                        state.revision = state.revision.checked_add(1).unwrap();
                                        let revision = state.revision;
                                        state.entries.insert(
                                            descriptor.id.clone(),
                                            Entry {
                                                descriptor,
                                                provider,
                                                component: None,
                                                revision,
                                            },
                                        );
                                    }
                                    latencies.push(started.elapsed().as_nanos());
                                    std::thread::yield_now();
                                }
                                observed.send((true, latencies)).unwrap();
                            }));
                        }
                        let started = Instant::now();
                        barrier.wait();
                        for task in tasks {
                            task.join().unwrap();
                        }
                        let ns_per_read = started.elapsed().as_nanos() / (threads * READS) as u128;
                        drop(observed);
                        let mut read_samples = Vec::new();
                        let mut write_samples = Vec::new();
                        for (write, values) in samples {
                            if write {
                                write_samples.extend(values);
                            } else {
                                read_samples.extend(values);
                            }
                        }
                        timings.push((
                            ns_per_read,
                            percentiles(read_samples),
                            percentiles(write_samples),
                        ));
                    }
                    eprintln!(
                        "{}",
                        serde_json::json!({"catalog_size":catalog_size,"threads":threads,
                        "reads_each":READS,"writes":writes,"updates_per_thousand_reads":per_thousand,
                        "sample_stride":SAMPLE_STRIDE,"rwlock":timings[0],"publication":timings[1],
                        "units":"ns_per_read_including_writes, read_p50_p95_p99_ns, write_p50_p95_p99_ns"})
                    );
                }
            }
        }
        let (_, _, _, selected) = fixture();
        let started = Instant::now();
        for _ in 0..READS {
            std::hint::black_box(selected.revalidate()).unwrap();
        }
        eprintln!(
            "accounts cold_reader_setup_ns={}",
            started.elapsed().as_nanos() / READS as u128
        );
        let (pool, descriptor, _, _) = fixture();
        let baseline = RwLock::new(legacy_state(&pool));
        let started = Instant::now();
        for _ in 0..10_000 {
            let descriptor = descriptor.clone();
            descriptor.validate().unwrap();
            let provider: Arc<dyn Provider> = Arc::new(Unused);
            let mut state = baseline.write().unwrap();
            state.revision += 1;
            let revision = state.revision;
            state.entries.insert(
                descriptor.id.clone(),
                Entry {
                    descriptor,
                    provider,
                    component: None,
                    revision,
                },
            );
        }
        let old_ns = started.elapsed().as_nanos() / 10_000;
        let started = Instant::now();
        for _ in 0..10_000 {
            pool.register(descriptor.clone(), Arc::new(Unused)).unwrap();
        }
        eprintln!(
            "accounts isolated_register_rwlock_ns={old_ns} isolated_register_publication_ns={}",
            started.elapsed().as_nanos() / 10_000
        );
    }
}

#[cfg(test)]
mod delegated_tests {
    use super::*;
    struct Remote;
    impl Provider for Remote {
        fn delegated_binding(&self) -> Option<crate::DelegatedBinding> {
            Some(crate::DelegatedBinding {
                account_id: "personal".into(),
                executor_id: "laptop".into(),
            })
        }

        fn invoke<'a>(
            &'a self,
            _: crate::ModelCall<'a>,
            _: &'a mut crate::ModelOutput<'_>,
        ) -> crate::ModelFuture<'a> {
            Box::pin(async { Err(Error::Denied("fixture is metadata-only")) })
        }
    }
    #[test]
    fn normal_register_cannot_smuggle_remote_provider() {
        let p = ProviderAccounts::new("server").unwrap();
        let u = PrincipalId::new("alice").unwrap();
        assert!(p
            .register(
                AccountDescriptor::personal("personal", u, "laptop", ["m".into()]),
                Arc::new(Remote)
            )
            .is_err());
    }
    #[test]
    fn delegated_registration_preserves_personal_payer() {
        let p = ProviderAccounts::new("server").unwrap();
        let u = PrincipalId::new("alice").unwrap();
        p.register_delegated(
            AccountDescriptor::personal("personal", u.clone(), "laptop", ["m".into()]),
            Arc::new(Remote),
        )
        .unwrap();
        let a = p.select(&u, "personal", "m").unwrap();
        assert_eq!(a.identity().payer, BillingOwner::User(u));
    }
    #[test]
    fn delegated_registration_denies_other_user() {
        let p = ProviderAccounts::new("server").unwrap();
        let u = PrincipalId::new("alice").unwrap();
        p.register_delegated(
            AccountDescriptor::personal("personal", u, "laptop", ["m".into()]),
            Arc::new(Remote),
        )
        .unwrap();
        assert!(p
            .select(&PrincipalId::new("bob").unwrap(), "personal", "m")
            .is_err());
    }
    #[test]
    fn delegated_registration_cannot_replace_account() {
        let p = ProviderAccounts::new("server").unwrap();
        let u = PrincipalId::new("alice").unwrap();
        let d = AccountDescriptor::personal("personal", u, "laptop", ["m".into()]);
        p.register_delegated(d.clone(), Arc::new(Remote)).unwrap();
        assert!(p.register_delegated(d, Arc::new(Remote)).is_err());
    }
}
