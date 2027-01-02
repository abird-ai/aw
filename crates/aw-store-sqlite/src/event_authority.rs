//! Shared source-first DL-200 Event authority and envelope validation.
//!
//! Placement proves one Store; this module checks scoped source visibility and
//! validates the immutable Event envelope.

use crate::{
    agent_owner, db,
    event_placement::{self, EventPlacementSnapshot, EventSelectorPlacement},
    event_projection,
    event_scan::{EventAuthorization, EventCandidate, EventSource},
    store_scope::StoreScope,
    Error, PrincipalId, Result, SessionParticipationAction,
};
use aw_agent_core::EventSchemaRef;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize as _;
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EventSourceEvidence {
    pub(crate) agent_ref: String,
    pub(crate) access: agent_owner::AgentAccessEvidence,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EventInputSource {
    Agent(EventSourceEvidence),
    Metadata {
        placement: EventSelectorPlacement,
        generation: [u8; 32],
    },
}

impl EventInputSource {
    pub(crate) fn reference(&self) -> &str {
        match self {
            Self::Agent(source) => &source.agent_ref,
            Self::Metadata { placement, .. } => placement.reference(),
        }
    }

    pub(crate) fn generation(&self) -> &[u8; 32] {
        match self {
            Self::Agent(source) => &source.access.access_generation,
            Self::Metadata { generation, .. } => generation,
        }
    }
}

/// Validated metadata; data stays with the immutable scan candidate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EventEnvelope {
    pub(crate) actor: Option<String>,
    pub(crate) turn: Option<u64>,
    pub(crate) causal_root: Option<String>,
    pub(crate) causal_hop: u64,
    pub(crate) schema: Option<EventSchemaRef>,
    pub(crate) disclosure_manifest: Option<String>,
}

impl EventEnvelope {
    pub(crate) fn authorize_manifest(
        self,
        check: impl FnOnce(&str) -> Result<EventAuthorization<()>>,
    ) -> Result<EventAuthorization<Self>> {
        let Some(manifest) = self.disclosure_manifest.as_deref() else {
            return Ok(EventAuthorization::Allow(self));
        };
        Ok(check(manifest)?.map(|()| self))
    }
}

pub(crate) fn authorize_agent_ref(
    connection: &Connection,
    actor: &PrincipalId,
    agent_ref: &str,
) -> Result<EventAuthorization<agent_owner::AgentAccessEvidence>> {
    let Some((session, branch)) = agent_owner::key_for_ref_optional(connection, agent_ref)? else {
        return Ok(EventAuthorization::Unknown);
    };
    match agent_owner::authorize_access(
        connection,
        actor,
        agent_owner::AgentKey::new(&session, &branch),
        SessionParticipationAction::View,
    ) {
        Ok(evidence) => Ok(EventAuthorization::Allow(evidence)),
        Err(Error::Denied(_)) => Ok(EventAuthorization::Deny),
        Err(Error::Conflict(_)) => Ok(EventAuthorization::Unknown),
        Err(other) => Err(other),
    }
}

pub(crate) fn source_agent_ref(source: &EventSource) -> Result<String> {
    let identity = source
        .identity
        .as_deref()
        .ok_or(Error::Storage("Agent Event source lacks Principal handle"))?;
    let project = source
        .project
        .as_deref()
        .ok_or(Error::Storage("Agent Event source lacks Project handle"))?;
    let agent = source
        .agent
        .as_deref()
        .ok_or(Error::Storage("Event selector matched a non-Agent source"))?;
    let root = format!("/d:{}/i:{identity}/p:{project}/a:{agent}", source.domain);
    let belongs = source.reference == root
        || source
            .reference
            .strip_prefix(&root)
            .is_some_and(|suffix| suffix.starts_with("/t:"));
    if !belongs {
        return Err(Error::Storage(
            "Event projection source disagrees with its Agent root",
        ));
    }
    Ok(root)
}

pub(crate) fn source_visibility(
    connection: &Connection,
    actor: &PrincipalId,
    placement: &EventSelectorPlacement,
    source: &EventSource,
    cache: &mut HashMap<String, EventAuthorization<agent_owner::AgentAccessEvidence>>,
) -> Result<EventAuthorization<EventSourceEvidence>> {
    let agent_ref = source_agent_ref(source)?;
    if !placement.source_matches(connection, actor, source, &agent_ref)? {
        return Ok(EventAuthorization::Deny);
    }

    let authority = if let Some(authority) = cache.get(&agent_ref) {
        authority.clone()
    } else {
        let authority = authorize_agent_ref(connection, actor, &agent_ref)?;
        cache.insert(agent_ref.clone(), authority.clone());
        authority
    };
    Ok(authority.map(|access| EventSourceEvidence { agent_ref, access }))
}

