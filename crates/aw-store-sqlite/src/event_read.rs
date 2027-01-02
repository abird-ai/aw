//! Replayable DL-200 Event reads. Checkpoints encode one caller's safe position
//! in an authorized selector. Reads neither write progress nor pin retention.

mod checkpoint;
#[cfg(test)]
pub(crate) mod tests;
pub(crate) use checkpoint::initialize_key;

use crate::{
    agent_owner, db,
    event_authority::{self, EventEnvelope},
    event_placement::{self, EventPlacementSnapshot, EventSelectorPlacement},
    event_projection, event_retention,
    event_scan::{
        self, EventAuthorization, EventCandidate, EventPlacement, EventScanFence, EventScanResult,
        EventSourceKind, MAX_EVENT_SCAN_ROWS,
    },
    history_owner::{self, DisclosureAuthorization},
    now,
    store_scope::StorePos,
    Error, PrincipalId, Result, SessionStore,
};
use aw_agent_core::{EventKey, EventPayload, EventSchemaRef, EventTypeRegistryReader};
use aw_tools::event_subject::EventPattern;
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};

use std::collections::{BTreeSet, HashMap};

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
pub struct EventReadPage<E = EventReadEvent> {
    pub next: String,
    pub events: Vec<E>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "result")]
pub enum EventReadOutcome<E = EventReadEvent> {
    Page(EventReadPage<E>),
    AuthorizationUnavailable,
    CheckpointStale,
    CheckpointExpired,
}

/// An authorized fact in one registered stream. The ID is the original Store Event ID.
#[derive(Clone, Debug, PartialEq)]
pub struct TypedEvent<T> {
    pub id: String,
    pub data: T,
}

struct TypedPageRow {
    id: String,
    schema: Option<EventSchemaRef>,
    data: Option<serde_json::Value>,
    manifest: Option<String>,
}

/// Optional Host gate for a typed read. The request check is not an
/// authorization callback: the original Store owns disclosure.
#[derive(Clone, Copy)]
pub struct TypedEventCaller<'a> {
    actor: &'a PrincipalId,
    origin: Option<&'a str>,
    check: Option<&'a (dyn Fn() -> Result<()> + Sync)>,
}

impl<'a> From<&'a PrincipalId> for TypedEventCaller<'a> {
    fn from(actor: &'a PrincipalId) -> Self {
        Self {
            actor,
            origin: None,
            check: None,
        }
    }
}

impl<'a> TypedEventCaller<'a> {
    pub fn bound(
        actor: &'a PrincipalId,
        origin: &'a str,
        check: &'a (dyn Fn() -> Result<()> + Sync),
    ) -> Result<Self> {
        crate::host_operation::canonical_target(origin, false)?;
        Ok(Self {
            actor,
            origin: Some(origin),
            check: Some(check),
        })
    }

    fn check(self) -> Result<()> {
        if let Some(check) = self.check {
            check()?;
        }
        Ok(())
    }
}

// Orthogonal coordinates of the existing checkpoint codec.
#[derive(Clone, Copy, Default)]
struct ReadScope<'a> {
    origin: Option<&'a str>,
    schema: Option<&'a EventSchemaRef>,
}

impl<'a> ReadScope<'a> {
    fn host(origin: &'a str) -> Self {
        Self {
            origin: Some(origin),
            schema: None,
        }
    }
}

struct PageBudget {
    limit: usize,
    scan_left: usize,
}

