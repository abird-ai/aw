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

#[path = "control/creation.rs"]
mod creation;
#[path = "control/run.rs"]
mod run;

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
    handshake_with_methods(stream, &[]).await
}
async fn handshake_with_methods(
    stream: DuplexStream,
    methods: &[Method],
) -> BufReader<DuplexStream> {
    handshake_with_capabilities(stream, methods, json!({"control_v2":true,"get_state":true})).await
}
async fn handshake_with_capabilities(
    stream: DuplexStream,
    methods: &[Method],
    capabilities: serde_json::Value,
) -> BufReader<DuplexStream> {
    let mut reader = BufReader::new(stream);
    write_json(
        reader.get_mut(),
        &json!({
            "v": 1, "seq": 1, "type": "hello", "id": null,
            "data": {
                "protocol": "aw.rpc", "version": 1, "transport": "stdio",
                "capabilities": capabilities,
                "profile": "test"
            }
        }),
    )
    .await;
    let request = next_request(&mut reader).await;
    assert_eq!(request.method(), Method::SystemDescribe);
    assert!(request.operation_key.is_none());
    let mut description = SystemDescription::baseline(origin());
    description
        .capabilities
        .methods
        .extend(methods.iter().map(|method| method.as_str().to_owned()));
    write_json(
        reader.get_mut(),
        &Response::success(request.id, ResultValue::SystemDescribe(description)),
    )
    .await;
    reader
}

#[tokio::test]
async fn advertised_stream_read_preserves_raw_offsets_and_live_end() {
    let node = FiniteRef::try_from(format!("{ORIGIN}/t:1/j:build/n:2")).unwrap();
    let query = ReadStreamRequest {
        target: node.clone(),
        view: Stream::Result,
        offset: LARGE.into(),
        limit: 2,
    };
    let (client, server) = duplex(4096);
    let expected = query.clone();
    let peer = tokio::spawn(async move {
        let mut reader =
            handshake_with_methods(server, &[Method::JobsRead, Method::JobsList]).await;
        let request = next_request(&mut reader).await;
        assert!(request.operation_key.is_none());
        assert_eq!(request.call, Call::JobsRead(expected));
        write_json(
            reader.get_mut(),
            &Response::success(
                request.id,
                ResultValue::JobsRead(StreamReadPage::Text(StreamPage {
                    target: node,
                    stream: Stream::Result,
                    offset: LARGE.into(),
                    limit: 2,
                    text: "é".into(),
                    next_offset: None,
                    retained_bytes: (LARGE + 2).into(),
                    total_bytes: (LARGE + 2).into(),
                    truncated: false,
                    writer_finished: false,
                })),
            ),
        )
        .await;
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    // A host can advertise jobs.read while supporting only the original text representation.
    assert!(!client.supports_binary_read());
    assert!(!client.supports_watch_lifecycle());
    assert!(!client.supports_agent_observation());
    assert!(client.supports_finite_list());
    assert!(!client.supports_turn_timeline());
    assert!(!client.supports_turn_observation());
    assert!(!client.supports_turn_cancel());
    assert!(!client.supports_alarm_lifecycle());
    assert!(!client.supports_alarm_cancel());
    assert_eq!(client.supports_finite_cancel(), None);
    assert!(matches!(
        client.jobs_read_binary(query.clone()).await,
        Err(Error::Protocol(
            "owner does not advertise binary stream reads"
        ))
    ));
    let page = client.jobs_read(query).await.unwrap();
    assert_eq!(page.text, "é");
    assert_eq!(page.offset.get(), LARGE);
    assert!(page.next_offset.is_none() && !page.writer_finished);
    peer.await.unwrap();
}

#[tokio::test]
async fn child_history_greeting_selects_only_the_published_agents_timeline() {
    let child = AgentRef::new(OTHER).unwrap();
    let request = ListTurnsRequest::new(child.clone(), 4);
    let (stream, server) = duplex(4096);
    let expected = request.clone();
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_capabilities(
            server,
            &[Method::JobsList],
            json!({"control_v2":true,"jobs_list_child_turns": OTHER}),
        )
        .await;
        let request = next_request(&mut reader).await;
        assert_eq!(request.call, Call::JobsListTurns(expected.clone()));
        let page = AgentTurns {
            agent: expected.agent,
            after: expected.cursor,
            limit: expected.limit,
            turns: Vec::new(),
            next_cursor: None,
        };
        write_json(
            reader.get_mut(),
            &Response::success(request.id, ResultValue::JobsList(page.into())),
        )
        .await;
    });
    let (read, write) = split(stream);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    assert_eq!(client.selected_child_history_agent(), Some(&child));
    assert!(!client.supports_finite_list() && !client.supports_turn_timeline());
    assert!(matches!(
        client
            .jobs_list_turns(ListTurnsRequest::new(origin(), 4))
            .await,
        Err(Error::Protocol(_))
    ));
    assert_eq!(client.jobs_list_turns(request).await.unwrap().agent, child);
    peer.await.unwrap();
}

async fn turn_history_peer(server: DuplexStream) -> BufReader<DuplexStream> {
    handshake_with_capabilities(
        server,
        &[Method::JobsList],
        json!({"control_v2":true, "jobs_list_turns":true}),
    )
    .await
}

#[tokio::test]
async fn turn_history_pages_stop_at_the_budget_and_resume_from_the_processed_page() {
    let (stream, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = turn_history_peer(server).await;
        for (after, limit, next) in [
            (None, 1, Some("first")),
            (Some("first"), 2, Some("second")),
            (Some("second"), 2, None),
        ] {
            let request = next_request(&mut reader).await;
            let Call::JobsListTurns(list) = request.call else {
                panic!("expected a Turn page");
            };
            assert_eq!(list.agent, origin());
            assert_eq!(list.cursor.as_deref(), after);
            assert_eq!(list.limit, limit);
            let page = AgentTurns {
                agent: list.agent,
                after: list.cursor,
                limit,
                turns: Vec::new(),
                next_cursor: next.map(str::to_owned),
            };
            write_json(
                reader.get_mut(),
                &Response::success(request.id, ResultValue::JobsList(page.into())),
            )
            .await;
        }
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });

    let (read, write) = split(stream);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let first = ListTurnsRequest::new(origin(), 1);
    assert!(client
        .turn_history_pages(first.clone(), 0)
        .next()
        .await
        .unwrap()
        .is_none());
    let mut pages = client.turn_history_pages(first, 1);
    let saved = pages.next().await.unwrap().unwrap().next_cursor;
    assert_eq!(saved.as_deref(), Some("first"));
    assert!(pages.next().await.unwrap().is_none());

    let mut resume = ListTurnsRequest::new(origin(), 2);
    resume.cursor = saved;
    let mut pages = client.turn_history_pages(resume, 4);
    let middle = pages.next().await.unwrap().unwrap();
    assert_eq!(middle.next_cursor.as_deref(), Some("second"));
    assert!(pages.next().await.unwrap().unwrap().next_cursor.is_none());
    assert!(pages.next().await.unwrap().is_none());
    drop(client);
    peer.await.unwrap();
}

