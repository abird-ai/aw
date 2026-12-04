use super::*;
use aw_agent_core::{ComponentVersion, Error, Result, Usage};

// Local fixture with known nonzero usage on both sides of the journaled Write.
#[derive(Default)]
struct MeteredCounter(AtomicUsize);

impl Provider for MeteredCounter {
    fn supports_tools(&self) -> bool {
        true
    }

    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        panic!("expected Tool-capable invocation")
    }

    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        specs: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            let mut reply = CounterProvider
                .stream_tools(messages, model, specs, sink)
                .await?;
            reply.meta.usage = Usage {
                input_tokens: Some(7),
                output_tokens: Some(3),
            };
            Ok(reply)
        })
    }
}

#[tokio::test]
async fn cold_bind_native_refuses_to_recreate_lost_shared_state() -> Result<()> {
    let HarnessSession {
        temp,
        store,
        caller,
        session,
        branch,
        project,
        canonical,
    } = harness_session();
    let context = CallContext::from_trusted_host(&caller, &canonical, &project)?;
    let turn_ref = format!("{canonical}/t:1");
    let mut graph = base_definition();
    graph.limits.max_tool_calls = 1;
    let state = ComponentRef {
        role: ComponentRole::State,
        id: "counter".into(),
        ..graph.toolset.clone()
    };
    let tool = ComponentRef {
        role: ComponentRole::Tool,
        owner: "trusted-host".into(),
        id: INCREMENT.into(),
        revision: "counter-v1".into(),
        contract_version: 1,
    };
    graph
        .components
        .iter_mut()
        .find(|b| b.component == graph.toolset)
        .unwrap()
        .dependencies
        .extend([tool.clone(), state.clone()]);
    graph
        .components
        .extend([tool, state.clone()].map(|component| ComponentBinding {
            component,
            dependencies: vec![],
        }));
    let contract = StateContract {
        owner: state.owner.clone(),
        namespace: "counters".into(),
        key: "total".into(),
        scope: StateScope::SharedService("metrics".into()),
        schema_version: 1,
        semantic_contract: "count-v1".into(),
    };

    let load = |db: &SessionStore, provider: Arc<MeteredCounter>| -> Result<_> {
        let increment = Arc::new(IncrementTool::default());
        let mut agent = Agent::builder(provider, AgentOptions::new("fixture", "model"))
            .versioned_tool(increment.clone(), ComponentVersion::new("counter-v1", 1)?)
            .build()?;
        attach_journal(&mut agent, db, &caller, &canonical, &session.id, &branch.id);
        Ok((agent, increment))
    };
    // Neither issuer, selected route/tool nor State allocation is reused on reopen.
    let prepare = |agent: &Agent, publisher: Arc<publication::Publisher<u64>>| -> Result<_> {
        let registry = ExtensionRegistry::new();
        let authority = agent.tool_binding_authority();
        let tools = Arc::new(authority.select_tools(&[INCREMENT])?);
        let route = agent
            .provider_accounts()
            .select(&caller, "fixture", "model")?;
        let ((cx, strategy), counter) = registry.register(&state.owner, Some(0), |r| {
            Ok((
                register_programs(
                    r,
                    "native-v1",
                    "context-v1",
                    SERIAL_STRATEGY,
                    Arc::new(authority.select_tools(&[])?),
                    Default::default(),
                )?,
                r.state(&state.id, &state.revision, 1, contract.clone(), publisher)?,
            ))
        })?;
        let frozen = FrozenComponents::from_resolved(
            graph.components.clone(),
            &registry.snapshot()?,
            |r| {
                r.context(&graph.context, &cx)?;
                r.loop_strategy(&graph.strategy, &strategy)?;
                r.route(&graph.route, &route)?;
                r.toolset(&graph.toolset, &tools)?;
                r.state(&state, &counter, &contract)?;
                Ok(())
            },
        )?;
        Ok(frozen
            .prepare(graph.clone())?
            .prepared
            .expect("all exact components resolved"))
    };
    let check_evidence = |db: &SessionStore, binding: &aw_store::HarnessBinding| -> Result<()> {
        let service = Service::from_store(db.clone());
        let facet = service.harnesses();
        assert_eq!(facet.binding(&context, &canonical)?.as_ref(), Some(binding));
        assert_eq!(facet.for_turn(&context, &turn_ref)?.as_ref(), Some(binding));
        assert!(service
            .jobs()
            .get(&context, &format!("{canonical}/t:2"))?
            .is_none());
        let usage = db.usage(&caller, &session.id)?;
        assert_eq!(
            (
                usage.model_calls,
                usage.input_tokens,
                usage.output_tokens,
                usage.calls_without_complete_usage
            ),
            (2, Some(14), Some(6), 0)
        );
        Ok(())
    };

    let (binding, old_owner, old_process) = {
        let service = Service::from_store(store.clone());
        let facet = service.harnesses();
        let receipt = facet.prepare(&context, "counter", graph.clone())?;
        let provider = Arc::new(MeteredCounter::default());
        let (mut agent, tool) = load(&store, provider.clone())?;
        let publisher = Arc::new(publication::channel(40_u64).0);
        let prepared = prepare(&agent, publisher.clone())?;
        let binding = facet.bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut agent,
        )?;
        agent.permit_registered_host_tool(caller.clone(), INCREMENT)?;
        *tool.0.lock().unwrap() = Some(Arc::new(
            prepared.bind_state_writer(&agent, &caller, INCREMENT, &state)?,
        ));
        let turn = increment(&mut agent).await;
        assert_eq!((turn.id, turn.outcome), (1, Outcome::Completed));
        let value = publisher.current()?;
        assert_eq!((value.generation, value.value), (1, 41));
        assert_eq!(provider.0.load(Ordering::Relaxed), 2);
        check_evidence(&store, &binding)?;
        (
            binding,
            Arc::downgrade(&publisher),
            agent.journal_owner_incarnation().unwrap().to_owned(),
        )
    };
    drop(store);
    assert!(
        old_owner.upgrade().is_none(),
        "no warm publisher may survive"
    );

    let reopened = SessionStore::open(&temp.0)?;
    check_evidence(&reopened, &binding)?;
    let provider = Arc::new(MeteredCounter::default());
    let (mut receiver, _) = load(&reopened, provider.clone())?;
    assert_ne!(receiver.journal_owner_incarnation().unwrap(), old_process);
    let replacement = Arc::new(publication::channel(0_u64).0);
    let fresh = replacement.current()?;
    assert_eq!((fresh.generation, fresh.value), (0, 0));
    let prepared = prepare(&receiver, replacement.clone())?;
    assert_eq!(prepared.digest(), binding.digest);
    let service = Service::from_store(reopened.clone());
    let facet = service.harnesses();
    assert_eq!(
        prepared.definition(),
        &facet.get(&context, &binding.revision)?.definition
    );
    let before = receiver.options().system_prompt.clone();
    assert!(receiver.harness_execution_pin().is_none());
    let result = facet.bind_native(
        &context,
        &canonical,
        &binding.revision,
        &prepared,
        &mut receiver,
    );
    assert!(
        matches!(
            result,
            Err(Error::Unavailable(
                "native State recovery is required before restoring this harness"
            ))
        ),
        "{result:?}"
    );
    assert!(receiver.harness_execution_pin().is_none());
    assert!(receiver.frozen_provider_selection()?.is_none());
    assert_eq!(receiver.options().system_prompt, before);
    assert!(Arc::ptr_eq(&fresh, &replacement.current()?));
    assert_eq!(provider.0.load(Ordering::Relaxed), 0);
    check_evidence(&reopened, &binding)
}
