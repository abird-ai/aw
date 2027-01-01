//! Validated, immutable catalog configuration. No host authority, model,
//! transport, clock, scheduler or execution state lives here.
use crate::{
    filesystem::schema::{self, PageLimits, SchemaCaps, Tool},
    operation::OperationId,
    search::{GrepLimits, MAX_GREP_CONTEXT},
    ToolEffect,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Toolset-owned grep defaults and bounded search work.
#[derive(Clone, Copy, Debug)]
pub struct GrepProfile {
    pub default_context: usize,
    pub max_context: usize,
    pub limits: GrepLimits,
}
impl Default for GrepProfile {
    fn default() -> Self {
        Self {
            default_context: 0,
            max_context: MAX_GREP_CONTEXT,
            limits: GrepLimits::default(),
        }
    }
}

use crate::budget::RawPageBytes;

/// Limits for compact Job interfaces; a host may choose stricter defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobProfile {
    pub get_tail_default: usize,
    pub get_tail_max: usize,
    pub get_wait_max_ms: u64,
    pub read_page_default_bytes: usize,
    pub read_page_max_bytes: usize,
    pub read_wait_max_ms: u64,
    pub list_page_max: usize,
}
impl JobProfile {
    /// Wire maxima are narrower than some local Toolset profiles. Never silently clamp.
    #[cfg(feature = "job-wire")]
    pub fn limits(self) -> Result<aw_control::job_contracts::JobLimits, ToolsetError> {
        self.validate()?;
        let limits = aw_control::job_contracts::JobLimits {
            list_items: self.list_page_max,
            tail_bytes: self.get_tail_max,
            get_wait_ms: self.get_wait_max_ms,
            read_bytes: self.read_page_max_bytes,
            read_wait_ms: self.read_wait_max_ms,
        };
        limits
            .validate()
            .map_err(|_| ToolsetError::Invalid("Job profile exceeds wire limits"))?;
        Ok(limits)
    }

    #[cfg(feature = "job-wire")]
    pub fn finite(self) -> Result<aw_control::job_contracts::FiniteJobs, ToolsetError> {
        aw_control::job_contracts::FiniteJobs::new(self.limits()?)
            .map_err(|_| ToolsetError::Invalid("invalid finite Job limits"))
    }

    /// Raw output and tail defaults are disclosure sizes. Preserve the
    /// smaller default, including a host's explicit status-only tail.
    pub fn constrained_by(self, host: Self) -> Self {
        let get_tail_max = self.get_tail_max.min(host.get_tail_max);
        let read_page_max_bytes = self.read_page_max_bytes.min(host.read_page_max_bytes);
        Self {
            get_tail_default: self
                .get_tail_default
                .min(host.get_tail_default)
                .min(get_tail_max),
            get_tail_max,
            get_wait_max_ms: self.get_wait_max_ms.min(host.get_wait_max_ms),
            read_page_default_bytes: self
                .read_page_default_bytes
                .min(host.read_page_default_bytes)
                .min(read_page_max_bytes),
            read_page_max_bytes,
            read_wait_max_ms: self.read_wait_max_ms.min(host.read_wait_max_ms),
            list_page_max: self.list_page_max.min(host.list_page_max),
        }
    }

    pub fn validate(self) -> Result<Self, ToolsetError> {
        if self.get_tail_default > self.get_tail_max
            || self.get_tail_max > MAX_GET_TAIL_BYTES
            || self.get_wait_max_ms > MAX_JOB_WAIT_MS
            || self.read_page_default_bytes == 0
            || self.read_page_default_bytes > self.read_page_max_bytes
            || self.read_page_max_bytes > MAX_JOB_READ_PAGE_BYTES
            || self.read_wait_max_ms > MAX_JOB_WAIT_MS
            || self.list_page_max == 0
            || self.list_page_max > MAX_JOB_LIST_PAGE
        {
            return Err(ToolsetError::Invalid("invalid Job profile"));
        }
        Ok(self)
    }

    /// Narrow existing Job fields without adding capabilities. Use the
    /// returned profile for help text when a host schema is tighter.
    #[must_use]
    pub fn apply_to_schema(mut self, op: OperationId, parameters: &mut Value) -> Self {
        match op {
            OperationId::JobsGet => {
                if let Some(tail) = property(parameters, "tail") {
                    bind_page(tail, &mut self.get_tail_default, &mut self.get_tail_max);
                }
                if let Some(wait) = property(parameters, "wait_ms") {
                    self.get_wait_max_ms = cap(wait, "maximum", self.get_wait_max_ms);
                }
            }
            OperationId::JobsRead => {
                if let Some(limit) = property(parameters, "limit") {
                    bind_page(
                        limit,
                        &mut self.read_page_default_bytes,
                        &mut self.read_page_max_bytes,
                    );
                }
                if let Some(wait) = property(parameters, "wait_ms") {
                    self.read_wait_max_ms = cap(wait, "maximum", self.read_wait_max_ms);
                }
            }
            OperationId::JobsList => {
                if let Some(limit) = property(parameters, "limit") {
                    self.list_page_max = cap(limit, "maximum", self.list_page_max as u64) as usize;
                    if !matches!(limit.get("minimum").and_then(Value::as_u64), Some(1..)) {
                        limit.insert("minimum".into(), json!(1));
                    }
                }
            }
            _ => {}
        }
        self
    }

    /// Add the Job defaults and ceilings that affect this operation.
    pub fn description(self, op: OperationId, base: &str) -> String {
        match op {
            OperationId::JobsGet => format!(
                "{base} Process tail defaults to {} raw bytes combined across stdout/stderr (maximum {}, tail=0 disables it).",
                self.get_tail_default, self.get_tail_max
            ),
            OperationId::JobsRead => format!(
                "{base} Pages default to {} raw bytes (maximum {}); signed retained-byte offsets use -N for an immediate end snapshot; wait_ms=0 is nonblocking.",
                self.read_page_default_bytes, self.read_page_max_bytes
            ),
            _ => base.to_owned(),
        }
    }

    /// Resolve a raw retained-page request independently from any serialized
    /// result/envelope ceiling.
    pub fn resolve_read_page(self, requested: Option<usize>) -> Result<RawPageBytes, ToolsetError> {
        let bytes = requested.unwrap_or(self.read_page_default_bytes);
        if bytes == 0 || bytes > self.read_page_max_bytes {
            return Err(ToolsetError::Invalid("invalid Job raw page size"));
        }
        RawPageBytes::new(bytes).ok_or(ToolsetError::Invalid("invalid Job raw page size"))
    }
}

impl Default for JobProfile {
    fn default() -> Self {
        Self {
            get_tail_default: 512,
            get_tail_max: 1024,
            get_wait_max_ms: 30_000,
            read_page_default_bytes: 256 * 1024,
            read_page_max_bytes: 256 * 1024,
            read_wait_max_ms: 30_000,
            list_page_max: 256,
        }
    }
}
pub const MAX_GET_TAIL_BYTES: usize = 64 * 1024;
pub const MAX_JOB_READ_PAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_JOB_WAIT_MS: u64 = 300_000;
pub const MAX_JOB_LIST_PAGE: usize = 256;

pub use crate::receipt_policy::{ReceiptCategory, ReceiptMetadata, ReceiptProfile, ReceiptScope};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolsetError {
    Invalid(&'static str),
    MissingTimestamp,
    ResultLimit,
}

impl std::fmt::Display for ToolsetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::MissingTimestamp => f.write_str("timestamped receipt requires host timestamp"),
            Self::ResultLimit => f.write_str("compact receipt exceeds configured result budget"),
        }
    }
}
impl std::error::Error for ToolsetError {}

