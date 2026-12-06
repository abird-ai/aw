//! Contract-only paired comparison profile. No method, scheduler, receipt ledger,
//! executable judge or release authority. The experiment owner authorizes the
//! cases, both revisions, report and immutable initial evidence. Both arms and
//! scoring share one budget; advancing a snapshot does not create a new trial.

use crate::{
    AgentRef, ComponentRef, ComponentRole, DecimalU64, HarnessBinding, HarnessLimits,
    HarnessRevisionRef, OperationKey, PrincipalRef, TurnRef, ValidationError,
};
use serde::{Deserialize, Serialize};

/// SHA-256 of owner-defined immutable content. It never authorizes a read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(!try_from, transparent))]
pub struct Digest(
    #[cfg_attr(feature = "schema", schemars(regex(pattern = "^[0-9a-f]{64}$")))] String,
);
impl Digest {
    /// Borrow the validated lowercase hexadecimal representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for Digest {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(ValidationError("invalid immutable evidence digest"));
        }
        Ok(Self(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Partition {
    Development,
    Validation,
    HeldOut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CaseSetRef {
    pub digest: Digest,
    pub partition: Partition,
}

/// A policy is selected independently of candidate code. The digest identifies
/// its immutable version including permitted edits, ceilings and evidence rules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PolicyRef {
    pub owner: PrincipalRef,
    pub digest: Digest,
}

/// Profile 1: one bounded basis-point score per complete released answer;
/// partial, failed and uncertain trials have no score, never an invented zero.
/// Only immutable initial evidence and isolated trial-local mutable state. No
/// live filesystem effects, scoring model, continuation or production state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentSpec {
    pub baseline: HarnessBinding,
    pub candidate: HarnessRevisionRef,
    pub cases: CaseSetRef,
    pub evaluator: ComponentRef,
    pub initial_evidence: Digest,
    /// Constraint on both arms' already authorized model; never selects a payer.
    pub model: crate::inference::InferenceTargetRef,
    /// Arms alternate baseline-first/candidate-first in declared case order.
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 1024)))]
    pub case_count: u16,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 32)))]
    pub repetitions: u8,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 16)))]
    pub parallelism: u8,
    /// Shared causal ceiling, not copied per arm or repetition.
    pub budget: HarnessLimits,
}
impl ExperimentSpec {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.baseline.validate()?;
        self.evaluator.validate()?;
        self.model.validate()?;
        self.budget.validate()?;
        if self.evaluator.role != ComponentRole::Evaluator
            || !(1..=1024).contains(&self.case_count)
            || !(1..=32).contains(&self.repetitions)
            || !(1..=16).contains(&self.parallelism)
        {
            return Err(ValidationError("invalid paired comparison profile"));
        }
        Ok(())
    }
    /// Domain-separated digest of this version's closed, ordered DTO encoding.
    /// An exact content check, not proof that an experiment was authorized.
    pub fn digest(&self) -> Result<Digest, ValidationError> {
        self.validate()?;
        content_digest(b"aw.experiments.paired.v1\0", self)
    }

    pub fn requested_per_arm(&self) -> u32 {
        u32::from(self.case_count) * u32::from(self.repetitions)
    }
}

fn content_digest(domain: &[u8], value: &impl Serialize) -> Result<Digest, ValidationError> {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    hash.update(domain);
    serde_json::to_writer(&mut hash, value)
        .map_err(|_| ValidationError("experiment content encoding failed"))?;
    Ok(Digest(format!("{:x}", hash.finalize())))
}

/// Original experiment locator in the host-bound caller/origin namespace, not
/// necessarily an admitted Turn. A `compare` operation uses the shared outer
/// operation key. Native paired membership uses this value only as a group
/// label; it neither publishes that operation nor reserves its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentRef {
    pub origin: AgentRef,
    pub key: OperationKey,
}

