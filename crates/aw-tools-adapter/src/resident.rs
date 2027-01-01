//! Installed native Tools. The worker owns request parsing and projection;
//! only the owner holds a root, route, read window or publication grant.
use crate::{native_filesystem as native, LocalToolLimits};
use aw_agent_core::{
    resident::{EffectPort, WorkerBinding, WorkerImage, WorkerTool},
    Error, Result, Tool, ToolContext, ToolFuture, ToolOutput, ToolSpec,
};
use aw_tools::{
    filesystem::{
        direct::ReadWindow,
        discovery,
        schema::{PageLimits, SchemaCaps, Tool as FsTool},
        Progress,
    },
    read::{Cursor, Page},
    search::{GrepPage, Incomplete},
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

const FILES: &str = "aw.filesystem.v2";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    schema: SchemaCaps,
    pages: PageLimits,
    binary_default_window: usize,
    result_bytes: usize,
    edit_text_bytes: usize,
    binary_decoded_bytes: usize,
}

pub(super) fn binding(tool: FsTool, limits: LocalToolLimits) -> Option<WorkerBinding> {
    limits.validate_for_core_tools(&[tool], false, false).ok()?;
    let config = FileConfig {
        schema: limits.schema,
        pages: limits.pages,
        binary_default_window: limits.binary_default_window,
        result_bytes: limits.native_result_bytes(tool),
        edit_text_bytes: limits.edit_text_bytes,
        binary_decoded_bytes: limits.binary_decoded_bytes,
    };
    Some(WorkerBinding {
        implementation: FILES.into(),
        config: serde_json::to_value(config).ok()?,
    })
}

pub(crate) fn receipt(output: ToolOutput) -> Result<Value> {
    serde_json::to_value(Receipt { output }).map_err(|_| INVALID_WINDOW)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    output: ToolOutput,
}

fn projected(reply: Value, ceiling: usize) -> Result<ToolOutput> {
    let Receipt { output } = serde_json::from_value(reply).map_err(|_| INVALID_WINDOW)?;
    output.validate_with_limit(ceiling)?;
    Ok(output)
}

const JOB: &str = "aw.job.v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Job {
    Process,
    Graph,
    Control(crate::jobs_tools::JobsKind, aw_tools::toolset::JobProfile),
}

impl Job {
    pub(super) fn binding(&self) -> Option<WorkerBinding> {
        Some(WorkerBinding {
            implementation: JOB.into(),
            config: serde_json::to_value(self).ok()?,
        })
    }

    fn install(definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        use aw_tools::OperationId;
        let job = Self::deserialize(&definition.config).map_err(|_| INVALID_JOB)?;
        let operation = OperationId::from_model_name(&definition.spec.name).ok_or(INVALID_JOB)?;
        let valid = match &job {
            Self::Process => matches!(
                operation,
                OperationId::Bash | OperationId::Pwsh | OperationId::Powershell
            ),
            Self::Graph => operation == OperationId::Batch,
            Self::Control(kind, profile) => {
                operation == crate::jobs_tools::metadata(*kind).0 && profile.limits().is_ok()
            }
        };
        if !valid || definition.spec.effect != crate::agent_effect(operation.effect()) {
            return Err(INVALID_JOB);
        }
        Ok(Arc::new(WorkerJob {
            job,
            spec: definition.spec.clone(),
            ceiling: definition.ceiling,
            port,
        }))
    }
}

const INVALID_JOB: Error = Error::Denied("invalid installed Job contract");

struct WorkerJob {
    job: Job,
    spec: ToolSpec,
    ceiling: usize,
    port: Arc<dyn EffectPort>,
}

impl WorkerJob {
    fn plan(&self, arguments: &Value) -> Result<Value> {
        use crate::{job_tools, jobs_tools::JobsTool};
        match self.job {
            Job::Process => {
                job_tools::background(arguments)?;
                job_tools::process_plan(&self.spec.name, arguments)
            }
            Job::Graph => {
                job_tools::background(arguments)?;
                job_tools::semantic_constructor_arguments(arguments)
            }
            Job::Control(kind, profile) => {
                let params = kind
                    .parse(arguments, JobsTool::limits(profile))
                    .map_err(Error::Denied)?;
                if let aw_control::job_contracts::JobParams::List {
                    reference, scope, ..
                } = params
                {
                    JobsTool::anchor(reference, scope)?;
                }
                Ok(arguments.clone())
            }
        }
    }
}

impl Tool for WorkerJob {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn result_ceiling_bytes(&self) -> usize {
        self.ceiling
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        self.plan(arguments).map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let plan = self.plan(arguments)?;
            ctx.check_cancellation()?;
            let value = self.port.request(&ctx.call_id, &plan).await?;
            projected(value, self.ceiling)
        })
    }
}

pub struct NativeImage;

