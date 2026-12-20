//! Final DL-200 delivery cutover from v36 Job-only wake ownership.
//!
//! The cutover is one Store transaction. Legacy source JSON remains frozen
//! compatibility truth for pre-cutover revisions only; all new delivery uses the
//! normal DL-200 subscription/EventInput owner.

use crate::{
    actor_admission, actor_queue, agent_job_events, agent_owner, db, durability, event_authority,
    event_input, event_placement::EventSelectorPlacement, event_projection, event_scan,
    event_source, event_subscription, history_owner, now, Error, EventReadyInput, PrincipalId,
    QueueState, Result,
};
use aw_tools::{
    event_subject::{EventPattern, EventSubject},
    job_event::{JobEventDelivery, JobWakeMode, SourceEventBook, SourceEventSubscriptionRef},
};
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension, Row};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_LEGACY_SOURCES: usize = 16_384;
const MAX_LEGACY_SESSIONS: usize = 16_384;

impl crate::SessionStore {
    /// Capture the actual scanner generation, not just the reusable subject.
    pub fn translated_event_wake_rules_for_agent(
        &self,
        session: &str,
        branch: &str,
        limit: usize,
    ) -> Result<Vec<event_subscription::EventSubscriptionView>> {
        if limit == 0 || limit > 4096 {
            return Err(Error::Limit(
                "legacy Event compatibility target limit must be 1..4096",
            ));
        }
        let connection = self.connection()?;
        if !compat_schema_active(&connection)? {
            return Ok(Vec::new());
        }
        let mut query = db(connection.prepare(
            "SELECT e.subject,e.generation,e.state,e.created_by,e.authority_ref,e.created_at,
                    0,c.recipient_ref
             FROM event_legacy_subscription_compat c
             JOIN agent_job_event_sources s ON s.source_ref=c.source_ref
             JOIN event_subscriptions_current e
               ON e.recipient_ref=c.recipient_ref AND e.subject=c.subject
             WHERE s.session_id=?1 AND s.branch_id=?2 AND e.state='active'
               AND (c.shadow_existing OR c.legacy_generation=e.generation)
               AND NOT EXISTS(SELECT 1 FROM event_one_shot_subscriptions o
                              WHERE (o.recipient_ref,o.subject,o.generation)=(e.recipient_ref,e.subject,e.generation))
             ORDER BY c.recipient_ref,c.subject LIMIT ?3",
        ))?;
        let rows = db(
            query.query_map(params![session, branch, (limit + 1) as i64], |row| {
                event_subscription::subscription_view(row.get::<_, String>(7)?, row)
            }),
        )?;
        let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        if rows.len() > limit {
            return Err(Error::Limit(
                "legacy Event compatibility target bound exceeded",
            ));
        }
        Ok(rows)
    }

    /// Read one ActorQueue window for the open recipient's original writer.
    /// Acceptance survives close or writer turnover; readiness does not.
    pub fn pending_translated_event_wakes(
        &self,
        owner: &PrincipalId,
        recipient_ref: &str,
        writer_epoch: u64,
    ) -> Result<Vec<EventReadyInput>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred))?;
        if !compat_schema_active(&tx)? {
            return Ok(Vec::new());
        }
        let (session, branch) = agent_owner::key_for_ref(&tx, recipient_ref)?;
        let recipient = agent_owner::AgentKey::new(&session, &branch);
        actor_queue::require_metadata_owner_in(&tx, owner, recipient.session)?;
        if agent_owner::lifecycle(&tx, recipient)?.0 != "open" {
            return Ok(Vec::new());
        }
        crate::workspace_writer::verify_writer_epoch_for_session(
            &tx,
            recipient.session,
            writer_epoch,
        )?;
        let limit = actor_queue::MAX_PENDING_PER_RECIPIENT;
        // Each skipped queue-mode delivery has its own original audit fact.
        let scan_limit = actor_queue::MAX_EVENTS + limit;
        let mut query = db(tx.prepare_cached(event_input::PENDING_TRANSLATED_INPUT_SQL))?;
        let mut rows = db(query.query(params![
            recipient_ref,
            recipient.session,
            recipient.branch,
            scan_limit + 1
        ]))?;
        let mut ready = Vec::new();
        let mut queue = None;
        let mut scanned = 0;
        while let Some(row) = db(rows.next())? {
            if scanned == scan_limit {
                return Err(Error::Limit("legacy EventInput scan bound exceeded"));
            }
            scanned += 1;
            let delivery_id = db(row.get_ref(event_input::LEGACY_INPUT_COLUMNS))?
                .as_str()
                .map_err(|_| Error::Storage("invalid legacy EventInput identity"))?;
            let input = event_input::LegacyInput::read(row, delivery_id)?
                .ok_or(Error::Storage("translated wake is missing its sidecar"))?;
            let cutover = input
                .cutover
                .ok_or(Error::Storage("translated wake is not a Queue input"))?;
            // No audit snapshot for recipients without translated queue work.
            let facts = match &queue {
                Some(facts) => facts,
                None => queue.insert(WakeQueueFacts::read_in(&tx, recipient.session)?),
            };
            // Older v54 openers may already have bridged an accepted wake.
            // Preserve both records; never project the duplicate into the Queue.
            if input.revision < cutover {
                let id = actor_queue::job_event_queue_id(
                    input.source,
                    input.revision,
                    input.recipient,
                    input.generation,
                );
                if let Some(original) = facts.original_continuations.get(&id) {
                    original.require(input.source, input.revision, recipient)?;
                    continue;
                }
            }
            if facts.nonpending.contains(delivery_id) {
                continue;
            }
            ready.push(EventReadyInput {
                delivery_id: delivery_id.to_owned(),
                payload: event_input::translated_queue_payload(input.source, input.revision),
                source_ref: input.source.to_owned(),
            });
            if ready.len() == limit {
                break;
            }
        }
        Ok(ready)
    }
}