/// Domain value of an original compare receipt; no new receipt state machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentStart {
    pub experiment_ref: ExperimentRef,
    pub spec_digest: Digest,
}
impl ExperimentStart {
    pub fn validate_for(
        &self,
        experiment: &ExperimentRef,
        spec: &ExperimentSpec,
    ) -> Result<(), ValidationError> {
        if &self.experiment_ref != experiment || self.spec_digest != spec.digest()? {
            return Err(ValidationError(
                "experiment identity or immutable spec mismatch",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    Baseline,
    Candidate,
}

/// Native paired profile: bound the entire report, including unobserved slots.
pub const MAX_PAIRED_SLOTS: u32 = 256;

/// Derive a slot's ordinary send key before admission. This is a content
/// identity, not membership, replay permission or authority over either Agent.
pub fn paired_send_key(
    run: &ExperimentRef,
    spec: &ExperimentSpec,
    case_index: u16,
    arm: Arm,
    repetition: u8,
) -> Result<OperationKey, ValidationError> {
    let digest = spec.digest()?;
    if run.origin != spec.baseline.agent_ref
        || 2 * spec.requested_per_arm() > MAX_PAIRED_SLOTS
        || case_index >= spec.case_count
        || repetition >= spec.repetitions
    {
        return Err(ValidationError("trial outside native paired profile"));
    }
    paired_slot_key(run, &digest, case_index, arm, repetition)
}

/// Same versioned identity from a retained digest. Does not validate bounds
/// against an absent spec or prove that any send was admitted.
pub fn paired_slot_key(
    run: &ExperimentRef,
    digest: &Digest,
    case_index: u16,
    arm: Arm,
    repetition: u8,
) -> Result<OperationKey, ValidationError> {
    use sha2::{Digest as _, Sha256};
    let mut h = Sha256::new();
    for bytes in [
        b"aw.host.paired.trial-send-key.v1".as_slice(),
        run.origin.as_str().as_bytes(),
        run.key.as_str().as_bytes(),
        digest.as_str().as_bytes(),
        &case_index.to_be_bytes(),
        &[match arm {
            Arm::Baseline => 0,
            Arm::Candidate => 1,
        }],
        &[repetition],
    ] {
        h.update((bytes.len() as u64).to_be_bytes());
        h.update(bytes);
    }
    OperationKey::new(format!("{:x}", h.finalize()))
}

/// One original admitted Turn in an exact experiment; never a synthetic Job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrialRef {
    pub experiment_ref: ExperimentRef,
    pub case_index: u16,
    pub arm: Arm,
    pub repetition: u8,
    pub execution: TurnRef,
}
impl TrialRef {
    /// Zero-based occurrence; the host verifies original trial dispatch/receipt.
    pub fn validate_for(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
    ) -> Result<(), ValidationError> {
        spec.validate()?;
        if &self.experiment_ref != run
            || self.case_index >= spec.case_count
            || self.repetition >= spec.repetitions
        {
            return Err(ValidationError("trial outside requested experiment"));
        }
        Ok(())
    }
}

/// Optional totals from original invocation receipts, never token estimates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrialUsage {
    pub model_calls: DecimalU64,
    pub input_tokens: Option<DecimalU64>,
    pub output_tokens: Option<DecimalU64>,
    pub calls_without_complete_usage: DecimalU64,
}
impl TrialUsage {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.calls_without_complete_usage.get() > self.model_calls.get()
            || (self.calls_without_complete_usage.get() != 0
                && self.input_tokens.is_some()
                && self.output_tokens.is_some())
        {
            return Err(ValidationError("invalid invocation usage coverage"));
        }
        Ok(())
    }
}

/// Score evidence only; the factual outcome is still read at the exact Turn.
/// Missing usage/inference means not available in this authorized projection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrialMeasurement {
    pub trial: TrialRef,
    pub revision: HarnessRevisionRef,
    pub evaluator: ComponentRef,
    #[cfg_attr(feature = "schema", schemars(range(max = 10000)))]
    pub score_bps: Option<u16>,
    pub usage: Option<TrialUsage>,
    /// Only if the original invocations attest one common target. Never use a
    /// current capability read in place of historical invocation evidence.
    pub inference: Option<crate::inference::ResolvedInferenceTarget>,
}
impl TrialMeasurement {
    pub fn validate_for(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
    ) -> Result<(), ValidationError> {
        self.trial.validate_for(run, spec)?;
        let revision = match self.trial.arm {
            Arm::Baseline => &spec.baseline.revision,
            Arm::Candidate => &spec.candidate,
        };
        if &self.revision != revision
            || self.evaluator != spec.evaluator
            || self.score_bps.is_some_and(|s| s > 10000)
        {
            return Err(ValidationError(
                "measurement differs from evaluator or admitted arm",
            ));
        }
        self.usage.as_ref().map(TrialUsage::validate).transpose()?;
        if let Some(inference) = &self.inference {
            inference.validate_for(&crate::inference::InspectInferenceRequest {
                agent_ref: AgentRef::new(self.trial.execution.agent_ref())?,
                expected: Some(spec.model.clone()),
                required_revision: None,
            })?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ArmReport {
    pub requested: u32,
    /// Disjoint known dispositions; the remainder is still pending or unscheduled.
    pub outcomes: TrialOutcomes,
    pub scored: u32,
    /// Mean of observed scores only. Never a claim of complete paired coverage.
    #[cfg_attr(feature = "schema", schemars(range(max = 10000)))]
    pub observed_mean_bps: Option<u16>,
    pub usage: Option<TrialUsage>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrialOutcomes {
    pub completed: u32,
    pub failed: u32,
    pub refused: u32,
    pub cancelled: u32,
    pub incomplete: u32,
    pub unknown: u32,
}
impl TrialOutcomes {
    fn count(&self) -> u64 {
        [
            self.completed,
            self.failed,
            self.refused,
            self.cancelled,
            self.incomplete,
            self.unknown,
        ]
        .into_iter()
        .map(u64::from)
        .sum()
    }
}

impl ArmReport {
    fn validate(&self, requested: u32) -> Result<(), ValidationError> {
        if self.requested != requested
            || self.scored > self.outcomes.completed
            || self.outcomes.count() > u64::from(requested)
            || self.observed_mean_bps.is_some() != (self.scored > 0)
            || self.observed_mean_bps.is_some_and(|mean| mean > 10000)
        {
            return Err(ValidationError("invalid comparison coverage"));
        }
        self.usage.as_ref().map(TrialUsage::validate).transpose()?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportState {
    Provisional {},
    Sealed { report_digest: Digest },
}

/// Owner projection only: a read never starts missing trials. Sealed evidence is
/// immutable; reconciliation must publish a distinct report. A digest or score
/// supplied by an untrusted caller is not evidence for promotion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentReport {
    pub start: ExperimentStart,
    pub spec: ExperimentSpec,
    pub state: ReportState,
    /// Immutable owner manifest of case/arm/occurrence, original receipt and
    /// measurement associations. No raw outputs, scorer labels or private traces.
    pub trial_manifest: Digest,
    pub policy: Option<PolicyRef>,
    pub baseline: ArmReport,
    pub candidate: ArmReport,
}
impl ExperimentReport {
    /// Hash the immutable projection, excluding the seal itself. The start binds
    /// the complete spec by digest. A matching hash does not authenticate the owner.
    pub fn content_digest(&self) -> Result<Digest, ValidationError> {
        content_digest(
            b"aw.experiments.report.v1\0",
            &(
                &self.start,
                &self.trial_manifest,
                &self.policy,
                &self.baseline,
                &self.candidate,
            ),
        )
    }

    pub fn validate_for(&self, experiment: &ExperimentRef) -> Result<(), ValidationError> {
        self.start.validate_for(experiment, &self.spec)?;
        let requested = self.spec.requested_per_arm();
        self.baseline.validate(requested)?;
        self.candidate.validate(requested)?;
        if let ReportState::Sealed { report_digest } = &self.state {
            if report_digest != &self.content_digest()? {
                return Err(ValidationError("report content differs from seal"));
            }
        }
        Ok(())
    }
}

/// Exact authorized report reference for validation on the existing activation
/// path. No standalone promote method and no ability to seal a report here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PromotionEvidence {
    pub experiment_ref: ExperimentRef,
    pub report_digest: Digest,
}

/// Independently configured promotion policy inputs for the instruction-only
/// profile. The policy digest also covers the owner's coverage, regression and
/// freshness rules. These values are not a grant or an activation operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PromotionScope {
    pub policy: PolicyRef,
    pub target: AgentRef,
    pub evaluator: ComponentRef,
    pub cases: CaseSetRef,
    pub budget_ceiling: HarnessLimits,
}
impl PromotionScope {
    pub fn permits(
        &self,
        spec: &ExperimentSpec,
        diff: &crate::HarnessDiff,
    ) -> Result<bool, ValidationError> {
        spec.validate()?;
        diff.validate()?;
        self.evaluator.validate()?;
        let ceiling = aw_agent_kernel::envelope::Budget::try_from(self.budget_ceiling)?;
        Ok(self.target == spec.baseline.agent_ref
            && self.evaluator == spec.evaluator
            && self.cases == spec.cases
            && aw_agent_kernel::envelope::Budget::try_from(spec.budget)?.fits_within(ceiling)
            && diff.fields == [crate::HarnessField::Instructions]
            && diff.components.is_empty()
            && diff.settings.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Eligibility {
    Ineligible,
    Eligible,
}

/// One explicitly limited controller profile: instruction edits only; stop at
/// the first eligible report or this generation ceiling. No new effect owner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ImprovementSpec {
    pub comparison: ExperimentSpec,
    pub policy: PolicyRef,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 32)))]
    pub max_generations: u8,
    pub total_budget: HarnessLimits,
}
impl ImprovementSpec {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.comparison.validate()?;
        let one = aw_agent_kernel::envelope::Budget::try_from(self.comparison.budget)?;
        if !(1..=32).contains(&self.max_generations)
            || !one.fits_within(self.total_budget.try_into()?)
        {
            return Err(ValidationError("improvement exceeds shared ceiling"));
        }
        Ok(())
    }
}

