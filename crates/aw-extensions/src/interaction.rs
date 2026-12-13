//! One explicit Action interaction. The child can request, not choose, a surface.
use super::{callback::fault_frame, discovery, Error, Result};
use aw_agent_core::extension_registry::authoring::ui::{Interaction, RegistryError, SurfaceReply};
use aw_control::process_extension::{
    self as wire, Fault, PortCall, Reply, Token, UiConfirmReply, UiNotifyReply, UiSelectReply,
};

fn unknown() -> Error {
    Error::Transport("UI outcome uncertain; inspect the original surface before retry")
}

async fn present<T, R: serde::Serialize>(
    id: Token,
    reply: SurfaceReply<'_, T>,
    project: impl FnOnce(T) -> Result<R>,
) -> Result<Vec<u8>> {
    match reply.await {
        Ok(value) => discovery::frame(&Reply {
            v: wire::ABI,
            id,
            ok: true,
            result: Some(project(value)?),
            error: None,
        }),
        Err(RegistryError::HostRejected) => fault_frame(id, Fault::PermissionDenied),
        Err(_) => Err(unknown()),
    }
}

pub(super) async fn reply(
    release: Option<Interaction<'_>>,
    id: Token,
    call: PortCall,
) -> Result<Vec<u8>> {
    match (release, call) {
        (
            Some(Interaction::Notify { text, receipt }),
            PortCall::UiNotify {
                invocation,
                text: offered,
            },
        ) if text == offered => {
            present(id, receipt, |value| {
                Ok(UiNotifyReply {
                    invocation,
                    receipt: Token::new(value).map_err(|_| unknown())?,
                })
            })
            .await
        }
        (
            Some(Interaction::Confirm { prompt, answer }),
            PortCall::UiConfirm {
                invocation,
                prompt: offered,
            },
        ) if prompt == offered => {
            present(id, answer, |confirmed| {
                Ok(UiConfirmReply {
                    invocation,
                    confirmed,
                })
            })
            .await
        }
        (
            Some(Interaction::Select {
                prompt,
                choices,
                answer,
            }),
            PortCall::UiSelect {
                invocation,
                prompt: offered,
                choices: labels,
            },
        ) if prompt == offered && choices.iter().copied().eq(labels.iter().map(Token::as_str)) => {
            present(id, answer, |index| {
                let selected = index
                    .map(|i| labels.get(i).cloned().ok_or_else(unknown))
                    .transpose()?;
                Ok(UiSelectReply {
                    invocation,
                    selected,
                })
            })
            .await
        }
        _ => fault_frame(id, Fault::PermissionDenied),
    }
}
