//! Typed finite cancellation through the original Job and control replay owners.

use crate::{
    finite_job_ack::append_finite_provenance,
    job_control,
    job_host::JobHost,
    job_runtime::{ControlReplayDecision, ControlReplayReceipt, JobCancelControl, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use std::sync::Arc;

/// Cancellation requests intent; settlement and output retention stay with
/// the original Job/Process owners. Replay uses the original invocation identity.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobCancel<'a> {
    pub reference: &'a str,
    pub revision: Option<u64>,
}

impl<'a> FiniteJobCancel<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            revision: None,
        }
    }

    fn validate(self) -> Result<()> {
        if self.reference.is_empty()
            || self.reference.len() > 2048
            || self.reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        if self.revision == Some(0) {
            return Err(Error::Denied("invalid Job revision"));
        }
        Ok(())
    }
}

// Field order preserves the existing canonical JSON fingerprint encoding.
// Native None means omitted rev; the wire edge retains its original null/absent
// distinction and passes its already claimed replay key to the finite leaf.
#[derive(serde::Serialize)]
struct CancelFingerprint<'a> {
    #[serde(rename = "ref")]
    reference: &'a str,
    #[serde(rename = "rev", skip_serializing_if = "Option::is_none")]
    revision: Option<u64>,
}

const RECEIPT_UNAVAILABLE: &str =
    "Job cancellation committed; receipt unavailable; inspect before retry";
const UNCHANGED_RECEIPT_UNAVAILABLE: &str =
    "Job cancellation unchanged; receipt unavailable; inspect before retry";

