use super::*;

#[tokio::test]
async fn a_conflicting_lookup_preserves_the_created_view_and_recovery_only_reads() {
    let key = OperationKey::new("create:reviewer").unwrap();
    let returned = AgentView {
        agent_ref: AgentRef::new(OTHER).unwrap(),
        title: "Reviewer".into(),
        revision: DecimalU64::new(1),
        lifecycle: AgentLifecycle::Open,
        admission: AgentAdmission::Open,
        active_turn: None,
        permissions: AgentPermissions {
            view: true,
            ..Default::default()
        },
    };
    let (stream, server) = duplex(4096);
    let returned_view = returned.clone();
    let expected_key = key.clone();
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_methods(server, &[Method::AgentsCreate]).await;
        let create = next_request(&mut reader).await;
        assert_eq!(create.method(), Method::AgentsCreate);
        assert_eq!(create.operation_key.as_ref(), Some(&expected_key));
        write_json(
            reader.get_mut(),
            &Response::success(create.id, ResultValue::AgentsCreate(returned_view)),
        )
        .await;
        // Both receipts are well formed. The first identifies a different Agent.
        for (state, target) in [
            (AgentCreateState::Applied, Some(origin())),
            (AgentCreateState::Unknown, None),
        ] {
            let lookup = next_request(&mut reader).await;
            assert!(lookup.operation_key.is_none());
            assert!(
                matches!(lookup.call, Call::OperationsGet(q) if q.operation_key == expected_key)
            );
            write_json(
                reader.get_mut(),
                &Response::success(
                    lookup.id,
                    ResultValue::OperationsGet(OperationLookup {
                        operation_key: expected_key.clone(),
                        operation: Some(OperationView::AgentsCreate(CreateAgentReceipt {
                            initial_input: None,
                            request_id: "construction-original".into(),
                            state,
                            agent_ref: target,
                        })),
                    }),
                ),
            )
            .await;
        }
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(stream);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let original = client.operation_ref(&key);
    let error = client
        .agents()
        .create(&key, AgentSpec::new("Reviewer"))
        .await
        .unwrap_err();
    let Error::CreateObservation {
        operation_ref,
        agent,
        source,
    } = error
    else {
        panic!("expected the original publication view and lookup failure");
    };
    assert_eq!(*operation_ref, original);
    assert_eq!(*agent, returned);
    assert!(matches!(*source, Error::Protocol(_)));
    let observed = client
        .agents()
        .recover_create(&original)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(observed.operation_ref, original);
    assert_eq!(observed.receipt.state, AgentCreateState::Unknown);
    assert!(observed.view.is_none());
    assert!(observed.bind(&mut client).unwrap().is_none());
    drop(client);
    peer.await.unwrap();
}