/// A translated Job wake belongs only to the subscription live at cutover.
/// Accepted Inputs (including pending wakes) own their provenance separately.
pub(crate) fn retire_translation_in(
    connection: &Connection,
    recipient_ref: &str,
    subject: Option<&str>,
) -> Result<()> {
    if !compat_schema_active(connection)? {
        return Ok(());
    }
    if let Some(subject) = subject {
        db(connection.execute(
            "DELETE FROM event_legacy_subscription_compat WHERE recipient_ref=?1 AND subject=?2",
            params![recipient_ref, subject],
        ))?;
    } else {
        db(connection.execute(
            "DELETE FROM event_legacy_subscription_compat WHERE recipient_ref=?1",
            [recipient_ref],
        ))?;
    }
    Ok(())
}

fn compat_schema_active(connection: &Connection) -> Result<bool> {
    let version: i64 = db(connection.pragma_query_value(None, "user_version", |row| row.get(0)))?;
    Ok(version >= 54)
}

// A lost source ACK can leave a delivery pending after the recipient took
// custody. Any disposition of that exact queue item precludes another Input.
fn already_queued(
    connection: &Connection,
    source: &str,
    rev: u64,
    recipient_ref: &str,
    recipient: agent_owner::AgentKey<'_>,
    generation: u64,
) -> Result<bool> {
    let id = actor_queue::job_event_queue_id(source, rev, recipient_ref, generation);
    let Some(original) = actor_queue::fact_by_id_in(
        connection,
        recipient.session,
        &id,
        actor_queue::QueueEnd::Original,
    )?
    else {
        return Ok(false);
    };
    LegacyQueueCustody::from_fact(original).require(source, rev, recipient)?;
    Ok(true)
}

// Keep the first continuation's proof, never its subsequent disposition or
// secret locator. Only translated delivery IDs need the latest disposition.
#[derive(Default)]
struct WakeQueueFacts {
    original_continuations: BTreeMap<String, LegacyQueueCustody>,
    nonpending: BTreeSet<String>,
}

impl WakeQueueFacts {
    fn read_in(connection: &Connection, session: &str) -> Result<Self> {
        let mut wakes = Self::default();
        actor_queue::scan_events(connection, session, |mut fact| {
            let id = std::mem::take(&mut fact.request.request_id);
            if id.starts_with(actor_queue::JOB_EVENT_QUEUE_ID_PREFIX) {
                wakes
                    .original_continuations
                    .entry(id)
                    .or_insert_with(|| LegacyQueueCustody::from_fact(fact));
            } else if id.starts_with(event_input::LEGACY_DELIVERY_ID_PREFIX) {
                if fact.state == QueueState::Pending {
                    wakes.nonpending.remove(&id);
                } else {
                    wakes.nonpending.insert(id);
                }
            }
        })?;
        Ok(wakes)
    }
}

struct LegacyQueueCustody {
    session: String,
    branch: String,
    sender: String,
    payload_sha256: String,
    original: bool,
}

impl LegacyQueueCustody {
    fn from_fact(fact: actor_queue::ActorQueueFact) -> Self {
        Self {
            original: fact.is_original_custody(),
            session: fact.request.session_id,
            branch: fact.request.branch_id,
            sender: fact.request.sender,
            payload_sha256: fact.payload_sha256,
        }
    }