impl WorkerImage for NativeImage {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        let tool = match definition.implementation.as_str() {
            crate::question::WORKER => return crate::question::worker(definition, port),
            crate::events::WORKER => return crate::events::worker(definition, port),
            JOB => return Job::install(definition, port),
            FILES => FsTool::from_name(&definition.spec.name).ok_or(INVALID_WINDOW)?,
            _ => return Err(Error::Denied("unsupported native worker implementation")),
        };
        let config = FileConfig::deserialize(&definition.config).map_err(|_| INVALID_WINDOW)?;
        let mut limits = LocalToolLimits {
            schema: config.schema,
            pages: config.pages,
            binary_default_window: config.binary_default_window,
            result_bytes: config.result_bytes,
            edit_text_bytes: config.edit_text_bytes,
            binary_decoded_bytes: config.binary_decoded_bytes,
            ..LocalToolLimits::default()
        };
        limits.grep_work.context_max = limits.schema.grep_context_max;
        limits.validate_for_core_tools(&[tool], false, false)?;
        // The guest checks the entire regenerated declaration and ceiling.
        Ok(Arc::new(NativeFile { tool, limits, port }))
    }
}

struct NativeFile {
    tool: FsTool,
    limits: LocalToolLimits,
    port: Arc<dyn EffectPort>,
}

impl Tool for NativeFile {
    fn spec(&self) -> ToolSpec {
        native::core_spec(self.tool, self.limits)
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        native::direct_request(self.tool, arguments, self.limits).map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let prepared =
                native::PreparedNativeRequest::new(self.tool, arguments, self.limits, &ctx)?;
            ctx.check_cancellation()?;
            let reply = self.port.request(&ctx.call_id, arguments).await?;
            ctx.check_cancellation()?;
            // Mutations return the secured publication receipt. A routed read
            // may also supply a completed page from another execution site.
            if reply.get("output").is_some() || ctx.effect == aw_agent_core::ToolEffect::Write {
                return projected(reply, self.result_ceiling_bytes());
            }
            let (plan, result_bytes) = prepared.read_plan()?;
            let window = match serde_json::from_value(reply).map_err(|_| INVALID_WINDOW)? {
                Window::Discovery(page) => ReadWindow::Discovery(page),
                Window::Grep(page) => ReadWindow::Grep(page),
                Window::Text {
                    data,
                    next,
                    io_fault,
                } => ReadWindow::Text(Page {
                    data,
                    next: next.map(|(line, byte)| Cursor { line, byte }),
                    io_fault,
                }),
                Window::Binary {
                    data,
                    total,
                    truncated,
                } => {
                    if data.len() > plan.window_bytes().div_ceil(3) * 4 {
                        return Err(INVALID_WINDOW);
                    }
                    ReadWindow::Binary {
                        bytes: BASE64.decode(data).map_err(|_| INVALID_WINDOW)?,
                        total,
                        truncated,
                    }
                }
                Window::Failure(reason) => {
                    if reason.len() > result_bytes.saturating_sub("fail ".len()) {
                        return Err(INVALID_WINDOW);
                    }
                    return Ok(ToolOutput::error(format!("fail {reason}")));
                }
            };
            native::project_output(plan.project(window), result_bytes, false)
        })
    }
}

const INVALID_WINDOW: Error = Error::Protocol("invalid native read window");

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum Window {
    Discovery(#[serde(with = "DiscoveryPage")] discovery::Page),
    Grep(#[serde(with = "SearchPage")] GrepPage),
    Text {
        data: String,
        next: Option<(usize, usize)>,
        io_fault: bool,
    },
    Binary {
        data: String,
        total: u64,
        truncated: bool,
    },
    Failure(String),
}

// Keep serialization at the port. Project the original typed coverage and
// cursor in the worker; never infer either from model-visible row text.
#[derive(Serialize, Deserialize)]
#[serde(remote = "discovery::Page", deny_unknown_fields)]
struct DiscoveryPage {
    content: String,
    truncated: bool,
    next_offset: Option<usize>,
    #[serde(with = "DiscoveryProgress")]
    progress: Progress,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Progress", deny_unknown_fields)]
struct DiscoveryProgress {
    directory_budget: bool,
    traversal_error: bool,
    ignore_rules: bool,
    unreadable_entries: bool,
    path_encoding: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "GrepPage", deny_unknown_fields)]
struct SearchPage {
    content: String,
    truncated: bool,
    next_offset: Option<usize>,
    #[serde(with = "SearchCoverage")]
    incomplete: Incomplete,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Incomplete", deny_unknown_fields)]
struct SearchCoverage {
    directory_budget: bool,
    content_budget: bool,
    candidate_budget: bool,
    traversal_error: bool,
    ignore_rules: bool,
    path_encoding: bool,
    unreadable_files: bool,
    oversize_files: bool,
}

/// The validated AW ceilings (96 KiB text, 64 KiB binary) fit a single
/// frame even with worst-case JSON escaping. No skipped prefix is exported.
pub(super) fn encode_window(result: Result<ReadWindow>) -> Result<Value> {
    let reply = match result {
        Ok(ReadWindow::Discovery(page)) => Window::Discovery(page),
        Ok(ReadWindow::Grep(page)) => Window::Grep(page),
        Ok(ReadWindow::Text(page)) => Window::Text {
            data: page.data,
            next: page.next.map(|cursor| (cursor.line, cursor.byte)),
            io_fault: page.io_fault,
        },
        Ok(ReadWindow::Binary {
            bytes,
            total,
            truncated,
        }) => Window::Binary {
            data: BASE64.encode(bytes),
            total,
            truncated,
        },
        Err(error) => Window::Failure(native::failure_reason(error, false)?.into()),
    };
    serde_json::to_value(reply).map_err(|_| INVALID_WINDOW)
}
