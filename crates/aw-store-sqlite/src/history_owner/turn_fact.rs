//! Point observations of a committed execution-backed Turn, not a timeline scan.
use super::*;
use crate::{host_operation, store_scope::StoreId, turn_observation};
use turn_children::{turn_member_in, MemberOrigin};

/// An immutable fact at one canonical timeline coordinate. The ID supports
/// equality across exact forks in one Store, not lookup, ordering or access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommittedTurnFact {
    pub turn_ref: String,
    pub history_fact_id: String,
    pub inherited: bool,
    /// Factual attribution only, not a live Job capability.
    pub provenance: Option<TurnFactProvenance>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FactSource {
    Local,
    Legacy,
    Sealed,
}

/// Original execution and final node proven by point membership or full
/// timeline coverage in this transaction. Never constructed from a caller ID.
pub(super) struct SettledFact<'a> {
    pub original: agent_owner::AgentKey<'a>,
    pub node: &'a str,
    pub turn: u64,
    pub source: FactSource,
}

pub(super) struct ProjectedFact {
    pub fact: CommittedTurnFact,
    pub attribution: Option<[u8; 32]>,
}

const UNAVAILABLE: Error = Error::Denied("committed Turn fact unavailable");

fn private_error(error: Error) -> Error {
    match error {
        Error::Cancelled => error,
        _ => UNAVAILABLE,
    }
}

