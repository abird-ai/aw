//! Construct pre-cutover source books only for Store migration tests.
//! Revisions always come from the real Event publisher.
use super::*;
use crate::agent_binding_in;
use aw_store_api::AgentBindingInfo;
use aw_tools::job_event::{EventRuleSet, JobEventDelivery, SourceEventBook, SubscriptionUpdate};
use std::collections::BTreeSet;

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

fn latest_attached_turn(c: &rusqlite::Connection, session: &str, branch: &str) -> Result<u64> {
    db(c.query_row(
        "SELECT COALESCE(MAX(turn_id),0) FROM runs
         WHERE session_id=?1 AND branch_id=?2
           AND status<>'running' AND attach_status='attached'",
        params![session, branch],
        |row| row.get(0),
    ))
}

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

/// A v53 source advanced for every publication, but queued only Job kinds.
pub(crate) fn record_publication(
    c: &rusqlite::Connection,
    source: &str,
    revision: u64,
    events: &[crate::event_source::SystemEvent<'_>],
) -> Result<()> {
    if crate::event_source::delivery_cutover_revision(c, source)?.is_some() {
        return Ok(());
    }
    let Some(mut state) = row(c, source)? else {
        return Ok(());
    };
    let kinds: Vec<_> = JobEventKind::ALL
        .into_iter()
        .filter(|kind| events.iter().any(|event| event.name == kind.as_str()))
        .collect();
    if kinds.is_empty() {
        state
            .book
            .advance_revision_without_delivery()
            .map_err(Error::Storage)?;
    } else {
        state
            .pending
            .extend(state.book.commit(source, &kinds).map_err(Error::Storage)?);
    }
    if state.book.current_event_revision() != revision {
        return Err(Error::Storage(
            "legacy and DL-200 source Event revisions diverged",
        ));
    }
    update(c, source, &state)
}

impl SourceState {
    fn encode(&self) -> Result<(String, String)> {
        let book = serde_json::to_string(&self.book)
            .map_err(|_| Error::Storage("cannot encode Agent Job event source state"))?;
        let pending = serde_json::to_string(&self.pending)
            .map_err(|_| Error::Storage("cannot encode pending Agent Job events"))?;
        Ok((book, pending))
    }
}

fn update(c: &rusqlite::Connection, source: &str, state: &SourceState) -> Result<()> {
    let (book, pending) = state.encode()?;
    if db(c.execute(
        "UPDATE agent_job_event_sources
         SET event_book_json=?1,pending_deliveries_json=?2,updated_at=?3
         WHERE source_ref=?4",
        params![book, pending, now(), source],
    ))? != 1
    {
        return Err(Error::Storage("missing fixture source"));
    }
    Ok(())
}

fn save(
    c: &rusqlite::Connection,
    agent: agent_owner::AgentKey<'_>,
    source: &str,
    turn: Option<u64>,
    state: &SourceState,
) -> Result<()> {
    let (book, pending) = state.encode()?;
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
            agent.session,
            agent.branch,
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

pub(super) fn retire_recipient(c: &rusqlite::Connection, recipient_ref: &str) -> Result<usize> {
    let mut query = db(c.prepare(
        "SELECT source_ref,session_id,branch_id FROM agent_job_event_sources ORDER BY source_ref",
    ))?;
    let rows = db(query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    }))?;
    let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    drop(query);

    let mut affected_agents = BTreeSet::new();
    let mut changed_sources = 0usize;
    for (source, session, branch) in rows {
        let mut state = row(c, &source)?.ok_or(Error::Storage("missing fixture source"))?;
        let retired = state
            .book
            .retire_recipient(recipient_ref)
            .map_err(Error::Storage)?;
        let before_pending = state.pending.len();
        state
            .pending
            .retain(|delivery| delivery.recipient_ref != recipient_ref);
        if !retired.changed && state.pending.len() == before_pending {
            continue;
        }
        update(c, &source, &state)?;
        affected_agents.insert((session, branch));
        changed_sources += 1;
    }

    retire_recipient_in(c, recipient_ref)?;
    for (session, branch) in affected_agents {
        agent_owner::changed(c, agent_owner::AgentKey::new(&session, &branch))?;
    }
    Ok(changed_sources)
}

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

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn replace_agent_job_subscription(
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
            save(
                &tx,
                agent_owner::AgentKey::new(session, &binding.branch_id),
                &source,
                turn,
                &state,
            )?;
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

    pub(super) fn pending_agent_job_events(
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

    pub(super) fn ack_agent_job_event(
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
            update(&tx, &delivery.source_ref, &state)?;
        }
        db(tx.commit())?;
        Ok(())
    }
}
