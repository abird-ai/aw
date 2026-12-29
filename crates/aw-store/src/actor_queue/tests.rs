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
        let send = send.with_followup_source(source.clone());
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

#[test]
fn lost_owner_inspects_only_exact_pre_dispatch_admissions_once() -> Result<()> {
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
        if ambiguous {
            continue;
        }
        db(store
            .connection()?
            .execute_batch("DROP TRIGGER reject_inspection"))?;
        assert_eq!(handle.recover_unstarted_input(id, rev, epoch)?, text);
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
    let controller = aw_agent_core::control::AgentSessionController::new(
        Arc::new(Mutex::new(runtime)),
        owner.clone(),
        actor,
        writer,
    )?;
    Ok((controller, actor))
}

#[tokio::test]
async fn reconcile_accepted_input_requires_original_permit_and_settles_once() -> Result<()> {
    use actor_admission::InputAdmissionState::{Accepted, Dispatching, Settled, Unknown};
    use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
    use std::sync::Arc;

    for (witnessed, exact, state) in [
        (true, true, Dispatching),
        (true, true, Settled),
        (true, true, Unknown),
        (false, true, Dispatching),
        (true, false, Dispatching),
    ] {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let mut agent = crate::input_history::tests::new_agent()?;
        let owner = agent.actor().clone();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let epoch = store
            .workspace_writer(&owner, None, &session.workspace_id)?
            .writer_epoch;
        let (view, handle) = store.activate(&owner, &session.id, &branch.id)?;
        agent.load_history(view.history, Some(Arc::new(handle.clone())))?;
        publish(
            &store,
            &owner,
            &reference,
            epoch,
            &[("same", None), ("same", None)],
        )?;
        let pending = handle.input_activity()?.outstanding;
        let (controller, actor) = queue_receiver(&owner, &session.id, epoch)?;
        let receiver = actor.to_string();
        let QueueAdmission::Claimed((claimed, permit)) = store
            .actor_queue_claim_selected_for_driver(
                &agent,
                &agent.journal_scope()?.unwrap(),
                "local",
                &receiver,
                epoch,
                None,
                &agent.default_identity()?,
                QueueDriverInput::Next,
            )?
        else {
            panic!("expected original Queue reservation");
        };
        let input = claimed_input(&claimed.fact, &branch);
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
        let verify = |message: &ActorMessage, turn| {
            assert_eq!((message.id, turn), (input.message_id, input.turn_id));
            assert_eq!(
                hash_payload(message.payload.as_bytes()),
                input.payload_sha256
            );
            store.actor_input_transition(&owner, &input, Accepted, Dispatching)?;
            Ok(())
        };
        let run = controller.run_once_verified(&mut agent, &verify, |_| Ok(()));
        let turn = if witnessed {
            permit.run(run).await?
        } else {
            // Identical original journal and answer, but no Queue admission witness.
            drop(permit);
            run.await?
        }
        .unwrap();
        assert!(turn.can_advance_queue());
        if state != Dispatching {
            store.actor_input_transition(&owner, &input, Dispatching, state)?;
        }
        let id = &queue.request.request_id;
        let rev = queue.revision;
        assert_eq!(
            handle
                .input_activity()?
                .accepted_executions
                .contains_key(id),
            witnessed
        );
        assert!(handle.reconcile_accepted_input(id, rev, epoch).is_err());
        drop(agent);
        drop(handle);
        lose_owner(store);

        let store = SessionStore::open(&temp.0)?;
        let (_, handle) = store.activate(&owner, &session.id, &branch.id)?;
        let admission = || store.actor_input_fact(&owner, &session.id, &input.request_id);
        let reconcile = || handle.reconcile_accepted_input(id, rev, epoch);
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
                        row.get::<_, String>(3)?,
                        row.get::<_, u64>(4)?,
                    ))
                },
            ))
        };
        let before = receipts()?;
        let revision = || {
            let c = store.connection()?;
            crate::agent_owner::revision(&c, queue.request.recipient())
        };
        let initial = revision()?;
        assert!(handle.reconcile_accepted_input(id, rev - 1, epoch).is_err());
        assert!(handle.reconcile_accepted_input(id, rev, epoch + 1).is_err());
        let eligible = witnessed && exact && state != Unknown;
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
        assert_eq!(reconcile()?, turn.id);
        assert!(reconcile().is_err());
        assert_eq!(revision()?, initial + 1);
        assert_eq!(receipts()?, before);
        assert_eq!(admission()?.state, Settled);
        let activity = handle.input_activity()?;
        assert_eq!(activity.outstanding, pending[1..]);
        assert_eq!(activity.recent[0].state, QueueState::Settled);
        assert_eq!(activity.recent[0].execution.unwrap().turn, turn.id);
        assert!(!store
            .existing_local_secret_store()?
            .exists(&queue.payload_ref)?);
        let c = store.connection()?;
        assert_eq!(actor_admission::events(&c, &session.id)?.len(), 4);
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
    other.begin(start.clone()).await?;
    other.finish(completed(&start)).await?;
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
    other.begin(start.clone()).await?;
    assert!(other.discard_pending_input("scoped", 1, epoch).is_err());
    other.finish(completed(&start)).await?;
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
    handle.begin(start.clone()).await?;
    handle.finish(completed(&start)).await?;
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
    assert_eq!(handle.pull_pending_input(&id, 1, epoch)?, body);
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
