//! Replay-safe typed DL-200 EventInput admission.
//!
//! Accepted EventInputs are immutable Agent input facts. This is not a pending
//! Event queue: subscription scan position remains the sole Event backlog owner.

use crate::{
    agent_owner, db,
    event_authority::{self, EventEnvelope, EventInputSource},
    event_causal::{self, CausalScope},
    event_placement::{self, EventSelectorPlacement},
    event_scan::{EventAuthorization, EventCandidate},
    event_subscription::{self, StoredSubscription},
    json, now,
    store_scope::StoreScope,
    Error, PrincipalId, Result,
};
use rusqlite::{params, Connection, OptionalExtension, Row};
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;

const MAX_CAUSAL_DELIVERIES: u64 = 256;

pub(crate) fn native_queue_payload(
    subject: &str,
    source: &str,
    revision: u64,
    data: Option<&str>,
) -> Result<String> {
    let mut payload =
        serde_json::json!({"subject":subject,"source_ref":source,"event_rev":revision});
    if let Some(data) = data {
        payload["data"] = serde_json::from_str(data)
            .map_err(|_| Error::Storage("invalid EventInput metadata"))?;
    }
    Ok(payload.to_string())
}

pub(crate) fn queue_sender(source: &str) -> String {
    format!("event-input:{:x}", Sha256::digest(source.as_bytes()))
}

// Exact reads share the recipient and consumption gates. The journal never reads payloads.
macro_rules! unbound_input_sql {
    ($projection:literal) => {
        concat!(
            "SELECT i.causal_hop,",
            $projection,
            " FROM agent_event_inputs i
              WHERE i.delivery_id=?1 AND i.recipient_session_id=?2 AND i.recipient_branch_id=?3
                AND NOT EXISTS(SELECT 1 FROM runs WHERE event_input_delivery_id=?1)"
        )
    };
}

