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
use aw_agent_core::{
    event_handler::EventHandlerFence, EventHandlerDescriptor, EventHandlerKey,
    EventHandlerRegistryReader,
};
use aw_tools::event_subject::EventPattern;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{borrow::Cow, collections::HashMap};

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
    fn store(&self) -> Result<SessionStore> {
        self.owner
            .upgrade()
            .ok_or(Error::Unavailable("original EventHandler Store closed"))
    }

    fn matches_activation(&self, current: &StoredHandler) -> bool {
        current.store_id == self.scope.id().as_str()
            && current.restore_generation == self.scope.restore_generation()
            && current.activation_generation == self.generation
    }

    /// Stop delivery only if this durable registration and baseline still match.
    /// Polling or ACKing an Event does not change the selected activation.
    pub fn suspend(self, authority: &EventHandlerAuthority) -> Result<EventHandlerActivation> {
        self.store()?.suspend_handler_if(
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
        if !self.matches_activation(current) {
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

#[derive(Clone)]
struct HandlerSelector {
    pattern: EventPattern,
    placement: EventSelectorPlacement,
}

/// One attached executor. No retained Store, service authority or registry
/// ownership. Only attachment (not a prepared suspension) admits delivery.
pub struct EventHandlerExecutor {
    target: EventHandlerSuspension,
    registration: EventHandlerFence,
    selector: HandlerSelector,
}

impl EventHandlerExecutor {
    /// Poll the original activation. Delivery is not callback or effect authority.
    pub fn poll(&self, authority: &EventHandlerAuthority) -> Result<EventHandlerPoll> {
        self.target
            .store()?
            .poll_handler(Delivery::Attached(self, None), authority)
    }

    /// As with `poll`, with a nonwaiting host readiness check at active commit.
    /// The check must not call user code or reenter the Store or registry.
    pub fn poll_checked(
        &self,
        authority: &EventHandlerAuthority,
        check_ready: impl Fn() -> Result<()>,
    ) -> Result<EventHandlerPoll> {
        self.target
            .store()?
            .poll_handler(Delivery::Attached(self, Some(&check_ready)), authority)
    }

    /// Explicitly settle this receipt after independent acceptance of the Event.
    pub fn ack(&self, authority: &EventHandlerAuthority, receipt: &str) -> Result<EventHandlerAck> {
        self.ack_with_readiness(authority, receipt, None)
    }

    /// As with `ack`, with the same readiness check as `poll_checked`.
    /// A refusal leaves the pending receipt in place.
    pub fn ack_checked(
        &self,
        authority: &EventHandlerAuthority,
        receipt: &str,
        check_ready: impl Fn() -> Result<()>,
    ) -> Result<EventHandlerAck> {
        self.ack_with_readiness(authority, receipt, Some(&check_ready))
    }

    fn ack_with_readiness(
        &self,
        authority: &EventHandlerAuthority,
        receipt: &str,
        check_ready: Option<&dyn Fn() -> Result<()>>,
    ) -> Result<EventHandlerAck> {
        self.target.store()?.ack_if_retained(
            Delivery::Attached(self, check_ready),
            authority,
            receipt,
            event_retention::expired_now,
        )
    }

    /// Retiring an implementation must not prevent disabling its original cursor.
    pub fn suspend(self, authority: &EventHandlerAuthority) -> Result<EventHandlerActivation> {
        self.target.suspend(authority)
    }
}

#[derive(Clone, Copy)]
enum Delivery<'a> {
    Administrative(&'a EventHandlerDescriptor),
    Attached(&'a EventHandlerExecutor, Option<&'a dyn Fn() -> Result<()>>),
}

impl<'a> Delivery<'a> {
    fn definition(self) -> &'a EventHandlerDescriptor {
        match self {
            Self::Administrative(definition) => definition,
            Self::Attached(executor, _) => &executor.target.definition,
        }
    }

    fn selector(self) -> Result<Cow<'a, HandlerSelector>> {
        match self {
            Self::Administrative(definition) => validate_definition(definition).map(Cow::Owned),
            Self::Attached(executor, _) => Ok(Cow::Borrowed(&executor.selector)),
        }
    }

    fn current(
        self,
        tx: &Connection,
        authority: &EventHandlerAuthority,
    ) -> Result<(StoredHandler, StoreScope)> {
        let definition = self.definition();
        let current = handler_row(tx, &definition.extension, &definition.id)?
            .ok_or(Error::Denied("EventHandler activation is unavailable"))?;
        require_definition(&current, definition)?;
        require_authority(&current, authority)?;
        let scope = StoreScope::load(tx)?;
        if let Self::Attached(executor, _) = self {
            if scope != executor.target.scope || !executor.target.matches_activation(&current) {
                return Err(Error::Conflict("EventHandler executor activation changed"));
            }
        }
        Ok((current, scope))
    }

    // Registration still fences factual replies and lag. Readiness only
    // gates active delivery/progress, not a factual change to Lagged.
    fn commit(self, tx: rusqlite::Transaction<'_>, state: EventHandlerState) -> Result<()> {
        match self {
            Self::Administrative(_) => db(tx.commit()),
            Self::Attached(executor, check_ready) => {
                executor
                    .registration
                    .try_while_registered(self.definition(), || {
                        if let Some(check) =
                            check_ready.filter(|_| state == EventHandlerState::Active)
                        {
                            check()?;
                        }
                        db(tx.commit())
                    })
            }
        }
    }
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
    fn matches_scope(&self, scope: &StoreScope, token: &[u8; 32]) -> bool {
        self.store_id == scope.id().as_str()
            && self.restore_generation == scope.restore_generation()
            && self.placement_token == *token
    }

    fn matches_placement(&self, placement: &EventSelectorPlacement) -> bool {
        self.placement_kind == placement.kind() && self.placement_ref == placement.reference()
    }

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
    /// Establish a baseline once, or resume the same service and selector.
    /// Only explicit rebaseline can replace the cursor and its pending receipt.
    pub fn events_handler_activate(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<EventHandlerActivation> {
        self.activate_handler(definition, authority, start, false, |tx, _| db(tx.commit()))
            .map(|(activation, ..)| activation)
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
    ) -> Result<(EventHandlerActivation, EventHandlerExecutor)> {
        self.events_handler_attach_executor_checked(registry, key, authority, start, || Ok(()))
    }

    /// As with `events_handler_attach_executor`, but also check host readiness
    /// before committing an active cursor. A refusal rolls back attachment.
    /// The check runs under the Store and registration guards: it must not wait,
    /// invoke user code, or reenter either owner. It does not gate factual lag.
    pub fn events_handler_attach_executor_checked<H: Send + Sync + 'static>(
        &self,
        registry: &EventHandlerRegistryReader,
        key: &EventHandlerKey<H>,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
        check_ready: impl FnOnce() -> Result<()>,
    ) -> Result<(EventHandlerActivation, EventHandlerExecutor)> {
        let definition = key.descriptor();
        let registration = registry.registration_fence(key);
        let (active, scope, selector) =
            self.activate_handler(&definition, authority, start, true, |tx, state| {
                registration.try_while_registered(&definition, || {
                    if state == EventHandlerState::Active {
                        check_ready()?;
                    }
                    db(tx.commit())
                })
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
        Ok((
            active,
            EventHandlerExecutor {
                target,
                registration,
                selector,
            },
        ))
    }

    fn activate_handler(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
        fresh: bool,
        commit: impl FnOnce(rusqlite::Transaction<'_>, EventHandlerState) -> Result<()>,
    ) -> Result<(EventHandlerActivation, StoreScope, HandlerSelector)> {
        let selector = validate_definition(definition)?;
        let HandlerSelector { pattern, placement } = &selector;
        validate_authority(authority)?;

        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let _placement_snapshot = event_placement::admit(&tx, &authority.principal, placement)?;
        let projection = crate::event_projection::snapshot(&tx)?;
        if !projection.usable {
            return Err(Error::Storage(
                "Event projection is unavailable; owner normalization required",
            ));
        }
        let selector_sha256 = event_scan::selector_hash(pattern.as_str());
        let placement_token = placement.token(&projection.scope);
        if let Some(current) = handler_row(&tx, &definition.extension, &definition.id)? {
            require_authority(&current, authority)?;
            if current.schema_version != definition.schema_version
                || current.pattern != definition.pattern
                || current.selector_sha256 != selector_sha256
                || !current.matches_placement(placement)
            {
                return Err(Error::Conflict(
                    "incompatible EventHandler requires explicit rebaseline",
                ));
            }
            let same_scope = current.matches_scope(&projection.scope, &placement_token);
            if fresh
                && (!same_scope
                    || current.state != EventHandlerState::Suspended
                    || definition.registration_revision <= current.registration_revision)
            {
                return Err(Error::Conflict("executor attachment needs a suspended compatible Handler and a newer registration"));
            }
            if definition.registration_revision < current.registration_revision {
                return Err(Error::Conflict("stale EventHandler registration"));
            }
            let mut activation = handler_activation(&current, false);
            if current.state == EventHandlerState::Lagged {
                return Ok((activation, projection.scope, selector));
            }
            let lag = if !same_scope {
                Some("store_scope_stale")
            } else if event_retention::expired_now(&tx, StorePos::new(current.scan_position))? {
                Some("retention_overtook_scan")
            } else {
                None
            };
            if let Some(reason) = lag {
                lag_handler(&tx, &current, reason)?;
                activation.state = EventHandlerState::Lagged;
                activation.changed = true;
            } else if current.state != EventHandlerState::Active
                || current.registration_revision != definition.registration_revision
            {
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
                activation.state = EventHandlerState::Active;
                activation.changed = true;
            }
            commit(tx, activation.state)?;
            return Ok((activation, projection.scope, selector));
        }

        let baseline = handler_baseline(&tx, start, projection.indexed_through)?;
        let at = now();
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
        commit(tx, EventHandlerState::Active)?;
        Ok((
            EventHandlerActivation {
                extension: definition.extension.clone(),
                handler: definition.id.clone(),
                activation_generation: 1,
                state: EventHandlerState::Active,
                changed: true,
            },
            projection.scope,
            selector,
        ))
    }

    pub fn events_handler_rebaseline(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<EventHandlerActivation> {
        let HandlerSelector { pattern, placement } = validate_definition(definition)?;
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

    /// Trusted descriptor-based inspection. For an attached executor use its poll method.
    pub fn events_handler_poll(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
    ) -> Result<EventHandlerPoll> {
        self.poll_handler(Delivery::Administrative(definition), authority)
    }

    fn poll_handler(
        &self,
        delivery: Delivery<'_>,
        authority: &EventHandlerAuthority,
    ) -> Result<EventHandlerPoll> {
        let selector = delivery.selector()?;
        let HandlerSelector { pattern, placement } = selector.as_ref();
        validate_authority(authority)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (current, scope) = delivery.current(&tx, authority)?;
        match current.state {
            EventHandlerState::Suspended => {
                delivery.commit(tx, current.state)?;
                return Ok(EventHandlerPoll::Suspended);
            }
            EventHandlerState::Lagged => {
                delivery.commit(tx, current.state)?;
                return Ok(EventHandlerPoll::Lagged);
            }
            EventHandlerState::Active => {}
        }

        let placement_snapshot =
            match handler_placement_check(&tx, &current, &scope, placement, authority)? {
                HandlerPlacementCheck::Current(snapshot) => snapshot,
                HandlerPlacementCheck::Blocked => {
                    delivery.commit(tx, current.state)?;
                    return Ok(EventHandlerPoll::Blocked);
                }
                HandlerPlacementCheck::Stale(reason) => {
                    lag_handler(&tx, &current, reason)?;
                    delivery.commit(tx, EventHandlerState::Lagged)?;
                    return Ok(EventHandlerPoll::Lagged);
                }
            };
        let fence = EventScanFence::capture(&tx)?;
        if event_retention::expired_now(&tx, StorePos::new(current.scan_position))? {
            lag_handler(&tx, &current, "retention_overtook_scan")?;
            delivery.commit(tx, EventHandlerState::Lagged)?;
            return Ok(EventHandlerPoll::Lagged);
        }

        let receipt = receipt_row(&tx, &current.extension, &current.handler)?;
        let result = scan_handler_once(
            &tx,
            &fence,
            current.scan_window(receipt.as_ref())?,
            authority,
            pattern,
            placement,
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
                            candidate.event,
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
                    let receipt_id = handler_receipt_id(&current, &candidate.event.event_id);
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
                            candidate.event,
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
        let state = if matches!(poll, EventHandlerPoll::Lagged) {
            EventHandlerState::Lagged
        } else {
            current.state
        };
        delivery.commit(tx, state)?;
        Ok(poll)
    }

    /// Explicit administrative ACK, independent of an executor's live registration.
    pub fn events_handler_ack(
        &self,
        definition: &EventHandlerDescriptor,
        authority: &EventHandlerAuthority,
        receipt_id: &str,
    ) -> Result<EventHandlerAck> {
        self.ack_if_retained(
            Delivery::Administrative(definition),
            authority,
            receipt_id,
            event_retention::expired_now,
        )
    }

    fn ack_if_retained(
        &self,
        delivery: Delivery<'_>,
        authority: &EventHandlerAuthority,
        receipt_id: &str,
        expired: impl FnOnce(&Connection, StorePos) -> Result<bool>,
    ) -> Result<EventHandlerAck> {
        let selector = delivery.selector()?;
        let HandlerSelector { pattern, placement } = selector.as_ref();
        validate_authority(authority)?;
        validate_receipt_id(receipt_id)?;

        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (current, scope) = delivery.current(&tx, authority)?;
        if current.last_acked_receipt.as_deref() == Some(receipt_id) {
            delivery.commit(tx, current.state)?;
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

        let placement_snapshot =
            match handler_placement_check(&tx, &current, &scope, placement, authority)? {
                HandlerPlacementCheck::Current(snapshot) => snapshot,
                HandlerPlacementCheck::Blocked => {
                    return Err(Error::Conflict(
                        "EventHandler authority unavailable before ACK",
                    ))
                }
                HandlerPlacementCheck::Stale(reason) => {
                    lag_handler(&tx, &current, reason)?;
                    delivery.commit(tx, EventHandlerState::Lagged)?;
                    return Err(Error::Conflict("EventHandler became stale before ACK"));
                }
            };
        let fence = EventScanFence::capture(&tx)?;
        if expired(&tx, StorePos::new(current.scan_position))? {
            lag_handler(&tx, &current, "retention_overtook_scan")?;
            delivery.commit(tx, EventHandlerState::Lagged)?;
            return Err(Error::Conflict("EventHandler retention expired before ACK"));
        }
        match scan_handler_once(
            &tx,
            &fence,
            window,
            authority,
            pattern,
            placement,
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
                delivery.commit(tx, EventHandlerState::Lagged)?;
                return Err(Error::Conflict("EventHandler became stale before ACK"));
            }
            _ => {
                return Err(Error::Conflict(
                    "EventHandler receipt cannot be reauthorized before ACK",
                ))
            }
        }
        delivery.commit(tx, current.state)?;
        Ok(EventHandlerAck {
            receipt: receipt_id.to_owned(),
            advanced: true,
        })
    }
}

fn validate_definition(definition: &EventHandlerDescriptor) -> Result<HandlerSelector> {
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
    let placement = EventSelectorPlacement::for_native(&pattern)?;
    Ok(HandlerSelector { pattern, placement })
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

enum HandlerPlacementCheck {
    Current(EventPlacementSnapshot),
    Blocked,
    Stale(&'static str),
}

fn handler_placement_check(
    connection: &Connection,
    current: &StoredHandler,
    scope: &StoreScope,
    placement: &EventSelectorPlacement,
    authority: &EventHandlerAuthority,
) -> Result<HandlerPlacementCheck> {
    // require_definition already matched the exact pattern parsed by the caller.
    if !current.matches_placement(placement) {
        return Err(Error::Storage(
            "stored EventHandler pattern disagrees with placement",
        ));
    }
    if !current.matches_scope(scope, &placement.token(scope)) {
        return Ok(HandlerPlacementCheck::Stale("store_scope_stale"));
    }
    match event_placement::admit_if_local(connection, &authority.principal, placement) {
        Ok(Some(snapshot)) => Ok(HandlerPlacementCheck::Current(snapshot)),
        Ok(None) => Ok(HandlerPlacementCheck::Stale("placement_stale")),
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
) -> Result<EventScanResult<(), event_authority::EventEnvelope>> {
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
            event_authority::observer_source_visibility(
                connection,
                &authority.principal,
                placement,
                placement_snapshot,
                source,
                &mut authority_cache,
            )
            .map(|visible| visible.map(drop))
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

// A restored backup can reissue the same activation number for the same Event.
// Only new deliveries mint IDs; outstanding receipts replay their persisted ID.
fn handler_receipt_id(current: &StoredHandler, event_id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-event-handler-receipt-v2\0");
    for part in [
        current.store_id.as_bytes(),
        current.extension.as_bytes(),
        current.handler.as_bytes(),
        event_id.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.update(current.restore_generation.to_be_bytes());
    hash.update(current.activation_generation.to_be_bytes());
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
        // A lookup from an independent registry can have an identical
        // descriptor. It cannot create the cursor under this reader.
        let leaf = registry.event_handlers();
        let alias = ExtensionRegistry::new().event_handlers().register(
            "fixture",
            "receipts",
            pattern,
            1,
            (),
        )?;
        assert_eq!(alias.descriptor(), definition);
        let attach = |key| {
            store.events_handler_attach_executor(
                &leaf.reader()?,
                key,
                &authority,
                EventHandlerStart::Now,
            )
        };
        assert!(matches!(
            attach(&alias),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        let retired = || Err(Error::Unavailable("fixture executor retired"));
        let refuse = |key| {
            store.events_handler_attach_executor_checked(
                &leaf.reader()?,
                key,
                &authority,
                EventHandlerStart::Now,
                retired,
            )
        };
        assert!(matches!(
            refuse(&key),
            Err(Error::Unavailable("fixture executor retired"))
        ));
        let (active, executor) = attach(&key)?;
        leaf.register("fixture", "other", pattern, 1, ())?;
        for (agent, n) in [(&earlier, 1), (&pending, 2)] {
            store.events_publish(&owner, agent, "#ready", Some(&serde_json::json!({"n":n})))?;
        }
        assert!(matches!(
            executor.poll_checked(&authority, retired),
            Err(Error::Unavailable("fixture executor retired"))
        ));
        {
            let connection = store.connection()?;
            assert!(receipt_row(&connection, "fixture", "receipts")?.is_none());
        }
        let poll = || executor.poll(&authority);
        let EventHandlerPoll::Delivery(original) = poll()? else {
            panic!("expected the visible Event")
        };
        assert_eq!(original.event.data, Some(serde_json::json!({"n":2})));
        let ack = || executor.ack(&authority, &original.receipt);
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
        let changed = EventHandlerAuthority::new(reader.clone(), "svc:fixture:reader", 2)?;
        assert!(matches!(
            store.events_handler_activate(&definition, &changed, EventHandlerStart::Now),
            Err(Error::Denied(_))
        ));
        view(&pending, true)?;
        assert!(matches!(
            executor.ack_checked(&authority, &original.receipt, retired),
            Err(Error::Unavailable("fixture executor retired"))
        ));
        assert_eq!(poll()?, EventHandlerPoll::Delivery(original.clone()));
        assert!(executor.poll(&changed).is_err());
        assert!(executor.ack(&changed, &original.receipt).is_err());
        // An implementation withdrawn after delivery cannot authorize
        // receipt progress. Its one-use suspension still targets this cursor.
        leaf.remove(&key, None)?;
        let replacement = leaf.register("fixture", "receipts", pattern, 1, ())?;
        assert!(matches!(
            poll(),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        assert!(matches!(
            ack(),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority)?,
            EventHandlerPoll::Delivery(original.clone())
        );
        executor.suspend(&authority)?;
        assert!(matches!(
            refuse(&replacement),
            Err(Error::Unavailable("fixture executor retired"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority)?,
            EventHandlerPoll::Suspended
        );
        let (resumed, executor) = attach(&replacement)?;
        assert_eq!(active.activation_generation, resumed.activation_generation);
        assert_eq!(
            executor.poll(&authority)?,
            EventHandlerPoll::Delivery(original.clone())
        );
        let ack = || executor.ack(&authority, &original.receipt);
        assert!(ack()?.advanced);
        assert!(!ack()?.advanced);
        assert_eq!(executor.poll(&authority)?, EventHandlerPoll::Empty);

        // Even a fresh receipt insert must roll back, not just hide the reply.
        store.events_publish(&owner, &pending, "#ready", None)?;
        leaf.remove(&replacement, None)?;
        assert!(executor.poll(&authority).is_err());
        assert!(executor.ack(&authority, &original.receipt).is_err());
        let connection = store.connection()?;
        assert!(receipt_row(&connection, "fixture", "receipts")?.is_none());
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
        let mut registry = ExtensionRegistry::new();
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

        // A bound read runs the codec outside SQLite and must stop between
        // rows, without consuming the Handler's outstanding receipt.
        {
            let agent = aw_control::AgentRef::new(&agent_ref).unwrap();
            let stop = aw_agent_core::CancellationToken::new();
            let check = || {
                if stop.is_cancelled() {
                    Err(Error::Cancelled)
                } else {
                    Ok(())
                }
            };
            let caller = crate::TypedEventCaller::bound(&actor, &agent_ref, &check).unwrap();
            let read = |after| {
                store.events_read_typed_page(&event_reader, &event, caller, &agent, after, 2)
            };
            let crate::EventReadOutcome::Page(start) =
                read(crate::EventReadAfter::Earliest).unwrap()
            else {
                panic!("expected baseline");
            };
            let cancel = stop.clone();
            let reenter = store.clone();
            let viewer = actor.clone();
            let source = agent_ref.clone();
            ON_DECODE.set(Some(Box::new(move || {
                reenter.agent_get(&viewer, &source).unwrap();
                cancel.cancel();
                ON_DECODE.set(Some(Box::new(|| panic!("decoded after cancellation"))));
            })));
            assert!(matches!(
                read(crate::EventReadAfter::Checkpoint(start.next)),
                Err(Error::Cancelled)
            ));
            assert!(ON_DECODE.take().is_some());
        }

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

        // An incompatible install cannot discard the suspended receipt.
        let incompatible = EventHandlerDescriptor {
            schema_version: definition.schema_version + 1,
            ..definition.clone()
        };
        assert!(matches!(
            store.events_handler_activate(&incompatible, &authority, EventHandlerStart::Now),
            Err(Error::Conflict(_))
        ));

        // An executable reader fences maintenance; a metadata reader can
        // still verify the old publication during staging.
        assert!(matches!(
            registry.update("fixture", 2, |_| Ok(())),
            Err(Error::Conflict(_))
        ));
        assert_eq!(reader.descriptor(&key).unwrap(), definition);
        drop(reader);

        // Replace the executable, not the product state or Store cursor.
        let prior = definition;
        let (revision, (ready, next, indexed)) = registry
            .update("fixture", 2, |edit| {
                edit.remove_event_type(&event)?;
                edit.remove_event_handler(&key)?;
                edit.remove_view(&view)?;
                event_reader.revalidate(&event)?;
                let stage = edit.registration();
                let version = aw_agent_core::ComponentVersion::new("fixture-v3", 1)?;
                Ok((
                    stage.event_type::<Ready>("ready", version.clone())?,
                    stage.event_handler(
                        "indexer",
                        subject.as_str(),
                        version.clone(),
                        Indexer(indexer.0.clone()),
                    )?,
                    stage.wire_view("indexed", version, Indexed)?,
                ))
            })
            .unwrap();
        assert_eq!(revision, 3);
        let reader = registry.event_handlers().reader().unwrap();
        let view_reader = registry.views().reader().unwrap();
        assert!(view_reader.get(&view).is_err());
        assert!(reader.get(&key).is_err());
        assert!(event_reader.revalidate(&event).is_err());
        let (event, view) = (ready, indexed);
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
        // A delayed activation must not make the retired descriptor current
        // again and let it ACK the outstanding receipt or suspend its successor.
        assert!(matches!(
            store.events_handler_activate(&prior, &authority, EventHandlerStart::Now),
            Err(Error::Conflict(_))
        ));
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
            store.ack_if_retained(
                Delivery::Administrative(&definition),
                &authority,
                &third.receipt,
                newest_only
            ),
            Err(Error::Storage(
                "Event projection is unavailable; owner normalization required"
            ))
        ));
        crate::event_projection::normalize(&mut store.connection().unwrap()).unwrap();
        assert!(matches!(
            store.ack_if_retained(
                Delivery::Administrative(&definition),
                &authority,
                &third.receipt,
                newest_only
            ),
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
