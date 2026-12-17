#![cfg(all(unix, feature = "process-handlers"))]
use aw_agent_core::{CancellationToken, Error, ExtensionRegistry, PrincipalId};
use aw_extensions::{install_process_handler, Options, ProcessInvocation};
use aw_host::process_handler::ProcessHandlerBinding;
use aw_store::{
    EventHandlerAuthority, EventHandlerPoll, EventHandlerStart, EventHandlerState, SessionBinding,
    SessionStore,
};
use aw_store_api::SessionBackend as _;
use aw_tools::event_subject::{EventPattern, EventSubject};
use serde_json::json;
use std::time::Duration;
use tokio::time::Instant;

#[cfg(feature = "process-handler-events")]
#[path = "process_handler/event_page.rs"]
mod event_page;

fn delivery(poll: EventHandlerPoll) -> Box<aw_store::EventHandlerDelivery> {
    let EventHandlerPoll::Delivery(item) = poll else {
        panic!("expected pending delivery: {poll:?}");
    };
    item
}

fn event_source() -> (SessionStore, PrincipalId, String) {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("internal:fixture:process-handler").unwrap();
    let agent = create_agent(&store, &actor, None);
    (store, actor, agent)
}

fn create_agent(store: &SessionStore, actor: &PrincipalId, workspace: Option<&str>) -> String {
    let (session, branch) = store
        .create_in_workspace(
            actor,
            "events",
            SessionBinding {
                working_directory: "/tmp".into(),
                tool_root: "/tmp".into(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
            None,
            workspace,
            None,
        )
        .unwrap();
    let b = store.agent_binding(actor, &session.id, &branch.id).unwrap();
    format!(
        "/d:{}/i:{}/p:{}/a:{}",
        b.domain_handle, b.identity_handle, b.project_handle, b.agent_handle
    )
}

fn review_options(manifest: &serde_json::Value, mode: &str) -> Options {
    Options {
        abi: Some(3),
        processes: vec!["review=/bin/sh".into()],
        pins: vec!["review=v1".into()],
        child_args: vec![
            concat!(
                "review=",
                env!("CARGO_MANIFEST_DIR"),
                "/tests/process_handler_peer.sh"
            )
            .into(),
            format!("review={manifest}"),
            format!("review={mode}"),
        ],
        ..Default::default()
    }
}

#[tokio::test]
async fn handler_loss_suspends_only_its_receipt_owner_and_reload_never_replays_delivery() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("internal:fixture:process-handler").unwrap();
    let workspace = store.create_workspace(&actor, None, "review").unwrap();
    let agent = create_agent(&store, &actor, Some(&workspace.id));
    let (project, _) = agent.rsplit_once("/a:").unwrap();
    let selector = EventPattern::parse_absolute(&format!(
        "{}.a:*.e:#ready",
        project.trim_start_matches('/').replace('/', ".")
    ))
    .unwrap();
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:process:review", 1).unwrap();
    let def = json!({"owner":"review","role":"event_handler","id":"indexer","revision":"r1","contract_version":2});
    let manifest = json!({"name":"review","revision":"v1","definitions":[{"definition":def,"input_schema":{"type":"object","required":["n","receipt"]},"result_schema":{"type":"string"},"requested_ports":[]}]});
    // One callback then exit or wait: neither peer has any independent Event read or ACK port.
    let options = |mode| review_options(&manifest, mode);
    let pin = serde_json::from_value(def).unwrap();
    let registry = ExtensionRegistry::new();
    let schema = std::num::NonZeroU32::new(7).unwrap();
    let key = install_process_handler(&registry, 0, &options("exit"), &pin, &selector, schema)
        .await
        .unwrap();
    let component = key
        .component_version()
        .expect("selected Handler member pin");
    assert_eq!(
        (
            component.implementation_revision(),
            component.contract_version(),
            key.schema_version()
        ),
        ("r1", 2, 7)
    );
    #[cfg(feature = "harness")]
    {
        use aw_control::{ComponentBinding, ComponentRef, ComponentRole};
        let snapshot = registry.snapshot().unwrap();
        let original = snapshot.event_handler(&key).unwrap();
        let resolve = |revision: &str, interface, delivery: Option<u32>| {
            let pin = ComponentRef {
                role: ComponentRole::EventHandler,
                owner: "review".into(),
                id: "indexer".into(),
                revision: revision.into(),
                contract_version: interface,
            };
            aw_host::FrozenComponents::from_resolved(
                vec![ComponentBinding {
                    component: pin.clone(),
                    dependencies: vec![],
                }],
                &snapshot,
                |resolver| {
                    let handler = match delivery {
                        Some(schema) => resolver.event_handler_with_schema(&pin, &key, schema)?,
                        None => resolver.event_handler(&pin, &key)?,
                    };
                    assert!(std::sync::Arc::ptr_eq(&handler, &original));
                    Ok(handler)
                },
            )
        };
        assert!(resolve("r1", 2, Some(7)).is_ok());
        assert!(resolve("v1", 2, Some(7)).is_err()); // package, not member
        assert!(resolve("r1", 7, Some(7)).is_err()); // delivery schema, not interface
        assert!(resolve("r1", 2, Some(8)).is_err());
        assert!(resolve("r1", 2, None).is_err());
    }
    let start = EventHandlerStart::Now;
    let (active, mut binding) =
        ProcessHandlerBinding::attach(&store, &registry, &key, &authority, start).unwrap();
    assert_eq!((active.activation_generation, key.schema_version()), (1, 7));
    assert!(ProcessHandlerBinding::attach(&store, &registry, &key, &authority, start).is_err());
    let definition = key.descriptor();
    let late = store
        .events_handler_prepare_suspend(&definition, &authority, 1)
        .unwrap();
    let publish = |n| {
        store
            .events_publish(&actor, &agent, "#ready", Some(&json!({"n":n})))
            .unwrap()
    };
    let poll = |binding: &ProcessHandlerBinding| delivery(binding.poll(&authority).unwrap());
    publish(1);
    let first = poll(&binding);
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: &cancel,
        nested_calls: 0,
        setting: None,
    };
    let released = |d: &aw_store::EventHandlerDelivery| {
        json!({"receipt":d.receipt,"n":d.event.data.as_ref().unwrap()["n"]})
            .try_into()
            .unwrap()
    };
    assert_eq!(
        binding
            .handler()
            .invoke(ctx(), released(&first))
            .await
            .unwrap()
            .unwrap()
            .get(),
        "received"
    );
    let suspended = tokio::time::timeout(
        Duration::from_secs(3),
        binding.suspend_on_retirement(&authority),
    )
    .await
    .expect("observe the original leader's exit; never treat timeout as exit")
    .unwrap()
    .unwrap();
    assert_eq!(suspended.state, EventHandlerState::Suspended);
    assert_eq!(
        store.events_handler_poll(&definition, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
    assert!(binding.suspend_if_retired(&authority).unwrap().is_none());
    assert!(binding.poll(&authority).is_err());
    assert!(binding.ack(&authority, &first.receipt).is_err());

    // Equal metadata from a fresh registry is not a new durable registration revision.
    let foreign = ExtensionRegistry::new();
    let alias = install_process_handler(&foreign, 0, &options("wait"), &pin, &selector, schema)
        .await
        .unwrap();
    assert_eq!(alias.descriptor(), definition);
    assert!(matches!(
        ProcessHandlerBinding::attach(&store, &foreign, &alias, &authority, start),
        Err(Error::Conflict(_))
    ));
    registry
        .event_handlers()
        .remove(&key, Some(key.registration_revision()))
        .unwrap();
    let incompatible = install_process_handler(
        &registry,
        registry.revision().unwrap(),
        &options("wait"),
        &pin,
        &selector,
        std::num::NonZeroU32::new(8).unwrap(),
    )
    .await
    .unwrap();
    assert!(matches!(
        ProcessHandlerBinding::attach(&store, &registry, &incompatible, &authority, start),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        store.events_handler_poll(&definition, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
    registry
        .event_handlers()
        .remove(&incompatible, Some(incompatible.registration_revision()))
        .unwrap();
    let next = install_process_handler(
        &registry,
        registry.revision().unwrap(),
        &options("wait"),
        &pin,
        &selector,
        schema,
    )
    .await
    .unwrap();
    // Withdrawal after resolution must not bind the suspended cursor to
    // the stale Process, even if its implementation is still alive.
    {
        let reader = registry.event_handlers().reader().unwrap();
        let resolved = reader.get(&next).unwrap();
        registry.event_handlers().remove(&next, None).unwrap();
        assert!(!resolved.retired().unwrap());
        assert!(matches!(
            store.events_handler_attach_executor(&reader, &next, &authority, start),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Suspended
        );
    }
    let next = install_process_handler(
        &registry,
        registry.revision().unwrap(),
        &options("close-output"),
        &pin,
        &selector,
        schema,
    )
    .await
    .unwrap();
    let (resumed, mut binding) =
        ProcessHandlerBinding::attach(&store, &registry, &next, &authority, start).unwrap();
    assert_eq!(resumed.activation_generation, active.activation_generation);
    assert!(matches!(late.suspend(&authority), Err(Error::Conflict(_))));
    assert!(store
        .events_handler_ack(&definition, &authority, &first.receipt)
        .is_err());
    assert_eq!(poll(&binding), first);
    // The host inspected the successful result; ACK separately, without a second delivery.
    assert!(binding.ack(&authority, &first.receipt).unwrap().advanced);
    // A valid answer followed by EOF does not imply leader exit. Arm
    // supervision first; no extra invocation should be needed to wake it.
    publish(2);
    let second = poll(&binding);
    let live = registry.snapshot().unwrap().event_handler(&next).unwrap();
    let (suspension, reply) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(biased;
            binding.suspend_on_retirement(&authority),
            live.invoke(ctx(), released(&second))
        )
    })
    .await
    .expect("closed protocol output must wake supervision while the leader lives");
    assert_eq!(reply.unwrap().unwrap().get(), "received");
    assert_eq!(
        suspension.unwrap().unwrap().state,
        EventHandlerState::Suspended
    );
    registry.event_handlers().remove(&next, None).unwrap();
    let next = install_process_handler(
        &registry,
        registry.revision().unwrap(),
        &options("wait"),
        &pin,
        &selector,
        schema,
    )
    .await
    .unwrap();
    let (_, mut binding) =
        ProcessHandlerBinding::attach(&store, &registry, &next, &authority, start).unwrap();
    let definition = next.descriptor();
    assert_eq!(poll(&binding), second);
    assert!(binding.ack(&authority, &second.receipt).unwrap().advanced);
    publish(3);
    let third = poll(&binding);
    let live = registry.snapshot().unwrap().event_handler(&next).unwrap();
    let call = live.invoke(ctx(), released(&third));
    tokio::pin!(call);
    tokio::select! { biased; _ = &mut call => panic!("peer should withhold its reply"), () = std::future::ready(()) => () }
    assert!(
        binding.suspend_if_retired(&authority).unwrap().is_none(),
        "busy is not loss"
    );
    // Cancelling supervision while the invocation is busy must leave its
    // suspension target and the dispatched callback alone.
    tokio::select! {
        biased;
        result = binding.suspend_on_retirement(&authority) => panic!("premature loss: {result:?}"),
        () = std::future::ready(()) => (),
    }
    assert_eq!(poll(&binding), third);
    cancel.cancel();
    assert!(matches!(call.await, Err(Error::Cancelled)));
    assert!(matches!(
        binding.poll(&authority),
        Err(Error::Unavailable("selected EventHandler process retired"))
    ));
    // A retired Process cannot take active delivery, but cannot hide a
    // factual placement loss from the original attachment either.
    store
        .archive_workspace(&actor, None, &workspace.id)
        .unwrap();
    assert_eq!(binding.poll(&authority).unwrap(), EventHandlerPoll::Lagged);
    assert_eq!(
        binding
            .suspend_if_retired(&authority)
            .unwrap()
            .unwrap()
            .state,
        EventHandlerState::Lagged
    );
    assert_eq!(
        store.events_handler_poll(&definition, &authority).unwrap(),
        EventHandlerPoll::Lagged
    );
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_handler_receives_only_released_count_and_does_not_ack() {
    run_ready(Ready::Count).await;
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_mixed_peer_routes_named_twins_without_sharing_setting_or_ack() {
    run_ready(Ready::Mixed).await;
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_handler_model_reads_require_a_live_release_and_do_not_ack() {
    run_ready(Ready::Models).await;
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_typed_action_and_handler_keep_their_input_and_grants() {
    run_ready(Ready::TypedMixed).await;
}

enum Ready {
    Count,
    Mixed,
    TypedMixed,
    Models,
}

fn ready_options(revision: &str, argument: Option<&str>) -> Options {
    node_options("ready", "ready.mts", revision, argument)
}

fn node_options(name: &str, script: &str, revision: &str, argument: Option<&str>) -> Options {
    let mut options = Options {
        abi: Some(3),
        pins: vec![format!("{name}={revision}")],
        processes: vec![format!("{name}={}", std::env::var("AW_NODE").unwrap())],
        child_args: vec![format!(
            "{name}={}/../../examples/process-extension-ts/{script}",
            env!("CARGO_MANIFEST_DIR")
        )],
        ..Default::default()
    };
    options
        .child_args
        .extend(argument.map(|arg| format!("{name}={arg}")));
    options
}

async fn run_ready(offer: Ready) {
    use aw_agent_core::extension_registry::authoring::Action;
    use aw_extensions::{install_process_callbacks, ReleasedSetting, SelectedProcessHandler};
    let (store, actor, agent) = event_source();
    let registry = ExtensionRegistry::new();
    let (options, revision) = match offer {
        Ready::Count => (ready_options("demo.1", None), "v1"),
        Ready::Mixed => (ready_options("demo.2", Some("--with-action")), "v1"),
        Ready::TypedMixed => (ready_options("demo.5", Some("--typed-action")), "v1"),
        Ready::Models => (ready_options("demo.4", Some("--with-models")), "v2"),
    };
    let selector = EventPattern::from(EventSubject::from_resource_ref(&agent, "#ready").unwrap());
    let pin = |role, revision| {
        serde_json::from_value(
            json!({"owner":"ready","role":role,"id":"report","revision":revision,"contract_version":1}),
        )
        .unwrap()
    };
    let handler = pin("event_handler", revision);
    let schema = std::num::NonZeroU32::new(1).unwrap();
    let typed_action = matches!(offer, Ready::TypedMixed);
    let (key, action) = if matches!(offer, Ready::Mixed | Ready::TypedMixed) {
        let installed = install_process_callbacks(
            &registry,
            0,
            &options,
            &[pin("action", if typed_action { "v2" } else { "v1" })],
            SelectedProcessHandler {
                definition: &handler,
                selector: &selector,
                delivery_schema: schema,
            },
        )
        .await
        .unwrap();
        (
            installed.handler,
            Some(
                registry
                    .snapshot()
                    .unwrap()
                    .action(&installed.actions[0])
                    .unwrap(),
            ),
        )
    } else {
        (
            install_process_handler(&registry, 0, &options, &handler, &selector, schema)
                .await
                .unwrap(),
            None,
        )
    };
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:fixture:ready", 1).unwrap();
    let (active, binding) =
        ProcessHandlerBinding::attach(&store, &registry, &key, &authority, EventHandlerStart::Now)
            .unwrap();
    store
        .events_publish(
            &actor,
            &agent,
            "#ready",
            Some(&json!({"count":3,"note":"not released to peer"})),
        )
        .unwrap();
    let definition = key.descriptor();
    let first = delivery(binding.poll(&authority).unwrap());
    let data = first.event.data.as_ref().unwrap();
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: &cancel,
        nested_calls: 0,
        setting: None,
    };
    assert!(matches!(
        binding
            .handler()
            .invoke(ctx(), data.clone().try_into().unwrap())
            .await,
        Err(Error::Denied("callback input fails selected schema"))
    ));
    let released = json!({"count":data["count"]});
    if matches!(offer, Ready::Models) {
        check_handler_model_release(binding.handler(), &actor, &released).await;
    } else {
        let report = binding
            .handler()
            .invoke(ctx(), released.try_into().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(report.get(), "Ready: 3");
    }
    let binding = if let Some(action) = action {
        assert!(!binding.handler().retired().unwrap());
        registry
            .event_handlers()
            .remove(&key, Some(key.registration_revision()))
            .unwrap();
        // Removal is not suspension, even while the peer remains live.
        assert!(matches!(
            binding.poll(&authority),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        assert!(matches!(
            binding.ack(&authority, &first.receipt),
            Err(Error::Denied("EventHandler handle is stale"))
        ));
        let suspended = binding.suspend(&authority).unwrap().unwrap();
        assert_eq!(suspended.state, EventHandlerState::Suspended);
        assert_eq!(
            suspended.activation_generation,
            active.activation_generation
        );
        assert_eq!(
            store.events_handler_poll(&definition, &authority).unwrap(),
            EventHandlerPoll::Suspended
        );
        assert!(matches!(
            store.events_handler_ack(&definition, &authority, &first.receipt),
            Err(Error::Denied("EventHandler is not active"))
        ));

        // The same Process still serves the separately released sibling Action.
        if typed_action {
            assert!(matches!(
                action
                    .run(ctx(), json!({"count":3}).try_into().unwrap())
                    .await,
                Err(Error::Denied("callback input fails selected schema"))
            ));
        }
        let note = || {
            (if typed_action {
                json!({"title":"review"})
            } else {
                json!("review")
            })
            .try_into()
            .unwrap()
        };
        let no_release = ProcessInvocation {
            nested_calls: 1,
            ..ctx()
        };
        let fault = action.run(no_release, note()).await.unwrap().unwrap_err();
        assert_eq!(
            serde_json::to_value(fault).unwrap(),
            json!("permission_denied")
        );
        let prefix = ReleasedSetting {
            key: serde_json::from_value(json!("prefix")).unwrap(),
            value: Some(serde_json::from_value(json!("Operator")).unwrap()),
        };
        let released = ProcessInvocation {
            setting: Some(&prefix),
            nested_calls: 1,
            ..ctx()
        };
        assert_eq!(
            action.run(released, note()).await.unwrap().unwrap().get(),
            "Operator: review"
        );
        let fresh = install_process_handler(
            &registry,
            registry.revision().unwrap(),
            &ready_options("demo.1", None),
            &handler,
            &selector,
            schema,
        )
        .await
        .unwrap();
        let (resumed, replacement) = ProcessHandlerBinding::attach(
            &store,
            &registry,
            &fresh,
            &authority,
            EventHandlerStart::Now,
        )
        .unwrap();
        assert_eq!(resumed.activation_generation, active.activation_generation);
        replacement
    } else {
        binding
    };
    let poll = || binding.poll(&authority).unwrap();
    let EventHandlerPoll::Delivery(pending) = poll() else {
        panic!("callback must not ACK")
    };
    assert_eq!(pending, first);
    assert!(binding.ack(&authority, &first.receipt).unwrap().advanced);
    assert_eq!(poll(), EventHandlerPoll::Empty);
}

async fn check_handler_model_release(
    handler: &aw_extensions::ProcessHandler,
    actor: &PrincipalId,
    data: &serde_json::Value,
) {
    use aw_agent_core::{
        AccountDescriptor, CompletionFuture, DeltaSink, Message, Provider, ProviderAccounts,
    };
    struct NoInference;
    impl Provider for NoInference {
        fn stream<'a>(
            &'a self,
            _: &'a [Message],
            _: &'a str,
            _: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            panic!("Handler model inspection must not run inference")
        }
    }
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: &cancel,
        nested_calls: 1,
        setting: None,
    };
    let input = || data.clone().try_into().unwrap();
    let accounts = ProviderAccounts::new("fixture-site").unwrap();
    let descriptor = AccountDescriptor::personal(
        "fixture-account",
        actor.clone(),
        "fixture-site",
        ["draft", "private"].map(String::from),
    );
    let install = || {
        accounts
            .register(descriptor.clone(), std::sync::Arc::new(NoInference))
            .unwrap()
    };
    let select = || accounts.select(actor, "fixture-account", "draft").unwrap();
    install();
    let old = select();
    let stale = ctx().with_models(actor, &old, &[]).unwrap();
    accounts.revoke("fixture-account").unwrap();
    install();
    let denied = handler.invoke(stale, input()).await.unwrap().unwrap_err();
    assert_eq!(serde_json::to_value(denied).unwrap(), "permission_denied");
    let current = select();
    let output = handler
        .invoke(ctx().with_models(actor, &current, &[]).unwrap(), input())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(output.get().as_str().unwrap()).unwrap(),
        json!({"count":3,"models":["draft"],"selected":"draft"})
    );
    // The same active Handler and pending delivery do not inherit the last call's model release.
    let denied = handler.invoke(ctx(), input()).await.unwrap().unwrap_err();
    assert_eq!(serde_json::to_value(denied).unwrap(), "permission_denied");
}

#[tokio::test]
async fn mixed_offer_publishes_as_one_generation_and_action_loss_suspends_only_its_handler() {
    use aw_agent_core::extension_registry::authoring::Action;
    use aw_extensions::{
        install_process_callbacks, ProcessInstallation, SelectedProcessHandler,
        SelectedProcessMembers,
    };
    let (store, actor, agent) = event_source();
    let selector = EventPattern::from(EventSubject::from_resource_ref(&agent, "#ready").unwrap());
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:fixture:review", 1).unwrap();
    let pin = |role| json!({"owner":"review","role":role,"id":"indexer","revision":"r1","contract_version":1});
    let decl = |role| json!({"definition":pin(role),"input_schema":{},"result_schema":{"type":"string"},"requested_ports":[]});
    let manifest = json!({"name":"review","revision":"v1","definitions":[decl("event_handler"),decl("action")]});
    let opts = review_options(&manifest, "mixed");
    let action = serde_json::from_value(pin("action")).unwrap();
    let definition = serde_json::from_value(pin("event_handler")).unwrap();
    let selected = || SelectedProcessHandler {
        definition: &definition,
        selector: &selector,
        delivery_schema: std::num::NonZeroU32::new(7).unwrap(),
    };
    let mut registry = ExtensionRegistry::new();
    let (taken, other) = registry
        .register("review", Some(0), |s| {
            Ok((
                s.event_handler("indexer", selector.as_str(), 7, ())?,
                s.event_handler("unrelated", selector.as_str(), 7, ())?,
            ))
        })
        .unwrap();
    let choose = || std::slice::from_ref(&action);
    // Second leaf conflicts after the Action has been staged; nothing leaks.
    assert!(matches!(
        install_process_callbacks(&registry, 1, &opts, choose(), selected()).await,
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        (
            registry.revision().unwrap(),
            registry.snapshot().unwrap().actions().count()
        ),
        (1, 0)
    );
    registry
        .event_handlers()
        .remove(&taken, Some(other.registration_revision()))
        .unwrap();
    let rev = registry.revision().unwrap();
    assert!(matches!(
        install_process_callbacks(&registry, rev, &opts, &[], selected()).await,
        Err(Error::Denied(_))
    ));
    let mut wrong = pin("action");
    wrong["revision"] = json!("other");
    assert!(matches!(
        install_process_callbacks(
            &registry,
            rev,
            &opts,
            &[serde_json::from_value(wrong).unwrap()],
            selected()
        )
        .await,
        Err(Error::Denied(_))
    ));
    assert_eq!(registry.revision().unwrap(), rev);
    let installation = ProcessInstallation::install(
        &registry,
        rev,
        &opts,
        SelectedProcessMembers {
            actions: choose(),
            handlers: &[selected()],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let installed = &installation.members().callbacks;
    assert_eq!(
        (registry.revision().unwrap(), installed.actions.len()),
        (rev + 1, 1)
    );
    let def = installed.handlers[0].descriptor();
    assert!(
        store.events_handler_poll(&def, &authority).is_err(),
        "publication is not activation"
    );
    let (_, mut binding) = ProcessHandlerBinding::attach(
        &store,
        &registry,
        &installed.handlers[0],
        &authority,
        EventHandlerStart::Now,
    )
    .unwrap();
    let unrelated = other.descriptor();
    store
        .events_handler_activate(&unrelated, &authority, EventHandlerStart::Now)
        .unwrap();
    store
        .events_publish(&actor, &agent, "#ready", Some(&json!({"count":1})))
        .unwrap();
    let pending = delivery(binding.poll(&authority).unwrap());
    let other_delivery = || delivery(store.events_handler_poll(&unrelated, &authority).unwrap());
    let separate = other_delivery();
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        cancellation: &cancel,
        setting: None,
        deadline: Instant::now() + Duration::from_secs(3),
        nested_calls: 0,
    };
    let received = binding
        .handler()
        .invoke(
            ctx(),
            json!({"receipt":pending.receipt}).try_into().unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(received.get(), "received");
    let action = registry
        .snapshot()
        .unwrap()
        .action(&installed.actions[0])
        .unwrap();
    // Arm the Handler before its sibling poisons the connection. The peer
    // withholds further input; no second callback is needed to discover loss.
    let (suspension, result) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(
            binding.suspend_on_retirement(&authority),
            action.run(ctx(), json!("next").try_into().unwrap())
        )
    })
    .await
    .expect("poison must wake supervision");
    assert_eq!(
        serde_json::to_value(result.unwrap().unwrap_err()).unwrap(),
        json!("unknown_outcome")
    );
    assert!(!action.is_available());
    assert!(binding.handler().retired().unwrap());
    assert_eq!(
        suspension.unwrap().unwrap().state,
        EventHandlerState::Suspended
    );
    assert!(binding
        .suspend_on_retirement(&authority)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        store.events_handler_poll(&def, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
    assert_eq!(other_delivery(), separate);
    drop(action);
    let fresh = installation
        .restart(&mut registry, rev + 1, &opts, None)
        .await
        .unwrap();
    assert_eq!(registry.revision().unwrap(), rev + 2);
    let next = &fresh.members().callbacks.handlers[0];
    assert!(registry
        .snapshot()
        .unwrap()
        .action(&installed.actions[0])
        .is_err());
    assert!(registry
        .snapshot()
        .unwrap()
        .event_handler(&installed.handlers[0])
        .is_err());
    assert_eq!(
        store.events_handler_poll(&def, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
    let replacement = next.descriptor();
    assert!(store.events_handler_poll(&replacement, &authority).is_err());
    let (active, new_binding) =
        ProcessHandlerBinding::attach(&store, &registry, next, &authority, EventHandlerStart::Now)
            .unwrap();
    assert_eq!(active.activation_generation, 1);
    assert_eq!(delivery(new_binding.poll(&authority).unwrap()), pending);
    assert_eq!(other_delivery(), separate);
}

#[tokio::test]
async fn two_handlers_share_process_loss_but_not_activation_receipts_or_resume() {
    use aw_extensions::{install_process_callback_set, SelectedProcessHandler};
    let (store, actor, agent) = event_source();
    let registry = ExtensionRegistry::new();
    let names = ["first", "second"];
    let pins = names.map(|name| serde_json::from_value(json!({"owner":"review","role":"event_handler","id":name,"revision":"r1","contract_version":1})).unwrap());
    let selectors = ["#red", "#blue"]
        .map(|name| EventPattern::from(EventSubject::from_resource_ref(&agent, name).unwrap()));
    let authorities = names.map(|name| {
        EventHandlerAuthority::new(actor.clone(), format!("svc:fixture:{name}"), 1).unwrap()
    });
    let selected = [0, 1].map(|i| SelectedProcessHandler {
        definition: &pins[i],
        selector: &selectors[i],
        delivery_schema: std::num::NonZeroU32::new(7 + i as u32).unwrap(),
    });
    let opts = review_options(
        &json!({"name":"review","revision":"v1","definitions":pins.each_ref().map(|pin| json!({"definition":pin,"input_schema":{"type":"object"},"result_schema":{"type":"string"},"requested_ports":[]}))}),
        "pair",
    );
    let install = |rev| install_process_callback_set(&registry, rev, &opts, &[], &selected);
    assert!(
        install_process_callback_set(&registry, 0, &opts, &[], &[selected[0], selected[0]])
            .await
            .is_err()
    );
    assert!(install_process_handler(
        &registry,
        0,
        &opts,
        &pins[0],
        &selectors[0],
        selected[0].delivery_schema
    )
    .await
    .is_err());
    let taken = registry
        .register("review", Some(0), |s| {
            s.event_handler("second", selectors[1].as_str(), 8, ())
        })
        .unwrap();
    assert!(matches!(install(1).await, Err(Error::Conflict(_))));
    assert_eq!(registry.revision().unwrap(), 1);
    let leaf = registry.event_handlers();
    // This same install can now succeed: no staged first Handler leaked.
    leaf.remove(&taken, Some(taken.registration_revision()))
        .unwrap();
    let rev = registry.revision().unwrap();
    let installed =
        install_process_callback_set(&registry, rev, &opts, &[], &[selected[1], selected[0]])
            .await
            .unwrap();
    assert_eq!(registry.revision().unwrap(), rev + 1);
    let keys = installed.handlers;
    let defs = [0, 1].map(|i| keys[i].descriptor());
    let start = EventHandlerStart::Now;
    for i in 0..2 {
        assert_eq!(
            (&*defs[i].id, defs[i].schema_version, &*defs[i].pattern),
            (names[i], 7 + i as u32, selectors[i].as_str())
        );
        assert!(store
            .events_handler_poll(&defs[i], &authorities[i])
            .is_err());
    }
    let mut bindings = [0, 1].map(|i| {
        ProcessHandlerBinding::attach(&store, &registry, &keys[i], &authorities[i], start)
            .unwrap()
            .1
    });
    for name in ["#red", "#blue"] {
        store.events_publish(&actor, &agent, name, None).unwrap();
    }
    let pending = [0, 1].map(|i| delivery(bindings[i].poll(&authorities[i]).unwrap()));
    assert_ne!(pending[0].event.id, pending[1].event.id);
    assert_ne!(pending[0].receipt, pending[1].receipt);
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(3),
        cancellation: &cancel,
        nested_calls: 0,
        setting: None,
    };
    let input = |i: usize| json!({"receipt":pending[i].receipt}).try_into().unwrap();
    let text_schema = json!({"type":"string"}).try_into().unwrap();
    let number_schema = json!({"type":"integer"}).try_into().unwrap();
    assert!(matches!(
        bindings[0]
            .handler()
            .invoke_typed::<u64>(ctx(), input(0), &number_schema)
            .await,
        Err(Error::Denied(
            "callback result schema differs from selection"
        ))
    ));
    assert_eq!(
        bindings[0]
            .handler()
            .invoke_typed::<String>(ctx(), input(0), &text_schema)
            .await
            .unwrap()
            .unwrap(),
        "received"
    );
    assert!(matches!(
        bindings[1]
            .handler()
            .invoke_typed::<u64>(ctx(), input(1), &text_schema)
            .await,
        Err(Error::Protocol("callback result fails host decoding"))
    ));
    assert!(bindings[0].handler().retired().unwrap());
    assert_eq!(
        bindings[0]
            .suspend_if_retired(&authorities[0])
            .unwrap()
            .unwrap()
            .state,
        EventHandlerState::Suspended
    );
    // Observed loss refuses executor delivery and ACK but does not
    // suspend the sibling or discard its pending receipt.
    assert!(matches!(
        bindings[1].poll(&authorities[1]),
        Err(Error::Unavailable(_))
    ));
    assert!(bindings[1]
        .ack(&authorities[1], &pending[1].receipt)
        .is_err());
    assert_eq!(
        delivery(
            store
                .events_handler_poll(&defs[1], &authorities[1])
                .unwrap()
        ),
        pending[1]
    );
    assert!(bindings[1]
        .suspend_if_retired(&authorities[1])
        .unwrap()
        .is_some());
    for (i, key) in keys.iter().enumerate() {
        assert_eq!(
            store
                .events_handler_poll(&defs[i], &authorities[i])
                .unwrap(),
            EventHandlerPoll::Suspended
        );
        leaf.remove(key, Some(leaf.revision().unwrap())).unwrap();
    }
    let fresh = install(registry.revision().unwrap()).await.unwrap();
    for i in 0..2 {
        if i == 1 {
            assert_eq!(
                store
                    .events_handler_poll(&defs[i], &authorities[i])
                    .unwrap(),
                EventHandlerPoll::Suspended
            );
        }
        let (active, binding) = ProcessHandlerBinding::attach(
            &store,
            &registry,
            &fresh.handlers[i],
            &authorities[i],
            start,
        )
        .unwrap();
        assert_eq!(active.activation_generation, 1);
        assert_eq!(delivery(binding.poll(&authorities[i]).unwrap()), pending[i]);
        assert!(binding
            .ack(&authorities[i], &pending[1 - i].receipt)
            .is_err());
        // The second return could not be decoded. Do not run it again or ACK it.
        if i == 0 {
            assert!(
                binding
                    .ack(&authorities[i], &pending[i].receipt)
                    .unwrap()
                    .advanced
            );
        } else {
            assert_eq!(delivery(binding.poll(&authorities[i]).unwrap()), pending[i]);
        }
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_handler_set_keeps_two_parsers_and_returns_separate() {
    use aw_extensions::{install_process_callback_set, SelectedProcessHandler};
    let (store, actor, agent) = event_source();
    let registry = ExtensionRegistry::new();
    let opts = ready_options("demo.3", Some("--two-handlers"));
    let pins=["report","title"].map(|id|serde_json::from_value(json!({"owner":"ready","role":"event_handler","id":id,"revision":"v1","contract_version":1})).unwrap());
    let selector = EventPattern::from(EventSubject::from_resource_ref(&agent, "#ready").unwrap());
    let selected = pins.each_ref().map(|definition| SelectedProcessHandler {
        definition,
        selector: &selector,
        delivery_schema: std::num::NonZeroU32::new(1).unwrap(),
    });
    let installed = install_process_callback_set(&registry, 0, &opts, &[], &selected)
        .await
        .unwrap();
    let auth = EventHandlerAuthority::new(actor.clone(), "svc:fixture:ready", 1).unwrap();
    let bindings: Vec<_> = installed
        .handlers
        .iter()
        .map(|key| {
            ProcessHandlerBinding::attach(&store, &registry, key, &auth, EventHandlerStart::Now)
                .unwrap()
                .1
        })
        .collect();
    store
        .events_publish(
            &actor,
            &agent,
            "#ready",
            Some(&json!({"count":4,"title":"Draft","private":"not released"})),
        )
        .unwrap();
    let cancel = CancellationToken::new();
    let mut receipts = Vec::new();
    for (i, binding) in bindings.iter().enumerate() {
        let poll = || binding.poll(&auth).unwrap();
        let EventHandlerPoll::Delivery(delivery) = poll() else {
            panic!("missing delivery")
        };
        let data = delivery.event.data.as_ref().unwrap();
        let (released, expected) = if i == 0 {
            (json!({"count":data["count"]}), "Ready: 4")
        } else {
            (data["title"].clone(), "Title: Draft")
        };
        let ctx = ProcessInvocation {
            deadline: Instant::now() + Duration::from_secs(3),
            cancellation: &cancel,
            nested_calls: 0,
            setting: None,
        };
        assert_eq!(
            binding
                .handler()
                .invoke(ctx, released.try_into().unwrap())
                .await
                .unwrap()
                .unwrap()
                .get(),
            expected
        );
        receipts.push(delivery.receipt.clone());
        assert_eq!(poll(), EventHandlerPoll::Delivery(delivery));
    }
    assert_eq!(receipts.len(), 2);
    assert_ne!(receipts[0], receipts[1]);
}
