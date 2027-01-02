//! A borrowed native Read port over the original singleton Tool dispatch.
//! No detached executor, replay ledger or lifetime extension.
use super::*;
use crate::{
    accounts::SelectionReader,
    journal::AuthoredToolIntent,
    tool::{AuthoredReadScope, ToolBindingSnapshot, MIN_TOOL_RESULT_BYTES},
};

enum Pending<'a> {
    Intent(JournalFuture<'a, ToolRecord>),
    Receipt(JournalFuture<'a, ()>),
}

/// Bounded sequential Read children of an executing native Tool.
/// Only the original Agent can construct a live port; it cannot be cloned or
/// retained beyond the callback. All children share the parent's deadline,
/// remaining Turn call capacity and result budget.
pub struct NativeReadPort<'a> {
    access: &'a TurnAccess<'a>,
    scope: &'a AuthoredReadScope,
    parent_call: &'a ToolCall,
    parent: ToolContext,
    parent_binding: ToolBindingSnapshot,
    reader: &'a mut SelectionReader,
    machine: &'a mut TurnMachine,
    trace: &'a mut Vec<PortableEvent>,
    records: &'a mut Vec<ToolRecord>,
    sender: &'a Option<broadcast::Sender<AgentEvent>>,
    callback: &'a mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    deadline: Instant,
    budget: usize,
    pending: Option<Pending<'a>>,
    child: Option<usize>,
    admitted: u32,
    failed: bool,
    journal_fault: bool,
}

/// One encoded request, borrowing the original dispatch until invoked or dropped.
/// Preparation neither consumes a Turn slot nor admits a child effect.
pub struct PreparedNativeRead<'p, 'turn> {
    port: &'p mut NativeReadPort<'turn>,
    binding: ToolBindingSnapshot,
    arguments: serde_json::Value,
}

impl<'p> PreparedNativeRead<'p, '_> {
    pub fn arguments(&self) -> &serde_json::Value {
        &self.arguments
    }

    /// Original native registration, never a name-based invocation grant.
    pub fn pinned_tool(&self) -> Option<(&ToolSource, &str, &ComponentVersion)> {
        let name = &self.binding.name;
        let (source, version) = self.port.access.agent.tools.pinned_tool(name)?;
        Some((source, name, version))
    }

    pub async fn revalidate(&mut self) -> Result<()> {
        self.port.revalidate(&self.binding).await
    }

    pub async fn invoke(self) -> Result<&'p ToolRecord> {
        self.port.invoke(self.binding, self.arguments, None).await
    }
}

