//! Explicit, memory-only stateless Responses chaining. One live registration,
//! one journal scope. No opaque item is a Message, ToolCall or grant.
mod capture;
mod standalone;
pub(super) use capture::Capture;
pub use standalone::{CompactIntent, CompactJournal, CompactReceipt};

use super::{HttpProvider, LazyHttpProvider, ModelReply};
use crate::{
    config::{Dialect, Protocol},
    Error, Message, Result,
};
use aw_agent_core::compaction::live::{
    CommittedTurn, Method, Window as PrivateWindow, WindowSource,
};
use aw_agent_core::{
    Agent, InvocationContext, InvocationPurpose, InvocationScope, Outcome, ProviderSelection, Role,
    ToolSpec, TurnOptions,
};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::{Mutex, MutexGuard};

#[derive(Clone)]
pub enum Mode {
    /// One normal paid Responses invocation; never calls /compact.
    InBand { compact_threshold: u32 },
    /// Only an explicit compact() may issue an additional paid request.
    Standalone { journal: Arc<dyn CompactJournal> },
}

/// A fresh executor-local window for one active Session method.
pub struct ResponsesSession {
    http: Transport,
    selection: ProviderSelection,
    scope: InvocationScope,
    binding: aw_agent_core::provider::JournalBinding,
    owner: Option<String>,
    mode: Mode,
    state: Mutex<State>,
}

struct State {
    phase: Phase,
    cut: [u8; 32],
    next_turn: u64,
    window: Option<Window>,
}

enum Phase {
    Ready,
    Tools,
    AwaitingTurn,
    Unconfirmed,
    Paid(Box<standalone::Paid>),
}

struct Window {
    through: usize,
    context: InvocationContext,
    instructions: Option<String>,
    items: Vec<Value>,
    compacted: bool,
}

pub(super) enum Transport {
    Direct(Arc<HttpProvider>),
    Lazy(Arc<LazyHttpProvider>),
}

impl Mode {
    pub fn method(self) -> Method {
        Method::Provider(Box::new(self))
    }
}

impl Transport {
    pub(super) fn open(
        self,
        config: &(dyn std::any::Any + Send + Sync),
        source: WindowSource,
    ) -> Result<Box<dyn PrivateWindow>> {
        let profile = match &self {
            Self::Direct(http) => &http.profile,
            Self::Lazy(lazy) => &lazy.profile,
        };
        let mode = config
            .downcast_ref::<Mode>()
            .ok_or(Error::Unavailable("unknown HTTP compaction method"))?;
        let adapter = profile.adapter();
        if adapter.protocol != Protocol::Responses
            || adapter.dialect != Dialect::EncryptedResponses
            || profile.oauth_connector.is_some()
        {
            return Err(Error::Unavailable(
                "compaction requires stateless encrypted Responses",
            ));
        }
        if matches!(
            mode,
            Mode::InBand {
                compact_threshold: 0
            }
        ) {
            return Err(Error::Config("compact_threshold must be positive".into()));
        }
        if source.scope.session_id.is_empty() || source.scope.branch_id.is_empty() {
            return Err(Error::Denied("missing compaction scope"));
        }
        Ok(Box::new(ResponsesSession {
            http: self,
            selection: source.selection,
            scope: source.scope,
            binding: source.binding,
            owner: source.owner,
            mode: mode.clone(),
            state: Mutex::new(State {
                phase: Phase::Ready,
                cut: source.digest,
                next_turn: source.next_turn,
                window: None,
            }),
        }))
    }

    fn client(&self) -> Result<&HttpProvider> {
        match self {
            Self::Direct(http) => Ok(http),
            Self::Lazy(lazy) => lazy
                .client
                .get()
                .ok_or(Error::Unavailable("no live HTTP executor")),
        }
    }
}

impl PrivateWindow for ResponsesSession {
    fn can_release(&self) -> Result<()> {
        match self.state()?.phase {
            Phase::Ready => Ok(()),
            _ => Err(Error::Conflict(
                "unsettled Responses work; inspect before switching methods",
            )),
        }
    }

