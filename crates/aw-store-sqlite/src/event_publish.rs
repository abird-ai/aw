//! Custom DL-200 Event publication.
//!
//! Host publication acts as one exact open Agent under current control.
//! Turn publication is a lower trusted-runtime seam: the caller may expose it
//! to a model only when the current Turn carries the exact events_publish
//! capability. This module does not manufacture that capability.

use crate::{
    agent_owner, db, event_authority, event_source, history_owner, now, AgentStateOrigin, Error,
    PrincipalId, Result, SessionHandle, SessionStore,
};
use aw_agent_core::{EventKey, EventPayload, EventSchemaRef, EventTypeRegistryReader};
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};

const MAX_MODEL_CUSTOM_EVENTS_PER_TURN: u64 = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventPublished {
    /// Original commit_log identity. Absent only on historical receipts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub subject: String,
    pub event_rev: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub causal_root: Option<String>,
    pub causal_hop: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<EventSchemaRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "result")]
pub enum EventPublishOutcome {
    Published(EventPublished),
    CausalExhausted { event_rev: u64, causal_root: String },
}

enum Origin<'a> {
    Host(&'a PrincipalId, AgentStateOrigin<'a>),
    Turn(agent_owner::AgentKey<'a>, u64),
}

struct HostSource {
    session: String,
    branch: String,
    writer_epoch: u64,
}

pub(crate) fn encode_typed<T: EventPayload>(value: &T) -> Result<serde_json::Value> {
    let data = serde_json::to_value(value)
        .map_err(|_| Error::Denied("typed Event payload cannot be encoded"))?;
    event_authority::validate_data(&data)?;
    Ok(data)
}

impl SessionStore {
    pub fn events_publish(
        &self,
        actor: &PrincipalId,
        agent_ref: &str,
        event: &str,
        data: Option<&serde_json::Value>,
    ) -> Result<EventPublishOutcome> {
        self.publish_event(
            Origin::Host(actor, agent_ref.into()),
            event,
            data,
            None,
            |tx| db(tx.commit()),
        )
    }

    pub fn events_publish_typed<T: EventPayload>(
        &self,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        actor: &PrincipalId,
        agent_ref: &str,
        value: &T,
    ) -> Result<EventPublishOutcome> {
        self.publish_typed(Origin::Host(actor, agent_ref.into()), registry, key, value)
    }

    fn publish_typed<T: EventPayload>(
        &self,
        origin: Origin<'_>,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        value: &T,
    ) -> Result<EventPublishOutcome> {
        registry.check_registered(key)?;
        let origin = match origin {
            Origin::Host(actor, origin) => {
                let source = self.read_agent_snapshot(|tx| host_source_in(tx, actor, origin))?;
                Origin::Host(
                    actor,
                    AgentStateOrigin::new(origin.reference, Some(source.writer_epoch)),
                )
            }
            // Turn publication already checks the writer recorded by its original Run.
            turn => turn,
        };
        let data = encode_typed(value)?;
        self.publish_event(
            origin,
            key.event(),
            Some(&data),
            Some(&key.schema()),
            |tx| registry.try_while_registered(key, || db(tx.commit())),
        )
    }

    fn publish_event(
        &self,
        origin: Origin<'_>,
        event: &str,
        data: Option<&serde_json::Value>,
        schema: Option<&EventSchemaRef>,
        commit: impl FnOnce(rusqlite::Transaction<'_>) -> Result<()>,
    ) -> Result<EventPublishOutcome> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (result, _) = match origin {
            Origin::Host(actor, origin) => {
                Self::publish_host_event_in(&tx, actor, origin, event, data, schema)?
            }
            Origin::Turn(agent, turn) => {
                Self::publish_turn_event_in(&tx, agent, None, turn, event, data, schema)?
            }
        };
        commit(tx)?;
        if matches!(result, EventPublishOutcome::Published(_)) {
            self.signal_event_wake();
        }
        Ok(result)
    }

    pub(crate) fn publish_host_event_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        origin: AgentStateOrigin<'_>,
        event: &str,
        data: Option<&serde_json::Value>,
        schema: Option<&EventSchemaRef>,
    ) -> Result<(EventPublishOutcome, String)> {
        let HostSource {
            session, branch, ..
        } = host_source_in(tx, actor, origin)?;
        let manifest = history_owner::event_publication_manifest_for_agent(tx, &session, &branch)?;
        let outcome = event_source::emit_custom_event(
            tx,
            origin.reference,
            actor,
            None,
            event,
            data,
            schema,
            &manifest,
        )?;
        Ok((project_outcome(outcome, None, schema.cloned()), manifest))
    }
}

fn host_source_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    origin: AgentStateOrigin<'_>,
) -> Result<HostSource> {
    let (session, branch) = agent_owner::key_for_ref(tx, origin.reference)?;
    let agent = agent_owner::AgentKey::new(&session, &branch);
    let (lifecycle, _) = agent_owner::lifecycle(tx, agent)?;
    if lifecycle != "open" {
        return Err(Error::Conflict(
            "custom Event publication requires an open Agent",
        ));
    }
    agent_owner::authorize_permission(tx, actor, agent, agent_owner::AgentPermission::Control)?;
    let writer = crate::workspace_writer::require_workspace_writer_for_session(tx, &session)?;
    if let Some(epoch) = origin.writer_epoch {
        writer.require_epoch(epoch)?;
    }
    if agent_owner::canonical_ref(tx, agent)? != origin.reference {
        return Err(Error::Denied(
            "custom Event source must be one exact canonical Agent",
        ));
    }
    Ok(HostSource {
        session,
        branch,
        writer_epoch: writer.writer_epoch,
    })
}

