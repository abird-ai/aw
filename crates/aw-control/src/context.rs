//! Compile-only Control projections for the Store's ContextFlow. `context.inspect` takes
//! `GetAgentRequest` and returns the authorized exact target head; it never reads prompt text.
//! Prepare retains a **plan**, not a generated summary. Apply consumes a previously admitted
//! **artifact**, not a plan. Neither method dispatches inference. The target's Agent revision
//! is NOT its ContextFlow branch revision. No caller-supplied Session, writer or provider grant.

use crate::{AgentRef, DecimalU64, GetAgentRequest, ValidationError};
use serde::{Deserialize, Serialize};

/// Bounded owner-issued context object reference, never permission to read the object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(!try_from, transparent))]
pub struct ContextRef(
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9._:-]+$"))
    )]
    String,
);
impl TryFrom<String> for ContextRef {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.is_empty()
            || s.len() > 128
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
        {
            return Err(ValidationError("invalid context object ID"));
        }
        Ok(Self(s))
    }
}
impl ContextRef {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ContextHead {
    pub agent_ref: AgentRef,
    pub head: ContextRef,
    /// Zero is valid on a new branch.
    pub revision: DecimalU64,
}
impl ContextHead {
    pub fn validate_for(&self, req: &GetAgentRequest) -> Result<(), ValidationError> {
        if self.agent_ref != req.agent_ref {
            return Err(ValidationError("wrong context inspection target"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ContextSelection {
    /// Exact standalone source heads; original source, audience and disclosure checks still apply.
    Import {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 16)))]
        sources: Vec<ContextHead>,
    },
    Compact {
        #[cfg_attr(feature = "schema", schemars(range(max = 256)))]
        keep_recent_turns: u16,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PrepareContextRequest {
    pub target: ContextHead,
    pub selection: ContextSelection,
    #[cfg_attr(feature = "schema", schemars(length(max = 4096)))]
    pub focus: String,
    #[cfg_attr(feature = "schema", schemars(range(min = 1024, max = 524288)))]
    pub max_input_bytes: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 65536)))]
    pub max_output_bytes: u32,
    /// Original plan ceiling, not a renewable transport timeout.
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 600)))]
    pub timeout_seconds: u16,
}
impl PrepareContextRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.focus.len() > 4096
            || !(1024..=524288).contains(&self.max_input_bytes)
            || !(1..=65536).contains(&self.max_output_bytes)
            || !(1..=600).contains(&self.timeout_seconds)
        {
            return Err(ValidationError("invalid context preparation bounds"));
        }
        match &self.selection {
            ContextSelection::Import { sources } if !(1..=16).contains(&sources.len()) => {
                Err(ValidationError("invalid context source count"))
            }
            ContextSelection::Compact { keep_recent_turns } if *keep_recent_turns > 256 => {
                Err(ValidationError("invalid context compaction scope"))
            }
            _ => Ok(()),
        }
    }
}

/// Immutable plan identity only; no evidence, generated text, or admission to apply it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PreparedContextPlan {
    pub target: ContextHead,
    pub plan_ref: ContextRef,
}
impl PreparedContextPlan {
    pub fn validate_for(&self, req: &PrepareContextRequest) -> Result<(), ValidationError> {
        req.validate()?;
        if self.target != req.target {
            return Err(ValidationError("prepared context differs from target head"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ApplyMode {
    Append,
    Compact,
    NextPrompt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApplyContextRequest {
    pub artifact_ref: ContextRef,
    pub target: ContextHead,
    pub mode: ApplyMode,
    /// Intent only, not a declassification or source/provider release.
    pub confirmed_disclosure: bool,
}
impl ApplyContextRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.confirmed_disclosure
            .then_some(())
            .ok_or(ValidationError(
                "context application requires disclosure confirmation",
            ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ContextAttachment {
    Node { node: ContextRef, reused: bool },
    Pending { pending_id: ContextRef },
}

/// Original application fact. A Pending capture has not run a Prompt. Reusing an existing
/// ancestor is not a new head change. Inspect keyed custody; never rebase a lost result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AppliedContext {
    pub artifact_ref: ContextRef,
    pub target: ContextHead,
    pub attachment: ContextAttachment,
}
impl AppliedContext {
    pub fn validate_for(&self, req: &ApplyContextRequest) -> Result<(), ValidationError> {
        req.validate()?;
        if self.artifact_ref != req.artifact_ref || self.target.agent_ref != req.target.agent_ref {
            return Err(ValidationError("context receipt differs from request"));
        }
        let valid = match (&self.attachment, req.mode) {
            (ContextAttachment::Pending { .. }, ApplyMode::NextPrompt)
            | (ContextAttachment::Node { reused: true, .. }, ApplyMode::Append) => {
                self.target == req.target
            }
            (
                ContextAttachment::Node {
                    node,
                    reused: false,
                },
                ApplyMode::Append | ApplyMode::Compact,
            ) => {
                *node == self.target.head
                    && *node != req.target.head
                    && req.target.revision.get().checked_add(1) == Some(self.target.revision.get())
            }
            _ => false,
        };
        valid.then_some(()).ok_or(ValidationError(
            "invalid context application head or disposition",
        ))
    }
}
