//! Durable DL-200 EventHandler activation, receipt and ACK owner.
//!
//! Handler definitions live in EventHandlerRegistry. This module persists only
//! activation/progress plus one ordered in-flight receipt. Handler/product state
//! and external-effect idempotency stay with the handler host.

use crate::{
    agent_owner, db, event_authority,
    event_placement::{self, EventPlacementSnapshot, EventSelectorPlacement},
    event_read::{self, EventReadEvent},
    event_retention,
    event_scan::{self, EventAuthorization, EventScanFence, EventScanResult, MAX_EVENT_SCAN_ROWS},
    now,
    store_scope::{StorePos, StoreScope},
    Error, PrincipalId, Result, SessionStore, WeakSessionStore,
};
use aw_agent_core::{EventHandlerDescriptor, EventHandlerKey, EventHandlerRegistryReader};
use aw_tools::event_subject::EventPattern;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventHandlerStart {
    Now,
    EarliestAvailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventHandlerState {
    Active,
    Suspended,
    Lagged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventHandlerAuthority {
    pub principal: PrincipalId,
    pub reference: String,
    pub generation: u64,
}

impl EventHandlerAuthority {
    pub fn new(
        principal: PrincipalId,
        reference: impl Into<String>,
        generation: u64,
    ) -> Result<Self> {
        let reference = reference.into();
        if reference.is_empty()
            || reference.len() > 256
            || !reference.is_ascii()
            || reference.chars().any(char::is_control)
            || generation == 0
        {
            return Err(Error::Denied("invalid EventHandler service authority"));
        }
        Ok(Self {
            principal,
            reference,
            generation,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventHandlerActivation {
    pub extension: String,
    pub handler: String,
    pub activation_generation: u64,
    pub state: EventHandlerState,
    pub changed: bool,
}

/// One-use target for delayed suspension. Not a service grant, Process exit
/// observation or receipt. Does not keep the Store open.
pub struct EventHandlerSuspension {
    owner: WeakSessionStore,
    scope: StoreScope,
    definition: EventHandlerDescriptor,
    generation: u64,
}

impl EventHandlerSuspension {
    /// Stop delivery only if this durable registration and baseline still match.
    /// Polling or ACKing an Event does not change the selected activation.
    pub fn suspend(self, authority: &EventHandlerAuthority) -> Result<EventHandlerActivation> {
        let store = self
            .owner
            .upgrade()
            .ok_or(Error::Unavailable("original EventHandler Store closed"))?;
        store.suspend_handler_if(
            &self.definition.extension,
            &self.definition.id,
            authority,
            |tx, current| {
                if StoreScope::load(tx)? != self.scope {
                    return Err(Error::Conflict(
                        "EventHandler suspension StoreScope changed",
                    ));
                }
                self.check_target(current)
            },
        )
    }

    fn check_target(&self, current: &StoredHandler) -> Result<()> {
        require_definition(current, &self.definition)?;
        if current.store_id != self.scope.id().as_str()
            || current.restore_generation != self.scope.restore_generation()
            || current.activation_generation != self.generation
        {
            return Err(Error::Conflict("EventHandler suspension target changed"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventHandlerDelivery {
    pub receipt: String,
    pub event: EventReadEvent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "delivery")]
pub enum EventHandlerPoll {
    Delivery(Box<EventHandlerDelivery>),
    Empty,
    Blocked,
    Suspended,
    Lagged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventHandlerAck {
    pub receipt: String,
    pub advanced: bool,
}

#[derive(Clone, Debug)]
struct StoredHandler {
    extension: String,
    handler: String,
    schema_version: u32,
    registration_revision: u64,
    pattern: String,
    selector_sha256: [u8; 32],
    activation_generation: u64,
    state: EventHandlerState,
    service_principal: String,
    authority_ref: String,
    authority_generation: u64,
    store_id: String,
    restore_generation: u64,
    placement_kind: String,
    placement_ref: String,
    placement_token: [u8; 32],
    scan_position: u64,
    last_acked_receipt: Option<String>,
}

#[derive(Clone, Debug)]
struct StoredReceipt {
    activation_generation: u64,
    receipt_id: String,
    event_id: String,
    event_position: u64,
}

impl StoredHandler {
    fn scan_window(&self, receipt: Option<&StoredReceipt>) -> Result<(StorePos, usize)> {
        let Some(receipt) = receipt else {
            return Ok((StorePos::new(self.scan_position), MAX_EVENT_SCAN_ROWS));
        };
        if receipt.activation_generation != self.activation_generation {
            return Err(Error::Denied("EventHandler receipt activation is stale"));
        }
        if receipt.event_position <= self.scan_position {
            return Err(Error::Storage("EventHandler receipt is behind its cursor"));
        }
        // The issuing scan already proved every skip before this Event. Recheck
        // this row's authority, not today's first match from the old cursor.
        Ok((StorePos::new(receipt.event_position - 1), 1))
    }
}

impl SessionStore {
    pub fn events_handler_activate(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<EventHandlerActivation> {
        self.activate_handler(definition, authority, start, false, |tx| db(tx.commit()))
            .map(|(activation, _)| activation)
    }

    /// Admit a newly selected executor; do not take over an active cursor or rebaseline
    /// an incompatible one. Capture the loss target at the activation commit's StoreScope.
    /// Require the selected registration at commit, not just at lookup.
    pub fn events_handler_attach_executor<H: Send + Sync + 'static>(
        &self,
        registry: &EventHandlerRegistryReader,
        key: &EventHandlerKey<H>,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<(EventHandlerActivation, EventHandlerSuspension)> {
        let definition = key.descriptor();
        let (active, scope) = self.activate_handler(&definition, authority, start, true, |tx| {
            registry.try_while_registered(key, || db(tx.commit()))
        })?;
        if active.state != EventHandlerState::Active {
            return Err(Error::Conflict("EventHandler requires explicit recovery"));
        }
        let target = EventHandlerSuspension {
            owner: self.downgrade(),
            scope,
            definition,
            generation: active.activation_generation,
        };
        Ok((active, target))
    }

    fn activate_handler(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
        fresh: bool,
        commit: impl FnOnce(rusqlite::Transaction<'_>) -> Result<()>,
    ) -> Result<(EventHandlerActivation, StoreScope)> {
        let (pattern, placement) = validate_definition(definition)?;
        validate_authority(authority)?;

        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let _placement_snapshot = event_placement::admit(&tx, &authority.principal, &placement)?;
        let projection = crate::event_projection::snapshot(&tx)?;
        if !projection.usable {
            return Err(Error::Storage(
                "Event projection is unavailable; owner normalization required",
            ));
        }
        let selector_sha256 = event_scan::selector_hash(pattern.as_str());
        let placement_token = placement.token(&projection.scope);
        let current = handler_row(&tx, &definition.extension, &definition.id)?;

        if let Some(current) = current.as_ref() {
            let compatible = same_compatible_activation(
                current,
                definition,
                authority,
                &placement,
                &projection.scope,
                &selector_sha256,
                &placement_token,
            );
            if fresh {
                require_authority(current, authority)?;
                if !compatible
                    || current.state != EventHandlerState::Suspended
                    || definition.registration_revision <= current.registration_revision
                {
                    return Err(Error::Conflict("executor attachment needs a suspended compatible Handler and a newer registration"));
                }
            }
            if same_logical_activation(current, definition, authority, &placement, &selector_sha256)
            {
                if current.state == EventHandlerState::Lagged {
                    return Ok((handler_activation(current, false), projection.scope));
                }
                if current.store_id != projection.scope.id().as_str()
                    || current.restore_generation != projection.scope.restore_generation()
                    || current.placement_token != placement_token
                {
                    lag_handler(&tx, current, "store_scope_stale")?;
                    commit(tx)?;
                    return Ok((
                        EventHandlerActivation {
                            extension: current.extension.clone(),
                            handler: current.handler.clone(),
                            activation_generation: current.activation_generation,
                            state: EventHandlerState::Lagged,
                            changed: true,
                        },
                        projection.scope,
                    ));
                }
            } else if current.state == EventHandlerState::Lagged {
                return Err(Error::Conflict(
                    "lagged EventHandler requires explicit rebaseline",
                ));
            }
            if compatible {
                if event_retention::expired_now(&tx, StorePos::new(current.scan_position))? {
                    lag_handler(&tx, current, "retention_overtook_scan")?;
                    commit(tx)?;
                    return Ok((
                        EventHandlerActivation {
                            extension: current.extension.clone(),
                            handler: current.handler.clone(),
                            activation_generation: current.activation_generation,
                            state: EventHandlerState::Lagged,
                            changed: true,
                        },
                        projection.scope,
                    ));
                }
                let changed = current.state != EventHandlerState::Active
                    || current.registration_revision != definition.registration_revision;
                if changed {
                    let updated = db(tx.execute(
                        "UPDATE event_handler_cursors_current
                         SET registration_revision=?1,state='active',lag_reason=NULL,updated_at=?2
                         WHERE extension_id=?3 AND handler_id=?4
                           AND activation_generation=?5",
                        params![
                            definition.registration_revision,
                            now(),
                            definition.extension,
                            definition.id,
                            current.activation_generation,
                        ],
                    ))?;
                    if updated != 1 {
                        return Err(Error::Conflict(
                            "EventHandler activation changed concurrently",
                        ));
                    }
                }
                commit(tx)?;
                return Ok((
                    EventHandlerActivation {
                        extension: definition.extension.clone(),
                        handler: definition.id.clone(),
                        activation_generation: current.activation_generation,
                        state: EventHandlerState::Active,
                        changed,
                    },
                    projection.scope,
                ));
            }
        }

        let baseline = handler_baseline(&tx, start, projection.indexed_through)?;
        let generation = current
            .as_ref()
            .map(|current| {
                current
                    .activation_generation
                    .checked_add(1)
                    .ok_or(Error::Limit("EventHandler activation generation exhausted"))
            })
            .transpose()?
            .unwrap_or(1);
        let at = now();
        if current.is_some() {
            db(tx.execute(
                "DELETE FROM event_handler_receipts_current
                 WHERE extension_id=?1 AND handler_id=?2",
                params![definition.extension, definition.id],
            ))?;
            let changed = db(tx.execute(
                "UPDATE event_handler_cursors_current SET
                     handler_schema_version=?1,registration_revision=?2,pattern=?3,
                     selector_sha256=?4,activation_generation=?5,state='active',
                     service_principal=?6,authority_ref=?7,authority_generation=?8,
                     store_id=?9,restore_generation=?10,placement_kind=?11,
                     placement_ref=?12,placement_token=?13,baseline_position=?14,
                     scan_position=?14,last_acked_receipt_id=NULL,lag_reason=NULL,updated_at=?15
                 WHERE extension_id=?16 AND handler_id=?17",
                params![
                    definition.schema_version,
                    definition.registration_revision,
                    pattern.as_str(),
                    selector_sha256.as_slice(),
                    generation,
                    authority.principal.as_str(),
                    authority.reference,
                    authority.generation,
                    projection.scope.id().as_str(),
                    projection.scope.restore_generation(),
                    placement.kind(),
                    placement.reference(),
                    placement_token.as_slice(),
                    baseline.get(),
                    at,
                    definition.extension,
                    definition.id,
                ],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict(
                    "EventHandler activation changed concurrently",
                ));
            }
        } else {
            db(tx.execute(
                "INSERT INTO event_handler_cursors_current(
                     extension_id,handler_id,handler_schema_version,registration_revision,
                     pattern,selector_sha256,activation_generation,state,service_principal,
                     authority_ref,authority_generation,store_id,restore_generation,
                     placement_kind,placement_ref,placement_token,baseline_position,
                     scan_position,last_acked_receipt_id,lag_reason,created_at,updated_at
                 ) VALUES(
                     ?1,?2,?3,?4,?5,?6,1,'active',?7,?8,?9,?10,?11,
                     ?12,?13,?14,?15,?15,NULL,NULL,?16,?16
                 )",
                params![
                    definition.extension,
                    definition.id,
                    definition.schema_version,
                    definition.registration_revision,
                    pattern.as_str(),
                    selector_sha256.as_slice(),
                    authority.principal.as_str(),
                    authority.reference,
                    authority.generation,
                    projection.scope.id().as_str(),
                    projection.scope.restore_generation(),
                    placement.kind(),
                    placement.reference(),
                    placement_token.as_slice(),
                    baseline.get(),
                    at,
                ],
            ))?;
        }
        commit(tx)?;
        Ok((
            EventHandlerActivation {
                extension: definition.extension.clone(),
                handler: definition.id.clone(),
                activation_generation: generation,
                state: EventHandlerState::Active,
                changed: true,
            },
            projection.scope,
        ))
    }

    pub fn events_handler_rebaseline(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<EventHandlerActivation> {
        let (pattern, placement) = validate_definition(definition)?;
        validate_authority(authority)?;

        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current = handler_row(&tx, &definition.extension, &definition.id)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        let _placement_snapshot = event_placement::admit(&tx, &authority.principal, &placement)?;
        let projection = crate::event_projection::snapshot(&tx)?;
        if !projection.usable {
            return Err(Error::Storage(
                "Event projection is unavailable; owner normalization required",
            ));
        }
        let baseline = handler_baseline(&tx, start, projection.indexed_through)?;
        let generation = current
            .activation_generation
            .checked_add(1)
            .ok_or(Error::Limit("EventHandler activation generation exhausted"))?;
        let selector_sha256 = event_scan::selector_hash(pattern.as_str());
        let placement_token = placement.token(&projection.scope);
        db(tx.execute(
            "DELETE FROM event_handler_receipts_current
             WHERE extension_id=?1 AND handler_id=?2",
            params![definition.extension, definition.id],
        ))?;
        let changed = db(tx.execute(
            "UPDATE event_handler_cursors_current SET
                 handler_schema_version=?1,registration_revision=?2,pattern=?3,
                 selector_sha256=?4,activation_generation=?5,state='active',
                 service_principal=?6,authority_ref=?7,authority_generation=?8,
                 store_id=?9,restore_generation=?10,placement_kind=?11,
                 placement_ref=?12,placement_token=?13,baseline_position=?14,
                 scan_position=?14,last_acked_receipt_id=NULL,lag_reason=NULL,updated_at=?15
             WHERE extension_id=?16 AND handler_id=?17
               AND activation_generation=?18",
            params![
                definition.schema_version,
                definition.registration_revision,
                pattern.as_str(),
                selector_sha256.as_slice(),
                generation,
                authority.principal.as_str(),
                authority.reference,
                authority.generation,
                projection.scope.id().as_str(),
                projection.scope.restore_generation(),
                placement.kind(),
                placement.reference(),
                placement_token.as_slice(),
                baseline.get(),
                now(),
                definition.extension,
                definition.id,
                current.activation_generation,
            ],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "EventHandler rebaseline changed concurrently",
            ));
        }
        db(tx.commit())?;
        Ok(EventHandlerActivation {
            extension: definition.extension.clone(),
            handler: definition.id.clone(),
            activation_generation: generation,
            state: EventHandlerState::Active,
            changed: true,
        })
    }

    /// Capture an already active durable Handler, not whichever same-named
    /// Handler happens to be active when a later notification arrives.
    pub fn events_handler_prepare_suspend(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        activation_generation: u64,
    ) -> Result<EventHandlerSuspension> {
        validate_definition(definition)?;
        validate_authority(authority)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let current = handler_row(&tx, &definition.extension, &definition.id)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        require_authority(&current, authority)?;
        let target = EventHandlerSuspension {
            owner: self.downgrade(),
            scope: StoreScope::load(&tx)?,
            definition: definition.clone(),
            generation: activation_generation,
        };
        target.check_target(&current)?;
        if current.state != EventHandlerState::Active {
            return Err(Error::Conflict("EventHandler is not active"));
        }
        Ok(target)
    }

    pub fn events_handler_suspend(
        &self,
        extension: &str,
        handler: &str,
        authority: &EventHandlerAuthority,
    ) -> Result<EventHandlerActivation> {
        self.suspend_handler_if(extension, handler, authority, |_, _| Ok(()))
    }

    fn suspend_handler_if(
        &self,
        extension: &str,
        handler: &str,
        authority: &EventHandlerAuthority,
        check: impl FnOnce(&Connection, &StoredHandler) -> Result<()>,
    ) -> Result<EventHandlerActivation> {
        validate_authority(authority)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current = handler_row(&tx, extension, handler)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        require_authority(&current, authority)?;
        check(&tx, &current)?;
        // Lag already stops delivery. Disabling the handler cannot clear its
        // recovery requirement or turn a later reinstall into a fresh baseline.
        if current.state != EventHandlerState::Active {
            db(tx.commit())?;
            return Ok(handler_activation(&current, false));
        }
        let changed = db(tx.execute(
            "UPDATE event_handler_cursors_current
             SET state='suspended',updated_at=?1
             WHERE extension_id=?2 AND handler_id=?3 AND activation_generation=?4 AND state='active'",
            params![now(), extension, handler, current.activation_generation],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("EventHandler suspend changed concurrently"));
        }
        db(tx.commit())?;
        Ok(EventHandlerActivation {
            extension: extension.to_owned(),
            handler: handler.to_owned(),
            activation_generation: current.activation_generation,
            state: EventHandlerState::Suspended,
            changed: true,
        })
    }

    pub fn events_handler_poll(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
    ) -> Result<EventHandlerPoll> {
        let (pattern, _declared_placement) = validate_definition(definition)?;
        validate_authority(authority)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current = handler_row(&tx, &definition.extension, &definition.id)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        require_definition(&current, definition)?;
        require_authority(&current, authority)?;
        match current.state {
            EventHandlerState::Suspended => {
                db(tx.commit())?;
                return Ok(EventHandlerPoll::Suspended);
            }
            EventHandlerState::Lagged => {
                db(tx.commit())?;
                return Ok(EventHandlerPoll::Lagged);
            }
            EventHandlerState::Active => {}
        }

        let placement = match validate_current_placement(&tx, &current, authority) {
            Ok(placement) => placement,
            Err(Error::Conflict(_)) => {
                lag_handler(&tx, &current, "store_scope_stale")?;
                db(tx.commit())?;
                return Ok(EventHandlerPoll::Lagged);
            }
            Err(other) => return Err(other),
        };
        let placement_snapshot = match handler_placement_check(&tx, &placement, authority)? {
            HandlerPlacementCheck::Current(snapshot) => snapshot,
            HandlerPlacementCheck::Blocked => {
                db(tx.commit())?;
                return Ok(EventHandlerPoll::Blocked);
            }
            HandlerPlacementCheck::Stale => {
                lag_handler(&tx, &current, "placement_stale")?;
                db(tx.commit())?;
                return Ok(EventHandlerPoll::Lagged);
            }
        };
        let fence = EventScanFence::capture(&tx)?;
        if event_retention::expired_now(&tx, StorePos::new(current.scan_position))? {
            lag_handler(&tx, &current, "retention_overtook_scan")?;
            db(tx.commit())?;
            return Ok(EventHandlerPoll::Lagged);
        }

        let receipt = receipt_row(&tx, &current.extension, &current.handler)?;
        let result = scan_handler_once(
            &tx,
            &fence,
            current.scan_window(receipt.as_ref())?,
            authority,
            &pattern,
            &placement,
            &placement_snapshot,
        )?;
        let poll = if let Some(receipt) = receipt {
            match result {
                EventScanResult::Candidate { candidate, .. }
                    if candidate.event.event_id == receipt.event_id
                        && candidate.event.position.get() == receipt.event_position =>
                {
                    EventHandlerPoll::Delivery(Box::new(EventHandlerDelivery {
                        receipt: receipt.receipt_id,
                        event: event_read::project_event(
                            &candidate.event,
                            candidate.candidate_evidence,
                        ),
                    }))
                }
                EventScanResult::Stale => {
                    lag_handler(&tx, &current, "placement_stale")?;
                    EventHandlerPoll::Lagged
                }
                _ => EventHandlerPoll::Blocked,
            }
        } else {
            match result {
                EventScanResult::Candidate { candidate, .. } => {
                    let receipt_id = handler_receipt_id(
                        &current.extension,
                        &current.handler,
                        current.activation_generation,
                        &candidate.event.event_id,
                    );
                    db(tx.execute(
                        "INSERT INTO event_handler_receipts_current(
                             extension_id,handler_id,activation_generation,receipt_id,
                             event_id,event_position,created_at
                         ) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                        params![
                            current.extension,
                            current.handler,
                            current.activation_generation,
                            receipt_id,
                            candidate.event.event_id,
                            candidate.event.position.get(),
                            now(),
                        ],
                    ))?;
                    EventHandlerPoll::Delivery(Box::new(EventHandlerDelivery {
                        receipt: receipt_id,
                        event: event_read::project_event(
                            &candidate.event,
                            candidate.candidate_evidence,
                        ),
                    }))
                }
                EventScanResult::ProvenSkip { through, .. }
                | EventScanResult::End { through, .. } => {
                    advance_handler_scan(&tx, &current, through)?;
                    EventHandlerPoll::Empty
                }
                EventScanResult::BlockedUnknown => EventHandlerPoll::Blocked,
                EventScanResult::Stale => {
                    lag_handler(&tx, &current, "placement_stale")?;
                    EventHandlerPoll::Lagged
                }
            }
        };
        db(tx.commit())?;
        Ok(poll)
    }

    pub fn events_handler_ack(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        receipt_id: &str,
    ) -> Result<EventHandlerAck> {
        self.ack_if_retained(
            definition,
            authority,
            receipt_id,
            event_retention::expired_now,
        )
    }

    fn ack_if_retained(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        receipt_id: &str,
        expired: impl FnOnce(&Connection, StorePos) -> Result<bool>,
    ) -> Result<EventHandlerAck> {
        let (pattern, _declared_placement) = validate_definition(definition)?;
        validate_authority(authority)?;
        validate_receipt_id(receipt_id)?;

        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current = handler_row(&tx, &definition.extension, &definition.id)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        require_definition(&current, definition)?;
        require_authority(&current, authority)?;
        if current.last_acked_receipt.as_deref() == Some(receipt_id) {
            db(tx.commit())?;
            return Ok(EventHandlerAck {
                receipt: receipt_id.to_owned(),
                advanced: false,
            });
        }
        if current.state != EventHandlerState::Active {
            return Err(Error::Denied("EventHandler is not active"));
        }
        let receipt = receipt_row(&tx, &current.extension, &current.handler)?
            .filter(|receipt| receipt.receipt_id == receipt_id)
            .ok_or(Error::Denied("EventHandler receipt is unavailable"))?;
        let window = current.scan_window(Some(&receipt))?;

        let placement = match validate_current_placement(&tx, &current, authority) {
            Ok(placement) => placement,
            Err(Error::Conflict(_)) => {
                lag_handler(&tx, &current, "store_scope_stale")?;
                db(tx.commit())?;
                return Err(Error::Conflict("EventHandler became stale before ACK"));
            }
            Err(other) => return Err(other),
        };
        let placement_snapshot = match handler_placement_check(&tx, &placement, authority)? {
            HandlerPlacementCheck::Current(snapshot) => snapshot,
            HandlerPlacementCheck::Blocked => {
                return Err(Error::Conflict(
                    "EventHandler authority unavailable before ACK",
                ))
            }
            HandlerPlacementCheck::Stale => {
                lag_handler(&tx, &current, "placement_stale")?;
                db(tx.commit())?;
                return Err(Error::Conflict("EventHandler became stale before ACK"));
            }
        };
        let fence = EventScanFence::capture(&tx)?;
        if expired(&tx, StorePos::new(current.scan_position))? {
            lag_handler(&tx, &current, "retention_overtook_scan")?;
            db(tx.commit())?;
            return Err(Error::Conflict("EventHandler retention expired before ACK"));
        }
        match scan_handler_once(
            &tx,
            &fence,
            window,
            authority,
            &pattern,
            &placement,
            &placement_snapshot,
        )? {
            EventScanResult::Candidate { candidate, .. }
                if candidate.event.event_id == receipt.event_id
                    && candidate.event.position.get() == receipt.event_position =>
            {
                db(tx.execute(
                    "DELETE FROM event_handler_receipts_current
                     WHERE extension_id=?1 AND handler_id=?2 AND receipt_id=?3",
                    params![current.extension, current.handler, receipt_id],
                ))?;
                let changed = db(tx.execute(
                    "UPDATE event_handler_cursors_current
                     SET scan_position=?1,last_acked_receipt_id=?2,updated_at=?3
                     WHERE extension_id=?4 AND handler_id=?5
                       AND activation_generation=?6 AND state='active'
                       AND scan_position=?7",
                    params![
                        receipt.event_position,
                        receipt_id,
                        now(),
                        current.extension,
                        current.handler,
                        current.activation_generation,
                        current.scan_position,
                    ],
                ))?;
                if changed != 1 {
                    return Err(Error::Conflict("EventHandler ACK changed concurrently"));
                }
            }
            EventScanResult::Stale => {
                lag_handler(&tx, &current, "placement_stale")?;
                db(tx.commit())?;
                return Err(Error::Conflict("EventHandler became stale before ACK"));
            }
            _ => {
                return Err(Error::Conflict(
                    "EventHandler receipt cannot be reauthorized before ACK",
                ))
            }
        }
        db(tx.commit())?;
        Ok(EventHandlerAck {
            receipt: receipt_id.to_owned(),
            advanced: true,
        })
    }
}

fn validate_definition(
    definition: &EventHandlerDescriptor,
) -> Result<(EventPattern, EventSelectorPlacement)> {
    if definition.extension.is_empty()
        || definition.extension.len() > 48
        || definition.id.is_empty()
        || definition.id.len() > 48
        || definition.schema_version == 0
        || definition.registration_revision == 0
    {
        return Err(Error::Denied("invalid EventHandler definition identity"));
    }
    let pattern = EventPattern::parse_absolute(&definition.pattern)
        .map_err(|_| Error::Denied("invalid EventHandler pattern"))?;
    let placement = EventSelectorPlacement::from_pattern(&pattern)?;
    Ok((pattern, placement))
}

fn validate_authority(authority: &EventHandlerAuthority) -> Result<()> {
    if authority.reference.is_empty()
        || authority.reference.len() > 256
        || !authority.reference.is_ascii()
        || authority.reference.chars().any(char::is_control)
        || authority.generation == 0
    {
        return Err(Error::Denied("invalid EventHandler service authority"));
    }
    Ok(())
}

fn validate_receipt_id(receipt: &str) -> Result<()> {
    if receipt.len() != 68
        || !receipt.starts_with("ehr_")
        || !receipt[4..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Error::Denied("invalid EventHandler receipt identity"));
    }
    Ok(())
}

fn handler_baseline(
    connection: &Connection,
    start: EventHandlerStart,
    now_tail: StorePos,
) -> Result<StorePos> {
    match start {
        EventHandlerStart::Now => Ok(now_tail),
        EventHandlerStart::EarliestAvailable => {
            event_retention::earliest_available_after(connection)
        }
    }
}

fn same_logical_activation(
    current: &StoredHandler,
    definition: &EventHandlerDescriptor,
    authority: &EventHandlerAuthority,
    placement: &EventSelectorPlacement,
    selector_sha256: &[u8; 32],
) -> bool {
    current.schema_version == definition.schema_version
        && current.pattern == definition.pattern
        && current.selector_sha256 == *selector_sha256
        && current.service_principal == authority.principal.as_str()
        && current.authority_ref == authority.reference
        && current.authority_generation == authority.generation
        && current.placement_kind == placement.kind()
        && current.placement_ref == placement.reference()
}

fn same_compatible_activation(
    current: &StoredHandler,
    definition: &EventHandlerDescriptor,
    authority: &EventHandlerAuthority,
    placement: &EventSelectorPlacement,
    scope: &StoreScope,
    selector_sha256: &[u8; 32],
    placement_token: &[u8; 32],
) -> bool {
    same_logical_activation(current, definition, authority, placement, selector_sha256)
        && current.store_id == scope.id().as_str()
        && current.restore_generation == scope.restore_generation()
        && current.placement_token == *placement_token
}

fn require_definition(current: &StoredHandler, definition: &EventHandlerDescriptor) -> Result<()> {
    if current.schema_version != definition.schema_version
        || current.registration_revision != definition.registration_revision
        || current.pattern != definition.pattern
    {
        return Err(Error::Conflict(
            "EventHandler definition changed; explicit activation is required",
        ));
    }
    Ok(())
}

fn require_authority(current: &StoredHandler, authority: &EventHandlerAuthority) -> Result<()> {
    if current.service_principal != authority.principal.as_str()
        || current.authority_ref != authority.reference
        || current.authority_generation != authority.generation
    {
        return Err(Error::Denied("EventHandler service authority changed"));
    }
    Ok(())
}

fn validate_current_placement(
    connection: &Connection,
    current: &StoredHandler,
    authority: &EventHandlerAuthority,
) -> Result<EventSelectorPlacement> {
    let scope = StoreScope::load(connection)?;
    let placement = EventSelectorPlacement::from_stored(
        &current.placement_kind,
        current.placement_ref.clone(),
    )?;
    if current.store_id != scope.id().as_str()
        || current.restore_generation != scope.restore_generation()
        || current.placement_token != placement.token(&scope)
    {
        return Err(Error::Conflict(
            "EventHandler StoreScope/placement is stale",
        ));
    }
    let parsed = EventPattern::parse_absolute(&current.pattern)
        .map_err(|_| Error::Storage("stored EventHandler pattern is invalid"))?;
    if EventSelectorPlacement::from_pattern(&parsed)? != placement {
        return Err(Error::Storage(
            "stored EventHandler pattern disagrees with placement",
        ));
    }
    require_authority(current, authority)?;
    Ok(placement)
}

enum HandlerPlacementCheck {
    Current(EventPlacementSnapshot),
    Blocked,
    Stale,
}

fn handler_placement_check(
    connection: &Connection,
    placement: &EventSelectorPlacement,
    authority: &EventHandlerAuthority,
) -> Result<HandlerPlacementCheck> {
    let structural = match event_placement::snapshot(connection, &authority.principal, placement) {
        Ok(Some(snapshot)) => snapshot,
        Ok(None) => return Ok(HandlerPlacementCheck::Stale),
        Err(Error::Conflict(_)) => return Ok(HandlerPlacementCheck::Blocked),
        Err(other) => return Err(other),
    };
    match event_placement::admit(connection, &authority.principal, placement) {
        Ok(admitted) if admitted == structural => Ok(HandlerPlacementCheck::Current(structural)),
        Ok(_) => Err(Error::Storage(
            "EventHandler placement authority disagrees with structural placement",
        )),
        Err(Error::Denied(_)) | Err(Error::Conflict(_)) => Ok(HandlerPlacementCheck::Blocked),
        Err(other) => Err(other),
    }
}

fn scan_handler_once(
    connection: &Connection,
    fence: &EventScanFence,
    (after, limit): (StorePos, usize),
    authority: &EventHandlerAuthority,
    pattern: &EventPattern,
    placement: &EventSelectorPlacement,
    placement_snapshot: &EventPlacementSnapshot,
) -> Result<EventScanResult<event_authority::EventSourceEvidence, event_authority::EventEnvelope>> {
    let mut authority_cache =
        HashMap::<String, EventAuthorization<agent_owner::AgentAccessEvidence>>::new();
    event_scan::scan_events(
        connection,
        fence,
        after,
        pattern,
        limit,
        || {
            event_placement::state(
                connection,
                &authority.principal,
                placement,
                placement_snapshot,
            )
        },
        |source| {
            event_authority::source_visibility(
                connection,
                &authority.principal,
                placement,
                source,
                &mut authority_cache,
            )
        },
        |candidate, _source_evidence| {
            event_authority::candidate_authority(connection, &authority.principal, candidate)
        },
    )
}

fn advance_handler_scan(
    connection: &Connection,
    current: &StoredHandler,
    through: StorePos,
) -> Result<()> {
    if through.get() == current.scan_position {
        return Ok(());
    }
    let changed = db(connection.execute(
        "UPDATE event_handler_cursors_current
         SET scan_position=?1,updated_at=?2
         WHERE extension_id=?3 AND handler_id=?4
           AND activation_generation=?5 AND state='active'
           AND scan_position=?6",
        params![
            through.get(),
            now(),
            current.extension,
            current.handler,
            current.activation_generation,
            current.scan_position,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "EventHandler scan progress changed concurrently",
        ));
    }
    Ok(())
}

fn lag_handler(connection: &Connection, current: &StoredHandler, reason: &str) -> Result<()> {
    db(connection.execute(
        "DELETE FROM event_handler_receipts_current
         WHERE extension_id=?1 AND handler_id=?2",
        params![current.extension, current.handler],
    ))?;
    let changed = db(connection.execute(
        "UPDATE event_handler_cursors_current
         SET state='lagged',lag_reason=?1,updated_at=?2
         WHERE extension_id=?3 AND handler_id=?4
           AND activation_generation=?5 AND state IN ('active','suspended')",
        params![
            reason,
            now(),
            current.extension,
            current.handler,
            current.activation_generation,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "EventHandler lag state changed concurrently",
        ));
    }
    Ok(())
}

fn handler_activation(current: &StoredHandler, changed: bool) -> EventHandlerActivation {
    EventHandlerActivation {
        extension: current.extension.clone(),
        handler: current.handler.clone(),
        activation_generation: current.activation_generation,
        state: current.state,
        changed,
    }
}

fn handler_receipt_id(
    extension: &str,
    handler: &str,
    activation_generation: u64,
    event_id: &str,
) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-event-handler-receipt-v1\0");
    for part in [
        extension.as_bytes(),
        handler.as_bytes(),
        event_id.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.update(activation_generation.to_be_bytes());
    format!("ehr_{:x}", hash.finalize())
}

fn handler_row(
    connection: &Connection,
    extension: &str,
    handler: &str,
) -> Result<Option<StoredHandler>> {
    db(connection
        .query_row(
            "SELECT extension_id,handler_id,handler_schema_version,registration_revision,
                    pattern,selector_sha256,activation_generation,state,service_principal,
                    authority_ref,authority_generation,store_id,restore_generation,
                    placement_kind,placement_ref,placement_token,
                    scan_position,last_acked_receipt_id
             FROM event_handler_cursors_current
             WHERE extension_id=?1 AND handler_id=?2",
            params![extension, handler],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, u32>(2)?,
                    row.get::<_, u64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Vec<u8>>(5)?,
                    row.get::<_, u64>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, u64>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, u64>(12)?,
                    row.get::<_, String>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, Vec<u8>>(15)?,
                    row.get::<_, u64>(16)?,
                    row.get::<_, Option<String>>(17)?,
                ))
            },
        )
        .optional())?
    .map(
        |(
            extension,
            handler,
            schema_version,
            registration_revision,
            pattern,
            selector_sha256,
            activation_generation,
            state,
            service_principal,
            authority_ref,
            authority_generation,
            store_id,
            restore_generation,
            placement_kind,
            placement_ref,
            placement_token,
            scan_position,
            last_acked_receipt,
        )| {
            let selector_sha256: [u8; 32] = selector_sha256
                .try_into()
                .map_err(|_| Error::Storage("invalid EventHandler selector hash"))?;
            let placement_token: [u8; 32] = placement_token
                .try_into()
                .map_err(|_| Error::Storage("invalid EventHandler placement token"))?;
            let state = match state.as_str() {
                "active" => EventHandlerState::Active,
                "suspended" => EventHandlerState::Suspended,
                "lagged" => EventHandlerState::Lagged,
                _ => return Err(Error::Storage("invalid EventHandler state")),
            };
            Ok(StoredHandler {
                extension,
                handler,
                schema_version,
                registration_revision,
                pattern,
                selector_sha256,
                activation_generation,
                state,
                service_principal,
                authority_ref,
                authority_generation,
                store_id,
                restore_generation,
                placement_kind,
                placement_ref,
                placement_token,
                scan_position,
                last_acked_receipt,
            })
        },
    )
    .transpose()
}

fn receipt_row(
    connection: &Connection,
    extension: &str,
    handler: &str,
) -> Result<Option<StoredReceipt>> {
    db(connection
        .query_row(
            "SELECT activation_generation,receipt_id,event_id,event_position
             FROM event_handler_receipts_current
             WHERE extension_id=?1 AND handler_id=?2",
            params![extension, handler],
            |row| {
                Ok(StoredReceipt {
                    activation_generation: row.get(0)?,
                    receipt_id: row.get(1)?,
                    event_id: row.get(2)?,
                    event_position: row.get(3)?,
                })
            },
        )
        .optional())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionBinding;
    use aw_agent_core::{ExtensionRegistry, View, ViewFailure};
    use aw_store_api::SessionBackend as _;
    use std::path::PathBuf;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn pending_receipt_rechecks_its_event_not_a_previously_hidden_source() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let owner = PrincipalId::new("internal:fixture:publisher")?;
        let reader = PrincipalId::new("internal:fixture:reader")?;
        let create = |principal: &PrincipalId, title| -> Result<String> {
            let (session, branch) = store.create(principal, title, binding())?;
            let c = store.connection()?;
            agent_owner::canonical_ref(&c, agent_owner::AgentKey::new(&session.id, &branch.id))
        };
        let earlier = create(&owner, "earlier")?;
        let pending = create(&owner, "pending")?;
        create(&reader, "reader")?;
        let user = {
            let c = store.connection()?;
            crate::user_for_principal(&c, &reader)?.unwrap()
        };
        let principal_ref = format!("/d:{}/i:{user}", store.default_domain(&owner)?.id);
        let view = |agent: &str, allow: bool| {
            store.agent_access_set_ref(
                &owner,
                agent,
                &principal_ref,
                allow.then_some(crate::AgentPermissions::VIEW_ONLY),
                store.agent_get(&owner, agent)?.rev,
            )
        };
        view(&pending, true)?;
        let pattern = "d:*.i:*.p:*.a:*.e:#ready";
        let registry = ExtensionRegistry::new();
        let key = registry
            .event_handlers()
            .register("fixture", "receipts", pattern, 1, ())?;
        let definition = key.descriptor();
        let authority = EventHandlerAuthority::new(reader.clone(), "svc:fixture:reader", 1)?;
        store.events_handler_activate(&definition, &authority, EventHandlerStart::Now)?;
        for (agent, n) in [(&earlier, 1), (&pending, 2)] {
            store.events_publish(&owner, agent, "#ready", Some(&serde_json::json!({"n":n})))?;
        }
        let poll = || store.events_handler_poll(&definition, &authority);
        let EventHandlerPoll::Delivery(original) = poll()? else {
            panic!("expected the visible Event")
        };
        assert_eq!(original.event.data, Some(serde_json::json!({"n":2})));
        let ack = || store.events_handler_ack(&definition, &authority, &original.receipt);
        view(&earlier, true)?;
        let read = |after| -> Result<_> {
            let crate::EventReadOutcome::Page(page) =
                store.events_read_page(&reader, pattern, after, 16)?
            else {
                panic!("expected a new authorized scan")
            };
            Ok(page)
        };
        let start = read(crate::EventReadAfter::Earliest)?;
        let page = read(crate::EventReadAfter::Checkpoint(start.next))?;
        assert_eq!(page.events.len(), 2);
        assert_eq!(page.events[0].data, Some(serde_json::json!({"n":1})));
        assert_eq!(poll()?, EventHandlerPoll::Delivery(original.clone()));
        view(&pending, false)?;
        assert_eq!(poll()?, EventHandlerPoll::Blocked);
        assert!(matches!(ack(), Err(Error::Conflict(_))));
        view(&pending, true)?;
        assert_eq!(poll()?, EventHandlerPoll::Delivery(original.clone()));
        assert!(ack()?.advanced);
        assert!(!ack()?.advanced);
        assert_eq!(poll()?, EventHandlerPoll::Empty);
        Ok(())
    }

    #[test]
    fn handler_receipt_replays_until_ack_and_suspend_preserves_backlog() {
        thread_local! {
            static ON_DECODE: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
        }
        fn read_count<'de, D: serde::Deserializer<'de>>(
            d: D,
        ) -> std::result::Result<u64, D::Error> {
            let n = u64::deserialize(d)?;
            if let Some(update) = ON_DECODE.take() {
                update();
            }
            Ok(n)
        }
        #[derive(Serialize, Deserialize)]
        struct Ready {
            #[serde(deserialize_with = "read_count")]
            n: u64,
        }
        #[derive(Default)]
        struct Indexer(std::sync::Arc<std::sync::Mutex<Vec<u64>>>);
        impl Indexer {
            fn apply(&self, event: Ready) {
                self.0.lock().unwrap().push(event.n);
            }
        }
        struct Indexed;
        impl View for Indexed {
            type Resource = Vec<u64>;
            type Query = ();
            type Output = Vec<u64>;
            fn read(
                &self,
                resource: &Vec<u64>,
                (): (),
            ) -> std::result::Result<Vec<u64>, ViewFailure> {
                Ok(resource.clone())
            }
        }
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:fixture:event-handler").unwrap();
        let (session, branch) = store.create(&actor, "handler source", binding()).unwrap();
        let binding = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let agent_ref = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            binding.agent_handle
        );
        let registry = ExtensionRegistry::new();
        let (event, key, view, subject) = registry
            .register("fixture", Some(0), |registration| {
                let version = aw_agent_core::ComponentVersion::new("fixture-v2", 1)?;
                let event = registration.event_type::<Ready>("ready", version.clone())?;
                let subject = aw_tools::event_subject::EventSubject::from_resource_ref(
                    &agent_ref,
                    event.event(),
                )
                .unwrap();
                let key = registration.event_handler(
                    "indexer",
                    subject.as_str(),
                    version.clone(),
                    Indexer::default(),
                )?;
                let view = registration.wire_view("indexed", version, Indexed)?;
                Ok((event, key, view, subject))
            })
            .unwrap();
        let event_reader = registry.event_types().reader().unwrap();
        let reader = registry.event_handlers().reader().unwrap();
        let view_reader = registry.views().reader().unwrap();
        let definition = reader.descriptor(&key).unwrap();
        let authority =
            EventHandlerAuthority::new(actor.clone(), "svc:fixture:indexer", 1).unwrap();

        store
            .events_publish_typed(&event_reader, &event, &actor, &agent_ref, &Ready { n: 1 })
            .unwrap();

        let active = store
            .events_handler_activate(
                &definition,
                &authority,
                EventHandlerStart::EarliestAvailable,
            )
            .unwrap();
        assert_eq!(active.state, EventHandlerState::Active);
        assert_eq!(active.activation_generation, 1);

        let first = match store.events_handler_poll(&definition, &authority).unwrap() {
            EventHandlerPoll::Delivery(delivery) => delivery,
            other => panic!("unexpected first Handler poll: {other:?}"),
        };
        assert_eq!(first.event.subject, subject.as_str());
        assert_eq!(first.event.data, Some(serde_json::json!({"n":1})));

        let replay = match store.events_handler_poll(&definition, &authority).unwrap() {
            EventHandlerPoll::Delivery(delivery) => delivery,
            other => panic!("unexpected Handler receipt replay: {other:?}"),
        };
        assert_eq!(replay.receipt, first.receipt);
        assert_eq!(replay.event.id, first.event.id);
        // Delivery/replay remains with the original Store. The native handler
        // runs once under the host's existing receipt/ACK discipline.
        let indexer = reader.get(&key).unwrap();
        let types = registry.event_types();
        ON_DECODE.set(Some(Box::new(move || {
            types.register::<Ready>("fixture", "other", 1).unwrap();
        })));
        indexer.apply(
            event_reader
                .decode(
                    &event,
                    first.event.schema.as_ref(),
                    first.event.data.as_ref(),
                )
                .unwrap(),
        );

        let ack = store
            .events_handler_ack(&definition, &authority, &first.receipt)
            .unwrap();
        assert!(ack.advanced);
        let replayed_ack = store
            .events_handler_ack(&definition, &authority, &first.receipt)
            .unwrap();
        assert!(!replayed_ack.advanced);
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Empty
        );

        store
            .events_publish_typed(&event_reader, &event, &actor, &agent_ref, &Ready { n: 2 })
            .unwrap();
        let second = match store.events_handler_poll(&definition, &authority).unwrap() {
            EventHandlerPoll::Delivery(delivery) => delivery,
            other => panic!("unexpected second Handler delivery: {other:?}"),
        };
        assert_ne!(second.receipt, first.receipt);

        let capture = || {
            store
                .events_handler_prepare_suspend(
                    &definition,
                    &authority,
                    active.activation_generation,
                )
                .unwrap()
        };
        let late = capture();
        let wrong_authority =
            EventHandlerAuthority::new(actor.clone(), "svc:fixture:indexer", 2).unwrap();
        assert!(matches!(
            capture().suspend(&wrong_authority),
            Err(Error::Denied(_))
        ));
        let suspended = capture().suspend(&authority).unwrap();
        assert_eq!(suspended.state, EventHandlerState::Suspended);
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Suspended
        );

        // Replace the executable, not the product state or Store cursor. Merely
        // registering the compatible version does not make its receipt usable.
        registry
            .event_handlers()
            .remove(&key, Some(key.registration_revision()))
            .unwrap();
        assert!(reader.get(&key).is_err());
        let prior = definition;
        let next = registry
            .register("fixture", None, |stage| {
                stage.event_handler(
                    "indexer",
                    subject.as_str(),
                    aw_agent_core::ComponentVersion::new("fixture-v3", 1)?,
                    Indexer(indexer.0.clone()),
                )
            })
            .unwrap();
        let definition = reader.descriptor(&next).unwrap();
        assert_ne!(
            definition.registration_revision,
            prior.registration_revision
        );
        assert!(matches!(
            store.events_handler_poll(&definition, &authority),
            Err(Error::Conflict(_))
        ));
        let resumed = store
            .events_handler_activate(&definition, &authority, EventHandlerStart::Now)
            .unwrap();
        assert!(resumed.changed);
        assert_eq!(resumed.activation_generation, 1);
        // Compatible reload preserves the baseline, not the retired executable.
        assert!(matches!(
            late.suspend(&authority),
            Err(Error::Conflict(
                "EventHandler definition changed; explicit activation is required"
            ))
        ));
        let before_rebaseline = store
            .events_handler_prepare_suspend(&definition, &authority, resumed.activation_generation)
            .unwrap();
        assert!(matches!(
            store.events_handler_poll(&prior, &authority),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.events_handler_ack(&prior, &authority, &second.receipt),
            Err(Error::Conflict(_))
        ));
        let replay_after_resume = match store.events_handler_poll(&definition, &authority).unwrap()
        {
            EventHandlerPoll::Delivery(delivery) => delivery,
            other => panic!("unexpected resumed Handler receipt: {other:?}"),
        };
        assert_eq!(replay_after_resume.receipt, second.receipt);
        assert_eq!(replay_after_resume.event.id, second.event.id);
        assert_eq!(
            replay_after_resume.event.data,
            Some(serde_json::json!({"n":2}))
        );
        let replacement = reader.get(&next).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&replacement, &indexer));
        let decode = |key| {
            event_reader.decode(
                key,
                second.event.schema.as_ref(),
                second.event.data.as_ref(),
            )
        };
        let types = registry.event_types();
        let old = event.clone();
        ON_DECODE.set(Some(Box::new(move || {
            types.remove(&old, None).unwrap();
        })));
        assert!(matches!(
            decode(&event),
            Err(Error::Denied("EventType handle is stale"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Delivery(second.clone())
        );
        let event = registry
            .event_types()
            .register::<Ready>("fixture", "ready", 1)
            .unwrap();
        replacement.apply(decode(&event).unwrap());
        let projection = indexer.0.lock().unwrap().clone();
        assert_eq!(
            view_reader
                .get(&view)
                .unwrap()
                .read(&projection, ())
                .unwrap(),
            vec![1, 2]
        );
        assert_eq!(
            view_reader.read_wire("fixture.indexed", &projection, serde_json::Value::Null, 64),
            aw_agent_core::ViewOutcome::Ok {
                value: serde_json::json!([1, 2])
            },
        );
        store
            .events_handler_ack(&definition, &authority, &second.receipt)
            .unwrap();
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Empty
        );

        store
            .events_publish_typed(&event_reader, &event, &actor, &agent_ref, &Ready { n: 3 })
            .unwrap();
        let EventHandlerPoll::Delivery(third) =
            store.events_handler_poll(&definition, &authority).unwrap()
        else {
            panic!("expected third Handler delivery");
        };
        store
            .events_publish_typed(&event_reader, &event, &actor, &agent_ref, &Ready { n: 4 })
            .unwrap();
        // Scale the same time/count floor to one Event: the receipt still exists,
        // but its unacknowledged range has left the promised history before ACK.
        let newest_only = |connection: &Connection, position| {
            event_retention::expired_with_minimum(connection, position, i64::MAX, 1)
        };
        // A dirty projection cannot establish lag or discard the receipt.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE event_projection_index SET event_rev=event_rev WHERE event_id=?1",
                [&third.event.id],
            )
            .unwrap();
        assert!(matches!(
            store.ack_if_retained(&definition, &authority, &third.receipt, newest_only),
            Err(Error::Storage(
                "Event projection is unavailable; owner normalization required"
            ))
        ));
        crate::event_projection::normalize(&mut store.connection().unwrap()).unwrap();
        assert!(matches!(
            store.ack_if_retained(&definition, &authority, &third.receipt, newest_only),
            Err(Error::Conflict("EventHandler retention expired before ACK"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Lagged
        );
        let prior_ack = store
            .events_handler_ack(&definition, &authority, &second.receipt)
            .unwrap();
        assert!(!prior_ack.advanced);
        let still_lagged = store
            .events_handler_activate(&definition, &authority, EventHandlerStart::Now)
            .unwrap();
        assert_eq!(still_lagged.state, EventHandlerState::Lagged);
        assert!(!still_lagged.changed);
        assert_eq!(still_lagged.activation_generation, 1);

        let rebaselined = store
            .events_handler_rebaseline(&definition, &authority, EventHandlerStart::Now)
            .unwrap();
        assert_eq!(rebaselined.state, EventHandlerState::Active);
        assert_eq!(rebaselined.activation_generation, 2);
        assert!(rebaselined.changed);
        assert!(matches!(
            before_rebaseline.suspend(&authority),
            Err(Error::Conflict("EventHandler suspension target changed"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Empty
        );
    }
}