    fn committed(&self, turn: CommittedTurn) {
        if let Ok(mut state) = self.state() {
            if matches!(state.phase, Phase::AwaitingTurn)
                && state.cut == turn.digest
                && state.window.as_ref().is_some_and(|w| {
                    w.context.turn_id == turn.turn_id && w.context.ordinal == turn.ordinal
                })
                && self.selection.revalidate().is_ok()
            {
                state.phase = Phase::Ready;
            }
        }
    }
}

impl ResponsesSession {
    fn state(&self) -> Result<MutexGuard<'_, State>> {
        self.state
            .try_lock()
            .map_err(|_| Error::Conflict("Responses Session is busy"))
    }

    fn check_journal(&self, agent: &Agent) -> Result<()> {
        if !agent
            .journal_binding()
            .is_some_and(|b| self.binding.same_journal(&b))
            || agent.journal_scope()?.as_ref() != Some(&self.scope)
            || agent.journal_owner_incarnation() != self.owner.as_deref()
        {
            return Err(Error::Conflict("Responses journal binding changed"));
        }
        Ok(())
    }

    fn check_agent(&self, agent: &Agent, state: &State) -> Result<()> {
        let window = state
            .window
            .as_ref()
            .ok_or(Error::Unavailable("no Responses window"))?;
        let ctx = &window.context;
        if !std::ptr::eq(self, Self::for_selection(agent, &self.selection)?)
            || !agent.turns().last().is_some_and(|turn| {
                turn.outcome == Outcome::Completed
                    && turn.id == ctx.turn_id
                    && turn.invocations.last().is_some_and(|record| {
                        record.identity == ctx.identity
                            && record.ordinal == ctx.ordinal
                            && record.outcome == "response_received"
                    })
            })
            || agent.next_turn_id() != state.next_turn
            || agent.accepted_context_digest()? != state.cut
        {
            return Err(Error::Conflict(
                "Responses source no longer matches accepted history",
            ));
        }
        self.check_journal(agent)
    }

    /// Borrow only the currently selected window. An idle switch needs
    /// exclusive Agent access, so no old handle survives the change.
    pub fn current(agent: &Agent) -> Result<&Self> {
        Self::for_selection(agent, &agent.default_selection()?)
    }

    /// Also supports hosts that select an account explicitly for each Turn.
    pub fn for_selection<'a>(agent: &'a Agent, selection: &ProviderSelection) -> Result<&'a Self> {
        let active = agent
            .compaction_window(selection)?
            .ok_or(Error::Unavailable("no active Responses window"))?;
        Self::from_window(active)
    }
    pub(super) fn from_window(window: &dyn PrivateWindow) -> Result<&Self> {
        (window as &dyn std::any::Any)
            .downcast_ref::<Self>()
            .ok_or(Error::Denied("incompatible private window"))
    }

    pub(super) fn prepare<'a>(
        &'a self,
        admitted: Option<&aw_agent_core::provider::AdmittedInvocation<'_>>,
        turn: Option<(&InvocationContext, &TurnOptions)>,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Result<(Box<Round<'a>>, Value)> {
        let (Some(admitted), Some((ctx, options))) = (admitted, turn) else {
            return Err(Error::Denied("unscoped Responses request"));
        };
        if !admitted.matches(&self.selection, &self.binding, self.owner.as_deref())
            || !matches!(ctx.purpose, InvocationPurpose::Chat)
            || ctx.scope.as_ref() != Some(&self.scope)
            || &ctx.identity != self.selection.identity()
            || model != ctx.identity.model
        {
            return Err(Error::Denied(
                "Responses invocation does not match its binding",
            ));
        }
        if !options.is_empty()
            || messages.iter().any(|m| m.provider_context.is_some())
            || messages.iter().skip(1).any(|m| m.role == Role::System)
        {
            return Err(Error::Unavailable(
                "compaction requires plain text and native function history",
            ));
        }
        admitted.revalidate()?;
        let state = self.state()?;
        let window = state.window.as_ref();
        let through = window.map_or(0, |w| w.through);
        let prefix = match state.phase {
            Phase::Ready
                if ctx.ordinal == 1
                    && ctx.turn_id == state.next_turn
                    && messages.last().is_some_and(|m| {
                        m.role == Role::User && Some(m.id) == ctx.turn_id.checked_mul(1024)
                    }) =>
            {
                messages.len() - 1
            }
            Phase::Tools
                if window.is_some_and(|w| {
                    w.context.turn_id == ctx.turn_id
                        && w.context.ordinal.checked_add(1) == Some(ctx.ordinal)
                }) && messages.get(through).is_some_and(|m| m.role == Role::Tool) =>
            {
                through
            }
            _ => {
                return Err(Error::Conflict(
                    "Responses window needs acceptance or inspection",
                ))
            }
        };
        if (window.is_some() && through != prefix)
            || Message::public_digest(&messages[..prefix])? != state.cut
        {
            return Err(Error::Conflict(
                "Responses context changed since the original cut",
            ));
        }
        let http = self.http.client()?;
        http.profile.validate_generation(model, messages, tools)?;
        let mut body = http.request_body(&messages[through..], model, tools, None, None)?;
        if let Some(w) = window {
            let mut items = w.items.clone();
            items.append(body["input"].as_array_mut().expect("Responses array"));
            body["input"] = Value::Array(items);
            if let Some(text) = &w.instructions {
                body["instructions"] = json!(text);
            }
        }
        body["include"] = json!(["reasoning.encrypted_content"]);
        if let Mode::InBand { compact_threshold } = self.mode {
            body["context_management"] =
                json!([{"type":"compaction","compact_threshold":compact_threshold}]);
        }
        capture::bound(&body["input"])?;
        Ok((
            Box::new(Round {
                session: self,
                state,
                context: ctx.clone(),
                capture: Capture::default(),
                instructions: body["instructions"].as_str().map(str::to_owned),
                input: Vec::new(),
            }),
            body,
        ))
    }
}

