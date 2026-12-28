//! Opt-in observations of a foreground Tool’s actual wait, never its arguments.
use aw_agent_core::{
    AgentExecutionBinding, PrincipalId, ToolContext, ToolRecord, ToolSource, ToolStatus,
};
use aw_tools::OperationId;
use std::{
    cell::Cell,
    future::{poll_fn, Future},
    pin::pin,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Settlement,
    Revision,
    Snapshot,
    Output,
    GraphResult,
    ChildTurn,
}

struct Call {
    actor: PrincipalId,
    owner: AgentExecutionBinding,
    turn: u64,
    id: String,
    op: OperationId,
    publish: Box<dyn Fn(Option<Wait>) + Send + Sync>,
    shown: bool,
}

impl Drop for Call {
    fn drop(&mut self) {
        if self.shown {
            (self.publish)(None);
        }
    }
}

tokio::task_local! { static NEXT: Cell<Option<Call>>; }

/// Scope observations to this drive. Spawned Jobs do not inherit them.
pub async fn observe<F: Future>(drive: F) -> F::Output {
    NEXT.scope(Cell::new(None), drive).await
}

/// Arm from a disclosed ToolStarted event. These operations are barriers,
/// so the next event supersedes any unused selection. The callback must be
/// brief and synchronous; None clears a previous observation.
pub fn follow(
    actor: &PrincipalId,
    owner: &AgentExecutionBinding,
    turn: u64,
    record: &ToolRecord,
    publish: impl Fn(Option<Wait>) + Send + Sync + 'static,
) {
    let _ = NEXT.try_with(|next| {
        next.set(None);
        let Some(op @ (OperationId::JobsGet | OperationId::JobsRead | OperationId::Agent)) =
            OperationId::from_model_name(&record.call.name)
        else {
            return;
        };
        if record.status == ToolStatus::Running
            && record.output.is_none()
            && record.execution_site == "local"
            && record.authored.is_none()
            && record.effect == crate::agent_effect(op.effect())
        {
            next.set(Some(Call {
                actor: actor.clone(),
                owner: owner.clone(),
                turn,
                id: record.call.id.clone(),
                op,
                publish: Box::new(publish),
                shown: false,
            }));
        }
    });
}

impl Wait {
    /// Wrap only the owner's actual wait, after admission. Publish once on
    /// Pending and clear on completion or drop, without an extra poll.
    pub async fn during<F: Future>(self, ctx: &ToolContext, future: F) -> F::Output {
        let Some(mut call) = NEXT.try_with(Cell::take).ok().flatten() else {
            return future.await;
        };
        let op = match self {
            Self::ChildTurn => OperationId::Agent,
            Self::Output | Self::GraphResult => OperationId::JobsRead,
            _ => OperationId::JobsGet,
        };
        if call.op != op
            || call.turn != ctx.turn_id
            || call.id != ctx.call_id
            || call.actor != ctx.actor
            || ctx.actor != ctx.identity.actor
            || ctx.execution_owner.as_ref() != Some(&call.owner)
            || ctx.execution_site != "local"
            || ctx.source != ToolSource::trusted_host()
            || ctx.effect != crate::agent_effect(op.effect())
            || ctx.scope.as_ref().is_some_and(|s| {
                call.owner.session_id() != s.session_id || call.owner.branch_id() != s.branch_id
            })
        {
            return future.await;
        }
        let mut future = pin!(future);
        poll_fn(|cx| {
            let poll = future.as_mut().poll(cx);
            if poll.is_pending() && !call.shown {
                call.shown = true;
                (call.publish)(Some(self));
            }
            poll
        })
        .await
    }
}
