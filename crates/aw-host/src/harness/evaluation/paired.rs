//! Read-only HP-7 projection for a trusted native experiment owner. No row is
//! scheduled, retried, persisted or sealed here. Receipt equality is a check
//! on the owner's evidence, not proof of authorization or experiment membership.

use super::{invalid_definition, trial_usage, PreparedEvaluator, ReleasedCase};
use aw_agent_core::{Error, Result, UsageSummary};
use aw_control::experiments::*;
use aw_control::{
    DecimalU64, HarnessBinding, InputSubmission, JobLookup, OperationKey, OperationLookup,
    OperationView, QueueState, TurnAttachment, TurnHarnessLookup, TurnObservation, TurnStatus,
};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod projection_tests;

/// Original submission, observation, admitted binding and optional invocation usage.
pub type SettledTrialProjection = (
    OperationLookup,
    JobLookup,
    TurnHarnessLookup,
    Option<UsageSummary>,
);

/// Only the owner may assemble these borrowed facts. It must verify the
/// original dispatch associated *this case, arm and repetition* with this send,
/// under this immutable experiment and its budget. The send lookup must be
/// current at the same host for the same authenticated actor and `run.origin`;
/// the DTO does not carry that namespace. The owner must authorize current
/// disclosure of all facts (including case, answer, usage and the resulting
/// report). Optional usage must come from the original invocation owner for
/// exactly this execution, not Agent-wide totals.
pub struct RecordedTrial<'a> {
    pub trial: TrialRef,
    pub case: ReleasedCase<'a>,
    pub send: &'a OperationLookup,
    pub turn: &'a JobLookup,
    pub admitted: &'a TurnHarnessLookup,
    pub usage: Option<&'a UsageSummary>,
}

/// Derive the host's pre-admission agents.send key for this exact occurrence.
/// The 64 lowercase hex digits encode a domain-separated SHA-256, not a
/// credential. Only the owner may use this namespace; derivation is not
/// admission, a submission, or permission to retry after a missing lookup.
/// This profile is rooted at the baseline Agent; executions may be isolated.
pub fn trial_send_key(
    run: &ExperimentRef,
    spec: &ExperimentSpec,
    case_index: u16,
    arm: Arm,
    repetition: u8,
) -> Result<OperationKey> {
    let digest = profile_digest(run, spec)?;
    if case_index >= spec.case_count || repetition >= spec.repetitions {
        return Err(Error::Conflict(
            "trial send key outside requested experiment",
        ));
    }
    send_key(run, &digest, case_index, arm, repetition)
}

/// Key used by the original jobs.cancel owner for one admitted paired send.
/// An operation lookup observes that receipt, not cancellation settlement.
pub fn trial_cancel_key(send_key: &OperationKey) -> Result<OperationKey> {
    let mut h = Sha256::new();
    h.update(b"aw.host.paired.cancel.v1\0");
    h.update(send_key.as_str().as_bytes());
    OperationKey::new(format!("{:x}", h.finalize())).map_err(invalid_definition)
}

fn profile_digest(run: &ExperimentRef, spec: &ExperimentSpec) -> Result<Digest> {
    let digest = spec.digest().map_err(invalid_definition)?;
    if run.origin != spec.baseline.agent_ref {
        return Err(Error::Conflict(
            "experiment origin differs from baseline Agent",
        ));
    }
    if 2 * spec.requested_per_arm() > MAX_PAIRED_SLOTS {
        return Err(Error::Limit("paired projection exceeds slot bound"));
    }
    Ok(digest)
}

fn send_key(
    run: &ExperimentRef,
    digest: &Digest,
    case_index: u16,
    arm: Arm,
    repetition: u8,
) -> Result<OperationKey> {
    paired_slot_key(run, digest, case_index, arm, repetition).map_err(invalid_definition)
}

