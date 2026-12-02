//! Model-facing projections over the one live `JobRuntime`.
//! `batch`, direct shells and `job_start` all construct the same bounded Graph;
//! execution always goes through `JobHost`, never recursive public-tool dispatch.
use crate::{
    job_runtime::{JobRuntime, StartDecision},
    shell, Error, Result,
};
use aw_agent_core::{Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec};
use aw_tools::{
    filesystem::{
        batch::{self},
        job::Lifecycle,
        job_manager::{FiniteJobKind, OutputStream, MAX_JOB_LIST_PAGE},
        status::Primary,
    },
    job_event::EventRuleSet,
};
use base64::Engine as _;
use serde_json::{json, Value};
use std::sync::Arc;

struct HandoffGuard {
    host: Arc<crate::job_host::JobHost>,
    id: String,
    armed: bool,
}
impl HandoffGuard {
    fn new(host: Arc<crate::job_host::JobHost>, id: String) -> Self {
        Self {
            host,
            id,
            armed: true,
        }
    }
    fn expose(&mut self) -> Result<()> {
        if self.armed {
            self.host.expose(&self.id)?;
            self.armed = false;
        }
        Ok(())
    }
    fn disarm(&mut self) {
        self.armed = false;
    }
    fn retire_inline(&mut self) -> Result<()> {
        self.host.discard_unexposed_terminal(&self.id)?;
        self.disarm();
        Ok(())
    }
}
impl Drop for HandoffGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.host.expose(&self.id);
        }
    }
}

fn graph_error(primary: Primary) -> bool {
    matches!(primary, Primary::Fail | Primary::Mixed | Primary::Unknown)
}

fn handoff_receipt(
    host: &crate::job_host::JobHost,
    id: &str,
    snapshot: &aw_tools::filesystem::job_manager::Snapshot,
    budget: usize,
) -> Result<ToolOutput> {
    let reference = host.job_ref(id, None)?;
    let content = aw_tools::receipt::render_handoff(
        &reference,
        snapshot,
        if snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Terminal
            && snapshot.total == 1
        {
            host.manager()
                .process_terminal(id, 1)
                .map_err(|_| Error::Protocol("Job Process terminal facts unavailable"))?
        } else {
            None
        },
        budget.min(aw_tools::filesystem::job_manager::MAX_COMPACT_JOB_STATUS_BYTES),
    )
    .map_err(|_| Error::Protocol("cannot render typed compact handoff receipt"))?;
    Ok(ToolOutput {
        content,
        is_error: snapshot
            .summary
            .is_some_and(|summary| graph_error(summary.0)),
        truncated: false,
    })
}

fn background(arguments: &Value) -> Result<bool> {
    match arguments.get("background") {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        _ => Err(Error::Denied("background must be a boolean")),
    }
}

fn constructor_event_rules_schema() -> Value {
    json!({
        "type":"array",
        "maxItems":aw_tools::job_event::MAX_EVENT_RULES,
        "items":{
            "type":"array",
            "minItems":1,
            "maxItems":2,
            "prefixItems":[
                {"type":"string","enum":["result","settled"]},
                {"type":"string","enum":["auto","queue"]}
            ]
        }
    })
}

fn constructor_wake_rules(arguments: &Value, runtime: &JobRuntime) -> Result<Option<EventRuleSet>> {
    let Some(value) = arguments.get("wake") else {
        return Ok(None);
    };
    if !runtime.wake_capable() {
        return Err(Error::Denied(
            "constructor wake is unavailable for this Agent/host",
        ));
    }
    let rules = crate::jobs_tools::parse_event_rules(value)?;
    for rule in rules.as_slice() {
        if !matches!(
            (rule.event, rule.mode),
            (
                aw_tools::job_event::JobEventKind::Result
                    | aw_tools::job_event::JobEventKind::Settled,
                aw_tools::job_event::JobWakeMode::Auto | aw_tools::job_event::JobWakeMode::Queue
            )
        ) {
            return Err(Error::Denied(
                "finite constructor wake supports only result/settled with auto/queue",
            ));
        }
    }
    Ok(Some(rules))
}

fn semantic_constructor_arguments(arguments: &Value) -> Result<Value> {
    let mut semantic = arguments.clone();
    let object = semantic
        .as_object_mut()
        .ok_or(Error::Denied("constructor arguments must be an object"))?;
    object.remove("background");
    object.remove("wake");
    Ok(semantic)
}

fn batch_parameters_with_background(
    tools: Vec<aw_tools::filesystem::batch::NodeTool>,
    wake_capable: bool,
) -> Value {
    let mut parameters = batch::parameters_for(tools);
    if let Some(properties) = parameters
        .get_mut("properties")
        .and_then(Value::as_object_mut)
    {
        properties.insert(
            "background".into(),
            json!({"type":"boolean","default":false}),
        );
        if wake_capable {
            properties.insert("wake".into(), constructor_event_rules_schema());
        }
    }
    parameters
}

#[derive(Clone)]
pub(crate) struct JobShell {
    runtime: std::sync::Weak<JobRuntime>,
    shell: Arc<shell::NativeShell>,
}
impl JobShell {
    pub(crate) fn new(runtime: Arc<JobRuntime>, shell: Arc<shell::NativeShell>) -> Self {
        Self {
            runtime: Arc::downgrade(&runtime),
            shell,
        }
    }

    fn runtime(&self) -> Result<Arc<JobRuntime>> {
        self.runtime
            .upgrade()
            .ok_or(Error::Denied("original Process Job runtime is gone"))
    }

    fn retained_text(
        host: &crate::job_host::JobHost,
        id: &str,
        stream: OutputStream,
    ) -> Result<(String, bool)> {
        let page = host
            .manager()
            .output_page(id, 1, stream, 0, aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE)
            .map_err(|_| Error::Protocol("completed shell Job output unavailable"))?;
        if page.next_offset.is_some() {
            return Err(Error::Protocol(
                "completed shell Job output exceeds direct compatibility page",
            ));
        }
        Ok((
            String::from_utf8_lossy(&page.bytes).into_owned(),
            page.truncated,
        ))
    }
}
impl Tool for JobShell {
    fn spec(&self) -> ToolSpec {
        let mut spec = self.shell.spec();
        if self.shell.source_backed() {
            return spec;
        }
        if let Some(properties) = spec
            .parameters
            .get_mut("properties")
            .and_then(Value::as_object_mut)
        {
            properties.insert(
                "background".into(),
                json!({"type":"boolean","default":false}),
            );
            if self
                .runtime
                .upgrade()
                .is_some_and(|runtime| runtime.wake_capable())
            {
                properties.insert("wake".into(), constructor_event_rules_schema());
            }
        }
        spec.description.push_str(
            " Set background=true to return the same Process Job immediately; interactive=true requires background=true.",
        );
        spec
    }

    fn claim_route(&self) -> Option<aw_agent_core::tool::ToolClaimRoute> {
        self.shell
            .source_backed()
            .then_some(aw_agent_core::tool::ToolClaimRoute::ProcessSourceV1)
    }

    fn is_available(&self) -> bool {
        self.runtime.strong_count() != 0 && self.shell.revalidate().is_ok()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        let runtime = self.runtime()?;
        if self.shell.source_backed() {
            return self.shell.validate(arguments);
        }
        let run_background = background(arguments)?;
        let _ = constructor_wake_rules(arguments, &runtime)?;
        let semantic = semantic_constructor_arguments(arguments)?;
        self.shell.validate(&semantic)?;
        if semantic
            .get("interactive")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            && !run_background
        {
            return Err(Error::Denied(
                "interactive shell requires background=true so jobs_send can control stdin",
            ));
        }
        Ok(())
    }

    fn can_run_parallel(&self, first: &Value, second: &Value) -> bool {
        self.shell.can_run_parallel(first, second)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let runtime = self.runtime()?;
            self.validate(arguments)?;
            if self.shell.source_backed()
                && (ctx.execution_scope.is_some()
                    || ctx.effect != aw_agent_core::ToolEffect::Process
                    || ctx.source != aw_agent_core::ToolSource::trusted_host()
                    || ctx.execution_owner.is_none()
                    || ctx.scope.is_none())
            {
                return Err(Error::Denied(
                    "source Process requires its original direct Agent tool invocation",
                ));
            }
            let run_background = background(arguments)?;
            let wake = match constructor_wake_rules(arguments, &runtime)? {
                Some(rules) => runtime.prepare_initial_wake(&ctx, rules)?,
                None => None,
            };
            let semantic = semantic_constructor_arguments(arguments)?;
            let direct_budget = ctx.result_budget(runtime.result_limit())?;
            let graph = json!({"ops":[[self.shell.spec().name, semantic]]});
            let decision = runtime.start_finite_replay(
                &ctx,
                &graph,
                run_background,
                FiniteJobKind::Process,
                wake,
            )?;
            let mut started = match decision {
                StartDecision::New(started) => started,
                StartDecision::Existing { id, host } => {
                    host.expose(&id)?;
                    let snapshot = host
                        .manager()
                        .runtime_snapshot(&id)
                        .map_err(|_| Error::Protocol("replayed shell Job is unavailable"))?;
                    return handoff_receipt(&host, &id, &snapshot, direct_budget);
                }
                StartDecision::Unknown => {
                    return Ok(ToolOutput::error(
                        "unknown shell Job admission; do not retry automatically",
                    ));
                }
            };
            let mut handoff = HandoffGuard::new(started.host.clone(), started.id.clone());
            if run_background {
                handoff.expose()?;
                let snapshot = started
                    .host
                    .manager()
                    .runtime_snapshot(&started.id)
                    .map_err(|_| Error::Protocol("new Process Job status unavailable"))?;
                drop(started.task);
                return handoff_receipt(&started.host, &started.id, &snapshot, direct_budget);
            }
            let completed = tokio::select! {
                result = &mut started.task => result,
                _ = ctx.cancellation.cancelled() => {
                    handoff.expose()?;
                    let _ = runtime.cancel(&ctx, &started.id)?;
                    return Err(Error::Cancelled);
                },
            };
            let snapshot = match completed {
                Ok(Ok(snapshot)) => snapshot,
                Ok(Err(error)) => {
                    handoff.expose()?;
                    return Err(error);
                }
                Err(_) => {
                    let _ = started.host.settle_runner_abort(&started.id);
                    handoff.expose()?;
                    return Err(Error::Protocol(
                        "shell Job runner failed; Job exposed for inspection",
                    ));
                }
            };
            if snapshot.journal_unknown {
                handoff.expose()?;
                return handoff_receipt(&started.host, &started.id, &snapshot, direct_budget);
            }
            let (result, _) =
                Self::retained_text(&started.host, &started.id, OutputStream::Result)?;
            let (stdout, stdout_truncated) =
                Self::retained_text(&started.host, &started.id, OutputStream::Stdout)?;
            let (stderr, stderr_truncated) =
                Self::retained_text(&started.host, &started.id, OutputStream::Stderr)?;
            let exit = result
                .split_whitespace()
                .find_map(|field| field.strip_prefix("exit="))
                .unwrap_or("unknown");
            let primary = snapshot
                .summary
                .map_or(Primary::Unknown, |summary| summary.0);
            let content = if primary == Primary::Fail
                && started
                    .host
                    .manager()
                    .process_terminal(&started.id, 1)
                    .map_err(|_| Error::Protocol("shell Process terminal facts unavailable"))?
                    .is_none()
            {
                // A known no-launch failure has no exit status. Keep its
                // actual retained diagnostic instead of projecting an exit.
                result.clone()
            } else {
                format!("exit: {exit}\nstdout:\n{stdout}\nstderr:\n{stderr}")
            };
            let direct = ToolOutput {
                content,
                is_error: primary != Primary::Ok,
                truncated: stdout_truncated || stderr_truncated,
            };
            match exit {
                "deadline" => Err(Error::Timeout),
                "cancelled" => Err(Error::Cancelled),
                _ if primary == Primary::Unknown => {
                    Err(Error::Transport("process outcome uncertain"))
                }
                _ if direct.content.len() > direct_budget => {
                    handoff.expose()?;
                    let output =
                        handoff_receipt(&started.host, &started.id, &snapshot, direct_budget)?;
                    output.validate()?;
                    Ok(output)
                }
                _ => {
                    direct.validate()?;
                    handoff.retire_inline()?;
                    Ok(direct)
                }
            }
        })
    }
}

#[derive(Clone)]
enum BatchRuntime {
    Local(Arc<JobRuntime>),
    Source(
        std::sync::Weak<JobRuntime>,
        aw_agent_core::tool::ToolClaimRoute,
    ),
}

#[derive(Clone)]
pub struct Batch {
    runtime: BatchRuntime,
}
impl Batch {
    pub fn new(runtime: Arc<JobRuntime>) -> Self {
        Self {
            runtime: BatchRuntime::Local(runtime),
        }
    }

    pub(crate) fn source(runtime: Arc<JobRuntime>, process: bool) -> Self {
        use aw_agent_core::tool::ToolClaimRoute;
        Self {
            runtime: BatchRuntime::Source(
                Arc::downgrade(&runtime),
                if process {
                    ToolClaimRoute::ProcessGraphSourceV1
                } else {
                    ToolClaimRoute::NativeGraphSourceV1
                },
            ),
        }
    }

    fn runtime(&self) -> Result<Arc<JobRuntime>> {
        match &self.runtime {
            BatchRuntime::Local(runtime) => Ok(runtime.clone()),
            BatchRuntime::Source(runtime, _) => runtime
                .upgrade()
                .ok_or(Error::Denied("original source Graph runtime is gone")),
        }
    }

    fn source_backed(&self) -> bool {
        matches!(self.runtime, BatchRuntime::Source(..))
    }
}
impl Tool for Batch {
    fn spec(&self) -> ToolSpec {
        let tools = self
            .runtime()
            .map(|runtime| runtime.node_tools())
            .unwrap_or_default();
        if self.source_backed() {
            return ToolSpec {
                name: "batch".into(),
                description: "Run one bounded foreground Graph of explicitly granted source tools. Each node has its own durable source claim and settlement. Results are coordinate-keyed.".into(),
                parameters: aw_tools::filesystem::batch::parameters_for(tools),
                effect: ToolEffect::Control,
            };
        }
        ToolSpec {
            name: "batch".into(),
            description: "Run a bounded Graph with compact [tool,args,when?] nodes. Eligible native tools and prepared shell interpreters share one Job; node authority is rechecked individually. Results are coordinate-keyed. Set background=true to return the same Graph Job immediately.".into(),
            parameters: batch_parameters_with_background(
                tools,
                self.runtime().is_ok_and(|runtime| runtime.wake_capable()),
            ),
            // Construction/lifecycle is Control; every node independently keeps
            // its original semantic effect and exact current authority.
            effect: ToolEffect::Control,
        }
    }

    fn claim_route(&self) -> Option<aw_agent_core::tool::ToolClaimRoute> {
        match &self.runtime {
            BatchRuntime::Local(_) => None,
            BatchRuntime::Source(_, route) => Some(*route),
        }
    }

    fn is_available(&self) -> bool {
        match &self.runtime {
            BatchRuntime::Local(_) => true,
            BatchRuntime::Source(runtime, _) => runtime.strong_count() != 0,
        }
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        let runtime = self.runtime()?;
        if self.source_backed() {
            return runtime.validate_graph(arguments);
        }
        let _ = background(arguments)?;
        let _ = constructor_wake_rules(arguments, &runtime)?;
        let semantic = semantic_constructor_arguments(arguments)?;
        runtime.validate_graph(&semantic)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let runtime = self.runtime()?;
            if ctx.execution_scope.is_some()
                || (self.source_backed()
                    && (ctx.effect != ToolEffect::Control
                        || ctx.source != aw_agent_core::ToolSource::trusted_host()
                        || ctx.scope.is_none()
                        || ctx.execution_owner.is_none()
                        || ctx.execution_site != "local"))
            {
                return Err(Error::Denied(
                    "batch cannot start while this work is owned by an active Graph node",
                ));
            }
            self.validate(arguments)?;
            let run_background = background(arguments)?;
            let wake = match constructor_wake_rules(arguments, &runtime)? {
                Some(rules) => runtime.prepare_initial_wake(&ctx, rules)?,
                None => None,
            };
            let semantic = semantic_constructor_arguments(arguments)?;
            let direct_budget = ctx.result_budget(runtime.result_limit())?;
            let decision = match wake {
                Some(wake) => {
                    runtime
                        .start_replay_presealed_with_initial_wake(
                            &ctx,
                            &semantic,
                            run_background,
                            Some(wake),
                        )
                        .await?
                }
                None => {
                    runtime
                        .start_replay_presealed(&ctx, &semantic, run_background)
                        .await?
                }
            };
            let mut started = match decision {
                StartDecision::New(started) => started,
                StartDecision::Existing { id, host } => {
                    if self.source_backed() {
                        return Err(Error::Transport(
                            "original source Graph already admitted; inspect before retry",
                        ));
                    }
                    host.expose(&id)?;
                    let snapshot = host
                        .manager()
                        .runtime_snapshot(&id)
                        .map_err(|_| Error::Protocol("replayed batch Job is unavailable"))?;
                    return handoff_receipt(&host, &id, &snapshot, direct_budget);
                }
                StartDecision::Unknown => {
                    if self.source_backed() {
                        return Err(Error::Transport("source Graph admission uncertain"));
                    }
                    return Ok(ToolOutput::error(
                        "unknown batch Job admission; do not retry automatically",
                    ));
                }
            };
            let mut handoff = HandoffGuard::new(started.host.clone(), started.id.clone());
            if run_background {
                handoff.expose()?;
                let snapshot = started
                    .host
                    .manager()
                    .runtime_snapshot(&started.id)
                    .map_err(|_| Error::Protocol("new Graph Job status unavailable"))?;
                drop(started.task);
                return handoff_receipt(&started.host, &started.id, &snapshot, direct_budget);
            }
            let completed = tokio::select! {
                result = &mut started.task => result,
                _ = ctx.cancellation.cancelled() => {
                    handoff.expose()?;
                    let _ = runtime.cancel(&ctx, &started.id)?;
                    return Err(Error::Cancelled);
                },
            };
            let snapshot = match completed {
                Ok(Ok(snapshot)) => snapshot,
                Ok(Err(error)) => {
                    handoff.expose()?;
                    return Err(error);
                }
                Err(_) => {
                    let _ = started.host.settle_runner_abort(&started.id);
                    handoff.expose()?;
                    return Err(Error::Protocol(
                        "batch runner task failed; Job exposed for inspection",
                    ));
                }
            };
            if self.source_backed()
                && (snapshot.journal_unknown
                    || (1..=snapshot.total).any(|coordinate| {
                        started
                            .host
                            .manager()
                            .node_state(&started.id, coordinate)
                            .map_or(true, |node| {
                                node.result()
                                    .is_none_or(|status| status.primary == Primary::Unknown)
                            })
                    }))
            {
                handoff.expose()?;
                return Err(Error::Transport(
                    "source Graph outcome uncertain; inspect before retry",
                ));
            }
            if snapshot.journal_unknown {
                handoff.expose()?;
                return handoff_receipt(&started.host, &started.id, &snapshot, direct_budget);
            }
            let rendered = started
                .host
                .manager()
                .render_graph_result(&started.id, direct_budget)
                .map_err(|_| Error::Protocol("cannot render completed batch Graph"))?;
            if let Some(content) = rendered {
                let primary = snapshot
                    .summary
                    .map_or(Primary::Unknown, |summary| summary.0);
                let output = ToolOutput {
                    content,
                    is_error: graph_error(primary),
                    truncated: false,
                };
                output.validate()?;
                handoff.retire_inline()?;
                return Ok(output);
            }
            handoff.expose()?;
            let output = handoff_receipt(&started.host, &started.id, &snapshot, direct_budget)?;
            output.validate()?;
            Ok(output)
        })
    }
}

/// Control schemas are defined here before the registration gate so the final
/// surface can be measured/tested without prematurely advertising `job_start`.
pub fn job_list_parameters() -> Value {
    job_list_parameters_with_limit(MAX_JOB_LIST_PAGE)
}
fn job_list_parameters_with_limit(max_limit: usize) -> Value {
    let max_limit = max_limit.clamp(1, MAX_JOB_LIST_PAGE);
    let default_limit = 64.min(max_limit);
    json!({"type":"object","properties":{
        "offset":{"type":"integer","minimum":0,"default":0},
        "limit":{"type":"integer","minimum":1,"maximum":max_limit,"default":default_limit}
    },"additionalProperties":false})
}
pub fn job_id_parameters() -> Value {
    json!({"type":"object","properties":{
        "id":{"type":"string","minLength":1,"maxLength":256}
    },"required":["id"],"additionalProperties":false})
}
pub fn job_output_parameters() -> Value {
    job_output_parameters_with_limit(aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE)
}
fn job_output_parameters_with_limit(result_limit: usize) -> Value {
    let max_raw = result_limit.clamp(1, aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE);
    json!({"type":"object","properties":{
        "id":{"type":"string","minLength":1,"maxLength":256},
        "node":{"type":["integer","null"],"minimum":1,"maximum":64},
        "stream":{"type":["string","null"],"enum":["result","stdout","stderr",null]},
        "offset":{"type":"integer","minimum":0,"default":0},
        "max_output_bytes":{"type":["integer","null"],"minimum":1,"maximum":max_raw},
        "encoding":{"type":"string","enum":["text","base64"],"default":"text"}
    },"required":["id"],"additionalProperties":false})
}
pub fn job_ack_parameters() -> Value {
    json!({"type":"object","properties":{
        "id":{"type":"string","minLength":1,"maxLength":256},
        "node":{"type":["integer","null"],"minimum":1,"maximum":64},
        "stream":{"type":["string","null"],"enum":["result","stdout","stderr",null]},
        "offset":{"type":"integer","minimum":0}
    },"required":["id","offset"],"additionalProperties":false})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobToolKind {
    Start,
    List,
    Get,
    Output,
    Ack,
    Cancel,
    Restart,
}

#[derive(Clone)]
pub struct JobControl {
    runtime: Arc<JobRuntime>,
    kind: JobToolKind,
}
impl JobControl {
    pub fn new(runtime: Arc<JobRuntime>, kind: JobToolKind) -> Self {
        Self { runtime, kind }
    }

    fn id(value: &Value) -> Result<&str> {
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .ok_or(Error::Denied("Job control requires id"))?;
        if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
            return Err(Error::Denied("invalid Job id"));
        }
        Ok(id)
    }

    fn node(
        manager: &aw_tools::filesystem::job_manager::JobManager,
        id: &str,
        value: &Value,
    ) -> Result<usize> {
        let snapshot = manager
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
        let requested = value.get("node").and_then(Value::as_u64);
        let coordinate = match (snapshot.total, requested) {
            (1, None) => 1,
            (1, Some(1)) => 1,
            (1, Some(_)) => return Err(Error::Denied("one-node Job has only node 1")),
            (_, None) => return Err(Error::Denied("multi-node Job requires node")),
            (_, Some(node)) => usize::try_from(node)
                .ok()
                .filter(|node| (1..=snapshot.total).contains(node))
                .ok_or(Error::Denied("Job node is out of range"))?,
        };
        Ok(coordinate)
    }

    fn stream(
        manager: &aw_tools::filesystem::job_manager::JobManager,
        id: &str,
        node: usize,
        value: &Value,
    ) -> Result<OutputStream> {
        let plans = manager
            .plans(id)
            .map_err(|_| Error::Denied("Job plan is unavailable"))?;
        let shell = plans
            .get(node.saturating_sub(1))
            .ok_or(Error::Denied("Job node is out of range"))?
            .tool()
            .is_shell();
        match value.get("stream").and_then(Value::as_str) {
            None if shell => Ok(OutputStream::Stdout),
            None => Ok(OutputStream::Result),
            Some("result") => Ok(OutputStream::Result),
            Some("stdout") if shell => Ok(OutputStream::Stdout),
            Some("stderr") if shell => Ok(OutputStream::Stderr),
            Some("stdout" | "stderr") => Err(Error::Denied(
                "native Job nodes expose only the result stream",
            )),
            _ => Err(Error::Denied("invalid Job output stream")),
        }
    }

    fn render_list_page(
        page: aw_tools::filesystem::job_manager::ListPage,
        offset: usize,
        budget: usize,
    ) -> Result<String> {
        let rows = page
            .jobs
            .iter()
            .map(|job| job.list_row())
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Ok(String::new());
        }
        let mut selected = Vec::<String>::new();
        for row in rows.iter() {
            let consumed = selected.len() + 1;
            let more = consumed < rows.len() || page.next_offset.is_some();
            let mut candidate = selected.clone();
            candidate.push(row.clone());
            if more {
                candidate.push(format!("more offset={}", offset + consumed));
            }
            let rendered = candidate.join("\n");
            if rendered.len() > budget {
                break;
            }
            selected.push(row.clone());
        }
        if selected.is_empty() {
            return Err(Error::Limit(
                "one job_list row cannot fit configured result ceiling",
            ));
        }
        let consumed = selected.len();
        if consumed < rows.len() || page.next_offset.is_some() {
            selected.push(format!("more offset={}", offset + consumed));
        }
        Ok(selected.join("\n"))
    }

    fn decimal_u64_len(mut value: u64) -> usize {
        let mut digits = 1;
        while value >= 10 {
            value /= 10;
            digits += 1;
        }
        digits
    }

    /// Largest raw-byte prefix whose UTF-8-lossy projection plus continuation
    /// metadata fits `budget`. Only stable lossy token boundaries are
    /// considered: a trailing partial UTF-8 sequence is never used as a size
    /// oracle because completing it can make the rendered string *smaller*.
    fn text_prefix_that_fits(
        page: &aw_tools::filesystem::job_manager::OutputPage,
        offset: u64,
        budget: usize,
    ) -> Result<usize> {
        let rendered_len = |kept: usize, content_len: usize, ends_newline: bool| {
            let next = offset
                .checked_add(kept as u64)
                .ok_or(Error::Limit("Job output continuation offset overflow"))?;
            let has_more = next < page.retained_bytes;
            let metadata_count = usize::from(has_more) + usize::from(page.truncated);
            let mut total = content_len;
            if metadata_count != 0 {
                if content_len != 0 && !ends_newline {
                    total = total.saturating_add(1);
                }
                if has_more {
                    total = total
                        .saturating_add("more offset=".len())
                        .saturating_add(Self::decimal_u64_len(next));
                }
                if page.truncated {
                    total = total
                        .saturating_add("truncated retained=".len())
                        .saturating_add(Self::decimal_u64_len(page.retained_bytes))
                        .saturating_add(" total=".len())
                        .saturating_add(Self::decimal_u64_len(page.total_bytes));
                }
                if metadata_count > 1 {
                    total = total.saturating_add(metadata_count - 1);
                }
            }
            Ok::<_, Error>(total)
        };

        let mut best = None;
        if rendered_len(0, 0, false)? <= budget {
            best = Some(0);
        }
        let bytes = page.bytes.as_slice();
        let mut raw = 0usize;
        let mut projected = 0usize;
        while raw < bytes.len() {
            let remaining = &bytes[raw..];
            let error = match std::str::from_utf8(remaining) {
                Ok(valid) => {
                    for ch in valid.chars() {
                        raw += ch.len_utf8();
                        projected += ch.len_utf8();
                        if rendered_len(raw, projected, ch == '\n')? <= budget {
                            best = Some(raw);
                        }
                    }
                    break;
                }
                Err(error) => error,
            };
            let valid_len = error.valid_up_to();
            if valid_len != 0 {
                let valid =
                    std::str::from_utf8(&remaining[..valid_len]).expect("validated UTF-8 prefix");
                for ch in valid.chars() {
                    raw += ch.len_utf8();
                    projected += ch.len_utf8();
                    if rendered_len(raw, projected, ch == '\n')? <= budget {
                        best = Some(raw);
                    }
                }
            }
            let invalid = error.error_len().unwrap_or(bytes.len() - raw);
            raw = raw
                .checked_add(invalid)
                .ok_or(Error::Limit("Job output prefix overflow"))?;
            projected = projected.saturating_add('\u{fffd}'.len_utf8());
            if rendered_len(raw, projected, false)? <= budget {
                best = Some(raw);
            }
        }
        Ok(best.unwrap_or(0))
    }

    fn render_output_page(
        page: &aw_tools::filesystem::job_manager::OutputPage,
        offset: u64,
        encoding: &str,
        budget: usize,
    ) -> Result<String> {
        let render = |bytes: &[u8]| -> Result<String> {
            let next = offset
                .checked_add(bytes.len() as u64)
                .ok_or(Error::Limit("Job output continuation offset overflow"))?;
            let has_more = next < page.retained_bytes;
            let mut content = if encoding == "base64" {
                base64::engine::general_purpose::STANDARD.encode(bytes)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            };
            let mut metadata = Vec::new();
            if has_more {
                metadata.push(format!("more offset={next}"));
            }
            if page.truncated {
                metadata.push(format!(
                    "truncated retained={} total={}",
                    page.retained_bytes, page.total_bytes
                ));
            }
            if !metadata.is_empty() {
                if !content.is_empty() && !content.ends_with('\n') {
                    content.push('\n');
                }
                content.push_str(&metadata.join("\n"));
            }
            Ok(content)
        };

        if page.bytes.is_empty() {
            let rendered = render(&[])?;
            return (rendered.len() <= budget)
                .then_some(rendered)
                .ok_or(Error::Limit(
                    "Job output metadata exceeds configured result ceiling",
                ));
        }
        // The final raw page can be smaller than an intermediate rendering
        // because `more offset=N` disappears at EOF. Always test it first.
        let full = render(&page.bytes)?;
        if full.len() <= budget {
            return Ok(full);
        }

        let kept = if encoding == "text" {
            Self::text_prefix_that_fits(page, offset, budget)?
        } else {
            // Base64 output size is monotonic while continuation metadata is
            // present, so binary search remains exact after the full-page test.
            let mut low = 0usize;
            let mut high = page.bytes.len().saturating_sub(1);
            let mut best = 0usize;
            while low <= high {
                let mid = low + (high - low) / 2;
                let rendered = render(&page.bytes[..mid])?;
                if rendered.len() <= budget {
                    best = mid;
                    low = mid.saturating_add(1);
                } else if mid == 0 {
                    break;
                } else {
                    high = mid - 1;
                }
            }
            best
        };
        if kept == 0 {
            return Err(Error::Limit(
                "one Job output byte cannot fit configured result ceiling",
            ));
        }
        let rendered = render(&page.bytes[..kept])?;
        debug_assert!(rendered.len() <= budget);
        Ok(rendered)
    }

    fn validate_object(arguments: &Value, allowed: &[&str]) -> Result<()> {
        let object = arguments
            .as_object()
            .ok_or(Error::Denied("Job control arguments must be an object"))?;
        if object.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(Error::Denied("unknown Job control argument"));
        }
        Ok(())
    }
}

