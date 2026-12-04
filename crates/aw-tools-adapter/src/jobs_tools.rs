//! Unified model-facing finite Job controls. These tools project the one
//! JobManager/Process owner; they do not create a second scheduler or store.

use crate::{
    agent_jobs::{
        AgentJobCancel, AgentJobGet, AgentJobRead, AgentJobSend, AgentSendInput, AgentSendMode,
    },
    finite_job_ack::{FiniteJobAckThrough, FiniteJobFinish},
    finite_job_cancel::FiniteJobCancel,
    finite_job_get::JobsGet,
    finite_job_read::{FiniteJobRead, JobReadEncoding},
    finite_job_send::{FiniteJobInput, FiniteJobSend},
    job_control,
    job_runtime::{ControlReplayDecision, JobRuntime},
    jobs_list::{JobsList, ListAnchor},
    Error, Result,
};
use aw_agent_core::{Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec};
use aw_control::job_contracts::{
    Encoding, JobInput, JobLimits, JobMethod, JobParams, JobView, ListScope, Offset, SendMode,
};
use aw_tools::{
    filesystem::job_manager::{OutputPosition, OutputStream},
    job_event::{EventRule, EventRuleSet, JobEventKind, JobWakeMode},
};
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) fn job_reference(reference: &str) -> Result<&str> {
    if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control) {
        return Err(Error::Denied("invalid execution ref"));
    }
    Ok(reference)
}

