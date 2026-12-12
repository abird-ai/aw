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

fn event_source() -> (SessionStore, PrincipalId, String) {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("internal:fixture:process-handler").unwrap();
    let (session, branch) = store
        .create(
            &actor,
            "events",
            SessionBinding {
                working_directory: "/tmp".into(),
                tool_root: "/tmp".into(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let b = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let agent = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        b.domain_handle, b.identity_handle, b.project_handle, b.agent_handle
    );
    (store, actor, agent)
}

#[tokio::test]
async fn handler_loss_suspends_only_its_receipt_owner_and_reload_never_replays_delivery() {
    let (store, actor, agent) = event_source();
    let selector = EventPattern::from(EventSubject::from_resource_ref(&agent, "#ready").unwrap());
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:process:review", 1).unwrap();
    let def = json!({"owner":"review","role":"event_handler","id":"indexer","revision":"r1","contract_version":2});
    let manifest = json!({"name":"review","revision":"v1","definitions":[{"definition":def,"input_schema":{"type":"object","required":["n","receipt"]},"result_schema":{"type":"string"},"requested_ports":[]}]});
    // One callback then exit or wait: neither peer has any independent Event read or ACK port.
    let options = |mode| Options {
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
    };
    let pin = serde_json::from_value(def).unwrap();
    let registry = ExtensionRegistry::new();
    let schema = std::num::NonZeroU32::new(7).unwrap();
    let key = install_process_handler(&registry, 0, &options("exit"), &pin, &selector, schema)
        .await
        .unwrap();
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
    let poll = |def| match store.events_handler_poll(def, &authority).unwrap() {
        EventHandlerPoll::Delivery(d) => d,
        other => panic!("expected pending delivery: {other:?}"),
    };
    publish(1);
    let first = poll(&definition);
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
    let suspended = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(s) = binding.suspend_if_retired(&authority).unwrap() {
                break s;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("observe the original leader's exit; never treat timeout as exit");
    assert_eq!(suspended.state, EventHandlerState::Suspended);
    assert_eq!(
        store.events_handler_poll(&definition, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
    assert!(binding.suspend_if_retired(&authority).unwrap().is_none());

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
    let (resumed, mut binding) =
        ProcessHandlerBinding::attach(&store, &registry, &next, &authority, start).unwrap();
    assert_eq!(resumed.activation_generation, active.activation_generation);
    assert!(matches!(late.suspend(&authority), Err(Error::Conflict(_))));
    assert!(store
        .events_handler_ack(&definition, &authority, &first.receipt)
        .is_err());
    let definition = next.descriptor();
    assert_eq!(poll(&definition), first);
    // The host inspected the successful result; ACK separately, without a second delivery.
    assert!(
        store
            .events_handler_ack(&definition, &authority, &first.receipt)
            .unwrap()
            .advanced
    );
    publish(2);
    let second = poll(&definition);
    let live = registry.snapshot().unwrap().event_handler(&next).unwrap();
    let call = live.invoke(ctx(), released(&second));
    tokio::pin!(call);
    tokio::select! { biased; _ = &mut call => panic!("peer should withhold its reply"), () = std::future::ready(()) => () }
    assert!(
        binding.suspend_if_retired(&authority).unwrap().is_none(),
        "busy is not loss"
    );
    cancel.cancel();
    assert!(matches!(call.await, Err(Error::Cancelled)));
    assert_eq!(
        binding
            .suspend_if_retired(&authority)
            .unwrap()
            .unwrap()
            .state,
        EventHandlerState::Suspended
    );
    assert_eq!(
        store.events_handler_poll(&definition, &authority).unwrap(),
        EventHandlerPoll::Suspended
    );
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typescript_handler_receives_only_released_count_and_does_not_ack() {
    let (store, actor, agent) = event_source();
    let registry = ExtensionRegistry::new();
    let options = Options {
        abi: Some(3),
        pins: vec!["ready=demo.1".into()],
        processes: vec![format!("ready={}", std::env::var("AW_NODE").unwrap())],
        child_args: vec![concat!(
            "ready=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts/ready.mts"
        )
        .into()],
        ..Default::default()
    };
    let selector = EventPattern::from(EventSubject::from_resource_ref(&agent, "#ready").unwrap());
    let pin=serde_json::from_value(json!({"owner":"ready","role":"event_handler","id":"report","revision":"v1","contract_version":1})).unwrap();
    let key = install_process_handler(
        &registry,
        0,
        &options,
        &pin,
        &selector,
        std::num::NonZeroU32::new(1).unwrap(),
    )
    .await
    .unwrap();
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:fixture:ready", 1).unwrap();
    let (_active, binding) =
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
    let poll = || store.events_handler_poll(&definition, &authority).unwrap();
    let EventHandlerPoll::Delivery(first) = poll() else {
        panic!("expected an Event")
    };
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
    let released = json!({"count":data["count"]}).try_into().unwrap();
    let report = binding
        .handler()
        .invoke(ctx(), released)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report.get(), "Ready: 3");
    let EventHandlerPoll::Delivery(pending) = poll() else {
        panic!("callback must not ACK")
    };
    assert_eq!(pending, first);
    assert!(
        store
            .events_handler_ack(&definition, &authority, &first.receipt)
            .unwrap()
            .advanced
    );
    assert_eq!(poll(), EventHandlerPoll::Empty);
}
