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

fn one_read() -> RunWait {
    RunWait {
        max_reads: 1,
        poll_interval_ms: 0,
    }
}

#[tokio::test]
async fn run_follows_original_receipt_without_reading_a_prospective_turn() {
    let target = AgentRef::new(OTHER).unwrap();
    let key = OperationKey::new("run-key").unwrap();
    let (channel, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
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
    let run = agent.run("review", &key, one_read()).await.unwrap();
    assert_eq!(run.agent_ref, target);
    assert_eq!(run.operation_ref.origin_agent_ref, origin());
    assert_eq!(run.submission.state, QueueState::Accepted);
    assert!(run.turn.is_none());
    let resumed = agent
        .resume_run(&run.operation_ref, one_read())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.submission.state, QueueState::Inspected);
    assert!(resumed.turn.is_none());
    drop(client);
    peer.await.unwrap();
}

#[tokio::test]
async fn run_retains_the_accepted_input_when_observation_fails() {
    let key = OperationKey::new("run-key").unwrap();
    let (channel, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let send = next_request(&mut reader).await;
        assert!(matches!(send.call, Call::AgentsSend(_)));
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
    let target = origin();
    let mut agent = client.agent(&target);
    let error = agent.run("review", &key, one_read()).await.unwrap_err();
    let Error::RunObservation { run, source } = error else {
        panic!("{error:?}");
    };
    assert_eq!(run.submission, receipt(QueueState::Pending, 1, None));
    assert!(matches!(*source, Error::Control(e) if e.effect_state == EffectState::NotStarted));
    assert!(agent
        .resume_run(&run.operation_ref, one_read())
        .await
        .unwrap()
        .is_none());
    assert!(agent
        .resume_run(&run.operation_ref, one_read())
        .await
        .is_err());
    drop(client);
    peer.await.unwrap();
}
