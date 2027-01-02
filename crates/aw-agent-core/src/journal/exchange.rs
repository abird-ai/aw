//! A durable owner may continue a sealed, fully receipted Read prefix.
//! The comparison below is not authority. The owner additionally binds the
//! original Run, canonical wire request, payments, input and live generation.
use super::*;
use crate::{InvocationScope, Role};
use tokio::time::Instant;

pub(crate) const INVALID: Error = Error::Denied("unverified Tool exchange");

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    /// Original Run and immutable receipt head, not the mutable claim epoch.
    pub head: [u8; 32],
    pub scope: InvocationScope,
    pub turn: u64,
    /// Original managed Input boundary. A direct claim cannot use this checkpoint.
    pub input: Option<[u8; 32]>,
    pub next_round: u32,
    pub next_ordinal: u32,
    pub projection: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExchangeStatus {
    Unavailable,
    Sealed(Checkpoint),
    Claimed,
    Advanced,
    Reconcile,
}

/// Owner-private, not a portable resume token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeBinding {
    reference: Checkpoint,
    incarnation: String,
    epoch: u64,
    operation: String,
}
impl ExchangeBinding {
    pub fn new(
        reference: Checkpoint,
        incarnation: String,
        epoch: u64,
        operation: String,
    ) -> Result<Self> {
        if reference.head == [0; 32]
            || epoch == 0
            || [&operation, &incarnation]
                .into_iter()
                .any(|v| v.is_empty() || v.len() > 256 || v.chars().any(char::is_control))
        {
            return Err(INVALID);
        }
        Ok(Self {
            reference,
            incarnation,
            epoch,
            operation,
        })
    }
    pub fn reference(&self) -> &Checkpoint {
        &self.reference
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn operation(&self) -> &str {
        &self.operation
    }
    pub fn incarnation(&self) -> &str {
        &self.incarnation
    }
}

/// Original evidence at the end of a complete Read group. No future model request.
/// Commit the final receipt with the prefix and checkpoint, or neither.
pub struct CompletedReads<'a> {
    pub reference: Checkpoint,
    pub segment: Option<&'a AuthoritySegment>,
    pub identity: &'a InvocationIdentity,
    pub declarations: ToolDeclarationEvidence,
    pub prefix: &'a Turn,
    pub remaining_calls: u32,
    pub remaining_rounds: u32,
    pub remaining_bytes: usize,
    pub deadline: Instant,
}
impl CompletedReads<'_> {
    /// The terminal fact to append in the same transaction, before verify.
    pub fn receipt(&self) -> Result<JournalEntry> {
        Ok(JournalEntry::ToolFinished {
            record: self.prefix.tool_records.last().ok_or(INVALID)?.clone(),
        })
    }

    /// Verify the original immutable journal, including intent and receipt order.
    pub fn verify(&self, entries: &[JournalEntry]) -> Result<()> {
        receipts(self.prefix, entries, self.segment)
    }
}

/// A live journal claim. Only the Agent's already bound journal supplies this.
pub struct ClaimedExchange {
    pub(crate) binding: ExchangeBinding,
    pub(crate) prefix: Turn,
    pub(crate) source: InputSource,
    pub(crate) segment: Option<AuthoritySegment>,
    pub(crate) deadline: Instant,
}
impl ClaimedExchange {
    /// Host must also verify current owner, unconsumed seal, exact request,
    /// authority, external settlement and original absolute deadline.
    pub fn new(
        binding: ExchangeBinding,
        prefix: Turn,
        source: InputSource,
        deadline: Instant,
        entries: &[JournalEntry],
    ) -> Result<Self> {
        if deadline <= Instant::now() || binding.reference.turn != prefix.id {
            return Err(INVALID);
        }
        let segment = match entries.first() {
            Some(JournalEntry::AuthoritySegmentStarted { segment }) => Some(segment.clone()),
            _ => None,
        };
        if segment.as_ref().map(|s| s.fingerprint) != binding.reference.input {
            return Err(INVALID);
        }
        receipts(&prefix, entries, segment.as_ref())?;
        Ok(Self {
            binding,
            prefix,
            source,
            segment,
            deadline,
        })
    }
}

