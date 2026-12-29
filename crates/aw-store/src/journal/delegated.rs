//! A child Turn uses its original Session journal and charges its delegation root.
use super::{
    AdmittedInputSource, InputSource, InputUpdate, InvocationIdentity, JournalEntry, JournalFuture,
    RestoredInputs, Result, SessionHandle, TurnJournal, TurnStart,
};

impl SessionHandle {
    /// Charge each provider attempt to the child's original delegation root.
    /// The Store rechecks root membership, payer, budget and deadline at provider intent.
    pub fn with_delegation_budget(self, root_id: String) -> impl TurnJournal {
        BudgetJournal {
            inner: self,
            root_id,
        }
    }
}

struct BudgetJournal {
    inner: SessionHandle,
    root_id: String,
}
impl TurnJournal for BudgetJournal {
    fn validate_harness<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a aw_agent_core::HarnessExecutionPin>,
    ) -> JournalFuture<'a, ()> {
        self.inner.validate_harness(identity, prompt, harness)
    }
    fn validate_admitted_harness<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a aw_agent_core::HarnessExecutionPin>,
    ) -> JournalFuture<'a, ()> {
        self.inner
            .validate_admitted_harness(turn_id, identity, prompt, harness)
    }
    fn validate_admitted_context<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a aw_agent_core::HarnessExecutionPin>,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, ()> {
        self.inner
            .validate_admitted_context(turn_id, identity, prompt, harness, segment)
    }
    fn begin_with_harness<'a>(
        &'a self,
        start: TurnStart,
        harness: aw_agent_core::HarnessExecutionPin,
    ) -> JournalFuture<'a, ()> {
        self.inner.begin_with_harness(start, harness)
    }
    fn begin_with_context<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
    ) -> JournalFuture<'a, ()> {
        self.inner.begin_with_context(start, harness, capture)
    }
    fn begin_with_context_projection<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
        projection: Option<aw_agent_core::ContextProjection>,
    ) -> JournalFuture<'a, ()> {
        self.inner
            .begin_with_context_projection(start, harness, capture, projection)
    }
    fn begin_with_input_source<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
        projection: Option<aw_agent_core::ContextProjection>,
        source: InputSource,
        _retry_projection: Option<[u8; 32]>,
    ) -> JournalFuture<'a, AdmittedInputSource> {
        self.inner
            .begin_with_input_source(start, harness, capture, projection, source, None)
    }
    fn restore_input_sources(
        &self,
        history: &aw_agent_core::HistoryState,
    ) -> Result<Option<RestoredInputs>> {
        self.inner.restore_input_sources(history)
    }
    fn validate_context(&self) -> JournalFuture<'_, ()> {
        self.inner.validate_context()
    }
    fn validate_context_as<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        self.inner.validate_context_as(identity)
    }
    fn validate_context_for_segment<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, ()> {
        self.inner.validate_context_for_segment(identity, segment)
    }
    fn additional_context(&self) -> JournalFuture<'_, Vec<aw_agent_core::ContextBlock>> {
        self.inner.additional_context()
    }
    fn additional_context_as<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, Vec<aw_agent_core::ContextBlock>> {
        self.inner.additional_context_as(identity)
    }
    fn additional_context_for_segment<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, Vec<aw_agent_core::ContextBlock>> {
        self.inner.additional_context_for_segment(identity, segment)
    }
    fn prepare_context_for_segment<'a>(
        &'a self,
        identity: &'a InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, aw_agent_core::PreparedContextBlocks> {
        self.inner.prepare_context_for_segment(identity, segment)
    }
    fn requires_output_gate(&self) -> JournalFuture<'_, bool> {
        self.inner.requires_output_gate()
    }
    fn owner_incarnation(&self) -> Option<&str> {
        self.inner.owner_incarnation()
    }
    fn invocation_scope(&self) -> Result<Option<aw_agent_core::InvocationScope>> {
        self.inner.invocation_scope()
    }
    fn bind_event_input(&self, delivery_id: &str) -> Result<()> {
        self.inner.bind_event_input(delivery_id)
    }
    fn clear_event_input(&self, delivery_id: &str) -> Result<()> {
        self.inner.clear_event_input(delivery_id)
    }
    fn begin<'a>(&'a self, start: TurnStart) -> JournalFuture<'a, ()> {
        self.inner.begin(start)
    }
    fn append<'a>(&'a self, turn_id: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        match entry {
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => Box::pin(async move {
                self.inner
                    .start_delegated_invocation(
                        &self.root_id,
                        turn_id,
                        ordinal,
                        identity,
                        tool_declarations,
                    )
                    .await
            }),
            JournalEntry::InvocationFinished { record } => Box::pin(async move {
                self.inner
                    .append(
                        turn_id,
                        JournalEntry::InvocationFinished {
                            record: record.clone(),
                        },
                    )
                    .await?;
                self.inner.store.finish_delegation_model_attempt(
                    &self.inner.actor,
                    &self.root_id,
                    self.inner.session_id(),
                    turn_id,
                    &record,
                )
            }),
            entry => self.inner.append(turn_id, entry),
        }
    }
    fn finish_with_input_sources<'a>(
        &'a self,
        turn: aw_agent_core::Turn,
        failure: Option<aw_agent_core::retry::FailureEvidence>,
        updates: &[InputUpdate],
    ) -> JournalFuture<'a, ()> {
        self.inner.finish_with_input_sources(turn, failure, updates)
    }
    fn finish_with_failure<'a>(
        &'a self,
        turn: aw_agent_core::Turn,
        failure: Option<aw_agent_core::retry::FailureEvidence>,
    ) -> JournalFuture<'a, ()> {
        self.inner.finish_with_failure(turn, failure)
    }
    fn finish<'a>(&'a self, turn: aw_agent_core::Turn) -> JournalFuture<'a, ()> {
        self.inner.finish(turn)
    }
    fn acknowledge<'a>(&'a self, note: String) -> JournalFuture<'a, ()> {
        self.inner.acknowledge(note)
    }
}
