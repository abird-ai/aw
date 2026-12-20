//! Durable DL-200 Event subscription state owner.
//!
//! This module owns subscription identity, generation, baseline/private scan
//! progress and lifecycle fencing. It does not copy Event backlog, admit
//! EventInputs, run delivery workers or acknowledge EventHandlers.

use crate::{
    agent_owner, db, event_authority, event_cutover, event_input,
    event_placement::{self, EventSelectorPlacement},
    event_projection, event_retention,
    event_scan::{self, EventAuthorization, EventScanFence, EventScanResult, MAX_EVENT_SCAN_ROWS},
    history_owner, now,
    store_scope::{StorePos, StoreScope},
    Error, MetadataCaller, PrincipalId, Result, SessionStore,
};
use aw_tools::event_subject::EventPattern;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const HOST_AUTHORITY_REF: &str = "host:events.subscribe";
pub(crate) const DIRECTORY_WATCH_AUTHORITY: &str = "host:directory-watch-input";

// Snapshot-local source checks; each Input still owns its generation and manifest.
struct WakeSourceReadiness {
    generation: EventAuthorization<[u8; 32]>,
    metadata: bool,
    audience_allowed: Option<bool>,
}

enum Delivery<'a> {
    // Absent epoch: original v54 translation only, not attached recovery.
    Wake(&'a EventSubscriptionView, Option<StorePos>, Option<u64>),
    DirectoryWatch {
        caller: &'a PrincipalId,
        job: &'a str,
        binding: &'a [u8; 32],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSubscriptionState {
    Active,
    Lagged,
    /// Input accepted. Its original wake may still need to be scheduled.
    Fulfilled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSubscriptionUpdate {
    pub recipient_ref: String,
    pub subject: String,
    pub enabled: bool,
    pub changed: bool,
    pub generation: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<EventSubscriptionState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSubscriptionView {
    #[serde(default)]
    pub once: bool,
    pub recipient_ref: String,
    pub subject: String,
    pub generation: u64,
    pub state: EventSubscriptionState,
    pub created_by: String,
    pub authority_ref: String,
    pub created_at: i64,
}

/// Authorized queue projection of an immutable EventInput. The delivery ID
/// also binds the originating Event and causal budget to the admitted Turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventReadyInput {
    pub delivery_id: String,
    pub source_ref: String,
    pub payload: String,
}

impl EventReadyInput {
    pub fn queue_sender(&self) -> String {
        event_input::queue_sender(&self.source_ref)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventSubscriptionDeliveryRun {
    pub accepted: usize,
    pub deduplicated: usize,
    /// Newly accepted or replay-deduplicated immutable EventInputs ready for
    /// host scheduling. IDs are stable across replay.
    pub ready_inputs: Vec<String>,
    pub skipped: usize,
    pub blocked: bool,
    pub lagged: bool,
    /// The same unblocked generation has another bounded scan window.
    pub more: bool,
    /// Private Store position reached by this lower scheduler sweep.
    pub(crate) through: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct StoredSubscription {
    pub(crate) recipient_ref: String,
    pub(crate) subject: String,
    pub(crate) generation: u64,
    pub(crate) state: String,
    pub(crate) store_id: String,
    pub(crate) restore_generation: u64,
    pub(crate) placement_kind: String,
    pub(crate) placement_ref: String,
    pub(crate) placement_token: [u8; 32],
    pub(crate) scan_position: u64,
    pub(crate) created_by: String,
    authority_ref: String,
}

pub(crate) fn require_subscription_wake(
    receipt: &crate::AgentJobWakeAdmission,
    actor: &PrincipalId,
    recipient_ref: &str,
) -> Result<()> {
    if receipt.recipient_ref != recipient_ref
        || receipt.actor != actor.as_str()
        || receipt.tool_name != "events_subscribe"
        || receipt.effect != "control"
        || !receipt.visible
    {
        return Err(Error::Denied(
            "Event wake admission differs from subscription",
        ));
    }
    Ok(())
}

impl SessionStore {
    /// Enable or disable one durable future-only Event subscription.
    ///
    /// Repeating enabled=true for an already-active subscription with current
    /// Store placement is a zero-write no-op. Re-enabling disabled/lagged/stale
    /// state mints one fresh generation and atomically rebaselines at the
    /// current safe Event tail.
    pub fn events_subscribe(
        &self,
        actor: &PrincipalId,
        subject: &str,
        recipient_ref: &str,
        enabled: bool,
    ) -> Result<EventSubscriptionUpdate> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let update = Self::subscribe_events_in(&tx, actor, subject, recipient_ref, enabled, false)?;
        db(tx.commit())?;
        Ok(update)
    }

    /// A constructor may prearm its own finite Job's exact settlement using
    /// its host-issued hidden grant. Generic subscription changes retain the
    /// independent visible events_subscribe admission above.
    pub(crate) fn subscribe_source_wake_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        job_ref: &str,
        origin: &str,
        wake: &str,
    ) -> Result<EventSubscriptionUpdate> {
        let (parent, _) = job_ref
            .rsplit_once("/j:src_")
            .ok_or(Error::Denied("expected finite source Job"))?;
        if crate::host_operation::canonical_target(parent, true)?.0 != origin {
            return Err(Error::Denied(
                "constructor wake must target the issuing Agent",
            ));
        }
        let subject = aw_control::events::EventSubject::from_resource_ref(job_ref, "settled")
            .map_err(|_| Error::Denied("invalid source Job wake subject"))?;
        let receipt = crate::agent_job_events::wake_admission_in(tx, wake)?
            .ok_or(Error::Denied("constructor wake admission unavailable"))?;
        let permitted = if receipt.visible {
            receipt.tool_name == "events_subscribe"
        } else {
            receipt.tool_name == "constructor_wake" && receipt.source_kind == "host"
        };
        if receipt.recipient_ref != origin
            || receipt.actor != actor.as_str()
            || receipt.effect != "control"
            || !permitted
        {
            return Err(Error::Denied(
                "constructor wake differs from original grant",
            ));
        }
        Self::subscribe_events_with_authority_in(
            tx,
            actor,
            subject.as_str(),
            origin,
            true,
            true,
            wake,
        )
    }

    pub(crate) fn subscribe_events_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        subject: &str,
        recipient_ref: &str,
        enabled: bool,
        once: bool,
    ) -> Result<EventSubscriptionUpdate> {
        Self::subscribe_events_with_authority_in(
            tx,
            actor,
            subject,
            recipient_ref,
            enabled,
            once,
            HOST_AUTHORITY_REF,
        )
    }

    pub(crate) fn subscribe_events_with_authority_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        subject: &str,
        recipient_ref: &str,
        enabled: bool,
        once: bool,
        authority: &str,
    ) -> Result<EventSubscriptionUpdate> {
        let pattern = EventPattern::parse_absolute(subject)
            .map_err(|_| Error::Denied("invalid Event subscription subject"))?;
        let placement = EventSelectorPlacement::for_native(&pattern)?;

        let (recipient_session, recipient_branch) = agent_owner::key_for_ref(tx, recipient_ref)?;
        let recipient = agent_owner::AgentKey::new(&recipient_session, &recipient_branch);
        let (evidence, permission) = authorize_management(tx, actor, recipient)?;
        crate::workspace_writer::require_workspace_writer_for_session(tx, &recipient_session)?;

        if enabled {
            if authority == DIRECTORY_WATCH_AUTHORITY {
                crate::resources::project::require_active_agent_project(tx, recipient)?;
            }
            let (lifecycle, _) = agent_owner::lifecycle(tx, recipient)?;
            if lifecycle != "open" {
                return Err(Error::Conflict("Event subscription recipient must be open"));
            }
            let snapshot = event_placement::admit(tx, actor, &placement)?;
            if let event_placement::EventPlacementSnapshot::Metadata { .. } = snapshot {
                use crate::history_owner::DisclosureAuthorization;
                match crate::history_owner::authorize_event_delivery(
                    tx,
                    actor,
                    placement.reference(),
                    recipient_ref,
                    None,
                )? {
                    DisclosureAuthorization::Allow { .. } => {}
                    DisclosureAuthorization::Deny => {
                        return Err(Error::Denied(
                            "metadata Event recipient audience is not authorized",
                        ))
                    }
                    DisclosureAuthorization::Unknown => {
                        return Err(Error::Conflict(
                            "metadata Event recipient audience is unavailable",
                        ))
                    }
                }
            }
        }

        let existing = subscription_row(tx, recipient_ref, pattern.as_str())?;
        if existing.as_ref().is_some_and(|row| {
            row.state != "disabled"
                && row.authority_ref != authority
                && (authority == DIRECTORY_WATCH_AUTHORITY
                    || (enabled && row.authority_ref == DIRECTORY_WATCH_AUTHORITY))
        }) {
            return Err(Error::Conflict(
                "active subscription has a different delivery owner",
            ));
        }
        if !enabled {
            let Some(existing) = existing else {
                return Ok(update(
                    recipient_ref,
                    pattern.as_str(),
                    false,
                    false,
                    None,
                    None,
                ));
            };
            if existing.state == "disabled" {
                return Ok(update(
                    recipient_ref,
                    pattern.as_str(),
                    false,
                    false,
                    Some(existing.generation),
                    None,
                ));
            }
            let changed = db(tx.execute(
                "UPDATE event_subscriptions_current
                 SET state='disabled',lag_reason=NULL,updated_at=?1
                 WHERE recipient_ref=?2 AND subject=?3 AND generation=?4
                   AND state IN ('active','lagged')",
                params![now(), recipient_ref, pattern.as_str(), existing.generation],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict("Event subscription changed concurrently"));
            }
            event_cutover::retire_translation_in(tx, recipient_ref, Some(pattern.as_str()))?;
            return Ok(update(
                recipient_ref,
                pattern.as_str(),
                false,
                true,
                Some(existing.generation),
                None,
            ));
        }

        let projection = event_projection::snapshot(tx)?;
        if !projection.usable {
            return Err(Error::Storage(
                "Event projection is unavailable; owner normalization required",
            ));
        }
        let placement_token = placement.token(&projection.scope);
        let current_affinity = existing.as_ref().is_some_and(|row| {
            row.state == "active"
                && row.store_id == projection.scope.id().as_str()
                && row.restore_generation == projection.scope.restore_generation()
                && row.placement_kind == placement.kind()
                && row.placement_ref == placement.reference()
                && row.placement_token == placement_token
        });
        if current_affinity && is_once(tx, existing.as_ref().expect("active subscription"))? == once
        {
            let existing = existing.expect("checked existing active subscription");
            return Ok(update(
                recipient_ref,
                pattern.as_str(),
                true,
                false,
                Some(existing.generation),
                Some(EventSubscriptionState::Active),
            ));
        }

        let generation = existing
            .as_ref()
            .map(|row| {
                row.generation
                    .checked_add(1)
                    .ok_or(Error::Limit("Event subscription generation exhausted"))
            })
            .transpose()?
            .unwrap_or(1);
        let at = now();
        let baseline = projection.indexed_through.get();

        if existing.is_some() {
            event_cutover::retire_translation_in(tx, recipient_ref, Some(pattern.as_str()))?;
            db(tx.execute(
                "DELETE FROM event_one_shot_subscriptions
                 WHERE recipient_ref=?1 AND subject=?2 AND delivery_id IS NULL",
                params![recipient_ref, pattern.as_str()],
            ))?;
            let changed = db(tx.execute(
                "UPDATE event_subscriptions_current
                 SET placement_kind=?1,placement_ref=?2,placement_token=?3,
                     store_id=?4,restore_generation=?5,generation=?6,
                     baseline_position=?7,scan_position=?7,
                     created_by=?8,authority_ref=?9,recipient_permission=?10,
                     recipient_access_generation=?11,recipient_grant_revision=?12,
                     recipient_acl_revision=?13,recipient_is_owner=?14,
                     state='active',lag_reason=NULL,created_at=?15,updated_at=?15
                 WHERE recipient_ref=?16 AND subject=?17",
                params![
                    placement.kind(),
                    placement.reference(),
                    placement_token.as_slice(),
                    projection.scope.id().as_str(),
                    projection.scope.restore_generation(),
                    generation,
                    baseline,
                    actor.as_str(),
                    authority,
                    permission,
                    evidence.access_generation.as_slice(),
                    evidence.grant_revision,
                    evidence.acl_revision,
                    i64::from(evidence.owner),
                    at,
                    recipient_ref,
                    pattern.as_str(),
                ],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict(
                    "Event subscription rebaseline changed concurrently",
                ));
            }
        } else {
            db(tx.execute(
                "INSERT INTO event_subscriptions_current(
                     recipient_ref,subject,placement_kind,placement_ref,placement_token,
                     store_id,restore_generation,generation,baseline_position,scan_position,
                     created_by,authority_ref,recipient_permission,recipient_access_generation,
                     recipient_grant_revision,recipient_acl_revision,recipient_is_owner,
                     state,lag_reason,created_at,updated_at
                 ) VALUES(
                     ?1,?2,?3,?4,?5,?6,?7,1,?8,?8,
                     ?9,?10,?11,?12,?13,?14,?15,'active',NULL,?16,?16
                 )",
                params![
                    recipient_ref,
                    pattern.as_str(),
                    placement.kind(),
                    placement.reference(),
                    placement_token.as_slice(),
                    projection.scope.id().as_str(),
                    projection.scope.restore_generation(),
                    baseline,
                    actor.as_str(),
                    authority,
                    permission,
                    evidence.access_generation.as_slice(),
                    evidence.grant_revision,
                    evidence.acl_revision,
                    i64::from(evidence.owner),
                    at,
                ],
            ))?;
        }
        if once {
            db(tx.execute(
                "INSERT INTO event_one_shot_subscriptions(recipient_ref,subject,generation,created_by,authority_ref)
                 VALUES(?1,?2,?3,?4,?5)",
                params![recipient_ref, pattern.as_str(), generation, actor.as_str(), authority],
            ))?;
        }
        Ok(update(
            recipient_ref,
            pattern.as_str(),
            true,
            true,
            Some(generation),
            Some(EventSubscriptionState::Active),
        ))
    }

    /// Management-only bounded inspection. after is the exact subject from the
    /// previous page; disabled tombstones and private scan/baseline positions
    /// stay hidden. A bound caller's origin is authorized in the same snapshot.
    pub fn events_subscriptions_list<'a>(
        &self,
        caller: impl Into<MetadataCaller<'a>>,
        recipient_ref: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EventSubscriptionView>> {
        if limit == 0 || limit > 256 {
            return Err(Error::Limit("invalid Event subscription list limit"));
        }
        caller.into().read(self, |tx, actor| {
            let (session, branch) = agent_owner::key_for_ref(tx, recipient_ref)?;
            let recipient = agent_owner::AgentKey::new(&session, &branch);
            authorize_management(tx, actor, recipient)?;

            if let Some(subject) = after {
                let exists: bool = db(tx.query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM event_subscriptions_current
                         WHERE recipient_ref=?1 AND subject=?2
                           AND state IN ('active','lagged')
                     )",
                    params![recipient_ref, subject],
                    |row| row.get(0),
                ))?;
                if !exists {
                    return Err(Error::Denied(
                        "Event subscription list cursor is unavailable",
                    ));
                }
            }

            let mut query = db(tx.prepare_cached(
                "SELECT s.subject,s.generation,s.state,s.created_by,s.authority_ref,s.created_at,
                        EXISTS(SELECT 1 FROM event_one_shot_subscriptions o
                               WHERE (o.recipient_ref,o.subject,o.generation)=(s.recipient_ref,s.subject,s.generation))
                 FROM event_subscriptions_current s
                 WHERE recipient_ref=?1 AND state IN ('active','lagged')
                   AND (?2 IS NULL OR subject>?2)
                 ORDER BY subject
                 LIMIT ?3",
            ))?;
            let rows = db(
                query.query_map(params![recipient_ref, after, limit as i64], |row| {
                    subscription_view(recipient_ref, row)
                }),
            )?;
            db(rows.collect())
        })
    }

    /// Bounded scheduler page. A fulfilled one-shot retains the authority of its
    /// original generation until its EventInput has a Turn, even across a rearm.
    /// Directory-watch inputs have no automatic Turn authority.
    pub fn event_wake_rules(
        &self,
        actor: &PrincipalId,
        recipient_ref: &str,
        after: Option<(&str, u64)>,
        limit: usize,
    ) -> Result<Vec<EventSubscriptionView>> {
        if limit == 0 || limit > 256 {
            return Err(Error::Limit("invalid Event wake page limit"));
        }
        let connection = self.connection()?;
        let (session, branch) = agent_owner::key_for_ref(&connection, recipient_ref)?;
        authorize_management(
            &connection,
            actor,
            agent_owner::AgentKey::new(&session, &branch),
        )?;
        if agent_owner::lifecycle(&connection, agent_owner::AgentKey::new(&session, &branch))?.0
            != "open"
        {
            return Ok(Vec::new());
        }
        let (subject, generation) = after.unwrap_or(("", 0));
        let mut query = db(connection.prepare(
            "SELECT s.subject,s.generation,s.state,s.created_by,s.authority_ref,s.created_at,o.generation IS NOT NULL
             FROM event_subscriptions_current s LEFT JOIN event_one_shot_subscriptions o
               USING(recipient_ref,subject,generation)
             WHERE s.recipient_ref=?1 AND s.state='active' AND s.authority_ref<>?5 AND (s.subject,s.generation)>(?2,?3)
             UNION ALL
             SELECT o.subject,o.generation,'fulfilled',o.created_by,o.authority_ref,i.created_at,1
             FROM event_one_shot_subscriptions o JOIN agent_event_inputs i ON i.delivery_id=o.delivery_id
             WHERE o.recipient_ref=?1 AND o.authority_ref<>?5 AND (o.subject,o.generation)>(?2,?3)
               AND NOT EXISTS(SELECT 1 FROM runs r WHERE r.event_input_delivery_id=o.delivery_id)
             ORDER BY 1,2 LIMIT ?4",
        ))?;
        let rows = db(query.query_map(
            params![
                recipient_ref,
                subject,
                generation,
                limit as i64,
                DIRECTORY_WATCH_AUTHORITY
            ],
            |row| subscription_view(recipient_ref, row),
        ))?;
        db(rows.collect())
    }

    /// Reconstruct one page as of the same snapshot as the attached writer check.
    fn pending_event_wakes_through(
        &self,
        actor: &PrincipalId,
        rule: &EventSubscriptionView,
        after: u64,
        through: u64,
        limit: usize,
        writer_epoch: u64,
    ) -> Result<(Vec<EventReadyInput>, Option<u64>)> {
        if limit == 0 || limit > 256 {
            return Err(Error::Limit("invalid pending EventInput page limit"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        let (session, branch) = agent_owner::key_for_ref(&tx, &rule.recipient_ref)?;
        let recipient = agent_owner::AgentKey::new(&session, &branch);
        authorize_management(&tx, actor, recipient)?;
        // Fulfilled one-shots retain their Inputs, not permission to wake a closed Agent.
        if agent_owner::lifecycle(&tx, recipient)?.0 != "open" {
            return Ok((Vec::new(), None));
        }
        crate::workspace_writer::verify_writer_epoch_for_session(&tx, &session, writer_epoch)?;
        if rule.authority_ref == DIRECTORY_WATCH_AUTHORITY {
            return Err(Error::Denied(
                "directory watch inputs do not authorize automatic Turns",
            ));
        }
        let recipient_access = agent_owner::authorize_permission(
            &tx,
            actor,
            recipient,
            agent_owner::AgentPermission::Submit,
        )?;

        let mut query = db(tx.prepare_cached(
            "SELECT i.delivery_id,i.event_position,i.source_ref,i.source_scope_ref,i.subject,
                    i.event_rev,i.data_json,i.disclosure_manifest,i.source_access_generation
             FROM agent_event_inputs i
             WHERE i.recipient_ref=?1 AND i.subscription_subject=?2 AND i.subscription_generation=?3
               AND i.created_by=?5 AND (
                 EXISTS(SELECT 1 FROM event_subscriptions_current s
                        WHERE s.recipient_ref=?1 AND s.subject=?2 AND s.generation=?3
                          AND s.authority_ref=?4 AND s.created_by=?5 AND s.state='active')
                 OR EXISTS(SELECT 1 FROM event_one_shot_subscriptions o
                           WHERE o.delivery_id=i.delivery_id AND o.authority_ref=?4 AND o.created_by=?5)
               )
               AND i.event_position>?6 AND i.event_position<=?9 AND i.recipient_access_generation=?8
               AND i.recipient_session_id=?10 AND i.recipient_branch_id=?11
               AND NOT EXISTS(SELECT 1 FROM runs r WHERE r.event_input_delivery_id=i.delivery_id)
               AND NOT EXISTS(SELECT 1 FROM event_legacy_input_compat l WHERE l.delivery_id=i.delivery_id)
             ORDER BY i.event_position LIMIT ?7"
        ))?;
        let mut rows = db(query.query(params![
            rule.recipient_ref,
            rule.subject,
            rule.generation,
            rule.authority_ref,
            actor.as_str(),
            after,
            limit as i64,
            recipient_access.access_generation.as_slice(),
            through,
            session,
            branch
        ]))?;
        let (mut scanned, mut last) = (0, after);
        let mut inputs = Vec::new();
        let mut recipient_audience = None;
        let mut sources = HashMap::new();
        // Only within this page's Store snapshot, caller and recipient audience.
        let mut manifests = HashMap::<String, bool>::new();
        while let Some(row) = db(rows.next())? {
            scanned += 1;
            last = db(row.get(1))?;
            let source_column = |column| {
                db(row.get_ref(column))?
                    .as_str()
                    .map_err(|_| Error::Storage("invalid EventInput source"))
            };
            let source_ref = source_column(2)?;
            let source_scope = source_column(3)?;
            if !sources.contains_key(source_scope) {
                let placement = EventSelectorPlacement::metadata_ref(source_scope);
                let generation = match &placement {
                    Some(placement) => {
                        event_authority::metadata_access_generation(&tx, actor, placement)?
                    }
                    None => event_authority::authorize_agent_ref(&tx, actor, source_scope)?
                        .map(|source| source.access_generation),
                };
                sources.insert(
                    source_scope.to_owned(),
                    WakeSourceReadiness {
                        generation,
                        metadata: placement.is_some(),
                        audience_allowed: None,
                    },
                );
            }
            let source = sources
                .get_mut(source_scope)
                .expect("cached EventInput source");
            if source.metadata && source_ref != source_scope {
                return Err(Error::Storage(
                    "metadata EventInput escaped its exact source",
                ));
            }
            let EventAuthorization::Allow(generation) = &source.generation else {
                continue;
            };
            let original_generation = db(row.get_ref(8))?
                .as_blob()
                .map_err(|_| Error::Storage("invalid EventInput source generation"))?;
            if generation.as_slice() != original_generation {
                continue;
            }
            let audience = match &recipient_audience {
                Some(audience) => audience,
                None => recipient_audience
                    .insert(history_owner::current_agent_audience(&tx, recipient)?),
            };
            let audience_allowed = match source.audience_allowed {
                Some(allowed) => allowed,
                None => *source.audience_allowed.insert(
                    history_owner::event_source_audience_block_in(
                        &tx,
                        actor,
                        source_scope,
                        audience,
                    )?
                    .is_none(),
                ),
            };
            if !audience_allowed {
                continue;
            }
            if let Some(manifest) = db(row.get_ref(7))?
                .as_str_or_null()
                .map_err(|_| Error::Storage("invalid EventInput disclosure manifest"))?
            {
                let allowed = match manifests.get(manifest) {
                    Some(&allowed) => allowed,
                    None => {
                        let allowed = history_owner::event_manifest_block_in(
                            &tx,
                            actor,
                            recipient.session,
                            audience,
                            Some(manifest),
                        )?
                        .is_none();
                        manifests.insert(manifest.to_owned(), allowed);
                        allowed
                    }
                };
                if !allowed {
                    continue;
                }
            }
            let subject: String = db(row.get(4))?;
            let data: Option<String> = db(row.get(6))?;
            inputs.push(EventReadyInput {
                delivery_id: db(row.get(0))?,
                source_ref: source_ref.to_owned(),
                payload: event_input::native_queue_payload(
                    &subject,
                    source_ref,
                    db(row.get(5))?,
                    data.as_deref(),
                )?,
            });
        }
        Ok((inputs, (scanned == limit).then_some(last)))
    }

    /// Accept one bounded subscription window under the selected rule and
    /// original recipient writer. Does not queue work, poll or wake a worker.
    pub fn deliver_event_wake_window(
        &self,
        rule: &EventSubscriptionView,
        limit: usize,
        writer_epoch: u64,
    ) -> Result<EventSubscriptionDeliveryRun> {
        self.deliver_subscription(
            &rule.recipient_ref,
            &rule.subject,
            limit,
            Delivery::Wake(rule, None, Some(writer_epoch)),
        )
    }

    /// Catch up a live v54 translation without requiring an attached driver.
    /// Commits accepted Inputs, not Queue custody or a wake signal.
    pub fn catch_up_translated_event_wake(
        &self,
        rule: &EventSubscriptionView,
        limit: usize,
    ) -> Result<()> {
        self.sweep_event_wake(rule, limit, None, || Ok(()), |_| Ok(()))
    }

    /// Recover unconsumed Inputs under the attached driver's original epoch.
    /// Recheck the live binding before each scan and Queue projection.
    /// Neither callback holds the Store lock.
    pub fn reconcile_event_wake(
        &self,
        actor: &PrincipalId,
        rule: &EventSubscriptionView,
        limit: usize,
        writer_epoch: u64,
        check: impl Fn() -> Result<()>,
        mut project: impl FnMut(&EventReadyInput) -> Result<()>,
    ) -> Result<()> {
        if actor.as_str() != rule.created_by {
            return Err(Error::Denied("Event wake actor differs from subscription"));
        }
        let mut after = 0;
        let mut recover = |through| {
            while after < through {
                let (inputs, next) = self.pending_event_wakes_through(
                    actor,
                    rule,
                    after,
                    through,
                    limit,
                    writer_epoch,
                )?;
                for input in &inputs {
                    check()?;
                    project(input)?;
                }
                // Even a partial or entirely hidden page exhausts this range.
                // A later wake starts over; this is not a durable ACK.
                after = next.unwrap_or(through);
            }
            Ok(())
        };
        if rule.state == EventSubscriptionState::Fulfilled {
            // Only recover the accepted one-shot; never scan its replacement.
            check()?;
            return recover(self.event_wake_tail()?.get());
        }
        self.sweep_event_wake(rule, limit, Some(writer_epoch), &check, recover)
    }

    fn event_wake_tail(&self) -> Result<StorePos> {
        let connection = self.connection()?;
        Ok(event_projection::snapshot(&connection)?.indexed_through)
    }

    fn sweep_event_wake(
        &self,
        rule: &EventSubscriptionView,
        limit: usize,
        writer_epoch: Option<u64>,
        check: impl Fn() -> Result<()>,
        mut recover: impl FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        let tail = self.event_wake_tail()?;
        loop {
            check()?;
            let run = self.deliver_subscription(
                &rule.recipient_ref,
                &rule.subject,
                limit,
                Delivery::Wake(rule, Some(tail), writer_epoch),
            )?;
            if !run.more || run.through >= tail.get() {
                // Another sweeper may have fulfilled a one-shot. Its original
                // Input is recoverable even when this scan made no progress.
                return recover(tail.get());
            }
            recover(run.through)?;
        }
    }

    /// Check the Store tail so quiet streams can advance past unrelated Events before retention.
    /// Caught-up and unsubscribed watches do not acquire the SQLite writer.
    pub(crate) fn directory_watch_delivery_pending(
        c: &rusqlite::Connection,
        origin: &str,
        subject: &aw_control::events::EventSubject,
    ) -> Result<bool> {
        db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM event_subscriptions_current s
             WHERE s.recipient_ref=?1 AND s.subject=?2 AND s.state='active' AND s.authority_ref=?3
             AND EXISTS(SELECT 1 FROM event_projection_index e WHERE e.commit_position>s.scan_position))",
            params![origin, subject.as_str(), DIRECTORY_WATCH_AUTHORITY],
            |r| r.get(0),
        ))
    }

    pub(crate) fn deliver_directory_watch_in(
        tx: &rusqlite::Connection,
        caller: &PrincipalId,
        origin: &str,
        subject: &aw_control::events::EventSubject,
        binding: &[u8; 32],
        limit: usize,
    ) -> Result<bool> {
        let run = Self::deliver_subscription_in(
            tx,
            origin,
            subject.as_str(),
            limit,
            Delivery::DirectoryWatch {
                caller,
                job: subject.source_ref(),
                binding,
            },
        )?;
        Ok(run.more && Self::directory_watch_delivery_pending(tx, origin, subject)?)
    }

    fn deliver_subscription(
        &self,
        recipient_ref: &str,
        subject: &str,
        limit: usize,
        delivery: Delivery<'_>,
    ) -> Result<EventSubscriptionDeliveryRun> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let run = Self::deliver_subscription_in(&tx, recipient_ref, subject, limit, delivery)?;
        db(tx.commit())?;
        Ok(run)
    }

    fn deliver_subscription_in(
        tx: &rusqlite::Connection,
        recipient_ref: &str,
        subject: &str,
        limit: usize,
        delivery: Delivery<'_>,
    ) -> Result<EventSubscriptionDeliveryRun> {
        if limit == 0 || limit > 256 {
            return Err(Error::Limit(
                "Event subscription delivery limit must be 1..256",
            ));
        }
        let pattern = EventPattern::parse_absolute(subject)
            .map_err(|_| Error::Denied("invalid Event subscription subject"))?;
        let Some(subscription) = subscription_row(tx, recipient_ref, pattern.as_str())? else {
            return match delivery {
                Delivery::DirectoryWatch { .. } => Ok(EventSubscriptionDeliveryRun::default()),
                _ => Err(Error::Denied("Event subscription is unavailable")),
            };
        };
        let watch_rule = subscription.authority_ref == DIRECTORY_WATCH_AUTHORITY;
        match delivery {
            Delivery::DirectoryWatch {
                caller,
                job,
                binding,
            } => {
                if !watch_rule || subscription.state != "active" {
                    return Ok(EventSubscriptionDeliveryRun::default());
                }
                if subscription.created_by != caller.as_str() {
                    return Err(Error::Denied(
                        "directory watch recipient differs from creator",
                    ));
                }
                crate::host_operation::sources::authorize_stream_in(
                    tx,
                    caller,
                    recipient_ref,
                    job,
                    binding,
                )?;
            }
            _ if watch_rule => {
                return Err(Error::Denied(
                    "directory watch delivery needs its original file grant",
                ))
            }
            _ => {}
        }
        if let Delivery::Wake(rule, _, epoch) = delivery {
            if let Some(epoch) = epoch {
                let (session, _) = agent_owner::key_for_ref(tx, recipient_ref)?;
                crate::workspace_writer::verify_writer_epoch_for_session(tx, &session, epoch)?;
            }
            if subscription.generation != rule.generation
                || subscription.authority_ref != rule.authority_ref
                || subscription.created_by != rule.created_by
                || subscription.state != "active"
            {
                if epoch.is_none() {
                    return Err(Error::Conflict("Event subscription replaced before wake"));
                }
                // A racing sweeper may already have accepted this one-shot.
                // Let the caller recover that exact input without scanning a
                // newer generation that reused the subject.
                let accepted: bool = db(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM event_one_shot_subscriptions
                     WHERE recipient_ref=?1 AND subject=?2 AND generation=?3 AND authority_ref=?4
                       AND created_by=?5 AND delivery_id IS NOT NULL)",
                    params![
                        recipient_ref,
                        subject,
                        rule.generation,
                        rule.authority_ref,
                        rule.created_by
                    ],
                    |row| row.get(0),
                ))?;
                if accepted {
                    return Ok(EventSubscriptionDeliveryRun::default());
                }
                return Err(Error::Conflict("Event subscription replaced before wake"));
            }
        }
        let mut run = EventSubscriptionDeliveryRun {
            through: subscription.scan_position,
            lagged: subscription.state == "lagged",
            ..Default::default()
        };
        if subscription.state != "active" {
            return Ok(run);
        }

        let placement = EventSelectorPlacement::from_stored(
            &subscription.placement_kind,
            subscription.placement_ref.clone(),
        )?;
        let parsed_placement = EventSelectorPlacement::for_native(&pattern)?;
        if parsed_placement != placement {
            return Err(Error::Storage(
                "Event subscription pattern disagrees with stored placement",
            ));
        }

        let once = is_once(tx, &subscription)?;
        // The writer transaction pins both routes. Epoch-free catch-up is
        // only for a captured compatibility rule, not native wake recovery.
        let translation = if once {
            None
        } else {
            event_input::legacy_compat(tx, &subscription)?
        };
        if matches!(delivery, Delivery::Wake(_, _, None)) && translation.is_none() {
            return Err(Error::Conflict("Event wake has no live translation"));
        }

        let creator = PrincipalId::new(subscription.created_by.clone())?;
        let scope = StoreScope::load(tx)?;
        if subscription.store_id != scope.id().as_str()
            || subscription.restore_generation != scope.restore_generation()
            || subscription.placement_token != placement.token(&scope)
        {
            lag_subscription_in(tx, &subscription, "store_scope_stale")?;
            run.lagged = true;
            return Ok(run);
        }
        let placement_snapshot = match event_placement::snapshot(tx, &creator, &placement) {
            Ok(Some(snapshot)) => snapshot,
            Ok(None) => {
                lag_subscription_in(tx, &subscription, "placement_stale")?;
                run.lagged = true;
                return Ok(run);
            }
            Err(Error::Conflict(_)) => {
                run.blocked = true;
                return Ok(run);
            }
            Err(other) => return Err(other),
        };
        if watch_rule {
            // The watch belongs to its issuing Agent. Its marker may predate withdrawal.
            let event_placement::EventPlacementSnapshot::Agent { session, branch } =
                &placement_snapshot
            else {
                return Err(Error::Storage(
                    "directory watch requires exact Agent placement",
                ));
            };
            crate::resources::project::require_active_agent_project(
                tx,
                agent_owner::AgentKey::new(session, branch),
            )?;
        }
        let start = StorePos::new(subscription.scan_position);
        if event_retention::expired_now(tx, start)? {
            lag_subscription_in(tx, &subscription, "retention_overtook_scan")?;
            run.lagged = true;
            return Ok(run);
        }

        use event_input::DeliveryRoute::{Native, Translated};
        // Give an authorized translated wake its original scheduling hint
        // when both routes name one Input. Native still checks its own grant.
        let (primary, secondary) = match translation.as_ref() {
            None => (Native(None), None),
            Some(rule) if rule.shadow_existing => (Translated(rule), Some(Native(Some(rule)))),
            Some(rule) => (Translated(rule), None),
        };
        let mut fence = EventScanFence::capture(tx)?;
        if let Delivery::Wake(_, Some(ceiling), _) = delivery {
            fence.ceiling = Some(ceiling);
        }
        let mut position = start;
        let mut examined = 0usize;
        let mut terminal = 0usize;
        let mut authority_cache =
            HashMap::<String, EventAuthorization<agent_owner::AgentAccessEvidence>>::new();

        'scan: while terminal < limit && examined < MAX_EVENT_SCAN_ROWS {
            let remaining = MAX_EVENT_SCAN_ROWS - examined;
            let result = event_scan::scan_events(
                tx,
                &fence,
                position,
                &pattern,
                remaining,
                || event_placement::state(tx, &creator, &placement, &placement_snapshot),
                |source| {
                    event_authority::input_source_visibility(
                        tx,
                        &creator,
                        &placement,
                        &placement_snapshot,
                        source,
                        &mut authority_cache,
                    )
                },
                |candidate, _source_evidence| {
                    event_authority::candidate_envelope(candidate).map(EventAuthorization::Allow)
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
                    // A native cursor (including a wildcard) can predate cutover.
                    // Only the migration may bridge a revision owned by the old book.
                    if crate::event_source::delivery_cutover_revision(tx, &event.source.reference)?
                        .is_some_and(|first| event.event_rev < first)
                    {
                        run.skipped += 1;
                        terminal += 1;
                        position = event.position;
                        continue;
                    }
                    for route in std::iter::once(primary).chain(secondary) {
                        let admission = event_input::admit_subscription_candidate(
                            tx,
                            &subscription,
                            &event,
                            &source_evidence,
                            &candidate_evidence,
                            route,
                        )?;
                        match record_admission(&mut run, admission) {
                            AdmissionProgress::Terminal => {}
                            AdmissionProgress::Blocked => {
                                run.blocked = true;
                                break 'scan;
                            }
                            AdmissionProgress::Stale => {
                                lag_subscription_in(tx, &subscription, "placement_stale")?;
                                run.lagged = true;
                                break 'scan;
                            }
                        }
                    }
                    if once && !run.ready_inputs.is_empty() {
                        position = event.position;
                        break;
                    }
                    terminal += 1;
                    position = event.position;
                }
                EventScanResult::ProvenSkip {
                    through,
                    examined: scanned,
                } => {
                    examined = examined.saturating_add(scanned);
                    run.skipped = run.skipped.saturating_add(scanned);
                    position = through;
                }
                EventScanResult::BlockedUnknown => {
                    run.blocked = true;
                    break;
                }
                EventScanResult::Stale => {
                    lag_subscription_in(tx, &subscription, "placement_stale")?;
                    run.lagged = true;
                    break;
                }
                EventScanResult::End { through, .. } => {
                    position = through;
                    break;
                }
            }
        }

        if !run.lagged && position != start {
            advance_scan_in(tx, &subscription, start, position)?;
        }
        let fulfilled = once && !run.ready_inputs.is_empty();
        if fulfilled {
            let admitted = db(tx.execute(
                "UPDATE event_one_shot_subscriptions SET delivery_id=?4
                 WHERE recipient_ref=?1 AND subject=?2 AND generation=?3 AND delivery_id IS NULL",
                params![
                    recipient_ref,
                    subject,
                    subscription.generation,
                    run.ready_inputs[0]
                ],
            ))?;
            let disabled = db(tx.execute(
                "UPDATE event_subscriptions_current SET state='disabled',updated_at=?4
                 WHERE recipient_ref=?1 AND subject=?2 AND generation=?3 AND state='active'",
                params![recipient_ref, subject, subscription.generation, now()],
            ))?;
            if (admitted, disabled) != (1, 1) {
                return Err(Error::Conflict(
                    "one-shot Event admission changed concurrently",
                ));
            }
        }
        run.more = !fulfilled
            && !run.blocked
            && !run.lagged
            && position != start
            && (terminal == limit || examined >= MAX_EVENT_SCAN_ROWS);
        run.through = position.get();
        Ok(run)
    }
}

