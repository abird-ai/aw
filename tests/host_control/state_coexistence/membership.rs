//! Native membership must survive an ambiguous send and address only original custody.
use super::*;
use aw_agent_core::AuthoritySegment;
use aw_host::service::{AgentExecutionOwner, InputOwner, InputOwnerBinding, InputRuntime};
use aw_store::{
    ActorQueueView, AgentCancelReceipt, AgentInputSendControl, PreparedAgentCancel,
    PreparedAgentSend,
};

struct Fixture {
    store: SessionStore,
    router: Arc<agent_jobs::Router>,
    caller: PrincipalId,
    run: ExperimentRef,
    spec: ExperimentSpec,
    control: Control<agent_jobs::Router>,
}

impl Fixture {
    fn new(temp: &Temp) -> Result<Self> {
        let caller = PrincipalId::new("local")?;
        let store = SessionStore::open(&temp.0.join("store"))?;
        let service = Service::from_store(store.clone());
        let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 2)?);
        let root = Site::new(temp, &store, &caller, "origin")?;
        let run = ExperimentRef {
            origin: AgentRef::new(&root.target).unwrap(),
            key: OperationKey::new("paired-membership").unwrap(),
        };
        let control = Control::new(
            service.clone(),
            caller.clone(),
            root.target.clone(),
            run.origin.project_ref().to_owned(),
            router.clone(),
        )?;
        native::install(
            &store,
            &caller,
            &root,
            Arc::new(publication::channel(INITIAL).0),
            Behavior::Immediate,
        )?;
        let candidate = service.harnesses().prepare(
            &origin(&caller, &root.target)?,
            "parked-candidate",
            native::parked_definition(),
        )?;
        let spec = comparison_spec(baseline(&control, &run), candidate.revision);
        Ok(Self {
            store,
            router,
            caller,
            run,
            spec,
            control,
        })
    }

    fn lane(
        &self,
        temp: &Temp,
        title: &str,
        arm: Arm,
        parked: Option<native::Parked>,
    ) -> Result<(Site, Agent, actor_owner::Service)> {
        let site = Site::new(temp, &self.store, &self.caller, title)?;
        let revision = match arm {
            Baseline => &self.spec.baseline.revision,
            Candidate => &self.spec.candidate,
        };
        let (agent, owner, pin) = native::install(
            &self.store,
            &self.caller,
            &site,
            Arc::new(publication::channel(INITIAL).0),
            Behavior::Pinned {
                origin: origin(&self.caller, self.run.origin.as_str())?,
                revision,
                provider: Arc::new(native::CounterProvider),
                parked,
            },
        )?;
        assert_eq!(pin.revision, revision.as_str());
        self.router.register_live_owner(
            &site.target,
            owner.clone(),
            agent.tool_binding_authority(),
        )?;
        Ok((site, agent, owner))
    }
}

// Fail between the real owner's durable acceptance and return to Control. This
// catches implementations that annotate a previously ordinary send *after* its
// receipt comes back. Neither side of the fault saves the receipt for recovery.
struct LostSendReply(Arc<agent_jobs::Router>);
struct OriginalOwner(actor_owner::Service);
impl InputRuntime for LostSendReply {
    type Owner = OriginalOwner;
    fn owner(&self, target: &str) -> Result<Self::Owner> {
        self.0.owner(target).map(OriginalOwner)
    }
    fn wake(&self, target: &str) -> Result<()> {
        self.0.wake(target)
    }
}
impl InputOwner for OriginalOwner {
    fn binding(&self) -> InputOwnerBinding<'_> {
        self.0.binding()
    }
    fn stage(&self, c: &AgentInputSendControl) -> Result<AuthoritySegment> {
        self.0.stage(c)
    }
    fn withdraw(&self, c: &AgentInputSendControl, s: &AuthoritySegment) -> Result<()> {
        self.0.withdraw(c, s)
    }
}
impl AgentExecutionOwner for OriginalOwner {
    fn send(&self, request: PreparedAgentSend) -> Result<ActorQueueView> {
        self.0.host_send(request)?;
        Err(Error::Unavailable("accepted send reply lost"))
    }
    fn cancel(&self, request: PreparedAgentCancel) -> Result<AgentCancelReceipt> {
        self.0.host_cancel(request)
    }
}