/// Project at most 256 requested occurrences, in (case, arm, repetition)
/// order. Omit a slot when its evidence isn't available; a supplied row must
/// have a settled direct send, an exact historical binding and an observed
/// terminal Turn. Settlement of an Input alone says nothing about Turn success.
/// Counts describe execution, not answer or billing coverage: an interrupted
/// Turn counts as unknown; all other terminal statuses retain their disposition,
/// even with uncertain dispatch. A completed Turn with no released result, a
/// truncated answer, unresolved reconciliation, unknown dispatch, or an
/// inconclusive judge is completed but unscored. Attachment is not a score gate.
/// The returned mean is in whole basis points (rounded down). Arm usage is
/// absent unless every requested slot supplied usage; each token metric also
/// requires coverage of that metric on every row. Known totals must fit in u64.
/// Only the prepared judge can issue a score. No refusal, usage or immutable
/// inference pin is inferred. The manifest binds references, status, result
/// flags, score and usage, never the raw case or answer.
pub fn provisional_report(
    run: &ExperimentRef,
    spec: &ExperimentSpec,
    evaluator: &PreparedEvaluator,
    rows: &[RecordedTrial<'_>],
) -> Result<ExperimentReport> {
    let spec_digest = profile_digest(run, spec)?;
    let requested = spec.requested_per_arm();
    if rows.len() > (2 * requested) as usize {
        return Err(Error::Limit("paired projection exceeds slot bound"));
    }
    if evaluator.reference != spec.evaluator {
        return Err(Error::Conflict(
            "requested evaluator differs from prepared scorer",
        ));
    }

    let mut ordered = BTreeMap::new();
    let mut executions = BTreeSet::new();
    let mut keys = BTreeSet::from([&run.key]); // same caller/origin operation namespace
    let mut requests = BTreeSet::new();
    for row in rows {
        let key = send_key(
            run,
            &spec_digest,
            row.trial.case_index,
            row.trial.arm,
            row.trial.repetition,
        )?;
        let input = SettledInput::for_row(row, &key)?;
        let slot = (
            row.trial.case_index,
            arm_index(row.trial.arm),
            row.trial.repetition,
        );
        if !executions.insert(&row.trial.execution)
            || !keys.insert(&row.send.operation_key)
            || !requests.insert(&input.receipt.request_id)
            || ordered.insert(slot, (row, input)).is_some()
        {
            return Err(Error::Conflict(
                "reused paired slot, Turn, operation key or Input receipt",
            ));
        }
    }

    let mut arms = [ArmTotal::default(), ArmTotal::default()];
    let mut manifest = FramedHash::new(b"aw.host.paired.settled-rows.v1", run, &spec_digest);
    for ((_, arm, _), (row, input)) in ordered {
        let binding = row
            .admitted
            .binding
            .as_ref()
            .ok_or(Error::Unavailable("missing historical trial binding"))?;
        if row.trial.arm == Arm::Baseline && binding.digest != spec.baseline.digest {
            return Err(Error::Conflict(
                "baseline content differs from requested binding",
            ));
        }
        let observation = row
            .turn
            .observation
            .as_ref()
            .ok_or(Error::Unavailable("missing original Turn observation"))?;
        let outcome = Outcome::from_status(observation.status)?;
        let mut measured = evaluator.measure(
            run,
            spec,
            row.trial.clone(),
            ReleasedCase {
                set: row.case.set,
                index: row.case.index,
                text: row.case.text,
            },
            row.turn,
            row.admitted,
        )?;
        measured.usage = row.usage.map(trial_usage);
        measured
            .validate_for(run, spec)
            .map_err(invalid_definition)?;
        if measured.inference.is_some() {
            return Err(Error::Conflict(
                "inference evidence not supported by this manifest version",
            ));
        }
        manifest.row(&measured, &input, binding, observation, outcome);
        arms[arm].add(outcome, measured)?;
    }
    let [baseline, candidate] = arms;
    let report = ExperimentReport {
        start: ExperimentStart {
            experiment_ref: run.clone(),
            spec_digest,
        },
        spec: spec.clone(),
        state: ReportState::Provisional {},
        policy: None,
        baseline: baseline.finish(requested)?,
        candidate: candidate.finish(requested)?,
        trial_manifest: Digest::try_from(manifest.finish()).map_err(invalid_definition)?,
    };
    report.validate_for(run).map_err(invalid_definition)?;
    Ok(report)
}

fn arm_index(arm: Arm) -> usize {
    match arm {
        Arm::Baseline => 0,
        Arm::Candidate => 1,
    }
}

struct SettledInput<'a> {
    key: &'a OperationKey,
    receipt: &'a InputSubmission,
    turn_id: DecimalU64,
}

