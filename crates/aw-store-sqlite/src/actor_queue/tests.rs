use super::*;
use crate::{
    harness_binding::tests::{completed, create, turn_start, PrivateTemp},
    AgentInputAdd, AgentInputIntent, HostAgentInputSendStart,
};
use aw_agent_core::input_history::{Origin, Source};

fn publish(
    store: &SessionStore,
    owner: &PrincipalId,
    agent: &str,
    epoch: u64,
    texts: &[(&str, Option<u64>)],
) -> Result<()> {
    publish_with_receipt(store, owner, agent, epoch, texts, None)
}

fn publish_with_receipt(
    store: &SessionStore,
    owner: &PrincipalId,
    agent: &str,
    epoch: u64,
    texts: &[(&str, Option<u64>)],
    receipt: Option<u64>,
) -> Result<()> {
    let source = Source::new(Origin::Human).with_tags(["private:test".into()])?;
    let mut revision = 1;
    for &(text, after) in texts {
        let draft = AgentInputAdd {
            text: text.into(),
            intent: AgentInputIntent::Followup { after },
            before: None,
            after: None,
        };
        let added = store.host_inputs_add(
            owner,
            agent,
            agent,
            &format!("add-{revision}"),
            &[draft],
            revision,
        )?;
        let HostAgentInputSendStart::Prepared(send) = store.host_inputs_prepare_send(
            owner,
            agent,
            agent,
            &format!("send-{revision}"),
            Some(&added.input_ids),
            added.resulting_revision.unwrap(),
        )?
        else {
            panic!("expected a fresh Send");
        };
        let send =
            store.agent_inputs_bind_send_runtime(owner, *send, owner.clone(), "local", epoch)?;
        let mut send = send.with_followup_source(source.clone());
        if let Some(receipt) = receipt {
            send = send.with_web_followup_receipt(receipt);
        }
        let sent = store.host_inputs_commit_send(owner, &send, None)?;
        revision = sent.resulting_revision.unwrap();
    }
    Ok(())
}

// Suppress only the clean shutdown receipt. Reopen takes the real exclusive
// lock and fences the previous process in the ordinary registration transaction.
fn lose_owner(store: SessionStore) {
    store.inner.process.lock().unwrap().take().unwrap();
}

#[test]
fn moves_and_edit_survive_reopen_and_respect_claim_fairness() -> Result<()> {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let owner = PrincipalId::new("local")?;
    let (session, branch, agent) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    publish(
        &store,
        &owner,
        &agent,
        epoch,
        &[("first", None), ("second", None), ("third", None)],
    )?;
    let items = handle.input_activity()?.outstanding;
    let [a, b, c] = items.as_slice() else {
        panic!("expected three Inputs");
    };
    let (a, b, c) = (&a.request_id, &b.request_id, &c.request_id);
    let original = store.actor_queue_fact(&owner, &session.id, c)?;
    assert!(handle.move_pending_input(c, 1, epoch, a, 2, true).is_err());
    assert!(handle.move_pending_input(c, 1, epoch, c, 1, true).is_err());
    handle.move_pending_input(c, 1, epoch, a, 1, true)?;
    let moved = store.actor_queue_fact(&owner, &session.id, c)?;
    assert_eq!(
        moved,
        ActorQueueFact {
            revision: 2,
            ..original
        }
    );
    assert!(handle.edit_pending_input(c, 1, epoch, "stale").is_err());
    assert!(handle.edit_pending_input(c, 2, epoch + 1, "stale").is_err());
    handle.move_pending_input(a, 1, epoch, b, 1, false)?;
    handle.edit_pending_input(c, 2, epoch, "  edited\nβ\t")?;
    let edited = store.actor_queue_fact(&owner, &session.id, c)?;
    assert_eq!(edited.request, moved.request);
    assert_ne!(edited.payload_ref, moved.payload_ref);
    assert!(!store
        .existing_local_secret_store()?
        .exists(&moved.payload_ref)?);
    drop(handle);
    drop(store);

    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let items = handle.input_activity()?.outstanding;
    assert_eq!(
        items
            .iter()
            .map(|i| (&i.request_id, i.revision))
            .collect::<Vec<_>>(),
        [(c, 3), (b, 1), (a, 2)]
    );
    handle.discard_pending_input(a, 2, epoch)?; // original anchor is gone
    for n in 0..5 {
        store.actor_queue_enqueue_minted(
            &owner,
            ActorQueueRequest {
                request_id: format!("urgent_{n}"),
                sender: "urgent".into(),
                message_id: 0,
                priority: -1,
                ..edited.request.clone()
            },
            "urgent",
        )?;
    }
    let claim = || {
        store.actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch)
    };
    for n in 0..4 {
        let id = format!("urgent_{n}");
        assert_eq!(claim()?.unwrap().fact.request.request_id, id);
        store.actor_queue_inspect(&owner, &session.id, &id, epoch, "no dispatch")?;
    }
    let claimed = claim()?.unwrap();
    assert_eq!(claimed.fact.request, edited.request);
    assert_eq!(claimed.payload.as_str(), "  edited\nβ\t");
    let revision = claimed.fact.revision;
    assert!(handle.pull_pending_input(c, revision, epoch).is_err());
    assert!(handle.recover_unstarted_input(c, revision, epoch).is_err());
    drop(claimed);
    drop(handle);
    lose_owner(store);

    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let pending = store.actor_queue_fact(&owner, &session.id, b)?;
    assert!(handle.recover_unstarted_input(b, 1, epoch).is_err());
    assert_eq!(
        handle.recover_unstarted_input(c, revision, epoch)?,
        "  edited\nβ\t"
    );
    assert!(handle.recover_unstarted_input(c, revision, epoch).is_err());
    assert_eq!(store.actor_queue_fact(&owner, &session.id, b)?, pending);
    let conn = store.connection()?;
    assert!(actor_admission::events(&conn, &session.id)?.is_empty());
    Ok(())
}

fn claimed_input(queue: &ActorQueueFact, branch: &crate::BranchInfo) -> crate::ActorInputAdmission {
    let claim = queue.claim.as_ref().unwrap();
    crate::ActorInputAdmission {
        request_id: queued_input_request_id(&branch.session_id, &queue.request.request_id),
        session_id: branch.session_id.clone(),
        branch_id: branch.id.clone(),
        branch_head: branch.head.clone(),
        branch_revision: branch.revision,
        writer_epoch: claim.writer_epoch,
        turn_id: claim.turn_id,
        sender: claim.recipient_actor.clone(),
        target: claim.recipient_actor.clone(),
        message_id: claim.message_id,
        payload_sha256: queue.payload_sha256.clone(),
        priority: queue.request.priority,
        participant: None,
    }
}