    fn require(&self, source: &str, rev: u64, recipient: agent_owner::AgentKey<'_>) -> Result<()> {
        if self.session != recipient.session {
            return Err(Error::Storage("invalid Queue audit identity"));
        }
        if !self.original {
            return Err(Error::Storage("invalid original Queue custody"));
        }
        if self.branch != recipient.branch
            || self.sender != legacy_queue_sender(source)
            || self.payload_sha256
                != actor_queue::hash_payload(
                    event_input::translated_queue_payload(source, rev).as_bytes(),
                )
        {
            return Err(Error::Storage("legacy Job wake custody mismatch"));
        }
        Ok(())
    }
}

/// A pre-cutover projection can overlap the original Queue. Its sidecar
/// cannot redirect that proof away from the accepted Input's recipient.
pub(crate) fn require_unique_delivery(
    connection: &Connection,
    source: &str,
    rev: u64,
    recipient_ref: &str,
    recipient: agent_owner::AgentKey<'_>,
    generation: u64,
) -> Result<()> {
    let (session, branch) = agent_owner::key_for_ref(connection, recipient_ref)?;
    if agent_owner::AgentKey::new(&session, &branch) != recipient {
        return Err(Error::Storage("legacy EventInput recipient mismatch"));
    }
    if already_queued(
        connection,
        source,
        rev,
        recipient_ref,
        recipient,
        generation,
    )? {
        return Err(Error::Conflict(
            "legacy Job wake already has queue custody; inspect original Input",
        ));
    }
    Ok(())
}

pub(crate) fn cutover_all_in(connection: &Connection) -> Result<()> {
    if connection.is_autocommit() {
        return Err(Error::Storage(
            "Event delivery cutover requires the schema-owner transaction",
        ));
    }
    // Materialize only the ordered keys before updating the source table.
    // Decode one book and backlog at a time in this same migration transaction.
    for source_ref in legacy_source_refs(connection)? {
        cutover_source_in(connection, &source_ref)?;
    }
    attach_accepted_legacy_input_sidecars(connection)?;
    Ok(())
}

fn legacy_source_refs(connection: &Connection) -> Result<Vec<String>> {
    let mut query = db(connection
        .prepare("SELECT source_ref FROM agent_job_event_sources ORDER BY source_ref LIMIT ?1"))?;
    let rows = db(query.query_map([(MAX_LEGACY_SOURCES + 1) as i64], |row| row.get(0)))?;
    let refs = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    if refs.len() > MAX_LEGACY_SOURCES {
        return Err(Error::Limit(
            "legacy Event delivery source count exceeds cutover bound",
        ));
    }
    Ok(refs)
}

fn legacy_source_in(
    connection: &Connection,
    source_ref: &str,
) -> Result<(SourceEventBook, Vec<JobEventDelivery>)> {
    let mut query = db(connection.prepare_cached(
        "SELECT event_book_json,pending_deliveries_json FROM agent_job_event_sources
         WHERE source_ref=?1",
    ))?;
    let mut rows = db(query.query([source_ref]))?;
    let row = db(rows.next())?.ok_or(Error::Storage("legacy Event source unavailable"))?;
    let payload = |column, error| {
        db(row.get_ref(column))?
            .as_str()
            .map_err(|_| Error::Storage(error))
    };
    let book_error = "cannot decode legacy Event source book";
    let book: SourceEventBook =
        serde_json::from_str(payload(0, book_error)?).map_err(|_| Error::Storage(book_error))?;
    book.validate().map_err(Error::Storage)?;
    let pending_error = "cannot decode legacy Event pending deliveries";
    let mut pending: Vec<JobEventDelivery> = serde_json::from_str(payload(1, pending_error)?)
        .map_err(|_| Error::Storage(pending_error))?;
    for delivery in &pending {
        delivery.validate().map_err(Error::Storage)?;
        if delivery.source_ref != source_ref {
            return Err(Error::Storage(
                "legacy pending delivery escaped its source owner",
            ));
        }
    }
    // Older books may have no projected Events. Materialize Result
    // before its coalesced Settled even if pending JSON was reordered.
    pending.sort_by_key(|d| (d.event_rev, d.event));
    Ok((book, pending))
}