/// Read and Handler observability includes exact metadata. Metadata evidence
/// does not stand in for an Agent disclosure source.
pub(crate) fn observer_source_visibility(
    connection: &Connection,
    actor: &PrincipalId,
    placement: &EventSelectorPlacement,
    snapshot: &EventPlacementSnapshot,
    source: &EventSource,
    cache: &mut HashMap<String, EventAuthorization<agent_owner::AgentAccessEvidence>>,
) -> Result<EventAuthorization<Option<EventSourceEvidence>>> {
    if let EventPlacementSnapshot::Metadata { kind, visible } = snapshot {
        return Ok(
            if *visible && source.kind == *kind && source.reference == placement.reference() {
                EventAuthorization::Allow(None)
            } else {
                EventAuthorization::Deny
            },
        );
    }
    source_visibility(connection, actor, placement, source, cache).map(|visible| visible.map(Some))
}

pub(crate) fn input_source_visibility(
    connection: &Connection,
    actor: &PrincipalId,
    placement: &EventSelectorPlacement,
    snapshot: &EventPlacementSnapshot,
    source: &EventSource,
    cache: &mut HashMap<String, EventAuthorization<agent_owner::AgentAccessEvidence>>,
) -> Result<EventAuthorization<EventInputSource>> {
    match observer_source_visibility(connection, actor, placement, snapshot, source, cache)? {
        EventAuthorization::Allow(Some(agent)) => {
            Ok(EventAuthorization::Allow(EventInputSource::Agent(agent)))
        }
        // Both the scan and admission resolve placement in this transaction.
        // Allow(None) already checked the exact visible metadata source.
        EventAuthorization::Allow(None) => Ok(visible_metadata_generation(
            connection, actor, placement,
        )?
        .map(|generation| EventInputSource::Metadata {
            placement: placement.clone(),
            generation,
        })),
        EventAuthorization::Deny => Ok(EventAuthorization::Deny),
        EventAuthorization::Unknown => Ok(EventAuthorization::Unknown),
    }
}

/// Recovery and transitive readers must re-resolve the exact source owner.
pub(crate) fn metadata_access_generation(
    connection: &Connection,
    actor: &PrincipalId,
    placement: &EventSelectorPlacement,
) -> Result<EventAuthorization<[u8; 32]>> {
    match event_placement::admit(connection, actor, placement) {
        Ok(EventPlacementSnapshot::Metadata { .. }) => {}
        Ok(_) => return Err(Error::Storage("EventInput metadata placement expected")),
        Err(Error::Denied(_)) => return Ok(EventAuthorization::Deny),
        Err(Error::Conflict(_)) => return Ok(EventAuthorization::Unknown),
        Err(other) => return Err(other),
    }
    visible_metadata_generation(connection, actor, placement)
}

