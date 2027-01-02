//! Direct-host sponsorship for a peer child's first participant Input. A
//! federation decision is not spending authority. Only the configured
//! [`BudgetIssuer`] can reserve funds. Payment grants neither Session access nor re-delegation.
//!
//! Each Domain admin configures its own federation with
//! [`Offer::federation_scope`], the corresponding [`Side::action`], and
//! `outbound` (source) or `inbound` (destination), then issues a lease.
//! The trusted host checks the two decisions against the proposed terms:
//!
//! ```
//! use aw_store_sqlite::{sponsored_fork::Offer, SessionStore};
//!
//! fn check_route(
//!     offer: &Offer<'_>,
//!     source: &SessionStore, export_lease: &str,
//!     partner: &SessionStore, acceptance_lease: &str,
//! ) -> aw_agent_core::Result<()> {
//!     offer.preflight((source, export_lease), (partner, acceptance_lease))
//! }
//! ```
//! A successful read is not a reusable authorization. Paid admission must still
//! check the live child, provider selection, spending terms and issuer reservation.
//! [`Offer::prepare_input`] records the proposal on a resolved peer child.
//! Ordinary Input acceptance refuses it; rejection and inspection remain available.
//!
//! To execute, build [`Offer::funding`] with the exact selection and issuer.
//! Attach it to the original journal with [`crate::SessionHandle::with_sponsored_funding`].
//! The owning Actor uses [`Funding::advance`] for its queue acceptance and
//! verified claim, not as a substitute for sending or claiming a message.
//! Each model start needs a fresh reservation against its journaled admission.
//! After the original result is recorded, call [`settle`] for that ordinal.
//! Settlement is separate so an issuer outage cannot discard a paid reply.
//!
//! For one terminal B → C hop, start with the original A → B [`Funding`]:
//!
//! ```
//! use std::sync::Arc;
//! use aw_store_sqlite::sponsored_fork::{Funding, OnwardGrant, Placement};
//!
//! fn terminal_scope(parent: &Arc<Funding>, target: Placement<'_>, grant: OnwardGrant<'_>)
//!     -> aw_agent_core::Result<serde_json::Value>
//! {
//!     parent.onward(target, grant)?.federation_scope()
//! }
//! ```
//! B and C each lease that exact scope. Both A → B federations must permit
//! re-delegation, and A's issuer must validate the distinct, narrower grant.
//! Bind [`OnwardOffer::funding`] and use [`Funding::prepare_input`] on C.
//! Subsequent claims, starts and settlement use the same journal as a direct fork.

use super::{
    active_local_hosted_workspace_exact_in, remote_session_ref_row, validated_federation_lease_in,
};
use crate::{db, label, ActorInputAdmission, ActorInputFact, SessionStore};
use aw_agent_core::{Error, InvocationIdentity, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{digest::Output, Digest, Sha256};

mod issuer;
pub(crate) use issuer::{model_in, original_run_in, sponsored_dispatch_in, ReservedStart};
pub use issuer::{
    settle, Attempt, BudgetIssuer, BudgetName, ChargeEvidence, Funding, OnwardGrant, OnwardOffer,
    OnwardTerms,
};

/// Exact hosted Workspace, not a selector. The hosting node need not be
/// the Domain authority or the model's inference executor.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Placement<'a> {
    pub authority_store_id: &'a str,
    pub domain_id: &'a str,
    pub workspace_id: &'a str,
    pub node_id: &'a str,
}

/// The budget belongs to the source Domain. Pin both revision and SHA-256 of
/// the issuer's exact terms (unit, period, limits, expiry, etc.). The issuer
/// defines their encoding and must verify them before reserving capacity.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Offer<'a> {
    pub source: Placement<'a>,
    pub destination: Placement<'a>,
    pub budget_id: &'a str,
    pub terms_revision: u64,
    pub terms_sha256: [u8; 32],
    pub identity: &'a InvocationIdentity,
}

/// Source owner's exact resolved peer child and the parent branch that created it.
pub struct ChildSource<'a> {
    pub store: &'a SessionStore,
    pub export_lease: &'a str,
    pub remote_ref_id: &'a str,
    pub parent_branch_id: &'a str,
}