fn cutover_source_in(connection: &Connection, source_ref: &str) -> Result<()> {
    let (book, pending) = legacy_source_in(connection, source_ref)?;
    let expected_next = book.next_event_revision().map_err(Error::Storage)?;
    let cutover = event_source::cutover_delivery_in(connection, source_ref, expected_next)?;

    for subscription in book.subscription_refs() {
        install_compat_subscription(connection, source_ref, subscription, cutover)?;
    }

    for delivery in pending {
        if delivery.event_rev >= cutover {
            return Err(Error::Storage(
                "legacy pending delivery crossed the durable cutover revision",
            ));
        }
        // Replacement leaves old pending JSON behind. A copy cannot
        // recreate a removed rule or authorize its successor.
        if book.generation_for(&delivery.recipient_ref) != Some(delivery.subscription_generation) {
            continue;
        }
        bridge_pending_delivery(connection, &delivery)?;
    }

    db(connection.execute(
        "UPDATE agent_job_event_sources
         SET pending_deliveries_json='[]',updated_at=?1
         WHERE source_ref=?2",
        params![now(), source_ref],
    ))?;
    Ok(())
}

fn install_compat_subscription(
    connection: &Connection,
    source_ref: &str,
    subscription: SourceEventSubscriptionRef<'_>,
    cutover_rev: u64,
) -> Result<()> {
    let SourceEventSubscriptionRef {
        recipient_ref,
        recipient_authority_ref,
        generation,
        rules,
    } = subscription;
    if rules.is_empty() {
        return Ok(());
    }
    let Some(wake) = agent_job_events::wake_admission_in(connection, recipient_authority_ref)?
    else {
        return Ok(());
    };
    if wake.recipient_ref != recipient_ref || wake.authority_ref != recipient_authority_ref {
        return Err(Error::Storage(
            "legacy Event subscription wake authority identity changed",
        ));
    }
    let actor = PrincipalId::new(wake.actor)?;
    let Some((recipient_session, recipient_branch)) =
        agent_owner::key_for_ref_optional(connection, recipient_ref)?
    else {
        return Ok(());
    };
    let recipient = agent_owner::AgentKey::new(&recipient_session, &recipient_branch);
    let (lifecycle, _) = agent_owner::lifecycle(connection, recipient)?;
    if lifecycle != "open" {
        return Ok(());
    }
    let (access, permission) =
        match event_subscription::authorize_management(connection, &actor, recipient) {
            Ok(value) => value,
            Err(Error::Denied(_)) => return Ok(()),
            Err(other) => return Err(other),
        };

    for rule in rules.as_slice() {
        let subject = EventPattern::from(
            EventSubject::from_resource_ref(source_ref, rule.event.as_str())
                .map_err(|_| Error::Storage("legacy Event source is not canonical"))?,
        );
        let placement = EventSelectorPlacement::from_pattern(&subject)?;
        match crate::event_placement::admit(connection, &actor, &placement) {
            Ok(_) => {}
            Err(Error::Denied(_)) => continue,
            Err(other) => return Err(other),
        }

        let projection = event_projection::snapshot(connection)?;
        if !projection.usable {
            return Err(Error::Storage(
                "Event projection is unavailable during delivery cutover",
            ));
        }
        let token = placement.token(&projection.scope);
        let at = now();
        let existing =
            event_subscription::subscription_row(connection, recipient_ref, subject.as_str())?;
        if let Some(existing) = &existing {
            if existing.state != "active"
                || existing.store_id != projection.scope.id().as_str()
                || existing.restore_generation != projection.scope.restore_generation()
                || existing.placement_kind != placement.kind()
                || existing.placement_ref != placement.reference()
                || existing.placement_token != token
            {
                return Err(Error::Conflict(
                    "legacy Event cutover collides with an incompatible DL-200 subscription",
                ));
            }
        } else {
            let baseline = projection.indexed_through.get();
            db(connection.execute(
                "INSERT INTO event_subscriptions_current(
                     recipient_ref,subject,placement_kind,placement_ref,placement_token,
                     store_id,restore_generation,generation,baseline_position,scan_position,
                     created_by,authority_ref,recipient_permission,recipient_access_generation,
                     recipient_grant_revision,recipient_acl_revision,recipient_is_owner,
                     state,lag_reason,created_at,updated_at
                 ) VALUES(
                     ?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,
                     ?10,?11,?12,?13,?14,?15,?16,'active',NULL,?17,?17
                 )",
                params![
                    recipient_ref,
                    subject.as_str(),
                    placement.kind(),
                    placement.reference(),
                    token.as_slice(),
                    projection.scope.id().as_str(),
                    projection.scope.restore_generation(),
                    generation,
                    baseline,
                    actor.as_str(),
                    recipient_authority_ref,
                    permission,
                    access.access_generation.as_slice(),
                    access.grant_revision,
                    access.acl_revision,
                    i64::from(access.owner),
                    at,
                ],
            ))?;
        }
        db(connection.execute(
            "INSERT INTO event_legacy_subscription_compat(
                 recipient_ref,subject,source_ref,event_name,legacy_generation,mode,
                 cutover_rev,shadow_existing,legacy_created_by,legacy_authority_ref,created_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                recipient_ref,
                subject.as_str(),
                source_ref,
                rule.event.as_str(),
                generation,
                effective_mode(rule.mode).as_str(),
                cutover_rev,
                existing.is_some(),
                actor.as_str(),
                recipient_authority_ref,
                at,
            ],
        ))?;
    }
    Ok(())
}