impl Tool for JobControl {
    fn spec(&self) -> ToolSpec {
        let (name, description, parameters, effect) = match self.kind {
            JobToolKind::Start => (
                "job_start",
                "Start the same bounded Graph as batch and expose its live Job id immediately. Eligible native tools and prepared shell interpreters use the same Job runtime.",
                batch::parameters_for(self.runtime.node_tools()),
                ToolEffect::Control,
            ),
            JobToolKind::List => (
                "job_list",
                "List recent exposed Jobs newest first. Use offset/limit for live logical paging; rows contain compact status only, never bulk output.",
                job_list_parameters_with_limit(self.runtime.job_list_limit()),
                ToolEffect::Read,
            ),
            JobToolKind::Get => (
                "job_get",
                "Get compact status for one exposed Job. This never acknowledges or deletes retained output.",
                job_id_parameters(),
                ToolEffect::Read,
            ),
            JobToolKind::Output => (
                "job_output",
                "Read one retained Job node stream by raw byte offset. Text is UTF-8-lossy; base64 is byte-exact. Reading never advances cleanup.",
                job_output_parameters_with_limit(self.runtime.result_limit()),
                ToolEffect::Read,
            ),
            JobToolKind::Ack => (
                "job_ack",
                "Acknowledge a raw retained-byte offset after safe receipt. Cleanup occurs only after every owner releases that prefix.",
                job_ack_parameters(),
                ToolEffect::Control,
            ),
            JobToolKind::Cancel => (
                "job_cancel",
                "Idempotently request cancellation of one exposed live Job. Pending nodes skip; already-started native effects settle safely.",
                job_id_parameters(),
                ToolEffect::Control,
            ),
            JobToolKind::Restart => (
                "job_restart",
                "Explicitly create a fresh Job from one retained terminal Graph after full current schema/authority revalidation. This may repeat side effects.",
                job_id_parameters(),
                ToolEffect::Control,
            ),
        };
        ToolSpec {
            name: name.into(),
            description: description.into(),
            parameters,
            effect,
        }
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        match self.kind {
            JobToolKind::Start => self.runtime.validate_graph(arguments),
            JobToolKind::List => {
                Self::validate_object(arguments, &["offset", "limit"])?;
                let offset = arguments.get("offset").and_then(Value::as_u64).unwrap_or(0);
                let max_limit = self.runtime.job_list_limit() as u64;
                let limit = arguments
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(64.min(max_limit));
                if usize::try_from(offset).is_err() || !(1..=max_limit).contains(&limit) {
                    return Err(Error::Denied("invalid job_list offset/limit"));
                }
                Ok(())
            }
            JobToolKind::Get | JobToolKind::Cancel | JobToolKind::Restart => {
                Self::validate_object(arguments, &["id"])?;
                Self::id(arguments).map(|_| ())
            }
            JobToolKind::Output => {
                Self::validate_object(
                    arguments,
                    &[
                        "id",
                        "node",
                        "stream",
                        "offset",
                        "max_output_bytes",
                        "encoding",
                    ],
                )?;
                Self::id(arguments)?;
                if arguments.get("offset").and_then(Value::as_u64).is_none()
                    && arguments.get("offset").is_some()
                {
                    return Err(Error::Denied("invalid job_output offset"));
                }
                if let Some(limit) = arguments.get("max_output_bytes") {
                    if !limit.is_null()
                        && !limit.as_u64().is_some_and(|value| {
                            (1..=self
                                .runtime
                                .result_limit()
                                .min(aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE)
                                as u64)
                                .contains(&value)
                        })
                    {
                        return Err(Error::Denied("invalid job_output byte limit"));
                    }
                }
                if let Some(node) = arguments.get("node") {
                    if !node.is_null()
                        && !node.as_u64().is_some_and(|value| (1..=64).contains(&value))
                    {
                        return Err(Error::Denied("invalid Job node"));
                    }
                }
                if let Some(stream) = arguments.get("stream") {
                    if !stream.is_null()
                        && !stream
                            .as_str()
                            .is_some_and(|value| matches!(value, "result" | "stdout" | "stderr"))
                    {
                        return Err(Error::Denied("invalid Job stream"));
                    }
                }
                if let Some(encoding) = arguments.get("encoding") {
                    if !encoding
                        .as_str()
                        .is_some_and(|value| matches!(value, "text" | "base64"))
                    {
                        return Err(Error::Denied("invalid job_output encoding"));
                    }
                }
                Ok(())
            }
            JobToolKind::Ack => {
                Self::validate_object(arguments, &["id", "node", "stream", "offset"])?;
                Self::id(arguments)?;
                if arguments.get("offset").and_then(Value::as_u64).is_none() {
                    return Err(Error::Denied("job_ack requires non-negative offset"));
                }
                if let Some(node) = arguments.get("node") {
                    if !node.is_null()
                        && !node.as_u64().is_some_and(|value| (1..=64).contains(&value))
                    {
                        return Err(Error::Denied("invalid Job node"));
                    }
                }
                if let Some(stream) = arguments.get("stream") {
                    if !stream.is_null()
                        && !stream
                            .as_str()
                            .is_some_and(|value| matches!(value, "result" | "stdout" | "stderr"))
                    {
                        return Err(Error::Denied("invalid Job stream"));
                    }
                }
                Ok(())
            }
        }
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.validate(arguments)?;
            let direct_budget = ctx.result_budget(self.runtime.result_limit())?;
            match self.kind {
                JobToolKind::Start => {
                    let (id, host, task) = match self.runtime.start_replay(&ctx, arguments, true)? {
                        StartDecision::New(started) => {
                            (started.id, started.host, Some(started.task))
                        }
                        StartDecision::Existing { id, host } => (id, host, None),
                        StartDecision::Unknown => {
                            return Ok(ToolOutput::error(
                                "unknown job_start admission; do not retry automatically",
                            ));
                        }
                    };
                    let snapshot = host
                        .manager()
                        .get(&id)
                        .map_err(|_| Error::Protocol("new Job status unavailable"))?;
                    if let Some(task) = task {
                        drop(task);
                    }
                    let output = if snapshot.lifecycle == Lifecycle::Terminal {
                        ToolOutput::text(snapshot.list_row())
                    } else {
                        ToolOutput::text(format!(
                            "running {id} {}/{}",
                            snapshot.finished, snapshot.total
                        ))
                    };
                    output.validate()?;
                    Ok(output)
                }
                JobToolKind::List => {
                    let host = self.runtime.host_for(&ctx)?;
                    let offset = arguments.get("offset").and_then(Value::as_u64).unwrap_or(0);
                    let offset = usize::try_from(offset)
                        .map_err(|_| Error::Denied("job_list offset too large"))?;
                    let limit = arguments
                        .get("limit")
                        .and_then(Value::as_u64)
                        .unwrap_or_else(|| 64.min(self.runtime.job_list_limit() as u64));
                    let limit = usize::try_from(limit)
                        .map_err(|_| Error::Denied("job_list limit too large"))?;
                    let page = host
                        .manager()
                        .list(offset, limit)
                        .map_err(|_| Error::Denied("cannot list live Jobs"))?;
                    let content = Self::render_list_page(page, offset, direct_budget)?;
                    let output = ToolOutput::text(content);
                    output.validate()?;
                    Ok(output)
                }
                JobToolKind::Get => {
                    let host = self.runtime.host_for(&ctx)?;
                    let content = host
                        .manager()
                        .render_job_status(Self::id(arguments)?)
                        .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
                    if content.len() > direct_budget {
                        return Err(Error::Limit(
                            "complete Job status exceeds current result budget; retry job_get alone",
                        ));
                    }
                    let output = ToolOutput::text(content);
                    output.validate()?;
                    Ok(output)
                }
                JobToolKind::Output => {
                    let host = self.runtime.host_for(&ctx)?;
                    let id = Self::id(arguments)?;
                    if !host.payload_authorized(&ctx.actor, id) {
                        return Err(Error::Denied(
                            "Job payload authority is no longer live; status/control only",
                        ));
                    }
                    let node = Self::node(host.manager(), id, arguments)?;
                    let stream = Self::stream(host.manager(), id, node, arguments)?;
                    let offset = arguments.get("offset").and_then(Value::as_u64).unwrap_or(0);
                    let limit = arguments
                        .get("max_output_bytes")
                        .and_then(Value::as_u64)
                        .unwrap_or_else(|| {
                            self.runtime
                                .result_limit()
                                .min(aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE)
                                as u64
                        }) as usize;
                    let page = host
                        .manager()
                        .output_page(id, node, stream, offset, limit)
                        .map_err(|_| Error::Denied("requested Job output is unavailable"))?;
                    let encoding = arguments
                        .get("encoding")
                        .and_then(Value::as_str)
                        .unwrap_or("text");
                    let content = Self::render_output_page(&page, offset, encoding, direct_budget)?;
                    let output = ToolOutput::text(content);
                    output.validate()?;
                    Ok(output)
                }
                JobToolKind::Ack => {
                    let host = self.runtime.host_for(&ctx)?;
                    let id = Self::id(arguments)?;
                    if !host.payload_authorized(&ctx.actor, id) {
                        return Err(Error::Denied(
                            "Job payload authority is no longer live; status/control only",
                        ));
                    }
                    let node = Self::node(host.manager(), id, arguments)?;
                    let stream = Self::stream(host.manager(), id, node, arguments)?;
                    let through = arguments
                        .get("offset")
                        .and_then(Value::as_u64)
                        .ok_or(Error::Denied("job_ack requires offset"))?;
                    let owner = host
                        .manager()
                        .job_output_owner(id)
                        .map_err(|_| Error::Denied("Job output owner unavailable"))?;
                    let ack = host
                        .manager()
                        .acknowledge_output(id, node, stream, owner, through)
                        .map_err(|_| Error::Denied("Job acknowledgement refused"))?;
                    let reference = host.job_ref(id, Some(node))?;
                    let content = aw_tools::receipt::render_plain(
                        aw_tools::receipt::Receipt::Ack {
                            reference: &reference,
                            mode: aw_tools::receipt::AckMode::Through(through),
                            changed: ack.changed,
                            released: ack.released,
                        },
                        direct_budget,
                    )
                    .map_err(|error| match error {
                        aw_tools::toolset::ToolsetError::ResultLimit => {
                            Error::Limit("Job ACK receipt exceeds current result budget")
                        }
                        _ => Error::Protocol("cannot render typed Job ACK receipt"),
                    })?;
                    Ok(ToolOutput::text(content))
                }
                JobToolKind::Cancel => {
                    let id = Self::id(arguments)?;
                    let (changed, snapshot) = self.runtime.cancel(&ctx, id)?;
                    let host = self.runtime.host_for(&ctx)?;
                    let reference = host.job_ref(id, None)?;
                    let content = aw_tools::receipt::render_plain(
                        aw_tools::receipt::Receipt::Cancel {
                            reference: &reference,
                            revision: snapshot.sequence,
                            changed,
                        },
                        direct_budget,
                    )
                    .map_err(|error| match error {
                        aw_tools::toolset::ToolsetError::ResultLimit => {
                            Error::Limit("Job cancellation receipt exceeds current result budget")
                        }
                        _ => Error::Protocol("cannot render typed Job cancellation receipt"),
                    })?;
                    Ok(ToolOutput::text(content))
                }
                JobToolKind::Restart => {
                    let source = Self::id(arguments)?;
                    let (decision, started) = self.runtime.restart_graph(&ctx, source)?;
                    match decision {
                        crate::job_host::AdmissionDecision::New(id)
                        | crate::job_host::AdmissionDecision::Existing(id) => {
                            if let Some(started) = started {
                                drop(started.task);
                            }
                            Ok(ToolOutput::text(format!("running {id}")))
                        }
                        crate::job_host::AdmissionDecision::Unknown => Ok(ToolOutput::error(
                            "unknown restart; do not retry automatically",
                        )),
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    mod turn_list;
    use super::*;
    use crate::agent_jobs::{
        AgentChildLifecycle, AgentChildStatus, AgentChildrenPage, AgentJobListItem,
        AgentJobListPage, AgentJobListRequest,
    };
    use crate::job_host::FiniteJobProvenance;
    use crate::job_runtime::AgentListHost;
    use crate::{configure, LocalToolOptions, ToolMode};
    use aw_agent_core::{
        Agent, AgentOptions, CancellationToken, CompletionFuture, DeltaSink, Message, PrincipalId,
        Provider, ToolSource,
    };
    use aw_tools::filesystem::job_manager::Limits;
    use aw_tools::jobs_list::{AgentTreeItem, AgentTreePage};
    use std::{fs, path::PathBuf};

    #[test]
    fn job_list_rows_fit_atomically_and_advance_live_offset() {
        use aw_tools::filesystem::{
            job::Lifecycle,
            job_manager::{ListPage, Snapshot},
        };
        let row = |id: &str| Snapshot {
            id: id.into(),
            label: "graph".into(),
            lifecycle: Lifecycle::Running,
            stop_reason: None,
            journal_unknown: false,
            sequence: 1,
            finished: 1,
            total: 4,
            summary: None,
            detail: None,
        };
        let first = row("j11111111111111111111111111111111");
        let second = row("j22222222222222222222222222222222");
        let first_line = first.list_row();
        let budget = first_line.len() + "\nmore offset=8".len();
        let rendered = JobControl::render_list_page(
            ListPage {
                jobs: vec![first, second],
                next_offset: Some(9),
            },
            7,
            budget,
        )
        .unwrap();
        assert_eq!(rendered, format!("{first_line}\nmore offset=8"));
        assert!(rendered.len() <= budget);
        assert!(JobControl::render_list_page(
            ListPage {
                jobs: vec![row("j33333333333333333333333333333333")],
                next_offset: Some(1),
            },
            0,
            1,
        )
        .is_err());
    }

    #[test]
    fn job_output_projection_fits_budget_and_keeps_raw_offsets() {
        use aw_tools::filesystem::job_manager::OutputPage;
        let page = OutputPage {
            offset: 0,
            bytes: vec![0xff; 100],
            next_offset: None,
            writer_finished: true,
            truncated: false,
            total_bytes: 100,
            retained_bytes: 100,
        };
        let rendered = JobControl::render_output_page(&page, 0, "base64", 80).unwrap();
        assert!(rendered.len() <= 80);
        let mut lines = rendered.lines();
        let encoded = lines.next().unwrap();
        let raw = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap();
        assert!(!raw.is_empty() && raw.len() < 100);
        assert_eq!(
            lines.next(),
            Some(format!("more offset={}", raw.len()).as_str())
        );

        let schema = job_output_parameters_with_limit(4096);
        assert_eq!(schema["properties"]["max_output_bytes"]["maximum"], 4096);
    }

    fn handoff_job_id(content: &str) -> &str {
        let reference = content
            .split_whitespace()
            .next()
            .expect("handoff receipt needs canonical ref");
        if let Some(flat) = reference.strip_prefix("j:") {
            return flat.split('/').next().expect("flat Job ref has a handle");
        }
        reference
            .rsplit_once("/j:")
            .map(|(_, id)| id)
            .expect("handoff receipt needs finite Job segment")
    }

    struct UnusedProvider;
    impl Provider for UnusedProvider {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            _sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    fn fixture() -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext) {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let root =
            std::env::temp_dir().join(format!("aw-batch-tool-{}-{suffix}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor.clone(), &tools)
            .unwrap()
            .build()
            .unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits::default(),
        )
        .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "batch-call".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            execution_scope: None,
            live_step_gate: None,
        };
        (root, agent, runtime, ctx)
    }

    #[test]
    fn failed_inline_retirement_keeps_handoff_guard_armed_and_exposes_same_job() {
        let (root, _agent, runtime, ctx) = fixture();
        let host = runtime.host_for(&ctx).unwrap();
        let prepared = host
            .prepare(
                &ctx,
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        assert!(matches!(
            host.manager().get(&id),
            Err(aw_tools::filesystem::job_manager::Error::NotExposed)
        ));
        {
            let mut handoff = HandoffGuard::new(host.clone(), id.clone());
            assert!(
                handoff.retire_inline().is_err(),
                "a running hidden Job is not eligible for optimistic retirement"
            );
        }
        let snapshot = host.manager().get(&id).unwrap();
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    fn shell_fixture() -> (
        PathBuf,
        Agent,
        Arc<JobRuntime>,
        ToolContext,
        Arc<shell::NativeShell>,
    ) {
        shell_fixture_with_containment(Default::default())
    }

    #[cfg(unix)]
    fn shell_fixture_with_containment(
        containment: crate::process::ContainmentRequirement,
    ) -> (
        PathBuf,
        Agent,
        Arc<JobRuntime>,
        ToolContext,
        Arc<shell::NativeShell>,
    ) {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let root =
            std::env::temp_dir().join(format!("aw-job-shell-tool-{}-{suffix}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let bash = std::env::var_os("AW_BASH")
            .map(PathBuf::from)
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|path| path.is_file())
            })
            .unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let mut tools = LocalToolOptions::new(&root, ToolMode::Trusted);
        tools.bash = Some(bash.clone());
        tools.local_process_containment = containment;
        let configured = crate::configure_with_runtime(builder, actor.clone(), &tools).unwrap();
        let agent = configured.builder.build().unwrap();
        let runtime = configured.job_runtime.unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        let shell = Arc::new(
            shell::NativeShell::new(root.canonicalize().unwrap(), bash)
                .unwrap()
                .requiring_containment(containment),
        );
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "shell-call".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Process,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            execution_scope: None,
            live_step_gate: None,
        };
        (root, agent, runtime, ctx, shell)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn graph_owned_background_process_holds_scope_until_terminal() {
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        let invocation_scope = aw_agent_core::InvocationScope {
            session_id: "fixture-session".into(),
            branch_id: "main".into(),
        };
        aw_agent_core::InvocationScopeLifecycle::replace_scope(
            runtime.as_ref(),
            None,
            Some(&invocation_scope),
        )
        .unwrap();
        ctx.scope = Some(invocation_scope.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                invocation_scope.session_id.clone(),
                invocation_scope.branch_id.clone(),
            )
            .unwrap(),
        );
        let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:outer/n:1",
            CancellationToken::new(),
        )
        .unwrap();
        ctx.execution_scope = Some(scope.clone());
        ctx.call_id = "scoped-background-process".into();
        let tool = JobShell::new(runtime.clone(), shell);
        let receipt = tool
            .execute(
                ctx.clone(),
                &json!({
                    "command":"sleep 0.2; printf done",
                    "background":true
                }),
            )
            .await
            .unwrap();
        assert!(!receipt.is_error, "{}", receipt.content);
        assert_eq!(
            scope.active(),
            1,
            "background Process must keep the owning Graph-node scope live after handoff"
        );
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while scope.active() != 0 {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!scope.is_unresolved());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn direct_job_shell_preserves_fast_aw_result_shape_and_retires_hidden_job() {
        let (root, _agent, runtime, ctx, shell) = shell_fixture();
        let tool = JobShell::new(runtime.clone(), shell);
        let output = tool
            .execute(
                ctx.clone(),
                &json!({"command":"printf direct-out; printf direct-err >&2"}),
            )
            .await
            .unwrap();
        assert!(!output.is_error);
        assert!(output
            .content
            .starts_with("exit: 0\nstdout:\ndirect-out\nstderr:\ndirect-err"));
        assert!(runtime
            .host_for(&ctx)
            .unwrap()
            .manager()
            .list(0, 64)
            .unwrap()
            .jobs
            .is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn configured_shell_containment_refuses_direct_finite_and_graph_launches() {
        use crate::process::ContainmentRequirement;
        let (root, _agent, runtime, mut ctx, shell) =
            shell_fixture_with_containment(ContainmentRequirement::ClosedDescendants);
        let arguments = json!({"command":"printf spawned > marker"});
        let denial = "required closed descendant containment is unavailable";
        // The standalone executor uses the same minimum as the Job executor.
        assert!(matches!(
            shell.execute(ctx.clone(), &arguments).await,
            Err(Error::Denied(message)) if message == denial
        ));
        let direct = JobShell::new(runtime.clone(), shell.clone());
        let output = direct.execute(ctx.clone(), &arguments).await.unwrap();
        assert!(
            output.is_error && output.content.contains(denial),
            "{}",
            output.content
        );
        // The background finite constructor and a multi-node Graph both retain
        // exact no-launch facts under the original Job and output owners.
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let host = runtime.host_for(&ctx).unwrap();
        let strict_binding = shell.runtime_binding().unwrap();
        let graph = Batch::new(runtime.clone());
        ctx.call_id = "strict-finite".into();
        let finite = direct
            .execute(
                ctx.clone(),
                &json!({
                    "command":"printf spawned > marker", "background":true
                }),
            )
            .await
            .unwrap();
        ctx.call_id = "strict-graph".into();
        ctx.effect = ToolEffect::Control;
        let batch = graph
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[["bash",arguments],["bash",{"command":"printf spawned > graph-marker"},"*"]],
                    "background":true
                }),
            )
            .await
            .unwrap();
        for (receipt, nodes) in [(finite, 1), (batch, 2)] {
            let id = handoff_job_id(&receipt.content).to_owned();
            let _ = wait_terminal(&get, ctx.clone(), &id).await;
            let snapshot = host.manager().runtime_snapshot(&id).unwrap();
            assert_eq!(snapshot.summary.unwrap().0, Primary::Fail);
            assert_eq!(snapshot.finished, nodes);
            assert!(!snapshot.journal_unknown);
            for plan in host.manager().plans(&id).unwrap() {
                assert_eq!(plan.runtime_binding(), strict_binding);
            }
            for coordinate in 1..=nodes {
                assert!(host
                    .manager()
                    .process_terminal(&id, coordinate)
                    .unwrap()
                    .is_none());
                for stream in [OutputStream::Stdout, OutputStream::Stderr] {
                    let (summary, finished) = host
                        .manager()
                        .output_summary(&id, coordinate, stream)
                        .unwrap();
                    assert!(finished);
                    assert_eq!(summary.total_bytes, 0);
                }
                let result = host
                    .manager()
                    .output_page(&id, coordinate, OutputStream::Result, 0, 4096)
                    .unwrap();
                assert!(String::from_utf8_lossy(&result.bytes).contains(denial));
            }
        }
        assert!(!root.join("marker").exists());
        assert!(!root.join("graph-marker").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn direct_job_shell_explicit_cancel_exposes_and_cancels_same_job() {
        let (root, _agent, runtime, ctx, shell) = shell_fixture();
        let tool = JobShell::new(runtime.clone(), shell);
        let args = json!({"command":"while :; do :; done","timeout_secs":10});
        let cancel = ctx.cancellation.clone();
        let (result, ()) = tokio::join!(tool.execute(ctx.clone(), &args), async move {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            cancel.cancel();
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        let list = JobControl::new(runtime.clone(), JobToolKind::List)
            .execute(ctx.clone(), &json!({}))
            .await
            .unwrap();
        let id = list
            .content
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().next())
            .expect("cancelled direct shell must expose its Job")
            .to_owned();
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let rendered = wait_terminal(&get, ctx.clone(), &id).await;
        assert!(rendered.starts_with("cancelled bash "));
        assert!(rendered.contains("stop=cancelled"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn direct_job_shell_dropped_response_hands_off_without_cancelling_process() {
        let (root, _agent, runtime, ctx, shell) = shell_fixture();
        let tool = JobShell::new(runtime.clone(), shell);
        let args = json!({"command":"sleep 0.08; printf done"});
        let timed = tokio::time::timeout(
            std::time::Duration::from_millis(10),
            tool.execute(ctx.clone(), &args),
        )
        .await;
        assert!(
            timed.is_err(),
            "fixture must abandon the tool future before process exit"
        );
        let list = JobControl::new(runtime.clone(), JobToolKind::List)
            .execute(ctx.clone(), &json!({}))
            .await
            .unwrap();
        let id = list
            .content
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().next())
            .expect("abandoned direct shell must expose its Job")
            .to_owned();
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        assert_eq!(
            wait_terminal(&get, ctx.clone(), &id).await,
            "ok bash exit=0"
        );
        let stdout = JobControl::new(runtime.clone(), JobToolKind::Output)
            .execute(ctx.clone(), &json!({"id":id}))
            .await
            .unwrap();
        assert_eq!(stdout.content, "done");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn job_start_and_restart_accept_shellnodes_with_stdout_default() {
        let (root, _agent, runtime, mut ctx, _shell) = shell_fixture();
        ctx.call_id = "shell-start".into();
        let start = JobControl::new(runtime.clone(), JobToolKind::Start);
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let output = JobControl::new(runtime.clone(), JobToolKind::Output);
        let ack = JobControl::new(runtime.clone(), JobToolKind::Ack);
        let restart = JobControl::new(runtime.clone(), JobToolKind::Restart);
        let started = start
            .execute(
                ctx.clone(),
                &json!({"ops":[["bash",{"command":"printf shell-start"}]]}),
            )
            .await
            .unwrap();
        let id = started
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        assert_eq!(
            wait_terminal(&get, ctx.clone(), &id).await,
            "ok bash exit=0"
        );
        assert_eq!(
            output
                .execute(ctx.clone(), &json!({"id":id}))
                .await
                .unwrap()
                .content,
            "shell-start"
        );
        let result = output
            .execute(ctx.clone(), &json!({"id":id,"stream":"result"}))
            .await
            .unwrap();
        assert!(result.content.starts_with("ok exit=0"));
        let acknowledged = ack
            .execute(
                ctx.clone(),
                &json!({"id":id,"stream":"result","offset":result.content.len()}),
            )
            .await
            .unwrap();
        assert!(acknowledged.content.starts_with("j:"));
        assert!(acknowledged.content.contains(" ok ack="));
        assert!(output
            .execute(ctx.clone(), &json!({"id":id,"stream":"result"}))
            .await
            .is_err());
        assert_eq!(
            wait_terminal(&get, ctx.clone(), &id).await,
            "ok bash exit=0",
            "process terminal metadata must survive result payload ACK"
        );

        ctx.call_id = "shell-restart".into();
        ctx.effect = ToolEffect::Write;
        let restarted = restart
            .execute(ctx.clone(), &json!({"id":id}))
            .await
            .unwrap();
        let restarted_id = restarted
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        assert_ne!(restarted_id, id);
        let host = runtime.host_for(&ctx).unwrap();
        assert_eq!(host.manager().finite_kind(&id), Ok(FiniteJobKind::Graph));
        assert_eq!(
            host.manager().finite_kind(&restarted_id),
            Ok(FiniteJobKind::Graph)
        );
        assert_eq!(
            wait_terminal(&get, ctx.clone(), &restarted_id).await,
            "ok bash exit=0"
        );
        assert_eq!(
            output
                .execute(ctx, &json!({"id":restarted_id}))
                .await
                .unwrap()
                .content,
            "shell-start"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn direct_job_shell_hands_off_when_fast_result_exceeds_host_result_ceiling() {
        let (root, agent, _runtime, mut ctx, shell) = shell_fixture();
        let tool_limits = crate::LocalToolLimits {
            result_bytes: 8 * 1024,
            ..Default::default()
        };
        let tool_limits = tool_limits.validate().unwrap();
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            tool_limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                runtime_session,
                runtime_branch,
            )
            .unwrap(),
        );
        runtime.register_shell(shell.clone()).unwrap();
        let tool = JobShell::new(runtime.clone(), shell);
        let output = tool
            .execute(
                ctx.clone(),
                &json!({"command":"head -c 6000 /dev/zero | tr '\\0' x; head -c 6000 /dev/zero | tr '\\0' y >&2"}),
            )
            .await
            .unwrap();
        assert!(
            output.content.starts_with("j:") && output.content.contains(" bash settled "),
            "{}",
            output.content
        );
        assert!(output.content.len() <= tool_limits.result_bytes);
        let id = handoff_job_id(&output.content).to_owned();
        let stdout = JobControl::new(runtime.clone(), JobToolKind::Output)
            .execute(ctx.clone(), &json!({"id":id,"stream":"stdout"}))
            .await
            .unwrap();
        assert_eq!(stdout.content.len(), 6000);
        let stderr = JobControl::new(runtime, JobToolKind::Output)
            .execute(ctx, &json!({"id":id,"stream":"stderr"}))
            .await
            .unwrap();
        assert_eq!(stderr.content.len(), 6000);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn direct_job_shell_preserves_nonzero_tool_error_compatibility() {
        let (root, _agent, runtime, ctx, shell) = shell_fixture();
        let tool = JobShell::new(runtime.clone(), shell);
        let output = tool
            .execute(ctx, &json!({"command":"printf nope; exit 7"}))
            .await
            .unwrap();
        assert!(output.is_error);
        assert!(output.content.starts_with("exit: 7\nstdout:\nnope"));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn graph_owned_direct_batch_rejects_before_job_admission() {
        let (root, _agent, runtime, mut ctx) = fixture();
        ctx.execution_scope = Some(
            aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                "/d:0/i:0/p:0/a:0/t:1/j:outer/n:1",
                CancellationToken::new(),
            )
            .unwrap(),
        );
        let tool = Batch::new(runtime.clone());
        let arguments = json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let result = tool.execute(ctx.clone(), &arguments).await;
        assert!(matches!(
            result,
            Err(Error::Denied(
                "batch cannot start while this work is owned by an active Graph node"
            ))
        ));
        assert!(
            runtime
                .host_for(&ctx)
                .unwrap()
                .manager()
                .list(0, 64)
                .unwrap()
                .jobs
                .is_empty(),
            "nested batch denial must happen before Job admission"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn batch_returns_exact_inline_graph_and_retires_hidden_job() {
        let (root, _agent, runtime, ctx) = fixture();
        let tool = Batch::new(runtime.clone());
        let output = tool
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        assert_eq!(output.content, "1\na\n\n\nok");
        assert!(!output.is_error);
        assert_eq!(
            runtime
                .host_for(&ctx)
                .unwrap()
                .manager()
                .list(0, 64)
                .unwrap()
                .jobs
                .len(),
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn configured_batch_result_ceiling_hands_off_instead_of_using_global_limit() {
        let (root, agent, _runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "A".repeat(3_000)).unwrap();
        fs::write(root.join("b.txt"), "B".repeat(3_000)).unwrap();
        fs::write(root.join("c.txt"), "C".repeat(3_000)).unwrap();
        let limits = crate::LocalToolLimits {
            result_bytes: 8 * 1024,
            ..Default::default()
        };
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                runtime_session,
                runtime_branch,
            )
            .unwrap(),
        );
        let batch = Batch::new(runtime.clone());
        let receipt = batch
            .execute(
                ctx.clone(),
                &json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false},"*"],
                    ["read",{"path":"b.txt","numbered":false},"*"],
                    ["read",{"path":"c.txt","numbered":false},"*"]
                ]}),
            )
            .await
            .unwrap();
        assert!(
            receipt.content.starts_with("j:") && receipt.content.contains(" settled "),
            "{}",
            receipt.content
        );
        let id = handoff_job_id(&receipt.content);
        assert!(runtime.host_for(&ctx).unwrap().manager().get(id).is_ok());
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn oversized_completed_batch_hands_off_same_terminal_job_for_paging() {
        let (root, _agent, runtime, mut ctx) = fixture();
        for (name, byte) in [
            ("a.txt", 'A'),
            ("b.txt", 'B'),
            ("c.txt", 'C'),
            ("d.txt", 'D'),
            ("e.txt", 'E'),
        ] {
            let mut content = byte.to_string().repeat(30_000);
            content.push('\n');
            fs::write(root.join(name), content).unwrap();
        }
        ctx.call_id = "large-batch".into();
        let batch_tool = Batch::new(runtime.clone());
        let receipt = batch_tool
            .execute(
                ctx.clone(),
                &json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false},"*"],
                    ["read",{"path":"b.txt","numbered":false},"*"],
                    ["read",{"path":"c.txt","numbered":false},"*"],
                    ["read",{"path":"d.txt","numbered":false},"*"],
                    ["read",{"path":"e.txt","numbered":false},"*"]
                ]}),
            )
            .await
            .unwrap();
        assert!(
            receipt.content.starts_with("j:") && receipt.content.contains(" graph settled "),
            "{}",
            receipt.content
        );
        let id = handoff_job_id(&receipt.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let status = host.manager().get(&id).unwrap();
        assert_eq!(status.summary, Some((Primary::Ok, false, false)));
        let output = JobControl::new(runtime.clone(), JobToolKind::Output)
            .execute(
                ctx,
                &json!({"id":id,"node":1,"max_output_bytes":aw_tools::task_ops::MAX_TASK_OUTPUT_PAGE,"encoding":"text"}),
            )
            .await
            .unwrap();
        assert_eq!(output.content.len(), 30_001);
        assert!(output.content.starts_with(&"A".repeat(100)));
        assert!(output.content.ends_with('\n'));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn live_invocation_budget_hands_off_graph_and_pages_retained_full_result() {
        let (root, _agent, runtime, mut ctx) = fixture();
        let expected = "A".repeat(3000);
        fs::write(root.join("large.txt"), &expected).unwrap();
        ctx.call_id = "tight-live-batch".into();
        ctx.result_budget_bytes = 512;
        let batch = Batch::new(runtime.clone());
        let receipt = batch
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"large.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        assert!(receipt.content.len() <= ctx.result_budget_bytes);
        assert!(
            receipt.content.starts_with("j:") && receipt.content.contains(" settled "),
            "{}",
            receipt.content
        );
        let id = handoff_job_id(&receipt.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let retained = host
            .manager()
            .output_page(&id, 1, OutputStream::Result, 0, 4096)
            .unwrap();
        assert_eq!(retained.bytes, expected.as_bytes());

        let output = JobControl::new(runtime.clone(), JobToolKind::Output);
        let mut offset = 0u64;
        let mut reconstructed = String::new();
        loop {
            let page = output
                .execute(
                    ctx.clone(),
                    &json!({
                        "id":id,"node":1,"offset":offset,
                        "max_output_bytes":4096,"encoding":"text"
                    }),
                )
                .await
                .unwrap();
            assert!(page.content.len() <= ctx.result_budget_bytes);
            let marker = page
                .content
                .lines()
                .last()
                .and_then(|line| line.strip_prefix("more offset="))
                .and_then(|value| value.parse::<u64>().ok());
            match marker {
                Some(next) => {
                    assert!(next > offset);
                    let suffix = format!("\nmore offset={next}");
                    let data = page.content.strip_suffix(&suffix).unwrap_or(&page.content);
                    reconstructed.push_str(data);
                    offset = next;
                }
                None => {
                    reconstructed.push_str(&page.content);
                    break;
                }
            }
        }
        assert_eq!(reconstructed, expected);
        let _ = fs::remove_dir_all(root);
    }

    async fn wait_terminal(tool: &JobControl, mut ctx: ToolContext, id: &str) -> String {
        ctx.call_id = format!("get-{id}");
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                let output = tool.execute(ctx.clone(), &json!({"id":id})).await.unwrap();
                if !output.content.starts_with("running ")
                    && !output.content.starts_with("cancelling ")
                    && !output.content.starts_with("revoking ")
                {
                    return output.content;
                }
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("Job did not settle before the bounded test deadline")
    }

    #[tokio::test]
    async fn memory_job_start_duplicate_delivery_returns_same_job_id() {
        let (root, _agent, runtime, mut ctx) = fixture();
        ctx.call_id = "same-start".into();
        let start = JobControl::new(runtime.clone(), JobToolKind::Start);
        let args = json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let first = start.execute(ctx.clone(), &args).await.unwrap();
        let second = start.execute(ctx.clone(), &args).await.unwrap();
        let first_id = first.content.split_whitespace().nth(1).unwrap();
        let second_id = second.content.split_whitespace().nth(1).unwrap();
        assert_eq!(first_id, second_id);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn memory_batch_duplicate_after_inline_retirement_is_unknown_not_reexecuted() {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let root =
            std::env::temp_dir().join(format!("aw-batch-replay-{}-{suffix}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "old").unwrap();
        fs::write(root.join("b.txt"), "left").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::Workspace);
        let agent = configure(builder, actor.clone(), &tools)
            .unwrap()
            .build()
            .unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits::default(),
        )
        .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "same-batch".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            execution_scope: None,
            live_step_gate: None,
        };
        let batch = Batch::new(runtime);
        let args = json!({"ops":[
            ["edit",{"path":"a.txt","edits":[["old","new"]]}],
            ["edit",{"path":"b.txt","edits":[["left","right"]]}]
        ]});
        let first = batch.execute(ctx.clone(), &args).await.unwrap();
        assert!(!first.is_error, "{}", first.content);
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "new");
        assert_eq!(fs::read_to_string(root.join("b.txt")).unwrap(), "right");
        let second = batch.execute(ctx, &args).await.unwrap();
        assert!(second.is_error);
        assert!(second.content.starts_with("unknown batch Job admission"));
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "new");
        assert_eq!(fs::read_to_string(root.join("b.txt")).unwrap(), "right");
        let _ = fs::remove_dir_all(root);
    }

    /// An authenticated Actor can narrow a peer tool without revoking the
    /// registered current ToolPolicy grant. It remains live after capture.
    struct LiveEnvelopeGate {
        read: std::sync::atomic::AtomicBool,
        ack: std::sync::atomic::AtomicBool,
    }
    impl aw_agent_core::control::AgentStepGate for LiveEnvelopeGate {
        fn with_authorized_tool_commits(
            &self,
            bindings: &[&aw_agent_core::tool::ToolBindingSnapshot],
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            // This fixture always allows status; its mutable payload switch is
            // the single authority fact used by combined status/tail projection.
            for binding in bindings {
                self.allow_tool(&binding.name, &binding.source, &binding.effect)?;
            }
            commit()
        }

        fn with_authorized_tool_commit(
            &self,
            name: &str,
            source: &aw_agent_core::ToolSource,
            effect: &aw_agent_core::ToolEffect,
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            // Test-only live permission switch; production controller holds
            // the authoritative Actor runtime mutex for the whole effect.
            self.allow_tool(name, source, effect)?;
            commit()
        }

        fn checkpoint<'a>(
            &'a self,
            _turn_id: u64,
            _round: u32,
            _point: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(
            &self,
            name: &str,
            _source: &aw_agent_core::ToolSource,
            effect: &aw_agent_core::ToolEffect,
        ) -> aw_agent_core::Result<()> {
            use std::sync::atomic::Ordering;
            let ok = match name {
                "jobs_get" if *effect == ToolEffect::Read => true,
                "jobs_read" if *effect == ToolEffect::Read => self.read.load(Ordering::Acquire),
                "jobs_ack" if *effect == ToolEffect::Control => self.ack.load(Ordering::Acquire),
                _ => false,
            };
            ok.then_some(()).ok_or(aw_agent_core::Error::Denied(
                "current Actor Envelope forbids this exact peer tool",
            ))
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unknown_journal_get_returns_promptly_and_read_wait_does_not_claim_eof() {
        use aw_tools::filesystem::{
            job::{JournalError, NodeState},
            job_manager::Error as SharedError,
        };
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "unknown-journal-observer".into();
        let started = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({
                    "command":"sleep 0.90; printf late", "background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(300);
        loop {
            if matches!(
                host.manager().node_state(&id, 1).unwrap(),
                NodeState::Running { .. }
            ) {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "Process did not start"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let current = host.manager().get(&id).unwrap();
        assert_eq!(
            host.manager().cancel(&id, current.sequence + 1, |_, _| Err(
                JournalError::OutcomeUnknown
            ),),
            Err(SharedError::Job(
                aw_tools::filesystem::job::Error::JournalUnknown
            ))
        );
        assert!(host.manager().get(&id).unwrap().journal_unknown);
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running,
            "journal uncertainty cannot claim terminal execution"
        );

        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(350),
            get.execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"tail":0,"wait_ms":1200
                }),
            ),
        )
        .await
        .expect("journal-fenced get must not wait for settlement")
        .unwrap();
        assert!(result.content.contains("unknown"), "{}", result.content);
        assert!(
            result.content.contains("journal=unknown"),
            "{}",
            result.content
        );
        assert!(!result.content.contains("settled"), "{}", result.content);

        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let rejected = tokio::time::timeout(
            std::time::Duration::from_millis(350),
            read.execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"stdout","offset":0,"limit":128,"wait_ms":1200
                }),
            ),
        )
        .await
        .expect("unready output must not wait to deadline after journal fence");
        assert!(
            matches!(
                rejected,
                Err(Error::Conflict(
                    "Job journal outcome unknown; reconcile before waiting for output"
                ))
            ),
            "{rejected:?}"
        );

        tokio::time::sleep(std::time::Duration::from_millis(950)).await;
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_jobs_get_waits_for_settlement_not_output_or_revision() {
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "wait-settlement".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({"command":"printf early; sleep 0.30; printf late", "background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        // A short deadline returns the current status, even if output arrived
        // and the original rev=1 is stale. It is not a revision wait.
        let deadline = get
            .execute(
                ctx.clone(),
                &json!({"ref":reference,"rev":1,"wait_ms":35,"tail":0}),
            )
            .await
            .unwrap();
        assert!(deadline.content.contains("running"), "{}", deadline.content);

        let settled = get
            .execute(
                ctx.clone(),
                &json!({"ref":reference,"rev":1,"wait_ms":1500,"tail":0}),
            )
            .await
            .unwrap();
        assert!(settled.content.contains("settled"), "{}", settled.content);
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_job_wait_cancellation_does_not_cancel_the_underlying_process() {
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "wait-cancel".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({"command":"sleep 0.55; printf survived", "background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);

        let mut observer = ctx.clone();
        observer.cancellation = CancellationToken::new();
        let cancel = observer.cancellation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            cancel.cancel();
        });
        assert!(matches!(
            get.execute(
                observer,
                &json!({
                    "ref":reference, "tail":0, "wait_ms":1100,
                })
            )
            .await,
            Err(Error::Cancelled)
        ));

        let mut observer = ctx.clone();
        observer.cancellation = CancellationToken::new();
        let cancel = observer.cancellation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            cancel.cancel();
        });
        assert!(matches!(
            read.execute(
                observer,
                &json!({
                    "ref":reference, "view":"stdout", "offset":0,
                    "limit":64, "wait_ms":1100,
                })
            )
            .await,
            Err(Error::Cancelled)
        ));
        // A separate observer's cancellation must not cancel or ACK the
        // actual Process. The original execution still settles normally.
        let complete = get
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference, "tail":0, "wait_ms":1100
                }),
            )
            .await
            .unwrap();
        assert!(complete.content.contains("settled"), "{}", complete.content);
        let data = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference, "view":"stdout", "offset":0,
                    "limit":64, "wait_ms":0,
                }),
            )
            .await
            .unwrap();
        assert_eq!(data.content, "survived");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn node_get_waits_for_its_own_settlement_without_waiting_for_graph_root() {
        let (root, _agent, runtime, mut ctx, _shell) = shell_fixture();
        ctx.call_id = "wait-graph-node".into();
        let handoff = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[
                ["bash",{"command":"printf first"},"*"],
                ["bash",{"command":"sleep 0.65; printf second"},"*"]
            ],"background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let node = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let root_ref = host.execution_ref(&id, None).unwrap().canonical();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let first = get
            .execute(
                ctx.clone(),
                &json!({
                    "ref":node,"rev":1,"wait_ms":1500,"tail":0
                }),
            )
            .await
            .unwrap();
        assert!(first.content.contains("settled"), "{}", first.content);
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running,
            "a settled node should not require unrelated sibling settlement"
        );
        let whole = get
            .execute(
                ctx.clone(),
                &json!({
                    "ref":root_ref,"rev":1,"wait_ms":1500,"tail":0
                }),
            )
            .await
            .unwrap();
        assert!(whole.content.contains("settled"), "{}", whole.content);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn skipped_node_read_does_not_wait_for_sibling() {
        let (root, _agent, runtime, mut ctx, _shell) = shell_fixture();
        fs::write(root.join("a.txt"), "a").unwrap();
        ctx.call_id = "skipped-node-read".into();
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[
                        ["bash", {"command":"false"}, "*"],
                        ["read", {"path":"a.txt","numbered":false}, "1.ok"],
                        ["bash", {"command":"sleep 1.2; printf sibling"}, "*"]
                    ],
                    "background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let node = host.execution_ref(&id, Some(2)).unwrap().canonical();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let status = get
            .execute(ctx.clone(), &json!({"ref":node,"tail":0,"wait_ms":1000}))
            .await
            .unwrap();
        assert!(status.content.contains("settled"), "{}", status.content);
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running
        );
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let outcome = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            read.execute(
                ctx.clone(),
                &json!({
                    "ref":node,"view":"result","offset":0,"limit":64,"wait_ms":1200
                }),
            ),
        )
        .await
        .expect("settled node read must not wait for sibling");
        assert!(matches!(
            outcome,
            Err(Error::Denied("Job output view is unavailable"))
        ));
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running
        );
        // Finish an exact settled Skip with no output streams while its
        // independent sibling still runs. No false missing-output error.
        ctx.effect = ToolEffect::Control;
        let ack =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Ack);
        let finished = ack
            .execute(ctx.clone(), &json!({"ref":node}))
            .await
            .unwrap();
        let (receipt, provenance) = finished.content.split_once(" provenance=").unwrap();
        assert!(receipt.starts_with("j:"));
        assert!(receipt.ends_with(" unchanged ack=all released=true"));
        let provenance: serde_json::Value = serde_json::from_str(provenance).unwrap();
        let expected = host.finite_job_provenance(&id).unwrap();
        assert_eq!(
            provenance,
            json!({
                "job": expected.canonical_job_ref,
                "agent": expected.original_agent_ref,
                "turn": expected.original_turn,
                "actor": expected.initiating_actor,
            })
        );
        let again = ack
            .execute(ctx.clone(), &json!({"ref":node}))
            .await
            .unwrap();
        assert_eq!(again.content, finished.content);
        assert!(
            ack.execute(ctx.clone(), &json!({"ref":node,"view":"result"}))
                .await
                .is_err(),
            "an explicit nonexistent output stream is still invalid"
        );
        let root_ref = host.execution_ref(&id, None).unwrap().canonical();
        let whole = get
            .execute(
                ctx.clone(),
                &json!({"ref":root_ref,"tail":0,"wait_ms":1500}),
            )
            .await
            .unwrap();
        assert!(whole.content.contains("settled"), "{}", whole.content);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn late_attached_graph_result_wakes_reader_and_only_credits_delivery() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, mut ctx, _shell) = shell_fixture();
        fs::write(root.join("a.txt"), "late-result").unwrap();
        ctx.call_id = "late-attach-graph".into();
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[
                        ["bash",{"command":"sleep 0.30"},"*"],
                        ["read",{"path":"a.txt","numbered":false},"1.ok"]
                    ],"background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let node = host.execution_ref(&id, Some(2)).unwrap().canonical();
        assert!(
            matches!(
                host.manager().output_summary(&id, 2, OutputStream::Result),
                Err(aw_tools::filesystem::job_manager::Error::OutputMissing)
            ),
            "dependent result must not be attached before predecessor completes"
        );
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            read.execute(
                ctx.clone(),
                &json!({
                    "ref":node,"view":"result","offset":0,"limit":128,"wait_ms":1500
                }),
            ),
        )
        .await
        .expect("late output attachment must wake the reader")
        .unwrap();
        assert_eq!(output.content, "late-result");
        let owner = host.manager().job_output_owner(&id).unwrap();
        let state = host
            .manager()
            .output_owner_state(&id, 2, OutputStream::Result, owner)
            .unwrap();
        assert_eq!(state.through, 0, "delivery is not an ACK");
        assert!(!state.acknowledged);
        // A successful page makes exactly its projected raw prefix eligible
        // for an *explicit* ACK; the page itself does not acknowledge.
        host.manager()
            .acknowledge_delivered_output(
                &id,
                2,
                OutputStream::Result,
                owner,
                b"late-result".len() as u64,
            )
            .unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn revoking_read_during_stream_wait_prevents_secret_delivery_or_credit() {
        use aw_tools::filesystem::job_manager::OutputStream;
        use std::sync::atomic::{AtomicBool, Ordering};
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "revoke-mid-wait".into();
        let started = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({
                    "command":"sleep 0.35; printf NEVER_DELIVER",
                    "background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();
        let gate = Arc::new(LiveEnvelopeGate {
            read: AtomicBool::new(true),
            ack: AtomicBool::new(false),
        });
        ctx.live_step_gate = Some(gate.clone());
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let observer = tokio::spawn(async move {
            read.execute(
                ctx,
                &json!({
                    "ref":reference,"view":"stdout","offset":0,"limit":128,"wait_ms":1500
                }),
            )
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        gate.read.store(false, Ordering::Release);
        let rejected = tokio::time::timeout(std::time::Duration::from_secs(2), observer)
            .await
            .expect("read wait must finish on byte arrival")
            .unwrap();
        assert!(
            matches!(
                rejected,
                Err(Error::Denied("Job payload authority revoked while waiting"))
                    | Err(Error::Denied(
                        "Job output authority revoked before delivery"
                    ))
                    | Err(Error::Denied("Job payload authority is not live"))
            ),
            "{rejected:?}"
        );
        let owner = host.manager().job_output_owner(&id).unwrap();
        let state = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Stdout, owner)
            .unwrap();
        assert_eq!(state.through, 0);
        assert!(!state.acknowledged);
        assert_eq!(
            host.manager()
                .acknowledge_delivered_output(&id, 1, OutputStream::Stdout, owner, 1),
            Err(aw_tools::filesystem::job_manager::Error::InvalidOutput),
            "revoked waiting read never certifies any secret byte",
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_jobs_read_waits_for_bytes_then_eof_without_ack() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "wait-stream".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({"command":"sleep 0.10; printf chunk-one; sleep 0.28", "background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();
        let owner = host.manager().job_output_owner(&id).unwrap();
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let first = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"stdout","offset":0,
                    "limit":64,"wait_ms":1000
                }),
            )
            .await
            .unwrap();
        assert!(
            !first.is_error && first.content.contains("chunk-one"),
            "{}",
            first.content
        );
        // Waiting/reading does not ACK; only the bounded result projection
        // grants its exact retained prefix.
        let span = b"chunk-one".len() as u64;
        let ack = host.manager().acknowledge_delivered_output(
            &id,
            1,
            OutputStream::Stdout,
            owner,
            span + 1,
        );
        assert!(ack.is_err());

        let eof = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"stdout","offset":span,
                    "limit":64,"wait_ms":1000
                }),
            )
            .await
            .unwrap();
        assert!(!eof.is_error, "{}", eof.content);
        assert_eq!(eof.content, "");
        assert!(
            host.manager()
                .output_summary(&id, 1, OutputStream::Stdout,)
                .unwrap()
                .1,
            "writer must have closed before byte wait finishes"
        );
        assert!(matches!(
            read.execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"stdout","offset":-3,
                    "limit":64,"wait_ms":1
                })
            )
            .await,
            Err(Error::Denied(
                "negative-offset jobs_read is an immediate tail snapshot"
            ))
        ));
        let tail = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"stdout","offset":-3,
                    "limit":64,"wait_ms":0
                }),
            )
            .await
            .unwrap();
        assert_eq!(tail.content, "one");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_get_retains_status_and_tail_grants_across_wait() {
        use crate::finite_job_get::FiniteJobGet;
        use aw_tools::filesystem::job_manager::{Error as JobError, OutputStream};

        for (peer, tail) in [
            ("jobs_get", Some(0)),
            ("jobs_read", Some(64)),
            ("jobs_read", None),
        ] {
            let (root, mut agent, runtime, mut ctx, shell) = shell_fixture();
            ctx.call_id = "native-get-grant-wait".into();
            let handoff = JobShell::new(runtime.clone(), shell)
                .execute(
                    ctx.clone(),
                    &json!({
                        "command":"while [ ! -e release ]; do sleep 0.01; done; printf SECRET_GET",
                        "background":true,"timeout_secs":5
                    }),
                )
                .await
                .unwrap();
            let id = handoff_job_id(&handoff.content).to_owned();
            let host = runtime.host_for(&ctx).unwrap();
            let reference = host.job_ref(&id, None).unwrap().to_string();
            let request = FiniteJobGet {
                tail,
                wait_ms: 2_000,
                ..FiniteJobGet::new(&reference)
            };
            let output = {
                let get = runtime.get_finite(&ctx, request);
                tokio::pin!(get);
                tokio::select! {
                    biased;
                    ready = &mut get => panic!("Get must await the unreleased Process: {ready:?}"),
                    _ = tokio::task::yield_now() => {}
                }
                agent
                    .revoke_registered_source_tool(&ctx.actor, peer, &ToolSource::trusted_host())
                    .unwrap();
                agent
                    .permit_registered_host_tool(ctx.actor.clone(), peer)
                    .unwrap();
                fs::write(root.join("release"), "").unwrap();
                tokio::time::timeout(std::time::Duration::from_secs(3), &mut get)
                    .await
                    .expect("settlement must wake native Get")
            };
            if peer == "jobs_read" && tail.is_none() {
                let status = output.unwrap();
                assert!(status.content.contains("tail=denied"), "{}", status.content);
                assert!(!status.content.contains("SECRET_GET"));
            } else {
                assert!(matches!(output, Err(Error::Denied(_))), "{output:?}");
            }
            let fresh = runtime.get_finite(&ctx, request).await.unwrap();
            assert!(fresh.content.contains("settled"), "{}", fresh.content);
            if peer == "jobs_read" {
                assert!(fresh.content.contains("SECRET_GET"), "{}", fresh.content);
            } else {
                assert!(!fresh.content.contains("SECRET_GET"));
            }
            let owner = host.manager().job_output_owner(&id).unwrap();
            assert_eq!(
                host.manager()
                    .acknowledge_delivered_output(&id, 1, OutputStream::Stdout, owner, 1),
                Err(JobError::InvalidOutput),
                "status tails must not certify an ACK prefix"
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_get_and_read_cancel_observation_without_cancelling_process() {
        use crate::{finite_job_get::FiniteJobGet, finite_job_read::FiniteJobRead};

        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "native-get-cancel-wait".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({
                    "command":"while [ ! -e release ]; do sleep 0.01; done; printf survived",
                    "background":true,"timeout_secs":5
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        for causal in [false, true] {
            let mut observer = ctx.clone();
            observer.cancellation = CancellationToken::new();
            let cancellation = if causal {
                let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                    "/d:0/i:0/p:0/a:0/t:1/j:observer/n:1",
                    CancellationToken::new(),
                )
                .unwrap();
                let cancellation = scope.cancellation().clone();
                observer.execution_scope = Some(scope);
                cancellation
            } else {
                observer.cancellation.clone()
            };
            let observations = async {
                tokio::join!(
                    runtime.get_finite(
                        &observer,
                        FiniteJobGet {
                            tail: Some(0),
                            wait_ms: 2_000,
                            ..FiniteJobGet::new(&reference)
                        }
                    ),
                    runtime.read_finite(
                        &observer,
                        FiniteJobRead {
                            view: Some(OutputStream::Stdout),
                            wait_ms: 2_000,
                            ..FiniteJobRead::new(&reference)
                        }
                    )
                )
            };
            tokio::pin!(observations);
            tokio::select! {
                biased;
                ready = &mut observations => panic!("Observations must await the unreleased Process: {ready:?}"),
                _ = tokio::task::yield_now() => {}
            }
            cancellation.cancel();
            let (status, output) =
                tokio::time::timeout(std::time::Duration::from_millis(500), &mut observations)
                    .await
                    .expect(
                        "both invocation and causal cancellation must end observation promptly",
                    );
            assert!(matches!(status, Err(Error::Cancelled)), "{status:?}");
            assert!(matches!(output, Err(Error::Cancelled)), "{output:?}");
            assert_eq!(
                host.manager().get(&id).unwrap().lifecycle,
                aw_tools::filesystem::job::Lifecycle::Running,
                "observation cancellation cannot cancel the producer"
            );
        }
        assert!(!ctx.cancellation.is_cancelled());
        fs::write(root.join("release"), "").unwrap();
        let status = runtime
            .get_finite(
                &ctx,
                FiniteJobGet {
                    tail: Some(0),
                    wait_ms: 2_000,
                    ..FiniteJobGet::new(&reference)
                },
            )
            .await
            .unwrap();
        assert!(status.content.contains("settled"), "{}", status.content);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_get_rejects_namespace_round_trip_after_wait() {
        use crate::finite_job_get::FiniteJobGet;
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};

        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        let first = InvocationScope {
            session_id: "get-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "get-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        ctx.call_id = "native-get-scope-wait".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({
                    "command":"while [ ! -e release ]; do sleep 0.01; done; printf retained",
                    "background":true,"timeout_secs":5
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        let get = runtime.get_finite(
            &ctx,
            FiniteJobGet {
                tail: Some(0),
                wait_ms: 2_000,
                ..FiniteJobGet::new(&reference)
            },
        );
        tokio::pin!(get);
        tokio::select! {
            biased;
            ready = &mut get => panic!("Get must await the unreleased Process: {ready:?}"),
            _ = tokio::task::yield_now() => {}
        }
        fs::write(root.join("release"), "").unwrap();
        let legacy = JobControl::new(runtime.clone(), JobToolKind::Get);
        let _ = wait_terminal(&legacy, ctx.clone(), &id).await;
        runtime.close_owner(Some(&first)).await.unwrap();
        runtime.replace_scope(Some(&first), Some(&second)).unwrap();
        runtime.replace_scope(Some(&second), Some(&first)).unwrap();
        let output = get.await;
        assert!(matches!(output, Err(Error::Denied(_))), "{output:?}");
        assert!(
            !Arc::ptr_eq(&host, &runtime.host_for(&ctx).unwrap()),
            "matching scope text must not revive the captured host"
        );
        assert!(host.manager().get(&id).unwrap().is_known_terminal());
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_get_metadata_is_independent_and_complete_budget_is_bounded() {
        use crate::finite_job_get::FiniteJobGet;

        let (root, mut agent, runtime, mut ctx) = fixture();
        let handle = "a".repeat(64);
        let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
        let binding = ctx.execution_owner.as_ref().unwrap();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                &canonical,
                binding.session_id(),
                binding.branch_id(),
            )
            .unwrap(),
        );
        ctx.result_budget_bytes = 4096;
        fs::write(root.join("a.txt"), "SECRET_METADATA".repeat(200)).unwrap();
        let handoff = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[["read",{"path":"a.txt","numbered":false}]],
                    "background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        let request = FiniteJobGet {
            tail: Some(0),
            wait_ms: 2_000,
            ..FiniteJobGet::new(&reference)
        };
        runtime.get_finite(&ctx, request).await.unwrap();
        for peer in ["jobs_read", "read"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, peer, &ToolSource::trusted_host())
                .unwrap();
        }
        assert!(!host.payload_authorized(&ctx.actor, &id));
        runtime.close_owner(ctx.scope.as_ref()).await.unwrap();
        let status = runtime.get_finite(&ctx, request).await.unwrap();
        assert!(status.content.contains("settled"), "{}", status.content);
        assert!(status.content.contains("provenance="), "{}", status.content);
        assert!(!status.content.contains("SECRET_METADATA"));
        assert_result_has_no_delivery_credit(&host, &id);

        status.validate_with_limit(4096).unwrap();
        assert!(matches!(
            status.validate_with_limit(512),
            Err(Error::Limit(_))
        ));
        // 512 is a valid ToolContext ceiling. Mandatory original provenance
        // alone must still fit; tail:0 cannot bypass the complete-result limit.
        ctx.result_budget_bytes = 512;
        assert!(matches!(
            runtime.get_finite(&ctx, request).await,
            Err(Error::Limit(_))
        ));
        ctx.result_budget_bytes = aw_agent_core::tool::MAX_TOOL_RESULT_BYTES;
        let profile = runtime.job_profile();
        assert!(matches!(
            runtime
                .get_finite(
                    &ctx,
                    FiniteJobGet {
                        tail: Some(profile.get_tail_max + 1),
                        ..request
                    }
                )
                .await,
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            runtime
                .get_finite(
                    &ctx,
                    FiniteJobGet {
                        wait_ms: profile.get_wait_max_ms + 1,
                        ..request
                    }
                )
                .await,
            Err(Error::Denied(_))
        ));
        let _ = fs::remove_dir_all(root);
    }

    struct ChangeOnRead(std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>);

    impl aw_agent_core::control::AgentStepGate for ChangeOnRead {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(
            &self,
            name: &str,
            _: &ToolSource,
            _: &ToolEffect,
        ) -> aw_agent_core::Result<()> {
            if name == "jobs_read" {
                if let Some(change) = self.0.lock().unwrap().take() {
                    change();
                }
            }
            Ok(())
        }
    }

    fn assert_result_has_no_delivery_credit(host: &crate::job_host::JobHost, id: &str) {
        use aw_tools::filesystem::job_manager::{Error as JobError, OutputStream};
        let owner = host.manager().job_output_owner(id).unwrap();
        let state = host
            .manager()
            .output_owner_state(id, 1, OutputStream::Result, owner)
            .unwrap();
        assert_eq!(state.through, 0);
        assert!(!state.acknowledged);
        assert_eq!(
            host.manager()
                .acknowledge_delivered_output(id, 1, OutputStream::Result, owner, 1),
            Err(JobError::InvalidOutput),
            "refused read must not certify retained bytes"
        );
    }

    #[tokio::test]
    async fn finite_payload_read_rejects_scope_round_trip_before_delivery() {
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};
        let (root, _agent, runtime, mut ctx) = fixture();
        let first = InvocationScope {
            session_id: "payload-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "payload-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        fs::write(root.join("a.txt"), "secret".repeat(400)).unwrap();
        ctx.result_budget_bytes = 512;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let replace = runtime.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnRead(std::sync::Mutex::new(Some(
            Box::new(move || {
                replace.replace_scope(Some(&first), Some(&second)).unwrap();
                replace.replace_scope(Some(&second), Some(&first)).unwrap();
            }),
        )))));
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let output = read
            .execute(
                ctx.clone(),
                &json!({"ref":reference,"view":"result","offset":0,"limit":64}),
            )
            .await;
        assert!(matches!(output, Err(Error::Denied(_))), "{output:?}");
        assert_result_has_no_delivery_credit(&host, &id);
        assert!(
            !Arc::ptr_eq(&host, &runtime.host_for(&ctx).unwrap()),
            "equal Session/branch text cannot revive the previous Job namespace"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_payload_cancelled_observers_leave_ready_output_readable_after_close() {
        let (root, _agent, runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "secret".repeat(400)).unwrap();
        ctx.result_budget_bytes = 512;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let arguments = json!({"ref":reference,"view":"result","offset":0,"limit":64});
        let mut observer = ctx.clone();
        observer.cancellation = CancellationToken::new();
        observer.cancellation.cancel();
        assert!(matches!(
            read.execute(observer, &arguments).await,
            Err(Error::Cancelled)
        ));
        assert_result_has_no_delivery_credit(&host, &id);

        let mut observer = ctx.clone();
        observer.cancellation = CancellationToken::new();
        let cancellation = observer.cancellation.clone();
        observer.live_step_gate = Some(Arc::new(ChangeOnRead(std::sync::Mutex::new(Some(
            Box::new(move || cancellation.cancel()),
        )))));
        assert!(matches!(
            read.execute(observer, &arguments).await,
            Err(Error::Cancelled)
        ));
        assert_result_has_no_delivery_credit(&host, &id);

        let mut observer = ctx.clone();
        let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:observer/n:1",
            CancellationToken::new(),
        )
        .unwrap();
        scope.cancellation().cancel();
        observer.execution_scope = Some(scope);
        assert!(matches!(
            read.execute(observer, &arguments).await,
            Err(Error::Cancelled)
        ));
        assert!(!ctx.cancellation.is_cancelled());
        assert_result_has_no_delivery_credit(&host, &id);

        runtime.close_owner(ctx.scope.as_ref()).await.unwrap();
        let output = read.execute(ctx, &arguments).await.unwrap();
        assert!(output.content.starts_with("secret"));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_payload_read_keeps_exact_peer_grant_across_regrant() {
        let (root, mut agent, runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "secret".repeat(400)).unwrap();
        ctx.result_budget_bytes = 512;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let actor = ctx.actor.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnRead(std::sync::Mutex::new(Some(
            Box::new(move || {
                agent
                    .revoke_registered_source_tool(&actor, "jobs_read", &ToolSource::trusted_host())
                    .unwrap();
                agent
                    .permit_registered_host_tool(actor, "jobs_read")
                    .unwrap();
            }),
        )))));
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let arguments = json!({"ref":reference,"view":"result","offset":0,"limit":64});
        let output = read.execute(ctx.clone(), &arguments).await;
        assert!(matches!(output, Err(Error::Denied(_))), "{output:?}");
        assert_result_has_no_delivery_credit(&host, &id);

        // Fresh peer admission may use the new grant; the producer grant never changed.
        let output = read.execute(ctx, &arguments).await.unwrap();
        assert!(output.content.starts_with("secret"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn jobs_get_tail_requires_independent_live_read_envelope() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "opaque-shell-receipt".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({"command":"printf SECRET_OUTPUT_12345", "background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let canonical = host.execution_ref(&id, None).unwrap().canonical();
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                if host.manager().get(&id).unwrap().lifecycle
                    == aw_tools::filesystem::job::Lifecycle::Terminal
                {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();

        assert!(runtime.payload_read_authorized(&ctx));
        let gate = Arc::new(LiveEnvelopeGate {
            read: AtomicBool::new(false),
            ack: AtomicBool::new(true),
        });
        ctx.live_step_gate = Some(gate.clone());
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let default = get
            .execute(ctx.clone(), &json!({"ref":canonical}))
            .await
            .unwrap();
        assert!(
            !default.content.contains("SECRET_OUTPUT"),
            "{}",
            default.content
        );
        assert!(
            default.content.contains("tail=denied"),
            "{}",
            default.content
        );
        assert!(matches!(
            get.execute(ctx.clone(), &json!({"ref":canonical,"tail":64}))
                .await,
            Err(Error::Denied("Job output tail is not currently authorized"))
        ));
        let status = get
            .execute(ctx.clone(), &json!({"ref":canonical,"tail":0}))
            .await
            .unwrap();
        assert!(!status.content.contains("tail=denied"));
        assert!(!status.content.contains("SECRET_OUTPUT"));

        gate.read.store(true, Ordering::Release);
        let allowed = get
            .execute(ctx.clone(), &json!({"ref":canonical,"tail":64}))
            .await
            .unwrap();
        assert!(
            allowed.content.contains("SECRET_OUTPUT_12345"),
            "{}",
            allowed.content
        );
        gate.read.store(false, Ordering::Release);
        assert!(!runtime.payload_read_authorized(&ctx));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    struct StatusTailGateState {
        read_checks: usize,
        get_allowed: bool,
    }

    #[cfg(unix)]
    struct RevokeStatusOnTail(std::sync::Mutex<StatusTailGateState>);

    #[cfg(unix)]
    impl aw_agent_core::control::AgentStepGate for RevokeStatusOnTail {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(
            &self,
            name: &str,
            _: &ToolSource,
            effect: &ToolEffect,
        ) -> aw_agent_core::Result<()> {
            let mut state = self.0.lock().unwrap();
            let allowed = match (name, effect) {
                ("jobs_get", ToolEffect::Read) => state.get_allowed,
                ("jobs_read", ToolEffect::Read) => {
                    state.read_checks += 1;
                    if state.read_checks >= 2 {
                        state.get_allowed = false;
                    }
                    true
                }
                _ => false,
            };
            allowed.then_some(()).ok_or(Error::Denied(
                "status Actor authority revoked by tail callback",
            ))
        }

        fn with_authorized_tool_commits(
            &self,
            bindings: &[&aw_agent_core::tool::ToolBindingSnapshot],
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            let state = self.0.lock().unwrap();
            if bindings.is_empty()
                || bindings
                    .iter()
                    .any(|binding| match (binding.name.as_str(), &binding.effect) {
                        ("jobs_get", ToolEffect::Read) => !state.get_allowed,
                        ("jobs_read", ToolEffect::Read) => false,
                        _ => true,
                    })
            {
                return Err(Error::Denied(
                    "combined status and tail Actor authority revoked",
                ));
            }
            // Inspect one locked authority state; do not rerun the mutating
            // preflight callback while checking the final conjunction.
            commit()
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_get_tail_callback_cannot_revoke_mandatory_status_and_deliver() {
        use crate::finite_job_get::FiniteJobGet;

        let (root, _agent, runtime, mut ctx, shell) = shell_fixture();
        ctx.call_id = "native-get-tail-revokes-status".into();
        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({"command":"printf SECRET_STATUS_TAIL","background":true}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        let legacy = JobControl::new(runtime.clone(), JobToolKind::Get);
        let _ = wait_terminal(&legacy, ctx.clone(), &id).await;
        ctx.live_step_gate = Some(Arc::new(ChangeOnRead(std::sync::Mutex::new(None))));
        let metadata = runtime
            .get_finite(
                &ctx,
                FiniteJobGet {
                    tail: Some(0),
                    ..FiniteJobGet::new(&reference)
                },
            )
            .await
            .unwrap();
        assert!(metadata.content.contains("settled"), "{}", metadata.content);
        assert!(!metadata.content.contains("SECRET_STATUS_TAIL"));
        let default = runtime
            .get_finite(&ctx, FiniteJobGet::new(&reference))
            .await
            .unwrap();
        assert!(
            default.content.contains("tail=denied"),
            "{}",
            default.content
        );
        assert!(!default.content.contains("SECRET_STATUS_TAIL"));
        assert!(matches!(
            runtime
                .get_finite(
                    &ctx,
                    FiniteJobGet {
                        tail: Some(64),
                        ..FiniteJobGet::new(&reference)
                    }
                )
                .await,
            Err(Error::Denied(_))
        ));
        for tail in [Some(64), None] {
            let gate = Arc::new(RevokeStatusOnTail(std::sync::Mutex::new(
                StatusTailGateState {
                    read_checks: 0,
                    get_allowed: true,
                },
            )));
            ctx.live_step_gate = Some(gate.clone());
            let output = runtime
                .get_finite(
                    &ctx,
                    FiniteJobGet {
                        tail,
                        ..FiniteJobGet::new(&reference)
                    },
                )
                .await;
            assert!(matches!(output, Err(Error::Denied(_))), "{output:?}");
            let state = gate.0.lock().unwrap();
            assert!(state.read_checks >= 2 && !state.get_allowed);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    async fn interactive_send_job(
        runtime: &Arc<JobRuntime>,
        ctx: &mut ToolContext,
        shell: Arc<shell::NativeShell>,
    ) -> (Arc<crate::job_host::JobHost>, String, String) {
        use crate::finite_job_read::{FiniteJobRead, OutputPosition, OutputStream};

        let handoff = JobShell::new(runtime.clone(), shell)
            .execute(
                ctx.clone(),
                &json!({
                    "command":"printf ready >&2; exec 2>&-; cat",
                    "background":true,"interactive":true,"timeout_secs":8
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        let ready = runtime
            .read_finite(
                ctx,
                FiniteJobRead {
                    view: Some(OutputStream::Stderr),
                    limit: Some(64),
                    wait_ms: 2_000,
                    ..FiniteJobRead::new(&reference)
                },
            )
            .await
            .unwrap();
        assert_eq!(ready.content, "ready");
        let eof = runtime
            .read_finite(
                ctx,
                FiniteJobRead {
                    view: Some(OutputStream::Stderr),
                    position: OutputPosition::Absolute(5),
                    limit: Some(64),
                    wait_ms: 2_000,
                    ..FiniteJobRead::new(&reference)
                },
            )
            .await
            .unwrap();
        assert!(eof.content.is_empty(), "{}", eof.content);
        ctx.effect = ToolEffect::Control;
        (host, id, reference)
    }

    #[cfg(unix)]
    async fn finish_send_process(
        runtime: &Arc<JobRuntime>,
        ctx: &mut ToolContext,
        host: &crate::job_host::JobHost,
        id: &str,
        reference: &str,
    ) -> Vec<u8> {
        use crate::{
            finite_job_get::FiniteJobGet,
            finite_job_send::{FiniteJobInput, FiniteJobSend},
        };

        ctx.call_id = "send-final-eof".into();
        runtime
            .send_finite(ctx, FiniteJobSend::new(reference, FiniteJobInput::Eof))
            .await
            .unwrap();
        runtime
            .get_finite(
                ctx,
                FiniteJobGet {
                    tail: Some(0),
                    wait_ms: 2_000,
                    ..FiniteJobGet::new(reference)
                },
            )
            .await
            .unwrap();
        assert!(host.manager().get(id).unwrap().is_known_terminal());
        host.manager()
            .output_page(id, 1, OutputStream::Stdout, 0, 4096)
            .unwrap()
            .bytes
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_send_queued_control_revalidates_grants_and_cancellation() {
        use crate::finite_job_send::{FiniteJobInput, FiniteJobSend};

        for change in ["jobs_send", "process.input", "invocation", "causal"] {
            let (root, mut agent, runtime, mut ctx, shell) = shell_fixture();
            agent
                .permit_host_capability(ctx.actor.clone(), "process.input", &ToolEffect::Control)
                .unwrap();
            let (host, id, reference) = interactive_send_job(&runtime, &mut ctx, shell).await;
            ctx.call_id = format!("send-queued-{change}");
            let mut observer = ctx.clone();
            observer.cancellation = CancellationToken::new();
            let cancellation = if change == "causal" {
                let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                    "/d:0/i:0/p:0/a:0/t:1/j:observer/n:1",
                    CancellationToken::new(),
                )
                .unwrap();
                let cancellation = scope.cancellation().clone();
                observer.execution_scope = Some(scope);
                cancellation
            } else {
                observer.cancellation.clone()
            };
            let before = host.manager().get(&id).unwrap().sequence;
            let lock = host.test_control_lock().await;
            let request = FiniteJobSend::new(&reference, FiniteJobInput::Text("rejected\n"));
            let output = {
                let send = runtime.send_finite(&observer, request);
                tokio::pin!(send);
                tokio::select! {
                    biased;
                    ready = &mut send => panic!("Send must wait for the original control queue: {ready:?}"),
                    _ = tokio::task::yield_now() => {}
                }
                let duplicate = runtime.send_finite(&observer, request).await.unwrap();
                assert!(
                    duplicate.is_error && duplicate.content.contains("unknown"),
                    "{}",
                    duplicate.content
                );
                match change {
                    "jobs_send" => {
                        agent
                            .revoke_registered_source_tool(
                                &ctx.actor,
                                "jobs_send",
                                &ToolSource::trusted_host(),
                            )
                            .unwrap();
                        agent
                            .permit_registered_host_tool(ctx.actor.clone(), "jobs_send")
                            .unwrap();
                    }
                    "process.input" => {
                        agent
                            .revoke_host_capability(&ctx.actor, "process.input")
                            .unwrap();
                        agent
                            .permit_host_capability(
                                ctx.actor.clone(),
                                "process.input",
                                &ToolEffect::Control,
                            )
                            .unwrap();
                    }
                    _ => cancellation.cancel(),
                }
                drop(lock);
                tokio::time::timeout(std::time::Duration::from_secs(2), &mut send)
                    .await
                    .expect("queued Send must recheck original authority")
            };
            match change {
                "invocation" | "causal" => {
                    assert!(matches!(output, Err(Error::Cancelled)), "{output:?}");
                }
                _ => {
                    let denied = output.unwrap();
                    assert!(denied.is_error, "{}", denied.content);
                }
            }
            assert_eq!(
                host.manager().get(&id).unwrap().sequence,
                before,
                "refused queued input must reserve no revision"
            );
            ctx.call_id = format!("send-fresh-{change}");
            let accepted = runtime
                .send_finite(
                    &ctx,
                    FiniteJobSend::new(&reference, FiniteJobInput::Text("kept\n")),
                )
                .await
                .unwrap();
            assert!(!accepted.is_error, "{}", accepted.content);
            let bytes = finish_send_process(&runtime, &mut ctx, &host, &id, &reference).await;
            assert_eq!(bytes, b"kept\n", "refused bytes must not reach stdin");
            let _ = fs::remove_dir_all(root);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_send_preserves_typed_input_revision_and_wire_replay() {
        use crate::finite_job_send::{FiniteJobInput, FiniteJobSend};

        let (root, mut agent, runtime, mut ctx, shell) = shell_fixture();
        let (host, id, reference) = interactive_send_job(&runtime, &mut ctx, shell).await;
        let initial = host.manager().get(&id).unwrap().sequence;
        ctx.call_id = "send-missing-capability".into();
        let denied = runtime
            .send_finite(
                &ctx,
                FiniteJobSend::new(&reference, FiniteJobInput::Text("denied\n")),
            )
            .await
            .unwrap();
        assert!(denied.is_error, "{}", denied.content);
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);
        agent
            .permit_host_capability(ctx.actor.clone(), "process.input", &ToolEffect::Control)
            .unwrap();
        ctx.call_id = "send-stale".into();
        let stale = runtime
            .send_finite(
                &ctx,
                FiniteJobSend {
                    revision: Some(initial + 1),
                    ..FiniteJobSend::new(&reference, FiniteJobInput::Text("stale\n"))
                },
            )
            .await
            .unwrap();
        assert!(
            stale.is_error && stale.content.contains("conflict"),
            "{}",
            stale.content
        );
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);
        let oversized = "é".repeat(32_769);
        assert!(matches!(
            runtime
                .send_finite(
                    &ctx,
                    FiniteJobSend::new(&reference, FiniteJobInput::Text(&oversized))
                )
                .await,
            Err(Error::Denied(_))
        ));

        ctx.call_id = "send-native-exact".into();
        let request = FiniteJobSend {
            revision: Some(initial),
            ..FiniteJobSend::new(&reference, FiniteJobInput::Text("A\n"))
        };
        let first = runtime.send_finite(&ctx, request).await.unwrap();
        assert!(!first.is_error, "{}", first.content);
        let after = host.manager().get(&id).unwrap().sequence;
        assert!(after > initial);
        assert_eq!(runtime.send_finite(&ctx, request).await.unwrap(), first);
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Send);
        let equivalent = json!({"input":{"text":"A\n"},"ref":reference,"rev":initial});
        assert_eq!(wire.execute(ctx.clone(), &equivalent).await.unwrap(), first);
        assert!(matches!(
            wire.execute(
                ctx.clone(),
                &json!({"input":{"text":"A\n"},"ref":reference,"rev":initial,"mode":null})
            )
            .await,
            Err(Error::Denied(_))
        ));
        assert_eq!(host.manager().get(&id).unwrap().sequence, after);

        ctx.call_id = "send-wire-null".into();
        let original = json!({"input":{"text":"B\n"},"ref":reference,"rev":null,"mode":null});
        let second = wire.execute(ctx.clone(), &original).await.unwrap();
        assert!(!second.is_error, "{}", second.content);
        assert_eq!(wire.execute(ctx.clone(), &original).await.unwrap(), second);
        for changed in [
            json!({"input":{"text":"B\n"},"ref":reference,"mode":null}),
            json!({"input":{"text":"B\n"},"ref":reference,"rev":null}),
            json!({"input":{"text":"B\n"},"ref":reference,"rev":null,"mode":"auto"}),
        ] {
            assert!(matches!(
                wire.execute(ctx.clone(), &changed).await,
                Err(Error::Denied(_))
            ));
        }
        ctx.call_id = "send-empty-text".into();
        let empty = runtime
            .send_finite(
                &ctx,
                FiniteJobSend::new(&reference, FiniteJobInput::Text("")),
            )
            .await
            .unwrap();
        assert!(!empty.is_error, "{}", empty.content);
        assert_eq!(
            host.manager().get(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Running,
            "empty Text must not close stdin"
        );
        ctx.call_id = "send-unsupported-mode".into();
        let mode = wire
            .execute(
                ctx.clone(),
                &json!({"input":{"text":"wrong\n"},"ref":reference,"mode":"queue"}),
            )
            .await
            .unwrap();
        assert!(mode.is_error, "{}", mode.content);

        ctx.call_id = "send-explicit-node".into();
        let node = host.job_ref(&id, Some(1)).unwrap().to_string();
        let node_request = FiniteJobSend::new(&node, FiniteJobInput::Text("C\n"));
        let explicit = runtime.send_finite(&ctx, node_request).await.unwrap();
        assert!(!explicit.is_error, "{}", explicit.content);
        assert!(explicit.content.starts_with(&node));
        assert_eq!(
            wire.execute(ctx.clone(), &json!({"input":{"text":"C\n"},"ref":node}),)
                .await
                .unwrap(),
            explicit,
        );
        let bytes = finish_send_process(&runtime, &mut ctx, &host, &id, &reference).await;
        assert_eq!(bytes, b"A\nB\nC\n");
        let replay_eof = wire
            .execute(ctx.clone(), &json!({"input":{"eof":true},"ref":reference}))
            .await
            .unwrap();
        assert!(!replay_eof.is_error, "{}", replay_eof.content);

        // A real Graph keeps its own target rule before Process-only mode
        // validation, even when its native node has already settled.
        fs::write(root.join("graph-input.txt"), "graph").unwrap();
        ctx.call_id = "send-graph-constructor".into();
        let graph = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[["read",{"path":"graph-input.txt","numbered":false}]],
                    "background":true
                }),
            )
            .await
            .unwrap();
        let graph_id = handoff_job_id(&graph.content).to_owned();
        let graph_ref = host.job_ref(&graph_id, None).unwrap().to_string();
        runtime
            .get_finite(
                &ctx,
                crate::finite_job_get::FiniteJobGet {
                    tail: Some(0),
                    wait_ms: 2_000,
                    ..crate::finite_job_get::FiniteJobGet::new(&graph_ref)
                },
            )
            .await
            .unwrap();
        assert!(host.manager().get(&graph_id).unwrap().is_known_terminal());
        let graph_revision = host.manager().get(&graph_id).unwrap().sequence;
        ctx.call_id = "send-graph-root-native".into();
        let graph_denied = runtime
            .send_finite(
                &ctx,
                FiniteJobSend::new(&graph_ref, FiniteJobInput::Text("wrong")),
            )
            .await
            .unwrap();
        assert!(graph_denied.is_error, "{}", graph_denied.content);
        assert!(
            graph_denied
                .content
                .contains("Graph jobs_send requires an interactive node ref"),
            "{}",
            graph_denied.content
        );
        ctx.call_id = "send-graph-root-mode".into();
        let graph_mode = wire
            .execute(
                ctx,
                &json!({"input":{"text":"wrong"},"ref":graph_ref,"mode":"queue"}),
            )
            .await
            .unwrap();
        assert_eq!(graph_mode, graph_denied);
        assert_eq!(
            host.manager().get(&graph_id).unwrap().sequence,
            graph_revision
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    struct CancelAfterSend(CancellationToken);

    #[cfg(unix)]
    impl aw_agent_core::control::AgentStepGate for CancelAfterSend {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(&self, _: &str, _: &ToolSource, _: &ToolEffect) -> aw_agent_core::Result<()> {
            Ok(())
        }

        fn with_authorized_tool_commit(
            &self,
            name: &str,
            _: &ToolSource,
            _: &ToolEffect,
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            commit()?;
            if name == "jobs_send" {
                self.0.cancel();
            }
            Ok(())
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_send_interrupted_after_handoff_stays_unknown_without_resubmission() {
        use crate::finite_job_send::{FiniteJobInput, FiniteJobSend};

        let (root, mut agent, runtime, mut ctx, shell) = shell_fixture();
        agent
            .permit_host_capability(ctx.actor.clone(), "process.input", &ToolEffect::Control)
            .unwrap();
        let (host, id, reference) = interactive_send_job(&runtime, &mut ctx, shell).await;
        let initial = host.manager().get(&id).unwrap().sequence;
        let mut interrupted = ctx.clone();
        interrupted.call_id = "send-interrupted-after-handoff".into();
        interrupted.cancellation = CancellationToken::new();
        interrupted.live_step_gate =
            Some(Arc::new(CancelAfterSend(interrupted.cancellation.clone())));
        let request = FiniteJobSend::new(&reference, FiniteJobInput::Text("submitted-once\n"));
        // This current-thread runtime cannot run the Process receiver between
        // the synchronous handoff and the gate's cancellation. The reply is
        // still pending, so cancellation cannot establish a no-effect outcome.
        let result = runtime.send_finite(&interrupted, request).await;
        assert!(
            matches!(
                result,
                Err(Error::Transport(
                    "Process input outcome uncertain; inspect before retry"
                ))
            ),
            "{result:?}"
        );
        assert!(host.manager().get(&id).unwrap().sequence > initial);
        assert!(!ctx.cancellation.is_cancelled());
        interrupted.live_step_gate = None;
        interrupted.cancellation = CancellationToken::new();
        let replay = runtime.send_finite(&interrupted, request).await.unwrap();
        assert!(replay.is_error);
        assert_eq!(
            replay.content,
            "unknown jobs_send outcome; do not retry automatically"
        );
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Send);
        assert_eq!(
            wire.execute(
                interrupted,
                &json!({"input":{"text":"submitted-once\n"},"ref":reference}),
            )
            .await
            .unwrap(),
            replay,
        );
        let bytes = finish_send_process(&runtime, &mut ctx, &host, &id, &reference).await;
        assert_eq!(
            bytes, b"submitted-once\n",
            "Unknown replay must not resubmit"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_send_committed_reply_survives_projection_and_actor_gate_failure() {
        use crate::finite_job_send::{FiniteJobInput, FiniteJobSend};

        for fail_gate in [false, true] {
            let (root, mut agent, runtime, mut ctx, shell) = shell_fixture();
            agent
                .permit_host_capability(ctx.actor.clone(), "process.input", &ToolEffect::Control)
                .unwrap();
            let handle = "a".repeat(64);
            let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
            let binding = ctx.execution_owner.as_ref().unwrap();
            ctx.execution_owner = Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    &canonical,
                    binding.session_id(),
                    binding.branch_id(),
                )
                .unwrap(),
            );
            ctx.result_budget_bytes = 4096;
            let (host, id, reference) = interactive_send_job(&runtime, &mut ctx, shell).await;
            ctx.call_id = "send-factual-completion".into();
            if fail_gate {
                ctx.live_step_gate = Some(Arc::new(ChangeOnCancel {
                    change: std::sync::Mutex::new(None),
                    fail_after: true,
                }));
            } else {
                ctx.result_budget_bytes = 512;
            }
            let request = FiniteJobSend::new(&reference, FiniteJobInput::Text("single\n"));
            let result = runtime.send_finite(&ctx, request).await;
            let first = if fail_gate {
                let output = result.unwrap();
                assert!(!output.is_error, "{}", output.content);
                Some(output)
            } else {
                assert!(
                    matches!(
                        result,
                        Err(Error::Transport(
                            "Job input committed; receipt unavailable; inspect before retry"
                        ))
                    ),
                    "{result:?}"
                );
                None
            };
            ctx.live_step_gate = None;
            ctx.result_budget_bytes = 4096;
            let replay = runtime.send_finite(&ctx, request).await.unwrap();
            if let Some(first) = first {
                assert_eq!(replay, first);
            } else {
                assert!(replay.is_error);
                assert_eq!(
                    replay.content,
                    "Job input committed; receipt unavailable; inspect before retry"
                );
            }
            let bytes = finish_send_process(&runtime, &mut ctx, &host, &id, &reference).await;
            assert_eq!(
                bytes, b"single\n",
                "factual reply replay must not write twice"
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    fn exposed_cancel_job(
        runtime: &Arc<JobRuntime>,
        ctx: &ToolContext,
    ) -> (Arc<crate::job_host::JobHost>, String, String) {
        let host = runtime.host_for(ctx).unwrap();
        let prepared = host
            .prepare(
                ctx,
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        (host, id, reference)
    }

    #[tokio::test]
    async fn finite_cancel_preserves_revision_target_and_original_request_replay() {
        use crate::finite_job_cancel::FiniteJobCancel;

        let (root, mut agent, runtime, mut ctx) = fixture();
        let (host, id, reference) = exposed_cancel_job(&runtime, &ctx);
        ctx.effect = ToolEffect::Control;
        let initial = host.manager().get(&id).unwrap().sequence;
        let mut read_context = ctx.clone();
        read_context.call_id = "cancel-read-context".into();
        read_context.effect = ToolEffect::Read;
        let denied = runtime
            .cancel_finite(&read_context, FiniteJobCancel::new(&reference))
            .await
            .unwrap();
        assert!(
            denied.is_error && denied.content.contains("Control"),
            "{}",
            denied.content
        );
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);
        ctx.call_id = "cancel-node".into();
        let node = format!("{reference}/n:1");
        let denied = runtime
            .cancel_finite(&ctx, FiniteJobCancel::new(&node))
            .await
            .unwrap();
        assert!(
            denied.is_error && denied.content.contains("node"),
            "{}",
            denied.content
        );
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);
        assert!(matches!(
            runtime
                .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                .await,
            Err(Error::Denied(_))
        ));

        ctx.call_id = "cancel-stale-revision".into();
        let stale = runtime
            .cancel_finite(
                &ctx,
                FiniteJobCancel {
                    revision: Some(initial + 1),
                    ..FiniteJobCancel::new(&reference)
                },
            )
            .await
            .unwrap();
        assert!(
            stale.is_error && stale.content.contains("conflict"),
            "{}",
            stale.content
        );
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);

        for peer in ["jobs_read", "jobs_ack", "read"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, peer, &ToolSource::trusted_host())
                .unwrap();
        }
        assert!(!host.payload_authorized(&ctx.actor, &id));
        ctx.call_id = "cancel-accepted".into();
        let request = FiniteJobCancel {
            revision: Some(initial),
            ..FiniteJobCancel::new(&reference)
        };
        let accepted = runtime.cancel_finite(&ctx, request).await.unwrap();
        assert!(
            !accepted.is_error && accepted.content.contains("cancel=accepted"),
            "{}",
            accepted.content
        );
        let after = host.manager().get(&id).unwrap().sequence;
        assert!(after > initial);
        assert_eq!(
            runtime.cancel_finite(&ctx, request).await.unwrap(),
            accepted
        );
        assert_eq!(host.manager().get(&id).unwrap().sequence, after);
        assert!(matches!(
            runtime
                .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                .await,
            Err(Error::Denied(_))
        ));

        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Cancel);
        ctx.call_id = "cancel-null-revision".into();
        let original = json!({"ref":reference,"rev":null});
        let first = wire.execute(ctx.clone(), &original).await.unwrap();
        assert!(
            !first.is_error && first.content.contains("cancel=unchanged"),
            "{}",
            first.content
        );
        assert_eq!(wire.execute(ctx.clone(), &original).await.unwrap(), first);
        assert!(matches!(
            wire.execute(ctx.clone(), &json!({"ref":reference})).await,
            Err(Error::Denied(_))
        ));
        let contextual = host.execution_ref(&id, None).unwrap().canonical();
        assert!(matches!(
            wire.execute(ctx, &json!({"ref":contextual,"rev":null}))
                .await,
            Err(Error::Denied(_))
        ));
        assert_eq!(host.manager().get(&id).unwrap().sequence, after);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_cancel_rechecks_grants_and_cancellation_after_control_queue_wait() {
        use crate::finite_job_cancel::FiniteJobCancel;

        for change in ["grant", "invocation", "causal"] {
            let (root, mut agent, runtime, mut ctx) = fixture();
            let (host, id, reference) = exposed_cancel_job(&runtime, &ctx);
            ctx.effect = ToolEffect::Control;
            ctx.call_id = format!("cancel-queued-{change}");
            let mut observer = ctx.clone();
            let cancellation = if change == "causal" {
                let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                    "/d:0/i:0/p:0/a:0/t:1/j:observer/n:1",
                    CancellationToken::new(),
                )
                .unwrap();
                let cancellation = scope.cancellation().clone();
                observer.execution_scope = Some(scope);
                cancellation
            } else {
                observer.cancellation = CancellationToken::new();
                observer.cancellation.clone()
            };
            let initial = host.manager().get(&id).unwrap().sequence;
            let lock = host.test_control_lock().await;
            let output = {
                let pending = runtime.cancel_finite(&observer, FiniteJobCancel::new(&reference));
                tokio::pin!(pending);
                tokio::select! {
                    biased;
                    ready = &mut pending => panic!("Cancel must await the original control queue: {ready:?}"),
                    _ = tokio::task::yield_now() => {}
                }
                let duplicate = runtime
                    .cancel_finite(&observer, FiniteJobCancel::new(&reference))
                    .await
                    .unwrap();
                assert!(
                    duplicate.is_error && duplicate.content.contains("unknown"),
                    "{}",
                    duplicate.content
                );
                if change == "grant" {
                    agent
                        .revoke_registered_source_tool(
                            &ctx.actor,
                            "jobs_cancel",
                            &ToolSource::trusted_host(),
                        )
                        .unwrap();
                    agent
                        .permit_registered_host_tool(ctx.actor.clone(), "jobs_cancel")
                        .unwrap();
                } else {
                    cancellation.cancel();
                }
                drop(lock);
                tokio::time::timeout(std::time::Duration::from_secs(2), &mut pending)
                    .await
                    .expect("control queue wake must recheck original authority and cancellation")
            };
            match output {
                Ok(output) => assert!(output.is_error, "{}", output.content),
                Err(Error::Denied(_) | Error::Cancelled | Error::Transport(_)) => {}
                other => panic!("expected a pre-commit refusal: {other:?}"),
            }
            assert_eq!(
                host.manager().get(&id).unwrap().sequence,
                initial,
                "no reserved revision or cancellation intent may precede the final fence"
            );
            assert_eq!(
                host.manager().get(&id).unwrap().lifecycle,
                aw_tools::filesystem::job::Lifecycle::Running
            );
            ctx.call_id = format!("cancel-fresh-{change}");
            let fresh = runtime
                .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                .await
                .unwrap();
            assert!(
                !fresh.is_error && fresh.content.contains("cancel=accepted"),
                "{}",
                fresh.content
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    struct ChangeOnCancel {
        change: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
        fail_after: bool,
    }

    impl aw_agent_core::control::AgentStepGate for ChangeOnCancel {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(&self, _: &str, _: &ToolSource, _: &ToolEffect) -> aw_agent_core::Result<()> {
            Ok(())
        }

        fn with_authorized_tool_commit(
            &self,
            name: &str,
            _: &ToolSource,
            _: &ToolEffect,
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            if name == "jobs_cancel" {
                if let Some(change) = self.change.lock().unwrap().take() {
                    change();
                }
            }
            commit()?;
            if self.fail_after {
                Err(Error::Denied("injected post-Cancel gate failure"))
            } else {
                Ok(())
            }
        }
    }

    #[tokio::test]
    async fn finite_cancel_rejects_scope_round_trip_at_original_commit() {
        use crate::finite_job_cancel::FiniteJobCancel;
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};

        let (root, _agent, runtime, mut ctx) = fixture();
        let first = InvocationScope {
            session_id: "cancel-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "cancel-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        let (host, id, _) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let reference = host.job_ref(&id, None).unwrap().to_string();
        runtime.close_owner(Some(&first)).await.unwrap();
        let initial = host.manager().get(&id).unwrap().sequence;
        let replace = runtime.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnCancel {
            change: std::sync::Mutex::new(Some(Box::new(move || {
                replace.replace_scope(Some(&first), Some(&second)).unwrap();
                replace.replace_scope(Some(&second), Some(&first)).unwrap();
            }))),
            fail_after: false,
        }));
        let output = runtime
            .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
            .await;
        match output {
            Ok(output) => assert!(output.is_error, "{}", output.content),
            Err(Error::Denied(_) | Error::Transport(_)) => {}
            other => panic!("scope replacement must refuse original cancellation: {other:?}"),
        }
        assert_eq!(host.manager().get(&id).unwrap().sequence, initial);
        assert!(!Arc::ptr_eq(&host, &runtime.host_for(&ctx).unwrap()));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_cancel_post_commit_failures_keep_factual_outcome_and_replay() {
        use crate::finite_job_cancel::FiniteJobCancel;

        for fail_gate in [false, true] {
            let (root, _agent, runtime, mut ctx) = fixture();
            let handle = "a".repeat(64);
            let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
            let binding = ctx.execution_owner.as_ref().unwrap();
            ctx.execution_owner = Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    &canonical,
                    binding.session_id(),
                    binding.branch_id(),
                )
                .unwrap(),
            );
            let (host, id, reference) = exposed_cancel_job(&runtime, &ctx);
            ctx.effect = ToolEffect::Control;
            ctx.call_id = "cancel-post-effect".into();
            let initial = host.manager().get(&id).unwrap().sequence;
            if fail_gate {
                ctx.live_step_gate = Some(Arc::new(ChangeOnCancel {
                    change: std::sync::Mutex::new(None),
                    fail_after: true,
                }));
            } else {
                ctx.result_budget_bytes = 512;
            }
            let output = runtime
                .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                .await;
            assert!(matches!(output, Err(Error::Transport(_))), "{output:?}");
            let after = host.manager().get(&id).unwrap();
            assert!(after.sequence > initial);
            assert_ne!(
                after.lifecycle,
                aw_tools::filesystem::job::Lifecycle::Running
            );
            ctx.live_step_gate = None;
            ctx.result_budget_bytes = 4096;
            let replay = runtime
                .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                .await
                .unwrap();
            if fail_gate {
                assert!(
                    replay.is_error && replay.content.contains("unknown"),
                    "{}",
                    replay.content
                );
            } else {
                assert!(!replay.content.contains("unknown"), "{}", replay.content);
                assert!(
                    replay.content.contains("cancel=accepted")
                        || replay.content.contains("committed"),
                    "{}",
                    replay.content
                );
            }
            assert_eq!(host.manager().get(&id).unwrap().sequence, after.sequence);
            if !fail_gate {
                // Retire the original Job through its owner after factual
                // cancellation; the consumed invocation still retains its fact.
                let sequence = host.manager().current_sequence(&id).unwrap() + 1;
                host.manager()
                    .skip(&id, 1, sequence, |_, _| Ok(()))
                    .unwrap();
                assert!(host.manager().get(&id).unwrap().is_known_terminal());
                host.manager().expire_terminal(&id).unwrap();
                let expired = runtime
                    .cancel_finite(&ctx, FiniteJobCancel::new(&reference))
                    .await
                    .unwrap();
                assert!(expired.is_error);
                assert_eq!(expired, replay);
                assert_eq!(
                    expired.content,
                    "Job cancellation committed; receipt unavailable; inspect before retry"
                );
                assert!(matches!(
                    host.manager().get(&id),
                    Err(aw_tools::filesystem::job_manager::Error::NotFound)
                ));
            }
            let _ = fs::remove_dir_all(root);
        }
    }

    struct ChangeOnAck {
        change: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
        at_commit: bool,
        fail_after: bool,
    }
    impl ChangeOnAck {
        fn change(&self) {
            if let Some(change) = self.change.lock().unwrap().take() {
                change();
            }
        }
    }
    impl aw_agent_core::control::AgentStepGate for ChangeOnAck {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn allow_tool(
            &self,
            name: &str,
            _: &ToolSource,
            _: &ToolEffect,
        ) -> aw_agent_core::Result<()> {
            if name == "jobs_ack" && !self.at_commit {
                self.change();
            }
            Ok(())
        }

        fn with_authorized_tool_commit(
            &self,
            _: &str,
            _: &ToolSource,
            _: &ToolEffect,
            commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
        ) -> aw_agent_core::Result<()> {
            if self.at_commit {
                self.change();
            }
            commit()?;
            if self.fail_after {
                Err(Error::Denied("injected post-ACK gate failure"))
            } else {
                Ok(())
            }
        }
    }

    async fn retained_ack_result(
        root: &std::path::Path,
        runtime: &Arc<JobRuntime>,
        ctx: &mut ToolContext,
    ) -> (Arc<crate::job_host::JobHost>, String, String) {
        fs::write(root.join("a.txt"), "ack-evidence".repeat(400)).unwrap();
        ctx.result_budget_bytes = 4096;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        runtime
            .read_finite(
                ctx,
                crate::finite_job_read::FiniteJobRead {
                    limit: Some(64),
                    ..crate::finite_job_read::FiniteJobRead::new(&reference)
                },
            )
            .await
            .unwrap();
        ctx.effect = ToolEffect::Control;
        (host, id, reference)
    }

    #[tokio::test]
    async fn finite_ack_commit_rejects_cancelled_and_replaced_scopes() {
        use crate::finite_job_ack::FiniteJobAckThrough;
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};
        use aw_tools::filesystem::job_manager::OutputStream;

        let (root, _agent, runtime, mut ctx) = fixture();
        let first = InvocationScope {
            session_id: "ack-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "ack-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let owner = host.manager().job_output_owner(&id).unwrap();
        let before = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap();
        let cancellation = ctx.cancellation.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || cancellation.cancel()))),
            at_commit: true,
            fail_after: true,
        }));
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1)),
            Err(Error::Cancelled)
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap(),
            before,
            "a post-gate failure cannot rewrite proven pre-effect cancellation"
        );

        ctx.cancellation = CancellationToken::new();
        let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:ack/n:1",
            CancellationToken::new(),
        )
        .unwrap();
        let cancellation = scope.cancellation().clone();
        ctx.execution_scope = Some(scope);
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || cancellation.cancel()))),
            at_commit: true,
            fail_after: false,
        }));
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1)),
            Err(Error::Cancelled)
        ));
        ctx.execution_scope = None;
        let replace = runtime.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || {
                replace.replace_scope(Some(&first), Some(&second)).unwrap();
                replace.replace_scope(Some(&second), Some(&first)).unwrap();
            }))),
            at_commit: true,
            fail_after: false,
        }));
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1)),
            Err(Error::Denied("Job ACK scope is no longer live"))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap(),
            before,
            "equal scope text cannot revive the old namespace or ACK its output"
        );
        assert!(!Arc::ptr_eq(&host, &runtime.host_for(&ctx).unwrap()));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_ack_keeps_exact_peer_grant_across_preflight_regrant() {
        use crate::finite_job_ack::FiniteJobAckThrough;
        use aw_tools::filesystem::job_manager::OutputStream;

        let (root, mut agent, runtime, mut ctx) = fixture();
        let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let owner = host.manager().job_output_owner(&id).unwrap();
        let before = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap();
        let actor = ctx.actor.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || {
                agent
                    .revoke_registered_source_tool(&actor, "jobs_ack", &ToolSource::trusted_host())
                    .unwrap();
                agent
                    .permit_registered_host_tool(actor, "jobs_ack")
                    .unwrap();
            }))),
            at_commit: false,
            fail_after: false,
        }));
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1)),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap(),
            before
        );
        let ack = runtime
            .ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1))
            .unwrap();
        assert!(ack.content.contains("ack=1"), "{}", ack.content);
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap()
                .through,
            1
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_ack_post_commit_failures_preserve_factual_watermark() {
        use crate::finite_job_ack::FiniteJobAckThrough;
        use aw_tools::filesystem::job_manager::OutputStream;

        let (root, _agent, runtime, mut ctx) = fixture();
        let handle = "a".repeat(64);
        let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
        let binding = ctx.execution_owner.as_ref().unwrap();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                &canonical,
                binding.session_id(),
                binding.branch_id(),
            )
            .unwrap(),
        );
        let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let owner = host.manager().job_output_owner(&id).unwrap();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(None),
            at_commit: true,
            fail_after: true,
        }));
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 1)),
            Err(Error::Transport(
                "Job ACK outcome uncertain; inspect before retry"
            ))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap()
                .through,
            1
        );

        ctx.live_step_gate = None;
        ctx.result_budget_bytes = 512;
        assert!(matches!(
            runtime.ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 2)),
            Err(Error::Transport(
                "Job ACK committed; receipt unavailable; inspect before retry"
            ))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap()
                .through,
            2
        );
        ctx.result_budget_bytes = 4096;
        let replay = runtime
            .ack_finite_through(&ctx, FiniteJobAckThrough::new(&reference, 2))
            .unwrap();
        assert!(
            replay.content.contains("unchanged ack=2"),
            "{}",
            replay.content
        );
        let model =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Ack);
        let ack = model
            .execute(ctx, &json!({"ref":reference,"view":"result","offset":3}))
            .await
            .unwrap();
        assert!(ack.content.contains("ack=3"), "{}", ack.content);
        assert!(ack.content.contains(" provenance="));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap()
                .through,
            3
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_finish_commit_rejects_cancelled_and_replaced_scopes() {
        use crate::finite_job_ack::FiniteJobFinish;
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};
        use aw_tools::filesystem::job_manager::OutputStream;

        let (root, _agent, runtime, mut ctx) = fixture();
        let first = InvocationScope {
            session_id: "finish-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "finish-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let owner = host.manager().job_output_owner(&id).unwrap();
        let before = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap();
        for causal in [false, true] {
            ctx.cancellation = CancellationToken::new();
            let cancellation = if causal {
                let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                    "/d:0/i:0/p:0/a:0/t:1/j:finish/n:1",
                    CancellationToken::new(),
                )
                .unwrap();
                let cancellation = scope.cancellation().clone();
                ctx.execution_scope = Some(scope);
                cancellation
            } else {
                ctx.cancellation.clone()
            };
            ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
                change: std::sync::Mutex::new(Some(Box::new(move || cancellation.cancel()))),
                at_commit: true,
                fail_after: true,
            }));
            assert!(matches!(
                runtime.finish_finite(&ctx, FiniteJobFinish::new(&reference)),
                Err(Error::Cancelled)
            ));
            assert_eq!(
                host.manager()
                    .output_owner_state(&id, 1, OutputStream::Result, owner)
                    .unwrap(),
                before,
                "invocation and causal cancellation must refuse before Finish"
            );
        }
        ctx.execution_scope = None;
        let replace = runtime.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || {
                replace.replace_scope(Some(&first), Some(&second)).unwrap();
                replace.replace_scope(Some(&second), Some(&first)).unwrap();
            }))),
            at_commit: true,
            fail_after: false,
        }));
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Ack);
        assert!(matches!(
            wire.execute(ctx.clone(), &json!({"ref":reference})).await,
            Err(Error::Denied("Job ACK scope is no longer live"))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap(),
            before,
            "wire Finish must retain its original host through commit"
        );
        assert!(!Arc::ptr_eq(&host, &runtime.host_for(&ctx).unwrap()));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_finish_keeps_exact_peer_grant_across_preflight_regrant() {
        use crate::finite_job_ack::FiniteJobFinish;
        use aw_tools::filesystem::job_manager::OutputStream;

        let (root, mut agent, runtime, mut ctx) = fixture();
        let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
        let owner = host.manager().job_output_owner(&id).unwrap();
        let before = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap();
        let actor = ctx.actor.clone();
        ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
            change: std::sync::Mutex::new(Some(Box::new(move || {
                agent
                    .revoke_registered_source_tool(&actor, "jobs_ack", &ToolSource::trusted_host())
                    .unwrap();
                agent
                    .permit_registered_host_tool(actor, "jobs_ack")
                    .unwrap();
            }))),
            at_commit: false,
            fail_after: false,
        }));
        assert!(matches!(
            runtime.finish_finite(&ctx, FiniteJobFinish::new(&reference)),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            host.manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap(),
            before
        );
        let receipt = runtime
            .finish_finite(&ctx, FiniteJobFinish::new(&reference))
            .unwrap();
        assert!(receipt.content.contains("ack=all"), "{}", receipt.content);
        let after = host
            .manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap();
        assert!(after.acknowledged && after.released);
        assert!(after.through > 64, "Finish may discard the unread suffix");
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_finish_post_commit_failures_preserve_factual_release() {
        use crate::finite_job_ack::FiniteJobFinish;
        use aw_tools::filesystem::job_manager::OutputStream;

        for fail_gate in [true, false] {
            let (root, _agent, runtime, mut ctx) = fixture();
            let handle = "a".repeat(64);
            let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
            let binding = ctx.execution_owner.as_ref().unwrap();
            ctx.execution_owner = Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    &canonical,
                    binding.session_id(),
                    binding.branch_id(),
                )
                .unwrap(),
            );
            let (host, id, reference) = retained_ack_result(&root, &runtime, &mut ctx).await;
            let owner = host.manager().job_output_owner(&id).unwrap();
            if fail_gate {
                ctx.live_step_gate = Some(Arc::new(ChangeOnAck {
                    change: std::sync::Mutex::new(None),
                    at_commit: true,
                    fail_after: true,
                }));
            } else {
                ctx.result_budget_bytes = 512;
            }
            let expected = if fail_gate {
                "Job ACK outcome uncertain; inspect before retry"
            } else {
                "Job Finish committed; receipt unavailable; inspect before retry"
            };
            assert!(matches!(
                runtime.finish_finite(&ctx, FiniteJobFinish::new(&reference)),
                Err(Error::Transport(message)) if message == expected
            ));
            let factual = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap();
            assert!(factual.acknowledged && factual.released);
            assert!(factual.through > 64);

            ctx.live_step_gate = None;
            ctx.result_budget_bytes = 4096;
            let wire =
                crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Ack);
            let replay = wire.execute(ctx, &json!({"ref":reference})).await.unwrap();
            assert!(
                replay.content.contains("unchanged ack=all"),
                "{}",
                replay.content
            );
            assert!(replay.content.contains(" provenance="));
            assert_eq!(
                host.manager()
                    .output_owner_state(&id, 1, OutputStream::Result, owner)
                    .unwrap(),
                factual
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[tokio::test]
    async fn job_control_commit_orders_exact_policy_revocation_and_rejects_stale_grant() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        };

        let (root, mut agent, runtime, mut ctx) = fixture();
        let (host, id, _) = retained_ack_result(&root, &runtime, &mut ctx).await;
        assert!(runtime.control_authorized(&ctx, "jobs_ack"));
        let (start_tx, start_rx) = mpsc::channel();
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let executed = Arc::new(AtomicBool::new(false));
        let executed_for_revocation = executed.clone();
        let actor = ctx.actor.clone();
        let change = std::thread::spawn(move || {
            start_rx.recv().unwrap();
            attempt_tx.send(()).unwrap();
            agent
                .revoke_registered_source_tool(&actor, "jobs_ack", &ToolSource::trusted_host())
                .unwrap();
            assert!(
                executed_for_revocation.load(Ordering::SeqCst),
                "Control grant publication must wait for in-flight effect"
            );
        });
        let value = runtime
            .with_finite_ack_commit(&ctx, &host, &id, || {
                start_tx.send(()).unwrap();
                attempt_rx.recv().unwrap();
                executed.store(true, Ordering::SeqCst);
                Ok(42)
            })
            .unwrap();
        assert_eq!(value, 42);
        change.join().unwrap();
        assert!(!runtime.control_authorized(&ctx, "jobs_ack"));
        assert!(matches!(
            runtime.with_finite_ack_commit(&ctx, &host, &id, || -> Result<()> {
                panic!("revoked grant executed")
            }),
            Err(Error::Denied(_))
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn control_gate_failing_after_effect_reports_uncertain_not_denied() {
        struct FaultAfterCommit;
        impl aw_agent_core::control::AgentStepGate for FaultAfterCommit {
            fn checkpoint<'a>(
                &'a self,
                _: u64,
                _: u32,
                _: aw_agent_core::control::AgentGatePoint,
            ) -> aw_agent_core::JournalFuture<'a, ()> {
                Box::pin(async { Ok(()) })
            }
            fn allow_tool(
                &self,
                _: &str,
                _: &ToolSource,
                _: &ToolEffect,
            ) -> aw_agent_core::Result<()> {
                Ok(())
            }
            fn with_authorized_tool_commit(
                &self,
                _: &str,
                _: &ToolSource,
                _: &ToolEffect,
                commit: &mut dyn FnMut() -> aw_agent_core::Result<()>,
            ) -> aw_agent_core::Result<()> {
                commit()?;
                Err(aw_agent_core::Error::Denied(
                    "injected post-effect gate failure",
                ))
            }
        }
        let (root, _agent, runtime, mut ctx) = fixture();
        let (host, id, _) = retained_ack_result(&root, &runtime, &mut ctx).await;
        ctx.live_step_gate = Some(Arc::new(FaultAfterCommit));
        let executed = std::cell::Cell::new(0usize);
        assert!(matches!(
            runtime.with_finite_ack_commit(&ctx, &host, &id, || {
                executed.set(executed.get() + 1);
                Ok(7)
            }),
            Err(Error::Transport(
                "Job ACK outcome uncertain; inspect before retry"
            ))
        ));
        assert_eq!(
            executed.get(),
            1,
            "no implicit retry after an uncertain effect"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn live_envelope_independently_gates_finite_read_and_ack() {
        use aw_tools::filesystem::job_manager::OutputStream;
        use std::sync::atomic::{AtomicBool, Ordering};

        let (root, _agent, runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "x".repeat(2048)).unwrap();
        ctx.result_budget_bytes = 512;
        ctx.call_id = "live-envelope-job".into();
        let handoff = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&handoff.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let original = host
            .manager()
            .output_summary(&id, 1, OutputStream::Result)
            .unwrap()
            .0;
        assert!(original.retained_bytes > 512);

        // The original ToolPolicy grants both, but the captured Actor gate
        // can independently and live-revocably deny either operation.
        assert!(runtime.payload_read_authorized(&ctx));
        assert!(runtime.control_authorized(&ctx, "jobs_ack"));
        let gate = Arc::new(LiveEnvelopeGate {
            read: AtomicBool::new(false),
            ack: AtomicBool::new(false),
        });
        ctx.live_step_gate = Some(gate.clone());
        assert!(!runtime.payload_read_authorized(&ctx));
        assert!(!runtime.control_authorized(&ctx, "jobs_ack"));

        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        assert!(matches!(
            read.execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"result","offset":0,"limit":100
                })
            )
            .await,
            Err(Error::Denied("Job payload authority is not live"))
        ));
        ctx.effect = ToolEffect::Control;
        let ack =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Ack);
        assert!(matches!(
            ack.execute(
                ctx.clone(),
                &json!({
                    "ref":reference
                })
            )
            .await,
            Err(Error::Denied(
                "current Actor Envelope forbids this exact peer tool"
            ))
        ));
        assert_eq!(
            host.manager()
                .output_summary(&id, 1, OutputStream::Result)
                .unwrap()
                .0
                .retained_bytes,
            original.retained_bytes,
            "denied read/Control must not consume or release the original payload"
        );

        gate.read.store(true, Ordering::Release);
        assert!(runtime.payload_read_authorized(&ctx));
        let page = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"result","offset":0,"limit":100
                }),
            )
            .await
            .unwrap();
        assert!(!page.is_error);
        gate.read.store(false, Ordering::Release);
        assert!(!runtime.payload_read_authorized(&ctx));

        gate.ack.store(true, Ordering::Release);
        assert!(runtime.control_authorized(&ctx, "jobs_ack"));
        let released = ack
            .execute(ctx.clone(), &json!({"ref":reference}))
            .await
            .unwrap();
        assert!(released.content.contains("ack=all"), "{}", released.content);
        assert!(host
            .manager()
            .output_summary(&id, 1, OutputStream::Result)
            .is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_job_namespace_is_single_agent_audience_and_actor_bound() {
        let (root, _agent, runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "x".repeat(2048)).unwrap();
        ctx.call_id = "single-audience".into();
        ctx.result_budget_bytes = 512;
        let receipt = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&receipt.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        assert!(host.payload_authorized(&ctx.actor, &id));

        let (session, branch) = runtime.test_scope_identity();
        let mut other_agent = ctx.clone();
        other_agent.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:1",
                &session,
                &branch,
            )
            .unwrap(),
        );
        assert!(
            matches!(
                runtime.host_for(&other_agent),
                Err(Error::Conflict(
                    "live Job namespace cannot be rebound to another Agent"
                ))
            ),
            "another Agent's Job controls must not reuse this Job namespace"
        );

        let mut other_actor = ctx.clone();
        other_actor.actor = PrincipalId::new("different-actor").unwrap();
        let same_host = runtime.host_for(&other_actor).unwrap();
        assert!(
            !same_host.payload_authorized(&other_actor.actor, &id),
            "a second Actor cannot inherit the producing Actor's result read"
        );
        assert!(
            host.manager().job_output_owner(&id).is_ok(),
            "the existing single-Agent audience retains the stable Job lease"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn finite_jobs_read_only_credits_the_final_bounded_page() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, mut ctx) = fixture();
        fs::write(root.join("a.txt"), "x".repeat(2048)).unwrap();
        ctx.call_id = "credit-batch".into();
        ctx.result_budget_bytes = 512;
        let batch = Batch::new(runtime.clone());
        let started = batch
            .execute(
                ctx.clone(),
                &json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false,"lines":4}]
                ]}),
            )
            .await
            .unwrap();
        assert!(started
            .content
            .contains(" next=jobs_get|jobs_read no-rerun"));
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let owner = host.manager().job_output_owner(&id).unwrap();
        // A Graph root synthesizes an aggregate result (not an owned byte
        // stream). Node ref n:1 targets the exact retained result lease.
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let summary = host
            .manager()
            .output_summary(&id, 1, OutputStream::Result)
            .unwrap()
            .0;
        assert!(summary.retained_bytes > 512);
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        assert_eq!(
            host.manager()
                .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, 1),
            Err(aw_tools::filesystem::job_manager::Error::InvalidOutput),
            "unconsumed native result has no delivered proof"
        );
        ctx.result_budget_bytes = 512;
        let page = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"result","offset":0,"limit":4096,"encoding":"base64"
                }),
            )
            .await
            .unwrap();
        assert!(!page.is_error, "{}", page.content);
        assert!(page.content.len() <= 512);
        let next: u64 = page
            .content
            .lines()
            .find_map(|line| line.strip_prefix("more offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert!(next > 0 && next < summary.retained_bytes);
        assert_eq!(
            host.manager().acknowledge_delivered_output(
                &id,
                1,
                OutputStream::Result,
                owner,
                next + 1
            ),
            Err(aw_tools::filesystem::job_manager::Error::InvalidOutput),
            "bytes fetched but omitted by the final projector are not ACKable"
        );
        let acknowledged = host
            .manager()
            .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, next)
            .unwrap();
        assert!(acknowledged.changed && !acknowledged.released);

        // A later successfully rendered page still cannot advance the prefix
        // across unread bytes.
        let skipped = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"result","offset":next+100,
                    "limit":80,"encoding":"base64"
                }),
            )
            .await
            .unwrap();
        assert!(!skipped.is_error);
        assert_eq!(
            host.manager().acknowledge_delivered_output(
                &id,
                1,
                OutputStream::Result,
                owner,
                next + 101
            ),
            Err(aw_tools::filesystem::job_manager::Error::InvalidOutput)
        );
        // Only the next contiguous page extends the ACKable prefix.
        let contiguous = read
            .execute(
                ctx.clone(),
                &json!({
                    "ref":reference,"view":"result","offset":next,
                    "limit":80,"encoding":"base64"
                }),
            )
            .await
            .unwrap();
        let next_contiguous: u64 = contiguous
            .content
            .lines()
            .find_map(|line| line.strip_prefix("more offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert!(next_contiguous > next);
        host.manager()
            .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, next_contiguous)
            .unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn unified_jobs_read_omitted_limit_uses_shared_page_default() {
        use aw_tools::toolset::JobProfile;
        let (root, agent, _default_runtime, mut ctx) = fixture();
        let line = format!("{}\n", "x".repeat(20));
        fs::write(root.join("large.txt"), line.repeat(100)).unwrap();
        let limits = crate::LocalToolLimits {
            job_profile: JobProfile {
                read_page_default_bytes: 512,
                read_page_max_bytes: 1024,
                ..Default::default()
            },
            ..Default::default()
        };
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let (session, branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                session,
                branch,
            )
            .unwrap(),
        );
        ctx.call_id = "default-page-batch".into();
        // Force durable handoff; retained output is much larger than this
        // deliberately tiny configured read-page default.
        ctx.result_budget_bytes = 512;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({"ops":[
                    ["read",{"path":"large.txt","numbered":false,"lines":200}]
                ]}),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        ctx.result_budget_bytes = aw_agent_core::tool::MAX_TOOL_RESULT_BYTES;
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let read = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::Read);
        let page = read
            .execute(
                ctx,
                &json!({"ref":reference,"view":"result","offset":0,"encoding":"text"}),
            )
            .await
            .unwrap();
        assert_eq!(
            page.content.lines().last(),
            Some("more offset=512"),
            "omitted limit must use JobProfile.read_page_default_bytes"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn one_byte_jobs_read_page_uses_normal_serialized_envelope() {
        use aw_tools::toolset::JobProfile;
        let (root, agent, _default_runtime, mut ctx) = fixture();
        fs::write(
            root.join("one-byte-page.txt"),
            "abcdef
",
        )
        .unwrap();
        let limits = crate::LocalToolLimits {
            job_profile: JobProfile {
                read_page_default_bytes: 1,
                read_page_max_bytes: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let (session, branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                session,
                branch,
            )
            .unwrap(),
        );
        ctx.call_id = "one-byte-page-batch".into();
        // Force durable handoff with an ordinary factual response envelope.
        ctx.result_budget_bytes = aw_agent_core::tool::MIN_TOOL_RESULT_BYTES;
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "background":true,
                    "ops":[["read",{"path":"one-byte-page.txt","numbered":false,"lines":8}]]
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(&ctx).unwrap();
        let reference = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let read = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::Read);
        let page = read
            .execute(
                ctx,
                &json!({"ref":reference,"view":"result","offset":0,"limit":1,"wait_ms":1000,"encoding":"text"}),
            )
            .await
            .unwrap();
        assert!(
            page.content.len() > 1,
            "serialized envelope metadata is not raw page data"
        );
        assert!(page.content.len() <= aw_agent_core::tool::MIN_TOOL_RESULT_BYTES);
        assert_eq!(
            page.content.lines().last(),
            Some("more offset=1"),
            "one raw byte must advance by exactly one byte inside the larger response envelope"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn job_controls_cover_start_list_get_output_ack_cancel_and_restart() {
        let (root, _agent, runtime, mut ctx) = fixture();
        ctx.call_id = "start-call".into();
        let start = JobControl::new(runtime.clone(), JobToolKind::Start);
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let list = JobControl::new(runtime.clone(), JobToolKind::List);
        let output = JobControl::new(runtime.clone(), JobToolKind::Output);
        let ack = JobControl::new(runtime.clone(), JobToolKind::Ack);
        let cancel = JobControl::new(runtime.clone(), JobToolKind::Cancel);
        let restart = JobControl::new(runtime.clone(), JobToolKind::Restart);

        let started = start
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        assert!(started.content.starts_with("running j"));
        let id = started
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();

        let terminal = wait_terminal(&get, ctx.clone(), &id).await;
        assert_eq!(terminal, "ok read");
        let listed = list.execute(ctx.clone(), &json!({})).await.unwrap();
        assert!(listed
            .content
            .lines()
            .any(|line| line == format!("{id} read ok")));

        let page = output
            .execute(
                ctx.clone(),
                &json!({"id":id,"encoding":"text","max_output_bytes":64}),
            )
            .await
            .unwrap();
        assert_eq!(page.content, "a\n");
        let encoded = output
            .execute(
                ctx.clone(),
                &json!({"id":id,"encoding":"base64","max_output_bytes":64}),
            )
            .await
            .unwrap();
        assert_eq!(encoded.content, "YQo=");
        let acked = ack
            .execute(ctx.clone(), &json!({"id":id,"offset":2}))
            .await
            .unwrap();
        assert!(acked.content.starts_with("j:"));
        assert!(acked.content.contains(" ok ack="));
        assert_eq!(
            runtime
                .host_for(&ctx)
                .unwrap()
                .manager()
                .spool_usage()
                .unwrap()
                .0,
            0
        );

        let unchanged = cancel
            .execute(ctx.clone(), &json!({"id":id}))
            .await
            .unwrap();
        assert!(unchanged.content.starts_with("j:"));
        assert!(unchanged.content.contains(" cancel=unchanged"));

        let mut restart_ctx = ctx.clone();
        restart_ctx.call_id = "restart-call".into();
        restart_ctx.effect = ToolEffect::Write;
        let restarted = restart
            .execute(restart_ctx.clone(), &json!({"id":id}))
            .await
            .unwrap();
        let restarted_id = restarted
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        assert_ne!(restarted_id, id);
        assert_eq!(
            wait_terminal(&get, restart_ctx.clone(), &restarted_id).await,
            "ok read"
        );
        // Duplicate delivery of the same restart call resolves to the same new Job.
        let duplicate = restart
            .execute(restart_ctx, &json!({"id":id}))
            .await
            .unwrap();
        assert_eq!(duplicate.content, format!("running {restarted_id}"));
        assert_eq!(wait_terminal(&get, ctx.clone(), &id).await, "ok read");
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn multi_node_output_requires_explicit_node_and_list_pages() {
        let (root, _agent, runtime, mut ctx) = fixture();
        fs::write(root.join("b.txt"), "b\n").unwrap();
        ctx.call_id = "multi-start".into();
        let start = JobControl::new(runtime.clone(), JobToolKind::Start);
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let output = JobControl::new(runtime.clone(), JobToolKind::Output);
        let list = JobControl::new(runtime.clone(), JobToolKind::List);
        let started = start
            .execute(
                ctx.clone(),
                &json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false},"*"],
                    ["read",{"path":"b.txt","numbered":false},"*"]
                ]}),
            )
            .await
            .unwrap();
        let id = started
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        let status = wait_terminal(&get, ctx.clone(), &id).await;
        assert!(status.starts_with("ok graph 2/2"));
        assert!(output
            .execute(ctx.clone(), &json!({"id":id}))
            .await
            .is_err());
        assert_eq!(
            output
                .execute(
                    ctx.clone(),
                    &json!({"id":id,"node":2,"max_output_bytes":64})
                )
                .await
                .unwrap()
                .content,
            "b\n"
        );
        let page = list
            .execute(ctx, &json!({"offset":0,"limit":1}))
            .await
            .unwrap();
        assert!(page.content.contains("more offset=1") || page.content.lines().count() == 1);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn revoked_then_regranted_tool_keeps_status_but_denies_old_payload() {
        let (root, mut agent, runtime, mut ctx) = fixture();
        ctx.call_id = "revocation-start".into();
        let start = JobControl::new(runtime.clone(), JobToolKind::Start);
        let get = JobControl::new(runtime.clone(), JobToolKind::Get);
        let output = JobControl::new(runtime.clone(), JobToolKind::Output);
        let started = start
            .execute(
                ctx.clone(),
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .await
            .unwrap();
        let id = started
            .content
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        assert_eq!(wait_terminal(&get, ctx.clone(), &id).await, "ok read");
        assert_eq!(
            output
                .execute(ctx.clone(), &json!({"id":id,"max_output_bytes":64}))
                .await
                .unwrap()
                .content,
            "a\n"
        );

        let actor = ctx.actor.clone();
        agent
            .revoke_registered_source_tool(&actor, "read", &ToolSource::trusted_host())
            .unwrap();
        assert_eq!(wait_terminal(&get, ctx.clone(), &id).await, "ok read");
        assert!(output
            .execute(ctx.clone(), &json!({"id":id,"max_output_bytes":64}))
            .await
            .is_err());
        agent.permit_registered_host_tool(actor, "read").unwrap();
        // Regrant is a new exact grant generation; old retained bytes stay closed.
        assert!(output
            .execute(ctx, &json!({"id":id,"max_output_bytes":64}))
            .await
            .is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn shell_node_output_infers_stdout_and_accepts_explicit_streams() {
        use aw_tools::filesystem::{
            batch::{Graph, NodeTool},
            footprint::Footprint,
            job_manager::{
                plan_graph, JobManager, Limits, NodePolicy, RuntimeAdmission, SemanticBudget,
            },
        };
        let graph = Graph::compile_with(
            &json!({"ops":[["bash",{"command":"true"}]]}),
            |name| (name == "bash").then_some(NodeTool::Bash),
            |_, args| args.is_object(),
        )
        .unwrap();
        let plans = plan_graph(&graph, |_, _| {
            Ok::<_, ()>(NodePolicy {
                budget: SemanticBudget {
                    work_bytes: 1,
                    result_bytes: 1024,
                },
                footprint: Footprint::unknown(true, true),
                registry_generation: 1,
                authority_binding: [1; 32],
                runtime_binding: [2; 32],
                task_result_eligible: false,
            })
        })
        .unwrap();
        let manager = JobManager::new(Limits::default()).unwrap();
        manager
            .admit_runtime(
                graph,
                plans,
                RuntimeAdmission {
                    id: "shell",
                    runtime_session: "session",
                    epoch: 1,
                    admission_sequence: 1,
                    width: 1,
                    exposed: true,
                },
            )
            .unwrap();
        assert_eq!(
            JobControl::stream(&manager, "shell", 1, &json!({})).unwrap(),
            OutputStream::Stdout
        );
        assert_eq!(
            JobControl::stream(&manager, "shell", 1, &json!({"stream":"stderr"})).unwrap(),
            OutputStream::Stderr
        );
        assert_eq!(
            JobControl::stream(&manager, "shell", 1, &json!({"stream":"result"})).unwrap(),
            OutputStream::Result
        );
    }

    async fn settled_list_job(
        runtime: &Arc<JobRuntime>,
        ctx: &mut ToolContext,
        call: &str,
    ) -> String {
        ctx.call_id = call.into();
        let started = Batch::new(runtime.clone())
            .execute(
                ctx.clone(),
                &json!({
                    "ops":[["read",{"path":"a.txt","numbered":false}]],
                    "background":true
                }),
            )
            .await
            .unwrap();
        let id = handoff_job_id(&started.content).to_owned();
        let host = runtime.host_for(ctx).unwrap();
        let reference = host.job_ref(&id, None).unwrap().to_string();
        runtime
            .get_finite(
                ctx,
                crate::finite_job_get::FiniteJobGet {
                    tail: Some(0),
                    wait_ms: 2_000,
                    ..crate::finite_job_get::FiniteJobGet::new(&reference)
                },
            )
            .await
            .unwrap();
        assert!(host.manager().get(&id).unwrap().is_known_terminal());
        id
    }

    #[derive(Clone, Copy, Debug)]
    enum FiniteListing {
        Children,
        Tree,
    }

    impl FiniteListing {
        fn scope(self) -> &'static str {
            match self {
                Self::Children => "children",
                Self::Tree => "tree",
            }
        }

        fn other(self) -> Self {
            match self {
                Self::Children => Self::Tree,
                Self::Tree => Self::Children,
            }
        }

        async fn list(
            self,
            runtime: &JobRuntime,
            ctx: &ToolContext,
            reference: &str,
            page: crate::jobs_list::JobsList<'_>,
        ) -> Result<ToolOutput> {
            match self {
                Self::Children => {
                    runtime
                        .list_finite_children_routed(ctx, reference, page)
                        .await
                }
                Self::Tree => runtime.list_finite_tree(ctx, reference, page).await,
            }
        }
    }

    #[tokio::test]
    async fn finite_children_list_resumes_graph_ties_under_original_authority() {
        check_finite_listing(FiniteListing::Children).await;
    }

    #[tokio::test]
    async fn finite_tree_resumes_graph_ties_under_original_authority() {
        check_finite_listing(FiniteListing::Tree).await;
    }

    async fn check_finite_listing(listing: FiniteListing) {
        use crate::jobs_list::JobsList;
        let (root, mut agent, runtime, mut ctx) = fixture();
        ctx.effect = ToolEffect::Read;
        let host = runtime.host_for(&ctx).unwrap();
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::List);
        assert_eq!(
            wire.spec().parameters["properties"]["scope"]["enum"],
            json!(["children", "tree", "turns"])
        );
        // Prepare without running nodes: membership is fixed at publication, not settlement.
        let prepare = |count, kind| {
            host.prepare_finite(
                &ctx,
                &json!({"ops":vec![json!(["read",{"path":"a.txt","numbered":false}]);count]}),
                kind,
            )
            .unwrap()
        };
        let graph = host.admit(prepare(12, FiniteJobKind::Graph)).unwrap();
        let graph_ref = host.job_ref(&graph, None).unwrap().to_string();
        let process = host.admit(prepare(1, FiniteJobKind::Process)).unwrap();
        let process_ref = host.job_ref(&process, None).unwrap().to_string();
        for unavailable in [graph_ref.as_str(), process_ref.as_str(), "j:missing"] {
            assert!(matches!(
                listing
                    .list(&runtime, &ctx, unavailable, JobsList::default())
                    .await,
                Err(Error::Denied(_))
            ));
        }
        host.expose(&graph).unwrap();
        host.expose(&process).unwrap();
        let other = host.admit(prepare(2, FiniteJobKind::Graph)).unwrap();
        host.expose(&other).unwrap();
        let other = host.job_ref(&other, None).unwrap().to_string();
        for peer in ["jobs_get", "jobs_read", "read"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, peer, &ToolSource::trusted_host())
                .unwrap();
        }
        let empty = listing
            .list(&runtime, &ctx, &process_ref, JobsList::default())
            .await
            .unwrap();
        assert_eq!(empty, ToolOutput::text(""));
        for args in [
            json!({"ref":process_ref}),
            json!({"ref":process_ref,"scope":listing.scope()}),
        ] {
            assert_eq!(wire.execute(ctx.clone(), &args).await.unwrap(), empty);
        }
        let canonical = host.execution_ref(&graph, None).unwrap().canonical();
        let contextual = format!("t:{}/{}", ctx.turn_id, graph_ref);
        assert_eq!(
            listing
                .list(&runtime, &ctx, &contextual, JobsList::default())
                .await
                .unwrap(),
            runtime
                .list_finite_children(&ctx, &canonical, JobsList::default())
                .unwrap()
        );
        ctx.result_budget_bytes = 512;
        let mut cursor: Option<String> = None;
        let mut observed = Vec::new();
        let mut pages = 0;
        loop {
            let page = JobsList {
                limit: Some(12),
                cursor: cursor.as_deref(),
            };
            // Start with the canonical ref, resume with its Turn-relative and flat aliases.
            let anchor = if cursor.is_some() {
                &contextual
            } else {
                &canonical
            };
            let out = listing.list(&runtime, &ctx, anchor, page).await.unwrap();
            out.validate_with_limit(ctx.result_budget_bytes).unwrap();
            assert_eq!(
                wire.execute(
                    ctx.clone(),
                    &json!({"ref":graph_ref, "scope":listing.scope(),"cursor":cursor,"limit":12})
                )
                .await
                .unwrap(),
                out
            );
            pages += 1;
            let mut next = None;
            for line in out.content.lines() {
                if let Some(c) = line.strip_prefix("more cursor=") {
                    next = Some(c.to_owned());
                } else {
                    observed.push(line.split_whitespace().next().unwrap().to_owned());
                    assert!(line.contains(" read waiting rev="), "{line}");
                }
            }
            assert!(pages <= 12);
            let Some(c) = next else {
                break;
            };
            let resume = JobsList {
                limit: Some(1),
                cursor: Some(&c),
            };
            assert!(matches!(
                listing
                    .other()
                    .list(&runtime, &ctx, &canonical, resume)
                    .await,
                Err(Error::Denied(_))
            ));
            for wrong in [&other, &process_ref] {
                assert!(listing.list(&runtime, &ctx, wrong, resume).await.is_err());
            }
            assert!(runtime.list_jobs(&ctx, resume).await.is_err());
            cursor = Some(c);
        }
        assert!(
            pages > 1,
            "byte budget must stop the page before the row limit"
        );
        let expected =
            [1, 10, 11, 12, 2, 3, 4, 5, 6, 7, 8, 9].map(|n| format!("{graph_ref}/n:{n}"));
        assert_eq!(observed, expected);
        for args in [
            json!({"ref":format!("{graph_ref}/n:1")}),
            json!({"ref":graph_ref,"scope":"turns"}),
            json!({"ref":"t:1","scope":"turns"}),
        ] {
            assert!(wire.validate(&args).is_err());
        }
        agent
            .revoke_registered_source_tool(&ctx.actor, "jobs_list", &ToolSource::trusted_host())
            .unwrap();
        assert!(listing
            .list(&runtime, &ctx, &process_ref, JobsList::default())
            .await
            .is_err());
        agent
            .permit_registered_host_tool(ctx.actor.clone(), "jobs_list")
            .unwrap();
        assert!(listing
            .list(
                &runtime,
                &ctx,
                &graph_ref,
                JobsList {
                    cursor: cursor.as_deref(),
                    limit: Some(1)
                }
            )
            .await
            .is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_jobs_list_pages_complete_status_without_payload_or_producer_grants() {
        use crate::jobs_list::JobsList;

        let (root, mut agent, runtime, mut ctx) = fixture();
        ctx.effect = ToolEffect::Read;
        let empty = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: None,
                    limit: None,
                },
            )
            .await
            .unwrap();
        assert!(empty.content.is_empty());
        agent
            .revoke_registered_source_tool(&ctx.actor, "jobs_list", &ToolSource::trusted_host())
            .unwrap();
        assert!(
            matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: None,
                            limit: None
                        }
                    )
                    .await,
                Err(Error::Denied(_))
            ),
            "even an empty first page requires jobs_list"
        );
        agent
            .permit_registered_host_tool(ctx.actor.clone(), "jobs_list")
            .unwrap();

        fs::write(root.join("a.txt"), "SECRET_LIST_PAYLOAD".repeat(200)).unwrap();
        let mut ids = Vec::new();
        for index in 0..4 {
            ids.push(settled_list_job(&runtime, &mut ctx, &format!("list-job-{index}")).await);
        }
        let host = runtime.host_for(&ctx).unwrap();
        let expected = ids
            .iter()
            .rev()
            .map(|id| host.job_ref(id, None).unwrap().to_string())
            .collect::<Vec<_>>();
        for peer in ["read", "jobs_read", "jobs_get", "jobs_ack"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, peer, &ToolSource::trusted_host())
                .unwrap();
        }
        runtime.close_owner(ctx.scope.as_ref()).await.unwrap();
        assert!(!host.payload_authorized(&ctx.actor, &ids[0]));
        ctx.result_budget_bytes = 512;
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::List);
        let mut cursor: Option<String> = None;
        let mut first_cursor = None;
        let mut observed = Vec::new();
        let mut pages = 0;
        loop {
            let page = runtime
                .list_jobs(
                    &ctx,
                    JobsList {
                        cursor: cursor.as_deref(),
                        limit: Some(4),
                    },
                )
                .await
                .unwrap();
            page.validate_with_limit(512).unwrap();
            assert!(!page.content.contains("SECRET_LIST_PAYLOAD"));
            assert_eq!(
                wire.execute(ctx.clone(), &json!({"cursor":cursor,"limit":4}))
                    .await
                    .unwrap(),
                page
            );
            let mut next = None;
            for line in page.content.lines() {
                if let Some(value) = line.strip_prefix("more cursor=") {
                    next = Some(value.to_owned());
                } else {
                    assert!(line.contains("provenance="), "{line}");
                    observed.push(line.split_whitespace().next().unwrap().to_owned());
                }
            }
            pages += 1;
            assert!(pages <= ids.len(), "List must make bounded row progress");
            if first_cursor.is_none() {
                first_cursor = next.clone();
            }
            let Some(next) = next else { break };
            assert_ne!(cursor.as_deref(), Some(next.as_str()));
            cursor = Some(next);
        }
        assert!(
            pages > 1,
            "the valid small budget must exercise continuation fitting"
        );
        assert_eq!(
            observed, expected,
            "no returned cursor may skip an unrendered root"
        );
        for id in &ids {
            assert_result_has_no_delivery_credit(&host, id);
        }
        for limit in [0, runtime.job_list_limit() + 1] {
            assert!(matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: None,
                            limit: Some(limit)
                        }
                    )
                    .await,
                Err(Error::Denied(_))
            ));
        }
        let long_cursor = "x".repeat(513);
        for cursor in ["", long_cursor.as_str()] {
            assert!(matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: Some(cursor),
                            limit: None
                        }
                    )
                    .await,
                Err(Error::Denied(_))
            ));
        }
        agent
            .revoke_registered_source_tool(&ctx.actor, "jobs_list", &ToolSource::trusted_host())
            .unwrap();
        agent
            .permit_registered_host_tool(ctx.actor.clone(), "jobs_list")
            .unwrap();
        assert!(
            matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: first_cursor.as_deref(),
                            limit: Some(4)
                        }
                    )
                    .await,
                Err(Error::Denied(_))
            ),
            "a replacement grant cannot revive the original cursor"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_jobs_list_oversized_singleton_never_becomes_empty_success() {
        use crate::jobs_list::JobsList;

        let (root, _agent, runtime, mut ctx) = fixture();
        let handle = "a".repeat(64);
        let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
        let binding = ctx.execution_owner.as_ref().unwrap();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                &canonical,
                binding.session_id(),
                binding.branch_id(),
            )
            .unwrap(),
        );
        ctx.result_budget_bytes = 4096;
        let id = settled_list_job(&runtime, &mut ctx, "list-large-provenance").await;
        ctx.effect = ToolEffect::Read;
        let full = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: None,
                    limit: None,
                },
            )
            .await
            .unwrap();
        assert!(full.content.contains(&id));
        assert!(matches!(
            full.validate_with_limit(512),
            Err(Error::Limit(_))
        ));
        ctx.result_budget_bytes = 512;
        assert!(
            matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: None,
                            limit: None
                        }
                    )
                    .await,
                Err(Error::Limit(_))
            ),
            "an oversized final root must not disappear into an empty success"
        );
        let wire = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::List);
        assert!(matches!(
            wire.execute(ctx, &json!({})).await,
            Err(Error::Limit(_))
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ListStage {
        Capture,
        Page,
        Row,
        Proof,
        Registration,
    }

    const LIST_CALLER: &str = "/d:0/i:0/p:0/a:0";
    const LIST_TARGET: &str = "/d:0/i:0/p:0/a:target";
    const LIST_CHILD: &str = "/d:0/i:0/p:0/a:child";
    const LIST_TURN: &str = "/d:0/i:0/p:0/a:target/t:7";
    const LIST_NAMESPACE: &str = "list-fixture";
    const LIST_WRITER_EPOCH: u64 = 7;

    // Each routed Turn fixture has at most one live row (never its lookahead).
    struct TurnPageProof {
        producer: Option<FiniteJobProvenance>,
        phase: std::sync::Mutex<Option<(ListStage, [u8; 32])>>,
    }

    #[derive(Clone, Copy, Default)]
    enum InclusiveReply {
        #[default]
        Original,
        OtherJob,
        Reseal {
            repeat_input: bool,
        },
    }

    #[derive(Default)]
    struct TurnTreePager {
        // Store positions survive manager retirement. Tests publish before scanning.
        publications: std::sync::Mutex<Vec<FiniteJobProvenance>>,
        page_grant: std::sync::Mutex<Option<[u8; 32]>>,
        inclusive_reply: std::sync::Mutex<InclusiveReply>,
        stale_turn: std::sync::atomic::AtomicBool,
        // Countdown to a finite-proof error and optional simultaneous Turn withdrawal.
        fail_finite: std::sync::Mutex<Option<(usize, bool)>>,
    }

    impl TurnTreePager {
        fn page(&self, request: AgentJobListRequest, inclusive: bool) -> Result<AgentChildrenPage> {
            let positions = self.publications.lock().unwrap();
            let after = match request.cursor.as_deref() {
                None if !inclusive => 0,
                Some(cursor) => cursor
                    .strip_prefix("tree-after-")
                    .or_else(|| cursor.strip_prefix("tree-fresh-"))
                    .and_then(|n| n.parse::<usize>().ok())
                    .filter(|n| (1..=positions.len()).contains(n))
                    .ok_or(Error::Denied("invalid Turn tree Store cursor"))?,
                _ => return Err(Error::Denied("missing inclusive Store cursor")),
            };
            let start = after - usize::from(inclusive);
            let end = start.saturating_add(request.limit).min(positions.len());
            let mut items: Vec<_> = (start..end)
                .map(|n| AgentJobListItem {
                    reference: positions[n].canonical_job_ref.clone(),
                    after_cursor: format!("tree-after-{}", n + 1),
                })
                .collect();
            if inclusive {
                match *self.inclusive_reply.lock().unwrap() {
                    InclusiveReply::Original => (),
                    // A real publication in the same Turn, but not this frontier's Job.
                    InclusiveReply::OtherJob => {
                        items[0].reference = positions[0].canonical_job_ref.clone()
                    }
                    InclusiveReply::Reseal { repeat_input } => {
                        items[0].after_cursor = format!("tree-fresh-{after}");
                        if repeat_input {
                            items[1].after_cursor = request.cursor.unwrap();
                        }
                    }
                }
            }
            let lookahead_finite = positions.get(end).map(|p| p.canonical_job_ref.clone());
            *self.page_grant.lock().unwrap() = Some(request.authority_fingerprint);
            Ok(AgentChildrenPage {
                page: AgentJobListPage {
                    next_cursor: lookahead_finite
                        .as_ref()
                        .map(|_| items.last().unwrap().after_cursor.clone()),
                    items,
                },
                statuses: Vec::new(),
                lookahead_agent: None,
                lookahead_finite,
                proof: request.authority_fingerprint,
            })
        }
    }

    #[derive(Default)]
    struct AgentTreePager {
        rows: std::sync::Mutex<Vec<AgentTreeItem>>,
        root: Option<[u8; 32]>,
        grant: std::sync::Mutex<[u8; 32]>,
        change_reply: std::sync::Mutex<Option<fn(&mut AgentTreePage)>>,
        withdrawn_path: std::sync::Mutex<Option<Vec<String>>>,
        proved_hosts: std::sync::Mutex<Vec<[u8; 32]>>,
    }

    impl AgentTreePager {
        // Distinct from the request fingerprint: issued by the Store, not the observer.
        const PROOF: [u8; 32] = [0x47; 32];

        fn check_observer(
            &self,
            ctx: &ToolContext,
            root: Option<&AgentListHost>,
            writer: Option<u64>,
        ) {
            assert_eq!(root.map(AgentListHost::id), self.root);
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                LIST_CALLER
            );
            assert_eq!(ctx.scope.as_ref().unwrap().session_id, "list-caller");
            assert_eq!(writer, Some(LIST_WRITER_EPOCH));
        }

        fn page(&self, q: AgentJobListRequest, inclusive: bool) -> Result<AgentTreePage> {
            let rows = self.rows.lock().unwrap();
            let start = match q.cursor.as_deref() {
                None if !inclusive => 0,
                Some(cursor) => rows
                    .iter()
                    .position(|r| r.after_cursor == cursor)
                    .map(|i| i + usize::from(!inclusive))
                    .ok_or(Error::Denied("unknown Agent tree Store position"))?,
                _ => return Err(Error::Denied("missing Agent tree Store position")),
            };
            let end = start.saturating_add(q.limit).min(rows.len());
            assert_ne!(q.authority_fingerprint, [0; 32]);
            *self.grant.lock().unwrap() = q.authority_fingerprint;
            self.proved_hosts.lock().unwrap().clear();
            let mut reply = AgentTreePage {
                items: rows[start..end].to_vec(),
                lookahead: rows.get(end).cloned(),
                replayed: inclusive,
                proof: Self::PROOF,
            };
            if let Some(change) = *self.change_reply.lock().unwrap() {
                change(&mut reply);
            }
            Ok(reply)
        }
    }

    struct ListRouterFixture {
        turn_list: Option<turn_list::Probe>,
        agent_tree: Option<Arc<AgentTreePager>>,
        tree: Option<Arc<TurnTreePager>>,
        foreign_turn: Option<TurnPageProof>,
        finite_parent: Option<(FiniteJobProvenance, std::sync::atomic::AtomicUsize)>,
        registered_target: Option<Arc<std::sync::Mutex<AgentListHost>>>,
        lookahead_finite: Option<String>,
        on_children: Box<dyn Fn(ListStage) -> Result<()> + Send + Sync>,
        expected_agents: Option<&'static [&'static str]>,
        statuses: Vec<AgentChildStatus>,
        lookahead_agent: Option<&'static str>,
        references: Vec<String>,
        rows: std::collections::HashMap<String, ToolOutput>,
        park: Option<&'static str>,
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
    }

    impl ListRouterFixture {
        fn page(
            &self,
            request: crate::agent_jobs::AgentJobListRequest,
        ) -> crate::agent_jobs::AgentJobListPage {
            let start = request
                .cursor
                .as_deref()
                .map(|cursor| {
                    cursor
                        .strip_prefix("list-after-")
                        .unwrap()
                        .parse::<usize>()
                        .unwrap()
                })
                .unwrap_or(0);
            let end = start
                .saturating_add(request.limit)
                .min(self.references.len());
            let items = (start..end)
                .map(|index| crate::agent_jobs::AgentJobListItem {
                    reference: self.references[index].clone(),
                    after_cursor: format!("list-after-{}", index + 1),
                })
                .collect();
            crate::agent_jobs::AgentJobListPage {
                items,
                next_cursor: (end < self.references.len()).then(|| format!("list-after-{end}")),
            }
        }

        fn next_local_finite(&self, page: &AgentJobListPage) -> Option<String> {
            let next = page
                .next_cursor
                .as_ref()?
                .strip_prefix("list-after-")?
                .parse::<usize>()
                .ok()?;
            self.references.get(next).cloned()
        }

        fn install(self, runtime: &JobRuntime) {
            runtime.list_router_slot().replace(Arc::new(self)).unwrap();
        }

        fn for_target(target: &AgentListHost, references: Vec<String>) -> Self {
            let mut router = Self::new(Vec::new(), None);
            router.registered_target = Some(Arc::new(std::sync::Mutex::new(target.clone())));
            router.references = references;
            router
        }

        fn for_turn(
            target: &AgentListHost,
            references: Vec<String>,
            producer: Option<FiniteJobProvenance>,
        ) -> Self {
            Self {
                foreign_turn: Some(TurnPageProof {
                    producer,
                    phase: Default::default(),
                }),
                ..Self::for_target(target, references)
            }
        }

        fn check_turn_observer(
            &self,
            ctx: &ToolContext,
            target: &AgentListHost,
            turn: u64,
            writer: Option<u64>,
        ) -> &TurnPageProof {
            assert_eq!(turn, 7);
            assert_eq!(target.binding().canonical_ref(), LIST_TARGET);
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                LIST_CALLER
            );
            assert_eq!(ctx.scope.as_ref().unwrap().session_id, "list-caller");
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            self.foreign_turn
                .as_ref()
                .expect("unexpected foreign Turn route")
        }

        fn for_turn_tree(target: Option<&AgentListHost>, tree: Arc<TurnTreePager>) -> Self {
            let mut router = Self::new(Vec::new(), None);
            router.registered_target = target.cloned().map(|r| Arc::new(std::sync::Mutex::new(r)));
            router.tree = Some(tree);
            router
        }

        fn tree_observer(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            turn: u64,
            grant: [u8; 32],
            writer: Option<u64>,
        ) -> &TurnTreePager {
            assert_eq!(turn, 7);
            if target.is_some() {
                assert_eq!(
                    ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                    LIST_CALLER
                );
            }
            assert_eq!(ctx.scope.as_ref().unwrap().session_id, "list-caller");
            assert_eq!(
                target.map(AgentListHost::id),
                self.registered_target
                    .as_ref()
                    .map(|r| r.lock().unwrap().id())
            );
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            assert_ne!(grant, [0; 32]);
            self.tree.as_ref().expect("unexpected Turn tree read")
        }

        fn tree_finite_scope(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            p: &FiniteJobProvenance,
            grant: [u8; 32],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            let tree = self.tree_observer(ctx, target, p.original_turn, grant, writer);
            assert_eq!(
                p.original_agent_ref,
                target
                    .map(AgentListHost::binding)
                    .unwrap_or_else(|| ctx.execution_owner.as_ref().unwrap())
                    .canonical_ref()
            );
            assert_eq!(*tree.page_grant.lock().unwrap(), Some(grant));
            assert!(tree.publications.lock().unwrap().contains(p));
            (self.on_children)(ListStage::Row)?;
            let mut fault = tree.fail_finite.lock().unwrap();
            if let Some((remaining, withdraw)) = fault.as_mut() {
                *remaining -= 1;
                if *remaining == 0 {
                    if *withdraw {
                        tree.stale_turn
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    *fault = None;
                    return Err(Error::Limit("finite Store proof failed"));
                }
            }
            Ok(grant)
        }

        fn for_finite(target: &AgentListHost, parent: &FiniteJobProvenance) -> Self {
            let mut router = Self::for_target(target, Vec::new());
            router.finite_parent = Some((parent.clone(), Default::default()));
            router
        }

        fn new(rows: Vec<(String, Option<ToolOutput>)>, park: Option<&'static str>) -> Self {
            Self {
                turn_list: None,
                agent_tree: None,
                tree: None,
                finite_parent: None,
                foreign_turn: None,
                registered_target: None,
                lookahead_finite: None,
                on_children: Box::new(|_| Ok(())),
                expected_agents: None,
                statuses: Vec::new(),
                lookahead_agent: None,
                references: rows
                    .iter()
                    .map(|(reference, _)| reference.clone())
                    .collect(),
                rows: rows
                    .into_iter()
                    .filter_map(|(reference, row)| row.map(|row| (reference, row)))
                    .collect(),
                park,
                entered: tokio::sync::Notify::new(),
                release: tokio::sync::Notify::new(),
            }
        }
    }

    impl crate::agent_jobs::AgentJobRouter for ListRouterFixture {
        fn prepare_turn_list(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            _: AgentJobListRequest,
            writer: Option<u64>,
        ) -> Result<Box<dyn crate::agent_jobs::TurnListDraft>> {
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            assert_eq!(
                target.map(AgentListHost::id),
                self.registered_target
                    .as_ref()
                    .map(|r| r.lock().unwrap().id())
            );
            let draft = self
                .turn_list
                .clone()
                .expect("unexpected Turn timeline request");
            draft.prepare()
        }
        fn list_namespace(&self) -> Option<&str> {
            Some(LIST_NAMESPACE)
        }

        fn foreign_list_host(&self, _: &ToolContext, _: &str) -> Result<AgentListHost> {
            let route = self
                .registered_target
                .as_ref()
                .ok_or(Error::Denied("no target registered"))?
                .lock()
                .unwrap()
                .clone();
            if self.agent_tree.is_some()
                || self.tree.is_some()
                || self.park == Some("check-capture")
            {
                (self.on_children)(ListStage::Capture)?;
            }
            Ok(route)
        }

        fn check_foreign_list_host(&self, ctx: &ToolContext, target: &AgentListHost) -> Result<()> {
            let registered = self.foreign_list_host(ctx, target.binding().canonical_ref())?;
            if registered.id() != target.id() {
                return Err(Error::Denied("target registration changed"));
            }
            (self.on_children)(ListStage::Registration)
        }

        fn agent_tree_page(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            request: AgentJobListRequest,
            writer: Option<u64>,
            inclusive: bool,
        ) -> Result<AgentTreePage> {
            let tree = self
                .agent_tree
                .as_ref()
                .expect("unexpected Agent tree read");
            tree.check_observer(ctx, target, writer);
            (self.on_children)(ListStage::Page)?;
            tree.page(request, inclusive)
        }

        fn agent_tree_scope(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            grant: [u8; 32],
            writer: Option<u64>,
            paths: &[Vec<String>],
            hosts: &[AgentListHost],
        ) -> Result<[u8; 32]> {
            let tree = self.agent_tree.as_ref().unwrap();
            tree.check_observer(ctx, target, writer);
            assert_eq!(*tree.grant.lock().unwrap(), grant);
            *tree.proved_hosts.lock().unwrap() = hosts.iter().map(AgentListHost::id).collect();
            (self.on_children)(ListStage::Proof)?;
            // Only the original edge went away; independent endpoint Views remain live.
            if tree
                .withdrawn_path
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|p| paths.contains(p))
            {
                return Ok([0; 32]);
            }
            Ok(AgentTreePager::PROOF)
        }

        fn turn_tree_page(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            turn: u64,
            request: AgentJobListRequest,
            writer: Option<u64>,
            inclusive: bool,
        ) -> Result<AgentChildrenPage> {
            let tree = self.tree_observer(ctx, target, turn, request.authority_fingerprint, writer);
            (self.on_children)(ListStage::Page)?;
            tree.page(request, inclusive)
        }

        fn turn_tree_scope(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            turn: u64,
            mut grant: [u8; 32],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            let tree = self.tree_observer(ctx, target, turn, grant, writer);
            assert_eq!(tree.page_grant.lock().unwrap().take(), Some(grant));
            (self.on_children)(ListStage::Proof)?;
            if tree.stale_turn.load(std::sync::atomic::Ordering::SeqCst) {
                grant[0] ^= 1;
            }
            Ok(grant)
        }

        fn finite_list_scope(
            &self,
            ctx: &ToolContext,
            p: &FiniteJobProvenance,
            grant: [u8; 32],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            if self.tree.is_some() {
                return self.tree_finite_scope(ctx, None, p, grant, writer);
            }
            crate::jobs_list::check_scan(ctx)?;
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            let proof = self.finite_children_scope(ctx, p, grant)?;
            crate::jobs_list::check_scan(ctx)?;
            Ok(proof)
        }

        fn foreign_finite_children_scope(
            &self,
            ctx: &ToolContext,
            target: &AgentListHost,
            p: &FiniteJobProvenance,
            grant: [u8; 32],
            caller_writer_epoch: Option<u64>,
        ) -> Result<[u8; 32]> {
            assert_eq!(
                caller_writer_epoch,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            if self.tree.is_some() {
                return self.tree_finite_scope(ctx, Some(target), p, grant, caller_writer_epoch);
            }
            if let Some(tree) = &self.agent_tree {
                tree.check_observer(ctx, None, caller_writer_epoch);
                assert_eq!(target.binding().canonical_ref(), p.original_agent_ref);
                assert!(tree
                    .rows
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|r| r.reference == p.canonical_job_ref));
                (self.on_children)(ListStage::Row)?;
                return Ok(grant);
            }
            let (parent, calls) = self
                .finite_parent
                .as_ref()
                .expect("unexpected finite proof");
            assert_eq!(p, parent);
            assert_eq!(target.binding().canonical_ref(), p.original_agent_ref);
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                LIST_CALLER
            );
            assert_eq!(ctx.scope.as_ref().unwrap().session_id, "list-caller");
            assert_ne!(grant, [0; 32]);
            // One serial request per fixture; successful scans prove before and after projection.
            let stage = if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) % 2 == 0 {
                ListStage::Page
            } else {
                ListStage::Proof
            };
            (self.on_children)(stage)?;
            let mut proof = grant;
            if stage == ListStage::Proof && self.park == Some("finite-changed") {
                proof[0] ^= 1;
            }
            Ok(proof)
        }

        fn foreign_finite_scope(
            &self,
            ctx: &ToolContext,
            target: &AgentListHost,
            p: &FiniteJobProvenance,
            grant: [u8; 32],
        ) -> Result<()> {
            let turn = self
                .foreign_turn
                .as_ref()
                .ok_or(Error::Denied("no foreign row verifier installed"))?;
            self.check_foreign_list_host(ctx, target)?;
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                LIST_CALLER
            );
            assert_eq!(target.binding().canonical_ref(), p.original_agent_ref);
            assert_eq!(
                turn.phase.lock().unwrap().replace((ListStage::Row, grant)),
                Some((ListStage::Page, grant))
            );
            if turn.producer.as_ref() != Some(p) {
                return Err(Error::Denied("unknown original Turn producer"));
            }
            (self.on_children)(ListStage::Row)
        }

        fn foreign_turn_children_page(
            &self,
            ctx: &ToolContext,
            target: &AgentListHost,
            turn: u64,
            request: crate::agent_jobs::AgentJobListRequest,
            writer: Option<u64>,
        ) -> Result<AgentChildrenPage> {
            let turn = self.check_turn_observer(ctx, target, turn, writer);
            assert!(turn
                .phase
                .lock()
                .unwrap()
                .replace((ListStage::Page, request.authority_fingerprint))
                .is_none());
            self.agent_children_page(ctx, request)
        }

        fn foreign_turn_children_scope(
            &self,
            ctx: &ToolContext,
            target: &AgentListHost,
            turn: u64,
            mut grant: [u8; 32],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            let turn = self.check_turn_observer(ctx, target, turn, writer);
            let previous = if turn.producer.is_some() {
                ListStage::Row
            } else {
                ListStage::Page
            };
            assert_eq!(turn.phase.lock().unwrap().take(), Some((previous, grant)));
            (self.on_children)(ListStage::Proof)?;
            if self.park == Some("turn-changed") {
                grant[0] ^= 1;
            }
            Ok(grant)
        }

        fn foreign_agent_children_page(
            &self,
            ctx: &ToolContext,
            _: &AgentListHost,
            request: crate::agent_jobs::AgentJobListRequest,
        ) -> Result<AgentChildrenPage> {
            self.agent_children_page(ctx, request)
        }

        fn foreign_agent_children_scope(
            &self,
            ctx: &ToolContext,
            _: &AgentListHost,
            grant: [u8; 32],
            agents: &[&str],
        ) -> Result<[u8; 32]> {
            self.agent_children_scope(ctx, grant, agents)
        }

        fn observed_agent_children_page(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            request: AgentJobListRequest,
            writer: Option<u64>,
        ) -> Result<AgentChildrenPage> {
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            match target {
                Some(target) => self.foreign_agent_children_page(ctx, target, request),
                None => {
                    let mut page = self.agent_children_page(ctx, request)?;
                    if page.lookahead_agent.is_none() {
                        page.lookahead_finite = self.next_local_finite(&page.page);
                    }
                    Ok(page)
                }
            }
        }

        fn observed_agent_children_scope(
            &self,
            ctx: &ToolContext,
            target: Option<&AgentListHost>,
            grant: [u8; 32],
            agents: &[&str],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            match target {
                Some(target) => self.foreign_agent_children_scope(ctx, target, grant, agents),
                None => self.agent_children_scope(ctx, grant, agents),
            }
        }

        fn observed_turn_children_page(
            &self,
            ctx: &ToolContext,
            turn: u64,
            request: AgentJobListRequest,
            writer: Option<u64>,
        ) -> Result<AgentChildrenPage> {
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            let (page, proof) = self.turn_children_page(ctx, turn, request)?;
            let lookahead_finite = self.next_local_finite(&page);
            Ok(AgentChildrenPage {
                page,
                proof,
                statuses: Vec::new(),
                lookahead_agent: None,
                lookahead_finite,
            })
        }

        fn observed_turn_children_scope(
            &self,
            ctx: &ToolContext,
            turn: u64,
            grant: [u8; 32],
            writer: Option<u64>,
        ) -> Result<[u8; 32]> {
            assert_eq!(
                writer,
                ctx.live_step_gate.as_ref().map(|_| LIST_WRITER_EPOCH)
            );
            self.turn_children_scope(ctx, turn, grant)
        }

        fn agent_children_page(
            &self,
            _: &ToolContext,
            request: crate::agent_jobs::AgentJobListRequest,
        ) -> Result<AgentChildrenPage> {
            let grant = request.authority_fingerprint;
            assert_ne!(grant, [0; 32]);
            (self.on_children)(ListStage::Page)?;
            Ok(AgentChildrenPage {
                page: self.page(request),
                statuses: self.statuses.clone(),
                lookahead_agent: self.lookahead_agent.map(str::to_owned),
                lookahead_finite: self.lookahead_finite.clone(),
                proof: grant,
            })
        }

        fn agent_children_scope(
            &self,
            _: &ToolContext,
            grant: [u8; 32],
            agents: &[&str],
        ) -> Result<[u8; 32]> {
            if let Some(expected) = self.expected_agents {
                assert_eq!(agents, expected);
            }
            (self.on_children)(ListStage::Proof)?;
            Ok(if self.park == Some("agent-changed") {
                [0; 32]
            } else {
                grant
            })
        }

        fn turn_children_page(
            &self,
            _: &ToolContext,
            turn_id: u64,
            request: crate::agent_jobs::AgentJobListRequest,
        ) -> Result<(crate::agent_jobs::AgentJobListPage, [u8; 32])> {
            assert_eq!(turn_id, 7);
            assert_ne!(request.authority_fingerprint, [0; 32]);
            (self.on_children)(ListStage::Page)?;
            Ok((self.page(request), [1; 32]))
        }

        fn finite_children_scope(
            &self,
            _: &ToolContext,
            _: &crate::job_host::FiniteJobProvenance,
            _: [u8; 32],
        ) -> Result<[u8; 32]> {
            (self.on_children)(ListStage::Row)?;
            Ok([1; 32])
        }

        fn turn_children_scope(&self, _: &ToolContext, _: u64, _: [u8; 32]) -> Result<[u8; 32]> {
            (self.on_children)(ListStage::Proof)?;
            Ok(if self.park == Some("turn-changed") {
                [2; 32]
            } else {
                [1; 32]
            })
        }

        fn list<'a>(
            &'a self,
            _: &'a ToolContext,
            request: crate::agent_jobs::AgentJobListRequest,
        ) -> crate::agent_jobs::AgentJobListFuture<'a> {
            Box::pin(async move {
                assert_ne!(request.authority_fingerprint, [0; 32]);
                if self.park == Some("list") {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                Ok(Some(self.page(request)))
            })
        }

        fn get<'a>(
            &'a self,
            _: &'a ToolContext,
            request: crate::agent_jobs::AgentJobGet,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async move {
                if self.park == Some("get") {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                Ok(self.rows.get(&request.reference).cloned())
            })
        }

        fn read<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobRead,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { panic!("List must not read payload") })
        }

        fn send<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobSend,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { panic!("List must not send input") })
        }

        fn cancel<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobCancel,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { panic!("List must not cancel work") })
        }
    }

    fn routed_list_fixture(
        router: Arc<ListRouterFixture>,
    ) -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext) {
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        slot.replace(router).unwrap();
        list_slot_fixture(slot)
    }

    fn list_slot_fixture(
        slot: Arc<crate::agent_jobs::AgentJobRouterSlot>,
    ) -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext) {
        let (root, agent, _runtime, mut ctx) = fixture();
        let runtime = JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            crate::LocalToolLimits::default(),
            crate::LocalToolConcurrency::default(),
            crate::job_runtime::JobRuntimeOptions {
                agent_jobs: slot,
                ..Default::default()
            },
            vec![aw_tools::filesystem::schema::Tool::Read],
        )
        .unwrap();
        let (session, branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                session,
                branch,
            )
            .unwrap(),
        );
        ctx.effect = ToolEffect::Read;
        (root, agent, runtime, ctx)
    }

    fn journal_list_fixture(
        reference: &str,
        session: &str,
    ) -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext) {
        let (root, agent, runtime, mut ctx) = list_slot_fixture(Default::default());
        bind_list_journal(&runtime, &mut ctx, reference, session);
        (root, agent, runtime, ctx)
    }

    fn bind_list_journal(
        runtime: &JobRuntime,
        ctx: &mut ToolContext,
        reference: &str,
        session: &str,
    ) {
        use aw_agent_core::{AgentExecutionBinding, InvocationScope, InvocationScopeLifecycle};
        let scope = InvocationScope {
            session_id: session.into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&scope)).unwrap();
        ctx.execution_owner = Some(
            AgentExecutionBinding::from_trusted_host(
                reference,
                &scope.session_id,
                &scope.branch_id,
            )
            .unwrap(),
        );
        ctx.scope = Some(scope);
    }

    fn register_list_target(runtime: &Arc<JobRuntime>, ctx: &mut ToolContext) -> AgentListHost {
        bind_list_journal(runtime, ctx, LIST_TARGET, "list-target");
        runtime
            .list_router_slot()
            .replace(Arc::new(ListRouterFixture::new(Vec::new(), None)))
            .unwrap();
        runtime
            .capture_list_host(ctx.execution_owner.as_ref().unwrap(), LIST_NAMESPACE)
            .unwrap()
    }

    fn foreign_list_target() -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext, AgentListHost) {
        let (root, agent, runtime, mut ctx) = list_slot_fixture(Default::default());
        let host = register_list_target(&runtime, &mut ctx);
        (root, agent, runtime, ctx, host)
    }

    fn child_status(reference: &str, lifecycle: AgentChildLifecycle) -> AgentChildStatus {
        AgentChildStatus {
            canonical_ref: reference.into(),
            lifecycle,
            revision: 7,
        }
    }

    #[tokio::test]
    async fn finite_tree_withholds_budget_prefix_and_empty_page_after_local_proof_rebind() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        for (kind, count) in [(FiniteJobKind::Graph, 12), (FiniteJobKind::Process, 1)] {
            let (root, _agent, runtime, mut ctx) = list_slot_fixture(Default::default());
            let calls = Arc::new(AtomicUsize::new(0));
            let (seen, owner) = (calls.clone(), Arc::downgrade(&runtime));
            let mut router = ListRouterFixture::new(Vec::new(), None);
            router.on_children = Box::new(move |stage| {
                assert_eq!(stage, ListStage::Row);
                // Return the original proof, but re-register the very same router during
                // the second traversal's final proof (two Store reads per traversal).
                if seen.fetch_add(1, Ordering::SeqCst) == 3 {
                    let runtime = owner.upgrade().unwrap();
                    let slot = runtime.list_router_slot();
                    slot.replace(slot.current()?.unwrap())?;
                }
                Ok(())
            });
            router.install(&runtime); // must be the original publisher
            let host = runtime.host_for(&ctx).unwrap();
            let ops = vec![json!(["read",{"path":"a.txt"}]); count];
            let id = host
                .admit_exposed(
                    host.prepare_finite(&ctx, &json!({"ops":ops}), kind)
                        .unwrap(),
                )
                .unwrap();
            let root_ref = host.job_ref(&id, None).unwrap().to_string();
            ctx.result_budget_bytes = 512;
            let tree = || runtime.list_finite_tree(&ctx, &root_ref, Default::default());
            let valid = tree().await.unwrap();
            match kind {
                FiniteJobKind::Graph => assert!(valid.content.contains("\nmore cursor=")),
                FiniteJobKind::Process => assert_eq!(valid, ToolOutput::text("")),
            }
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            assert!(matches!(tree().await, Err(Error::Denied(_))));
            assert_eq!(calls.load(Ordering::SeqCst), 4);
            let _ = fs::remove_dir_all(root);
        }
    }

    #[tokio::test]
    async fn agent_children_select_only_the_current_owner_and_never_fall_back() {
        use crate::jobs_list::JobsList;
        const OWNER: &str = "/d:0/i:0/p:0/a:0";
        const FIRST: &str = "/d:0/i:0/p:0/a:z";
        const LAST: &str = "/d:0/i:0/p:0/a:b";
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, mut agent, runtime, mut ctx) = list_slot_fixture(slot.clone());
        let id = settled_list_job(&runtime, &mut ctx, "agent-child").await;
        let host = runtime.host_for(&ctx).unwrap();
        let job = host.execution_ref(&id, None).unwrap().canonical();
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::List);
        for tool in ["jobs_get", "jobs_read", "read"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, tool, &ToolSource::trusted_host())
                .unwrap();
        }
        let finite = wire.execute(ctx.clone(), &json!({})).await.unwrap();
        assert!(finite.content.contains(&job));
        let list = |reference: &'static str| {
            runtime.list_agent_children(&ctx, reference, JobsList::default())
        };
        assert!(matches!(list(".").await, Err(Error::Denied(_))));
        for args in [json!({"scope":"children"}), json!({"ref":"."})] {
            wire.validate(&args).unwrap();
            assert!(matches!(
                wire.execute(ctx.clone(), &args).await,
                Err(Error::Denied(_))
            ));
        }

        let mut router = ListRouterFixture::new(
            vec![(FIRST.into(), None), (job, None), (LAST.into(), None)],
            None,
        );
        router.statuses = vec![
            child_status(FIRST, AgentChildLifecycle::Open),
            child_status(LAST, AgentChildLifecycle::Closed),
        ];
        router.expected_agents = Some(&[FIRST, LAST]);
        slot.replace(Arc::new(router)).unwrap();
        let expected = format!(
            "{FIRST} agent open rev=7\n{}\n{LAST} agent closed rev=7",
            finite.content
        );
        for anchor in [".", "a:0", OWNER] {
            assert_eq!(list(anchor).await.unwrap().content, expected);
            assert_eq!(
                wire.execute(ctx.clone(), &json!({"ref":anchor}))
                    .await
                    .unwrap()
                    .content,
                expected
            );
        }
        assert_eq!(
            wire.execute(ctx.clone(), &json!({"scope":"children"}))
                .await
                .unwrap()
                .content,
            expected
        );
        for foreign in ["a:other", "/d:other/i:0/p:0/a:0", "^", "j:finite/n:1"] {
            assert!(matches!(list(foreign).await, Err(Error::Denied(_))));
            assert!(matches!(
                wire.execute(ctx.clone(), &json!({"ref":foreign})).await,
                Err(Error::Denied(_))
            ));
        }
        wire.validate(&json!({"ref":".","scope":"turns"})).unwrap();
        wire.validate(&json!({"scope":"tree"})).unwrap();
        for anchor in [".", "a:0", OWNER, LIST_TARGET] {
            wire.validate(&json!({"ref":anchor,"scope":"tree"}))
                .unwrap();
        }
        let node = format!("{}/n:1", host.job_ref(&id, None).unwrap());
        assert!(wire.validate(&json!({"ref":node,"scope":"tree"})).is_err());
        for anchor in [".", OWNER, &node] {
            assert!(
                matches!(
                    runtime
                        .list_turn_tree(&ctx, anchor, JobsList::default())
                        .await,
                    Err(Error::Denied(_))
                ),
                "{anchor}"
            );
        }
        for anchor in [".", OWNER, "t:1", LIST_TURN, &node] {
            assert!(
                matches!(
                    runtime
                        .list_finite_tree(&ctx, anchor, JobsList::default())
                        .await,
                    Err(Error::Denied(_))
                ),
                "{anchor}"
            );
        }
        assert!(list("t:1").await.is_err());
        assert_result_has_no_delivery_credit(&host, &id);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn agent_children_reject_corrupt_pages_status_and_changed_empty_proof() {
        use crate::jobs_list::JobsList;
        const CHILD: &str = "/d:0/i:0/p:0/a:child";
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, _agent, runtime, ctx) = list_slot_fixture(slot.clone());
        let list = || runtime.list_agent_children(&ctx, ".", JobsList::default());
        for bad in [
            CHILD,
            "/d:0/i:0/p:0/a:0",
            "a:child",
            "j:flat",
            "/d:0/i:0/p:0/a:0/t:1/j:one/n:1",
            "/d:0/i:0/p:0/a:other/t:1/j:one",
        ] {
            let mut router =
                ListRouterFixture::new(vec![(CHILD.into(), None), (bad.into(), None)], None);
            router
                .statuses
                .push(child_status(CHILD, AgentChildLifecycle::Open));
            if [CHILD, "/d:0/i:0/p:0/a:0", "a:child"].contains(&bad) {
                router
                    .statuses
                    .push(child_status(bad, AgentChildLifecycle::Open));
            }
            router.on_children = Box::new(|stage| {
                if stage == ListStage::Row {
                    return Err(Error::Limit("projected a corrupt page"));
                }
                Ok(())
            });
            slot.replace(Arc::new(router)).unwrap();
            assert!(matches!(list().await, Err(Error::Protocol(_))), "{bad}");
        }
        let one_child = || ListRouterFixture::new(vec![(CHILD.into(), None)], None);
        let status = child_status(CHILD, AgentChildLifecycle::Closing);
        for statuses in [
            vec![],
            vec![child_status(
                &format!("{CHILD}2"),
                AgentChildLifecycle::Closing,
            )],
            vec![status.clone(), status],
        ] {
            let mut router = one_child();
            router.statuses = statuses;
            slot.replace(Arc::new(router)).unwrap();
            assert!(matches!(list().await, Err(Error::Protocol(_))));
        }
        for mode in [None, Some("agent-changed")] {
            slot.replace(Arc::new(ListRouterFixture::new(Vec::new(), mode)))
                .unwrap();
            let out = list().await;
            if mode.is_some() {
                assert!(matches!(out, Err(Error::Denied(_))));
            } else {
                assert!(out.unwrap().content.is_empty());
            }
        }
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn agent_children_lookahead_is_proved_but_never_rendered() {
        use crate::jobs_list::JobsList;
        const RETIRED: &str = "/d:0/i:0/p:0/a:0/t:1/j:retired";
        const CHILD: &str = "/d:0/i:0/p:0/a:child";
        const NEXT: &str = "/d:0/i:0/p:0/a:next";
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, _agent, runtime, ctx) = list_slot_fixture(slot.clone());
        let list = || {
            runtime.list_agent_children(
                &ctx,
                ".",
                JobsList {
                    limit: Some(1),
                    cursor: None,
                },
            )
        };
        let page = |first: &str, lookahead, more| {
            let mut rows = vec![(first.into(), None)];
            if more {
                rows.push((NEXT.into(), None));
            }
            let mut router = ListRouterFixture::new(rows, None);
            if first == CHILD {
                router
                    .statuses
                    .push(child_status(CHILD, AgentChildLifecycle::Closing));
            }
            router.lookahead_agent = Some(lookahead);
            router
        };
        let marker = "more cursor=list-after-1";
        for (first, agents, expected) in [
            (RETIRED, &[NEXT][..], marker.to_owned()),
            (
                CHILD,
                &[CHILD, NEXT][..],
                format!("{CHILD} agent closing rev=7\n{marker}"),
            ),
        ] {
            for mode in [None, Some("agent-changed")] {
                let mut router = page(first, NEXT, true);
                router.expected_agents = Some(agents);
                router.park = mode;
                slot.replace(Arc::new(router)).unwrap();
                let out = list().await;
                if mode.is_some() {
                    assert!(matches!(out, Err(Error::Denied(_))));
                } else {
                    assert_eq!(out.unwrap().content, expected);
                }
            }
        }
        for (bad, more) in [
            ("a:next", true),
            ("/d:0/i:0/p:0/a:0", true),
            (CHILD, true),
            (RETIRED, true),
            (NEXT, false),
        ] {
            slot.replace(Arc::new(page(CHILD, bad, more))).unwrap();
            assert!(matches!(list().await, Err(Error::Protocol(_))), "{bad}");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn agent_children_cancellation_returns_while_store_page_is_blocked() {
        check_cancelled_store_read(ListStage::Page).await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn agent_children_cancellation_returns_while_store_proof_is_blocked() {
        check_cancelled_store_read(ListStage::Proof).await;
    }

    // Stop inside the actual Store worker. A bounded wait makes an accidental
    // inline callback fail the test instead of hanging the current-thread runtime.
    async fn parked_children_read(
        runtime: &Arc<JobRuntime>,
        ctx: &ToolContext,
        anchor: &str,
        mut router: ListRouterFixture,
        blocked: ListStage,
    ) -> (
        std::sync::mpsc::Sender<()>,
        tokio::task::JoinHandle<Result<ToolOutput>>,
    ) {
        use crate::jobs_list::JobsList;
        use std::{sync::mpsc, time::Duration};
        let entered = Arc::new(tokio::sync::Notify::new());
        let signal = entered.clone();
        let (release, wait) = mpsc::channel();
        let wait = std::sync::Mutex::new(Some(wait));
        router.on_children = Box::new(move |stage| {
            if stage == blocked {
                let Some(wait) = wait.lock().unwrap().take() else {
                    return Ok(());
                };
                signal.notify_one();
                wait.recv_timeout(Duration::from_secs(5))
                    .map_err(|_| Error::Protocol("Store callback was not released"))?;
            }
            Ok(())
        });
        let agent_tree = router.agent_tree.is_some();
        let tree = router.tree.is_some();
        let finite = router.finite_parent.is_some();
        let turn = router.foreign_turn.is_some() || anchor == "t:7";
        router.install(runtime);
        let (runtime, ctx, anchor) = (runtime.clone(), ctx.clone(), anchor.to_owned());
        let call = tokio::spawn(async move {
            if agent_tree {
                runtime
                    .list_agent_tree(&ctx, &anchor, JobsList::default())
                    .await
            } else if tree {
                runtime
                    .list_turn_tree(&ctx, &anchor, JobsList::default())
                    .await
            } else if finite {
                runtime
                    .list_finite_children_routed(&ctx, &anchor, JobsList::default())
                    .await
            } else if turn {
                runtime
                    .list_turn_children_routed(
                        &ctx,
                        &anchor,
                        JobsList {
                            limit: Some(1),
                            cursor: None,
                        },
                    )
                    .await
            } else {
                runtime
                    .list_agent_children(&ctx, &anchor, JobsList::default())
                    .await
            }
        });
        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        (release, call)
    }

    async fn cancel_parked_children_read(
        runtime: &Arc<JobRuntime>,
        ctx: &ToolContext,
        anchor: &str,
        router: ListRouterFixture,
        stage: ListStage,
    ) {
        let (release, call) = parked_children_read(runtime, ctx, anchor, router, stage).await;
        ctx.cancellation.cancel();
        let out = tokio::time::timeout(std::time::Duration::from_secs(2), call)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(out, Err(Error::Cancelled)), "{anchor}: {out:?}");
        release.send(()).unwrap();
    }

    async fn check_cancelled_store_read(blocked: ListStage) {
        let (target_root, _agent, _target_runtime, _, target) = foreign_list_target();
        for anchor in [".", "t:7", LIST_TARGET] {
            let mut router = ListRouterFixture::new(Vec::new(), None);
            let (root, _caller, runtime, ctx) = if anchor == LIST_TARGET {
                router.registered_target = Some(Arc::new(std::sync::Mutex::new(target.clone())));
                journal_list_fixture(LIST_CALLER, "list-caller")
            } else {
                list_slot_fixture(Default::default())
            };
            cancel_parked_children_read(&runtime, &ctx, anchor, router, blocked).await;
            let _ = fs::remove_dir_all(root);
        }
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn foreign_finite_children_cancel_while_either_proof_is_blocked() {
        let (target_root, _producer, producer, mut target_ctx, target) = foreign_list_target();
        let id = settled_list_job(&producer, &mut target_ctx, "cancel-list").await;
        let host = target.host().unwrap();
        let parent = host.finite_job_provenance(&id).unwrap();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        for stage in [ListStage::Page, ListStage::Proof] {
            ctx.cancellation = CancellationToken::new();
            let router = ListRouterFixture::for_finite(&target, &parent);
            cancel_parked_children_read(&runtime, &ctx, &parent.canonical_job_ref, router, stage)
                .await;
            assert_result_has_no_delivery_credit(&host, &id);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    // Rebind the same principal, Session, writer, site and exact grant. Only the
    // Actor generation changes: neither the router slot nor ToolPolicy moves.
    fn list_actor(
        ctx: &ToolContext,
    ) -> (
        Arc<dyn aw_agent_core::control::AgentStepGate>,
        impl FnOnce() -> Arc<dyn aw_agent_core::control::AgentStepGate>,
    ) {
        use aw_agent_core::{
            control::{AgentSessionController, AgentStepGate},
            runtime::{HostRuntime, SessionBinding},
        };
        use aw_agent_kernel::{
            actor::{ActorState, RuntimeKey},
            envelope::{Access, Budget, EnvelopeSpec, ExactGrant, Network},
        };
        use std::{num::NonZeroU64, sync::Mutex};
        // The fixture Store keeps the same live Session writer across the Actor rebind.
        struct CurrentWriter;
        impl aw_agent_core::control::WriterEpochFence for CurrentWriter {
            fn verify(&self) -> Result<()> {
                Ok(())
            }
        }
        let principal = ctx.actor.clone();
        let epoch = NonZeroU64::new(LIST_WRITER_EPOCH);
        let session = SessionBinding::from_trusted_host(
            ctx.scope.as_ref().unwrap().session_id.clone(),
            epoch,
        )
        .unwrap();
        let key = RuntimeKey {
            id: NonZeroU64::MIN,
            generation: NonZeroU64::MIN,
        };
        let rt = Arc::new(Mutex::new(
            HostRuntime::new(principal.clone(), &ctx.execution_site, key, 1, 1).unwrap(),
        ));
        let spec = EnvelopeSpec {
            actor: principal.as_str().into(),
            site: ctx.execution_site.clone(),
            revision: 1,
            access: Access::ReadOnly,
            network: Network::Deny,
            process: false,
            tty: false,
            microphone: false,
            speaker: false,
            budget: Budget {
                max_model_rounds: 1,
                max_tool_calls: 1,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 4096,
            },
            grants: vec![ExactGrant {
                name: "jobs_list".into(),
                kind: ctx.source.kind,
                source: ctx.source.id.clone(),
                source_epoch: ctx.source.epoch,
                effect: aw_agent_core::CapabilityEffect::Read,
            }],
        };
        let (actors, owner) = (rt.clone(), principal.clone());
        let bind = move || {
            let mut runtime = actors.lock().unwrap();
            let key = runtime
                .bind_agent(&owner, session.clone(), None, spec.clone(), "caller")
                .unwrap();
            runtime
                .record_state(&owner, key, epoch, ActorState::Running)
                .unwrap();
            drop(runtime);
            let controller = AgentSessionController::new(actors.clone(), owner.clone(), key, epoch)
                .unwrap()
                .with_writer_fence(Arc::new(CurrentWriter))
                .unwrap();
            (key, controller.shared_gate().unwrap())
        };
        let (original, gate) = bind();
        (gate, move || {
            let mut runtime = rt.lock().unwrap();
            runtime
                .record_state(&principal, original, epoch, ActorState::Settled)
                .unwrap();
            runtime.release(&principal, original, epoch).unwrap();
            drop(runtime);
            let (next, gate) = bind();
            assert_ne!(original, next);
            gate
        })
    }

    async fn check_foreign_finite_list_proofs(
        runtime: &Arc<JobRuntime>,
        ctx: &ToolContext,
        target: &AgentListHost,
        id: &str,
        expected: &str,
    ) {
        let host = target.host().unwrap();
        let parent = host.finite_job_provenance(id).unwrap();
        let mut observer = ctx.clone();
        let (gate, regrant) = list_actor(ctx);
        observer.live_step_gate = Some(gate);
        let router = ListRouterFixture::for_finite(target, &parent);
        let (release, call) = parked_children_read(
            runtime,
            &observer,
            &parent.canonical_job_ref,
            router,
            ListStage::Proof,
        )
        .await;
        observer.live_step_gate = Some(regrant()); // parked observation still has the old Actor
        release.send(()).unwrap();
        let out = call.await.unwrap();
        assert!(
            matches!(out, Err(Error::Denied("finite child anchor unavailable"))),
            "{out:?}"
        );
        assert_result_has_no_delivery_credit(&host, id);
        // A Graph row and an empty Process page both require the final Store proof.
        for changed in [false, true] {
            if changed {
                let mut router = ListRouterFixture::for_finite(target, &parent);
                router.park = Some("finite-changed");
                router.install(runtime);
            }
            for listing in [FiniteListing::Children, FiniteListing::Tree] {
                let out = listing
                    .list(
                        runtime,
                        &observer,
                        &parent.canonical_job_ref,
                        Default::default(),
                    )
                    .await;
                if changed {
                    assert!(matches!(out, Err(Error::Denied(_))), "{listing:?}: {out:?}");
                } else {
                    assert_eq!(out.unwrap(), ToolOutput::text(expected), "{listing:?}");
                }
                assert_result_has_no_delivery_credit(&host, id);
            }
        }
    }

    #[tokio::test]
    async fn local_finite_children_retain_observer_for_cursor_and_final_disclosure() {
        use crate::jobs_list::JobsList;
        use std::sync::{
            atomic::{AtomicUsize, Ordering::SeqCst},
            Mutex,
        };
        for (kind, width) in [(FiniteJobKind::Graph, 2), (FiniteJobKind::Process, 1)] {
            let (dir, _agent, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
            let (gate, replace) = list_actor(&ctx);
            let replacement = Arc::new(Mutex::new(None));
            let next = replacement.clone();
            let replace = Mutex::new(Some(replace));
            // Arm only the final proof of the chosen call.
            let countdown = Arc::new(AtomicUsize::new(0));
            let calls = countdown.clone();
            let mut router = ListRouterFixture::new(Vec::new(), None);
            router.on_children = Box::new(move |stage| {
                assert_eq!(stage, ListStage::Row);
                if calls.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)) == Ok(1) {
                    *next.lock().unwrap() = Some(replace.lock().unwrap().take().unwrap()());
                }
                Ok(())
            });
            router.install(&runtime);
            let host = runtime.host_for(&ctx).unwrap();
            let ops = vec![json!(["read",{"path":"a.txt"}]); width];
            let id = host
                .admit_exposed(
                    host.prepare_finite(&ctx, &json!({"ops":ops}), kind)
                        .unwrap(),
                )
                .unwrap();
            host.run_graph(&ctx, &id, CancellationToken::new())
                .await
                .unwrap();
            let reference = host.job_ref(&id, None).unwrap().to_string();
            let page = |ctx: &ToolContext, cursor: Option<&str>| {
                runtime.list_finite_children(
                    ctx,
                    &reference,
                    JobsList {
                        limit: Some(1),
                        cursor,
                    },
                )
            };
            let direct = ctx.clone();
            ctx.live_step_gate = Some(gate);
            let first = page(&ctx, None).unwrap().content;
            let cursor = first.split_once("\nmore cursor=").map(|(_, c)| c);
            if kind == FiniteJobKind::Graph {
                assert!(page(&ctx, Some(cursor.unwrap()))
                    .unwrap()
                    .content
                    .contains("/n:2 "));
                assert!(page(&direct, cursor).is_err());
                let plain = page(&direct, None).unwrap().content;
                assert!(page(&ctx, Some(plain.split_once("\nmore cursor=").unwrap().1)).is_err());
            } else {
                assert!(first.is_empty());
            }
            countdown.store(2, SeqCst);
            assert!(matches!(
                page(&ctx, None),
                Err(Error::Denied("finite child anchor unavailable"))
            ));
            ctx.live_step_gate = Some(replacement.lock().unwrap().take().unwrap());
            if cursor.is_some() {
                assert!(page(&ctx, cursor).is_err());
            }
            assert!(page(&ctx, None).is_ok());
            assert_result_has_no_delivery_credit(&host, &id);
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[tokio::test]
    async fn foreign_finite_children_and_tree_cursors_cannot_cross_traversal_or_actor_regrant() {
        use crate::jobs_list::JobsList;
        let (target_root, _producer, _runtime, target_ctx, target) = foreign_list_target();
        let host = target.host().unwrap();
        let graph = json!({"ops":vec![json!(["read",{"path":"a.txt"}]); 2]});
        let id = host
            .admit(host.prepare(&target_ctx, &graph).unwrap())
            .unwrap();
        host.manager()
            .set_finite_kind(&id, FiniteJobKind::Graph)
            .unwrap();
        host.expose(&id).unwrap();
        let parent = host.finite_job_provenance(&id).unwrap();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        ListRouterFixture::for_finite(&target, &parent).install(&runtime);
        let page = async |listing: FiniteListing, ctx: &ToolContext, cursor: Option<&str>| {
            listing
                .list(
                    &runtime,
                    ctx,
                    &parent.canonical_job_ref,
                    JobsList {
                        limit: Some(1),
                        cursor,
                    },
                )
                .await
        };
        let (gate, regrant) = list_actor(&ctx);
        ctx.live_step_gate = Some(gate);
        let cursor = |out: ToolOutput| {
            out.content
                .rsplit_once("\nmore cursor=")
                .unwrap()
                .1
                .to_owned()
        };
        let children = FiniteListing::Children;
        let original = cursor(page(children, &ctx, None).await.unwrap());
        let second = page(children, &ctx, Some(&original)).await.unwrap();
        assert!(second
            .content
            .starts_with(&format!("{}/n:2 read ", parent.canonical_job_ref)));
        let tree = FiniteListing::Tree;
        let tree_cursor = cursor(page(tree, &ctx, None).await.unwrap());
        assert_eq!(page(tree, &ctx, Some(&tree_cursor)).await.unwrap(), second);
        for (listing, wrong) in [(tree, &original), (children, &tree_cursor)] {
            assert!(matches!(
                page(listing, &ctx, Some(wrong)).await,
                Err(Error::Denied(_))
            ));
        }
        ctx.live_step_gate = Some(regrant());
        for (listing, stale) in [(children, &original), (tree, &tree_cursor)] {
            assert!(matches!(
                page(listing, &ctx, Some(stale)).await,
                Err(Error::Denied(_))
            ));
            let fresh = cursor(page(listing, &ctx, None).await.unwrap());
            assert_eq!(page(listing, &ctx, Some(&fresh)).await.unwrap(), second);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn foreign_finite_children_final_fence_never_waits_for_target_namespace() {
        use std::{sync::mpsc, time::Duration};
        let (target_root, _agent, producer, mut target_ctx, target) = foreign_list_target();
        let id = settled_list_job(&producer, &mut target_ctx, "busy-target").await;
        let host = target.host().unwrap();
        let parent = host.finite_job_provenance(&id).unwrap();
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let router = ListRouterFixture::for_finite(&target, &parent);
        let (resume, read) = parked_children_read(
            &runtime,
            &ctx,
            &parent.canonical_job_ref,
            router,
            ListStage::Proof,
        )
        .await;
        let (locked, ready) = tokio::sync::oneshot::channel();
        let (unlock, wait) = mpsc::channel();
        target_ctx.effect = ToolEffect::Control;
        // Hold the real target namespace lock, without ACKing anything.
        let (hold_host, job) = (host.clone(), id.clone());
        let holder = tokio::task::spawn_blocking(move || {
            producer.with_finite_ack_commit(&target_ctx, &hold_host, &job, || {
                locked.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
                Ok(())
            })
        });
        tokio::time::timeout(Duration::from_secs(2), ready)
            .await
            .unwrap()
            .unwrap();
        resume.send(()).unwrap();
        let out = tokio::time::timeout(Duration::from_secs(2), read)
            .await
            .unwrap()
            .unwrap();
        unlock.send(()).unwrap();
        holder.await.unwrap().unwrap();
        assert!(matches!(out, Err(Error::Conflict(_))), "{out:?}");
        assert_result_has_no_delivery_credit(&host, &id);
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_finite_children_only_disclose_under_the_original_proofs() {
        use crate::jobs_list::JobsList;
        let (target_root, mut agent, producer, mut target_ctx, target) = foreign_list_target();
        let id = settled_list_job(&producer, &mut target_ctx, "graph-list").await;
        let host = target.host().unwrap();
        let parent = host.finite_job_provenance(&id).unwrap();
        let row = crate::finite_job_get::render_node_status(&host, &id, 1).unwrap();
        let expected = format!("{LIST_TARGET}/t:{}/{row}", target_ctx.turn_id);
        // Projection must not authorize a tool call as the target.
        agent
            .revoke_registered_source_tool(
                &target_ctx.actor,
                "jobs_list",
                &ToolSource::trusted_host(),
            )
            .unwrap();
        let (root, caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        check_foreign_finite_list_proofs(&runtime, &ctx, &target, &id, &expected).await;
        let caller = Arc::new(std::sync::Mutex::new(caller));
        for change in [
            "before-projection",
            "caller-epoch",
            "regrant",
            "registration",
        ] {
            let mut router = ListRouterFixture::for_finite(&target, &parent);
            let slot_owner = Arc::downgrade(&runtime);
            let (caller, actor) = (caller.clone(), ctx.actor.clone());
            let registered = router.registered_target.clone().unwrap();
            let replacement = producer
                .capture_list_host(target.binding(), LIST_NAMESPACE)
                .unwrap();
            router.on_children = Box::new(move |stage| {
                match (stage, change) {
                    (ListStage::Page, "before-projection") => {
                        return Err(Error::Limit("initial proof"))
                    }
                    (ListStage::Proof, "caller-epoch") => {
                        let runtime = slot_owner.upgrade().unwrap();
                        let slot = runtime.list_router_slot();
                        slot.replace(slot.current()?.unwrap())?;
                    }
                    (ListStage::Proof, "registration") => {
                        let mut slot = registered.lock().unwrap();
                        slot.retire_registration();
                        *slot = replacement.clone();
                    }
                    (ListStage::Proof, "regrant") => {
                        let mut agent = caller.lock().unwrap();
                        agent.revoke_registered_source_tool(
                            &actor,
                            "jobs_list",
                            &ToolSource::trusted_host(),
                        )?;
                        agent.permit_registered_host_tool(actor.clone(), "jobs_list")?;
                    }
                    _ => (),
                }
                Ok(())
            });
            router.install(&runtime);
            let page = JobsList {
                cursor: (change == "before-projection").then_some("invalid-cursor"),
                limit: None,
            };
            let out = runtime
                .list_finite_children_routed(&ctx, &parent.canonical_job_ref, page)
                .await;
            assert!(
                matches!(out, Err(Error::Denied("finite child anchor unavailable"))),
                "{change}: {out:?}"
            );
            assert_result_has_no_delivery_credit(&host, &id);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn foreign_finite_children_empty_process_still_requires_final_proof() {
        let (target_root, _agent, producer, mut target_ctx, shell) = shell_fixture();
        let target = register_list_target(&producer, &mut target_ctx);
        let receipt = JobShell::new(producer.clone(), shell)
            .execute(
                target_ctx.clone(),
                &json!({"command":"printf retained", "background":true}),
            )
            .await
            .unwrap();
        assert!(!receipt.is_error, "{}", receipt.content);
        let id = handoff_job_id(&receipt.content);
        let get = JobControl::new(producer.clone(), JobToolKind::Get);
        assert_eq!(wait_terminal(&get, target_ctx, id).await, "ok bash exit=0");
        let host = target.host().unwrap();
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        check_foreign_finite_list_proofs(&runtime, &ctx, &target, id, "").await;
        let owner = host.manager().job_output_owner(id).unwrap();
        let stdout = host
            .manager()
            .output_owner_state(id, 1, OutputStream::Stdout, owner)
            .unwrap();
        assert_eq!((stdout.through, stdout.acknowledged), (0, false));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_finite_tree_rechecks_live_root_after_final_registration_callback() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (target_root, _producer, producer, mut target_ctx, target) = foreign_list_target();
        let id = settled_list_job(&producer, &mut target_ctx, "retire-at-registration").await;
        let host = target.host().unwrap();
        let parent = host.finite_job_provenance(&id).unwrap();
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let mut router = ListRouterFixture::for_finite(&target, &parent);
        let manager = host.manager().clone();
        let proved = AtomicBool::new(false);
        router.on_children = Box::new(move |stage| {
            match stage {
                ListStage::Registration => {
                    assert!(
                        !proved.swap(true, Ordering::SeqCst),
                        "registration after proof"
                    );
                    manager.expire_terminal(&id).unwrap();
                }
                ListStage::Proof => {
                    assert!(proved.load(Ordering::SeqCst), "proof before registration")
                }
                _ => (),
            }
            Ok(()) // Store proof and registration both still match.
        });
        router.install(&runtime);
        let reference = &parent.canonical_job_ref;
        let out = runtime
            .list_finite_tree(&ctx, reference, Default::default())
            .await;
        assert!(host.list_job_snapshot(reference).unwrap().is_none());
        assert!(
            matches!(out, Err(Error::Denied("finite child anchor unavailable"))),
            "{out:?}"
        );
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_finite_children_do_not_reveal_hidden_or_pending_anchors() {
        let (target_root, _agent, _producer, target_ctx, target) = foreign_list_target();
        let host = target.host().unwrap();
        let id = host
            .admit(
                host.prepare(&target_ctx, &json!({"ops":[["read",{"path":"a.txt"}]]}))
                    .unwrap(),
            )
            .unwrap();
        let reference = host.execution_ref(&id, None).unwrap().canonical();
        let missing = format!("{LIST_TARGET}/t:{}/j:missing", target_ctx.turn_id);
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let mut router = ListRouterFixture::new(Vec::new(), None);
        router.registered_target = Some(Arc::new(std::sync::Mutex::new(target.clone())));
        router.install(&runtime);
        let unavailable = async |anchor: &str| {
            let out = runtime
                .list_finite_children_routed(&ctx, anchor, Default::default())
                .await;
            assert!(
                matches!(out, Err(Error::Denied("finite child anchor unavailable"))),
                "{anchor}: {out:?}"
            );
        };
        unavailable(&missing).await;
        unavailable(&reference).await; // hidden
        host.manager().reserve_exposed(&id).unwrap();
        unavailable(&reference).await; // reserved but not exposed
        host.manager().expose(&id).unwrap();
        assert!(host.list_job_snapshot(&reference).unwrap().is_some());
        assert!(matches!(
            target.check_publication(&reference),
            Err(Error::Conflict(_))
        ));
        unavailable(&reference).await; // manager-visible without original publication
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn foreign_agent_children_fence_the_original_routes_after_store_proof() {
        use aw_agent_core::InvocationScopeLifecycle;
        for (change, empty) in [
            ("same-arc", false),
            ("replace-reinstall", false),
            ("clear-reinstall", true),
            ("registry", false),
            ("registry", true),
            ("host", false),
            ("host", true),
        ] {
            let (target_root, _producer, target_runtime, target_ctx, target) =
                foreign_list_target();
            // Detaching a live host, not dropping its last strong reference.
            let _original_host = target_runtime.host_for(&target_ctx).unwrap();
            let registered = Arc::new(std::sync::Mutex::new(target.clone()));
            let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
            let mut router = ListRouterFixture::new(Vec::new(), None);
            if !empty {
                router.references.push(LIST_CHILD.into());
                router
                    .statuses
                    .push(child_status(LIST_CHILD, AgentChildLifecycle::Open));
            }
            router.registered_target = Some(registered.clone());
            let (release, call) =
                parked_children_read(&runtime, &ctx, LIST_TARGET, router, ListStage::Proof).await;
            match change {
                "same-arc" | "replace-reinstall" | "clear-reinstall" => {
                    let slot = runtime.list_router_slot();
                    let same = slot.current().unwrap().unwrap();
                    if change == "replace-reinstall" {
                        slot.replace(Arc::new(ListRouterFixture::new(Vec::new(), None)))
                            .unwrap();
                    } else if change == "clear-reinstall" {
                        slot.clear().unwrap();
                    }
                    slot.replace(same).unwrap();
                }
                "registry" => {
                    // Same live target host, different registration identity.
                    let next = target_runtime
                        .capture_list_host(target.binding(), LIST_NAMESPACE)
                        .unwrap();
                    let mut current = registered.lock().unwrap();
                    current.retire_registration();
                    *current = next;
                }
                "host" => {
                    // Registry entry unchanged; the same Session labels now name a new host.
                    target_runtime
                        .replace_scope(target_ctx.scope.as_ref(), None)
                        .unwrap();
                    target_runtime
                        .replace_scope(None, target_ctx.scope.as_ref())
                        .unwrap();
                }
                _ => unreachable!(),
            }
            release.send(()).unwrap();
            let out = call.await.unwrap();
            assert!(
                matches!(out, Err(Error::Denied("Agent child anchor unavailable"))),
                "{change}/empty={empty}: {out:?}"
            );
            let _ = fs::remove_dir_all(root);
            let _ = fs::remove_dir_all(target_root);
        }
    }

    #[tokio::test]
    async fn foreign_agent_children_retain_caller_through_final_store_proof() {
        let (dir, _producer, _runtime, _, target) = foreign_list_target();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let (gate, replace) = list_actor(&ctx);
        ctx.live_step_gate = Some(gate);
        let mut router = ListRouterFixture::for_target(&target, vec![LIST_CHILD.into()]);
        router
            .statuses
            .push(child_status(LIST_CHILD, AgentChildLifecycle::Open));
        let (resume, read) =
            parked_children_read(&runtime, &ctx, LIST_TARGET, router, ListStage::Proof).await;
        ctx.live_step_gate = Some(replace());
        resume.send(()).unwrap();
        assert!(matches!(
            read.await.unwrap(),
            Err(Error::Denied("Agent child anchor unavailable"))
        ));
        assert!(runtime
            .list_agent_children(&ctx, LIST_TARGET, Default::default())
            .await
            .unwrap()
            .content
            .contains(LIST_CHILD));
        // An empty page cannot escape if target verification moves the caller writer.
        let mut router = ListRouterFixture::for_target(&target, vec![]);
        let current = std::sync::atomic::AtomicBool::new(true);
        router.on_children = Box::new(move |stage| {
            use std::sync::atomic::Ordering::SeqCst;
            if stage == ListStage::Registration {
                current.store(false, SeqCst);
            } else if stage == ListStage::Proof && !current.load(SeqCst) {
                return Err(Error::Conflict("caller writer transferred"));
            }
            Ok(())
        });
        router.install(&runtime);
        assert!(matches!(
            runtime
                .list_agent_children(&ctx, LIST_TARGET, Default::default())
                .await,
            Err(Error::Denied("Agent child anchor unavailable"))
        ));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn foreign_agent_children_require_a_journal_caller_and_the_requested_target() {
        use crate::jobs_list::JobsList;
        use aw_agent_core::InvocationScopeLifecycle;
        let (target_root, _producer, _target_runtime, _, target) = foreign_list_target();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let mut router = ListRouterFixture::new(Vec::new(), None);
        router.registered_target = Some(Arc::new(std::sync::Mutex::new(target)));
        router.on_children = Box::new(|_| Err(Error::Limit("must reject before paging")));
        runtime
            .list_router_slot()
            .replace(Arc::new(router))
            .unwrap();
        assert!(matches!(
            runtime
                .list_agent_children(&ctx, "a:other", JobsList::default())
                .await,
            Err(Error::Denied("Agent child anchor unavailable"))
        ));

        // A memory host can bind the former execution_owner but cannot make a foreign read.
        runtime
            .replace_scope(ctx.scope.take().as_ref(), None)
            .unwrap();
        runtime.host_for(&ctx).unwrap();
        let out = runtime
            .list_agent_children(&ctx, LIST_TARGET, JobsList::default())
            .await;
        assert!(matches!(out, Err(Error::Denied(_))), "{out:?}");
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_agent_children_reject_unproved_finite_markers() {
        use crate::jobs_list::JobsList;
        let (target_root, _producer, target_runtime, mut target_ctx, target) =
            foreign_list_target();
        let id = settled_list_job(&target_runtime, &mut target_ctx, "marker").await;
        let published = format!("{LIST_TARGET}/t:{}/j:{id}", target_ctx.turn_id);
        target.check_publication(&published).unwrap();
        let registered = Arc::new(std::sync::Mutex::new(target));
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");

        // A continuation alone discloses another child. Even a real target Job ID
        // cannot witness a publication under a different Turn.
        for extra in [
            None,
            Some(format!("j:{id}")),
            Some(format!("{LIST_TARGET}/t:2/j:{id}")),
        ] {
            let mut router = ListRouterFixture::new(
                vec![(LIST_CHILD.into(), None), (published.clone(), None)],
                None,
            );
            router
                .statuses
                .push(child_status(LIST_CHILD, AgentChildLifecycle::Closed));
            router.registered_target = Some(registered.clone());
            router.lookahead_finite = extra.clone();
            runtime
                .list_router_slot()
                .replace(Arc::new(router))
                .unwrap();
            let out = runtime
                .list_agent_children(
                    &ctx,
                    LIST_TARGET,
                    JobsList {
                        limit: Some(1),
                        cursor: None,
                    },
                )
                .await;
            if extra.is_some() {
                assert!(
                    matches!(out, Err(Error::Denied("Agent child anchor unavailable"))),
                    "{extra:?}: {out:?}"
                );
            } else {
                assert!(matches!(out, Err(Error::Protocol(_))), "{out:?}");
            }
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    const TREE_TAIL: &str = "/d:0/i:0/p:0/a:tail";

    fn tree_item(pos: usize, reference: &str, path: &[&str]) -> AgentTreeItem {
        AgentTreeItem {
            reference: reference.into(),
            path: path.iter().copied().map(String::from).collect(),
            status: (path.last() == Some(&reference))
                .then(|| child_status(reference, AgentChildLifecycle::Open)),
            // Same inner seal vocabulary as roots/children. The host must separate domains.
            after_cursor: format!("list-after-{pos}"),
        }
    }

    struct DelegatedTree {
        runtime: Arc<JobRuntime>,
        ctx: ToolContext,
        publisher: Arc<JobRuntime>,
        producer: ToolContext,
        target: AgentListHost,
        tree: Arc<AgentTreePager>,
        graph: String,
        reference: String,
    }

    async fn with_delegated_tree(target_ref: &str, check: impl AsyncFnOnce(DelegatedTree)) {
        let (target_root, _producer, publisher, producer) =
            journal_list_fixture(target_ref, "list-target");
        ListRouterFixture::new(Vec::new(), None).install(&publisher);
        let target = publisher
            .capture_list_host(producer.execution_owner.as_ref().unwrap(), LIST_NAMESPACE)
            .unwrap();
        let host = target.host().unwrap();
        let ops = vec![json!(["read", {"path":"a.txt"}]); 2];
        let prepared = host
            .prepare_finite(&producer, &json!({"ops":ops}), FiniteJobKind::Graph)
            .unwrap();
        let graph = host.admit_exposed(prepared).unwrap();
        host.run_graph(&producer, &graph, CancellationToken::new())
            .await
            .unwrap();
        let reference = host.execution_ref(&graph, None).unwrap().canonical();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        ctx.live_step_gate = Some(list_actor(&ctx).0);
        let tree = Arc::new(AgentTreePager {
            rows: std::sync::Mutex::new(vec![
                tree_item(1, LIST_CHILD, &[LIST_CHILD]),
                tree_item(2, target_ref, &[LIST_CHILD, target_ref]),
                tree_item(3, &reference, &[LIST_CHILD, target_ref]),
                tree_item(4, TREE_TAIL, &[TREE_TAIL]),
            ]),
            ..Default::default()
        });
        let case = DelegatedTree {
            runtime,
            ctx,
            publisher,
            producer,
            target,
            tree,
            graph,
            reference,
        };
        case.router().install(&case.runtime);
        check(case).await;
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    impl DelegatedTree {
        fn router(&self) -> ListRouterFixture {
            ListRouterFixture {
                agent_tree: Some(self.tree.clone()),
                ..ListRouterFixture::for_target(&self.target, Vec::new())
            }
        }

        async fn native(&self, cursor: Option<&str>, limit: usize) -> Result<ToolOutput> {
            self.runtime
                .list_agent_tree(
                    &self.ctx,
                    ".",
                    crate::jobs_list::JobsList {
                        cursor,
                        limit: Some(limit),
                    },
                )
                .await
        }

        async fn wire(
            &self,
            root: Option<&str>,
            cursor: Option<&str>,
            limit: usize,
        ) -> Result<ToolOutput> {
            let wire = crate::jobs_tools::JobsTool::new(
                self.runtime.clone(),
                crate::jobs_tools::JobsKind::List,
            );
            let mut args = json!({"scope":"tree", "cursor":cursor, "limit":limit});
            if let Some(root) = root {
                args["ref"] = root.into();
            }
            wire.validate(&args)?;
            wire.execute(self.ctx.clone(), &args).await
        }
    }

    #[tokio::test]
    async fn agent_tree_native_and_wire_resume_inside_a_delegated_hosts_graph() {
        with_delegated_tree(LIST_TARGET, async |case| {
            let first = case.wire(None, None, 1).await.unwrap();
            let (child, cursor) = first.content.split_once("\nmore cursor=").unwrap();
            assert_eq!(child, format!("{LIST_CHILD} agent open rev=7"));
            let second = case.native(Some(cursor), 2).await.unwrap();
            let (body, cursor) = second.content.split_once("\nmore cursor=").unwrap();
            let (agent, graph) = body.split_once('\n').unwrap();
            assert_eq!(agent, format!("{LIST_TARGET} agent open rev=7"));
            assert!(graph.contains(&case.reference), "{graph}");
            assert!(case
                .tree
                .proved_hosts
                .lock()
                .unwrap()
                .contains(&case.target.id()));
            let last = case.wire(Some(LIST_CALLER), Some(cursor), 3).await.unwrap();
            let mut lines = last.content.lines();
            for n in [1, 2] {
                assert_eq!(
                    lines.next().unwrap().split_whitespace().next().unwrap(),
                    format!("{}/n:{n}", case.reference)
                );
            }
            assert_eq!(
                lines.next().unwrap(),
                format!("{TREE_TAIL} agent open rev=7")
            );
            assert_eq!(lines.next(), None);
            assert!(case
                .tree
                .proved_hosts
                .lock()
                .unwrap()
                .contains(&case.target.id()));
            assert_result_has_no_delivery_credit(&case.target.host().unwrap(), &case.graph);

            let page = crate::jobs_list::JobsList {
                cursor: Some(cursor),
                limit: Some(1),
            };
            assert!(matches!(
                case.runtime.list_turn_tree(&case.ctx, "t:1", page).await,
                Err(Error::Denied(_))
            ));
            assert!(matches!(
                case.wire(Some(LIST_TARGET), Some(cursor), 1).await,
                Err(Error::Denied(_))
            ));
            assert!(matches!(
                case.native(Some("list-after-3"), 1).await,
                Err(Error::Denied(_))
            ));
        })
        .await;
    }

    #[tokio::test]
    async fn agent_tree_rejects_mixed_root_and_children_cursors_on_the_same_router() {
        with_delegated_tree(LIST_TARGET, async |case| {
            let mut router = case.router();
            router.references = vec![LIST_CHILD.into(), TREE_TAIL.into()];
            router
                .rows
                .insert(LIST_CHILD.into(), ToolOutput::text("agent open"));
            router
                .statuses
                .push(child_status(LIST_CHILD, AgentChildLifecycle::Open));
            router.lookahead_agent = Some(TREE_TAIL);
            router.install(&case.runtime);
            let wire = crate::jobs_tools::JobsTool::new(
                case.runtime.clone(),
                crate::jobs_tools::JobsKind::List,
            );
            for args in [json!({"limit":1}), json!({"scope":"children","limit":1})] {
                let out = wire.execute(case.ctx.clone(), &args).await.unwrap();
                let (_, cursor) = out.content.split_once("\nmore cursor=").unwrap();
                assert_eq!(cursor, case.tree.rows.lock().unwrap()[0].after_cursor);
                assert!(matches!(
                    case.wire(None, Some(cursor), 1).await,
                    Err(Error::Denied(_))
                ));
            }
        })
        .await;
    }

    #[tokio::test]
    async fn agent_tree_rechecks_original_edges_before_rows_render_errors_and_retirement_markers() {
        let h = "a".repeat(64);
        let owner = format!("/d:{h}/i:{h}/p:{h}/a:{h}");
        with_delegated_tree(&owner, async |mut case| {
            let prefix = case.native(None, 2).await.unwrap();
            let (_, cursor) = prefix.content.split_once("\nmore cursor=").unwrap();
            let path = vec![LIST_CHILD.to_owned(), owner.clone()];
            for budget in [4096, 512] {
                case.ctx.result_budget_bytes = budget;
                let out = case.wire(None, Some(cursor), 1).await;
                if budget == 512 {
                    assert!(matches!(out, Err(Error::Limit(_))), "{out:?}");
                } else {
                    assert!(out.unwrap().content.contains(&case.reference));
                }
                *case.tree.withdrawn_path.lock().unwrap() = Some(path.clone());
                assert!(matches!(
                    case.native(Some(cursor), 1).await,
                    Err(Error::Denied(_))
                ));
                *case.tree.withdrawn_path.lock().unwrap() = None;
            }
            case.target
                .host()
                .unwrap()
                .manager()
                .expire_terminal(&case.graph)
                .unwrap();
            let marker = case.native(Some(cursor), 1).await.unwrap();
            assert!(marker.content.starts_with("more cursor="), "{marker:?}");
            // Only the lookahead's edge is gone. Even a marker with no rows discloses it.
            *case.tree.withdrawn_path.lock().unwrap() = Some(vec![TREE_TAIL.into()]);
            assert!(matches!(
                case.wire(None, Some(cursor), 1).await,
                Err(Error::Denied(_))
            ));
        })
        .await;
    }

    #[tokio::test]
    async fn agent_tree_missing_wrong_or_replaced_descendant_route_never_falls_back() {
        with_delegated_tree(LIST_TARGET, async |case| {
            let list = || case.native(None, 8);
            assert!(list().await.unwrap().content.contains(&case.reference));
            let mut missing = case.router();
            missing.registered_target = None;
            missing.install(&case.runtime);
            assert!(matches!(list().await, Err(Error::Denied(_))));

            let mut router = case.router();
            let registered = router.registered_target.clone().unwrap();
            let replacement = case
                .publisher
                .capture_list_host(case.target.binding(), LIST_NAMESPACE)
                .unwrap();
            let entry = registered.clone();
            use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
            let swap = Arc::new(AtomicBool::new(false));
            let (armed, next) = (swap.clone(), replacement.clone());
            router.on_children = Box::new(move |stage| {
                if stage == ListStage::Capture && armed.swap(false, SeqCst) {
                    *entry.lock().unwrap() = next.clone();
                }
                Ok(())
            });
            router.install(&case.runtime);
            let inside = case.native(None, 4).await.unwrap();
            let (rows, cursor) = inside.content.split_once("\nmore cursor=").unwrap();
            assert_eq!(
                rows.lines()
                    .last()
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap(),
                format!("{}/n:1", case.reference)
            );
            // A new handle on the same publisher can list afresh, not adopt the old frontier.
            *registered.lock().unwrap() = replacement;
            assert!(list().await.unwrap().content.contains(&case.reference));
            assert!(matches!(
                case.native(Some(cursor), 1).await,
                Err(Error::Denied(_))
            ));
            let caller = case
                .runtime
                .capture_list_host(case.ctx.execution_owner.as_ref().unwrap(), LIST_NAMESPACE)
                .unwrap();
            *registered.lock().unwrap() = caller;
            assert!(matches!(list().await, Err(Error::Denied(_))));
            *registered.lock().unwrap() = case.target.clone();
            swap.store(true, SeqCst);
            assert!(matches!(list().await, Err(Error::Denied(_))));
            assert_ne!(registered.lock().unwrap().id(), case.target.id());

            let mut router = case.router();
            let route = case.target.clone();
            router.on_children = Box::new(move |stage| {
                if stage == ListStage::Proof {
                    route.retire_registration();
                }
                Ok(())
            });
            router.install(&case.runtime);
            assert!(matches!(list().await, Err(Error::Denied(_))));
            assert!(case.target.check().is_err());
        })
        .await;
    }

    #[tokio::test]
    async fn agent_tree_rejects_wrong_owner_path_and_false_inclusive_witnesses() {
        with_delegated_tree(LIST_TARGET, async |mut case| {
            let first = case.native(None, 3).await.unwrap();
            let (_, cursor) = first.content.split_once("\nmore cursor=").unwrap();
            let reject = |out: Result<ToolOutput>| {
                assert!(
                    matches!(out, Err(Error::Denied(_)) | Err(Error::Protocol(_)))
                        && !matches!(out, Err(Error::Protocol("Job listing worker unavailable"))),
                    "{out:?}"
                )
            };
            let change =
                |f: fn(&mut AgentTreePage)| *case.tree.change_reply.lock().unwrap() = Some(f);
            change(|page| page.replayed = !page.replayed);
            reject(case.native(None, 3).await);
            reject(case.native(Some(cursor), 3).await);
            // Neither the seal nor the prune bit can rename the same Graph as forward progress.
            change(|page| {
                page.replayed = false;
                page.items[0].after_cursor = "newly-minted-seal".into();
            });
            reject(case.native(Some(cursor), 3).await);
            // A real prune resumes at the next visible sibling instead of replaying the Graph.
            change(|page| {
                page.replayed = false;
                page.items.remove(0);
            });
            assert_eq!(
                case.native(Some(cursor), 3).await.unwrap().content,
                format!("{TREE_TAIL} agent open rev=7")
            );
            *case.tree.change_reply.lock().unwrap() = None;
            let other = settled_list_job(&case.publisher, &mut case.producer, "other-graph").await;
            case.tree.rows.lock().unwrap()[2].reference = case
                .target
                .host()
                .unwrap()
                .execution_ref(&other, None)
                .unwrap()
                .canonical();
            reject(case.wire(None, Some(cursor), 3).await);
            // Valid publication and independently visible Agent; wrong path endpoint.
            case.tree.rows.lock().unwrap()[2].path.pop();
            reject(case.native(None, 4).await);
        })
        .await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn agent_tree_cancels_parked_store_page_and_final_root_proof() {
        let (target_root, _producer, _publisher, _, target) = foreign_list_target();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        ctx.live_step_gate = Some(list_actor(&ctx).0);
        for foreign in [false, true] {
            for stage in [ListStage::Page, ListStage::Proof] {
                ctx.cancellation = CancellationToken::new();
                let mut router = ListRouterFixture::for_target(&target, Vec::new());
                router.agent_tree = Some(Arc::new(AgentTreePager {
                    root: foreign.then(|| target.id()),
                    ..Default::default()
                }));
                cancel_parked_children_read(
                    &runtime,
                    &ctx,
                    if foreign { LIST_TARGET } else { "." },
                    router,
                    stage,
                )
                .await;
            }
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    struct TurnTreeFixture {
        runtime: Arc<JobRuntime>,
        ctx: ToolContext,
        anchor: &'static str,
        publisher: Arc<JobRuntime>,
        host: Arc<crate::job_host::JobHost>,
        producer: ToolContext,
        pager: Arc<TurnTreePager>,
    }

    // Both routes use a journaled caller and retain its admitted writer. Only the
    // publisher owns the manager. Never replace its route after publishing a Job.
    async fn on_turn_tree_routes(check: impl AsyncFn(TurnTreeFixture)) {
        let (target_root, _target_agent, producer_runtime, target_ctx, target) =
            foreign_list_target();
        for foreign in [false, true] {
            let (root, _caller, runtime, mut ctx) =
                journal_list_fixture(LIST_CALLER, "list-caller");
            let pager = Arc::new(TurnTreePager::default());
            ListRouterFixture::for_turn_tree(foreign.then_some(&target), pager.clone())
                .install(&runtime);
            let (publisher, mut producer, anchor) = if foreign {
                (producer_runtime.clone(), target_ctx.clone(), LIST_TURN)
            } else {
                (runtime.clone(), ctx.clone(), "t:7")
            };
            let host = publisher.host_for(&producer).unwrap();
            producer.turn_id = 7;
            ctx.live_step_gate = Some(list_actor(&ctx).0);
            check(TurnTreeFixture {
                runtime,
                ctx,
                anchor,
                publisher,
                host,
                producer,
                pager,
            })
            .await;
            let _ = fs::remove_dir_all(root);
        }
        let _ = fs::remove_dir_all(target_root);
    }

    impl TurnTreeFixture {
        fn admit(&self, kind: FiniteJobKind, count: usize, publish: bool) -> String {
            let ops = vec![json!(["read",{"path":"a.txt"}]); count];
            let prepared = self
                .host
                .prepare_finite(&self.producer, &json!({"ops":ops}), kind)
                .unwrap();
            let id = if publish {
                self.host.admit_exposed(prepared).unwrap()
            } else {
                let id = self.host.admit(prepared).unwrap();
                // Manager-visible, without the original exposure publication.
                self.host.manager().reserve_exposed(&id).unwrap();
                self.host.manager().expose(&id).unwrap();
                id
            };
            let p = self.host.finite_job_provenance(&id).unwrap();
            self.pager.publications.lock().unwrap().insert(0, p);
            id
        }

        async fn list(&self, cursor: Option<&str>, limit: usize) -> Result<ToolOutput> {
            self.runtime
                .list_turn_tree(
                    &self.ctx,
                    self.anchor,
                    crate::jobs_list::JobsList {
                        cursor,
                        limit: Some(limit),
                    },
                )
                .await
        }

        async fn wire(&self, cursor: Option<&str>, limit: usize) -> Result<ToolOutput> {
            let wire = crate::jobs_tools::JobsTool::new(
                self.runtime.clone(),
                crate::jobs_tools::JobsKind::List,
            );
            let anchor = if self.anchor == "t:7" {
                "/d:0/i:0/p:0/a:0/t:7"
            } else {
                self.anchor
            };
            let args = json!({"ref":anchor,"scope":"tree","cursor":cursor,"limit":limit});
            wire.validate(&args)?;
            wire.execute(self.ctx.clone(), &args).await
        }
    }

    #[tokio::test]
    async fn turn_tree_native_and_wire_resume_the_same_byte_bounded_preorder() {
        on_turn_tree_routes(async |mut case| {
            let process = case.admit(FiniteJobKind::Process, 1, true);
            let graph = case.admit(FiniteJobKind::Graph, 12, true);
            case.host
                .run_graph(&case.producer, &graph, CancellationToken::new())
                .await
                .unwrap();
            case.ctx.result_budget_bytes = 640;
            let mut rows = Vec::new();
            let mut cursor = None::<String>;
            let mut pages = 0;
            loop {
                let out = case.list(cursor.as_deref(), 16).await.unwrap();
                assert_eq!(case.wire(cursor.as_deref(), 16).await.unwrap(), out);
                out.validate_with_limit(case.ctx.result_budget_bytes)
                    .unwrap();
                let (body, next) = match out.content.split_once("\nmore cursor=") {
                    Some((rows, after)) => (rows, Some(after.to_owned())),
                    None => (out.content.as_str(), None),
                };
                rows.extend(
                    body.lines()
                        .map(|line| line.split_whitespace().next().unwrap().to_owned()),
                );
                pages += 1;
                assert!(pages <= 14 && !body.is_empty());
                let Some(next) = next else { break };
                assert_ne!(cursor.as_ref(), Some(&next));
                cursor = Some(next);
            }
            let prefix = if case.anchor == LIST_TURN {
                format!("{LIST_TURN}/")
            } else {
                String::new()
            };
            let mut expected = vec![format!("j:{graph}")];
            expected.extend(
                [1, 10, 11, 12, 2, 3, 4, 5, 6, 7, 8, 9].map(|n| format!("{prefix}j:{graph}/n:{n}")),
            );
            expected.push(format!("j:{process}"));
            assert_eq!(rows, expected);
            assert!(pages > 1, "byte budget must stop before the 16-row limit");
            assert_result_has_no_delivery_credit(&case.host, &graph);
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_empty_or_projected_status_still_requires_the_final_turn_proof() {
        use std::sync::atomic::Ordering::SeqCst;
        on_turn_tree_routes(async |case| {
            // A proved inherited Turn contributes no destination-local positions or cursor.
            assert_eq!(case.list(None, 1).await.unwrap(), ToolOutput::text(""));
            assert!(matches!(
                case.wire(Some("tree-after-1"), 1).await,
                Err(Error::Denied(_))
            ));
            case.pager.stale_turn.store(true, SeqCst);
            assert!(matches!(
                case.list(None, 1).await,
                Err(Error::Denied("Turn tree anchor unavailable"))
            ));
            case.admit(FiniteJobKind::Process, 1, true);
            case.pager.stale_turn.store(false, SeqCst);
            let status = case.list(None, 1).await.unwrap();
            assert!(status.content.contains("provenance="));
            case.pager.stale_turn.store(true, SeqCst);
            assert!(matches!(
                case.list(None, 1).await,
                Err(Error::Denied("Turn tree anchor unavailable"))
            ));
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_render_limit_requires_current_finite_and_turn_proofs() {
        use std::sync::atomic::Ordering::SeqCst;
        let h = "a".repeat(64);
        let owner = format!("/d:{h}/i:{h}/p:{h}/a:{h}");
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(&owner, "list-caller");
        let tree = Arc::new(TurnTreePager::default());
        ListRouterFixture::for_turn_tree(None, tree.clone()).install(&runtime);
        ctx.turn_id = 7;
        let id = settled_list_job(&runtime, &mut ctx, "long-provenance").await;
        let host = runtime.host_for(&ctx).unwrap();
        tree.publications
            .lock()
            .unwrap()
            .push(host.finite_job_provenance(&id).unwrap());
        let list =
            async |ctx: &ToolContext| runtime.list_turn_tree(ctx, "t:7", Default::default()).await;
        assert!(list(&ctx).await.unwrap().content.len() > 512);
        ctx.result_budget_bytes = 512;
        assert!(matches!(list(&ctx).await, Err(Error::Limit(_))));
        *tree.fail_finite.lock().unwrap() = Some((2, false));
        assert!(matches!(
            list(&ctx).await,
            Err(Error::Denied("Turn tree anchor unavailable"))
        ));
        tree.stale_turn.store(true, SeqCst);
        assert!(matches!(
            list(&ctx).await,
            Err(Error::Denied("Turn tree anchor unavailable"))
        ));
        assert_result_has_no_delivery_credit(&host, &id);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn turn_tree_fences_informative_finite_errors_even_on_the_final_recheck() {
        use std::sync::atomic::Ordering::SeqCst;
        on_turn_tree_routes(async |case| {
            case.admit(FiniteJobKind::Process, 1, true);
            for fail_on in [1, 2] {
                // projection; final recheck of the same publication
                for withdraw in [false, true] {
                    case.pager.stale_turn.store(false, SeqCst);
                    *case.pager.fail_finite.lock().unwrap() = Some((fail_on, withdraw));
                    let out = case.list(None, 1).await;
                    assert!(case.pager.fail_finite.lock().unwrap().is_none());
                    assert!(
                        case.pager.page_grant.lock().unwrap().is_none(),
                        "missing final Turn proof"
                    );
                    assert!(
                        matches!(out, Err(Error::Denied("Turn tree anchor unavailable"))),
                        "finite proof {fail_on}, withdraw={withdraw}: {out:?}"
                    );
                }
            }
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_inclusive_resume_rejects_substitution_and_skips_retired_graph_remainder() {
        use std::sync::atomic::Ordering::SeqCst;
        on_turn_tree_routes(async |case| {
            let tail = case.admit(FiniteJobKind::Process, 1, true);
            let graph = case.admit(FiniteJobKind::Graph, 3, true);
            let head = case.admit(FiniteJobKind::Process, 1, true);
            case.host
                .run_graph(&case.producer, &graph, CancellationToken::new())
                .await
                .unwrap();
            let mut cursor = None::<String>;
            for reference in [
                format!("j:{head}"),
                format!("j:{graph}"),
                format!("j:{graph}/n:1"),
            ] {
                let out = case.list(cursor.as_deref(), 1).await.unwrap();
                let (row, next) = out.content.split_once("\nmore cursor=").unwrap();
                assert!(
                    row.split_whitespace().next().unwrap().ends_with(&reference),
                    "{row}"
                );
                cursor = Some(next.to_owned());
            }
            *case.pager.inclusive_reply.lock().unwrap() = InclusiveReply::OtherJob;
            assert!(matches!(
                case.list(cursor.as_deref(), 1).await,
                Err(Error::Denied("Turn tree anchor unavailable"))
            ));
            *case.pager.inclusive_reply.lock().unwrap() = InclusiveReply::Original;
            assert_result_has_no_delivery_credit(&case.host, &graph);
            case.host.manager().expire_terminal(&graph).unwrap();
            let marker = case.list(cursor.as_deref(), 1).await.unwrap();
            let next = marker.content.strip_prefix("more cursor=").unwrap();
            assert_ne!(Some(next), cursor.as_deref());
            case.pager.stale_turn.store(true, SeqCst);
            assert!(matches!(
                case.list(cursor.as_deref(), 1).await,
                Err(Error::Denied("Turn tree anchor unavailable"))
            ));
            case.pager.stale_turn.store(false, SeqCst);
            let end = case.wire(Some(next), 1).await.unwrap();
            assert_eq!(end.content.lines().count(), 1);
            assert!(end.content.contains(&format!("/j:{tail}")));
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_only_first_inclusive_row_may_reuse_the_input_seal() {
        on_turn_tree_routes(async |case| {
            let tail = case.admit(FiniteJobKind::Process, 1, true);
            case.admit(FiniteJobKind::Graph, 2, true);
            let first = case.list(None, 1).await.unwrap();
            let (_, cursor) = first.content.split_once("\nmore cursor=").unwrap();
            for repeat_input in [false, true] {
                *case.pager.inclusive_reply.lock().unwrap() = InclusiveReply::Reseal { repeat_input };
                let out = case.list(Some(cursor), 3).await;
                if repeat_input {
                    assert!(matches!(out, Err(Error::Protocol(reason)) if reason != "Job listing worker unavailable"), "{out:?}");
                } else {
                    let out = out.unwrap();
                    assert_eq!(out.content.lines().count(), 3);
                    assert!(out.content.lines().last().unwrap().contains(&format!("/j:{tail}")));
                }
            }
        }).await;
    }

    #[tokio::test]
    async fn turn_tree_rejects_manager_visible_but_unpublished_root() {
        on_turn_tree_routes(async |case| {
            let id = case.admit(FiniteJobKind::Graph, 1, false);
            let reference = case.host.execution_ref(&id, None).unwrap().canonical();
            assert!(case.host.list_job_snapshot(&reference).unwrap().is_some());
            assert!(matches!(
                case.list(None, 1).await,
                Err(Error::Conflict(_) | Error::Denied(_))
            ));
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_new_registration_cannot_adopt_a_prior_routes_publication() {
        on_turn_tree_routes(async |case| {
            let id = case.admit(FiniteJobKind::Process, 1, true);
            assert!(case.list(None, 1).await.unwrap().content.contains(&id));
            let slot = case.publisher.list_router_slot();
            slot.replace(slot.current().unwrap().unwrap()).unwrap();
            if case.anchor == LIST_TURN {
                let route = case
                    .publisher
                    .capture_list_host(
                        case.producer.execution_owner.as_ref().unwrap(),
                        LIST_NAMESPACE,
                    )
                    .unwrap();
                ListRouterFixture::for_turn_tree(Some(&route), case.pager.clone())
                    .install(&case.runtime);
            }
            // Fresh traversal, live registration and status, matching synthetic Store row;
            // the publication attached to the previous registration cannot witness it.
            assert!(matches!(
                case.list(None, 1).await,
                Err(Error::Denied("Turn tree anchor unavailable"))
            ));
        })
        .await;
    }

    #[tokio::test]
    async fn children_failed_route_page_and_final_verifiers_are_private() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        with_delegated_tree(LIST_TARGET, async |case| {
            let parent = case
                .target
                .host()
                .unwrap()
                .finite_job_provenance(&case.graph)
                .unwrap();
            for (anchor, reason) in [
                (LIST_TARGET, "Agent child anchor unavailable"),
                (LIST_TURN, "Turn child anchor unavailable"),
                (case.reference.as_str(), "finite child anchor unavailable"),
            ] {
                for stage in [
                    ListStage::Capture,
                    ListStage::Page,
                    ListStage::Proof,
                    ListStage::Registration,
                ] {
                    for cancelled in [false, true] {
                        let mut router = if anchor == LIST_TARGET {
                            ListRouterFixture::for_target(&case.target, vec![])
                        } else if anchor == LIST_TURN {
                            ListRouterFixture::for_turn(&case.target, vec![], None)
                        } else {
                            ListRouterFixture::for_finite(&case.target, &parent)
                        };
                        router.park = Some("check-capture");
                        let seen = Arc::new(AtomicBool::default());
                        let fired = seen.clone();
                        router.on_children = Box::new(move |at| {
                            if at == stage {
                                fired.store(true, SeqCst);
                                return Err(if cancelled {
                                    Error::Cancelled
                                } else {
                                    Error::Conflict("private verifier detail")
                                });
                            }
                            Ok(())
                        });
                        router.install(&case.runtime);
                        let result = if anchor == LIST_TARGET {
                            case.runtime
                                .list_agent_children(&case.ctx, anchor, Default::default())
                                .await
                        } else if anchor == LIST_TURN {
                            case.runtime
                                .list_turn_children_routed(&case.ctx, anchor, Default::default())
                                .await
                        } else {
                            case.runtime
                                .list_finite_children_routed(&case.ctx, anchor, Default::default())
                                .await
                        };
                        assert!(seen.load(SeqCst), "{anchor} {stage:?}: {result:?}");
                        if cancelled {
                            assert!(matches!(result, Err(Error::Cancelled)));
                        } else {
                            assert!(
                                matches!(result, Err(Error::Denied(s)) if s == reason),
                                "{anchor} {stage:?}: {result:?}"
                            );
                        }
                    }
                }
            }
        })
        .await;
    }

    #[tokio::test]
    async fn tree_owner_proof_faults_hide_verifier_limits_but_preserve_cancellation() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        with_delegated_tree(LIST_TARGET, async |case| {
            let parent = case
                .target
                .host()
                .unwrap()
                .finite_job_provenance(&case.graph)
                .unwrap();
            for (turn, stage) in [
                (true, ListStage::Capture),
                (true, ListStage::Proof),
                (false, ListStage::Page),
                (false, ListStage::Proof),
            ] {
                for cancelled in [false, true] {
                    let mut router = if turn {
                        ListRouterFixture::for_turn_tree(Some(&case.target), Default::default())
                    } else {
                        ListRouterFixture::for_finite(&case.target, &parent)
                    };
                    let injected = Arc::new(AtomicBool::default());
                    let hit = injected.clone();
                    router.on_children = Box::new(move |at| {
                        if at == stage {
                            hit.store(true, SeqCst);
                            return Err(if cancelled {
                                Error::Cancelled
                            } else {
                                Error::Limit("private verifier diagnostic")
                            });
                        }
                        Ok(())
                    });
                    router.install(&case.runtime);
                    let out = if turn {
                        case.runtime
                            .list_turn_tree(&case.ctx, LIST_TURN, Default::default())
                            .await
                    } else {
                        case.runtime
                            .list_finite_tree(&case.ctx, &case.reference, Default::default())
                            .await
                    };
                    assert!(
                        injected.load(SeqCst),
                        "turn={turn}, stage={stage:?}: {out:?}"
                    );
                    let reason = if turn {
                        "Turn tree anchor unavailable"
                    } else {
                        "finite child anchor unavailable"
                    };
                    if cancelled {
                        assert!(matches!(out, Err(Error::Cancelled)), "{out:?}");
                    } else {
                        assert!(
                            matches!(out, Err(Error::Denied(s)) if s == reason),
                            "{out:?}"
                        );
                    }
                }
            }
        })
        .await;
    }

    #[tokio::test]
    async fn turn_tree_unproved_page_limit_is_private_but_cancellation_survives() {
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        for cancelled in [false, true] {
            let mut router = ListRouterFixture::for_turn_tree(None, Default::default());
            router.on_children = Box::new(move |stage| {
                assert_eq!(stage, ListStage::Page);
                Err(if cancelled {
                    Error::Cancelled
                } else {
                    Error::Limit("private page limit")
                })
            });
            router.install(&runtime);
            let out = runtime
                .list_turn_tree(&ctx, "t:7", Default::default())
                .await;
            if cancelled {
                assert!(matches!(out, Err(Error::Cancelled)), "{out:?}");
            } else {
                assert!(
                    matches!(out, Err(Error::Denied("Turn tree anchor unavailable"))),
                    "{out:?}"
                );
            }
        }
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn foreign_turn_tree_withholds_empty_page_if_final_turn_callback_retires_registration() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        let (target_root, _agent, _producer, _, target) = foreign_list_target();
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let mut router = ListRouterFixture::for_turn_tree(Some(&target), Default::default());
        let retire = Arc::new(AtomicBool::default());
        let (armed, registered) = (retire.clone(), router.registered_target.clone().unwrap());
        router.on_children = Box::new(move |stage| {
            if stage == ListStage::Proof && armed.load(SeqCst) {
                registered.lock().unwrap().retire_registration();
            }
            Ok(())
        });
        router.install(&runtime);
        let list = || runtime.list_turn_tree(&ctx, LIST_TURN, Default::default());
        assert_eq!(list().await.unwrap(), ToolOutput::text(""));
        retire.store(true, SeqCst);
        // Same slots, host, registry entry and Turn proof. Only this handle retired.
        assert!(matches!(
            list().await,
            Err(Error::Denied("Turn tree anchor unavailable"))
        ));
        assert!(target.check().is_err());
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn turn_tree_cancels_while_page_or_final_turn_proof_is_parked() {
        let (target_root, _agent, _runtime, _, target) = foreign_list_target();
        for foreign in [false, true] {
            let (root, _caller, runtime, mut ctx) =
                journal_list_fixture(LIST_CALLER, "list-caller");
            for stage in [ListStage::Page, ListStage::Proof] {
                ctx.cancellation = CancellationToken::new();
                let router = ListRouterFixture::for_turn_tree(
                    foreign.then_some(&target),
                    Default::default(),
                );
                cancel_parked_children_read(
                    &runtime,
                    &ctx,
                    if foreign { LIST_TURN } else { "t:7" },
                    router,
                    stage,
                )
                .await;
            }
            let _ = fs::remove_dir_all(root);
        }
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_turn_children_empty_page_requires_exact_anchor_and_current_proof() {
        let (target_root, _producer, _target_runtime, _, target) = foreign_list_target();
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let list =
            |reference| runtime.list_turn_children_routed(&ctx, reference, Default::default());
        ListRouterFixture::for_turn(&target, Vec::new(), None).install(&runtime);
        assert_eq!(list(LIST_TURN).await.unwrap(), ToolOutput::text(""));
        assert!(matches!(
            runtime.list_turn_children(&ctx, LIST_TURN, Default::default()),
            Err(Error::Denied(_))
        ));
        for bad in [
            "a:target/t:7",
            "/d:0/i:0/p:0/a:other/t:7",
            "/d:0/i:0/p:0/a:target/t:07",
        ] {
            assert!(matches!(list(bad).await, Err(Error::Denied(_))), "{bad}");
        }
        let mut changed = ListRouterFixture::for_turn(&target, Vec::new(), None);
        changed.park = Some("turn-changed");
        changed.install(&runtime);
        assert!(matches!(
            list(LIST_TURN).await,
            Err(Error::Denied("Turn child anchor unavailable"))
        ));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn foreign_turn_children_reject_wrong_rows_and_continuation_witnesses() {
        use crate::jobs_list::JobsList;
        let (target_root, _producer, producer, mut target_ctx, target) = foreign_list_target();
        target_ctx.turn_id = 7;
        let id = settled_list_job(&producer, &mut target_ctx, "in-turn").await;
        let first = format!("{LIST_TURN}/j:{id}");
        target_ctx.turn_id = 8;
        let other = settled_list_job(&producer, &mut target_ctx, "other-turn").await;
        let other = format!("{LIST_TARGET}/t:8/j:{other}");
        target.check_publication(&other).unwrap(); // real publication on the right host, wrong Turn
        let (root, _caller, runtime, ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let missing = format!("{LIST_TURN}/j:missing");
        for bad in [
            other,
            format!("{LIST_CALLER}/t:7/j:{id}"),
            format!("j:{id}"),
            LIST_CHILD.into(),
            missing.clone(),
        ] {
            for lookahead in [false, true] {
                let rows = if lookahead {
                    vec![first.clone(), bad.clone()]
                } else {
                    vec![bad.clone()]
                };
                let mut router = ListRouterFixture::for_turn(&target, rows, None);
                match (lookahead, bad == LIST_CHILD) {
                    (true, true) => router.lookahead_agent = Some(LIST_CHILD),
                    (true, false) => router.lookahead_finite = Some(bad.clone()),
                    (false, true) => router
                        .statuses
                        .push(child_status(LIST_CHILD, AgentChildLifecycle::Open)),
                    _ => (),
                }
                router.install(&runtime);
                let out = runtime
                    .list_turn_children_routed(
                        &ctx,
                        LIST_TURN,
                        JobsList {
                            limit: Some(1),
                            cursor: None,
                        },
                    )
                    .await;
                let rejected = match out {
                    Err(Error::Denied("Turn child anchor unavailable")) => bad == missing,
                    Err(Error::Protocol(reason)) => {
                        bad != missing && reason != "Job listing worker unavailable"
                    }
                    _ => false,
                };
                assert!(rejected, "{bad}, lookahead={lookahead}: {out:?}");
            }
        }
        let producer = target.host().unwrap().finite_job_provenance(&id).unwrap();
        let mut denied = ListRouterFixture::for_turn(&target, vec![first], Some(producer));
        denied.on_children = Box::new(|stage| match stage {
            ListStage::Row => Err(Error::Denied("producer View withdrawn")),
            _ => Ok(()),
        });
        denied.install(&runtime);
        assert!(matches!(
            runtime
                .list_turn_children_routed(&ctx, LIST_TURN, Default::default())
                .await,
            Err(Error::Denied("Turn child anchor unavailable"))
        ));
        assert_result_has_no_delivery_credit(&target.host().unwrap(), &id);
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn foreign_turn_children_cancel_while_page_or_final_proof_is_blocked() {
        let (target_root, _producer, _runtime, _, target) = foreign_list_target();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        for stage in [ListStage::Page, ListStage::Proof] {
            ctx.cancellation = CancellationToken::new();
            let router = ListRouterFixture::for_turn(&target, Vec::new(), None);
            cancel_parked_children_read(&runtime, &ctx, LIST_TURN, router, stage).await;
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn foreign_turn_children_fence_even_a_marker_only_page_after_lookahead() {
        let (target_root, _producer, producer, mut target_ctx, target) = foreign_list_target();
        target_ctx.turn_id = 7;
        let id = settled_list_job(&producer, &mut target_ctx, "first").await;
        let next = settled_list_job(&producer, &mut target_ctx, "lookahead").await;
        let first_ref = format!("{LIST_TURN}/j:{id}");
        let next_ref = format!("{LIST_TURN}/j:{next}");
        let host = target.host().unwrap();
        let (root, _caller, runtime, mut ctx) = journal_list_fixture(LIST_CALLER, "list-caller");
        let producer_facts = host.finite_job_provenance(&id).unwrap();
        for change in ["none", "retired", "envelope", "registration"] {
            if change == "retired" {
                host.manager().expire_terminal(&id).unwrap();
                target.check_publication(&first_ref).unwrap();
            }
            let (gate, regrant) = list_actor(&ctx);
            ctx.live_step_gate = Some(gate);
            let mut router = ListRouterFixture::for_turn(
                &target,
                vec![first_ref.clone(), next_ref.clone()],
                (change == "none").then(|| producer_facts.clone()),
            );
            router.lookahead_finite = Some(next_ref.clone());
            let registry = router.registered_target.clone().unwrap();
            let (resume, call) =
                parked_children_read(&runtime, &ctx, LIST_TURN, router, ListStage::Proof).await;
            match change {
                "registration" => {
                    let mut slot = registry.lock().unwrap();
                    slot.retire_registration();
                    *slot = producer
                        .capture_list_host(target.binding(), LIST_NAMESPACE)
                        .unwrap()
                }
                "envelope" => drop(regrant()),
                _ => (),
            }
            resume.send(()).unwrap();
            let out = call.await.unwrap();
            match change {
                "none" => {
                    let out = out.unwrap().content;
                    let (row, marker) = out.split_once('\n').unwrap();
                    assert!(row.contains(&first_ref) && !out.contains(&next));
                    assert_eq!(marker, "more cursor=list-after-1");
                    assert_result_has_no_delivery_credit(&host, &id);
                }
                "retired" => assert_eq!(out.unwrap(), ToolOutput::text("more cursor=list-after-1")),
                _ => assert!(
                    matches!(out, Err(Error::Denied("Turn child anchor unavailable"))),
                    "{change}: {out:?}"
                ),
            }
            assert_result_has_no_delivery_credit(&host, &next);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(target_root);
    }

    #[tokio::test]
    async fn turn_children_wire_never_downgrades_or_retargets_its_page() {
        let (root, _agent, runtime, mut ctx) = fixture();
        ctx.effect = ToolEffect::Read;
        let wire = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::List);
        let args = json!({"ref":"t:7","scope":"children"});
        assert!(matches!(
            wire.execute(ctx, &args).await,
            Err(Error::Denied(_))
        ));
        for bad in ["t:0", "t:01", "t:-1", "t:x", "t:9223372036854775808"] {
            assert!(wire.validate(&json!({"ref":bad})).is_err());
        }
        let _ = fs::remove_dir_all(root);

        for (reference, mode) in [
            (None, None),
            (None, Some("turn-changed")),
            (Some("/d:0/i:0/p:0/a:0/t:8/j:foreign"), None),
        ] {
            let rows = reference
                .into_iter()
                .map(|r| (r.to_owned(), None))
                .collect();
            let (root, _agent, runtime, ctx) =
                routed_list_fixture(Arc::new(ListRouterFixture::new(rows, mode)));
            let wire = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::List);
            let out = wire.execute(ctx.clone(), &args).await;
            match (reference, mode) {
                (None, None) => assert!(out.unwrap().content.is_empty()),
                (Some(_), _) => assert!(matches!(out, Err(Error::Protocol(_)))),
                _ => assert!(matches!(out, Err(Error::Denied(_)))),
            }
            assert!(matches!(
                wire.execute(ctx, &json!({"ref":"a:other/t:7"})).await,
                Err(Error::Denied(_))
            ));
            let _ = fs::remove_dir_all(root);
        }
    }

    #[tokio::test]
    async fn turn_children_budget_rewinds_or_omits_marker_at_eof() {
        use crate::jobs_list::JobsList;
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, _agent, runtime, mut ctx) = list_slot_fixture(slot.clone());
        let handle = "a".repeat(64);
        let owner = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
        let (session, branch) = runtime.test_scope_identity();
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(&owner, session, branch)
                .unwrap(),
        );
        ctx.turn_id = 7;
        ListRouterFixture::new(Vec::new(), None).install(&runtime);
        let id = settled_list_job(&runtime, &mut ctx, "turn-list-budget").await;
        let host = runtime.host_for(&ctx).unwrap();
        ListRouterFixture::new(vec![(format!("{owner}/t:7/j:{id}"), None)], None).install(&runtime);
        let expected = runtime.list_jobs(&ctx, JobsList::default()).await.unwrap();
        let prepare = || {
            host.prepare(&ctx, &json!({"ops":[["read",{"path":"a.txt"}]]}))
                .unwrap()
        };
        let pending = host.admit(prepare()).unwrap();
        let pending = host.execution_ref(&pending, None).unwrap().canonical();
        let mut retired = Vec::new();
        for _ in 0..2 {
            let gone = host.admit_exposed(prepare()).unwrap();
            host.run_graph(&ctx, &gone, CancellationToken::new())
                .await
                .unwrap();
            retired.push(host.execution_ref(&gone, None).unwrap().canonical());
            host.manager().expire_terminal(&gone).unwrap();
        }
        let live = format!("{owner}/t:7/j:{id}");
        assert!(expected.content.contains(&live));
        ctx.result_budget_bytes = expected.content.len();
        assert!(ctx.result_budget_bytes > 512);
        // The next Store position belongs to this host, but is not exposed.
        ListRouterFixture::new(vec![(live.clone(), None), (pending, None)], None).install(&runtime);
        let one = JobsList {
            cursor: None,
            limit: Some(1),
        };
        for result in [
            runtime.list_agent_children(&ctx, ".", one).await,
            runtime.list_turn_children(&ctx, "t:7", one),
            runtime.list_jobs(&ctx, one).await,
        ] {
            assert!(matches!(result, Err(Error::Conflict(_))), "{result:?}");
        }
        slot.replace(Arc::new(ListRouterFixture::new(
            vec![
                (retired[0].clone(), None),
                (live.clone(), None),
                (retired[1].clone(), None),
            ],
            None,
        )))
        .unwrap();
        for anchor in [".", "t:7", "roots"] {
            for (cursor, content) in [
                (None, "more cursor=list-after-1"),
                (Some("list-after-1"), expected.content.as_str()),
            ] {
                let page = JobsList {
                    cursor,
                    limit: Some(2),
                };
                let result = match anchor {
                    "." => runtime.list_agent_children(&ctx, anchor, page).await,
                    "t:7" => runtime.list_turn_children(&ctx, anchor, page),
                    _ => runtime.list_jobs(&ctx, page).await,
                };
                assert_eq!(result.unwrap().content, content);
            }
        }
        // Malformed tail after an oversized row: validate before any projection.
        ctx.result_budget_bytes = 512;
        let mut router = ListRouterFixture::new(vec![(live, None), ("j:flat".into(), None)], None);
        router.on_children = Box::new(|stage| {
            assert!(stage != ListStage::Row);
            Ok(())
        });
        slot.replace(Arc::new(router)).unwrap();
        assert!(matches!(
            runtime.list_turn_children(&ctx, "t:7", JobsList::default()),
            Err(Error::Protocol(_))
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn turn_children_store_errors_are_not_budget_stops_or_retirement() {
        use crate::jobs_list::JobsList;
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, _agent, runtime, mut ctx) = list_slot_fixture(slot.clone());
        ctx.turn_id = 7;
        let host = runtime.host_for(&ctx).unwrap();
        let prepared = host
            .prepare(&ctx, &json!({"ops":[["read",{"path":"a.txt"}]]}))
            .unwrap();
        let id = host.admit_exposed(prepared).unwrap();
        host.run_graph(&ctx, &id, CancellationToken::new())
            .await
            .unwrap();
        let live = host.execution_ref(&id, None).unwrap().canonical();
        for (stage, retire) in [
            (ListStage::Page, false),
            (ListStage::Row, false),
            (ListStage::Proof, false),
            (ListStage::Row, true),
        ] {
            let mut router = ListRouterFixture::new(
                vec![
                    ("/d:0/i:0/p:0/a:0/t:7/j:retired".into(), None),
                    (live.clone(), None),
                ],
                None,
            );
            let (manager, id) = (host.manager().clone(), id.clone());
            router.on_children = Box::new(move |s| {
                if s != stage {
                    return Ok(());
                }
                if retire {
                    manager.expire_terminal(&id).unwrap();
                }
                if s == ListStage::Row {
                    Err(Error::Limit("Store verifier limit"))
                } else {
                    Err(Error::Denied("private Store detail"))
                }
            });
            slot.replace(Arc::new(router)).unwrap();
            let result = runtime.list_turn_children(&ctx, "t:7", JobsList::default());
            assert!(matches!(
                result,
                Err(Error::Denied("Turn child anchor unavailable"))
            ));
        }
        let _ = fs::remove_dir_all(root);
    }

    struct ListPeer(
        Box<dyn Fn() + Send + Sync>,
        Arc<dyn aw_agent_core::control::AgentStepGate>,
    );
    impl aw_agent_core::control::AgentStepGate for ListPeer {
        fn checkpoint<'a>(
            &'a self,
            _: u64,
            _: u32,
            _: aw_agent_core::control::AgentGatePoint,
        ) -> aw_agent_core::JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn peer_tool_observation_source(
            &self,
        ) -> Result<aw_agent_core::control::PeerToolObservationSource<'_>> {
            self.1.peer_tool_observation_source()
        }
        fn allow_tool(&self, name: &str, source: &ToolSource, effect: &ToolEffect) -> Result<()> {
            self.1.allow_tool(name, source, effect)?;
            (self.0)();
            Ok(())
        }
    }

    #[tokio::test]
    async fn turn_children_no_mutating_peer_after_final_router_check() {
        check_children_final_fence("t:7", "Turn child anchor unavailable").await;
    }

    #[tokio::test]
    async fn agent_children_no_mutating_peer_after_final_router_check() {
        check_children_final_fence(".", "Agent child anchor unavailable").await;
    }

    async fn check_children_final_fence(anchor: &str, unavailable: &str) {
        use crate::jobs_list::JobsList;
        use std::sync::atomic::{AtomicBool, Ordering};
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let (root, agent, runtime, mut ctx) = list_slot_fixture(slot.clone());
        bind_list_journal(&runtime, &mut ctx, LIST_CALLER, "list-caller");
        let agent = Arc::new(std::sync::Mutex::new(agent));
        for change in [
            "peer-after-proof",
            "actor-in-proof",
            "slot-in-proof",
            "regrant-in-proof",
            "cancel-in-proof",
        ] {
            let proved = Arc::new(AtomicBool::new(false));
            let mut router = ListRouterFixture::new(Vec::new(), None);
            let (mark, slot_at_proof, cancel) = (
                proved.clone(),
                Arc::downgrade(&slot),
                ctx.cancellation.clone(),
            );
            let (agent, actor) = (agent.clone(), ctx.actor.clone());
            let (gate, replace) = list_actor(&ctx);
            let replace = std::sync::Mutex::new(Some(replace));
            router.on_children = Box::new(move |stage| {
                if stage == ListStage::Proof {
                    mark.store(true, Ordering::SeqCst);
                    match change {
                        "actor-in-proof" => drop(replace.lock().unwrap().take().unwrap()()),
                        "slot-in-proof" => slot_at_proof.upgrade().unwrap().clear()?,
                        "regrant-in-proof" => {
                            let mut agent = agent.lock().unwrap();
                            agent.revoke_registered_source_tool(
                                &actor,
                                "jobs_list",
                                &ToolSource::trusted_host(),
                            )?;
                            agent.permit_registered_host_tool(actor.clone(), "jobs_list")?;
                        }
                        "cancel-in-proof" => cancel.cancel(),
                        _ => (),
                    }
                }
                Ok(())
            });
            slot.replace(Arc::new(router)).unwrap();
            let (flag, peer_slot) = (proved.clone(), slot.clone());
            ctx.live_step_gate = Some(Arc::new(ListPeer(
                Box::new(move || {
                    if flag.load(Ordering::SeqCst) {
                        peer_slot.clear().unwrap();
                    }
                }),
                gate,
            )));
            let result = if anchor == "." {
                runtime
                    .list_agent_children(&ctx, anchor, JobsList::default())
                    .await
            } else {
                runtime.list_turn_children(&ctx, anchor, JobsList::default())
            };
            assert!(proved.load(Ordering::SeqCst));
            match change {
                "actor-in-proof" | "slot-in-proof" | "regrant-in-proof" => assert!(matches!(
                    result,
                    Err(Error::Denied(message)) if message == unavailable
                )),
                "cancel-in-proof" => assert!(matches!(result, Err(Error::Cancelled))),
                _ => {
                    assert!(result.unwrap().content.is_empty());
                    assert!(slot.is_installed().unwrap());
                }
            }
        }
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_jobs_list_router_waits_retain_grant_namespace_and_cancellation() {
        use crate::jobs_list::JobsList;
        use aw_agent_core::{InvocationScope, InvocationScopeLifecycle};

        for (park, change) in [
            ("list", "grant"),
            ("get", "grant"),
            ("get", "namespace"),
            ("list", "invocation"),
            ("get", "causal"),
        ] {
            let router = Arc::new(ListRouterFixture::new(
                vec![(
                    "/d:0/i:0/p:0/a:visible".into(),
                    Some(ToolOutput::text("PRIVATE_LIST_STATUS")),
                )],
                Some(park),
            ));
            let (root, mut agent, runtime, mut ctx) = routed_list_fixture(router.clone());
            let first = InvocationScope {
                session_id: "list-a".into(),
                branch_id: "main".into(),
            };
            let second = InvocationScope {
                session_id: "list-b".into(),
                branch_id: "main".into(),
            };
            runtime.replace_scope(None, Some(&first)).unwrap();
            ctx.scope = Some(first.clone());
            ctx.execution_owner = Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    &first.session_id,
                    &first.branch_id,
                )
                .unwrap(),
            );
            let cancellation = if change == "causal" {
                let scope = aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                    "/d:0/i:0/p:0/a:0/t:1/j:list-observer/n:1",
                    CancellationToken::new(),
                )
                .unwrap();
                let cancellation = scope.cancellation().clone();
                ctx.execution_scope = Some(scope);
                cancellation
            } else {
                ctx.cancellation.clone()
            };
            let old_host = runtime.host_for(&ctx).unwrap();
            let list = runtime.list_jobs(
                &ctx,
                JobsList {
                    cursor: None,
                    limit: None,
                },
            );
            tokio::pin!(list);
            tokio::select! {
                biased;
                result = &mut list => panic!("List must reach the parked {park} callback: {result:?}"),
                _ = router.entered.notified() => {}
            }
            match change {
                "grant" => {
                    agent
                        .revoke_registered_source_tool(
                            &ctx.actor,
                            "jobs_list",
                            &ToolSource::trusted_host(),
                        )
                        .unwrap();
                    agent
                        .permit_registered_host_tool(ctx.actor.clone(), "jobs_list")
                        .unwrap();
                    router.release.notify_one();
                }
                "namespace" => {
                    runtime.close_owner(Some(&first)).await.unwrap();
                    runtime.replace_scope(Some(&first), Some(&second)).unwrap();
                    runtime.replace_scope(Some(&second), Some(&first)).unwrap();
                    assert!(!Arc::ptr_eq(&old_host, &runtime.host_for(&ctx).unwrap()));
                    router.release.notify_one();
                }
                _ => cancellation.cancel(),
            }
            let output = tokio::time::timeout(std::time::Duration::from_millis(500), &mut list)
                .await
                .expect("List observation must end promptly without releasing a cancelled router");
            if matches!(change, "invocation" | "causal") {
                assert!(
                    matches!(output, Err(Error::Cancelled)),
                    "{park}/{change}: {output:?}"
                );
            } else {
                assert!(
                    matches!(output, Err(Error::Denied(_))),
                    "{park}/{change}: {output:?}"
                );
            }
            let _ = fs::remove_dir_all(root);
        }
    }

    #[tokio::test]
    async fn native_jobs_list_later_finite_projection_limit_keeps_unconsumed_cursor() {
        use crate::jobs_list::JobsList;

        let (root, agent, _runtime, mut ctx) = fixture();
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        let runtime = JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            crate::LocalToolLimits::default(),
            crate::LocalToolConcurrency::default(),
            crate::job_runtime::JobRuntimeOptions {
                agent_jobs: slot.clone(),
                ..Default::default()
            },
            vec![aw_tools::filesystem::schema::Tool::Read],
        )
        .unwrap();
        let (session, branch) = runtime.test_scope_identity();
        let handle = "a".repeat(64);
        let canonical = format!("/d:{handle}/i:{handle}/p:{handle}/a:{handle}");
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(&canonical, session, branch)
                .unwrap(),
        );
        ctx.result_budget_bytes = 4096;
        let oldest = settled_list_job(&runtime, &mut ctx, "list-later-finite-oldest").await;
        let older = settled_list_job(&runtime, &mut ctx, "list-later-finite-older").await;
        let host = runtime.host_for(&ctx).unwrap();
        let older_ref = host.job_ref(&older, None).unwrap().to_string();
        let oldest_ref = host.job_ref(&oldest, None).unwrap().to_string();
        let compact_ref = "/d:0/i:0/p:0/a:compact";
        let compact = format!("{compact_ref} idle");
        // One mixed exposure page can contain a short Agent status followed by
        // a finite row whose mandatory original provenance alone is too large.
        slot.replace(Arc::new(ListRouterFixture::new(
            vec![
                (compact_ref.into(), Some(ToolOutput::text(compact.clone()))),
                (older_ref.clone(), None),
                (oldest_ref.clone(), None),
            ],
            None,
        )))
        .unwrap();
        ctx.effect = ToolEffect::Read;
        ctx.result_budget_bytes = 512;
        let wire =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::List);
        let first = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: None,
                    limit: Some(3),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            first.content,
            format!("{compact}\nmore cursor=list-after-1")
        );
        first.validate_with_limit(512).unwrap();
        assert_eq!(
            wire.execute(ctx.clone(), &json!({"limit":3}))
                .await
                .unwrap(),
            first
        );
        assert!(matches!(
            runtime
                .list_jobs(
                    &ctx,
                    JobsList {
                        cursor: Some("list-after-1"),
                        limit: Some(3)
                    }
                )
                .await,
            Err(Error::Limit(_))
        ));
        assert!(matches!(
            wire.execute(ctx.clone(), &json!({"cursor":"list-after-1","limit":3}))
                .await,
            Err(Error::Limit(_))
        ));
        ctx.result_budget_bytes = 4096;
        let continued = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: Some("list-after-1"),
                    limit: Some(3),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            continued
                .content
                .lines()
                .map(|line| line.split_whitespace().next().unwrap())
                .collect::<Vec<_>>(),
            [older_ref.as_str(), oldest_ref.as_str()],
            "larger-budget continuation must return every unconsumed finite root once"
        );
        assert!(continued
            .content
            .lines()
            .all(|line| { line.contains("provenance=") && line.len() > 512 }));
        assert_eq!(
            wire.execute(ctx, &json!({"cursor":"list-after-1","limit":3}))
                .await
                .unwrap(),
            continued
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_jobs_list_mixed_skipped_roots_advance_without_skipping_oversized_row() {
        use crate::jobs_list::JobsList;

        let large_ref = "/d:0/i:0/p:0/a:large";
        let small_ref = "/d:0/i:0/p:0/a:small";
        let large = format!("{large_ref} status={}", "x".repeat(600));
        let small = format!("{small_ref} idle");
        let router = Arc::new(ListRouterFixture::new(
            vec![
                ("j:unavailable".into(), None),
                (large_ref.into(), Some(ToolOutput::text(large.clone()))),
                (small_ref.into(), Some(ToolOutput::text(small.clone()))),
            ],
            None,
        ));
        let (root, _agent, runtime, mut ctx) = routed_list_fixture(router);
        ctx.result_budget_bytes = 512;
        let first = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: None,
                    limit: Some(3),
                },
            )
            .await
            .unwrap();
        first.validate_with_limit(512).unwrap();
        assert_eq!(
            first.content, "more cursor=list-after-1",
            "consume the unavailable root, but never advance past the oversized live row"
        );
        assert!(
            matches!(
                runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: Some("list-after-1"),
                            limit: Some(3)
                        }
                    )
                    .await,
                Err(Error::Limit(_))
            ),
            "a cursor at an oversized first live row must fail, not loop"
        );
        ctx.result_budget_bytes = 1024;
        let continued = runtime
            .list_jobs(
                &ctx,
                JobsList {
                    cursor: Some("list-after-1"),
                    limit: Some(3),
                },
            )
            .await
            .unwrap();
        assert_eq!(continued.content, format!("{large}\n{small}"));
        continued.validate_with_limit(1024).unwrap();
        let wire = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::List);
        assert_eq!(
            wire.execute(ctx, &json!({"cursor":"list-after-1","limit":3}))
                .await
                .unwrap(),
            continued
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn job_list_schema_and_default_narrow_to_runtime_retention_limit() {
        let (root, agent, _runtime, ctx) = fixture();
        let mut tool_limits = crate::LocalToolLimits::default();
        tool_limits.jobs.max_retained_jobs = 4;
        tool_limits.jobs.max_exposed_jobs = 4;
        tool_limits.jobs.max_hidden_jobs = 4;
        tool_limits.jobs.max_active_nodes = tool_limits.jobs.max_active_nodes.min(4);
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            tool_limits,
            crate::LocalToolConcurrency {
                graph_width: 4,
                ..Default::default()
            },
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let tool = JobControl::new(runtime, JobToolKind::List);
        let spec = tool.spec();
        assert_eq!(spec.parameters["properties"]["limit"]["maximum"], 4);
        assert_eq!(spec.parameters["properties"]["limit"]["default"], 4);
        tool.validate(&json!({})).unwrap();
        let output = tool.execute(ctx, &json!({})).await.unwrap();
        assert!(output.content.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn shared_toolset_builder_configures_real_aw_job_catalog() {
        use aw_tools::toolset::{JobProfile, Toolset};
        let (root, agent, _, _) = fixture();
        let factory = Toolset::builder()
            .jobs(JobProfile {
                get_tail_default: 256,
                get_tail_max: 384,
                get_wait_max_ms: 1200,
                read_page_default_bytes: 512,
                read_page_max_bytes: 2048,
                read_wait_max_ms: 0,
                list_page_max: 10,
            })
            .build()
            .unwrap();
        let limits = crate::LocalToolLimits::default()
            .with_toolset(&factory)
            .validate()
            .unwrap();
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let list = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::List);
        assert_eq!(get.spec().parameters["properties"]["tail"]["default"], 256);
        assert_eq!(get.spec().parameters["properties"]["tail"]["maximum"], 384);
        assert_eq!(
            get.spec().parameters["properties"]["wait_ms"]["maximum"],
            1200
        );
        assert_eq!(
            read.spec().parameters["properties"]["wait_ms"]["maximum"],
            0
        );
        assert_eq!(
            read.spec().parameters["properties"]["limit"]["default"],
            512
        );
        assert_eq!(
            read.spec().parameters["properties"]["limit"]["maximum"],
            2048
        );
        assert_eq!(read.result_ceiling_bytes(), 2048);
        assert_eq!(list.spec().parameters["properties"]["limit"]["maximum"], 10);
        assert!(get.spec().description.contains("256 raw bytes combined"));
        get.validate(&json!({"tail":384,"wait_ms":1200})).unwrap();
        assert!(get.validate(&json!({"tail":385})).is_err());
        assert!(get.validate(&json!({"wait_ms":1201})).is_err());
        assert!(read.validate(&json!({"wait_ms":1})).is_err());
        read.validate(&json!({"limit":2048})).unwrap();
        assert!(read.validate(&json!({"limit":2049})).is_err());
    }

    #[test]
    fn compact_get_read_ack_models_expose_bounded_tail_and_quick_finish() {
        let (_, _, runtime, _) = fixture();
        let get =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Get);
        let read =
            crate::jobs_tools::JobsTool::new(runtime.clone(), crate::jobs_tools::JobsKind::Read);
        let ack = crate::jobs_tools::JobsTool::new(runtime, crate::jobs_tools::JobsKind::Ack);
        assert_eq!(get.spec().parameters["properties"]["tail"]["maximum"], 1024);
        assert_eq!(
            read.result_ceiling_bytes(),
            aw_agent_core::tool::MAX_AGENT_TOOL_RESULT_BYTES
        );
        assert_eq!(
            get.result_ceiling_bytes(),
            aw_agent_core::tool::MAX_TOOL_RESULT_BYTES
        );
        get.validate(&json!({})).unwrap();
        get.validate(&json!({"tail":0})).unwrap();
        get.validate(&json!({"tail":1024})).unwrap();
        assert!(get.validate(&json!({"tail":1025})).is_err());
        assert!(get.validate(&json!({"tail":-1})).is_err());
        assert!(get.validate(&json!({"tail_bytes":512})).is_err());
        assert!(read.spec().parameters["properties"]["offset"]
            .get("minimum")
            .is_none());
        read.validate(&json!({"offset":-512})).unwrap();
        read.validate(&json!({"offset":0})).unwrap();
        assert!(read.validate(&json!({"offset":"-512"})).is_err());
        assert_eq!(ack.spec().parameters["required"], json!(["ref"]));
        ack.validate(&json!({"ref":"j:1"})).unwrap();
        ack.validate(&json!({"ref":"j:1","offset":0})).unwrap();
        assert!(ack.validate(&json!({"ref":"j:1","offset":-1})).is_err());
    }

    #[test]
    fn base64_output_fitter_checks_complete_page_before_continuation_overhead() {
        let page = aw_tools::filesystem::job_manager::OutputPage {
            offset: 0,
            bytes: b"x".to_vec(),
            next_offset: None,
            writer_finished: true,
            truncated: false,
            total_bytes: 1,
            retained_bytes: 1,
        };
        assert_eq!(
            JobControl::render_output_page(&page, 0, "base64", 4).unwrap(),
            "eA=="
        );
    }

    #[test]
    fn text_output_fitter_does_not_miss_complete_utf8_page_at_budget_boundary() {
        let mut bytes = vec![b'a'; 510];
        bytes.extend_from_slice("é".as_bytes());
        let page = aw_tools::filesystem::job_manager::OutputPage {
            offset: 0,
            bytes,
            next_offset: None,
            writer_finished: true,
            truncated: false,
            total_bytes: 512,
            retained_bytes: 512,
        };
        let rendered = JobControl::render_output_page(&page, 0, "text", 512).unwrap();
        assert_eq!(rendered.len(), 512, "{rendered:?}");
        assert!(!rendered.contains("more offset="), "{rendered:?}");
        assert!(rendered.ends_with('é'));
    }

    #[test]
    fn batch_and_control_schemas_remain_small_and_strict() {
        let (_root, _agent, runtime, _ctx) = fixture();
        let spec = Batch::new(runtime).spec();
        assert_eq!(spec.name, "batch");
        assert_eq!(
            spec.parameters,
            batch_parameters_with_background(
                aw_tools::filesystem::schema::Tool::GRAPH_NATIVE
                    .into_iter()
                    .map(aw_tools::filesystem::batch::NodeTool::Native)
                    .collect(),
                false,
            )
        );
        assert!(serde_json::to_vec(&spec).unwrap().len() < 2048);
        assert_eq!(job_list_parameters()["properties"]["limit"]["default"], 64);
        assert_eq!(job_id_parameters()["required"][0], "id");
    }
}
