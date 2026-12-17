//! Agent/Turn lifecycle → Event source and exact Job wake admissions.
//! v54 translated durable rules and drained old pending JSON. Only migration
//! fixtures still construct, update or ACK the old source books.

use crate::{
    agent_binding_in, agent_owner, audit, db, now, session_in, Error, PrincipalId, Result,
    SessionParticipationAction, SessionStore,
};
use aw_store_api::AgentBindingInfo;
use aw_tools::job_event::JobEventKind;
#[cfg(test)]
use aw_tools::job_event::{EventRuleSet, JobEventDelivery, SourceEventBook, SubscriptionUpdate};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
#[cfg(test)]
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentJobWakeAdmission {
    pub recipient_ref: String,
    pub actor: String,
    pub authority_ref: String,
    pub session_id: String,
    pub membership_epoch: u64,
    pub audience_epoch: u64,
    pub owner: bool,
    /// Current opaque Agent-access dependency generation. It is verified at
    /// mint->persist time but need not be duplicated in the durable row because
    /// authority_ref cryptographically commits to it.
    pub access_generation: [u8; 32],
    pub tool_name: String,
    pub source_kind: String,
    pub source_id: String,
    pub source_epoch: u64,
    pub execution_site: String,
    pub visible: bool,
    pub registry_revision: Option<u64>,
    pub authority_revision: u64,
    pub effect: String,
}

