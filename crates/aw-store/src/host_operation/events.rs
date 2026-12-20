//! Keyed Event writes share the original publication/subscription transaction.
mod typed;

use super::*;
use crate::EventPublishOutcome;
use aw_control::events::{
    EventPublication, EventSubject, PublicationOutcome, PublishEventRequest,
    SubscribeEventsRequest, SubscriptionUpdate,
};
use aw_control::DecimalU64;
use rusqlite::TransactionBehavior;
pub use typed::PreparedEventPublication;

#[derive(Clone, Serialize, Deserialize)]
struct TurnInput {
    turn: u64,
    data_digest: String,
}

/// A live automatic recipient selection. The original Store write installs the grant.
pub struct EventWakeSelection {
    pub admission: crate::AgentJobWakeAdmission,
    pub writer_epoch: u64,
}

/// Constructor wake for a durable source Job. Existing references must belong to this Store.
pub enum EventWake {
    Existing(String),
    Selected(Box<EventWakeSelection>),
}

#[derive(PartialEq, Eq)]
struct SubscriptionSelection {
    scope: StoreScope,
    writer_epoch: u64,
    access: [u8; 32],
}

impl SubscriptionSelection {
    fn capture(
        c: &Connection,
        caller: &PrincipalId,
        recipient: agent_owner::AgentKey<'_>,
    ) -> Result<Self> {
        let (access, _) = crate::event_subscription::authorize_management(c, caller, recipient)?;
        let writer =
            crate::workspace_writer::require_workspace_writer_for_session(c, recipient.session)?;
        Ok(Self {
            scope: StoreScope::load(c)?,
            writer_epoch: writer.writer_epoch,
            access: access.access_generation,
        })
    }
}

#[derive(Clone, Copy)]
enum SubscriptionAuthority<'a> {
    Routed(&'a SubscriptionSelection, Option<&'a EventWakeSelection>),
    Host,
    DirectoryWatch(&'a [u8; 32]),
}

