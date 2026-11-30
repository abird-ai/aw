//! Typed finite Process input through the original Job, Process and replay owners.

use crate::{
    agent_jobs::AgentSendMode,
    finite_job_ack::append_finite_provenance,
    job_control,
    job_host::JobHost,
    job_runtime::{ControlReplayDecision, ControlReplayReceipt, JobRuntime, JobSendControl},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::filesystem::job_manager::FiniteJobKind;
use std::sync::Arc;

/// One bounded stdin write or an explicit close of the original Process input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiniteJobInput<'a> {
    Text(&'a str),
    Eof,
}

/// Finite Send uses the original Process input path, equivalent to mode=auto.
/// Revision is an optional compare-and-act precondition; replay retains the
/// complete original request and never repeats an uncertain input operation.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobSend<'a> {
    pub reference: &'a str,
    pub revision: Option<u64>,
    pub input: FiniteJobInput<'a>,
}

impl<'a> FiniteJobSend<'a> {
    pub fn new(reference: &'a str, input: FiniteJobInput<'a>) -> Self {
        Self {
            reference,
            revision: None,
            input,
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
        if matches!(self.input, FiniteJobInput::Text(text) if text.len() > 64 * 1024) {
            return Err(Error::Denied("jobs_send input exceeds 64KiB"));
        }
        Ok(())
    }
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum InputFingerprint<'a> {
    Text { text: &'a str },
    Eof { eof: bool },
}

impl<'a> From<FiniteJobInput<'a>> for InputFingerprint<'a> {
    fn from(input: FiniteJobInput<'a>) -> Self {
        match input {
            FiniteJobInput::Text(text) => Self::Text { text },
            FiniteJobInput::Eof => Self::Eof { eof: true },
        }
    }
}

// Match the existing JSON map's lexical field order. Native Auto and None omit
// mode/rev; the wire edge keeps its original absent/null/explicit distinctions.
#[derive(serde::Serialize)]
struct SendFingerprint<'a> {
    input: InputFingerprint<'a>,
    #[serde(rename = "ref")]
    reference: &'a str,
    #[serde(rename = "rev", skip_serializing_if = "Option::is_none")]
    revision: Option<u64>,
}

const SNAPSHOT_UNAVAILABLE: &str = "Job input committed; status unavailable; inspect before retry";
const RECEIPT_UNAVAILABLE: &str = "Job input committed; receipt unavailable; inspect before retry";

