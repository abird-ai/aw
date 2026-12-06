use super::*;
use crate::agent_lifecycle::{HostAgentClose, RootAgentClose};
use aw_agent_core::{provider::ModelFuture, ModelReply, TurnJournal, TurnStart};
use aw_tools_adapter::events::{EventRouter, EventRouterSlot};

/// The bound driver must pick up a normal EventInput with no manual scan or poll.
#[tokio::test]
async fn general_subscription_wakes_a_live_recipient() {
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    struct Recipient(tokio::sync::mpsc::UnboundedSender<String>);
    impl Provider for Recipient {
        fn supports_tools(&self) -> bool {
            true
        }
        fn stream_tools<'a>(
            &'a self,
            messages: &'a [Message],
            model: &'a str,
            _: &'a [ToolSpec],
            sink: &'a mut DeltaSink<'_>,
        ) -> ModelFuture<'a> {
            Box::pin(async move {
                Ok(ModelReply {
                    meta: self.stream(messages, model, sink).await?,
                    tool_calls: vec![],
                    provider_context: None,
                })
            })
        }
        fn stream<'a>(
            &'a self,
            messages: &'a [Message],
            _: &'a str,
            sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async move {
                let prompt = messages
                    .iter()
                    .rev()
                    .find(|m| m.role == aw_agent_core::Role::User)
                    .unwrap();
                self.0.send(prompt.content.clone()).unwrap();
                sink("received")?;
                Ok(CompletionMeta {
                    finish_reason: "stop".into(),
                    usage: Default::default(),
                })
            })
        }
    }
    let dir = Temp(crate::test_support::temp_dir("events-live-recipient"));
    let store = SessionStore::open(&dir.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let workspace = |name: &str| {
        let root = dir.0.join(name);
        aw_platform::ensure_private_dir(&root).unwrap();
        SessionBinding {
            working_directory: root.clone(),
            tool_root: root,
            ..binding()
        }
    };
    let (recipient, branch) = store
        .create(&actor, "recipient", workspace("recipient"))
        .unwrap();
    let recipient = store
        .agent_binding(&actor, &recipient.id, &branch.id)
        .unwrap();
    let root = Router::canonical(&recipient);
    let (source, branch) = store
        .create(&actor, "publisher", workspace("publisher"))
        .unwrap();
    let source = store.agent_binding(&actor, &source.id, &branch.id).unwrap();
    let subject =
        aw_control::events::EventSubject::from_resource_ref(&Router::canonical(&source), "#ready")
            .unwrap();
    let router = Arc::new(Router::new(store.clone(), actor.clone(), 8).unwrap());
    let slot = Arc::new(EventRouterSlot::default());
    slot.replace(router.clone()).unwrap();
    let (tx, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut agent = Agent::builder(
        Arc::new(Recipient(tx)),
        AgentOptions::new("fixture", "model"),
    )
    .account(
        aw_agent_core::AccountDescriptor::personal(
            "fixture",
            actor.clone(),
            "local",
            ["model".into()],
        ),
        actor.clone(),
        "local",
    )
    .build()
    .unwrap();
    let [_, subscribe] = aw_tools_adapter::events::model_tools(slot);
    agent.register_host_tool(subscribe.clone()).unwrap();
    let selection = agent
        .provider_accounts()
        .select(&actor, "fixture", "model")
        .unwrap();
    let (view, journal) = store
        .activate(&actor, &recipient.session_id, &recipient.branch_id)
        .unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(&actor, &root).unwrap())
        .unwrap();
    let owner = crate::actor_owner::Service::attach_for_agent(
        store.clone(),
        &recipient.session_id,
        &recipient.branch_id,
        &agent,
    )
    .unwrap();
    router
        .register_live_owner(&root, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let close = Arc::new(
        RootAgentClose::new(
            store.clone(),
            actor.clone(),
            root.clone(),
            owner,
            None,
            router.clone(),
        )
        .unwrap(),
    );
    let close = HostAgentClose::new(store.clone(), actor.clone(), close, router.clone()).unwrap();
    let driver = close.start_driver(agent, selection).unwrap();
    let args = json!({"subject":subject,"enabled":true});
    let result = subscribe
        .execute(context(&actor, &recipient, ToolEffect::Control), &args)
        .await
        .unwrap();
    assert!(!result.is_error, "{}", result.content);
    let rules = store
        .events_subscriptions_list(&actor, &root, None, 8)
        .unwrap();
    assert_eq!(rules.len(), 1);
    assert!(rules[0].authority_ref.starts_with("jwa_"), "{rules:?}");
    let ctx = context(&actor, &source, ToolEffect::Control);
    let (_, journal) = store
        .activate(&actor, &source.session_id, &source.branch_id)
        .unwrap();
    journal
        .begin(TurnStart {
            turn_id: ctx.turn_id,
            prompt: "publish".into(),
            identity: ctx.identity.clone(),
        })
        .await
        .unwrap();
    let publication = EventRouter::publish(router.as_ref(), &ctx, "#ready", None, None).unwrap();
    let prompt = match tokio::time::timeout(Duration::from_secs(5), received.recv()).await {
        Ok(Some(prompt)) => prompt,
        outcome => {
            let stopped = tokio::task::spawn_blocking(move || driver.shutdown()).await;
            panic!("recipient driver stopped before inference: {outcome:?}, {stopped:?}");
        }
    };
    assert!(prompt.contains("#ready"), "{prompt}");
    assert_eq!(
        EventRouter::publish(router.as_ref(), &ctx, "#ready", None, None).unwrap(),
        publication
    );
    // A portable publish on the same bound host drives the same original queue.
    let source_ref = Router::canonical(&source);
    let project = source_ref.rsplit_once("/a:").unwrap().0.to_owned();
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store.clone()),
        actor.clone(),
        source_ref,
        project,
        router.clone(),
    )
    .unwrap();
    let request = aw_control::Request::new(
        aw_control::RequestId::new("portable").unwrap(),
        aw_control::Call::EventsPublish(aw_control::events::PublishEventRequest {
            subject: subject.clone(),
        }),
        Some(aw_control::OperationKey::new("second-marker").unwrap()),
    )
    .unwrap();
    let published = control.dispatch(request.clone());
    assert!(
        matches!(
            published.outcome,
            aw_control::Outcome::Result(aw_control::ResultValue::EventsPublish(_))
        ),
        "{published:?}"
    );
    assert_eq!(control.dispatch(request), published);
    let prompt = tokio::time::timeout(Duration::from_secs(5), received.recv())
        .await
        .expect("portable marker did not wake the same recipient")
        .unwrap();
    assert!(prompt.contains("#ready"), "{prompt}");
    tokio::task::spawn_blocking(move || driver.shutdown())
        .await
        .unwrap()
        .unwrap();
    let inputs = store
        .actor_queue_list(&actor, &recipient.session_id)
        .unwrap();
    assert_eq!(inputs.len(), 2, "one durable input per distinct Event");
}
