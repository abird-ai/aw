//! Agent/Turn lifecycle → Event source and exact Job wake admissions.
//! v54 translated durable rules and drained old pending JSON. Only migration
//! fixtures still construct, update or ACK the old source books.

use crate::{
    agent_owner, audit, db, now, session_record_in, Error, PrincipalId, Result,
    SessionParticipationAction, SessionStore,
};
use aw_tools::job_event::JobEventKind;
use rusqlite::{params, OptionalExtension, TransactionBehavior};

#[cfg(test)]
pub(crate) mod v53;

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

enum Source {
    Agent {
        result_turn: Option<u64>,
        settle: bool,
    },
    Turn(u64),
    Terminal {
        scope: crate::event_causal::DescendantEventScope,
        changed: bool,
    },
}

fn commit_source(
    c: &rusqlite::Connection,
    agent: agent_owner::AgentKey<'_>,
    source: &str,
    target: Source,
    events: &[JobEventKind],
    actor: &PrincipalId,
) -> Result<()> {
    use crate::event_source::{self, SystemEvent, SystemOrigin};
    let (turn, result_turn, settle, origin, lifecycle) = match target {
        Source::Agent {
            result_turn,
            settle,
        } => (
            None,
            result_turn,
            settle,
            SystemOrigin::Source(actor, result_turn),
            None,
        ),
        Source::Turn(turn) => (
            Some(turn),
            Some(turn),
            true,
            SystemOrigin::Source(actor, Some(turn)),
            None,
        ),
        Source::Terminal { scope, changed } => (
            None,
            None,
            true,
            SystemOrigin::Scoped(Some(actor), scope),
            changed.then(|| agent_owner::Change::Lifecycle.data()),
        ),
    };
    // Only migrated sources carry a pre-existing result/settlement watermark.
    // Keep that fence, not a second subscription or delivery owner.
    let mut lookup = db(c.prepare_cached(
        "SELECT j.last_result_turn,j.settled,s.delivery_cutover_rev,
                j.pending_deliveries_json='[]'
         FROM agent_job_event_sources j
         LEFT JOIN event_sources_current s USING(source_ref) WHERE j.source_ref=?1",
    ))?;
    let progress = db(lookup
        .query_row([source], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, Option<u64>>(2)?,
                r.get::<_, bool>(3)?,
            ))
        })
        .optional())?;
    if let Some((last, settled, cutover, drained)) = progress {
        if result_turn.is_some_and(|turn| turn <= last) || settle && settled {
            // A historical Job watermark cannot suppress a new Agent transition.
            if let Some(data) = lifecycle {
                event_source::emit_changed(c, source, origin, &data)?;
            }
            return Ok(());
        }
        match cutover {
            Some(_) if drained => {}
            #[cfg(test)]
            None if event_source::legacy_delivery_admission_open(c, source)? => {}
            _ => {
                return Err(Error::Storage(
                    "Agent Job Event delivery cutover incomplete",
                ))
            }
        }
    }
    // Agent result, Turn result + settlement, or Agent settlement + lifecycle.
    let system_events: &[SystemEvent<'_>] = match (events, lifecycle.as_ref()) {
        ([one], None) => &[SystemEvent::new(one.as_str())],
        ([first, second], None) => &[
            SystemEvent::new(first.as_str()),
            SystemEvent::new(second.as_str()),
        ],
        ([one], Some(data)) => &[
            SystemEvent::new(one.as_str()),
            SystemEvent {
                name: "changed",
                data: Some(data),
            },
        ],
        _ => return Err(Error::Storage("invalid Agent Job event transition")),
    };
    let event_revision = event_source::emit_from(c, source, origin, system_events)?;

    if progress.is_some() {
        db(c.execute(
            "UPDATE agent_job_event_sources
             SET last_result_turn=COALESCE(?1,last_result_turn),settled=settled OR ?2,updated_at=?3
             WHERE source_ref=?4",
            params![result_turn, settle, now(), source],
        ))?;
        audit(
            c,
            agent.session,
            actor,
            "agent.job.event",
            serde_json::json!({
                "source_ref": source,
                "turn_id": turn,
                "result_turn": result_turn,
                "event_rev": event_revision,
                "events": events,
            }),
        )?;
    }
    Ok(())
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
    commit_source(
        c,
        agent,
        &root,
        Source::Agent {
            result_turn: Some(turn),
            settle: false,
        },
        &[JobEventKind::Result],
        actor,
    )?;
    commit_source(
        c,
        agent,
        &format!("{root}/t:{turn}"),
        Source::Turn(turn),
        &[JobEventKind::Result, JobEventKind::Settled],
        actor,
    )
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
    commit_source(
        c,
        child,
        child_ref,
        Source::Terminal { scope, changed },
        &[JobEventKind::Settled],
        actor,
    )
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
    use crate::agent_binding_in;
    use aw_agent_core::{
        Agent, AgentOptions, CompletionFuture, DeltaSink, EventTypeRegistry, Message, Outcome,
        Provider, Turn, TurnJournal, TurnStart,
    };
    use aw_store_api::{AgentBindingInfo, SessionBinding};
    use aw_tools::job_event::{EventRule, EventRuleSet, JobWakeMode, SourceEventBook};
    use sha2::{Digest as _, Sha256};
    use std::{path::PathBuf, sync::Arc};

    fn publish_fixture(
        c: &rusqlite::Connection,
        binding: &AgentBindingInfo,
        events: &[JobEventKind],
        result_turn: Option<u64>,
        settle: bool,
        actor: &PrincipalId,
    ) -> Result<()> {
        commit_source(
            c,
            agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id),
            &binding.canonical_ref(),
            Source::Agent {
                result_turn,
                settle,
            },
            events,
            actor,
        )
    }

    struct UnusedProvider;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct TypedFixtureEvent {
        value: u64,
    }

    impl Provider for UnusedProvider {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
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
    async fn attached_turn_commits_root_and_exact_turn_events_until_exact_ack() {
        let store = SessionStore::in_memory().unwrap();
        {
            // This regression intentionally exercises the pre-v54 legacy owner
            // before verifying the v44 -> ... -> v54 migration at the end.
            // Keep the current-schema tables present but run legacy admission
            // under the exact prior schema epoch.
            let connection = store.connection().unwrap();
            connection
                .execute_batch(
                    "UPDATE store_meta SET value='53' WHERE key='schema_epoch';
                     UPDATE schema_meta
                        SET schema_epoch=53,activation_epoch=53,migration_phase='ready'
                        WHERE singleton=1;
                     UPDATE migration_lease
                        SET holder_client_id=NULL,current_epoch=53,target_epoch=NULL,
                            lease_expires_at=NULL
                        WHERE singleton=1;
                     PRAGMA user_version=53;",
                )
                .unwrap();
        }
        let agent = Agent::builder(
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
            .begin(TurnStart {
                turn_id: 1,
                prompt: "event source".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();

        let recipient = "/d:0/i:0/p:0/a:99";
        let authority = "jwa_durable_fixture";
        let root_rules =
            EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)]).unwrap();
        let (root, root_update) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                None,
                recipient,
                authority,
                root_rules,
                8,
            )
            .unwrap();
        assert_eq!(root_update.generation, 1);
        let revision = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let (_, unchanged) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                Some(revision),
                recipient,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)])
                    .unwrap(),
                8,
            )
            .unwrap();
        assert!(!unchanged.changed);
        assert_eq!(unchanged.generation, root_update.generation);
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            revision,
            "idempotent subscription replacement must not advance Agent revision"
        );

        let turn_rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Queue),
        ])
        .unwrap();
        let (turn_ref, turn_update) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                Some(1),
                None,
                recipient,
                authority,
                turn_rules,
                8,
            )
            .unwrap();
        assert_eq!(turn_ref, format!("{root}/t:1"));
        assert_eq!(turn_update.generation, 1);
        assert!(store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap()
            .is_empty());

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
        let target_legacy_recipient = "/d:0/i:0/p:0/a:100";
        let (_, target_legacy) = store
            .replace_agent_job_subscription(
                &actor,
                &event_target.id,
                &event_target_branch.id,
                None,
                None,
                target_legacy_recipient,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)])
                    .unwrap(),
                8,
            )
            .unwrap();
        assert!(target_legacy.changed);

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
            .finish(Turn {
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
            })
            .await
            .unwrap();

        let pending = store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap();
        assert_eq!(pending.len(), 3);
        let root_result = pending
            .iter()
            .find(|delivery| delivery.source_ref == root)
            .unwrap();
        assert_eq!(root_result.event, JobEventKind::Result);
        assert_eq!(root_result.event_rev, 2);

        let turn_events = pending
            .iter()
            .filter(|delivery| delivery.source_ref == turn_ref)
            .collect::<Vec<_>>();
        assert_eq!(turn_events.len(), 2);
        assert_eq!(turn_events[0].event_rev, turn_events[1].event_rev);
        assert_eq!(turn_events[0].event_rev, 1);
        assert!(turn_events
            .iter()
            .any(|delivery| delivery.event == JobEventKind::Result));
        assert!(turn_events
            .iter()
            .any(|delivery| delivery.event == JobEventKind::Settled));

        {
            let connection = store.connection().unwrap();
            for (source, next) in [(&root, 3), (&turn_ref, 2)] {
                assert_eq!(
                    crate::event_source::next_event_revision(&connection, source).unwrap(),
                    next,
                    "legacy and DL-200 source revisions must stay aligned"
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
            .begin(TurnStart {
                turn_id: 1,
                prompt: "event input turn".into(),
                identity: identity.clone(),
            })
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
            .finish(Turn {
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
            })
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
        let target_legacy_pending = store
            .pending_agent_job_events(&actor, &event_target.id, &event_target_branch.id)
            .unwrap();
        assert_eq!(target_legacy_pending.len(), 1);
        assert_eq!(target_legacy_pending[0].event, JobEventKind::Result);
        assert_eq!(
            target_legacy_pending[0].event_rev, 3,
            "two custom revisions must advance legacy bookkeeping without creating legacy custom deliveries"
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

        store
            .ack_agent_job_event(&actor, &session.id, &branch.id, root_result)
            .unwrap();
        assert_eq!(
            store
                .pending_agent_job_events(&actor, &session.id, &branch.id)
                .unwrap()
                .len(),
            2
        );

        let before_retire = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let mut connection = store.connection().unwrap();
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        assert_eq!(v53::retire_recipient(&tx, recipient).unwrap(), 2);
        tx.commit().unwrap();
        drop(connection);
        assert!(store
            .pending_agent_job_events(&actor, &session.id, &branch.id)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            before_retire + 1,
            "retiring one receiver across root+Turn sources advances the source Agent once"
        );
        let (_, already_retired) = store
            .replace_agent_job_subscription(
                &actor,
                &session.id,
                &branch.id,
                None,
                None,
                recipient,
                authority,
                EventRuleSet::default(),
                8,
            )
            .unwrap();
        assert!(!already_retired.changed);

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

        let mut connection = store.connection().unwrap();
        let commit_count: u64 = connection
            .query_row("SELECT count(*) FROM commit_log", [], |row| row.get(0))
            .unwrap();
        connection
            .execute_batch(
                "DROP TABLE legacy_event_input_compat_audience;
                 DROP TABLE legacy_event_input_compat;
                 DROP TABLE event_legacy_input_compat;
                 DROP TABLE event_legacy_subscription_compat;
                 DROP TABLE event_one_shot_subscriptions;
                 DROP TABLE event_handler_receipts_current;
                 DROP TABLE event_handler_cursors_current;
                 DROP TABLE event_custom_turn_counts;
                 DROP TABLE agent_event_input_audience;
                 DROP TABLE event_causal_attention;
                 DROP INDEX runs_event_input_delivery;
                 ALTER TABLE runs DROP COLUMN event_input_delivery_id;
                 ALTER TABLE runs DROP COLUMN event_causal_root;
                 ALTER TABLE runs DROP COLUMN event_causal_parent_hop;
                 DROP TABLE agent_event_inputs;
                 DROP TABLE event_causal_roots_current;
                 DROP TABLE event_subscriptions_current;
                 DROP TABLE IF EXISTS event_read_cursors_current;
                 DROP TABLE event_sources_current;
                 UPDATE store_meta SET value='44' WHERE key='schema_epoch';
                 UPDATE schema_meta
                    SET schema_epoch=44,activation_epoch=44,migration_phase='ready'
                    WHERE singleton=1;
                 UPDATE migration_lease
                    SET holder_client_id=NULL,current_epoch=44,target_epoch=NULL,lease_expires_at=NULL
                    WHERE singleton=1;
                 PRAGMA user_version=44;",
            )
            .unwrap();
        crate::migrate_event_sources(&mut connection).unwrap();
        crate::migrate_event_read_cursors(&mut connection).unwrap();
        crate::migrate_event_read_placement(&mut connection).unwrap();
        crate::migrate_event_subscriptions(&mut connection).unwrap();
        crate::migrate_event_inputs(&mut connection).unwrap();
        crate::migrate_event_disclosure_causal(&mut connection).unwrap();
        crate::migrate_custom_events(&mut connection).unwrap();
        crate::migrate_event_handlers(&mut connection).unwrap();
        crate::migrate_event_universe_placement(&mut connection).unwrap();
        // The nested Turn sorts after the Agent root. An invalid later book
        // cannot leave the earlier source cut over or the Store at v54.
        let turn_book: String = connection
            .query_row(
                "SELECT event_book_json FROM agent_job_event_sources WHERE source_ref=?1",
                [&turn_ref],
                |row| row.get(0),
            )
            .unwrap();
        let set_turn_book = |c: &rusqlite::Connection, book: &str| {
            assert_eq!(
                c.execute(
                    "UPDATE agent_job_event_sources SET event_book_json=?1 WHERE source_ref=?2",
                    params![book, turn_ref],
                )
                .unwrap(),
                1,
            );
        };
        set_turn_book(&connection, "{}");
        assert!(matches!(
            crate::migrate_event_delivery_cutover(&mut connection),
            Err(Error::Storage("cannot decode legacy Event source book"))
        ));
        assert_eq!(
            crate::event_source::delivery_cutover_revision(&connection, &root).unwrap(),
            None,
        );
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            53,
        );
        set_turn_book(&connection, &turn_book);
        crate::migrate_event_delivery_cutover(&mut connection).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            54
        );
        // Root: grant, Result, revoke, regrant, closing. Turn: Result + Settled together.
        for (source, next) in [(&root, 6), (&turn_ref, 2)] {
            assert_eq!(
                crate::event_source::next_event_revision(&connection, source).unwrap(),
                next,
                "v44 -> v45 migration must recover the first unissued source revision"
            );
            assert_eq!(
                crate::event_source::delivery_cutover_revision(&connection, source).unwrap(),
                Some(next),
                "v54 must persist the exact first revision owned by DL-200 delivery"
            );
        }
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM commit_log", [], |row| row
                    .get::<_, u64>(0))
                .unwrap(),
            commit_count,
            "source-state migration must not rewrite immutable Event history"
        );
    }

    #[tokio::test]
    async fn v54_cutover_bridges_pending_once_and_fences_legacy_delivery_owner() {
        check_v54_cutover(true).await;
    }

    #[tokio::test]
    async fn v54_cutover_coalesces_identical_native_and_translated_input_keys() {
        check_v54_cutover(false).await;
    }

    async fn check_v54_cutover(rearm: bool) {
        let temp = crate::harness_binding::tests::PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (source_session, source_branch) =
            store.create(&actor, "cutover source", binding()).unwrap();
        let (recipient_session, recipient_branch) = store
            .create(&actor, "cutover recipient", binding())
            .unwrap();

        let (source_ref, recipient_ref) = {
            let connection = store.connection().unwrap();
            let source =
                agent_binding_in(&connection, &actor, &source_session.id, &source_branch.id)
                    .unwrap();
            let recipient = agent_binding_in(
                &connection,
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
            )
            .unwrap();
            (source.canonical_ref(), recipient.canonical_ref())
        };
        assert_ne!(source_ref, recipient_ref);

        let access = store
            .authorize_agent_access(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                SessionParticipationAction::Control,
            )
            .unwrap();
        let authority = "jwa_cutover_fixture";
        store
            .store_agent_job_wake_admission(AgentJobWakeAdmission {
                recipient_ref: recipient_ref.clone(),
                actor: actor.as_str().to_owned(),
                authority_ref: authority.into(),
                session_id: recipient_session.id.clone(),
                membership_epoch: access.grant_revision,
                audience_epoch: access.acl_revision,
                owner: access.owner,
                access_generation: access.access_generation,
                tool_name: "jobs_subscribe".into(),
                source_kind: "host".into(),
                source_id: "cutover-fixture".into(),
                source_epoch: 1,
                execution_site: "local".into(),
                visible: false,
                registry_revision: None,
                authority_revision: 1,
                effect: "control".into(),
            })
            .unwrap();

        // Seed one factual already-accepted legacy qi_* Input. Migration must
        // attach disclosure compatibility without replacing this identity.
        let queue_id = {
            let mut hash = Sha256::new();
            hash.update(b"aw-job-event-continuation-v1\0");
            for part in [
                source_ref.as_bytes(),
                &1u64.to_be_bytes(),
                recipient_ref.as_bytes(),
                &1u64.to_be_bytes(),
                JobWakeMode::Queue.as_str().as_bytes(),
            ] {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part);
            }
            format!("jc_{:x}", hash.finalize())
        };
        let input_id = crate::queued_input_request_id(&recipient_session.id, &queue_id);
        let payload = format!("job event source={} rev=1", source_ref);
        let writer_epoch = {
            let connection = store.connection().unwrap();
            crate::workspace_writer::workspace_writer_for_session(
                &connection,
                &recipient_session.id,
            )
            .unwrap()
            .writer_epoch
        };
        let receiver = "r1g1a2g1";
        // Represent the older writer's ciphertext and Pending/Claimed facts
        // directly; current admission no longer creates an unreserved jc_ ID.
        let custody = crate::actor_queue::mint_prepared_queue_custody(
            &recipient_session.id,
            &queue_id,
            &payload,
        )
        .unwrap();
        custody
            .write(&store.local_secret_store().unwrap(), &payload)
            .unwrap();
        let mut claimed = crate::ActorQueueFact {
            request: crate::ActorQueueRequest {
                request_id: queue_id,
                session_id: recipient_session.id.clone(),
                branch_id: recipient_branch.id.clone(),
                recipient_site: "local".into(),
                sender: format!("job-event:{:x}", Sha256::digest(source_ref.as_bytes())),
                message_id: 1,
                writer_epoch,
                target: crate::QueueTarget::Auto,
                priority: 0,
            },
            state: crate::QueueState::Pending,
            revision: 1,
            payload_sha256: custody.payload_sha256,
            payload_ref: custody.payload_ref,
            claim: None,
            note: None,
        };
        let record_legacy = |fact: &crate::ActorQueueFact| {
            audit(
                &store.connection().unwrap(),
                &recipient_session.id,
                &actor,
                crate::actor_queue::ACTION,
                serde_json::to_value(fact).unwrap(),
            )
            .unwrap();
        };
        record_legacy(&claimed);
        let process = store.process_identity().unwrap().unwrap();
        claimed.state = crate::QueueState::Claimed;
        claimed.revision += 1;
        claimed.claim = Some(crate::QueueClaim {
            recipient_actor: receiver.into(),
            writer_epoch,
            message_id: 1,
            turn_id: recipient_session.next_turn,
            owner_process_id: Some(process.process_id),
            owner_store_generation: Some(process.store_generation),
        });
        record_legacy(&claimed);
        let claim = claimed.claim.as_ref().unwrap();
        let input = crate::ActorInputAdmission {
            request_id: input_id.clone(),
            session_id: recipient_session.id.clone(),
            branch_id: recipient_branch.id.clone(),
            branch_head: recipient_branch.head.clone(),
            branch_revision: recipient_branch.revision,
            writer_epoch,
            turn_id: claim.turn_id,
            sender: receiver.into(),
            target: receiver.into(),
            message_id: claim.message_id,
            payload_sha256: claimed.payload_sha256.clone(),
            priority: 0,
            participant: None,
        };
        store.actor_input_prepare(&actor, input.clone()).unwrap();
        store
            .actor_input_transition(
                &actor,
                &input,
                crate::InputAdmissionState::Prepared,
                crate::InputAdmissionState::Accepted,
            )
            .unwrap();
        let queue_fact = store.actor_queue_ack(&actor, &claimed).unwrap();

        // A user with the Runtime address as a login gains View only later.
        let legacy_viewer = PrincipalId::new(receiver).unwrap();
        let (legacy_viewer_ref, legacy_viewer_handle) = {
            let connection = store.connection().unwrap();
            let handle = crate::ensure_user_for_principal(&connection, &legacy_viewer).unwrap();
            let domain = recipient_ref
                .strip_prefix("/d:")
                .and_then(|value| value.split('/').next())
                .expect("canonical recipient has Domain");
            (format!("/d:{domain}/i:{handle}"), handle)
        };
        let recipient_revision = store
            .agent_public_revision(&actor, &recipient_session.id, &recipient_branch.id)
            .unwrap();
        store
            .agent_access_set(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                &legacy_viewer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    manage: true,
                    ..Default::default()
                }),
                recipient_revision,
            )
            .unwrap();
        let access = store
            .authorize_agent_access(
                &actor,
                &recipient_session.id,
                &recipient_branch.id,
                SessionParticipationAction::Control,
            )
            .unwrap();
        store
            .store_agent_job_wake_admission(AgentJobWakeAdmission {
                recipient_ref: recipient_ref.clone(),
                actor: actor.as_str().to_owned(),
                authority_ref: authority.into(),
                session_id: recipient_session.id.clone(),
                membership_epoch: access.grant_revision,
                audience_epoch: access.acl_revision,
                owner: access.owner,
                access_generation: access.access_generation,
                tool_name: "jobs_subscribe".into(),
                source_kind: "host".into(),
                source_id: "cutover-fixture".into(),
                source_epoch: 1,
                execution_site: "local".into(),
                visible: false,
                registry_revision: None,
                authority_revision: 1,
                effect: "control".into(),
            })
            .unwrap();

        // Recreate an exact v53 pre-cutover store boundary in this focused test.
        {
            let connection = store.connection().unwrap();
            connection
                .execute_batch(
                    "DROP TABLE legacy_event_input_compat_audience;
                     DROP TABLE legacy_event_input_compat;
                     DROP TABLE event_legacy_input_compat;
                     DROP TABLE event_legacy_subscription_compat;
                     UPDATE store_meta SET value='53' WHERE key='schema_epoch';
                     UPDATE schema_meta
                        SET schema_epoch=53,activation_epoch=53,migration_phase='ready'
                        WHERE singleton=1;
                     UPDATE migration_lease
                        SET holder_client_id=NULL,current_epoch=53,target_epoch=NULL,
                            lease_expires_at=NULL
                        WHERE singleton=1;
                     PRAGMA user_version=53;",
                )
                .unwrap();
        }

        let rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Auto),
            EventRule::new(JobEventKind::Attention, JobWakeMode::Steer),
        ])
        .unwrap();
        let (_, update) = store
            .replace_agent_job_subscription(
                &actor,
                &source_session.id,
                &source_branch.id,
                None,
                None,
                &recipient_ref,
                authority,
                rules,
                8,
            )
            .unwrap();
        assert_eq!(update.generation, 1);

        // Leave a native cursor behind pre-cutover Events. Its generation may or may
        // not coincide with the translated Job generation.
        let result_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "result")
                .unwrap()
                .into_string();
        let generic_first = store
            .events_subscribe(&actor, &result_subject, &recipient_ref, true)
            .unwrap();
        assert_eq!(generic_first.generation, Some(1));
        let native_generation = if rearm {
            store
                .events_subscribe(&actor, &result_subject, &recipient_ref, false)
                .unwrap();
            let second = store
                .events_subscribe(&actor, &result_subject, &recipient_ref, true)
                .unwrap();
            assert_eq!(second.generation, Some(2));
            2
        } else {
            1
        };

        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            publish_fixture(
                &tx,
                &source,
                &[JobEventKind::Result, JobEventKind::Settled],
                None,
                false,
                &actor,
            )
            .unwrap();
            // Rev 1 lost its ACK after queue acceptance. Rev 2 really is pending.
            publish_fixture(
                &tx,
                &source,
                &[JobEventKind::Result, JobEventKind::Settled],
                None,
                false,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let pending = store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap();
        assert_eq!(pending.len(), 4);
        assert_eq!(pending[0].event_rev, 1);
        assert_eq!(pending[1].event_rev, 1);
        {
            let mut reversed = pending.clone();
            reversed.reverse();
            let connection = store.connection().unwrap();
            connection
                .execute(
                    "UPDATE agent_job_event_sources
                     SET pending_deliveries_json=?1
                     WHERE source_ref=?2",
                    params![serde_json::to_string(&reversed).unwrap(), &source_ref],
                )
                .unwrap();
        }

        // Replacement never removed the old pending JSON. Only the live
        // source book can authorize translation, not that leftover copy.
        let (retired, branch) = store.create(&actor, "retired wake", binding()).unwrap();
        let replace = |rules| {
            store
                .replace_agent_job_subscription(
                    &actor,
                    &retired.id,
                    &branch.id,
                    None,
                    None,
                    &recipient_ref,
                    authority,
                    rules,
                    8,
                )
                .unwrap()
        };
        replace(
            EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)]).unwrap(),
        );
        {
            let mut connection = store.connection().unwrap();
            let tx = connection.transaction().unwrap();
            let source = agent_binding_in(&tx, &actor, &retired.id, &branch.id).unwrap();
            publish_fixture(&tx, &source, &[JobEventKind::Result], None, false, &actor).unwrap();
            tx.commit().unwrap();
        }
        replace(EventRuleSet::default());
        assert_eq!(
            store
                .pending_agent_job_events(&actor, &retired.id, &branch.id)
                .unwrap()
                .len(),
            1
        );

        if rearm {
            // The latest fact still matches the accepted Input, but cannot
            // make its source disclosure dependency point at another Agent.
            let other_source = {
                let connection = store.connection().unwrap();
                agent_binding_in(&connection, &actor, &retired.id, &branch.id)
                    .unwrap()
                    .canonical_ref()
            };
            let mut later = queue_fact.clone();
            later.revision += 1;
            later.request.sender =
                format!("job-event:{:x}", Sha256::digest(other_source.as_bytes()));
            record_legacy(&later);
        }

        // Let the exclusive opener run the real v53 → current migrations.
        drop(store);
        {
            let c = rusqlite::Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            crate::remove_post_v54_fixture_objects(&c);
        }
        let store = SessionStore::open(&temp.0).unwrap();
        #[derive(Debug, PartialEq, Eq)]
        struct CompatInput {
            delivery_id: String,
            source_ref: String,
            event_rev: u64,
            mode: String,
        }
        impl CompatInput {
            fn projection(&self) -> crate::EventReadyInput {
                crate::EventReadyInput {
                    delivery_id: self.delivery_id.clone(),
                    source_ref: self.source_ref.clone(),
                    payload: format!(
                        "job event source={} rev={}",
                        self.source_ref, self.event_rev
                    ),
                }
            }
        }
        let compat_inputs = |store: &SessionStore| {
            let connection = store.connection().unwrap();
            let mut query = connection
                .prepare(
                    "SELECT c.delivery_id,c.source_ref,c.event_rev,c.mode
                     FROM event_legacy_input_compat c
                     JOIN agent_event_inputs i USING(delivery_id)
                     WHERE c.recipient_ref=?1 ORDER BY i.created_at,c.event_rev,c.delivery_id",
                )
                .unwrap();
            let rows = query
                .query_map([&recipient_ref], |r| {
                    Ok(CompatInput {
                        delivery_id: r.get(0)?,
                        source_ref: r.get(1)?,
                        event_rev: r.get(2)?,
                        mode: r.get(3)?,
                    })
                })
                .unwrap();
            rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
        };
        let bridged = compat_inputs(&store);
        assert_eq!(bridged.len(), 1);
        assert_eq!(bridged[0].event_rev, 2);
        drop(store);

        // Restart before ActorQueue projection: no second bridge or new identity.
        let mut store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(compat_inputs(&store), bridged);
        assert!(store
            .translated_event_wake_rules_for_agent(&retired.id, &branch.id, 8)
            .unwrap()
            .is_empty());
        assert!(store
            .pending_agent_job_events(&actor, &retired.id, &branch.id)
            .unwrap()
            .is_empty());
        let drained = store
            .deliver_current_event_for_test(&recipient_ref, &result_subject, 16)
            .unwrap();
        assert_eq!(
            (drained.accepted, drained.deduplicated, drained.skipped),
            (0, 0, 2)
        );
        let connection = store.connection().unwrap();
        assert_eq!(
            crate::event_source::delivery_cutover_revision(&connection, &source_ref).unwrap(),
            Some(3)
        );
        assert!(
            !crate::event_source::legacy_delivery_admission_open(&connection, &source_ref).unwrap()
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM event_legacy_subscription_compat
                     WHERE source_ref=?1 AND recipient_ref=?2",
                    params![&source_ref, &recipient_ref],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap(),
            3
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT shadow_existing FROM event_legacy_subscription_compat
                     WHERE recipient_ref=?1 AND subject=?2",
                    params![&recipient_ref, &result_subject],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            1,
            "pre-existing generic exact subscription must retain its own generation/creator"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM agent_event_inputs
                     WHERE recipient_ref=?1",
                    [&recipient_ref],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap(),
            1,
            "same-revision result+settled with effective queue mode bridge once"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT i.subject
                     FROM agent_event_inputs i
                     JOIN event_legacy_input_compat c ON c.delivery_id=i.delivery_id
                     WHERE c.source_ref=?1 AND c.event_rev=2",
                    [&source_ref],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "result")
                .unwrap()
                .into_string(),
            "legacy coalescing must choose one canonical Event independent of pending order"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT source_agent_ref FROM legacy_event_input_compat
                     WHERE input_request_id=?1",
                    [&input_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .unwrap()
                .as_deref(),
            Some(source_ref.as_str())
        );
        let legacy_audience = {
            let mut query = connection
                .prepare(
                    "SELECT principal_kind,principal_handle
                     FROM legacy_event_input_compat_audience
                     WHERE input_request_id=?1
                     ORDER BY principal_kind,principal_handle",
                )
                .unwrap();
            query
                .query_map([&input_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let historical = crate::user_for_principal(&connection, &actor)
            .unwrap()
            .unwrap();
        assert_eq!(legacy_audience, [("user".into(), historical)]);
        assert!(
            !legacy_audience
                .iter()
                .any(|(kind, handle)| kind == "user" && handle == &legacy_viewer_handle),
            "a viewer granted after the factual legacy Input cannot be inferred as historical audience"
        );
        // A union carrying an unrelated, visible source cannot open an
        // incomplete dependency, even to a current viewer of the recipient.
        use crate::history_owner::{self, DisclosureAuthorization};
        let protected =
            history_owner::legacy_protected_input_manifest(&connection, &input_id, None).unwrap();
        let unrelated =
            history_owner::event_input_manifest(&connection, &recipient_ref, Some(&protected))
                .unwrap();
        assert!(matches!(
            history_owner::authorize_event_manifest_reader(&connection, &actor, &unrelated)
                .unwrap(),
            DisclosureAuthorization::Allow { .. }
        ));
        assert_eq!(
            history_owner::authorize_event_manifest_reader(&connection, &legacy_viewer, &unrelated)
                .unwrap(),
            DisclosureAuthorization::Deny,
        );
        let original: String = connection
            .query_row(
                "SELECT manifest_digest FROM legacy_event_input_compat WHERE input_request_id=?1",
                [&input_id],
                |row| row.get(0),
            )
            .unwrap();
        // A recipient's View does not imply View of the original source.
        assert_eq!(
            history_owner::authorize_event_manifest_reader(&connection, &legacy_viewer, &original)
                .unwrap(),
            DisclosureAuthorization::Deny
        );
        // Source Share can cover a new audience only for reconstructed
        // dependencies. A partial manifest still has the frozen user ceiling.
        let delivery = |manifest: &str| {
            history_owner::authorize_event_delivery(
                &connection,
                &actor,
                &source_ref,
                &recipient_ref,
                Some(manifest),
            )
            .unwrap()
        };
        assert!(matches!(
            delivery(&original),
            DisclosureAuthorization::Allow { .. }
        ));
        assert_eq!(delivery(&unrelated), DisclosureAuthorization::Deny);
        let newcomer = PrincipalId::new("internal:fixture:new-viewer").unwrap();
        let handle = crate::ensure_user_for_principal(&connection, &newcomer).unwrap();
        let domain = recipient_ref.split("/i:").next().unwrap();
        let viewer = format!("{domain}/i:{handle}");
        drop(connection);

        // Neither the accepted qi_ nor the bridge has a Turn. Recipient
        // management alone cannot disclose those Inputs to a new viewer.
        let rev = store
            .agent_public_revision(&actor, &recipient_session.id, &recipient_branch.id)
            .unwrap();
        let expand = |manager| {
            store.agent_access_set(
                manager,
                &recipient_session.id,
                &recipient_branch.id,
                &viewer,
                Some(crate::AgentPermissions::VIEW_ONLY),
                rev,
            )
        };
        assert!(matches!(
            expand(&legacy_viewer),
            Err(Error::Denied("Agent permission is not granted"))
        ));
        expand(&actor).expect("the original owner still has source Share");

        assert!(store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap()
            .is_empty());

        // Both scan orders must preserve the same canonical Result, wake
        // custody and causal cost. Reopen between the two independent scans.
        let publish_pair = |store: &SessionStore, last: bool| {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            publish_fixture(
                &tx,
                &source,
                &[JobEventKind::Result, JobEventKind::Settled],
                last.then_some(1),
                last,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        };
        let settled_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&source_ref, "settled")
                .unwrap()
                .into_string();
        // One translated wake; only a distinct native generation adds an Input.
        let expected = 1 + usize::from(rearm);
        for (rev, first, second) in [
            (3, &result_subject, &settled_subject),
            (4, &settled_subject, &result_subject),
        ] {
            publish_pair(&store, rev == 4);
            let a = store
                .deliver_current_event_for_test(&recipient_ref, first, 16)
                .unwrap();
            drop(store);
            let reopened = SessionStore::open(&temp.0).unwrap();
            let b = reopened
                .deliver_current_event_for_test(&recipient_ref, second, 16)
                .unwrap();
            let (result, settled) = if first == &result_subject {
                (&a, &b)
            } else {
                (&b, &a)
            };
            assert_eq!(a.accepted + b.accepted, expected);
            assert_eq!(a.deduplicated + b.deduplicated, 3 - expected);
            assert_eq!(result.ready_inputs.len(), expected);
            let pending = compat_inputs(&reopened);
            let wake = pending.iter().find(|w| w.event_rev == rev).unwrap();
            assert_eq!(
                settled.ready_inputs,
                std::slice::from_ref(&wake.delivery_id)
            );
            assert!(result.ready_inputs.contains(&wake.delivery_id));
            let (name, rule, generation, cost): (String, String, u64, usize) = reopened
                .connection()
                .unwrap()
                .query_row(
                    "SELECT i.subject,i.subscription_subject,i.subscription_generation,
                            c.accepted_event_input_count
                     FROM agent_event_inputs i
                     JOIN event_causal_roots_current c ON c.root_id=i.causal_root
                     WHERE i.delivery_id=?1",
                    [&wake.delivery_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                (&name, &rule, generation, cost),
                (&result_subject, &result_subject, 1, expected)
            );
            if rearm {
                let native = result
                    .ready_inputs
                    .iter()
                    .find(|id| *id != &wake.delivery_id)
                    .unwrap();
                let (subject, generation, translated): (String, u64, bool) = reopened
                    .connection()
                    .unwrap()
                    .query_row(
                        "SELECT subscription_subject,subscription_generation,
                                EXISTS(SELECT 1 FROM event_legacy_input_compat c
                                       WHERE c.delivery_id=i.delivery_id)
                         FROM agent_event_inputs i WHERE i.delivery_id=?1",
                        [native],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .unwrap();
                assert_eq!(
                    (&subject, generation, translated),
                    (&result_subject, native_generation, false)
                );
            }
            assert!(reopened
                .deliver_current_event_for_test(&recipient_ref, first, 16)
                .unwrap()
                .ready_inputs
                .is_empty());
            store = reopened;
        }
        let mut ready = compat_inputs(&store);
        assert_eq!(ready.len(), 3);
        assert_eq!(ready[0], bridged[0]);
        assert_eq!((ready[1].event_rev, ready[2].event_rev), (3, 4));
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(compat_inputs(&store), ready);

        let frozen_book = {
            let connection = store.connection().unwrap();
            let encoded: String = connection
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources
                     WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get(0),
                )
                .unwrap();
            let book: SourceEventBook = serde_json::from_str(&encoded).unwrap();
            assert_eq!(book.current_event_revision(), 2);
            assert_eq!(
                crate::event_source::next_event_revision(&connection, &source_ref).unwrap(),
                5
            );
            encoded
        };
        assert!(store
            .pending_agent_job_events(&actor, &source_session.id, &source_branch.id)
            .unwrap()
            .is_empty());

        store
            .events_publish(
                &actor,
                &source_ref,
                "#after_cutover",
                Some(&serde_json::json!({"cutover":true})),
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let encoded: String = connection
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources
                     WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get(0),
                )
                .unwrap();
            let book: SourceEventBook = serde_json::from_str(&encoded).unwrap();
            assert_eq!(book.current_event_revision(), 2);
            assert_eq!(
                crate::event_source::next_event_revision(&connection, &source_ref).unwrap(),
                6
            );
            assert_eq!(
                crate::event_source::delivery_cutover_revision(&connection, &source_ref).unwrap(),
                Some(3)
            );
        }

        // Retiring a translated rule must not make its wake authority
        // follow a new subscription that happens to use the same subject.
        assert!(
            !store
                .events_subscribe(&actor, &result_subject, &recipient_ref, true)
                .unwrap()
                .changed
        );
        let previous = store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap();
        assert_eq!(previous.len(), 3);
        let result_rule = previous
            .iter()
            .find(|rule| rule.subject == result_subject)
            .unwrap();
        let mut native = Vec::new();
        store
            .reconcile_event_wake(
                &actor,
                result_rule,
                16,
                writer_epoch,
                || Ok(()),
                |input| {
                    native.push(input.clone());
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(native.len(), if rearm { 2 } else { 0 });
        assert!(native
            .iter()
            .all(|input| ready.iter().all(|w| input.delivery_id != w.delivery_id)));
        let attention = previous
            .iter()
            .find(|r| r.subject.ends_with(".e:attention"))
            .unwrap();
        let window = |store: &SessionStore| {
            store
                .pending_translated_event_wakes(&actor, &recipient_ref, writer_epoch)
                .unwrap()
        };
        let request = |wake: &crate::EventReadyInput| crate::ActorQueueRequest {
            request_id: wake.delivery_id.clone(),
            message_id: 0,
            sender: wake.queue_sender(),
            ..queue_fact.request.clone()
        };
        let enqueue = |store: &SessionStore, wake: &crate::EventReadyInput| {
            store.actor_queue_admit_event_input(&actor, request(wake), &wake.payload)
        };
        let discard = |store: &SessionStore, wake: &crate::EventReadyInput| {
            store
                .actor_queue_delete(
                    &actor,
                    &recipient_session.id,
                    &wake.delivery_id,
                    writer_epoch,
                )
                .unwrap();
        };
        assert!(matches!(
            store.pending_translated_event_wakes(&legacy_viewer, &recipient_ref, writer_epoch),
            Err(Error::Denied(
                "Actor queue metadata belongs to Session owner"
            ))
        ));
        assert!(matches!(
            store.pending_translated_event_wakes(&actor, &recipient_ref, writer_epoch + 1),
            Err(Error::Conflict(_))
        ));
        if rearm {
            let projected = window(&store);
            assert_eq!(
                projected,
                ready
                    .iter()
                    .map(CompatInput::projection)
                    .collect::<Vec<_>>()
            );
            for (input, translated) in native.iter().zip(&projected[1..]) {
                assert_eq!(input.source_ref, translated.source_ref);
                assert!(matches!(
                    store.actor_queue_admit_event_input(
                        &actor,
                        request(input),
                        &translated.payload
                    ),
                    Err(Error::Denied(
                        "Queue projection differs from original EventInput"
                    ))
                ));
                assert!(enqueue(&store, input).unwrap().1);
                discard(&store, input);
            }
            let first = projected.first().unwrap();
            assert!(matches!(
                store.actor_queue_enqueue_minted(&actor, request(first), &first.payload),
                Err(Error::Denied(
                    "EventInput Queue identity requires original projection"
                ))
            ));
            for wake in &projected[1..] {
                assert!(enqueue(&store, wake).unwrap().1);
                discard(&store, wake);
            }
            assert!(enqueue(&store, first).unwrap().1);
            let claim_next = || {
                store.actor_queue_claim_next(
                    &actor,
                    &recipient_session.id,
                    &recipient_branch.id,
                    "local",
                    receiver,
                    writer_epoch,
                )
            };
            assert!(matches!(
                claim_next(),
                Err(Error::Conflict(
                    "unsettled Actor Input forbids queue delivery"
                ))
            ));
            // Inspect the fixture's unstarted legacy Input, never replay it.
            store
                .actor_input_inspect(
                    &actor,
                    &recipient_session.id,
                    &input_id,
                    writer_epoch,
                    "fixture never dispatched the original Input",
                )
                .unwrap();
            store
                .actor_queue_inspect(
                    &actor,
                    &recipient_session.id,
                    &queue_fact.request.request_id,
                    writer_epoch,
                    "original Input inspected",
                )
                .unwrap();
            let claim = claim_next().unwrap().unwrap();
            assert_eq!(claim.fact.request.request_id, first.delivery_id);
            assert_eq!(claim.payload.as_str(), first.payload);
            let receipt = claim.fact.claim.as_ref().unwrap();
            let admitted = crate::ActorInputAdmission {
                request_id: crate::queued_input_request_id(
                    &recipient_session.id,
                    &first.delivery_id,
                ),
                turn_id: receipt.turn_id,
                message_id: receipt.message_id,
                payload_sha256: claim.fact.payload_sha256.clone(),
                ..input.clone()
            };
            use crate::InputAdmissionState::{Accepted, Dispatching, Prepared, Settled};
            store.actor_input_prepare(&actor, admitted.clone()).unwrap();
            store
                .actor_input_transition(&actor, &admitted, Prepared, Accepted)
                .unwrap();
            store.actor_queue_ack(&actor, &claim.fact).unwrap();
            store
                .actor_input_transition(&actor, &admitted, Accepted, Dispatching)
                .unwrap();

            let (_, journal) = store
                .activate(&actor, &recipient_session.id, &recipient_branch.id)
                .unwrap();
            let identity = Agent::builder(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap()
            .default_identity()
            .unwrap();
            let prompt = claim.payload.to_string();
            journal.bind_event_input(&first.delivery_id).unwrap();
            journal
                .begin(TurnStart {
                    turn_id: receipt.turn_id,
                    prompt: prompt.clone(),
                    identity: identity.clone(),
                })
                .await
                .unwrap();
            journal
                .finish(Turn {
                    id: receipt.turn_id,
                    prompt,
                    answer: String::new(),
                    model: identity.model,
                    profile: identity.account_id,
                    outcome: Outcome::Cancelled,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                })
                .await
                .unwrap();
            store
                .actor_input_transition(&actor, &admitted, Dispatching, Settled)
                .unwrap();
            store
                .actor_queue_finalize(&actor, &admitted)
                .unwrap()
                .unwrap();
            assert!(window(&store).is_empty());
        } else {
            // An offline recipient accumulates a control hint and 33 queue
            // Inputs. One source wake must cover more than one scan window.
            {
                let mut connection = store.connection().unwrap();
                let tx = connection.transaction().unwrap();
                let source =
                    agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
                for kind in std::iter::once(JobEventKind::Attention)
                    .chain(std::iter::repeat_n(JobEventKind::Result, 30))
                {
                    publish_fixture(&tx, &source, &[kind], None, false, &actor).unwrap();
                }
                tx.commit().unwrap();
            }
            for rule in [attention, result_rule] {
                store.catch_up_translated_event_wake(rule, 16).unwrap();
            }
            ready = compat_inputs(&store);
            assert_eq!(ready.len(), 34);
            assert_eq!(ready[3].mode, "steer");
            assert!(matches!(
                enqueue(&store, &ready[3].projection()),
                Err(Error::Denied(
                    "Queue projection differs from original EventInput"
                ))
            ));
            let page = window(&store);
            assert_eq!(page.len(), 32);
            assert!(page
                .iter()
                .all(|input| input.delivery_id != ready[3].delivery_id));
            // A missed signal retains the Pending ID. A subsequent deletion
            // frees one slot even though there is no Turn to mark it consumed.
            let last = page.last().unwrap();
            assert!(enqueue(&store, last).unwrap().1);
            assert_eq!(window(&store), page);
            discard(&store, last);
            let next = window(&store);
            assert_eq!(next[..31], page[..31]);
            assert_eq!(next.last(), Some(&ready.last().unwrap().projection()));
        }
        store
            .events_subscribe(&actor, &attention.subject, &recipient_ref, false)
            .unwrap();
        store
            .events_subscribe(&actor, &result_subject, &recipient_ref, false)
            .unwrap();
        let rearmed = store
            .events_subscribe(&actor, &result_subject, &recipient_ref, true)
            .unwrap();
        assert_eq!(rearmed.generation, Some(native_generation + 1));
        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            // Replace the non-shadow rule in place with a native one-shot.
            let changed = SessionStore::subscribe_events_in(
                &tx,
                &actor,
                &settled_subject,
                &recipient_ref,
                true,
                true,
            )
            .unwrap();
            assert_eq!(changed.generation, Some(2));
            let source =
                agent_binding_in(&tx, &actor, &source_session.id, &source_branch.id).unwrap();
            publish_fixture(
                &tx,
                &source,
                &[JobEventKind::Result],
                Some(2),
                false,
                &actor,
            )
            .unwrap();
            tx.commit().unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        if rearm {
            let (replayed, fresh) = enqueue(&store, &bridged[0].projection()).unwrap();
            assert!(!fresh);
            assert_eq!(replayed.state, crate::QueueState::Settled);
            let (replayed, fresh) = enqueue(&store, &ready[1].projection()).unwrap();
            assert!(!fresh);
            assert_eq!(replayed.state, crate::QueueState::Deleted);
            assert!(matches!(
                crate::event_input::event_input_scope_for_turn(
                    &store.connection().unwrap(),
                    &bridged[0].delivery_id,
                    &recipient_session.id,
                    &recipient_branch.id,
                ),
                Err(Error::Conflict(
                    "EventInput is unavailable, belongs to another Agent, or is already bound"
                ))
            ));
            assert!(window(&store).is_empty());
        }
        for rule in &previous {
            assert!(matches!(
                store.catch_up_translated_event_wake(rule, 16),
                Err(Error::Conflict(_))
            ));
        }
        let next = store
            .deliver_current_event_for_test(&recipient_ref, &result_subject, 16)
            .unwrap();
        assert_eq!(next.accepted, 1, "only the new native generation delivers");
        assert_eq!(compat_inputs(&store), ready);
        assert!(store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap()
            .is_empty());

        assert!(store
            .replace_agent_job_subscription(
                &actor,
                &source_session.id,
                &source_branch.id,
                None,
                None,
                &recipient_ref,
                authority,
                EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue,)])
                    .unwrap(),
                8,
            )
            .is_err());

        let store = if !rearm {
            // The older bridge can overlap original Queue custody, but it
            // cannot start a second Turn after restart.
            assert_eq!(window(&store).first(), Some(&bridged[0].projection()));
            let legacy_id = crate::job_event_queue_id(&source_ref, 2, &recipient_ref, 1);
            {
                let payload = format!("job event source={source_ref} rev=2");
                let custody = crate::actor_queue::mint_prepared_queue_custody(
                    &recipient_session.id,
                    &legacy_id,
                    &payload,
                )
                .unwrap();
                custody
                    .write(&store.local_secret_store().unwrap(), &payload)
                    .unwrap();
                let mut connection = store.connection().unwrap();
                let mut original = queue_fact.clone();
                original.request.request_id = legacy_id.clone();
                original.request.message_id = 2;
                original.payload_sha256 = custody.payload_sha256;
                original.payload_ref = custody.payload_ref;
                original.claim = None;
                original.state = crate::QueueState::Pending;

                // A decodable, matching later revision is not the original receipt.
                let tx = connection.transaction().unwrap();
                original.revision = 2;
                audit(
                    &tx,
                    &recipient_session.id,
                    &actor,
                    "actor.queue",
                    serde_json::to_value(&original).unwrap(),
                )
                .unwrap();
                let projected = bridged[0].projection();
                assert!(matches!(
                    crate::event_input::require_queue_projection(
                        &tx,
                        &request(&projected),
                        |body| { body == projected.payload }
                    ),
                    Err(Error::Storage("invalid original Queue custody"))
                ));
                tx.rollback().unwrap();

                original.revision = 1;
                audit(
                    &connection,
                    &recipient_session.id,
                    &actor,
                    "actor.queue",
                    serde_json::to_value(original).unwrap(),
                )
                .unwrap();
            }
            drop(store);
            let store = SessionStore::open(&temp.0).unwrap();
            assert_eq!(compat_inputs(&store), ready);
            let remaining = window(&store);
            assert!(!remaining.is_empty());
            assert!(remaining
                .iter()
                .all(|wake| wake.delivery_id != bridged[0].delivery_id));
            store
                .actor_queue_delete(&actor, &recipient_session.id, &legacy_id, writer_epoch)
                .unwrap();
            assert_eq!(window(&store), remaining);
            let projected = bridged[0].projection();
            assert!(matches!(
                enqueue(&store, &projected),
                Err(Error::Conflict(
                    "legacy Job wake already has queue custody; inspect original Input"
                ))
            ));
            {
                let mut connection = store.connection().unwrap();
                let read_scope = |c: &rusqlite::Connection| {
                    crate::event_input::event_input_scope_for_turn(
                        c,
                        &projected.delivery_id,
                        &recipient_session.id,
                        &recipient_branch.id,
                    )
                };
                assert!(matches!(
                    read_scope(&connection),
                    Err(Error::Conflict(
                        "legacy Job wake already has queue custody; inspect original Input"
                    ))
                ));

                // A mismatched sidecar must not seek custody in another Agent.
                let tx = connection.transaction().unwrap();
                tx.execute(
                    "UPDATE event_legacy_input_compat SET recipient_ref=?1 WHERE delivery_id=?2",
                    params![source_ref, projected.delivery_id],
                )
                .unwrap();
                assert!(matches!(
                    read_scope(&tx),
                    Err(Error::Storage("legacy EventInput recipient mismatch"))
                ));
                assert!(matches!(
                    crate::event_input::require_queue_projection(
                        &tx,
                        &request(&projected),
                        |body| { body == projected.payload }
                    ),
                    Err(Error::Storage("legacy EventInput recipient mismatch"))
                ));
                tx.rollback().unwrap();

                // The exact legacy generation is part of the original delivery ID.
                let tx = connection.transaction().unwrap();
                tx.execute(
                    "UPDATE event_legacy_input_compat SET legacy_generation=legacy_generation+1
                     WHERE delivery_id=?1",
                    [&projected.delivery_id],
                )
                .unwrap();
                assert!(matches!(
                    read_scope(&tx),
                    Err(Error::Storage(
                        "legacy EventInput delivery identity mismatch"
                    ))
                ));
                tx.rollback().unwrap();

                // Moving only the sidecar revision cannot turn a bridged wake
                // into a post-cutover delivery and skip original Queue custody.
                connection
                    .execute(
                        "UPDATE event_legacy_input_compat SET event_rev=event_rev+1000
                     WHERE delivery_id=?1",
                        [&projected.delivery_id],
                    )
                    .unwrap();
                assert!(matches!(
                    read_scope(&connection),
                    Err(Error::Storage("legacy EventInput source revision mismatch"))
                ));
                drop(connection);
                assert!(matches!(
                    store.pending_translated_event_wakes(&actor, &recipient_ref, writer_epoch),
                    Err(Error::Storage("legacy EventInput source revision mismatch"))
                ));
                store
                    .connection()
                    .unwrap()
                    .execute(
                        "UPDATE event_legacy_input_compat SET event_rev=?1 WHERE delivery_id=?2",
                        params![bridged[0].event_rev, projected.delivery_id],
                    )
                    .unwrap();
            }
            // A later disposition cannot replace the first continuation's
            // provenance, even when it decodes as a valid Queue fact.
            {
                let connection = store.connection().unwrap();
                let mut later = crate::actor_queue::fact_by_id_in(
                    &connection,
                    &recipient_session.id,
                    &legacy_id,
                    crate::actor_queue::QueueEnd::Current,
                )
                .unwrap()
                .unwrap();
                assert_eq!(later.state, crate::QueueState::Deleted);
                later.request.sender = "other".into();
                later.revision += 1;
                audit(
                    &connection,
                    &recipient_session.id,
                    &actor,
                    "actor.queue",
                    serde_json::to_value(later).unwrap(),
                )
                .unwrap();
            }
            assert_eq!(window(&store), remaining);
            assert!(matches!(
                enqueue(&store, &projected),
                Err(Error::Conflict(
                    "legacy Job wake already has queue custody; inspect original Input"
                ))
            ));
            store
        } else {
            store
        };
        store
            .agent_request_close(&actor, &recipient_ref, None)
            .unwrap();
        assert!(
            window(&store).is_empty(),
            "closing does not project backlog"
        );
        assert!(store
            .translated_event_wake_rules_for_agent(&source_session.id, &source_branch.id, 16)
            .unwrap()
            .is_empty());
        assert!(store.agent_job_wake_admission(authority).unwrap().is_none());
        assert_eq!(compat_inputs(&store), ready);
        assert_eq!(
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT event_book_json FROM agent_job_event_sources WHERE source_ref=?1",
                    [&source_ref],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            frozen_book,
            "closing a recipient must not rewrite a migrated source book",
        );

        // A source born after v54 is DL-200-owned from revision 1 even though it
        // never participated in the migration.
        let (fresh_session, fresh_branch) = store
            .create(&actor, "post-cutover source", binding())
            .unwrap();
        let fresh_ref = {
            let connection = store.connection().unwrap();
            let fresh =
                agent_binding_in(&connection, &actor, &fresh_session.id, &fresh_branch.id).unwrap();
            fresh.canonical_ref()
        };
        store
            .events_publish(
                &actor,
                &fresh_ref,
                "#born_dl200",
                Some(&serde_json::json!({"fresh":true})),
            )
            .unwrap();
        let connection = store.connection().unwrap();
        assert_eq!(
            crate::event_source::delivery_cutover_revision(&connection, &fresh_ref).unwrap(),
            Some(1)
        );

        // SQLite's last usable source revision must commit without wrapping
        // or changing the cutover on the next failed publication.
        connection
            .execute(
                "UPDATE event_sources_current SET next_event_rev=?1 WHERE source_ref=?2",
                params![i64::MAX - 1, fresh_ref],
            )
            .unwrap();
        drop(connection);
        let crate::EventPublishOutcome::Published(last) = store
            .events_publish(&actor, &fresh_ref, "#last_revision", None)
            .unwrap()
        else {
            panic!("expected final representable publication");
        };
        assert_eq!(last.event_rev, i64::MAX as u64 - 1);
        assert!(matches!(
            store.events_publish(&actor, &fresh_ref, "#exhausted", None),
            Err(Error::Limit("Event source revision exhausted"))
        ));
        let connection = store.connection().unwrap();
        assert_eq!(
            connection.query_row(
                "SELECT next_event_rev,delivery_cutover_rev FROM event_sources_current WHERE source_ref=?1",
                [&fresh_ref],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            ).unwrap(),
            (i64::MAX, 1)
        );

        drop(connection);
        {
            let mut connection = store.connection().unwrap();
            let tx = connection.transaction().unwrap();
            // The true original user is still present. A second row is
            // ambiguous, not a substitute or an extra authorized audience.
            assert_eq!(
                tx.execute(
                    "INSERT INTO legacy_event_input_compat_audience(
                         input_request_id, ordinal, domain_handle, principal_kind, principal_handle
                     ) SELECT input_request_id, 1, domain_handle, 'user', ?1
                       FROM legacy_event_input_compat_audience
                       WHERE input_request_id=?2 AND ordinal=0",
                    params![legacy_viewer_handle, input_id],
                )
                .unwrap(),
                1
            );
            assert!(matches!(
                crate::event_cutover::validate_audiences(&tx),
                Err(Error::Storage("ambiguous legacy Event Input audience"))
            ));
            tx.rollback().unwrap();
        }

        // Simulate a prior opener that resolved the Runtime address as a user.
        let connection = store.connection().unwrap();
        connection
            .execute(
                "UPDATE legacy_event_input_compat_audience SET principal_handle=?1
             WHERE input_request_id=?2",
                params![legacy_viewer_handle, input_id],
            )
            .unwrap();
        drop(connection);
        drop(store);
        assert!(matches!(
            SessionStore::open(&temp.0),
            Err(Error::Storage(
                "legacy Event Input audience differs from audited user"
            ))
        ));
    }
}