impl PageBudget {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            scan_left: MAX_EVENT_SCAN_ROWS,
        }
    }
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
        self.wait_for_page(after, wait_ms, PageBudget::new(limit), |after, budget| {
            self.events_page_scoped(actor, ReadScope::default(), subject, after, budget)
        })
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
        self.wait_for_page(after, wait_ms, PageBudget::new(limit), |after, budget| {
            self.events_page_scoped(actor, ReadScope::host(origin), subject, after, budget)
        })
        .await
    }

    /// Native typed checkpoint wait. Recheck the original registration and Store
    /// authority on every read, including at timeout. Baselines return immediately.
    /// Borrow one reader per waiting task; a parked wait holds no registry snapshot.
    #[allow(clippy::too_many_arguments)]
    pub async fn events_read_typed<'a, T: EventPayload>(
        &self,
        registry: &mut EventTypeRegistryReader,
        key: &EventKey<T>,
        caller: impl Into<TypedEventCaller<'a>>,
        agent: &aw_control::AgentRef,
        after: EventReadAfter,
        limit: usize,
        wait_ms: u64,
    ) -> Result<EventReadOutcome<TypedEvent<T>>> {
        let caller = caller.into();
        self.wait_for_page(
            after,
            wait_ms,
            PageBudget::new(limit),
            move |after, budget| self.typed_page(registry, key, caller, agent, after, budget),
        )
        .await
    }

    async fn wait_for_page<E>(
        &self,
        mut after: EventReadAfter,
        wait_ms: u64,
        mut budget: PageBudget,
        mut read: impl FnMut(EventReadAfter, &mut PageBudget) -> Result<EventReadOutcome<E>>,
    ) -> Result<EventReadOutcome<E>> {
        if wait_ms > u64::from(aw_control::events::MAX_EVENT_WAIT_MS) {
            return Err(Error::Limit("Event read wait_ms must be 0..30000"));
        }
        if wait_ms == 0 || !matches!(after, EventReadAfter::Checkpoint(_)) {
            return read(after, &mut budget);
        }

        let mut wake = self.event_wake_receiver();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        loop {
            let outcome = read(after, &mut budget)?;
            let EventReadOutcome::Page(page) = outcome else {
                return Ok(outcome);
            };
            if !page.events.is_empty() || budget.scan_left == 0 {
                return Ok(EventReadOutcome::Page(page));
            }
            after = EventReadAfter::Checkpoint(page.next);

            match tokio::time::timeout_at(deadline, wake.changed()).await {
                Ok(Ok(())) if tokio::time::Instant::now() < deadline => continue,
                _ => {
                    // Final durable recheck covers timeout races and Event commits
                    // made through another trusted-local process.
                    return read(after, &mut budget);
                }
            }
        }
    }

    /// Read a bounded Event page, including exact group and Sandbox changes.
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
        self.events_page_scoped(
            actor,
            ReadScope::default(),
            subject,
            after,
            &mut PageBudget::new(limit),
        )
    }

    /// Read a bounded page of one registered schema on one exact Agent. Checkpoints
    /// are scoped to that durable schema, not an installation or the manual stream.
    /// Manual and other-schema rows count toward the scan bound, not the result limit.
    pub fn events_read_typed_page<'a, T: EventPayload>(
        &self,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        caller: impl Into<TypedEventCaller<'a>>,
        agent: &aw_control::AgentRef,
        after: EventReadAfter,
        limit: usize,
    ) -> Result<EventReadOutcome<TypedEvent<T>>> {
        self.typed_page(
            registry,
            key,
            caller.into(),
            agent,
            after,
            &mut PageBudget::new(limit),
        )
    }

    fn typed_page<T: EventPayload>(
        &self,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        caller: TypedEventCaller<'_>,
        agent: &aw_control::AgentRef,
        after: EventReadAfter,
        budget: &mut PageBudget,
    ) -> Result<EventReadOutcome<TypedEvent<T>>> {
        caller.check()?;
        registry.check_registered(key)?;
        let schema = key.schema();
        let subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(agent.as_str(), key.event())
                .map_err(|_| Error::Denied("invalid typed Event subject"))?;
        let outcome = self.events_page_projected(
            caller.actor,
            ReadScope {
                origin: caller.origin,
                schema: Some(&schema),
            },
            subject.as_str(),
            after,
            budget,
            |mut event, envelope| TypedPageRow {
                data: event_authority::take_read_data(&mut event),
                id: event.event_id,
                schema: envelope.schema,
                manifest: envelope.disclosure_manifest,
            },
        )?;
        // Decode outside Store and registry locks. A decoder can change the
        // authority under which the rest of the page was read.
        Ok(match outcome {
            EventReadOutcome::Page(page) => {
                let mut events = Vec::with_capacity(page.events.len());
                let mut manifests = BTreeSet::new();
                let mut failure = None;
                for row in page.events {
                    caller.check()?;
                    if !events.is_empty() {
                        if !self.typed_page_visible(caller, agent, row.manifest.as_deref())? {
                            return Ok(EventReadOutcome::AuthorizationUnavailable);
                        }
                        caller.check()?;
                    }
                    if let Some(manifest) = row.manifest {
                        manifests.insert(manifest);
                    }
                    match registry.decode_owned(key, row.schema.as_ref(), row.data) {
                        Ok(data) => events.push(TypedEvent { data, id: row.id }),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                caller.check()?;
                if (!events.is_empty() || failure.is_some())
                    && !self.typed_page_visible(
                        caller,
                        agent,
                        manifests.iter().map(String::as_str),
                    )?
                {
                    return Ok(EventReadOutcome::AuthorizationUnavailable);
                }
                caller.check()?;
                registry.check_registered(key)?;
                if let Some(error) = failure {
                    return Err(error);
                }
                EventReadOutcome::Page(EventReadPage {
                    next: page.next,
                    events,
                })
            }
            EventReadOutcome::AuthorizationUnavailable => {
                EventReadOutcome::AuthorizationUnavailable
            }
            EventReadOutcome::CheckpointStale => EventReadOutcome::CheckpointStale,
            EventReadOutcome::CheckpointExpired => EventReadOutcome::CheckpointExpired,
        })
    }

    fn typed_page_visible<'a>(
        &self,
        caller: TypedEventCaller<'_>,
        agent: &aw_control::AgentRef,
        manifests: impl IntoIterator<Item = &'a str>,
    ) -> Result<bool> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        if let Some(origin) = caller.origin {
            crate::host_operation::authorized_origin_in(&tx, caller.actor, origin)?;
        }
        if !matches!(
            event_authority::authorize_agent_ref(&tx, caller.actor, agent.as_str())?,
            EventAuthorization::Allow(_)
        ) {
            return Ok(false);
        }
        for manifest in manifests {
            if !matches!(
                history_owner::authorize_event_manifest_reader(&tx, caller.actor, manifest)?,
                DisclosureAuthorization::Allow { .. }
            ) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn events_page_scoped(
        &self,
        actor: &PrincipalId,
        scope: ReadScope<'_>,
        subject: &str,
        after: EventReadAfter,
        budget: &mut PageBudget,
    ) -> Result<EventReadOutcome> {
        self.events_page_projected(actor, scope, subject, after, budget, project_event)
    }

    fn events_page_projected<E>(
        &self,
        actor: &PrincipalId,
        scope: ReadScope<'_>,
        subject: &str,
        after: EventReadAfter,
        budget: &mut PageBudget,
        project: impl FnMut(EventCandidate, EventEnvelope) -> E,
    ) -> Result<EventReadOutcome<E>> {
        if !(1..=MAX_VISIBLE_EVENTS).contains(&budget.limit) {
            return Err(Error::Limit("Event read limit must be 1..256"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let window = read_scope(&tx, actor, scope, subject)?;
        let position = match after {
            EventReadAfter::Now | EventReadAfter::Earliest => {
                event_placement::admit(&tx, actor, &window.placement)?;
                let start = match after {
                    EventReadAfter::Earliest => event_retention::earliest_available_after(&tx)?,
                    _ => window.tail,
                };
                return Ok(EventReadOutcome::Page(EventReadPage {
                    next: window.codec.seal(start)?,
                    events: Vec::new(),
                }));
            }
            EventReadAfter::Checkpoint(checkpoint) => {
                let Some(position) = window.codec.open(&checkpoint)? else {
                    return Ok(EventReadOutcome::CheckpointStale);
                };
                position
            }
        };
        read_page(&tx, actor, &window, position, budget, project)
    }
}

struct ReadWindow<'a> {
    scope: ReadScope<'a>,
    pattern: EventPattern,
    placement: EventSelectorPlacement,
    tail: StorePos,
    codec: checkpoint::Codec,
}

fn read_scope<'a>(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    scope: ReadScope<'a>,
    subject: &str,
) -> Result<ReadWindow<'a>> {
    let pattern = EventPattern::parse_absolute(subject)
        .map_err(|_| Error::Denied("invalid Event subject pattern"))?;
    let placement = EventSelectorPlacement::for_native(&pattern)?;
    if let Some(origin) = scope.origin {
        crate::host_operation::authorized_origin_in(tx, actor, origin)?;
        if let EventSelectorPlacement::Sandbox { reference } = &placement {
            if origin.rsplit_once("/a:").map(|(project, _)| project)
                != Some(reference.project_ref())
            {
                return Err(Error::Denied("Sandbox outside the bound Project"));
            }
        }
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
        scope,
        pattern.as_str(),
        &placement,
    )?;
    Ok(ReadWindow {
        scope,
        pattern,
        placement,
        tail: projection.indexed_through,
        codec,
    })
}

/// Mint a reader-bound baseline inside the producer's registration transaction.
pub(crate) fn starting_checkpoint(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    origin: &str,
    subject: &str,
) -> Result<String> {
    let window = read_scope(tx, actor, ReadScope::host(origin), subject)?;
    event_placement::admit(tx, actor, &window.placement)?;
    window.codec.seal(window.tail)
}

fn read_page<E>(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    window: &ReadWindow<'_>,
    mut position: StorePos,
    budget: &mut PageBudget,
    mut project: impl FnMut(EventCandidate, EventEnvelope) -> E,
) -> Result<EventReadOutcome<E>> {
    let placement = &window.placement;
    let Some(placement_snapshot) = event_placement::snapshot(tx, actor, placement)? else {
        return Ok(EventReadOutcome::CheckpointStale);
    };
    if event_retention::position_is_expired(tx, position, now())? {
        return Ok(EventReadOutcome::CheckpointExpired);
    }
    let fence = EventScanFence::capture(tx)?;
    let mut events = Vec::with_capacity(budget.limit);
    let mut authority_cache =
        HashMap::<String, EventAuthorization<agent_owner::AgentAccessEvidence>>::new();
    let mut visible_evidence = HashMap::<String, agent_owner::AgentAccessEvidence>::new();
    // One read snapshot and caller. Native decoding and later wakes reauthorize.
    let mut manifests = HashMap::<String, EventAuthorization<()>>::new();

    while events.len() < budget.limit && budget.scan_left > 0 {
        let result = event_scan::scan_events(
            tx,
            &fence,
            position,
            &window.pattern,
            budget.scan_left,
            || {
                // Exact metadata visibility is fixed by this read transaction.
                // Recheck once at the page boundary, not twice per Event.
                if matches!(placement_snapshot, EventPlacementSnapshot::Metadata { .. }) {
                    Ok(EventPlacement::Current)
                } else {
                    event_placement::state(tx, actor, placement, &placement_snapshot)
                }
            },
            |source| {
                event_authority::observer_source_visibility(
                    tx,
                    actor,
                    placement,
                    &placement_snapshot,
                    source,
                    &mut authority_cache,
                )
            },
            |candidate, _source_evidence| {
                event_authority::candidate_envelope(candidate)?.authorize_manifest(|manifest| {
                    if let Some(known) = manifests.get(manifest) {
                        return Ok(known.clone());
                    }
                    let result = event_authority::manifest_authority(tx, actor, manifest)?;
                    manifests.insert(manifest.to_owned(), result.clone());
                    Ok(result)
                })
            },
        )?;
        match result {
            EventScanResult::Candidate {
                candidate,
                examined: scanned,
            } => {
                budget.scan_left -= scanned;
                let event_scan::EventScanCandidate {
                    event,
                    source_evidence,
                    candidate_evidence,
                } = *candidate;
                if let Some(source) = source_evidence {
                    visible_evidence
                        .entry(source.agent_ref)
                        .or_insert(source.access);
                }
                position = event.position;
                if window
                    .scope
                    .schema
                    .is_none_or(|schema| candidate_evidence.schema.as_ref() == Some(schema))
                {
                    events.push(project(event, candidate_evidence));
                }
            }
            EventScanResult::ProvenSkip {
                through,
                examined: scanned,
            } => {
                budget.scan_left -= scanned;
                position = through;
            }
            EventScanResult::End { through, examined } => {
                budget.scan_left -= examined;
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
        next: window.codec.seal(position)?,
        events,
    }))
}

pub(crate) fn project_event(
    mut candidate: EventCandidate,
    envelope: EventEnvelope,
) -> EventReadEvent {
    EventReadEvent {
        data: event_authority::take_read_data(&mut candidate),
        id: candidate.event_id,
        subject: candidate.subject,
        event_rev: candidate.event_rev,
        // Metadata access does not disclose the editor's login.
        actor: envelope.actor.filter(|_| {
            !matches!(
                candidate.source.kind,
                EventSourceKind::Principal | EventSourceKind::Sandbox
            )
        }),
        turn: envelope.turn,
        causal_root: envelope.causal_root,
        causal_hop: envelope.causal_hop,
        schema: envelope.schema,
    }
}
