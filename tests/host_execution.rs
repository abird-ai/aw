//! Direct host execution through the real Store, Router and original Actor owner.
#![cfg(all(feature = "durable", unix))]

use aw::{actor_owner, agent_jobs};
use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, CancellationToken, Error, ModelCall, ModelFuture,
    ModelOutput, PrincipalId, Provider, Result,
};
use aw_host::{
    service::{
        AgentCreateConfig, AgentCreateRequest, AgentInputAdd, AgentInputIntent, InputRuntime,
    },
    CallContext, Service,
};
use aw_store::{
    ActorControlAction, ActorControlAdmission, ActorControlState, AgentCancelStart,
    HostControlStart, HostOperationReceipt, QueueState, SessionBinding, SessionStore,
};
use aw_store_api::SessionBackend as _;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Notify;

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct BlockingProvider {
    entered: Arc<Notify>,
    calls: Arc<AtomicUsize>,
}

impl Provider for BlockingProvider {
    fn invoke<'a>(&'a self, call: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        Box::pin(async move {
            assert!(messages
                .iter()
                .any(|message| message.role == aw_agent_core::Role::System
                    && message.content.contains("Use the child's instructions.")));
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.entered.notify_one();
            std::future::pending().await
        })
    }
}

struct FailingWake {
    router: Arc<agent_jobs::Router>,
    lookups: AtomicUsize,
    wakes: AtomicUsize,
    stop_on_lookup: CancellationToken,
    stop_on_wake: CancellationToken,
    simultaneous_lookups: Option<std::sync::Barrier>,
}

impl InputRuntime for FailingWake {
    type Owner = actor_owner::Service;

    fn owner(&self, canonical_ref: &str) -> Result<Self::Owner> {
        self.lookups.fetch_add(1, Ordering::SeqCst);
        if let Some(prepared) = &self.simultaneous_lookups {
            prepared.wait();
        }
        self.stop_on_lookup.cancel();
        InputRuntime::owner(self.router.as_ref(), canonical_ref)
    }

    fn wake(&self, _: &str) -> Result<()> {
        self.wakes.fetch_add(1, Ordering::SeqCst);
        self.stop_on_wake.cancel();
        Err(Error::Conflict(
            "fixture wake failed after durable acceptance",
        ))
    }
}

