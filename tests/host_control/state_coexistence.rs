//! Two live harness revisions, one explicitly shared native State allocation.
use super::*;
use aw_agent_core::{publication, HookFlow, Outcome as TurnOutcome, ToolStatus};
use native::Behavior;
use std::os::unix::fs::DirBuilderExt;
use tokio::sync::oneshot;

#[path = "state_coexistence/native.rs"]
mod native;
#[path = "state_coexistence/paired.rs"]
mod paired;

fn private_temp() -> Result<Temp> {
    let path = std::env::temp_dir().join(format!(
        "aw-counter-{}-{}",
        std::process::id(),
        getrandom::u64().unwrap()
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok(Temp(path))
}

struct Site {
    session: String,
    branch: String,
    target: String,
}

impl Site {
    fn new(temp: &Temp, store: &SessionStore, caller: &PrincipalId, title: &str) -> Result<Self> {
        let root = temp.0.join(title);
        std::fs::DirBuilder::new().mode(0o700).create(&root)?;
        let (s, b) = store.create(
            caller,
            title,
            SessionBinding {
                working_directory: root.clone(),
                tool_root: root,
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )?;
        let addr = store.agent_binding(caller, &s.id, &b.id)?;
        let target = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            addr.domain_handle, addr.identity_handle, addr.project_handle, addr.agent_handle
        );
        Ok(Self {
            session: s.id,
            branch: b.id,
            target,
        })
    }
}

struct Lane {
    agent: Agent,
    owner: actor_owner::Service,
    binding: aw_store::HarnessBinding,
    session: String,
    branch: String,
    input: String,
    turn_ref: String,
}

struct Pair {
    store: SessionStore,
    service: Service,
    router: agent_jobs::Router,
    caller: PrincipalId,
    state: Arc<publication::Publisher<u64>>,
    old: Lane,
    new: Lane,
    _temp: Temp,
}

impl Pair {
    fn new(old_behavior: Behavior) -> Result<Self> {
        let temp = private_temp()?;
        let caller = PrincipalId::new("local")?;
        let store = SessionStore::open(&temp.0.join("store"))?;
        let router = agent_jobs::Router::new(store.clone(), caller.clone(), 2)?;
        let service = Service::from_store(store.clone());
        let state = Arc::new(publication::channel(40).0);
        let lane = |title: &str, behavior| -> Result<Lane> {
            // Separate physical execution roots; only the State service is shared.
            let site = Site::new(&temp, &store, &caller, title)?;
            let ctx = origin(&caller, &site.target)?;
            let (agent, owner, binding) =
                native::install(&store, &caller, &site, state.clone(), behavior)?;
            let target = &site.target;
            router.register_live_owner(target, owner.clone(), agent.tool_binding_authority())?;
            let input = service.agents().send(
                &ctx,
                "increment-once",
                target,
                "increment",
                None,
                &router,
            )?;
            let admitted = owner.admit_next_queued(&agent)?.expect("pending Input");
            assert_eq!(admitted.request.request_id, input.request_id);
            assert_eq!(admitted.claim.unwrap().turn_id, 1);
            Ok(Lane {
                agent,
                owner,
                binding,
                session: site.session,
                branch: site.branch,
                input: input.request_id,
                turn_ref: format!("{target}/t:1"),
            })
        };
        let old = lane("old", old_behavior)?;
        let new = lane("new", Behavior::Immediate)?;
        assert_ne!(old.binding.agent_ref, new.binding.agent_ref);
        assert_ne!(old.binding.digest, new.binding.digest);
        assert_eq!(
            (old.binding.binding_revision, new.binding.binding_revision),
            (1, 1)
        );
        Ok(Self {
            store,
            service,
            router,
            caller,
            state,
            old,
            new,
            _temp: temp,
        })
    }

    fn check_journal(
        &self,
        lane: &Lane,
        outcome: TurnOutcome,
        status: ToolStatus,
        calls: u64,
    ) -> Result<Turn> {
        let ctx = origin(&self.caller, &lane.binding.agent_ref)?;
        assert_eq!(
            self.service
                .harnesses()
                .for_turn(&ctx, &lane.turn_ref)?
                .as_ref(),
            Some(&lane.binding)
        );
        let turns = self
            .store
            .read_agent_branch_view(&self.caller, &lane.session, &lane.branch)?
            .history
            .turns;
        let [turn]: [Turn; 1] = turns.try_into().expect("one admitted Turn per owner");
        assert_eq!((turn.id, turn.outcome), (1, outcome));
        let [write] = turn.tool_records.as_slice() else {
            panic!("expected one journaled Write")
        };
        assert_eq!(write.call.name, "increment");
        assert_eq!(write.status, status);
        let usage = self.store.usage(&self.caller, &lane.session)?;
        assert_eq!(
            (
                usage.model_calls,
                usage.input_tokens,
                usage.output_tokens,
                usage.calls_without_complete_usage
            ),
            (calls, Some(7 * calls), Some(3 * calls), 0)
        );
        Ok(turn)
    }
}

fn origin<'a>(caller: &'a PrincipalId, target: &'a str) -> Result<CallContext<'a>> {
    CallContext::from_trusted_host(caller, target, target.rsplit_once("/a:").unwrap().0)
}

// A terminal Turn with an entered Write can still leave Input custody unsettled.
fn assert_needs_inspection(exit: Result<Option<Turn>>) {
    assert!(matches!(exit, Err(Error::Denied("Actor Input cannot settle without final durable Turn and resolved external hazards"))), "{exit:?}");
}

#[tokio::test]
async fn cancel_parked_old_turn_preserves_both_state_writes_and_usage() -> Result<()> {
    let (sender, parked) = oneshot::channel();
    let mut p = Pair::new(Behavior::ParkResult(sender))?;
    let ctx = origin(&p.caller, &p.old.binding.agent_ref)?;
    let cancel = || {
        p.service
            .jobs()
            .cancel(&ctx, "stop-old", &p.old.turn_ref, None, &p.router)
    };
    let (old, token, event, receipt, second) =
        tokio::time::timeout(Duration::from_secs(12), async {
            let mut run = Box::pin(p.old.owner.run_once(&mut p.old.agent, |_| Ok(())));
            let (token, event) = tokio::select! {
                signal = parked => signal.expect("R1 ToolResult must Defer"),
                ended = &mut run => panic!("R1 finished before ToolResult Defer: {ended:?}"),
            };
            assert_eq!(p.old.owner.hook_custody()?.unresolved_agent_hooks, 1);
            let first = p.state.current()?;
            assert_eq!((first.generation, first.value), (1, 41));
            // The peer runs to completion while the original continuation still owns R1's result.
            let new = p
                .new
                .owner
                .run_once(&mut p.new.agent, |_| Ok(()))
                .await?
                .unwrap();
            assert_eq!(new.outcome, TurnOutcome::Completed, "{:?}", new.error);
            let second = p.state.current()?;
            assert_eq!((second.generation, second.value), (2, 42));
            assert_eq!(first.value, 41);
            assert!(p
                .new
                .owner
                .resolve_hook(token, HookFlow::Next(Some(event.clone())))
                .is_err());
            let receipt = cancel()?;
            assert_eq!(
                (receipt.turn_id, receipt.state),
                (1, aw_store::ActorControlState::Applied)
            );
            // Delivery precedes settlement; do not drop or rerun the owning future.
            assert_eq!(
                p.old.owner.queue_fact(&p.old.input)?.state,
                QueueState::Accepted
            );
            Result::Ok((run.await, token, event, receipt, second))
        })
        .await
        .expect("park, peer publication and cancellation must settle")?;
    assert_needs_inspection(old);
    assert_eq!(p.old.owner.hook_custody()?, Default::default());
    assert!(p
        .old
        .owner
        .resolve_hook(token, HookFlow::Next(Some(event)))
        .is_err());
    assert_eq!(cancel()?, receipt);
    assert_eq!(p.old.owner.controls()?.len(), 1);
    assert!(p.new.owner.controls()?.is_empty());
    let old = p.check_journal(&p.old, TurnOutcome::Cancelled, ToolStatus::Succeeded, 1)?;
    assert!(old.answer.is_empty() && old.needs_reconciliation);
    assert_eq!(
        old.tool_records[0].output.as_ref().unwrap().content,
        "published 1"
    );
    let new = p.check_journal(&p.new, TurnOutcome::Completed, ToolStatus::Succeeded, 2)?;
    assert_eq!(new.answer, "published 2");
    assert_eq!(
        p.old.owner.queue_fact(&p.old.input)?.state,
        QueueState::Accepted
    );
    assert_eq!(
        p.new.owner.queue_fact(&p.new.input)?.state,
        QueueState::Settled
    );
    assert!(Arc::ptr_eq(&second, &p.state.current()?));
    Ok(())
}

#[tokio::test]
async fn busy_state_refuses_snapshot_and_swap_without_holding_up_the_actor() -> Result<()> {
    let (captured, held) = oneshot::channel();
    let (resume, release) = oneshot::channel();
    let mut p = Pair::new(Behavior::HoldSnapshot { captured, release })?;
    let base = p.state.current()?;
    let mut old = Box::pin(p.old.owner.run_once(&mut p.old.agent, |_| Ok(())));
    tokio::select! {
        signal = held => signal.expect("R1 must snapshot before contention"),
        ended = &mut old => panic!("R1 finished before snapshot: {ended:?}"),
    }

    // Keep the service publisher occupied across R1's CAS and R2's initial read.
    // Bound the hold independently of the Actor executor, even on regression.
    let (acquired, busy) = oneshot::channel();
    let (done, finish) = std::sync::mpsc::channel();
    let service = p.state.clone();
    let blocker = tokio::task::spawn_blocking(move || {
        service.try_with_current(&base, || {
            acquired.send(()).unwrap();
            finish
                .recv_timeout(Duration::from_secs(12))
                .map_err(|_| Error::Timeout)
        })
    });
    busy.await.unwrap();
    resume.send(()).unwrap();
    let first = old.await;
    let second = p.new.owner.run_once(&mut p.new.agent, |_| Ok(())).await;
    done.send(())
        .expect("both Writers must refuse before the service releases");
    blocker.await.unwrap()?;
    assert_needs_inspection(first);
    assert_needs_inspection(second);
    for lane in [&p.old, &p.new] {
        let turn = p.check_journal(lane, TurnOutcome::Failed, ToolStatus::Interrupted, 1)?;
        assert!(turn.needs_reconciliation);
        assert!(turn
            .error
            .as_deref()
            .unwrap()
            .contains("publication is busy"));
        assert_eq!(
            lane.owner.queue_fact(&lane.input)?.state,
            QueueState::Accepted
        );
        assert!(lane.owner.admit_next_queued(&lane.agent).is_err());
    }
    let unchanged = p.state.current()?;
    assert_eq!((unchanged.generation, unchanged.value), (0, 40));
    Ok(())
}

#[tokio::test]
async fn stale_old_snapshot_cannot_overwrite_new_revision_or_retry_the_write() -> Result<()> {
    let (captured, held) = oneshot::channel();
    let (resume, release) = oneshot::channel();
    let mut p = Pair::new(Behavior::HoldSnapshot { captured, release })?;
    let (old, published) = tokio::time::timeout(Duration::from_secs(12), async {
        let mut run = Box::pin(p.old.owner.run_once(&mut p.old.agent, |_| Ok(())));
        tokio::select! {
            signal = held => signal.expect("R1 must snapshot before R2 publishes"),
            ended = &mut run => panic!("R1 finished before snapshot: {ended:?}"),
        }
        let initial = p.state.current()?;
        assert_eq!((initial.generation, initial.value), (0, 40));
        let new = p
            .new
            .owner
            .run_once(&mut p.new.agent, |_| Ok(()))
            .await?
            .unwrap();
        assert_eq!(new.outcome, TurnOutcome::Completed, "{:?}", new.error);
        let published = p.state.current()?;
        assert_eq!((published.generation, published.value), (1, 41));
        resume.send(()).expect("R1 still holds the old base");
        Result::Ok((run.await, published))
    })
    .await
    .expect("contending native Writes must finish")?;
    assert_needs_inspection(old);
    let old = p.check_journal(&p.old, TurnOutcome::Failed, ToolStatus::Interrupted, 1)?;
    assert!(old.needs_reconciliation);
    assert!(old
        .error
        .as_deref()
        .unwrap()
        .contains("publication snapshot is not current"));
    assert_eq!(
        p.old.owner.queue_fact(&p.old.input)?.state,
        QueueState::Accepted
    );
    assert!(p.old.owner.admit_next_queued(&p.old.agent).is_err());
    let new = p.check_journal(&p.new, TurnOutcome::Completed, ToolStatus::Succeeded, 2)?;
    assert_eq!(new.answer, "published 1");
    assert_eq!(
        p.new.owner.queue_fact(&p.new.input)?.state,
        QueueState::Settled
    );
    assert!(Arc::ptr_eq(&published, &p.state.current()?));
    Ok(())
}
