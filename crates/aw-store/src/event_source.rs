//! Generic source-local DL-200 Event revision and immutable emission mechanics.
//!
//! Resource lifecycle remains with each source owner. This module only allocates
//! one monotonic Event revision per concrete source transition and writes bounded
//! immutable Event envelopes into the existing commit_log transaction.

use crate::{
    db, durability, event_authority, event_causal, event_projection, now, Error, PrincipalId,
    Result,
};
use aw_agent_core::EventSchemaRef;
use aw_tools::event_subject::EventSubject;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest as _, Sha256};

const MAX_EVENTS_PER_TRANSITION: usize = 32;

#[derive(Clone, Copy)]
pub(crate) struct SystemEvent<'a> {
    pub(crate) name: &'a str,
    pub(crate) data: Option<&'a serde_json::Value>,
}

impl<'a> SystemEvent<'a> {
    pub(crate) const fn new(name: &'a str) -> Self {
        Self { name, data: None }
    }
}

fn event_envelope(
    subject: String,
    event_rev: u64,
    actor: Option<&PrincipalId>,
    turn: Option<u64>,
    causal_root: Option<&str>,
    causal_hop: u64,
    data: Option<&serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    let mut envelope = serde_json::Map::new();
    envelope.insert(
        "version".into(),
        event_projection::EVENT_MARKER_VERSION.into(),
    );
    envelope.insert("subject".into(), subject.into());
    envelope.insert("event_rev".into(), event_rev.into());
    envelope.insert("causal_hop".into(), causal_hop.into());
    if let Some(actor) = actor {
        envelope.insert("actor".into(), actor.as_str().into());
    }
    if let Some(turn) = turn {
        envelope.insert("turn".into(), turn.into());
    }
    if let Some(root) = causal_root {
        envelope.insert("causal_root".into(), root.into());
    }
    if let Some(data) = data {
        envelope.insert("data".into(), data.clone());
    }
    envelope
}

fn marked_event(envelope: serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    let mut payload = serde_json::Map::with_capacity(1);
    payload.insert(event_projection::EVENT_MARKER.to_owned(), envelope.into());
    payload.into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CustomEventEmission {
    pub(crate) id: String,
    pub(crate) subject: String,
    pub(crate) event_rev: u64,
    pub(crate) causal_root: Option<String>,
    pub(crate) causal_hop: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CustomEventEmitOutcome {
    Published(CustomEventEmission),
    CausalExhausted { event_rev: u64, root: String },
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_custom_event(
    connection: &Connection,
    source_ref: &str,
    actor: &PrincipalId,
    turn: Option<u64>,
    name: &str,
    data: Option<&serde_json::Value>,
    schema: Option<&EventSchemaRef>,
    disclosure_manifest: &str,
) -> Result<CustomEventEmitOutcome> {
    if connection.is_autocommit() {
        return Err(Error::Storage(
            "DL-200 Event emission requires an existing Store transaction",
        ));
    }
    if turn == Some(0) || !name.starts_with('#') {
        return Err(Error::Denied(
            "custom Event publication requires a #name and valid Turn provenance",
        ));
    }
    if disclosure_manifest.len() != 64
        || !disclosure_manifest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Error::Storage("invalid custom Event disclosure manifest"));
    }
    let subject = EventSubject::encode(source_ref, name)
        .map_err(|_| Error::Denied("invalid custom Event subject"))?;
    if let Some(data) = data {
        event_authority::validate_data(data)?;
    }
    if let Some(schema) = schema {
        if schema.version == 0
            || schema.extension.is_empty()
            || schema.id.is_empty()
            || schema.extension.len() > 48
            || schema.id.len() > 48
        {
            return Err(Error::Denied("invalid EventType schema identity"));
        }
    }

    let event_rev = reserve_revision(connection, source_ref)?;
    let causal = event_causal::descendant_event_scope(connection, source_ref, turn, actor)?;
    let (causal_root, causal_hop) = match causal {
        event_causal::DescendantEventScope::Fresh => (None, 0),
        event_causal::DescendantEventScope::Inherited { root, event_hop } => {
            event_causal::observe_event_hop(connection, &root, event_hop)?;
            (Some(root), event_hop)
        }
        event_causal::DescendantEventScope::Exhausted { root } => {
            return Ok(CustomEventEmitOutcome::CausalExhausted { event_rev, root });
        }
    };
    let mut envelope = event_envelope(
        subject.clone(),
        event_rev,
        Some(actor),
        turn,
        causal_root.as_deref(),
        causal_hop,
        data,
    );
    envelope.insert("disclosure_manifest".into(), disclosure_manifest.into());
    if let Some(schema) = schema {
        envelope.insert(
            "schema".into(),
            serde_json::to_value(schema)
                .map_err(|_| Error::Storage("cannot encode EventType schema identity"))?,
        );
    }

    let txid = durability::tx_id()?;
    let entity_id = format!("{:x}", Sha256::digest(source_ref.as_bytes()));
    let id = crate::id("ev")?;
    durability::commit_event_position_with_id(
        connection,
        &id,
        &txid,
        "event.emitted",
        "event_source",
        &entity_id,
        Some(actor),
        marked_event(envelope),
    )?;
    Ok(CustomEventEmitOutcome::Published(CustomEventEmission {
        id,
        subject,
        event_rev,
        causal_root,
        causal_hop,
    }))
}

pub(crate) fn next_event_revision(connection: &Connection, source_ref: &str) -> Result<u64> {
    EventSubject::encode(source_ref, "changed")
        .map_err(|_| Error::Storage("Event source ref is not canonical"))?;
    db(connection.query_row(
        "SELECT COALESCE(
             (SELECT next_event_rev FROM event_sources_current WHERE source_ref=?1),
             1
         )",
        [source_ref],
        |row| row.get(0),
    ))
}