/// Original Actor Input evidence. The offer digest covers both placements,
/// the issuer's terms digest and the complete participant/provider identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBinding {
    pub issuer_store: String,
    pub issuer_domain: String,
    pub budget_id: String,
    pub terms_revision: u64,
    pub offer_sha256: [u8; 32],
    pub source_store: String,
    pub remote_ref_id: String,
    pub export_lease: String,
    pub acceptance_lease: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onward: Option<OnwardBinding>,
}

/// Commits to the exact original Input and lease locators without forwarding them to C.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnwardBinding {
    pub parent_input_sha256: [u8; 32],
    pub grant_id: String,
}

#[derive(Clone, Copy, Debug)]
pub enum Side {
    Source,
    Destination,
}

impl Side {
    /// Permission used when the Domain owner issues its federation lease.
    pub const fn action(self) -> &'static str {
        match self {
            Self::Source => "fork.sponsor.export",
            Self::Destination => "fork.sponsor.accept",
        }
    }
}

impl Offer<'_> {
    /// Exact scope for `SessionStore::create_domain_federation`. Put only the
    /// commitment in the grant document, not the participant's account details.
    pub fn federation_scope(&self) -> Result<Value> {
        Ok(scope(&self.digest()?))
    }

    fn digest(&self) -> Result<Output<Sha256>> {
        label(self.budget_id, 128)?;
        if self.terms_revision == 0
            || self.terms_sha256 == [0; 32]
            || self.identity.grant_revision == 0
        {
            return Err(Error::Denied(
                "sponsored fork requires pinned terms and provider grant",
            ));
        }
        let mut hash = Sha256::new();
        hash.update(b"aw:sponsored-fork:use:v1\0");
        serde_json::to_writer(&mut hash, self)
            .map_err(|_| Error::Storage("cannot encode sponsored fork terms"))?;
        Ok(hash.finalize())
    }

    /// Check one owner's side using the host-authenticated peer, not a node ID
    /// asserted by a request. Two local reads are not a distributed transaction.
    pub fn check_side(
        &self,
        side: Side,
        store: &SessionStore,
        lease_id: &str,
        authenticated_peer: &str,
    ) -> Result<()> {
        self.check_scope(
            side,
            store,
            lease_id,
            authenticated_peer,
            &self.federation_scope()?,
        )
    }

    /// Direct preflight when both Stores are available to a trusted host.
    /// An outbound lease alone is never proof of destination acceptance.
    pub fn preflight(
        &self,
        source: (&SessionStore, &str),
        destination: (&SessionStore, &str),
    ) -> Result<()> {
        let scope = self.federation_scope()?;
        // Each proposed node ID must also match its own Store's bound local node.
        self.check_scope(
            Side::Source,
            source.0,
            source.1,
            self.destination.node_id,
            &scope,
        )?;
        self.check_scope(
            Side::Destination,
            destination.0,
            destination.1,
            self.source.node_id,
            &scope,
        )
    }

    fn check_scope(
        &self,
        side: Side,
        store: &SessionStore,
        lease_id: &str,
        authenticated_peer: &str,
        scope: &Value,
    ) -> Result<()> {
        let mut c = store.connection()?;
        let tx = db(c.transaction())?;
        self.check_scope_in(side, &tx, lease_id, authenticated_peer, scope)?;
        db(tx.commit())
    }

    fn check_scope_in(
        &self,
        side: Side,
        c: &Connection,
        lease_id: &str,
        authenticated_peer: &str,
        scope: &Value,
    ) -> Result<super::DomainFederationInfo> {
        let (local, peer, direction) = match side {
            Side::Source => (self.source, self.destination, "outbound"),
            Side::Destination => (self.destination, self.source, "inbound"),
        };
        if local.node_id == peer.node_id || authenticated_peer != peer.node_id {
            return Err(Error::Denied(
                "sponsored fork peer differs from authenticated route",
            ));
        }
        let (lease, grant) =
            validated_federation_lease_in(c, lease_id, authenticated_peer, side.action())?;
        if grant.direction != direction
            || grant.local_domain_id != local.domain_id
            || grant.remote_domain_id != peer.domain_id
            || lease.scope != *scope
            || grant.scope != *scope
        {
            return Err(Error::Denied(
                "federation does not cover this direction and sponsored offer",
            ));
        }
        let ws = active_local_hosted_workspace_exact_in(c, local.workspace_id)?.ok_or(
            Error::Denied("fork Workspace is not active and locally hosted"),
        )?;
        let placed: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM domains d, machines m
             WHERE d.domain_id=?1 AND d.authority_store_id=?2 AND m.machine_id=?3
               AND m.kind='local' AND m.status='active' AND m.node_id=?4 AND m.key_fingerprint IS NOT NULL)",
            params![ws.domain_id, local.authority_store_id, ws.host_machine_id, local.node_id], |r| r.get(0),
        ))?;
        if ws.domain_id != local.domain_id || !placed {
            return Err(Error::Denied(
                "sponsored fork does not match actual Workspace placement",
            ));
        }
        Ok(grant)
    }

    /// Record one proposal on the actual peer child's original Prepared Input.
    /// The destination validates its lease, peer origin and existing participant
    /// rights in the Input writer transaction. No queue claim or paid dispatch.
    pub fn prepare_input(
        &self,
        source: ChildSource<'_>,
        destination: (&SessionStore, &str),
        owner: &aw_agent_core::PrincipalId,
        input: ActorInputAdmission,
    ) -> Result<ActorInputFact> {
        let funding = self.source_proposal(source, destination, &input, false)?;
        destination
            .0
            .actor_input_prepare_in(owner, input, None, Some(&funding))
    }

    fn source_proposal<'a>(
        &'a self,
        source: ChildSource<'a>,
        destination: (&SessionStore, &'a str),
        input: &ActorInputAdmission,
        require_redelegation: bool,
    ) -> Result<SourceProposal<'a>> {
        let route = Route {
            digest: self.digest()?,
            issuer: self.source,
            onward: None,
            require_redelegation,
        };
        let branch = source.parent_branch_id;
        self.propose_from_parent(source, destination, input, route, |tx, parent| {
            let root: bool = db(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions s JOIN branches b ON b.session_id=s.id
                   WHERE s.id=?1 AND s.workspace_id=?2 AND b.id=?3
                   AND NOT EXISTS(SELECT 1 FROM remote_session_origins WHERE session_id=s.id)
                   AND NOT EXISTS(SELECT 1 FROM subagent_sessions WHERE child_session_id=s.id))",
                params![parent, self.source.workspace_id, branch],
                |r| r.get(0),
            ))?;
            if !root {
                return Err(Error::Denied(
                    "sponsorship requires the original root branch; no onward grant",
                ));
            }
            Ok(())
        })
    }

    fn propose_from_parent<'a>(
        &'a self,
        source: ChildSource<'a>,
        destination: (&SessionStore, &'a str),
        input: &ActorInputAdmission,
        route: Route<'a>,
        check_parent: impl FnOnce(&Connection, &str) -> Result<()>,
    ) -> Result<SourceProposal<'a>> {
        if input.turn_id != 1
            || input
                .participant
                .as_ref()
                .is_none_or(|p| &p.identity != self.identity)
        {
            return Err(Error::Denied(
                "sponsorship requires the original participant's first child Input",
            ));
        }
        let scope = scope(&route.digest);
        let source_store = source.store.store_id()?;
        let destination_store = destination.0.store_id()?;
        let child = {
            let mut c = source.store.connection()?;
            let tx = db(c.transaction())?;
            let export = self.check_scope_in(
                Side::Source,
                &tx,
                source.export_lease,
                self.destination.node_id,
                &scope,
            )?;
            if route.require_redelegation && !export.allow_redelegation {
                return Err(Error::Denied("source federation forbids re-delegation"));
            }
            let child = remote_session_ref_row(&tx, source.remote_ref_id)?;
            if child.id != source.remote_ref_id
                || child.state != "active"
                || child.source_workspace_id != self.source.workspace_id
                || child.peer_node_id != self.destination.node_id
                || child.remote_store_id.as_deref() != Some(&destination_store)
                || child.remote_workspace_id.as_deref() != Some(self.destination.workspace_id)
                || child.remote_session_id.as_deref() != Some(&input.session_id)
                || child.remote_branch_id.as_deref() != Some(&input.branch_id)
            {
                return Err(Error::Denied(
                    "sponsored Input does not match the resolved peer child",
                ));
            }
            let parent = child.source_session_id.as_deref().ok_or(Error::Denied(
                "sponsored fork requires an exact parent Session",
            ))?;
            check_parent(&tx, parent)?;
            let submit = crate::SessionParticipationAction::Submit;
            crate::session_participation::authorize_in(&tx, &self.identity.actor, parent, submit)?;
            crate::agent_owner::authorize_access(
                &tx,
                &self.identity.actor,
                crate::agent_owner::AgentKey::new(parent, source.parent_branch_id),
                submit,
            )?;
            db(tx.commit())?;
            child
        };

        Ok(SourceProposal {
            offer: *self,
            route,
            child,
            source_store,
            parent_branch: source.parent_branch_id,
            export_lease: source.export_lease,
            acceptance_lease: destination.1,
        })
    }
}

