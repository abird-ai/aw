//! A single terminal re-delegation from the original funded peer child.
use super::{Endpoint, Funding, State};
use crate::sponsored_fork::{scope, Offer, OnwardBinding, Placement, Route, SourceProposal};
use crate::{ActorInputAdmission, SessionStore};
use aw_agent_core::{Error, PrincipalId, Result};
use serde::Serialize;
use sha2::{digest::Output, Digest, Sha256};
use std::sync::Arc;

/// Locator for separate, issuer-defined, terminal terms. Not a bearer grant.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OnwardGrant<'a> {
    pub id: &'a str,
    pub revision: u64,
    pub terms_sha256: [u8; 32],
}

/// Complete request presented to the original issuer; no parent prompt or credentials.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OnwardTerms<'a> {
    pub parent: Offer<'a>,
    pub parent_input_sha256: [u8; 32],
    pub destination: Placement<'a>,
    pub grant: OnwardGrant<'a>,
}
impl OnwardTerms<'_> {
    /// Stable key for an issuer that pins a grant to this complete request.
    pub fn commitment(&self) -> Result<[u8; 32]> {
        Ok(commitment(b"aw:sponsored-fork:terminal-onward:v1\0", self)?.into())
    }
}
fn commitment(tag: &[u8], value: &impl Serialize) -> Result<Output<Sha256>> {
    let mut hash = Sha256::new();
    hash.update(tag);
    serde_json::to_writer(&mut hash, value)
        .map_err(|_| Error::Storage("cannot encode onward sponsorship commitment"))?;
    Ok(hash.finalize())
}

/// Borrowed proposal. B's source, payer, provider and issuing budget cannot be replaced.
pub struct OnwardOffer<'a> {
    parent: &'a Arc<Funding>,
    terms: OnwardTerms<'a>,
}
impl Funding {
    /// Propose B → C under a distinct grant from A. The returned scope is for
    /// B's outbound and C's inbound lease. It does not itself authorize a fork.
    pub fn onward<'a>(
        self: &'a Arc<Self>,
        destination: Placement<'a>,
        grant: OnwardGrant<'a>,
    ) -> Result<OnwardOffer<'a>> {
        if self.lineage.is_some() {
            return Err(Error::Denied("onward funding is terminal"));
        }
        crate::label(grant.id, 128)?;
        if grant.revision == 0 || grant.terms_sha256 == [0; 32] {
            return Err(Error::Denied("onward grant requires pinned issuer terms"));
        }
        let parent = self.offer();
        let parent_input_sha256 = commitment(
            b"aw:sponsored-fork:parent-input:v1\0",
            &(
                parent.digest()?.as_slice(),
                self.source.store.store_id()?,
                self.destination.store.store_id()?,
                &self.source.lease,
                &self.destination.lease,
                &self.remote_ref,
                &self.parent_branch,
                &self.input,
            ),
        )?
        .into();
        Ok(OnwardOffer {
            parent: self,
            terms: OnwardTerms {
                parent,
                parent_input_sha256,
                destination,
                grant,
            },
        })
    }
}
impl OnwardOffer<'_> {
    pub fn terms(&self) -> &OnwardTerms<'_> {
        &self.terms
    }
    /// Exact B → C lease scope, distinct from a direct-use offer.
    pub fn federation_scope(&self) -> Result<serde_json::Value> {
        Ok(scope(&self.terms.commitment()?.into()))
    }

    /// Bind C's actual child reference and owner Input to the inherited issuer.
    /// Use `Funding::prepare_input`, then the ordinary sponsored claim and journal.
    pub fn funding(
        &self,
        export_lease: &str,
        remote_ref_id: &str,
        destination: (&SessionStore, &str),
        owner: &PrincipalId,
        input: ActorInputAdmission,
    ) -> Result<Arc<Funding>> {
        let p = self.parent;
        let t = &self.terms;
        let funding = Arc::new(Funding {
            source: Endpoint::new(&p.destination.store, export_lease, t.parent.destination),
            destination: Endpoint::new(destination.0, destination.1, t.destination),
            remote_ref: remote_ref_id.into(),
            parent_branch: p.input.branch_id.clone(),
            budget_id: p.budget_id.clone(),
            terms_revision: t.grant.revision,
            terms_sha256: t.grant.terms_sha256,
            owner: owner.clone(),
            input,
            selection: p.selection.clone(),
            issuer: p.issuer.clone(),
            lineage: Some(Lineage {
                parent: p.clone(),
                binding: OnwardBinding {
                    parent_input_sha256: t.parent_input_sha256,
                    grant_id: t.grant.id.into(),
                },
            }),
        });
        funding.check()?;
        Ok(funding)
    }
}

pub(super) struct Lineage {
    pub(super) parent: Arc<Funding>,
    binding: OnwardBinding,
}
impl Lineage {
    pub(super) fn terms<'a>(&'a self, offer: &Offer<'a>) -> OnwardTerms<'a> {
        OnwardTerms {
            parent: self.parent.offer(),
            parent_input_sha256: self.binding.parent_input_sha256,
            destination: offer.destination,
            grant: OnwardGrant {
                id: &self.binding.grant_id,
                revision: offer.terms_revision,
                terms_sha256: offer.terms_sha256,
            },
        }
    }
    pub(super) fn proposal<'a>(
        &'a self,
        child: &'a Funding,
        offer: &'a Offer<'a>,
    ) -> Result<SourceProposal<'a>> {
        let p = &self.parent;
        let terms = self.terms(offer);
        p.issuer.authorize_onward(&terms)?;
        p.selection.revalidate()?;
        let root = terms
            .parent
            .source_proposal(p.child_source(), p.recipient(), &p.input, true)?;
        let route = Route {
            digest: terms.commitment()?.into(),
            issuer: terms.parent.source,
            onward: Some(self.binding.clone()),
            require_redelegation: false,
        };
        offer.propose_from_parent(
            child.child_source(),
            child.recipient(),
            &child.input,
            route,
            |tx, parent| {
                let input = &p.input;
                if parent != input.session_id {
                    return Err(Error::Denied(
                        "onward grant belongs to a different parent Input",
                    ));
                }
                let binding = root.bind_in(tx, input)?;
                let fact =
                    SessionStore::actor_input_fact_in(tx, &p.owner, parent, &input.request_id)?;
                if fact.admission != *input
                    || fact.sponsorship.as_deref() != Some(&binding)
                    || !matches!(fact.state, State::Dispatching | State::Settled)
                {
                    return Err(Error::Denied(
                        "onward grant needs the original dispatched parent Input",
                    ));
                }
                let run = super::original_run_in(tx, input)?;
                crate::journal::require_onward_segment_in(tx, &run, input)?;
                crate::workspace_writer::verify_writer_epoch_for_session(
                    tx,
                    parent,
                    input.writer_epoch,
                )?;
                input
                    .participant
                    .as_ref()
                    .ok_or(Error::Denied("missing parent participant"))?
                    .require_current_in(
                        tx,
                        crate::agent_owner::AgentKey::new(parent, &input.branch_id),
                        crate::SessionParticipationAction::Submit,
                    )
            },
        )
    }
}
