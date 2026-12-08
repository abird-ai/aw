use super::*;
use aw_client::RunWait;

fn receipt(state: QueueState, revision: u64, turn: Option<u64>) -> InputSubmission {
    InputSubmission {
        request_id: "original-input".into(),
        state,
        revision: revision.into(),
        turn_id: turn.map(Into::into),
    }
}

async fn expect_lookup(reader: &mut BufReader<DuplexStream>) -> Request {
    let request = next_request(reader).await;
    assert!(
        matches!(&request.call, Call::OperationsGet(p) if p.operation_key.as_str() == "run-key")
    );
    assert!(request.operation_key.is_none());
    request
}

async fn reply_lookup(reader: &mut BufReader<DuplexStream>, send: Option<SendOperation>) {
    let request = expect_lookup(reader).await;
    let value = OperationLookup {
        operation_key: OperationKey::new("run-key").unwrap(),
        operation: send.map(OperationView::AgentsSend),
    };
    write_json(
        reader.get_mut(),
        &Response::success(request.id, ResultValue::OperationsGet(value)),
    )
    .await;
}

fn reads(max_reads: u8) -> RunWait {
    RunWait {
        max_reads,
        poll_interval_ms: 0,
    }
}

#[tokio::test]
async fn run_follows_original_receipt_without_reading_a_prospective_turn() {
    let target = AgentRef::new(OTHER).unwrap();
    let key = OperationKey::new("run-key").unwrap();
    let (channel, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        // Even a matching coordinate in a raw greeting lacks this send's selected key.
        let mut reader = handshake_with_capabilities(
            server,
            &[],
            json!({"control_v2": true, "jobs_child_turn": format!("{OTHER}/t:17")}),
        )
        .await;
        let request = next_request(&mut reader).await;
        assert!(
            matches!(&request.call, Call::AgentsSend(p) if p.agent_ref.as_str() == OTHER && p.text == "review")
        );
        assert_eq!(request.operation_key.unwrap().as_str(), "run-key");
        write_json(
            reader.get_mut(),
            &Response::success(
                request.id,
                ResultValue::AgentsSend(receipt(QueueState::Claimed, 2, Some(17))),
            ),
        )
        .await;
        for (revision, state) in [(3, QueueState::Accepted), (4, QueueState::Inspected)] {
            reply_lookup(
                &mut reader,
                Some(SendOperation {
                    agent_ref: AgentRef::new(OTHER).unwrap(),
                    receipt: receipt(state, revision, Some(17)),
                }),
            )
            .await;
        }
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(channel);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    let mut agent = client.agent(&target);
    let run = agent.run("review", &key, reads(1)).await.unwrap();
    assert_eq!(run.agent_ref, target);
    assert_eq!(run.operation_ref.origin_agent_ref, origin());
    assert_eq!(run.submission.state, QueueState::Accepted);
    assert!(run.turn.is_none());
    let resumed = agent
        .resume_run(&run.operation_ref, reads(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.submission.state, QueueState::Inspected);
    assert!(resumed.turn.is_none());
    drop(client);
    peer.await.unwrap();
}

#[tokio::test]
async fn run_checks_exact_turn_scope_before_sending_but_can_submit_without_observation() {
    let (channel, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_capabilities(
            server,
            &[],
            json!({"control_v2":true,"jobs_turn_observation":false}),
        )
        .await;
        let send = next_request(&mut reader).await;
        assert!(matches!(send.call, Call::AgentsSend(request) if request.text == "queue only"));
        write_json(
            reader.get_mut(),
            &Response::success(
                send.id,
                ResultValue::AgentsSend(receipt(QueueState::Pending, 1, None)),
            ),
        )
        .await;
        reply_lookup(
            &mut reader,
            Some(SendOperation {
                agent_ref: origin(),
                receipt: receipt(QueueState::Settled, 4, Some(17)),
            }),
        )
        .await;
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(channel);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    let key = OperationKey::new("run-key").unwrap();
    let origin = origin();
    let mut agent = client.agent(&origin);
    assert!(matches!(
        agent.run("needs an outcome", &key, reads(1)).await,
        Err(Error::Protocol(_))
    ));
    let queued = agent.run("queue only", &key, reads(0)).await.unwrap();
    assert_eq!(queued.submission.state, QueueState::Pending);
    let resumed = agent
        .resume_run(&queued.operation_ref, reads(2))
        .await
        .unwrap_err();
    let Error::RunObservation { run, source } = resumed else {
        panic!("{resumed:?}")
    };
    assert_eq!(run.submission, receipt(QueueState::Settled, 4, Some(17)));
    assert!(matches!(*source, Error::Protocol(_)));
    drop(client);
    peer.await.unwrap();
}

#[tokio::test]
async fn run_retains_the_accepted_input_when_observation_fails() {
    let key = OperationKey::new("run-key").unwrap();
    let (channel, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_capabilities(
            server,
            &[],
            json!({"control_v2":true,"jobs_turn_observation":true}),
        )
        .await;
        let send = next_request(&mut reader).await;
        assert!(matches!(send.call, Call::AgentsSend(request) if request.agent_ref == origin()));
        write_json(
            reader.get_mut(),
            &Response::success(
                send.id,
                ResultValue::AgentsSend(receipt(QueueState::Pending, 1, None)),
            ),
        )
        .await;

        let lookup = expect_lookup(&mut reader).await;
        let denied = ControlError::new(
            ErrorCode::NotFoundOrInaccessible,
            "Operation unavailable.",
            EffectState::NotStarted,
        )
        .unwrap();
        write_json(reader.get_mut(), &Response::error(lookup.id, denied)).await;
        reply_lookup(&mut reader, None).await;
        // This key belongs to a different target. The caller cannot adopt its Turn.
        reply_lookup(
            &mut reader,
            Some(SendOperation {
                agent_ref: AgentRef::new(OTHER).unwrap(),
                receipt: receipt(QueueState::Settled, 4, Some(9)),
            }),
        )
        .await;
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(channel);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    // This socket can observe exact Turns only for its bound origin.
    let sibling = AgentRef::new(OTHER).unwrap();
    assert!(matches!(
        client
            .agent(&sibling)
            .run("unobservable sibling", &key, reads(1))
            .await,
        Err(Error::Protocol(_))
    ));
    let target = origin();
    let mut agent = client.agent(&target);
    let error = agent.run("review", &key, reads(1)).await.unwrap_err();
    let Error::RunObservation { run, source } = error else {
        panic!("{error:?}");
    };
    assert_eq!(run.submission, receipt(QueueState::Pending, 1, None));
    assert!(matches!(*source, Error::Control(e) if e.effect_state == EffectState::NotStarted));
    assert!(agent
        .resume_run(&run.operation_ref, reads(1))
        .await
        .unwrap()
        .is_none());
    assert!(agent
        .resume_run(&run.operation_ref, reads(1))
        .await
        .is_err());
    drop(client);
    peer.await.unwrap();
}
