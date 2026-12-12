use super::*;
use aw_agent_core::ComponentVersion;
use aw_extensions::ReleasedEventPage;
use aw_store::{AgentPermissions, EventReadAfter, EventReadOutcome};
use serde_json::Value;

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn receipt_and_typed_page_keep_independent_agent_grants() {
    let (store, actor, inbox) = event_source();
    let owner = PrincipalId::new("internal:fixture:meter-owner").unwrap();
    let meter = create_agent(&store, &owner);
    let meter_ref = meter.clone().try_into().unwrap();
    let principal = inbox.split_once("/p:").unwrap().0;
    let grant_view = |allow: bool| {
        store
            .agent_access_set_ref(
                &owner,
                &meter,
                principal,
                allow.then_some(AgentPermissions::VIEW_ONLY),
                store.agent_get(&owner, &meter).unwrap().rev,
            )
            .unwrap();
    };
    let registry = ExtensionRegistry::new();
    let events = registry.event_types();
    let key = events
        .register::<Value>(
            "meter",
            "count",
            ComponentVersion::new("native.1", 1).unwrap(),
        )
        .unwrap();
    let reader = events.reader().unwrap();
    let read = |after| {
        let EventReadOutcome::Page(page) = store
            .events_read_typed_page(&reader, &key, &actor, &meter_ref, after, 1)
            .unwrap()
        else {
            panic!("expected authorized meter page")
        };
        page
    };
    grant_view(true);
    let start = read(EventReadAfter::Now).next;
    let release = || {
        ReleasedEventPage::new(
            &store,
            &events,
            &key,
            &actor,
            &meter_ref,
            start.clone().try_into().unwrap(),
            1,
        )
    };
    let old = release().unwrap();
    let meter_data = json!({"count":7,"unit":"watts"});
    store
        .events_publish_typed(&reader, &key, &owner, &meter, &meter_data)
        .unwrap();
    let expected = read(EventReadAfter::Checkpoint(start.clone()))
        .events
        .pop()
        .unwrap();

    let selector = EventPattern::from(EventSubject::from_resource_ref(&inbox, "#ready").unwrap());
    let pin = serde_json::from_value(json!({"owner":"counts","role":"event_handler","id":"read","revision":"v1","contract_version":1})).unwrap();
    let opts = node_options("counts", "event-counts.mts", "demo.3", Some("--handler"));
    let handler = install_process_handler(
        &registry,
        registry.revision().unwrap(),
        &opts,
        &pin,
        &selector,
        1.try_into().unwrap(),
    )
    .await
    .unwrap();
    let authority = EventHandlerAuthority::new(actor.clone(), "svc:fixture:counts", 1).unwrap();
    let (_, binding) = ProcessHandlerBinding::attach(
        &store,
        &registry,
        &handler,
        &authority,
        EventHandlerStart::Now,
    )
    .unwrap();
    store
        .events_publish(
            &actor,
            &inbox,
            "#ready",
            Some(&json!({"after": start,"note":"not released"})),
        )
        .unwrap();
    let def = handler.descriptor();
    let poll = || store.events_handler_poll(&def, &authority).unwrap();
    let EventHandlerPoll::Delivery(first) = poll() else {
        panic!("missing inbox delivery")
    };
    assert_ne!(first.event.id, expected.id);
    let input = || {
        first.event.data.as_ref().unwrap()["after"]
            .clone()
            .try_into()
            .unwrap()
    };
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(4),
        cancellation: &cancel,
        nested_calls: 1,
        setting: None,
    };
    let peer = binding.handler();
    grant_view(false);
    assert!(matches!(release(), Err(Error::Denied(_))));
    assert_eq!(poll(), EventHandlerPoll::Delivery(first.clone()));
    grant_view(true);
    for context in [ctx().into(), ctx().with_event_page(old)] {
        let fault = peer.invoke(context, input()).await.unwrap().unwrap_err();
        assert_eq!(serde_json::to_value(fault).unwrap(), "permission_denied");
    }
    let body = peer
        .invoke(ctx().with_event_page(release().unwrap()), input())
        .await
        .unwrap()
        .unwrap();
    let result: Value = serde_json::from_str(body.get().as_str().unwrap()).unwrap();
    assert_eq!(
        result["events"],
        json!([{"id":expected.id,"data":meter_data}])
    );
    assert!(read(EventReadAfter::Checkpoint(
        result["cursor"].as_str().unwrap().into()
    ))
    .events
    .is_empty());
    assert_eq!(poll(), EventHandlerPoll::Delivery(first.clone()));
    assert!(
        store
            .events_handler_ack(&def, &authority, &first.receipt)
            .unwrap()
            .advanced
    );
    assert_eq!(poll(), EventHandlerPoll::Empty);
}
