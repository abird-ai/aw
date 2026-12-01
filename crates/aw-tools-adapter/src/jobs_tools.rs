//! Unified model-facing finite Job controls. These tools project the one
//! JobManager/Process owner; they do not create a second scheduler or store.

use crate::{
    agent_jobs::{
        AgentJobCancel, AgentJobGet, AgentJobRead, AgentJobSend, AgentSendInput, AgentSendMode,
    },
    finite_job_ack::{FiniteJobAckThrough, FiniteJobFinish},
    finite_job_cancel::FiniteJobCancel,
    finite_job_get::FiniteJobGet,
    finite_job_read::{FiniteJobRead, JobReadEncoding},
    finite_job_send::{FiniteJobInput, FiniteJobSend},
    job_control,
    job_runtime::{ControlReplayDecision, JobRuntime},
    jobs_list::{JobsList, ListAnchor},
    Error, Result,
};
use aw_agent_core::{Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec};
use aw_tools::{
    filesystem::job_manager::{OutputPosition, OutputStream, MAX_JOB_LIST_PAGE},
    job_event::{EventRule, EventRuleSet, JobEventKind, JobWakeMode},
};
use serde_json::{json, Value};
use std::sync::Arc;

const MAX_WAIT_MS: u64 = 30_000;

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
        if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        Ok(reference)
    }

    fn list_request(arguments: &Value) -> Result<(Option<ListAnchor<'_>>, JobsList<'_>)> {
        Self::object(arguments, &["ref", "scope", "cursor", "limit"])?;
        let reference = arguments
            .get("ref")
            .map(|_| Self::reference(arguments, false))
            .transpose()?;
        let anchor = match arguments.get("scope").map(Value::as_str) {
            None if reference.is_none() => None, // Legacy mixed roots.
            None | Some(Some("children")) => Some(ListAnchor::parse(reference.unwrap_or("."))?),
            Some(Some("turns")) => Some(ListAnchor::turns(reference.unwrap_or("."))?),
            Some(Some("tree")) => Some(ListAnchor::tree(reference.unwrap_or("."))?),
            _ => return Err(Error::Denied("unsupported jobs_list scope")),
        };
        let cursor = arguments
            .get("cursor")
            .filter(|v| !v.is_null())
            .map(|v| v.as_str().ok_or(Error::Denied("cursor must be a string")))
            .transpose()?;
        let limit = arguments
            .get("limit")
            .filter(|v| !v.is_null())
            .map(|v| {
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or(Error::Denied("invalid jobs_list limit"))
            })
            .transpose()?;
        Ok((anchor, JobsList { cursor, limit }))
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

    fn view(arguments: &Value) -> Result<Option<&str>> {
        match arguments.get("view") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value))
                if matches!(
                    value.as_str(),
                    "result"
                        | "stdout"
                        | "stderr"
                        | "messages"
                        | "tool_calls"
                        | "tool_outputs"
                        | "trace"
                ) =>
            {
                Ok(Some(value.as_str()))
            }
            _ => Err(Error::Denied("invalid jobs_read view")),
        }
    }

    fn filter(arguments: &Value) -> Result<Option<Value>> {
        let Some(filter) = arguments.get("filter").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        match filter {
            Value::String(value) if matches!(value.as_str(), "default" | "none") => {
                Ok(Some(filter.clone()))
            }
            Value::Object(object) => {
                const ALLOWED: &[&str] = &[
                    "result",
                    "messages",
                    "tool_calls",
                    "tool_outputs",
                    "tools",
                    "exclude",
                ];
                if object.keys().any(|key| !ALLOWED.contains(&key.as_str())) {
                    return Err(Error::Denied("unknown Agent history filter field"));
                }
                for name in [
                    "result",
                    "messages",
                    "tool_calls",
                    "tool_outputs",
                    "exclude",
                ] {
                    if object.get(name).is_some_and(|value| !value.is_boolean()) {
                        return Err(Error::Denied("Agent history filter flags must be boolean"));
                    }
                }
                let result = object.get("result").and_then(Value::as_bool) == Some(true);
                let messages = object.get("messages").and_then(Value::as_bool) == Some(true);
                let tool_calls = object.get("tool_calls").and_then(Value::as_bool) == Some(true);
                let tool_outputs =
                    object.get("tool_outputs").and_then(Value::as_bool) == Some(true);
                if !(result || messages || tool_calls || tool_outputs) {
                    return Err(Error::Denied(
                        "Agent history filter requires at least one true category",
                    ));
                }
                if let Some(tools) = object.get("tools") {
                    if !(tool_calls || tool_outputs) {
                        return Err(Error::Denied(
                            "Agent history filter tools require tool_calls or tool_outputs",
                        ));
                    }
                    let tools = tools
                        .as_array()
                        .ok_or(Error::Denied("Agent history filter tools must be an array"))?;
                    let mut seen = std::collections::BTreeSet::new();
                    if tools.len() > 64
                        || tools.iter().any(|value| {
                            value.as_str().is_none_or(|tool| {
                                tool.is_empty() || tool.len() > 128 || !seen.insert(tool.to_owned())
                            })
                        })
                    {
                        return Err(Error::Denied(
                            "Agent history filter tools must be unique bounded names",
                        ));
                    }
                }
                Ok(Some(filter.clone()))
            }
            _ => Err(Error::Denied("invalid Agent history filter")),
        }
    }

    fn send_mode(arguments: &Value) -> Result<AgentSendMode> {
        match arguments.get("mode").and_then(Value::as_str) {
            None | Some("auto") => Ok(AgentSendMode::Auto),
            Some("queue") => Ok(AgentSendMode::Queue),
            Some("steer") => Ok(AgentSendMode::Steer),
            Some("interrupt") => Ok(AgentSendMode::Interrupt),
            Some(_) => Err(Error::Denied("invalid jobs_send mode")),
        }
    }

    fn send_input(arguments: &Value) -> Result<AgentSendInput> {
        let input = arguments
            .get("input")
            .and_then(Value::as_object)
            .ok_or(Error::Denied("jobs_send requires typed input"))?;
        if let Some(text) = input.get("text").and_then(Value::as_str) {
            return Ok(AgentSendInput::Text(text.to_owned()));
        }
        if input.get("eof").and_then(Value::as_bool) == Some(true) {
            return Ok(AgentSendInput::Eof);
        }
        Err(Error::Denied("invalid jobs_send input"))
    }

    fn event_rules(arguments: &Value) -> Result<EventRuleSet> {
        let events = arguments
            .get("events")
            .ok_or(Error::Denied("jobs_subscribe requires events array"))?;
        parse_event_rules(events)
    }

    fn encoding(arguments: &Value) -> Result<&str> {
        match arguments.get("encoding").and_then(Value::as_str) {
            None | Some("text") => Ok("text"),
            Some("base64") => Ok("base64"),
            Some(_) => Err(Error::Denied("encoding must be text or base64")),
        }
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

    fn read_position(arguments: &Value) -> OutputPosition {
        match arguments.get("offset") {
            Some(Value::Number(number)) if number.as_i64().is_some_and(|n| n < 0) => {
                OutputPosition::Tail(number.as_i64().unwrap().unsigned_abs())
            }
            Some(Value::Number(number)) => OutputPosition::Absolute(number.as_u64().unwrap_or(0)),
            _ => OutputPosition::Absolute(0),
        }
    }

    fn spec_for(&self) -> ToolSpec {
        let profile = self.runtime.job_profile();
        let ref_schema = json!({"type":"string","minLength":1,"maxLength":2048});
        let rev_schema = json!({"type":["integer","null"],"minimum":1});
        let spec = match self.kind {
            JobsKind::List => ToolSpec {
                name: "jobs_list".into(),
                description: "Without ref or scope, list recent exposed Jobs. An Agent's work children are its visible delegated Agents and published finite Jobs, newest publication first. A Turn lists its published finite Jobs; an inherited Turn has none. A Graph lists Nodes in canonical ref order; a Process has none. Use . for the current Agent, or the full canonical ref for another Agent's Turn or finite Job. Foreign finite work is observed on its original live host. Status only; never reads or acknowledges output.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema, "scope":{"type":"string","enum":["children","tree","turns"],"description":"turns lists the selected Agent Turn timeline, newest admission first. children is the default for an explicit ref. tree visits each visible work subtree before the next sibling, excluding the anchor and all Turns. With tree or turns alone the anchor is the current Agent."},
                    "cursor":{"type":["string","null"],"minLength":1,"maxLength":512},
                    "limit":{"type":["integer","null"],"minimum":1,"maximum":self.runtime.job_list_limit().min(MAX_JOB_LIST_PAGE)}
                },"additionalProperties":false}),
                effect: ToolEffect::Read,
            },
            JobsKind::Get => ToolSpec {
                name: "jobs_get".into(),
                description: "Get compact Job status and, for Process output, the last 512 raw bytes total across stdout/stderr. tail=0 disables output; explicit tail caps at 1024 combined. Never ACKs.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "rev":rev_schema,
                    "wait_ms":{"type":["integer","null"],"minimum":0,"maximum":MAX_WAIT_MS},
                    "tail":{"type":["integer","null"],"minimum":0,"maximum":1024}
                },"additionalProperties":false}),
                effect: ToolEffect::Read,
            },
            JobsKind::Read => ToolSpec {
                name: "jobs_read".into(),
                description: "Read the natural result or one kind-supported view. Agent refs additionally support messages/tool_calls/tool_outputs/trace and bounded history filters; Process/Graph retained streams use raw offsets. Reading never ACKs.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "view":{"type":["string","null"],"enum":["result","stdout","stderr","messages","tool_calls","tool_outputs","trace",null]},
                    "filter":{"oneOf":[
                        {"type":"string","enum":["default","none"]},
                        {"type":"object","properties":{
                            "result":{"type":"boolean"},"messages":{"type":"boolean"},
                            "tool_calls":{"type":"boolean"},"tool_outputs":{"type":"boolean"},
                            "tools":{"type":"array","maxItems":64,"items":{"type":"string","minLength":1,"maxLength":128}},
                            "exclude":{"type":"boolean"}
                        },"additionalProperties":false},
                        {"type":"null"}
                    ]},
                    "cursor":{"type":["string","null"],"minLength":1,"maxLength":512},
                    "offset":{"type":["integer","null"]},
                    "limit":{"type":["integer","null"],"minimum":1,"maximum":self.runtime.job_profile().read_page_max_bytes},
                    "encoding":{"type":["string","null"],"enum":["text","base64",null]},
                    "wait_ms":{"type":["integer","null"],"minimum":0,"maximum":MAX_WAIT_MS}
                },"additionalProperties":false}),
                effect: ToolEffect::Read,
            },
            JobsKind::Ack => ToolSpec {
                name: "jobs_ack".into(),
                description: "Finish this caller's terminal Job output with ref alone, including unread bytes; offset explicitly ACKs only an already-delivered contiguous raw prefix. Never ACKs another owner.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "view":{"type":["string","null"],"enum":["result","stdout","stderr",null]},
                    "offset":{"type":"integer","minimum":0}
                },"required":["ref"],"additionalProperties":false}),
                effect: ToolEffect::Control,
            },
            JobsKind::Send => ToolSpec {
                name: "jobs_send".into(),
                description: "Send typed input to the resolved Job. mode is auto by default; Process Jobs initially support only auto, which writes live stdin or EOF after independent current process.input authorization.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "rev":rev_schema,
                    "mode":{"type":["string","null"],"enum":["auto","queue","steer","interrupt",null]},
                    "input":{"oneOf":[
                        {"type":"object","properties":{"text":{"type":"string","maxLength":65536}},"required":["text"],"additionalProperties":false},
                        {"type":"object","properties":{"eof":{"const":true}},"required":["eof"],"additionalProperties":false}
                    ]}
                },"required":["input"],"additionalProperties":false}),
                effect: ToolEffect::Control,
            },
            JobsKind::Cancel => ToolSpec {
                name: "jobs_cancel".into(),
                description: "Idempotently request cancellation of one Job. rev is an optional compare-and-act precondition; no restart capability exists.".into(),
                parameters: json!({"type":"object","properties":{
                    "ref":ref_schema,
                    "rev":rev_schema
                },"required":["ref"],"additionalProperties":false}),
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
        match self.kind {
            JobsKind::List => Self::list_request(arguments)?
                .1
                .validate(self.runtime.job_list_limit())?,
            JobsKind::Get => {
                Self::object(arguments, &["ref", "rev", "wait_ms", "tail"])?;
                let _ = Self::reference(arguments, true)?;
                let _ = Self::revision(arguments)?;
                if arguments
                    .get("tail")
                    .filter(|value| !value.is_null())
                    .is_some_and(|tail| {
                        tail.as_u64()
                            .is_none_or(|n| n > self.runtime.job_profile().get_tail_max as u64)
                    })
                {
                    return Err(Error::Denied(
                        "jobs_get tail exceeds configured combined-byte ceiling",
                    ));
                }
                if let Some(wait) = arguments.get("wait_ms").filter(|value| !value.is_null()) {
                    if wait
                        .as_u64()
                        .is_none_or(|value| value > self.runtime.job_profile().get_wait_max_ms)
                    {
                        return Err(Error::Denied(
                            "jobs_get wait_ms exceeds configured Job wait ceiling",
                        ));
                    }
                }
            }
            JobsKind::Read => {
                Self::object(
                    arguments,
                    &[
                        "ref", "view", "filter", "cursor", "offset", "limit", "encoding", "wait_ms",
                    ],
                )?;
                let _ = Self::reference(arguments, true)?;
                let view = Self::view(arguments)?;
                let filter = Self::filter(arguments)?;
                if view.is_some() && filter.is_some() {
                    return Err(Error::Denied(
                        "jobs_read view and filter are mutually exclusive",
                    ));
                }
                let _ = Self::encoding(arguments)?;
                if arguments.get("cursor").is_some_and(|value| {
                    !value.is_null()
                        && value
                            .as_str()
                            .is_none_or(|cursor| cursor.is_empty() || cursor.len() > 512)
                }) {
                    return Err(Error::Denied("invalid jobs_read cursor"));
                }
                if arguments
                    .get("limit")
                    .filter(|value| !value.is_null())
                    .is_some_and(|limit| {
                        limit
                            .as_u64()
                            .and_then(|value| usize::try_from(value).ok())
                            .is_none_or(|value| {
                                self.runtime
                                    .job_profile()
                                    .resolve_read_page(Some(value))
                                    .is_err()
                            })
                    })
                {
                    return Err(Error::Denied(
                        "jobs_read limit exceeds configured Job page ceiling",
                    ));
                }
                if arguments
                    .get("wait_ms")
                    .filter(|value| !value.is_null())
                    .is_some_and(|wait| {
                        wait.as_u64()
                            .is_none_or(|value| value > self.runtime.job_profile().read_wait_max_ms)
                    })
                {
                    return Err(Error::Denied(
                        "jobs_read wait_ms exceeds configured Job wait ceiling",
                    ));
                }
                if arguments
                    .get("offset")
                    .filter(|value| !value.is_null())
                    .is_some_and(|value| value.as_i64().is_none() && value.as_u64().is_none())
                {
                    return Err(Error::Denied("offset must be a signed byte integer"));
                }
            }
            JobsKind::Ack => {
                Self::object(arguments, &["ref", "view", "offset"])?;
                let _ = Self::reference(arguments, false)?;
                let _ = Self::view(arguments)?;
                if arguments
                    .get("offset")
                    .is_some_and(|v| v.as_u64().is_none())
                {
                    return Err(Error::Denied(
                        "jobs_ack offset must be an absolute nonnegative byte count",
                    ));
                }
            }
            JobsKind::Send => {
                Self::object(arguments, &["ref", "rev", "mode", "input"])?;
                let _ = Self::reference(arguments, true)?;
                let _ = Self::revision(arguments)?;
                let _ = Self::send_mode(arguments)?;
                let _ = Self::send_input(arguments)?;
                match arguments.get("mode") {
                    None | Some(Value::Null) => {}
                    Some(Value::String(mode))
                        if matches!(mode.as_str(), "auto" | "queue" | "steer" | "interrupt") => {}
                    _ => {
                        return Err(Error::Denied(
                            "jobs_send mode must be auto, queue, steer or interrupt",
                        ))
                    }
                }
                let input = arguments
                    .get("input")
                    .and_then(Value::as_object)
                    .ok_or(Error::Denied("jobs_send requires typed input"))?;
                let text = input.get("text");
                let eof = input.get("eof");
                if input.len() != 1
                    || (text.is_some() == eof.is_some())
                    || text.is_some_and(|value| {
                        value.as_str().is_none_or(|text| text.len() > 64 * 1024)
                    })
                    || eof.is_some_and(|value| value.as_bool() != Some(true))
                {
                    return Err(Error::Denied(
                        "jobs_send input must be exactly {text:string} or {eof:true}",
                    ));
                }
            }
            JobsKind::Cancel => {
                Self::object(arguments, &["ref", "rev"])?;
                let _ = Self::reference(arguments, false)?;
                let _ = Self::revision(arguments)?;
            }
            JobsKind::Subscribe => {
                Self::object(arguments, &["ref", "rev", "events"])?;
                let _ = Self::reference(arguments, false)?;
                let _ = Self::revision(arguments)?;
                let _ = Self::event_rules(arguments)?;
            }
        }
        Ok(())
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.validate(arguments)?;
            if self.kind == JobsKind::Read {
                ctx.extended_result_budget(aw_agent_core::tool::MAX_AGENT_TOOL_RESULT_BYTES)?;
            } else {
                ctx.result_budget(self.runtime.result_limit())?;
            }
            let host = self.runtime.host_for(&ctx)?;
            let output = match self.kind {
                JobsKind::List => {
                    let (anchor, page) = Self::list_request(arguments)?;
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
                JobsKind::Get => {
                    let reference = Self::reference(arguments, true)?.to_owned();
                    let revision = Self::revision(arguments)?;
                    let wait_ms = arguments
                        .get("wait_ms")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    if let Some(router) = self.runtime.agent_jobs_router()? {
                        if let Some(output) = router
                            .get(
                                &ctx,
                                AgentJobGet {
                                    reference: reference.clone(),
                                    revision,
                                    wait_ms,
                                },
                            )
                            .await?
                        {
                            if arguments.get("tail").and_then(Value::as_u64).unwrap_or(0) != 0 {
                                return Err(Error::Denied(
                                    "Agent/Turn status does not have Process tails",
                                ));
                            }
                            return Ok(output);
                        }
                    }
                    self.runtime
                        .get_finite_with_host(
                            &ctx,
                            &host,
                            FiniteJobGet {
                                reference: &reference,
                                revision,
                                wait_ms,
                                tail: arguments
                                    .get("tail")
                                    .and_then(Value::as_u64)
                                    .and_then(|value| usize::try_from(value).ok()),
                            },
                        )
                        .await?
                }
                JobsKind::Read => {
                    let reference = Self::reference(arguments, true)?.to_owned();
                    let position = Self::read_position(arguments);
                    let view = Self::view(arguments)?.map(str::to_owned);
                    let filter = Self::filter(arguments)?;
                    let cursor = arguments
                        .get("cursor")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let requested_limit = arguments
                        .get("limit")
                        .and_then(Value::as_u64)
                        .and_then(|value| usize::try_from(value).ok());
                    let limit = self
                        .runtime
                        .job_profile()
                        .resolve_read_page(requested_limit)
                        .map_err(|_| Error::Denied("invalid jobs_read raw page size"))?
                        .get();
                    let wait_ms = arguments
                        .get("wait_ms")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    if let Some(router) = self.runtime.agent_jobs_router()? {
                        if let Some(output) = router
                            .read(
                                &ctx,
                                AgentJobRead {
                                    reference: reference.clone(),
                                    view: view.clone(),
                                    filter: filter.clone(),
                                    cursor: cursor.clone(),
                                    limit,
                                    wait_ms,
                                },
                            )
                            .await?
                        {
                            if matches!(position, OutputPosition::Tail(_)) {
                                return Err(Error::Denied(
                                    "Agent history uses cursors, not negative offsets",
                                ));
                            }
                            return Ok(output);
                        }
                    }
                    if filter.is_some()
                        || cursor.is_some()
                        || view.as_deref().is_some_and(|view| {
                            matches!(view, "messages" | "tool_calls" | "tool_outputs" | "trace")
                        })
                    {
                        return Err(Error::Denied(
                            "Agent history fields are invalid for finite Job output",
                        ));
                    }
                    let view = match view.as_deref() {
                        None => None,
                        Some("result") => Some(OutputStream::Result),
                        Some("stdout") => Some(OutputStream::Stdout),
                        Some("stderr") => Some(OutputStream::Stderr),
                        Some(_) => return Err(Error::Denied("invalid Job view")),
                    };
                    let encoding = match Self::encoding(arguments)? {
                        "base64" => JobReadEncoding::Base64,
                        _ => JobReadEncoding::Text,
                    };
                    return self
                        .runtime
                        .read_finite_with_host(
                            &ctx,
                            &host,
                            FiniteJobRead {
                                reference: &reference,
                                view,
                                position,
                                limit: Some(limit),
                                encoding,
                                wait_ms,
                            },
                        )
                        .await;
                }
                JobsKind::Ack => {
                    let requested = Self::reference(arguments, false)?;
                    let view = match Self::view(arguments)? {
                        None => None,
                        Some("result") => Some(OutputStream::Result),
                        Some("stdout") => Some(OutputStream::Stdout),
                        Some("stderr") => Some(OutputStream::Stderr),
                        _ => return Err(Error::Denied("invalid retained Job ACK view")),
                    };
                    if let Some(through) = arguments.get("offset").and_then(Value::as_u64) {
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
                JobsKind::Send => {
                    let requested_ref = Self::reference(arguments, true)?.to_owned();
                    let revision = Self::revision(arguments)?;
                    let mode = Self::send_mode(arguments)?;
                    let input = Self::send_input(arguments)?;
                    let fingerprint =
                        Self::control_fingerprint("jobs.send", &requested_ref, arguments)?;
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
                                    match router.resolve_control_ref(&ctx, &requested_ref) {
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
                                            input: input.clone(),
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
                                let input = match &input {
                                    AgentSendInput::Text(text) => FiniteJobInput::Text(text),
                                    AgentSendInput::Eof => FiniteJobInput::Eof,
                                };
                                self.runtime
                                    .send_finite_claimed(
                                        &ctx,
                                        &host,
                                        FiniteJobSend {
                                            reference: &requested_ref,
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
                JobsKind::Cancel => {
                    let requested_ref = Self::reference(arguments, false)?.to_owned();
                    let revision = Self::revision(arguments)?;
                    let fingerprint =
                        Self::control_fingerprint("jobs.cancel", &requested_ref, arguments)?;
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
                                    match router.resolve_control_ref(&ctx, &requested_ref) {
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
                                            reference: &requested_ref,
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
                JobsKind::Subscribe => {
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
    use crate::finite_job_read::render_output_page;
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
        let (lossy, used) = render_output_page(&page, 0, "text", serialized(512)).unwrap();
        assert!(used > 0 && used < page.bytes.len());
        assert!(lossy.len() <= 512);
        assert!(lossy.contains(&format!("more offset={used}")));
        assert!(!lossy.contains("more offset=700"));
        let (b64, raw) = render_output_page(&page, 0, "base64", serialized(512)).unwrap();
        assert!(raw > used && raw < page.bytes.len());
        assert!(b64.len() <= 512);
        assert!(b64.contains(&format!("more offset={raw}")));
        assert_eq!(page.bytes.len(), 700);
        assert_eq!(page.retained_bytes, 700);
        assert!(render_output_page(&page, 0, "base64", serialized(1)).is_err());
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
        let (rendered, used) = render_output_page(&page, 0, "text", serialized(512)).unwrap();
        assert_eq!(used, 0);
        assert_eq!(rendered, "truncated retained=0 total=100");
        assert!(render_output_page(&page, 0, "text", serialized(1)).is_err());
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