struct Route<'a> {
    digest: Output<Sha256>,
    issuer: Placement<'a>,
    onward: Option<OnwardBinding>,
    require_redelegation: bool,
}

// Checked source snapshot, borrowed only inside the recipient's Input writer.
// Not a portable capability.
pub(crate) struct SourceProposal<'a> {
    offer: Offer<'a>,
    route: Route<'a>,
    child: super::RemoteSessionRef,
    source_store: String,
    parent_branch: &'a str,
    export_lease: &'a str,
    acceptance_lease: &'a str,
}

impl SourceProposal<'_> {
    pub(crate) fn bind_in(
        &self,
        tx: &Connection,
        input: &ActorInputAdmission,
    ) -> Result<InputBinding> {
        let source = self.offer.source;
        let acceptance = self.offer.check_scope_in(
            Side::Destination,
            tx,
            self.acceptance_lease,
            source.node_id,
            &scope(&self.route.digest),
        )?;
        if self.route.require_redelegation && !acceptance.allow_redelegation {
            return Err(Error::Denied(
                "destination federation forbids re-delegation",
            ));
        }
        let matched: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_session_origins o JOIN sessions s ON s.id=o.session_id
             JOIN branches b ON b.session_id=s.id AND b.name='main'
             WHERE o.session_id=?1 AND b.id=?2 AND s.workspace_id=?3 AND o.workspace_id=s.workspace_id
               AND o.source_store_id=?4 AND o.source_domain_id=?5 AND o.source_workspace_id=?6
               AND o.source_node_id=?7 AND o.source_session_id=?8 AND o.source_branch_id=?9
               AND o.source_operation_id=?10 AND o.request_sha256=?11)",
            params![input.session_id, input.branch_id, self.offer.destination.workspace_id, self.source_store,
                source.domain_id, source.workspace_id, source.node_id, self.child.source_session_id, self.parent_branch,
                self.child.operation_id, self.child.request_sha256], |r| r.get(0),
        ))?;
        if !matched {
            return Err(Error::Denied(
                "sponsored Input differs from the destination's peer origin",
            ));
        }
        Ok(InputBinding {
            issuer_store: self.route.issuer.authority_store_id.into(),
            issuer_domain: self.route.issuer.domain_id.into(),
            budget_id: self.offer.budget_id.into(),
            terms_revision: self.offer.terms_revision,
            offer_sha256: self.route.digest.into(),
            onward: self.route.onward.clone(),
            source_store: self.source_store.clone(),
            remote_ref_id: self.child.id.clone(),
            export_lease: self.export_lease.into(),
            acceptance_lease: self.acceptance_lease.into(),
        })
    }
}

fn scope(digest: &Output<Sha256>) -> Value {
    json!({"sponsored_fork_v1": format!("{digest:x}")})
}