#[tokio::test]
async fn turn_history_pages_end_after_a_denied_or_abandoned_pull() {
    let (stream, server) = duplex(4096);
    let (accepted, seen) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = turn_history_peer(server).await;
        let request = next_request(&mut reader).await;
        assert!(
            matches!(request.call, Call::JobsListTurns(list) if list.cursor.as_deref() == Some("saved"))
        );
        let denied = ControlError::new(
            ErrorCode::PermissionDenied,
            "revoked",
            EffectState::NotStarted,
        )
        .unwrap();
        write_json(reader.get_mut(), &Response::error(request.id, denied)).await;
        let request = next_request(&mut reader).await;
        assert!(matches!(request.call, Call::JobsListTurns(list) if list.cursor.is_none()));
        accepted.send(()).unwrap();
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });

    let (read, write) = split(stream);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let mut resume = ListTurnsRequest::new(origin(), 1);
    resume.cursor = Some("saved".into());
    let mut pages = client.turn_history_pages(resume, 2);
    assert!(
        matches!(pages.next().await, Err(Error::Control(e)) if e.code == ErrorCode::PermissionDenied)
    );
    assert!(pages.next().await.unwrap().is_none());
    assert!(client.is_connected());

    let mut pages = client.turn_history_pages(ListTurnsRequest::new(origin(), 1), 2);
    {
        let pull = pages.next();
        tokio::pin!(pull);
        tokio::select! {
            result = &mut pull => panic!("in-flight page completed: {result:?}"),
            result = seen => result.unwrap(),
        }
    }
    assert!(pages.next().await.unwrap().is_none());
    assert!(!client.is_connected());
    peer.await.unwrap();
}