impl<'a> NativeReadPort<'a> {
    // These are borrows of the existing dispatch owners, not configurable
    // inputs or a second execution environment.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        access: &'a TurnAccess<'a>,
        scope: &'a AuthoredReadScope,
        parent_call: &'a ToolCall,
        parent: ToolContext,
        reader: &'a mut SelectionReader,
        machine: &'a mut TurnMachine,
        trace: &'a mut Vec<PortableEvent>,
        records: &'a mut Vec<ToolRecord>,
        sender: &'a Option<broadcast::Sender<AgentEvent>>,
        callback: &'a mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
        deadline: Instant,
        budget: usize,
    ) -> Result<Self> {
        let parent_binding = access
            .agent
            .binding_authority
            .permitted_binding(&parent.actor, &parent_call.name)?;
        parent.authorize_peer_tool(&parent_binding)?;
        Ok(Self {
            access,
            scope,
            parent_call,
            parent,
            parent_binding,
            reader,
            machine,
            trace,
            records,
            sender,
            callback,
            deadline,
            budget,
            pending: None,
            child: None,
            admitted: 0,
            failed: false,
            journal_fault: false,
        })
    }

    /// Original parent context and absolute deadline, not child authority.
    pub fn context(&self) -> &ToolContext {
        &self.parent
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// First explicitly selected target; retained for singleton callers.
    pub fn target(&self) -> &str {
        self.scope.target()
    }

    pub fn targets(&self) -> impl ExactSizeIterator<Item = &str> + '_ {
        self.scope.targets()
    }

    fn journal(&self) -> Result<&'a dyn TurnJournal> {
        self.access
            .agent
            .journal
            .as_deref()
            .ok_or(Error::Denied("authored Read requires original journal"))
    }

    fn check_live(&self) -> Result<()> {
        self.parent.check_cancellation()?;
        if Instant::now() >= self.deadline {
            return Err(Error::Timeout);
        }
        self.scope.validate_for(
            &self.access.agent.binding_authority,
            &self.access.agent.tools,
            &self.parent_call.name,
        )
    }

    fn capture(&self, name: &str) -> Result<ToolBindingSnapshot> {
        let binding = self
            .access
            .agent
            .binding_authority
            .permitted_binding(&self.parent.actor, name)?;
        self.parent.authorize_peer_tool(&binding)?;
        Ok(binding)
    }

    async fn revalidate(&mut self, child: &ToolBindingSnapshot) -> Result<()> {
        self.check_live()?;
        self.access.check(self.reader).await?;
        self.check_live()?;
        for binding in [&self.parent_binding, child] {
            self.access
                .agent
                .binding_authority
                .revalidate(&self.parent.actor, binding)?;
            self.parent.authorize_peer_tool(binding)?;
        }
        Ok(())
    }

    fn notify_record(&mut self, index: usize, started: bool) -> Result<()> {
        let record = self.records[index].clone();
        let event = if started {
            AgentEvent::ToolStarted {
                turn_id: self.parent.turn_id,
                record,
            }
        } else {
            AgentEvent::ToolFinished {
                turn_id: self.parent.turn_id,
                record,
            }
        };
        notify(self.sender, &mut self.callback, event)
    }

    // Keep the in-flight journal acknowledgement in the port, not the
    // cancellable child future. A dropped caller cannot race a later
    // parent receipt against an outstanding child append.
    async fn flush(&mut self) -> Result<()> {
        match self.pending.as_mut() {
            Some(Pending::Intent(future)) => {
                let result = future.as_mut().await;
                self.pending = None;
                let record = match result {
                    Ok(record) => record,
                    Err(error) => {
                        self.journal_fault = true;
                        return Err(error);
                    }
                };
                let index = self.records.len();
                self.records.push(record);
                self.child = Some(index);
                self.trace
                    .push(portable_step(self.machine.intent_recorded())?);
            }
            Some(Pending::Receipt(future)) => {
                let result = future.as_mut().await;
                self.pending = None;
                if let Err(error) = result {
                    self.journal_fault = true;
                    return Err(error);
                }
                let index = self.child.take().expect("pending child receipt");
                self.trace
                    .push(portable_step(self.machine.receipt_recorded())?);
                let _ = self.notify_record(index, false);
            }
            None => {}
        }
        Ok(())
    }

    /// Invoke an explicitly selected Read Tool, under the original ToolPolicy and
    /// Actor Envelope. Its result is factual, bounded and returned only to
    /// the native parent, never added as a provider Tool message.
    pub async fn call(&mut self, name: &str, arguments: serde_json::Value) -> Result<ToolOutput> {
        self.call_record(name, arguments)
            .await?
            .output
            .clone()
            .ok_or(Error::Protocol("authored Read receipt has no output"))
    }

    /// Borrow the original acknowledged child record, including exact origin
    /// and factual output. The borrow cannot outlive this callback's port.
    /// No additional receipt or result copy for native callers.
    pub async fn call_record(
        &mut self,
        name: &str,
        arguments: serde_json::Value,
    ) -> Result<&ToolRecord> {
        let binding = self.selected_binding(name)?;
        self.invoke(binding, arguments, None).await
    }

    pub(crate) fn call_worker<'p>(
        &'p mut self,
        worker: &'p mut resident::Residence,
        name: &'p str,
        arguments: serde_json::Value,
    ) -> JournalFuture<'p, ToolOutput> {
        Box::pin(async move {
            let binding = self.selected_binding(name)?;
            self.invoke(binding, arguments, Some(worker))
                .await?
                .output
                .clone()
                .ok_or(Error::Protocol("authored Read receipt has no output"))
        })
    }

    /// Encode a typed request only for a live, selected Read binding. The
    /// original Tool validates the arguments; both forms borrow the same
    /// acknowledged receipt, with the same release checks.
    pub async fn call_typed<R: AuthoredReadRequest>(&mut self, request: R) -> Result<&ToolRecord> {
        self.prepare_typed(request)?.invoke().await
    }

    /// Capture the live binding before encoding, even when a host consults
    /// another component between selecting a request and dispatching it.
    pub fn prepare_typed<R: AuthoredReadRequest>(
        &mut self,
        request: R,
    ) -> Result<PreparedNativeRead<'_, 'a>> {
        let binding = self.selected_binding(R::TOOL_NAME)?;
        Ok(PreparedNativeRead {
            port: self,
            binding,
            arguments: request.into_arguments()?,
        })
    }

    fn selected_binding(&self, name: &str) -> Result<ToolBindingSnapshot> {
        if self.failed || self.admitted >= self.scope.max_calls() {
            return Err(Error::Denied(
                "authored Read scope exhausted or interrupted",
            ));
        }
        if !self.targets().any(|target| target == name) {
            return Err(Error::Denied("authored Read target not selected"));
        }
        self.check_live()?;
        let binding = self.capture(name)?;
        if binding.effect != ToolEffect::Read
            || binding.source != ToolSource::trusted_host()
            || binding.claim_route.is_some()
        {
            return Err(Error::Denied("authored target is not a native Read leaf"));
        }
        Ok(binding)
    }

    async fn invoke(
        &mut self,
        binding: ToolBindingSnapshot,
        arguments: serde_json::Value,
        mut worker: Option<&mut resident::Residence>,
    ) -> Result<&ToolRecord> {
        let name = binding.name.as_str();
        let registered = self
            .access
            .agent
            .tools
            .get(name)
            .ok_or(Error::Denied("authored target is unavailable"))?;
        // Do not reenter a scoped Tool through its ordinary callback.
        if !matches!(
            registered.native_dispatch()?,
            tool::NativeDispatch::Ordinary
        ) {
            return Err(Error::Denied(
                "recursive authored dispatch is not supported",
            ));
        }
        let call = ToolCall {
            id: format!(
                "aw:authored:{}:{}",
                self.parent.turn_id,
                self.machine.calls_used()
            ),
            name: registered.spec.name.clone(),
            arguments,
        };
        let tool = self.access.agent.tools.implementation(registered);
        let argument_bytes = call.validated_argument_bytes()?;
        let mut component = None;
        if let Some(worker) = &mut worker {
            let valid = if let Some(deployment) = tool.read_component() {
                component = worker
                    .prepare_read(
                        deployment,
                        &self.access.agent.binding_authority,
                        &self.parent.actor,
                        &call,
                        self.access.gate,
                    )
                    .await?;
                component.is_some()
            } else {
                worker.validate(&call).await?
            };
            if !valid {
                return Err(Error::Denied("invalid authored Read arguments"));
            }
            tool.worker_preflight(&call.arguments)?;
        } else {
            tool.validate(&call.arguments)?;
        }
        let ceiling = self
            .access
            .agent
            .tools
            .result_ceiling_of(name)
            .ok_or(Error::Denied("authored target result ceiling unavailable"))?;
        let overhead = TOOL_RESULT_OVERHEAD_BYTES + argument_bytes;
        let available = self.budget.saturating_sub(overhead + MIN_TOOL_RESULT_BYTES);
        let budget = per_tool_result_budget(available, ceiling)?;
        self.revalidate(&binding).await?;
        let journal = self.journal()?;
        let record = ToolRecord {
            authored: None,
            call: call.clone(),
            effect: binding.effect.clone(),
            execution_site: self.parent.execution_site.clone(),
            status: ToolStatus::Running,
            output: None,
        };
        let source = ToolSourceEvidence::from_source(&binding.source);
        let parent_call_id = &self.parent_call.id;
        let turn_id = self.parent.turn_id;
        let request = AuthoredToolIntent {
            parent_call_id,
            record: &record,
            source: &source,
        };
        self.trace.push(portable_step(
            self.machine.prepare_authored_tool(request.proposal()),
        )?);
        self.admitted += 1;
        // Once admitted, a swallowed or abandoned error cannot permit another
        // parent effect/receipt or a new provider round.
        self.failed = true;
        self.pending = Some(Pending::Intent(Box::pin(async move {
            let request = AuthoredToolIntent {
                parent_call_id,
                record: &record,
                source: &source,
            };
            let expected = request.to_record()?;
            let acknowledged = journal.append_authored_tool_start(turn_id, request).await?;
            if acknowledged != expected {
                return Err(Error::Storage("authored intent acknowledgement mismatch"));
            }
            Ok(acknowledged)
        })));
        self.flush().await?;
        let index = self.child.expect("acknowledged child intent");
        self.notify_record(index, true)?;
        self.revalidate(&binding).await?;
        self.trace
            .push(portable_step(self.machine.start_effect(true))?);

        let token = CancellationToken::new();
        let guard = CancelOnDrop(token.clone());
        let context = ToolContext {
            call_id: call.id.clone(),
            source: binding.source.clone(),
            effect: binding.effect.clone(),
            cancellation: token,
            result_budget_bytes: budget,
            ..self.parent.clone()
        };
        let result = {
            let parent_cancel = self.parent.cancelled();
            tokio::pin!(parent_cancel);
            controlled(
                async {
                    if let Some(component) = component {
                        return component.execute(context, &call.arguments).await;
                    }
                    match worker {
                        Some(worker) => {
                            worker
                                .execute(
                                    &self.access.agent.binding_authority,
                                    tool.as_ref(),
                                    context,
                                    &call,
                                    resident::Dispatch::Ordinary,
                                )
                                .await
                        }
                        None => tool.execute(context, &call.arguments).await,
                    }
                },
                parent_cancel.as_mut(),
                self.deadline,
            )
            .await
        };
        drop(guard);
        let output = result?;
        output.validate_with_limit(ceiling)?;
        let output = output.bounded(budget)?;
        self.trace
            .push(portable_step(self.machine.settle_effect())?);
        let record = &mut self.records[index];
        record.status = if output.is_error {
            ToolStatus::Failed
        } else {
            ToolStatus::Succeeded
        };
        self.budget -= overhead + output.content.len();
        record.output = Some(output);
        self.pending = Some(Pending::Receipt(journal.append(
            turn_id,
            JournalEntry::ToolFinished {
                record: record.clone(),
            },
        )));
        self.flush().await?;
        // Revocation prevents publication, not the already factual receipt.
        self.revalidate(&binding).await?;
        self.failed = false;
        Ok(&self.records[index])
    }

    pub(super) async fn finish(
        mut self,
        output: Result<ToolOutput>,
    ) -> Result<(Result<ToolOutput>, usize)> {
        if self.journal_fault {
            return Err(Error::Storage(
                "authored journal acknowledgement unavailable",
            ));
        }
        let pending_intent = matches!(self.pending, Some(Pending::Intent(_)));
        let abandoned = self.pending.is_some() || self.child.is_some();
        self.flush().await?;
        if let Some(index) = self.child.take() {
            if pending_intent {
                let _ = self.notify_record(index, true);
            }
            let record = &mut self.records[index];
            record.status = ToolStatus::Interrupted;
            record.output = None;
            self.journal()?
                .append(
                    self.parent.turn_id,
                    JournalEntry::ToolFinished {
                        record: self.records[index].clone(),
                    },
                )
                .await?;
            let _ = self.notify_record(index, false);
        }
        let output = if (abandoned || self.failed) && output.is_ok() {
            Err(Error::Denied("authored Read did not complete its callback"))
        } else {
            output
        };
        Ok((output, self.budget))
    }
}