#[tokio::test]
async fn lost_owner_inspects_only_exact_pre_dispatch_admissions_once() -> Result<()> {
    use actor_admission::InputAdmissionState::{
        Accepted, Dispatching, Inspected, Prepared, Unknown,
    };

    for state in [Prepared, Accepted, Dispatching, Unknown] {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let owner = PrincipalId::new("local")?;
        let (session, branch, agent) = create(&store, &owner, &temp.0);
        let epoch = store
            .workspace_writer(&owner, None, &session.workspace_id)?
            .writer_epoch;
        let text = "\t  /literal α\n\ntrailing spaces  \n";
        publish(&store, &owner, &agent, epoch, &[(text, None)])?;
        let mut queue = store
            .actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch)?
            .unwrap()
            .fact;
        let input = claimed_input(&queue, &branch);
        store.actor_input_prepare(&owner, input.clone())?;
        if state != Prepared {
            queue = store
                .actor_queue_accept_input(&owner, None, &queue, &input)?
                .1;
        }
        if matches!(state, Dispatching | Unknown) {
            store.actor_input_transition(&owner, &input, Accepted, Dispatching)?;
            if state == Unknown {
                store.actor_input_transition(&owner, &input, Dispatching, Unknown)?;
            }
        }
        let id = &queue.request.request_id;
        let rev = queue.revision;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        assert!(handle.recover_unstarted_input(id, rev, epoch).is_err());
        drop(handle);
        lose_owner(store);

        let store = SessionStore::open(&temp.0)?;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        let admission = || store.actor_input_fact(&owner, &session.id, &input.request_id);
        assert!(handle.pull_pending_input(id, rev, epoch).is_err());
        assert!(handle.recover_unstarted_input(id, rev - 1, epoch).is_err());
        assert!(handle.recover_unstarted_input(id, rev, epoch + 1).is_err());
        let ambiguous = matches!(state, Dispatching | Unknown);
        if !ambiguous {
            // A failed Queue append must roll back the Input inspection too.
            db(store.connection()?.execute_batch(
                "CREATE TEMP TRIGGER reject_inspection BEFORE INSERT ON audit WHEN NEW.action='actor.queue'
                 BEGIN SELECT RAISE(ABORT,'inspection refused'); END;",
            ))?;
        }
        assert!(handle.recover_unstarted_input(id, rev, epoch).is_err());
        assert_eq!(store.actor_queue_fact(&owner, &session.id, id)?, queue);
        assert_eq!(admission()?.state, state);
        assert!(store
            .existing_local_secret_store()?
            .exists(&queue.payload_ref)?);
        let client = handle.inputs(epoch)?;
        let submission = client.receipt("send-1").await?;
        if ambiguous {
            assert!(client.recover_unstarted(&submission).await.is_err());
            continue;
        }
        db(store
            .connection()?
            .execute_batch("DROP TRIGGER reject_inspection"))?;
        drop(client.recover_unstarted(&submission).await?);
        let saved = client.recover_unstarted(&submission).await?;
        assert_eq!(client.read(&saved).await?.into_text()?.1, text);
        assert_eq!(handle.saved_input_draft(id, rev, epoch)?, text);
        let retired = store.actor_queue_fact(&owner, &session.id, id)?;
        assert_eq!(
            (retired.state, retired.revision),
            (QueueState::Inspected, rev + 1)
        );
        assert_eq!(retired.claim, queue.claim);
        assert_eq!(admission()?.state, Inspected);
        assert_eq!(admission()?.admission, input);
        assert!(!store
            .existing_local_secret_store()?
            .exists(&queue.payload_ref)?);
        assert!(handle
            .recover_unstarted_input(id, retired.revision, epoch)
            .is_err());
        assert!(store.actor_input_prepare(&owner, input.clone()).is_err());
        let activity = handle.input_activity()?;
        assert!(activity.outstanding.is_empty() && activity.latest_run.is_none());
    }
    Ok(())
}

fn queue_receiver(
    owner: &PrincipalId,
    session: &str,
    epoch: u64,
) -> Result<(
    aw_agent_core::control::AgentSessionController,
    aw_agent_kernel::actor::ActorKey,
)> {
    use aw_agent_core::runtime::{HostRuntime, SessionBinding};
    use aw_agent_kernel::{
        actor::RuntimeKey,
        envelope::{Access, Budget, EnvelopeSpec, Network},
    };
    use std::{
        num::NonZeroU64,
        sync::{Arc, Mutex},
    };

    let key = RuntimeKey {
        id: NonZeroU64::MIN,
        generation: NonZeroU64::MIN,
    };
    let mut runtime = HostRuntime::new(owner.clone(), "local", key, 2, 2)?;
    let writer = NonZeroU64::new(epoch);
    let actor = runtime.bind_agent(
        owner,
        SessionBinding::from_trusted_host(session, writer)?,
        None,
        EnvelopeSpec {
            actor: owner.as_str().into(),
            site: "local".into(),
            revision: 1,
            access: Access::ReadWrite,
            network: Network::Deny,
            process: false,
            tty: false,
            microphone: false,
            speaker: false,
            budget: Budget {
                max_model_rounds: 8,
                max_tool_calls: 128,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 1024 * 1024,
            },
            grants: Vec::new(),
        },
        "receiver",
    )?;
    runtime.record_state(
        owner,
        actor,
        writer,
        aw_agent_kernel::actor::ActorState::Running,
    )?;
    let controller = aw_agent_core::control::AgentSessionController::new(
        Arc::new(Mutex::new(runtime)),
        owner.clone(),
        actor,
        writer,
    )?;
    Ok((controller, actor))
}

// Register the Sends during a real web Run, then settle both predecessor receipts.
async fn publish_web(
    handle: &crate::SessionHandle,
    agent: &str,
    epoch: u64,
    identity: InvocationIdentity,
    browser: bool,
) -> Result<()> {
    use actor_admission::InputAdmissionState::{Accepted, Dispatching, Prepared, Settled};

    let store = handle.store();
    let owner = handle.actor();
    let branch = handle.branch()?;
    let start = aw_agent_core::TurnStart {
        identity,
        ..turn_start(owner)
    };
    let web = crate::WebInputRequest {
        request_id: "opening",
        fingerprint: &"a".repeat(64),
        view_revision: branch.revision,
    };
    let input = crate::ActorInputAdmission {
        request_id: web.input_id(owner),
        session_id: branch.session_id.clone(),
        branch_id: branch.id.clone(),
        branch_head: branch.head,
        branch_revision: branch.revision,
        writer_epoch: epoch,
        turn_id: start.turn_id,
        sender: "r9g1a1g1".into(),
        target: "r9g1a1g1".into(),
        message_id: 1,
        payload_sha256: hash_payload(start.prompt.as_bytes()),
        priority: 0,
        participant: None,
    };
    let receipt = store.prepare_web_input(owner, input.clone(), &start.identity, &web)?;
    store.actor_input_transition(owner, &input, Prepared, Accepted)?;
    store.actor_input_transition(owner, &input, Accepted, Dispatching)?;
    store
        .run_web_input(
            &branch.session_id,
            &branch.id,
            receipt.run_id,
            handle.begin(start.clone().into()),
        )
        .await?;
    let after = Some(start.turn_id);
    publish_with_receipt(
        &store,
        owner,
        agent,
        epoch,
        &[("same", after), ("same", after), ("last", after)],
        browser.then_some(receipt.run_id),
    )?;
    handle.finish(completed(&start).into()).await?;
    store.actor_input_transition(owner, &input, Dispatching, Settled)?;
    Ok(())
}

fn claim_for_driver(
    store: &SessionStore,
    agent: &aw_agent_core::Agent,
    receiver: &str,
    epoch: u64,
) -> Result<(ClaimedQueueInput, crate::QueueExecutionPermit)> {
    let QueueAdmission::Claimed(reserved) = store.actor_queue_claim_selected_for_driver(
        agent,
        &agent.journal_scope()?.unwrap(),
        "local",
        receiver,
        epoch,
        None,
        &agent.default_identity()?,
        QueueDriverInput::Next,
    )?
    else {
        panic!("expected original Queue reservation");
    };
    Ok(reserved)
}

