//! Finite Job subscriptions use the original source book and host-issued wake recipient.

use crate::{
    agent_jobs::{AgentJobSubscribe, AgentWakeRecipient},
    job_control,
    job_host::{FiniteSubscriptionRequest, JobHost},
    job_runtime::{ControlReplayDecision, ControlReplayReceipt, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolEffect, ToolOutput};
use aw_tools::job_event::{EventRule, EventRuleSet};
use std::sync::Arc;

/// Replace this recipient's rules on one finite Job root; empty rules clear it.
/// The host, never the caller, supplies the recipient and its authority.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobSubscribe<'a> {
    pub reference: &'a str,
    pub revision: Option<u64>,
    pub rules: &'a [EventRule],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sources {
    Finite,
    Unified,
}

fn subscribe_fingerprint(
    reference: &str,
    revision: Option<u64>,
    rules: &EventRuleSet,
) -> Result<[u8; 32]> {
    // Preserve the original sorted map/tuple encoding, including omitted rev.
    #[derive(serde::Serialize)]
    struct Fingerprint<'a> {
        events: Vec<(&'static str, &'static str)>,
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(rename = "rev", skip_serializing_if = "Option::is_none")]
        revision: Option<u64>,
    }
    job_control::fingerprint(
        "jobs.subscribe",
        &Fingerprint {
            events: rules
                .as_slice()
                .iter()
                .map(|r| (r.event.as_str(), r.mode.as_str()))
                .collect(),
            reference,
            revision,
        },
    )
}