fn bridge_pending_delivery(connection: &Connection, delivery: &JobEventDelivery) -> Result<()> {
    let subject = EventSubject::from_resource_ref(&delivery.source_ref, delivery.event.as_str())
        .map_err(|_| Error::Storage("legacy bridge Event source is not canonical"))?;
    let Some(subscription) = event_subscription::subscription_row(
        connection,
        &delivery.recipient_ref,
        subject.as_str(),
    )?
    else {
        return Ok(());
    };
    let Some(rule) = event_input::legacy_compat(connection, &subscription)? else {
        // No live translation passed admission. A native row is not a grant.
        return Ok(());
    };
    let mode = effective_mode(delivery.mode);
    if rule.mode != mode.as_str()
        || rule.legacy_generation != delivery.subscription_generation
        || rule.legacy_authority_ref != delivery.recipient_authority_ref
    {
        return Err(Error::Storage(
            "legacy pending Event disagrees with translated subscription",
        ));
    }
    // Only an admitted rule has a current recipient whose custody we can inspect.
    if mode == JobWakeMode::Queue {
        let (session, branch) = agent_owner::key_for_ref(connection, &delivery.recipient_ref)?;
        if already_queued(
            connection,
            &delivery.source_ref,
            delivery.event_rev,
            &delivery.recipient_ref,
            agent_owner::AgentKey::new(&session, &branch),
            delivery.subscription_generation,
        )? {
            return Ok(());
        }
    }
    let candidate = ensure_legacy_candidate(connection, delivery)?;
    let creator = PrincipalId::new(rule.legacy_created_by.clone())?;
    let placement = EventSelectorPlacement::from_stored(
        &subscription.placement_kind,
        subscription.placement_ref.clone(),
    )?;
    let mut cache =
        HashMap::<String, event_scan::EventAuthorization<agent_owner::AgentAccessEvidence>>::new();
    let source = match event_authority::source_visibility(
        connection,
        &creator,
        &placement,
        &candidate.source,
        &mut cache,
    )? {
        event_scan::EventAuthorization::Allow(evidence) => evidence,
        event_scan::EventAuthorization::Deny => return Ok(()),
        event_scan::EventAuthorization::Unknown => {
            return Err(Error::Conflict(
                "legacy pending Event source authority is unavailable at cutover",
            ))
        }
    };
    let envelope = match event_authority::candidate_authority(connection, &creator, &candidate)? {
        event_scan::EventAuthorization::Allow(envelope) => envelope,
        event_scan::EventAuthorization::Deny => return Ok(()),
        event_scan::EventAuthorization::Unknown => {
            return Err(Error::Conflict(
                "legacy pending Event disclosure authority is unavailable at cutover",
            ))
        }
    };

    match event_input::admit_subscription_candidate(
        connection,
        &subscription,
        &candidate,
        &event_authority::EventInputSource::Agent(source),
        &envelope,
        event_input::DeliveryRoute::Bridge(&rule),
    )? {
        event_input::EventInputAdmission::Accepted { .. }
        | event_input::EventInputAdmission::Deduplicated { .. }
        | event_input::EventInputAdmission::ProvenDenied => Ok(()),
        event_input::EventInputAdmission::AuthorizationUnavailable
        | event_input::EventInputAdmission::PlacementStale => Err(Error::Conflict(
            "legacy pending Event cannot be safely bridged at cutover",
        )),
    }
}

