//! Transport-neutral bounded pipeline definitions and deterministic step logic.
//!
//! This crate has deliberately no provider, tool, store, filesystem, network or
//! authentication authority. Hosts own all external effects and must persist
//! intent before invoking them.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use thiserror::Error;

pub const MAX_PIPELINE_STEPS: usize = 32;
pub const MAX_PIPELINE_TEXT_BYTES: usize = 128 * 1024;
pub const MAX_STEP_LABEL_BYTES: usize = 64;
pub const MAX_APPROVAL_MESSAGE_BYTES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineDefinition {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub limits: PipelineLimits,
    pub steps: Vec<PipelineStep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineLimits {
    pub max_steps: u16,
    pub max_agent_steps: u16,
    pub max_wall_seconds: u32,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
}

impl Default for PipelineLimits {
    fn default() -> Self {
        Self {
            max_steps: 16,
            max_agent_steps: 4,
            max_wall_seconds: 900,
            max_input_bytes: MAX_PIPELINE_TEXT_BYTES as u32,
            max_output_bytes: MAX_PIPELINE_TEXT_BYTES as u32,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PipelineStep {
    Check {
        id: String,
        check: CheckSpec,
    },
    Transform {
        id: String,
        transform: TransformSpec,
    },
    Approval {
        id: String,
        message: String,
    },
    Agent {
        id: String,
        role: String,
    },
    Emit {
        id: String,
    },
}

impl PipelineStep {
    pub fn id(&self) -> &str {
        match self {
            Self::Check { id, .. }
            | Self::Transform { id, .. }
            | Self::Approval { id, .. }
            | Self::Agent { id, .. }
            | Self::Emit { id } => id,
        }
    }

    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Check { .. } => "check",
            Self::Transform { .. } => "transform",
            Self::Approval { .. } => "approval",
            Self::Agent { .. } => "agent",
            Self::Emit { .. } => "emit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "builtin", rename_all = "snake_case", deny_unknown_fields)]
pub enum CheckSpec {
    NonEmpty,
    MaxBytes { max: u32 },
    Contains { needle: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "builtin", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransformSpec {
    Trim,
    Prefix { text: String },
    Suffix { text: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepDisposition {
    Deterministic,
    Approval,
    ExternalAgent,
    Emit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeterministicReceipt {
    pub step_id: String,
    pub kind: String,
    pub input_sha256: String,
    pub output_sha256: String,
    pub changed: bool,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PipelineError {
    #[error("pipeline definition is invalid: {0}")]
    Definition(&'static str),
    #[error("pipeline text exceeds configured bound")]
    TextLimit,
    #[error("deterministic check failed")]
    CheckFailed,
}

pub type Result<T> = std::result::Result<T, PipelineError>;

pub fn validate_definition(definition: &PipelineDefinition) -> Result<()> {
    if definition.name.trim().is_empty() || definition.name.len() > 128 {
        return Err(PipelineError::Definition(
            "name requires 1..128 UTF-8 bytes",
        ));
    }
    if definition.description.len() > 4096 {
        return Err(PipelineError::Definition("description exceeds 4096 bytes"));
    }
    let limits = &definition.limits;
    if limits.max_steps == 0
        || limits.max_steps as usize > MAX_PIPELINE_STEPS
        || limits.max_agent_steps > limits.max_steps
        || limits.max_wall_seconds == 0
        || limits.max_wall_seconds > 86_400
        || limits.max_input_bytes == 0
        || limits.max_input_bytes as usize > MAX_PIPELINE_TEXT_BYTES
        || limits.max_output_bytes == 0
        || limits.max_output_bytes as usize > MAX_PIPELINE_TEXT_BYTES
    {
        return Err(PipelineError::Definition("invalid pipeline limits"));
    }
    if definition.steps.is_empty()
        || definition.steps.len() > limits.max_steps as usize
        || definition.steps.len() > MAX_PIPELINE_STEPS
    {
        return Err(PipelineError::Definition(
            "step count exceeds configured bound",
        ));
    }
    let mut ids = BTreeSet::new();
    let mut agent_steps = 0u16;
    let mut emit_count = 0usize;
    for (index, step) in definition.steps.iter().enumerate() {
        let id = step.id();
        if id.is_empty()
            || id.len() > MAX_STEP_LABEL_BYTES
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
            || !ids.insert(id.to_owned())
        {
            return Err(PipelineError::Definition(
                "step IDs must be unique bounded tokens",
            ));
        }
        match step {
            PipelineStep::Check { check, .. } => validate_check(check)?,
            PipelineStep::Transform { transform, .. } => validate_transform(transform)?,
            PipelineStep::Approval { message, .. } => {
                if message.trim().is_empty() || message.len() > MAX_APPROVAL_MESSAGE_BYTES {
                    return Err(PipelineError::Definition("approval message is invalid"));
                }
            }
            PipelineStep::Agent { role, .. } => {
                agent_steps = agent_steps.saturating_add(1);
                if role.trim().is_empty()
                    || role.len() > MAX_STEP_LABEL_BYTES
                    || !role
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
                {
                    return Err(PipelineError::Definition("agent role is invalid"));
                }
            }
            PipelineStep::Emit { .. } => {
                emit_count += 1;
                if index + 1 != definition.steps.len() {
                    return Err(PipelineError::Definition("emit must be the final step"));
                }
            }
        }
    }
    if agent_steps > limits.max_agent_steps {
        return Err(PipelineError::Definition(
            "agent step count exceeds configured bound",
        ));
    }
    if emit_count > 1 {
        return Err(PipelineError::Definition(
            "only one final emit step is permitted",
        ));
    }
    Ok(())
}

fn validate_check(check: &CheckSpec) -> Result<()> {
    match check {
        CheckSpec::NonEmpty => Ok(()),
        CheckSpec::MaxBytes { max } => {
            if *max == 0 || *max as usize > MAX_PIPELINE_TEXT_BYTES {
                Err(PipelineError::Definition("check max_bytes is invalid"))
            } else {
                Ok(())
            }
        }
        CheckSpec::Contains { needle } => {
            if needle.is_empty() || needle.len() > 4096 {
                Err(PipelineError::Definition("check needle is invalid"))
            } else {
                Ok(())
            }
        }
    }
}

fn validate_transform(transform: &TransformSpec) -> Result<()> {
    match transform {
        TransformSpec::Trim => Ok(()),
        TransformSpec::Prefix { text } | TransformSpec::Suffix { text } => {
            if text.len() > 16 * 1024 {
                Err(PipelineError::Definition("transform literal is too large"))
            } else {
                Ok(())
            }
        }
    }
}

pub fn definition_sha256(definition: &PipelineDefinition) -> Result<String> {
    validate_definition(definition)?;
    let encoded = serde_json::to_vec(definition)
        .map_err(|_| PipelineError::Definition("definition encoding failed"))?;
    Ok(sha256_bytes(&encoded))
}

pub fn text_sha256(value: &str) -> String {
    sha256_bytes(value.as_bytes())
}

fn sha256_bytes(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

pub fn disposition(step: &PipelineStep) -> StepDisposition {
    match step {
        PipelineStep::Check { .. } | PipelineStep::Transform { .. } => {
            StepDisposition::Deterministic
        }
        PipelineStep::Approval { .. } => StepDisposition::Approval,
        PipelineStep::Agent { .. } => StepDisposition::ExternalAgent,
        PipelineStep::Emit { .. } => StepDisposition::Emit,
    }
}

pub fn apply_deterministic(
    step: &PipelineStep,
    input: &str,
    output_limit: usize,
) -> Result<(String, DeterministicReceipt)> {
    if input.len() > MAX_PIPELINE_TEXT_BYTES
        || output_limit == 0
        || output_limit > MAX_PIPELINE_TEXT_BYTES
    {
        return Err(PipelineError::TextLimit);
    }
    let input_digest = text_sha256(input);
    let output = match step {
        PipelineStep::Check { check, .. } => {
            let allowed = match check {
                CheckSpec::NonEmpty => !input.trim().is_empty(),
                CheckSpec::MaxBytes { max } => input.len() <= *max as usize,
                CheckSpec::Contains { needle } => input.contains(needle),
            };
            if !allowed {
                return Err(PipelineError::CheckFailed);
            }
            input.to_owned()
        }
        PipelineStep::Transform { transform, .. } => match transform {
            TransformSpec::Trim => input.trim().to_owned(),
            TransformSpec::Prefix { text } => format!("{text}{input}"),
            TransformSpec::Suffix { text } => format!("{input}{text}"),
        },
        _ => return Err(PipelineError::Definition("step is not deterministic")),
    };
    if output.len() > output_limit || output.len() > MAX_PIPELINE_TEXT_BYTES {
        return Err(PipelineError::TextLimit);
    }
    let receipt = DeterministicReceipt {
        step_id: step.id().to_owned(),
        kind: step.kind_name().to_owned(),
        input_sha256: input_digest,
        output_sha256: text_sha256(&output),
        changed: output != input,
    };
    Ok((output, receipt))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> PipelineDefinition {
        PipelineDefinition {
            name: "review".into(),
            description: String::new(),
            limits: PipelineLimits::default(),
            steps: vec![
                PipelineStep::Check {
                    id: "nonempty".into(),
                    check: CheckSpec::NonEmpty,
                },
                PipelineStep::Transform {
                    id: "trim".into(),
                    transform: TransformSpec::Trim,
                },
                PipelineStep::Approval {
                    id: "approve".into(),
                    message: "Continue?".into(),
                },
                PipelineStep::Agent {
                    id: "agent".into(),
                    role: "main".into(),
                },
                PipelineStep::Emit { id: "emit".into() },
            ],
        }
    }

    #[test]
    fn bounded_linear_definition_is_valid() {
        validate_definition(&definition()).unwrap();
    }

    #[test]
    fn duplicate_step_ids_fail_closed() {
        let mut def = definition();
        def.steps[1] = PipelineStep::Transform {
            id: "nonempty".into(),
            transform: TransformSpec::Trim,
        };
        assert!(matches!(
            validate_definition(&def),
            Err(PipelineError::Definition(_))
        ));
    }

    #[test]
    fn emit_must_be_last() {
        let mut def = definition();
        def.steps.swap(3, 4);
        assert!(matches!(
            validate_definition(&def),
            Err(PipelineError::Definition(_))
        ));
    }

    #[test]
    fn deterministic_transform_has_exact_digests() {
        let step = PipelineStep::Transform {
            id: "trim".into(),
            transform: TransformSpec::Trim,
        };
        let (out, receipt) = apply_deterministic(&step, "  hi 🙂  ", 1024).unwrap();
        assert_eq!(out, "hi 🙂");
        assert_eq!(receipt.input_sha256, text_sha256("  hi 🙂  "));
        assert_eq!(receipt.output_sha256, text_sha256("hi 🙂"));
        assert!(receipt.changed);
    }

    #[test]
    fn failed_check_does_not_transform_or_emit() {
        let step = PipelineStep::Check {
            id: "contains".into(),
            check: CheckSpec::Contains {
                needle: "ok".into(),
            },
        };
        assert_eq!(
            apply_deterministic(&step, "no", 1024),
            Err(PipelineError::CheckFailed)
        );
    }

    #[test]
    fn definition_digest_changes_with_step_semantics() {
        let a = definition();
        let mut b = a.clone();
        if let PipelineStep::Approval { message, .. } = &mut b.steps[2] {
            *message = "Different".into();
        }
        assert_ne!(
            definition_sha256(&a).unwrap(),
            definition_sha256(&b).unwrap()
        );
    }
}