pub(crate) fn parse_event_rules(value: &Value) -> Result<EventRuleSet> {
    let events = value
        .as_array()
        .ok_or(Error::Denied("Job event rules must be an array"))?;
    if events.len() > aw_tools::job_event::MAX_EVENT_RULES {
        return Err(Error::Denied("too many Job event rules"));
    }
    let mut rules = Vec::with_capacity(events.len());
    for raw in events {
        let tuple = raw
            .as_array()
            .ok_or(Error::Denied("Job event rule must be a tuple"))?;
        if !(1..=2).contains(&tuple.len()) {
            return Err(Error::Denied(
                "Job event rule must be [event] or [event,mode]",
            ));
        }
        let event = match tuple[0].as_str() {
            Some("result") => JobEventKind::Result,
            Some("settled") => JobEventKind::Settled,
            Some("attention") => JobEventKind::Attention,
            _ => return Err(Error::Denied("unknown Job event name")),
        };
        let mode = match tuple.get(1).and_then(Value::as_str) {
            None | Some("auto") => JobWakeMode::Auto,
            Some("queue") => JobWakeMode::Queue,
            Some("steer") => JobWakeMode::Steer,
            Some("interrupt") => JobWakeMode::Interrupt,
            Some(_) => return Err(Error::Denied("unknown Job wake mode")),
        };
        rules.push(EventRule::new(event, mode));
    }
    EventRuleSet::new(rules).map_err(Error::Denied)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobsKind {
    List,
    Get,
    Read,
    Ack,
    Send,
    Cancel,
    Subscribe,
}

#[derive(Clone)]
pub(crate) struct JobsTool {
    runtime: Arc<JobRuntime>,
    kind: JobsKind,
}

impl JobsTool {
    pub(crate) fn new(runtime: Arc<JobRuntime>, kind: JobsKind) -> Self {
        Self { runtime, kind }
    }

    fn object<'a>(
        arguments: &'a Value,
        allowed: &[&str],
    ) -> Result<&'a serde_json::Map<String, Value>> {
        let object = arguments
            .as_object()
            .ok_or(Error::Denied("jobs_* arguments must be an object"))?;
        if object.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(Error::Denied("unknown jobs_* argument"));
        }
        Ok(object)
    }

    fn reference(arguments: &Value, default_current: bool) -> Result<&str> {
        let reference = match arguments.get("ref") {
            None | Some(Value::Null) if default_current => ".",
            Some(Value::String(reference)) => reference.as_str(),
            _ => return Err(Error::Denied("jobs_* requires a valid ref")),
        };
        job_reference(reference)
    }

    fn anchor(reference: Option<&str>, scope: Option<ListScope>) -> Result<Option<ListAnchor<'_>>> {
        Ok(match scope {
            None if reference.is_none() => None,
            None | Some(ListScope::Children) => Some(ListAnchor::parse(reference.unwrap_or("."))?),
            Some(ListScope::Turns) => Some(ListAnchor::turns(reference.unwrap_or("."))?),
            Some(ListScope::Tree) => Some(ListAnchor::tree(reference.unwrap_or("."))?),
        })
    }

    fn revision(arguments: &Value) -> Result<Option<u64>> {
        match arguments.get("rev") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_u64()
                .filter(|value| *value != 0)
                .map(Some)
                .ok_or(Error::Denied("rev must be a non-zero integer")),
        }
    }

    fn event_rules(arguments: &Value) -> Result<EventRuleSet> {
        let events = arguments
            .get("events")
            .ok_or(Error::Denied("jobs_subscribe requires events array"))?;
        parse_event_rules(events)
    }

    fn control_fingerprint(
        operation: &str,
        canonical_ref: &str,
        arguments: &Value,
    ) -> Result<[u8; 32]> {
        let mut semantic = arguments.clone();
        let object = semantic
            .as_object_mut()
            .ok_or(Error::Denied("jobs control arguments must be an object"))?;
        object.insert("ref".into(), Value::String(canonical_ref.to_owned()));
        job_control::fingerprint(operation, &semantic)
    }

    fn limits(&self) -> JobLimits {
        let profile = self.runtime.job_profile();
        JobLimits {
            list_items: self.runtime.job_list_limit(),
            tail_bytes: profile.get_tail_max,
            get_wait_ms: profile.get_wait_max_ms,
            read_bytes: profile.read_page_max_bytes,
            read_wait_ms: profile.read_wait_max_ms,
        }
    }

    fn parse<'a>(&self, args: &'a Value) -> Result<Option<JobParams<'a>>> {
        let method = match self.kind {
            JobsKind::List => JobMethod::List,
            JobsKind::Get => JobMethod::Get,
            JobsKind::Read => JobMethod::Read,
            JobsKind::Ack => JobMethod::Ack,
            JobsKind::Send => JobMethod::Send,
            JobsKind::Cancel => JobMethod::Cancel,
            JobsKind::Subscribe => {
                Self::object(args, &["ref", "rev", "events"])?;
                Self::reference(args, false)?;
                Self::revision(args)?;
                Self::event_rules(args)?;
                return Ok(None);
            }
        };
        method
            .parse(args, self.limits())
            .map(Some)
            .map_err(Error::Denied)
    }

    fn spec_for(&self) -> ToolSpec {
        let mut profile = self.runtime.job_profile();
        let limits = self.limits();
        profile.list_page_max = limits.list_items;
        let schema =
            |method: JobMethod| method.params_schema(limits).expect("validated Jobs limits");
        let ref_schema = json!({"type":"string","minLength":1,"maxLength":2048});
        let rev_schema = json!({"type":["integer","null"],"minimum":1});
        let spec = match self.kind {
            JobsKind::List => ToolSpec {
                name: "jobs_list".into(),
                description: "Without ref or scope, list recent exposed Jobs. An Agent's work children are its visible delegated Agents and published finite Jobs, newest publication first. A Turn lists its published finite Jobs; an inherited Turn has none. A Graph lists Nodes in canonical ref order; a Process has none. Use . for the current Agent, or the full canonical ref for another Agent's Turn or finite Job. Foreign finite work is observed on its original live host. Status only; never reads or acknowledges output.".into(),
                parameters: schema(JobMethod::List),
                effect: ToolEffect::Read,
            },
            JobsKind::Get => ToolSpec {
                name: "jobs_get".into(),
                description: "Get compact Job status. A Process tail needs independent output authority; tail=0 requests only status. Never credits or ACKs output.".into(),
                parameters: schema(JobMethod::Get),
                effect: ToolEffect::Read,
            },
            JobsKind::Read => ToolSpec {
                name: "jobs_read".into(),
                description: "Read the natural result or one supported view. Agent history can return messages or redacted Tool calls; requesting trace or Tool output does not grant disclosure. Only finite Job output accepts byte offsets or Base64. Reading never ACKs.".into(),
                parameters: schema(JobMethod::Read),
                effect: ToolEffect::Read,
            },
            JobsKind::Ack => ToolSpec {
                name: "jobs_ack".into(),
                description: "Finish this caller's terminal Job output with ref alone, including unread bytes; offset explicitly ACKs only an already-delivered contiguous raw prefix. Never ACKs another owner.".into(),
                parameters: schema(JobMethod::Ack),
                effect: ToolEffect::Control,
            },
            JobsKind::Send => ToolSpec {
                name: "jobs_send".into(),
                description: "Send typed input to the resolved Job. mode is auto by default; Process Jobs initially support only auto, which writes live stdin or EOF after independent current process.input authorization.".into(),
                parameters: schema(JobMethod::Send),
                effect: ToolEffect::Control,
            },
            JobsKind::Cancel => ToolSpec {
                name: "jobs_cancel".into(),
                description: "Idempotently request cancellation of one Job. rev is an optional compare-and-act precondition; no restart capability exists.".into(),
                parameters: schema(JobMethod::Cancel),
                effect: ToolEffect::Control,
            },
            JobsKind::Subscribe => ToolSpec {
                name: "jobs_subscribe".into(),
                description: "Replace this Agent's future wake rule on one explicit Job source. Empty events clears the rule; no historical event fires retroactively.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "rev":rev_schema,
                    "events":{
                        "type":"array",
                        "maxItems":aw_tools::job_event::MAX_EVENT_RULES,
                        "items":{
                            "type":"array",
                            "minItems":1,
                            "maxItems":2,
                            "prefixItems":[
                                {"type":"string","enum":["result","settled","attention"]},
                                {"type":"string","enum":["auto","queue","steer","interrupt"]}
                            ]
                        }
                    }
                },"required":["ref","events"],"additionalProperties":false}),
                effect: ToolEffect::Control,
            },
        };
        // The model descriptor comes from the same validated tool profile
        // as dispatch limits. AW alone supplies Agent-history specialization.
        let factory = aw_tools::toolset::Toolset::builder()
            .jobs(profile)
            .only([])
            .build()
            .expect("validated AW Jobs profile");
        let operation = match self.kind {
            JobsKind::List => aw_tools::OperationId::JobsList,
            JobsKind::Get => aw_tools::OperationId::JobsGet,
            JobsKind::Read => aw_tools::OperationId::JobsRead,
            JobsKind::Ack => aw_tools::OperationId::JobsAck,
            JobsKind::Send => aw_tools::OperationId::JobsSend,
            JobsKind::Cancel => aw_tools::OperationId::JobsCancel,
            JobsKind::Subscribe => aw_tools::OperationId::JobsSubscribe,
        };
        let descriptor = factory
            .describe_operation(operation, spec.parameters, &spec.description)
            .expect("AW Jobs schema is a configured object");
        ToolSpec {
            name: descriptor.name.into(),
            description: descriptor.description,
            parameters: descriptor.parameters,
            effect: spec.effect,
        }
    }
}

