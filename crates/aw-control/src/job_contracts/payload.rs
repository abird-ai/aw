//! Structured Jobs result profiles. Produce these
//! only from **final authorized owner facts**, never from compact ToolOutput text,
//! an unfinished Store draft, or by repeating a read/write after a lost reply.
//! Unsupported selectors and committed-but-unavailable/unknown outcomes are not
//! empty successes. Existing exact-Turn get/cancel keep their original v2 results.
//!
//! List: direct children of one canonical Turn, explicit limit ≤64. Read: one
//! named stream on a canonical Process root or finite Node, explicit absolute offset and limit ≤16 KiB,
//! immediate UTF-8 text only. Agent send: queue text; finite send: auto stdin/EOF.
//! ACK: named-stream Through or all-stream Finish on one canonical Node.

mod request;
pub use request::*;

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
        let limit = usize::from(self.limit);
        if !(1..=MAX_CHILDREN).contains(&limit)
            || self.children.len() > limit
            || self
                .after
                .as_deref()
                .is_some_and(|cursor| !valid_cursor(cursor))
            || self
                .next_cursor
                .as_deref()
                .is_some_and(|next| !valid_cursor(next) || self.after.as_deref() == Some(next))
        {
            return Err(ValidationError("invalid direct Turn child page"));
        }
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

/// Named stream of a single Process or finite Node. One immediate absolute, UTF-8-exact
/// page, not a lossy rendering. `offset + text.len()` is its raw exclusive end.
/// No more currently retained bytes need not mean the writer has finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StreamPage {
    pub target: FiniteRef,
    pub stream: Stream,
    pub offset: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 16384)))]
    pub limit: u16,
    #[cfg_attr(feature = "schema", schemars(length(max = 16384)))]
    pub text: String,
    pub next_offset: Option<DecimalU64>,
    pub retained_bytes: DecimalU64,
    pub total_bytes: DecimalU64,
    pub truncated: bool,
    pub writer_finished: bool,
}

impl StreamPage {
    pub(crate) fn validate(&self) -> Result<(), ValidationError> {
        let limit = usize::from(self.limit);
        let invalid = ValidationError("invalid finite stream page");
        let end = self
            .offset
            .get()
            .checked_add(self.text.len() as u64)
            .ok_or(invalid)?;
        let retained = self.retained_bytes.get();
        if !(1..=MAX_STREAM_BYTES).contains(&limit)
            || self.text.len() > limit
            || end > retained
            || retained > self.total_bytes.get()
            || (!self.truncated && self.retained_bytes != self.total_bytes)
            || self.next_offset.map(DecimalU64::get) != (end < retained).then_some(end)
            || (self.next_offset.is_some() && self.text.is_empty())
        {
            return Err(invalid);
        }
        Ok(())
    }

    fn validate_range(
        &self,
        target: &str,
        view: JobView,
        offset: u64,
        limit: usize,
    ) -> Result<(), ValidationError> {
        if self.target.as_str() != target
            || self.stream.view() != view
            || self.offset.get() != offset
            || usize::from(self.limit) != limit
        {
            return Err(ValidationError(
                "finite stream page differs from requested range",
            ));
        }
        Ok(())
    }

    /// Validate the exact returned bytes and their binding to the requested stream range.
    pub fn validate_for(&self, request: &ReadStreamRequest) -> Result<(), ValidationError> {
        self.validate()?;
        self.validate_range(
            request.target.as_str(),
            request.view.view(),
            request.offset.get(),
            usize::from(request.limit),
        )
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
    Read(StreamPage),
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
                    encoding: Encoding::Text,
                    wait_ms: 0,
                },
            ) => {
                if limit > limits.read_bytes {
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