#[tokio::test]
async fn lost_local_composer_reply_keeps_the_draft_and_requires_the_original_prompt() -> Result<()>
{
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let mut agent = crate::input_history::tests::new_agent()?;
    let owner = agent.actor().clone();
    let (session, branch, reference) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    publish_web(&handle, &reference, epoch, agent.default_identity()?, false).await?;
    agent.load_history(
        handle.view()?.history,
        Some(std::sync::Arc::new(handle.clone())),
    )?;
    let (claimed, permit) = claim_for_driver(&store, &agent, "receiver", epoch)?;
    let queue = claimed.fact;
    let id = &queue.request.request_id;
    let rev = queue.revision;
    let input = claimed_input(&queue, &handle.branch()?);
    store.actor_input_prepare(&owner, input)?;
    assert!(handle.copy_composer_delivery(id, rev, "opening").is_err());
    drop(permit);
    drop(agent);
    drop(handle);
    lose_owner(store);

    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    assert!(handle.recover_web_followup(id, rev).is_err());
    assert!(handle.copy_composer_delivery(id, rev, "other").is_err());
    assert!(handle
        .reconcile_composer_delivery(id, rev, "opening")
        .is_err());
    drop(handle.copy_composer_delivery(id, rev, "opening")?);
    assert_eq!(handle.copy_composer_delivery(id, rev, "opening")?, "same");
    assert!(handle
        .retire_composer_delivery(id, rev - 1, "opening")
        .is_err());
    assert_eq!(store.actor_queue_fact(&owner, &session.id, id)?, queue);
    handle.retire_composer_delivery(id, rev, "opening")?;
    assert!(handle.copy_composer_delivery(id, rev, "opening").is_err());
    Ok(())
}

#[tokio::test]
async fn web_draft_copy_keeps_custody_until_explicit_retirement() -> Result<()> {
    use actor_admission::InputAdmissionState::{Accepted, Dispatching, Inspected, Prepared};

    for state in [Prepared, Accepted, Dispatching] {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let mut agent = crate::input_history::tests::new_agent()?;
        let owner = agent.actor().clone();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let epoch = store
            .workspace_writer(&owner, None, &session.workspace_id)?
            .writer_epoch;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        publish_web(&handle, &reference, epoch, agent.default_identity()?, true).await?;
        agent.load_history(
            handle.view()?.history,
            Some(std::sync::Arc::new(handle.clone())),
        )?;
        let id = handle.web_followup_queue()?.0.remove(0).id;
        let text = "  /literal α\n\nunsent  \n";
        handle.edit_web_followup(&id, 1, text)?;
        let (claimed, permit) = claim_for_driver(&store, &agent, "receiver", epoch)?;
        let mut queue = claimed.fact;
        let input = claimed_input(&queue, &handle.branch()?);
        store.actor_input_prepare(&owner, input.clone())?;
        if state != Prepared {
            queue = store
                .actor_queue_accept_input(&owner, None, &queue, &input)?
                .1;
        }
        if state == Dispatching {
            store.actor_input_transition(&owner, &input, Accepted, Dispatching)?;
        }
        let rev = queue.revision;
        assert!(!handle.web_followup_queue()?.3.unwrap().draft_available);
        assert!(handle.recover_web_followup(&id, rev).is_err());
        drop(permit);
        drop(agent);
        drop(handle);
        lose_owner(store);

        let store = SessionStore::open(&temp.0)?;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        let (pending, _, version, delivery) = handle.web_followup_queue()?;
        let delivery = delivery.unwrap();
        assert_eq!(delivery.id, id);
        assert!(handle.copy_composer_delivery(&id, rev, "opening").is_err());
        assert!(delivery.turn.is_none());
        assert_eq!(delivery.draft_available, state != Dispatching);
        assert!(handle.recover_unstarted_input(&id, rev, epoch).is_err());
        let admission = || store.actor_input_fact(&owner, &session.id, &input.request_id);
        if state == Dispatching {
            assert!(handle.recover_web_followup(&id, rev).is_err());
            assert!(handle.retire_web_followup(&id, rev).is_err());
            assert_eq!(store.actor_queue_fact(&owner, &session.id, &id)?, queue);
            continue;
        }
        let changes = store.event_wake_receiver();
        assert!(handle.recover_web_followup(&id, rev - 1).is_err());
        drop(handle.recover_web_followup(&id, rev)?); // lost response
        assert_eq!(handle.recover_web_followup(&id, rev)?, text);
        assert!(handle.retire_web_followup(&id, rev - 1).is_err());
        assert_eq!(handle.web_followup_queue()?.2, version);
        assert_eq!(store.actor_queue_fact(&owner, &session.id, &id)?, queue);
        assert_eq!(admission()?.state, state);
        assert!(!changes.has_changed().unwrap());

        handle.retire_web_followup(&id, rev)?;
        assert_eq!(admission()?.state, Inspected);
        assert_eq!(
            store.actor_queue_fact(&owner, &session.id, &id)?.state,
            QueueState::Inspected
        );
        assert!(handle.recover_web_followup(&id, rev).is_err());
        assert!(handle.retire_web_followup(&id, rev).is_err());
        let (remaining, _, next, delivery) = handle.web_followup_queue()?;
        assert!(delivery.is_none() && next == version + 1);
        assert_eq!(remaining.len(), pending.len());
        assert_eq!(remaining[0].id, pending[0].id);
        assert!(remaining[0].next);
    }
    Ok(())
}

