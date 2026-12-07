//! Structured Jobs result profiles. Produce these
//! only from **final authorized owner facts**, never from compact ToolOutput text,
//! an unfinished Store draft, or by repeating a read/write after a lost reply.
//! Unsupported selectors and committed-but-unavailable/unknown outcomes are not
//! empty successes. Existing exact-Turn get/cancel keep their original v2 results.
//!
//! List: direct finite children of one Turn, or visible Turns of one Agent, with an explicit limit ≤64. Read: one
//! named stream on a canonical Process root or finite Node, explicit absolute offset and limit ≤16 KiB,
//! immediate UTF-8 text or explicitly selected binary bytes. Agent send: queue text; finite send: auto stdin/EOF.
//! ACK: named-stream Through or all-stream Finish on one canonical Node.

mod request;
mod stream;
pub use request::*;
pub use stream::*;

use super::{Encoding, JobInput, JobLimits, JobParams, JobView, ListScope, Offset, SendMode};
use crate::{
    execution_ref::{JobRef, MAX_REF_BYTES},
    AgentRef, DecimalU64, InputSubmission, OperationKey, TurnRef, ValidationError,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[cfg(feature = "schema")]
const CURSOR_PATTERN: &str = r"^[!-~]+$";

pub const MAX_CHILDREN: usize = 64;
pub const MAX_STREAM_BYTES: usize = 16 * 1024;

/// Public payloads use the original canonical Turn/Job[/Node] spelling. Flat
/// `j:` handles are host-local: do not correlate them across routed actors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct FiniteRef(String);

impl TryFrom<String> for FiniteRef {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, ValidationError> {
        let invalid = ValidationError("expected a canonical finite Job/Node ref");
        if value.len() > MAX_REF_BYTES {
            return Err(invalid);
        }
        let (turn, _) = value.rsplit_once("/j:").ok_or(invalid)?;
        TurnRef::new(turn)?;
        let job = JobRef::parse(&value[turn.len() + 1..]).map_err(|_| invalid)?;
        if crate::SourceJobRef::is_source_handle(job.job().as_str()) {
            return Err(invalid);
        }
        Ok(Self(value))
    }
}
impl FiniteRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// Published Job root shared by every node in this finite Job.
    pub fn root_ref(&self) -> &str {
        self.0
            .split_once("/n:")
            .map_or(self.as_str(), |(root, _)| root)
    }
    pub fn parent_turn_ref(&self) -> &str {
        self.0.rsplit_once("/j:").expect("validated finite ref").0
    }
    pub fn agent_ref(&self) -> &str {
        self.parent_turn_ref()
            .rsplit_once("/t:")
            .expect("validated Turn ref")
            .0
    }
    pub fn is_node(&self) -> bool {
        self.0.contains("/n:")
    }
}

/// Exact destination Turn refs in the original owner's fixed timeline order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentTurns {
    pub agent: AgentRef,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN)))]
    pub after: Option<String>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 64)))]
    pub limit: u16,
    #[cfg_attr(feature = "schema", schemars(length(max = 64)))]
    pub turns: Vec<TurnRef>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN)))]
    pub next_cursor: Option<String>,
}

impl AgentTurns {
    fn validate(&self) -> Result<(), ValidationError> {
        validate_page(
            self.after.as_deref(),
            self.limit,
            self.turns.len(),
            self.next_cursor.as_deref(),
        )?;
        let mut seen = HashSet::with_capacity(self.turns.len());
        for turn in &self.turns {
            if turn.agent_ref() != self.agent.as_str() || !seen.insert(turn.turn_id()) {
                return Err(ValidationError("expected unique Turns of the listed Agent"));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_for(&self, request: &ListTurnsRequest) -> Result<(), ValidationError> {
        if self.agent != request.agent
            || self.after != request.cursor
            || self.limit != request.limit
        {
            return Err(ValidationError(
                "Agent Turn page differs from requested range",
            ));
        }
        Ok(())
    }
}

fn validate_page(
    after: Option<&str>,
    limit: u16,
    size: usize,
    next: Option<&str>,
) -> Result<(), ValidationError> {
    validate_page_request(after, limit)?;
    if size > usize::from(limit)
        || next.is_some_and(|cursor| !valid_cursor(cursor) || after == Some(cursor))
    {
        return Err(ValidationError("invalid Jobs page size or continuation"));
    }
    Ok(())
}

/// The two disjoint success shapes of jobs.list. The original children page retains its encoding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobListPage {
    Children(TurnChildren),
    Turns(AgentTurns),
}

impl JobListPage {
    pub(crate) fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Children(page) => page.validate(),
            Self::Turns(page) => page.validate(),
        }
    }
}

impl From<TurnChildren> for JobListPage {
    fn from(page: TurnChildren) -> Self {
        Self::Children(page)
    }
}

impl From<AgentTurns> for JobListPage {
    fn from(page: AgentTurns) -> Self {
        Self::Turns(page)
    }
}