enum Change<'a> {
    Typed(&'a dyn typed::PublicationCall),
    Subscribe(&'a SubscribeEventsRequest, SubscriptionAuthority<'a>),
    Publish(
        &'a EventSubject,
        Option<(TurnInput, Option<&'a serde_json::Value>)>,
    ),
}

fn publication_fingerprint(subject: &EventSubject, input: Option<&TurnInput>) -> String {
    match input {
        None => hash_parts(b"aw-events-publish-v1", &[subject.as_str().as_bytes()]),
        Some(input) => hash_parts(
            b"aw-turn-events-publish-v1",
            &[
                subject.as_str().as_bytes(),
                &input.turn.to_be_bytes(),
                input.data_digest.as_bytes(),
            ],
        ),
    }
}

impl<'a> Change<'a> {
    fn identity(&self) -> (HostOperationKind, &'a str, String) {
        match self {
            Self::Typed(call) => (*call).identity(),
            Self::Subscribe(req, _) => (
                HostOperationKind::EventsSubscribe,
                req.recipient_ref.as_str(),
                hash_parts(
                    if req.once {
                        b"aw-events-subscribe-once-v1"
                    } else {
                        b"aw-events-subscribe-v1"
                    },
                    &[
                        req.recipient_ref.as_str().as_bytes(),
                        req.subject.as_str().as_bytes(),
                        &[u8::from(req.enabled)],
                    ],
                ),
            ),
            Self::Publish(subject, input) => (
                HostOperationKind::EventsPublish,
                subject.source_ref(),
                publication_fingerprint(subject, input.as_ref().map(|(i, _)| i)),
            ),
        }
    }

    fn apply(
        self,
        tx: &Connection,
        caller: &PrincipalId,
        target: agent_owner::AgentKey<'_>,
    ) -> Result<Fact> {
        match self {
            Self::Typed(call) => call.apply(tx),
            Self::Subscribe(req, authority) => {
                let recipient = req.recipient_ref.as_str();
                let subscribe = || {
                    SessionStore::subscribe_events_in(
                        tx,
                        caller,
                        req.subject.as_str(),
                        recipient,
                        req.enabled,
                        req.once,
                    )
                };
                let update = match authority {
                    SubscriptionAuthority::Host => subscribe(),
                    SubscriptionAuthority::DirectoryWatch(_) => {
                        SessionStore::subscribe_events_with_authority_in(
                            tx,
                            caller,
                            req.subject.as_str(),
                            recipient,
                            req.enabled,
                            req.once,
                            crate::event_subscription::DIRECTORY_WATCH_AUTHORITY,
                        )
                    }
                    SubscriptionAuthority::Routed(selection, wake) => {
                        if SubscriptionSelection::capture(tx, caller, target)? != *selection {
                            return Err(Error::Conflict(
                                "Event recipient changed during wake selection",
                            ));
                        }
                        match wake {
                            Some(EventWakeSelection {
                                admission,
                                writer_epoch,
                            }) => {
                                crate::workspace_writer::require_epoch(
                                    selection.writer_epoch,
                                    *writer_epoch,
                                )?;
                                crate::event_subscription::require_subscription_wake(
                                    admission, caller, recipient,
                                )?;
                                let update = SessionStore::subscribe_events_with_authority_in(
                                    tx,
                                    caller,
                                    req.subject.as_str(),
                                    recipient,
                                    req.enabled,
                                    req.once,
                                    &admission.authority_ref,
                                )?;
                                if update.changed {
                                    SessionStore::store_wake_admission_in(tx, admission)?;
                                }
                                Ok(update)
                            }
                            None => subscribe(),
                        }
                    }
                }?;
                Ok(Fact::Subscribe(SubscriptionUpdate {
                    subscription: req.clone(),
                    changed: update.changed,
                    generation: update.generation.map(DecimalU64::new),
                }))
            }
            Self::Publish(subject, input) => {
                let (published, turn) = match input {
                    Some((input, data)) => (
                        SessionStore::publish_turn_event_in(
                            tx,
                            target,
                            Some(caller),
                            input.turn,
                            subject.event_name(),
                            data,
                            None,
                        )?,
                        Some(input),
                    ),
                    None => (
                        SessionStore::publish_host_event_in(
                            tx,
                            caller,
                            subject.source_ref().into(),
                            subject.event_name(),
                            None,
                            None,
                        )?,
                        None,
                    ),
                };
                Ok(Fact::Publish(Box::new(Publication {
                    subject: subject.clone(),
                    typed: None,
                    turn,
                    outcome: published.0,
                    manifest: published.1,
                })))
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Publication {
    subject: EventSubject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    typed: Option<typed::TypedInput>,
    turn: Option<TurnInput>,
    outcome: EventPublishOutcome,
    manifest: String,
}
impl Publication {
    fn fingerprint(&self) -> Result<String> {
        match (&self.typed, &self.outcome) {
            (Some(input), EventPublishOutcome::Published(event))
                if self.turn.is_none() && event.id.is_some() =>
            {
                let schema = event
                    .schema
                    .as_ref()
                    .ok_or(Error::Storage("typed Event receipt missing schema"))?;
                Ok(input.fingerprint(&self.subject, schema))
            }
            (Some(_), _) => Err(Error::Storage("invalid typed Event receipt")),
            (None, _) => Ok(publication_fingerprint(&self.subject, self.turn.as_ref())),
        }
    }

    fn marker(&self) -> EventPublication {
        let (rev, outcome) = match &self.outcome {
            EventPublishOutcome::Published(event) => {
                (event.event_rev, PublicationOutcome::Published)
            }
            EventPublishOutcome::CausalExhausted { event_rev, .. } => {
                (*event_rev, PublicationOutcome::CausalExhausted)
            }
        };
        EventPublication {
            subject: self.subject.clone(),
            event_rev: DecimalU64::new(rev),
            outcome,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    tag = "kind",
    content = "value",
    deny_unknown_fields
)]
enum Fact {
    Subscribe(SubscriptionUpdate),
    Publish(Box<Publication>),
}

impl Fact {
    fn validate(
        &self,
        connection: &Connection,
        actor: &PrincipalId,
        locator: &Locator,
    ) -> Result<()> {
        let target = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
        let canonical = agent_owner::canonical_ref(connection, target)?;
        let valid = match self {
            Self::Subscribe(update) => {
                crate::event_subscription::authorize_management(connection, actor, target)?;
                let (kind, reference, fingerprint) =
                    Change::Subscribe(&update.subscription, SubscriptionAuthority::Host).identity();
                update.validate_for(&update.subscription).is_ok()
                    && kind == locator.kind
                    && reference == canonical
                    && fingerprint == locator.fingerprint
            }
            Self::Publish(p) => {
                let permission = if p.turn.is_some() {
                    AgentPermission::View
                } else {
                    AgentPermission::Control
                };
                agent_owner::authorize_permission(connection, actor, target, permission)?;
                if !matches!(
                    crate::history_owner::authorize_event_manifest_reader(
                        connection,
                        actor,
                        &p.manifest
                    )?,
                    crate::history_owner::DisclosureAuthorization::Allow { .. }
                ) {
                    return Err(Error::Denied(
                        "Event publication receipt disclosure is unavailable",
                    ));
                }
                let original_matches = match &p.outcome {
                    EventPublishOutcome::Published(event) => {
                        event.subject == p.subject.as_str()
                            && event.turn == p.turn.as_ref().map(|i| i.turn)
                    }
                    EventPublishOutcome::CausalExhausted { .. } => true,
                };
                original_matches
                    && p.marker()
                        .validate_for(&PublishEventRequest {
                            subject: p.subject.clone(),
                        })
                        .is_ok()
                    && HostOperationKind::EventsPublish == locator.kind
                    && p.subject.source_ref() == canonical
                    && p.fingerprint()? == locator.fingerprint
            }
        };
        if !valid {
            return Err(Error::Storage(
                "Event receipt differs from its original operation",
            ));
        }
        Ok(())
    }
}

const APPLIED: &str = "events.host.applied";

impl SessionStore {
    /// Resolve automatic delivery outside the Store lock and only after
    /// checking for a previously committed subscription. The commit repeats
    /// the receipt check in case a same-key caller won during selection.
    pub fn host_events_subscribe_routed(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        key: &str,
        request: &SubscribeEventsRequest,
        select: impl FnOnce() -> Result<Option<EventWakeSelection>>,
    ) -> Result<SubscriptionUpdate> {
        use std::ops::ControlFlow;
        let admission = self.read_agent_snapshot(|tx| {
            if let Some((session, locator)) = origin_locator_in(tx, caller, origin.reference, key)?
            {
                locator.authorize_conflict_in(tx, caller, &session)?;
                if locator.kind == HostOperationKind::EventsSubscribe {
                    if let Fact::Subscribe(update) =
                        read_in(tx, caller, &session, &locator, Some(false))?
                    {
                        if update.subscription == *request {
                            return Ok(ControlFlow::Break(update));
                        }
                    }
                }
                return Err(Error::Conflict(
                    "host operation key was reused with changed semantics",
                ));
            }
            origin.authorize_in(tx, caller)?;
            let (session, branch) = agent_owner::key_for_ref(tx, request.recipient_ref.as_str())?;
            let recipient = agent_owner::AgentKey::new(&session, &branch);
            SubscriptionSelection::capture(tx, caller, recipient).map(ControlFlow::Continue)
        })?;
        let selection = match admission {
            ControlFlow::Continue(selection) => selection,
            ControlFlow::Break(replay) => return Ok(replay),
        };
        let wake = select()?;
        if !request.enabled && wake.is_some() {
            return Err(Error::Denied(
                "disabled Event subscription cannot issue a wake",
            ));
        }
        self.update_subscription(
            caller,
            origin,
            key,
            request,
            SubscriptionAuthority::Routed(&selection, wake.as_ref()),
        )
    }

    pub fn host_events_subscribe<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        key: &str,
        request: &SubscribeEventsRequest,
    ) -> Result<SubscriptionUpdate> {
        self.update_subscription(
            caller,
            origin.into(),
            key,
            request,
            SubscriptionAuthority::Host,
        )
    }

    /// Native watch owner holds the original file grant until receipt and rule commit.
    pub fn subscribe_directory_watch<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        key: &str,
        request: &SubscribeEventsRequest,
        binding: &[u8; 32],
    ) -> Result<SubscriptionUpdate> {
        self.update_subscription(
            caller,
            origin.into(),
            key,
            request,
            SubscriptionAuthority::DirectoryWatch(binding),
        )
    }

    fn update_subscription(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        key: &str,
        request: &SubscribeEventsRequest,
        authority: SubscriptionAuthority<'_>,
    ) -> Result<SubscriptionUpdate> {
        match self.apply_event_change(caller, origin, key, Change::Subscribe(request, authority))? {
            (Fact::Subscribe(update), _) => Ok(update),
            _ => Err(Error::Storage("invalid Event subscription receipt")),
        }
    }

    pub fn host_events_publish<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        key: &str,
        request: &PublishEventRequest,
    ) -> Result<EventPublication> {
        self.host_events_publish_with_status(caller, origin.into(), key, request)
            .map(|(marker, _)| marker)
    }

    /// Only a newly emitted Event needs a live delivery notification.
    pub fn host_events_publish_with_status(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        key: &str,
        request: &PublishEventRequest,
    ) -> Result<(EventPublication, bool)> {
        request
            .validate()
            .map_err(|_| Error::Protocol("invalid custom Event marker"))?;
        match self.apply_event_change(
            caller,
            origin,
            key,
            Change::Publish(&request.subject, None),
        )? {
            (Fact::Publish(publication), fresh) => Ok((publication.marker(), fresh)),
            _ => Err(Error::Storage("invalid Event publication receipt")),
        }
    }

    /// Preserves the source Turn's original identity, causal limits, and disclosure.
    pub fn model_events_publish(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &str,
        turn: u64,
        event: &str,
        data: Option<&serde_json::Value>,
    ) -> Result<EventPublishOutcome> {
        self.model_events_publish_with_status(caller, origin_ref, key, turn, event, data)
            .map(|(outcome, _)| outcome)
    }

    pub fn model_events_publish_with_status(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &str,
        turn: u64,
        event: &str,
        data: Option<&serde_json::Value>,
    ) -> Result<(EventPublishOutcome, bool)> {
        let subject = EventSubject::from_resource_ref(origin_ref, event)
            .map_err(|_| Error::Protocol("invalid custom Event subject"))?;
        PublishEventRequest {
            subject: subject.clone(),
        }
        .validate()
        .map_err(|_| Error::Protocol("invalid custom Event name"))?;
        if let Some(data) = data {
            crate::event_authority::validate_data(data)?;
        }
        let encoded =
            serde_json::to_vec(&data).map_err(|_| Error::Protocol("invalid custom Event data"))?;
        let input = TurnInput {
            turn,
            data_digest: hash_parts(b"aw-event-data-v1", &[&encoded]),
        };
        match self.apply_event_change(
            caller,
            origin_ref.into(),
            key,
            Change::Publish(&subject, Some((input, data))),
        )? {
            (Fact::Publish(publication), fresh) => Ok((publication.outcome, fresh)),
            _ => Err(Error::Storage("invalid Event publication receipt")),
        }
    }

    fn apply_event_change(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        key: &str,
        change: Change<'_>,
    ) -> Result<(Fact, bool)> {
        let origin_ref = origin.reference;
        canonical_target(origin_ref, false)?;
        let (kind, target, fingerprint) = change.identity();
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (origin_session, origin_branch, caller_user) =
            authorized_origin_in(&tx, caller, origin_ref)?;
        let settled_watch_enable =
            if let Change::Subscribe(req, SubscriptionAuthority::DirectoryWatch(binding)) = &change
            {
                if req.recipient_ref.as_str() != origin_ref {
                    return Err(Error::Denied(
                        "directory watch delivery requires its issuing Agent",
                    ));
                }
                let job = req
                    .subject
                    .file_change_source()
                    .ok_or(Error::Denied("exact watch subject required"))?;
                let waiting =
                    sources::authorize_stream_in(&tx, caller, origin_ref, job.as_str(), binding)?;
                Some(req.enabled && !waiting)
            } else {
                None
            };
        let request_id = operation_request_id(&caller_user, &origin_session, &origin_branch, key)?;
        let (target_session, target_branch) = agent_owner::key_for_ref(&tx, target)?;
        let locator = Locator {
            version: 1,
            caller_user,
            origin_branch,
            request_id,
            fingerprint,
            kind,
            target_session,
            target_branch,
            creation: None,
        };
        let typed = match &change {
            Change::Typed(call) => Some(*call),
            _ => None,
        };
        if let Some(existing) =
            nonfinite_locator_in(&tx, caller, &origin_session, &locator.request_id)?
        {
            if existing != locator {
                return Err(Error::Conflict(
                    "host operation key was reused with changed semantics",
                ));
            }
            let fact = read_in(
                &tx,
                caller,
                &origin_session,
                &locator,
                Some(settled_watch_enable.is_some()),
            )?;
            if let Some(call) = typed {
                call.authorize(&tx, true)?;
                call.commit(tx)?;
            } else {
                db(tx.commit())?;
            }
            return Ok((fact, false));
        }

        if let Some(epoch) = origin.writer_epoch {
            crate::workspace_writer::verify_writer_epoch_for_session(&tx, &origin_session, epoch)?;
        }
        if settled_watch_enable == Some(true) {
            return Err(Error::Conflict("directory watch has settled"));
        }
        if let Some(call) = typed {
            call.authorize(&tx, false)?;
        }
        let fact = change.apply(
            &tx,
            caller,
            agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch),
        )?;
        let mut record = serde_json::json!({"request_id": locator.request_id, "fact": fact});
        if settled_watch_enable.is_some() {
            record["delivery_owner"] = crate::event_subscription::DIRECTORY_WATCH_AUTHORITY.into();
        }
        audit_with_security_metadata(
            &tx,
            &origin_session,
            caller,
            APPLIED,
            record,
            Some(serde_json::json!({"request_id": locator.request_id})),
        )?;
        record_locator_in(&tx, &origin_session, caller, &locator)?;
        if let Some(call) = typed {
            // Require disclosure of the result under the original source closure.
            fact.validate(&tx, caller, &locator)?;
            call.commit(tx)?;
        } else {
            db(tx.commit())?;
        }
        let published = matches!(&fact, Fact::Publish(p) if matches!(p.outcome, EventPublishOutcome::Published(_)));
        if published {
            self.signal_event_wake();
        }
        Ok((fact, published))
    }
}

fn read_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
    directory_watch: Option<bool>,
) -> Result<Fact> {
    let mut query = db(connection.prepare("SELECT json_extract(data_json,'$.fact'),json_extract(data_json,'$.delivery_owner') FROM audit WHERE session_id=?1 AND action=?2 AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2"))?;
    let mut rows = db(query.query(params![origin_session, APPLIED, locator.request_id]))?;
    let row = db(rows.next())?.ok_or(Error::Storage("original Event receipt is missing"))?;
    let fact: Fact = crate::decode(&db(row.get::<_, String>(0))?)?;
    let owner: Option<String> = db(row.get(1))?;
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("original Event receipt is duplicated"));
    }
    fact.validate(connection, caller, locator)?;
    if directory_watch.is_some_and(|expected| {
        owner.as_deref() != expected.then_some(crate::event_subscription::DIRECTORY_WATCH_AUTHORITY)
    }) {
        return Err(Error::Conflict(
            "operation key belongs to a different delivery owner",
        ));
    }
    Ok(fact)
}