pub(crate) fn subscription_view(
    recipient_ref: impl Into<String>,
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<EventSubscriptionView> {
    let state: String = row.get(2)?;
    let state = match state.as_str() {
        "active" => EventSubscriptionState::Active,
        "lagged" => EventSubscriptionState::Lagged,
        "fulfilled" => EventSubscriptionState::Fulfilled,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                2,
                "state".into(),
                rusqlite::types::Type::Text,
            ))
        }
    };
    Ok(EventSubscriptionView {
        recipient_ref: recipient_ref.into(),
        subject: row.get(0)?,
        generation: row.get(1)?,
        state,
        created_by: row.get(3)?,
        authority_ref: row.get(4)?,
        created_at: row.get(5)?,
        once: row.get(6)?,
    })
}

fn is_once(connection: &rusqlite::Connection, row: &StoredSubscription) -> Result<bool> {
    db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM event_one_shot_subscriptions WHERE recipient_ref=?1 AND subject=?2 AND generation=?3)",
        params![row.recipient_ref, row.subject, row.generation],
        |row| row.get(0),
    ))
}

enum AdmissionProgress {
    Terminal,
    Blocked,
    Stale,
}

fn record_admission(
    run: &mut EventSubscriptionDeliveryRun,
    admission: event_input::EventInputAdmission,
) -> AdmissionProgress {
    match admission {
        event_input::EventInputAdmission::Accepted { delivery_id } => {
            run.accepted += 1;
            run.ready_inputs.push(delivery_id);
            AdmissionProgress::Terminal
        }
        event_input::EventInputAdmission::Deduplicated { delivery_id } => {
            run.deduplicated += 1;
            if run.ready_inputs.last() != Some(&delivery_id) {
                run.ready_inputs.push(delivery_id);
            }
            AdmissionProgress::Terminal
        }
        event_input::EventInputAdmission::ProvenDenied => {
            run.skipped += 1;
            AdmissionProgress::Terminal
        }
        event_input::EventInputAdmission::AuthorizationUnavailable => AdmissionProgress::Blocked,
        event_input::EventInputAdmission::PlacementStale => AdmissionProgress::Stale,
    }
}

