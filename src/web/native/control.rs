//! Control-only JSONL after the local owner handshake. Each attachment remains pinned to its origin.
use super::*;
use crate::headless::{encode_control_response, reject_control, ControlFrame, Emitter};
use aw_control::{
    events::{EventReadResult, ReadAfter},
    AgentRef, Call, CancellableJobRef, DescribeRequest, ErrorCode, JobTarget, Method, Outcome,
    Request as ControlRequest, RequestId, Response as ControlResponse, ResultValue, SendJobRequest,
};
use std::collections::BTreeSet;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const METHODS: [Method; 10] = [
    Method::SystemDescribe,
    Method::JobsList,
    Method::JobsGet,
    Method::JobsRead,
    Method::JobsAck,
    Method::JobsCancel,
    Method::JobsSend,
    Method::OperationsGet,
    Method::EventsRead,
    Method::FsWatch,
];

pub(super) async fn binding(
    app: &AppState,
    expected: Option<&AgentRef>,
) -> ApiResult<(protocol::ControlAttachment, bool)> {
    let unavailable = || ApiError(StatusCode::CONFLICT, "local Control binding unavailable");
    let binding = app.0.local_control.clone().read_owned().await;
    let app = app.clone();
    let expected = expected.cloned();
    tokio::task::spawn_blocking(move || {
        let control = binding
            .as_ref()
            .filter(|control| {
                auth_alive(&app)
                    && expected
                        .as_ref()
                        .is_none_or(|id| id.as_str() == control.origin_agent_ref())
            })
            .ok_or_else(unavailable)?;
        let request = ControlRequest::new(
            RequestId::new("local-binding").expect("static ID"),
            Call::SystemDescribe(DescribeRequest {}),
            None,
        )
        .expect("valid discovery request");
        let Outcome::Result(ResultValue::SystemDescribe(description)) =
            control.dispatch(request).outcome
        else {
            return Err(unavailable());
        };
        let binary = description.capabilities.supports(Method::JobsRead)
            && control.supports_finite_binary_read();
        Ok((
            protocol::ControlAttachment {
                origin: description.origin_agent_ref,
            },
            binary,
        ))
    })
    .await
    .map_err(|_| unavailable())?
}

pub(super) async fn serve(
    app: &AppState,
    mut socket: UnixStream,
    origin: AgentRef,
    binary: bool,
    selection: LocalControlOptions,
) -> aw_client::Result<()> {
    let mut output = Vec::new();
    Emitter::new(&mut output)
        .emit(
            "hello",
            None,
            serde_json::json!({
                "protocol": "aw.rpc", "version": crate::headless::VERSION, "transport": "stdio",
                "capabilities": {"control_v2":true, "jobs_read_base64":binary}
            }),
        )
        .map_err(|_| aw_client::Error::Protocol("cannot encode Control greeting"))?;
    let (read, mut write) = socket.split();
    let mut read = BufReader::new(read);
    let mut line = Vec::new();
    let mut seen = BTreeSet::new();
    write_frame(&mut write, &output).await?;
    loop {
        line.clear();
        // Limit before reading through a newline; a partial/oversized command closes the connection.
        let mut bounded = (&mut read).take(aw_control::MAX_REQUEST_BYTES as u64);
        let size = tokio::select! {
            _ = app.0.shutdown.cancelled() => return Ok(()),
            size = tokio::time::timeout(IDLE_TIMEOUT, bounded.read_until(b'\n', &mut line)) =>
                size.map_err(|_| aw_client::Error::Timeout)??,
        };
        if size == 0 {
            return Ok(());
        }
        if line.last() != Some(&b'\n') {
            return Err(aw_client::Error::Protocol(
                "incomplete or oversized Control command",
            ));
        }
        let (response, stop) = match ControlFrame::decode(&line, &mut seen) {
            Some(ControlFrame::Request(request)) => {
                (dispatch(app, &origin, request, selection).await, false)
            }
            Some(ControlFrame::Rejected {
                response,
                exhausted,
            }) => (response, exhausted),
            None => return Err(aw_client::Error::Protocol("invalid Control command")),
        };
        encode_control_response(&response, &mut output)
            .map_err(|_| aw_client::Error::Protocol("cannot encode Control response"))?;
        write_frame(&mut write, &output).await?;
        if stop {
            return Ok(());
        }
    }
}

async fn write_frame(
    writer: &mut tokio::net::unix::WriteHalf<'_>,
    bytes: &[u8],
) -> aw_client::Result<()> {
    tokio::time::timeout(WRITE_TIMEOUT, writer.write_all(bytes))
        .await
        .map_err(|_| aw_client::Error::Timeout)??;
    Ok(())
}