pub(super) fn receipt_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<HostOperationReceipt> {
    Ok(
        match read_in(connection, caller, origin_session, locator, None)? {
            Fact::Subscribe(update) => HostOperationReceipt::EventsSubscribe(update),
            Fact::Publish(publication) => HostOperationReceipt::EventsPublish(publication.marker()),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_control::{
        events::{EventPattern, EventSubject},
        AgentRef,
    };

    #[test]
    fn one_shot_admission_survives_restart_and_rearming() {
        let dir = std::env::temp_dir().join(format!(
            "aw-event-once-{}-{}",
            std::process::id(),
            crate::now()
        ));
        aw_platform::ensure_private_dir(&dir).unwrap();
        let store = SessionStore::open(&dir).unwrap();
        let actor = PrincipalId::new("local:one-shot").unwrap();
        let create = |title| {
            let (s, b) = store
                .create(
                    &actor,
                    title,
                    crate::SessionBinding {
                        working_directory: dir.clone(),
                        tool_root: dir.clone(),
                        system_prompt: String::new(),
                        profile_hint: "test".into(),
                        model_hint: "test".into(),
                        destination_fingerprint: "0".repeat(64),
                    },
                )
                .unwrap();
            agent_owner::canonical_ref(
                &store.connection().unwrap(),
                agent_owner::AgentKey::new(&s.id, &b.id),
            )
            .unwrap()
        };
        let recipient = create("recipient");
        let source = create("source");
        let subject = EventSubject::from_resource_ref(&source, "#ready").unwrap();
        let req = SubscribeEventsRequest {
            recipient_ref: AgentRef::new(&recipient).unwrap(),
            subject: EventPattern::parse_absolute(subject.as_str()).unwrap(),
            enabled: true,
            once: true,
        };
        let register = |store: &SessionStore, key| {
            store
                .host_events_subscribe(&actor, &recipient, key, &req)
                .unwrap()
        };
        let publish = |store: &SessionStore, key| {
            store
                .host_events_publish(
                    &actor,
                    &source,
                    key,
                    &PublishEventRequest {
                        subject: subject.clone(),
                    },
                )
                .unwrap()
        };

        publish(&store, "before");
        let original = register(&store, "arm");
        assert!(original.changed);
        assert!(!register(&store, "redundant-arm").changed);
        assert_eq!(
            store
                .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
                .unwrap()
                .accepted,
            0
        );
        assert!(
            store
                .events_subscriptions_list(&actor, &recipient, None, 32)
                .unwrap()[0]
                .once
        );
        let mut repeat = req.clone();
        repeat.once = false;
        assert!(matches!(
            store.host_events_subscribe(&actor, &recipient, "arm", &repeat),
            Err(Error::Conflict(_))
        ));
        publish(&store, "first");
        publish(&store, "second");
        // Failure between inserting the immutable input and finalizing the rule
        // must roll back both facts. Retrying still gets the original first event.
        store.connection().unwrap().execute_batch("CREATE TEMP TRIGGER fail_once BEFORE UPDATE OF delivery_id
            ON event_one_shot_subscriptions BEGIN SELECT RAISE(ABORT, 'simulated admission crash'); END;").unwrap();
        assert!(store
            .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
            .is_err());
        store
            .connection()
            .unwrap()
            .execute_batch("DROP TRIGGER fail_once")
            .unwrap();
        let first = store
            .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
            .unwrap();
        assert_eq!(first.accepted, 1);
        assert!(!first.more);
        assert!(store
            .events_subscriptions_list(&actor, &recipient, None, 32)
            .unwrap()
            .is_empty());
        drop(store);

        // No actor queue signal or cursor was saved by the caller.
        let store = SessionStore::open(&dir).unwrap();
        assert_eq!(register(&store, "arm"), original);
        assert_eq!(
            store
                .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
                .unwrap()
                .accepted,
            0
        );
        let rearmed = register(&store, "rearm");
        assert_eq!(rearmed.generation.unwrap().get(), 2);
        let first_rule = store
            .event_wake_rules(&actor, &recipient, None, 1)
            .unwrap()
            .remove(0);
        assert_eq!(first_rule.state, crate::EventSubscriptionState::Fulfilled);
        assert_eq!(first_rule.generation, 1);
        let second_rule = store
            .event_wake_rules(
                &actor,
                &recipient,
                Some((&first_rule.subject, first_rule.generation)),
                1,
            )
            .unwrap()
            .remove(0);
        assert_eq!(second_rule.generation, 2);
        assert_eq!(second_rule.state, crate::EventSubscriptionState::Active);
        let epoch = {
            let conn = store.connection().unwrap();
            let (session, _) = agent_owner::key_for_ref(&conn, &recipient).unwrap();
            crate::workspace_writer::workspace_writer_for_session(&conn, &session)
                .unwrap()
                .writer_epoch
        };
        let recover = |rule: &crate::EventSubscriptionView, epoch| {
            let mut ready = Vec::new();
            store.reconcile_event_wake(
                &actor,
                rule,
                32,
                epoch,
                || Ok(()),
                |input| {
                    ready.push(input.delivery_id.clone());
                    Ok(())
                },
            )?;
            Ok::<_, Error>(ready)
        };
        assert!(matches!(
            recover(&first_rule, epoch + 1),
            Err(Error::Conflict(_))
        ));
        assert_eq!(recover(&first_rule, epoch).unwrap(), first.ready_inputs);
        let mut wrong_grant = first_rule;
        wrong_grant.authority_ref = "unrelated".into();
        assert!(recover(&wrong_grant, epoch).unwrap().is_empty());
        assert_eq!(
            store
                .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
                .unwrap()
                .accepted,
            0
        );
        publish(&store, "third");
        assert_eq!(
            store
                .deliver_current_event_for_test(&recipient, subject.as_str(), 32)
                .unwrap()
                .accepted,
            1
        );
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keyed_event_replay_preserves_original_selection_and_publication() {
        let store = SessionStore::in_memory().unwrap();
        let caller = PrincipalId::new("local:events").unwrap();
        let (session, branch) = store
            .create(
                &caller,
                "events",
                crate::SessionBinding {
                    working_directory: "/tmp".into(),
                    tool_root: "/tmp".into(),
                    system_prompt: String::new(),
                    profile_hint: "test".into(),
                    model_hint: "test".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let origin = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            agent_owner::AgentKey::new(&session.id, &branch.id),
        )
        .unwrap();
        let subject = EventSubject::from_resource_ref(&origin, "#ready").unwrap();
        let mut subscribe = SubscribeEventsRequest {
            recipient_ref: AgentRef::new(&origin).unwrap(),
            subject: EventPattern::parse_absolute(subject.as_str()).unwrap(),
            enabled: true,
            once: false,
        };
        let lookup = |key| {
            store
                .host_operation_get(&caller, &origin, key)
                .unwrap()
                .unwrap()
        };
        let original = store
            .host_events_subscribe(&caller, &origin, "enable", &subscribe)
            .unwrap();
        assert!(original.changed);
        subscribe.enabled = false;
        assert!(
            store
                .host_events_subscribe(&caller, &origin, "disable", &subscribe)
                .unwrap()
                .changed
        );
        assert!(matches!(
            store.host_events_subscribe(&caller, &origin, "enable", &subscribe),
            Err(Error::Conflict(_))
        ));
        subscribe.enabled = true;
        assert_eq!(
            store
                .host_events_subscribe(&caller, &origin, "enable", &subscribe)
                .unwrap(),
            original
        );
        assert_eq!(
            lookup("enable"),
            HostOperationReceipt::EventsSubscribe(original)
        );
        assert!(store
            .events_subscriptions_list(&caller, &origin, None, 8)
            .unwrap()
            .is_empty());
        let publish = PublishEventRequest { subject };
        assert!(matches!(
            store.host_events_publish(&caller, &origin, "enable", &publish),
            Err(Error::Conflict(_))
        ));
        let first = store
            .host_events_publish(&caller, &origin, "first", &publish)
            .unwrap();
        let second = store
            .host_events_publish(&caller, &origin, "second", &publish)
            .unwrap();
        assert_eq!(second.event_rev.get(), first.event_rev.get() + 1);
        assert_eq!(
            store
                .host_events_publish(&caller, &origin, "first", &publish)
                .unwrap(),
            first
        );
        assert_eq!(lookup("first"), HostOperationReceipt::EventsPublish(first));
        let third = store
            .host_events_publish(&caller, &origin, "third", &publish)
            .unwrap();
        assert_eq!(third.event_rev.get(), second.event_rev.get() + 1);

        // An expired publication returns even while the Store is busy. Join
        // its worker before checking that the original operation stayed empty.
        let types = aw_agent_core::EventTypeRegistry::new();
        let event = types
            .register::<serde_json::Value>(
                "fixture",
                "count",
                aw_agent_core::ComponentVersion::new("native.1", 1).unwrap(),
            )
            .unwrap();
        let key = aw_control::OperationKey::new("expired").unwrap();
        let prepared = store
            .prepare_event_publication(
                &caller,
                origin.as_str(),
                key.clone(),
                &types,
                &event,
                serde_json::json!({"n": 1}),
            )
            .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let result = {
            let _busy = store.connection().unwrap();
            runtime.block_on(async {
                use tokio::time::{timeout, Duration, Instant};
                let cancel = aw_agent_core::CancellationToken::new();
                let deadline = Instant::now() + Duration::from_millis(100);
                timeout(Duration::from_secs(2), prepared.publish(deadline, &cancel)).await
            })
        };
        drop(runtime);
        assert!(matches!(result, Ok(Err(Error::Timeout))));
        assert_eq!(
            store
                .host_published_event_id(&caller, &subscribe.recipient_ref, &key)
                .unwrap(),
            None
        );
    }
}
