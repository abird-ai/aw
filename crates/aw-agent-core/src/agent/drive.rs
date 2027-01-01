//! The generation cursor lives with the Agent and installed Tools. Its peer
//! serves one request at a time. A cursor is never permission to spend or act:
//! the owner's TurnMachine guards the original journal and all effect ports.
use super::*;
use crate::resident::{Command, Step};

/// Only one of a local Agent or its resident image owns this cursor.
/// Each step borrows its Agent; no callback, boxed Future or channel locally.
#[derive(Default)]
pub(crate) struct Driver {
    round: u32,
    cursor: usize,
    count: usize,
}

impl Driver {
    pub(super) fn ready(machine: &TurnMachine) -> Self {
        Self {
            round: machine.rounds(),
            ..Self::default()
        }
    }
    pub(crate) fn advance(&mut self, agent: &Agent, step: Option<Step>) -> Result<Option<Command>> {
        let command = match step {
            Some(Step::Terminal { .. }) => return Ok(None),
            Some(Step::Proposal { validate }) => {
                let mut invalid = Vec::new();
                for (index, call) in validate.iter().enumerate() {
                    // Withheld arguments were not validated here. They need
                    // an independently prepared component before admission.
                    let valid = match call {
                        Some(call) => agent.valid_call(call)?,
                        None => false,
                    };
                    if !valid {
                        invalid.push(index);
                    }
                }
                Command::Admit { invalid }
            }
            Some(Step::Granted { count }) => {
                if !(1..=tool::MAX_TOOL_CALLS_PER_ROUND).contains(&count) {
                    return Err(resident::UNEXPECTED);
                }
                self.cursor = 0;
                self.count = count;
                Command::Tool { cursor: 0 }
            }
            Some(Step::Receipted { width }) => {
                if !(1..=self.count - self.cursor).contains(&width) {
                    return Err(resident::UNEXPECTED);
                }
                self.cursor += width;
                if self.cursor == self.count {
                    self.model(agent)?
                } else {
                    Command::Tool {
                        cursor: self.cursor,
                    }
                }
            }
            None | Some(Step::Superseded | Step::Denied) => self.model(agent)?,
        };
        Ok(Some(command))
    }

    fn model(&mut self, agent: &Agent) -> Result<Command> {
        if self.round == agent.tool_policy.max_model_rounds {
            return Err(resident::EXHAUSTED);
        }
        self.round += 1;
        Ok(Command::Model {
            id: agent.next_turn_id(),
            round: self.round,
        })
    }
}

impl Agent {
    pub(crate) fn valid_call(&self, call: &ToolCall) -> Result<bool> {
        let registered = self.tools.get(&call.name).ok_or(resident::UNEXPECTED)?;
        Ok(registered.tool.is_available() && registered.tool.validate(&call.arguments).is_ok())
    }

    pub(crate) fn accept_worker_result(&mut self, turn: Turn) -> Result<()> {
        Arc::make_mut(&mut self.conversation).record(turn)?;
        Ok(())
    }

    pub(crate) async fn invoke_installed(
        &self,
        call: ToolCall,
        identity: InvocationIdentity,
        result_budget_bytes: usize,
    ) -> Result<ToolOutput> {
        let registered = self.tools.get(&call.name).ok_or(resident::UNEXPECTED)?;
        if !registered.tool.is_available() {
            return Err(Error::Denied("installed Tool no longer available"));
        }
        let guard = CancelOnDrop(CancellationToken::new());
        let ctx = ToolContext {
            actor: identity.actor.clone(),
            turn_id: self.next_turn_id(),
            call_id: call.id,
            source: registered.source.clone(),
            effect: registered.spec.effect.clone(),
            execution_site: self.tool_policy.execution_site.clone(),
            cancellation: guard.0.clone(),
            result_budget_bytes,
            identity,
            scope: None,
            execution_owner: None,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        registered.tool.execute(ctx, &call.arguments).await
    }
}
