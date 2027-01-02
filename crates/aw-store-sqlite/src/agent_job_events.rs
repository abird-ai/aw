//! Agent/Turn lifecycle → Event source and exact Job wake admissions.

use crate::{
    agent_owner, db,
    event_source::{emit_from, SystemEvent, SystemOrigin},
    now, session_record_in, Error, PrincipalId, Result, SessionParticipationAction, SessionStore,
};
use aw_tools::job_event::JobEventKind;
use rusqlite::{params, OptionalExtension, TransactionBehavior};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentJobWakeAdmission {
    pub recipient_ref: String,
    pub actor: String,
    pub authority_ref: String,
    pub session_id: String,
    pub membership_epoch: u64,
    pub audience_epoch: u64,
    pub owner: bool,
    /// Current opaque Agent-access dependency generation. It is verified at
    /// mint->persist time but need not be duplicated in the durable row because
    /// authority_ref cryptographically commits to it.
    pub access_generation: [u8; 32],
    pub tool_name: String,
    pub source_kind: String,
    pub source_id: String,
    pub source_epoch: u64,
    pub execution_site: String,
    pub visible: bool,
    pub registry_revision: Option<u64>,
    pub authority_revision: u64,
    pub effect: String,
}

impl AgentJobWakeAdmission {
    fn validate(&self) -> Result<()> {
        let bounded = |value: &str, max: usize| {
            !value.is_empty()
                && value.len() <= max
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if !bounded(&self.recipient_ref, 2048)
            || !bounded(&self.actor, 256)
            || !bounded(&self.authority_ref, 256)
            || !bounded(&self.session_id, 256)
            || !bounded(&self.tool_name, 256)
            || !matches!(self.source_kind.as_str(), "host" | "mcp" | "extension")
            || !bounded(&self.source_id, 256)
            || !bounded(&self.execution_site, 256)
            || self.membership_epoch == 0
            || self.audience_epoch == 0
            || self.access_generation == [0; 32]
            || self.source_epoch == 0
            || self.authority_revision == 0
            || self.visible != self.registry_revision.is_some()
            || !matches!(
                self.effect.as_str(),
                "read" | "write" | "process" | "control" | "unknown"
            )
        {
            return Err(Error::Denied("invalid Agent Job wake admission receipt"));
        }
        Ok(())
    }
}

pub(crate) fn retire_recipient_in(c: &rusqlite::Connection, recipient_ref: &str) -> Result<usize> {
    db(c.execute(
        "DELETE FROM agent_job_wake_admissions WHERE recipient_ref=?1",
        [recipient_ref],
    ))
}

pub(crate) fn commit_turn_settled_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
    actor: &PrincipalId,
) -> Result<()> {
    let owner = session_record_in(c, session)?.owner;
    let agent = agent_owner::AgentKey::new(session, branch);
    agent_owner::authorize_access(c, &owner, agent, SessionParticipationAction::View)?;
    let root = agent_owner::canonical_ref(c, agent)?;
    let result = SystemEvent::new(JobEventKind::Result.as_str());
    emit_from(c, &root, SystemOrigin::Source(actor, Some(turn)), &[result])?;
    emit_from(
        c,
        &format!("{root}/t:{turn}"),
        SystemOrigin::Source(actor, Some(turn)),
        &[result, SystemEvent::new(JobEventKind::Settled.as_str())],
    )?;
    Ok(())
}

pub(crate) fn commit_agent_settled_in(
    c: &rusqlite::Connection,
    child: agent_owner::AgentKey<'_>,
    child_ref: &str,
    actor: &PrincipalId,
    scope: crate::event_causal::DescendantEventScope,
    changed: bool,
) -> Result<()> {
    agent_owner::authorize_access(c, actor, child, SessionParticipationAction::View)?;
    let settled = SystemEvent::new(JobEventKind::Settled.as_str());
    let lifecycle = changed.then(|| agent_owner::Change::Lifecycle.data());
    let events: &[SystemEvent<'_>] = match lifecycle.as_ref() {
        Some(data) => &[
            settled,
            SystemEvent {
                name: "changed",
                data: Some(data),
            },
        ],
        None => &[settled],
    };
    emit_from(
        c,
        child_ref,
        SystemOrigin::Scoped(Some(actor), scope),
        events,
    )?;
    Ok(())
}

