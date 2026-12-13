//! One opaque Process alias. The host's Job owner holds the target and the operation.
use super::{callback::fault_frame, discovery, Error, Result};
use aw_control::{
    process_extension::{
        self as wire, Body, Fault, ProcessAction, ProcessControlReply, Reply, Token,
    },
    CancelReceipt, ControlState, FiniteRef,
};
use std::{future::Future, pin::Pin};

pub(super) struct Stop<'a> {
    alias: Token,
    target: &'a FiniteRef,
    request: Pin<Box<dyn Future<Output = Result<CancelReceipt>> + Send + 'a>>,
}

impl<'a> Stop<'a> {
    pub(super) fn new(
        target: &'a FiniteRef,
        request: impl Future<Output = Result<CancelReceipt>> + Send + 'a,
    ) -> Result<(Self, Body)> {
        if target.is_node() {
            return Err(Error::Denied("stop requires a Process root"));
        }
        let alias = super::callback::nonce("p")?;
        let input = Body::new(serde_json::Value::String(alias.as_str().to_owned()))
            .map_err(|_| Error::Protocol("invalid Process alias"))?;
        Ok((
            Self {
                alias,
                target,
                request: Box::pin(request),
            },
            input,
        ))
    }

    pub(super) async fn reply(
        self,
        id: Token,
        invocation: &Token,
        process: &Token,
    ) -> Result<Vec<u8>> {
        if process != &self.alias {
            return fault_frame(id, Fault::PermissionDenied);
        }
        let unknown = || Error::Transport("Process stop uncertain; inspect the host operation");
        let receipt = match self.request.await {
            Ok(receipt)
                if receipt.target.as_str() == self.target.as_str()
                    && receipt.validate().is_ok() =>
            {
                receipt
            }
            Err(Error::Denied(_)) => return fault_frame(id, Fault::PermissionDenied),
            Err(Error::Conflict(_) | Error::Unavailable(_)) => {
                return fault_frame(id, Fault::Unavailable)
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(Error::Timeout) => return Err(Error::Timeout),
            _ => return Err(unknown()),
        };
        match receipt.state {
            ControlState::Applied => (),
            ControlState::Rejected => return fault_frame(id, Fault::Unavailable),
            _ => return Err(unknown()),
        }
        discovery::frame(&Reply {
            v: wire::ABI,
            id,
            ok: true,
            result: Some(ProcessControlReply {
                invocation: invocation.clone(),
                process: self.alias,
                action: ProcessAction::Stop,
                receipt: Token::new(receipt.request_id).map_err(|_| unknown())?,
            }),
            error: None,
        })
    }
}
