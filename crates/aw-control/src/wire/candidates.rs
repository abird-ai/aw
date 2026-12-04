//! Durable candidate metadata. Preparation records a definition; it does not
//! establish executable availability, activate a binding or grant authority.
use super::{
    harness::validate_harness_name, values, AgentRef, DecimalU64, HarnessDefinition, HarnessDiff,
    HarnessRevisionRef, NormalizedHarness, TurnRef, ValidationError, MAX_COMPONENT_ID_BYTES,
    MAX_HARNESS_COMPONENTS, MAX_HARNESS_SETTINGS,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PrepareHarnessRequest {
    pub definition: HarnessDefinition,
}
impl PrepareHarnessRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.definition.validate()
    }
}

pub const MAX_HARNESS_LIST: u16 = 128;

/// List the caller's candidates from one Agent in the current Project.
/// Omitted scope selects the bound Agent. `after` is an exclusive digest,
/// not a snapshot, revision locator or capability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListHarnessesRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_agent_ref: Option<AgentRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(regex(pattern = DIGEST_PATTERN)))]
    pub after: Option<String>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_HARNESS_LIST)))]
    pub limit: u16,
}
impl ListHarnessesRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=MAX_HARNESS_LIST).contains(&self.limit) {
            return Err(ValidationError("invalid harness page limit"));
        }
        self.after.as_deref().map(digest).transpose()?;
        Ok(())
    }
}

/// Index metadata only. Fetch the exact revision for its name and definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessSummary {
    pub revision: HarnessRevisionRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = DIGEST_PATTERN)))]
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessPage {
    pub scope_agent_ref: AgentRef,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_HARNESS_LIST)))]
    pub candidates: Vec<HarnessSummary>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(feature = "schema", schemars(
        with = "super::schema::RequiredNullable<String>", regex(pattern = DIGEST_PATTERN)
    ))]
    pub next_after: Option<String>,
}
impl HarnessPage {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.candidates.len() > usize::from(MAX_HARNESS_LIST)
            || self
                .candidates
                .windows(2)
                .any(|pair| pair[0].digest >= pair[1].digest)
            || self
                .next_after
                .as_ref()
                .is_some_and(|after| self.candidates.last().map(|row| &row.digest) != Some(after))
        {
            return Err(ValidationError(
                "invalid harness page order or continuation",
            ));
        }
        let mut revisions = BTreeSet::new();
        for row in &self.candidates {
            digest(&row.digest)?;
            if !revisions.insert(&row.revision) {
                return Err(ValidationError("repeated harness revision"));
            }
        }
        Ok(())
    }

    pub fn validate_for(&self, request: &ListHarnessesRequest) -> Result<(), ValidationError> {
        self.validate()?;
        self.validate_range(request)
    }

    pub(super) fn validate_range(
        &self,
        request: &ListHarnessesRequest,
    ) -> Result<(), ValidationError> {
        request.validate()?;
        let limit = usize::from(request.limit);
        if request
            .scope_agent_ref
            .as_ref()
            .is_some_and(|scope| scope != &self.scope_agent_ref)
            || self.candidates.len() > limit
            || (self.next_after.is_some() && self.candidates.len() != limit)
            || request
                .after
                .as_ref()
                .zip(self.candidates.first())
                .is_some_and(|(after, row)| &row.digest <= after)
        {
            return Err(ValidationError(
                "harness page differs from requested scope or range",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetHarnessRequest {
    pub revision: HarnessRevisionRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ForkHarnessRequest {
    pub revision: HarnessRevisionRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
    pub proposed_name: Option<String>,
}
impl ForkHarnessRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.proposed_name
            .as_deref()
            .map(validate_harness_name)
            .transpose()
            .map(|_| ())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiffHarnessRequest {
    pub before: HarnessRevisionRef,
    pub after: HarnessRevisionRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetHarnessBindingRequest {
    pub agent_ref: AgentRef,
}

/// The Agent's exact selected revision, independently of active Turn state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessBinding {
    pub agent_ref: AgentRef,
    pub revision: HarnessRevisionRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = DIGEST_PATTERN)))]
    pub digest: String,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = super::schema::POSITIVE_DECIMAL)))]
    pub binding_revision: DecimalU64,
}
impl HarnessBinding {
    pub fn validate(&self) -> Result<(), ValidationError> {
        super::positive(self.binding_revision)?;
        digest(&self.digest)
    }
}

