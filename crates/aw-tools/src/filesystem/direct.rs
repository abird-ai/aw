//! Canonical direct filesystem execution over one already-authorized backend.
//!
//! Product adapters own authority, journaling, transport and presentation.
//! This module owns the transport-neutral mapping from canonical typed requests
//! to shared filesystem/search/mutation semantics so AW and dotlink do not
//! maintain parallel 13-tool dispatch implementations.

use super::{
    backend::{ExplicitPathBackend, SecuredFilesystem},
    discovery, operations,
    request::{self, BinaryFormat, Request, RequestKind},
    status::{self, Primary, Status},
    Filter, Kind, MAX_RENDER_BYTES, MAX_WALK_DEPTH,
};
use crate::{
    binary::PlanError as BinaryPlanError,
    media::MediaPacket,
    search::{self, GrepLimits, GrepOptions},
    MAX_MUTATION_PLAN_BYTES, MAX_READ_WINDOW_BYTES,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::json;

/// Host-selected semantic ceilings. These may narrow shared engine maxima but
/// never authorize a path or widen an already-prepared filesystem capability.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub request: request::Limits,
    /// Complete semantic result ceiling for discovery/grep/text-status rendering.
    pub result_bytes: usize,
    /// Exact source-data bytes available to one `read` page. This is independent
    /// of rendered-result bytes because adapters may project raw source data
    /// through a separate transport budget.
    pub read_data_bytes: usize,
    /// Complete encoded base64/hex result ceiling. Encoded binary expands
    /// independently of both raw read bytes and ordinary text rendering.
    pub binary_result_bytes: usize,
    /// Per-file UTF-8 preimage ceiling for edit/patch updates.
    pub text_read_bytes: usize,
    /// Per-file UTF-8 replacement/add-file ceiling for edit/patch.
    pub text_write_bytes: usize,
    /// Per-file raw byte ceiling for bwrite/bedit.
    pub binary_file_bytes: usize,
    /// Preferred size for omitted bread limits, capped by the selected format.
    pub binary_default_window: usize,
    /// Work/candidate/time ceilings for grep. `output_bytes` is ignored and
    /// replaced with the effective `result_bytes` above.
    pub grep: GrepLimits,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            request: request::Limits::default(),
            result_bytes: 96 * 1024,
            read_data_bytes: 96 * 1024 - 256,
            binary_result_bytes: 96 * 1024,
            text_read_bytes: 1024 * 1024,
            text_write_bytes: 1024 * 1024,
            binary_file_bytes: MAX_READ_WINDOW_BYTES,
            binary_default_window: super::schema::SchemaCaps::default().binary_encoded_read_bytes,
            grep: GrepLimits::default(),
        }
    }
}
impl Limits {
    fn grep_limits(self) -> GrepLimits {
        GrepLimits {
            context_max: self
                .grep
                .context_max
                .min(self.request.schema.grep_context_max),
            output_bytes: self.result_bytes,
            ..self.grep
        }
    }

    pub fn validate_for(
        self,
        tool: super::schema::Tool,
    ) -> Result<Self, Error<std::convert::Infallible>> {
        self.request
            .validate_for(tool)
            .map_err(|error| Error::Invalid(error.to_string()))?;
        if !(512..=MAX_RENDER_BYTES).contains(&self.result_bytes) {
            return Err(Error::Limit("invalid canonical direct-execution ceilings"));
        }
        let invalid = match tool {
            super::schema::Tool::Read => !(crate::read::MIN_PAGE_BYTES..=MAX_READ_WINDOW_BYTES)
                .contains(&self.read_data_bytes),
            super::schema::Tool::Bread => {
                !(512..=MAX_RENDER_BYTES).contains(&self.binary_result_bytes)
                    || !(1..=MAX_READ_WINDOW_BYTES).contains(&self.binary_default_window)
            }
            super::schema::Tool::Edit | super::schema::Tool::Patch => {
                self.text_read_bytes == 0
                    || self.text_read_bytes > MAX_MUTATION_PLAN_BYTES
                    || self.text_write_bytes == 0
                    || self.text_write_bytes > MAX_MUTATION_PLAN_BYTES
            }
            super::schema::Tool::Bwrite | super::schema::Tool::Bedit => {
                self.binary_file_bytes == 0 || self.binary_file_bytes > MAX_READ_WINDOW_BYTES
            }
            super::schema::Tool::Grep => !self.grep_limits().has_work_budget(),
            super::schema::Tool::Ls
            | super::schema::Tool::Find
            | super::schema::Tool::Write
            | super::schema::Tool::Copy
            | super::schema::Tool::Move
            | super::schema::Tool::Remove => false,
        };
        if invalid {
            return Err(Error::Limit("invalid canonical direct-execution ceilings"));
        }
        Ok(self)
    }

    pub fn validate(self) -> Result<Self, Error<std::convert::Infallible>> {
        for tool in super::schema::Tool::ALL {
            self.validate_for(tool)?;
        }
        Ok(self)
    }
}

