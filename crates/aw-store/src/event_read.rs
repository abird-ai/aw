//! Replayable DL-200 Event reads. Checkpoints encode one caller's safe position
//! in an authorized selector. Reads neither write progress nor pin retention.

mod checkpoint;
#[cfg(test)]
mod tests;
pub(crate) use checkpoint::initialize_key;

use crate::{
    agent_owner, db,
    event_authority::{self, EventEnvelope},
    event_placement::{self, EventSelectorPlacement},
    event_projection, event_retention,
    event_scan::{
        self, EventAuthorization, EventCandidate, EventPlacement, EventScanFence, EventScanResult,
        MAX_EVENT_SCAN_ROWS,
    },
    now,
    store_scope::StorePos,
    Error, PrincipalId, Result, SessionStore,
};
use aw_agent_core::EventSchemaRef;
use aw_tools::event_subject::EventPattern;
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};

use std::collections::HashMap;

const MAX_VISIBLE_EVENTS: usize = 256;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventReadAfter {
    Now,
    Earliest,
    Checkpoint(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventReadEvent {
    pub id: String,
    pub subject: String,
    pub event_rev: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub causal_root: Option<String>,
    pub causal_hop: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<EventSchemaRef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventReadPage {
    pub next: String,
    pub events: Vec<EventReadEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "result")]
pub enum EventReadOutcome {
    Page(EventReadPage),
    AuthorizationUnavailable,
    CheckpointStale,
    CheckpointExpired,
}

impl SessionStore {
    /// Wait for one authorized Event page without polling.
    ///
    /// The process-local watch is only a wake accelerator. The checkpoint and
    /// Event projection are re-read after registration and once more at timeout,
    /// so missed/external-process wakes cannot become durable loss.
    pub async fn events_read(
        &self,
        actor: &PrincipalId,
        subject: &str,
        after: EventReadAfter,
        limit: usize,
        wait_ms: u64,
    ) -> Result<EventReadOutcome> {
        self.events_read_scoped(actor, None, subject, after, limit, wait_ms)
            .await
    }

    /// Read through a bound Control origin. Reauthorize that origin in each
    /// transaction that establishes a baseline or reads from a checkpoint.
    pub async fn host_events_read(
        &self,
        actor: &PrincipalId,
        origin: &str,
        subject: &str,
        after: EventReadAfter,
        limit: usize,
        wait_ms: u64,
    ) -> Result<EventReadOutcome> {
        crate::host_operation::canonical_target(origin, false)?;
        self.events_read_scoped(actor, Some(origin), subject, after, limit, wait_ms)
            .await
    }

    async fn events_read_scoped(
        &self,
        actor: &PrincipalId,
        origin: Option<&str>,
        subject: &str,
        after: EventReadAfter,
        limit: usize,
        wait_ms: u64,
    ) -> Result<EventReadOutcome> {
        if wait_ms > u64::from(aw_control::events::MAX_EVENT_WAIT_MS) {
            return Err(Error::Limit("Event read wait_ms must be 0..30000"));
        }
        if wait_ms == 0 || !matches!(after, EventReadAfter::Checkpoint(_)) {
            return self.events_page_scoped(actor, origin, subject, after, limit);
        }

        let mut wake = self.event_wake_receiver();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        let mut after = after;
        loop {
            let outcome = self.events_page_scoped(actor, origin, subject, after.clone(), limit)?;
            let EventReadOutcome::Page(page) = outcome else {
                return Ok(outcome);
            };
            if !page.events.is_empty() {
                return Ok(EventReadOutcome::Page(page));
            }
            after = EventReadAfter::Checkpoint(page.next);

            match tokio::time::timeout_at(deadline, wake.changed()).await {
                Ok(Ok(())) => continue,
                Ok(Err(_)) | Err(_) => {
                    // Final durable recheck covers timeout races and Event commits
                    // made through another trusted-local process.
                    return self.events_page_scoped(actor, origin, subject, after, limit);
                }
            }
        }
    }

    /// Read one bounded Event page for a selector wholly contained by one exact Agent.
    ///
    /// Broad Project/Principal/Domain Agent-universe selectors are admitted only
    /// when the placement owner proves one-store completeness for the caller's
    /// currently-authorized matching Domain universe.
    pub fn events_read_page(
        &self,
        actor: &PrincipalId,
        subject: &str,
        after: EventReadAfter,
        limit: usize,
    ) -> Result<EventReadOutcome> {
        self.events_page_scoped(actor, None, subject, after, limit)
    }

    fn events_page_scoped(
        &self,
        actor: &PrincipalId,
        origin: Option<&str>,
        subject: &str,
        after: EventReadAfter,
        limit: usize,
    ) -> Result<EventReadOutcome> {
        if limit == 0 || limit > MAX_VISIBLE_EVENTS {
            return Err(Error::Limit("Event read limit must be 1..256"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (pattern, placement, projection, codec) = read_scope(&tx, actor, origin, subject)?;
        let position = match after {
            EventReadAfter::Now | EventReadAfter::Earliest => {
                event_placement::admit(&tx, actor, &placement)?;
                let start = match after {
                    EventReadAfter::Earliest => event_retention::earliest_available_after(&tx)?,
                    _ => projection.indexed_through,
                };
                return Ok(EventReadOutcome::Page(EventReadPage {
                    next: codec.seal(start)?,
                    events: Vec::new(),
                }));
            }
            EventReadAfter::Checkpoint(checkpoint) => {
                let Some(position) = codec.open(&checkpoint)? else {
                    return Ok(EventReadOutcome::CheckpointStale);
                };
                position
            }
        };
        read_page(&tx, actor, &pattern, &placement, &codec, position, limit)
    }
}

fn read_scope(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    origin: Option<&str>,
    subject: &str,
) -> Result<(
    EventPattern,
    EventSelectorPlacement,
    event_projection::EventProjectionSnapshot,
    checkpoint::Codec,
)> {
    let pattern = EventPattern::parse_absolute(subject)
        .map_err(|_| Error::Denied("invalid Event subject pattern"))?;
    let placement = EventSelectorPlacement::from_pattern(&pattern)?;
    if let Some(origin) = origin {
        crate::host_operation::authorized_origin_in(tx, actor, origin)?;
    }
    let projection = event_projection::snapshot(tx)?;
    if !projection.usable {
        return Err(Error::Storage(
            "Event projection is unavailable; owner normalization required",
        ));
    }
    let codec = checkpoint::Codec::load(
        tx,
        &projection.scope,
        actor,
        origin,
        pattern.as_str(),
        &placement,
    )?;
    Ok((pattern, placement, projection, codec))
}

/// Mint a reader-bound baseline inside the producer's registration transaction.
pub(crate) fn starting_checkpoint(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    origin: &str,
    subject: &str,
) -> Result<String> {
    let (_, placement, projection, codec) = read_scope(tx, actor, Some(origin), subject)?;
    event_placement::admit(tx, actor, &placement)?;
    codec.seal(projection.indexed_through)
}

fn read_page(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    pattern: &EventPattern,
    placement: &EventSelectorPlacement,
    codec: &checkpoint::Codec,
    mut position: StorePos,
    limit: usize,
) -> Result<EventReadOutcome> {
    let Some(placement_snapshot) = event_placement::snapshot(tx, actor, placement)? else {
        return Ok(EventReadOutcome::CheckpointStale);
    };
    if event_retention::position_is_expired(tx, position, now())? {
        return Ok(EventReadOutcome::CheckpointExpired);
    }
    let fence = EventScanFence::capture(tx)?;
    let mut examined = 0usize;
    let mut events = Vec::with_capacity(limit);
    let mut authority_cache =
        HashMap::<String, EventAuthorization<agent_owner::AgentAccessEvidence>>::new();
    let mut visible_evidence = HashMap::<String, agent_owner::AgentAccessEvidence>::new();

    while events.len() < limit && examined < MAX_EVENT_SCAN_ROWS {
        let remaining = MAX_EVENT_SCAN_ROWS - examined;
        let result = event_scan::scan_events(
            tx,
            &fence,
            position,
            pattern,
            remaining,
            || event_placement::state(tx, actor, placement, &placement_snapshot),
            |source| {
                event_authority::source_visibility(
                    tx,
                    actor,
                    placement,
                    source,
                    &mut authority_cache,
                )
            },
            |candidate, _source_evidence| {
                event_authority::candidate_authority(tx, actor, candidate)
            },
        )?;
        match result {
            EventScanResult::Candidate {
                candidate,
                examined: scanned,
            } => {
                examined = examined.saturating_add(scanned);
                let event_scan::EventScanCandidate {
                    event,
                    source_evidence,
                    candidate_evidence,
                } = *candidate;
                visible_evidence
                    .entry(source_evidence.agent_ref)
                    .or_insert(source_evidence.access);
                events.push(project_event(&event, candidate_evidence));
                position = event.position;
            }
            EventScanResult::ProvenSkip {
                through,
                examined: scanned,
            } => {
                examined = examined.saturating_add(scanned);
                position = through;
            }
            EventScanResult::End { through } => {
                position = through;
                break;
            }
            EventScanResult::BlockedUnknown => {
                return Ok(EventReadOutcome::AuthorizationUnavailable);
            }
            EventScanResult::Stale => return Ok(EventReadOutcome::CheckpointStale),
        }
    }

    match event_placement::state(tx, actor, placement, &placement_snapshot)? {
        EventPlacement::Current => {}
        EventPlacement::Stale => return Ok(EventReadOutcome::CheckpointStale),
        EventPlacement::Unknown => {
            return Ok(EventReadOutcome::AuthorizationUnavailable);
        }
    }
    for (agent_ref, expected) in visible_evidence {
        match event_authority::authorize_agent_ref(tx, actor, &agent_ref)? {
            EventAuthorization::Allow(current) if current == expected => {}
            _ => {
                return Ok(EventReadOutcome::AuthorizationUnavailable);
            }
        }
    }

    Ok(EventReadOutcome::Page(EventReadPage {
        next: codec.seal(position)?,
        events,
    }))
}

pub(crate) fn project_event(candidate: &EventCandidate, envelope: EventEnvelope) -> EventReadEvent {
    EventReadEvent {
        id: candidate.event_id.clone(),
        subject: candidate.subject.clone(),
        event_rev: candidate.event_rev,
        data: envelope.data,
        actor: envelope.actor,
        turn: envelope.turn,
        causal_root: envelope.causal_root,
        causal_hop: envelope.causal_hop,
        schema: envelope.schema,
    }
}
