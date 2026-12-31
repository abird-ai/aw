//! Trusted native port to the issuer's existing budget. No balance is copied to the child.
use super::{ChildSource, InputBinding, Offer};
use crate::{
    db, ActorInputAdmission, ActorInputFact, InputAdmissionState as State, SessionHandle,
    SessionStore,
};
use aw_agent_core::{
    Error, JournalEntry, ModelInvocationAdmission, PrincipalId, ProviderSelection, Result,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Arc;

mod onward;
use onward::Lineage;
pub use onward::{OnwardGrant, OnwardOffer, OnwardTerms};

/// Stable budget name, independent of the current offer revision or executor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BudgetName<'a> {
    pub authority_store_id: &'a str,
    pub domain_id: &'a str,
    pub budget_id: &'a str,
}

/// Use `(destination_store, run, ordinal)` as the issuer's durable key.
/// All other fields are immutable evidence, never alternative replay keys.
pub struct Attempt<'a> {
    pub destination_store: &'a str,
    pub run: &'a str,
    pub ordinal: u32,
    pub invocation_id: &'a str,
    pub offer_sha256: &'a [u8; 32],
}

/// No prompt, tool declarations or child access locators go to the budget owner.
#[derive(Clone, Copy, Debug)]
pub enum ChargeEvidence<'a> {
    NotDispatched,
    Response {
        usage: &'a aw_agent_core::Usage,
        verified: bool,
    },
}

pub(crate) struct ReservedStart<'a> {
    pub(crate) run: &'a str,
    pub(crate) input: &'a ActorInputAdmission,
    pub(crate) binding: &'a InputBinding,
    pub(crate) model: &'a ModelInvocationAdmission,
}

/// The configured issuer, not the participant or a second Store billing ledger.
/// Methods run outside Store locks. Never perform inference from either method.
pub trait BudgetIssuer: Send + Sync {
    fn name(&self) -> BudgetName<'_>;
    /// Atomically check the exact current terms, expiry, payer authority and cost
    /// bound, and reserve from the shared remainder. Only a *fresh*, durable
    /// reservation returns success. A duplicate/uncertain call must refuse.
    fn reserve(&self, offer: &Offer<'_>, attempt: &Attempt<'_>) -> Result<()>;
    /// Verify a distinct live issuer grant for this exact terminal route/parent.
    /// Check that the parent permits onward use and the grant narrows it:
    /// same budget unit/period, no broader cap, expiry, actor or execution rights.
    /// An opaque terms hash or a federation flag alone cannot prove containment.
    /// This read is repeated after reservation: check authority, not unused balance.
    fn authorize_onward(&self, _terms: &OnwardTerms<'_>) -> Result<()> {
        Err(Error::Denied("issuer does not authorize onward funding"))
    }
    /// Atomically revalidate both sets of terms and reserve against the same
    /// shared remainder AND the grant's sublimit. Never fall back to `reserve`.
    fn reserve_onward(&self, _terms: &OnwardTerms<'_>, _attempt: &Attempt<'_>) -> Result<()> {
        Err(Error::Denied("issuer does not reserve onward funding"))
    }
    /// Idempotently close the original reservation, even after expiry or
    /// revocation. Missing evidence for the issuer's unit stays outstanding.
    fn settle(&self, attempt: &Attempt<'_>, receipt: ChargeEvidence<'_>) -> Result<()>;
}

/// Explicit direct-host route to both Stores, a live provider grant and its
/// named issuer. Queue admission does not reserve or authorize a provider call.
pub struct Funding {
    source: Endpoint,
    destination: Endpoint,
    remote_ref: String,
    parent_branch: String,
    budget_id: String,
    terms_revision: u64,
    terms_sha256: [u8; 32],
    owner: PrincipalId,
    input: ActorInputAdmission,
    selection: ProviderSelection,
    issuer: Arc<dyn BudgetIssuer>,
    lineage: Option<Lineage>,
}

