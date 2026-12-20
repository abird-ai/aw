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
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension, Row};
use sha2::{Digest as _, Sha256};
use std::{collections::HashMap, io::Write as _};

const MAX_CAUSAL_DELIVERIES: u64 = 256;
pub(super) const LEGACY_DELIVERY_ID_PREFIX: &str = "edi_";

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

pub(crate) fn translated_queue_payload(source: &str, revision: u64) -> String {
    format!("job event source={source} rev={revision}")
}

pub(crate) fn queue_sender(source: &str) -> String {
    format!("event-input:{:x}", Sha256::digest(source.as_bytes()))
}

// One projection for exact Input reads and the bounded translated wake scan.
// Only mode and legacy generation come from the sidecar, not source ownership.
macro_rules! legacy_input_columns {
    () => {
        "l.mode,i.source_ref,i.event_rev,i.recipient_ref,l.legacy_generation,
         s.delivery_cutover_rev,l.recipient_ref=i.recipient_ref,
         (l.source_ref=i.source_ref AND l.event_rev=i.event_rev)"
    };
}
pub(super) const LEGACY_INPUT_COLUMNS: usize = 8;
const INPUT_SOURCE_COLUMN: usize = 1;
const INPUT_REVISION_COLUMN: usize = 2;

// Exact reads share the recipient, consumption and v54 overlap gates.
// The journal never reads payloads.
const INPUT_PROJECTION: usize = LEGACY_INPUT_COLUMNS + 1;
macro_rules! unbound_input_sql {
    ($projection:literal) => {
        concat!(
            "SELECT ",
            legacy_input_columns!(),
            ",i.causal_hop,",
            $projection,
            " FROM agent_event_inputs i
              LEFT JOIN event_legacy_input_compat l ON l.delivery_id=i.delivery_id
              LEFT JOIN event_sources_current s ON l.mode='queue' AND s.source_ref=i.source_ref
              WHERE i.delivery_id=?1 AND i.recipient_session_id=?2 AND i.recipient_branch_id=?3
                AND NOT EXISTS(SELECT 1 FROM runs WHERE event_input_delivery_id=?1)"
        )
    };
}

pub(super) const PENDING_TRANSLATED_INPUT_SQL: &str = concat!(
    "SELECT ",
    legacy_input_columns!(),
    ",i.delivery_id
     FROM agent_event_inputs i
     JOIN event_legacy_input_compat l ON l.delivery_id=i.delivery_id
     LEFT JOIN event_sources_current s ON s.source_ref=i.source_ref
     WHERE i.recipient_ref=?1 AND i.recipient_session_id=?2 AND i.recipient_branch_id=?3
       AND l.mode='queue'
       AND NOT EXISTS(SELECT 1 FROM runs r WHERE r.event_input_delivery_id=i.delivery_id)
     ORDER BY i.created_at,i.event_rev,i.delivery_id LIMIT ?4"
);

pub(super) struct LegacyInput<'a> {
    pub(super) source: &'a str,
    pub(super) revision: u64,
    pub(super) recipient: &'a str,
    pub(super) generation: u64,
    pub(super) cutover: Option<u64>,
}