#[derive(Debug, Clone)]
pub enum Body {
    /// Ordinary canonical text/status or encoded binary-window result.
    Text(String),
    /// Exact UTF-8 source bytes plus an orthogonal continuation/fault status.
    /// Complete reads have `status=None` and are byte-exact source text.
    Read {
        data: String,
        status: Option<String>,
        next: Option<(usize, usize)>,
        numbered: bool,
    },
    /// Complete typed-media candidate; the product decides how/where bytes may
    /// be attached. This is not provider permission.
    Media { path: String, packet: MediaPacket },
}

#[derive(Debug, Clone)]
pub struct Output {
    pub body: Body,
    /// Authoritative receipt and paging facts. The flags below are transport projections.
    pub status: Status,
    pub is_error: bool,
    pub truncated: bool,
}
/// Canonical read projection for transports that can keep exact source data and
/// control/status separate. `numbered=false` never changes `data`; any partial
/// continuation/fault marker remains an orthogonal status part. Numbered output
/// is already a presentation format, so its status line may be appended to that
/// rendered text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadTextParts {
    pub data: String,
    pub status: Option<String>,
}

pub fn project_read_parts(mut data: String, status: Option<&str>, numbered: bool) -> ReadTextParts {
    if numbered {
        if let Some(status) = status {
            if !data.ends_with('\n') {
                data.push('\n');
            }
            data.push_str(status);
        }
        ReadTextParts { data, status: None }
    } else {
        ReadTextParts {
            data,
            status: status.map(str::to_owned),
        }
    }
}

/// Single-text fallback for hosts whose tool-result channel cannot represent
/// separate content blocks. Block-capable transports must prefer
/// [`project_read_parts`] so an unnumbered source fragment stays byte-exact.
///
/// Complete unnumbered reads remain the exact source bytes. Partial unnumbered
/// reads use a JSON envelope only in this fallback representation; the canonical
/// structured `Body::Read` and `project_read_parts` keep data/status separate.
pub fn project_read_text(
    data: String,
    status: Option<&str>,
    next: Option<(usize, usize)>,
    numbered: bool,
) -> String {
    let projected = project_read_parts(data, status, numbered);
    let Some(status) = projected.status else {
        return projected.data;
    };
    let detail = status.trim_end();
    let family = detail.split_ascii_whitespace().next().unwrap_or("unknown");
    json!({
        "data": projected.data,
        "status": family,
        "detail": detail,
        "next": next.map(|(line, byte)| json!({"line":line,"byte":byte}))
    })
    .to_string()
}

impl Body {
    /// Consume a text result without copying the retained page. Typed media
    /// needs a host-specific transport and has no Graph text projection.
    pub fn into_text(self) -> Option<String> {
        match self {
            Self::Text(content) => Some(content),
            Self::Read {
                data,
                status,
                next,
                numbered,
            } => Some(project_read_text(data, status.as_deref(), next, numbered)),
            Self::Media { .. } => None,
        }
    }
}

/// Project text when the host still needs the original result.
pub fn graph_text(output: &Output) -> Option<String> {
    match &output.body {
        Body::Media { .. } => None,
        body => body.clone().into_text(),
    }
}

impl Output {
    fn new(body: Body, status: Status) -> Self {
        let is_error = status.primary.is_error();
        let truncated =
            status.more || status.incomplete || (is_error && matches!(body, Body::Read { .. }));
        Self {
            body,
            status,
            is_error,
            truncated,
        }
    }

    fn query(content: String, more: bool, incomplete: bool) -> Self {
        Self::new(
            Body::Text(content),
            Status {
                primary: Primary::Ok,
                more,
                incomplete,
            },
        )
    }

    fn read(page: crate::read::Page, numbered: bool) -> Self {
        let next = page.next.map(|c| (c.line, c.byte));
        Self::new(
            Body::Read {
                data: page.data,
                status: status::read(next, page.io_fault),
                next,
                numbered,
            },
            Status {
                primary: if page.io_fault {
                    Primary::Mixed
                } else {
                    Primary::Ok
                },
                more: next.is_some(),
                incomplete: false,
            },
        )
    }

    pub fn text(content: impl Into<String>) -> Self {
        Self::new(Body::Text(content.into()), Status::new(Primary::Ok))
    }
    pub fn fail(message: impl AsRef<str>) -> Self {
        let message = message.as_ref();
        let content = if message.starts_with("fail")
            || message.starts_with("mixed")
            || message.starts_with("unknown")
        {
            message.to_owned()
        } else {
            format!("fail {message}")
        };
        Self::new(Body::Text(content), Status::new(Primary::Fail))
    }
}