#[tokio::test]
async fn direct_send_and_exact_cancel_keep_original_custody_and_replay() {
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-host-execution-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let origin = PrincipalId::new("local").unwrap();
    let session_binding = SessionBinding {
        working_directory: temp.0.clone(),
        tool_root: temp.0.clone(),
        system_prompt: "system".into(),
        profile_hint: "fixture".into(),
        model_hint: "model".into(),
        destination_fingerprint: "0".repeat(64),
    };
    let (parent, root) = store
        .create(&origin, "parent", session_binding.clone())
        .unwrap();
    let binding = store.agent_binding(&origin, &parent.id, &root.id).unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let parent_ref = format!("{project}/a:{}", binding.agent_handle);
    let service = Service::from_store(store.clone());
    let parent_context = CallContext::from_trusted_host(&origin, &parent_ref, &project).unwrap();
    let caller =
        aw_store::stable_user_principal(&store.current_user(&origin).unwrap().user_id).unwrap();
    let publish = |actor: &PrincipalId| {
        service.agents().publish_keyed(
            &parent_context,
            "fresh-child",
            AgentCreateRequest::default(),
            AgentCreateConfig {
                binding: &session_binding,
                execution_site: "local",
            },
            actor,
        )
    };
    assert!(matches!(publish(&origin), Err(Error::Denied(_))));
    assert!(service
        .operations()
        .get(&parent_context, "fresh-child")
        .unwrap()
        .is_none());
    // One request spans keyed publication and activation. Stop at activation:
    // the already-published child and factual return must survive.
    struct Activated<'a>(&'a PrincipalId, &'a CancellationToken);
    impl aw_host::service::AgentActivator for Activated<'_> {
        fn actor(&self) -> &PrincipalId {
            self.0
        }
        fn activate(&self, _: &str) -> Result<()> {
            self.1.cancel();
            Ok(())
        }
    }
    let stop = CancellationToken::new();
    let credits = tokio::sync::Semaphore::new(1);
    let charge = || {
        credits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("call budget exhausted"))
    };
    let request = parent_context.for_request(
        &stop,
        tokio::time::Instant::now() + Duration::from_secs(30),
        &charge,
    );
    let child = service
        .agents()
        .create_keyed(
            request,
            "fresh-child",
            AgentCreateRequest::default(),
            AgentCreateConfig {
                binding: &session_binding,
                execution_site: "local",
            },
            &Activated(&caller, &stop),
        )
        .unwrap();
    assert!(stop.is_cancelled());
    assert_eq!(credits.available_permits(), 0);
    let canonical = child.canonical_ref;
    assert_ne!(canonical, parent_ref);
    assert_eq!(
        child.sandbox_ref,
        service
            .agents()
            .get(&parent_context, ".")
            .unwrap()
            .sandbox_ref
    );
    let context = CallContext::from_trusted_host(&caller, &canonical, &project).unwrap();
    let execution = store.agent_execution_binding(&caller, &canonical).unwrap();
    let (session, branch) = (execution.session_id(), execution.branch_id());

    let entered = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut agent = Agent::builder()
        .model(
            Arc::new(BlockingProvider {
                entered: entered.clone(),
                calls: calls.clone(),
            }),
            AgentOptions::new("fixture", "model"),
        )
        .account(
            AccountDescriptor::personal("fixture", caller.clone(), "local", ["model".into()]),
            caller.clone(),
            "local",
        )
        .build()
        .unwrap();
    let (view, journal) = store.activate(&caller, session, branch).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent.bind_execution_owner(execution.clone()).unwrap();

    // Attest the fixed native loop and this receiver's actual account and toolset.
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
    };
    let [context_root, strategy, route, toolset] = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.embedded".into(),
        id: "original".into(),
        revision: "v1".into(),
        contract_version: 1,
    });
    let definition = HarnessDefinition {
        definition_schema: 1,
        tools: None,
        name: "fresh child".into(),
        instructions: vec!["Use the child's instructions.".into()],
        components: [&context_root, &strategy, &route, &toolset]
            .map(|component| ComponentBinding {
                component: component.clone(),
                dependencies: vec![],
            })
            .into(),
        context: context_root,
        strategy,
        route,
        toolset,
        limits: HarnessLimits {
            max_model_rounds: 1,
            max_tool_calls: 0,
            // The original Actor owner supplies a 64-child, depth-8 envelope.
            max_children: 64,
            max_depth: 8,
            max_output_bytes: 256,
        },
        hooks: None,
        settings: Default::default(),
    };
    let installed = aw_host::FrozenComponents::new(
        definition.components.clone(),
        (
            agent
                .provider_accounts()
                .select(&caller, "fixture", "model")
                .unwrap(),
            agent.tool_binding_authority().select_tools(&[]).unwrap(),
        ),
    )
    .unwrap();
    let prepared = installed
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let candidate = service
        .harnesses()
        .prepare(&parent_context, "child-instructions", definition)
        .unwrap();
    // Native adoption checks its candidate and binding inside one admission.
    let admission_count = AtomicUsize::new(0);
    let charge_binding = || {
        admission_count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    };
    let binding_stop = CancellationToken::new();
    let binding_call = context.for_request(
        &binding_stop,
        tokio::time::Instant::now() + Duration::from_secs(30),
        &charge_binding,
    );
    let pin = service
        .harnesses()
        .bind_native(
            binding_call,
            &canonical,
            candidate.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();
    assert_eq!(admission_count.load(Ordering::SeqCst), 1);
    binding_stop.cancel();
    assert!(matches!(
        service.harnesses().binding(binding_call, &canonical),
        Err(Error::Cancelled)
    ));
    assert_eq!(
        service
            .harnesses()
            .binding(&context, &canonical)
            .unwrap()
            .as_ref(),
        Some(&pin)
    );
    let owner =
        actor_owner::Service::attach_for_agent(store.clone(), session, branch, &agent).unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let mut runtime = FailingWake {
        router: router.clone(),
        lookups: AtomicUsize::new(0),
        wakes: AtomicUsize::new(0),
        stop_on_lookup: CancellationToken::new(),
        stop_on_wake: CancellationToken::new(),
        simultaneous_lookups: None,
    };
    assert!(owner.queue_list().unwrap().is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let agents = service.agents();
    let jobs = service.jobs();
    let inputs = service.inputs(&runtime);
    let draft = inputs
        .add(
            &context,
            "draft-kept",
            ".",
            &[AgentInputAdd {
                text: "leave this staged draft unchanged".into(),
                intent: AgentInputIntent::Followup { after: None },
                before: None,
                after: None,
            }],
            None,
        )
        .unwrap();
    let send_rev = agents.get(&context, ".").unwrap().rev;

    // A stopped request during route resolution must not enter Queue custody.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let request = context.for_request(&runtime.stop_on_lookup, deadline, &|| Ok(()));
    assert!(matches!(
        agents.send(
            request,
            "never-sent",
            ".",
            "not accepted",
            Some(send_rev),
            &runtime
        ),
        Err(Error::Cancelled)
    ));
    assert!(service
        .operations()
        .get(&context, "never-sent")
        .unwrap()
        .is_none());
    assert!(owner.queue_list().unwrap().is_empty());
    assert_eq!(runtime.lookups.swap(0, Ordering::SeqCst), 1);
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), 0);

    // A stopped response wait during wake cannot erase the accepted mutation.
    let permits = tokio::sync::Semaphore::new(1);
    let charge = || {
        permits
            .try_acquire()
            .map(|p| p.forget())
            .map_err(|_| Error::Limit("call budget exhausted"))
    };
    let request = context.for_request(&runtime.stop_on_wake, deadline, &charge);
    let accepted = agents
        .send(
            request,
            "send-first",
            ".",
            "first direct input",
            Some(send_rev),
            &runtime,
        )
        .unwrap();
    assert_eq!(accepted.state, QueueState::Pending);
    assert!(accepted.turn_id.is_none());
    assert!(runtime.stop_on_wake.is_cancelled());
    assert!(matches!(
        service.operations().get(request, "send-first"),
        Err(Error::Cancelled)
    ));
    assert_eq!(permits.available_permits(), 0);
    assert_eq!(inputs.list(&context, ".").unwrap(), draft);
    assert_eq!(owner.queue_list().unwrap().len(), 1);
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), 1);
    router.clear_live_owner(&canonical).unwrap();
    assert_eq!(
        agents
            .send(
                &context,
                "send-first",
                &canonical,
                "first direct input",
                Some(send_rev),
                &runtime,
            )
            .unwrap(),
        accepted
    );

    // The same key binds the payload, exact target and revision precondition.
    for (target, text, revision) in [
        (canonical.as_str(), "changed input", Some(send_rev)),
        (parent_ref.as_str(), "first direct input", Some(send_rev)),
        (canonical.as_str(), "first direct input", Some(send_rev + 1)),
    ] {
        assert!(agents
            .send(&context, "send-first", target, text, revision, &runtime)
            .is_err());
    }
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), 1);
    assert_eq!(owner.queue_list().unwrap().len(), 1);

    // Recovery uses the original owner's queue admission and actual Agent loop.
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    // The bound owner may start only its specific send when it reaches the normal
    // queue head. An earlier Input keeps its place and both receipts stay pending.
    let prepare_send = |key, text| match store
        .agent_send_prepare(&caller, &canonical, &canonical, key, text, None)
        .unwrap()
    {
        aw_store::AgentSendStart::Prepared(send) => send,
        aw_store::AgentSendStart::Replay(_) => panic!("a fresh key must prepare a send"),
    };
    let second_send = prepare_send("send-second", "second direct input");
    assert!(matches!(
        owner.accept_bound_send(&second_send, agent.next_turn_id()),
        Err(Error::Conflict(_))
    ));
    assert!(service
        .operations()
        .get(&context, "send-second")
        .unwrap()
        .is_none());
    let second_accepted = owner.accept_host_send(&second_send).unwrap();
    let selection = agent.frozen_provider_selection().unwrap().unwrap();
    let attempt = owner.admit_bound_send(&agent, selection.identity(), &second_send);
    assert!(matches!(attempt.unwrap(), aw_store::QueueAdmission::Idle));
    for input in [&accepted, &second_accepted] {
        assert_eq!(
            owner.queue_fact(&input.request_id).unwrap().state,
            QueueState::Pending
        );
    }
    let claimed = owner.admit_next_queued(&agent).unwrap().unwrap();
    assert_eq!(claimed.request.request_id, accepted.request_id);
    assert_eq!(claimed.claim.as_ref().unwrap().turn_id, 1);
    let first_owner = owner.clone();
    let first = tokio::spawn(async move {
        let result = first_owner
            .run_once_with_cancel(&mut agent, CancellationToken::new(), |_| Ok(()))
            .await;
        assert!(result.is_ok(), "first dispatch: {result:?}");
        (agent, result)
    });
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .expect("Turn 1 must reach the real provider");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let turn_one = format!("{canonical}/t:1");
    assert_eq!(
        service.harnesses().for_turn(&context, &turn_one).unwrap(),
        Some(pin)
    );
    assert_eq!(publish(&caller).unwrap().canonical_ref, canonical);
    assert_eq!(owner.queue_list().unwrap().len(), 2);
    let cancel_rev = agents.get(&context, ".").unwrap().rev;
    assert!(jobs
        .cancel(
            &context,
            "send-first",
            &turn_one,
            Some(cancel_rev),
            &runtime,
        )
        .is_err());
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), 1);
    let epoch = owner.bound_peer_scope().4;
    let retired = context.with_agent_state_writer_epoch(epoch + 1);
    assert!(matches!(
        jobs.cancel(&retired, "cancel-first", &turn_one, Some(cancel_rev), &runtime),
        Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed")
    ));
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), 1);
    assert!(owner.controls().unwrap().is_empty());
    assert!(!first.is_finished());
    let cancelled = jobs
        .cancel(
            &context.with_agent_state_writer_epoch(epoch),
            "cancel-first",
            &turn_one,
            Some(cancel_rev),
            &runtime,
        )
        .unwrap();
    assert_eq!(cancelled.turn_id, 1);
    assert_eq!(cancelled.state, ActorControlState::Applied);
    let (mut agent, result) = tokio::time::timeout(Duration::from_secs(3), first)
        .await
        .expect("the original owner must settle Turn 1")
        .unwrap();
    assert_eq!(
        result.unwrap().unwrap().outcome,
        aw_agent_core::Outcome::Cancelled
    );
    assert_eq!(
        owner.queue_fact(&accepted.request_id).unwrap().state,
        QueueState::Settled
    );

    router.clear_live_owner(&canonical).unwrap();
    let looked_up = runtime.lookups.load(Ordering::SeqCst);
    let replay = jobs
        .cancel(
            &retired,
            "cancel-first",
            &turn_one,
            Some(cancel_rev),
            &runtime,
        )
        .unwrap();
    assert_eq!(replay.request_id, cancelled.request_id);
    assert_eq!(replay.turn_id, cancelled.turn_id);
    assert_eq!(replay.state, cancelled.state);
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), looked_up);

    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    assert_eq!(
        agents
            .send(
                &context,
                "send-second",
                ".",
                "second direct input",
                None,
                &runtime
            )
            .unwrap(),
        second_accepted
    );
    let aw_store::QueueAdmission::Claimed(permit) = owner
        .admit_bound_send(&agent, selection.identity(), &second_send)
        .unwrap()
    else {
        panic!("the second send must now be the eligible head");
    };
    let second_owner = owner.clone();
    let second = tokio::spawn(async move {
        let result = permit
            .run(second_owner.run_once_selected_with_cancel(
                &mut agent,
                &selection,
                CancellationToken::new(),
                |_| Ok(()),
            ))
            .await;
        (agent, result)
    });
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .expect("Turn 2 must reach the real provider");

    // Neither a stale fresh target nor a receipt replay may cancel the new Turn.
    assert!(jobs
        .cancel(&context, "cancel-stale", &turn_one, None, &runtime)
        .is_err());
    let looked_up = runtime.lookups.load(Ordering::SeqCst);
    let replay = jobs
        .cancel(
            &context,
            "cancel-first",
            &turn_one,
            Some(cancel_rev),
            &runtime,
        )
        .unwrap();
    assert_eq!(replay.request_id, cancelled.request_id);
    assert_eq!(replay.state, cancelled.state);
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), looked_up);
    assert_eq!(owner.controls().unwrap().len(), 1);
    tokio::task::yield_now().await;
    assert!(!second.is_finished());
    assert_eq!(
        store
            .active_turn_for_branch(&caller, session, branch)
            .unwrap(),
        Some(2)
    );

    // Stop at the original durable acceptance boundary, as if its owner were
    // interrupted before delivering the Runtime control. Retries must retain
    // this uncertainty rather than look up the owner and issue another cancel.
    let turn_two = format!("{canonical}/t:2");
    let AgentCancelStart::Prepared(interrupted) = store
        .agent_cancel_prepare(&caller, &canonical, &turn_two, "cancel-interrupted", None)
        .unwrap()
    else {
        panic!("a new cancellation must prepare fresh custody");
    };
    let input = owner
        .fact(&aw_store::queued_input_request_id(
            session,
            &second_accepted.request_id,
        ))
        .unwrap()
        .admission;
    let (bound_owner, bound_session, _, _, epoch) = owner.bound_peer_scope();
    let message_id = store
        .actor_control_next_message_id(bound_owner, bound_session, epoch, &input.sender)
        .unwrap();
    let HostControlStart::Prepared(prepared_control) = store
        .actor_control_prepare_host(
            bound_owner,
            &interrupted,
            ActorControlAdmission {
                request_id: interrupted.request_id().to_owned(),
                input_request_id: input.request_id,
                session_id: input.session_id,
                branch_id: input.branch_id,
                writer_epoch: epoch,
                turn_id: input.turn_id,
                sender: input.sender,
                target: input.target,
                message_id,
                action: ActorControlAction::CancelTurn,
            },
        )
        .unwrap()
    else {
        panic!("the original Store must record a fresh Prepared control");
    };
    assert_eq!(prepared_control.state, ActorControlState::Prepared);
    // An owner rechecking after another caller took custody must preserve uncertainty.
    assert!(matches!(
        store.agent_cancel_replay(&interrupted),
        Err(Error::Transport(_))
    ));
    assert!(owner.controls().unwrap().contains(&prepared_control));
    let looked_up = runtime.lookups.load(Ordering::SeqCst);
    // Exhaustion blocks a new cancellation, not recovery of an old Prepared fact
    // from a fresh request. Neither read nor refusal stops the running provider.
    let stop = CancellationToken::new();
    let request = context.for_request(&stop, deadline, &charge);
    assert!(matches!(
        jobs.cancel(request, "budget-refused", &turn_two, None, &runtime),
        Err(Error::Limit(_))
    ));
    assert!(service
        .operations()
        .get(&context, "budget-refused")
        .unwrap()
        .is_none());
    let inspection = context.for_request(&stop, deadline, &|| Ok(()));
    let observed = service
        .operations()
        .get(inspection, "cancel-interrupted")
        .unwrap()
        .unwrap();
    let HostOperationReceipt::Cancel {
        agent_ref: observed_ref,
        receipt: observed,
    } = observed
    else {
        panic!("cancel lookup returned another operation kind");
    };
    assert_eq!(observed_ref, canonical);
    assert_eq!(observed.request_id, interrupted.request_id());
    assert_eq!(observed.turn_id, 2);
    assert_eq!(observed.state, ActorControlState::Prepared);
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), looked_up);
    assert_eq!(owner.controls().unwrap().len(), 2);
    assert!(matches!(
        jobs.cancel(&context, "cancel-interrupted", &turn_two, None, &runtime),
        Err(Error::Conflict(_))
    ));
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), looked_up);
    assert_eq!(
        owner.control_fact(interrupted.request_id()).unwrap().state,
        ActorControlState::Prepared
    );
    assert!(!second.is_finished());

    let inspected = owner
        .inspect_control(
            interrupted.request_id(),
            "test stopped after preparation without Runtime delivery",
        )
        .unwrap();
    assert_eq!(inspected.state, ActorControlState::Inspected);
    let observed = service
        .operations()
        .get(&context, "cancel-interrupted")
        .unwrap()
        .unwrap();
    let HostOperationReceipt::Cancel {
        receipt: observed, ..
    } = observed
    else {
        panic!("cancel lookup returned another operation kind");
    };
    assert_eq!(observed.request_id, interrupted.request_id());
    assert_eq!(observed.turn_id, 2);
    assert_eq!(observed.state, ActorControlState::Inspected);
    assert!(matches!(
        jobs.cancel(&context, "cancel-interrupted", &turn_two, None, &runtime),
        Err(Error::Conflict(_))
    ));
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), looked_up);
    assert_eq!(owner.controls().unwrap().len(), 2);
    assert!(!second.is_finished());
    assert_eq!(
        store
            .active_turn_for_branch(&caller, session, branch)
            .unwrap(),
        Some(2)
    );

    let second_cancel = jobs
        .cancel(&context, "cancel-second", &turn_two, None, &runtime)
        .unwrap();
    assert_eq!(second_cancel.turn_id, 2);
    assert_eq!(second_cancel.state, ActorControlState::Applied);
    let (agent, result) = tokio::time::timeout(Duration::from_secs(3), second)
        .await
        .expect("the original owner must settle Turn 2")
        .unwrap();
    assert_eq!(
        result.unwrap().unwrap().outcome,
        aw_agent_core::Outcome::Cancelled
    );
    let Some(HostOperationReceipt::Send { agent_ref, receipt }) =
        service.operations().get(&context, "send-second").unwrap()
    else {
        panic!("the original key must recover its settled Input");
    };
    assert_eq!(receipt.request_id, second_accepted.request_id);
    assert_eq!(receipt.state, QueueState::Settled);
    let settled_turn = format!("{agent_ref}/t:{}", receipt.turn_id.unwrap());
    assert_eq!(
        jobs.get(&context, &settled_turn).unwrap().unwrap().status,
        aw_store::TurnStatus::Cancelled
    );
    assert!(matches!(
        owner
            .admit_bound_send(&agent, &agent.default_identity().unwrap(), &second_send)
            .unwrap(),
        aw_store::QueueAdmission::Idle
    ));
    assert_eq!(inputs.list(&context, ".").unwrap(), draft);
    assert_eq!(owner.queue_list().unwrap().len(), 2);
    assert_eq!(owner.controls().unwrap().len(), 3);
    assert_eq!(
        owner.control_fact(interrupted.request_id()).unwrap().state,
        ActorControlState::Inspected
    );
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), 1);

    // Editing an accepted Input withdraws the original preparation even if
    // its text is identical. The edited row stays pending for its own owner.
    let original = prepare_send("edited-send", "original");
    let queued = owner.accept_host_send(&original).unwrap();
    owner
        .update_queued(&queued.request_id, queued.revision, "original", 0)
        .unwrap();
    assert!(matches!(
        owner.admit_bound_send(&agent, &agent.default_identity().unwrap(), &original),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        owner.queue_fact(&queued.request_id).unwrap().state,
        QueueState::Pending
    );

    action_input(&service, &context, &origin, &runtime, &owner)
        .await
        .unwrap();

    // Both lost-reply attempts pass preflight before either can enter the Actor.
    // The accepting transaction sends one wake; the racing replay returns the same receipt.
    runtime.simultaneous_lookups = Some(std::sync::Barrier::new(2));
    let rows = owner.queue_list().unwrap().len();
    let wakes = runtime.wakes.load(Ordering::SeqCst);
    let submit = || {
        agents.send(
            &context,
            "overlapping",
            ".",
            "concurrent retry",
            None,
            &runtime,
        )
    };
    let (first, second) = std::thread::scope(|threads| {
        let other = threads.spawn(submit);
        (submit().unwrap(), other.join().unwrap().unwrap())
    });
    assert_eq!(first, second);
    assert_eq!(owner.queue_list().unwrap().len(), rows + 1);
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), wakes + 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