#[tokio::test]
async fn reconcile_accepted_input_requires_original_permit_and_settles_once() -> Result<()> {
    use actor_admission::InputAdmissionState::{Accepted, Dispatching, Settled, Unknown};
    use aw_agent_core::budget::{ChatBudget, ChatLimit, ChatScope, Period};
    use aw_agent_core::input_history::View;
    use aw_agent_core::{Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, Provider};
    use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
    use std::sync::Arc;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Failure {
        Refused,
        Budgeted,
        Scheduled,
        Timeout,
    }
    impl Provider for Failure {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                Err(match self {
                    Self::Refused | Self::Budgeted | Self::Scheduled => {
                        Error::BeforeDispatch("not sent")
                    }
                    Self::Timeout => Error::Timeout,
                })
            })
        }
    }

    #[derive(PartialEq, Eq)]
    enum Delivery {
        Native,
        Browser,
        Unwitnessed,
    }
    use Delivery::{Browser, Native, Unwitnessed};
    for (delivery, exact, state, failure) in [
        (Native, true, Dispatching, None),
        (Native, true, Settled, None),
        (Browser, true, Settled, None),
        (Native, true, Unknown, None),
        (Unwitnessed, true, Dispatching, None),
        (Native, false, Dispatching, None),
        (Native, true, Dispatching, Some(Failure::Refused)),
        (Native, true, Dispatching, Some(Failure::Budgeted)),
        (Native, true, Unknown, Some(Failure::Budgeted)),
        (Native, true, Settled, Some(Failure::Scheduled)),
        (Native, true, Dispatching, Some(Failure::Timeout)),
        (Unwitnessed, true, Dispatching, Some(Failure::Refused)),
        (Native, false, Dispatching, Some(Failure::Refused)),
    ] {
        let witnessed = delivery != Unwitnessed;
        let browser = delivery == Browser;
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let mut agent = if let Some(failure) = failure {
            let mut options = AgentOptions::new("fixture", "model");
            if matches!(failure, Failure::Budgeted | Failure::Scheduled) {
                store.install_chat_budgets(&[ChatBudget {
                    scope: ChatScope::Store,
                    id: None,
                    workspace: None,
                    default: false,
                    limit: ChatLimit::Attempts(1),
                    period: Period::Total,
                }])?;
            }
            if failure != Failure::Timeout {
                options.retry = aw_agent_core::PreDispatchRetryPolicy::new(1)?;
            }
            Agent::builder().model(Arc::new(failure), options).build()?
        } else {
            crate::input_history::tests::new_agent()?
        };
        let owner = agent.actor().clone();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let epoch = store
            .workspace_writer(&owner, None, &session.workspace_id)?
            .writer_epoch;
        let (mut view, handle) = store.activate(&owner, &session.id, &branch.id)?;
        if browser {
            publish_web(&handle, &reference, epoch, agent.default_identity()?, true).await?;
            view = handle.view()?;
        } else {
            publish(
                &store,
                &owner,
                &reference,
                epoch,
                &[("same", None), ("same", None), ("last", None)],
            )?;
        }
        if failure == Some(Failure::Scheduled) {
            handle.configure_next_retry(crate::RetryPolicy {
                mode: crate::RetryMode::Autonomous,
                initial_backoff_ms: 0,
                ..Default::default()
            })?;
        }
        agent.load_history(view.history, Some(Arc::new(handle.clone())))?;
        let mut pending = handle.input_activity()?.outstanding;
        let revised = state == Settled && failure.is_none();
        if revised {
            let id = &pending[2].request_id;
            let anchor = &pending[0].request_id;
            if browser {
                handle.move_web_followup(id, 1, anchor, 1, true)?;
                handle.edit_web_followup(id, 2, "edited before dispatch")?;
            } else {
                handle.move_pending_input(id, 1, epoch, anchor, 1, true)?;
                handle.edit_pending_input(id, 2, epoch, "edited before dispatch")?;
            }
            pending = handle.input_activity()?.outstanding;
        }
        let (controller, actor) = queue_receiver(&owner, &session.id, epoch)?;
        let (claimed, permit) = claim_for_driver(&store, &agent, &actor.to_string(), epoch)?;
        if browser {
            let delivery = handle.web_followup_queue()?.3.unwrap();
            assert_eq!(delivery.id, claimed.fact.request.request_id);
            assert_eq!(delivery.revision, claimed.fact.revision);
            assert!(!delivery.accepted && delivery.turn.is_none());
        }
        let input = claimed_input(&claimed.fact, &handle.branch()?);
        let controller = controller.with_input_sources(move |_, _| claimed.source.clone());
        store.actor_input_prepare(&owner, input.clone())?;
        controller.send(
            ActorMessage {
                id: input.message_id,
                source_sequence: input.message_id,
                from: actor,
                to: actor,
                kind: Kind::Input,
                turn: if exact {
                    TurnTarget::Exact(input.turn_id)
                } else {
                    TurnTarget::Auto
                },
                priority: input.priority,
                payload: claimed.payload.to_string(),
                content_type: ContentType::Text,
            },
            input.turn_id,
        )?;
        let (_, queue) = store.actor_queue_accept_input(&owner, None, &claimed.fact, &input)?;
        if browser {
            let delivery = handle.web_followup_queue()?.3.unwrap();
            assert!(delivery.accepted && delivery.turn.is_none());
        }
        let verify = |message: &ActorMessage, turn| {
            assert_eq!((message.id, turn), (input.message_id, input.turn_id));
            assert_eq!(
                hash_payload(message.payload.as_bytes()),
                input.payload_sha256
            );
            store.actor_input_transition(&owner, &input, Accepted, Dispatching)?;
            Ok(())
        };
        let run = controller.drive(&mut agent, None, &verify).run_next();
        let turn = if witnessed {
            permit.run(run).await?
        } else {
            // Identical original journal and result, but no Queue admission witness.
            drop(permit);
            run.await?
        }
        .unwrap()
        .into_record();
        assert_eq!(turn.can_advance_queue(), failure.is_none());
        if failure == Some(Failure::Refused) {
            assert_eq!(turn.invocations.len(), 2);
            assert!(turn
                .invocations
                .iter()
                .all(|i| i.outcome == "not_dispatched"));
        }
        if state != Dispatching {
            store.actor_input_transition(&owner, &input, Dispatching, state)?;
        }
        let id = &queue.request.request_id;
        let rev = queue.revision;
        if revised {
            assert_eq!(rev, 5);
            assert_eq!(turn.prompt, "edited before dispatch");
        }
        assert_eq!(
            handle
                .input_activity()?
                .accepted_executions
                .contains_key(id),
            witnessed
        );
        let close = |handle: &crate::SessionHandle, revision| {
            if browser {
                handle.reconcile_web_followup(id, revision)
            } else {
                handle.reconcile_accepted_input(id, revision, epoch)
            }
        };
        assert!(close(&handle, rev).is_err());
        drop(agent);
        drop(handle);
        lose_owner(store);

        let store = SessionStore::open(&temp.0)?;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        if state == Settled && failure.is_none() {
            let next = store.actor_queue_claim_next(
                &owner,
                &session.id,
                &branch.id,
                "local",
                "new_receiver",
                epoch,
            );
            assert!(matches!(
                next,
                Err(Error::Conflict("accepted queue item awaits settlement"))
            ));
            assert_eq!(&handle.input_activity()?.outstanding[1..], &pending[1..]);
        }
        let admission = || store.actor_input_fact(&owner, &session.id, &input.request_id);
        if browser {
            let (items, _, _, delivery) = handle.web_followup_queue()?;
            let delivery = delivery.unwrap();
            assert_eq!(&delivery.id, id);
            assert_eq!((delivery.revision, delivery.after), (rev, 1));
            assert!(delivery.accepted && delivery.turn == Some(turn.id));
            assert!(!delivery.draft_available);
            assert!(handle.recover_web_followup(id, rev).is_err());
            assert!(handle.retire_web_followup(id, rev).is_err());
            assert_eq!(items.len(), 2);
            assert!(items.iter().all(|item| !item.next && item.id != *id));
            assert!(matches!(
                handle.reconcile_accepted_input(id, rev, epoch),
                Err(Error::Denied(
                    "expected a single untargeted self-sent Followup"
                ))
            ));
        } else if revised {
            assert!(handle.reconcile_web_followup(id, rev).is_err());
        }
        let reconcile = || close(&handle, rev);
        if failure == Some(Failure::Scheduled) {
            assert!(reconcile().is_err());
            let wait = handle.pending_head_retry()?.unwrap();
            assert_eq!(wait.next_attempt, 2);
            assert_eq!(
                turn.error,
                Some(format!(
                    "{}; Store chat attempt budget exhausted",
                    Error::BeforeDispatch("not sent")
                ))
            );
            assert!(matches!(
                handle.claim_pending_retry(turn.id, "fixture", i64::MAX),
                Err(Error::Conflict(_))
            ));
            assert_eq!(handle.pending_head_retry()?, Some(wait));
            handle.stop_pending_retry(turn.id)?;
        }
        let receipts = || {
            db(store.connection()?.query_row(
                "SELECT r.id,r.final_node,a.id,i.metadata_json,(SELECT count(*) FROM run_events)
                 FROM runs r JOIN llm_attempts a ON a.run_id=r.id
                 JOIN invocation_receipts i ON i.run_id=r.id WHERE r.turn_id=?1",
                [turn.id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, u64>(4)?,
                    ))
                },
            ))
        };
        if witnessed && exact && failure == Some(Failure::Refused) {
            let op = store
                .recovery_hints(&owner, Some(&session.id))?
                .remove(0)
                .operation_id;
            assert!(matches!(
                handle.authorize_retry(&op),
                Err(Error::Conflict(_))
            ));
            assert!(handle.require_retry_fork_context(&op).is_err());
        }
        if witnessed && exact && state == Settled {
            let mut start = turn_start(&owner);
            start.turn_id = turn.id + 1;
            assert!(matches!(
                handle.begin(start.into()).await,
                Err(Error::Conflict(
                    "finalize the previous Queue delivery before advancing the Session"
                ))
            ));
        }
        let before = receipts()?;
        if failure == Some(Failure::Budgeted) {
            assert_eq!(
                turn.error.as_deref(),
                Some("Store chat attempt budget exhausted")
            );
        }
        if matches!(failure, Some(Failure::Budgeted | Failure::Scheduled)) {
            assert!(matches!(turn.invocations.as_slice(), [only]
                if only.ordinal == 1 && only.outcome == "not_dispatched" && only.meta.is_none()));
            // The second admission survived reopen, but its start transaction did not.
            assert_eq!(before.4, 5);
            assert!(db(store.connection()?.query_row(
                "SELECT kind='model_invocation_admitted' AND json_extract(payload,'$.admission.ordinal')=2
                    AND (SELECT count(*) FROM run_events WHERE run_id=?1 AND kind='invocation_started')=1
                    AND (SELECT count(*) FROM invocation_receipts WHERE run_id=?1)=1
                 FROM run_events WHERE run_id=?1 ORDER BY seq DESC LIMIT 1",
                [&before.0],
                |row| row.get::<_, bool>(0),
            ))?);
        }
        let revision = || {
            let c = store.connection()?;
            crate::agent_owner::revision(&c, queue.request.recipient())
        };
        let initial = revision()?;
        assert!(close(&handle, rev - 1).is_err());
        assert!(handle.reconcile_accepted_input(id, rev, epoch + 1).is_err());
        let eligible = witnessed && exact && state != Unknown && failure != Some(Failure::Timeout);
        if eligible {
            db(store.connection()?.execute_batch(
                "CREATE TEMP TRIGGER reject_settlement BEFORE INSERT ON audit WHEN NEW.action='actor.queue'
                 BEGIN SELECT RAISE(ABORT,'settlement refused'); END;",
            ))?;
        }
        assert!(reconcile().is_err());
        assert_eq!(admission()?.state, state);
        assert_eq!(store.actor_queue_fact(&owner, &session.id, id)?, queue);
        assert!(store
            .existing_local_secret_store()?
            .exists(&queue.payload_ref)?);
        assert_eq!(revision()?, initial);
        if !eligible {
            continue;
        }
        db(store
            .connection()?
            .execute_batch("DROP TRIGGER reject_settlement"))?;
        let reconciled = reconcile()?;
        assert_eq!(reconciled.turn, turn.id);
        assert!(reconcile().is_err());
        assert_eq!(revision()?, initial + 1);
        assert_eq!(receipts()?, before);
        assert_eq!(admission()?.state, Settled);
        let activity = handle.input_activity()?;
        assert_eq!(activity.outstanding, pending[1..]);
        assert_eq!(activity.recent[0].state, QueueState::Settled);
        let execution = activity.recent[0].execution.unwrap();
        assert_eq!(execution, reconciled);
        if !browser {
            let client = handle.inputs(epoch)?;
            let sent = client
                .receipt(if revised { "send-5" } else { "send-1" })
                .await?;
            let status = client.status(&sent).await?;
            assert_eq!(
                status,
                if revised {
                    inputs::Status::Superseded
                } else {
                    inputs::Status::Settled(execution)
                }
            );
        }
        if failure.is_some() {
            assert_eq!(execution.status, crate::TurnStatus::Failed);
            assert_eq!(execution.attachment, crate::TurnAttachment::Attached);
            assert!(!execution.provider_dispatch_unknown);
            assert!(handle.pending_retries(1)?.is_empty());
            let (history, sources) = handle.read_owned_input_history()?;
            assert_eq!(history.turns.len(), 1);
            assert_eq!(crate::json(&history.turns[0])?, crate::json(&turn)?);
            assert_eq!(
                sources.recall(&history.turns, View::UserMessages, 1),
                ["same"]
            );
            if failure == Some(Failure::Refused) {
                assert!(handle.interactive_retry_for_turn(turn.id)?.is_some());
            } else if failure == Some(Failure::Budgeted) {
                assert!(handle.interactive_retry_for_turn(turn.id)?.is_none());
            }
        }
        assert!(!store
            .existing_local_secret_store()?
            .exists(&queue.payload_ref)?);
        if browser {
            let (items, _, _, delivery) = handle.web_followup_queue()?;
            assert!(delivery.is_none() && items[0].next);
        }
        let c = store.connection()?;
        assert_eq!(
            actor_admission::events(&c, &session.id)?.len(),
            if browser { 8 } else { 4 }
        );
    }
    Ok(())
}