#[derive(Debug)]
pub enum Error<E> {
    Invalid(String),
    Limit(&'static str),
    Cancelled,
    Backend(E),
    /// A visible publication may have happened; never retry automatically.
    UnknownCommit(E),
    /// Multiple publication units may already be visible; inspect before any
    /// retry. The backend error is retained when one exists.
    PartialCommit(Option<E>),
}

/// Canonical Graph outcome for a direct-execution error. This classification is
/// semantic, not product transport policy: known pre-effect failures are `fail`,
/// an explicitly known partial publication is `mixed`, and an ambiguous commit
/// is `unknown`. Adapters may choose their own human-facing error detail, but
/// dependency predicates must consume this exact status.
#[cfg(feature = "batch")]
pub fn graph_error_status<E>(error: &Error<E>) -> Status {
    let primary = match error {
        Error::PartialCommit(_) => Primary::Mixed,
        Error::UnknownCommit(_) => Primary::Unknown,
        Error::Invalid(_) | Error::Limit(_) | Error::Cancelled | Error::Backend(_) => Primary::Fail,
    };
    Status::new(primary)
}

fn walk_error<E>(error: super::walk::WalkError<E>) -> Error<E> {
    match error {
        super::walk::WalkError::Source(error) => Error::Backend(error),
        super::walk::WalkError::Cancelled => Error::Cancelled,
        super::walk::WalkError::IgnoreLimit => Error::Limit("gitignore search budget exhausted"),
        super::walk::WalkError::InvalidIgnore => Error::Invalid("invalid gitignore pattern".into()),
    }
}

fn discovery_error<E>(error: discovery::Error<E>) -> Error<E> {
    match error {
        discovery::Error::InvalidOptions(reason) => Error::Invalid(reason.into()),
        discovery::Error::Walk(error) => walk_error(error),
    }
}

fn grep_error<E>(error: search::GrepError<E>) -> Error<E> {
    match error {
        search::GrepError::Query(_) => Error::Invalid("invalid grep query".into()),
        search::GrepError::Source(error) => Error::Backend(error),
        search::GrepError::Walk(error) => walk_error(error),
        search::GrepError::Cancelled => Error::Cancelled,
        search::GrepError::ResultLimit(reason) => Error::Limit(reason),
    }
}

fn edit_error(error: super::exact_edit::EditError) -> String {
    use super::exact_edit::EditError;
    match error {
        EditError::Empty => "edit old must not be empty".into(),
        EditError::Missing(id) => format!("edit {id} old not found"),
        EditError::Ambiguous { edit, matches } => {
            format!("edit {edit} old matches {matches} times; set all=true or use patch")
        }
        EditError::Overlap { first, second } => format!("edits {first},{second} overlap"),
        EditError::TooMany => "edits must contain 1..512 tuples".into(),
        EditError::OutputLimit => "resulting edit exceeds file byte limit".into(),
    }
}
fn binary_plan_error(error: BinaryPlanError) -> &'static str {
    match error {
        BinaryPlanError::Empty | BinaryPlanError::TooMany => "invalid binary edit count",
        BinaryPlanError::RangeOverflow => "binary range overflow",
        BinaryPlanError::PastEof => "binary range is past EOF",
        BinaryPlanError::Overlap => "binary edit ranges overlap",
        BinaryPlanError::PayloadOverflow => "binary payload overflow",
        BinaryPlanError::OutputOverflow => "binary output size overflow",
        BinaryPlanError::OutputTooLarge => "binary edit exceeds file byte limit",
    }
}

fn operation_result<E>(
    result: Result<super::status::Primary, operations::Error<E>>,
) -> Result<Output, Error<E>> {
    use operations::Error as E;
    match result {
        Ok(primary) => Ok(Output::new(
            Body::Text(primary.as_str().into()),
            Status::new(primary),
        )),
        Err(E::InvalidPath(_)) => Ok(Output::fail("invalid exact path")),
        Err(E::TooLarge) => Ok(Output::fail("file exceeds configured byte ceiling")),
        Err(E::InvalidText) => Ok(Output::fail(
            "binary/control-containing content; use binary tools",
        )),
        Err(E::Edit(error)) => Ok(Output::fail(edit_error(error))),
        Err(E::BinaryPlan(error)) => Ok(Output::fail(binary_plan_error(error))),
        Err(E::BinaryPrecondition) => Ok(Output::fail("sha256 precondition mismatch")),
        Err(E::BinarySourceChanged) => Ok(Output::fail(
            "binary source changed during edit; re-read before retrying",
        )),
        Err(E::Patch(reason)) => Ok(Output::fail(reason)),
        Err(E::DestinationExists) => Ok(Output::fail("destination exists")),
        Err(E::Cancelled) => Err(Error::Cancelled),
        Err(E::PartialCancelled { .. }) => Err(Error::PartialCommit(None)),
        Err(E::PatchCommitUnknown { error, .. }) | Err(E::UnknownCommit(error)) => {
            Err(Error::UnknownCommit(error))
        }
        Err(E::PartialCommit { error, .. }) => Err(Error::PartialCommit(Some(error))),
        Err(E::Backend(error)) => Err(Error::Backend(error)),
    }
}

fn binary_format(format: BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::Mcp => "mcp",
        BinaryFormat::Base64 => "base64",
        BinaryFormat::Hex => "hex",
    }
}
fn encode_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(data.len().saturating_mul(2));
    for &byte in data {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}