/// A transition caused by a different resource's Turn carries its
/// causal scope, not a fictitious Turn on this source. Recovery has no actor.
pub(crate) enum SystemOrigin<'a> {
    Source(&'a PrincipalId, Option<u64>),
    Scoped(Option<&'a PrincipalId>, event_causal::DescendantEventScope),
}

impl<'a> From<&'a PrincipalId> for SystemOrigin<'a> {
    fn from(actor: &'a PrincipalId) -> Self {
        Self::Source(actor, None)
    }
}

/// One metadata invalidation in the caller's transaction. Source-local
/// Event revision and mutation revision are independent.
pub(crate) fn emit_changed<'a>(
    connection: &Connection,
    source_ref: &str,
    origin: impl Into<SystemOrigin<'a>>,
    data: &serde_json::Value,
) -> Result<()> {
    emit_from(
        connection,
        source_ref,
        origin.into(),
        &[SystemEvent {
            name: "changed",
            data: Some(data),
        }],
    )?;
    Ok(())
}

pub(crate) fn emit_from(
    connection: &Connection,
    source_ref: &str,
    origin: SystemOrigin<'_>,
    events: &[SystemEvent<'_>],
) -> Result<Option<u64>> {
    if events.is_empty() {
        return Ok(None);
    }
    if events.len() > MAX_EVENTS_PER_TRANSITION {
        return Err(Error::Limit("too many Events in one source transition"));
    }
    if connection.is_autocommit() {
        return Err(Error::Storage(
            "DL-200 Event emission requires an existing Store transaction",
        ));
    }
    if matches!(origin, SystemOrigin::Source(_, Some(0))) {
        return Err(Error::Storage("invalid Event Turn provenance"));
    }

    let mut subjects = Vec::with_capacity(events.len());
    for (index, event) in events.iter().enumerate() {
        if event.name.starts_with('#') {
            return Err(Error::Denied(
                "authoritative system Event emission cannot use a custom Event name",
            ));
        }
        subjects.push(
            EventSubject::encode(source_ref, event.name)
                .map_err(|_| Error::Storage("invalid authoritative Event subject"))?,
        );
        if events[..index].iter().any(|prior| prior.name == event.name) {
            return Err(Error::Storage(
                "duplicate Event name in one source transition",
            ));
        }
        if let Some(data) = event.data {
            event_authority::validate_data(data)?;
        }
    }

    let event_rev = reserve_revision(connection, source_ref)?;
    let (actor, turn, causal) = match origin {
        SystemOrigin::Source(actor, turn) => (
            Some(actor),
            turn,
            event_causal::descendant_event_scope(connection, source_ref, turn, actor)?,
        ),
        SystemOrigin::Scoped(actor, scope) => (actor, None, scope),
    };
    let (causal_root, causal_hop) = match &causal {
        event_causal::DescendantEventScope::Fresh => (None, 0),
        event_causal::DescendantEventScope::Inherited { root, event_hop } => {
            event_causal::observe_event_hop(connection, root, *event_hop)?;
            (Some(root.as_str()), *event_hop)
        }
        event_causal::DescendantEventScope::Exhausted { .. } => return Ok(Some(event_rev)),
    };
    let txid = durability::tx_id()?;
    let entity_id = format!("{:x}", Sha256::digest(source_ref.as_bytes()));
    for (event, subject) in events.iter().zip(subjects) {
        let envelope = event_envelope(
            subject,
            event_rev,
            actor,
            turn,
            causal_root,
            causal_hop,
            event.data,
        );
        durability::commit_event(
            connection,
            &txid,
            "event.emitted",
            "event_source",
            &entity_id,
            actor,
            marked_event(envelope),
        )?;
    }
    Ok(Some(event_rev))
}

// Caller validated the source as part of its Event subject and holds the
// publication transaction.
fn reserve_revision(connection: &Connection, source_ref: &str) -> Result<u64> {
    let mut statement = db(connection.prepare_cached(
        "INSERT INTO event_sources_current(source_ref,next_event_rev,updated_at)
         VALUES(?1,2,?2)
         ON CONFLICT(source_ref) DO UPDATE SET next_event_rev=next_event_rev+1,updated_at=excluded.updated_at
         WHERE next_event_rev>=1 AND next_event_rev<?3 AND typeof(next_event_rev)='integer'
         RETURNING next_event_rev-1",
    ))?;
    let allocated = db(statement
        .query_row(params![source_ref, now(), i64::MAX], |row| row.get(0))
        .optional())?;
    if let Some(revision) = allocated {
        return Ok(revision);
    }
    let current: i64 = db(connection.query_row(
        "SELECT next_event_rev FROM event_sources_current WHERE source_ref=?1",
        [source_ref],
        |row| row.get(0),
    ))?;
    if current == i64::MAX {
        Err(Error::Limit("Event source revision exhausted"))
    } else {
        Err(Error::Storage("invalid Event source revision"))
    }
}
