//! Scoped services of the original admission. Model custody, live approval
//! and journal transitions stay here whether the driver is local or remote.
use super::*;
use crate::resident::{Command, Step, UNEXPECTED};
use aw_agent_kernel::turn::Phase;
use std::collections::BTreeMap;

mod batch;
mod dispatch;
mod model;

pub(super) struct Proposed {
    reply: ModelReply,
    assistant: Message,
    invocation_context: InvocationContext,
    all_declared: bool,
    veto: Option<Error>,
    remaining: Option<u32>,
}

type Binding<'a> = (
    ToolCall,
    &'a Arc<dyn Tool>,
    &'a ToolSpec,
    tool::NativeDispatch<'a>,
);
pub(super) struct Admitted<'a> {
    invocation_context: InvocationContext,
    batch: Vec<Binding<'a>>,
    revisions: BTreeMap<String, (ToolCall, ToolSource, ToolEffect)>,
    fair_tool_output_bytes: usize,
    expected: usize,
}

pub(super) struct Services<'a, F> {
    pub(super) family: Option<specialist::Ledger>,
    pub(super) agent: &'a Agent,
    pub(super) id: u64,
    pub(super) prompt: String,
    pub(super) step_gate: Option<&'a dyn crate::control::AgentStepGate>,
    pub(super) options: &'a crate::TurnOptions,
    pub(super) exchange: Option<Box<exchange::Cursor<'a>>>,
    pub(super) prior: Option<&'a Turn>,
    pub(super) deadline: Instant,
    pub(super) emit_deltas: bool,
    pub(super) answer_limit: usize,
    pub(super) on_event: F,
    pub(super) sender: Option<broadcast::Sender<AgentEvent>>,
    pub(super) active_selection: ProviderSelection,
    pub(super) identity: InvocationIdentity,
    pub(super) selection_reader: SelectionReader,
    pub(super) sink_reader: SelectionReader,
    pub(super) journaled_authority_segment: Option<AuthoritySegment>,
    pub(super) tool_checks: accounts::TurnToolChecks,
    pub(super) tool_declarations: ToolDeclarationEvidence,
    pub(super) messages: Vec<Message>,
    pub(super) specs: Vec<ToolSpec>,
    pub(super) initial_context: Vec<ContextBlock>,
    pub(super) round_tools: Option<round::RoundTools>,
    pub(super) project_retry: bool,
    pub(super) project_tools: bool,
    pub(super) retry_grants: Option<Vec<tool::CapturedToolGrant>>,
    pub(super) turn: Turn,
    pub(super) final_content: generation::Content,
    pub(super) sources: Vec<crate::journal::InputUpdate>,
    pub(super) machine: TurnMachine,
    pub(super) portable_trace: Vec<PortableEvent>,
    pub(super) provider_attempt_ordinal: u32,
    pub(super) residence: Option<Box<resident::Residence>>,
    pub(super) proposal: Option<Proposed>,
    pub(super) admitted: Option<Admitted<'a>>,
}

impl<F: FnMut(&AgentEvent) -> Result<()> + Send> Services<'_, F> {
    pub(super) async fn serve<C: Future<Output = ()> + Send>(
        &mut self,
        mut cancel: Pin<&mut C>,
    ) -> Result<()> {
        if self.machine.rounds() == 0 {
            notify(
                &self.agent.events,
                &mut self.on_event,
                AgentEvent::Started {
                    turn_id: self.id,
                    profile: self.identity.account_id.clone(),
                    model: self.identity.model.clone(),
                },
            )?;
        }
        let mut local = self
            .residence
            .is_none()
            .then(|| Driver::ready(&self.machine));
        let mut reply = None;
        loop {
            let next = match (&mut self.residence, &mut local) {
                (Some(worker), None) => {
                    controlled(worker.command(reply.take()), cancel.as_mut(), self.deadline).await?
                }
                (None, Some(driver)) => driver.advance(self.agent, reply.take())?,
                _ => return Err(UNEXPECTED),
            };
            reply = Some(match next {
                None => return Ok(()),
                Some(Command::Model { id, round }) => {
                    self.model(id, round, cancel.as_mut()).await?
                }
                Some(Command::Admit { invalid }) => self.batch(&invalid, cancel.as_mut()).await?,
                Some(Command::Tool { cursor }) => self.dispatch(cursor, cancel.as_mut()).await?,
            });
        }
    }
}

fn record_input(
    sources: &mut Vec<crate::journal::InputUpdate>,
    id: u64,
    index: usize,
    gate: &dyn crate::control::AgentStepGate,
    segment: &AuthoritySegment,
) {
    let source = gate.input_source(id, segment).for_update(segment);
    let actor = segment.evidence.as_ref().map(|e| e.actor.clone());
    sources.push((index, source, actor));
}