async fn action_input(
    service: &Service,
    context: &CallContext<'_>,
    alias: &PrincipalId,
    runtime: &FailingWake,
    owner: &actor_owner::Service,
) -> Result<()> {
    use aw_agent_core::{
        extension_registry::authoring::Action, ComponentVersion, ExtensionRegistry,
    };
    use aw_host::service::{ActionInput, ActionSendStart};

    struct Post;
    impl Action for Post {
        type Context<'a> = ActionInput<'a>;
        type Input = ();
        type Output = ();
        async fn run<'a>(&'a self, port: ActionInput<'a>, _: ()) -> Result<()> {
            port.submit()?;
            Err(Error::Protocol("lost Action reply"))
        }
    }

    let mut registry = ExtensionRegistry::new();
    let install = |registry: &ExtensionRegistry, extension, id, version| {
        registry.register(extension, None, |r| {
            r.action(
                id,
                ComponentVersion::new(version, 1)?,
                "Post",
                "",
                Arc::new(Post),
            )
        })
    };
    let post = install(&registry, "fixture", "post", "v1")?;
    let other = install(&registry, "fixture", "other", "v1")?;
    let foreign = install(&registry, "other", "post", "v1")?;
    let key = "action-input".parse().unwrap();
    let text = "approved text";
    let agents = service.agents();
    let revision = Some(agents.get(context, ".")?.rev);
    let rows = owner.queue_list()?.len();
    let wakes = runtime.wakes.load(Ordering::SeqCst);
    let (_, _, _, _, epoch) = owner.bound_peer_scope();
    let stale = context.with_agent_state_writer_epoch(epoch + 1);
    assert!(matches!(
        agents.prepare_action_send(
            &stale,
            &key,
            text,
            revision,
            &registry.snapshot()?,
            &post,
            runtime
        ),
        Err(Error::Conflict(_))
    ));

    let start = agents.prepare_action_send(
        context,
        &key,
        text,
        revision,
        &registry.snapshot()?,
        &post,
        runtime,
    )?;
    let ActionSendStart::Ready(prepared) = start else {
        panic!("new Action send")
    };
    assert_eq!(owner.queue_list()?.len(), rows);
    assert!(registry.remove_action(&post, None).is_err());
    assert!(matches!(
        prepared.run(()).await,
        Err(Error::Protocol("lost Action reply"))
    ));
    let Some(HostOperationReceipt::Send { receipt, .. }) =
        service.operations().get(context, key.as_str())?
    else {
        panic!("missing original queue custody")
    };
    assert_eq!(receipt.state, QueueState::Pending);
    registry.remove_action(&post, None)?;
    let lookups = runtime.lookups.load(Ordering::SeqCst);
    let verify = |text| {
        service
            .operations()
            .action_send(context, &key, text, revision, post.name())
    };
    assert_eq!(verify(text)?.as_ref(), Some(&receipt));
    assert!(matches!(verify("other text"), Err(Error::Conflict(_))));
    let changed = install(&registry, "fixture", "post", "v2")?;
    let replay = |registry: &ExtensionRegistry, context: &CallContext<'_>, handle| -> Result<_> {
        match agents.prepare_action_send(
            context,
            &key,
            text,
            revision,
            &registry.snapshot()?,
            handle,
            runtime,
        )? {
            ActionSendStart::Replay(receipt) => Ok(receipt),
            ActionSendStart::Ready(_) => panic!("must not re-enter a callback"),
        }
    };
    for source in [&other, &foreign, &changed] {
        assert!(matches!(
            replay(&registry, context, source),
            Err(Error::Conflict(_))
        ));
    }
    assert!(matches!(
        agents.send(context, key.as_str(), ".", text, revision, runtime),
        Err(Error::Conflict(_))
    ));
    let alias = CallContext::from_trusted_host(
        alias,
        context.current_agent_ref(),
        context.current_project_ref(),
    )?;
    assert!(matches!(
        replay(&registry, &alias, &post),
        Err(Error::Conflict(_))
    ));
    assert_eq!(replay(&registry, &stale, &post)?, receipt);
    registry.remove_action(&changed, None)?;
    let replacement = install(&registry, "fixture", "post", "v1")?;
    assert_eq!(replay(&registry, context, &replacement)?, receipt);
    assert!(matches!(
        agents.prepare_action_send(
            context,
            &"unused".parse().unwrap(),
            text,
            None,
            &registry.snapshot()?,
            &post,
            runtime
        ),
        Err(Error::Unavailable(_))
    ));
    assert_eq!(runtime.lookups.load(Ordering::SeqCst), lookups);
    assert_eq!(owner.queue_list()?.len(), rows + 1);
    assert_eq!(runtime.wakes.load(Ordering::SeqCst), wakes + 1);
    Ok(())
}