fn visible_metadata_generation(
    connection: &Connection,
    actor: &PrincipalId,
    placement: &EventSelectorPlacement,
) -> Result<EventAuthorization<[u8; 32]>> {
    let domain = placement
        .metadata_domain()?
        .ok_or(Error::Storage("EventInput metadata Domain expected"))?;
    let Some(user) = crate::user_for_principal(connection, actor)? else {
        return Ok(EventAuthorization::Deny);
    };
    let Some((user_epoch, domain_epoch, membership_revision, joined_at)) = db(connection
        .query_row(
            "SELECT u.security_epoch,d.security_epoch,m.policy_revision,m.joined_at
         FROM domain_memberships m JOIN users u ON u.user_id=m.user_id
         JOIN domains d ON d.domain_id=m.domain_id
         WHERE m.domain_id=?1 AND m.user_id=?2 AND m.status='active'
           AND u.status='active' AND d.status='active'",
            params![domain, user],
            |row| {
                Ok((
                    row.get::<_, u64>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, u64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional())?
    else {
        return Ok(EventAuthorization::Deny);
    };
    let scope = StoreScope::load(connection)?;
    let mut hash = Sha256::new();
    hash.update(b"aw-metadata-event-access-v1\0");
    hash.update(placement.token(&scope));
    hash.update(scope.restore_generation().to_be_bytes());
    hash.update(user_epoch.to_be_bytes());
    hash.update(domain_epoch.to_be_bytes());
    hash.update(membership_revision.to_be_bytes());
    hash.update(joined_at.to_be_bytes());
    hash.update(user.as_bytes());
    Ok(EventAuthorization::Allow(hash.finalize().into()))
}

pub(crate) fn candidate_envelope(candidate: &EventCandidate) -> Result<EventEnvelope> {
    let concrete = aw_tools::event_subject::EventSubject::parse(&candidate.subject)
        .map_err(|_| Error::Storage("Event projection subject is not canonical"))?;
    if concrete.source_ref() != candidate.source.reference {
        return Err(Error::Storage(
            "Event projection source disagrees with immutable subject",
        ));
    }
    let marker = candidate
        .payload
        .get(event_projection::EVENT_MARKER)
        .and_then(serde_json::Value::as_object)
        .ok_or(Error::Storage("DL-200 Event envelope is unavailable"))?;
    if marker.get("version").and_then(serde_json::Value::as_u64)
        != Some(event_projection::EVENT_MARKER_VERSION)
        || marker.get("subject").and_then(serde_json::Value::as_str)
            != Some(candidate.subject.as_str())
        || marker.get("event_rev").and_then(serde_json::Value::as_u64) != Some(candidate.event_rev)
    {
        return Err(Error::Storage(
            "DL-200 Event envelope disagrees with its projection",
        ));
    }
    let schema = marker
        .get("schema")
        .map(|value| {
            EventSchemaRef::deserialize(value)
                .map_err(|_| Error::Storage("invalid DL-200 Event schema identity"))
        })
        .transpose()?;
    if schema.as_ref().is_some_and(|schema| {
        schema.version == 0
            || schema.extension.is_empty()
            || schema.id.is_empty()
            || schema.extension.len() > 48
            || schema.id.len() > 48
    }) {
        return Err(Error::Storage("invalid DL-200 Event schema identity"));
    }
    let disclosure_manifest = marker
        .get("disclosure_manifest")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    if disclosure_manifest.as_ref().is_some_and(|manifest| {
        manifest.len() != 64
            || !manifest.is_ascii()
            || !manifest.bytes().all(|byte| byte.is_ascii_hexdigit())
    }) {
        return Err(Error::Storage("invalid DL-200 Event disclosure manifest"));
    }
    if let Some(data) = marker.get("data") {
        validate_data(data).map_err(|_| Error::Storage("invalid retained DL-200 Event data"))?;
    }

    let actor = marker
        .get("actor")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .or_else(|| candidate.actor.clone());
    if let (Some(marker_actor), Some(commit_actor)) = (actor.as_deref(), candidate.actor.as_deref())
    {
        if marker_actor != commit_actor {
            return Err(Error::Storage(
                "DL-200 Event actor provenance disagrees with immutable commit actor",
            ));
        }
    }
    let turn = marker.get("turn").and_then(serde_json::Value::as_u64);
    if turn == Some(0) {
        return Err(Error::Storage("invalid DL-200 Event Turn provenance"));
    }
    let causal_hop = marker
        .get("causal_hop")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if causal_hop > 16 {
        return Err(Error::Storage("invalid DL-200 Event causal hop"));
    }
    let causal_root = marker
        .get("causal_root")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    if causal_root.as_ref().is_some_and(|root| {
        root.is_empty()
            || root.len() > 256
            || !root.is_ascii()
            || root.chars().any(char::is_control)
    }) {
        return Err(Error::Storage("invalid DL-200 Event causal root"));
    }
    Ok(EventEnvelope {
        actor,
        turn,
        causal_root,
        causal_hop,
        schema,
        disclosure_manifest,
    })
}

pub(crate) fn candidate_authority(
    connection: &Connection,
    actor: &PrincipalId,
    candidate: &EventCandidate,
) -> Result<EventAuthorization<EventEnvelope>> {
    authorize_envelope(connection, actor, candidate_envelope(candidate)?)
}

/// Borrow data from the same validated candidate for EventInput storage.
pub(crate) fn candidate_data(candidate: &EventCandidate) -> Option<&serde_json::Value> {
    candidate
        .payload
        .get(event_projection::EVENT_MARKER)?
        .get("data")
}

/// Move validated data from the scan candidate being projected.
pub(crate) fn take_read_data(candidate: &mut EventCandidate) -> Option<serde_json::Value> {
    candidate
        .payload
        .get_mut(event_projection::EVENT_MARKER)?
        .as_object_mut()?
        .remove("data")
}

pub(crate) fn authorize_envelope(
    connection: &Connection,
    actor: &PrincipalId,
    envelope: EventEnvelope,
) -> Result<EventAuthorization<EventEnvelope>> {
    envelope.authorize_manifest(|manifest| manifest_authority(connection, actor, manifest))
}

pub(crate) fn manifest_authority(
    connection: &Connection,
    actor: &PrincipalId,
    manifest: &str,
) -> Result<EventAuthorization<()>> {
    use crate::history_owner::{authorize_event_manifest_reader, DisclosureAuthorization};
    let decision = authorize_event_manifest_reader(connection, actor, manifest)?;
    Ok(match decision {
        DisclosureAuthorization::Allow { .. } => EventAuthorization::Allow(()),
        DisclosureAuthorization::Deny => EventAuthorization::Deny,
        DisclosureAuthorization::Unknown => EventAuthorization::Unknown,
    })
}

pub(crate) fn validate_data(data: &serde_json::Value) -> Result<()> {
    use aw_control::events::{validate_custom_event_data, CustomEventDataError};
    validate_custom_event_data(data).map_err(|e| match e {
        CustomEventDataError::NotObject => Error::Denied("Event data must be a JSON object"),
        CustomEventDataError::TooDeep => Error::Limit("Event data nesting exceeds 8 levels"),
        CustomEventDataError::TooLarge => Error::Limit("Event data exceeds 4096 bytes"),
    })
}