#[tokio::test]
async fn unwitnessed_sibling_run_still_consumes_the_claimed_turn() -> Result<()> {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let owner = PrincipalId::new("local")?;
    let (session, branch, agent) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    publish(&store, &owner, &agent, epoch, &[("unstarted", None)])?;
    let queue = store
        .actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch)?
        .unwrap()
        .fact;
    let sibling = store.fork(&owner, &session.id, "sibling", &branch.head)?;
    let (_, other) = store.activate(&owner, &session.id, &sibling.id)?;
    let start = turn_start(&owner);
    other.begin(start.clone().into()).await?;
    other.finish(completed(&start).into()).await?;
    drop(other);
    lose_owner(store);

    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let id = &queue.request.request_id;
    assert!(handle.input_activity()?.latest_run.is_none());
    assert!(handle
        .recover_unstarted_input(id, queue.revision, epoch)
        .is_err());
    assert_eq!(store.actor_queue_fact(&owner, &session.id, id)?, queue);
    Ok(())
}

#[tokio::test]
async fn missed_exact_turn_is_discard_only_at_the_displayed_revision() -> Result<()> {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let owner = PrincipalId::new("local")?;
    let (session, branch, agent) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let enqueue = |id: &str, branch: &str, message_id| {
        store.actor_queue_enqueue(
            &owner,
            ActorQueueRequest {
                request_id: id.into(),
                session_id: session.id.clone(),
                branch_id: branch.into(),
                recipient_site: "local".into(),
                sender: "r1g1a1g1".into(),
                message_id,
                writer_epoch: epoch,
                target: QueueTarget::Exact(session.next_turn),
                priority: 0,
            },
            "for Turn one only",
        )
    };
    let id = "exact";
    enqueue(id, &branch.id, 1)?;
    assert!(handle.discard_pending_input(id, 1, epoch).is_err());

    // A sibling can consume the Session-wide Turn without moving this branch.
    let sibling = store.fork(&owner, &session.id, "sibling", &branch.head)?;
    let (_, other) = store.activate(&owner, &session.id, &sibling.id)?;
    let scoped = enqueue("scoped", &sibling.id, 2)?;
    let start = turn_start(&owner);
    other.begin(start.clone().into()).await?;
    assert!(other.discard_pending_input("scoped", 1, epoch).is_err());
    other.finish(completed(&start).into()).await?;
    assert!(other.discard_pending_input(id, 1, epoch).is_err());
    store.actor_queue_bind_execution_scope(&owner, &session.id, "scoped", epoch, "/owner")?;
    assert!(other.discard_pending_input("scoped", 1, epoch).is_err());
    assert_eq!(
        store.actor_queue_fact(&owner, &session.id, "scoped")?,
        scoped
    );

    publish(&store, &owner, &agent, epoch, &[("next", None)])?;
    let claim = || {
        store.actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch)
    };
    assert!(matches!(
        claim(),
        Err(Error::Conflict(
            "stale explicit Turn needs pending queue deletion"
        ))
    ));
    let edited = store.actor_queue_update(&owner, &session.id, id, epoch, 1, "revised", -1)?;
    assert!(handle.discard_pending_input(id, 1, epoch).is_err());
    assert!(handle.discard_pending_input(id, 2, epoch + 1).is_err());
    assert!(handle.pull_pending_input(id, 2, epoch).is_err());
    assert!(handle.edit_pending_input(id, 2, epoch, "no").is_err());
    assert!(handle.pending_followup_revision(id, 2).is_err());
    assert_eq!(store.actor_queue_fact(&owner, &session.id, id)?, edited);
    handle.discard_pending_input(id, 2, epoch)?;
    let retired = store.actor_queue_fact(&owner, &session.id, id)?;
    assert_eq!((retired.state, retired.revision), (QueueState::Deleted, 3));
    assert!(!store
        .existing_local_secret_store()?
        .exists(&edited.payload_ref)?);
    assert_eq!(claim()?.unwrap().payload.as_str(), "next");
    Ok(())
}