#[tokio::test]
async fn selected_child_send_keeps_unknown_effect_after_original_owner_loses_reply() -> Result<()> {
    let temp = private_temp()?;
    let f = Fixture::new(&temp)?;
    let origin = &f.run.origin;
    let parent = f
        .store
        .agent_execution_binding(&f.caller, origin.as_str())?;
    let create_key = OperationKey::new("private-child").unwrap();
    let child = f.store.host_agent_create(
        &f.caller,
        origin.as_str(),
        create_key.as_str(),
        &aw_store::AgentCreateContext {
            current_project_ref: origin.project_ref().into(),
            current_agent_ref: Some(origin.as_str().into()),
            binding: f.store.session(&f.caller, parent.session_id())?.binding,
            auto_sandbox_ref: None,
            request_id: None,
            execution_site: "local".into(),
        },
        Default::default(),
    )?;
    let bound = f
        .store
        .agent_execution_binding(&f.caller, &child.canonical_ref)?;
    let site = Site {
        session: bound.session_id().into(),
        branch: bound.branch_id().into(),
        target: child.canonical_ref,
    };
    let actor = aw_store::stable_user_principal(&f.store.current_user(&f.caller)?.user_id)?;
    let (agent, owner, _) = native::install(
        &f.store,
        &actor,
        &site,
        Arc::new(publication::channel(INITIAL).0),
        Behavior::Immediate,
    )?;
    f.router
        .register_live_owner(&site.target, owner.clone(), agent.tool_binding_authority())?;
    let lossy = Control::new(
        Service::from_store(f.store.clone()),
        f.caller.clone(),
        origin.as_str().into(),
        origin.project_ref().into(),
        Arc::new(LostSendReply(f.router.clone())),
    )?;
    let send = || {
        request(
            "child-send",
            Call::AgentsSend(SendTextRequest {
                agent_ref: AgentRef::new(&site.target).unwrap(),
                text: "follow-up".into(),
                expected_revision: None,
            }),
            Some("lost-follow-up"),
        )
    };
    assert!(matches!(
        lossy.dispatch_child_send(send(), &create_key).outcome,
        Outcome::Error(error) if error.code == ErrorCode::Unavailable && error.effect_state == EffectState::Unknown
    ));
    f.router.clear_live_owner(&site.target)?;
    let Some(HostOperationReceipt::Send {
        agent_ref,
        receipt: original,
    }) = f
        .store
        .host_operation_get(&f.caller, origin.as_str(), "lost-follow-up")?
    else {
        panic!("accepted send lost its operation")
    };
    assert_eq!(agent_ref, site.target);
    let receipt = f.control.dispatch_child_send(send(), &create_key);
    let ResultValue::AgentsSend(replay) = result(&receipt) else {
        panic!("expected send receipt")
    };
    assert_eq!(replay, &aw_control::InputSubmission::from(original));
    let queue = owner.queue_list()?;
    assert_eq!(queue.len(), 1);
    assert_eq!(replay.request_id, queue[0].request.request_id);
    Ok(())
}