/// Metadata-only per-operation overrides. Never changes tool names,
/// effects, schema shapes, execution or authority.
#[derive(Clone, Debug, Default)]
pub struct ToolText {
    title: Option<String>,
    description: Option<String>,
    suffixes: Vec<String>,
    arguments: BTreeMap<String, String>,
}
impl ToolText {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = Some(text.into());
        self
    }
    /// Replace the canonical top-level prose; suffix is preferable when only
    /// adding a host-specific hint.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
    pub fn description_suffix(mut self, text: impl Into<String>) -> Self {
        self.suffixes.push(text.into());
        self
    }
    /// Root argument name or a JSON Pointer to a nested schema *property*
    /// object (not the description leaf). Missing fields fail closed.
    pub fn argument(mut self, path: impl Into<String>, text: impl Into<String>) -> Self {
        self.arguments.insert(path.into(), text.into());
        self
    }
    fn merge(&mut self, other: Self) {
        if other.title.is_some() {
            self.title = other.title;
        }
        if other.description.is_some() {
            self.description = other.description;
        }
        self.suffixes.extend(other.suffixes);
        self.arguments.extend(other.arguments);
    }
    fn uses_limits(&self) -> bool {
        self.title
            .iter()
            .chain(&self.description)
            .chain(&self.suffixes)
            .chain(self.arguments.values())
            .any(|value| value.contains("${"))
    }
    fn compile(&mut self, schema: SchemaCaps, jobs: JobProfile) -> Result<(), ToolsetError> {
        if let Some(title) = self.title.as_mut() {
            expand_text(title, schema, jobs)?;
            validate_text(title, 128)?;
        }
        if let Some(description) = self.description.as_mut() {
            expand_text(description, schema, jobs)?;
            validate_text(description, 4096)?;
        }
        for suffix in &mut self.suffixes {
            expand_text(suffix, schema, jobs)?;
            validate_text(suffix, 2048)?;
        }
        for (path, description) in &mut self.arguments {
            if path.is_empty() || path.len() > 512 || path.chars().any(char::is_control) {
                return Err(ToolsetError::Invalid("invalid argument description path"));
            }
            expand_text(description, schema, jobs)?;
            validate_text(description, 2048)?;
        }
        let text_bytes = self.title.as_ref().map_or(0, String::len)
            + self.description.as_ref().map_or(0, String::len)
            + self.suffixes.iter().map(String::len).sum::<usize>()
            + self
                .arguments
                .iter()
                .map(|(key, value)| key.len() + value.len())
                .sum::<usize>();
        if self.suffixes.len() > 16 || self.arguments.len() > 128 || text_bytes > 16 * 1024 {
            return Err(ToolsetError::Invalid(
                "tool metadata exceeds bounded catalog limits",
            ));
        }
        Ok(())
    }
}

fn validate_text(text: &str, max: usize) -> Result<(), ToolsetError> {
    if text.trim().is_empty() || text.len() > max || text.chars().any(char::is_control) {
        return Err(ToolsetError::Invalid(
            "tool metadata must be nonempty, bounded and single-line",
        ));
    }
    Ok(())
}

/// Resolve only known, typed configuration variables. No arbitrary templating
/// callbacks or independent profile values are retained.
fn expand_text(
    input: &mut String,
    schema: SchemaCaps,
    jobs: JobProfile,
) -> Result<(), ToolsetError> {
    if !input.contains("${") {
        return Ok(());
    }
    let vars = [
        ("${grep.max_context}", schema.grep_context_max.to_string()),
        (
            "${grep.default_context}",
            schema.grep_context_default.to_string(),
        ),
        (
            "${jobs.get_tail_default}",
            jobs.get_tail_default.to_string(),
        ),
        ("${jobs.get_tail_max}", jobs.get_tail_max.to_string()),
        ("${jobs.get_wait_max_ms}", jobs.get_wait_max_ms.to_string()),
        (
            "${jobs.read_page_default_bytes}",
            jobs.read_page_default_bytes.to_string(),
        ),
        (
            "${jobs.read_page_max_bytes}",
            jobs.read_page_max_bytes.to_string(),
        ),
        (
            "${jobs.read_wait_max_ms}",
            jobs.read_wait_max_ms.to_string(),
        ),
        ("${jobs.list_page_max}", jobs.list_page_max.to_string()),
    ];
    for (token, value) in vars {
        if input.contains(token) {
            *input = input.replace(token, &value);
        }
    }
    if input.contains("${") {
        return Err(ToolsetError::Invalid("unknown tool description variable"));
    }
    Ok(())
}