impl Tool for JobsTool {
    fn spec(&self) -> ToolSpec {
        self.spec_for()
    }

    fn result_ceiling_bytes(&self) -> usize {
        if self.kind == JobsKind::Read {
            self.runtime
                .job_profile()
                .read_page_max_bytes
                .min(aw_agent_core::tool::MAX_AGENT_TOOL_RESULT_BYTES)
        } else {
            aw_agent_core::tool::MAX_TOOL_RESULT_BYTES
        }
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        if let Some(JobParams::List {
            reference, scope, ..
        }) = self.parse(arguments)?
        {
            Self::anchor(reference, scope)?;
        }
        Ok(())
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let request = self.parse(arguments)?;
            if self.kind == JobsKind::Read {
                ctx.extended_result_budget(aw_agent_core::tool::MAX_AGENT_TOOL_RESULT_BYTES)?;
            } else {
                ctx.result_budget(self.runtime.result_limit())?;
            }
            let host = self.runtime.host_for(&ctx)?;
            let output = match request {
                Some(JobParams::List {
                    reference,
                    scope,
                    cursor,
                    limit,
                }) => {
                    let anchor = Self::anchor(reference, scope)?;
                    let page = JobsList { cursor, limit };
                    return match anchor {
                        Some(ListAnchor::Turns(anchor)) => {
                            self.runtime
                                .list_agent_turns_with_host(&ctx, &host, anchor, page)
                                .await
                        }
                        Some(ListAnchor::AgentTree(anchor)) => {
                            self.runtime
                                .list_agent_tree_with_host(&ctx, &host, anchor, page)
                                .await
                        }
                        Some(ListAnchor::TurnTree(anchor)) => {
                            self.runtime
                                .list_turn_tree_with_host(&ctx, &host, anchor, page)
                                .await
                        }
                        Some(ListAnchor::Owner(anchor)) => {
                            self.runtime
                                .list_owner_children_with_host(&ctx, &host, anchor, page)
                                .await
                        }
                        Some(ListAnchor::Finite(reference, traversal)) => {
                            self.runtime
                                .list_finite_with_host(&ctx, &host, reference, page, traversal)
                                .await
                        }
                        None => self.runtime.list_jobs_with_host(&ctx, &host, page).await,
                    };
                }
                Some(JobParams::Get {
                    reference,
                    rev,
                    wait_ms,
                    tail,
                }) => {
                    let request = JobsGet {
                        reference,
                        revision: rev,
                        wait_ms,
                        tail,
                    };
                    if let Some(router) = self.runtime.agent_jobs_router()? {
                        if let Some(output) = router
                            .get(
                                &ctx,
                                AgentJobGet {
                                    reference: request.reference.to_owned(),
                                    revision: request.revision,
                                    wait_ms: request.wait_ms,
                                },
                            )
                            .await?
                        {
                            if request.tail.unwrap_or(0) != 0 {
                                return Err(Error::Denied(
                                    "Agent/Turn status does not have Process tails",
                                ));
                            }
                            return Ok(output);
                        }
                    }
                    self.runtime
                        .get_finite_with_host(&ctx, &host, request)
                        .await?
                }
                Some(JobParams::Read {
                    reference,
                    encoding,
                    view,
                    filter,
                    cursor,
                    limit: requested_limit,
                    offset,
                    wait_ms,
                }) => {
                    let encoding = match encoding {
                        Encoding::Text => JobReadEncoding::Text,
                        Encoding::Base64 => JobReadEncoding::Base64,
                    };
                    let view = view.map(JobView::as_str);
                    let limit = self
                        .runtime
                        .job_profile()
                        .resolve_read_page(requested_limit)
                        .map_err(|_| Error::Denied("invalid jobs_read raw page size"))?
                        .get();
                    if let Some(router) = self.runtime.agent_jobs_router()? {
                        if let Some(output) = router
                            .read(
                                &ctx,
                                AgentJobRead {
                                    reference: reference.to_owned(),
                                    view: view.map(str::to_owned),
                                    filter: filter.cloned(),
                                    cursor: cursor.map(str::to_owned),
                                    limit,
                                    wait_ms,
                                },
                            )
                            .await?
                        {
                            if offset.is_some() || encoding == JobReadEncoding::Base64 {
                                return Err(Error::Denied(
                                    "byte offsets and Base64 require finite Job output",
                                ));
                            }
                            return Ok(output);
                        }
                    }
                    if filter.is_some()
                        || cursor.is_some()
                        || view.is_some_and(|view| {
                            matches!(view, "messages" | "tool_calls" | "tool_outputs" | "trace")
                        })
                    {
                        return Err(Error::Denied(
                            "Agent history fields are invalid for finite Job output",
                        ));
                    }
                    let view = match view {
                        None => None,
                        Some("result") => Some(OutputStream::Result),
                        Some("stdout") => Some(OutputStream::Stdout),
                        Some("stderr") => Some(OutputStream::Stderr),
                        Some(_) => return Err(Error::Denied("invalid Job view")),
                    };
                    return self
                        .runtime
                        .read_finite_with_host(
                            &ctx,
                            &host,
                            FiniteJobRead {
                                reference,
                                view,
                                position: match offset.unwrap_or(Offset::Absolute(0)) {
                                    Offset::Absolute(n) => OutputPosition::Absolute(n),
                                    Offset::Signed(n) if n < 0 => {
                                        OutputPosition::Tail(n.unsigned_abs())
                                    }
                                    Offset::Signed(n) => OutputPosition::Absolute(n as u64),
                                },
                                limit: Some(limit),
                                encoding,
                                wait_ms,
                            },
                        )
                        .await;
                }
                Some(JobParams::Ack {
                    reference: requested,
                    view,
                    offset,
                }) => {
                    let view = match view.map(JobView::as_str) {
                        None => None,
                        Some("result") => Some(OutputStream::Result),
                        Some("stdout") => Some(OutputStream::Stdout),
                        Some("stderr") => Some(OutputStream::Stderr),
                        _ => return Err(Error::Denied("invalid retained Job ACK view")),
                    };
                    if let Some(through) = offset {
                        return self.runtime.ack_finite_through_with_host(
                            &ctx,
                            &host,
                            FiniteJobAckThrough {
                                reference: requested,
                                view,
                                through,
                            },
                        );
                    }
                    return self.runtime.finish_finite_with_host(
                        &ctx,
                        &host,
                        FiniteJobFinish {
                            reference: requested,
                            view,
                        },
                    );
                }
                Some(JobParams::Send {
                    reference: requested_ref,
                    rev: revision,
                    mode,
                    input,
                }) => {
                    let mode = match mode {
                        SendMode::Auto => AgentSendMode::Auto,
                        SendMode::Queue => AgentSendMode::Queue,
                        SendMode::Steer => AgentSendMode::Steer,
                        SendMode::Interrupt => AgentSendMode::Interrupt,
                    };
                    let fingerprint =
                        Self::control_fingerprint("jobs.send", requested_ref, arguments)?;
                    let claim =
                        self.runtime
                            .claim_control_replay(&ctx, &host, "jobs.send", fingerprint)?;
                    match claim {
                        ControlReplayDecision::Existing(receipt) => {
                            if let Some(canonical) = receipt.canonical_ref.as_deref() {
                                let finite_control = self.runtime.send_control_scope(&ctx, &host);
                                let authorized =
                                    if let Some(router) = self.runtime.agent_jobs_router()? {
                                        router.resolve_control_ref(&ctx, canonical)?.is_some()
                                    } else {
                                        false
                                    };
                                if !authorized {
                                    return self.runtime.replay_finite_send_with_scope(
                                        &ctx,
                                        &host,
                                        receipt,
                                        finite_control,
                                    );
                                }
                            }
                            receipt.output
                        }
                        ControlReplayDecision::Unknown => ToolOutput::error(
                            "unknown jobs_send outcome; do not retry automatically",
                        ),
                        ControlReplayDecision::New(key) => {
                            let finite_control = self.runtime.send_control_scope(&ctx, &host);
                            let router = self.runtime.agent_jobs_router()?;
                            let agent_target = match router.as_ref() {
                                Some(router) => {
                                    match router.resolve_control_ref(&ctx, requested_ref) {
                                        Ok(target) => target,
                                        Err(error) => {
                                            return job_control::finish_control_error(
                                                &self.runtime,
                                                key,
                                                None,
                                                error,
                                            )
                                        }
                                    }
                                }
                                None => None,
                            };
                            if let Some(canonical) = agent_target {
                                self.runtime.bind_control_replay_target(key, &canonical)?;
                                let router = router.expect("Agent target requires router");
                                match router
                                    .send(
                                        &ctx,
                                        AgentJobSend {
                                            reference: canonical.clone(),
                                            revision,
                                            mode,
                                            input: match input {
                                                JobInput::Text(text) => {
                                                    AgentSendInput::Text(text.to_owned())
                                                }
                                                JobInput::Eof => AgentSendInput::Eof,
                                            },
                                        },
                                    )
                                    .await
                                {
                                    Ok(Some(output)) => job_control::finish_control_output(
                                        &self.runtime,
                                        key,
                                        Some(&canonical),
                                        output,
                                    ),
                                    Ok(None) => {
                                        self.runtime.mark_control_replay_unknown(key);
                                        return Err(Error::Protocol(
                                            "resolved Agent control target lost its owner",
                                        ));
                                    }
                                    Err(error) => job_control::finish_control_error(
                                        &self.runtime,
                                        key,
                                        Some(&canonical),
                                        error,
                                    )?,
                                }
                            } else {
                                let input = match input {
                                    JobInput::Text(text) => FiniteJobInput::Text(text),
                                    JobInput::Eof => FiniteJobInput::Eof,
                                };
                                self.runtime
                                    .send_finite_claimed(
                                        &ctx,
                                        &host,
                                        FiniteJobSend {
                                            reference: requested_ref,
                                            revision,
                                            input,
                                        },
                                        key,
                                        finite_control,
                                        mode,
                                    )
                                    .await?
                            }
                        }
                    }
                }
                Some(JobParams::Cancel {
                    reference: requested_ref,
                    rev: revision,
                }) => {
                    let fingerprint =
                        Self::control_fingerprint("jobs.cancel", requested_ref, arguments)?;
                    let claim = self.runtime.claim_control_replay(
                        &ctx,
                        &host,
                        "jobs.cancel",
                        fingerprint,
                    )?;
                    match claim {
                        ControlReplayDecision::Existing(receipt) => {
                            if let Some(canonical) = receipt.canonical_ref.as_deref() {
                                let finite_control = self.runtime.cancel_control_scope(&ctx, &host);
                                let authorized =
                                    if let Some(router) = self.runtime.agent_jobs_router()? {
                                        router.resolve_control_ref(&ctx, canonical)?.is_some()
                                    } else {
                                        false
                                    };
                                if !authorized {
                                    return self.runtime.finite_cancel_replay_with_scope(
                                        &ctx,
                                        &host,
                                        receipt,
                                        finite_control,
                                    );
                                }
                            }
                            receipt.output
                        }
                        ControlReplayDecision::Unknown => ToolOutput::error(
                            "unknown jobs_cancel outcome; do not retry automatically",
                        ),
                        ControlReplayDecision::New(key) => {
                            // Capture the finite grant before pluggable routing callbacks.
                            let finite_control = self.runtime.cancel_control_scope(&ctx, &host);
                            let router = self.runtime.agent_jobs_router()?;
                            let agent_target = match router.as_ref() {
                                Some(router) => {
                                    match router.resolve_control_ref(&ctx, requested_ref) {
                                        Ok(target) => target,
                                        Err(error) => {
                                            return job_control::finish_control_error(
                                                &self.runtime,
                                                key,
                                                None,
                                                error,
                                            )
                                        }
                                    }
                                }
                                None => None,
                            };
                            if let Some(canonical) = agent_target {
                                self.runtime.bind_control_replay_target(key, &canonical)?;
                                let router = router.expect("Agent target requires router");
                                match router
                                    .cancel(
                                        &ctx,
                                        AgentJobCancel {
                                            reference: canonical.clone(),
                                            revision,
                                        },
                                    )
                                    .await
                                {
                                    Ok(Some(output)) => job_control::finish_control_output(
                                        &self.runtime,
                                        key,
                                        Some(&canonical),
                                        output,
                                    ),
                                    Ok(None) => {
                                        self.runtime.mark_control_replay_unknown(key);
                                        return Err(Error::Protocol(
                                            "resolved Agent cancel target lost its owner",
                                        ));
                                    }
                                    Err(error) => job_control::finish_control_error(
                                        &self.runtime,
                                        key,
                                        Some(&canonical),
                                        error,
                                    )?,
                                }
                            } else {
                                self.runtime
                                    .cancel_finite_claimed(
                                        &ctx,
                                        &host,
                                        FiniteJobCancel {
                                            reference: requested_ref,
                                            revision,
                                        },
                                        key,
                                        finite_control,
                                    )
                                    .await?
                            }
                        }
                    }
                }
                None => {
                    return self
                        .runtime
                        .subscribe_jobs(
                            &ctx,
                            &host,
                            Self::reference(arguments, false)?,
                            Self::revision(arguments)?,
                            Self::event_rules(arguments)?,
                            crate::finite_job_subscribe::Sources::Unified,
                        )
                        .await;
                }
            };
            output.validate()?;
            Ok(output)
        })
    }
}