/// Native activation over an already adopted binding. The boundary is explicit;
/// hosts advertise execution only when they own an actual native installer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum HarnessActivationBoundary {
    NextTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ActivateHarnessRequest {
    pub agent_ref: AgentRef,
    pub revision: HarnessRevisionRef,
    pub expected_binding: DecimalU64,
    pub boundary: HarnessActivationBoundary,
}
impl ActivateHarnessRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        super::positive(self.expected_binding)?;
        self.expected_binding
            .get()
            .checked_add(1)
            .ok_or(ValidationError("harness binding revision exhausted"))?;
        Ok(())
    }
}

/// Original committed selection, not a claim of continued executable readiness.
/// A replay returns this receipt without reinstalling its historical selection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessActivationReceipt {
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::receipt_id_schema")
    )]
    pub request_id: String,
    pub binding: HarnessBinding,
}
impl HarnessActivationReceipt {
    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.request_id, 128)?;
        self.binding.validate()
    }

    pub fn validate_for(&self, request: &ActivateHarnessRequest) -> Result<(), ValidationError> {
        request.validate()?;
        self.validate()?;
        if self.binding.agent_ref != request.agent_ref
            || self.binding.revision != request.revision
            || self.binding.binding_revision.get() != request.expected_binding.get() + 1
        {
            return Err(ValidationError(
                "activation receipt differs from its request",
            ));
        }
        Ok(())
    }
}

/// Explicit null preserves legacy absence; it does not infer a revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessBindingLookup {
    pub agent_ref: AgentRef,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "super::schema::RequiredNullable<HarnessBinding>")
    )]
    pub binding: Option<HarnessBinding>,
}
impl HarnessBindingLookup {
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_binding_at(self.binding.as_ref(), self.agent_ref.as_str())
    }
}

/// The original local Turn's admitted binding. Null means no recorded selection,
/// including a missing Turn or a legacy run. Never inferred from the live Agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TurnHarnessLookup {
    pub execution_ref: TurnRef,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "super::schema::RequiredNullable<HarnessBinding>")
    )]
    pub binding: Option<HarnessBinding>,
}
impl TurnHarnessLookup {
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_binding_at(self.binding.as_ref(), self.execution_ref.agent_ref())
    }
}

fn validate_binding_at(
    binding: Option<&HarnessBinding>,
    agent_ref: &str,
) -> Result<(), ValidationError> {
    if let Some(binding) = binding {
        binding.validate()?;
        if binding.agent_ref.as_str() != agent_ref {
            return Err(ValidationError("harness binding differs from its Agent"));
        }
    }
    Ok(())
}

/// Presence records committed metadata in original keyed operation custody.
/// Transport uncertainty is represented by the control envelope, not a fabricated
/// candidate execution state. No readiness or activation claim is implied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessPrepareReceipt {
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::receipt_id_schema")
    )]
    pub request_id: String,
    pub revision: HarnessRevisionRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = DIGEST_PATTERN)))]
    pub digest: String,
    pub scope_agent_ref: AgentRef,
}
impl HarnessPrepareReceipt {
    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.request_id, 128)?;
        digest(&self.digest)
    }

    pub(super) fn validate_for(
        &self,
        request: &PrepareHarnessRequest,
    ) -> Result<(), ValidationError> {
        self.validate()?;
        if self.digest != request.definition.clone().normalize()?.digest()? {
            return Err(ValidationError(
                "prepared digest differs from requested definition",
            ));
        }
        Ok(())
    }
}

/// Current resolution against one frozen native installation. The receipt (including
/// revision and digest) is durable; readiness is not. Neither variant grants execution.
/// Existing v2 `harnesses.prepare` still returns only [`HarnessPrepareReceipt`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "readiness", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum PreparationSummary {
    Ready {
        receipt: HarnessPrepareReceipt,
    },
    Unavailable {
        receipt: HarnessPrepareReceipt,
        /// Absent exact pins, unique and in canonical ComponentRef order.
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_HARNESS_COMPONENTS), extend("uniqueItems" = true)))]
        missing: Vec<super::ComponentRef>,
    },
}