impl JobRuntime {
    /// Send under the original Control context and independent jobs_send and
    /// process.input authority. The Process owner still owns async write/close;
    /// partial writes and lost replies remain uncertain, never automatic retries.
    pub async fn send_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobSend<'_>,
    ) -> Result<ToolOutput> {
        request.validate()?;
        let budget = ctx.result_budget(self.result_limit())?;
        let host = self.host_for(ctx)?;
        let fingerprint = job_control::fingerprint(
            "jobs.send",
            &SendFingerprint {
                input: request.input.into(),
                reference: request.reference,
                revision: request.revision,
            },
        )?;
        // Replay lookup precedes contextual target resolution or effect admission.
        let output = match self.claim_control_replay(ctx, &host, "jobs.send", fingerprint)? {
            ControlReplayDecision::Existing(receipt) => {
                return self.replay_finite_send(ctx, &host, receipt);
            }
            ControlReplayDecision::Unknown => {
                ToolOutput::error("unknown jobs_send outcome; do not retry automatically")
            }
            ControlReplayDecision::New(key) => {
                let control = self.send_control_scope(ctx, &host);
                return self
                    .send_finite_claimed(ctx, &host, request, key, control, AgentSendMode::Auto)
                    .await;
            }
        };
        output.validate_with_limit(budget)?;
        Ok(output)
    }

    pub(crate) fn replay_finite_send(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        receipt: ControlReplayReceipt,
    ) -> Result<ToolOutput> {
        if receipt.canonical_ref.is_some() {
            let control = self.send_control_scope(ctx, host);
            return self.replay_finite_send_with_scope(ctx, host, receipt, control);
        }
        // Static pre-effect refusals have no contextual target to resolve.
        receipt
            .output
            .validate_with_limit(ctx.result_budget(self.result_limit())?)?;
        Ok(receipt.output)
    }

    pub(crate) fn replay_finite_send_with_scope(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        receipt: ControlReplayReceipt,
        control: Result<JobSendControl<'_>>,
    ) -> Result<ToolOutput> {
        let control = control?;
        // A factual static completion survives the original Job's retirement.
        // Ordinary receipts still reauthorize their stored canonical target;
        // replay never needs to reopen stdin or repeat producer dispatch.
        let factual_failure = receipt.output.is_error
            && matches!(
                receipt.output.content.as_str(),
                SNAPSHOT_UNAVAILABLE | RECEIPT_UNAVAILABLE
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

    // The model edge captures authority and claims the original wire request
    // before Agent routing. It passes that same claim and host to this leaf.
    pub(crate) async fn send_finite_claimed(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobSend<'_>,
        key: [u8; 32],
        control: Result<JobSendControl<'_>>,
        mode: AgentSendMode,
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
        let canonical = host.job_ref(&id, node)?.to_string();
        self.bind_control_replay_target(key, &canonical)?;
        let kind = match host.manager().finite_kind(&id) {
            Ok(kind) => kind,
            Err(_) => {
                return job_control::finish_control_error(
                    self,
                    key,
                    Some(&canonical),
                    Error::Denied("Job kind is unavailable"),
                );
            }
        };
        let coordinate = match (kind, node) {
            (FiniteJobKind::Process, None) => 1,
            (_, Some(coordinate)) => coordinate,
            (FiniteJobKind::Graph, None) => {
                return job_control::finish_control_error(
                    self,
                    key,
                    Some(&canonical),
                    Error::Denied("Graph jobs_send requires an interactive node ref"),
                );
            }
        };
        if mode != AgentSendMode::Auto {
            return job_control::finish_control_error(
                self,
                key,
                Some(&canonical),
                Error::Denied("Process jobs_send supports only mode=auto"),
            );
        }
        let bytes = match request.input {
            FiniteJobInput::Text(text) => Some(text.as_bytes().to_vec()),
            FiniteJobInput::Eof => None,
        };
        if let Err(error) = control.send(&id, coordinate, request.revision, bytes).await {
            // The runtime classifies every post-reservation/dispatch failure as
            // uncertain, including an input-close error after a partial write.
            return job_control::finish_control_error(self, key, Some(&canonical), error);
        }

        // The original Process replied successfully. No cancellation or fresh
        // authority failure may erase that fact during receipt projection.
        let snapshot = match host.manager().get(&id) {
            Ok(snapshot) => snapshot,
            Err(_) => {
                return self.finish_finite_send_receipt(
                    key,
                    canonical,
                    ToolOutput::error(SNAPSHOT_UNAVAILABLE),
                    Some(SNAPSHOT_UNAVAILABLE),
                );
            }
        };
        let projected = (|| {
            let mut content = format!("{canonical} rev={} ok", snapshot.sequence);
            append_finite_provenance(host, &id, budget, &mut content)?;
            let output = ToolOutput::text(content);
            output.validate_with_limit(budget)?;
            Ok::<_, Error>(output)
        })();
        let (output, unavailable) = match projected {
            Ok(output) => (output, None),
            Err(_) => (
                ToolOutput::error(RECEIPT_UNAVAILABLE),
                Some(RECEIPT_UNAVAILABLE),
            ),
        };
        self.finish_finite_send_receipt(key, canonical, output, unavailable)
    }

    fn finish_finite_send_receipt(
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
                "Job input completed; replay receipt unavailable; inspect before retry",
            ));
        }
        if let Some(message) = unavailable {
            return Err(Error::Transport(message));
        }
        Ok(output)
    }
}