pub(super) struct Round<'a> {
    session: &'a ResponsesSession,
    state: MutexGuard<'a, State>,
    context: InvocationContext,
    pub(super) capture: Capture,
    instructions: Option<String>,
    input: Vec<Value>,
}

impl Round<'_> {
    pub(super) fn retain_input(&mut self, body: &mut Value) {
        self.input = std::mem::take(body["input"].as_array_mut().expect("Responses input"));
    }

    pub(super) fn dispatch(&mut self) -> Result<()> {
        self.session.selection.revalidate()?;
        self.state.phase = Phase::Unconfirmed;
        Ok(())
    }

    pub(super) fn finish(mut self, messages: &[Message], reply: &mut ModelReply) -> Result<()> {
        let id = messages
            .last()
            .and_then(|m| m.id.checked_add(1))
            .ok_or(Error::Limit("Responses message ID overflow"))?;
        let mut assistant = Message::text(id, Role::Assistant, self.capture.text);
        assistant.tool_calls.extend_from_slice(reply.tool_calls());
        let mut public = messages.to_vec();
        public.push(assistant);
        let cut = Message::public_digest(&public)?;
        // This provider owns the full ordered output, not the legacy
        // reasoning-only tool envelope. Never forward both.
        reply.provider_context = None;
        let mut output = self.capture.output;
        if let Some(index) = output.iter().rposition(|v| v["type"] == "compaction") {
            if !matches!(self.session.mode, Mode::InBand { .. }) {
                return Err(Error::Protocol("unsolicited in-band compaction"));
            }
            if output[..index].iter().any(|v| v["type"] == "function_call") {
                return Err(Error::Protocol(
                    "compaction crossed an outstanding function call",
                ));
            }
            self.input = output.split_off(index);
        } else {
            self.input.append(&mut output);
        }
        capture::bound(&self.input)?;
        let phase = if reply.tool_calls().is_empty() {
            self.state.next_turn = self
                .context
                .turn_id
                .checked_add(1)
                .ok_or(Error::Limit("Turn ID exhausted"))?;
            Phase::AwaitingTurn
        } else {
            Phase::Tools
        };
        self.state.window = Some(Window {
            through: public.len(),
            context: self.context,
            instructions: self.instructions,
            items: self.input,
            compacted: false,
        });
        self.state.cut = cut;
        self.state.phase = phase;
        Ok(())
    }
}
