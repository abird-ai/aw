//! Native reads in a resident Agent. Only the secured backend's bounded page
//! or binary window crosses the port, never a root, resolved name or grant.
use crate::{native_filesystem as native, LocalToolLimits};
use aw_agent_core::{
    resident::{EffectPort, WorkerBinding, WorkerImage, WorkerTool},
    Error, Result, Tool, ToolContext, ToolFuture, ToolOutput, ToolSpec,
};
use aw_tools::{
    filesystem::{
        direct::ReadWindow,
        discovery,
        schema::{PageSize, Tool as FsTool},
        Progress,
    },
    read::{Cursor, Page},
    search::{GrepPage, Incomplete},
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

const LS: &str = "aw.filesystem.ls.v1";
const FIND: &str = "aw.filesystem.find.v1";
const GREP: &str = "aw.filesystem.grep.v1";
const READ: &str = "aw.filesystem.read.v1";
const BREAD: &str = "aw.filesystem.bread.v1";

/// Only the knobs used by the canonical direct read parser and renderer.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadConfig {
    parallel_reads: bool,
    read_line_limit: usize,
    read_lines: usize,
    binary_read_bytes: usize,
    binary_encoded_read_bytes: usize,
    binary_default_window: usize,
    result_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<QueryConfig>,
}

// The owner alone consumes the scan, file, candidate and wall-time budgets.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryConfig {
    default: usize,
    max: usize,
    context_default: usize,
    context_max: usize,
}

pub(super) fn binding(tool: FsTool, limits: LocalToolLimits) -> Option<WorkerBinding> {
    let (implementation, page) = match tool {
        FsTool::Ls => (LS, Some(limits.pages.ls)),
        FsTool::Find => (FIND, Some(limits.pages.find)),
        FsTool::Grep => (GREP, Some(limits.pages.grep)),
        FsTool::Read => (READ, None),
        FsTool::Bread => (BREAD, None),
        _ => return None,
    };
    limits.validate_for_core_tools(&[tool], false, false).ok()?;
    let config = ReadConfig {
        parallel_reads: limits.schema.parallel_reads,
        read_line_limit: limits.schema.read_line_limit,
        read_lines: limits.pages.read_lines,
        binary_read_bytes: limits.schema.binary_read_bytes,
        binary_encoded_read_bytes: limits.schema.binary_encoded_read_bytes,
        binary_default_window: limits.binary_default_window,
        result_bytes: limits.native_result_bytes(tool),
        query: page.map(|page| QueryConfig {
            default: page.default,
            max: page.max,
            context_default: limits.schema.grep_context_default,
            context_max: limits.schema.grep_context_max,
        }),
    };
    Some(WorkerBinding {
        implementation: implementation.into(),
        config: serde_json::to_value(config).ok()?,
    })
}

pub struct NativeImage;

impl WorkerImage for NativeImage {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        let tool = match definition.implementation.as_str() {
            crate::question::WORKER => return crate::question::worker(definition, port),
            crate::events::WORKER => return crate::events::worker(definition, port),
            LS => FsTool::Ls,
            FIND => FsTool::Find,
            GREP => FsTool::Grep,
            READ => FsTool::Read,
            BREAD => FsTool::Bread,
            _ => return Err(Error::Denied("unsupported native worker implementation")),
        };
        let config = ReadConfig::deserialize(&definition.config)
            .map_err(|_| Error::Denied("invalid native worker configuration"))?;
        let mut limits = LocalToolLimits::default();
        limits.schema.parallel_reads = config.parallel_reads;
        limits.schema.read_line_limit = config.read_line_limit;
        limits.pages.read_lines = config.read_lines;
        limits.schema.binary_read_bytes = config.binary_read_bytes;
        limits.schema.binary_encoded_read_bytes = config.binary_encoded_read_bytes;
        limits.binary_default_window = config.binary_default_window;
        limits.result_bytes = config.result_bytes;
        let page = match tool {
            FsTool::Ls => Some(&mut limits.pages.ls),
            FsTool::Find => Some(&mut limits.pages.find),
            FsTool::Grep => Some(&mut limits.pages.grep),
            _ => None,
        };
        match (page, config.query) {
            (Some(page), Some(query)) => {
                *page = PageSize {
                    default: query.default,
                    max: query.max,
                };
                limits.schema.grep_context_default = query.context_default;
                limits.schema.grep_context_max = query.context_max;
                limits.grep_work.context_max = query.context_max;
            }
            (None, None) => {}
            _ => return Err(Error::Denied("native worker page configuration mismatch")),
        }
        limits.validate_for_core_tools(&[tool], false, false)?;
        // The guest checks the entire regenerated declaration and ceiling.
        Ok(Arc::new(NativeRead { tool, limits, port }))
    }
}

struct NativeRead {
    tool: FsTool,
    limits: LocalToolLimits,
    port: Arc<dyn EffectPort>,
}

impl Tool for NativeRead {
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
            let (plan, result_bytes) = prepared.read_plan()?;
            ctx.check_cancellation()?;
            let reply = self.port.call(&ctx.call_id, arguments)?;
            ctx.check_cancellation()?;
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