#[cfg(test)]
mod delivery_tests {
    use crate::finite_job_read::JobReadEncoding;
    use aw_tools::{budget::SerializedResultBytes, filesystem::job_manager::OutputPage};

    fn serialized(bytes: usize) -> SerializedResultBytes {
        SerializedResultBytes::new(bytes).expect("test serialized budget")
    }

    #[test]
    fn serialized_envelope_narrows_projection_without_changing_raw_page() {
        let page = OutputPage {
            offset: 0,
            bytes: vec![0xff; 700],
            next_offset: None,
            writer_finished: true,
            truncated: false,
            total_bytes: 700,
            retained_bytes: 700,
        };
        let (lossy, used) = page.render(JobReadEncoding::Text, serialized(512)).unwrap();
        assert!(used > 0 && used < page.bytes.len());
        assert!(lossy.len() <= 512);
        assert!(lossy.contains(&format!("more offset={used}")));
        assert!(!lossy.contains("more offset=700"));
        let (b64, raw) = page
            .render(JobReadEncoding::Base64, serialized(512))
            .unwrap();
        assert!(raw > used && raw < page.bytes.len());
        assert!(b64.len() <= 512);
        assert!(b64.contains(&format!("more offset={raw}")));
        assert_eq!(page.bytes.len(), 700);
        assert_eq!(page.retained_bytes, 700);
        assert!(page.render(JobReadEncoding::Base64, serialized(1)).is_err());
    }