fn encoded_window(
    path: &str,
    data: &[u8],
    format: BinaryFormat,
    offset: u64,
    total: u64,
) -> Result<String, Error<std::convert::Infallible>> {
    let encoded = match format {
        BinaryFormat::Base64 => BASE64.encode(data),
        BinaryFormat::Hex => encode_hex(data),
        BinaryFormat::Mcp => return Err(Error::Invalid("mcp is not an encoded window".into())),
    };
    let next = offset
        .checked_add(data.len() as u64)
        .filter(|next| *next < total);
    let format = binary_format(format);
    let mut output = json!({
        "path":path,
        "data":encoded,
        "format":format,
        "encoding":format,
        "offset":offset,
        "bytes":data.len(),
        "total_size":total,
        "total_bytes":total,
        "truncated":next.is_some()
    });
    if let Some(next) = next {
        output["next_offset"] = json!(next);
        output["status"] = json!(format!("more offset={next}"));
    }
    Ok(output.to_string())
}
fn fit_encoded_window<E>(
    path: &str,
    data: &[u8],
    format: BinaryFormat,
    offset: u64,
    total: u64,
    budget: usize,
) -> Result<Output, Error<E>> {
    let fits = |len: usize| -> Result<Option<String>, Error<E>> {
        let rendered = encoded_window(path, &data[..len], format, offset, total).map_err(
            |error| match error {
                Error::Invalid(reason) => Error::Invalid(reason),
                Error::Limit(reason) => Error::Limit(reason),
                _ => unreachable!("encoded renderer has no backend"),
            },
        )?;
        Ok((rendered.len() <= budget).then_some(rendered))
    };
    if data.is_empty() {
        if offset < total {
            return Err(Error::Limit("binary read made no progress"));
        }
        let rendered = fits(0)?.ok_or(Error::Limit(
            "binary page metadata exceeds configured result ceiling",
        ))?;
        return Ok(Output::text(rendered));
    }
    // At EOF the continuation disappears. A complete window can therefore
    // fit even when no shorter prefix with its required footer would fit.
    if total.checked_sub(offset) == Some(data.len() as u64) && data.len() <= budget {
        if let Some(rendered) = fits(data.len())? {
            return Ok(Output::text(rendered));
        }
    }
    let mut low = 0usize;
    let mut high = data.len();
    let mut best = None;
    while low <= high {
        let mid = low + (high - low) / 2;
        match fits(mid)? {
            Some(rendered) => {
                best = Some((mid, rendered));
                low = mid.saturating_add(1);
            }
            None => {
                if mid == 0 {
                    break;
                }
                high = mid - 1;
            }
        }
    }
    let (kept, rendered) = best.ok_or(Error::Limit(
        "binary page metadata exceeds configured result ceiling",
    ))?;
    if kept == 0 {
        return Err(Error::Limit(
            "one binary byte cannot fit configured result ceiling",
        ));
    }
    let next = offset
        .checked_add(kept as u64)
        .ok_or(Error::Limit("binary continuation offset overflow"))?;
    Ok(Output::query(rendered, next < total, false))
}

fn sha256_bytes(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0u8; 32];
    for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let pair = std::str::from_utf8(pair).ok()?;
        digest[index] = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(digest)
}

fn discovery_page<B: SecuredFilesystem + ExplicitPathBackend>(
    backend: &B,
    options: discovery::Options<'_>,
    cancelled: &dyn Fn() -> bool,
    observed: Option<&mut Option<FileFact>>,
) -> Result<ReadWindow, Error<B::Error>> {
    let model = request::model_root(options.path);
    let resolved = if model.is_empty() {
        None
    } else {
        Some(
            backend
                .resolve_directory_path(model)
                .map_err(Error::Backend)?,
        )
    };
    let page = discovery::run(
        backend,
        discovery::Options {
            path: model,
            backend_path: resolved.as_deref(),
            ..options
        },
        cancelled,
    )
    .map_err(discovery_error)?;
    if let Some(slot) = observed {
        *slot = Some(FileFact::Listed(resolved.unwrap_or_default()));
    }
    Ok(ReadWindow::Discovery(page))
}

fn grep_backend_path<B: SecuredFilesystem + ExplicitPathBackend>(
    backend: &B,
    model: &str,
) -> Result<String, Error<B::Error>> {
    if model.is_empty() {
        return Ok(String::new());
    }
    let kind = backend.entry_meta(model).map_err(Error::Backend)?.kind;
    match kind {
        Kind::File => backend
            .resolve_content_path(model, false)
            .map_err(Error::Backend),
        Kind::Dir => backend
            .resolve_directory_path(model)
            .map_err(Error::Backend),
        Kind::Symlink => backend
            .resolve_directory_path(model)
            .or_else(|_| backend.resolve_content_path(model, false))
            .map_err(Error::Backend),
        _ => Err(Error::Invalid(
            "grep path must be a file or directory".into(),
        )),
    }
}

