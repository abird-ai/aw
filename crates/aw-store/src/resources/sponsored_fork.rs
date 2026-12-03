//! Directional federation preflight for a source-sponsored fork. Checks two
//! owners' existing leases; does not grant Session access, reserve a budget,
//! delegate funding onward, or transport an offer to a peer.
//!
//! Each Domain admin configures its own federation with
//! [`Offer::federation_scope`], the corresponding [`Side::action`], and
//! `outbound` (source) or `inbound` (destination), then issues a lease.
//! The trusted host checks the two decisions against the proposed terms:
//!
//! ```
//! use aw_store::{sponsored_fork::Offer, SessionStore};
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

use super::{active_local_hosted_workspace_exact_in, validated_federation_lease_in};
use crate::{db, label, SessionStore};
use aw_agent_core::{Error, InvocationIdentity, Result};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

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
        Ok(json!({"sponsored_fork_v1": format!("{:x}", hash.finalize())}))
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
        let (local, peer, direction) = match side {
            Side::Source => (self.source, self.destination, "outbound"),
            Side::Destination => (self.destination, self.source, "inbound"),
        };
        if local.node_id == peer.node_id || authenticated_peer != peer.node_id {
            return Err(Error::Denied(
                "sponsored fork peer differs from authenticated route",
            ));
        }
        let mut c = store.connection()?;
        let tx = db(c.transaction())?;
        let (lease, grant) =
            validated_federation_lease_in(&tx, lease_id, authenticated_peer, side.action())?;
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
        let ws = active_local_hosted_workspace_exact_in(&tx, local.workspace_id)?.ok_or(
            Error::Denied("fork Workspace is not active and locally hosted"),
        )?;
        let placed: bool = db(tx.query_row(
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
        db(tx.commit())
    }
}