fn read_unbound_input<R>(
    c: &Connection,
    delivery_id: &str,
    recipient: agent_owner::AgentKey<'_>,
    sql: &str,
    read: impl FnOnce(&Row<'_>, u64) -> Result<R>,
) -> Result<R> {
    let mut query = db(c.prepare_cached(sql))?;
    let mut rows = db(query.query(params![delivery_id, recipient.session, recipient.branch]))?;
    let Some(row) = db(rows.next())? else {
        return Err(Error::Conflict(
            "EventInput is unavailable, belongs to another Agent, or is already bound",
        ));
    };
    let hop: u64 = db(row.get(0))?;
    if hop > 16 {
        return Err(Error::Storage("EventInput causal hop exceeds v1 bound"));
    }
    read(row, hop)
}

pub(crate) fn event_input_scope_for_turn(
    c: &Connection,
    delivery_id: &str,
    session: &str,
    branch: &str,
) -> Result<CausalScope> {
    read_unbound_input(
        c,
        delivery_id,
        agent_owner::AgentKey::new(session, branch),
        unbound_input_sql!("i.causal_root"),
        |row, parent_event_hop| {
            Ok(CausalScope {
                root: db(row.get(1))?,
                parent_event_hop,
            })
        },
    )
}

/// Reconstruct only the original payload, not an alternate delivery or disclosure grant.
pub(crate) fn require_queue_projection(
    c: &Connection,
    request: &crate::ActorQueueRequest,
    matches_payload: impl FnOnce(&str) -> bool,
) -> Result<()> {
    read_unbound_input(
        c,
        &request.request_id,
        agent_owner::AgentKey::new(&request.session_id, &request.branch_id),
        unbound_input_sql!("i.source_ref,i.event_rev,i.subject,i.data_json"),
        |row, _| {
            let text = |column| {
                db(row.get_ref(column))?
                    .as_str()
                    .map_err(|_| Error::Storage("invalid EventInput Queue identity"))
            };
            let source = text(1)?;
            let revision = db(row.get(2))?;
            let denied = Error::Denied("Queue projection differs from original EventInput");
            if request.target != crate::QueueTarget::Auto
                || request.priority != 0
                || request.sender != queue_sender(source)
            {
                return Err(denied);
            }
            let subject = text(3)?;
            let data = db(row.get_ref(4))?
                .as_str_or_null()
                .map_err(|_| Error::Storage("invalid EventInput metadata"))?;
            let payload = native_queue_payload(subject, source, revision, data)?;
            if !matches_payload(&payload) {
                return Err(denied);
            }
            Ok(())
        },
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EventInputAdmission {
    Accepted { delivery_id: String },
    Deduplicated { delivery_id: String },
    ProvenDenied,
    AuthorizationUnavailable,
    PlacementStale,
}

pub(crate) fn admit_subscription_candidate(
    connection: &Connection,
    expected: &StoredSubscription,
    candidate: &EventCandidate,
    preliminary_source: &EventInputSource,
    preliminary_envelope: &EventEnvelope,
) -> Result<EventInputAdmission> {
    let Some(current) = event_subscription::subscription_row(
        connection,
        &expected.recipient_ref,
        &expected.subject,
    )?
    else {
        return Ok(EventInputAdmission::ProvenDenied);
    };
    if current.state != "active"
        || current.generation != expected.generation
        || current.store_id != expected.store_id
        || current.restore_generation != expected.restore_generation
        || current.placement_kind != expected.placement_kind
        || current.placement_ref != expected.placement_ref
        || current.placement_token != expected.placement_token
    {
        return Ok(EventInputAdmission::ProvenDenied);
    }

    let scope = StoreScope::load(connection)?;
    if current.store_id != scope.id().as_str()
        || current.restore_generation != scope.restore_generation()
    {
        return Ok(EventInputAdmission::PlacementStale);
    }
    let placement = EventSelectorPlacement::from_stored(
        &current.placement_kind,
        current.placement_ref.clone(),
    )?;
    if current.placement_token != placement.token(&scope) {
        return Ok(EventInputAdmission::PlacementStale);
    }

    let creator = PrincipalId::new(current.created_by.clone())?;
    let placement_snapshot = match event_placement::admit_if_local(connection, &creator, &placement)
    {
        Ok(Some(snapshot)) => snapshot,
        Ok(None) => return Ok(EventInputAdmission::PlacementStale),
        Err(Error::Denied(_)) => return Ok(EventInputAdmission::ProvenDenied),
        Err(Error::Conflict(_)) => return Ok(EventInputAdmission::AuthorizationUnavailable),
        Err(other) => return Err(other),
    };

    let Some((recipient_session, recipient_branch)) =
        agent_owner::key_for_ref_optional(connection, &current.recipient_ref)?
    else {
        return Ok(EventInputAdmission::ProvenDenied);
    };
    let recipient = agent_owner::AgentKey::new(&recipient_session, &recipient_branch);
    let (lifecycle, _) = agent_owner::lifecycle(connection, recipient)?;
    if lifecycle != "open" {
        return Ok(EventInputAdmission::ProvenDenied);
    }
    match event_subscription::authorize_management(connection, &creator, recipient) {
        Ok(_) => {}
        Err(Error::Denied(_)) => return Ok(EventInputAdmission::ProvenDenied),
        Err(Error::Conflict(_)) => return Ok(EventInputAdmission::AuthorizationUnavailable),
        Err(other) => return Err(other),
    }
    let recipient_access = match agent_owner::authorize_permission(
        connection,
        &creator,
        recipient,
        agent_owner::AgentPermission::Submit,
    ) {
        Ok(evidence) => evidence,
        Err(Error::Denied(_)) => return Ok(EventInputAdmission::ProvenDenied),
        Err(Error::Conflict(_)) => return Ok(EventInputAdmission::AuthorizationUnavailable),
        Err(other) => return Err(other),
    };

    let mut source_cache =
        HashMap::<String, EventAuthorization<agent_owner::AgentAccessEvidence>>::new();
    let source_evidence = match event_authority::input_source_visibility(
        connection,
        &creator,
        &placement,
        &placement_snapshot,
        &candidate.source,
        &mut source_cache,
    )? {
        EventAuthorization::Allow(evidence) => evidence,
        EventAuthorization::Deny => return Ok(EventInputAdmission::ProvenDenied),
        EventAuthorization::Unknown => return Ok(EventInputAdmission::AuthorizationUnavailable),
    };
    if matches!(&source_evidence, EventInputSource::Agent(source) if source.agent_ref == current.recipient_ref)
        && !crate::source_wake_matches_in(
            connection,
            &candidate.source.reference,
            &current.recipient_ref,
            &candidate.subject,
            &current.subject,
            current.generation,
        )?
        && !crate::host_operation::sources::file_change_subscription_in(
            connection,
            &creator,
            &current.recipient_ref,
            &candidate.source.reference,
            &candidate.subject,
            &current.subject,
        )?
    {
        return Ok(EventInputAdmission::ProvenDenied);
    }
    if source_evidence != *preliminary_source {
        return Ok(EventInputAdmission::AuthorizationUnavailable);
    }

    // The scan and this transaction recheck share the same immutable
    // candidate. Validate its data again without copying it into evidence.
    let envelope = event_authority::candidate_envelope(candidate)?;
    if envelope != *preliminary_envelope {
        return Ok(EventInputAdmission::AuthorizationUnavailable);
    }
    let envelope = match event_authority::authorize_envelope(connection, &creator, envelope)? {
        EventAuthorization::Allow(envelope) => envelope,
        EventAuthorization::Deny => return Ok(EventInputAdmission::ProvenDenied),
        EventAuthorization::Unknown => return Ok(EventInputAdmission::AuthorizationUnavailable),
    };
    let audience = match crate::history_owner::authorize_event_delivery(
        connection,
        &creator,
        source_evidence.reference(),
        &current.recipient_ref,
        envelope.disclosure_manifest.as_deref(),
    )? {
        crate::history_owner::DisclosureAuthorization::Allow { audience } => audience,
        crate::history_owner::DisclosureAuthorization::Deny => {
            return Ok(EventInputAdmission::ProvenDenied)
        }
        crate::history_owner::DisclosureAuthorization::Unknown => {
            return Ok(EventInputAdmission::AuthorizationUnavailable)
        }
    };
    let retained_manifest = crate::history_owner::retained_event_input_manifest(
        connection,
        &source_evidence,
        envelope.disclosure_manifest.as_deref(),
    )?;

    let delivery_id = delivery_id(
        &current.recipient_ref,
        &current.subject,
        current.generation,
        &candidate.event_id,
    );
    let existing = db(db(connection.prepare_cached(
        "SELECT recipient_ref=?2 AND subscription_subject=?3
                AND subscription_generation=?4 AND event_id=?5
         FROM agent_event_inputs WHERE delivery_id=?1",
    ))?
    .query_row(
        params![
            delivery_id,
            current.recipient_ref,
            current.subject,
            current.generation,
            candidate.event_id
        ],
        |row| row.get::<_, bool>(0),
    )
    .optional())?;
    if let Some(same_selection) = existing {
        if !same_selection {
            return Err(Error::Storage(
                "deterministic Event delivery identity collision",
            ));
        }
        return Ok(EventInputAdmission::Deduplicated { delivery_id });
    }

    let causal_root = envelope
        .causal_root
        .as_deref()
        .unwrap_or(&candidate.event_id);
    if causal_root.is_empty() || causal_root.len() > 256 {
        return Err(Error::Storage("invalid EventInput causal root"));
    }
    db(connection.execute(
        "INSERT OR IGNORE INTO event_causal_roots_current(
             root_id,max_event_hop,accepted_event_input_count,state,updated_at
         ) VALUES(?1,?2,0,'active',?3)",
        params![causal_root, envelope.causal_hop, now()],
    ))?;
    let (count, state): (u64, String) = db(connection.query_row(
        "SELECT accepted_event_input_count,state
         FROM event_causal_roots_current WHERE root_id=?1",
        [&causal_root],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    if state == "exhausted" || count >= MAX_CAUSAL_DELIVERIES {
        return Ok(EventInputAdmission::ProvenDenied);
    }
    let next_count = count
        .checked_add(1)
        .ok_or(Error::Limit("Event causal delivery count exhausted"))?;
    let next_state = if next_count == MAX_CAUSAL_DELIVERIES {
        "exhausted"
    } else {
        "active"
    };
    let budget_changed = db(connection.execute(
        "UPDATE event_causal_roots_current
         SET max_event_hop=MAX(max_event_hop,?1),
             accepted_event_input_count=?2,state=?3,updated_at=?4
         WHERE root_id=?5 AND accepted_event_input_count=?6 AND state='active'",
        params![
            envelope.causal_hop,
            next_count,
            next_state,
            now(),
            causal_root,
            count
        ],
    ))?;
    if budget_changed != 1 {
        return Err(Error::Conflict("Event causal budget changed concurrently"));
    }
    if next_count == MAX_CAUSAL_DELIVERIES {
        event_causal::record_exhausted_attention(
            connection,
            causal_root,
            "delivery_limit",
            &creator,
            &recipient_session,
        )?;
    }

    let data_json = event_authority::candidate_data(candidate)
        .map(json)
        .transpose()?;
    let schema_json = envelope.schema.as_ref().map(json).transpose()?;
    const INSERT_INPUT: &str = "INSERT INTO agent_event_inputs(
             delivery_id,recipient_session_id,recipient_branch_id,recipient_ref,
             subscription_subject,subscription_generation,event_id,event_position,
             source_ref,source_scope_ref,subject,event_rev,source_actor,source_turn,
             causal_root,causal_hop,data_json,created_by,source_access_generation,
             recipient_access_generation,created_at,disclosure_manifest,event_schema_json
         ) VALUES(
             ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23
         )";
    let agent_provenance = matches!(source_evidence, EventInputSource::Agent(_));
    db(
        db(connection.prepare_cached(INSERT_INPUT))?.execute(params![
            delivery_id,
            recipient_session,
            recipient_branch,
            current.recipient_ref,
            current.subject,
            current.generation,
            candidate.event_id,
            candidate.position.get(),
            candidate.source.reference,
            source_evidence.reference(),
            candidate.subject,
            candidate.event_rev,
            envelope.actor.filter(|_| agent_provenance),
            envelope.turn.filter(|_| agent_provenance),
            causal_root,
            envelope.causal_hop,
            data_json,
            creator.as_str(),
            source_evidence.generation().as_slice(),
            recipient_access.access_generation.as_slice(),
            now(),
            retained_manifest,
            schema_json,
        ]),
    )?;
    for (ordinal, (principal_kind, principal_handle)) in audience.iter().enumerate() {
        db(connection.execute(
            "INSERT INTO agent_event_input_audience(
                 delivery_id,ordinal,principal_kind,principal_handle
             ) VALUES(?1,?2,?3,?4)",
            params![
                delivery_id,
                ordinal as u64,
                principal_kind,
                principal_handle
            ],
        ))?;
    }
    agent_owner::changed(connection, recipient)?;
    Ok(EventInputAdmission::Accepted { delivery_id })
}

fn delivery_id(recipient_ref: &str, subject: &str, generation: u64, event_id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-event-delivery-v1\0");
    for part in [
        recipient_ref.as_bytes(),
        subject.as_bytes(),
        event_id.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.update(generation.to_be_bytes());
    format!("edi_{:x}", hash.finalize())
}