fn ensure_legacy_candidate(
    connection: &Connection,
    delivery: &JobEventDelivery,
) -> Result<event_scan::EventCandidate> {
    if let Some(candidate) = event_scan::candidate_by_source_revision_name(
        connection,
        &delivery.source_ref,
        delivery.event_rev,
        delivery.event.as_str(),
    )? {
        return Ok(candidate);
    }

    let subject = EventSubject::from_resource_ref(&delivery.source_ref, delivery.event.as_str())
        .map_err(|_| Error::Storage("legacy bridge Event source is not canonical"))?;
    let source_agent_ref = subject
        .source_agent_ref()
        .ok_or(Error::Storage("legacy Job Event source has no Agent root"))?;
    let manifest = history_owner::event_input_manifest(connection, source_agent_ref, None)?;
    let mut envelope = serde_json::json!({
        "version": event_projection::EVENT_MARKER_VERSION,
        "subject": subject.as_str(),
        "event_rev": delivery.event_rev,
        "causal_hop": 0,
        "disclosure_manifest": manifest,
    });
    if let Some(turn) = turn_from_source_ref(&delivery.source_ref)? {
        envelope
            .as_object_mut()
            .expect("legacy bridge envelope is an object")
            .insert("turn".into(), serde_json::Value::from(turn));
    }
    let mut payload = serde_json::Map::with_capacity(1);
    payload.insert(event_projection::EVENT_MARKER.to_owned(), envelope);

    let event_id = legacy_event_id(
        &delivery.source_ref,
        delivery.event_rev,
        delivery.event.as_str(),
    );
    let txid = durability::tx_id()?;
    let entity_id = format!("{:x}", Sha256::digest(delivery.source_ref.as_bytes()));
    durability::commit_event_position_with_id(
        connection,
        &event_id,
        &txid,
        "event.legacy_bridged",
        "event_source",
        &entity_id,
        None,
        serde_json::Value::Object(payload),
    )?;
    event_scan::candidate_by_source_revision_name(
        connection,
        &delivery.source_ref,
        delivery.event_rev,
        delivery.event.as_str(),
    )?
    .ok_or(Error::Storage(
        "legacy bridge Event was not projected atomically",
    ))
}

fn legacy_event_id(source_ref: &str, event_rev: u64, event_name: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-legacy-event-fact-v1\0");
    for part in [source_ref.as_bytes(), event_name.as_bytes()] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.update(event_rev.to_be_bytes());
    format!("evl_{:x}", hash.finalize())
}

fn turn_from_source_ref(source_ref: &str) -> Result<Option<u64>> {
    for segment in source_ref.split('/') {
        if let Some(turn) = segment.strip_prefix("t:") {
            let turn = turn
                .parse::<u64>()
                .ok()
                .filter(|value| *value != 0 && value.to_string() == turn)
                .ok_or(Error::Storage("legacy Event Turn source is invalid"))?;
            return Ok(Some(turn));
        }
    }
    Ok(None)
}

fn effective_mode(mode: JobWakeMode) -> JobWakeMode {
    match mode {
        JobWakeMode::Auto | JobWakeMode::Queue => JobWakeMode::Queue,
        JobWakeMode::Steer => JobWakeMode::Steer,
        JobWakeMode::Interrupt => JobWakeMode::Interrupt,
    }
}