impl AgentJobWakeAdmission {
    fn validate(&self) -> Result<()> {
        let bounded = |value: &str, max: usize| {
            !value.is_empty()
                && value.len() <= max
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if !bounded(&self.recipient_ref, 2048)
            || !bounded(&self.actor, 256)
            || !bounded(&self.authority_ref, 256)
            || !bounded(&self.session_id, 256)
            || !bounded(&self.tool_name, 256)
            || !matches!(self.source_kind.as_str(), "host" | "mcp" | "extension")
            || !bounded(&self.source_id, 256)
            || !bounded(&self.execution_site, 256)
            || self.membership_epoch == 0
            || self.audience_epoch == 0
            || self.access_generation == [0; 32]
            || self.source_epoch == 0
            || self.authority_revision == 0
            || self.visible != self.registry_revision.is_some()
            || !matches!(
                self.effect.as_str(),
                "read" | "write" | "process" | "control" | "unknown"
            )
        {
            return Err(Error::Denied("invalid Agent Job wake admission receipt"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[derive(Clone)]
struct SourceState {
    book: SourceEventBook,
    last_result_turn: u64,
    settled: bool,
    pending: Vec<JobEventDelivery>,
}

fn source_ref(binding: &AgentBindingInfo, turn: Option<u64>) -> String {
    let root = binding.canonical_ref();
    match turn {
        Some(turn) => format!("{root}/t:{turn}"),
        None => root,
    }
}

#[cfg(test)]
fn latest_attached_turn(c: &rusqlite::Connection, session: &str, branch: &str) -> Result<u64> {
    db(c.query_row(
        "SELECT COALESCE(MAX(turn_id),0) FROM runs
         WHERE session_id=?1 AND branch_id=?2
           AND status<>'running' AND attach_status='attached'",
        params![session, branch],
        |row| row.get(0),
    ))
}

#[cfg(test)]
fn turn_is_attached(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
) -> Result<bool> {
    db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM runs
            WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3
              AND status<>'running' AND attach_status='attached'
         )",
        params![session, branch, turn],
        |row| row.get(0),
    ))
}

#[cfg(test)]
fn row(c: &rusqlite::Connection, source: &str) -> Result<Option<SourceState>> {
    let encoded: Option<(String, u64, i64, String)> = db(c
        .query_row(
            "SELECT event_book_json,last_result_turn,settled,pending_deliveries_json
             FROM agent_job_event_sources WHERE source_ref=?1",
            [source],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional())?;
    encoded
        .map(|(book, last_result_turn, settled, pending)| {
            let book: SourceEventBook = serde_json::from_str(&book)
                .map_err(|_| Error::Storage("cannot decode Agent Job event source state"))?;
            book.validate().map_err(Error::Storage)?;
            let pending: Vec<JobEventDelivery> = serde_json::from_str(&pending)
                .map_err(|_| Error::Storage("cannot decode pending Agent Job events"))?;
            for delivery in &pending {
                delivery.validate().map_err(Error::Storage)?;
                if delivery.source_ref != source {
                    return Err(Error::Storage(
                        "pending Agent Job event belongs to another source",
                    ));
                }
            }
            Ok(SourceState {
                book,
                last_result_turn,
                settled: settled != 0,
                pending,
            })
        })
        .transpose()
}

#[cfg(test)]
pub(crate) fn advance_legacy_revision_without_delivery_in(
    c: &rusqlite::Connection,
    source_ref: &str,
    expected_revision: u64,
) -> Result<()> {
    if crate::event_source::delivery_cutover_revision(c, source_ref)?.is_some() {
        return Ok(());
    }
    let encoded: Option<String> = db(c
        .query_row(
            "SELECT event_book_json FROM agent_job_event_sources WHERE source_ref=?1",
            [source_ref],
            |row| row.get(0),
        )
        .optional())?;
    let Some(encoded) = encoded else {
        return Ok(());
    };
    let mut book: SourceEventBook = serde_json::from_str(&encoded)
        .map_err(|_| Error::Storage("cannot decode Agent Job event source state"))?;
    book.validate().map_err(Error::Storage)?;
    let revision = book
        .advance_revision_without_delivery()
        .map_err(Error::Storage)?;
    if revision != expected_revision {
        return Err(Error::Storage(
            "legacy and DL-200 source Event revisions diverged",
        ));
    }
    let encoded = serde_json::to_string(&book)
        .map_err(|_| Error::Storage("cannot encode Agent Job event source state"))?;
    let changed = db(c.execute(
        "UPDATE agent_job_event_sources
         SET event_book_json=?1,updated_at=?2
         WHERE source_ref=?3",
        params![encoded, now(), source_ref],
    ))?;
    if changed != 1 {
        return Err(Error::Storage(
            "Agent Job event source disappeared during revision alignment",
        ));
    }
    Ok(())
}

#[cfg(test)]
fn save(
    c: &rusqlite::Connection,
    binding: &AgentBindingInfo,
    turn: Option<u64>,
    state: &SourceState,
) -> Result<()> {
    let source = source_ref(binding, turn);
    let book = serde_json::to_string(&state.book)
        .map_err(|_| Error::Storage("cannot encode Agent Job event source state"))?;
    let pending = serde_json::to_string(&state.pending)
        .map_err(|_| Error::Storage("cannot encode pending Agent Job events"))?;
    db(c.execute(
        "INSERT INTO agent_job_event_sources(
            source_ref,session_id,branch_id,turn_id,event_book_json,
            last_result_turn,settled,pending_deliveries_json,updated_at
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(source_ref) DO UPDATE SET
            event_book_json=excluded.event_book_json,
            last_result_turn=excluded.last_result_turn,
            settled=excluded.settled,
            pending_deliveries_json=excluded.pending_deliveries_json,
            updated_at=excluded.updated_at",
        params![
            source,
            binding.session_id,
            binding.branch_id,
            turn,
            book,
            state.last_result_turn,
            i64::from(state.settled),
            pending,
            now(),
        ],
    ))?;
    Ok(())
}

pub(crate) fn retire_recipient_in(c: &rusqlite::Connection, recipient_ref: &str) -> Result<usize> {
    db(c.execute(
        "DELETE FROM agent_job_wake_admissions WHERE recipient_ref=?1",
        [recipient_ref],
    ))
}

#[cfg(test)]
fn retire_legacy_recipient(c: &rusqlite::Connection, recipient_ref: &str) -> Result<usize> {
    let mut query = db(c.prepare(
        "SELECT source_ref,session_id,branch_id,event_book_json,pending_deliveries_json
         FROM agent_job_event_sources ORDER BY source_ref",
    ))?;
    let rows = db(query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    }))?;
    let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    drop(query);

    let mut affected_agents = BTreeSet::new();
    let mut changed_sources = 0usize;
    for (source, session, branch, encoded_book, encoded_pending) in rows {
        let mut book: SourceEventBook = serde_json::from_str(&encoded_book)
            .map_err(|_| Error::Storage("cannot decode Agent Job event source state"))?;
        book.validate().map_err(Error::Storage)?;
        let mut pending: Vec<JobEventDelivery> = serde_json::from_str(&encoded_pending)
            .map_err(|_| Error::Storage("cannot decode pending Agent Job events"))?;
        for delivery in &pending {
            delivery.validate().map_err(Error::Storage)?;
            if delivery.source_ref != source {
                return Err(Error::Storage(
                    "pending Agent Job event belongs to another source",
                ));
            }
        }

        let retired = book
            .retire_recipient(recipient_ref)
            .map_err(Error::Storage)?;
        let before_pending = pending.len();
        pending.retain(|delivery| delivery.recipient_ref != recipient_ref);
        if !retired.changed && pending.len() == before_pending {
            continue;
        }

        let book = serde_json::to_string(&book)
            .map_err(|_| Error::Storage("cannot encode Agent Job event source state"))?;
        let pending = serde_json::to_string(&pending)
            .map_err(|_| Error::Storage("cannot encode pending Agent Job events"))?;
        let changed = db(c.execute(
            "UPDATE agent_job_event_sources
             SET event_book_json=?1,pending_deliveries_json=?2,updated_at=?3
             WHERE source_ref=?4",
            params![book, pending, now(), source],
        ))?;
        if changed != 1 {
            return Err(Error::Storage(
                "Agent Job event source disappeared during recipient retirement",
            ));
        }
        affected_agents.insert((session, branch));
        changed_sources += 1;
    }

    retire_recipient_in(c, recipient_ref)?;
    for (session, branch) in affected_agents {
        agent_owner::changed(c, agent_owner::AgentKey::new(&session, &branch))?;
    }
    Ok(changed_sources)
}

#[cfg(test)]
fn agent_is_settled(c: &rusqlite::Connection, session: &str) -> Result<bool> {
    let state: Option<String> = db(c
        .query_row(
            "SELECT state FROM subagent_sessions
             WHERE child_session_id=?1
             ORDER BY created_at DESC LIMIT 1",
            [session],
            |row| row.get(0),
        )
        .optional())?;
    Ok(state.is_some_and(|state| state != "running"))
}

#[cfg(test)]
fn initial_state(
    c: &rusqlite::Connection,
    binding: &AgentBindingInfo,
    turn: Option<u64>,
) -> Result<SourceState> {
    let turn_settled = turn
        .map(|turn| turn_is_attached(c, &binding.session_id, &binding.branch_id, turn))
        .transpose()?
        .unwrap_or(false);
    let source = source_ref(binding, turn);
    let next_event_rev = crate::event_source::next_event_revision(c, &source)?;
    Ok(SourceState {
        book: SourceEventBook::from_next_event_revision(next_event_rev).map_err(Error::Storage)?,
        last_result_turn: match turn {
            Some(turn) if turn_settled => turn,
            Some(_) => 0,
            None => latest_attached_turn(c, &binding.session_id, &binding.branch_id)?,
        },
        settled: match turn {
            Some(_) => turn_settled,
            None => agent_is_settled(c, &binding.session_id)?,
        },
        pending: Vec::new(),
    })
}

enum Source {
    Agent,
    Turn(u64),
    Terminal {
        scope: crate::event_causal::DescendantEventScope,
        changed: bool,
    },
}

fn commit_source(
    c: &rusqlite::Connection,
    binding: &AgentBindingInfo,
    target: Source,
    events: &[JobEventKind],
    result_turn: Option<u64>,
    settle: bool,
    actor: &PrincipalId,
) -> Result<()> {
    use crate::event_source::{self, SystemEvent, SystemOrigin};
    let (turn, origin, lifecycle) = match target {
        Source::Agent => (None, SystemOrigin::Source(actor, result_turn), None),
        Source::Turn(turn) => (Some(turn), SystemOrigin::Source(actor, Some(turn)), None),
        Source::Terminal { scope, changed } => (
            None,
            SystemOrigin::Scoped(Some(actor), scope),
            changed.then(|| agent_owner::Change::Lifecycle.data()),
        ),
    };
    let source = source_ref(binding, turn);
    // Only migrated sources carry a pre-existing result/settlement watermark.
    // Keep that fence, not a second subscription or delivery owner.
    let progress = db(c
        .query_row(
            "SELECT j.last_result_turn,j.settled,s.delivery_cutover_rev,
                j.pending_deliveries_json='[]'
         FROM agent_job_event_sources j
         LEFT JOIN event_sources_current s USING(source_ref) WHERE j.source_ref=?1",
            [&source],
            |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, Option<u64>>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .optional())?;
    #[cfg(test)]
    let mut fixture_revision = None;
    if let Some((last, settled, cutover, drained)) = progress {
        if result_turn.is_some_and(|turn| turn <= last) || settle && settled {
            // A historical Job watermark cannot suppress a new Agent transition.
            if let Some(data) = lifecycle {
                event_source::emit_changed(c, &source, origin, &data)?;
            }
            return Ok(());
        }
        match cutover {
            Some(_) if drained => {}
            #[cfg(test)]
            None if crate::event_source::legacy_delivery_admission_open(c, &source)? => {
                let mut state = row(c, &source)?.expect("fixture source");
                state
                    .pending
                    .extend(state.book.commit(&source, events).map_err(Error::Storage)?);
                save(c, binding, turn, &state)?;
                fixture_revision = Some(state.book.current_event_revision());
            }
            _ => {
                return Err(Error::Storage(
                    "Agent Job Event delivery cutover incomplete",
                ))
            }
        }
    }
    let system_events = events
        .iter()
        .map(|event| SystemEvent::new(event.as_str()))
        .chain(lifecycle.as_ref().map(|data| SystemEvent {
            name: "changed",
            data: Some(data),
        }))
        .collect::<Vec<_>>();
    #[cfg(not(test))]
    let event_revision = event_source::emit_from(c, &source, origin, &system_events)?;
    #[cfg(test)]
    let event_revision = match fixture_revision {
        Some(revision) => {
            event_source::emit_from_legacy_fixture(c, &source, origin, &system_events, revision)?
        }
        None => event_source::emit_from(c, &source, origin, &system_events)?,
    };

    if progress.is_some() {
        db(c.execute(
            "UPDATE agent_job_event_sources
             SET last_result_turn=COALESCE(?1,last_result_turn),settled=settled OR ?2,updated_at=?3
             WHERE source_ref=?4",
            params![result_turn, settle, now(), source],
        ))?;
        audit(
            c,
            &binding.session_id,
            actor,
            "agent.job.event",
            serde_json::json!({
                "source_ref": source,
                "turn_id": turn,
                "result_turn": result_turn,
                "event_rev": event_revision,
                "events": events.iter().map(|event| event.as_str()).collect::<Vec<_>>(),
            }),
        )?;
    }
    Ok(())
}

pub(crate) fn commit_turn_settled_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
    actor: &PrincipalId,
) -> Result<()> {
    let owner = session_in(c, session)?.owner;
    let binding = agent_binding_in(c, &owner, session, branch)?;
    commit_source(
        c,
        &binding,
        Source::Agent,
        &[JobEventKind::Result],
        Some(turn),
        false,
        actor,
    )?;
    commit_source(
        c,
        &binding,
        Source::Turn(turn),
        &[JobEventKind::Result, JobEventKind::Settled],
        Some(turn),
        true,
        actor,
    )
}

pub(crate) fn commit_agent_settled_in(
    c: &rusqlite::Connection,
    child: agent_owner::AgentKey<'_>,
    actor: &PrincipalId,
    scope: crate::event_causal::DescendantEventScope,
    changed: bool,
) -> Result<()> {
    let binding = agent_binding_in(c, actor, child.session, child.branch)?;
    commit_source(
        c,
        &binding,
        Source::Terminal { scope, changed },
        &[JobEventKind::Settled],
        None,
        true,
        actor,
    )
}

pub(crate) fn wake_admission_in(
    connection: &rusqlite::Connection,
    authority_ref: &str,
) -> Result<Option<AgentJobWakeAdmission>> {
    if authority_ref.is_empty()
        || authority_ref.len() > 256
        || !authority_ref.is_ascii()
        || authority_ref.chars().any(char::is_control)
    {
        return Err(Error::Denied("invalid Agent Job wake admission identity"));
    }
    let mut receipt = db(connection
        .query_row(
            "SELECT recipient_ref,actor,authority_ref,session_id,membership_epoch,
                    audience_epoch,is_owner,tool_name,source_kind,source_id,source_epoch,
                    execution_site,is_visible,registry_revision,authority_revision,effect
             FROM agent_job_wake_admissions WHERE authority_ref=?1",
            [authority_ref],
            |row| {
                Ok(AgentJobWakeAdmission {
                    recipient_ref: row.get(0)?,
                    actor: row.get(1)?,
                    authority_ref: row.get(2)?,
                    session_id: row.get(3)?,
                    membership_epoch: row.get(4)?,
                    audience_epoch: row.get(5)?,
                    owner: row.get::<_, i64>(6)? != 0,
                    access_generation: [0; 32],
                    tool_name: row.get(7)?,
                    source_kind: row.get(8)?,
                    source_id: row.get(9)?,
                    source_epoch: row.get(10)?,
                    execution_site: row.get(11)?,
                    visible: row.get::<_, i64>(12)? != 0,
                    registry_revision: row.get(13)?,
                    authority_revision: row.get(14)?,
                    effect: row.get(15)?,
                })
            },
        )
        .optional())?;
    if let Some(receipt) = &mut receipt {
        let actor = PrincipalId::new(receipt.actor.clone())?;
        let (session, branch) = agent_owner::key_for_ref(connection, &receipt.recipient_ref)?;
        let access = agent_owner::authorize_access(
            connection,
            &actor,
            agent_owner::AgentKey::new(&session, &branch),
            SessionParticipationAction::Control,
        )?;
        receipt.access_generation = access.access_generation;
        receipt.validate()?;
    }
    Ok(receipt)
}

impl SessionStore {
    pub fn store_agent_job_wake_admission(&self, receipt: AgentJobWakeAdmission) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        Self::store_wake_admission_in(&tx, &receipt)?;
        db(tx.commit())
    }

    pub(crate) fn store_wake_admission_in(
        tx: &rusqlite::Connection,
        receipt: &AgentJobWakeAdmission,
    ) -> Result<()> {
        receipt.validate()?;
        let actor = PrincipalId::new(receipt.actor.clone())?;
        let access = agent_owner::key_for_ref(tx, &receipt.recipient_ref).and_then(
            |(session, branch)| {
                let recipient = agent_owner::AgentKey::new(&session, &branch);
                if session != receipt.session_id
                    || agent_owner::lifecycle(tx, recipient)?.0 != "open"
                {
                    return Err(Error::Denied("wake admission recipient changed"));
                }
                agent_owner::authorize_access(
                    tx,
                    &actor,
                    recipient,
                    SessionParticipationAction::Control,
                )
            },
        )?;
        if access.grant_revision != receipt.membership_epoch
            || access.acl_revision != receipt.audience_epoch
            || access.owner != receipt.owner
            || access.access_generation != receipt.access_generation
        {
            return Err(Error::Denied(
                "Agent Job wake admission access changed before persistence",
            ));
        }
        db(tx.execute(
            "INSERT INTO agent_job_wake_admissions(
                recipient_ref,actor,authority_ref,session_id,membership_epoch,audience_epoch,
                is_owner,tool_name,source_kind,source_id,source_epoch,execution_site,
                is_visible,registry_revision,authority_revision,effect,updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(recipient_ref,actor) DO UPDATE SET
                authority_ref=excluded.authority_ref,
                session_id=excluded.session_id,
                membership_epoch=excluded.membership_epoch,
                audience_epoch=excluded.audience_epoch,
                is_owner=excluded.is_owner,
                tool_name=excluded.tool_name,
                source_kind=excluded.source_kind,
                source_id=excluded.source_id,
                source_epoch=excluded.source_epoch,
                execution_site=excluded.execution_site,
                is_visible=excluded.is_visible,
                registry_revision=excluded.registry_revision,
                authority_revision=excluded.authority_revision,
                effect=excluded.effect,
                updated_at=excluded.updated_at",
            params![
                receipt.recipient_ref,
                receipt.actor,
                receipt.authority_ref,
                receipt.session_id,
                receipt.membership_epoch,
                receipt.audience_epoch,
                i64::from(receipt.owner),
                receipt.tool_name,
                receipt.source_kind,
                receipt.source_id,
                receipt.source_epoch,
                receipt.execution_site,
                i64::from(receipt.visible),
                receipt.registry_revision,
                receipt.authority_revision,
                receipt.effect,
                now(),
            ],
        ))?;
        Ok(())
    }

    pub fn agent_job_wake_admission(
        &self,
        authority_ref: &str,
    ) -> Result<Option<AgentJobWakeAdmission>> {
        let connection = self.connection()?;
        wake_admission_in(&connection, authority_ref)
    }

    // Constructs historical source books for cutover and migration fixtures.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn replace_agent_job_subscription(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        turn: Option<u64>,
        expected_revision: Option<u64>,
        recipient_ref: &str,
        recipient_authority_ref: &str,
        rules: EventRuleSet,
        capacity: usize,
    ) -> Result<(String, SubscriptionUpdate)> {
        if capacity == 0 || capacity > 8_192 {
            return Err(Error::Limit("invalid Agent Job subscription capacity"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let binding = agent_binding_in(&tx, actor, session, branch)?;
        agent_owner::authorize_access(
            &tx,
            actor,
            agent_owner::AgentKey::new(session, &binding.branch_id),
            SessionParticipationAction::Control,
        )?;
        if let Some(expected) = expected_revision {
            if agent_owner::revision(&tx, agent_owner::AgentKey::new(session, &binding.branch_id))?
                != expected
            {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        if let Some(turn) = turn {
            let exists: bool = db(tx.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM runs
                    WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3
                 )",
                params![session, branch, turn],
                |row| row.get(0),
            ))?;
            if !exists {
                return Err(Error::Denied("Turn subscription source is unavailable"));
            }
        }
        let source = source_ref(&binding, turn);
        if !crate::event_source::legacy_delivery_admission_open(&tx, &source)? && !rules.is_empty()
        {
            return Err(Error::Denied(
                "legacy Job Event subscription admission is closed after DL-200 cutover",
            ));
        }
        let existing = row(&tx, &source)?;
        if existing.is_none() && rules.is_empty() {
            db(tx.commit())?;
            return Ok((
                source,
                SubscriptionUpdate {
                    generation: 0,
                    changed: false,
                    active: false,
                },
            ));
        }
        let mut state = match existing {
            Some(state) => state,
            None => initial_state(&tx, &binding, turn)?,
        };
        if state.settled && !rules.is_empty() {
            return Err(Error::Conflict(
                "Agent Job subscription source is already settled",
            ));
        }
        if state.book.generation_for(recipient_ref).is_none()
            && !rules.is_empty()
            && state.book.subscription_count() >= capacity
        {
            return Err(Error::Limit("Agent Job subscription capacity exhausted"));
        }
        let update = state
            .book
            .replace(recipient_ref, recipient_authority_ref, rules)
            .map_err(Error::Denied)?;
        if update.changed {
            save(&tx, &binding, turn, &state)?;
            audit(
                &tx,
                session,
                actor,
                "agent.job.subscription",
                serde_json::json!({
                    "source_ref": source,
                    "recipient_ref": recipient_ref,
                    "generation": update.generation,
                    "active": update.active,
                }),
            )?;
            agent_owner::changed(&tx, agent_owner::AgentKey::new(session, &binding.branch_id))?;
        }
        db(tx.commit())?;
        Ok((source, update))
    }

    #[cfg(test)]
    fn pending_agent_job_events(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Vec<JobEventDelivery>> {
        let connection = self.connection()?;
        let binding = agent_binding_in(&connection, actor, session, branch)?;
        let root = binding.canonical_ref();
        let mut query = db(connection.prepare(
            "SELECT source_ref,pending_deliveries_json
             FROM agent_job_event_sources
             WHERE session_id=?1 AND branch_id=?2 AND pending_deliveries_json<>'[]'
             ORDER BY CASE WHEN source_ref=?3 THEN 0 ELSE 1 END, source_ref",
        ))?;
        let rows = db(query.query_map(params![session, branch, root], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (source, encoded) = db(row)?;
            let deliveries: Vec<JobEventDelivery> = serde_json::from_str(&encoded)
                .map_err(|_| Error::Storage("cannot decode pending Agent Job events"))?;
            for delivery in deliveries {
                delivery.validate().map_err(Error::Storage)?;
                if delivery.source_ref != source {
                    return Err(Error::Storage(
                        "pending Agent Job event belongs to another source",
                    ));
                }
                out.push(delivery);
            }
        }
        Ok(out)
    }

    #[cfg(test)]
    fn ack_agent_job_event(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        delivery: &JobEventDelivery,
    ) -> Result<()> {
        delivery.validate().map_err(Error::Denied)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let binding = agent_binding_in(&tx, actor, session, branch)?;
        let root = binding.canonical_ref();
        if delivery.source_ref != root
            && !delivery
                .source_ref
                .strip_prefix(&format!("{root}/t:"))
                .is_some_and(|turn| {
                    turn.parse::<u64>()
                        .ok()
                        .is_some_and(|value| value != 0 && value.to_string() == turn)
                })
        {
            return Err(Error::Denied(
                "Agent Job event ACK belongs to another source",
            ));
        }
        let Some(mut state) = row(&tx, &delivery.source_ref)? else {
            db(tx.commit())?;
            return Ok(());
        };
        let before = state.pending.len();
        state.pending.retain(|candidate| candidate != delivery);
        if state.pending.len() != before {
            let turn = delivery
                .source_ref
                .strip_prefix(&format!("{root}/t:"))
                .and_then(|value| value.parse::<u64>().ok());
            save(&tx, &binding, turn, &state)?;
        }
        db(tx.commit())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        Agent, AgentOptions, CompletionFuture, DeltaSink, EventTypeRegistry, Message, Outcome,
        Provider, Turn, TurnJournal, TurnStart,
    };
    use aw_store_api::SessionBinding;
    use aw_tools::job_event::{EventRule, JobWakeMode};
    use sha2::{Digest as _, Sha256};
    use std::{path::PathBuf, sync::Arc};

    struct UnusedProvider;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct TypedFixtureEvent {
        value: u64,
    }

    impl Provider for UnusedProvider {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("unused provider")) })
        }
    }

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[tokio::test]
    async fn attached_turn_commits_root_and_exact_turn_events_until_exact_ack() {
        let store = SessionStore::in_memory().unwrap();
        {
            // This regression intentionally exercises the pre-v54 legacy owner
            // before verifying the v44 -> ... -> v54 migration at the end.
            // Keep the current-schema tables present but run legacy admission
            // under the exact prior schema epoch.
            let connection = store.connection().unwrap();
            connection
                .execute_batch(
                    "UPDATE store_meta SET value='53' WHERE key='schema_epoch';
                     UPDATE schema_meta
                        SET schema_epoch=53,activation_epoch=53,migration_phase='ready'
                        WHERE singleton=1;
                     UPDATE migration_lease
                        SET holder_client_id=NULL,current_epoch=53,target_epoch=NULL,
                            lease_expires_at=NULL
                        WHERE singleton=1;
                     PRAGMA user_version=53;",
                )
                .unwrap();
        }
        let agent = Agent::builder(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        )
        .build()
        .unwrap();
        let actor = agent.actor().clone();
        let identity = agent.default_identity().unwrap();
        let (session, branch) = store.create(&actor, "events", binding()).unwrap();
        let (_, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        journal
            .begin(TurnStart {
                turn_id: 1,
                prompt: "event source".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();

        let recipient = "/d:0/i:0/p:0/a:99";
        let authority = "jwa_durable_fixture";
        let root_rules =
            EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)]).unwrap();
        let (root, root_update) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                None,
                recipient,
                authority,
                root_rules,
                8,
            )
            .unwrap();
        assert_eq!(root_update.generation, 1);
        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let (_, unchanged) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                Some(revision),
                recipient,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)])
                    .unwrap(),
                8,
            )
            .unwrap();
        assert!(!unchanged.changed);
        assert_eq!(unchanged.generation, root_update.generation);
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            revision,
            "idempotent subscription replacement must not advance Agent revision"
        );

        let turn_rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Queue),
        ])
        .unwrap();
        let (turn_ref, turn_update) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                Some(1),
                None,
                recipient,
                authority,
                turn_rules,
                8,
            )
            .unwrap();
        assert_eq!(turn_ref, format!("{root}/t:1"));
        assert_eq!(turn_update.generation, 1);
        assert!(store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap()
            .is_empty());

        let root_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&root, "result")
                .unwrap()
                .into_string();
        let root_subject_prefix = root_subject
            .strip_suffix(".e:result")
            .expect("concrete Event subject has final event token");
        let read_pattern = format!("{root_subject_prefix}.>");
        let project_subject_prefix = root_subject_prefix
            .rsplit_once(".a:")
            .expect("Agent Event subject has final Agent token")
            .0;
        let project_pattern = format!("{project_subject_prefix}.a:*.>");
        let subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(subscription.enabled);
        assert!(subscription.changed);
        assert_eq!(subscription.generation, Some(1));
        assert_eq!(
            subscription.state,
            Some(crate::EventSubscriptionState::Active)
        );
        let subscription_floor = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT baseline_position,scan_position,created_at,updated_at
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(subscription_floor.0, subscription_floor.1);
        let unchanged_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(!unchanged_subscription.changed);
        assert_eq!(unchanged_subscription.generation, Some(1));
        let unchanged_floor = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT baseline_position,scan_position,created_at,updated_at
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(
            unchanged_floor, subscription_floor,
            "active enabled=true must be a zero-write no-op"
        );
        let listed_subscriptions = store
            .events_subscriptions_list(&actor, &root, None, 16)
            .unwrap();
        assert_eq!(listed_subscriptions.len(), 1);
        assert_eq!(listed_subscriptions[0].subject, project_pattern);
        assert_eq!(listed_subscriptions[0].generation, 1);
        assert_eq!(
            listed_subscriptions[0].state,
            crate::EventSubscriptionState::Active
        );
        let public_subscription = serde_json::to_string(&listed_subscriptions[0]).unwrap();
        assert!(!public_subscription.contains("baseline"));
        assert!(!public_subscription.contains("scan_position"));
        assert!(!public_subscription.contains("placement_token"));

        let (event_target, event_target_branch) =
            store.create(&actor, "event target", binding()).unwrap();
        let event_target_ref = {
            let connection = store.connection().unwrap();
            crate::agent_owner::canonical_ref(
                &connection,
                crate::agent_owner::AgentKey::new(&event_target.id, &event_target_branch.id),
            )
            .unwrap()
        };
        let target_legacy_recipient = "/d:0/i:0/p:0/a:100";
        let (_, target_legacy) = store
            .replace_agent_job_subscription(
                &actor,
                &event_target.id,
                &event_target_branch.id,
                None,
                None,
                target_legacy_recipient,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)])
                    .unwrap(),
                8,
            )
            .unwrap();
        assert!(target_legacy.changed);

        let target_subscription = store
            .events_subscribe(&actor, &read_pattern, &event_target_ref, true)
            .unwrap();
        assert!(target_subscription.changed);
        assert_eq!(target_subscription.generation, Some(1));
        let event_target_rev_before = store
            .agent_public_revision(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();

        let owner_project_cursor = match store
            .events_read_page(&actor, &project_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected Project Event cursor outcome: {other:?}"),
        };
        let owner_cursor = match store
            .events_read_page(&actor, &read_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected owner Event cursor outcome: {other:?}"),
        };
        let owner_wait = {
            let store = store.clone();
            let actor = actor.clone();
            let read_pattern = read_pattern.clone();
            let cursor = owner_cursor.clone();
            tokio::spawn(async move {
                store
                    .events_read(
                        &actor,
                        &read_pattern,
                        crate::EventReadAfter::Checkpoint(cursor),
                        16,
                        5_000,
                    )
                    .await
            })
        };
        tokio::task::yield_now().await;
        assert!(
            !owner_wait.is_finished(),
            "empty Event wait must remain pending before publication"
        );

        let observer = PrincipalId::new("internal:fixture:event-observer").unwrap();
        let observer_ref = {
            let connection = store.connection().unwrap();
            let observer_user = crate::ensure_user_for_principal(&connection, &observer).unwrap();
            let domain = root
                .strip_prefix("/d:")
                .and_then(|value| value.split('/').next())
                .expect("canonical Agent ref has Domain");
            format!("/d:{domain}/i:{observer_user}")
        };
        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                revision,
            )
            .unwrap();
        let grant = match owner_wait.await.unwrap().unwrap() {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected owner Event wait outcome: {other:?}"),
        };
        assert_eq!(grant.events.len(), 1);
        assert_eq!(
            grant.events[0].data,
            Some(serde_json::json!({"aspect":"access"}))
        );
        assert_eq!(grant.events[0].event_rev, 1);
        assert_eq!(grant.events[0].turn, None);
        assert!(matches!(
            store.events_read_page(&observer, &project_pattern, crate::EventReadAfter::Now, 16,),
            Err(Error::Denied(_))
        ));
        let observer_cursor = match store
            .events_read_page(&observer, &read_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected observer Event cursor outcome: {other:?}"),
        };

        journal
            .finish(Turn {
                id: 1,
                prompt: "event source".into(),
                answer: "done".into(),
                model: identity.model.clone(),
                profile: identity.account_id.clone(),
                outcome: Outcome::Completed,
                meta: None,
                error: None,
                actor: Some(actor.clone()),
                tool_records: Vec::new(),
                invocations: Vec::new(),
                context_messages: Vec::new(),
                needs_reconciliation: false,
            })
            .await
            .unwrap();

        let pending = store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap();
        assert_eq!(pending.len(), 3);
        let root_result = pending
            .iter()
            .find(|delivery| delivery.source_ref == root)
            .unwrap();
        assert_eq!(root_result.event, JobEventKind::Result);
        assert_eq!(root_result.event_rev, 2);

        let turn_events = pending
            .iter()
            .filter(|delivery| delivery.source_ref == turn_ref)
            .collect::<Vec<_>>();
        assert_eq!(turn_events.len(), 2);
        assert_eq!(turn_events[0].event_rev, turn_events[1].event_rev);
        assert_eq!(turn_events[0].event_rev, 1);
        assert!(turn_events
            .iter()
            .any(|delivery| delivery.event == JobEventKind::Result));
        assert!(turn_events
            .iter()
            .any(|delivery| delivery.event == JobEventKind::Settled));

        {
            let connection = store.connection().unwrap();
            for (source, next) in [(&root, 3), (&turn_ref, 2)] {
                assert_eq!(
                    crate::event_source::next_event_revision(&connection, source).unwrap(),
                    next,
                    "legacy and DL-200 source revisions must stay aligned"
                );
            }
            let mut query = connection
                .prepare(
                    "SELECT p.source_ref,p.subject,p.event_rev,p.event_id,
                            json_extract(c.payload_json,'$._aw_dl200_event.actor'),
                            json_extract(c.payload_json,'$._aw_dl200_event.turn')
                     FROM event_projection_index p
                     JOIN commit_log c ON c.seq=p.commit_position
                     WHERE p.source_ref IN (?1,?2) AND p.event_name IN ('result','settled')
                     ORDER BY p.commit_position",
                )
                .unwrap();
            let projected = query
                .query_map(params![&root, &turn_ref], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, u64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, u64>(5)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(projected.len(), 3);
            let root_subject =
                aw_tools::event_subject::EventSubject::from_resource_ref(&root, "result")
                    .unwrap()
                    .into_string();
            assert_eq!(
                projected
                    .iter()
                    .filter(|event| event.0 == root)
                    .map(|event| (event.1.clone(), event.2))
                    .collect::<Vec<_>>(),
                vec![(root_subject, 2)]
            );
            let turn_projected = projected
                .iter()
                .filter(|event| event.0 == turn_ref)
                .collect::<Vec<_>>();
            assert_eq!(turn_projected.len(), 2);
            assert!(turn_projected.iter().all(|event| event.2 == 1));
            assert!(turn_projected.iter().all(|event| !event.3.is_empty()));
            assert!(projected.iter().all(|event| event.4 == actor.as_str()));
            assert!(projected.iter().all(|event| event.5 == 1));
        }

        let project_page = match store
            .events_read_page(
                &actor,
                &project_pattern,
                crate::EventReadAfter::Checkpoint(owner_project_cursor),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected Project Event read outcome: {other:?}"),
        };
        // A lost wait response leaves the input checkpoint reusable, even from another caller task.
        let replayed = store
            .events_read_page(
                &actor,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(owner_cursor),
                16,
            )
            .unwrap();
        let crate::EventReadOutcome::Page(replayed) = replayed else {
            panic!("expected replayed page")
        };
        assert_eq!(replayed.events, project_page.events);
        assert_eq!(replayed.events.len(), 4);
        assert_eq!(replayed.events[0], grant.events[0]);
        let turn_results = &replayed.events[1..];
        assert_eq!(turn_results[0].event_rev, 2);
        assert!(turn_results[1..].iter().all(|event| event.event_rev == 1));
        assert!(turn_results
            .iter()
            .all(|event| event.actor.as_deref() == Some(actor.as_str())));
        assert!(turn_results.iter().all(|event| event.turn == Some(1)));
        assert!(turn_results.iter().all(|event| event.causal_hop == 0));
        assert_eq!(
            turn_results
                .iter()
                .map(|event| event.subject.as_str())
                .collect::<Vec<_>>(),
            vec![
                root_subject.as_str(),
                aw_tools::event_subject::EventSubject::from_resource_ref(&turn_ref, "result")
                    .unwrap()
                    .as_str(),
                aw_tools::event_subject::EventSubject::from_resource_ref(&turn_ref, "settled")
                    .unwrap()
                    .as_str(),
            ]
        );
        let owner_empty = match store
            .events_read(
                &actor,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(replayed.next),
                16,
                1,
            )
            .await
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected timed owner Event read outcome: {other:?}"),
        };
        assert!(owner_empty.events.is_empty());

        let delivered = store
            .deliver_current_event_for_test(&event_target_ref, &read_pattern, 16)
            .unwrap();
        assert_eq!(delivered.accepted, 4);
        assert_eq!(delivered.deduplicated, 0);
        assert_eq!(delivered.skipped, 0);
        assert!(!delivered.blocked);
        assert!(!delivered.lagged);
        assert_eq!(
            store
                .agent_public_revision(&actor, &event_target.id, &event_target_branch.id)
                .unwrap(),
            event_target_rev_before + 4,
            "each newly accepted EventInput is one factual Agent input"
        );
        let self_delivery = store
            .deliver_current_event_for_test(&root, &project_pattern, 16)
            .unwrap();
        assert_eq!(self_delivery.accepted, 0);
        assert_eq!(self_delivery.deduplicated, 0);
        assert_eq!(self_delivery.skipped, 4);
        assert!(!self_delivery.blocked);
        assert!(!self_delivery.lagged);
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_inputs WHERE recipient_ref=?1",
                        [&event_target_ref],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                4
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_inputs WHERE recipient_ref=?1",
                        [&root],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                0,
                "self-delivery must advance privately without creating EventInput"
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM event_causal_roots_current
                         WHERE accepted_event_input_count=1 AND state='active'",
                        [],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                4,
                "fresh source Events use their immutable Event IDs as causal roots"
            );
        }
        let drained_delivery = store
            .deliver_current_event_for_test(&event_target_ref, &read_pattern, 16)
            .unwrap();
        assert_eq!(drained_delivery.accepted, 0);
        assert_eq!(drained_delivery.deduplicated, 0);
        assert_eq!(
            drained_delivery.through, delivered.through,
            "drained delivery must preserve private progress"
        );

        assert_eq!(delivered.ready_inputs.len(), 4);
        let bound_input = delivered.ready_inputs[0].clone();
        let (bound_root, bound_manifest) = {
            let connection = store.connection().unwrap();
            let (event_id, causal_root, hop, manifest): (String, String, u64, String) = connection
                .query_row(
                    "SELECT event_id,causal_root,causal_hop,disclosure_manifest
                     FROM agent_event_inputs WHERE delivery_id=?1",
                    [&bound_input],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(event_id, grant.events[0].id);
            assert_eq!(event_id, causal_root);
            assert_eq!(hop, 0);
            assert_eq!(manifest.len(), 64);
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_input_audience
                         WHERE delivery_id=?1",
                        [&bound_input],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                1
            );
            assert!(matches!(
                crate::history_owner::authorize_event_manifest_reader(
                    &connection,
                    &actor,
                    &manifest,
                )
                .unwrap(),
                crate::history_owner::DisclosureAuthorization::Allow { .. }
            ));
            (causal_root, manifest)
        };
        let event_types = EventTypeRegistry::new();
        let typed_key = event_types
            .register::<TypedFixtureEvent>("fixture", "decision_accepted", 1)
            .unwrap();
        let event_types_reader = event_types.reader().unwrap();
        let target_subject = aw_tools::event_subject::EventSubject::from_resource_ref(
            &event_target_ref,
            "#model_ready",
        )
        .unwrap();
        let target_pattern = format!(
            "{}.>",
            target_subject
                .as_str()
                .strip_suffix(".e:#model_ready")
                .expect("custom Event has final Event token")
        );
        let target_cursor = match store
            .events_read_page(&actor, &target_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected target Event cursor outcome: {other:?}"),
        };

        let (_, target_journal) = store
            .activate(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();
        target_journal
            .bind_event_input(bound_input.clone())
            .unwrap();
        target_journal
            .begin(TurnStart {
                turn_id: 1,
                prompt: "event input turn".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();
        let raw_model = target_journal
            .publish_model_event(
                1,
                "#model_ready",
                Some(&serde_json::json!({"kind":"generic"})),
            )
            .unwrap();
        match raw_model {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.turn, Some(1));
                assert_eq!(event.causal_root.as_deref(), Some(bound_root.as_str()));
                assert_eq!(event.causal_hop, 1);
                assert!(event.schema.is_none());
            }
            other => panic!("unexpected generic model Event outcome: {other:?}"),
        }
        let typed_model = target_journal
            .publish_typed_event(
                1,
                &event_types_reader,
                &typed_key,
                &TypedFixtureEvent { value: 7 },
            )
            .unwrap();
        match typed_model {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.turn, Some(1));
                assert_eq!(event.causal_root.as_deref(), Some(bound_root.as_str()));
                assert_eq!(event.causal_hop, 1);
                assert_eq!(event.schema.as_ref(), Some(&typed_key.schema()));
            }
            other => panic!("unexpected typed model Event outcome: {other:?}"),
        }
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row(
                        "SELECT published_count FROM event_custom_turn_counts
                         WHERE session_id=?1 AND branch_id=?2 AND turn_id=1",
                        params![&event_target.id, &event_target_branch.id],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                2
            );
        }

        target_journal
            .finish(Turn {
                id: 1,
                prompt: "event input turn".into(),
                answer: "causal done".into(),
                model: identity.model.clone(),
                profile: identity.account_id.clone(),
                outcome: Outcome::Completed,
                meta: None,
                error: None,
                actor: Some(actor.clone()),
                tool_records: Vec::new(),
                invocations: Vec::new(),
                context_messages: Vec::new(),
                needs_reconciliation: false,
            })
            .await
            .unwrap();

        let typed_subject = aw_tools::event_subject::EventSubject::from_resource_ref(
            &event_target_ref,
            typed_key.event(),
        )
        .unwrap();
        let raw_same_subject = store
            .events_publish(
                &actor,
                &event_target_ref,
                typed_key.event(),
                Some(&serde_json::json!({"value":9})),
            )
            .unwrap();
        match raw_same_subject {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.subject, typed_subject.as_str());
                assert!(event.turn.is_none());
                assert!(event.causal_root.is_none());
                assert_eq!(event.causal_hop, 0);
                assert!(event.schema.is_none());
            }
            other => panic!("unexpected raw same-subject Event outcome: {other:?}"),
        }

        let target_page = match store
            .events_read_page(
                &actor,
                &target_pattern,
                crate::EventReadAfter::Checkpoint(target_cursor),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected target Event read outcome: {other:?}"),
        };
        assert_eq!(target_page.events.len(), 6);
        let same_subject = target_page
            .events
            .iter()
            .filter(|event| event.subject == typed_subject.as_str())
            .collect::<Vec<_>>();
        assert_eq!(same_subject.len(), 2);
        let typed = same_subject
            .iter()
            .find(|event| event.schema.is_some())
            .expect("typed Event must retain schema identity");
        assert_eq!(
            event_types_reader
                .decode(&typed_key, typed.schema.as_ref(), typed.data.as_ref())
                .unwrap(),
            TypedFixtureEvent { value: 7 }
        );
        let generic = same_subject
            .iter()
            .find(|event| event.schema.is_none())
            .expect("raw same-subject Event remains generic");
        assert!(event_types_reader
            .decode(&typed_key, generic.schema.as_ref(), generic.data.as_ref())
            .is_err());
        let target_legacy_pending = store
            .pending_agent_job_events(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();
        assert_eq!(target_legacy_pending.len(), 1);
        assert_eq!(target_legacy_pending[0].event, JobEventKind::Result);
        assert_eq!(
            target_legacy_pending[0].event_rev, 3,
            "two custom revisions must advance legacy bookkeeping without creating legacy custom deliveries"
        );

        {
            let connection = store.connection().unwrap();
            let (delivery, run_root, parent_hop): (String, String, u64) = connection
                .query_row(
                    "SELECT event_input_delivery_id,event_causal_root,event_causal_parent_hop
                     FROM runs
                     WHERE session_id=?1 AND branch_id=?2 AND turn_id=1",
                    params![&event_target.id, &event_target_branch.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
            assert_eq!(delivery, bound_input);
            assert_eq!(run_root, bound_root);
            assert_eq!(parent_hop, 0);

            let target_turn_ref = format!("{event_target_ref}/t:1");
            let mut query = connection
                .prepare(
                    "SELECT c.payload_json
                     FROM event_projection_index p
                     JOIN commit_log c ON c.seq=p.commit_position
                     WHERE p.source_ref IN (?1,?2)
                       AND p.event_name IN ('result','settled')
                     ORDER BY p.commit_position",
                )
                .unwrap();
            let payloads = query
                .query_map(params![&event_target_ref, &target_turn_ref], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(payloads.len(), 3);
            assert_eq!(
                connection
                    .query_row(
                        "SELECT max_event_hop FROM event_causal_roots_current WHERE root_id=?1",
                        [&bound_root],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                1,
                "causal safety projection tracks descendant Event generation"
            );
            for encoded in payloads {
                let payload: serde_json::Value = serde_json::from_str(&encoded).unwrap();
                let marker = payload
                    .get(crate::event_projection::EVENT_MARKER)
                    .and_then(serde_json::Value::as_object)
                    .unwrap();
                assert_eq!(
                    marker
                        .get("causal_root")
                        .and_then(serde_json::Value::as_str),
                    Some(bound_root.as_str())
                );
                assert_eq!(
                    marker.get("causal_hop").and_then(serde_json::Value::as_u64),
                    Some(1)
                );
            }
        }

        let disabled_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, false)
            .unwrap();
        assert!(!disabled_subscription.enabled);
        assert!(disabled_subscription.changed);
        assert_eq!(disabled_subscription.generation, Some(1));
        let reenabled_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(reenabled_subscription.enabled);
        assert!(reenabled_subscription.changed);
        assert_eq!(reenabled_subscription.generation, Some(2));
        let rebaseline = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT generation,baseline_position,scan_position,state
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, u64>(2)?,
                            row.get::<_, String>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(rebaseline.0, 2);
        assert_eq!(rebaseline.1, rebaseline.2);
        assert!(rebaseline.1 > subscription_floor.0);
        assert_eq!(rebaseline.3, "active");

        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let revoked_revision = store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                None,
                revision,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                crate::history_owner::authorize_event_manifest_reader(
                    &connection,
                    &observer,
                    &bound_manifest,
                )
                .unwrap(),
                crate::history_owner::DisclosureAuthorization::Deny,
                "retained EventInput history must keep the source Agent disclosure dependency"
            );
        }
        let hidden_page = match store
            .events_read_page(
                &observer,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(observer_cursor.clone()),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected hidden observer Event read outcome: {other:?}"),
        };
        assert!(hidden_page.events.is_empty());
        store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                revoked_revision,
            )
            .unwrap();
        let regained_page = match store
            .events_read_page(
                &observer,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(hidden_page.next),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected regained observer Event read outcome: {other:?}"),
        };
        // Only the regrant is new. Previously skipped Events stay skipped.
        assert_eq!(regained_page.events.len(), 1);
        assert_eq!(regained_page.events[0].event_rev, 4);
        assert_eq!(regained_page.events[0].data, grant.events[0].data);

        store
            .ack_agent_job_event(&actor, &session.id, &branch.id, root_result)
            .unwrap();
        assert_eq!(
            store
                .pending_agent_job_events(&actor, &session.id, &branch.id)
                .unwrap()
                .len(),
            2
        );

        let before_retire = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let mut connection = store.connection().unwrap();
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        assert_eq!(retire_legacy_recipient(&tx, recipient).unwrap(), 2);
        tx.commit().unwrap();
        drop(connection);
        assert!(store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            before_retire + 1,
            "retiring one receiver across root+Turn sources advances the source Agent once"
        );
        let (_, already_retired) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                None,
                recipient,
                authority,
                EventRuleSet::default(),
                8,
            )
            .unwrap();
        assert!(!already_retired.changed);

        let closing = store.agent_request_close(&actor, &root, None).unwrap();
        assert_eq!(closing.lifecycle, crate::AgentLifecycle::Closing);
        let close_disabled = store
            .events_subscribe(&actor, &project_pattern, &root, false)
            .unwrap();
        assert!(!close_disabled.enabled);
        assert!(!close_disabled.changed);
        assert_eq!(close_disabled.generation, Some(2));
        assert!(store
            .events_subscriptions_list(&actor, &root, None, 16)
            .unwrap()
            .is_empty());

        let mut connection = store.connection().unwrap();
        let commit_count: u64 = connection
            .query_row("SELECT count(*) FROM commit_log", [], |row| row.get(0))
            .unwrap();
        connection
            .execute_batch(
                "DROP TABLE legacy_event_input_compat_audience;
                 DROP TABLE legacy_event_input_compat;
                 DROP TABLE event_legacy_input_compat;
                 DROP TABLE event_legacy_subscription_compat;
                 DROP TABLE event_one_shot_subscriptions;
                 DROP TABLE event_handler_receipts_current;
                 DROP TABLE event_handler_cursors_current;
                 DROP TABLE event_custom_turn_counts;
                 DROP TABLE agent_event_input_audience;
                 DROP TABLE event_causal_attention;
                 DROP INDEX runs_event_input_delivery;
                 ALTER TABLE runs DROP COLUMN event_input_delivery_id;
                 ALTER TABLE runs DROP COLUMN event_causal_root;
                 ALTER TABLE runs DROP COLUMN event_causal_parent_hop;
                 DROP TABLE agent_event_inputs;
                 DROP TABLE event_causal_roots_current;
                 DROP TABLE event_subscriptions_current;
                 DROP TABLE IF EXISTS event_read_cursors_current;
                 DROP TABLE event_sources_current;
                 UPDATE store_meta SET value='44' WHERE key='schema_epoch';
                 UPDATE schema_meta
                    SET schema_epoch=44,activation_epoch=44,migration_phase='ready'
                    WHERE singleton=1;
                 UPDATE migration_lease
                    SET holder_client_id=NULL,current_epoch=44,target_epoch=NULL,lease_expires_at=NULL
                    WHERE singleton=1;
                 PRAGMA user_version=44;",
            )
            .unwrap();
        crate::migrate_event_sources(&mut connection).unwrap();
        crate::migrate_event_read_cursors(&mut connection).unwrap();
        crate::migrate_event_read_placement(&mut connection).unwrap();
        crate::migrate_event_subscriptions(&mut connection).unwrap();
        crate::migrate_event_inputs(&mut connection).unwrap();
        crate::migrate_event_disclosure_causal(&mut connection).unwrap();
        crate::migrate_custom_events(&mut connection).unwrap();
        crate::migrate_event_handlers(&mut connection).unwrap();
        crate::migrate_event_universe_placement(&mut connection).unwrap();
        crate::migrate_event_delivery_cutover(&mut connection).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            54
        );
        // Root: grant, Result, revoke, regrant, closing. Turn: Result + Settled together.
        for (source, next) in [(&root, 6), (&turn_ref, 2)] {
            assert_eq!(
                crate::event_source::next_event_revision(&connection, source).unwrap(),
                next,
                "v44 -> v45 migration must recover the first unissued source revision"
            );
            assert_eq!(
                crate::event_source::delivery_cutover_revision(&connection, source).unwrap(),
                Some(next),
                "v54 must persist the exact first revision owned by DL-200 delivery"
            );
        }
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM commit_log", [], |row| row
                    .get::<_, u64>(0))
                .unwrap(),
            commit_count,
            "source-state migration must not rewrite immutable Event history"
        );
    }

    #[tokio::test]
    async fn v54_cutover_bridges_pending_once_and_fences_legacy_delivery_owner() {
        check_v54_cutover(true).await;
    }

    #[tokio::test]
    async fn v54_cutover_coalesces_identical_native_and_translated_input_keys() {
        check_v54_cutover(false).await;
    }

    async fn check_v54_cutover(rearm: bool) {
        let temp = crate::harness_binding::tests::PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (source_session, source_branch) =
            store.create(&actor, "cutover source", binding()).unwrap();
        let (recipient_session, recipient_branch) = store
            .create(&actor, "cutover recipient", binding())
            .unwrap();

        let (source_ref, recipient_ref) = {
            let connection = store.connection().unwrap();
            let source =
                agent_binding_in(&connection, &actor, &source_session.id, &source_branch.id)
                    .unwrap();
            let recipient = agent_binding_in(
                &connection,
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
            )
            .unwrap();
            (source.canonical_ref(), recipient.canonical_ref())
        };
        assert_ne!(source_ref, recipient_ref);

        let access = store
            .authorize_agent_access(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                SessionParticipationAction::Control,
            )
            .unwrap();
        let authority = "jwa_cutover_fixture";
        store
            .store_agent_job_wake_admission(AgentJobWakeAdmission {
                recipient_ref: recipient_ref.clone(),
                actor: actor.as_str().to_owned(),
                authority_ref: authority.into(),
                session_id: recipient_session.id.clone(),
                membership_epoch: access.grant_revision,
                audience_epoch: access.acl_revision,
                owner: access.owner,
                access_generation: access.access_generation,
                tool_name: "jobs_subscribe".into(),
                source_kind: "host".into(),
                source_id: "cutover-fixture".into(),
                source_epoch: 1,
                execution_site: "local".into(),
                visible: false,
                registry_revision: None,
                authority_revision: 1,
                effect: "control".into(),
            })
            .unwrap();

        // Seed one factual already-accepted legacy qi_* Input. Migration must
        // attach disclosure compatibility without replacing this identity.
        let queue_id = {
            let mut hash = Sha256::new();
            hash.update(b"aw-job-event-continuation-v1\0");
            for part in [
                source_ref.as_bytes(),
                &1u64.to_be_bytes(),
                recipient_ref.as_bytes(),
                &1u64.to_be_bytes(),
                JobWakeMode::Queue.as_str().as_bytes(),
            ] {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part);
            }
            format!("jc_{:x}", hash.finalize())
        };
        let input_id = crate::queued_input_request_id(&recipient_session.id, &queue_id);
        let payload = format!("job event source={} rev=1", source_ref);
        let writer_epoch = {
            let connection = store.connection().unwrap();
            crate::workspace_writer::workspace_writer_for_session(
                &connection,
                &recipient_session.id,
            )
            .unwrap()
            .writer_epoch
        };
        let receiver = "r1g1a2g1";
        // Represent the older writer's ciphertext and Pending/Claimed facts
        // directly; current admission no longer creates an unreserved jc_ ID.
        let custody = crate::actor_queue::mint_prepared_queue_custody(
            &recipient_session.id,
            &queue_id,
            &payload,
        )
        .unwrap();
        custody
            .write(&store.local_secret_store().unwrap(), &payload)
            .unwrap();
        let mut claimed = crate::ActorQueueFact {
            request: crate::ActorQueueRequest {
                request_id: queue_id,
                session_id: recipient_session.id.clone(),
                branch_id: recipient_branch.id.clone(),
                recipient_site: "local".into(),
                sender: format!("job-event:{:x}", Sha256::digest(source_ref.as_bytes())),
                message_id: 1,
                writer_epoch,
                target: crate::QueueTarget::Auto,
                priority: 0,
            },
            state: crate::QueueState::Pending,
            revision: 1,
            payload_sha256: custody.payload_sha256,
            payload_ref: custody.payload_ref,
            claim: None,
            note: None,
        };
        let record_legacy = |fact: &crate::ActorQueueFact| {
            audit(
                &store.connection().unwrap(),
                &recipient_session.id,
                &actor,
                crate::actor_queue::ACTION,
                serde_json::to_value(fact).unwrap(),
            )
            .unwrap();
        };
        record_legacy(&claimed);
        let process = store.process_identity().unwrap().unwrap();
        claimed.state = crate::QueueState::Claimed;
        claimed.revision += 1;
        claimed.claim = Some(crate::QueueClaim {
            recipient_actor: receiver.into(),
            writer_epoch,
            message_id: 1,
            turn_id: recipient_session.next_turn,
            owner_process_id: Some(process.process_id),
            owner_store_generation: Some(process.store_generation),
        });
        record_legacy(&claimed);
        let claim = claimed.claim.as_ref().unwrap();
        let input = crate::ActorInputAdmission {
            request_id: input_id.clone(),
            session_id: recipient_session.id.clone(),
            branch_id: recipient_branch.id.clone(),
            branch_head: recipient_branch.head.clone(),
            branch_revision: recipient_branch.revision,
            writer_epoch,
            turn_id: claim.turn_id,
            sender: receiver.into(),
            target: receiver.into(),
            message_id: claim.message_id,
            payload_sha256: claimed.payload_sha256.clone(),
            priority: 0,
            participant: None,
        };
        store.actor_input_prepare(&actor, input.clone()).unwrap();
        store
            .actor_input_transition(
                &actor,
                &input,
                crate::InputAdmissionState::Prepared,
                crate::InputAdmissionState::Accepted,
            )
            .unwrap();
        let queue_fact = store.actor_queue_ack(&actor, &claimed).unwrap();

        // A user with the Runtime address as a login gains View only later.
        let legacy_viewer = PrincipalId::new(receiver).unwrap();
        let (legacy_viewer_ref, legacy_viewer_handle) = {
            let connection = store.connection().unwrap();
            let handle = crate::ensure_user_for_principal(&connection, &legacy_viewer).unwrap();
            let domain = recipient_ref
                .strip_prefix("/d:")
                .and_then(|value| value.split('/').next())
                .expect("canonical recipient has Domain");
            (format!("/d:{domain}/i:{handle}"), handle)
        };
        let recipient_revision = store
            .agent_public_revision(&actor, &recipient_session.id, &recipient_branch.id)
            .unwrap();
        store
            .agent_access_set(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                &legacy_viewer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    manage: true,
                    ..Default::default()
                }),
                recipient_revision,
            )
            .unwrap();
        let access = store
            .authorize_agent_access(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                SessionParticipationAction::Control,
            )
            .unwrap();
        store
            .store_agent_job_wake_admission(AgentJobWakeAdmission {
                recipient_ref: recipient_ref.clone(),
                actor: actor.as_str().to_owned(),
                authority_ref: authority.into(),
                session_id: recipient_session.id.clone(),
                membership_epoch: access.grant_revision,
                audience_epoch: access.acl_revision,
                owner: access.owner,
                access_generation: access.access_generation,
                tool_name: "jobs_subscribe".into(),
                source_kind: "host".into(),
                source_id: "cutover-fixture".into(),
                source_epoch: 1,
                execution_site: "local".into(),
                visible: false,
                registry_revision: None,
                authority_revision: 1,
                effect: "control".into(),
            })
            .unwrap();

        // Recreate an exact v53 pre-cutover store boundary in this focused test.
        {
            let connection = store.connection().unwrap();
            connection
                .execute_batch(
                    "DROP TABLE legacy_event_input_compat_audience;
                     DROP TABLE legacy_event_input_compat;
                     DROP TABLE event_legacy_input_compat;
                     DROP TABLE event_legacy_subscription_compat;
                     UPDATE store_meta SET value='53' WHERE key='schema_epoch';
                     UPDATE schema_meta
                        SET schema_epoch=53,activation_epoch=53,migration_phase='ready'
                        WHERE singleton=1;
                     UPDATE migration_lease
                        SET holder_client_id=NULL,current_epoch=53,target_epoch=NULL,
                            lease_expires_at=NULL
                        WHERE singleton=1;
                     PRAGMA user_version=53;",
                )
                .unwrap();
        }

        let rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Auto),
            EventRule::new(JobEventKind::Attention, JobWakeMode::Steer),
        ])
        .unwrap();
        let (_, update) = store
            .replace_agent_job_subscription(
                &actor,
                &source_session.id,
                &source_branch.id,
                None,
                None,
                &recipient_ref,
                authority,
                rules,
                8,
            )
            .unwrap();
        assert_eq!(update.generation, 1);

        // Leave a native cursor behind pre-cutover Events. Its generation may or may
        // not coincide with the translated Job generation.
        let result_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "result")
                .unwrap()
                .into_string();
        let generic_first = store
            .events_subscribe(&actor, &result_subject, &recipient_ref, true)
            .unwrap();
        assert_eq!(generic_first.generation, Some(1));
        let native_generation = if rearm {
            store
                .events_subscribe(&actor, &result_subject, &recipient_ref, false)
                .unwrap();
            let second = store
                .events_subscribe(&actor, &result_subject, &recipient_ref, true)
                .unwrap();
            assert_eq!(second.generation, Some(2));
            2
        } else {
            1
        };

        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            commit_source(
                &tx,
                &source,
                Source::Agent,
                &[JobEventKind::Result, JobEventKind::Settled],
                None,
                false,
                &actor,
            )
            .unwrap();
            // Rev 1 lost its ACK after queue acceptance. Rev 2 really is pending.
            commit_source(
                &tx,
                &source,
                Source::Agent,
                &[JobEventKind::Result, JobEventKind::Settled],
                None,
                false,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let pending = store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap();
        assert_eq!(pending.len(), 4);
        assert_eq!(pending[0].event_rev, 1);
        assert_eq!(pending[1].event_rev, 1);
        {
            let mut reversed = pending.clone();
            reversed.reverse();
            let connection = store.connection().unwrap();
            connection
                .execute(
                    "UPDATE agent_job_event_sources
                     SET pending_deliveries_json=?1
                     WHERE source_ref=?2",
                    params![serde_json::to_string(&reversed).unwrap(), &source_ref],
                )
                .unwrap();
        }

        // Replacement never removed the old pending JSON. Only the live
        // source book can authorize translation, not that leftover copy.
        let (retired, branch) = store.create(&actor, "retired wake", binding()).unwrap();
        let replace = |rules| {
            store
                .replace_agent_job_subscription(
                    &actor,
                    &retired.id,
                    &branch.id,
                    None,
                    None,
                    &recipient_ref,
                    authority,
                    rules,
                    8,
                )
                .unwrap()
        };
        replace(
            EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)]).unwrap(),
        );
        {
            let mut connection = store.connection().unwrap();
            let tx = connection.transaction().unwrap();
            let source = agent_binding_in(&tx, &actor, &retired.id, &branch.id).unwrap();
            commit_source(
                &tx,
                &source,
                Source::Agent,
                &[JobEventKind::Result],
                None,
                false,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        }
        replace(EventRuleSet::default());
        assert_eq!(
            store
                .pending_agent_job_events(&actor, &retired.id, &branch.id)
                .unwrap()
                .len(),
            1
        );

        // Let the exclusive opener run the real v53 → current migrations.
        drop(store);
        {
            let c = rusqlite::Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            crate::remove_post_v54_fixture_objects(&c);
        }
        let store = SessionStore::open(&temp.0).unwrap();
        #[derive(Debug, PartialEq, Eq)]
        struct CompatInput {
            delivery_id: String,
            source_ref: String,
            event_rev: u64,
            mode: String,
        }
        impl CompatInput {
            fn projection(&self) -> crate::EventReadyInput {
                crate::EventReadyInput {
                    delivery_id: self.delivery_id.clone(),
                    source_ref: self.source_ref.clone(),
                    payload: format!(
                        "job event source={} rev={}",
                        self.source_ref, self.event_rev
                    ),
                }
            }
        }
        let compat_inputs = |store: &SessionStore| {
            let connection = store.connection().unwrap();
            let mut query = connection
                .prepare(
                    "SELECT c.delivery_id,c.source_ref,c.event_rev,c.mode
                     FROM event_legacy_input_compat c
                     JOIN agent_event_inputs i USING(delivery_id)
                     WHERE c.recipient_ref=?1 ORDER BY i.created_at,c.event_rev,c.delivery_id",
                )
                .unwrap();
            let rows = query
                .query_map([&recipient_ref], |r| {
                    Ok(CompatInput {
                        delivery_id: r.get(0)?,
                        source_ref: r.get(1)?,
                        event_rev: r.get(2)?,
                        mode: r.get(3)?,
                    })
                })
                .unwrap();
            rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
        };
        let bridged = compat_inputs(&store);
        assert_eq!(bridged.len(), 1);
        assert_eq!(bridged[0].event_rev, 2);
        drop(store);

        // Restart before ActorQueue projection: no second bridge or new identity.
        let mut store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(compat_inputs(&store), bridged);
        assert!(store
            .translated_event_wake_rules_for_agent(&retired.id, &branch.id, 8)
            .unwrap()
            .is_empty());
        assert!(store
            .pending_agent_job_events(&actor, &retired.id, &branch.id)
            .unwrap()
            .is_empty());
        let drained = store
            .deliver_current_event_for_test(&recipient_ref, &result_subject, 16)
            .unwrap();
        assert_eq!(
            (drained.accepted, drained.deduplicated, drained.skipped),
            (0, 0, 2)
        );
        let connection = store.connection().unwrap();
        assert_eq!(
            crate::event_source::delivery_cutover_revision(&connection, &source_ref).unwrap(),
            Some(3)
        );
        assert!(
            !crate::event_source::legacy_delivery_admission_open(&connection, &source_ref).unwrap()
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM event_legacy_subscription_compat
                     WHERE source_ref=?1 AND recipient_ref=?2",
                    params![&source_ref, &recipient_ref],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap(),
            3
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT shadow_existing FROM event_legacy_subscription_compat
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&recipient_ref, &result_subject],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            1,
            "pre-existing generic exact subscription must retain its own generation/creator"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM agent_event_inputs
                     WHERE recipient_ref=?1",
                    [&recipient_ref],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap(),
            1,
            "same-revision result+settled with effective queue mode bridge once"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT i.subject
                     FROM agent_event_inputs i
                     JOIN event_legacy_input_compat c ON c.delivery_id=i.delivery_id
                     WHERE c.source_ref=?1 AND c.event_rev=2",
                    [&source_ref],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "result")
                .unwrap()
                .into_string(),
            "legacy coalescing must choose one canonical Event independent of pending order"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT source_agent_ref FROM legacy_event_input_compat
                     WHERE input_request_id=?1",
                    [&input_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .unwrap()
                .as_deref(),
            Some(source_ref.as_str())
        );
        let legacy_audience = {
            let mut query = connection
                .prepare(
                    "SELECT principal_kind,principal_handle
                     FROM legacy_event_input_compat_audience
                     WHERE input_request_id=?1
                     ORDER BY principal_kind,principal_handle",
                )
                .unwrap();
            query
                .query_map([&input_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let historical = crate::user_for_principal(&connection, &actor)
            .unwrap()
            .unwrap();
        assert_eq!(legacy_audience, [("user".into(), historical)]);
        assert!(
            !legacy_audience
                .iter()
                .any(|(kind, handle)| kind == "user" && handle == &legacy_viewer_handle),
            "a viewer granted after the factual legacy Input cannot be inferred as historical audience"
        );
        // A union carrying an unrelated, visible source cannot open an
        // incomplete dependency, even to a current viewer of the recipient.
        use crate::history_owner::{self, DisclosureAuthorization};
        let protected =
            history_owner::legacy_protected_input_manifest(&connection, &input_id, None).unwrap();
        let unrelated =
            history_owner::event_input_manifest(&connection, &recipient_ref, Some(&protected))
                .unwrap();
        assert!(matches!(
            history_owner::authorize_event_manifest_reader(&connection, &actor, &unrelated)
                .unwrap(),
            DisclosureAuthorization::Allow { .. }
        ));
        assert_eq!(
            history_owner::authorize_event_manifest_reader(&connection, &legacy_viewer, &unrelated)
                .unwrap(),
            DisclosureAuthorization::Deny,
        );
        let original: String = connection
            .query_row(
                "SELECT manifest_digest FROM legacy_event_input_compat WHERE input_request_id=?1",
                [&input_id],
                |row| row.get(0),
            )
            .unwrap();
        // A recipient's View does not imply View of the original source.
        assert_eq!(
            history_owner::authorize_event_manifest_reader(&connection, &legacy_viewer, &original)
                .unwrap(),
            DisclosureAuthorization::Deny
        );
        // Source Share can cover a new audience only for reconstructed
        // dependencies. A partial manifest still has the frozen user ceiling.
        let delivery = |manifest: &str| {
            history_owner::authorize_event_delivery(
                &connection,
                &actor,
                &source_ref,
                &recipient_ref,
                Some(manifest),
            )
            .unwrap()
        };
        assert!(matches!(
            delivery(&original),
            DisclosureAuthorization::Allow { .. }
        ));
        assert_eq!(delivery(&unrelated), DisclosureAuthorization::Deny);
        let newcomer = PrincipalId::new("internal:fixture:new-viewer").unwrap();
        let handle = crate::ensure_user_for_principal(&connection, &newcomer).unwrap();
        let domain = recipient_ref.split("/i:").next().unwrap();
        let viewer = format!("{domain}/i:{handle}");
        drop(connection);

        // Neither the accepted qi_ nor the bridge has a Turn. Recipient
        // management alone cannot disclose those Inputs to a new viewer.
        let rev = store
            .agent_public_revision(&actor, &recipient_session.id, &recipient_branch.id)
            .unwrap();
        let expand = |manager| {
            store.agent_access_set(
                manager,
                &recipient_session.id,
                &recipient_branch.id,
                &viewer,
                Some(crate::AgentPermissions::VIEW_ONLY),
                rev,
            )
        };
        assert!(matches!(
            expand(&legacy_viewer),
            Err(Error::Denied("Agent permission is not granted"))
        ));
        expand(&actor).expect("the original owner still has source Share");

        assert!(store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap()
            .is_empty());

        // Both scan orders must preserve the same canonical Result, wake
        // custody and causal cost. Reopen between the two independent scans.
        let publish_pair = |store: &SessionStore, last: bool| {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            commit_source(
                &tx,
                &source,
                Source::Agent,
                &[JobEventKind::Result, JobEventKind::Settled],
                last.then_some(1),
                last,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        };
        let settled_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "settled")
                .unwrap()
                .into_string();
        // One translated wake; only a distinct native generation adds an Input.
        let expected = 1 + usize::from(rearm);
        for (rev, first, second) in [
            (3, &result_subject, &settled_subject),
            (4, &settled_subject, &result_subject),
        ] {
            publish_pair(&store, rev == 4);
            let a = store
                .deliver_current_event_for_test(&recipient_ref, first, 16)
                .unwrap();
            drop(store);
            let reopened = SessionStore::open(&temp.0).unwrap();
            let b = reopened
                .deliver_current_event_for_test(&recipient_ref, second, 16)
                .unwrap();
            let (result, settled) = if first == &result_subject {
                (&a, &b)
            } else {
                (&b, &a)
            };
            assert_eq!(a.accepted + b.accepted, expected);
            assert_eq!(a.deduplicated + b.deduplicated, 3 - expected);
            assert_eq!(result.ready_inputs.len(), expected);
            let pending = compat_inputs(&reopened);
            let wake = pending.iter().find(|w| w.event_rev == rev).unwrap();
            assert_eq!(settled.ready_inputs, [wake.delivery_id.clone()]);
            assert!(result.ready_inputs.contains(&wake.delivery_id));
            let (name, rule, generation, cost): (String, String, u64, usize) = reopened
                .connection()
                .unwrap()
                .query_row(
                    "SELECT i.subject,i.subscription_subject,i.subscription_generation,
                            c.accepted_event_input_count
                     FROM agent_event_inputs i
                     JOIN event_causal_roots_current c ON c.root_id=i.causal_root
                     WHERE i.delivery_id=?1",
                    [&wake.delivery_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                (&name, &rule, generation, cost),
                (&result_subject, &result_subject, 1, expected)
            );
            assert!(reopened
                .deliver_current_event_for_test(&recipient_ref, first, 16)
                .unwrap()
                .ready_inputs
                .is_empty());
            store = reopened;
        }
        let mut ready = compat_inputs(&store);
        assert_eq!(ready.len(), 3);
        assert_eq!(ready[0], bridged[0]);
        assert_eq!((ready[1].event_rev, ready[2].event_rev), (3, 4));
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(compat_inputs(&store), ready);

        let frozen_book = {
            let connection = store.connection().unwrap();
            let encoded: String = connection
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources
                     WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get(0),
                )
                .unwrap();
            let book: SourceEventBook = serde_json::from_str(&encoded).unwrap();
            assert_eq!(book.current_event_revision(), 2);
            assert_eq!(
                crate::event_source::next_event_revision(&connection, &source_ref).unwrap(),
                5
            );
            encoded
        };
        assert!(store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap()
            .is_empty());

        store
            .events_publish(
                &actor,
                &source_ref,
                "#after_cutover",
                Some(&serde_json::json!({"cutover":true})),
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let encoded: String = connection
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources
                     WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get(0),
                )
                .unwrap();
            let book: SourceEventBook = serde_json::from_str(&encoded).unwrap();
            assert_eq!(book.current_event_revision(), 2);
            assert_eq!(
                crate::event_source::next_event_revision(&connection, &source_ref).unwrap(),
                6
            );
            assert_eq!(
                crate::event_source::delivery_cutover_revision(&connection, &source_ref).unwrap(),
                Some(3)
            );
        }

        // Retiring a translated rule must not make its wake authority
        // follow a new subscription that happens to use the same subject.
        assert!(
            !store
                .events_subscribe(&actor, &result_subject, &recipient_ref, true)
                .unwrap()
                .changed
        );
        let previous = store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap();
        assert_eq!(previous.len(), 3);
        let result_rule = previous
            .iter()
            .find(|rule| rule.subject == result_subject)
            .unwrap();
        let mut native = Vec::new();
        store
            .reconcile_event_wake(
                &actor,
                result_rule,
                16,
                writer_epoch,
                || Ok(()),
                |input| {
                    native.push(input.delivery_id.clone());
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(native.len(), if rearm { 2 } else { 0 });
        assert!(native
            .iter()
            .all(|id| ready.iter().all(|w| id != &w.delivery_id)));
        let attention = previous
            .iter()
            .find(|r| r.subject.ends_with(".e:attention"))
            .unwrap();
        let window = |store: &SessionStore| {
            store
                .pending_translated_event_wakes(&actor, &recipient_ref, writer_epoch)
                .unwrap()
        };
        let request = |wake: &crate::EventReadyInput| crate::ActorQueueRequest {
            request_id: wake.delivery_id.clone(),
            message_id: 0,
            sender: wake.queue_sender(),
            ..queue_fact.request.clone()
        };
        let enqueue = |store: &SessionStore, wake: &crate::EventReadyInput| {
            store.actor_queue_admit_event_input(&actor, request(wake), &wake.payload)
        };
        let discard = |store: &SessionStore, wake: &crate::EventReadyInput| {
            store
                .actor_queue_delete(
                    &actor,
                    &recipient_session.id,
                    &wake.delivery_id,
                    writer_epoch,
                )
                .unwrap();
        };
        assert!(matches!(
            store.pending_translated_event_wakes(&legacy_viewer, &recipient_ref, writer_epoch),
            Err(Error::Denied(
                "Actor queue metadata belongs to Session owner"
            ))
        ));
        assert!(matches!(
            store.pending_translated_event_wakes(&actor, &recipient_ref, writer_epoch + 1),
            Err(Error::Conflict(_))
        ));
        if rearm {
            let projected = window(&store);
            assert_eq!(
                projected,
                ready
                    .iter()
                    .map(CompatInput::projection)
                    .collect::<Vec<_>>()
            );
            let first = projected.first().unwrap();
            assert!(matches!(
                store.actor_queue_enqueue_minted(&actor, request(first), &first.payload),
                Err(Error::Denied(
                    "EventInput Queue identity requires original projection"
                ))
            ));
            for wake in &projected[1..] {
                assert!(enqueue(&store, wake).unwrap().1);
                discard(&store, wake);
            }
            assert!(enqueue(&store, first).unwrap().1);
            let claim_next = || {
                store.actor_queue_claim_next(
                    &actor,
                    &recipient_session.id,
                    &recipient_branch.id,
                    "local",
                    receiver,
                    writer_epoch,
                )
            };
            assert!(matches!(
                claim_next(),
                Err(Error::Conflict(
                    "unsettled Actor Input forbids queue delivery"
                ))
            ));
            // Inspect the fixture's unstarted legacy Input, never replay it.
            store
                .actor_input_inspect(
                    &actor,
                    &recipient_session.id,
                    &input_id,
                    writer_epoch,
                    "fixture never dispatched the original Input",
                )
                .unwrap();
            store
                .actor_queue_inspect(
                    &actor,
                    &recipient_session.id,
                    &queue_fact.request.request_id,
                    writer_epoch,
                    "original Input inspected",
                )
                .unwrap();
            let claim = claim_next().unwrap().unwrap();
            assert_eq!(claim.fact.request.request_id, first.delivery_id);
            assert_eq!(claim.payload.as_str(), first.payload);
            let receipt = claim.fact.claim.as_ref().unwrap();
            let admitted = crate::ActorInputAdmission {
                request_id: crate::queued_input_request_id(
                    &recipient_session.id,
                    &first.delivery_id,
                ),
                turn_id: receipt.turn_id,
                message_id: receipt.message_id,
                payload_sha256: claim.fact.payload_sha256.clone(),
                ..input.clone()
            };
            use crate::InputAdmissionState::{Accepted, Dispatching, Prepared, Settled};
            store.actor_input_prepare(&actor, admitted.clone()).unwrap();
            store
                .actor_input_transition(&actor, &admitted, Prepared, Accepted)
                .unwrap();
            store.actor_queue_ack(&actor, &claim.fact).unwrap();
            store
                .actor_input_transition(&actor, &admitted, Accepted, Dispatching)
                .unwrap();

            let (_, journal) = store
                .activate(&actor, &recipient_session.id, &recipient_branch.id)
                .unwrap();
            let identity = Agent::builder(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap()
            .default_identity()
            .unwrap();
            let prompt = claim.payload.to_string();
            journal.bind_event_input(&first.delivery_id).unwrap();
            journal
                .begin(TurnStart {
                    turn_id: receipt.turn_id,
                    prompt: prompt.clone(),
                    identity: identity.clone(),
                })
                .await
                .unwrap();
            journal
                .finish(Turn {
                    id: receipt.turn_id,
                    prompt,
                    answer: String::new(),
                    model: identity.model,
                    profile: identity.account_id,
                    outcome: Outcome::Cancelled,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                })
                .await
                .unwrap();
            store
                .actor_input_transition(&actor, &admitted, Dispatching, Settled)
                .unwrap();
            store
                .actor_queue_finalize(&actor, &admitted)
                .unwrap()
                .unwrap();
            assert!(window(&store).is_empty());
        } else {
            // An offline recipient accumulates a control hint and 33 queue
            // Inputs. One source wake must cover more than one scan window.
            {
                let mut connection = store.connection().unwrap();
                let tx = connection.transaction().unwrap();
                let source =
                    agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
                for kind in std::iter::once(JobEventKind::Attention)
                    .chain(std::iter::repeat_n(JobEventKind::Result, 30))
                {
                    commit_source(&tx, &source, Source::Agent, &[kind], None, false, &actor)
                        .unwrap();
                }
                tx.commit().unwrap();
            }
            for rule in [attention, result_rule] {
                store.catch_up_translated_event_wake(rule, 16).unwrap();
            }
            ready = compat_inputs(&store);
            assert_eq!(ready.len(), 34);
            assert_eq!(ready[3].mode, "steer");
            assert!(matches!(
                enqueue(&store, &ready[3].projection()),
                Err(Error::Denied(
                    "Queue projection differs from original EventInput"
                ))
            ));
            let page = window(&store);
            assert_eq!(page.len(), 32);
            assert!(page
                .iter()
                .all(|input| input.delivery_id != ready[3].delivery_id));
            // A missed signal retains the Pending ID. A subsequent deletion
            // frees one slot even though there is no Turn to mark it consumed.
            let last = page.last().unwrap();
            assert!(enqueue(&store, last).unwrap().1);
            assert_eq!(window(&store), page);
            discard(&store, last);
            let next = window(&store);
            assert_eq!(next[..31], page[..31]);
            assert_eq!(next.last(), Some(&ready.last().unwrap().projection()));
        }
        store
            .events_subscribe(&actor, &attention.subject, &recipient_ref, false)
            .unwrap();
        store
            .events_subscribe(&actor, &result_subject, &recipient_ref, false)
            .unwrap();
        let rearmed = store
            .events_subscribe(&actor, &result_subject, &recipient_ref, true)
            .unwrap();
        assert_eq!(rearmed.generation, Some(native_generation + 1));
        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            // Replace the non-shadow rule in place with a native one-shot.
            let changed = SessionStore::subscribe_events_in(
                &tx,
                &actor,
                &settled_subject,
                &recipient_ref,
                true,
                true,
            )
            .unwrap();
            assert_eq!(changed.generation, Some(2));
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            commit_source(
                &tx,
                &source,
                Source::Agent,
                &[JobEventKind::Result],
                Some(2),
                false,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        if rearm {
            let (replayed, fresh) = enqueue(&store, &bridged[0].projection()).unwrap();
            assert!(!fresh);
            assert_eq!(replayed.state, crate::QueueState::Settled);
            let (replayed, fresh) = enqueue(&store, &ready[1].projection()).unwrap();
            assert!(!fresh);
            assert_eq!(replayed.state, crate::QueueState::Deleted);
            assert!(matches!(
                crate::event_causal::event_input_scope_for_turn(
                    &store.connection().unwrap(),
                    &bridged[0].delivery_id,
                    &recipient_session.id,
                    &recipient_branch.id,
                ),
                Err(Error::Conflict(
                    "EventInput is unavailable, belongs to another Agent, or is already bound"
                ))
            ));
            assert!(window(&store).is_empty());
        }
        for rule in &previous {
            assert!(matches!(
                store.catch_up_translated_event_wake(rule, 16),
                Err(Error::Conflict(_))
            ));
        }
        let next = store
            .deliver_current_event_for_test(&recipient_ref, &result_subject, 16)
            .unwrap();
        assert_eq!(next.accepted, 1, "only the new native generation delivers");
        assert_eq!(compat_inputs(&store), ready);
        assert!(store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap()
            .is_empty());

        assert!(store
            .replace_agent_job_subscription(
                &actor,
                &source_session.id,
                &source_branch.id,
                None,
                None,
                &recipient_ref,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue,)])
                    .unwrap(),
                8,
            )
            .is_err());

        let store = if !rearm {
            // The older bridge can overlap original Queue custody, but it
            // cannot start a second Turn after restart.
            assert_eq!(window(&store).first(), Some(&bridged[0].projection()));
            {
                let connection = store.connection().unwrap();
                let mut original = queue_fact.clone();
                original.request.request_id =
                    crate::job_event_queue_id(&source_ref, 2, &recipient_ref, 1);
                original.request.message_id = 2;
                original.payload_sha256 = crate::actor_queue::hash_payload(
                    format!("job event source={source_ref} rev=2").as_bytes(),
                );
                original.revision = 1;
                original.claim = None;
                original.state = crate::QueueState::Pending;
                audit(
                    &connection,
                    &recipient_session.id,
                    &actor,
                    "actor.queue",
                    serde_json::to_value(original).unwrap(),
                )
                .unwrap();
            }
            drop(store);
            let store = SessionStore::open(&temp.0).unwrap();
            assert_eq!(compat_inputs(&store), ready);
            let remaining = window(&store);
            assert!(!remaining.is_empty());
            assert!(remaining
                .iter()
                .all(|wake| wake.delivery_id != bridged[0].delivery_id));
            assert!(matches!(
                enqueue(&store, &bridged[0].projection()),
                Err(Error::Conflict(
                    "legacy Job wake already has queue custody; inspect original Input"
                ))
            ));
            assert!(matches!(
                crate::event_causal::event_input_scope_for_turn(
                    &store.connection().unwrap(),
                    &bridged[0].delivery_id,
                    &recipient_session.id,
                    &recipient_branch.id,
                ),
                Err(Error::Conflict(
                    "legacy Job wake already has queue custody; inspect original Input"
                ))
            ));
            store
        } else {
            store
        };
        store
            .agent_request_close(&actor, &recipient_ref, None)
            .unwrap();
        assert!(
            window(&store).is_empty(),
            "closing does not project backlog"
        );
        assert!(store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap()
            .is_empty());
        assert!(store.agent_job_wake_admission(authority).unwrap().is_none());
        assert_eq!(compat_inputs(&store), ready);
        assert_eq!(
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            frozen_book,
            "closing a recipient must not rewrite a migrated source book",
        );

        // A source born after v54 is DL-200-owned from revision 1 even though it
        // never participated in the migration.
        let (fresh_session, fresh_branch) = store
            .create(&actor, "post-cutover source", binding())
            .unwrap();
        let fresh_ref = {
            let connection = store.connection().unwrap();
            let fresh =
                agent_binding_in(&connection, &actor, &fresh_session.id, &fresh_branch.id).unwrap();
            fresh.canonical_ref()
        };
        store
            .events_publish(
                &actor,
                &fresh_ref,
                "#born_dl200",
                Some(&serde_json::json!({"fresh":true})),
            )
            .unwrap();
        let connection = store.connection().unwrap();
        assert_eq!(
            crate::event_source::delivery_cutover_revision(&connection, &fresh_ref).unwrap(),
            Some(1)
        );

        // SQLite's last usable source revision must commit without wrapping
        // or changing the cutover on the next failed publication.
        connection
            .execute(
                "UPDATE event_sources_current SET next_event_rev=?1 WHERE source_ref=?2",
                params![i64::MAX - 1, fresh_ref],
            )
            .unwrap();
        drop(connection);
        let crate::EventPublishOutcome::Published(last) = store
            .events_publish(&actor, &fresh_ref, "#last_revision", None)
            .unwrap()
        else {
            panic!("expected final representable publication");
        };
        assert_eq!(last.event_rev, i64::MAX as u64 - 1);
        assert!(matches!(
            store.events_publish(&actor, &fresh_ref, "#exhausted", None),
            Err(Error::Limit("Event source revision exhausted"))
        ));
        let connection = store.connection().unwrap();
        assert_eq!(
            connection.query_row(
                "SELECT next_event_rev,delivery_cutover_rev FROM event_sources_current WHERE source_ref=?1",
                [&fresh_ref],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            ).unwrap(),
            (i64::MAX, 1)
        );

        // Simulate a prior opener that resolved the Runtime address as a user.
        connection
            .execute(
                "UPDATE legacy_event_input_compat_audience SET principal_handle=?1
             WHERE input_request_id=?2",
                params![legacy_viewer_handle, input_id],
            )
            .unwrap();
        drop(connection);
        drop(store);
        assert!(matches!(
            SessionStore::open(&temp.0),
            Err(Error::Storage(
                "legacy Event Input audience differs from audited user"
            ))
        ));
    }
}
