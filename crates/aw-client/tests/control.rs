//! Transport behavior only. Store/owner authority and replay are exercised by
//! the production host integration scenario, not duplicated by this fake peer.
use aw_client::{contracts::*, Error, StdioClient};
use serde::Serialize;
use serde_json::json;
use tokio::io::{
    duplex, split, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
    DuplexStream,
};
use tokio::sync::oneshot;

const ORIGIN: &str = "/d:personal/i:alice/p:project/a:main";
const OTHER: &str = "/d:personal/i:alice/p:project/a:other";
const LARGE: u64 = 9_007_199_254_740_993;

fn origin() -> AgentRef {
    AgentRef::new(ORIGIN).unwrap()
}
fn text_request() -> SendTextRequest {
    SendTextRequest {
        agent_ref: origin(),
        text: "Inspect the current task.\n".into(),
        expected_revision: Some(DecimalU64::new(LARGE)),
    }
}
async fn write_json(writer: &mut (impl AsyncWrite + Unpin), value: &impl Serialize) {
    let mut bytes = serde_json::to_vec(value).unwrap();
    bytes.push(b'\n');
    writer.write_all(&bytes).await.unwrap();
    writer.flush().await.unwrap();
}
async fn next_request(reader: &mut BufReader<DuplexStream>) -> Request {
    let mut line = String::new();
    assert!(reader.read_line(&mut line).await.unwrap() > 0);
    decode_request(line.trim_end().as_bytes()).unwrap()
}
async fn handshake(stream: DuplexStream) -> BufReader<DuplexStream> {
    let mut reader = BufReader::new(stream);
    write_json(
        reader.get_mut(),
        &json!({
            "v": 1, "seq": 1, "type": "hello", "id": null,
            "data": {
                "protocol": "aw.rpc", "version": 1, "transport": "stdio",
                "capabilities": { "control_v2": true, "get_state": true },
                "profile": "test"
            }
        }),
    )
    .await;
    let request = next_request(&mut reader).await;
    assert_eq!(request.method(), Method::SystemDescribe);
    assert!(request.operation_key.is_none());
    write_json(
        reader.get_mut(),
        &Response::success(
            request.id,
            ResultValue::SystemDescribe(SystemDescription::baseline(origin())),
        ),
    )
    .await;
    reader
}