pub(crate) fn wake_admission_in(
    connection: &rusqlite::Connection,
    authority_ref: &str,
) -> Result<Option<AgentJobWakeAdmission>> {
    if authority_ref.is_empty()
        || authority_ref.len() > 256
        || !authority_ref.is_ascii()
        || authority_ref.chars().any(char::is_control)
    {
        return Err(Error::Denied("invalid Agent Job wake admission identity"));
    }
    let mut receipt = db(connection
        .query_row(
            "SELECT recipient_ref,actor,authority_ref,session_id,membership_epoch,
                    audience_epoch,is_owner,tool_name,source_kind,source_id,source_epoch,
                    execution_site,is_visible,registry_revision,authority_revision,effect
             FROM agent_job_wake_admissions WHERE authority_ref=?1",
            [authority_ref],
            |row| {
                Ok(AgentJobWakeAdmission {
                    recipient_ref: row.get(0)?,
                    actor: row.get(1)?,
                    authority_ref: row.get(2)?,
                    session_id: row.get(3)?,
                    membership_epoch: row.get(4)?,
                    audience_epoch: row.get(5)?,
                    owner: row.get::<_, i64>(6)? != 0,
                    access_generation: [0; 32],
                    tool_name: row.get(7)?,
                    source_kind: row.get(8)?,
                    source_id: row.get(9)?,
                    source_epoch: row.get(10)?,
                    execution_site: row.get(11)?,
                    visible: row.get::<_, i64>(12)? != 0,
                    registry_revision: row.get(13)?,
                    authority_revision: row.get(14)?,
                    effect: row.get(15)?,
                })
            },
        )
        .optional())?;
    if let Some(receipt) = &mut receipt {
        let actor = PrincipalId::new(receipt.actor.clone())?;
        let (session, branch) = agent_owner::key_for_ref(connection, &receipt.recipient_ref)?;
        let access = agent_owner::authorize_access(
            connection,
            &actor,
            agent_owner::AgentKey::new(&session, &branch),
            SessionParticipationAction::Control,
        )?;
        receipt.access_generation = access.access_generation;
        receipt.validate()?;
    }
    Ok(receipt)
}