impl JobRuntime {
    pub async fn subscribe_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobSubscribe<'_>,
    ) -> Result<ToolOutput> {
        if request.reference.is_empty()
            || request.reference.len() > 2048
            || request.reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        if request.revision == Some(0) {
            return Err(Error::Denied("invalid Job revision"));
        }
        if request.rules.len() > aw_tools::job_event::MAX_EVENT_RULES {
            return Err(Error::Denied("too many Job event rules"));
        }
        let rules = EventRuleSet::new(request.rules.iter().copied()).map_err(Error::Denied)?;
        let host = self.host_for(ctx)?;
        self.subscribe_jobs(
            ctx,
            &host,
            request.reference,
            request.revision,
            rules,
            Sources::Finite,
        )
        .await
    }

    fn replay_subscribe(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        sources: Sources,
        receipt: ControlReplayReceipt,
        budget: usize,
    ) -> Result<ToolOutput> {
        match (receipt.recipient_ref, receipt.recipient_authority_ref) {
            // No recipient was minted and no source resolved. Replay the
            // original refusal without creating a Store admission now.
            (None, None) if receipt.output.is_error && receipt.canonical_ref.is_none() => {}
            (Some(canonical_ref), Some(authority_ref)) => {
                let scope = self.subscribe_control_scope(ctx, host)?;
                let router = self.agent_jobs_router()?.ok_or(Error::Denied(
                    "jobs_subscribe recipient router is unavailable",
                ))?;
                router.revalidate_wake_recipient(
                    ctx,
                    &AgentWakeRecipient {
                        canonical_ref,
                        authority_ref,
                    },
                )?;
                if let Some(target) = receipt.canonical_ref {
                    // Finite receipts always store the original flat JobRef.
                    // Do not ask a replacement router to reinterpret it.
                    if target.starts_with("j:") {
                        host.resolve_job_ref(&target)?;
                    } else if sources == Sources::Finite
                        || router.resolve_control_ref(ctx, &target)?.as_deref()
                            != Some(target.as_str())
                    {
                        return Err(Error::Denied("original subscription source is unavailable"));
                    }
                }
                scope.check_subscribe()?;
            }
            _ => return Err(Error::Protocol("invalid subscription replay recipient")),
        }
        receipt.output.validate_with_limit(budget)?;
        Ok(receipt.output)
    }

    pub(crate) async fn subscribe_jobs(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        reference: &str,
        revision: Option<u64>,
        rules: EventRuleSet,
        sources: Sources,
    ) -> Result<ToolOutput> {
        if ctx.effect != ToolEffect::Control {
            return Err(Error::Denied(
                "Job subscription requires an admitted Control operation",
            ));
        }
        let budget = ctx.result_budget(self.result_limit())?;
        let fingerprint = subscribe_fingerprint(reference, revision, &rules)?;
        let key = match self.claim_control_replay(ctx, host, "jobs.subscribe", fingerprint)? {
            ControlReplayDecision::New(key) => key,
            ControlReplayDecision::Unknown => {
                return Ok(ToolOutput::error(
                    "unknown jobs_subscribe outcome; do not retry automatically",
                ))
            }
            ControlReplayDecision::Existing(receipt) => {
                return self.replay_subscribe(ctx, host, sources, receipt, budget)
            }
        };

        let mut recipient = None;
        let mut canonical = None;
        let mut committed = None;
        let result = async {
            let scope = self.subscribe_control_scope(ctx, host)?;
            let router = self.agent_jobs_router()?.ok_or(Error::Denied(
                "jobs_subscribe requires an AW Agent recipient owner",
            ))?;
            // Minting can persist a Store admission. Claim and check Control first;
            // never hold runtime/ToolPolicy locks across this host callback.
            let wake = router.wake_recipient(ctx)?.ok_or(Error::Denied(
                "current Agent has no bounded automatic-work wake authority",
            ))?;
            let wake = recipient.insert(wake);
            if sources == Sources::Unified {
                if let Some(target) = router.resolve_control_ref(ctx, reference)? {
                    self.bind_control_replay_target(key, &target)?;
                    let target = canonical.insert(target);
                    if target == &wake.canonical_ref {
                        return Err(Error::Denied(
                            "Agent event source cannot subscribe to itself",
                        ));
                    }
                    scope.check_subscribe()?;
                    return router
                        .subscribe(
                            ctx,
                            AgentJobSubscribe {
                                reference: target.clone(),
                                revision,
                                rules,
                                recipient: wake.clone(),
                            },
                        )
                        .await?
                        .ok_or(Error::Protocol(
                            "resolved Agent subscription source lost its owner",
                        ));
                }
            }
            let (id, node) = host.resolve_job_ref(reference)?;
            let target = host.job_ref(&id, node)?.to_string();
            self.bind_control_replay_target(key, &target)?;
            let target = canonical.insert(target);
            router.revalidate_wake_recipient(ctx, wake)?;
            let (update, gate) = host.subscribe_finite_control(
                FiniteSubscriptionRequest {
                    actor: &ctx.actor,
                    id: &id,
                    node,
                    expected_revision: revision,
                    recipient_ref: &wake.canonical_ref,
                    recipient_authority_ref: &wake.authority_ref,
                    rules,
                },
                &scope,
            )?;
            let fact = committed.insert(update);
            if gate.is_err() {
                return Ok(ToolOutput::error(format!(
                    "{fact}; Control gate failed after commit"
                )));
            }
            let output = ToolOutput::text(format!("{target} {fact}"));
            Ok(if output.validate_with_limit(budget).is_ok() {
                output
            } else {
                ToolOutput::error(format!("{fact}; full receipt unavailable"))
            })
        }
        .await;

        let output = match result {
            Ok(output) => output,
            Err(error) => match job_control::known_control_failure(&error) {
                Some(output) => output,
                None => {
                    self.mark_control_replay_unknown(key);
                    return Err(error);
                }
            },
        };
        let (recipient_ref, recipient_authority_ref) = recipient
            .map(|r| (Some(r.canonical_ref), Some(r.authority_ref)))
            .unwrap_or_default();
        let receipt = ControlReplayReceipt {
            canonical_ref: canonical,
            recipient_ref,
            recipient_authority_ref,
            output: output.clone(),
        };
        if self.finish_control_replay(key, receipt).is_err() {
            self.mark_control_replay_unknown(key);
            return Ok(ToolOutput::error(match committed {
                Some(fact) => format!("{fact}; replay receipt unavailable; inspect before retry"),
                None => "unknown control receipt; inspect before retry".into(),
            }));
        }
        output.validate_with_limit(budget)?;
        Ok(output)
    }
}