impl JobRuntime {
    /// Requires original Control context and independent jobs_cancel authority.
    /// Neither payload-read nor producer permission is required to stop work.
    /// Known pre-effect denials use the existing error ToolOutput contract;
    /// interrupted/uncertain effects retain the original nonretryable replay.
    pub async fn cancel_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobCancel<'_>,
    ) -> Result<ToolOutput> {
        request.validate()?;
        let budget = ctx.result_budget(self.result_limit())?;
        let host = self.host_for(ctx)?;
        let fingerprint = job_control::fingerprint(
            "jobs.cancel",
            &CancelFingerprint {
                reference: request.reference,
                revision: request.revision,
            },
        )?;
        // Lookup precedes contextual resolution or new effect admission.
        let output = match self.claim_control_replay(ctx, &host, "jobs.cancel", fingerprint)? {
            ControlReplayDecision::Existing(receipt) => {
                return self.finite_cancel_replay(ctx, &host, receipt);
            }
            ControlReplayDecision::Unknown => {
                ToolOutput::error("unknown jobs_cancel outcome; do not retry automatically")
            }
            ControlReplayDecision::New(key) => {
                let control = self.cancel_control_scope(ctx, &host);
                return self
                    .cancel_finite_claimed(ctx, &host, request, key, control)
                    .await;
            }
        };
        output.validate_with_limit(budget)?;
        Ok(output)
    }

    pub(crate) fn finite_cancel_replay(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        receipt: ControlReplayReceipt,
    ) -> Result<ToolOutput> {
        if receipt.canonical_ref.is_some() {
            let control = self.cancel_control_scope(ctx, host);
            return self.finite_cancel_replay_with_scope(ctx, host, receipt, control);
        }
        // A retained static pre-effect denial has no contextual target to
        // resolve and needs no fresh effect admission.
        receipt
            .output
            .validate_with_limit(ctx.result_budget(self.result_limit())?)?;
        Ok(receipt.output)
    }

    pub(crate) fn finite_cancel_replay_with_scope(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        receipt: ControlReplayReceipt,
        control: Result<JobCancelControl<'_>>,
    ) -> Result<ToolOutput> {
        let control = control?;
        // Reauthorize the original namespace and stored target, never resolve
        // a contextual selector again. Known static completion failures must
        // survive the missing-row condition that caused their original receipt.
        let factual_failure = receipt.output.is_error
            && matches!(
                receipt.output.content.as_str(),
                RECEIPT_UNAVAILABLE
                    | UNCHANGED_RECEIPT_UNAVAILABLE
                    | crate::job_host::CANCEL_COMMITTED_SNAPSHOT_UNAVAILABLE
            );
        if !factual_failure {
            if let Some(canonical) = receipt.canonical_ref.as_deref() {
                let _ = host.resolve_job_ref(canonical)?;
            }
        }
        control.check()?;
        receipt
            .output
            .validate_with_limit(ctx.result_budget(self.result_limit())?)?;
        Ok(receipt.output)
    }

    // The wire edge already claimed the original literal request fingerprint
    // before Agent routing. Preserve that claim and its pre-router host.
    pub(crate) async fn cancel_finite_claimed(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobCancel<'_>,
        key: [u8; 32],
        control: Result<JobCancelControl<'_>>,
    ) -> Result<ToolOutput> {
        request.validate()?;
        let budget = ctx.result_budget(self.result_limit())?;
        let control = match control {
            Ok(control) => control,
            Err(error) => return job_control::finish_control_error(self, key, None, error),
        };
        let (id, node) = match host.resolve_job_ref(request.reference) {
            Ok(value) => value,
            Err(error) => return job_control::finish_control_error(self, key, None, error),
        };
        let canonical_ref = host.job_ref(&id, node)?;
        let canonical = canonical_ref.to_string();
        self.bind_control_replay_target(key, &canonical)?;
        if node.is_some() {
            return job_control::finish_control_error(
                self,
                key,
                Some(&canonical),
                Error::Denied("jobs_cancel targets a Job, not a Graph node"),
            );
        }
        let (changed, snapshot) = match control.cancel(&id, request.revision).await {
            Ok(value) => value,
            Err(Error::Transport(message))
                if message == crate::job_host::CANCEL_COMMITTED_SNAPSHOT_UNAVAILABLE =>
            {
                return self.finish_finite_cancel_receipt(
                    key,
                    canonical,
                    ToolOutput::error(message),
                    Some(message),
                );
            }
            Err(error) => {
                return job_control::finish_control_error(self, key, Some(&canonical), error);
            }
        };
        // There is no await or caller-cancellation exit after original intent.
        // Retain factual completion even if its larger projection cannot fit.
        let projected = (|| {
            let mut content = aw_tools::receipt::render_plain(
                aw_tools::receipt::Receipt::Cancel {
                    reference: &canonical_ref,
                    revision: snapshot.sequence,
                    changed,
                },
                budget,
            )
            .map_err(|_| Error::Protocol("cannot render typed Job cancellation receipt"))?;
            append_finite_provenance(host, &id, budget, &mut content)?;
            let output = ToolOutput::text(content);
            output.validate_with_limit(budget)?;
            Ok::<_, Error>(output)
        })();
        let unavailable_message = if changed {
            RECEIPT_UNAVAILABLE
        } else {
            UNCHANGED_RECEIPT_UNAVAILABLE
        };
        let (output, unavailable) = match projected {
            Ok(output) => (output, None),
            Err(_) => (
                ToolOutput::error(unavailable_message),
                Some(unavailable_message),
            ),
        };
        self.finish_finite_cancel_receipt(key, canonical, output, unavailable)
    }

    fn finish_finite_cancel_receipt(
        &self,
        key: [u8; 32],
        canonical: String,
        output: ToolOutput,
        unavailable: Option<&'static str>,
    ) -> Result<ToolOutput> {
        let receipt = ControlReplayReceipt {
            canonical_ref: Some(canonical),
            recipient_ref: None,
            recipient_authority_ref: None,
            output: output.clone(),
        };
        if self.finish_control_replay(key, receipt).is_err() {
            self.mark_control_replay_unknown(key);
            return Err(Error::Transport(
                "Job cancellation completed; replay receipt unavailable; inspect before retry",
            ));
        }
        if let Some(message) = unavailable {
            return Err(Error::Transport(message));
        }
        Ok(output)
    }
}