async fn dispatch(
    app: &AppState,
    origin: &AgentRef,
    request: ControlRequest,
    selection: LocalControlOptions,
) -> ControlResponse {
    // View replacement takes the matching write lock. Pin the original binding for each
    // operation and release the lock before socket I/O.
    let binding = app.0.local_control.clone().read_owned().await;
    let Some(control) = binding
        .as_ref()
        .filter(|control| auth_alive(app) && origin.as_str() == control.origin_agent_ref())
    else {
        return reject_control(
            request.id,
            ErrorCode::Unavailable,
            "original local Control binding unavailable",
        );
    };
    if let Call::EventsRead(read) = &request.call {
        let Some(source) = read
            .file_change_source()
            .filter(|_| selection.methods.watch_events)
        else {
            return reject_control(
                request.id,
                ErrorCode::Unsupported,
                "exact local watch replay is required",
            );
        };
        let from_checkpoint = matches!(read.after, ReadAfter::Checkpoint(_));
        let unavailable = |id| {
            if from_checkpoint {
                ControlResponse::success(
                    id,
                    ResultValue::EventsRead(EventReadResult::AuthorizationUnavailable {}),
                )
            } else {
                reject_control(
                    id,
                    ErrorCode::NotFoundOrInaccessible,
                    "original watch stream unavailable",
                )
            }
        };
        let id = request.id.clone();
        let control = control.clone();
        let scope_failure = || match control.can_read_file_changes(Some(&source)) {
            Ok(true) => None,
            Ok(false) => Some(unavailable(id.clone())),
            Err(error) => Some(ControlResponse::error(id.clone(), error)),
        };
        if let Some(failure) = scope_failure() {
            return failure;
        }
        drop(binding);
        let response = tokio::select! {
            response = control.dispatch_async(request) => response,
            _ = app.0.local_control_retired.cancelled() => return unavailable(id),
            _ = app.0.shutdown.cancelled() => return reject_control(id, ErrorCode::Unavailable, "local owner stopped"),
        };
        // View replacement and grant revocation must be able to proceed during the wait.
        // Recheck both before disclosing even a baseline, cursor or empty page.
        let binding = app.0.local_control.read().await;
        if !auth_alive(app)
            || !binding
                .as_ref()
                .is_some_and(|bound| Arc::ptr_eq(bound, &control))
        {
            return unavailable(id);
        }
        return scope_failure().unwrap_or(response);
    }
    let allowed = match &request.call {
        Call::FsWatch(watch) => {
            selection.register_watch && watch.is_directory_registration_for(origin)
        }
        call if !selection.methods.writes.allows_call(call) => false,
        Call::JobsGet(get) => matches!(get.target, JobTarget::Finite(_)),
        Call::JobsCancel(cancel) => matches!(cancel.target, CancellableJobRef::Finite(_)),
        Call::JobsSend(send) => matches!(send, SendJobRequest::Process { .. }),
        _ => METHODS.contains(&request.method()),
    };
    if !allowed {
        return reject_control(
            request.id,
            ErrorCode::Unsupported,
            "operation outside selected local Control profile",
        );
    }
    let id = request.id.clone();
    if matches!(&request.call, Call::JobsGet(get) if get.wait_ms > 0) {
        // This observation is detachable; its wait never occupies a blocking worker.
        return tokio::select! {
            response = control.dispatch_async(request) => response,
            _ = app.0.shutdown.cancelled() => reject_control(id, ErrorCode::Unavailable, "local owner stopped"),
        };
    }
    let app = app.clone();
    let mutating = request.call.is_mutating();
    // The worker owns the binding through dispatch, even after a transport disconnect.
    let worker = if matches!(request.call, Call::JobsSend(_)) {
        tokio::spawn(async move {
            if !auth_alive(&app) {
                return reject_control(request.id, ErrorCode::Unavailable, "local owner stopped");
            }
            binding
                .as_ref()
                .expect("checked binding held")
                .dispatch_async(request)
                .await
        })
    } else {
        tokio::task::spawn_blocking(move || {
            if !auth_alive(&app) {
                return reject_control(request.id, ErrorCode::Unavailable, "local owner stopped");
            }
            let control = binding.as_ref().expect("checked binding held");
            let mut response = control.dispatch(request);
            if let Outcome::Result(ResultValue::SystemDescribe(description)) = &mut response.outcome
            {
                // Generic get/cancel may describe Turn or Source support without a finite owner.
                let finite_get = description.capabilities.supports(Method::JobsList);
                let finite_cancel = selection.methods.writes.allows(Method::JobsCancel)
                    && control.supports_finite_cancel();
                let watch_events = selection.methods.watch_events
                    && control.can_read_file_changes(None).unwrap_or(false);
                description.capabilities.methods.retain(|name| {
                    METHODS.iter().any(|method| {
                        name == method.as_str()
                            && match method {
                                Method::JobsGet => finite_get,
                                Method::JobsCancel => finite_cancel,
                                Method::EventsRead => watch_events,
                                Method::FsWatch => selection.register_watch,
                                _ => selection.methods.writes.allows(*method),
                            }
                    })
                });
            }
            response
        })
    };
    worker.await.unwrap_or_else(|_| {
        if mutating {
            ControlResponse::error(
                id,
                aw_control::ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "local Control worker stopped; inspect original custody",
                    aw_control::EffectState::Unknown,
                )
                .expect("bounded static error"),
            )
        } else {
            reject_control(
                id,
                ErrorCode::Unavailable,
                "local Control worker unavailable",
            )
        }
    })
}
