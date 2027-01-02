//! Typed native adapters. Each gate is one entry in the existing Hook
//! chain, so current authority, deadlines and one-shot deferral still apply.
//! Observers see released facts, never candidate bytes or private context.
use super::*;
use crate::{
    AgentEvent, HookFuture, InvocationRecord, Message, Outcome, Role, ToolCall, ToolEffect,
    ToolOutput, ToolRecord, ToolSpec, ToolStatus, TurnRecord,
};
use std::marker::PhantomData;

#[derive(Clone, Copy)]
enum Candidate<'a> {
    Event(&'a HookEvent),
    Prepare(&'a crate::InvocationContext),
    Finish(&'a str),
    Switch(&'a crate::InvocationIdentity),
    Media(&'a [crate::InputDescriptor]),
    Compact(&'a Compaction),
    Action(&'a ToolCall, &'a ToolSpec),
    Accept(&'a str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundary {
    Native(Stage),
    Prepare,
    Switch,
    Media,
    Compact,
    Approval,
    Child,
    Accept,
    Finish,
}

/// Public metadata of one complete proposal, not a scheduling wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchFinished {
    pub turn_id: u64,
    pub round: u32,
    pub calls: usize,
}

/// Live history projection only, not a summary commit or a provider window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compaction {
    pub turn_id: u64,
    pub omitted_turns: usize,
    pub outline: bool,
}

/// Native review port entry, not a human vote or dispatch permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    pub turn_id: u64,
    pub invocation: u32,
    pub call_index: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum Fact<'a> {
    Event(&'a AgentEvent),
    Admitted(&'a crate::InvocationContext),
    Switched(&'a crate::InvocationIdentity),
    Batch(&'a BatchFinished),
    Requested(&'a Review),
    Resolved(&'a Review, bool),
    Compacted(&'a Compaction),
    CompactionFailed(&'a Compaction),
    Child(&'a crate::Delegation),
    Prepared(&'a u64),
}

#[derive(Default)]
struct Filter {
    name: Option<String>,
    effect: Option<ToolEffect>,
    scope: Option<crate::ToolSelection>,
    invalid: bool,
}
impl Filter {
    fn matches(&self, spec: &ToolSpec) -> bool {
        self.name.as_ref().is_none_or(|n| n == &spec.name)
            && self.effect.as_ref().is_none_or(|e| e == &spec.effect)
            && self.scope.as_ref().is_none_or(|s| s.contains(&spec.name))
    }
    fn validate(&self) -> Result<()> {
        if self.invalid
            || self.name.as_deref().is_some_and(|name| {
                (aw_agent_kernel::turn::ProposedCall {
                    id: "selector",
                    name,
                })
                .validate()
                .is_err()
                    || self.scope.as_ref().is_some_and(|s| !s.contains(name))
            })
            || self.scope.as_ref().is_some_and(|s| s.names().len() == 0)
        {
            return Err(Error::Config("invalid Tool hook selector".into()));
        }
        Ok(())
    }
}

/// Construct with the selector functions below. A selector cannot mint an
/// additional disclosure scope or manufacture a different lifecycle event.
pub struct Before<T: ?Sized> {
    stage: Boundary,
    select: for<'a> fn(Candidate<'a>) -> Option<&'a T>,
    filter: Filter,
}
fn before<T: ?Sized>(
    stage: Boundary,
    select: for<'a> fn(Candidate<'a>) -> Option<&'a T>,
) -> Before<T> {
    Before {
        stage,
        select,
        filter: Filter::default(),
    }
}
impl Before<ToolCall> {
    pub fn writes(self) -> Self {
        self.effect(ToolEffect::Write)
    }
    pub fn effect(mut self, effect: ToolEffect) -> Self {
        self.filter.invalid |= self.filter.effect.replace(effect).is_some();
        self
    }
    /// Exact original Tool registrations on this Agent; no new Tool grant.
    pub fn selected(mut self, scope: crate::ToolSelection) -> Self {
        self.filter.invalid |= self.stage != Boundary::Native(Stage::Tool)
            || self.filter.scope.replace(scope).is_some();
        self
    }
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.filter.invalid |= self.filter.name.replace(name.into()).is_some();
        self
    }
}
pub struct On<T> {
    select: for<'a> fn(Fact<'a>) -> Option<&'a T>,
    filter: fn(&T) -> bool,
}
fn on<T>(select: for<'a> fn(Fact<'a>) -> Option<&'a T>) -> On<T> {
    On {
        select,
        filter: |_| true,
    }
}
impl On<ToolRecord> {
    pub fn failed(mut self) -> Self {
        self.filter = |t| t.status != ToolStatus::Succeeded;
        self
    }
}
impl On<TurnRecord> {
    pub fn failed(mut self) -> Self {
        self.filter = |t| t.outcome == Outcome::Failed;
        self
    }
}

pub mod turn {
    use super::*;
    pub fn start() -> Before<()> {
        before(Boundary::Native(Stage::Turn), |event| {
            matches!(event, Candidate::Event(HookEvent::Turn)).then_some(&())
        })
    }
    /// Whole-answer text review, not a Stop or cleanup callback.
    pub fn finish() -> Before<str> {
        before(Boundary::Finish, |event| match event {
            Candidate::Finish(text) => Some(text),
            _ => None,
        })
    }
    pub fn started() -> On<u64> {
        on(|event| match event {
            Fact::Event(AgentEvent::Started { turn_id, .. }) => Some(turn_id),
            _ => None,
        })
    }
    /// Projection/admission rejection. Never expose the diagnostic body.
    pub fn rejected() -> On<()> {
        on(|event| matches!(event, Fact::Event(AgentEvent::Rejected { .. })).then_some(&()))
    }
    pub fn interrupted() -> On<TurnRecord> {
        let mut point = finished();
        point.filter = |turn| turn.outcome == Outcome::Cancelled;
        point
    }
    pub fn finished() -> On<TurnRecord> {
        on(|event| match event {
            Fact::Event(AgentEvent::Finished { turn }) => Some(turn),
            _ => None,
        })
    }
}
pub mod input {
    use super::*;
    pub fn admit() -> Before<str> {
        before(Boundary::Native(Stage::Input), |event| match event {
            Candidate::Event(HookEvent::Input { input }) => Some(input),
            _ => None,
        })
    }
}
pub mod context {
    use super::*;
    /// A live Recent or Project cut, before passing history to a compactor.
    pub fn compact() -> Before<Compaction> {
        before(Boundary::Compact, |event| match event {
            Candidate::Compact(cut) => Some(cut),
            _ => None,
        })
    }
    pub fn compacted() -> On<Compaction> {
        on(|event| match event {
            Fact::Compacted(cut) => Some(cut),
            _ => None,
        })
    }
    pub fn compaction_failed() -> On<Compaction> {
        on(|event| match event {
            Fact::CompactionFailed(cut) => Some(cut),
            _ => None,
        })
    }
    pub fn prepared() -> On<u64> {
        on(|event| match event {
            Fact::Prepared(id) => Some(id),
            _ => None,
        })
    }
    pub fn prepare() -> Before<[Message]> {
        before(Boundary::Native(Stage::Context), |event| match event {
            Candidate::Event(HookEvent::Prompt { messages, .. }) => Some(messages),
            _ => None,
        })
    }
}
pub mod tool {
    use super::*;
    pub fn call() -> Before<ToolCall> {
        before(Boundary::Native(Stage::Tool), |event| match event {
            Candidate::Event(HookEvent::ToolCall { call, .. }) => Some(call),
            _ => None,
        })
    }
    pub fn result() -> Before<ToolOutput> {
        before(Boundary::Native(Stage::Tool), |event| match event {
            Candidate::Event(HookEvent::ToolResult { visible, .. }) => Some(visible),
            _ => None,
        })
    }
    pub fn batch_finished() -> On<BatchFinished> {
        on(|event| match event {
            Fact::Batch(batch) => Some(batch),
            _ => None,
        })
    }
    pub fn started() -> On<ToolRecord> {
        on(|event| match event {
            Fact::Event(AgentEvent::ToolStarted { record, .. }) => Some(record),
            _ => None,
        })
    }
    pub fn finished() -> On<ToolRecord> {
        on(|event| match event {
            Fact::Event(AgentEvent::ToolFinished { record, .. }) => Some(record),
            _ => None,
        })
    }
}
pub mod step {
    use super::*;
    /// The complete candidate, before the auxiliary owner accepts it.
    pub fn review() -> Before<crate::DecisionKind> {
        before(Boundary::Native(Stage::Step), |event| match event {
            Candidate::Event(HookEvent::Step {
                kind,
                phase: crate::DecisionPhase::After,
                ..
            }) => Some(kind),
            _ => None,
        })
    }
    pub fn decide() -> Before<crate::DecisionKind> {
        before(Boundary::Native(Stage::Step), |event| match event {
            Candidate::Event(HookEvent::Step {
                kind,
                phase: crate::DecisionPhase::Before,
                ..
            }) => Some(kind),
            _ => None,
        })
    }
}
pub mod model {
    use super::*;
    /// One candidate for Agent invocation admission, including a proven
    /// non-dispatch retry. Not a physical send or a view of the request body.
    pub fn prepare() -> Before<crate::InvocationContext> {
        before(Boundary::Prepare, |event| match event {
            Candidate::Prepare(cx) => Some(cx),
            _ => None,
        })
    }
    /// A verified same-Turn authority segment changing provider selection.
    pub fn switch() -> Before<crate::InvocationIdentity> {
        before(Boundary::Switch, |event| match event {
            Candidate::Switch(id) => Some(id),
            _ => None,
        })
    }
    pub fn switched() -> On<crate::InvocationIdentity> {
        on(|event| match event {
            Fact::Switched(id) => Some(id),
            _ => None,
        })
    }
    /// The Agent accepted the invocation. This does not prove a physical send.
    pub fn admitted() -> On<crate::InvocationContext> {
        on(|event| match event {
            Fact::Admitted(attempt) => Some(attempt),
            _ => None,
        })
    }
    pub fn finished() -> On<InvocationRecord> {
        on(|event| match event {
            Fact::Event(AgentEvent::InvocationFinished { record, .. }) => Some(record),
            _ => None,
        })
    }
}

pub mod media {
    use super::*;
    /// Discrete prompt media only. Before disclosure to a request journal or
    /// Provider, once per proposed invocation. Not capture or live transport.
    pub fn transmit() -> Before<[crate::InputDescriptor]> {
        before(Boundary::Media, |event| match event {
            Candidate::Media(parts) => Some(parts),
            _ => None,
        })
    }
}
fn action(stage: Boundary) -> Before<ToolCall> {
    before(stage, |event| match event {
        Candidate::Action(call, _) => Some(call),
        _ => None,
    })
}
pub mod approval {
    use super::*;
    /// Effective call after receipt preflight. Only Next unchanged or veto.
    pub fn request() -> Before<ToolCall> {
        action(Boundary::Approval)
    }
    pub fn requested() -> On<Review> {
        on(|event| match event {
            Fact::Requested(review) => Some(review),
            _ => None,
        })
    }
    /// The original approval port returned success (not proof of dispatch).
    pub fn approved() -> On<Review> {
        on(|event| match event {
            Fact::Resolved(review, true) => Some(review),
            _ => None,
        })
    }
    /// An error, not necessarily a human denial. Loss is not a response.
    pub fn failed() -> On<Review> {
        on(|event| match event {
            Fact::Resolved(review, false) => Some(review),
            _ => None,
        })
    }
}
pub mod child {
    use super::*;
    /// Parent's effective specialist proposal, not a child's inner Tool calls.
    pub fn start() -> Before<ToolCall> {
        action(Boundary::Child)
    }
    /// Parent disclosure after the original specialist Tool receipt.
    pub fn accept() -> Before<str> {
        before(Boundary::Accept, |event| match event {
            Candidate::Accept(text) => Some(text),
            _ => None,
        })
    }
    /// At root settlement, only actual child outcomes, never queued sends.
    pub fn finished() -> On<crate::Delegation> {
        on(|event| match event {
            Fact::Child(child) => Some(child),
            _ => None,
        })
    }
}

/// No free-standing Allow or capability-grant operation.
pub struct Gate<'a, T: ?Sized> {
    context: HookContext<'a>,
    spec: Option<&'a ToolSpec>,
    marker: PhantomData<fn(&T)>,
}
impl<T: ?Sized> Gate<'_, T> {
    pub fn turn_id(&self) -> u64 {
        self.context.turn_id
    }
    pub fn identity(&self) -> &crate::InvocationIdentity {
        self.context.identity
    }
    pub fn next(self) -> HookFlow<Change> {
        HookFlow::Next(Some(Change(Update::Keep)))
    }
    pub fn deny(self) -> HookFlow<Change> {
        HookFlow::Next(None)
    }
    pub fn defer(
        self,
        register: impl FnOnce(Continuation) -> Result<()>,
    ) -> Result<HookFlow<Change>> {
        let token = self
            .context
            .continuation
            .ok_or(Error::Unavailable("no managed continuation"))?;
        register(token)?;
        Ok(HookFlow::Defer(token))
    }
}
impl Gate<'_, ToolCall> {
    pub fn declaration(&self) -> &ToolSpec {
        self.spec.expect("Tool proposal")
    }
    /// Only a proposal. The existing revision policy must authorize and
    /// journal the effective call before dispatch.
    pub fn revise(self, arguments: serde_json::Value) -> HookFlow<Change> {
        HookFlow::Next(Some(Change(Update::Arguments(arguments))))
    }
}
impl Gate<'_, [Message]> {
    pub fn prepend_system(self, text: impl Into<String>) -> HookFlow<Change> {
        HookFlow::Next(Some(Change(Update::Prefix(text.into()))))
    }
}
impl Gate<'_, ToolOutput> {
    /// Only the model projection, never the terminal receipt.
    pub fn project(self, text: impl Into<String>) -> HookFlow<Change> {
        HookFlow::Next(Some(Change(Update::Visible(text.into()))))
    }
}

pub struct Change(Update);
enum Update {
    Keep,
    Prefix(String),
    Arguments(serde_json::Value),
    Visible(String),
}
type Decide =
    dyn for<'a> Fn(HookContext<'a>, Candidate<'a>) -> Result<HookFlow<Change>> + Send + Sync;
type Observe = dyn Fn(Fact<'_>) + Send + Sync;

struct NativeGate {
    name: String,
    stage: Stage,
    decide: Box<Decide>,
    scope: Option<crate::ToolSelection>,
}
impl Hook for NativeGate {
    fn tool_scope(&self) -> Option<&crate::ToolSelection> {
        self.scope.as_ref()
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn wants_stage(&self, stage: Stage) -> bool {
        self.stage == stage
    }
    fn on_hook<'a>(&'a self, cx: HookContext<'a>, mut event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            let update = match (self.decide)(cx, Candidate::Event(&event))? {
                HookFlow::Next(Some(change)) => change.0,
                HookFlow::Next(None) => return Ok(HookFlow::Next(None)),
                HookFlow::Defer(token) => return Ok(HookFlow::Defer(token)),
            };
            match (update, &mut event) {
                (Update::Keep, _) => {}
                (Update::Prefix(text), HookEvent::Prompt { messages, .. }) => {
                    if text.is_empty() || text.len() > crate::limits::MAX_CONTEXT_BYTES {
                        return Err(Error::Limit("invalid system prefix length"));
                    }
                    messages.insert(0, Message::text(0, Role::System, text));
                }
                (Update::Arguments(args), HookEvent::ToolCall { call, .. }) => {
                    call.arguments = args
                }
                (Update::Visible(text), HookEvent::ToolResult { visible, .. }) => {
                    visible.content = text
                }
                _ => return Err(Error::Denied("change outside its selected hook stage")),
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

#[derive(Default)]
pub struct Hooks {
    invalid: bool,
    pub(crate) gates: Vec<Arc<dyn Hook>>,
    pub(crate) release: Release,
}
impl Hooks {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn before<T: ?Sized + 'static>(
        mut self,
        point: Before<T>,
        handler: impl for<'a> Fn(Gate<'a, T>, &'a T) -> Result<HookFlow<Change>> + Send + Sync + 'static,
    ) -> Self {
        let stage = point.stage;
        self.invalid |= point.filter.validate().is_err();
        let scope = point.filter.scope.clone();
        let decide: Box<Decide> = Box::new(move |context, event| {
            let spec = match event {
                Candidate::Event(HookEvent::ToolCall { spec, .. }) | Candidate::Action(_, spec) => {
                    Some(spec)
                }
                _ => None,
            };
            let gate = Gate {
                context,
                spec,
                marker: PhantomData,
            };
            if let Some(spec) = spec {
                if !point.filter.matches(spec) {
                    return Ok(gate.next());
                }
            }
            match (point.select)(event) {
                Some(view) => handler(gate, view),
                None => Ok(gate.next()),
            }
        });
        match stage {
            Boundary::Native(stage) => {
                let name = format!("native.before.{}", self.gates.len());
                self.gates.push(Arc::new(NativeGate {
                    name,
                    stage,
                    decide,
                    scope,
                }));
            }
            _ => self.release.decisions.push((stage, decide)),
        }
        self
    }
    pub fn on<T: 'static>(
        mut self,
        point: On<T>,
        observer: impl Fn(&T) + Send + Sync + 'static,
    ) -> Self {
        self.release.observe.push(Box::new(move |event| {
            if let Some(view) = (point.select)(event).filter(|v| (point.filter)(v)) {
                observer(view)
            }
        }));
        self
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.invalid {
            return Err(Error::Config("invalid lifecycle selector".into()));
        }
        self.release.check_count(self.gates.len())?;
        crate::extension::validate_hooks(&self.gates)
    }
}

#[derive(Default)]
pub(crate) struct Release {
    observe: Vec<Box<Observe>>,
    decisions: Vec<(Boundary, Box<Decide>)>,
    observer_failures: AtomicU64,
}
impl Release {
    pub(crate) fn check_count(&self, gates: usize) -> Result<()> {
        if gates + self.observe.len() + self.decisions.len() > crate::limits::MAX_AGENT_HOOKS {
            return Err(Error::Limit("too many lifecycle handlers"));
        }
        Ok(())
    }
    pub(crate) fn shared(self) -> Option<Arc<Self>> {
        (!self.observe.is_empty() || self.gates()).then(|| Arc::new(self))
    }
    fn has(&self, stage: Boundary) -> bool {
        self.decisions.iter().any(|(s, _)| *s == stage)
    }
    pub(crate) fn reviews(&self) -> bool {
        self.has(Boundary::Finish)
    }
    pub(crate) fn check(&self, cx: HookContext<'_>, text: &str) -> Result<()> {
        self.decide(
            Boundary::Finish,
            cx,
            Candidate::Finish(text),
            "answer withheld by finish review",
        )
    }
    pub(crate) fn gates(&self) -> bool {
        !self.decisions.is_empty()
    }
    pub(crate) fn prepares(&self) -> bool {
        self.has(Boundary::Prepare) || self.has(Boundary::Media)
    }
    pub(crate) fn prepare(
        &self,
        request: &crate::InvocationContext,
        options: &crate::TurnOptions,
    ) -> Result<()> {
        let cx = HookContext::new(request.turn_id, &request.identity);
        if self.has(Boundary::Media) && options.has_input_parts() {
            let parts: Vec<_> = crate::ModelIntent::new(&request.identity.model, options)
                .inputs()
                .collect();
            if parts
                .iter()
                .any(|p| matches!(p, crate::InputDescriptor::Media { .. }))
            {
                self.decide(
                    Boundary::Media,
                    cx,
                    Candidate::Media(&parts),
                    "media disclosure withheld",
                )?;
            }
        }
        self.decide(
            Boundary::Prepare,
            cx,
            Candidate::Prepare(request),
            "model invocation withheld by review",
        )
    }
    pub(crate) fn switch(
        &self,
        cx: HookContext<'_>,
        next: &crate::InvocationIdentity,
    ) -> Result<()> {
        self.decide(
            Boundary::Switch,
            cx,
            Candidate::Switch(next),
            "selection change withheld",
        )
    }
    pub(crate) fn compact(&self, cx: HookContext<'_>, cut: &Compaction) -> Result<()> {
        self.decide(
            Boundary::Compact,
            cx,
            Candidate::Compact(cut),
            "compaction withheld",
        )
    }
    pub(crate) fn approval(
        &self,
        cx: HookContext<'_>,
        call: &ToolCall,
        spec: &ToolSpec,
    ) -> Result<()> {
        self.decide(
            Boundary::Approval,
            cx,
            Candidate::Action(call, spec),
            "approval request withheld",
        )
    }
    pub(crate) fn starts_children(&self) -> bool {
        self.has(Boundary::Child)
    }
    pub(crate) fn start_child(
        &self,
        cx: HookContext<'_>,
        call: &ToolCall,
        spec: &ToolSpec,
    ) -> Result<()> {
        self.decide(
            Boundary::Child,
            cx,
            Candidate::Action(call, spec),
            "specialist request withheld",
        )
    }
    pub(crate) fn accepts_children(&self) -> bool {
        self.has(Boundary::Accept)
    }
    pub(crate) fn accept_child(&self, cx: HookContext<'_>, result: &str) -> Result<()> {
        self.decide(
            Boundary::Accept,
            cx,
            Candidate::Accept(result),
            "specialist result withheld",
        )
    }
    fn decide(
        &self,
        stage: Boundary,
        cx: HookContext<'_>,
        candidate: Candidate<'_>,
        reason: &'static str,
    ) -> Result<()> {
        for (_, decide) in self.decisions.iter().filter(|(s, _)| *s == stage) {
            let decision = std::panic::catch_unwind(AssertUnwindSafe(|| decide(cx, candidate)));
            if !matches!(decision, Ok(Ok(HookFlow::Next(Some(Change(Update::Keep)))))) {
                return Err(Error::Denied(reason));
            }
        }
        Ok(())
    }
    pub(crate) fn observe(&self, event: &AgentEvent) {
        if !matches!(event, AgentEvent::Delta { .. }) {
            self.fact(Fact::Event(event));
        }
    }
    pub(crate) fn fact(&self, fact: Fact<'_>) {
        for observer in &self.observe {
            if std::panic::catch_unwind(AssertUnwindSafe(|| observer(fact))).is_err() {
                self.observer_failures.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    pub(crate) fn failures(&self) -> u64 {
        self.observer_failures.load(Ordering::Relaxed)
    }
}