/// Used by get/report, and as the target of a separately keyed cancellation.
/// A cancel acknowledgement is not trial settlement or proof of zero usage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentRequest {
    pub experiment_ref: ExperimentRef,
}

/// Authorized `get` projection. A missing report is neither a retry request
/// nor proof that previously admitted work has settled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentView {
    pub start: ExperimentStart,
    pub spec: ExperimentSpec,
    pub sealed_report: Option<Digest>,
}
impl ExperimentView {
    pub fn validate_for(&self, request: &ExperimentRequest) -> Result<(), ValidationError> {
        self.start.validate_for(&request.experiment_ref, &self.spec)
    }
}

/// Domain payload in the original keyed cancellation receipt. Not a terminal
/// outcome or a guarantee that a remote child stopped or was not billed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CancelAcknowledgement {
    pub experiment_ref: ExperimentRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ListExperimentsRequest {
    pub origin: AgentRef,
    pub after: Option<OperationKey>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 64)))]
    pub limit: u8,
}
impl ListExperimentsRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=64).contains(&self.limit) {
            return Err(ValidationError("invalid experiment page limit"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExperimentPage {
    #[cfg_attr(feature = "schema", schemars(length(max = 64)))]
    pub starts: Vec<ExperimentStart>,
    pub next_after: Option<OperationKey>,
}
impl ExperimentPage {
    pub fn validate_for(&self, request: &ListExperimentsRequest) -> Result<(), ValidationError> {
        request.validate()?;
        let mut last = request.after.as_ref();
        if self.starts.len() > usize::from(request.limit) {
            return Err(ValidationError("oversized experiment page"));
        }
        for start in &self.starts {
            let r = &start.experiment_ref;
            if r.origin != request.origin || last.is_some_and(|key| key >= &r.key) {
                return Err(ValidationError("experiment page order or scope mismatch"));
            }
            last = Some(&r.key);
        }
        if self.next_after.as_ref().is_some_and(|next| {
            self.starts.len() != usize::from(request.limit) || Some(next) != last
        }) {
            return Err(ValidationError("invalid experiment continuation"));
        }
        Ok(())
    }
}