/// Direct finite Job identities only. The opaque next cursor is the original
/// owner's fitted continuation; it conveys neither membership nor authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TurnChildren {
    pub turn: TurnRef,
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN))
    )]
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub after: Option<String>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 64)))]
    pub limit: u16,
    #[cfg_attr(feature = "schema", schemars(length(max = 64)))]
    pub children: Vec<FiniteRef>,
    /// Retired positions can advance the cursor even when no live child remains on this page.
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 512), regex(pattern = CURSOR_PATTERN))
    )]
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub next_cursor: Option<String>,
}

impl TurnChildren {
    pub(crate) fn validate(&self) -> Result<(), ValidationError> {
        validate_page(
            self.after.as_deref(),
            self.limit,
            self.children.len(),
            self.next_cursor.as_deref(),
        )?;
        let mut seen = HashSet::with_capacity(self.children.len());
        for child in &self.children {
            if child.parent_turn_ref() != self.turn.as_str()
                || child.is_node()
                || !seen.insert(child.as_str())
            {
                return Err(ValidationError(
                    "expected unique direct finite Jobs of the listed Turn",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_range(
        &self,
        turn: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<(), ValidationError> {
        if self.turn.as_str() != turn
            || self.after.as_deref() != after
            || usize::from(self.limit) != limit
        {
            return Err(ValidationError(
                "direct Turn child page differs from requested range",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Stream {
    Stdout,
    Stderr,
    Result,
}
impl Stream {
    fn view(self) -> JobView {
        match self {
            Self::Stdout => JobView::Stdout,
            Self::Stderr => JobView::Stderr,
            Self::Result => JobView::Result,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ProcessInputKind {
    Text,
    Eof,
}

/// Original accepted input. A Process success reports the inspected public
/// revision, not consumption by the child, and never echoes stdin. Agent queue
/// acceptance reuses the original Input submission; no fabricated Turn ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SendReceipt {
    AgentQueue {
        operation_key: OperationKey,
        target: AgentRef,
        submission: InputSubmission,
    },
    ProcessInput {
        operation_key: OperationKey,
        target: FiniteRef,
        input: ProcessInputKind,
        revision: DecimalU64,
    },
}

impl<T> crate::OperationReceipt<T> {
    fn validate_finite_outcome(
        &self,
        matches: impl FnOnce(&T, &crate::OperationRef) -> bool,
    ) -> Result<(), ValidationError> {
        use crate::Disposition;
        if self.execution_ref.is_some() || self.observation.is_some() {
            return Err(ValidationError(
                "finite control cannot allocate an execution or observation",
            ));
        }
        match (self.disposition, &self.value) {
            (Disposition::Applied, Some(value)) if matches(value, &self.operation_ref) => Ok(()),
            (Disposition::Failed | Disposition::Unknown, None) => Ok(()),
            _ => Err(ValidationError("invalid finite operation outcome")),
        }
    }
}

impl crate::OperationReceipt<SendReceipt> {
    pub(crate) fn validate_process_send(&self) -> Result<(), ValidationError> {
        self.validate_finite_outcome(|value, origin| {
            matches!(value, SendReceipt::ProcessInput { operation_key, target, revision, .. }
                if operation_key == &origin.operation_key
                    && target.agent_ref() == origin.origin_agent_ref.as_str()
                    && revision.get() > 0)
        })
    }

    pub(crate) fn validate_send_for(
        &self,
        request: &SendJobRequest,
        key: Option<&OperationKey>,
    ) -> Result<(), ValidationError> {
        let SendJobRequest::Process { target, input, rev } = request else {
            return Err(ValidationError("expected a Process input request"));
        };
        if Some(&self.operation_ref.operation_key) != key
            || self.operation_ref.origin_agent_ref.as_str() != target.agent_ref()
            || matches!(&self.value, Some(SendReceipt::ProcessInput { target: actual, input: kind, revision, .. })
                if actual != target || *kind != input.kind() || rev.is_some_and(|r| r.get() > revision.get()))
        {
            return Err(ValidationError(
                "Process input receipt differs from request",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AckBoundary {
    Through { stream: Stream, through: DecimalU64 },
    Finish {},
}

/// Exact Node. Through ACKs a previously delivered prefix; it creates no credit. Finish
/// acknowledges the consumer's enrolled terminal streams, including unread bytes. Both booleans
/// are factual `OutputAck` fields; neither proves physical descendant exit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AckReceipt {
    pub operation_key: OperationKey,
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::wire::schema::finite_node_ref")
    )]
    pub target: FiniteRef,
    pub boundary: AckBoundary,
    pub changed: bool,
    pub released: bool,
}

impl crate::OperationReceipt<AckReceipt> {
    pub(crate) fn validate_finite_ack(&self) -> Result<(), ValidationError> {
        self.validate_finite_outcome(|ack, origin| {
            ack.target.is_node()
                && ack.operation_key == origin.operation_key
                && ack.target.agent_ref() == origin.origin_agent_ref.as_str()
        })
    }

    pub(crate) fn validate_ack_for(
        &self,
        request: &AckNodeRequest,
        key: Option<&OperationKey>,
    ) -> Result<(), ValidationError> {
        if Some(&self.operation_ref.operation_key) != key
            || self.operation_ref.origin_agent_ref.as_str() != request.node.agent_ref()
            || self
                .value
                .as_ref()
                .is_some_and(|ack| ack.target != request.node || ack.boundary != request.boundary)
        {
            return Err(ValidationError("ACK receipt differs from request"));
        }
        Ok(())
    }
}

/// Same method/value discrimination as the public result envelope. This is a
/// declared payload subset, **not** an additional dispatch or discovery table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "value", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobPayload {
    #[serde(rename = "jobs.list")]
    List(TurnChildren),
    #[serde(rename = "jobs.read")]
    Read(StreamReadPage),
    #[serde(rename = "jobs.send")]
    Send(SendReceipt),
    #[serde(rename = "jobs.ack")]
    Ack(AckReceipt),
}

fn valid_cursor(c: &str) -> bool {
    !c.is_empty() && c.len() <= 512 && c.bytes().all(|b| b.is_ascii_graphic())
}

impl JobPayload {
    /// Bound the serialized body first, then correlate against the exact caller
    /// request. The owner (not this validation) proves visibility, ordering,
    /// cursor authenticity, delivery credit and keyed mutation custody.
    pub fn decode_for(
        bytes: &[u8],
        budget: usize,
        params: &JobParams<'_>,
        limits: JobLimits,
        key: Option<&OperationKey>,
    ) -> Result<Self, ValidationError> {
        if bytes.len() > budget.min(crate::MAX_RESPONSE_BYTES) {
            return Err(ValidationError("Jobs domain result exceeds wire budget"));
        }
        let result: Self = serde_json::from_slice(bytes)
            .map_err(|_| ValidationError("invalid Jobs domain result"))?;
        result.validate_for(params, limits, key)?;
        Ok(result)
    }

    pub fn validate_for(
        &self,
        params: &JobParams<'_>,
        limits: JobLimits,
        key: Option<&OperationKey>,
    ) -> Result<(), ValidationError> {
        limits.validate()?;
        params.method().validate_key(key)?;
        let mismatch = ValidationError("Jobs domain result differs from request or profile");
        match (self, *params) {
            (
                Self::List(page),
                JobParams::List {
                    reference: Some(target),
                    scope: None | Some(ListScope::Children),
                    cursor,
                    limit: Some(limit),
                },
            ) => {
                if limit > limits.list_items {
                    return Err(mismatch);
                }
                page.validate()?;
                page.validate_range(target, cursor, limit)?;
            }
            (
                Self::Read(page),
                JobParams::Read {
                    reference,
                    view: Some(view),
                    filter: None,
                    cursor: None,
                    offset: Some(Offset::Absolute(start)),
                    limit: Some(limit),
                    encoding,
                    wait_ms: 0,
                },
            ) => {
                if limit > limits.read_bytes || encoding != page.encoding() {
                    return Err(mismatch);
                }
                page.validate()?;
                page.validate_range(reference, view, start, limit)?;
            }
            (
                Self::Send(receipt),
                JobParams::Send {
                    reference,
                    rev,
                    mode,
                    input,
                },
            ) => {
                if rev == Some(0)
                    || matches!(input,JobInput::Text(s) if s.len()>crate::MAX_TEXT_BYTES)
                {
                    return Err(mismatch);
                }
                match (receipt, mode, input) {
                    (
                        SendReceipt::AgentQueue {
                            operation_key,
                            target,
                            submission,
                        },
                        SendMode::Queue,
                        JobInput::Text(_),
                    ) if Some(operation_key) == key && target.as_str() == reference => {
                        submission.validate()?
                    }
                    (
                        SendReceipt::ProcessInput {
                            operation_key,
                            target,
                            input: kind,
                            revision,
                        },
                        SendMode::Auto,
                        _,
                    ) if Some(operation_key) == key
                        && target.as_str() == reference
                        && revision.get() > 0
                        && rev.is_none_or(|r| revision.get() >= r)
                        && matches!(
                            (kind, input),
                            (ProcessInputKind::Text, JobInput::Text(_))
                                | (ProcessInputKind::Eof, JobInput::Eof)
                        ) => {}
                    _ => return Err(mismatch),
                }
            }
            (
                Self::Ack(ack),
                JobParams::Ack {
                    reference,
                    view,
                    offset,
                },
            ) if Some(&ack.operation_key) == key
                && ack.target.as_str() == reference
                && ack.target.is_node() =>
            {
                match ack.boundary {
                    AckBoundary::Through { stream, through }
                        if Some(stream.view()) == view && Some(through.get()) == offset => {}
                    AckBoundary::Finish {} if view.is_none() && offset.is_none() => {}
                    _ => return Err(mismatch),
                }
            }
            _ => return Err(mismatch),
        }
        Ok(())
    }
}