impl<'a> LegacyInput<'a> {
    pub(super) fn read(row: &'a Row<'_>, delivery_id: &str) -> Result<Option<Self>> {
        if db(row.get_ref(0))? == ValueRef::Null {
            return Ok(None);
        }
        if !db(row.get::<_, bool>(6))? {
            return Err(Error::Storage("legacy EventInput recipient mismatch"));
        }
        if !db(row.get::<_, bool>(7))? {
            return Err(Error::Storage("legacy EventInput source revision mismatch"));
        }
        let text = |column| {
            db(row.get_ref(column))?
                .as_str()
                .map_err(|_| Error::Storage("invalid legacy EventInput identity"))
        };
        let mode = text(0)?;
        let source = text(INPUT_SOURCE_COLUMN)?;
        let revision = db(row.get(INPUT_REVISION_COLUMN))?;
        let recipient = text(3)?;
        let generation = db(row.get(4))?;
        let digest = legacy_delivery_digest(source, revision, recipient, generation, mode);
        let mut expected = [0; LEGACY_DELIVERY_ID_PREFIX.len() + 64];
        write!(&mut expected[..], "{LEGACY_DELIVERY_ID_PREFIX}{digest:x}")
            .expect("fixed-width legacy EventInput ID");
        if expected.as_slice() != delivery_id.as_bytes() {
            return Err(Error::Storage(
                "legacy EventInput delivery identity mismatch",
            ));
        }
        Ok(Some(Self {
            source,
            revision,
            recipient,
            generation,
            cutover: if mode == "queue" {
                Some(db(row.get(5))?)
            } else {
                None
            },
        }))
    }
}

enum InputQueueMode {
    Native,
    Translated,
    LegacyHint,
}