impl SessionStore {
    pub fn store_agent_job_wake_admission(&self, receipt: AgentJobWakeAdmission) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        Self::store_wake_admission_in(&tx, &receipt)?;
        db(tx.commit())
    }

    pub(crate) fn store_wake_admission_in(
        tx: &rusqlite::Connection,
        receipt: &AgentJobWakeAdmission,
    ) -> Result<()> {
        receipt.validate()?;
        let actor = PrincipalId::new(receipt.actor.clone())?;
        let access = agent_owner::key_for_ref(tx, &receipt.recipient_ref).and_then(
            |(session, branch)| {
                let recipient = agent_owner::AgentKey::new(&session, &branch);
                if session != receipt.session_id
                    || agent_owner::lifecycle(tx, recipient)?.0 != "open"
                {
                    return Err(Error::Denied("wake admission recipient changed"));
                }
                agent_owner::authorize_access(
                    tx,
                    &actor,
                    recipient,
                    SessionParticipationAction::Control,
                )
            },
        )?;
        if access.grant_revision != receipt.membership_epoch
            || access.acl_revision != receipt.audience_epoch
            || access.owner != receipt.owner
            || access.access_generation != receipt.access_generation
        {
            return Err(Error::Denied(
                "Agent Job wake admission access changed before persistence",
            ));
        }
        db(tx.execute(
            "INSERT INTO agent_job_wake_admissions(
                recipient_ref,actor,authority_ref,session_id,membership_epoch,audience_epoch,
                is_owner,tool_name,source_kind,source_id,source_epoch,execution_site,
                is_visible,registry_revision,authority_revision,effect,updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(recipient_ref,actor) DO UPDATE SET
                authority_ref=excluded.authority_ref,
                session_id=excluded.session_id,
                membership_epoch=excluded.membership_epoch,
                audience_epoch=excluded.audience_epoch,
                is_owner=excluded.is_owner,
                tool_name=excluded.tool_name,
                source_kind=excluded.source_kind,
                source_id=excluded.source_id,
                source_epoch=excluded.source_epoch,
                execution_site=excluded.execution_site,
                is_visible=excluded.is_visible,
                registry_revision=excluded.registry_revision,
                authority_revision=excluded.authority_revision,
                effect=excluded.effect,
                updated_at=excluded.updated_at",
            params![
                receipt.recipient_ref,
                receipt.actor,
                receipt.authority_ref,
                receipt.session_id,
                receipt.membership_epoch,
                receipt.audience_epoch,
                i64::from(receipt.owner),
                receipt.tool_name,
                receipt.source_kind,
                receipt.source_id,
                receipt.source_epoch,
                receipt.execution_site,
                i64::from(receipt.visible),
                receipt.registry_revision,
                receipt.authority_revision,
                receipt.effect,
                now(),
            ],
        ))?;
        Ok(())
    }

    pub fn agent_job_wake_admission(
        &self,
        authority_ref: &str,
    ) -> Result<Option<AgentJobWakeAdmission>> {
        let connection = self.connection()?;
        wake_admission_in(&connection, authority_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        Agent, AgentOptions, EventTypeRegistry, ModelCall, ModelFuture, ModelOutput, Outcome,
        Provider, TurnJournal, TurnRecord as Turn, TurnStart,
    };
    use aw_store_api::SessionBinding;
    use std::{path::PathBuf, sync::Arc};

    struct UnusedProvider;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct TypedFixtureEvent {
        value: u64,
    }

    impl Provider for UnusedProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async { Err(aw_agent_core::Error::Protocol("unused provider")) })
        }
    }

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

    #[tokio::test]
    async fn attached_turn_commits_root_and_exact_turn_events() {
        let store = SessionStore::in_memory().unwrap();
        let agent = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap();
        let actor = agent.actor().clone();
        let identity = agent.default_identity().unwrap();
        let (session, branch) = store.create(&actor, "events", binding()).unwrap();
        let (_, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "event source".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();

        let root = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            agent_owner::AgentKey::new(&session.id, &branch.id),
        )
        .unwrap();
        let turn_ref = format!("{root}/t:1");

        let root_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&root, "result")
                .unwrap()
                .into_string();
        let root_subject_prefix = root_subject
            .strip_suffix(".e:result")
            .expect("concrete Event subject has final event token");
        let read_pattern = format!("{root_subject_prefix}.>");
        let project_subject_prefix = root_subject_prefix
            .rsplit_once(".a:")
            .expect("Agent Event subject has final Agent token")
            .0;
        let project_pattern = format!("{project_subject_prefix}.a:*.>");
        let subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(subscription.enabled);
        assert!(subscription.changed);
        assert_eq!(subscription.generation, Some(1));
        assert_eq!(
            subscription.state,
            Some(crate::EventSubscriptionState::Active)
        );
        let subscription_floor = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT baseline_position,scan_position,created_at,updated_at
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(subscription_floor.0, subscription_floor.1);
        let unchanged_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(!unchanged_subscription.changed);
        assert_eq!(unchanged_subscription.generation, Some(1));
        let unchanged_floor = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT baseline_position,scan_position,created_at,updated_at
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(
            unchanged_floor, subscription_floor,
            "active enabled=true must be a zero-write no-op"
        );
        let listed_subscriptions = store
            .events_subscriptions_list(&actor, &root, None, 16)
            .unwrap();
        assert_eq!(listed_subscriptions.len(), 1);
        assert_eq!(listed_subscriptions[0].subject, project_pattern);
        assert_eq!(listed_subscriptions[0].generation, 1);
        assert_eq!(
            listed_subscriptions[0].state,
            crate::EventSubscriptionState::Active
        );
        let public_subscription = serde_json::to_string(&listed_subscriptions[0]).unwrap();
        assert!(!public_subscription.contains("baseline"));
        assert!(!public_subscription.contains("scan_position"));
        assert!(!public_subscription.contains("placement_token"));

        let (event_target, event_target_branch) =
            store.create(&actor, "event target", binding()).unwrap();
        let event_target_ref = {
            let connection = store.connection().unwrap();
            crate::agent_owner::canonical_ref(
                &connection,
                crate::agent_owner::AgentKey::new(&event_target.id, &event_target_branch.id),
            )
            .unwrap()
        };
        let target_subscription = store
            .events_subscribe(&actor, &read_pattern, &event_target_ref, true)
            .unwrap();
        assert!(target_subscription.changed);
        assert_eq!(target_subscription.generation, Some(1));
        let event_target_rev_before = store
            .agent_public_revision(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();

        let owner_project_cursor = match store
            .events_read_page(&actor, &project_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected Project Event cursor outcome: {other:?}"),
        };
        let owner_cursor = match store
            .events_read_page(&actor, &read_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected owner Event cursor outcome: {other:?}"),
        };
        let owner_wait = {
            let store = store.clone();
            let actor = actor.clone();
            let read_pattern = read_pattern.clone();
            let cursor = owner_cursor.clone();
            tokio::spawn(async move {
                store
                    .events_read(
                        &actor,
                        &read_pattern,
                        crate::EventReadAfter::Checkpoint(cursor),
                        16,
                        5_000,
                    )
                    .await
            })
        };
        tokio::task::yield_now().await;
        assert!(
            !owner_wait.is_finished(),
            "empty Event wait must remain pending before publication"
        );

        let observer = PrincipalId::new("internal:fixture:event-observer").unwrap();
        let observer_ref = {
            let connection = store.connection().unwrap();
            let observer_user = crate::ensure_user_for_principal(&connection, &observer).unwrap();
            let domain = root
                .strip_prefix("/d:")
                .and_then(|value| value.split('/').next())
                .expect("canonical Agent ref has Domain");
            format!("/d:{domain}/i:{observer_user}")
        };
        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                revision,
            )
            .unwrap();
        let grant = match owner_wait.await.unwrap().unwrap() {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected owner Event wait outcome: {other:?}"),
        };
        assert_eq!(grant.events.len(), 1);
        assert_eq!(
            grant.events[0].data,
            Some(serde_json::json!({"aspect":"access"}))
        );
        assert_eq!(grant.events[0].event_rev, 1);
        assert_eq!(grant.events[0].turn, None);
        assert!(matches!(
            store.events_read_page(&observer, &project_pattern, crate::EventReadAfter::Now, 16,),
            Err(Error::Denied(_))
        ));
        let observer_cursor = match store
            .events_read_page(&observer, &read_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected observer Event cursor outcome: {other:?}"),
        };

        journal
            .finish(
                Turn {
                    id: 1,
                    prompt: "event source".into(),
                    answer: "done".into(),
                    model: identity.model.clone(),
                    profile: identity.account_id.clone(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            )
            .await
            .unwrap();

        {
            let connection = store.connection().unwrap();
            for (source, next) in [(&root, 3), (&turn_ref, 2)] {
                assert_eq!(
                    crate::event_source::next_event_revision(&connection, source).unwrap(),
                    next
                );
            }
            let mut query = connection
                .prepare(
                    "SELECT p.source_ref,p.subject,p.event_rev,p.event_id,
                            json_extract(c.payload_json,'$._aw_dl200_event.actor'),
                            json_extract(c.payload_json,'$._aw_dl200_event.turn')
                     FROM event_projection_index p
                     JOIN commit_log c ON c.seq=p.commit_position
                     WHERE p.source_ref IN (?1,?2) AND p.event_name IN ('result','settled')
                     ORDER BY p.commit_position",
                )
                .unwrap();
            let projected = query
                .query_map(params![&root, &turn_ref], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, u64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, u64>(5)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(projected.len(), 3);
            let root_subject =
                aw_tools::event_subject::EventSubject::from_resource_ref(&root, "result")
                    .unwrap()
                    .into_string();
            assert_eq!(
                projected
                    .iter()
                    .filter(|event| event.0 == root)
                    .map(|event| (event.1.clone(), event.2))
                    .collect::<Vec<_>>(),
                vec![(root_subject, 2)]
            );
            let turn_projected = projected
                .iter()
                .filter(|event| event.0 == turn_ref)
                .collect::<Vec<_>>();
            assert_eq!(turn_projected.len(), 2);
            assert!(turn_projected.iter().all(|event| event.2 == 1));
            assert!(turn_projected.iter().all(|event| !event.3.is_empty()));
            assert!(projected.iter().all(|event| event.4 == actor.as_str()));
            assert!(projected.iter().all(|event| event.5 == 1));
        }

        let project_page = match store
            .events_read_page(
                &actor,
                &project_pattern,
                crate::EventReadAfter::Checkpoint(owner_project_cursor),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected Project Event read outcome: {other:?}"),
        };
        // A lost wait response leaves the input checkpoint reusable, even from another caller task.
        let replayed = store
            .events_read_page(
                &actor,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(owner_cursor),
                16,
            )
            .unwrap();
        let crate::EventReadOutcome::Page(replayed) = replayed else {
            panic!("expected replayed page")
        };
        assert_eq!(replayed.events, project_page.events);
        assert_eq!(replayed.events.len(), 4);
        assert_eq!(replayed.events[0], grant.events[0]);
        let turn_results = &replayed.events[1..];
        assert_eq!(turn_results[0].event_rev, 2);
        assert!(turn_results[1..].iter().all(|event| event.event_rev == 1));
        assert!(turn_results
            .iter()
            .all(|event| event.actor.as_deref() == Some(actor.as_str())));
        assert!(turn_results.iter().all(|event| event.turn == Some(1)));
        assert!(turn_results.iter().all(|event| event.causal_hop == 0));
        assert_eq!(
            turn_results
                .iter()
                .map(|event| event.subject.as_str())
                .collect::<Vec<_>>(),
            vec![
                root_subject.as_str(),
                aw_tools::event_subject::EventSubject::from_resource_ref(&turn_ref, "result")
                    .unwrap()
                    .as_str(),
                aw_tools::event_subject::EventSubject::from_resource_ref(&turn_ref, "settled")
                    .unwrap()
                    .as_str(),
            ]
        );
        let owner_empty = match store
            .events_read(
                &actor,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(replayed.next),
                16,
                1,
            )
            .await
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected timed owner Event read outcome: {other:?}"),
        };
        assert!(owner_empty.events.is_empty());

        let delivered = store
            .deliver_current_event_for_test(&event_target_ref, &read_pattern, 16)
            .unwrap();
        assert_eq!(delivered.accepted, 4);
        assert_eq!(delivered.deduplicated, 0);
        assert_eq!(delivered.skipped, 0);
        assert!(!delivered.blocked);
        assert!(!delivered.lagged);
        assert_eq!(
            store
                .agent_public_revision(&actor, &event_target.id, &event_target_branch.id)
                .unwrap(),
            event_target_rev_before + 4,
            "each newly accepted EventInput is one factual Agent input"
        );
        let self_delivery = store
            .deliver_current_event_for_test(&root, &project_pattern, 16)
            .unwrap();
        assert_eq!(self_delivery.accepted, 0);
        assert_eq!(self_delivery.deduplicated, 0);
        assert_eq!(self_delivery.skipped, 4);
        assert!(!self_delivery.blocked);
        assert!(!self_delivery.lagged);
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_inputs WHERE recipient_ref=?1",
                        [&event_target_ref],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                4
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_inputs WHERE recipient_ref=?1",
                        [&root],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                0,
                "self-delivery must advance privately without creating EventInput"
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM event_causal_roots_current
                         WHERE accepted_event_input_count=1 AND state='active'",
                        [],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                4,
                "fresh source Events use their immutable Event IDs as causal roots"
            );
        }
        let drained_delivery = store
            .deliver_current_event_for_test(&event_target_ref, &read_pattern, 16)
            .unwrap();
        assert_eq!(drained_delivery.accepted, 0);
        assert_eq!(drained_delivery.deduplicated, 0);
        assert_eq!(
            drained_delivery.through, delivered.through,
            "drained delivery must preserve private progress"
        );

        assert_eq!(delivered.ready_inputs.len(), 4);
        let bound_input = delivered.ready_inputs[0].clone();
        let (bound_root, bound_manifest) = {
            let connection = store.connection().unwrap();
            let (event_id, causal_root, hop, manifest): (String, String, u64, String) = connection
                .query_row(
                    "SELECT event_id,causal_root,causal_hop,disclosure_manifest
                     FROM agent_event_inputs WHERE delivery_id=?1",
                    [&bound_input],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(event_id, grant.events[0].id);
            assert_eq!(event_id, causal_root);
            assert_eq!(hop, 0);
            assert_eq!(manifest.len(), 64);
            assert_eq!(
                connection
                    .query_row(
                        "SELECT count(*) FROM agent_event_input_audience
                         WHERE delivery_id=?1",
                        [&bound_input],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                1
            );
            assert!(matches!(
                crate::history_owner::authorize_event_manifest_reader(
                    &connection,
                    &actor,
                    &manifest,
                )
                .unwrap(),
                crate::history_owner::DisclosureAuthorization::Allow { .. }
            ));
            (causal_root, manifest)
        };
        let event_types = EventTypeRegistry::new();
        let typed_key = event_types
            .register::<TypedFixtureEvent>("fixture", "decision_accepted", 1)
            .unwrap();
        let event_types_reader = event_types.reader().unwrap();
        let target_subject = aw_tools::event_subject::EventSubject::from_resource_ref(
            &event_target_ref,
            "#model_ready",
        )
        .unwrap();
        let target_pattern = format!(
            "{}.>",
            target_subject
                .as_str()
                .strip_suffix(".e:#model_ready")
                .expect("custom Event has final Event token")
        );
        let target_cursor = match store
            .events_read_page(&actor, &target_pattern, crate::EventReadAfter::Now, 16)
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => {
                assert!(page.events.is_empty());
                page.next
            }
            other => panic!("unexpected target Event cursor outcome: {other:?}"),
        };

        let (_, target_journal) = store
            .activate(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();
        target_journal
            .bind_event_input(bound_input.clone())
            .unwrap();
        target_journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "event input turn".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        let raw_model = target_journal
            .publish_model_event(
                1,
                "#model_ready",
                Some(&serde_json::json!({"kind":"generic"})),
            )
            .unwrap();
        match raw_model {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.turn, Some(1));
                assert_eq!(event.causal_root.as_deref(), Some(bound_root.as_str()));
                assert_eq!(event.causal_hop, 1);
                assert!(event.schema.is_none());
            }
            other => panic!("unexpected generic model Event outcome: {other:?}"),
        }
        let typed_model = target_journal
            .publish_typed_event(
                1,
                &event_types_reader,
                &typed_key,
                &TypedFixtureEvent { value: 7 },
            )
            .unwrap();
        match typed_model {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.turn, Some(1));
                assert_eq!(event.causal_root.as_deref(), Some(bound_root.as_str()));
                assert_eq!(event.causal_hop, 1);
                assert_eq!(event.schema.as_ref(), Some(&typed_key.schema()));
            }
            other => panic!("unexpected typed model Event outcome: {other:?}"),
        }
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row(
                        "SELECT published_count FROM event_custom_turn_counts
                         WHERE session_id=?1 AND branch_id=?2 AND turn_id=1",
                        params![&event_target.id, &event_target_branch.id],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                2
            );
        }

        target_journal
            .finish(
                Turn {
                    id: 1,
                    prompt: "event input turn".into(),
                    answer: "causal done".into(),
                    model: identity.model.clone(),
                    profile: identity.account_id.clone(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            )
            .await
            .unwrap();

        let typed_subject = aw_tools::event_subject::EventSubject::from_resource_ref(
            &event_target_ref,
            typed_key.event(),
        )
        .unwrap();
        let raw_same_subject = store
            .events_publish(
                &actor,
                &event_target_ref,
                typed_key.event(),
                Some(&serde_json::json!({"value":9})),
            )
            .unwrap();
        match raw_same_subject {
            crate::EventPublishOutcome::Published(event) => {
                assert_eq!(event.subject, typed_subject.as_str());
                assert!(event.turn.is_none());
                assert!(event.causal_root.is_none());
                assert_eq!(event.causal_hop, 0);
                assert!(event.schema.is_none());
            }
            other => panic!("unexpected raw same-subject Event outcome: {other:?}"),
        }

        let target_page = match store
            .events_read_page(
                &actor,
                &target_pattern,
                crate::EventReadAfter::Checkpoint(target_cursor),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected target Event read outcome: {other:?}"),
        };
        assert_eq!(target_page.events.len(), 6);
        let same_subject = target_page
            .events
            .iter()
            .filter(|event| event.subject == typed_subject.as_str())
            .collect::<Vec<_>>();
        assert_eq!(same_subject.len(), 2);
        let typed = same_subject
            .iter()
            .find(|event| event.schema.is_some())
            .expect("typed Event must retain schema identity");
        assert_eq!(
            event_types_reader
                .decode(&typed_key, typed.schema.as_ref(), typed.data.as_ref())
                .unwrap(),
            TypedFixtureEvent { value: 7 }
        );
        let generic = same_subject
            .iter()
            .find(|event| event.schema.is_none())
            .expect("raw same-subject Event remains generic");
        assert!(event_types_reader
            .decode(&typed_key, generic.schema.as_ref(), generic.data.as_ref())
            .is_err());
        assert_eq!(
            target_page.events[2].event_rev, 3,
            "two custom publications precede the Agent result"
        );

        {
            let connection = store.connection().unwrap();
            let (delivery, run_root, parent_hop): (String, String, u64) = connection
                .query_row(
                    "SELECT event_input_delivery_id,event_causal_root,event_causal_parent_hop
                     FROM runs
                     WHERE session_id=?1 AND branch_id=?2 AND turn_id=1",
                    params![&event_target.id, &event_target_branch.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
            assert_eq!(delivery, bound_input);
            assert!(matches!(
                crate::event_input::event_input_scope_for_turn(
                    &connection,
                    &bound_input,
                    &event_target.id,
                    &event_target_branch.id,
                ),
                Err(Error::Conflict(
                    "EventInput is unavailable, belongs to another Agent, or is already bound"
                ))
            ));
            assert_eq!(run_root, bound_root);
            assert_eq!(parent_hop, 0);

            let target_turn_ref = format!("{event_target_ref}/t:1");
            let mut query = connection
                .prepare(
                    "SELECT c.payload_json
                     FROM event_projection_index p
                     JOIN commit_log c ON c.seq=p.commit_position
                     WHERE p.source_ref IN (?1,?2)
                       AND p.event_name IN ('result','settled')
                     ORDER BY p.commit_position",
                )
                .unwrap();
            let payloads = query
                .query_map(params![&event_target_ref, &target_turn_ref], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(payloads.len(), 3);
            assert_eq!(
                connection
                    .query_row(
                        "SELECT max_event_hop FROM event_causal_roots_current WHERE root_id=?1",
                        [&bound_root],
                        |row| row.get::<_, u64>(0),
                    )
                    .unwrap(),
                1,
                "causal safety projection tracks descendant Event generation"
            );
            for encoded in payloads {
                let payload: serde_json::Value = serde_json::from_str(&encoded).unwrap();
                let marker = payload
                    .get(crate::event_projection::EVENT_MARKER)
                    .and_then(serde_json::Value::as_object)
                    .unwrap();
                assert_eq!(
                    marker
                        .get("causal_root")
                        .and_then(serde_json::Value::as_str),
                    Some(bound_root.as_str())
                );
                assert_eq!(
                    marker.get("causal_hop").and_then(serde_json::Value::as_u64),
                    Some(1)
                );
            }
        }

        let disabled_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, false)
            .unwrap();
        assert!(!disabled_subscription.enabled);
        assert!(disabled_subscription.changed);
        assert_eq!(disabled_subscription.generation, Some(1));
        let reenabled_subscription = store
            .events_subscribe(&actor, &project_pattern, &root, true)
            .unwrap();
        assert!(reenabled_subscription.enabled);
        assert!(reenabled_subscription.changed);
        assert_eq!(reenabled_subscription.generation, Some(2));
        let rebaseline = {
            let connection = store.connection().unwrap();
            connection
                .query_row(
                    "SELECT generation,baseline_position,scan_position,state
                     FROM event_subscriptions_current
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&root, &project_pattern],
                    |row| {
                        Ok((
                            row.get::<_, u64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, u64>(2)?,
                            row.get::<_, String>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        assert_eq!(rebaseline.0, 2);
        assert_eq!(rebaseline.1, rebaseline.2);
        assert!(rebaseline.1 > subscription_floor.0);
        assert_eq!(rebaseline.3, "active");

        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let revoked_revision = store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                None,
                revision,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                crate::history_owner::authorize_event_manifest_reader(
                    &connection,
                    &observer,
                    &bound_manifest,
                )
                .unwrap(),
                crate::history_owner::DisclosureAuthorization::Deny,
                "retained EventInput history must keep the source Agent disclosure dependency"
            );
        }
        let hidden_page = match store
            .events_read_page(
                &observer,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(observer_cursor.clone()),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected hidden observer Event read outcome: {other:?}"),
        };
        assert!(hidden_page.events.is_empty());
        store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &observer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                revoked_revision,
            )
            .unwrap();
        let regained_page = match store
            .events_read_page(
                &observer,
                &read_pattern,
                crate::EventReadAfter::Checkpoint(hidden_page.next),
                16,
            )
            .unwrap()
        {
            crate::EventReadOutcome::Page(page) => page,
            other => panic!("unexpected regained observer Event read outcome: {other:?}"),
        };
        // Only the regrant is new. Previously skipped Events stay skipped.
        assert_eq!(regained_page.events.len(), 1);
        assert_eq!(regained_page.events[0].event_rev, 4);
        assert_eq!(regained_page.events[0].data, grant.events[0].data);

        let closing = store.agent_request_close(&actor, &root, None).unwrap();
        assert_eq!(closing.lifecycle, crate::AgentLifecycle::Closing);
        let close_disabled = store
            .events_subscribe(&actor, &project_pattern, &root, false)
            .unwrap();
        assert!(!close_disabled.enabled);
        assert!(!close_disabled.changed);
        assert_eq!(close_disabled.generation, Some(2));
        assert!(store
            .events_subscriptions_list(&actor, &root, None, 16)
            .unwrap()
            .is_empty());

        // Root: grant, Result, revoke, regrant, closing. Turn: Result + Settled together.
        let connection = store.connection().unwrap();
        for (source, next) in [(&root, 6), (&turn_ref, 2)] {
            assert_eq!(
                crate::event_source::next_event_revision(&connection, source).unwrap(),
                next
            );
        }
    }

    #[test]
    fn source_revision_exhaustion_does_not_wrap() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let source =
            crate::event_read::tests::create_agent(&store, &actor, std::path::Path::new("/tmp"));
        let crate::EventPublishOutcome::Published(first) = store
            .events_publish(&actor, &source, "#first_revision", None)
            .unwrap()
        else {
            panic!("expected first publication");
        };
        assert_eq!(first.event_rev, 1);
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE event_sources_current SET next_event_rev=?1 WHERE source_ref=?2",
                params![i64::MAX - 1, source],
            )
            .unwrap();
        let crate::EventPublishOutcome::Published(last) = store
            .events_publish(&actor, &source, "#last_revision", None)
            .unwrap()
        else {
            panic!("expected final representable publication");
        };
        assert_eq!(last.event_rev, i64::MAX as u64 - 1);
        assert!(matches!(
            store.events_publish(&actor, &source, "#exhausted", None),
            Err(Error::Limit("Event source revision exhausted"))
        ));
        assert_eq!(
            crate::event_source::next_event_revision(&store.connection().unwrap(), &source)
                .unwrap(),
            i64::MAX as u64
        );
    }
}