/// A history-only imported node can share a damaged allocator's ordinal
/// without violating UNIQUE(session_id,turn_id) on runs. Reject a competing
/// ancestor, but do not require an unattached native result to be reachable.
fn exclude_local_shadow(
    c: &Connection,
    dest: agent_owner::AgentKey<'_>,
    node: &str,
    turn: u64,
) -> Result<()> {
    let (depth, shadow): (usize, bool) = db(c.query_row(
        "WITH RECURSIVE path(id) AS (
           SELECT head FROM branches WHERE session_id=?1 AND id=?2
           UNION ALL SELECT n.parent_id FROM path JOIN nodes n ON n.id=path.id
           WHERE n.session_id=?1 AND n.parent_id IS NOT NULL LIMIT ?5
         )
         SELECT count(*), count(*) FILTER (
           WHERE n.kind='turn' AND n.id<>?3 AND json_extract(n.payload,'$.id')=?4
         )>0 FROM path JOIN nodes n ON n.id=path.id AND n.session_id=?1",
        params![
            dest.session,
            dest.branch,
            node,
            turn,
            crate::MAX_SESSION_NODES + 1
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    if shadow || !(1..=crate::MAX_SESSION_NODES).contains(&depth) {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

fn project_member_in<T>(
    connection: &Connection,
    viewer: &PrincipalId,
    destination: agent_owner::AgentKey<'_>,
    turn_id: u64,
    checkpoint: &dyn Fn() -> Result<()>,
    project: impl FnOnce(SettledFact<'_>, [u8; 32]) -> Result<T>,
) -> Result<T> {
    let member = turn_member_in(connection, viewer, destination, turn_id, checkpoint)?;
    let (session, node, source) = match &member.origin {
        MemberOrigin::Local(Some(node)) => (destination.session, node, FactSource::Local),
        MemberOrigin::Local(None) => return Err(UNAVAILABLE),
        MemberOrigin::Legacy(node) => (destination.session, node, FactSource::Legacy),
        MemberOrigin::Sealed { session, node } => (session.as_str(), node, FactSource::Sealed),
    };
    exclude_local_shadow(connection, destination, node, turn_id)?;
    // UNIQUE(session_id,turn_id) is a seek, not a membership witness. Match
    // both immutable nodes to the run; a span's backing branch may be a sealer
    // of work it never executed. Do not select the Turn or answer payload.
    let branch: String = db(connection.query_row(
        "SELECT r.branch_id FROM runs r
         JOIN nodes n ON n.session_id=r.session_id AND n.id=r.final_node
         JOIN nodes p ON p.session_id=r.session_id AND p.id=r.prompt_node
         JOIN branches b ON b.id=r.branch_id AND b.session_id=r.session_id
         WHERE r.session_id=?1 AND r.turn_id=?2 AND r.final_node=?3 AND r.status<>'running'
           AND n.kind='turn' AND n.parent_id=p.id AND json_type(n.payload,'$.id')='integer'
           AND json_extract(n.payload,'$.id')=r.turn_id AND p.kind='prompt'
           AND json_type(p.payload,'$.turn_id')='integer' AND json_extract(p.payload,'$.turn_id')=r.turn_id",
        params![session, turn_id, node], |r| r.get(0),
    ).optional())?.ok_or(UNAVAILABLE)?;
    let original = agent_owner::AgentKey::new(session, &branch);
    project(
        SettledFact {
            original,
            node,
            turn: turn_id,
            source,
        },
        member.scope,
    )
}

/// Immutable inherited outcome and its exact disclosure witness, sampled in the
/// caller's snapshot transaction. A local run belongs to the live Turn owner.
pub(crate) fn inherited_outcome_in(
    c: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    turn: u64,
) -> Result<Option<(aw_agent_core::Outcome, [u8; 32])>> {
    let destination = agent_owner::AgentKey::new(session, branch);
    let result = project_member_in(c, caller, destination, turn, &|| Ok(()), |fact, scope| {
        if fact.source == FactSource::Local {
            return Ok(None);
        }
        let outcome = fact.outcome_in(c)?;
        // A sealed grant covers a prefix, so also pin the exact original fact.
        let mut witness = Sha256::new();
        witness.update(b"aw-inherited-turn-outcome-v1\0");
        witness.update(scope);
        for part in [fact.original.session, fact.node] {
            witness.update((part.len() as u64).to_be_bytes());
            witness.update(part.as_bytes());
        }
        Ok(Some((outcome, witness.finalize().into())))
    });
    match result {
        Err(Error::Denied(_)) => Ok(None),
        result => result,
    }
}

impl SettledFact<'_> {
    pub(super) fn outcome_in(&self, c: &Connection) -> Result<aw_agent_core::Outcome> {
        // Only the immutable outcome. Require the journal's JSON string,
        // not Serde's alternate enum map or the original run's live state.
        let raw: String = db(c.query_row(
            "SELECT substr(payload -> '$.outcome',1,64) FROM nodes
             WHERE session_id=?1 AND id=?2 AND kind='turn' AND json_type(payload,'$.outcome')='text'",
            params![self.original.session, self.node],
            |r| r.get(0),
        ))?;
        crate::decode(&raw)
    }

    pub(super) fn project_in(
        self,
        connection: &Connection,
        viewer: &PrincipalId,
        store: &StoreId,
        turn_ref: &str,
        bind_attribution: bool,
    ) -> Result<ProjectedFact> {
        let Self {
            original,
            node,
            turn: turn_id,
            source,
        } = self;
        let session = original.session;
        // Local and shared-Session paths already proved source View and node.
        // A destination HistoryGrant need not include either. Rejecting optional
        // attribution reveals no source ACL, dependencies or private diagnostics.
        let mut attribution = None;
        let disclose_origin = if source == FactSource::Sealed {
            match agent_owner::authorize_permission(
                connection,
                viewer,
                original,
                agent_owner::AgentPermission::View,
            )
            .and_then(|view| {
                context::authorize_node(connection, session, node, viewer)?;
                Ok(view.access_generation)
            }) {
                Ok(view) => {
                    // Required local/legacy gates are in the membership proof.
                    // Only visible optional attribution needs this extra fence.
                    if bind_attribution {
                        let mut h = Sha256::new();
                        h.update(b"aw-turn-source-attribution-v1\0");
                        h.update(view);
                        h.update(context::observation_generation(
                            connection,
                            viewer,
                            session,
                            Some(node),
                        )?);
                        attribution = Some(h.finalize().into());
                    }
                    true
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => false,
            }
        } else {
            true
        };
        let provenance = if disclose_origin {
            let (actor, created_at): (String, i64) = db(connection.query_row(
                "SELECT actor,created_at FROM nodes WHERE session_id=?1 AND id=?2",
                params![session, node],
                |r| Ok((r.get(0)?, r.get(1)?)),
            ))?;
            Some(TurnFactProvenance {
                original_agent: agent_owner::canonical_ref(connection, original)?,
                original_turn: turn_id,
                actor: PrincipalId::new(actor)?,
                created_at,
            })
        } else {
            None
        };
        let identity = hash_strings(
            b"aw-committed-turn-id-v1\0",
            [store.as_str(), session, node],
        );
        Ok(ProjectedFact {
            fact: CommittedTurnFact {
                turn_ref: turn_ref.to_owned(),
                history_fact_id: format!("tf1_{identity}"),
                inherited: source != FactSource::Local,
                provenance,
            },
            attribution,
        })
    }
}

impl SessionStore {
    /// Resolve one execution-backed, committed Turn without reading its answer.
    /// Both refs are canonical. Checks caller origin, destination and history
    /// disclosure together. No cursor, publication order or admission is implied.
    /// Running, absent, unauthorized and unsupported facts are unavailable.
    pub fn committed_turn_fact(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        turn_ref: &str,
    ) -> Result<CommittedTurnFact> {
        self.with_committed_turn(caller, origin_ref, turn_ref, &|| Ok(()), |c, member| {
            member
                .project_in(c, caller, &StoreId::load(c)?, turn_ref, false)
                .map(|p| p.fact)
        })
    }

    /// Immutable outcome only, under the same exact membership and disclosure
    /// proof as a committed fact. Does not require an idle destination branch.
    pub fn committed_turn_outcome(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        turn_ref: &str,
        cancel: &aw_agent_core::CancellationToken,
    ) -> Result<aw_agent_core::Outcome> {
        let check = || {
            if cancel.is_cancelled() {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        };
        self.with_committed_turn(caller, origin_ref, turn_ref, &check, |c, member| {
            member.outcome_in(c)
        })
    }

    fn with_committed_turn<T>(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        turn_ref: &str,
        checkpoint: &dyn Fn() -> Result<()>,
        project: impl FnOnce(&Connection, SettledFact<'_>) -> Result<T>,
    ) -> Result<T> {
        checkpoint()?;
        let (agent_ref, turn_id) = host_operation::canonical_target(turn_ref, true)?;
        let turn_id = turn_id.ok_or(Error::Protocol("Turn reference is required"))?;
        host_operation::canonical_target(origin_ref, false)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let authority = turn_observation::authorize_read_in(&tx, caller, origin_ref, &agent_ref)
            .map_err(private_error)?;
        let result = project_member_in(
            &tx,
            caller,
            agent_owner::AgentKey::new(&authority.session, &authority.branch),
            turn_id,
            checkpoint,
            |member, _| project(&tx, member),
        )
        .map_err(private_error)?;
        checkpoint()?;
        db(tx.commit())?;
        Ok(result)
    }
}