/// Optional extension of the same TurnJournal. No stand-alone replay driver.
/// Repeated operation keys recover custody, never issue a second live claim.
pub trait ExchangeJournal: Send + Sync {
    /// Stable owner commitment to original Run, head, reservations, branch,
    /// authority and deadline. Compare again in seal, claim and start.
    fn head(&self, turn: u64) -> Result<[u8; 32]>;
    fn inspect(&self, turn: u64) -> JournalFuture<'_, ExchangeStatus>;
    /// Commit the exact final ToolFinished and the checkpoint in one transaction.
    /// Verify the original head, actor, ordered facts and remaining allowances.
    /// A nonrecoverable receipt is still a fact and grants no continuation.
    fn complete<'a>(&'a self, group: CompletedReads<'a>) -> JournalFuture<'a, ExchangeBinding>;
    /// Authorized lookup only. Never reconstruct from a transcript.
    fn checkpoint(&self, turn: u64) -> JournalFuture<'_, Checkpoint> {
        Box::pin(async move {
            match self.inspect(turn).await? {
                ExchangeStatus::Sealed(reference) => Ok(reference),
                _ => Err(Error::Conflict("no available Read checkpoint")),
            }
        })
    }
    /// Atomically fence old work and claim the exact current seal. No implicit
    /// release on drop. Require original scope, funding, Stop and access checks.
    /// Return Denied or Conflict only for a confirmed refusal without a new
    /// claim. An uncertain outcome must leave the caller fenced.
    fn claim<'a>(
        &'a self,
        expected: &'a Checkpoint,
        operation: &'a str,
    ) -> JournalFuture<'a, ClaimedExchange>;
    /// Verify that start_invocation consumed this binding atomically with the
    /// admission and reservation, and that the handoff is still authorized.
    fn revalidate(&self, binding: &ExchangeBinding) -> Result<()>;
}