impl SessionStore {
    /// Lower trusted-runtime seam for one already-running factual Turn.
    ///
    /// The host supplies only the exact Store-owned session/branch/turn binding;
    /// source Agent and actor are derived again from authoritative state.
    pub fn events_publish_turn(
        &self,
        session: &str,
        branch: &str,
        turn: u64,
        event: &str,
        data: Option<&serde_json::Value>,
    ) -> Result<EventPublishOutcome> {
        self.publish_event(
            Origin::Turn(agent_owner::AgentKey::new(session, branch), turn),
            event,
            data,
            None,
            |tx| db(tx.commit()),
        )
    }

    pub(crate) fn publish_turn_event_in(
        tx: &rusqlite::Connection,
        agent: agent_owner::AgentKey<'_>,
        expected_actor: Option<&PrincipalId>,
        turn: u64,
        event: &str,
        data: Option<&serde_json::Value>,
        schema: Option<&EventSchemaRef>,
    ) -> Result<(EventPublishOutcome, String)> {
        let (session, branch) = (agent.session, agent.branch);
        if turn == 0 {
            return Err(Error::Denied(
                "model Event publication requires a current Turn",
            ));
        }
        let (lifecycle, _) = agent_owner::lifecycle(tx, agent)?;
        if lifecycle != "open" {
            return Err(Error::Conflict(
                "model custom Event publication requires an open Agent",
            ));
        }
        let actor = crate::turn_observation::running_actor_in(tx, agent, turn)?;
        if expected_actor.is_some_and(|expected| expected != &actor) {
            return Err(Error::Denied(
                "model Event caller differs from its active Turn",
            ));
        }
        let source_ref = agent_owner::canonical_ref(tx, agent)?;

        let current_count: u64 = db(tx.query_row(
            "SELECT COALESCE(
                 (SELECT published_count FROM event_custom_turn_counts
                  WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3),
                 0
             )",
            params![session, branch, turn],
            |row| row.get(0),
        ))?;
        if current_count >= MAX_MODEL_CUSTOM_EVENTS_PER_TURN {
            return Err(Error::Limit(
                "model custom Event publications exceed 32 per Turn",
            ));
        }

        let manifest =
            history_owner::event_publication_manifest_for_turn(tx, session, branch, turn)?;
        let outcome = event_source::emit_custom_event(
            tx,
            &source_ref,
            &actor,
            Some(turn),
            event,
            data,
            schema,
            &manifest,
        )?;

        if matches!(outcome, event_source::CustomEventEmitOutcome::Published(_)) {
            let changed = db(tx.execute(
                "INSERT INTO event_custom_turn_counts(
                     session_id,branch_id,turn_id,published_count,updated_at
                 ) VALUES(?1,?2,?3,1,?4)
                 ON CONFLICT(session_id,branch_id,turn_id) DO UPDATE SET
                     published_count=event_custom_turn_counts.published_count+1,
                     updated_at=excluded.updated_at
                 WHERE event_custom_turn_counts.published_count<32",
                params![session, branch, turn, now()],
            ))?;
            if changed != 1 {
                return Err(Error::Limit(
                    "model custom Event publications exceed 32 per Turn",
                ));
            }
        }
        let result = project_outcome(outcome, Some(turn), schema.cloned());
        Ok((result, manifest))
    }
}

impl SessionHandle {
    /// Convenience projection over the same Store-owned running-Turn primitive.
    pub fn publish_model_event(
        &self,
        turn: u64,
        event: &str,
        data: Option<&serde_json::Value>,
    ) -> Result<EventPublishOutcome> {
        let branch = self.branch()?;
        self.store()
            .events_publish_turn(self.session_id(), &branch.id, turn, event, data)
    }

    pub fn publish_typed_event<T: EventPayload>(
        &self,
        turn: u64,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        value: &T,
    ) -> Result<EventPublishOutcome> {
        let branch = self.branch()?;
        self.store().publish_typed(
            Origin::Turn(
                agent_owner::AgentKey::new(self.session_id(), &branch.id),
                turn,
            ),
            registry,
            key,
            value,
        )
    }
}

fn project_outcome(
    outcome: event_source::CustomEventEmitOutcome,
    turn: Option<u64>,
    schema: Option<EventSchemaRef>,
) -> EventPublishOutcome {
    match outcome {
        event_source::CustomEventEmitOutcome::Published(emission) => {
            EventPublishOutcome::Published(EventPublished {
                id: Some(emission.id),
                subject: emission.subject,
                event_rev: emission.event_rev,
                turn,
                causal_root: emission.causal_root,
                causal_hop: emission.causal_hop,
                schema,
            })
        }
        event_source::CustomEventEmitOutcome::CausalExhausted { event_rev, root } => {
            EventPublishOutcome::CausalExhausted {
                event_rev,
                causal_root: root,
            }
        }
    }
}