fn advance_scan_in(
    connection: &rusqlite::Connection,
    subscription: &StoredSubscription,
    expected: StorePos,
    through: StorePos,
) -> Result<()> {
    let changed = db(connection.execute(
        "UPDATE event_subscriptions_current
         SET scan_position=?1,updated_at=?2
         WHERE recipient_ref=?3 AND subject=?4 AND generation=?5
           AND state='active' AND scan_position=?6
           AND store_id=?7 AND restore_generation=?8",
        params![
            through.get(),
            now(),
            subscription.recipient_ref,
            subscription.subject,
            subscription.generation,
            expected.get(),
            subscription.store_id,
            subscription.restore_generation,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "Event subscription scan progress changed concurrently",
        ));
    }
    Ok(())
}

fn lag_subscription_in(
    connection: &rusqlite::Connection,
    subscription: &StoredSubscription,
    reason: &str,
) -> Result<()> {
    if reason.is_empty() || reason.len() > 256 {
        return Err(Error::Storage("invalid Event subscription lag reason"));
    }
    let changed = db(connection.execute(
        "UPDATE event_subscriptions_current
         SET state='lagged',lag_reason=?1,updated_at=?2
         WHERE recipient_ref=?3 AND subject=?4 AND generation=?5 AND state='active'",
        params![
            reason,
            now(),
            subscription.recipient_ref,
            subscription.subject,
            subscription.generation,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "Event subscription lag state changed concurrently",
        ));
    }
    event_cutover::retire_translation_in(
        connection,
        &subscription.recipient_ref,
        Some(&subscription.subject),
    )
}

