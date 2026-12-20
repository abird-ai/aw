//! One explicitly released, value-typed Agent State binding per invocation.
use super::{callback::fault_frame, discovery, Error, ProcessInvocation, Result};
use aw_control::process_extension::{
    self as wire, Body, Fault, PortCall, Reply, StateAppendReply, StateGetReply, Token,
};
use aw_store::AgentExtensionState;
use serde::{de::DeserializeOwned, Serialize};
use std::{future::Future, pin::Pin, sync::Arc};

pub(super) struct StatePort<'a> {
    key: &'a str,
    allow_append: bool,
    state: &'a dyn State,
}

impl<'a> StatePort<'a> {
    pub(super) fn new<T: Serialize + DeserializeOwned + Send + Sync + 'static>(
        extension: &str,
        state: &'a Arc<AgentExtensionState<T>>,
        allow_append: bool,
    ) -> Result<Self> {
        let d = state.descriptor();
        if d.extension != extension {
            return Err(Error::Denied(
                "callback State belongs to a different extension",
            ));
        }
        Ok(Self {
            key: &d.id,
            allow_append,
            state,
        })
    }

    pub(super) async fn reply(
        &self,
        id: Token,
        call: PortCall,
        ctx: &ProcessInvocation<'_>,
    ) -> Result<Vec<u8>> {
        match &call {
            PortCall::StateGet { key, .. } if key.as_str() == self.key => {}
            PortCall::StateAppend { key, .. } if self.allow_append && key.as_str() == self.key => {}
            _ => return fault_frame(id, Fault::PermissionDenied),
        }
        self.state.reply(id, call, ctx).await
    }
}

type ReplyFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>>;
trait State: Send + Sync {
    fn reply<'a>(
        &'a self,
        id: Token,
        call: PortCall,
        ctx: &'a ProcessInvocation<'_>,
    ) -> ReplyFuture<'a>;
}

impl<T: Serialize + DeserializeOwned + Send + Sync + 'static> State
    for Arc<AgentExtensionState<T>>
{
    fn reply<'a>(
        &'a self,
        id: Token,
        call: PortCall,
        ctx: &'a ProcessInvocation<'_>,
    ) -> ReplyFuture<'a> {
        Box::pin(async move {
            match call {
                PortCall::StateGet { invocation, key } => {
                    let reply_id = id.clone();
                    match self
                        .project_snapshot_scoped(ctx.deadline, ctx.cancellation, move |snapshot| {
                            let (seq, value) = match snapshot {
                                Some(snapshot) => (
                                    snapshot.seq,
                                    serde_json::to_value(snapshot.value).map_err(|_| {
                                        Error::Protocol("State value cannot be projected")
                                    })?,
                                ),
                                None => (0, serde_json::Value::Null),
                            };
                            let value = Body::new(value).map_err(|_| {
                                Error::Limit("projected State exceeds reply bounds")
                            })?;
                            // Keep framing errors distinct from read and projection faults.
                            Ok(success(
                                reply_id,
                                StateGetReply {
                                    invocation,
                                    key,
                                    seq: seq.into(),
                                    value,
                                },
                            ))
                        })
                        .await
                    {
                        Ok(frame) => frame,
                        Err(error @ Error::Protocol(_)) => Err(error),
                        Err(error) => fault(id, error, false),
                    }
                }
                PortCall::StateAppend {
                    invocation,
                    key,
                    value,
                    expected_seq,
                } => {
                    let seq = match self
                        .append_from_scoped(
                            expected_seq.get(),
                            ctx.deadline,
                            ctx.cancellation,
                            move || T::deserialize(value.get()),
                        )
                        .await
                    {
                        Ok(Ok(seq)) => seq,
                        Ok(Err(_)) => return fault_frame(id, Fault::InvalidArgument),
                        Err(error) => return fault(id, error, true),
                    };
                    success(
                        id,
                        StateAppendReply {
                            invocation,
                            key,
                            seq: seq.into(),
                        },
                    )
                }
                _ => unreachable!("StatePort only admits State operations"),
            }
        })
    }
}

fn success(id: Token, result: impl Serialize) -> Result<Vec<u8>> {
    discovery::frame(&Reply {
        v: wire::ABI,
        id,
        ok: true,
        result: Some(result),
        error: None,
    })
}

fn fault(id: Token, error: Error, append: bool) -> Result<Vec<u8>> {
    let fault = match error {
        Error::Denied(_) => Fault::PermissionDenied,
        Error::Conflict(_) => Fault::Conflict,
        Error::Limit(_) => Fault::LimitExceeded,
        Error::Unavailable(_) => Fault::Unavailable,
        Error::Cancelled | Error::Timeout => return Err(error),
        _ if append => {
            return Err(Error::Transport(
                "State append outcome uncertain; inspect the original key",
            ))
        }
        _ => Fault::Unavailable,
    };
    fault_frame(id, fault)
}