struct Endpoint {
    store: SessionStore,
    lease: String,
    authority: String,
    domain: String,
    workspace: String,
    node: String,
}
impl Endpoint {
    fn new(store: &SessionStore, lease: &str, p: super::Placement<'_>) -> Self {
        Self {
            store: store.clone(),
            lease: lease.into(),
            authority: p.authority_store_id.into(),
            domain: p.domain_id.into(),
            workspace: p.workspace_id.into(),
            node: p.node_id.into(),
        }
    }
    fn placement(&self) -> super::Placement<'_> {
        super::Placement {
            authority_store_id: &self.authority,
            domain_id: &self.domain,
            workspace_id: &self.workspace,
            node_id: &self.node,
        }
    }
}
impl Offer<'_> {
    /// Bind trusted native handles, not wire-supplied issuer credentials. The
    /// Input transitions still compare the original writer's persisted proposal.
    pub fn funding(
        &self,
        source: ChildSource<'_>,
        destination: (&SessionStore, &str),
        owner: &PrincipalId,
        input: ActorInputAdmission,
        selection: ProviderSelection,
        issuer: Arc<dyn BudgetIssuer>,
    ) -> Result<Arc<Funding>> {
        if selection.identity() != self.identity {
            return Err(Error::Denied("provider differs from sponsored offer"));
        }
        let funding = Arc::new(Funding {
            source: Endpoint::new(source.store, source.export_lease, self.source),
            destination: Endpoint::new(destination.0, destination.1, self.destination),
            remote_ref: source.remote_ref_id.into(),
            parent_branch: source.parent_branch_id.into(),
            budget_id: self.budget_id.into(),
            terms_revision: self.terms_revision,
            terms_sha256: self.terms_sha256,
            owner: owner.clone(),
            input,
            selection,
            issuer,
            lineage: None,
        });
        funding.check()?;
        Ok(funding)
    }
}
impl Funding {
    fn check(&self) -> Result<()> {
        let origin = self
            .lineage
            .as_ref()
            .map_or(&self.source, |l| &l.parent.source);
        let original = BudgetName {
            authority_store_id: &origin.authority,
            domain_id: &origin.domain,
            budget_id: &self.budget_id,
        };
        if self.issuer.name() != original {
            return Err(Error::Denied("issuer differs from sponsored offer"));
        }
        self.selection.revalidate()
    }
    fn offer(&self) -> Offer<'_> {
        Offer {
            source: self.source.placement(),
            destination: self.destination.placement(),
            budget_id: &self.budget_id,
            terms_revision: self.terms_revision,
            terms_sha256: self.terms_sha256,
            identity: self.selection.identity(),
        }
    }
    fn proposal<'a>(&'a self, offer: &'a Offer<'a>) -> Result<super::SourceProposal<'a>> {
        if let Some(lineage) = &self.lineage {
            lineage.proposal(self, offer)
        } else {
            offer.source_proposal(self.child_source(), self.recipient(), &self.input, false)
        }
    }
    fn child_source(&self) -> ChildSource<'_> {
        ChildSource {
            store: &self.source.store,
            export_lease: &self.source.lease,
            remote_ref_id: &self.remote_ref,
            parent_branch_id: &self.parent_branch,
        }
    }
    fn recipient(&self) -> (&SessionStore, &str) {
        (&self.destination.store, &self.destination.lease)
    }

    /// Record this proposal on the exact destination Input. Does not accept it or reserve.
    pub fn prepare_input(&self) -> Result<ActorInputFact> {
        self.check()?;
        let offer = self.offer();
        let proposal = self.proposal(&offer)?;
        self.destination.store.actor_input_prepare_in(
            &self.owner,
            self.input.clone(),
            None,
            Some(&proposal),
        )
    }

    pub(crate) fn require_target(&self, handle: &SessionHandle) -> Result<()> {
        handle.require_sponsor_target(&self.destination.store, &self.owner, &self.input)
    }

    /// Only Prepared → Accepted or Accepted → Dispatching on this original Input.
    pub fn advance(&self, from: State) -> Result<ActorInputFact> {
        let next = match from {
            State::Prepared => State::Accepted,
            State::Accepted => State::Dispatching,
            _ => {
                return Err(Error::Denied(
                    "sponsored Input is not available for dispatch",
                ))
            }
        };
        self.check()?;
        let offer = self.offer();
        let proposal = self.proposal(&offer)?;
        self.destination.store.actor_input_transition_in(
            &self.owner,
            &self.input,
            from,
            next,
            None,
            Some(&proposal),
        )
    }

    /// At the normal InvocationStarted boundary, after ModelInvocationAdmitted.
    /// On success the original SQLite start is committed. Any error after an
    /// issuer call leaves the hold for inspection; never replay or switch payer.
    pub(crate) fn start(
        &self,
        journal: &SessionHandle,
        turn: u64,
        start: aw_agent_core::InvocationStart,
    ) -> Result<()> {
        self.check()?;
        self.require_target(journal)?;
        let ordinal = start.ordinal();
        if turn != self.input.turn_id || start.identity() != self.selection.identity() {
            return Err(Error::Denied("sponsored start differs from selected Input"));
        }
        let offer = self.offer();
        let proposal = self.proposal(&offer)?;
        let (run, model, binding) = {
            let mut c = self.destination.store.connection()?;
            let tx = db(c.transaction())?;
            let binding = proposal.bind_in(&tx, &self.input)?;
            let (run, model) =
                crate::journal::sponsored_attempt_in(&tx, &self.input, &binding, ordinal)?;
            if &model.identity != start.identity()
                || model.tool_declarations != start.tool_declarations()
            {
                return Err(Error::Denied("sponsored start changed model declarations"));
            }
            db(tx.commit())?;
            (run, model, binding)
        };
        let destination_store = self.destination.store.store_id()?;
        let attempt = Attempt {
            destination_store: &destination_store,
            run: &run,
            ordinal,
            invocation_id: &model.invocation_id,
            offer_sha256: &binding.offer_sha256,
        };
        if let Some(lineage) = &self.lineage {
            self.issuer
                .reserve_onward(&lineage.terms(&offer), &attempt)?;
        } else {
            self.issuer.reserve(&offer, &attempt)?;
        }
        self.check()?;
        let live = self.proposal(&offer)?;
        journal.start_reserved(
            start,
            &ReservedStart {
                run: &run,
                input: &self.input,
                binding: &binding,
                model: &model,
            },
            &live,
        )
    }
}