/// Execute one already-parsed canonical direct request. The backend is the
/// authority-bearing object; no ambient path is opened here.
pub fn execute<B>(
    backend: &B,
    request: Request,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Output, Error<B::Error>>
where
    B: SecuredFilesystem + ExplicitPathBackend,
{
    execute_with_write_base(backend, request, limits, None, cancelled)
}

/// An independently authorized host review can narrow a text write to
/// the reviewed bytes. Neither Tool arguments nor Graph nodes choose this.
pub fn execute_with_write_base<B>(
    backend: &B,
    request: Request,
    limits: Limits,
    reviewed: Option<(u64, [u8; 32])>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Output, Error<B::Error>>
where
    B: SecuredFilesystem + ExplicitPathBackend,
{
    execute_observed(backend, request, limits, reviewed, cancelled, None)
}

/// Successful direct operations only. Resolved paths, not request aliases;
/// no file contents, additional reads or changes to the model result.
#[derive(Clone, Debug)]
pub enum FileFact {
    Listed(String),
    Read(String),
    Published {
        path: String,
        tool: super::schema::Tool,
        before: Option<[u8; 32]>,
        after: [u8; 32],
    },
}

/// A single, bounded backend response. No resolved path or execution authority.
pub enum ReadWindow {
    Discovery(discovery::Page),
    Grep(search::GrepPage),
    Text(crate::read::Page),
    Binary {
        bytes: Vec<u8>,
        total: u64,
        truncated: bool,
    },
}

/// Split a canonical read at the secured backend boundary. The capability
/// owner and the renderer can prepare this independently from the same call.
pub struct ReadPlan {
    input: ReadInput,
    result_bytes: usize,
}

enum ReadInput {
    Ls(request::Ls),
    Find(request::Find),
    Grep(request::Grep, GrepLimits),
    Text {
        path: String,
        request: crate::read::PageRequest,
    },
    Binary {
        path: String,
        format: BinaryFormat,
        offset: u64,
        limit: usize,
        media_bytes: usize,
        result_bytes: usize,
    },
}

fn checked_limits<E>(limits: Limits, tool: super::schema::Tool) -> Result<Limits, Error<E>> {
    limits.validate_for(tool).map_err(|error| match error {
        Error::Invalid(reason) => Error::Invalid(reason),
        Error::Limit(reason) => Error::Limit(reason),
        _ => unreachable!("limit validation has no backend"),
    })
}

impl ReadPlan {
    pub fn new<E>(request: Request, limits: Limits) -> Result<Self, Error<E>> {
        let limits = checked_limits(limits, request.tool())?;
        Self::from_kind(request.into_kind(), limits)
    }

    fn from_kind<E>(kind: RequestKind, limits: Limits) -> Result<Self, Error<E>> {
        let input = match kind {
            RequestKind::Ls(args) => ReadInput::Ls(args),
            RequestKind::Find(args) => ReadInput::Find(args),
            RequestKind::Grep(args) => ReadInput::Grep(args, limits.grep_limits()),
            RequestKind::Read(args) => ReadInput::Text {
                path: args.path,
                request: crate::read::PageRequest {
                    line: args.line,
                    lines: args.lines,
                    byte: args.byte,
                    cap: limits.read_data_bytes,
                    numbered: args.numbered,
                },
            },
            RequestKind::Bread(args) => {
                let max = args.format.read_limit(limits.request.schema);
                let limit = args
                    .limit
                    .unwrap_or_else(|| limits.binary_default_window.min(max));
                if limit > max {
                    return Err(Error::Limit("binary read limit exceeds configured ceiling"));
                }
                ReadInput::Binary {
                    path: args.path,
                    format: args.format,
                    offset: args.offset,
                    limit,
                    media_bytes: limits.request.schema.binary_read_bytes,
                    result_bytes: limits.binary_result_bytes,
                }
            }
            _ => return Err(Error::Invalid("expected a filesystem read".into())),
        };
        Ok(Self {
            input,
            result_bytes: limits.result_bytes,
        })
    }

    pub fn window_bytes(&self) -> usize {
        match &self.input {
            ReadInput::Text { request, .. } => request.cap,
            ReadInput::Binary { limit, .. } => *limit,
            ReadInput::Ls(_) | ReadInput::Find(_) | ReadInput::Grep(..) => self.result_bytes,
        }
    }

    pub fn load<B>(
        &self,
        backend: &B,
        cancelled: &dyn Fn() -> bool,
        observed: Option<&mut Option<FileFact>>,
    ) -> Result<ReadWindow, Error<B::Error>>
    where
        B: SecuredFilesystem + ExplicitPathBackend,
    {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        match &self.input {
            ReadInput::Ls(args) => {
                let filter = Filter::compile(None, None, Kind::Any, None, None, None)
                    .map_err(|reason| Error::Invalid(reason.into()))?;
                discovery_page(
                    backend,
                    discovery::Options {
                        backend_path: None,
                        path: &args.path,
                        depth: 1,
                        hidden: args.hidden,
                        gitignore: args.gitignore,
                        filter: &filter,
                        sort: args.sort,
                        meta: &args.meta,
                        offset: args.offset,
                        limit: args.limit,
                        basenames: true,
                        output_bytes: self.result_bytes,
                    },
                    cancelled,
                    observed,
                )
            }
            ReadInput::Find(args) => {
                let filter = args
                    .filter()
                    .map_err(|reason| Error::Invalid(reason.into()))?;
                discovery_page(
                    backend,
                    discovery::Options {
                        backend_path: None,
                        path: &args.path,
                        depth: args.depth.unwrap_or(MAX_WALK_DEPTH),
                        hidden: args.hidden,
                        gitignore: args.gitignore,
                        filter: &filter,
                        sort: args.sort,
                        meta: &args.meta,
                        offset: args.offset,
                        limit: args.limit,
                        basenames: false,
                        output_bytes: self.result_bytes,
                    },
                    cancelled,
                    None,
                )
            }
            ReadInput::Grep(args, limits) => {
                let options = args.options(*limits);
                let backend_path = grep_backend_path(backend, options.path)?;
                let page = search::grep(
                    backend,
                    GrepOptions {
                        backend_path: Some(&backend_path),
                        ..options
                    },
                    cancelled,
                )
                .map_err(grep_error)?;
                Ok(ReadWindow::Grep(page))
            }
            ReadInput::Text { path, request } => {
                let path = backend
                    .resolve_content_path(path, false)
                    .map_err(Error::Backend)?;
                let page = backend
                    .read_page(&path, *request, cancelled)
                    .map_err(Error::Backend)?;
                if let Some(slot) = observed.filter(|_| !page.io_fault) {
                    *slot = Some(FileFact::Read(path));
                }
                Ok(ReadWindow::Text(page))
            }
            ReadInput::Binary {
                path,
                offset,
                limit,
                ..
            } => {
                let path = backend
                    .resolve_content_path(path, false)
                    .map_err(Error::Backend)?;
                let (bytes, total, truncated) = backend
                    .read_binary_window(&path, *offset, *limit, cancelled)
                    .map_err(Error::Backend)?;
                Ok(ReadWindow::Binary {
                    bytes,
                    total,
                    truncated,
                })
            }
        }
    }

    pub fn project<E>(self, window: ReadWindow) -> Result<Output, Error<E>> {
        let result_bytes = self.result_bytes;
        let query = |content: String, next: Option<usize>, incomplete, offset: usize, limit| {
            if content.len() > result_bytes
                || next.is_some_and(|n| n <= offset || n - offset > limit)
            {
                return Err(Error::Invalid("unexpected query page".into()));
            }
            Ok(Output::query(content, next.is_some(), incomplete))
        };
        match (self.input, window) {
            (
                ReadInput::Ls(request::Ls { offset, limit, .. })
                | ReadInput::Find(request::Find { offset, limit, .. }),
                ReadWindow::Discovery(page),
            ) => query(
                page.content,
                page.next_offset,
                page.progress.incomplete(),
                offset,
                limit,
            ),
            (ReadInput::Grep(args, _), ReadWindow::Grep(page)) => query(
                page.content,
                page.next_offset,
                page.incomplete.any(),
                args.offset,
                args.limit,
            ),
            (ReadInput::Text { request, .. }, ReadWindow::Text(page))
                if page.data.len() <= request.cap =>
            {
                Ok(Output::read(page, request.numbered))
            }
            (
                ReadInput::Binary {
                    path,
                    format,
                    offset,
                    limit,
                    media_bytes,
                    result_bytes,
                },
                ReadWindow::Binary {
                    bytes,
                    total,
                    truncated,
                },
            ) if bytes.len() <= limit => {
                if format != BinaryFormat::Mcp {
                    return fit_encoded_window(&path, &bytes, format, offset, total, result_bytes);
                }
                if truncated {
                    return Err(Error::Limit(
                        "format=mcp complete object exceeds configured read ceiling; use base64/hex byte windows",
                    ));
                }
                let packet = MediaPacket::from_complete_bytes_with_limit(bytes, media_bytes)
                    .map_err(|_| Error::Invalid("unsupported or oversized typed media".into()))?;
                Ok(Output::new(
                    Body::Media { path, packet },
                    Status::new(Primary::Ok),
                ))
            }
            _ => Err(Error::Invalid("unexpected read window".into())),
        }
    }
}

pub fn execute_observed<B>(
    backend: &B,
    request: Request,
    limits: Limits,
    reviewed: Option<(u64, [u8; 32])>,
    cancelled: &dyn Fn() -> bool,
    mut observed: Option<&mut Option<FileFact>>,
) -> Result<Output, Error<B::Error>>
where
    B: SecuredFilesystem + ExplicitPathBackend,
{
    use sha2::{Digest, Sha256};
    if let Some(slot) = observed.as_deref_mut() {
        *slot = None;
    }
    if reviewed.is_some() && request.tool() != super::schema::Tool::Write {
        return Err(Error::Invalid("review requires a text write".into()));
    }
    let limits = checked_limits(limits, request.tool())?;
    if cancelled() {
        return Err(Error::Cancelled);
    }
    match request.into_kind() {
        kind @ (RequestKind::Ls(_)
        | RequestKind::Find(_)
        | RequestKind::Grep(_)
        | RequestKind::Read(_)
        | RequestKind::Bread(_)) => {
            let plan = ReadPlan::from_kind(kind, limits)?;
            let window = plan.load(backend, cancelled, observed)?;
            plan.project(window)
        }
        RequestKind::Write(args) => {
            let path = backend
                .resolve_content_path(&args.path, true)
                .map_err(Error::Backend)?;
            let result = operation_result(operations::write_text_with_base(
                backend,
                &path,
                &args.content,
                limits.request.schema.text_write_bytes,
                reviewed,
                cancelled,
            ));
            if let Some(slot) = observed.filter(|_| result.as_ref().is_ok_and(|out| !out.is_error))
            {
                *slot = Some(FileFact::Published {
                    path,
                    tool: super::schema::Tool::Write,
                    before: reviewed.map(|(_, hash)| hash),
                    after: Sha256::digest(args.content.as_bytes()).into(),
                });
            }
            result
        }
        RequestKind::Edit(args) => {
            let path = backend
                .resolve_content_path(&args.path, false)
                .map_err(Error::Backend)?;
            let replacements = args
                .edits
                .iter()
                .map(|edit| super::exact_edit::Replacement {
                    old: &edit.old,
                    new: &edit.new,
                    all: edit.all,
                })
                .collect::<Vec<_>>();
            operation_result(operations::edit_text_observed(
                backend,
                &path,
                &replacements,
                limits.text_read_bytes,
                limits.text_write_bytes,
                cancelled,
                |before, after| {
                    if let Some(slot) = observed {
                        *slot = Some(FileFact::Published {
                            path: path.clone(),
                            tool: super::schema::Tool::Edit,
                            before: Some(Sha256::digest(before).into()),
                            after: Sha256::digest(after).into(),
                        });
                    }
                },
            ))
        }
        RequestKind::Patch(args) => operation_result(operations::patch_text(
            backend,
            &args.patch,
            limits.text_read_bytes,
            limits.text_write_bytes,
            cancelled,
        )),
        RequestKind::Copy(args) => operation_result(operations::copy_path(
            backend,
            &args.from,
            &args.to,
            super::request::Copy::RECURSIVE,
            cancelled,
        )),
        RequestKind::Move(args) => operation_result(operations::move_path(
            backend, &args.from, &args.to, cancelled,
        )),
        RequestKind::Remove(args) => {
            match operations::remove_paths(backend, &args.paths, args.recursive, cancelled) {
                Ok(outcome) => {
                    let primary = if outcome.error() {
                        Primary::Mixed
                    } else {
                        Primary::Ok
                    };
                    Ok(Output::new(
                        Body::Text(outcome.compact()),
                        Status::new(primary),
                    ))
                }
                Err(error) => operation_result::<B::Error>(Err(error)),
            }
        }
        RequestKind::Bwrite(args) => {
            let path = backend
                .resolve_content_path(&args.path, true)
                .map_err(Error::Backend)?;
            operation_result(operations::write_bytes(
                backend,
                &path,
                &args.data,
                limits.binary_file_bytes,
                cancelled,
            ))
        }
        RequestKind::Bedit(args) => {
            let path = backend
                .resolve_content_path(&args.path, false)
                .map_err(Error::Backend)?;
            let expected = args.sha256.as_deref().and_then(sha256_bytes);
            operation_result(operations::edit_binary(
                backend,
                &path,
                args.requested_splices(),
                expected,
                limits.binary_file_bytes,
                cancelled,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_parts_preserve_exact_unnumbered_data_and_separate_status() {
        let exact = "quote=\" slash=\\\r\nnext\n";
        let projected = project_read_parts(exact.to_owned(), Some("more line=3 byte=0\n"), false);
        assert_eq!(projected.data.as_bytes(), exact.as_bytes());
        assert_eq!(projected.status.as_deref(), Some("more line=3 byte=0\n"));

        let complete = project_read_parts(exact.to_owned(), None, false);
        assert_eq!(complete.data.as_bytes(), exact.as_bytes());
        assert!(complete.status.is_none());

        let numbered = project_read_parts("2\tvalue".into(), Some("more line=3 byte=0\n"), true);
        assert_eq!(numbered.data, "2\tvalue\nmore line=3 byte=0\n");
        assert!(numbered.status.is_none());
    }

    #[test]
    fn read_text_projection_preserves_exact_status_detail() {
        assert_eq!(
            project_read_text("complete\n".into(), None, None, false),
            "complete\n"
        );
        let partial = project_read_text(
            "prefix\n".into(),
            Some("more line=3 byte=0\n"),
            Some((3, 0)),
            false,
        );
        let partial: serde_json::Value = serde_json::from_str(&partial).unwrap();
        assert_eq!(partial["status"], "more");
        assert_eq!(partial["detail"], "more line=3 byte=0");
        assert_eq!(partial["next"]["line"], 3);
        let fault = project_read_text(
            "prefix".into(),
            Some("mixed ok=prefix fail=io more line=2 byte=7\n"),
            Some((2, 7)),
            false,
        );
        let fault: serde_json::Value = serde_json::from_str(&fault).unwrap();
        assert_eq!(fault["status"], "mixed");
        assert_eq!(
            fault["detail"],
            "mixed ok=prefix fail=io more line=2 byte=7"
        );
        assert_eq!(
            project_read_text(
                "1\tvalue".into(),
                Some("more line=2 byte=0\n"),
                Some((2, 0)),
                true,
            ),
            "1\tvalue\nmore line=2 byte=0\n"
        );
    }

    #[cfg(feature = "batch")]
    #[test]
    fn graph_error_status_preserves_partial_vs_unknown_commit() {
        use super::super::{batch::Status, status::Primary};
        let fail: Error<()> = Error::Limit("fixture");
        let partial: Error<()> = Error::PartialCommit(None);
        let unknown: Error<()> = Error::UnknownCommit(());
        assert_eq!(
            graph_error_status(&fail),
            Status {
                primary: Primary::Fail,
                more: false,
                incomplete: false
            }
        );
        assert_eq!(
            graph_error_status(&partial),
            Status {
                primary: Primary::Mixed,
                more: false,
                incomplete: false
            }
        );
        assert_eq!(
            graph_error_status(&unknown),
            Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false
            }
        );
    }

    #[cfg(feature = "batch")]
    #[test]
    fn dependencies_use_typed_receipts_and_modifiers_not_display_text() {
        use super::super::batch::{Expr, Predicate};
        let matches = |output: &Output, predicate| {
            let condition = Expr::Atom { step: 1, predicate };
            condition.evaluate(&[Some(output.status)]).unwrap()
        };
        let mut mutation = operation_result::<()>(Ok(Primary::Unchanged)).unwrap();
        assert_eq!(graph_text(&mutation).as_deref(), Some("unchanged"));
        mutation.body = Body::Text("unknown".into());
        assert!(matches(&mutation, Predicate::Unchanged));
        assert!(matches(&mutation, Predicate::Complete));
        assert!(matches(&Output::fail("mixed wording"), Predicate::Fail));

        let mut read = Output::read(
            crate::read::Page {
                data: "a\n".into(),
                next: Some(crate::read::Cursor { line: 2, byte: 0 }),
                io_fault: true,
            },
            true,
        );
        assert!(read.truncated && read.is_error);
        assert!(graph_text(&read).unwrap().contains("more line=2 byte=0"));
        let Body::Read { status, .. } = &mut read.body else {
            panic!()
        };
        *status = Some("wording changed".into());
        assert!(matches(&read, Predicate::Mixed));
        assert!(matches(&read, Predicate::More));
        assert!(!matches(&read, Predicate::Complete));

        let page = Output::query("more offset=3\n".into(), false, true);
        assert!(matches(&page, Predicate::Incomplete));
        assert!(!matches(&page, Predicate::More));
        assert!(!matches(&page, Predicate::Complete));
    }

    #[test]
    fn encoded_window_fits_budget_and_advances_raw_offset() {
        let out = fit_encoded_window::<std::convert::Infallible>(
            "a.bin",
            b"0123456789",
            BinaryFormat::Hex,
            5,
            20,
            180,
        )
        .unwrap();
        assert!(out.status.more && out.truncated && !out.is_error);
        let Body::Text(text) = out.body else {
            panic!("text result");
        };
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value["bytes"].as_u64().unwrap() > 0);
        assert_eq!(
            value["next_offset"].as_u64().unwrap(),
            5 + value["bytes"].as_u64().unwrap()
        );
    }

    #[test]
    fn encoded_eof_fits_without_a_footer_and_never_repeats_an_offset() {
        let format = BinaryFormat::Hex;
        let full = encoded_window("f", b"ab", format, 0, 2).unwrap();
        let out = fit_encoded_window::<()>("f", b"ab", format, 0, 2, full.len()).unwrap();
        assert!(!out.status.more && !out.truncated);
        assert_eq!(out.body.into_text().unwrap(), full);
        assert!(matches!(
            fit_encoded_window::<()>("f", &[], format, 0, 2, 512),
            Err(Error::Limit(_))
        ));
    }

    #[test]
    fn direct_limits_are_narrow_only_against_engine_bounds() {
        assert!(Limits::default().validate().is_ok());
        let independent = Limits {
            result_bytes: 4 * 1024,
            read_data_bytes: 8 * 1024 * 1024,
            binary_result_bytes: 16 * 1024 * 1024,
            text_read_bytes: 64 * 1024,
            text_write_bytes: 4 * 1024,
            grep: GrepLimits {
                text_file_bytes: 2 * 1024 * 1024,
                ..GrepLimits::default()
            },
            ..Limits::default()
        };
        assert!(independent.validate().is_ok());
        assert!(Limits {
            result_bytes: MAX_RENDER_BYTES + 1,
            ..Limits::default()
        }
        .validate()
        .is_err());
        assert!(Limits {
            binary_result_bytes: MAX_RENDER_BYTES + 1,
            ..Limits::default()
        }
        .validate()
        .is_err());
        assert!(Limits {
            read_data_bytes: crate::read::MIN_PAGE_BYTES - 1,
            ..Limits::default()
        }
        .validate_for(super::super::schema::Tool::Read)
        .is_err());
        assert!(Limits {
            read_data_bytes: MAX_READ_WINDOW_BYTES + 1,
            ..Limits::default()
        }
        .validate()
        .is_err());
        assert!(Limits {
            binary_file_bytes: MAX_READ_WINDOW_BYTES + 1,
            ..Limits::default()
        }
        .validate()
        .is_err());
    }
}