#[tokio::test]
async fn turn_bound_followup_is_not_an_editor_input_or_move_anchor() -> Result<()> {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let owner = PrincipalId::new("local")?;
    let (session, branch, agent) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let start = turn_start(&owner);
    handle.begin(start.clone().into()).await?;
    handle.finish(completed(&start).into()).await?;
    publish(
        &store,
        &owner,
        &agent,
        epoch,
        &[("native", None), ("browser", Some(1))],
    )?;
    let items = handle.input_activity()?.outstanding;
    let native = &items[0].request_id;
    let browser = &items[1].request_id;
    assert!(handle.edit_pending_input(browser, 1, epoch, "no").is_err());
    assert!(handle.pull_pending_input(browser, 1, epoch).is_err());
    assert!(handle.discard_pending_input(browser, 1, epoch).is_err());
    assert!(handle.pending_followup_revision(browser, 1).is_err());
    assert!(handle
        .move_pending_input(browser, 1, epoch, native, 1, false)
        .is_err());
    assert!(handle
        .move_pending_input(native, 1, epoch, browser, 1, false)
        .is_err());
    // Private browser admission changes notify owner views, not a Queue claim.
    let (_, _, revision, _) = handle.web_followup_queue()?;
    let changes = store.event_wake_receiver();
    handle.set_web_admission(crate::AgentAdmission::Held, revision)?;
    assert!(changes.has_changed().unwrap());
    let (_, held, revision, _) = handle.web_followup_queue()?;
    assert_eq!(held, crate::AgentAdmission::Held);
    handle.set_web_admission(crate::AgentAdmission::Open, revision)?;
    assert_eq!(handle.input_activity()?.outstanding, items);
    assert_eq!(handle.pull_pending_input(native, 1, epoch)?, "native");

    let claimed = store
        .actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch)?
        .unwrap();
    assert_eq!(&claimed.fact.request.request_id, browser);
    assert_eq!(claimed.payload.as_str(), "browser");
    assert_eq!(claimed.source.origin(), Origin::Human);
    assert_eq!(claimed.source.tags(), ["private:test"]);
    drop(handle);
    lose_owner(store);

    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    assert!(handle.web_followup_queue()?.3.is_none());
    assert!(handle
        .recover_web_followup(browser, claimed.fact.revision)
        .is_err());
    assert!(handle
        .retire_web_followup(browser, claimed.fact.revision)
        .is_err());
    assert!(handle
        .recover_unstarted_input(browser, claimed.fact.revision, epoch)
        .is_err());
    Ok(())
}

#[test]
fn pull_requires_real_self_send_and_committed_retirement_before_disclosure() -> Result<()> {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let owner = PrincipalId::new("local")?;
    let (session, branch, agent) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let body = "\t  /literal α\n\ntrailing spaces  \n";
    publish(&store, &owner, &agent, epoch, &[(body, None)])?;
    let id = handle.input_activity()?.outstanding.remove(0).request_id;
    let first = store.actor_queue_fact(&owner, &session.id, &id)?;
    let impostor = format!("hi_{}", "0".repeat(64));
    store.actor_queue_enqueue_minted(
        &owner,
        ActorQueueRequest {
            request_id: impostor.clone(),
            message_id: 0,
            ..first.request.clone()
        },
        "not an authorized publication",
    )?;
    assert!(handle.pull_pending_input(&impostor, 1, epoch).is_err());
    assert!(handle
        .edit_pending_input(&impostor, 1, epoch, "changed")
        .is_err());
    assert!(handle
        .move_pending_input(&id, 1, epoch, &impostor, 1, false)
        .is_err());
    assert!(handle.discard_pending_input(&impostor, 1, epoch).is_err());
    store.actor_queue_delete(&owner, &session.id, &impostor, epoch)?;
    assert!(handle.pull_pending_input(&id, 2, epoch).is_err());
    let sibling = store.fork(&owner, &session.id, "sibling", &branch.head)?;
    let (_, other) = store.activate(&owner, &session.id, &sibling.id)?;
    assert!(other.pull_pending_input(&id, 1, epoch).is_err());

    db(store.connection()?.execute_batch(
        "CREATE TEMP TRIGGER reject_pull BEFORE INSERT ON audit WHEN NEW.action='actor.queue'
         BEGIN SELECT RAISE(ABORT,'retirement refused'); END;",
    ))?;
    assert!(handle.pull_pending_input(&id, 1, epoch).is_err());
    db(store
        .connection()?
        .execute_batch("DROP TRIGGER reject_pull"))?;
    assert_eq!(store.actor_queue_fact(&owner, &session.id, &id)?, first);
    assert!(store.agent_inputs_list(&owner, &agent)?.items.is_empty());
    // Lose the return value immediately after the owner commits.
    drop(handle.pull_pending_input(&id, 1, epoch)?);
    drop(handle);
    drop(other);
    drop(store);
    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    store.actor_reclaim_retired_custody(&owner, &session.id, epoch, 128)?;
    assert_eq!(handle.saved_input_draft(&id, 1, epoch)?, body);
    assert!(handle.saved_input_draft(&id, 2, epoch).is_err());
    assert!(handle.saved_input_draft(&id, 1, epoch + 1).is_err());
    let plan = store.agent_inputs_list(&owner, &agent)?;
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].text, body);
    let deleted = store.actor_queue_fact(&owner, &session.id, &id)?;
    assert_eq!((deleted.state, deleted.revision), (QueueState::Deleted, 2));
    assert!(deleted.claim.is_none());
    assert!(!store
        .existing_local_secret_store()?
        .exists(&first.payload_ref)?);
    assert!(handle.pull_pending_input(&id, 1, epoch).is_err());
    assert!(handle.input_activity()?.outstanding.is_empty());
    assert!(store
        .actor_queue_claim_next(&owner, &session.id, &branch.id, "local", "receiver", epoch,)?
        .is_none());
    Ok(())
}