fn attach_accepted_legacy_input_sidecars(connection: &Connection) -> Result<()> {
    let source_roots = legacy_source_hashes(connection)?;
    let mut query = db(connection.prepare("SELECT id FROM sessions ORDER BY id LIMIT ?1"))?;
    let mut rows = db(query.query([MAX_LEGACY_SESSIONS + 1]))?;
    // Only sidecar and manifest rows are written; the Session inventory is
    // unchanged within the enclosing schema-owner transaction.
    for index in 0..=MAX_LEGACY_SESSIONS {
        let Some(row) = db(rows.next())? else { break };
        if index == MAX_LEGACY_SESSIONS {
            return Err(Error::Limit(
                "legacy Event Input Session count exceeds cutover bound",
            ));
        }
        let session = db(row.get_ref(0))?
            .as_str()
            .map_err(|_| Error::Storage("invalid legacy Event Input Session ID"))?;
        let mut queues =
            BTreeMap::<String, (Option<LegacyQueueCustody>, crate::ActorQueueFact)>::new();
        actor_queue::scan_events(connection, session, |fact| {
            let id = &fact.request.request_id;
            if !id.starts_with(actor_queue::JOB_EVENT_QUEUE_ID_PREFIX) {
                return;
            }
            if let Some((original, latest)) = queues.get_mut(id) {
                let previous = std::mem::replace(latest, fact);
                original.get_or_insert_with(|| LegacyQueueCustody::from_fact(previous));
            } else {
                queues.insert(id.clone(), (None, fact));
            }
        })?;
        if queues.is_empty() {
            continue;
        }
        let candidates: Vec<_> = queues
            .into_iter()
            .filter(|(_, (_, latest))| latest.state != QueueState::Pending)
            .map(|(queue_id, (original, latest))| {
                (
                    actor_queue::queued_input_request_id(session, &queue_id),
                    original,
                    latest,
                )
            })
            .collect();
        // Keep exact candidates, but decode the whole bounded Input audit.
        let mut inputs: BTreeMap<_, _> = candidates
            .iter()
            .map(|(input_id, ..)| (input_id.as_str(), None))
            .collect();
        actor_admission::scan_events(connection, session, |fact| {
            if let Some(current) = inputs.get_mut(fact.admission.request_id.as_str()) {
                *current = Some(fact);
            }
        })?;
        for (input_id, original, queue) in &candidates {
            let Some(Some(input)) = inputs.get(input_id.as_str()) else {
                continue;
            };
            if !matches!(
                input.state,
                actor_admission::InputAdmissionState::Accepted
                    | actor_admission::InputAdmissionState::Dispatching
                    | actor_admission::InputAdmissionState::Settled
                    | actor_admission::InputAdmissionState::Unknown
                    | actor_admission::InputAdmissionState::Inspected
            ) {
                continue;
            }
            // The disposition proves delivery to the accepted Input. It does not
            // select the source. Missing original proof keeps a protected ceiling.
            let source = original
                .as_ref()
                .filter(|fact| {
                    fact.original
                        && fact.session == queue.request.session_id
                        && fact.branch == queue.request.branch_id
                })
                .and_then(|fact| source_roots.get(&fact.sender))
                .and_then(Option::as_deref);
            attach_legacy_input_sidecar(connection, queue, input, source)?;
        }
    }
    let mut insert = db(connection.prepare(
        "INSERT INTO legacy_event_input_compat_audience(
             input_request_id,ordinal,domain_handle,principal_kind,principal_handle
         ) SELECT ?1,0,w.domain_id,'user',?2
           FROM legacy_event_input_compat i JOIN sessions s ON s.id=i.session_id
           JOIN workspaces w ON w.workspace_id=s.workspace_id WHERE i.input_request_id=?1",
    ))?;
    audited_audiences(
        connection,
        "SELECT input_request_id,audited_user FROM audited",
        |row, user| {
            if db(insert.execute(params![db(row.get::<_, String>(0))?, user]))? != 1 {
                return Err(Error::Storage("legacy Event Input Domain unavailable"));
            }
            Ok(())
        },
    )
}

fn legacy_queue_sender(source: &str) -> String {
    format!("job-event:{:x}", Sha256::digest(source.as_bytes()))
}

fn legacy_source_hashes(connection: &Connection) -> Result<HashMap<String, Option<String>>> {
    let mut query = db(connection
        .prepare("SELECT source_ref FROM event_sources_current ORDER BY source_ref LIMIT ?1"))?;
    let mut rows = db(query.query([MAX_LEGACY_SOURCES + 1]))?;
    let mut map = HashMap::<String, Option<String>>::new();
    for index in 0..=MAX_LEGACY_SOURCES {
        let Some(row) = db(rows.next())? else { break };
        if index == MAX_LEGACY_SOURCES {
            return Err(Error::Limit(
                "Event source count exceeds legacy provenance bridge bound",
            ));
        }
        let source_ref = db(row.get_ref(0))?
            .as_str()
            .map_err(|_| Error::Storage("invalid stored Event source ref"))?;
        let subject = EventSubject::from_resource_ref(source_ref, "result")
            .map_err(|_| Error::Storage("stored Event source ref is not canonical"))?;
        let root = subject.source_agent_ref();
        map.entry(legacy_queue_sender(source_ref))
            .and_modify(|existing| {
                if existing.as_deref() != root {
                    *existing = None;
                }
            })
            .or_insert_with(|| root.map(str::to_owned));
    }
    Ok(map)
}

