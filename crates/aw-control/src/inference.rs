//! Contract-only, read-only `inference.resolve` and `inference.capabilities` values.
//!
//! `ProviderAccounts` owns current selection and authority; the provider/executor owns any
//! immutable inference pin. Neither a Tool-capable adapter, an account grant revision nor
//! a pinned Provider component proves that a model alias denotes an immutable revision.
//! These DTOs register no method, probe no endpoint and confer no invocation authority.

use crate::{AgentRef, ValidationError};
use serde::{Deserialize, Deserializer, Serialize};

fn portable_binding_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:@".contains(&b))
}

fn model_label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}

// A null precondition is not an instruction to drop it.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Secret-free projection of the selected `InvocationIdentity`. Never an endpoint, credential,
/// payer, grant or provider configuration. Use only after the owner authorizes its disclosure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InferenceTargetRef {
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9._:@-]+$"))
    )]
    pub account_id: String,
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9._:@-]+$"))
    )]
    pub inference_executor: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 256)))]
    pub model: String,
}

impl InferenceTargetRef {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !portable_binding_id(&self.account_id)
            || !portable_binding_id(&self.inference_executor)
            || !model_label(&self.model)
        {
            return Err(ValidationError("invalid configured inference target"));
        }
        Ok(())
    }
}

/// Immutable identity asserted by the actual inference provider. `issuer` names its
/// revision namespace, not the native adapter or account. If the provider cannot identify
/// that namespace across deployments, it cannot supply an exact pin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InferenceRevision {
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 1, max = 128), regex(pattern = "^[A-Za-z0-9._:@-]+$"))
    )]
    pub issuer: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 256)))]
    pub revision: String,
}

impl InferenceRevision {
    fn validate(&self) -> Result<(), ValidationError> {
        if !portable_binding_id(&self.issuer) || !model_label(&self.revision) {
            return Err(ValidationError("invalid immutable inference pin"));
        }
        Ok(())
    }
}

/// Both reads inspect the requested Agent's already-selected target. `expected` narrows that
/// selection; it must never route the request to a different account, executor or model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InspectInferenceRequest {
    pub agent_ref: AgentRef,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "InferenceTargetRef"))]
    pub expected: Option<InferenceTargetRef>,
    /// Opaque provider-issued immutable identity for that destination; never an instruction
    /// to load a model. An owner unable to honor it must refuse, not return an alias instead.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "InferenceRevision"))]
    pub required_revision: Option<InferenceRevision>,
}

impl InspectInferenceRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if let Some(target) = &self.expected {
            target.validate()?;
        }
        if let Some(pin) = &self.required_revision {
            if self.expected.is_none() {
                return Err(ValidationError(
                    "an inference revision requires its exact expected target",
                ));
            }
            pin.validate()?;
        }
        Ok(())
    }
}

/// Known mutable alias vs insufficient revision evidence vs a provider-honored immutable pin.
/// Unsupported methods / unusable configured dependencies use the existing ControlError.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum InferenceResolution {
    AliasOnly {},
    Unknown {},
    Exact { pin: InferenceRevision },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResolvedInferenceTarget {
    pub agent_ref: AgentRef,
    pub target: InferenceTargetRef,
    pub resolution: InferenceResolution,
}

impl ResolvedInferenceTarget {
    /// Correlate the read, not proof of authorization or of provider attestation. Actual
    /// dispatch must recheck the owner's exact issuer/binding and journal the admitted identity.
    pub fn validate_for(&self, request: &InspectInferenceRequest) -> Result<(), ValidationError> {
        request.validate()?;
        self.target.validate()?;
        if self.agent_ref != request.agent_ref
            || request
                .expected
                .as_ref()
                .is_some_and(|expected| expected != &self.target)
        {
            return Err(ValidationError(
                "inference target differs from requested scope",
            ));
        }
        let actual = match &self.resolution {
            InferenceResolution::Exact { pin } => {
                pin.validate()?;
                Some(pin)
            }
            InferenceResolution::AliasOnly {} | InferenceResolution::Unknown {} => None,
        };
        if request
            .required_revision
            .as_ref()
            .is_some_and(|required| actual != Some(required))
        {
            return Err(ValidationError(
                "requested inference revision was not resolved",
            ));
        }
        Ok(())
    }
}

/// Authorized descriptive facts for this target, not a new budget or a model invocation.
/// Missing facts are unknown, not false/zero. True means a supported protocol, not that a
/// particular call will return tokens, retain a continuation or stop remote billing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InferenceCapabilities {
    pub resolved: ResolvedInferenceTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_tools: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_image_input: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_audio_input: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_video_input: Option<bool>,
    /// Resume only with the original receipt, compatible target and current authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_continuation: Option<bool>,
    /// Ability to request cancellation at the original executor, not local future drop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_remote_cancel: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_token_usage: Option<bool>,
    /// Reported context capacity; not actual usage or a reservation of that many tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 1_000_000_000)))]
    pub context_tokens: Option<u32>,
}

impl InferenceCapabilities {
    pub fn validate_for(&self, request: &InspectInferenceRequest) -> Result<(), ValidationError> {
        if self
            .context_tokens
            .is_some_and(|n| !(1..=1_000_000_000).contains(&n))
        {
            return Err(ValidationError(
                "context token capacity exceeds model catalog bounds",
            ));
        }
        self.resolved.validate_for(request)
    }
}