#[tokio::test]
async fn keyed_pull_reopens_one_draft_without_reselecting_or_overwriting() -> Result<()> {
    use aw_agent_core::Input;
    use inputs::Placement;
    let temp = PrivateTemp::new();
    let owner = PrincipalId::new("local")?;
    let (session, branch, epoch, first) = {
        let store = SessionStore::open(&temp.0)?;
        let (session, branch, _) = create(&store, &owner, &temp.0);
        let epoch = store
            .workspace_writer(&owner, None, &session.workspace_id)?
            .writer_epoch;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        let client = handle.inputs(epoch)?;
        let empty = client.list().await?;
        let first = client.enqueue(Input::follow_up("one"), "one").await?;
        let second = client.enqueue(Input::follow_up("two"), "two").await?;
        assert!(client.pull_next(&empty, "empty").await.is_err());
        assert!(client.pulled_draft("empty").await?.is_none());
        let queue = client.list().await?;
        let saved = client.pull_next(&queue, "pull").await?;
        assert_eq!(client.pull_next(&queue, "pull").await?.id(), saved.id());
        assert!(client.pull_keyed(&first, "pull").await.is_err());
        assert!(client.pull_keyed(&second, "pull").await.is_err());
        assert!(client
            .stage(Input::follow_up("collision"), "pull")
            .await
            .is_err());
        (session, branch, epoch, first.id().to_owned())
    };
    let store = SessionStore::open(&temp.0)?;
    let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let client = handle.inputs(epoch)?;
    let saved = client.pulled_draft("pull").await?.unwrap();
    assert_eq!(client.read(&saved).await?.into_text()?.1, "one");
    assert_eq!(handle.saved_input_draft(&first, 1, epoch)?, "one");
    let next = client.list().await?;
    assert_eq!(next.pending().len(), 1);
    assert!(client.pull_next(&next, "pull").await.is_err());
    let staged = client
        .stage_at(
            Input::follow_up("before"),
            Placement::Before(&saved),
            "stage",
        )
        .await?;
    assert!(client.pulled_draft("stage").await.is_err());
    assert!(client
        .move_draft(&saved, Placement::Before(&staged), "stale")
        .await
        .is_err());
    let drafts = client.drafts().await?;
    assert_eq!(drafts[0].id(), staged.id());
    let moved = client
        .move_draft(&drafts[0], Placement::After(&drafts[1]), "move")
        .await?;
    assert_eq!(client.drafts().await?[1].id(), staged.id());
    assert!(client
        .set_intent(&moved, AgentInputIntent::Steer { turn: 1 }, "steer")
        .await
        .is_err());
    client.remove_draft(&moved, "remove").await?;
    client.remove_draft(&moved, "remove").await?;
    let draft = &client.drafts().await?[0];
    let mut late = client.dictate(draft, 0..0).await?;
    late.transcript.confirm(0, "late")?;
    let mut voice = client.dictate(draft, 0..3).await?;
    voice.transcript.partial(0, "cha")?;
    voice.transcript.partial(0, "change")?;
    assert_eq!(voice.transcript.caption(), "change");
    voice.transcript.confirm(0, "change")?;
    voice.transcript.confirm(0, "change")?;
    voice.transcript.confirm(1, "d")?;
    let edited = voice.save("edit").await?;
    assert!(late.save("late").await.is_err());
    let mut cut = client.dictate(&edited, 0..0).await?;
    cut.transcript.partial(0, "partial")?;
    assert!(cut.save("cut").await.is_err());
    let original = client.pulled_draft("pull").await?.unwrap();
    assert_eq!(original.id(), edited.id());
    assert!(client.read(&original).await.is_err());
    assert_eq!(client.read(&edited).await?.into_text()?.1, "changed");
    assert_eq!(client.list().await?.pending().len(), 1);
    Ok(())
}

#[tokio::test]
async fn attached_inputs_follow_content_not_position_and_detach_without_dispatch() -> Result<()> {
    use aw_agent_core::{CancellationToken, Input, SessionJournal};
    use inputs::{Next, Status};
    use std::future::IntoFuture;
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let agent = crate::input_history::tests::new_agent()?;
    let owner = agent.actor().clone();
    let (session, branch, _) = create(&store, &owner, &temp.0);
    let epoch = store
        .workspace_writer(&owner, None, &session.workspace_id)?
        .writer_epoch;
    let (view, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let (controller, _) = queue_receiver(&owner, &session.id, epoch)?;
    let selection = agent.default_selection()?;
    let mut session = controller
        .attach(
            agent,
            SessionJournal::Recorded(view.history, std::sync::Arc::new(handle.clone())),
            |_, _| Ok(()),
        )?
        .with_inputs(handle.clone())?;
    let client = session.inputs();
    let run = session.turn(&selection).run_next();
    let draft = client.stage(Input::follow_up("first"), "stage").await?;
    let mut working = client.read(&draft).await?;
    working.replace_text(0, 0..5, "revisé")?;
    assert!(working.replace_text(0, 6..7, "d").is_err());
    working.replace_text(0, 5..7, "ed")?;
    let revised = client.edit(&draft, working, "edit").await?;
    assert!(client.enqueue_draft(&draft, "stale").await.is_err());
    let a = client.enqueue_draft(&revised, "first").await?;
    let b = client.enqueue(Input::follow_up("second"), "second").await?;
    assert_eq!(
        b.id(),
        client
            .enqueue(Input::follow_up("second"), "second")
            .await?
            .id()
    );
    assert!(client
        .enqueue(Input::follow_up("changed"), "second")
        .await
        .is_err());
    let moved = client.move_before(&b, &a).await?;
    assert!(client.read_pending(&b).await.is_err());
    assert_eq!(client.read_pending(&moved).await?.into_text()?.1, "second");
    assert!(client.pull_head(&a).await.is_err());
    let queue = client.list().await?;
    assert_eq!(queue.pending().len(), 2);
    assert!(matches!(queue.next(),Next::Ready(next) if next.id()==b.id()));
    assert_eq!(client.status_keyed("second").await?, Status::Pending);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        client.wait_keyed("second").cancel_on(&cancel).await,
        Err(Error::Cancelled)
    ));
    let (status, replacement) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::try_join!(
            client.wait_keyed("second").into_future(),
            client.replace(&moved, Input::follow_up("second"))
        )
    })
    .await
    .expect("Input observation stalled")?;
    assert_eq!(status, Status::Superseded);
    assert_eq!(
        client.status(&client.receipt("second").await?).await?,
        Status::Superseded
    );
    assert_eq!(client.status(&replacement).await?, Status::Pending);
    use inputs::Edit;
    client
        .hold(&queue)
        .await
        .expect_err("replacement changed the Agent revision");
    client.hold(&client.list().await?).await?;
    let held = client.list().await?;
    assert!(held.held() && matches!(held.next(), Next::Blocked));
    assert_eq!(client.wait(&a).await?, Status::Held);
    assert!(client
        .edit_queue(vec![Edit::Remove(a.clone()), Edit::Remove(moved.clone())])
        .await
        .is_err());
    assert_eq!(client.status(&a).await?, Status::Held);
    client.resume(&held).await?;
    assert!(client.remove(&moved).await.is_err());
    let saved = client.pull_head(&replacement).await?;
    assert_eq!(client.read(&saved).await?.into_text()?.1, "second");
    assert_eq!(client.pull_head(&replacement).await?.id(), saved.id());
    assert_eq!(client.wait(&replacement).await?, Status::Withdrawn);
    assert!(client.read_pending(&replacement).await.is_err());
    assert_eq!(client.list().await?.pending()[0].id(), a.id());
    assert!(run.await?.is_none()); // no hidden handoff into the live mailbox
    drop(session);
    assert!(client.status(&a).await.is_err());
    let reader = handle.inputs(epoch)?;
    assert!(reader.remove(&a).await.is_err());
    assert!(reader.read_pending(&a).await.is_err());
    let recovered = reader.receipt("first").await?;
    assert_eq!(reader.status_keyed("first").await?, Status::Pending);
    let later = reader.enqueue(Input::follow_up("later"), "later").await?;
    let changed = reader
        .edit_queue(vec![
            Edit::Replace(later.clone(), Input::follow_up("new")),
            Edit::Remove(recovered.clone()),
        ])
        .await?;
    assert_eq!(changed.len(), 1);
    assert_eq!(reader.status(&later).await?, Status::Superseded);
    assert_eq!(reader.status(&changed[0]).await?, Status::Pending);
    assert_eq!(reader.status(&recovered).await?, Status::Withdrawn);
    Ok(())
}