    #[test]
    fn empty_page_carries_no_raw_credit_even_if_metadata_fits() {
        let page = OutputPage {
            offset: 0,
            bytes: Vec::new(),
            next_offset: None,
            writer_finished: true,
            truncated: true,
            total_bytes: 100,
            retained_bytes: 0,
        };
        let (rendered, used) = page.render(JobReadEncoding::Text, serialized(512)).unwrap();
        assert_eq!(used, 0);
        assert_eq!(rendered, "truncated retained=0 total=100");
        assert!(page.render(JobReadEncoding::Text, serialized(1)).is_err());
    }

    #[test]
    fn finite_job_provenance_suffix_is_canonical_and_bounded() {
        let provenance = crate::job_host::FiniteJobProvenance {
            canonical_job_ref: "/d:d/i:i/p:p/a:a/t:7/j:j7".into(),
            original_agent_ref: "/d:d/i:i/p:p/a:a".into(),
            original_turn: 7,
            initiating_actor: "user:bob".into(),
        };
        let mut content = "j:j7 settled rev=3".to_owned();
        crate::finite_job_ack::append_provenance_value(&provenance, 512, &mut content).unwrap();
        assert!(content.contains(r#""job":"/d:d/i:i/p:p/a:a/t:7/j:j7""#));
        assert!(content.contains(r#""agent":"/d:d/i:i/p:p/a:a""#));
        assert!(content.contains(r#""turn":7"#));
        assert!(content.contains(r#""actor":"user:bob""#));

        let mut too_small = "j:j7 settled rev=3".to_owned();
        assert!(
            crate::finite_job_ack::append_provenance_value(&provenance, 24, &mut too_small)
                .is_err()
        );
        assert_eq!(too_small, "j:j7 settled rev=3");
    }
}