impl PreparationSummary {
    pub fn receipt(&self) -> &HarnessPrepareReceipt {
        match self {
            Self::Ready { receipt } | Self::Unavailable { receipt, .. } => receipt,
        }
    }
}

impl crate::OperationReceipt<PreparationSummary> {
    /// Check correlation and bounds against the original authorized key, receipt and graph.
    /// `Applied` describes metadata publication only. Neither `Ready` nor validated bytes
    /// prove live availability or yield an executable handle.
    pub fn validate_preparation_for(
        &self,
        operation: &crate::OperationRef,
        expected: &HarnessPrepareReceipt,
        candidate: &HarnessRevision,
    ) -> Result<(), ValidationError> {
        self.validate_for(operation)?;
        operation.validate_origin(&expected.scope_agent_ref)?;
        expected.validate()?;
        let summary = self
            .value
            .as_ref()
            .ok_or(ValidationError("missing preparation summary"))?;
        if self.disposition != crate::Disposition::Applied
            || self.execution_ref.is_some()
            || self.observation.is_some()
            || summary.receipt() != expected
            || expected.revision != candidate.revision
            || expected.digest != candidate.digest
            || expected.scope_agent_ref != candidate.scope_agent_ref
        {
            return Err(ValidationError("summary differs from original preparation"));
        }
        candidate.validate()?;
        if let PreparationSummary::Unavailable { missing, .. } = summary {
            if !(1..=MAX_HARNESS_COMPONENTS).contains(&missing.len())
                || missing.windows(2).any(|pair| pair[0] >= pair[1])
            {
                return Err(ValidationError("invalid missing harness pins"));
            }
            for pin in missing {
                if candidate
                    .definition
                    .components
                    .binary_search_by(|b| b.component.cmp(pin))
                    .is_err()
                {
                    return Err(ValidationError("missing pin outside prepared candidate"));
                }
            }
        }
        Ok(())
    }
}

/// Authorized immutable metadata. Exact references never carry read authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HarnessRevision {
    pub revision: HarnessRevisionRef,
    pub scope_agent_ref: AgentRef,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = DIGEST_PATTERN)))]
    pub digest: String,
    pub definition: HarnessDefinition,
}
impl HarnessRevision {
    pub fn validate(&self) -> Result<(), ValidationError> {
        digest(&self.digest)?;
        if normalized(&self.definition)?.digest()? != self.digest {
            return Err(ValidationError(
                "harness definition differs from its digest",
            ));
        }
        Ok(())
    }
}

/// Editable local authoring value; forking creates no persistent draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ForkHarnessResult {
    pub revision: HarnessRevisionRef,
    pub definition: HarnessDefinition,
}
impl ForkHarnessResult {
    pub fn validate(&self) -> Result<(), ValidationError> {
        normalized(&self.definition).map(|_| ())
    }

    pub(super) fn validate_for(&self, request: &ForkHarnessRequest) -> Result<(), ValidationError> {
        if self.revision != request.revision
            || request
                .proposed_name
                .as_ref()
                .is_some_and(|name| &self.definition.name != name)
        {
            return Err(ValidationError(
                "forked definition differs from requested revision or name",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiffHarnessResult {
    pub before: HarnessRevisionRef,
    pub after: HarnessRevisionRef,
    pub diff: HarnessDiff,
}
impl DiffHarnessResult {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.diff.validate()?;
        if self.before == self.after && !self.diff.is_empty() {
            return Err(ValidationError("identical harness revisions cannot differ"));
        }
        Ok(())
    }
}

impl HarnessDiff {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.fields.len() > 9
            || self.settings.len() > MAX_HARNESS_SETTINGS * 2
            || self.components.len() > MAX_HARNESS_COMPONENTS * 2
            || self
                .fields
                .iter()
                .enumerate()
                .any(|(index, field)| self.fields[..index].contains(field))
        {
            return Err(ValidationError(
                "harness diff exceeds bounds or repeats fields",
            ));
        }
        let mut settings = BTreeSet::new();
        for key in &self.settings {
            values::identifier(key, 64)?;
            if !settings.insert(key) {
                return Err(ValidationError("harness diff repeats a setting"));
            }
        }
        let mut components = BTreeSet::new();
        for component in &self.components {
            values::identifier(&component.owner, MAX_COMPONENT_ID_BYTES)?;
            values::identifier(&component.id, MAX_COMPONENT_ID_BYTES)?;
            if !components.insert((component.role, &component.owner, &component.id)) {
                return Err(ValidationError("harness diff repeats a component"));
            }
        }
        Ok(())
    }
}

#[cfg(feature = "schema")]
const DIGEST_PATTERN: &str = "^[0-9a-f]{64}$";

fn digest(value: &str) -> Result<(), ValidationError> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ValidationError("invalid harness digest"));
    }
    Ok(())
}