fn argument_pointer(path: &str) -> String {
    if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/properties/{}", path.replace('~', "~0").replace('/', "~1"))
    }
}
fn argument_property<'a>(
    parameters: &'a mut Value,
    path: &str,
) -> Result<&'a mut Map<String, Value>, ToolsetError> {
    let pointer = argument_pointer(path);
    if !pointer.starts_with("/properties/") {
        return Err(ToolsetError::Invalid(
            "argument path must point to a property",
        ));
    }
    let value = parameters
        .pointer_mut(&pointer)
        .and_then(Value::as_object_mut)
        .ok_or(ToolsetError::Invalid(
            "unknown tool argument description target",
        ))?;
    if !value.contains_key("type")
        && !value.contains_key("oneOf")
        && !value.contains_key("$ref")
        && !value.contains_key("const")
        && !value.contains_key("allOf")
    {
        return Err(ToolsetError::Invalid(
            "argument description target is not a schema property",
        ));
    }
    Ok(value)
}
fn apply_text_to_descriptor(
    text: &ToolText,
    title: &mut String,
    description: &mut String,
    parameters: &mut Value,
) -> Result<(), ToolsetError> {
    if let Some(value) = &text.title {
        title.clone_from(value);
    }
    if let Some(value) = &text.description {
        description.clone_from(value);
    }
    for suffix in &text.suffixes {
        if !description.is_empty() {
            description.push(' ');
        }
        description.push_str(suffix);
    }
    for (path, doc) in &text.arguments {
        argument_property(parameters, path)?
            .insert("description".into(), Value::String(doc.clone()));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Descriptor {
    pub name: &'static str,
    pub title: String,
    pub description: String,
    pub parameters: Value,
    pub effect: ToolEffect,
}

impl Descriptor {
    /// Check the final, host-narrowed catalog, not an intermediate schema.
    pub fn validate_advertised(&self) -> Result<(), ToolsetError> {
        fn doc(s: &str) -> Result<(), ToolsetError> {
            validate_text(s, 4096)?;
            if s.contains("${") {
                return Err(ToolsetError::Invalid("unexpanded tool metadata"));
            }
            Ok(())
        }
        fn visit(root: &Value, v: &Value, depth: u8, tuple_args: bool) -> Result<(), ToolsetError> {
            if depth > 24 {
                return Err(ToolsetError::Invalid("too deep or recursive schema"));
            }
            if let Some(path) = v.get("$ref") {
                let target = path
                    .as_str()
                    .and_then(|s| s.strip_prefix('#'))
                    .filter(|p| p.starts_with("/$defs/") || p.starts_with("/definitions/"))
                    .and_then(|p| root.pointer(p))
                    .ok_or(ToolsetError::Invalid("invalid schema reference"))?;
                visit(root, target, depth + 1, false)?;
            }
            let object = v["type"] == "object"
                || v.get("properties").is_some()
                || v["type"]
                    .as_array()
                    .is_some_and(|types| types.iter().any(|t| t == "object"));
            if object && !tuple_args && v["additionalProperties"] != false {
                return Err(ToolsetError::Invalid("open tool argument object"));
            }
            if let Some(props) = v.get("properties").and_then(Value::as_object) {
                for field in props.values() {
                    doc(field["description"].as_str().unwrap_or_default())?;
                    visit(root, field, depth + 1, false)?;
                }
            }
            if let Some(items) = v.get("items") {
                visit(root, items, depth + 1, false)?;
            }
            for key in ["oneOf", "allOf", "anyOf", "prefixItems"] {
                if let Some(alts) = v[key].as_array() {
                    for (i, alt) in alts.iter().enumerate() {
                        let args = key == "prefixItems"
                            && i == 1
                            && std::ptr::eq(v, &root["properties"]["ops"]["items"]);
                        visit(root, alt, depth + 1, args)?;
                    }
                }
            }
            Ok(())
        }
        doc(&self.title)?;
        doc(&self.description)?;
        if self.parameters["type"] != "object" || !self.parameters["properties"].is_object() {
            return Err(ToolsetError::Invalid("expected tool parameter object"));
        }
        visit(&self.parameters, &self.parameters, 0, false)
    }
}

#[derive(Clone, Debug)]
struct CompiledText {
    resolved: ToolText,
    // Only variable-bearing overrides need their source at host registration.
    template: Option<Box<ToolText>>,
}

#[derive(Clone, Debug)]
pub struct Toolset {
    schema: SchemaCaps,
    pages: PageLimits,
    grep: GrepProfile,
    jobs: JobProfile,
    receipts: ReceiptProfile,
    enabled: Vec<Tool>,
    texts: BTreeMap<OperationId, CompiledText>,
}
#[derive(Clone, Debug)]
pub struct ToolsetBuilder {
    schema: SchemaCaps,
    pages: PageLimits,
    grep: Option<GrepProfile>,
    jobs: JobProfile,
    receipts: ReceiptProfile,
    enabled: Vec<Tool>,
    texts: BTreeMap<OperationId, ToolText>,
}
impl Default for ToolsetBuilder {
    fn default() -> Self {
        Self {
            schema: SchemaCaps::default(),
            pages: PageLimits::default(),
            grep: None,
            jobs: JobProfile::default(),
            receipts: ReceiptProfile::default(),
            enabled: Tool::ALL.to_vec(),
            texts: BTreeMap::new(),
        }
    }
}
impl ToolsetBuilder {
    /// Configured schema ceilings. Grep defaults may be overridden separately.
    pub fn filesystem(mut self, caps: SchemaCaps) -> Self {
        self.schema = caps;
        self
    }
    pub fn pages(mut self, pages: PageLimits) -> Self {
        self.pages = pages;
        self
    }
    pub fn grep(mut self, profile: GrepProfile) -> Self {
        self.grep = Some(profile);
        self
    }
    pub fn jobs(mut self, profile: JobProfile) -> Self {
        self.jobs = profile;
        self
    }
    pub fn receipts(mut self, profile: ReceiptProfile) -> Self {
        self.receipts = profile;
        self
    }
    /// Extend or replace the text of one canonical operation. Repeated calls
    /// merge; the most recent title/description/argument wins, hints append.
    pub fn tool_text(mut self, op: OperationId, text: ToolText) -> Self {
        self.texts.entry(op).or_default().merge(text);
        self
    }
    /// Select *available definitions*, not grants. Empty is a valid catalog.
    pub fn only(mut self, tools: impl IntoIterator<Item = Tool>) -> Self {
        self.enabled = tools.into_iter().collect();
        self
    }
    pub fn build(self) -> Result<Toolset, ToolsetError> {
        let mut schema = self.schema;
        let mut grep = self.grep.unwrap_or_else(|| GrepProfile {
            default_context: schema.grep_context_default,
            max_context: schema.grep_context_max,
            ..GrepProfile::default()
        });
        if grep.max_context > MAX_GREP_CONTEXT || grep.default_context > grep.max_context {
            return Err(ToolsetError::Invalid("invalid grep context profile"));
        }
        grep.max_context = grep
            .max_context
            .min(schema.grep_context_max)
            .min(grep.limits.context_max);
        grep.default_context = grep.default_context.min(grep.max_context);
        grep.limits.context_max = grep.max_context;
        schema.grep_context_default = grep.default_context;
        schema.grep_context_max = grep.max_context;
        self.jobs.validate()?;
        if self
            .receipts
            .checkpoint_minutes
            .is_some_and(|min| min == 0 || min > 240)
            || (self.receipts.checkpoint_minutes.is_some() && !self.receipts.unix_ts)
            || (self.receipts.checkpoint_minutes.is_some() && self.receipts.scope.is_empty())
        {
            return Err(ToolsetError::Invalid(
                "turn guidance requires a timestamped receipt",
            ));
        }
        let mut enabled = Vec::with_capacity(self.enabled.len());
        for tool in self.enabled {
            if enabled.contains(&tool) {
                return Err(ToolsetError::Invalid("duplicate tool"));
            }
            schema.validate_for(tool).map_err(ToolsetError::Invalid)?;
            self.pages
                .validate_for(tool)
                .map_err(ToolsetError::Invalid)?;
            enabled.push(tool);
        }
        // Bound work without requiring an enabled grep tool.
        if !grep.limits.has_work_budget() {
            return Err(ToolsetError::Invalid("invalid grep work limits"));
        }
        if grep.limits.output_bytes < crate::search::GrepMode::Content.min_render_bytes() {
            return Err(ToolsetError::Invalid("invalid grep result ceiling"));
        }
        let mut texts = BTreeMap::new();
        for (op, mut text) in self.texts {
            let template = text.uses_limits().then(|| Box::new(text.clone()));
            text.compile(schema, self.jobs)?;
            if let OperationId::Fs(tool) = op {
                let mut parameters = schema::spec_with_pages(tool, schema, self.pages).parameters;
                for path in text.arguments.keys() {
                    let _ = argument_property(&mut parameters, path)?;
                }
            }
            texts.insert(
                op,
                CompiledText {
                    resolved: text,
                    template,
                },
            );
        }
        Ok(Toolset {
            schema,
            pages: self.pages,
            grep,
            jobs: self.jobs,
            receipts: self.receipts,
            enabled,
            texts,
        })
    }
}

impl Toolset {
    pub fn builder() -> ToolsetBuilder {
        ToolsetBuilder::default()
    }
    pub fn schema_caps(&self) -> SchemaCaps {
        self.schema
    }
    pub fn page_limits(&self) -> PageLimits {
        self.pages
    }
    pub fn grep_profile(&self) -> GrepProfile {
        self.grep
    }
    pub fn jobs_profile(&self) -> JobProfile {
        self.jobs
    }
    pub fn receipt_profile(&self) -> ReceiptProfile {
        self.receipts
    }
    pub fn tools(&self) -> &[Tool] {
        &self.enabled
    }
    pub fn grep_limits(&self) -> GrepLimits {
        self.grep.limits
    }
    pub fn has_text_override(&self, op: OperationId) -> bool {
        self.texts.contains_key(&op)
    }
    /// One metadata overlay shared by model/SDK adapters. Only the original
    /// description and documented parameter text can change; names/effects/
    /// shapes/limits are never touched.
    pub fn override_descriptions(
        &self,
        op: OperationId,
        title: &mut String,
        description: &mut String,
        parameters: &mut Value,
    ) -> Result<(), ToolsetError> {
        self.override_descriptions_with_limits(
            op,
            title,
            description,
            parameters,
            self.schema,
            self.jobs,
        )
    }

    /// Resolve custom text once against the limits of the actual registration.
    /// No substitution is performed on already rendered prose.
    pub fn override_descriptions_with_limits(
        &self,
        op: OperationId,
        title: &mut String,
        description: &mut String,
        parameters: &mut Value,
        schema: SchemaCaps,
        jobs: JobProfile,
    ) -> Result<(), ToolsetError> {
        let Some(text) = self.texts.get(&op) else {
            return Ok(());
        };
        let mut rebound;
        let resolved = match &text.template {
            Some(template) if schema != self.schema || jobs != self.jobs => {
                rebound = template.as_ref().clone();
                rebound.compile(schema, jobs)?;
                &rebound
            }
            _ => &text.resolved,
        };
        apply_text_to_descriptor(resolved, title, description, parameters)
    }

    fn append_receipt_description(&self, operation: OperationId, description: &mut String) {
        if self.receipts.timestamps(operation) {
            description.push_str(
                " Results include receipt ts (UTC Unix seconds) when the host supplies it.",
            );
        }
    }

    #[cfg(feature = "rw")]
    pub fn parse_filesystem(
        &self,
        tool: Tool,
        arguments: &Value,
        mut limits: crate::filesystem::request::Limits,
    ) -> Result<crate::filesystem::request::Request, crate::filesystem::request::Error> {
        if !self.enabled.contains(&tool) {
            return Err(crate::filesystem::request::Error::Invalid(
                "tool is disabled",
            ));
        }
        limits.schema = self.schema.constrained_by(limits.schema);
        crate::filesystem::request::parse_with_pages(tool, arguments, limits, self.pages)
    }
    /// Canonical filesystem metadata from the same limits the request parser
    /// and secured executor accept. Never grants filesystem authority.
    pub fn filesystem_descriptor(&self, tool: Tool) -> Option<Descriptor> {
        self.enabled.contains(&tool).then(|| {
            let mut descriptor =
                Self::describe_filesystem_with_pages(tool, self.schema, self.pages);
            self.override_descriptions(
                OperationId::Fs(tool),
                &mut descriptor.title,
                &mut descriptor.description,
                &mut descriptor.parameters,
            )
            .expect("filesystem field overrides were validated at build");
            self.append_receipt_description(OperationId::Fs(tool), &mut descriptor.description);
            descriptor
        })
    }

    /// Metadata-only projection; tools not enabled yet can be described before
    /// host admission. Actual registration MUST validate the selected tool.
    pub fn describe_filesystem(tool: Tool, caps: SchemaCaps) -> Descriptor {
        Self::describe_filesystem_with_pages(tool, caps, PageLimits::default())
    }

    pub fn describe_filesystem_with_pages(
        tool: Tool,
        caps: SchemaCaps,
        pages: PageLimits,
    ) -> Descriptor {
        let schema = schema::spec_with_pages(tool, caps, pages);
        let mut parameters = schema.parameters;
        describe_properties(&mut parameters, tool, caps);
        let description = match tool {
            Tool::Grep => format!(
                "Search an exact file or recursive directory, by pattern/glob; context/before/after at most {} lines per side. mode=content/files/count; bounded paged output.",
                caps.grep_context_max,
            ),
            _ => schema.description,
        };
        let op = OperationId::Fs(tool);
        Descriptor {
            name: schema.name,
            title: operation_title(op).to_owned(),
            description,
            parameters,
            effect: op.effect(),
        }
    }
    /// Original host-owned schema for a non-filesystem operation is preserved.
    /// The factory supplies canonical titles, truthful config-dependent text,
    /// and tight advertised common limits, never a new host authority layer.
    pub fn describe_operation(
        &self,
        op: OperationId,
        mut parameters: Value,
        host_description: &str,
    ) -> Result<Descriptor, ToolsetError> {
        if let OperationId::Fs(tool) = op {
            return self
                .filesystem_descriptor(tool)
                .ok_or(ToolsetError::Invalid("filesystem tool is disabled"));
        }
        if !parameters.is_object() {
            return Err(ToolsetError::Invalid("tool parameters must be an object"));
        }
        let jobs = self.jobs.apply_to_schema(op, &mut parameters).validate()?;
        if let Some(props) = parameters
            .get_mut("properties")
            .and_then(Value::as_object_mut)
        {
            for (key, value) in props {
                if value.get("description").is_some() {
                    continue;
                }
                let help = match (op, key.as_str()) {
                    (_, "command") => "Shell script to run, not an argv array.",
                    (_, "stdin") => "Text to send to standard input.",
                    (_, "dir") => "Working directory within the allowed roots.",
                    (_, "timeout_secs") => {
                        "Hard execution deadline in seconds; background does not extend it."
                    }
                    (_, "max_output_bytes") => "Maximum bytes per stream in the immediate result.",
                    (_, "interactive") => "Keep stdin open for jobs_send; requires background.",
                    (_, "writes") => {
                        "Expected write paths for scheduling only; never grants access."
                    }
                    (_, "parallel") => "Allow concurrent scheduling with disjoint writes.",
                    (_, "background") => "Return the same Job immediately instead of waiting.",
                    (_, "wake") => "Events to deliver from this Job and their delivery modes.",
                    (_, "ref") => {
                        "Opaque j:<handle> or a selected Graph node j:<handle>/n:<index>."
                    }
                    (_, "cursor") => "Opaque continuation from the previous list.",
                    (_, "view") => "Select stdout, stderr or result.",
                    (_, "tail") => "Combined raw preview bytes; zero disables preview.",
                    (_, "wait_ms") => "Maximum wait in milliseconds; zero returns immediately.",
                    (OperationId::JobsGet, "rev") => {
                        "Last observed Job revision; not proof of settlement."
                    }
                    (_, "rev") => "Act only on this Job revision.",
                    (OperationId::JobsRead, "offset") => {
                        "Absolute raw byte offset, or -N for an immediate tail snapshot."
                    }
                    (OperationId::JobsAck, "offset") => {
                        "Acknowledge a delivered prefix; omit to finish and discard unread output."
                    }
                    (OperationId::JobsRead, "limit") => {
                        "Maximum raw bytes in this page before encoding."
                    }
                    (_, "limit") => "Maximum Jobs per page.",
                    (_, "encoding") => "Text (lossy UTF-8) or lossless base64.",
                    (_, "mode") => "Input delivery mode.",
                    (_, "input") => "Send text or close standard input.",
                    _ => continue,
                };
                value["description"] = help.into();
            }
        }
        let mut descriptor = Descriptor {
            name: op.model_name(),
            title: operation_title(op).to_owned(),
            description: jobs.description(op, host_description),
            parameters,
            effect: op.effect(),
        };
        self.override_descriptions_with_limits(
            op,
            &mut descriptor.title,
            &mut descriptor.description,
            &mut descriptor.parameters,
            self.schema,
            jobs,
        )?;
        if descriptor.description.trim().is_empty() {
            return Err(ToolsetError::Invalid("tool description is empty"));
        }
        self.append_receipt_description(op, &mut descriptor.description);
        Ok(descriptor)
    }
    /// Host can pass these instructions to its model. No timer is scheduled.
    pub fn model_instructions(&self) -> Option<String> {
        let minutes = self.receipts.checkpoint_minutes?;
        Some(format!(
            "Selected tool receipts include ts=UTC Unix seconds. Use the first ts in a user turn as its anchor; aim to checkpoint after about {minutes} minutes at a coherent boundary, recording what is done and pending. This is advisory, not an execution timeout."
        ))
    }
    pub fn receipt_metadata(
        &self,
        operation: OperationId,
        now_unix: Option<u64>,
    ) -> Result<Option<ReceiptMetadata>, ToolsetError> {
        if !self.receipts.timestamps(operation) {
            return Ok(None);
        }
        Ok(Some(ReceiptMetadata {
            ts: now_unix.ok_or(ToolsetError::MissingTimestamp)?,
        }))
    }
    /// Render a *typed* factual receipt, never arbitrary raw tool output.
    /// The host supplies UTC epoch seconds; the factory has no clock.
    pub fn render_receipt(
        &self,
        operation: OperationId,
        receipt: crate::receipt::Receipt<'_>,
        now_unix: Option<u64>,
        budget: usize,
    ) -> Result<String, ToolsetError> {
        let footer = self
            .receipt_metadata(operation, now_unix)?
            .map(|metadata| format!("ts={}", metadata.ts));
        let reserved = footer.as_ref().map_or(0, |value| value.len() + 1);
        let body_budget = budget
            .checked_sub(reserved)
            .ok_or(ToolsetError::ResultLimit)?;
        let mut content = crate::receipt::render_plain(receipt, body_budget)?;
        if let Some(footer) = footer {
            content.push('\n');
            content.push_str(&footer);
        }
        Ok(content)
    }
}

fn property<'a>(parameters: &'a mut Value, name: &str) -> Option<&'a mut Map<String, Value>> {
    parameters
        .get_mut("properties")?
        .get_mut(name)?
        .as_object_mut()
}