fn read_unbound_input<R>(
    c: &Connection,
    delivery_id: &str,
    recipient: agent_owner::AgentKey<'_>,
    sql: &str,
    read: impl FnOnce(&Row<'_>, u64, InputQueueMode) -> Result<R>,
) -> Result<R> {
    let mut query = db(c.prepare_cached(sql))?;
    let mut rows = db(query.query(params![delivery_id, recipient.session, recipient.branch]))?;
    let Some(row) = db(rows.next())? else {
        return Err(Error::Conflict(
            "EventInput is unavailable, belongs to another Agent, or is already bound",
        ));
    };
    let hop: u64 = db(row.get(LEGACY_INPUT_COLUMNS))?;
    let mode = match LegacyInput::read(row, delivery_id)? {
        None => InputQueueMode::Native,
        Some(legacy) => match legacy.cutover {
            Some(cutover) => {
                if legacy.revision < cutover {
                    crate::event_cutover::require_unique_delivery(
                        c,
                        legacy.source,
                        legacy.revision,
                        legacy.recipient,
                        recipient,
                        legacy.generation,
                    )?;
                }
                InputQueueMode::Translated
            }
            None => InputQueueMode::LegacyHint,
        },
    };
    if hop > 16 {
        return Err(Error::Storage("EventInput causal hop exceeds v1 bound"));
    }
    read(row, hop, mode)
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
        |row, parent_event_hop, _| {
            Ok(CausalScope {
                root: db(row.get(INPUT_PROJECTION))?,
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
        unbound_input_sql!("i.subject,i.data_json"),
        |row, _, mode| {
            let text = |column| {
                db(row.get_ref(column))?
                    .as_str()
                    .map_err(|_| Error::Storage("invalid EventInput Queue identity"))
            };
            let source = text(INPUT_SOURCE_COLUMN)?;
            let revision = db(row.get(INPUT_REVISION_COLUMN))?;
            let denied = Error::Denied("Queue projection differs from original EventInput");
            if request.target != crate::QueueTarget::Auto
                || request.priority != 0
                || request.sender != queue_sender(source)
            {
                return Err(denied);
            }
            let payload = match mode {
                InputQueueMode::Native => {
                    let subject = text(INPUT_PROJECTION)?;
                    let data = db(row.get_ref(INPUT_PROJECTION + 1))?
                        .as_str_or_null()
                        .map_err(|_| Error::Storage("invalid EventInput metadata"))?;
                    native_queue_payload(subject, source, revision, data)?
                }
                InputQueueMode::Translated => translated_queue_payload(source, revision),
                InputQueueMode::LegacyHint => return Err(denied),
            };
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

/// A translated rule may coexist with the original native subscription.
/// Only the schema owner bridges pending deliveries below the cutover.
#[derive(Clone, Copy)]
pub(crate) enum DeliveryRoute<'a> {
    // A shadow is evidence for deduplication only, never native authority.
    Native(Option<&'a LegacySubscriptionCompat>),
    Translated(&'a LegacySubscriptionCompat),
    Bridge(&'a LegacySubscriptionCompat),
}

pub(crate) fn admit_subscription_candidate(
    connection: &Connection,
    expected: &StoredSubscription,
    candidate: &EventCandidate,
    preliminary_source: &EventInputSource,
    preliminary_envelope: &EventEnvelope,
    route: DeliveryRoute<'_>,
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

    let (legacy, translation) = match route {
        DeliveryRoute::Native(shadow) => (None, shadow),
        DeliveryRoute::Translated(rule) | DeliveryRoute::Bridge(rule) => (Some(rule), Some(rule)),
    };
    let creator_ref = legacy.map_or(&current.created_by, |rule| &rule.legacy_created_by);
    let creator = PrincipalId::new(creator_ref.clone())?;

    if let Some(legacy) = legacy {
        let wake = match crate::agent_job_events::wake_admission_in(
            connection,
            &legacy.legacy_authority_ref,
        ) {
            Ok(Some(wake)) => wake,
            Ok(None) | Err(Error::Denied(_)) => return Ok(EventInputAdmission::ProvenDenied),
            Err(Error::Conflict(_)) => return Ok(EventInputAdmission::AuthorizationUnavailable),
            Err(other) => return Err(other),
        };
        if wake.recipient_ref != current.recipient_ref
            || wake.actor != creator.as_str()
            || wake.authority_ref != legacy.legacy_authority_ref
        {
            return Err(Error::Storage(
                "legacy Event compatibility wake authority identity changed",
            ));
        }
    }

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
    let compare_preliminary = !legacy.is_some_and(|compat| compat.shadow_existing);
    if compare_preliminary && source_evidence != *preliminary_source {
        return Ok(EventInputAdmission::AuthorizationUnavailable);
    }

    // The scan and this transaction recheck share the same immutable
    // candidate. Validate its data again without copying it into evidence.
    let preliminary_current = event_authority::candidate_envelope(candidate)?;
    if preliminary_current != *preliminary_envelope {
        return Ok(EventInputAdmission::AuthorizationUnavailable);
    }

    let canonical;
    let (candidate, envelope) = if let Some(legacy) = legacy {
        let concrete = aw_tools::event_subject::EventSubject::parse(&candidate.subject)
            .map_err(|_| Error::Storage("legacy Event compatibility subject is invalid"))?;
        if candidate.source.reference != legacy.source_ref
            || concrete.event_name() != legacy.event_name
        {
            return Err(Error::Storage(
                "legacy Event compatibility subscription escaped its exact rule",
            ));
        }
        if (candidate.event_rev < legacy.cutover_rev) != matches!(route, DeliveryRoute::Bridge(_)) {
            return Ok(EventInputAdmission::ProvenDenied);
        }
        canonical = canonical_legacy_candidate(
            connection,
            legacy,
            candidate.event_rev,
            &current.recipient_ref,
        )?
        .ok_or(Error::Storage(
            "legacy Event compatibility revision has no canonical projected Event",
        ))?;
        // Only the compatibility route can substitute a different Event.
        let storage_source = match event_authority::input_source_visibility(
            connection,
            &creator,
            &placement,
            &placement_snapshot,
            &canonical.source,
            &mut source_cache,
        )? {
            EventAuthorization::Allow(evidence) => evidence,
            EventAuthorization::Deny => return Ok(EventInputAdmission::ProvenDenied),
            EventAuthorization::Unknown => {
                return Ok(EventInputAdmission::AuthorizationUnavailable)
            }
        };
        if storage_source != source_evidence {
            return Ok(EventInputAdmission::AuthorizationUnavailable);
        }
        (&canonical, event_authority::candidate_envelope(&canonical)?)
    } else {
        (candidate, preliminary_current)
    };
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

    // A coalesced wake belongs to the original rule for the canonical
    // Event, not whichever scanner first encountered that revision.
    let (subject, generation) = match legacy {
        Some(rule) => (&candidate.subject, rule.legacy_generation),
        None => (&current.subject, current.generation),
    };
    let mut translated_id = None;
    if let Some(rule) = translation {
        let id = legacy_delivery_id(
            &rule.source_ref,
            candidate.event_rev,
            &current.recipient_ref,
            rule.legacy_generation,
            &rule.mode,
        );
        let mut lookup = db(connection.prepare_cached(
            "SELECT COALESCE(l.source_ref=?2 AND l.event_rev=?3 AND l.recipient_ref=?4
                             AND l.legacy_generation=?5 AND l.mode=?6, 0)
                       AND i.source_ref=?2 AND i.event_rev=?3 AND i.recipient_ref=?4,
                    i.subscription_subject=?7 AND i.subscription_generation=?8 AND i.event_id=?9
             FROM agent_event_inputs i
             LEFT JOIN event_legacy_input_compat l ON l.delivery_id=i.delivery_id
             WHERE i.delivery_id=?1",
        ))?;
        let existing = db(lookup
            .query_row(
                params![
                    id,
                    rule.source_ref,
                    candidate.event_rev,
                    current.recipient_ref,
                    rule.legacy_generation,
                    rule.mode,
                    subject,
                    generation,
                    candidate.event_id,
                ],
                |row| Ok((row.get::<_, bool>(0)?, row.get::<_, bool>(1)?)),
            )
            .optional())?;
        if let Some((same_delivery, same_selection)) = existing {
            if !same_delivery {
                return Err(Error::Storage(
                    "legacy Event compatibility delivery identity collision",
                ));
            }
            // Older openers could record a different scanning subject.
            // Preserve that receipt; only an exact Input also covers native.
            if legacy.is_some() || same_selection {
                return Ok(EventInputAdmission::Deduplicated { delivery_id: id });
            }
        }
        if legacy.is_some() {
            translated_id = Some(id);
        }
    }
    let native_id = delivery_id(
        &current.recipient_ref,
        subject,
        generation,
        &candidate.event_id,
    );
    let existing = db(db(connection.prepare_cached(
        "SELECT recipient_ref=?2 AND subscription_subject=?3
                AND subscription_generation=?4 AND event_id=?5
         FROM agent_event_inputs WHERE delivery_id=?1",
    ))?
    .query_row(
        params![
            native_id,
            current.recipient_ref,
            subject,
            generation,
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
        // Never attach a new wake mode to an already accepted native Input.
        return Ok(EventInputAdmission::Deduplicated {
            delivery_id: native_id,
        });
    }
    let delivery_id = translated_id.unwrap_or(native_id);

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
    // Bridge is invoked only inside the original v54 migration, before the
    // column rename. Runtime translations use the current schema.
    let bridge_sql;
    let insert_input = if matches!(route, DeliveryRoute::Bridge(_)) {
        bridge_sql = INSERT_INPUT.replace("source_scope_ref", "source_agent_ref");
        &bridge_sql
    } else {
        INSERT_INPUT
    };
    let agent_provenance = matches!(source_evidence, EventInputSource::Agent(_));
    db(
        db(connection.prepare_cached(insert_input))?.execute(params![
            delivery_id,
            recipient_session,
            recipient_branch,
            current.recipient_ref,
            subject,
            generation,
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
    if let Some(legacy) = legacy {
        db(connection.execute(
            "INSERT INTO event_legacy_input_compat(
                 delivery_id,source_ref,event_rev,recipient_ref,legacy_generation,mode,created_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                delivery_id,
                legacy.source_ref,
                candidate.event_rev,
                current.recipient_ref,
                legacy.legacy_generation,
                legacy.mode,
                now(),
            ],
        ))?;
    }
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

pub(crate) struct LegacySubscriptionCompat {
    source_ref: String,
    event_name: String,
    pub(crate) legacy_generation: u64,
    pub(crate) mode: String,
    cutover_rev: u64,
    pub(crate) shadow_existing: bool,
    pub(crate) legacy_created_by: String,
    pub(crate) legacy_authority_ref: String,
}

fn canonical_legacy_candidate(
    connection: &Connection,
    rule: &LegacySubscriptionCompat,
    event_rev: u64,
    recipient_ref: &str,
) -> Result<Option<EventCandidate>> {
    let mut query = db(connection.prepare_cached(
        "SELECT event_name,c.subject
         FROM event_legacy_subscription_compat c
         JOIN event_subscriptions_current s USING(recipient_ref,subject)
         WHERE c.source_ref=?1 AND c.recipient_ref=?2
           AND c.legacy_generation=?3 AND c.mode=?4 AND s.state='active'
           AND c.legacy_created_by=?5 AND c.legacy_authority_ref=?6 AND c.cutover_rev=?7
           AND (c.shadow_existing OR c.legacy_generation=s.generation)
         ORDER BY CASE event_name
             WHEN 'result' THEN 0
             WHEN 'settled' THEN 1
             WHEN 'attention' THEN 2
             ELSE 3
         END,event_name",
    ))?;
    let mut rows = db(query.query(params![
        rule.source_ref,
        recipient_ref,
        rule.legacy_generation,
        rule.mode,
        rule.legacy_created_by,
        rule.legacy_authority_ref,
        rule.cutover_rev,
    ]))?;
    while let Some(row) = db(rows.next())? {
        let text = |column: usize| {
            db(row.get_ref(column))?
                .as_str()
                .map_err(|_| Error::Storage("invalid translated Event selector"))
        };
        let (event_name, subject) = (text(0)?, text(1)?);
        if let Some(candidate) = crate::event_scan::candidate_by_source_revision_name(
            connection,
            &rule.source_ref,
            event_rev,
            event_name,
        )? {
            if candidate.subject != subject {
                return Err(Error::Storage("translated Event subject changed"));
            }
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

pub(crate) fn legacy_compat(
    connection: &Connection,
    subscription: &StoredSubscription,
) -> Result<Option<LegacySubscriptionCompat>> {
    let mut lookup = db(connection.prepare_cached(
        "SELECT source_ref,event_name,legacy_generation,mode,cutover_rev,
                shadow_existing,legacy_created_by,legacy_authority_ref
         FROM event_legacy_subscription_compat
         WHERE recipient_ref=?1 AND subject=?2 AND (shadow_existing OR legacy_generation=?3)",
    ))?;
    db(lookup
        .query_row(
            params![
                subscription.recipient_ref,
                subscription.subject,
                subscription.generation
            ],
            |row| {
                Ok(LegacySubscriptionCompat {
                    source_ref: row.get(0)?,
                    event_name: row.get(1)?,
                    legacy_generation: row.get(2)?,
                    mode: row.get(3)?,
                    cutover_rev: row.get(4)?,
                    shadow_existing: row.get::<_, i64>(5)? != 0,
                    legacy_created_by: row.get(6)?,
                    legacy_authority_ref: row.get(7)?,
                })
            },
        )
        .optional())
}

fn legacy_delivery_id(
    source_ref: &str,
    event_rev: u64,
    recipient_ref: &str,
    legacy_generation: u64,
    mode: &str,
) -> String {
    let digest = legacy_delivery_digest(
        source_ref,
        event_rev,
        recipient_ref,
        legacy_generation,
        mode,
    );
    format!("{LEGACY_DELIVERY_ID_PREFIX}{digest:x}")
}

fn legacy_delivery_digest(
    source_ref: &str,
    event_rev: u64,
    recipient_ref: &str,
    legacy_generation: u64,
    mode: &str,
) -> sha2::digest::Output<Sha256> {
    let mut hash = Sha256::new();
    hash.update(b"aw-legacy-event-delivery-v1\0");
    for part in [
        source_ref.as_bytes(),
        recipient_ref.as_bytes(),
        mode.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.update(event_rev.to_be_bytes());
    hash.update(legacy_generation.to_be_bytes());
    hash.finalize()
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