fn normalized(definition: &HarnessDefinition) -> Result<NormalizedHarness, ValidationError> {
    let normalized = definition.clone().normalize()?;
    if normalized.as_definition() != definition {
        return Err(ValidationError("harness result is not normalized"));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        decode_request, decode_response, Call, ComponentBinding, ComponentRef, ComponentRole,
        HarnessLimits, Method, OperationKey, OperationLookup, OperationView, Request, RequestId,
        Response, ResultValue,
    };

    fn definition() -> HarnessDefinition {
        let refs = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentRef {
            role,
            owner: "fixture".into(),
            id: "default".into(),
            revision: "native-v1".into(),
            contract_version: 1,
        });
        HarnessDefinition {
            definition_schema: 1,
            name: "candidate".into(),
            instructions: vec!["Preserve exact semantics.".into()],
            context: refs[0].clone(),
            strategy: refs[1].clone(),
            route: refs[2].clone(),
            toolset: refs[3].clone(),
            limits: HarnessLimits {
                max_model_rounds: 8,
                max_tool_calls: 16,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 4096,
            },
            settings: Default::default(),
            hooks: None,
            components: refs
                .into_iter()
                .map(|component| ComponentBinding {
                    component,
                    dependencies: vec![],
                })
                .collect(),
        }
    }

    #[test]
    fn discovery_checks_the_returned_scope_and_digest_range() {
        let scope = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let list = ListHarnessesRequest {
            scope_agent_ref: Some(scope.clone()),
            after: Some("1".repeat(64)),
            limit: 1,
        };
        let request = Request::new(
            RequestId::new("page").unwrap(),
            Call::HarnessesList(list),
            None,
        )
        .unwrap();
        let digest = "2".repeat(64);
        let mut page = HarnessPage {
            scope_agent_ref: scope.clone(),
            candidates: vec![HarnessSummary {
                revision: HarnessRevisionRef::new("hrev_original").unwrap(),
                digest: digest.clone(),
            }],
            next_after: Some(digest),
        };
        let accepts = |page: &HarnessPage| {
            Response::success(request.id.clone(), ResultValue::HarnessesList(page.clone()))
                .validate_for(&request)
                .is_ok()
        };
        assert!(accepts(&page));
        page.next_after = None; // A full last page is valid.
        assert!(accepts(&page));
        page.scope_agent_ref = AgentRef::new("/d:local/i:alice/p:repo/a:peer").unwrap();
        assert!(!accepts(&page));
        page.scope_agent_ref = scope;
        page.candidates[0].digest = "0".repeat(64);
        assert!(!accepts(&page));
        assert!(decode_request(
            br#"{"v":2,"id":"p","method":"harnesses.list","params":{"limit":129}}"#
        )
        .is_err());
    }

    #[test]
    fn candidate_contracts_preserve_exact_identity_and_local_fork_semantics() {
        let definition = definition().normalize().unwrap();
        let revision = HarnessRevisionRef::new("hrev_original").unwrap();
        let other = HarnessRevisionRef::new("hrev_other").unwrap();
        let key = OperationKey::new("prepare:one").unwrap();
        let request = Request::new(
            RequestId::new("prepare").unwrap(),
            Call::HarnessesPrepare(Box::new(PrepareHarnessRequest {
                definition: definition.as_definition().clone(),
            })),
            Some(key.clone()),
        )
        .unwrap();
        assert!(Method::HarnessesPrepare.is_mutating());
        assert!(Method::HarnessesPrepare.requires_operation_key());
        assert!(Request::new(request.id.clone(), request.call.clone(), None).is_err());
        assert_eq!(
            decode_request(&serde_json::to_vec(&request).unwrap()).unwrap(),
            request
        );
        let receipt = HarnessPrepareReceipt {
            request_id: "ho_original".into(),
            revision: revision.clone(),
            digest: definition.digest().unwrap(),
            scope_agent_ref: AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap(),
        };
        let response = Response::success(
            request.id.clone(),
            ResultValue::HarnessesPrepare(receipt.clone()),
        );
        response.validate_for(&request).unwrap();
        decode_response(&serde_json::to_vec(&response).unwrap())
            .unwrap()
            .validate_for(&request)
            .unwrap();
        let mut wrong = receipt.clone();
        wrong.digest = "0".repeat(64);
        assert!(
            Response::success(request.id.clone(), ResultValue::HarnessesPrepare(wrong))
                .validate_for(&request)
                .is_err()
        );

        let get = Request::new(
            RequestId::new("get").unwrap(),
            Call::HarnessesGet(GetHarnessRequest {
                revision: revision.clone(),
            }),
            None,
        )
        .unwrap();
        let candidate = HarnessRevision {
            revision: revision.clone(),
            scope_agent_ref: receipt.scope_agent_ref.clone(),
            digest: receipt.digest.clone(),
            definition: definition.as_definition().clone(),
        };
        Response::success(
            get.id.clone(),
            ResultValue::HarnessesGet(Box::new(candidate.clone())),
        )
        .validate_for(&get)
        .unwrap();
        let mut corrupted = candidate.clone();
        corrupted.definition.instructions.push("changed".into());
        assert!(corrupted.validate().is_err());
        let mut unordered = candidate.clone();
        unordered.definition.components.reverse();
        assert!(unordered.validate().is_err());
        let mut different = candidate;
        different.revision = other.clone();
        assert!(Response::success(
            get.id.clone(),
            ResultValue::HarnessesGet(Box::new(different))
        )
        .validate_for(&get)
        .is_err());

        let fork = Request::new(
            RequestId::new("fork").unwrap(),
            Call::HarnessesFork(ForkHarnessRequest {
                revision: revision.clone(),
                proposed_name: Some("my variant".into()),
            }),
            None,
        )
        .unwrap();
        let mut value = definition.as_definition().clone();
        value.name = "my variant".into();
        let forked = ForkHarnessResult {
            revision: revision.clone(),
            definition: value,
        };
        Response::success(
            fork.id.clone(),
            ResultValue::HarnessesFork(Box::new(forked.clone())),
        )
        .validate_for(&fork)
        .unwrap();
        let mut wrong = forked.clone();
        wrong.definition.name = "unexpected".into();
        assert!(
            Response::success(fork.id.clone(), ResultValue::HarnessesFork(Box::new(wrong)))
                .validate_for(&fork)
                .is_err()
        );
        assert!(!Method::HarnessesFork.is_mutating());
        assert!(ForkHarnessRequest {
            revision: revision.clone(),
            proposed_name: Some(" ".into())
        }
        .validate()
        .is_err());
        let diff = DiffHarnessResult {
            before: revision.clone(),
            after: other.clone(),
            diff: definition.diff(&forked.definition.normalize().unwrap()),
        };
        let diff_request = Request::new(
            RequestId::new("diff").unwrap(),
            Call::HarnessesDiff(DiffHarnessRequest {
                before: revision.clone(),
                after: other.clone(),
            }),
            None,
        )
        .unwrap();
        Response::success(
            diff_request.id.clone(),
            ResultValue::HarnessesDiff(diff.clone()),
        )
        .validate_for(&diff_request)
        .unwrap();
        let mut wrong = diff;
        wrong.after = revision.clone();
        assert!(wrong.validate().is_err());
        let mut duplicate = definition.diff(&definition);
        duplicate.settings = vec!["same".into(), "same".into()];
        assert!(duplicate.validate().is_err());

        let lookup = Request::new(
            RequestId::new("lookup").unwrap(),
            Call::OperationsGet(crate::GetOperationRequest {
                operation_key: key.clone(),
            }),
            None,
        )
        .unwrap();
        Response::success(
            lookup.id.clone(),
            ResultValue::OperationsGet(OperationLookup {
                operation_key: key,
                operation: Some(OperationView::HarnessesPrepare(receipt)),
            }),
        )
        .validate_for(&lookup)
        .unwrap();
        let agent_ref = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let binding_request = Request::new(
            RequestId::new("binding").unwrap(),
            Call::HarnessesBinding(GetHarnessBindingRequest {
                agent_ref: agent_ref.clone(),
            }),
            None,
        )
        .unwrap();
        assert!(!Method::HarnessesBinding.is_mutating());
        assert_eq!(
            decode_request(&serde_json::to_vec(&binding_request).unwrap()).unwrap(),
            binding_request
        );
        let mut binding_lookup = HarnessBindingLookup {
            agent_ref: agent_ref.clone(),
            binding: None,
        };
        let absent = serde_json::to_value(&binding_lookup).unwrap();
        assert_eq!(absent.get("binding"), Some(&serde_json::Value::Null));
        assert_eq!(
            serde_json::from_value::<HarnessBindingLookup>(absent.clone()).unwrap(),
            binding_lookup
        );
        let mut omitted = absent;
        omitted.as_object_mut().unwrap().remove("binding");
        assert!(serde_json::from_value::<HarnessBindingLookup>(omitted).is_err());
        Response::success(
            binding_request.id.clone(),
            ResultValue::HarnessesBinding(binding_lookup.clone()),
        )
        .validate_for(&binding_request)
        .unwrap();
        let mut binding = HarnessBinding {
            agent_ref: agent_ref.clone(),
            revision,
            digest: definition.digest().unwrap(),
            binding_revision: DecimalU64::new(u64::MAX),
        };
        let execution_ref = TurnRef::new(format!("{agent_ref}/t:1")).unwrap();
        let historical = Request::new(
            RequestId::new("history").unwrap(),
            Call::HarnessesForTurn(crate::GetJobRequest {
                execution_ref: execution_ref.clone(),
            }),
            None,
        )
        .unwrap();
        let accepts = |turn: TurnRef, binding: &HarnessBinding| {
            Response::success(
                historical.id.clone(),
                ResultValue::HarnessesForTurn(TurnHarnessLookup {
                    execution_ref: turn,
                    binding: Some(binding.clone()),
                }),
            )
            .validate_for(&historical)
            .is_ok()
        };
        assert!(accepts(execution_ref.clone(), &binding));
        assert!(!accepts(
            TurnRef::new(format!("{agent_ref}/t:2")).unwrap(),
            &binding
        ));
        let other_agent = HarnessBinding {
            agent_ref: AgentRef::new("/d:local/i:alice/p:repo/a:other").unwrap(),
            ..binding.clone()
        };
        assert!(!accepts(execution_ref, &other_agent));
        binding_lookup.binding = Some(binding.clone());
        let bound = Response::success(
            binding_request.id.clone(),
            ResultValue::HarnessesBinding(binding_lookup.clone()),
        );
        decode_response(&serde_json::to_vec(&bound).unwrap())
            .unwrap()
            .validate_for(&binding_request)
            .unwrap();
        binding.binding_revision = DecimalU64::new(0);
        assert!(binding.validate().is_err());
        binding.binding_revision = DecimalU64::new(1);
        binding.digest = "INVALID".into();
        assert!(binding.validate().is_err());
        binding_lookup.agent_ref = AgentRef::new("/d:local/i:alice/p:repo/a:other").unwrap();
        assert!(binding_lookup.validate().is_err());
        binding_lookup.binding.as_mut().unwrap().agent_ref = binding_lookup.agent_ref.clone();
        binding_lookup.validate().unwrap();
        assert!(Response::success(
            binding_request.id.clone(),
            ResultValue::HarnessesBinding(binding_lookup),
        )
        .validate_for(&binding_request)
        .is_err());
        let activation = ActivateHarnessRequest {
            agent_ref: agent_ref.clone(),
            revision: HarnessRevisionRef::new("hrev_activated").unwrap(),
            expected_binding: DecimalU64::new(1),
            boundary: HarnessActivationBoundary::NextTurn,
        };
        activation.validate().unwrap();
        let encoded = serde_json::to_value(&activation).unwrap();
        assert_eq!(
            serde_json::from_value::<ActivateHarnessRequest>(encoded.clone()).unwrap(),
            activation
        );
        let mut unsupported = encoded.clone();
        unsupported["boundary"] = serde_json::json!("immediate");
        assert!(serde_json::from_value::<ActivateHarnessRequest>(unsupported).is_err());
        let mut omitted = encoded;
        omitted.as_object_mut().unwrap().remove("expected_binding");
        assert!(serde_json::from_value::<ActivateHarnessRequest>(omitted).is_err());
        let mut exhausted = activation.clone();
        exhausted.expected_binding = DecimalU64::new(u64::MAX);
        assert!(exhausted.validate().is_err());
        exhausted.expected_binding = DecimalU64::new(0);
        assert!(exhausted.validate().is_err());
        let activated = HarnessActivationReceipt {
            request_id: "ho_activation".into(),
            binding: HarnessBinding {
                agent_ref: agent_ref.clone(),
                revision: activation.revision.clone(),
                digest: definition.digest().unwrap(),
                binding_revision: DecimalU64::new(2),
            },
        };
        activated.validate_for(&activation).unwrap();
        let mut stale = activation.clone();
        stale.expected_binding = DecimalU64::new(2);
        assert!(activated.validate_for(&stale).is_err());
        let activation_key = OperationKey::new("activate:one").unwrap();
        assert!(Method::HarnessesActivate.is_mutating());
        assert!(Method::HarnessesActivate.requires_operation_key());
        assert!(!crate::SystemDescription::baseline(agent_ref.clone())
            .capabilities
            .supports(Method::HarnessesActivate));
        assert!(Request::new(
            RequestId::new("activation").unwrap(),
            Call::HarnessesActivate(activation.clone()),
            None
        )
        .is_err());
        let activation_request = Request::new(
            RequestId::new("activation").unwrap(),
            Call::HarnessesActivate(activation.clone()),
            Some(activation_key.clone()),
        )
        .unwrap();
        assert_eq!(
            decode_request(&serde_json::to_vec(&activation_request).unwrap()).unwrap(),
            activation_request
        );
        let activation_response = Response::success(
            activation_request.id.clone(),
            ResultValue::HarnessesActivate(activated.clone()),
        );
        decode_response(&serde_json::to_vec(&activation_response).unwrap())
            .unwrap()
            .validate_for(&activation_request)
            .unwrap();
        let mut wrong_activation = activated.clone();
        wrong_activation.binding.revision = HarnessRevisionRef::new("hrev_other").unwrap();
        assert!(Response::success(
            activation_request.id.clone(),
            ResultValue::HarnessesActivate(wrong_activation)
        )
        .validate_for(&activation_request)
        .is_err());
        let activation_lookup = Request::new(
            RequestId::new("activation-lookup").unwrap(),
            Call::OperationsGet(crate::GetOperationRequest {
                operation_key: activation_key.clone(),
            }),
            None,
        )
        .unwrap();
        let recovered = Response::success(
            activation_lookup.id.clone(),
            ResultValue::OperationsGet(OperationLookup {
                operation_key: activation_key,
                operation: Some(OperationView::HarnessesActivate(activated)),
            }),
        );
        decode_response(&serde_json::to_vec(&recovered).unwrap())
            .unwrap()
            .validate_for(&activation_lookup)
            .unwrap();

        #[cfg(feature = "schema")]
        {
            let schema = Method::HarnessesBinding.params_schema();
            assert_eq!(schema["required"], serde_json::json!(["agent_ref"]));
        }
        for method in [
            Method::HarnessesList,
            Method::HarnessesGet,
            Method::HarnessesFork,
            Method::HarnessesDiff,
            Method::HarnessesBinding,
        ] {
            assert!(!method.requires_operation_key());
            #[cfg(feature = "schema")]
            assert_eq!(method.params_schema()["additionalProperties"], false);
        }
        let extra = br#"{"v":2,"id":"get","method":"harnesses.get","params":{"revision":"hrev_original","authority":"owner"}}"#;
        assert!(decode_request(extra).is_err());
    }
}