/// Recipient lifecycle fence used by the Agent close owners.
///
/// Disabled tombstones retain the last generation so a later explicit re-enable
/// must mint a newer generation; an old in-flight admission can therefore never
/// become valid again after close/disable.
pub(crate) fn disable_recipient_in(
    connection: &rusqlite::Connection,
    recipient_ref: &str,
) -> Result<usize> {
    event_cutover::retire_translation_in(connection, recipient_ref, None)?;
    db(connection.execute(
        "UPDATE event_subscriptions_current
         SET state='disabled',lag_reason=NULL,updated_at=?1
         WHERE recipient_ref=?2 AND state IN ('active','lagged')",
        params![now(), recipient_ref],
    ))
}

pub(crate) fn subscription_row(
    connection: &rusqlite::Connection,
    recipient_ref: &str,
    subject: &str,
) -> Result<Option<StoredSubscription>> {
    db(connection
        .query_row(
            "SELECT recipient_ref,subject,generation,state,store_id,restore_generation,
                    placement_kind,placement_ref,placement_token,scan_position,created_by,authority_ref
             FROM event_subscriptions_current
             WHERE recipient_ref=?1 AND subject=?2",
            params![recipient_ref, subject],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, u64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, u64>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Vec<u8>>(8)?,
                    row.get::<_, u64>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, String>(11)?,
                ))
            },
        )
        .optional())?
    .map(
        |(
            recipient_ref,
            subject,
            generation,
            state,
            store_id,
            restore_generation,
            placement_kind,
            placement_ref,
            placement_token,
            scan_position,
            created_by,
            authority_ref,
        )| {
            if !matches!(state.as_str(), "active" | "lagged" | "disabled")
                || !matches!(placement_kind.as_str(), "agent" | "project" | "universe" | "group" | "sandbox")
            {
                return Err(Error::Storage("invalid Event subscription state"));
            }
            let placement_token: [u8; 32] = placement_token
                .try_into()
                .map_err(|_| Error::Storage("invalid Event subscription placement token"))?;
            Ok(StoredSubscription {
                recipient_ref,
                subject,
                generation,
                state,
                store_id,
                restore_generation,
                placement_kind,
                placement_ref,
                placement_token,
                scan_position,
                created_by,
                authority_ref,
            })
        },
    )
    .transpose()
}

