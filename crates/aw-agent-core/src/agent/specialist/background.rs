//! Submit one authorized task without waiting for the recipient's root.
use super::*;

type SendTask = Box<
    dyn FnOnce(BackgroundInput) -> Pin<Box<dyn Future<Output = Result<AcceptedInput>> + Send>>
        + Send,
>;

pub(super) struct Background {
    selection: ProviderSelection,
    operation: Arc<str>,
    send: Mutex<Option<SendTask>>,
}

/// Host-only correlation. An unconfirmed handoff must be inspected by
/// original key, never treated as proof that the recipient did not start.
#[derive(Debug)]
pub struct SubmissionRef {
    pub operation: String,
    pub confirmed: bool,
}

/// One exact Process call. Only the original dispatcher can create this.
pub struct BackgroundInput {
    task: String,
    context: ToolContext,
    authority: ToolBindingAuthority,
    grant: CapturedToolGrant,
    selection: ProviderSelection,
}

/// The application confirmed receipt, not completion or billing.
pub struct AcceptedInput(());

impl BackgroundInput {
    pub fn text(&self) -> &str {
        &self.task
    }
    pub fn turn_id(&self) -> u64 {
        self.context.turn_id
    }
    pub fn call_id(&self) -> &str {
        &self.context.call_id
    }
    pub fn check(&self) -> Result<()> {
        self.context.check_cancellation()?;
        self.selection.revalidate()?;
        self.grant
            .with_revalidated_binding(&self.authority, &self.context.actor, || Ok(()))
    }
    /// Short synchronous acceptance only. Do not await, notify subscribers
    /// or reenter the parent Tool authority inside the commit.
    pub fn commit(self, accept: impl FnOnce() -> Result<()>) -> Result<AcceptedInput> {
        self.grant
            .with_revalidated_binding(&self.authority, &self.context.actor, || {
                self.context.check_cancellation()?;
                self.selection.revalidate()?;
                accept()?;
                Ok(AcceptedInput(()))
            })
    }
}

impl Specialist {
    /// One keyed background submission to an independently authorized
    /// application owner. Persist the operation before offering the Tool.
    /// The owner checks the destination, revision and authority at acceptance.
    pub fn background<F>(
        name: &str,
        description: &str,
        parent: &ProviderSelection,
        operation: &str,
        send: impl FnOnce(BackgroundInput) -> F + Send + 'static,
    ) -> Result<Self>
    where
        F: Future<Output = Result<AcceptedInput>> + Send + 'static,
    {
        parent.revalidate()?;
        if operation.is_empty()
            || operation.len() > 256
            || operation.chars().any(char::is_control)
            || parent.provider().delegated_binding().is_some()
        {
            return Err(UNAVAILABLE);
        }
        let target = Target::Background(Arc::new(Background {
            selection: parent.clone(),
            operation: operation.into(),
            send: Mutex::new(Some(Box::new(move |input| Box::pin(send(input))))),
        }));
        Self::task(name, description, target)
    }
}

impl Background {
    pub(super) fn check(&self, selected: &ProviderSelection) -> Result<()> {
        if !self.selection.same_selection(selected)
            || self.send.lock().map_err(|_| UNAVAILABLE)?.is_none()
        {
            return Err(UNAVAILABLE);
        }
        self.selection.revalidate()
    }
    pub(super) async fn invoke(
        &self,
        plan: &Prepared,
        agent: &Agent,
        context: ToolContext,
        ledger: &Ledger,
    ) -> Result<ToolOutput> {
        if agent.lineage.is_some() {
            return Err(UNAVAILABLE);
        }
        let ack = ToolOutput::text("Submission accepted; execution not confirmed. Do not repeat.");
        ack.require_exact(context.result_budget_bytes)?;
        let send = self
            .send
            .lock()
            .map_err(|_| UNAVAILABLE)?
            .take()
            .ok_or(UNAVAILABLE)?;
        let progress = plan.start(
            ledger,
            &context,
            None,
            Some(SubmissionRef {
                operation: self.operation.to_string(),
                confirmed: false,
            }),
        );
        let input = BackgroundInput {
            task: plan.task.clone(),
            context,
            authority: agent.binding_authority.clone(),
            grant: plan.grant.clone(),
            selection: self.selection.clone(),
        };
        input.check()?;
        let AcceptedInput(()) = send(input).await?;
        if let Some(receipt) = &mut lock(ledger).receipts[progress.slot].submission {
            receipt.confirmed = true;
        }
        self.selection.revalidate()?;
        plan.grant
            .with_revalidated_binding(&agent.binding_authority, plan.grant.actor(), || Ok(ack))
    }
}

impl Prepared {
    pub(in crate::agent) fn single_use_key(&self) -> Option<(bool, Arc<str>)> {
        match &self.specialist.target {
            Target::Background(send) => Some((false, send.operation.clone())),
            _ => self
                .specialist
                .placement
                .as_ref()
                .map(|p| (true, p.binding.session_id().into())),
        }
    }
}
