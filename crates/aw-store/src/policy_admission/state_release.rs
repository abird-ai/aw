//! One State-owner release to a selected policy guardian. Not State discovery,
//! a provider grant, or a port for the parent Agent. Only the trusted producer
//! keeps the publisher; `None` or *any* successor publication revokes the proof.

use super::{
    admission_id, authorized_steps, validate_request, GuardianSelection, PolicyAdmissionRequest,
};
use crate::{db, Error, Result, SessionStore};
use aw_agent_core::{
    publication::{Publisher, Version},
    AuxiliaryHookStages, AuxiliaryInput, AuxiliaryKind, Extension, ProviderSelection,
    StateContract, StateScope,
};
use aw_control::{ComponentRef, ComponentRole, HarnessSummary};
use std::{
    fmt,
    sync::{Arc, Weak},
};

/// Trusted owner’s intended audience and original public Side input.
#[derive(Clone, Copy)]
pub struct GuardianStateAudience<'a> {
    pub request: &'a PolicyAdmissionRequest,
    pub selection: GuardianSelection<'a>,
    pub input: &'a AuxiliaryInput,
    pub state: &'a ComponentRef,
    pub contract: &'a StateContract,
    pub hook: &'a ComponentRef,
    pub recipient_hook: &'a Arc<dyn Extension>,
    pub provider: &'a ProviderSelection,
}

/// Immutable, intentionally neither constructible from wire data nor readable
/// via Debug. The owner attests these exact bytes are public to this audience;
/// no implicit truncation, normalization, secret filtering or onward release.
pub struct GuardianStateRelease {
    id: [u8; 16],
    process: String,
    store_generation: u64,
    claim_id: String,
    request: PolicyAdmissionRequest,
    candidate: HarnessSummary,
    base_steps_sha256: String,
    input_sha256: String,
    message_id: u64,
    timeout: std::time::Duration,
    state: ComponentRef,
    contract: StateContract,
    hook: ComponentRef,
    recipient_hook: Weak<dyn Extension>,
    provider: ProviderSelection,
    text: Box<str>,
}

/// Pins exactly one immutable version, not the life of its publisher. No
/// constructor from a snapshot, writer accessor, or public text getter.
#[derive(Clone)]
pub struct GuardianStateProof {
    publisher: Weak<Publisher<Option<GuardianStateRelease>>>,
    version: Arc<Version<Option<GuardianStateRelease>>>,
    bound: bool,
}

impl fmt::Debug for GuardianStateRelease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GuardianStateRelease")
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for GuardianStateProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GuardianStateProof").finish_non_exhaustive()
    }
}

impl GuardianStateRelease {
    pub const MAX_TEXT_BYTES: usize = 4096;

    /// Owner-only, before fresh admission. `base` must be this allocation's
    /// current version. A racing successor can supersede the release before we
    /// capture it: return conflict rather than a proof of the racing version.
    /// Live admission refuses on writer contention rather than nesting a blocking lock.
    pub fn publish(
        publisher: &Arc<Publisher<Option<Self>>>,
        base: &Version<Option<Self>>,
        store: &SessionStore,
        audience: GuardianStateAudience<'_>,
        text: &str,
    ) -> Result<GuardianStateProof> {
        let GuardianStateAudience {
            request,
            selection,
            input,
            state,
            contract,
            hook,
            recipient_hook,
            provider,
        } = audience;
        if text.len() > Self::MAX_TEXT_BYTES {
            return Err(Error::Limit("guardian State projection exceeds byte limit"));
        }
        input.validate()?;
        let message = super::public_guardian_message(input)?;
        if input.kind != AuxiliaryKind::Side {
            return Err(Error::Denied("guardian State requires a Side input"));
        }
        let input_sha256 = input.digest()?;
        validate_request(request)?;
        contract.validate()?;
        if !matches!(&contract.scope, StateScope::SharedService(_))
            || state.role != ComponentRole::State
            || state.validate().is_err()
            || hook.role != ComponentRole::Hook
            || hook.validate().is_err()
            || selection.stages != AuxiliaryHookStages::PromptAndSteps
            || selection.state.is_some()
            || request.guardian_identity.as_ref() != Some(provider.identity())
            || !request.guardian_required
            || request.guardian_site.as_deref()
                != request
                    .guardian_identity
                    .as_ref()
                    .map(|i| i.inference_executor.as_str())
        {
            return Err(Error::Denied("invalid guardian State release audience"));
        }
        provider.revalidate()?;
        // Capture the existing Manage/access generation, not a new State ACL.
        // A revoke/regrant before the *first* claim must also invalidate this grant.
        let (process, claim_id, base_steps_sha256) = {
            let mut connection = store.connection()?;
            let tx = db(connection.transaction())?;
            let process = store.coordinated_process()?;
            let owner = crate::session_in(&tx, &request.session_id)?.owner;
            super::require_active_turn(&tx, &owner, request)?;
            if super::current_fact_for_call(
                &tx,
                &request.session_id,
                &request.branch_id,
                request.turn_id,
                &request.call_id,
            )?
            .is_some()
            {
                return Err(Error::Conflict(
                    "guardian claim already exists; do not issue another State release",
                ));
            }
            let steps = authorized_steps(&tx, request, Some(selection))?
                .ok_or(Error::Denied("missing guardian State Hook selection"))?;
            db(tx.commit())?;
            (process, admission_id(&owner, request), steps)
        };
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| Error::Storage("OS randomness unavailable"))?;
        let grant = Self {
            id,
            process: process.process_id,
            store_generation: process.store_generation,
            claim_id,
            request: request.clone(),
            candidate: selection.candidate.clone(),
            base_steps_sha256,
            input_sha256,
            message_id: message.id,
            timeout: input.timeout,
            state: state.clone(),
            contract: contract.clone(),
            hook: hook.clone(),
            recipient_hook: Arc::downgrade(recipient_hook),
            provider: provider.clone(),
            text: text.into(),
        };
        let (generation, ()) = publisher.update_from(base, |_| Ok((Some(grant), ())))?;
        let version = publisher.current()?;
        if version.generation != generation {
            return Err(Error::Conflict("guardian State release superseded"));
        }
        Ok(GuardianStateProof {
            publisher: Arc::downgrade(publisher),
            version,
            bound: false,
        })
    }
}