#[tokio::test]
async fn typed_control_preserves_keys_numeric_precision_errors_and_bound_origin() {
    let (client, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let get = next_request(&mut reader).await;
        assert!(matches!(get.call, Call::AgentsGet(_)));
        let view = AgentView {
            agent_ref: origin(),
            title: "Main".into(),
            revision: DecimalU64::new(LARGE),
            lifecycle: AgentLifecycle::Open,
            admission: AgentAdmission::Open,
            active_turn: Some(DecimalU64::new(LARGE)),
            permissions: AgentPermissions {
                view: true,
                submit: true,
                control: true,
                ..Default::default()
            },
        };
        write_json(
            reader.get_mut(),
            &Response::success(get.id, ResultValue::AgentsGet(view)),
        )
        .await;

        let first = next_request(&mut reader).await;
        assert_eq!(first.operation_key.as_ref().unwrap().as_str(), "intent:one");
        assert_ne!(first.id.as_str(), "intent:one");
        assert!(matches!(&first.call, Call::AgentsSend(value)
            if value.expected_revision.unwrap().get() == LARGE));
        write_json(
            reader.get_mut(),
            &Response::error(
                first.id.clone(),
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "Inspect the original operation",
                    EffectState::Unknown,
                )
                .unwrap(),
            ),
        )
        .await;

        // An explicit caller retry gets a fresh transport ID and the same key.
        let second = next_request(&mut reader).await;
        assert_ne!(first.id, second.id);
        assert_eq!(first.operation_key, second.operation_key);
        assert_eq!(first.call, second.call);
        write_json(
            reader.get_mut(),
            &Response::success(
                second.id,
                ResultValue::AgentsSend(InputSubmission {
                    request_id: "host:original".into(),
                    state: QueueState::Accepted,
                    revision: DecimalU64::new(LARGE),
                    turn_id: Some(DecimalU64::new(LARGE)),
                }),
            ),
        )
        .await;

        let cancel = next_request(&mut reader).await;
        assert_eq!(
            cancel.operation_key.as_ref().unwrap().as_str(),
            "cancel:one"
        );
        assert!(matches!(&cancel.call, Call::JobsCancel(value)
            if value.execution_ref.as_str() == format!("{ORIGIN}/t:{LARGE}")));
        write_json(
            reader.get_mut(),
            &Response::success(
                cancel.id,
                ResultValue::JobsCancel(CancelReceipt {
                    request_id: "host:cancel".into(),
                    turn_id: DecimalU64::new(LARGE),
                    state: ControlState::Applied,
                }),
            ),
        )
        .await;

        let describe = next_request(&mut reader).await;
        write_json(
            reader.get_mut(),
            &Response::success(
                describe.id,
                ResultValue::SystemDescribe(SystemDescription::baseline(
                    AgentRef::new(OTHER).unwrap(),
                )),
            ),
        )
        .await;
        let mut remaining = Vec::new();
        reader.read_to_end(&mut remaining).await.unwrap();
        assert!(remaining.is_empty());
    });

    let (read, write) = split(client);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    assert_eq!(client.description().origin_agent_ref, origin());
    assert_eq!(client.get(&origin()).await.unwrap().revision.get(), LARGE);
    let key = OperationKey::new("intent:one").unwrap();
    match client.send(key.clone(), text_request()).await.unwrap_err() {
        Error::Control(error) => {
            assert_eq!(error.code, ErrorCode::UnknownOutcome);
            assert_eq!(error.effect_state, EffectState::Unknown);
        }
        error => panic!("unexpected error: {error}"),
    }
    assert!(client.is_connected());
    let receipt = client.send(key, text_request()).await.unwrap();
    assert_eq!(receipt.request_id, "host:original");
    assert_eq!(receipt.turn_id.unwrap().get(), LARGE);
    let cancel = client
        .cancel(
            OperationKey::new("cancel:one").unwrap(),
            CancelTurnRequest {
                execution_ref: TurnRef::new(format!("{ORIGIN}/t:{LARGE}")).unwrap(),
                expected_revision: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(cancel.turn_id.get(), LARGE);
    assert_eq!(cancel.state, ControlState::Applied);
    assert!(matches!(client.describe().await, Err(Error::Protocol(_))));
    assert!(!client.is_connected());
    peer.await.unwrap();
}

#[tokio::test]
async fn cancelling_an_inflight_mutation_closes_both_pipes_without_replay() {
    let (client, server) = duplex(4096);
    let (accepted, observed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let request = next_request(&mut reader).await;
        assert_eq!(request.method(), Method::AgentsSend);
        accepted.send(()).unwrap();
        // No response: caller cancellation must close rather than reuse this
        // stream for a later mutation or automatically retransmit the request.
        let mut remaining = Vec::new();
        reader.read_to_end(&mut remaining).await.unwrap();
        assert!(remaining.is_empty());
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    {
        let send = client.send(OperationKey::new("one").unwrap(), text_request());
        tokio::pin!(send);
        tokio::select! {
            result = &mut send => panic!("unexpected completed send: {result:?}"),
            result = observed => result.unwrap(),
        }
    }
    assert!(!client.is_connected());
    assert!(matches!(client.get(&origin()).await, Err(Error::Closed)));
    peer.await.unwrap();
}

#[tokio::test]
async fn invalid_or_oversized_replies_and_wrong_attachment_origin_fail_closed() {
    for case in 0..4 {
        let (client, server) = duplex(4096);
        let peer = tokio::spawn(async move {
            let mut reader = handshake(server).await;
            if case == 3 {
                // attach_to refuses before any domain mutation is sent.
                let mut remaining = Vec::new();
                reader.read_to_end(&mut remaining).await.unwrap();
                assert!(remaining.is_empty());
                return;
            }
            let request = next_request(&mut reader).await;
            let description = ResultValue::SystemDescribe(SystemDescription::baseline(origin()));
            match case {
                0 => {
                    write_json(
                        reader.get_mut(),
                        &Response::success(RequestId::new("wrong").unwrap(), description),
                    )
                    .await;
                }
                1 => {
                    // A matching correlation ID cannot disguise a wrong method.
                    write_json(
                        reader.get_mut(),
                        &Response::success(
                            request.id,
                            ResultValue::AgentsSend(InputSubmission {
                                request_id: "host:unexpected".into(),
                                state: QueueState::Pending,
                                revision: DecimalU64::new(1),
                                turn_id: None,
                            }),
                        ),
                    )
                    .await;
                }
                2 => {
                    let _ = reader
                        .get_mut()
                        .write_all(&vec![b'x'; MAX_RESPONSE_BYTES + 1])
                        .await;
                }
                _ => unreachable!(),
            }
        });
        let (read, write) = split(client);
        if case == 3 {
            assert!(matches!(
                StdioClient::attach_to(read, write, &AgentRef::new(OTHER).unwrap()).await,
                Err(Error::Protocol(_))
            ));
        } else {
            let mut client = StdioClient::attach(read, write).await.unwrap();
            assert!(matches!(client.describe().await, Err(Error::Protocol(_))));
            assert!(!client.is_connected());
        }
        peer.await.unwrap();
    }
}