/// Deliver the original journaled result to its issuer. May be used after a
/// restart: no live lease, provider selection or caller-supplied usage needed.
/// Unknown/in-flight results cannot release capacity. Never starts a provider.
pub fn settle(
    issuer: &dyn BudgetIssuer,
    destination: &SessionStore,
    owner: &PrincipalId,
    session: &str,
    request: &str,
    ordinal: u32,
) -> Result<()> {
    let fact = destination.actor_input_fact(owner, session, request)?;
    let input = &fact.admission;
    let binding = fact
        .sponsorship
        .as_deref()
        .ok_or(Error::Denied("Input has no sponsor"))?;
    let original = BudgetName {
        authority_store_id: &binding.issuer_store,
        domain_id: &binding.issuer_domain,
        budget_id: &binding.budget_id,
    };
    if issuer.name() != original {
        return Err(Error::Denied("settlement requires original budget issuer"));
    }
    let store_id = destination.store_id()?;
    let (run, model, record) = {
        let mut c = destination.connection()?;
        let tx = db(c.transaction())?;
        let dispatched = sponsored_dispatch_in(&tx, session, &input.branch_id, input.turn_id)?;
        if !dispatched
            .is_some_and(|f| &f.admission == input && f.sponsorship.as_deref() == Some(binding))
        {
            return Err(Error::Denied("sponsored Input has no original dispatch"));
        }
        let run = original_run_in(&tx, input)?;
        let model = model_in(&tx, &run, ordinal)?;
        let payload: Option<String> = db(tx.query_row("SELECT e.payload FROM run_events e JOIN invocation_receipts r ON r.run_id=e.run_id
            WHERE e.run_id=?1 AND e.kind='invocation_finished' AND r.ordinal=?2 AND r.state='received'
              AND json_extract(e.payload,'$.record.ordinal')=r.ordinal", params![run,ordinal], |r| r.get(0)).optional())?;
        let Some(JournalEntry::InvocationFinished { record }) =
            payload.as_deref().map(crate::decode).transpose()?
        else {
            return Err(Error::Conflict(
                "sponsored attempt has no definitive receipt; retain reservation",
            ));
        };
        if record.identity != model.identity
            || input
                .participant
                .as_ref()
                .is_none_or(|p| p.identity != model.identity)
        {
            return Err(Error::Denied(
                "sponsored receipt identity differs from admission",
            ));
        }
        db(tx.commit())?;
        (run, model, record)
    };
    issuer.settle(
        &Attempt {
            destination_store: &store_id,
            run: &run,
            ordinal,
            invocation_id: &model.invocation_id,
            offer_sha256: &binding.offer_sha256,
        },
        match (&*record.outcome, &record.meta) {
            ("not_dispatched", None) => ChargeEvidence::NotDispatched,
            ("response_received", Some(meta)) => ChargeEvidence::Response {
                usage: &meta.usage,
                verified: record.usage_verified,
            },
            _ => {
                return Err(Error::Conflict(
                    "sponsored receipt uncertain; retain reservation",
                ))
            }
        },
    )
}

pub(crate) fn original_run_in(c: &Connection, input: &ActorInputAdmission) -> Result<String> {
    db(c.query_row(
        "SELECT id FROM runs WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3
         AND produced_from_writer_epoch=?4 AND produced_from_head=?5 AND produced_from_revision=?6",
        params![
            input.session_id,
            input.branch_id,
            input.turn_id,
            input.writer_epoch,
            input.branch_head,
            input.branch_revision
        ],
        |r| r.get(0),
    )
    .optional())?
    .ok_or(Error::Denied("original sponsored Run not found"))
}

pub(crate) fn model_in(
    c: &Connection,
    run: &str,
    ordinal: u32,
) -> Result<ModelInvocationAdmission> {
    let payload: Option<String> = db(c
        .query_row(
            "SELECT payload FROM run_events WHERE run_id=?1 AND kind='model_invocation_admitted'
        AND json_extract(payload,'$.admission.ordinal')=?2",
            params![run, ordinal],
            |r| r.get(0),
        )
        .optional())?;
    match payload.as_deref().map(crate::decode).transpose()? {
        Some(JournalEntry::ModelInvocationAdmitted { admission }) => Ok(admission),
        _ => Err(Error::Denied("original model admission not found")),
    }
}

pub(crate) fn sponsored_dispatch_in(
    c: &Connection,
    session: &str,
    branch: &str,
    turn: u64,
) -> Result<Option<ActorInputFact>> {
    // Read the immutable dispatch, not the presence of a current peer origin.
    // A lost placement must never downgrade a sponsored first Turn to ordinary.
    if turn != 1 {
        return Ok(None);
    }
    let mut q = db(c.prepare("SELECT data_json FROM audit WHERE session_id=?1 AND action='actor.input'
        AND (json_type(data_json,'$.issuer_funding_v1') IS NOT NULL OR json_type(data_json,'$.sponsorship') IS NOT NULL)
        AND json_extract(data_json,'$.state')='dispatching'
        AND json_extract(data_json,'$.admission.branch_id')=?2 AND json_extract(data_json,'$.admission.turn_id')=?3 LIMIT 2"))?;
    let mut rows = db(q.query(params![session, branch, turn]))?;
    let fact = db(rows.next())?
        .map(|row| crate::decode::<ActorInputFact>(&db(row.get::<_, String>(0))?))
        .transpose()?;
    if db(rows.next())?.is_some() {
        return Err(Error::Conflict("ambiguous sponsored dispatch"));
    }
    Ok(fact)
}
