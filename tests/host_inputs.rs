//! Public host Inputs over the real Store, Router and original Actor owner.
#![cfg(all(feature = "durable", unix))]

use aw::{actor_owner, agent_jobs};
use aw_agent_core::{
    Agent, AgentOptions, AuthoritySegment, CancellationToken, Error, ModelCall, ModelFuture,
    ModelOutput, PrincipalId, Provider, Result,
};
use aw_host::{
    service::{
        AgentInputAdd, AgentInputIntent, AgentInputSendControl, InputOwner, InputOwnerBinding,
        InputRuntime,
    },
    CallContext, Service,
};
use aw_store::{AuthoritySteerState, SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::Notify;

#[path = "../src/test_support.rs"]
mod test_support;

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
    fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.entered.notify_one();
            std::future::pending().await
        })
    }
}

#[derive(Default)]
struct Observed {
    calls: Vec<&'static str>,
    original_segment: Option<AuthoritySegment>,
    request_stop: CancellationToken,
    preserve_segment: bool,
}

struct FaultRuntime {
    router: Arc<agent_jobs::Router>,
    observed: Arc<Mutex<Observed>>,
}

struct FaultOwner {
    original: actor_owner::Service,
    observed: Arc<Mutex<Observed>>,
}

impl InputRuntime for FaultRuntime {
    type Owner = FaultOwner;

    fn owner(&self, canonical_ref: &str) -> Result<Self::Owner> {
        self.observed.lock().unwrap().calls.push("resolve");
        let original = InputRuntime::owner(self.router.as_ref(), canonical_ref)?;
        // Routing may disappear after resolution. Rollback must use the
        // retained original owner, not perform a second topology lookup.
        self.router.clear_live_owner(canonical_ref)?;
        Ok(FaultOwner {
            original,
            observed: self.observed.clone(),
        })
    }

    fn wake(&self, canonical_ref: &str) -> Result<()> {
        self.observed.lock().unwrap().calls.push("wake");
        InputRuntime::wake(self.router.as_ref(), canonical_ref)
    }
}

impl InputOwner for FaultOwner {
    fn binding(&self) -> InputOwnerBinding<'_> {
        InputOwner::binding(&self.original)
    }

    fn stage(&self, control: &AgentInputSendControl) -> Result<AuthoritySegment> {
        let mut segment = InputOwner::stage(&self.original, control)?;
        let mut observed = self.observed.lock().unwrap();
        observed.calls.push("stage");
        observed.original_segment = Some(segment.clone());
        observed.request_stop.cancel();
        // Corrupt only the returned receipt. The real Runtime still holds its
        // authentic segment; both durable accept and mismatched withdrawal
        // must fail rather than fabricate a successful rollback.
        if !observed.preserve_segment {
            segment.fingerprint = [0; 32];
        }
        Ok(segment)
    }

    fn withdraw(&self, control: &AgentInputSendControl, segment: &AuthoritySegment) -> Result<()> {
        self.observed.lock().unwrap().calls.push("withdraw");
        InputOwner::withdraw(&self.original, control, segment)
    }
}

#[tokio::test]
async fn uncertain_send_retains_original_owner_and_blocks_replay() {
    send_fault(false).await;
}

#[tokio::test]
async fn unreadable_remaining_draft_never_withdraws_an_accepted_steer() {
    send_fault(true).await;
}