fn cap(field: &mut Map<String, Value>, key: &str, ceiling: u64) -> u64 {
    if let Some(value) = field
        .get(key)
        .and_then(Value::as_u64)
        .filter(|&n| n <= ceiling)
    {
        return value;
    }
    field.insert(key.into(), Value::from(ceiling));
    ceiling
}

fn bind_page(field: &mut Map<String, Value>, default: &mut usize, max: &mut usize) {
    *max = cap(field, "maximum", *max as u64) as usize;
    *default = cap(field, "default", (*default).min(*max) as u64) as usize;
}

pub const fn operation_title(op: OperationId) -> &'static str {
    match op {
        OperationId::Fs(Tool::Ls) => "List directory",
        OperationId::Fs(Tool::Find) => "Find paths",
        OperationId::Fs(Tool::Grep) => "Search file content",
        OperationId::Fs(Tool::Read) => "Read text",
        OperationId::Fs(Tool::Write) => "Write text",
        OperationId::Fs(Tool::Edit) => "Edit text",
        OperationId::Fs(Tool::Patch) => "Apply patch",
        OperationId::Fs(Tool::Copy) => "Copy path",
        OperationId::Fs(Tool::Move) => "Move path",
        OperationId::Fs(Tool::Remove) => "Remove path",
        OperationId::Fs(Tool::Bread) => "Read binary",
        OperationId::Fs(Tool::Bwrite) => "Write binary",
        OperationId::Fs(Tool::Bedit) => "Edit binary",
        OperationId::Bash => "Run Bash",
        OperationId::Pwsh | OperationId::Powershell => "Run PowerShell",
        OperationId::Batch => "Run tool Graph",
        OperationId::Agent => "Start Agent",
        OperationId::JobsList => "List Jobs",
        OperationId::JobsGet => "Get Job status",
        OperationId::JobsRead => "Read Job output",
        OperationId::JobsAck => "Release Job output",
        OperationId::JobsSend => "Send Job input",
        OperationId::JobsCancel => "Cancel Job",
        OperationId::EventsSubscribe => "Subscribe to Events",
        OperationId::EventsPublish => "Publish an Event",
    }
}