pub(crate) fn authorize_management(
    connection: &rusqlite::Connection,
    actor: &PrincipalId,
    recipient: agent_owner::AgentKey<'_>,
) -> Result<(agent_owner::AgentAccessEvidence, &'static str)> {
    match agent_owner::authorize_permission(
        connection,
        actor,
        recipient,
        agent_owner::AgentPermission::Control,
    ) {
        Ok(evidence) => Ok((evidence, "control")),
        Err(Error::Denied(_)) => agent_owner::authorize_permission(
            connection,
            actor,
            recipient,
            agent_owner::AgentPermission::Manage,
        )
        .map(|evidence| (evidence, "manage")),
        Err(other) => Err(other),
    }
}

fn update(
    recipient_ref: &str,
    subject: &str,
    enabled: bool,
    changed: bool,
    generation: Option<u64>,
    state: Option<EventSubscriptionState>,
) -> EventSubscriptionUpdate {
    EventSubscriptionUpdate {
        recipient_ref: recipient_ref.to_owned(),
        subject: subject.to_owned(),
        enabled,
        changed,
        generation,
        state,
    }
}

#[cfg(test)]
impl SessionStore {
    /// Select the current rule for Store fixtures that exercise acceptance,
    /// not attachment. Production callers carry their original selection.
    pub(crate) fn deliver_current_event_for_test(
        &self,
        recipient: &str,
        subject: &str,
        limit: usize,
    ) -> Result<EventSubscriptionDeliveryRun> {
        let (rule, epoch) = self.read_agent_snapshot(|c| {
            let rule = db(c.query_row(
                "SELECT s.subject,s.generation,
                        CASE WHEN o.delivery_id IS NOT NULL THEN 'fulfilled' ELSE s.state END,
                        s.created_by,s.authority_ref,s.created_at,o.generation IS NOT NULL
                 FROM event_subscriptions_current s LEFT JOIN event_one_shot_subscriptions o
                        USING(recipient_ref,subject,generation)
                 WHERE s.recipient_ref=?1 AND s.subject=?2",
                params![recipient, subject],
                |row| subscription_view(recipient, row),
            ))?;
            let (session, _) = agent_owner::key_for_ref(c, recipient)?;
            let epoch =
                crate::workspace_writer::workspace_writer_for_session(c, &session)?.writer_epoch;
            Ok((rule, epoch))
        })?;
        self.deliver_event_wake_window(&rule, limit, epoch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_read::tests::create_agent;

    #[test]
    fn wake_catch_up_fences_both_delivery_and_pending_recovery() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("local")?;
        let agent = || create_agent(&store, &actor, std::path::Path::new("/tmp"));
        let source = agent();
        let recipient = agent();
        let subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&source, "#ready").unwrap();
        store.events_subscribe(&actor, subject.as_str(), &recipient, true)?;
        let rule = store
            .event_wake_rules(&actor, &recipient, None, 1)?
            .remove(0);
        let publish = || store.events_publish(&actor, &source, "#ready", None);
        let epoch = {
            let c = store.connection()?;
            let (session, _) = agent_owner::key_for_ref(&c, &recipient)?;
            crate::workspace_writer::workspace_writer_for_session(&c, &session)?.writer_epoch
        };
        let scan = || store.deliver_event_wake_window(&rule, 2, epoch);

        // One previously accepted Input without a signal, then two scan windows.
        publish()?;
        assert!(matches!(
            store.catch_up_translated_event_wake(&rule, 2),
            Err(Error::Conflict("Event wake has no live translation"))
        ));
        assert!(matches!(
            store.reconcile_event_wake(
                &actor,
                &rule,
                2,
                u64::MAX,
                || Ok(()),
                |_| panic!("stale projection")
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.deliver_event_wake_window(&rule, 2, epoch + 1),
            Err(Error::Conflict(_))
        ));
        let lost = scan()?;
        assert_eq!(lost.accepted, 1);
        for _ in 0..3 {
            publish()?;
        }
        let mut ids = Vec::new();
        store.reconcile_event_wake(
            &actor,
            &rule,
            2,
            epoch,
            || Ok(()),
            |input| {
                if ids.is_empty() {
                    publish()?; // Reenter the Store before the next scan window.
                }
                ids.push(input.delivery_id.clone());
                Ok(())
            },
        )?;
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[0], lost.ready_inputs[0]);
        let later = scan()?;
        assert_eq!(
            later.accepted, 1,
            "the next wake still owns the later Event"
        );
        ids.extend(later.ready_inputs);

        // Another scanner accepts an Input between recovery pages. It must
        // not extend this wake, and its cursor must not be rewound.
        for _ in 0..3 {
            publish()?;
        }
        let mut replay = Vec::new();
        store.reconcile_event_wake(
            &actor,
            &rule,
            2,
            epoch,
            || Ok(()),
            |input| {
                if replay.is_empty() {
                    publish()?;
                    assert_eq!(scan()?.accepted, 2);
                }
                replay.push(input.delivery_id.clone());
                Ok(())
            },
        )?;
        assert_eq!(replay.len(), 8);
        assert!(replay.starts_with(&ids));
        let mut pending = Vec::new();
        store.reconcile_event_wake(
            &actor,
            &rule,
            16,
            epoch,
            || Ok(()),
            |input| {
                pending.push(input.delivery_id.clone());
                Ok(())
            },
        )?;
        assert_eq!(pending.len(), 9);
        assert!(pending.starts_with(&replay));
        assert!(scan()?.ready_inputs.is_empty());
        // The repeated projections exercise one retained manifest in a page,
        // not simply nine independent grants with the same recipient.
        let manifests: u64 = db(store.connection()?.query_row(
            "SELECT COUNT(DISTINCT disclosure_manifest) FROM agent_event_inputs WHERE recipient_ref=?1",
            [&recipient],
            |row| row.get(0),
        ))?;
        assert_eq!(manifests, 1);

        // With a new source ACL generation, older Inputs remain accepted but
        // can't be projected. A full hidden page must not hide current Inputs.
        let viewers = store.create_principal_group(&actor, None, "Other viewers", &[])?;
        let (source_session, source_branch) = {
            let c = store.connection()?;
            agent_owner::key_for_ref(&c, &source)?
        };
        store.agent_access_set(
            &actor,
            &source_session,
            &source_branch,
            &viewers.reference,
            Some(crate::AgentPermissions::VIEW_ONLY),
            store.agent_public_revision(&actor, &source_session, &source_branch)?,
        )?;
        publish()?;
        publish()?;
        let fresh = store.deliver_event_wake_window(&rule, 16, epoch)?;
        assert_eq!(fresh.accepted, 2);
        let mut after_change = Vec::new();
        store.reconcile_event_wake(
            &actor,
            &rule,
            2,
            epoch,
            || Ok(()),
            |input| {
                after_change.push(input.delivery_id.clone());
                Ok(())
            },
        )?;
        assert_eq!(after_change, fresh.ready_inputs);
        Ok(())
    }
}