async fn send_fault(missing_remainder: bool) {
    let temp = Temp(test_support::temp_dir("host-inputs"));
    let store = SessionStore::open(&temp.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (session, branch) = store
        .create(
            &actor,
            "host input uncertainty",
            SessionBinding {
                working_directory: temp.0.clone(),
                tool_root: temp.0.clone(),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let canonical = format!("{project}/a:{}", binding.agent_handle);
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
        .build()
        .unwrap();
    let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal.clone())))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(&actor, &canonical).unwrap())
        .unwrap();
    let owner =
        actor_owner::Service::attach_for_agent(store.clone(), &session.id, &branch.id, &agent)
            .unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let input = owner
        .submit_bound_text(&agent, "keep this turn active")
        .unwrap();
    let cancel = CancellationToken::new();
    let running_owner = owner.clone();
    let running_cancel = cancel.clone();
    let running = tokio::spawn(async move {
        running_owner
            .run_once_with_cancel(&mut agent, running_cancel, |_| Ok(()))
            .await
    });
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .expect("the original provider must be running before staging control");

    let observed = Arc::new(Mutex::new(Observed {
        preserve_segment: missing_remainder,
        ..Default::default()
    }));
    let runtime = FaultRuntime {
        router: router.clone(),
        observed: observed.clone(),
    };
    let service = Service::from_store(store.clone());
    let context = CallContext::from_trusted_host(&actor, &canonical, &project).unwrap();
    let inputs = service.inputs(&runtime);
    let drafts = service.drafts();
    let stale = context.with_agent_state_writer_epoch(owner.bound_peer_scope().4 + 1);
    let control = [AgentInputAdd {
        text: "a control whose acceptance cannot be confirmed".into(),
        intent: AgentInputIntent::Steer { turn: 1 },
        before: None,
        after: None,
    }];
    assert!(matches!(
        drafts.add(&stale, "stage-control", ".", &control, None),
        Err(Error::Conflict(_))
    ));
    let staged = drafts
        .add(&context, "stage-control", ".", &control, None)
        .unwrap();
    assert_eq!(
        inputs
            .add(&stale, "stage-control", ".", &control, None)
            .unwrap(),
        staged
    );
    assert!(matches!(
        drafts.add(&context, "stage-control", &canonical, &control, None),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        drafts.delete_keyed(
            &stale,
            "cannot-delete",
            ".",
            std::slice::from_ref(&staged.items[0].id),
            staged.inputs_rev
        ),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        drafts.plan(&context, ".").unwrap().revision,
        staged.inputs_rev
    );
    assert!(matches!(
        inputs.send(&stale, "send-full", ".", None, staged.inputs_rev),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        inputs.send_keyed(&stale, "send-control", ".", None, staged.inputs_rev),
        Err(Error::Conflict(_))
    ));
    assert!(service
        .operations()
        .get(&context, "send-control")
        .unwrap()
        .is_none());
    assert!(observed.lock().unwrap().calls.is_empty());
    if missing_remainder {
        let files = || {
            std::fs::read_dir(temp.0.join("secrets/items"))
                .unwrap()
                .map(|file| file.unwrap().path())
                .collect::<std::collections::BTreeSet<_>>()
        };
        let before = files();
        let drafts = inputs
            .add(
                &context,
                "separate",
                ".",
                &[AgentInputAdd {
                    text: "kept private".into(),
                    intent: AgentInputIntent::Followup { after: None },
                    before: None,
                    after: None,
                }],
                None,
            )
            .unwrap();
        let remaining = files().difference(&before).next().unwrap().clone();
        let offline = temp.0.join("offline");
        std::fs::rename(&remaining, &offline).unwrap();
        let send = || {
            inputs.send(
                &context,
                "send-one",
                ".",
                Some(std::slice::from_ref(&staged.items[0].id)),
                drafts.inputs_rev,
            )
        };
        assert!(send().is_err(), "the remaining private plan is unavailable");
        std::fs::rename(&offline, &remaining).unwrap();
        let replay = send().unwrap();
        assert_eq!(replay.items, drafts.items[1..]);
        // Same Agent, different literal request. The route is already gone.
        assert!(matches!(
            inputs.send(
                &context,
                "send-one",
                &canonical,
                Some(std::slice::from_ref(&staged.items[0].id)),
                drafts.inputs_rev
            ),
            Err(Error::Conflict(
                "staged Agent input request identity was reused with changed semantics"
            ))
        ));
        let segment = observed.lock().unwrap().original_segment.clone().unwrap();
        assert_eq!(observed.lock().unwrap().calls, ["resolve", "stage", "wake"]);
        let fact = || {
            store
                .authority_steer_fact(&actor, &session.id, &segment.boundary_id)
                .unwrap()
        };
        let accepted = fact();
        assert_eq!(accepted.state, AuthoritySteerState::Accepted);
        assert_eq!(accepted.segment_fingerprint, Some(segment.fingerprint));

        // Cancellation before the next boundary cannot prove application.
        cancel.cancel();
        let result = tokio::time::timeout(Duration::from_secs(3), running)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            result,
            Err(Error::Conflict(
                "accepted AuthoritySteer lacks matching TurnJournal segment"
            ))
        ));
        assert_eq!(fact(), accepted);
        // Inspecting the Actor Input cannot settle the independent steer.
        store.agent_request_close(&actor, &canonical, None).unwrap();
        store
            .actor_input_inspect(
                &actor,
                &session.id,
                &input.admission.request_id,
                accepted.request.writer_epoch,
                "reviewed cancelled Turn",
            )
            .unwrap();
        assert!(matches!(
            store.agent_finish_close(&actor, &canonical),
            Err(Error::Conflict(
                "Agent still has outstanding steering custody"
            ))
        ));
        let unknown = store
            .authority_steer_mark_unknown(
                &actor,
                &accepted,
                "cancelled before delivery could be confirmed",
            )
            .unwrap();
        assert_eq!(unknown.state, AuthoritySteerState::Unknown);
        store.agent_finish_close(&actor, &canonical).unwrap();
        assert_eq!(fact(), unknown);
        assert_eq!(observed.lock().unwrap().calls, ["resolve", "stage", "wake"]);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        return;
    }
    // Pull while the provider is active. Only this draft becomes a control;
    // the old delivery stays withdrawn even if publication is uncertain.
    let writer = owner.bound_peer_scope().4;
    let client = journal.inputs(writer).unwrap();
    let pending = client
        .enqueue(aw_agent_core::Input::follow_up("change course"), "later")
        .await
        .unwrap();
    assert_eq!(
        client.status(&pending).await.unwrap(),
        aw_store::inputs::Status::Pending
    );
    let pulled = client.pull_keyed(&pending, "return").await.unwrap();
    let update = client
        .set_intent(&pulled, AgentInputIntent::Steer { turn: 1 }, "target")
        .await
        .unwrap();
    let staged = inputs.list(&context, ".").unwrap();
    let stop = observed.lock().unwrap().request_stop.clone();
    let call = context.with_agent_state_writer_epoch(writer).for_request(
        &stop,
        tokio::time::Instant::now() + Duration::from_secs(30),
        &|| Ok(()),
    );
    assert!(matches!(
        inputs.send_draft(call, &client, &update, "send-control"),
        Err(Error::Conflict(message)) if message.contains("outcome is unknown")
    ));
    assert!(matches!(inputs.plan(call, "."), Err(Error::Cancelled)));
    assert!(!router.has_live_owner(&canonical).unwrap());
    assert_eq!(inputs.list(&context, ".").unwrap(), staged);
    assert_eq!(
        client.status(&pending).await.unwrap(),
        aw_store::inputs::Status::Withdrawn
    );
    let segment = observed.lock().unwrap().original_segment.clone().unwrap();
    let fact = store
        .authority_steer_fact(&actor, &session.id, &segment.boundary_id)
        .unwrap();
    assert_eq!(fact.state, AuthoritySteerState::Unknown);
    assert!(fact.segment_fingerprint.is_none());
    let receipt = service
        .operations()
        .get(&context, "send-control")
        .unwrap()
        .unwrap();
    let aw_store::HostOperationReceipt::Inputs(receipt) = receipt else {
        panic!()
    };
    assert_eq!(
        receipt.operation,
        aw_store::AgentInputMutationOperation::Send
    );
    assert_eq!(receipt.state, aw_store::AgentInputMutationState::Unknown);
    assert!(receipt.resulting_revision.is_none());
    assert_eq!(receipt.input_ids, [update.id()]);
    assert!(matches!(
        inputs.send_draft(
            &context.with_agent_state_writer_epoch(writer),
            &client,
            &update,
            "send-control"
        ),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        observed.lock().unwrap().calls,
        ["resolve", "stage", "withdraw"]
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // The authentic receipt still withdraws from the originally retained
    // controller, proving the failed rollback never discarded that segment.
    owner
        .withdraw_host_authority_update(1, &segment.boundary_id, segment.fingerprint)
        .unwrap();
    cancel.cancel();
    let turn = tokio::time::timeout(Duration::from_secs(3), running)
        .await
        .expect("cleanup must settle the original running turn")
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        store
            .authority_steer_fact(&actor, &session.id, &segment.boundary_id)
            .unwrap(),
        fact
    );
}