// Descriptions derive from the existing canonical field inventory, not a
// second input schema/decoder. Recursion covers nested edits and $defs ranges.
fn describe_properties(value: &mut Value, tool: Tool, caps: SchemaCaps) {
    match value {
        Value::Object(map) => {
            if let Some(properties) = map.get_mut("properties").and_then(Value::as_object_mut) {
                for (name, property) in properties {
                    if property.get("description").is_none() {
                        let doc = property_description(tool, name, caps);
                        if let Some(property) = property.as_object_mut() {
                            property.insert("description".into(), Value::String(doc));
                        }
                    }
                }
            }
            for child in map.values_mut() {
                describe_properties(child, tool, caps);
            }
        }
        Value::Array(items) => {
            for item in items {
                describe_properties(item, tool, caps);
            }
        }
        _ => {}
    }
}

fn property_description(tool: Tool, name: &str, caps: SchemaCaps) -> String {
    match (tool, name) {
        (Tool::Grep, "pattern") => format!("Regular expression or literal text; at most {} UTF-8 bytes.",crate::search::MAX_GREP_PATTERN),
        (Tool::Grep, "context") => format!("Default context for both sides, 0..={}; each explicit side overrides it.", caps.grep_context_max),
        (Tool::Grep, "before" | "after") => format!("Context lines on this side, 0..={}; overrides symmetric context.", caps.grep_context_max),
        (Tool::Grep, "mode") => "content=matching lines, files=matching paths, count=per-file hit counts.".into(),
        (Tool::Read, "line") => "Starting 1-based line number (default 1).".into(),
        (Tool::Read, "lines") => format!("Maximum lines to read, at most {}.", caps.read_line_limit),
        (Tool::Read, "byte") => "Exact byte continuation within the first selected line.".into(),
        (Tool::Bread, "format") => "mcp complete typed media, or bounded base64/hex byte windows.".into(),
        (Tool::Bread, "limit") => format!("Raw bytes; at most {} for media or {} for encoded windows.",caps.binary_read_bytes,caps.binary_encoded_read_bytes),
        (Tool::Write, "content") => format!("File contents, at most {} UTF-8 bytes.", caps.text_write_bytes),
        (Tool::Patch, "patch") => format!("Add or update patch, at most {} UTF-8 bytes.",caps.patch_bytes),
        (Tool::Bwrite|Tool::Bedit,"data") => format!("Encoded payload, at most {} bytes.",caps.binary_data_bytes),
        (Tool::Bedit|Tool::Bread,"offset") => "Absolute zero-based byte offset.".into(),
        (Tool::Edit | Tool::Bedit, "edits") => "Bounded exact, original-relative replacement coordinates; no implicit best-effort writes.".into(),
        (Tool::Copy | Tool::Move, "from") => "Exact source path, subject to current host authority.".into(),
        (Tool::Copy | Tool::Move, "to") => "Exact destination path; never silently overwrite an existing entry.".into(),
        (Tool::Remove, "paths") => "Exact paths, no glob expansion; all are preflighted before mutation.".into(),
        (Tool::Remove, "recursive") => "Allow removing non-empty directories.".into(),
        (_, "path") => "File or directory relative to the host's authorized root.".into(),
        (_, "glob" | "regex") => "Optional pathname or content discovery filter.".into(),
        (_, "depth") => "Maximum directory traversal depth.".into(),
        (_, "offset") => "Absolute continuation or entry offset in this operation's units.".into(),
        (_, "limit") => "Maximum results or records; capped by the advertised schema.".into(),
        (_, "meta") => "Optional metadata columns; defaults to compact kind/path.".into(),
        (_, "sort") => "Result ordering, deterministic within a page.".into(),
        (_, "kind") => "Entry kind selector.".into(),
        (_, "before" | "after") => "ISO-8601 timestamp bound.".into(),
        (_, "hidden") => "Include normally hidden entries when permitted.".into(),
        (_, "gitignore") => "Apply .gitignore rules during discovery.".into(),
        (_, "literal") => "Match literal text instead of a regular expression.".into(),
        (_, "ignore_case") => "Match without case sensitivity.".into(),
        (_, "numbered") => "Prefix content lines with line numbers.".into(),
        (_, "parallel") => "Host scheduling hint; never changes access grants.".into(),
        (_, "btime" | "ctime" | "mtime") => "Filter entries by creation/change/modification time.".into(),
        (_, "encoding") => "Base64 or hex for byte input/output.".into(),
        (_, "sha256") => "Optional exact original-content hash precondition.".into(),
        (_, "length") => "Byte count covered by this replacement.".into(),
        _ => "Operation-specific bounded input; unknown fields are rejected.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::schema::Tool;

    #[test]
    fn raw_job_page_resolution_is_independent_of_serialized_envelopes() {
        let profile = JobProfile {
            read_page_default_bytes: 1,
            read_page_max_bytes: 4,
            ..Default::default()
        };
        assert_eq!(profile.resolve_read_page(None).unwrap().get(), 1);
        assert_eq!(profile.resolve_read_page(Some(4)).unwrap().get(), 4);
        assert!(profile.resolve_read_page(Some(0)).is_err());
        assert!(profile.resolve_read_page(Some(5)).is_err());
    }

    #[test]
    fn configured_profiles_drive_catalog_defaults_and_limits() {
        let compact = Toolset::builder()
            .grep(GrepProfile {
                default_context: 2,
                max_context: 8,
                ..Default::default()
            })
            .jobs(JobProfile {
                get_tail_default: 256,
                get_tail_max: 800,
                ..Default::default()
            })
            .only([Tool::Grep, Tool::Read])
            .build()
            .unwrap();
        assert_eq!(compact.tools(), &[Tool::Grep, Tool::Read]);
        assert!(compact.filesystem_descriptor(Tool::Edit).is_none());
        let grep = compact.filesystem_descriptor(Tool::Grep).unwrap();
        assert_eq!(grep.title, "Search file content");
        assert_eq!(grep.parameters["properties"]["context"]["default"], 2);
        assert_eq!(grep.parameters["properties"]["before"]["maximum"], 8);
        assert!(grep.description.contains("8 lines"));
        assert_eq!(compact.schema_caps().grep_context_default, 2);
        assert_eq!(compact.grep_profile().limits.context_max, 8);
        let get = compact
            .describe_operation(
                OperationId::JobsGet,
                json!({"type":"object","properties":{
                    "tail":{"type":"integer"},"wait_ms":{"type":"integer"}
                }}),
                "",
            )
            .unwrap();
        assert_eq!(get.parameters["properties"]["tail"]["default"], 256);
        assert_eq!(get.parameters["properties"]["tail"]["maximum"], 800);
        assert!(get.description.contains("256 raw bytes combined"));
        let read = compact
            .describe_operation(
                OperationId::JobsRead,
                json!({"type":"object","properties":{
                    "limit":{"type":["integer","null"],"minimum":1},
                    "wait_ms":{"type":["integer","null"],"minimum":0}
                }}),
                "Read retained output.",
            )
            .unwrap();
        assert_eq!(
            read.parameters["properties"]["limit"]["default"],
            256 * 1024
        );
        assert_eq!(
            read.parameters["properties"]["limit"]["maximum"],
            256 * 1024
        );
        assert!(read.description.contains("262144 raw bytes"));
        assert!(compact
            .describe_operation(
                OperationId::JobsRead,
                json!({"type":"object","properties":{"limit":{"type":"integer","maximum":0}}}),
                "Read retained output.",
            )
            .is_err());
        let list = compact
            .describe_operation(
                OperationId::JobsList,
                json!({"type":"object","properties":{
                    "limit":{"type":"integer","minimum":0,"maximum":4096}
                }}),
                "List recent Jobs.",
            )
            .unwrap();
        assert_eq!(list.parameters["properties"]["limit"]["minimum"], 1);
        assert_eq!(list.parameters["properties"]["limit"]["maximum"], 256);
        let all = Toolset::builder().build().unwrap();
        assert_eq!(all.tools().len(), 13);
        assert_eq!(all.jobs_profile().get_tail_default, 512);
    }

    #[test]
    fn metadata_hooks_merge_and_expand_from_validated_profiles_without_mutating_schema() {
        let op = OperationId::Fs(Tool::Grep);
        let toolset = Toolset::builder()
            .grep(GrepProfile {
                max_context: 8,
                ..Default::default()
            })
            .tool_text(
                op,
                ToolText::new()
                    .title("Search source")
                    .description("Search source code.")
                    .description_suffix("Up to ${grep.max_context} context lines.")
                    .argument("pattern", "Expression or literal.")
                    .argument("context", "At most ${grep.max_context} lines per side."),
            )
            .tool_text(
                op,
                ToolText::new()
                    .title("Search files")
                    .description_suffix("Use read for full context.")
                    .argument("pattern", "Match text or regex."),
            )
            .only([Tool::Grep])
            .build()
            .unwrap();
        let descriptor = toolset.filesystem_descriptor(Tool::Grep).unwrap();
        assert_eq!(descriptor.title, "Search files");
        assert_eq!(
            descriptor.description,
            "Search source code. Up to 8 context lines. Use read for full context."
        );
        assert_eq!(
            descriptor.parameters["properties"]["pattern"]["description"],
            "Match text or regex."
        );
        assert_eq!(
            descriptor.parameters["properties"]["context"]["description"],
            "At most 8 lines per side."
        );
        assert_eq!(descriptor.name, "grep");
        assert_eq!(descriptor.effect, ToolEffect::Read);
        assert_eq!(descriptor.parameters["properties"]["context"]["maximum"], 8);
        assert!(descriptor.parameters["properties"]
            .get("invented")
            .is_none());
        assert!(toolset.has_text_override(op));
        assert!(!toolset.has_text_override(OperationId::Fs(Tool::Read)));
    }

    #[test]
    fn nested_argument_overrides_are_description_only_and_unknown_targets_fail() {
        let op = OperationId::Fs(Tool::Edit);
        let nested = "/properties/edits/items/prefixItems/0";
        let tools = Toolset::builder()
            .tool_text(
                op,
                ToolText::new().argument(nested, "Find this exact old-text value."),
            )
            .build()
            .unwrap();
        let descriptor = tools.filesystem_descriptor(Tool::Edit).unwrap();
        assert_eq!(
            descriptor
                .parameters
                .pointer(&format!("{nested}/description"))
                .unwrap(),
            "Find this exact old-text value."
        );
        assert_eq!(
            descriptor
                .parameters
                .pointer(&format!("{nested}/type"))
                .unwrap(),
            "string"
        );
        for bad in [
            "does_not_exist",
            "/properties/edits/items/prefixItems/4",
            "/properties/edits/items/prefixItems/0/type",
            "/required",
        ] {
            assert!(
                Toolset::builder()
                    .tool_text(op, ToolText::new().argument(bad, "Text"))
                    .build()
                    .is_err(),
                "{bad}"
            );
        }
        assert!(
            Toolset::builder()
                .only([Tool::Read])
                .tool_text(op, ToolText::new().argument("missing", "text"))
                .build()
                .is_err(),
            "dormant filesystem metadata is still validated"
        );
    }

    #[test]
    fn host_operation_uses_the_same_hooks_and_validates_late_fields() {
        let op = OperationId::JobsGet;
        let profile = JobProfile {
            get_tail_default: 256,
            get_tail_max: 384,
            ..JobProfile::default()
        };
        let toolset = Toolset::builder()
            .jobs(profile)
            .tool_text(
                op,
                ToolText::new()
                    .title("Inspect Job")
                    .description_suffix(
                        "Preview ${jobs.get_tail_default}/${jobs.get_tail_max} total bytes. Wait up to ${jobs.get_wait_max_ms} ms.",
                    )
                    .argument("tail", "Max ${jobs.get_tail_max} bytes across streams."),
            )
            .build()
            .unwrap();
        let schema = json!({"type":"object","properties":{
            "tail":{"type":"integer","maximum":2048},
            "wait_ms":{"type":"integer","maximum":30000}
        },"additionalProperties":false});
        let result = toolset
            .describe_operation(op, schema, "Inspect current status.")
            .unwrap();
        assert_eq!(result.title, "Inspect Job");
        assert!(result.description.contains("Preview 256/384 total bytes."));
        assert_eq!(result.parameters["properties"]["tail"]["maximum"], 384);
        assert_eq!(
            result.parameters["properties"]["tail"]["description"],
            "Max 384 bytes across streams."
        );
        assert_eq!(result.effect, ToolEffect::Read);

        let tighter = toolset
            .describe_operation(
                op,
                json!({"type":"object","properties":{
                    "tail":{"type":"integer","default":0,"maximum":32},
                    "wait_ms":{"type":"integer","maximum":500}
                }}),
                "Inspect current status.",
            )
            .unwrap();
        let tail = &tighter.parameters["properties"]["tail"];
        assert_eq!(tail["default"], 0);
        assert_eq!(tail["maximum"], 32);
        assert_eq!(tail["description"], "Max 32 bytes across streams.");
        assert!(tighter
            .description
            .contains("0 raw bytes combined across stdout/stderr (maximum 32,"));
        assert!(tighter
            .description
            .contains("Preview 0/32 total bytes. Wait up to 500 ms."));
        assert!(
            toolset
                .describe_operation(
                    op,
                    json!({"type":"object","properties":{},"additionalProperties":false}),
                    "base"
                )
                .is_err(),
            "host-defined fields must exist in the real tool schema"
        );
    }

    #[test]
    fn malformed_metadata_fails_before_any_tool_registration() {
        let op = OperationId::Fs(Tool::Grep);
        for text in ["", "   ", "contains\nnewline", "bad\tcontrol"] {
            assert!(Toolset::builder()
                .tool_text(op, ToolText::new().description(text))
                .build()
                .is_err());
        }
        assert!(Toolset::builder()
            .tool_text(op, ToolText::new().description("x".repeat(4097)))
            .build()
            .is_err());
        assert!(Toolset::builder()
            .tool_text(op, ToolText::new().title("x".repeat(129)))
            .build()
            .is_err());
        assert!(Toolset::builder()
            .tool_text(
                op,
                ToolText::new().description_suffix("Unknown ${grep.magic}")
            )
            .build()
            .is_err());
    }

    #[cfg(all(feature = "batch", feature = "rw"))]
    #[test]
    fn focused_single_file_edits_compose_through_the_existing_graph() {
        use crate::filesystem::{batch::Graph, request};
        let op = json!({"path":"a.rs","edits":[["old","new"]]});
        let other = json!({"path":"b.rs","edits":[["x","y"]]});
        let graph =
            Graph::compile(&json!({"ops":[["edit",op],["edit",other]]}), |_, _| true).unwrap();
        assert_eq!(graph.steps().len(), 2);
        let legacy_multi = json!({"edits":[
            {"path":"a.rs","old_text":"old","new_text":"new"},
            {"path":"b.rs","old_text":"x","new_text":"y"}
        ]});
        assert!(
            request::parse(Tool::Edit, &legacy_multi, request::Limits::default()).is_err(),
            "multi-file edit is expressed as existing graph nodes, not a second edit grammar"
        );
    }

    #[test]
    fn full_host_description_override_works_without_an_old_description() {
        let catalog = Toolset::builder()
            .tool_text(
                OperationId::JobsCancel,
                ToolText::new()
                    .description("Cancel this Job; never resubmit the original command."),
            )
            .build()
            .unwrap();
        let descriptor = catalog
            .describe_operation(
                OperationId::JobsCancel,
                json!({"type":"object","properties":{},"additionalProperties":false}),
                "",
            )
            .unwrap();
        assert_eq!(
            descriptor.description,
            "Cancel this Job; never resubmit the original command."
        );
        let overlong = Toolset::builder().tool_text(
            OperationId::JobsCancel,
            (0..17).fold(ToolText::new(), |text, _| text.description_suffix("x")),
        );
        assert!(overlong.build().is_err());
    }

    #[cfg(feature = "rw")]
    #[test]
    fn configured_grep_schema_and_parser_share_context_and_page_bounds() {
        use crate::filesystem::{
            request::{Limits, RequestKind},
            schema::{PageSize, Tool},
        };
        let tools = Toolset::builder()
            .pages(PageLimits {
                grep: PageSize {
                    default: 25,
                    max: 500,
                },
                ..Default::default()
            })
            .filesystem(SchemaCaps {
                grep_context_max: 8,
                ..Default::default()
            })
            .grep(GrepProfile {
                default_context: 2,
                max_context: 12,
                ..Default::default()
            })
            .only([Tool::Grep])
            .build()
            .unwrap();
        let limits = Limits::default();
        let request = tools
            .parse_filesystem(Tool::Grep, &json!({"pattern":"hit"}), limits)
            .unwrap();
        let RequestKind::Grep(args) = request.kind() else {
            panic!("expected grep")
        };
        assert_eq!((args.context, args.before, args.after), (2, None, None));
        assert_eq!(args.limit, 25);
        let schema = tools.filesystem_descriptor(Tool::Grep).unwrap().parameters;
        assert_eq!(schema["properties"]["limit"]["default"], 25);
        assert_eq!(schema["properties"]["limit"]["maximum"], 500);
        assert!(tools
            .parse_filesystem(Tool::Grep, &json!({"pattern":"hit","limit":500}), limits)
            .is_ok());
        assert!(tools
            .parse_filesystem(Tool::Grep, &json!({"pattern":"hit","limit":501}), limits)
            .is_err());
        assert!(tools
            .parse_filesystem(
                Tool::Grep,
                &json!({"pattern":"hit","context":9,"before":0,"after":0}),
                limits
            )
            .is_err());
        assert!(tools
            .parse_filesystem(Tool::Grep, &json!({"pattern":"hit","before":9}), limits)
            .is_err());
        let accepted = tools
            .parse_filesystem(
                Tool::Grep,
                &json!({"pattern":"hit","context":2,"before":8}),
                limits,
            )
            .unwrap();
        let RequestKind::Grep(args) = accepted.kind() else {
            panic!("expected grep")
        };
        assert_eq!((args.context, args.before, args.after), (2, Some(8), None));
        assert_eq!(schema["properties"]["context"]["maximum"], 8);
        assert_eq!(tools.grep_limits().context_max, 8);
        let mut tighter = limits;
        tighter.schema.grep_context_max = 1;
        assert!(tools
            .parse_filesystem(Tool::Grep, &json!({"pattern":"hit","context":2}), tighter)
            .is_err());
    }

    #[test]
    fn invalid_profiles_fail_at_construction_without_registering() {
        let mut pages = PageLimits::default();
        pages.find.max = crate::filesystem::MAX_DISCOVERY_LIMIT + 1;
        assert!(Toolset::builder().pages(pages).build().is_err());
        assert!(Toolset::builder()
            .grep(GrepProfile {
                default_context: 9,
                max_context: 8,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .grep(GrepProfile {
                max_context: 129,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .jobs(JobProfile {
                get_tail_default: 2,
                get_tail_max: 1,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .jobs(JobProfile {
                get_tail_max: MAX_GET_TAIL_BYTES + 1,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .jobs(JobProfile {
                read_page_default_bytes: 2,
                read_page_max_bytes: 1,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .jobs(JobProfile {
                read_page_max_bytes: MAX_JOB_READ_PAGE_BYTES + 1,
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder()
            .only([Tool::Grep, Tool::Grep])
            .build()
            .is_err());
        assert!(Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: false,
                checkpoint_minutes: Some(35),
                ..Default::default()
            })
            .build()
            .is_err());
        assert!(Toolset::builder().only([]).build().is_ok());
    }

    #[test]
    fn receipt_scope_is_category_first_then_include_then_exclude() {
        let scope = ReceiptScope::none()
            .with_category(ReceiptCategory::Jobs)
            .include(OperationId::Fs(Tool::Read))
            .exclude(OperationId::JobsRead);
        assert!(scope.contains(OperationId::JobsGet));
        assert!(scope.contains(OperationId::Fs(Tool::Read)));
        assert!(!scope.contains(OperationId::JobsRead));
        assert!(!scope.contains(OperationId::Bash));

        let tools = Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: true,
                checkpoint_minutes: Some(30),
                scope,
            })
            .build()
            .unwrap();
        assert_eq!(
            tools
                .receipt_metadata(OperationId::JobsGet, Some(77))
                .unwrap(),
            Some(ReceiptMetadata { ts: 77 })
        );
        assert_eq!(
            tools.receipt_metadata(OperationId::JobsRead, None).unwrap(),
            None
        );
        assert_eq!(
            tools
                .receipt_metadata(OperationId::Fs(Tool::Read), Some(91))
                .unwrap(),
            Some(ReceiptMetadata { ts: 91 })
        );
        assert_eq!(
            tools.receipt_metadata(OperationId::Bash, None).unwrap(),
            None
        );
        assert!(tools
            .filesystem_descriptor(Tool::Read)
            .unwrap()
            .description
            .contains("receipt ts"));
        let get = tools
            .describe_operation(
                OperationId::JobsGet,
                json!({"type":"object","properties":{
                    "tail":{"type":"integer"},"wait_ms":{"type":"integer"}
                }}),
                "Inspect Job.",
            )
            .unwrap();
        assert!(get.description.contains("receipt ts"));
        let read = tools
            .describe_operation(
                OperationId::JobsRead,
                json!({"type":"object","properties":{
                    "limit":{"type":"integer"},"wait_ms":{"type":"integer"}
                }}),
                "Read Job output.",
            )
            .unwrap();
        assert!(!read.description.contains("receipt ts"));
        assert!(tools.model_instructions().unwrap().contains("30 minutes"));

        assert!(Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: true,
                checkpoint_minutes: Some(30),
                scope: ReceiptScope::none(),
            })
            .build()
            .is_err());
        let no_jobs = ReceiptScope::none()
            .with_category(ReceiptCategory::Jobs)
            .exclude(OperationId::JobsList)
            .exclude(OperationId::JobsGet)
            .exclude(OperationId::JobsRead)
            .exclude(OperationId::JobsAck)
            .exclude(OperationId::JobsSend)
            .exclude(OperationId::JobsCancel);
        assert!(no_jobs.is_empty());
        assert!(Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: true,
                checkpoint_minutes: Some(30),
                scope: no_jobs,
            })
            .build()
            .is_err());
    }

    #[test]
    fn every_filesystem_property_is_documented_and_schema_closed() {
        let tools = Toolset::builder().build().unwrap();
        for tool in Tool::ALL {
            let d = tools.filesystem_descriptor(tool).unwrap();
            assert!(!d.title.is_empty() && !d.description.is_empty());
            assert_eq!(d.parameters["additionalProperties"], false);
            fn check(v: &Value) {
                match v {
                    Value::Object(map) => {
                        if let Some(props) = map.get("properties").and_then(Value::as_object) {
                            for (_, prop) in props {
                                assert!(prop
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .is_some_and(|s| !s.trim().is_empty()));
                            }
                        }
                        for value in map.values() {
                            check(value);
                        }
                    }
                    Value::Array(v) => {
                        for value in v {
                            check(value);
                        }
                    }
                    _ => {}
                }
            }
            check(&d.parameters);
        }
    }

    #[cfg(all(feature = "batch", feature = "durable"))]
    #[test]
    fn typed_job_receipt_timestamp_and_status_fit_as_one_atomic_budget() {
        use crate::{
            filesystem::{job::Lifecycle, job_manager::Snapshot, status::Primary},
            receipt::{render_plain, Receipt},
        };
        let snapshot = Snapshot {
            id: "job-1".into(),
            label: "bash".into(),
            lifecycle: Lifecycle::Terminal,
            stop_reason: None,
            journal_unknown: false,
            sequence: 5,
            finished: 1,
            total: 1,
            summary: Some((Primary::Fail, false, true)),
            detail: Some("unrendered internal detail".into()),
        };
        let reference = crate::execution_ref::JobRef::parse("j:1").unwrap();
        let receipt = Receipt::JobStatus {
            reference: &reference,
            snapshot: &snapshot,
            terminal: None,
            next: None,
        };
        let base = render_plain(receipt, 512).unwrap();
        assert_eq!(base, "j:1 bash settled rev=5 outcome=fail incomplete");
        let tools = Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: true,
                checkpoint_minutes: Some(35),
                ..Default::default()
            })
            .build()
            .unwrap();
        let expected = format!("{base}\nts=1794737000");
        assert_eq!(
            tools
                .render_receipt(
                    OperationId::JobsGet,
                    receipt,
                    Some(1_794_737_000),
                    expected.len(),
                )
                .unwrap(),
            expected
        );
        assert_eq!(
            tools.render_receipt(
                OperationId::JobsGet,
                receipt,
                Some(1_794_737_000),
                expected.len() - 1,
            ),
            Err(ToolsetError::ResultLimit),
        );
        // A plain consumer remains byte-for-byte identical and requires no clock.
        let plain = Toolset::builder().build().unwrap();
        assert_eq!(
            plain
                .render_receipt(OperationId::JobsGet, receipt, None, base.len())
                .unwrap(),
            base
        );
    }

    #[test]
    fn model_receipts_get_host_time_without_corrupting_raw_data() {
        let tools = Toolset::builder()
            .receipts(ReceiptProfile {
                unix_ts: true,
                checkpoint_minutes: Some(35),
                ..Default::default()
            })
            .build()
            .unwrap();
        assert!(tools.model_instructions().unwrap().contains("35 minutes"));
        let reference = crate::execution_ref::JobRef::parse("j:4").unwrap();
        let receipt = crate::receipt::Receipt::Ack {
            reference: &reference,
            mode: crate::receipt::AckMode::Finish,
            changed: true,
            released: false,
        };
        let body = "j:4 ok ack=all released=false";
        assert_eq!(
            tools
                .render_receipt(OperationId::JobsAck, receipt, Some(1_794_720_000), 128)
                .unwrap(),
            format!("{body}\nts=1794720000")
        );
        assert_eq!(
            tools.render_receipt(OperationId::JobsAck, receipt, None, 128),
            Err(ToolsetError::MissingTimestamp)
        );
        assert_eq!(
            tools.render_receipt(OperationId::JobsAck, receipt, Some(15), 10),
            Err(ToolsetError::ResultLimit)
        );
        let plain = Toolset::builder().build().unwrap();
        assert_eq!(
            plain
                .render_receipt(OperationId::JobsAck, receipt, None, body.len())
                .unwrap(),
            body
        );
        assert_eq!(plain.model_instructions(), None);
    }
}