fn attach_legacy_input_sidecar(
    connection: &Connection,
    queue: &crate::ActorQueueFact,
    input: &crate::ActorInputFact,
    source_agent_ref: Option<&str>,
) -> Result<()> {
    if !queue.matches_input(&input.admission) {
        return Err(Error::Storage(
            "legacy Event queue and accepted Input disagree on delivery",
        ));
    }
    let existing: Option<(String, String, u64)> = db(connection
        .query_row(
            "SELECT queue_request_id,branch_id,turn_id
             FROM legacy_event_input_compat WHERE input_request_id=?1",
            [&input.admission.request_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional())?;
    if let Some(existing) = existing {
        if existing
            != (
                queue.request.request_id.clone(),
                input.admission.branch_id.clone(),
                input.admission.turn_id,
            )
        {
            return Err(Error::Storage(
                "legacy Event Input compatibility identity changed",
            ));
        }
        return Ok(());
    }

    let manifest = history_owner::legacy_protected_input_manifest(
        connection,
        &input.admission.request_id,
        source_agent_ref,
    )?;
    db(connection.execute(
        "INSERT INTO legacy_event_input_compat(
             input_request_id,queue_request_id,session_id,branch_id,turn_id,
             source_agent_ref,manifest_digest,created_at
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            input.admission.request_id,
            queue.request.request_id,
            input.admission.session_id,
            input.admission.branch_id,
            input.admission.turn_id,
            source_agent_ref,
            manifest,
            now(),
        ],
    ))?;
    Ok(())
}

// Runtime sender/target are Actor addresses, never user identities. Join the
// original admission (not a later inspection) to its immutable security twin.
// One pass over the ledgers, not one scan per compatibility Input or read.
fn audited_audiences(
    connection: &Connection,
    projection: &str,
    mut visit: impl FnMut(&Row<'_>, &str) -> Result<()>,
) -> Result<()> {
    if !db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM legacy_event_input_compat)",
        [],
        |r| r.get::<_, bool>(0),
    ))? {
        return Ok(());
    }
    let mut query = db(connection.prepare(&format!(
        "WITH initial AS (
             SELECT i.input_request_id, min(a.seq) AS seq
             FROM audit a JOIN legacy_event_input_compat i
               ON i.input_request_id=json_extract(a.data_json,'$.admission.request_id')
              AND i.session_id=a.session_id
              AND i.branch_id=json_extract(a.data_json,'$.admission.branch_id')
              AND i.turn_id=json_extract(a.data_json,'$.admission.turn_id')
             WHERE a.action=?1 AND json_extract(a.data_json,'$.state') IN ('prepared','accepted')
             GROUP BY i.input_request_id
         ), audited AS (
             SELECT i.input_request_id,
                    CASE WHEN count(s.seq)=1 THEN min(s.actor_user_id) END AS audited_user
             FROM legacy_event_input_compat i
             LEFT JOIN initial o USING(input_request_id)
             LEFT JOIN audit a ON a.seq=o.seq
             LEFT JOIN security_audit_events s
               ON s.action=?1 AND s.resource_type='session' AND s.resource_id=i.session_id
              AND s.outcome='allowed' AND s.created_at=a.created_at AND s.metadata_json=a.data_json
              AND s.store_id=(SELECT value FROM store_meta WHERE key='store_id')
             GROUP BY i.input_request_id
         ) {projection}"
    )))?;
    let mut rows = db(query.query([actor_admission::ACTION]))?;
    while let Some(row) = db(rows.next())? {
        let user = db(row.get::<_, Option<String>>(1))?.ok_or(Error::Storage(
            "legacy Event Input lacks a unique audited user",
        ))?;
        crate::stable_user_principal(&user)?;
        visit(row, &user)?;
    }
    Ok(())
}

// A v54 root references the original admission's one audited user. Never
// interpret current membership or a second audience row as that witness.
pub(crate) fn input_authority(
    connection: &Connection,
    input: &str,
) -> Result<(Option<String>, String)> {
    let mut query = db(connection.prepare_cached(
        "SELECT i.source_agent_ref, a.principal_kind, a.principal_handle
         FROM legacy_event_input_compat i
         JOIN legacy_event_input_compat_audience a USING(input_request_id)
         WHERE i.input_request_id=?1 LIMIT 2",
    ))?;
    let mut rows = db(query.query([input]))?;
    let row = db(rows.next())?.ok_or(Error::Storage("missing legacy Event Input audience"))?;
    let source = db(row.get(0))?;
    let kind: String = db(row.get(1))?;
    let user = db(row.get(2))?;
    if kind != "user" || db(rows.next())?.is_some() {
        return Err(Error::Storage("ambiguous legacy Event Input audience"));
    }
    Ok((source, user))
}

// Refuse mismatched sidecars left by an older opener; never rewrite history.
pub(crate) fn validate_audiences(connection: &Connection) -> Result<()> {
    audited_audiences(
        connection,
        "SELECT o.input_request_id,o.audited_user,count(a.ordinal),
                min(a.principal_kind),min(a.principal_handle)
         FROM audited o LEFT JOIN legacy_event_input_compat_audience a USING(input_request_id)
         GROUP BY o.input_request_id,o.audited_user",
        |row, user| {
            match db(row.get::<_, u64>(2))? {
                0 => return Err(Error::Storage("missing legacy Event Input audience")),
                1 if db(row.get_ref(3))? == ValueRef::Text(b"user") => (),
                _ => return Err(Error::Storage("ambiguous legacy Event Input audience")),
            }
            if db(row.get_ref(4))? != ValueRef::Text(user.as_bytes()) {
                return Err(Error::Storage(
                    "legacy Event Input audience differs from audited user",
                ));
            }
            Ok(())
        },
    )
}