impl<'a> SettledInput<'a> {
    fn for_row(row: &RecordedTrial<'a>, expected_key: &OperationKey) -> Result<Self> {
        if &row.send.operation_key != expected_key {
            return Err(Error::Conflict(
                "original send key differs from requested occurrence",
            ));
        }
        let send = match &row.send.operation {
            Some(OperationView::AgentsSend(send)) => send,
            Some(_) => return Err(Error::Conflict("trial operation is not agents.send")),
            None => return Err(Error::Unavailable("missing original agents.send operation")),
        };
        send.receipt.validate().map_err(invalid_definition)?;
        if send.receipt.state != QueueState::Settled {
            return Err(Error::Unavailable("original trial Input not settled"));
        }
        let id = send
            .receipt
            .turn_id
            .ok_or(Error::Unavailable("settled Input missing original Turn"))?;
        if send.agent_ref.as_str() != row.trial.execution.agent_ref()
            || id.get() != row.trial.execution.turn_id()
        {
            return Err(Error::Conflict("original Input allocated a different Turn"));
        }
        Ok(Self {
            key: &row.send.operation_key,
            receipt: &send.receipt,
            turn_id: id,
        })
    }
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Outcome {
    Completed = 1,
    Failed = 2,
    Cancelled = 3,
    Incomplete = 4,
    Unknown = 5,
}

impl Outcome {
    fn from_status(status: TurnStatus) -> Result<Self> {
        Ok(match status {
            TurnStatus::Running => {
                return Err(Error::Unavailable("paired row needs a terminal Turn"))
            }
            TurnStatus::Completed => Self::Completed,
            TurnStatus::Failed => Self::Failed,
            TurnStatus::Cancelled => Self::Cancelled,
            TurnStatus::Incomplete => Self::Incomplete,
            TurnStatus::Interrupted => Self::Unknown,
        })
    }
}

#[derive(Default)]
struct ArmTotal {
    outcomes: TrialOutcomes,
    scored: u32,
    score_sum: u32, // at most MAX_REQUESTED * 10000
    usage: Vec<TrialUsage>,
}

impl ArmTotal {
    fn add(&mut self, outcome: Outcome, m: TrialMeasurement) -> Result<()> {
        let o = &mut self.outcomes;
        let count = match outcome {
            Outcome::Completed => &mut o.completed,
            Outcome::Failed => &mut o.failed,
            Outcome::Cancelled => &mut o.cancelled,
            Outcome::Incomplete => &mut o.incomplete,
            Outcome::Unknown => &mut o.unknown,
        };
        *count += 1;
        if let Some(score) = m.score_bps {
            if !matches!(outcome, Outcome::Completed) {
                return Err(Error::Conflict("score for a non-complete trial"));
            }
            self.scored += 1;
            self.score_sum += u32::from(score);
        }
        if let Some(u) = m.usage {
            self.usage.push(u);
        }
        Ok(())
    }