#[tokio::test]
async fn advertised_alarm_round_trips_the_key_deadline_and_source_job() {
    let turn = TurnRef::new(format!("{ORIGIN}/t:1")).unwrap();
    let job = format!("{turn}/j:src_{}", "a".repeat(32));
    let registration =
        json!({"turn":turn,"ref":job,"condition":{"kind":"alarm","at":LARGE.to_string()}});
    let (client, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_methods(server, &[Method::Alarm]).await;
        let request = next_request(&mut reader).await;
        assert_eq!(request.method().as_str(), "alarm");
        assert_eq!(request.operation_key.unwrap().as_str(), "deadline");
        assert!(matches!(request.call, Call::Alarm(p) if p.at.get() == LARGE && p.wake));
        write_json(
            reader.get_mut(),
            &Response::success(
                request.id,
                ResultValue::Alarm(serde_json::from_value(registration).unwrap()),
            ),
        )
        .await;
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    let receipt = client
        .alarm(
            OperationKey::new("deadline").unwrap(),
            sources::AlarmRequest {
                turn,
                at: DecimalU64::new(LARGE),
                wake: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(receipt.reference().unwrap().as_str(), job);
    peer.await.unwrap();
}

#[tokio::test]
async fn receipt_ref_checks_origin_before_the_only_keyed_lookup() {
    let reference = OperationRef {
        origin_agent_ref: origin(),
        operation_key: OperationKey::new("cancel:intent").unwrap(),
    };
    let (client, server) = duplex(4096);
    let key = reference.operation_key.clone();
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let get = next_request(&mut reader).await;
        assert_eq!(get.id.as_str(), "control-2");
        assert!(matches!(get.call, Call::OperationsGet(p) if p.operation_key == key));
        assert!(get.operation_key.is_none());
        write_json(
            reader.get_mut(),
            &Response::success(
                get.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: key,
                    operation: Some(OperationView::JobsCancel(CancelReceipt {
                        target: TurnRef::new(format!("{OTHER}/t:7")).unwrap().into(),
                        request_id: "owner:cancel".into(),
                        state: ControlState::Inspected,
                    })),
                }),
            ),
        )
        .await;
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach_to(read, write, &origin())
        .await
        .unwrap();
    let wrong = OperationRef {
        origin_agent_ref: AgentRef::new(OTHER).unwrap(),
        ..reference.clone()
    };
    assert!(matches!(
        client.operation_receipt(&wrong).await,
        Err(Error::Protocol("operation ref differs from bound origin"))
    ));
    let receipt = client.operation_receipt(&reference).await.unwrap().unwrap();
    receipt
        .validate_projection_for(&origin(), &reference)
        .unwrap();
    assert_eq!(receipt.disposition, Disposition::Unknown);
    assert!(receipt.execution_ref.is_none());
    assert!(
        matches!(receipt.value, Some(OperationView::JobsCancel(op)) if op.request_id == "owner:cancel")
    );
    drop(client);
    peer.await.unwrap();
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
                manage: true,
                ..Default::default()
            },
        };
        write_json(
            reader.get_mut(),
            &Response::success(get.id, ResultValue::AgentsGet(view.clone())),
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

        // Observation is a read with a nested lookup key, never a mutation key
        // or replay of the request that produced the uncertain response.
        let lookup = next_request(&mut reader).await;
        assert!(lookup.operation_key.is_none());
        assert!(matches!(&lookup.call, Call::OperationsGet(value)
            if value.operation_key.as_str() == "intent:one"));
        write_json(
            reader.get_mut(),
            &Response::success(
                lookup.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("intent:one").unwrap(),
                    operation: Some(OperationView::AgentsSend(SendOperation {
                        agent_ref: origin(),
                        receipt: InputSubmission {
                            request_id: "host:original".into(),
                            state: QueueState::Pending,
                            revision: DecimalU64::new(LARGE),
                            turn_id: None,
                        },
                    })),
                }),
            ),
        )
        .await;
        let absent = next_request(&mut reader).await;
        assert!(absent.operation_key.is_none());
        assert!(matches!(&absent.call, Call::OperationsGet(value)
            if value.operation_key.as_str() == "not-observed"));
        write_json(
            reader.get_mut(),
            &Response::success(
                absent.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("not-observed").unwrap(),
                    operation: None,
                }),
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
            if value.target.as_str() == format!("{ORIGIN}/t:{LARGE}")));
        write_json(
            reader.get_mut(),
            &Response::success(
                cancel.id,
                ResultValue::JobsCancel(CancelReceipt {
                    request_id: "host:cancel".into(),
                    target: TurnRef::new(format!("{ORIGIN}/t:{LARGE}")).unwrap().into(),
                    state: ControlState::Applied,
                }),
            ),
        )
        .await;

        let observation = next_request(&mut reader).await;
        assert!(observation.operation_key.is_none());
        assert!(matches!(&observation.call, Call::OperationsGet(value)
            if value.operation_key.as_str() == "cancel:one"));
        write_json(
            reader.get_mut(),
            &Response::success(
                observation.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("cancel:one").unwrap(),
                    operation: Some(OperationView::JobsCancel(CancelReceipt {
                        target: TurnRef::new(format!("{ORIGIN}/t:{LARGE}")).unwrap().into(),
                        request_id: "host:cancel".into(),
                        state: ControlState::Inspected,
                    })),
                }),
            ),
        )
        .await;

        for (turn_id, observation) in [
            (
                LARGE,
                Some(TurnObservation {
                    status: TurnStatus::Completed,
                    attachment: TurnAttachment::Conflict,
                    provider_dispatch_unknown: true,
                    result: Some(TurnResult {
                        answer: "Preserved paid result.".into(),
                        answer_truncated: false,
                        needs_reconciliation: true,
                    }),
                }),
            ),
            (LARGE + 1, None),
        ] {
            let job = next_request(&mut reader).await;
            let execution_ref = TurnRef::new(format!("{ORIGIN}/t:{turn_id}")).unwrap();
            assert!(job.operation_key.is_none());
            assert!(matches!(&job.call, Call::JobsGet(value)
                if value.target.as_str() == execution_ref.as_str()));
            write_json(
                reader.get_mut(),
                &Response::success(
                    job.id,
                    ResultValue::JobsGet(JobSnapshot::Snapshot {
                        version: JobVersion::new("v").unwrap(),
                        value: JobSnapshotValue::Turn {
                            activity: observation.as_ref().map(|_| TurnJobActivity::Settled {
                                outcome: SettledTurnOutcome::Completed,
                            }),
                            job: JobLookup {
                                execution_ref,
                                observation,
                            },
                            admitted_harness: HarnessSelection::Unbound,
                        },
                    }),
                ),
            )
            .await;
        }

        let list = next_request(&mut reader).await;
        assert!(matches!(&list.call, Call::AgentsList(request)
            if request.project_ref.as_str() == origin().project_ref() && request.limit == 1));
        assert!(list.operation_key.is_none());
        write_json(
            reader.get_mut(),
            &Response::success(
                list.id,
                ResultValue::AgentsList(AgentPage {
                    project_ref: ProjectRef::new(origin().project_ref()).unwrap(),
                    agents: vec![view.clone()],
                    next_after: Some(origin()),
                }),
            ),
        )
        .await;

        let edit = next_request(&mut reader).await;
        assert!(matches!(&edit.call, Call::AgentsEdit(request)
            if request.title == "Edited" && request.expected_revision.get() == LARGE));
        assert!(edit.operation_key.is_none());
        let mut state = view;
        state.title = "Edited".into();
        state.revision = DecimalU64::new(LARGE + 1);
        write_json(
            reader.get_mut(),
            &Response::success(edit.id, ResultValue::AgentsEdit(state.clone())),
        )
        .await;

        let admission = next_request(&mut reader).await;
        assert!(matches!(&admission.call, Call::AgentsAdmission(request)
            if request.state == AgentAdmission::Held && request.expected_revision.get() == LARGE + 1));
        assert!(admission.operation_key.is_none());
        state.admission = AgentAdmission::Held;
        state.revision = DecimalU64::new(LARGE + 2);
        write_json(
            reader.get_mut(),
            &Response::success(admission.id, ResultValue::AgentsAdmission(state.clone())),
        )
        .await;

        let access = next_request(&mut reader).await;
        assert!(
            matches!(&access.call, Call::AgentsAccessList(request) if request.agent_ref == origin())
        );
        assert!(access.operation_key.is_none());
        write_json(
            reader.get_mut(),
            &Response::success(
                access.id,
                ResultValue::AgentsAccessList(AgentAccessView {
                    agent_ref: origin(),
                    owner_ref: PrincipalRef::new("/d:personal/i:alice").unwrap(),
                    entries: vec![AgentAccessEntry {
                        principal_ref: PrincipalRef::new("/d:personal/i:bob").unwrap(),
                        kind: PrincipalKind::User,
                        permissions: AgentPermissions {
                            view: true,
                            ..Default::default()
                        },
                        grant_revision: DecimalU64::new(LARGE),
                    }],
                    revision: state.revision,
                    acl_revision: DecimalU64::new(LARGE),
                    permissions: state.permissions,
                }),
            ),
        )
        .await;

        let revoke = next_request(&mut reader).await;
        assert!(matches!(&revoke.call, Call::AgentsAccessSet(request)
            if request.permissions.is_none() && request.expected_revision.get() == LARGE + 2));
        assert!(revoke.operation_key.is_none());
        state.revision = DecimalU64::new(LARGE + 3);
        write_json(
            reader.get_mut(),
            &Response::success(revoke.id, ResultValue::AgentsAccessSet(state)),
        )
        .await;

        let plan = next_request(&mut reader).await;
        assert!(matches!(&plan.call, Call::InputsList(request) if request.agent_ref == origin()));
        assert!(plan.operation_key.is_none());
        let staged_id = InputId::new("q:staged").unwrap();
        write_json(
            reader.get_mut(),
            &Response::success(
                plan.id,
                ResultValue::InputsList(InputPlanView {
                    agent_ref: origin(),
                    revision: DecimalU64::new(LARGE),
                    items: vec![InputSummary {
                        id: staged_id.clone(),
                        intent: InputIntent::Followup { after: None },
                    }],
                }),
            ),
        )
        .await;
        let read = next_request(&mut reader).await;
        assert!(matches!(&read.call, Call::InputsRead(request)
            if request.id == staged_id && request.expected_revision.get() == LARGE
                && request.offset == 0 && request.limit == 4));
        assert!(read.operation_key.is_none());
        write_json(
            reader.get_mut(),
            &Response::success(
                read.id,
                ResultValue::InputsRead(InputText {
                    agent_ref: origin(),
                    id: staged_id.clone(),
                    revision: DecimalU64::new(LARGE),
                    offset: 0,
                    total_bytes: 6,
                    text: "α".into(),
                    next_offset: Some(2),
                }),
            ),
        )
        .await;
        let send = next_request(&mut reader).await;
        assert_eq!(send.operation_key.as_ref().unwrap().as_str(), "staged:send");
        assert!(matches!(&send.call, Call::InputsSend(request)
            if request.expected_revision.get() == LARGE
                && request.ids.as_deref() == Some(std::slice::from_ref(&staged_id))));
        write_json(
            reader.get_mut(),
            &Response::error(
                send.id.clone(),
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "Inspect original Input mutation custody.",
                    EffectState::Unknown,
                )
                .unwrap(),
            ),
        )
        .await;
        // No automatic mutation retry: the next frame inspects original custody.
        let lookup = next_request(&mut reader).await;
        assert!(lookup.operation_key.is_none());
        assert!(matches!(&lookup.call, Call::OperationsGet(request)
            if request.operation_key.as_str() == "staged:send"));
        let sent = InputMutationReceipt {
            agent_ref: origin(),
            request_id: format!("ho_{}", "a".repeat(64)),
            operation: InputOperation::Send,
            state: InputMutationState::Applied,
            resulting_revision: Some(DecimalU64::new(LARGE + 1)),
            input_ids: vec![staged_id],
        };
        write_json(
            reader.get_mut(),
            &Response::success(
                lookup.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("staged:send").unwrap(),
                    operation: Some(OperationView::InputsSend(sent.clone())),
                }),
            ),
        )
        .await;
        let replay = next_request(&mut reader).await;
        assert_eq!(replay.call, send.call);
        assert_eq!(replay.operation_key, send.operation_key);
        assert_ne!(replay.id, send.id);
        write_json(
            reader.get_mut(),
            &Response::success(replay.id, ResultValue::InputsSend(sent)),
        )
        .await;

        let discover = next_request(&mut reader).await;
        assert_eq!(discover.method(), Method::SystemDescribe);
        let mut configured = SystemDescription::baseline(origin());
        configured.capabilities.methods.extend(
            [Method::AgentsCreate, Method::AgentsClose].map(|method| method.as_str().to_owned()),
        );
        write_json(
            reader.get_mut(),
            &Response::success(discover.id, ResultValue::SystemDescribe(configured)),
        )
        .await;
        let create = next_request(&mut reader).await;
        assert_eq!(create.method(), Method::AgentsCreate);
        assert_eq!(
            create.operation_key.as_ref().unwrap().as_str(),
            "create:helper"
        );
        assert!(matches!(&create.call, Call::AgentsCreate(request)
            if request.title.as_deref() == Some("Helper") && request.task.is_none()));
        write_json(
            reader.get_mut(),
            &Response::error(
                create.id.clone(),
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "Inspect original construction custody.",
                    EffectState::Unknown,
                )
                .unwrap(),
            ),
        )
        .await;
        let lookup = next_request(&mut reader).await;
        assert!(matches!(&lookup.call, Call::OperationsGet(request)
            if request.operation_key.as_str() == "create:helper"));
        write_json(
            reader.get_mut(),
            &Response::success(
                lookup.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("create:helper").unwrap(),
                    operation: Some(OperationView::AgentsCreate(CreateAgentReceipt {
                        initial_input: None,
                        request_id: "construction-original".into(),
                        state: AgentCreateState::Applied,
                        agent_ref: Some(AgentRef::new(OTHER).unwrap()),
                    })),
                }),
            ),
        )
        .await;
        let replay = next_request(&mut reader).await;
        assert_eq!(replay.call, create.call);
        assert_eq!(replay.operation_key, create.operation_key);
        write_json(
            reader.get_mut(),
            &Response::success(
                replay.id,
                ResultValue::AgentsCreate(AgentView {
                    agent_ref: AgentRef::new(OTHER).unwrap(),
                    title: "Helper".into(),
                    revision: DecimalU64::new(1),
                    lifecycle: AgentLifecycle::Open,
                    admission: AgentAdmission::Open,
                    active_turn: None,
                    permissions: AgentPermissions {
                        view: true,
                        manage: true,
                        ..Default::default()
                    },
                }),
            ),
        )
        .await;

        let close = next_request(&mut reader).await;
        assert!(close.operation_key.is_none());
        assert!(matches!(&close.call, Call::AgentsClose(request)
            if request.agent_ref.as_str() == OTHER && request.expected_revision.get() == 1));
        write_json(
            reader.get_mut(),
            &Response::success(
                close.id,
                ResultValue::AgentsClose(AgentView {
                    agent_ref: AgentRef::new(OTHER).unwrap(),
                    title: "Helper".into(),
                    revision: DecimalU64::new(2),
                    lifecycle: AgentLifecycle::Closing,
                    admission: AgentAdmission::Held,
                    active_turn: None,
                    permissions: AgentPermissions {
                        view: true,
                        manage: true,
                        ..Default::default()
                    },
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
    assert!(matches!(
        client
            .create(
                OperationKey::new("unsupported").unwrap(),
                CreateAgentRequest::default()
            )
            .await,
        Err(Error::Protocol(_))
    ));
    assert!(client.is_connected());
    assert!(matches!(
        client
            .agents_close(CloseAgentRequest {
                agent_ref: origin(),
                expected_revision: DecimalU64::new(LARGE),
            })
            .await,
        Err(Error::Protocol(_))
    ));
    assert!(client.is_connected());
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
    let lookup = client.operation(&key).await.unwrap();
    assert_eq!(lookup.operation_key, key);
    let Some(OperationView::AgentsSend(original)) = lookup.operation else {
        panic!("expected original send custody");
    };
    assert_eq!(original.agent_ref, origin());
    assert_eq!(original.receipt.request_id, "host:original");
    assert_eq!(original.receipt.state, QueueState::Pending);
    assert_eq!(original.receipt.revision.get(), LARGE);
    assert!(client
        .operation(&OperationKey::new("not-observed").unwrap())
        .await
        .unwrap()
        .operation
        .is_none());
    let receipt = client.send(key, text_request()).await.unwrap();
    assert_eq!(receipt.request_id, "host:original");
    assert_eq!(receipt.turn_id.unwrap().get(), LARGE);
    let cancel = client
        .jobs_cancel(
            OperationKey::new("cancel:one").unwrap(),
            CancelJobRequest {
                target: TurnRef::new(format!("{ORIGIN}/t:{LARGE}")).unwrap().into(),
                expected_revision: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(cancel.target.as_str(), format!("{ORIGIN}/t:{LARGE}"));
    assert_eq!(cancel.state, ControlState::Applied);
    let lookup = client
        .operation(&OperationKey::new("cancel:one").unwrap())
        .await
        .unwrap();
    let Some(OperationView::JobsCancel(original)) = lookup.operation else {
        panic!("expected original cancellation custody");
    };
    assert_eq!(original.target.as_str(), format!("{ORIGIN}/t:{LARGE}"));
    assert_eq!(original.state, ControlState::Inspected);
    let JobSnapshot::Snapshot {
        value: JobSnapshotValue::Turn { job, .. },
        ..
    } = client.jobs_get(original.target.clone()).await.unwrap()
    else {
        panic!("expected Turn snapshot")
    };
    assert_eq!(job.execution_ref.as_str(), original.target.as_str());
    let observation = job.observation.unwrap();
    assert_eq!(observation.status, TurnStatus::Completed);
    assert_eq!(observation.attachment, TurnAttachment::Conflict);
    assert!(observation.provider_dispatch_unknown);
    let result = observation.result.unwrap();
    assert_eq!(result.answer, "Preserved paid result.");
    assert!(!result.answer_truncated);
    assert!(result.needs_reconciliation);
    assert!(matches!(
        client
            .jobs_get(TurnRef::new(format!("{ORIGIN}/t:{}", LARGE + 1)).unwrap())
            .await
            .unwrap(),
        JobSnapshot::Snapshot {
            value: JobSnapshotValue::Turn {
                job: JobLookup {
                    observation: None,
                    ..
                },
                ..
            },
            ..
        }
    ));
    let page = client
        .list(ListAgentsRequest {
            project_ref: ProjectRef::new(origin().project_ref()).unwrap(),
            after: None,
            limit: 1,
        })
        .await
        .unwrap();
    assert_eq!(page.agents.len(), 1);
    assert_eq!(page.next_after, Some(origin()));
    let edited = client
        .edit(EditAgentRequest {
            agent_ref: origin(),
            expected_revision: DecimalU64::new(LARGE),
            title: "Edited".into(),
        })
        .await
        .unwrap();
    assert_eq!(edited.title, "Edited");
    assert_eq!(edited.revision.get(), LARGE + 1);
    let held = client
        .admission(SetAgentAdmissionRequest {
            agent_ref: origin(),
            expected_revision: edited.revision,
            state: AgentAdmission::Held,
        })
        .await
        .unwrap();
    assert_eq!(held.admission, AgentAdmission::Held);
    let access = client.access_list(&origin()).await.unwrap();
    assert_eq!(access.revision.get(), LARGE + 2);
    assert_eq!(access.entries[0].kind, PrincipalKind::User);
    let revoked = client
        .access_set(SetAgentAccessRequest {
            agent_ref: origin(),
            expected_revision: access.revision,
            principal_ref: access.entries[0].principal_ref.clone(),
            permissions: None,
        })
        .await
        .unwrap();
    assert_eq!(revoked.revision.get(), LARGE + 3);
    let plan = client.inputs_list(&origin()).await.unwrap();
    let chunk = client
        .inputs_read(ReadInputRequest {
            agent_ref: origin(),
            id: plan.items[0].id.clone(),
            expected_revision: plan.revision,
            offset: 0,
            limit: 4,
        })
        .await
        .unwrap();
    assert_eq!(chunk.text, "α");
    assert_eq!(chunk.next_offset, Some(2));
    let staged_key = OperationKey::new("staged:send").unwrap();
    let staged_send = SendInputsRequest {
        agent_ref: origin(),
        expected_revision: plan.revision,
        ids: Some(vec![plan.items[0].id.clone()]),
    };
    let Error::Control(error) = client
        .inputs_send(staged_key.clone(), staged_send.clone())
        .await
        .unwrap_err()
    else {
        panic!("expected uncertain staged Send")
    };
    assert_eq!(error.effect_state, EffectState::Unknown);
    assert!(client.is_connected());
    let original = client.operation(&staged_key).await.unwrap();
    let Some(OperationView::InputsSend(original)) = original.operation else {
        panic!("expected original Input mutation receipt");
    };
    assert_eq!(original.resulting_revision.unwrap().get(), LARGE + 1);
    let replayed = client.inputs_send(staged_key, staged_send).await.unwrap();
    assert_eq!(replayed, original);
    assert!(client
        .describe()
        .await
        .unwrap()
        .capabilities
        .supports(Method::AgentsCreate));
    let create_key = OperationKey::new("create:helper").unwrap();
    let creation = CreateAgentRequest {
        title: Some("Helper".into()),
        ..Default::default()
    };
    let Error::Control(error) = client
        .create(create_key.clone(), creation.clone())
        .await
        .unwrap_err()
    else {
        panic!("expected original activation uncertainty")
    };
    assert_eq!(error.effect_state, EffectState::Unknown);
    assert!(client.is_connected());
    let publication = client.operation(&create_key).await.unwrap();
    let Some(OperationView::AgentsCreate(publication)) = publication.operation else {
        panic!("expected original publication receipt")
    };
    assert_eq!(publication.state, AgentCreateState::Applied);
    assert_eq!(publication.agent_ref.as_ref().unwrap().as_str(), OTHER);
    let created = client.create(create_key, creation).await.unwrap();
    assert_eq!(created.agent_ref, publication.agent_ref.unwrap());
    assert!(client
        .description()
        .capabilities
        .supports(Method::AgentsClose));
    let closing = client
        .agents_close(CloseAgentRequest {
            agent_ref: created.agent_ref,
            expected_revision: created.revision,
        })
        .await
        .unwrap();
    assert_eq!(closing.lifecycle, AgentLifecycle::Closing);
    assert_eq!(closing.revision.get(), 2);
    assert!(client.is_connected());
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
async fn observation_window_tracks_exact_comparisons_and_never_rebaselines_or_retries() {
    for deny in [false, true] {
        let (client, server) = duplex(4096);
        let turn = TurnRef::new(format!("{OTHER}/t:{LARGE}")).unwrap();
        let target = JobTarget::from(turn.clone());
        let expected = target.clone();
        let peer = tokio::spawn(async move {
            let mut reader = handshake(server).await;
            for i in 0..4 {
                let request = next_request(&mut reader).await;
                assert!(request.operation_key.is_none());
                assert_eq!(request.id.as_str(), format!("control-{}", i + 2));
                let snapshot = |s: &str| JobSnapshot::Snapshot {
                    version: JobVersion::new(s).unwrap(),
                    value: JobSnapshotValue::Turn {
                        activity: None,
                        job: JobLookup {
                            execution_ref: turn.clone(),
                            observation: None,
                        },
                        admitted_harness: HarnessSelection::Unbound,
                    },
                };
                let value = if i == 0 {
                    assert!(matches!(request.call, Call::JobsGet(r)
                        if r.target == expected && r.after.is_none()));
                    ResultValue::JobsGet(snapshot("obs.a"))
                } else {
                    let after = if i <= 2 { "obs.a" } else { "obs.b" };
                    assert!(matches!(request.call, Call::JobsGet(r)
                        if r.target == expected && r.after.as_ref().unwrap().as_str() == after && r.wait_ms == 0));
                    if i == 3 && deny {
                        write_json(
                            reader.get_mut(),
                            &Response::error(
                                request.id,
                                ControlError::new(
                                    ErrorCode::PermissionDenied,
                                    "revoked",
                                    EffectState::NotStarted,
                                )
                                .unwrap(),
                            ),
                        )
                        .await;
                        break;
                    }
                    ResultValue::JobsGet(match i {
                        1 => JobSnapshot::Unchanged {
                            version: JobVersion::new("obs.a").unwrap(),
                        },
                        2 => snapshot("obs.b"),
                        _ => JobSnapshot::Stale,
                    })
                };
                write_json(reader.get_mut(), &Response::success(request.id, value)).await;
            }
            assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
        });
        let (read, write) = split(client);
        let mut client = StdioClient::attach(read, write).await.unwrap();
        assert!(client
            .watch_job(target.clone(), 1, MAX_JOB_WAIT_MS + 1)
            .is_err());
        assert!(client
            .watch_job(target.clone(), 0, 0)
            .unwrap()
            .next()
            .await
            .unwrap()
            .is_none());
        let mut window = client.watch_job(target, 5, 0).unwrap();
        assert!(
            matches!(window.next().await.unwrap(), Some(JobSnapshot::Snapshot { version: cursor, .. }) if cursor.as_str() == "obs.a")
        );
        assert!(
            matches!(window.next().await.unwrap(), Some(JobSnapshot::Unchanged { version: cursor }) if cursor.as_str() == "obs.a")
        );
        assert!(
            matches!(window.next().await.unwrap(), Some(JobSnapshot::Snapshot { version: cursor, .. }) if cursor.as_str() == "obs.b")
        );
        if deny {
            assert!(
                matches!(window.next().await, Err(Error::Control(e)) if e.code == ErrorCode::PermissionDenied)
            );
        } else {
            assert_eq!(window.next().await.unwrap(), Some(JobSnapshot::Stale));
        }
        assert!(window.next().await.unwrap().is_none());
        assert!(client.is_connected());
        drop(client);
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn dropping_an_inflight_window_pull_detaches_without_another_call() {
    let (client, server) = duplex(4096);
    let (accepted, observed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let request = next_request(&mut reader).await;
        assert!(
            matches!(request.call, Call::JobsGet(r) if r.target.as_str() == ORIGIN && r.after.is_none())
        );
        accepted.send(()).unwrap();
        assert_eq!(reader.read_line(&mut String::new()).await.unwrap(), 0);
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let mut window = client.watch_job(origin(), 4, 0).unwrap();
    {
        let pull = window.next();
        tokio::pin!(pull);
        tokio::select! {
            result = &mut pull => panic!("unexpected completed read: {result:?}"),
            result = observed => result.unwrap(),
        }
    }
    assert!(window.next().await.unwrap().is_none());
    assert!(!client.is_connected());
    peer.await.unwrap();
}

#[tokio::test]
async fn observation_watch_checks_bounds_before_io_and_cancellation_closes_the_stream() {
    let (client, server) = duplex(4096);
    let (accepted, observed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = handshake(server).await;
        let request = next_request(&mut reader).await;
        assert!(request.operation_key.is_none());
        assert!(matches!(&request.call, Call::JobsGet(watch)
            if watch.target.as_str() == ORIGIN
                && watch.after.as_ref().unwrap().as_str() == "obs1.original"
                && watch.wait_ms == MAX_JOB_WAIT_MS));
        accepted.send(()).unwrap();
        let mut remaining = Vec::new();
        reader.read_to_end(&mut remaining).await.unwrap();
        assert!(remaining.is_empty());
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let mut request = GetJobRequest {
        target: origin().into(),
        after: Some(JobVersion::new("obs1.original").unwrap()),
        wait_ms: MAX_JOB_WAIT_MS + 1,
    };
    assert!(matches!(
        client.jobs_get(request.clone()).await,
        Err(Error::Protocol(_))
    ));
    assert!(client.is_connected());
    request.wait_ms = MAX_JOB_WAIT_MS;
    {
        let watch = client.jobs_get(request);
        tokio::pin!(watch);
        tokio::select! {
            result = &mut watch => panic!("unexpected completed watch: {result:?}"),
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

#[tokio::test]
async fn harnesses_list_rejects_pages_outside_the_bound_scope() {
    const FOREIGN: &str = "/d:personal/i:alice/p:elsewhere/a:other";
    for (selector, returned, valid) in [
        (None, ORIGIN, true),
        (None, OTHER, false),
        (Some(OTHER), OTHER, true),
        (Some(FOREIGN), FOREIGN, false),
    ] {
        let (client, server) = duplex(4096);
        let peer = tokio::spawn(async move {
            let mut reader = handshake(server).await;
            let request = next_request(&mut reader).await;
            assert!(request.operation_key.is_none());
            assert!(matches!(&request.call, Call::HarnessesList(params)
                if params.scope_agent_ref.as_ref().map(AgentRef::as_str) == selector));
            write_json(
                reader.get_mut(),
                &Response::success(
                    request.id,
                    ResultValue::HarnessesList(HarnessPage {
                        scope_agent_ref: AgentRef::new(returned).unwrap(),
                        candidates: vec![],
                        next_after: None,
                    }),
                ),
            )
            .await;
        });
        let (read, write) = split(client);
        let mut client = StdioClient::attach(read, write).await.unwrap();
        let page = client
            .harnesses_list(ListHarnessesRequest {
                scope_agent_ref: selector.map(|scope| AgentRef::new(scope).unwrap()),
                after: None,
                limit: 1,
            })
            .await;
        if valid {
            assert_eq!(page.unwrap().scope_agent_ref.as_str(), returned);
        } else {
            assert!(matches!(page, Err(Error::Protocol(_))));
        }
        assert_eq!(client.is_connected(), valid);
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn sandboxes_list_pins_even_an_implicit_empty_page_to_the_bound_project() {
    let foreign = ProjectRef::new("/d:personal/i:alice/p:elsewhere").unwrap();
    let (client, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_methods(server, &[Method::SandboxesList]).await;
        for project in [ProjectRef::new(origin().project_ref()).unwrap(), foreign] {
            let request = next_request(&mut reader).await;
            assert!(
                matches!(&request.call, Call::SandboxesList(p) if p.project.is_none() && p.cursor.is_none())
            );
            assert!(request.operation_key.is_none());
            write_json(
                reader.get_mut(),
                &Response::success(
                    request.id,
                    ResultValue::SandboxesList(SandboxPage {
                        project,
                        items: vec![],
                        next_cursor: None,
                    }),
                ),
            )
            .await;
        }
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let implicit = ListSandboxesRequest {
        project: None,
        cursor: None,
        limit: 1,
    };
    assert!(client
        .sandboxes_list(ListSandboxesRequest {
            cursor: Some(SandboxRef::new("/d:personal/i:alice/p:elsewhere/s:0").unwrap()),
            ..implicit.clone()
        })
        .await
        .is_err());
    assert!(client
        .sandboxes_list(implicit.clone())
        .await
        .unwrap()
        .items
        .is_empty());
    assert!(matches!(
        client.sandboxes_list(implicit).await,
        Err(Error::Protocol(_))
    ));
    assert!(!client.is_connected());
    peer.await.unwrap();
}

#[tokio::test]
async fn harness_candidates_and_activation_share_original_receipt_recovery() {
    let components = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture".into(),
        id: "default".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    let definition = HarnessDefinition {
        definition_schema: 1,
        tools: None,
        hooks: None,
        name: "original".into(),
        instructions: vec!["Preserve scope.".into()],
        context: components[0].clone(),
        strategy: components[1].clone(),
        route: components[2].clone(),
        toolset: components[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 8,
            max_tool_calls: 16,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 4096,
        },
        settings: Default::default(),
        components: components
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    }
    .normalize()
    .unwrap();
    let receipt = HarnessPrepareReceipt {
        request_id: "ho_candidate".into(),
        revision: HarnessRevisionRef::new("hrev_original").unwrap(),
        digest: definition.digest().unwrap(),
        scope_agent_ref: origin(),
    };
    let peer_definition = definition.clone();
    let peer_receipt = receipt.clone();
    let (client, server) = duplex(4096);
    let peer = tokio::spawn(async move {
        let mut reader = handshake_with_methods(server, &[Method::HarnessesActivate]).await;
        let prepared = next_request(&mut reader).await;
        assert_eq!(
            prepared.operation_key.as_ref().unwrap().as_str(),
            "prepare:one"
        );
        assert!(matches!(&prepared.call, Call::HarnessesPrepare(request)
            if request.definition == *peer_definition.as_definition()));
        write_json(
            reader.get_mut(),
            &Response::error(
                prepared.id.clone(),
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "Inspect original candidate custody.",
                    EffectState::Unknown,
                )
                .unwrap(),
            ),
        )
        .await;
        let lookup = next_request(&mut reader).await;
        assert!(lookup.operation_key.is_none());
        assert!(matches!(&lookup.call, Call::OperationsGet(request)
            if request.operation_key.as_str() == "prepare:one"));
        write_json(
            reader.get_mut(),
            &Response::success(
                lookup.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("prepare:one").unwrap(),
                    operation: Some(OperationView::HarnessesPrepare(peer_receipt.clone())),
                }),
            ),
        )
        .await;
        let replay = next_request(&mut reader).await;
        assert_eq!(replay.call, prepared.call);
        assert_eq!(replay.operation_key, prepared.operation_key);
        assert_ne!(replay.id, prepared.id);
        write_json(
            reader.get_mut(),
            &Response::success(
                replay.id,
                ResultValue::HarnessesPrepare(peer_receipt.clone()),
            ),
        )
        .await;
        let get = next_request(&mut reader).await;
        assert!(get.operation_key.is_none());
        assert!(
            matches!(&get.call, Call::HarnessesGet(request) if request.revision == peer_receipt.revision)
        );
        write_json(
            reader.get_mut(),
            &Response::success(
                get.id,
                ResultValue::HarnessesGet(Box::new(HarnessRevision {
                    revision: peer_receipt.revision.clone(),
                    scope_agent_ref: origin(),
                    digest: peer_receipt.digest.clone(),
                    definition: peer_definition.as_definition().clone(),
                })),
            ),
        )
        .await;
        let mut variant = peer_definition.as_definition().clone();
        variant.name = "variant".into();
        let diff = next_request(&mut reader).await;
        assert!(diff.operation_key.is_none());
        let Call::HarnessesDiff(request) = diff.call else {
            panic!("expected diff")
        };
        assert_eq!(request.before, peer_receipt.revision);
        assert_eq!(request.after.as_str(), "hrev_variant");
        write_json(
            reader.get_mut(),
            &Response::success(
                diff.id,
                ResultValue::HarnessesDiff(DiffHarnessResult {
                    before: request.before,
                    after: request.after,
                    diff: peer_definition.diff(&variant.normalize().unwrap()),
                }),
            ),
        )
        .await;
        for bound in [false, true] {
            let binding = next_request(&mut reader).await;
            assert!(binding.operation_key.is_none());
            let Call::JobsGet(request) = binding.call else {
                panic!("expected binding lookup");
            };
            let agent_ref = if bound {
                AgentRef::new(OTHER).unwrap()
            } else {
                origin()
            };
            assert_eq!(request.target.as_str(), agent_ref.as_str());
            write_json(
                reader.get_mut(),
                &Response::success(
                    binding.id,
                    ResultValue::JobsGet(JobSnapshot::Snapshot {
                        version: JobVersion::new("selection").unwrap(),
                        value: JobSnapshotValue::Agent {
                            agent: AgentView {
                                agent_ref: agent_ref.clone(),
                                title: "Agent".into(),
                                revision: 1.into(),
                                lifecycle: AgentLifecycle::Open,
                                admission: AgentAdmission::Open,
                                active_turn: None,
                                permissions: AgentPermissions {
                                    view: true,
                                    ..Default::default()
                                },
                            },
                            activity: Some(AgentJobActivity {
                                state: AgentJobState::Idle,
                                queued: 0.into(),
                                current_turn: 1.into(),
                            }),
                            selected_harness: if bound {
                                HarnessSelection::Bound(HarnessBinding {
                                    agent_ref,
                                    revision: peer_receipt.revision.clone(),
                                    digest: peer_receipt.digest.clone(),
                                    binding_revision: DecimalU64::new(LARGE),
                                })
                            } else {
                                HarnessSelection::Unbound
                            },
                        },
                    }),
                ),
            )
            .await;
        }
        // Transport fixture only: original native execution is qualified by
        // the real host/driver scenario, not by these serialized receipts.
        let activation = next_request(&mut reader).await;
        assert_eq!(
            activation.operation_key.as_ref().unwrap().as_str(),
            "activate:one"
        );
        let Call::HarnessesActivate(parameters) = &activation.call else {
            panic!("expected activation");
        };
        assert_eq!(parameters.agent_ref.as_str(), OTHER);
        assert_eq!(parameters.expected_binding.get(), LARGE);
        assert_eq!(parameters.revision, peer_receipt.revision);
        let activation_receipt = HarnessActivationReceipt {
            request_id: "ho_activation".into(),
            binding: HarnessBinding {
                agent_ref: parameters.agent_ref.clone(),
                revision: parameters.revision.clone(),
                digest: peer_receipt.digest.clone(),
                binding_revision: DecimalU64::new(LARGE + 1),
            },
        };
        write_json(
            reader.get_mut(),
            &Response::error(
                activation.id.clone(),
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "Inspect original activation custody.",
                    EffectState::Unknown,
                )
                .unwrap(),
            ),
        )
        .await;
        let lookup = next_request(&mut reader).await;
        assert!(lookup.operation_key.is_none());
        assert!(
            matches!(&lookup.call, Call::OperationsGet(request) if request.operation_key.as_str() == "activate:one")
        );
        write_json(
            reader.get_mut(),
            &Response::success(
                lookup.id,
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("activate:one").unwrap(),
                    operation: Some(OperationView::HarnessesActivate(activation_receipt.clone())),
                }),
            ),
        )
        .await;
        let replay = next_request(&mut reader).await;
        assert_eq!(replay.call, activation.call);
        assert_eq!(replay.operation_key, activation.operation_key);
        assert_ne!(replay.id, activation.id);
        write_json(
            reader.get_mut(),
            &Response::success(
                replay.id,
                ResultValue::HarnessesActivate(activation_receipt.clone()),
            ),
        )
        .await;
        let mismatched = next_request(&mut reader).await;
        let mut wrong = activation_receipt;
        wrong.binding.binding_revision = DecimalU64::new(LARGE + 2);
        write_json(
            reader.get_mut(),
            &Response::success(mismatched.id, ResultValue::HarnessesActivate(wrong)),
        )
        .await;
    });
    let (read, write) = split(client);
    let mut client = StdioClient::attach(read, write).await.unwrap();
    let key = OperationKey::new("prepare:one").unwrap();
    let request = PrepareHarnessRequest {
        definition: definition.as_definition().clone(),
    };
    let original = client.operation_ref(&key);
    let Error::Control(error) = client
        .harnesses()
        .prepare(&key, request.clone())
        .await
        .unwrap_err()
    else {
        panic!("expected uncertain preparation");
    };
    assert_eq!(error.effect_state, EffectState::Unknown);
    let candidate = client
        .harnesses()
        .recover_prepare(&original)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(candidate.operation_ref, original);
    assert_eq!(candidate.receipt, receipt);
    assert_eq!(
        client.harnesses_prepare(key, request).await.unwrap(),
        receipt
    );
    let mut other_origin = candidate.clone();
    other_origin.operation_ref.origin_agent_ref = AgentRef::new(OTHER).unwrap();
    assert!(other_origin.get(&mut client).await.is_err());
    let revision = candidate.get(&mut client).await.unwrap();
    assert_eq!(revision.definition, *definition.as_definition());
    let diff = client
        .harnesses_diff(DiffHarnessRequest {
            before: receipt.revision,
            after: HarnessRevisionRef::new("hrev_variant").unwrap(),
        })
        .await
        .unwrap();
    assert_eq!(diff.diff.fields, vec![HarnessField::Name]);
    assert!(diff.diff.components.is_empty());
    assert!(client.agent(&origin()).harness().await.unwrap().is_none());
    let target = AgentRef::new(OTHER).unwrap();
    assert_eq!(
        client.agent(&target).harness().await.unwrap(),
        Some(HarnessBinding {
            agent_ref: target.clone(),
            revision: HarnessRevisionRef::new("hrev_original").unwrap(),
            digest: definition.digest().unwrap(),
            binding_revision: DecimalU64::new(LARGE),
        })
    );
    let activation_key = OperationKey::new("activate:one").unwrap();
    let activation = ActivateHarnessRequest {
        agent_ref: AgentRef::new(OTHER).unwrap(),
        revision: HarnessRevisionRef::new("hrev_original").unwrap(),
        expected_binding: DecimalU64::new(LARGE),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let Error::Control(error) = client
        .harnesses_activate(activation_key.clone(), activation.clone())
        .await
        .unwrap_err()
    else {
        panic!("expected uncertain activation");
    };
    assert_eq!(error.effect_state, EffectState::Unknown);
    let recovered = client.operation(&activation_key).await.unwrap();
    let Some(OperationView::HarnessesActivate(recovered)) = recovered.operation else {
        panic!("expected activation custody");
    };
    assert_eq!(recovered.binding.binding_revision.get(), LARGE + 1);
    assert_eq!(
        client
            .harnesses_activate(activation_key, activation.clone())
            .await
            .unwrap(),
        recovered
    );
    assert!(client.is_connected());
    assert!(matches!(
        client
            .harnesses_activate(OperationKey::new("activate:wrong").unwrap(), activation)
            .await,
        Err(Error::Protocol(_))
    ));
    assert!(!client.is_connected());
    peer.await.unwrap();

    // Both direct preparation and its recovered receipt remain bound to the
    // attached origin. A valid digest cannot authenticate a different scope.
    for lookup in [false, true] {
        let foreign_receipt = HarnessPrepareReceipt {
            request_id: "ho_foreign".into(),
            revision: HarnessRevisionRef::new("hrev_foreign").unwrap(),
            digest: definition.digest().unwrap(),
            scope_agent_ref: AgentRef::new(OTHER).unwrap(),
        };
        let (client, server) = duplex(4096);
        let peer = tokio::spawn(async move {
            let mut reader = handshake(server).await;
            let request = next_request(&mut reader).await;
            let result = if lookup {
                let Call::OperationsGet(parameters) = request.call else {
                    panic!("expected receipt lookup");
                };
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: parameters.operation_key,
                    operation: Some(OperationView::HarnessesPrepare(foreign_receipt)),
                })
            } else {
                assert!(matches!(request.call, Call::HarnessesPrepare(_)));
                ResultValue::HarnessesPrepare(foreign_receipt)
            };
            write_json(reader.get_mut(), &Response::success(request.id, result)).await;
            let mut remaining = Vec::new();
            reader.read_to_end(&mut remaining).await.unwrap();
            assert!(remaining.is_empty());
        });
        let (read, write) = split(client);
        let mut client = StdioClient::attach(read, write).await.unwrap();
        let key = OperationKey::new("foreign:receipt").unwrap();
        let error = if lookup {
            client.operation(&key).await.unwrap_err()
        } else {
            client
                .harnesses_prepare(
                    key,
                    PrepareHarnessRequest {
                        definition: definition.as_definition().clone(),
                    },
                )
                .await
                .unwrap_err()
        };
        assert!(matches!(error, Error::Protocol(_)));
        assert!(!client.is_connected());
        peer.await.unwrap();
    }
}