#[tokio::test]
async fn review_original_local_ask_without_borrowing_or_replaying_the_agent() -> Result<()> {
    use crate::{
        approvals::{Action, Receipt},
        PolicyAdmissionRequest,
    };
    use aw_agent_core::{
        ApprovalDecision::{ApproveOnce, Deny},
        CancellationToken, SessionJournal, ToolCall,
    };
    use aw_policy::{Decision, PolicyDecision, Strategy};
    use std::sync::Arc;
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0)?;
    let agent = crate::input_history::tests::new_agent()?;
    let owner = agent.actor().clone();
    let (parent, main, origin) = create(&store, &owner, &temp.0);
    let context = crate::AgentCreateContext {
        current_project_ref: store.agent_get(&owner, &origin)?.project_ref,
        current_agent_ref: Some(origin.clone()),
        binding: parent.binding,
        auto_sandbox_ref: None,
        request_id: None,
        execution_site: "local".into(),
    };
    let child =
        store.host_agent_create(&owner, &origin, "reviewer", &context, Default::default())?;
    let binding = store.agent_execution_binding(&owner, &child.canonical_ref)?;
    let (session, branch) = {
        let c = store.connection()?;
        (
            crate::session_in(&c, binding.session_id())?,
            crate::branch_in(&c, binding.session_id(), binding.branch_id())?,
        )
    };
    let (_, root) = store.activate(&owner, &parent.id, &main.id)?;
    let (view, handle) = store.activate(&owner, &session.id, &branch.id)?;
    let (subject, writer_epoch) =
        store.policy_admission_context(&owner, &session.id, &branch.id)?;
    let (controller, _) = queue_receiver(&owner, &session.id, writer_epoch)?;
    let selection = agent.default_selection()?;
    let reviews = handle.reviews(writer_epoch)?;
    let mut bound = controller
        .attach(
            agent,
            SessionJournal::Recorded(view.history, Arc::new(handle.clone())),
            |_, _| Ok(()),
        )?
        .with_approvals(reviews.clone())?
        .with_inputs(handle.clone())?;
    let parent = root.reviews(writer_epoch)?.approvals();
    let approvals = parent
        .clone()
        .with_child("reviewer".parse().unwrap(), bound.approvals())?;
    let run = bound.turn(&selection).run_next();
    let start = turn_start(&owner);
    handle.begin(start.clone().into()).await?;
    let action = |id: &str, path: &str| {
        Action::new(
            ToolCall {
                id: id.into(),
                name: "write".into(),
                arguments: serde_json::json!({"path":path,"content":"ok"}),
            },
            "Replace the selected file",
        )
    };
    let ask = |id: &str| -> Result<_> {
        let display = action(id, "report")?;
        let claim = store.policy_admission_claim(PolicyAdmissionRequest {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            writer_epoch,
            turn_id: start.turn_id,
            call_id: id.into(),
            canonical_target: "/d:0/i:0/p:0/a:0/t:1/j:report".into(),
            request_sha256: display.request_sha256()?,
            subject: subject.clone(),
            policy_revision_sha256: "a".repeat(64),
            authority_sha256: "b".repeat(64),
            candidate_local: true,
            candidate_delegate_agent: false,
            guardian_required: false,
            guardian_identity: None,
            guardian_site: None,
            approval_scope: Some("local.once".into()),
            authorized_approvers: vec![owner.as_str().into()],
            approval_expires_at: Some(crate::now() + 60_000_000),
        })?;
        let waiting = store.policy_admission_record_decision(
            &session.id,
            &claim.id,
            PolicyDecision {
                decision: Decision::Ask,
                route: Some(Strategy::Local),
                revision: 1,
                approval_scope: Some("local.once"),
                narrow_ref: None,
            },
            &"c".repeat(64),
        )?;
        Ok((waiting, display))
    };
    let (original, display) = ask("first")?;
    let stop = CancellationToken::new();
    assert!(reviews
        .present(
            original.clone(),
            action("first", "other")?,
            &stop,
            || Ok(())
        )
        .await
        .is_err());
    let first = reviews
        .present(original.clone(), display, &stop, || Ok(()))
        .await?;
    let (declined, display) = ask("second")?;
    let second = reviews
        .present(declined.clone(), display, &stop, || Ok(()))
        .await?;
    let (closed, display) = ask("third")?;
    let third = reviews.present(closed, display, &stop, || Ok(())).await?;
    let page = approvals.pending().await?;
    let [a, b, c] = page.items() else {
        panic!("three original Asks")
    };
    assert_eq!(a.path()[0].as_str(), "reviewer");
    assert!(parent.receipt(a).await.is_err());
    assert_eq!(a.call().arguments["path"], "report");
    assert!(approvals
        .decide(a, ApproveOnce, b.decision_key())
        .await
        .is_err());
    assert!(handle
        .reviews(writer_epoch)?
        .approvals()
        .decide(a, ApproveOnce, a.decision_key())
        .await
        .is_err());
    drop(third);
    assert!(approvals
        .decide(c, ApproveOnce, c.decision_key())
        .await
        .is_err());
    let (vote, seen) = tokio::join!(
        approvals.decide(a, ApproveOnce, a.decision_key()),
        first.wait()
    );
    assert_eq!(vote?, Receipt::Approved);
    assert_eq!(seen?, Receipt::Approved);
    assert!(approvals.decide(a, Deny, a.decision_key()).await.is_err());
    assert_eq!(approvals.pending().await?.items().len(), 1);
    assert_eq!(
        approvals.decide(b, Deny, b.decision_key()).await?,
        Receipt::Denied
    );
    assert_eq!(second.wait().await?, Receipt::Denied);
    assert!(store
        .policy_admission_consume_approval_once(&declined, &"b".repeat(64))
        .is_err());
    store.policy_admission_consume_approval_once(&original, &"b".repeat(64))?;
    assert_eq!(approvals.receipt(a).await?, Receipt::Consumed);
    assert_eq!(
        approvals.decide(a, ApproveOnce, a.decision_key()).await?,
        Receipt::Consumed
    );
    assert!(store
        .policy_admission_consume_approval_once(&original, &"b".repeat(64))
        .is_err());
    assert!(approvals.pending().await?.items().is_empty());
    handle.finish(completed(&start).into()).await?;
    drop(run);
    drop(bound);
    assert!(approvals.pending().await.is_err());
    Ok(())
}