#[tokio::test]
async fn lost_reply_reopens_original_member_but_not_matching_ordinary_send() -> Result<()> {
    let temp = private_temp()?;
    let (run, spec) = {
        let mut f = Fixture::new(&temp)?;
        f.spec.repetitions = 2;
        let (site, _agent, owner) = f.lane(&temp, "uncertain", Baseline, None)?;
        let target = AgentRef::new(&site.target).unwrap();
        let service = Service::from_store(f.store.clone());
        let ctx = origin(&f.caller, f.run.origin.as_str())?;
        let lossy = Control::new(
            service.clone(),
            f.caller.clone(),
            f.run.origin.as_str().to_owned(),
            f.run.origin.project_ref().to_owned(),
            Arc::new(LostSendReply(f.router.clone())),
        )?;
        assert!(f.control.trial_members(&f.run)?.is_empty());
        assert!(matches!(
            lossy.submit_trial(&f.run, &f.spec, 0, Baseline, 1, &target, CASES[0].0),
            Err(Error::Unavailable("accepted send reply lost"))
        ));
        assert_eq!(owner.queue_list()?.len(), 1);

        // Different valid spec, genuinely empty slot, live authorized receiver.
        // A digest in the derived send key alone would allow this second send.
        let mut changed = f.spec.clone();
        changed.initial_evidence = digest(&(INITIAL + 1));
        assert!(f
            .control
            .submit_trial(&f.run, &changed, 1, Baseline, 0, &target, CASES[1].0)
            .is_err());
        assert_eq!(owner.queue_list()?.len(), 1);

        // Even identical origin/key, recipient and text do not make the original
        // ordinary send a trial. A later submit must neither adopt nor duplicate it.
        let (site, mut agent, ordinary_owner) = f.lane(&temp, "ordinary", Baseline, None)?;
        let target = AgentRef::new(&site.target).unwrap();
        let text = CASES[0].0;
        let key = trial_send_key(&f.run, &f.spec, 0, Baseline, 0)?;
        let ordinary = service.agents().send(
            &ctx,
            key.as_str(),
            target.as_str(),
            text,
            None,
            f.router.as_ref(),
        )?;
        assert!(f
            .control
            .submit_trial(&f.run, &f.spec, 0, Baseline, 0, &target, text)
            .is_err());
        assert_eq!(ordinary_owner.queue_list()?.len(), 1);
        let admitted = ordinary_owner.admit_next_queued(&agent)?.unwrap();
        assert_eq!(admitted.request.request_id, ordinary.request_id);
        let turn = ordinary_owner
            .run_once(&mut agent, |_| Ok(()))
            .await?
            .unwrap();
        assert_eq!(turn.outcome, TurnOutcome::Completed);
        let execution = TurnRef::new(format!("{}/t:{}", target.as_str(), turn.id)).unwrap();
        // All non-membership evidence is genuine, even the baseline pin and task.
        f.control
            .settled_trial(&key, &execution, &f.spec.model, text)?;
        let mut impostor = f.control.trial_members(&f.run)?.pop().unwrap();
        impostor.repetition = 0;
        impostor.send_key = key;
        impostor.agent_ref = site.target;
        impostor.submission = (&ordinary_owner.queue_fact(&ordinary.request_id)?).into();
        assert_eq!(impostor.submission.state, QueueState::Settled);
        assert!(f
            .control
            .settled_member(&f.run, &f.spec, &impostor, text)
            .is_err());
        assert!(ordinary_owner.controls()?.is_empty());
        (f.run, f.spec)
    };

    // No writer, router, target ref, Input id, Turn or dispatch vector survives.
    let caller = PrincipalId::new("local")?;
    let store = SessionStore::open(&temp.0.join("store"))?;
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 1)?);
    let service = Service::from_store(store);
    let control = Control::new(
        service.clone(),
        caller.clone(),
        run.origin.as_str().to_owned(),
        run.origin.project_ref().to_owned(),
        router,
    )?;
    let members = control.trial_members(&run)?;
    let [member] = members.as_slice() else {
        panic!("only the uncertain accepted trial belongs to this run")
    };
    assert_eq!(
        (member.case_index, member.arm, member.repetition),
        (0, Baseline, 1)
    );
    assert_eq!(member.spec_digest, spec.digest().unwrap());
    assert_eq!(
        member.send_key,
        trial_send_key(&run, &spec, 0, Baseline, 1)?
    );
    assert_eq!(
        (member.submission.state, member.submission.turn_id),
        (QueueState::Pending, None)
    );
    assert_eq!(
        service.operations().get(
            &origin(&caller, run.origin.as_str())?,
            member.send_key.as_str()
        )?,
        Some(HostOperationReceipt::Send {
            agent_ref: member.agent_ref.clone(),
            receipt: member.submission.clone()
        })
    );
    Ok(())
}

