//! Caller-owned workflow and invocation intent. No grant, transaction or dispatch permit.
//! Match the original operation and public request in the owner before constructing
//! this preparation. Keep the reservation and workflow changes in one transaction.
use aw_agent_core::{
    Error, Input, InputPart, InvocationContext, InvocationPlan, InvocationPurpose, InvocationScope,
    InvocationStart, JournalEntry, PrincipalId, Result,
};
use std::num::NonZeroI64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Namespace {
    store: String,
    tenant: String,
}

pub(crate) fn key(s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 256 || s.chars().any(char::is_control) {
        return Err(Error::Denied("invalid storage identity"));
    }
    Ok(())
}

impl Namespace {
    pub fn new(store: &str, tenant: &str) -> Result<Self> {
        key(store)?;
        key(tenant)?;
        Ok(Self {
            store: store.to_owned(),
            tenant: tenant.to_owned(),
        })
    }
    pub fn store(&self) -> &str {
        &self.store
    }
    pub fn tenant(&self) -> &str {
        &self.tenant
    }
}

/// Host-selected, immutable coordinates. Database checks must still hold at commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    namespace: Namespace,
    principal: PrincipalId,
    generation: NonZeroI64,
}

impl Writer {
    pub fn new(namespace: Namespace, principal: PrincipalId, generation: u64) -> Result<Self> {
        let generation = i64::try_from(generation)
            .ok()
            .and_then(NonZeroI64::new)
            .ok_or(Error::Denied("invalid writer generation"))?;
        Ok(Self {
            namespace,
            principal,
            generation,
        })
    }
    pub fn namespace(&self) -> &Namespace {
        &self.namespace
    }
    pub fn principal(&self) -> &PrincipalId {
        &self.principal
    }
    pub fn generation(&self) -> i64 {
        self.generation.get()
    }
}

/// One immutable application-owned follow-up, read under current authorization
/// and the writer fence. Keep the original writer and target on a linked row.
pub struct WorkflowInput<'a> {
    pub writer: &'a Writer,
    pub scope: &'a InvocationScope,
    pub text: &'a str,
    pub submission: Option<&'a str>,
}

#[must_use]
pub enum SubmissionChange<'a> {
    /// Link this key once, atomically with the workflow change. Provisional until commit.
    Link(&'a str),
    /// Exact original link. No write, wake or execution.
    AlreadyLinked,
}

impl WorkflowInput<'_> {
    /// Check the exact workflow item in the caller's transaction. Enforce unique
    /// operation keys in the namespace and CAS the unlinked row. After a lost
    /// reply inspect by the original key; never apply a fresh link on a guess.
    pub fn check_submission<'a>(
        &self,
        writer: &Writer,
        scope: &InvocationScope,
        operation: &'a str,
        input: &Input,
    ) -> Result<SubmissionChange<'a>> {
        key(operation)?;
        key(&scope.session_id)?;
        key(&scope.branch_id)?;
        if self.writer != writer || self.scope != scope {
            return Err(Error::Conflict("workflow writer or target changed"));
        }
        input.validate()?;
        let (aw_agent_core::Intent::Followup { after: None }, [InputPart::Text(text)]) =
            (input.intent(), input.parts())
        else {
            return Err(Error::Unavailable(
                "workflow requires one untargeted text follow-up",
            ));
        };
        if text != self.text {
            return Err(Error::Conflict("workflow input changed"));
        }
        match self.submission {
            None => Ok(SubmissionChange::Link(operation)),
            Some(original) if original == operation => Ok(SubmissionChange::AlreadyLinked),
            Some(_) => Err(Error::Conflict("workflow input already linked")),
        }
    }
}

/// Bounded original start plus the owner's exact public request commitment.
/// The commitment is supplied by the owner of the prepared physical request,
/// never inferred from the model's prompt, tool arguments or a reservation id.
pub struct Intent {
    writer: Writer,
    operation: String,
    scope: InvocationScope,
    turn: i64,
    ordinal: i32,
    request: [u8; 32],
    entry: Vec<u8>,
}
impl Intent {
    pub fn prepare(
        writer: &Writer,
        operation: &str,
        request: [u8; 32],
        plan: InvocationPlan<'_>,
    ) -> Result<Self> {
        let context = plan.context();
        Self::new(writer, operation, request, context, plan.into_start())
    }

    /// Ordinary plain invocation. A continuation requires a different atomic
    /// claim-consumption contract; never project away its extra obligations.
    pub fn new(
        writer: &Writer,
        operation: &str,
        request: [u8; 32],
        context: &InvocationContext,
        start: InvocationStart,
    ) -> Result<Self> {
        key(operation)?;
        let scope = context
            .scope
            .as_ref()
            .ok_or(Error::Denied("missing invocation scope"))?;
        key(&scope.session_id)?;
        key(&scope.branch_id)?;
        if !matches!(context.purpose, InvocationPurpose::Chat)
            || context.turn_id == 0
            || start.ordinal() != context.ordinal
            || start.identity() != &context.identity
            || writer.principal != context.identity.actor
            || start.exchange().is_some()
            || start.managed_admission().is_some()
            || start.retry_projection().is_some()
            || start.is_opening_retry()
        {
            return Err(Error::Denied("incompatible invocation admission"));
        }
        let entry = serde_json::to_vec(&start.into_entry())
            .map_err(|_| Error::Storage("invalid invocation start"))?;
        if entry.len() > 65536 {
            return Err(Error::Limit("invocation intent too large"));
        }
        Ok(Self {
            writer: writer.clone(),
            operation: operation.into(),
            scope: scope.clone(),
            turn: i64::try_from(context.turn_id).map_err(|_| Error::Limit("turn id overflow"))?,
            ordinal: context.ordinal as i32,
            request,
            entry,
        })
    }

    pub fn writer(&self) -> &Writer {
        &self.writer
    }
    pub fn operation(&self) -> &str {
        &self.operation
    }
    pub fn scope(&self) -> &InvocationScope {
        &self.scope
    }
    pub fn turn(&self) -> i64 {
        self.turn
    }
    pub fn ordinal(&self) -> i32 {
        self.ordinal
    }
    pub fn request(&self) -> &[u8] {
        &self.request
    }
    pub fn entry(&self) -> &[u8] {
        &self.entry
    }

    /// Use over application-native records, under the same fence as the write.
    pub fn check(
        &self,
        current: &Writer,
        scope: &InvocationScope,
        turn: u64,
        prior: &[JournalEntry],
    ) -> Result<()> {
        if &self.writer != current || &self.scope != scope || self.turn as u64 != turn {
            return Err(Error::Conflict("invocation writer or active Turn changed"));
        }
        let entry = serde_json::from_slice(&self.entry)
            .map_err(|_| Error::Storage("invalid prepared invocation"))?;
        crate::transition::validate_entry(current.principal(), prior, &entry)
    }

    pub fn check_reservation(&self, namespace: &Namespace, reservation: &str) -> Result<()> {
        key(reservation)?;
        if namespace != self.writer.namespace() {
            return Err(Error::Denied("reservation belongs to another Store"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmissionStatus {
    Reserved,
    Admitted,
}