// Strict subset: one invocation per Read group, serial or ordered waves.
// The ordinary journal projection alone intentionally accepts more histories.
fn receipts(
    turn: &Turn,
    entries: &[JournalEntry],
    segment: Option<&AuthoritySegment>,
) -> Result<()> {
    if entries.len() > 512
        || turn.invocations.is_empty()
        || turn.invocations.len() >= crate::MAX_PROVIDER_ATTEMPTS_PER_TURN as usize
        || turn.tool_records.is_empty()
        || turn.tool_records.len() > crate::tool::MAX_TOOL_CALLS_PER_ROUND
        || turn.context_messages.len() > crate::limits::MAX_MESSAGES
        || turn.answer.len() > crate::limits::MAX_OUTPUT_BYTES
        || turn.needs_reconciliation
        || turn.error.is_some()
        || turn.outcome != crate::Outcome::Failed
    {
        return Err(INVALID);
    }
    let mut answer = turn.answer.as_str();
    for (index, message) in turn.context_messages.iter().enumerate() {
        if turn
            .id
            .checked_mul(1024)
            .and_then(|base| base.checked_add(index as u64))
            != Some(message.id)
        {
            return Err(INVALID);
        }
        if message.role == Role::Assistant {
            answer = answer.strip_prefix(&message.content).ok_or(INVALID)?;
            if !message.content.is_empty() || answer.len() != turn.answer.len() {
                answer = answer.strip_prefix("\n\n").ok_or(INVALID)?;
            }
        }
    }
    if !answer.is_empty()
        || turn.meta.as_ref() != turn.invocations.last().and_then(|i| i.meta.as_ref())
    {
        return Err(INVALID);
    }
    let host = ToolSourceEvidence::trusted_host();
    let mut events = entries.iter();
    if let Some(segment) = segment {
        segment.validate()?;
        if segment.ordinal != 1
            || segment.boundary != AuthorityBoundaryKind::Input
            || !matches!(events.next(), Some(JournalEntry::AuthoritySegmentStarted{segment:recorded}) if recorded==segment)
        {
            return Err(INVALID);
        }
    }
    let mut messages = turn.context_messages.iter();
    let Some(first) = messages.next() else {
        return Err(INVALID);
    };
    if first.role != Role::User
        || first.content != turn.prompt
        || first.provider_context.is_some()
        || turn.prompt.trim().is_empty()
        || turn.prompt.len() > crate::limits::MAX_PROMPT_BYTES
    {
        return Err(INVALID);
    }
    let mut offset = 0usize;
    for (i, invocation) in turn.invocations.iter().enumerate() {
        if let Some(segment) = segment {
            let expected = ModelInvocationAdmission::for_attempt(
                turn.id,
                invocation.ordinal,
                &invocation.identity,
                segment,
                invocation.tool_declarations.ok_or(INVALID)?,
            )?;
            if !matches!(events.next(), Some(JournalEntry::ModelInvocationAdmitted{admission}) if *admission==expected)
            {
                return Err(INVALID);
            }
        }
        let Some(JournalEntry::InvocationStarted {
            ordinal,
            identity,
            tool_declarations: Some(declarations),
        }) = events.next()
        else {
            return Err(INVALID);
        };
        declarations.validate()?;
        if declarations.count == 0
            || *ordinal as usize != i + 1
            || invocation.ordinal != *ordinal
            || invocation.identity != *identity
            || invocation.tool_declarations != Some(*declarations)
            || InvocationTerminal::from_record(invocation)? != InvocationTerminal::Response
            || !invocation
                .meta
                .as_ref()
                .is_some_and(crate::Finish::allows_calls)
            || !matches!(events.next(), Some(JournalEntry::InvocationFinished { record }) if record == invocation)
        {
            return Err(INVALID);
        }
        let Some(JournalEntry::Assistant { message }) = events.next() else {
            return Err(INVALID);
        };
        if messages.next() != Some(message)
            || message.role != Role::Assistant
            || message.tool_calls.is_empty()
            || message.provider_context.is_some()
        {
            return Err(INVALID);
        }
        let end = offset
            .checked_add(message.tool_calls.len())
            .ok_or(INVALID)?;
        let records = turn.tool_records.get(offset..end).ok_or(INVALID)?;
        let mut started = 0;
        let mut finished = 0;
        while finished < records.len() {
            match events.next() {
                Some(JournalEntry::ToolStarted {
                    record,
                    source: Some(source),
                }) => {
                    validate_running(record, Some(source))?;
                    let original = records.get(started).ok_or(INVALID)?;
                    if !same_tool_intent(record, original)
                        || record.call != message.tool_calls[started]
                        || record.effect != ToolEffect::Read
                        || record.authored.is_some()
                        || source != &host
                    {
                        return Err(INVALID);
                    }
                    started += 1;
                }
                Some(JournalEntry::ToolFinished { record }) if finished < started => {
                    let output = record.output.as_ref().ok_or(INVALID)?;
                    output.validate()?;
                    let result = messages.next().ok_or(INVALID)?;
                    if record != &records[finished]
                        || record.status != ToolStatus::Succeeded
                        || output.is_error
                        || output.truncated
                        || result.role != Role::Tool
                        || result.name.as_ref() != Some(&record.call.name)
                        || result.tool_call_id.as_ref() != Some(&record.call.id)
                        || result.content != output.content
                        || result.provider_context.is_some()
                        || !result.tool_calls.is_empty()
                    {
                        return Err(INVALID);
                    }
                    finished += 1;
                }
                _ => return Err(INVALID),
            }
        }
        offset = end;
    }
    if offset != turn.tool_records.len() || messages.next().is_some() || events.next().is_some() {
        return Err(INVALID);
    }
    crate::OrderedMessages::new(&turn.context_messages)?;
    Ok(())
}