#[tokio::test]
async fn cancel_member_reaches_only_its_parked_turn_and_replays_without_settling() -> Result<()> {
    let temp = private_temp()?;
    let f = Fixture::new(&temp)?;
    let (tx, parked) = oneshot::channel();
    let (old, mut agent, owner) = f.lane(&temp, "parked", Candidate, Some(tx))?;
    let (peer, mut sibling_agent, sibling) = f.lane(&temp, "sibling", Baseline, None)?;
    let (control, run, spec) = (&f.control, &f.run, &f.spec);
    for (arm, site) in [(Baseline, &peer), (Candidate, &old)] {
        control.submit_trial(
            run,
            spec,
            0,
            arm,
            0,
            &AgentRef::new(&site.target).unwrap(),
            CASES[0].0,
        )?;
    }
    let cancel = || control.cancel_trial(run, spec, 0, Candidate, 0);
    assert!(cancel().is_err(), "pending Input cannot name a Turn");
    assert!(control.cancel_trial(run, spec, 1, Candidate, 0).is_err());
    assert!(owner.controls()?.is_empty() && sibling.controls()?.is_empty());

    let other_origin = AgentRef::new(&peer.target).unwrap();
    let other = Control::new(
        Service::from_store(f.store.clone()),
        f.caller.clone(),
        peer.target.clone(),
        other_origin.project_ref().to_owned(),
        f.router.clone(),
    )?;
    assert!(other.trial_members(run).is_err());
    assert!(other
        .trial_members(&ExperimentRef {
            origin: other_origin,
            key: run.key.clone()
        })?
        .is_empty());

    let admitted = owner
        .admit_next_queued(&agent)?
        .expect("original pending Input");
    let id = admitted.claim.unwrap().turn_id;
    let peer_input = sibling.admit_next_queued(&sibling_agent)?.unwrap();
    assert_eq!(
        peer_input.claim.as_ref().unwrap().turn_id,
        id,
        "same Turn number, independent owners"
    );
    let execution = TurnRef::new(format!("{}/t:{id}", old.target)).unwrap();
    let service = Service::from_store(f.store.clone());
    let ctx = origin(&f.caller, run.origin.as_str())?;
    let old_key = trial_send_key(run, spec, 0, Candidate, 0)?;
    let cancel_key = aw_host::harness::evaluation::paired::trial_cancel_key(&old_key)?;
    assert!(service
        .operations()
        .get(&ctx, cancel_key.as_str())?
        .is_none());
    let (exit, receipt) = tokio::time::timeout(Duration::from_secs(12), async {
        let mut running = Box::pin(owner.run_once(&mut agent, |_| Ok(())));
        let (token, event) = tokio::select! {
            signal = parked => signal.expect("park after the native Write"),
            exit = &mut running => panic!("candidate ended before ToolResult: {exit:?}"),
        };
        assert_eq!(owner.hook_custody()?.unresolved_agent_hooks, 1);
        assert!(sibling
            .resolve_hook(token, HookFlow::Next(Some(event)))
            .is_err());
        let members = control.trial_members(run)?;
        let m = members.iter().find(|m| m.arm == Candidate).unwrap();
        assert_eq!(m.agent_ref, old.target);
        assert_eq!(m.submission.request_id, admitted.request.request_id);
        assert_eq!(
            (m.submission.state, m.submission.turn_id),
            (QueueState::Accepted, Some(id))
        );
        let mut changed = spec.clone();
        changed.initial_evidence = digest(&(INITIAL + 1));
        assert!(control
            .cancel_trial(run, &changed, 0, Candidate, 0)
            .is_err());
        assert!(other.cancel_trial(run, spec, 0, Candidate, 0).is_err());
        assert!(owner.controls()?.is_empty(), "no delayed or foreign cancel");
        let receipt = cancel()?;
        assert_eq!(
            (receipt.turn_id, receipt.state),
            (id, aw_store::ActorControlState::Applied)
        );
        assert_eq!(
            owner.queue_fact(&m.submission.request_id)?.state,
            QueueState::Accepted
        );
        assert_eq!(cancel()?, receipt);
        Result::Ok((running.await, receipt))
    })
    .await
    .expect("parked owner must receive the exact cancellation")?;
    assert_needs_inspection(exit);
    assert_eq!(owner.hook_custody()?, Default::default());
    let controls = owner.controls()?;
    let [original] = controls.as_slice() else {
        panic!("one exact original control")
    };
    assert_eq!(original.admission.request_id, receipt.request_id);
    assert_eq!(original.admission.turn_id, id);
    assert_eq!(
        original.admission.input_request_id,
        aw_store::queued_input_request_id(&old.session, &admitted.request.request_id)
    );
    assert_eq!(
        service.operations().get(&ctx, cancel_key.as_str())?,
        Some(HostOperationReceipt::Cancel {
            agent_ref: old.target.clone(),
            receipt: receipt.clone()
        })
    );
    assert!(sibling.controls()?.is_empty());

    // No live route needed for replay. Applied is still not Input settlement,
    // and cancelling the parked result does not erase the call or its Write.
    f.router.clear_live_owner(&old.target)?;
    assert_eq!(cancel()?, receipt);
    assert_eq!(
        owner.queue_fact(&admitted.request.request_id)?.state,
        QueueState::Accepted
    );
    assert!(control
        .settled_trial(&old_key, &execution, &spec.model, CASES[0].0)
        .is_err());
    assert_eq!(
        service
            .harnesses()
            .for_turn(&ctx, execution.as_str())?
            .unwrap()
            .revision,
        spec.candidate.as_str()
    );
    let history = f
        .store
        .read_agent_branch_view(&f.caller, &old.session, &old.branch)?
        .history;
    let [turn] = history.turns.as_slice() else {
        panic!("one original candidate Turn")
    };
    assert_eq!(
        (turn.id, turn.outcome, turn.needs_reconciliation),
        (id, TurnOutcome::Cancelled, true)
    );
    assert!(
        matches!(turn.tool_records.as_slice(), [w] if w.status == ToolStatus::Succeeded && w.output.as_ref().unwrap().content == "published 1")
    );
    let usage = f.store.usage(&f.caller, &old.session)?;
    assert_eq!(
        (usage.model_calls, usage.input_tokens, usage.output_tokens),
        (1, Some(7), Some(3))
    );

    let peer_turn = sibling
        .run_once(&mut sibling_agent, |_| Ok(()))
        .await?
        .unwrap();
    assert_eq!(peer_turn.id, peer_input.claim.unwrap().turn_id);
    assert_eq!(peer_turn.outcome, TurnOutcome::Completed);
    assert_eq!(peer_turn.answer, "published 1"); // isolated writer, not R1's publication
    let rows = control.trial_members(run)?;
    assert_eq!(rows.len(), 2);
    for m in rows {
        let (site, request, state) = match m.arm {
            Candidate => (&old, &admitted.request.request_id, QueueState::Accepted),
            Baseline => (&peer, &peer_input.request.request_id, QueueState::Settled),
        };
        assert_eq!(
            (&m.agent_ref, &m.submission.request_id, m.submission.state),
            (&site.target, request, state)
        );
    }
    Ok(())
}
