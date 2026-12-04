//! Contract-only projections for `sandboxes.get` and `checkpoints.get/create/restore`.
//! No v2 method is installed. Existing `sandboxes.list` is unchanged.
//!
//! Store owns snapshot disclosure, history sealing, construction and replay. `get` is a read;
//! create/restore need the envelope's semantic operation key, never a new key on disconnect.
//! Neither the key nor a checkpoint ID grants access. The source-free construction profile
//! below does not select drivers, source grants, a physical layout or a worker.

use crate::{AgentRef, ProjectRef, SandboxRef, SandboxSummary, ValidationError};
use serde::{Deserialize, Serialize};

/// Exact logical Sandbox metadata, the same redaction as `sandboxes.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetSandboxRequest {
    #[serde(rename = "ref")]
    pub sandbox_ref: SandboxRef,
}
impl GetSandboxRequest {
    pub fn validate_for(&self, project: &ProjectRef) -> Result<(), ValidationError> {
        if self.sandbox_ref.project_ref() != project.as_str() {
            return Err(ValidationError("Sandbox outside the bound Project"));
        }
        Ok(())
    }
}
impl SandboxSummary {
    pub fn validate_get(
        &self,
        req: &GetSandboxRequest,
        project: &ProjectRef,
    ) -> Result<(), ValidationError> {
        req.validate_for(project)?;
        if self.sandbox_ref != req.sandbox_ref {
            return Err(ValidationError("wrong Sandbox metadata target"));
        }
        self.validate_in(project)
    }
}

/// Opaque Store ID, not an artifact locator. Do not infer authority from its spelling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(!try_from, transparent))]
pub struct CheckpointId(
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9._:-]+$"))
    )]
    String,
);

impl TryFrom<String> for CheckpointId {
    type Error = ValidationError;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
        {
            return Err(ValidationError("invalid checkpoint ID"));
        }
        Ok(Self(id))
    }
}

impl CheckpointId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Exact selector for get. For restore, this narrow profile requests a new private,
/// taskless Agent in the bound Project using the host's explicitly selected empty baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CheckpointRequest {
    pub id: CheckpointId,
}

/// A history-only request and an empty Auto request have different owner fingerprints.
/// Auto must refuse if any required source would need capture; no fallback to None.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EmptyCapture {
    None,
    AutoAllRequired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateCheckpointRequest {
    pub agent_ref: AgentRef,
    pub sources: EmptyCapture,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 2048)))]
    pub note: Option<String>,
}

impl CreateCheckpointRequest {
    /// Structural check only. Store must also authorize the caller at the original effect.
    pub fn validate_for(&self, project: &ProjectRef) -> Result<(), ValidationError> {
        if self.agent_ref.project_ref() != project.as_str() {
            return Err(ValidationError(
                "checkpoint source outside the bound Project",
            ));
        }
        if self.note.as_deref().is_some_and(|s| {
            s.trim().is_empty() || s.len() > 2048 || s.chars().any(char::is_control)
        }) {
            return Err(ValidationError("invalid checkpoint note"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SourceCoverage {
    None,
    AutoAllRequired,
    Selected,
}

impl From<EmptyCapture> for SourceCoverage {
    fn from(value: EmptyCapture) -> Self {
        match value {
            EmptyCapture::None => Self::None,
            EmptyCapture::AutoAllRequired => Self::AutoAllRequired,
        }
    }
}

/// The Store does not load released sources from a retired tombstone. Never project
/// that as a live source count of zero, or infer availability from a live count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "lifecycle", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum CheckpointState {
    Live {
        #[cfg_attr(feature = "schema", schemars(range(max = 1024)))]
        source_count: u16,
    },
    Retired {},
}

/// Redacted metadata returned by get and source-free create (including authorized replay).
/// No note, HistoryBase, anchor, source identity or backing location.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CheckpointSummary {
    pub id: CheckpointId,
    pub source_agent_ref: AgentRef,
    pub source_coverage: SourceCoverage,
    pub state: CheckpointState,
}

impl CheckpointSummary {
    fn validate(&self) -> Result<(), ValidationError> {
        if let CheckpointState::Live { source_count } = self.state {
            if source_count > 1024
                || (self.source_coverage == SourceCoverage::None && source_count != 0)
                || (self.source_coverage == SourceCoverage::Selected && source_count == 0)
            {
                return Err(ValidationError("invalid live checkpoint source count"));
            }
        }
        Ok(())
    }

    pub fn validate_get(
        &self,
        request: &CheckpointRequest,
        project: &ProjectRef,
    ) -> Result<(), ValidationError> {
        if self.id != request.id || self.source_agent_ref.project_ref() != project.as_str() {
            return Err(ValidationError(
                "checkpoint metadata differs from requested scope",
            ));
        }
        self.validate()
    }

    pub fn validate_create(
        &self,
        request: &CreateCheckpointRequest,
        project: &ProjectRef,
    ) -> Result<(), ValidationError> {
        request.validate_for(project)?;
        if self.source_agent_ref != request.agent_ref
            || self.source_coverage != request.sources.into()
            || matches!(self.state, CheckpointState::Live {source_count} if source_count != 0)
        {
            return Err(ValidationError(
                "checkpoint differs from requested empty capture",
            ));
        }
        self.validate()
    }
}

/// Original published Agent/Sandbox identities, not proof of activation or source readiness.
/// Replay may return these even after the checkpoint or empty baseline is no longer usable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RestoredCheckpoint {
    pub id: CheckpointId,
    pub agent_ref: AgentRef,
    pub sandbox_ref: SandboxRef,
    pub source_coverage: EmptyCapture,
}

impl RestoredCheckpoint {
    pub fn validate_for(
        &self,
        request: &CheckpointRequest,
        project: &ProjectRef,
    ) -> Result<(), ValidationError> {
        if self.id != request.id
            || self.agent_ref.project_ref() != project.as_str()
            || self.sandbox_ref.project_ref() != project.as_str()
        {
            return Err(ValidationError(
                "checkpoint restore differs from requested scope",
            ));
        }
        Ok(())
    }
}