impl GuardianStateProof {
    fn grant(&self) -> &GuardianStateRelease {
        // Only publish constructs a proof, of its own successful Some CAS.
        self.version
            .value
            .as_ref()
            .expect("captured guardian State release")
    }

    /// Native preparation checks one ordered Hook with this direct dependency.
    /// Supply its *resolved* shared owner and checked contract, not wire labels.
    /// This matches the installation; it is not the journal's live version check.
    pub fn check_binding(
        &self,
        owner: &Arc<Publisher<Option<GuardianStateRelease>>>,
        state: &ComponentRef,
        contract: &StateContract,
        hook: &ComponentRef,
    ) -> Result<Self> {
        let grant = self.grant();
        if !std::ptr::eq(self.publisher.as_ptr(), Arc::as_ptr(owner))
            || &grant.state != state
            || &grant.contract != contract
            || &grant.hook != hook
        {
            return Err(Error::Denied("guardian State binding differs from release"));
        }
        Ok(Self {
            bound: true,
            ..self.clone()
        })
    }

    pub(super) fn bound(&self) -> bool {
        self.bound
    }

    pub(super) fn check_public_input(&self, input: &AuxiliaryInput) -> Result<()> {
        let grant = self.grant();
        if super::public_guardian_message(input)?.id != grant.message_id
            || input.timeout != grant.timeout
            || input.digest()? != grant.input_sha256
        {
            return Err(Error::Denied(
                "guardian State requires the exact released operation input",
            ));
        }
        Ok(())
    }

    pub fn require_recipients(
        &self,
        hooks: &[Arc<dyn Extension>],
        provider: &ProviderSelection,
    ) -> Result<()> {
        let grant = self.grant();
        if !matches!(hooks, [hook] if std::ptr::addr_eq(grant.recipient_hook.as_ptr(), Arc::as_ptr(hook)))
            || !grant.provider.same_account_registration(provider)
            || grant.provider.identity() != provider.identity()
        {
            return Err(Error::Denied(
                "guardian State release is for different native recipients",
            ));
        }
        provider.revalidate()
    }

    /// Hash only this nonce into the domain-separated guardian commitment. It
    /// identifies a release, not its plaintext, and alone grants no read.
    pub(super) fn release_id(&self) -> &[u8; 16] {
        &self.grant().id
    }

    /// Original journal supplies its actual request/selection, freshly authorized
    /// steps commitment (before adding the nonce), and original input digest.
    /// Point-in-time check; not a lock spanning a callback, provider or SQL commit.
    pub(super) fn check(
        &self,
        store: &SessionStore,
        claim_id: &str,
        request: &PolicyAdmissionRequest,
        selection: GuardianSelection<'_>,
        base_steps_sha256: &str,
        input_sha256: Option<&str>,
    ) -> Result<()> {
        let grant = self.grant();
        let process = store.coordinated_process()?;
        if grant.process != process.process_id
            || grant.store_generation != process.store_generation
            || grant.claim_id != claim_id
            || &grant.request != request
            || &grant.candidate != selection.candidate
            || selection.stages != AuxiliaryHookStages::PromptAndSteps
            || grant.base_steps_sha256 != base_steps_sha256
            || input_sha256.is_some_and(|digest| grant.input_sha256 != digest)
        {
            return Err(Error::Denied(
                "guardian State release differs from admission",
            ));
        }
        self.with_current(|| Ok(()))
    }

    pub(super) fn with_current<R>(&self, commit: impl FnOnce() -> Result<R>) -> Result<R> {
        self.publisher
            .upgrade()
            .ok_or(Error::Denied("guardian State owner unavailable"))?
            .try_with_current(&self.version, || {
                self.grant().provider.try_while_authorized(commit)
            })
    }

    // The journal rechecks this grant, the input and recipient before delivery.
    pub(super) fn text(&self) -> &str {
        &self.grant().text
    }
}