    fn finish(self, requested: u32) -> Result<ArmReport> {
        Ok(ArmReport {
            requested,
            outcomes: self.outcomes,
            scored: self.scored,
            observed_mean_bps: self.score_sum.checked_div(self.scored).map(|n| n as u16),
            usage: aggregate_usage(&self.usage, requested)?,
        })
    }
}

fn aggregate_usage(rows: &[TrialUsage], requested: u32) -> Result<Option<TrialUsage>> {
    if rows.len() != requested as usize {
        return Ok(None);
    }
    // At most MAX_REQUESTED u64s fit exactly in u128. Range-check the final
    // sum only for known metrics: a late unknown must not depend on row order.
    let narrow = |n: u128| {
        u64::try_from(n)
            .map(DecimalU64::from)
            .map_err(|_| Error::Limit("paired usage sum overflow"))
    };
    let sum = |f: fn(&TrialUsage) -> DecimalU64| {
        narrow(rows.iter().map(|r| u128::from(f(r).get())).sum())
    };
    let optional = |f: fn(&TrialUsage) -> Option<DecimalU64>| {
        rows.iter()
            .map(|r| f(r).map(|n| u128::from(n.get())))
            .sum::<Option<u128>>()
            .map(narrow)
            .transpose()
    };
    Ok(Some(TrialUsage {
        model_calls: sum(|u| u.model_calls)?,
        calls_without_complete_usage: sum(|u| u.calls_without_complete_usage)?,
        input_tokens: optional(|u| u.input_tokens)?,
        output_tokens: optional(|u| u.output_tokens)?,
    }))
}

/// Versioned row stream. Every field has an eight-byte big-endian length;
/// integers are big-endian, absent optional integers are empty (never zero).
/// No case/answer bytes, label, private trace or Debug/enum layout encoding.
struct FramedHash(Sha256);

impl FramedHash {
    fn new(domain: &[u8], run: &ExperimentRef, spec_digest: &Digest) -> Self {
        let mut h = Self(Sha256::new());
        h.field(domain);
        h.field(run.origin.as_str());
        h.field(run.key.as_str());
        h.field(spec_digest.as_str()); // also commits unobserved slots and the judge
        h
    }

    fn slot(&mut self, case_index: u16, arm: Arm, repetition: u8) {
        self.field(case_index.to_be_bytes());
        self.field([arm_index(arm) as u8]);
        self.field([repetition]);
    }

    fn field(&mut self, data: impl AsRef<[u8]>) {
        let bytes = data.as_ref();
        self.0.update((bytes.len() as u64).to_be_bytes());
        self.0.update(bytes);
    }

    fn number(&mut self, n: Option<u64>) {
        match n {
            Some(n) => self.field(n.to_be_bytes()),
            None => self.field([]),
        }
    }

    fn row(
        &mut self,
        m: &TrialMeasurement,
        input: &SettledInput<'_>,
        binding: &HarnessBinding,
        o: &TurnObservation,
        outcome: Outcome,
    ) {
        self.slot(m.trial.case_index, m.trial.arm, m.trial.repetition);
        self.field(m.trial.execution.as_str());
        self.field(input.key.as_str());
        self.field(&input.receipt.request_id);
        self.field(b"agents.send/settled"); // only state admitted by SettledInput
        self.field(input.receipt.revision.get().to_be_bytes());
        self.field(input.turn_id.get().to_be_bytes());
        self.field(m.revision.as_str());
        self.field(&binding.digest);
        self.field(binding.binding_revision.get().to_be_bytes());
        self.field(match o.status {
            TurnStatus::Running => "running",
            TurnStatus::Completed => "completed",
            TurnStatus::Failed => "failed",
            TurnStatus::Cancelled => "cancelled",
            TurnStatus::Incomplete => "incomplete",
            TurnStatus::Interrupted => "interrupted",
        });
        self.field(match o.attachment {
            TurnAttachment::Pending => "pending",
            TurnAttachment::Attached => "attached",
            TurnAttachment::Conflict => "conflict",
            TurnAttachment::Unattached => "unattached",
        });
        self.field([u8::from(o.provider_dispatch_unknown)]);
        match &o.result {
            Some(r) => self.field([
                u8::from(r.answer_truncated),
                u8::from(r.needs_reconciliation),
            ]),
            None => self.field([]),
        }
        self.field([outcome as u8]);
        self.number(m.score_bps.map(u64::from));
        self.field([u8::from(m.usage.is_some())]);
        if let Some(u) = &m.usage {
            self.field(u.model_calls.get().to_be_bytes());
            self.number(u.input_tokens.map(DecimalU64::get));
            self.number(u.output_tokens.map(DecimalU64::get));
            self.field(u.calls_without_complete_usage.get().to_be_bytes());
        }
    }

    fn finish(self) -> String {
        format!("{:x}", self.0.finalize())
    }
}
