//! Bounded grep over host-authorized metadata and content. Page offsets
//! count matching files or primary lines, never context or status rows.

use crate::filesystem::{
    self,
    backend::MetadataBackend,
    path,
    walk::{self, BackendErrorKind},
    Kind,
};
use globset::{GlobBuilder, GlobMatcher};
use regex::{Regex, RegexBuilder};
use std::{
    collections::BinaryHeap,
    fmt::Write as _,
    ops::ControlFlow,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct Incomplete {
    pub directory_budget: bool,
    pub content_budget: bool,
    pub candidate_budget: bool,
    pub traversal_error: bool,
    pub ignore_rules: bool,
    pub path_encoding: bool,
    pub unreadable_files: bool,
    pub oversize_files: bool,
}
impl Incomplete {
    pub fn any(self) -> bool {
        self.directory_budget
            || self.content_budget
            || self.candidate_budget
            || self.traversal_error
            || self.ignore_rules
            || self.path_encoding
            || self.unreadable_files
            || self.oversize_files
    }
    /// Stable cause priority, retaining every simultaneous cause.
    pub fn reasons(self) -> Vec<&'static str> {
        let mut causes = Vec::new();
        if self.content_budget {
            causes.push("content_budget");
        }
        if self.directory_budget {
            causes.push("directory_budget");
        }
        if self.candidate_budget {
            causes.push("candidate_budget");
        }
        if self.traversal_error {
            causes.push("traversal_error");
        }
        if self.ignore_rules {
            causes.push("ignore_rules");
        }
        if self.path_encoding {
            causes.push("path_encoding");
        }
        if self.unreadable_files {
            causes.push("unreadable_files");
        }
        if self.oversize_files {
            causes.push("oversize_files");
        }
        causes
    }
    pub fn first(self) -> Option<&'static str> {
        self.reasons().first().copied()
    }
}
/// DL-150 compact public reasons. Internal causes remain precise for
/// debugging and structured host logs, but models see a stable small set.
pub fn compact_reasons(causes: Incomplete) -> Option<String> {
    let mut labels = Vec::with_capacity(4);
    if causes.content_budget
        || causes.directory_budget
        || causes.candidate_budget
        || causes.oversize_files
    {
        labels.push("budget");
    }
    if causes.traversal_error || causes.unreadable_files {
        labels.push("walk");
    }
    if causes.ignore_rules {
        labels.push("gitignore");
    }
    if causes.path_encoding {
        labels.push("path_encoding");
    }
    (!labels.is_empty()).then(|| labels.join(","))
}

pub fn compact_incomplete(causes: Incomplete) -> Option<String> {
    compact_reasons(causes).map(|reasons| format!("… incomplete:{reasons}\n"))
}
pub struct WorkBudget {
    deadline: Instant,
    remaining_bytes: usize,
    remaining_files: usize,
}
impl WorkBudget {
    pub fn new(duration: Duration, bytes: usize, files: usize) -> Self {
        Self {
            deadline: Instant::now()
                .checked_add(duration)
                .unwrap_or_else(Instant::now),
            remaining_bytes: bytes,
            remaining_files: files,
        }
    }
    /// Admission and actual byte accounting are distinct: files can grow
    /// after metadata inspection, but may never exceed this request's budget.
    pub fn begin_file(&mut self, declared_size: usize) -> bool {
        if Instant::now() >= self.deadline
            || self.remaining_files == 0
            || declared_size > self.remaining_bytes
        {
            return false;
        }
        self.remaining_files -= 1;
        true
    }
    pub fn charge(&mut self, actual_bytes: usize) -> bool {
        if actual_bytes > self.remaining_bytes {
            return false;
        }
        self.remaining_bytes -= actual_bytes;
        true
    }
    /// An explicitly skipped path still consumes its source budget when
    /// inspected, but does not carry bytes into future pages.
    pub fn admit(&mut self, file_size: usize) -> bool {
        self.begin_file(file_size) && self.charge(file_size)
    }
    pub fn remaining_files(&self) -> usize {
        self.remaining_files
    }
    pub fn remaining_bytes(&self) -> usize {
        self.remaining_bytes
    }
}
/// Grep content rows use the same reversible model-path grammar as discovery.
pub fn content_path_label(path: &str) -> String {
    filesystem::safe_label(path)
}

pub use crate::filesystem::schema::MAX_GREP_CONTEXT;
/// Engine ceiling; host page defaults are deliberately smaller.
pub const MAX_GREP_HITS: usize = filesystem::MAX_DISCOVERY_LIMIT;
pub const MAX_GREP_PATTERN: usize = 1024;

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GrepMode {
    #[default]
    Content,
    Files,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrepLimits {
    /// Runtime cap for each side's context, independent of the engine maximum.
    pub context_max: usize,
    pub candidates: usize,
    pub scan_bytes: usize,
    pub scan_files: usize,
    pub text_file_bytes: usize,
    /// `grep_with`: raw path (once per item) and logical line bytes.
    /// `grep`: complete encoded result including labels and status.
    pub output_bytes: usize,
    pub duration: Duration,
}
impl GrepLimits {
    pub fn constrained_by(self, host: Self) -> Self {
        Self {
            context_max: self.context_max.min(host.context_max),
            candidates: self.candidates.min(host.candidates),
            scan_bytes: self.scan_bytes.min(host.scan_bytes),
            scan_files: self.scan_files.min(host.scan_files),
            text_file_bytes: self.text_file_bytes.min(host.text_file_bytes),
            output_bytes: self.output_bytes.min(host.output_bytes),
            duration: self.duration.min(host.duration),
        }
    }

    /// Work is independent of typed or encoded output capacity.
    pub fn has_work_budget(self) -> bool {
        self.candidates != 0
            && self.scan_bytes != 0
            && self.scan_files != 0
            && self.text_file_bytes != 0
            && !self.duration.is_zero()
    }
}

impl Default for GrepLimits {
    fn default() -> Self {
        Self {
            context_max: MAX_GREP_CONTEXT,
            candidates: 4096,
            scan_bytes: 32 * 1024 * 1024,
            scan_files: 4096,
            text_file_bytes: 1024 * 1024,
            output_bytes: 96 * 1024,
            duration: Duration::from_secs(15),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GrepOptions<'a> {
    pub pattern: &'a str,
    /// Model-facing requested root/path.
    pub path: &'a str,
    /// Resolved authorized backend root/path. None means identical to `path`.
    pub backend_path: Option<&'a str>,
    pub glob: Option<&'a str>,
    pub depth: usize,
    pub literal: bool,
    pub ignore_case: bool,
    pub mode: GrepMode,
    /// Effective context on each side after applying per-side overrides.
    pub before: usize,
    pub after: usize,
    pub hidden: bool,
    pub gitignore: bool,
    pub offset: usize,
    pub limit: usize,
    pub limits: GrepLimits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidPattern,
    InvalidGlob,
    InvalidDepth,
    InvalidContext,
    InvalidPage,
    InvalidLimits,
}

#[derive(Debug)]
pub enum GrepError<E> {
    Query(QueryError),
    Source(E),
    Walk(walk::WalkError<E>),
    Cancelled,
    ResultLimit(&'static str),
}

#[derive(Debug)]
pub struct GrepPage {
    pub content: String,
    pub truncated: bool,
    pub next_offset: Option<usize>,
    pub incomplete: Incomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrepLine<'a> {
    /// One-based source line, not a page-relative row.
    pub number: usize,
    /// Logical text without the LF or CRLF terminator.
    pub text: &'a str,
    pub primary: bool,
}

/// Paths are projected into the requested namespace, without label escaping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrepItem<'a> {
    File {
        path: &'a str,
    },
    Count {
        path: &'a str,
        hits: usize,
    },
    /// One atomic hit/context group. A clipped out-of-page match inside
    /// the group leaves a gap in `number`; never count it as a primary.
    Lines {
        path: &'a str,
        lines: &'a [GrepLine<'a>],
        /// Disjoint from a previous group on this page with context enabled.
        gap_before: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrepSummary {
    /// Visible walk entries (or the visible explicit file), before glob filtering.
    pub entries_examined: usize,
    /// Admitted content reads, including failures and continuation probes.
    pub files_started: usize,
    /// Successful content bytes, including non-text; not backend I/O accounting.
    pub content_bytes: usize,
    /// Accepted primary lines in content mode, otherwise matching files.
    pub emitted: usize,
    /// Absence of a continuation does not imply complete coverage.
    pub next_offset: Option<usize>,
    pub incomplete: Incomplete,
}

/// A compiled query over already admitted text. Does not open or classify files.
pub struct LineMatcher(Regex);
impl LineMatcher {
    pub fn literal(pattern: &str) -> Result<Self, QueryError> {
        Self::compile(pattern, true, false)
    }
    pub fn regex(pattern: &str, ignore_case: bool) -> Result<Self, QueryError> {
        Self::compile(pattern, false, ignore_case)
    }
    fn compile(pattern: &str, literal: bool, ignore_case: bool) -> Result<Self, QueryError> {
        if pattern.is_empty()
            || pattern.len() > MAX_GREP_PATTERN
            || pattern.chars().any(char::is_control)
        {
            return Err(QueryError::InvalidPattern);
        }
        let escaped;
        let expression = if literal {
            escaped = regex::escape(pattern);
            &escaped
        } else {
            pattern
        };
        let regex = RegexBuilder::new(expression)
            .case_insensitive(ignore_case)
            .size_limit(1 << 20)
            .dfa_size_limit(1 << 20)
            .build()
            .map_err(|_| QueryError::InvalidPattern)?;

        Ok(Self(regex))
    }
    /// One primary per matching logical line. Cancellation is terminal, not EOF.
    pub fn matches<'a, 'text: 'a>(
        &'a self,
        text: &'text str,
        stop: &'a (impl Fn() -> bool + ?Sized),
    ) -> impl Iterator<Item = Result<GrepLine<'text>, crate::read::ReadError>> + 'a {
        let mut rows = text.lines().enumerate();
        let mut done = false;
        std::iter::from_fn(move || {
            if done {
                return None;
            }
            loop {
                if stop() {
                    done = true;
                    return Some(Err(crate::read::ReadError::Cancelled));
                }
                let Some((index, line)) = rows.next() else {
                    done = true;
                    return None;
                };
                if self.0.is_match(line) {
                    return Some(Ok(GrepLine {
                        number: index + 1,
                        text: line,
                        primary: true,
                    }));
                }
            }
        })
    }
}

struct CompiledQuery {
    window: filesystem::OffsetWindow,
    regex: Regex,
    glob: Option<(GlobMatcher, bool)>,
}

fn compile_query(options: &GrepOptions<'_>) -> Result<CompiledQuery, QueryError> {
    if options.depth == 0 || options.depth > filesystem::MAX_WALK_DEPTH {
        return Err(QueryError::InvalidDepth);
    }
    if options.limits.context_max > MAX_GREP_CONTEXT
        || options.before > options.limits.context_max
        || options.after > options.limits.context_max
    {
        return Err(QueryError::InvalidContext);
    }
    let window = filesystem::OffsetWindow::new(options.offset, options.limit, usize::MAX)
        .ok_or(QueryError::InvalidPage)?;
    if !options.limits.has_work_budget() || options.limits.output_bytes == 0 {
        return Err(QueryError::InvalidLimits);
    }

    let regex = LineMatcher::compile(options.pattern, options.literal, options.ignore_case)?.0;
    let glob = options
        .glob
        .map(|pattern| {
            if pattern.is_empty()
                || pattern.len() > MAX_GREP_PATTERN
                || pattern.chars().any(char::is_control)
            {
                return Err(QueryError::InvalidGlob);
            }
            GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .map(|glob| (glob.compile_matcher(), pattern.contains('/')))
                .map_err(|_| QueryError::InvalidGlob)
        })
        .transpose()?;
    Ok(CompiledQuery {
        window,
        regex,
        glob,
    })
}

impl GrepMode {
    pub(crate) fn min_render_bytes(self) -> usize {
        filesystem::status::QUERY_RESERVE
            + match self {
                Self::Content => "f:1:\n".len(),
                Self::Count => "1  f\n".len(),
                Self::Files => "f\n".len(),
            }
    }
}

pub fn validate_grep(options: &GrepOptions<'_>) -> Result<(), QueryError> {
    if options.limits.output_bytes < options.mode.min_render_bytes() {
        return Err(QueryError::InvalidLimits);
    }
    compile_query(options).map(|_| ())
}

fn matches_path(glob: &(GlobMatcher, bool), entry: &str, name: &str, start: &str) -> bool {
    if !glob.1 {
        return glob.0.is_match(name);
    }
    if start.is_empty() {
        return glob.0.is_match(entry);
    }
    path::remainder(start, entry).is_ok_and(|relative| glob.0.is_match(relative))
}

fn retain_best<T: Ord>(heap: &mut BinaryHeap<T>, value: T, limit: usize) -> bool {
    if heap.len() < limit {
        heap.push(value);
        false
    } else {
        if heap.peek().is_some_and(|worst| value < *worst) {
            heap.pop();
            heap.push(value);
        }
        true
    }
}

fn hidden_path(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

/// One interval per independent group. Adjacent hits stay independently
/// pageable when context is disabled.
fn context_intervals(
    selected_hits: &[usize],
    before: usize,
    after: usize,
) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut hits = selected_hits.iter().copied().peekable();
    std::iter::from_fn(move || {
        let hit = hits.next()?;
        let start = hit.saturating_sub(before);
        let mut end = hit + after + 1;
        if before != 0 || after != 0 {
            while let Some(hit) = hits.next_if(|next| next.saturating_sub(before) <= end) {
                end = hit + after + 1;
            }
        }
        Some((start, end))
    })
}

struct Delivery<V> {
    visit: V,
    remaining: usize,
    emitted: usize,
}
impl<E, V> Delivery<V>
where
    V: FnMut(GrepItem<'_>) -> Result<ControlFlow<()>, GrepError<E>>,
{
    fn accept(
        &mut self,
        item: GrepItem<'_>,
        bytes: usize,
        units: usize,
    ) -> Result<bool, GrepError<E>> {
        if bytes > self.remaining || (self.visit)(item)?.is_break() {
            return Ok(false);
        }
        self.remaining -= bytes;
        self.emitted += units;
        Ok(true)
    }

    fn groups(
        &mut self,
        path: &str,
        text: &str,
        regex: &Regex,
        selected_hits: &[usize],
        options: &GrepOptions<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, GrepError<E>> {
        let mut selected = selected_hits.iter().copied().peekable();
        let mut source = text.lines().enumerate().peekable();
        let mut group = Vec::new();
        for (start, end) in context_intervals(selected_hits, options.before, options.after) {
            if cancelled() {
                return Err(GrepError::Cancelled);
            }
            while source.peek().is_some_and(|(row, _)| *row < start) {
                source.next();
            }
            group.clear();
            let mut bytes = path.len();
            let mut primaries = 0;
            while let Some((row, text)) = source.next_if(|(row, _)| *row < end) {
                let primary = selected.next_if_eq(&row).is_some();
                if !primary && regex.is_match(text) {
                    continue;
                }
                bytes += text.len();
                if bytes > self.remaining {
                    return Ok(false);
                }
                primaries += usize::from(primary);
                group.push(GrepLine {
                    number: row + 1,
                    text,
                    primary,
                });
            }
            let item = GrepItem::Lines {
                path,
                lines: &group,
                gap_before: self.emitted != 0 && (options.before != 0 || options.after != 0),
            };
            if !self.accept(item, bytes, primaries)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn decimal_len(mut value: usize) -> usize {
    let mut digits = 1;
    while value >= 10 {
        value /= 10;
        digits += 1;
    }
    digits
}

fn render_item(out: &mut String, item: GrepItem<'_>, limit: usize) -> bool {
    match item {
        GrepItem::File { path } | GrepItem::Count { path, .. } => {
            let label = filesystem::label(path);
            let row_bytes = label.len() + 1;
            if let GrepItem::Count { hits, .. } = item {
                if decimal_len(hits) + 2 + row_bytes > limit - out.len() {
                    return false;
                }
                write!(out, "{hits}  ").expect("writing to String");
            } else if row_bytes > limit - out.len() {
                return false;
            }
            out.push_str(&label);
            out.push('\n');
        }
        GrepItem::Lines {
            path,
            lines,
            gap_before,
        } => {
            let label = filesystem::label(path);
            let mut previous = None;
            for &GrepLine {
                number,
                text,
                primary,
            } in lines
            {
                let gap = previous.map_or(gap_before, |n| number != n + 1);
                let needed =
                    label.len() + decimal_len(number) + text.len() + 3 + if gap { 3 } else { 0 };
                if needed > limit - out.len() {
                    return false;
                }
                if gap {
                    out.push_str("--\n");
                }
                let sep = if primary { ':' } else { '-' };
                writeln!(out, "{label}{sep}{number}{sep}{text}").expect("writing to String");
                previous = Some(number);
            }
        }
    }
    true
}

fn progress_flags(progress: walk::Progress) -> Incomplete {
    Incomplete {
        directory_budget: progress.directory_budget,
        traversal_error: progress.traversal_error,
        ignore_rules: progress.ignore_rules,
        path_encoding: progress.path_encoding,
        ..Incomplete::default()
    }
}

pub fn grep<B: MetadataBackend>(
    backend: &B,
    options: GrepOptions<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<GrepPage, GrepError<B::Error>> {
    let ceiling = options
        .limits
        .output_bytes
        .min(filesystem::MAX_RENDER_BYTES);
    if ceiling < options.mode.min_render_bytes() {
        return Err(GrepError::Query(QueryError::InvalidLimits));
    }
    let mut out = String::new();
    let budget = ceiling - filesystem::status::QUERY_RESERVE;
    let summary = grep_with(backend, options, cancelled, |item| {
        let start = out.len();
        if render_item(&mut out, item, budget) {
            Ok(ControlFlow::Continue(()))
        } else {
            out.truncate(start);
            Ok(ControlFlow::Break(()))
        }
    })?;
    filesystem::status::append_query(
        &mut out,
        summary.next_offset,
        compact_reasons(summary.incomplete).as_deref(),
        ceiling,
    )
    .map_err(GrepError::ResultLimit)?;
    Ok(GrepPage {
        content: out,
        truncated: summary.next_offset.is_some() || summary.incomplete.any(),
        next_offset: summary.next_offset,
        incomplete: summary.incomplete,
    })
}

/// Visit borrowed, atomic results. `Continue` accepts the entire item;
/// `Break` stops before it (a limit error on the first item). Budget your
/// encoding separately and discard all provisional visits on any scan error.
pub fn grep_with<B: MetadataBackend>(
    backend: &B,
    options: GrepOptions<'_>,
    cancelled: &dyn Fn() -> bool,
    visit: impl FnMut(GrepItem<'_>) -> Result<ControlFlow<()>, GrepError<B::Error>>,
) -> Result<GrepSummary, GrepError<B::Error>> {
    let query = compile_query(&options).map_err(GrepError::Query)?;
    if cancelled() {
        return Err(GrepError::Cancelled);
    }
    let mut entries_examined = 0;
    let backend_root = options.backend_path.unwrap_or(options.path);
    let mut candidates = BinaryHeap::<String>::new();
    let mut candidate_capped = false;
    let mut flags = Incomplete::default();

    let root_kind = if backend_root.is_empty() {
        Kind::Dir
    } else {
        backend
            .entry_meta(backend_root)
            .map_err(GrepError::Source)?
            .kind
    };

    match root_kind {
        Kind::File => {
            if !options.hidden && hidden_path(options.path) {
                // Explicit hidden compatibility path is filtered like a walk.
            } else {
                let ignored = if options.gitignore {
                    let (ignored, unavailable) =
                        walk::explicitly_ignored(backend, options.path, false)
                            .map_err(GrepError::Walk)?;
                    flags.ignore_rules |= unavailable;
                    ignored
                } else {
                    false
                };
                entries_examined = usize::from(!ignored);
                let name = options.path.rsplit('/').next().unwrap_or(options.path);
                if !ignored
                    && query
                        .glob
                        .as_ref()
                        .is_none_or(|glob| matches_path(glob, options.path, name, ""))
                {
                    candidates.push(backend_root.to_owned());
                }
            }
        }
        Kind::Dir => {
            let progress = walk::walk(
                backend,
                backend_root,
                options.depth,
                options.hidden,
                options.gitignore,
                cancelled,
                |entry| {
                    entries_examined += 1;
                    if entry.kind == Kind::File
                        && query.glob.as_ref().is_none_or(|glob| {
                            matches_path(glob, &entry.path, &entry.name, backend_root)
                        })
                    {
                        candidate_capped |= retain_best(
                            &mut candidates,
                            entry.path.clone(),
                            options.limits.candidates,
                        );
                    }
                    Ok(false)
                },
            )
            .map_err(GrepError::Walk)?;
            flags = progress_flags(progress);
        }
        _ => return Err(GrepError::Query(QueryError::InvalidDepth)),
    }

    flags.candidate_budget |= candidate_capped;
    let mut candidates = candidates.into_sorted_vec();
    candidates.dedup();
    let mut work = WorkBudget::new(
        options.limits.duration,
        options.limits.scan_bytes,
        options.limits.scan_files,
    );
    let mut skip = options.offset;
    let mut delivery = Delivery {
        visit,
        remaining: options
            .limits
            .output_bytes
            .min(filesystem::MAX_RENDER_BYTES),
        emitted: 0,
    };
    let mut selected = Vec::new();
    let mut more = false;

    for file in candidates {
        if cancelled() {
            return Err(GrepError::Cancelled);
        }
        if work.remaining_bytes() == 0 || work.remaining_files() == 0 {
            flags.content_budget = true;
            break;
        }
        let meta = match backend.entry_meta(&file) {
            Ok(meta) if meta.kind == Kind::File => meta,
            Ok(_) => {
                flags.unreadable_files = true;
                continue;
            }
            Err(_) => {
                flags.unreadable_files = true;
                continue;
            }
        };
        let Some(size) = meta.size.and_then(|size| usize::try_from(size).ok()) else {
            flags.unreadable_files = true;
            continue;
        };
        if size > options.limits.text_file_bytes {
            if root_kind == Kind::File {
                return Err(GrepError::ResultLimit(
                    "grep file exceeds text-file ceiling; use read or bread",
                ));
            }
            flags.oversize_files = true;
            continue;
        }
        if !work.begin_file(size) {
            flags.content_budget = true;
            break;
        }
        let bytes = match backend.read_bytes(
            &file,
            options.limits.text_file_bytes.min(work.remaining_bytes()),
        ) {
            Ok(bytes) => bytes,
            Err(error) if backend.classify(&error) == BackendErrorKind::Limit => {
                flags.content_budget = true;
                break;
            }
            Err(_) => {
                flags.unreadable_files = true;
                continue;
            }
        };
        if !work.charge(bytes.len()) {
            flags.content_budget = true;
            break;
        }
        if cancelled() {
            return Err(GrepError::Cancelled);
        }
        let Some(text) = crate::text::text_bytes(&bytes) else {
            // Binary/control/invalid-UTF8 files are outside grep's text domain,
            // not incomplete coverage.
            continue;
        };
        let mut hits = text
            .lines()
            .enumerate()
            .filter(|(_, source)| query.regex.is_match(source))
            .map(|(row, _)| row)
            .peekable();
        if hits.peek().is_none() {
            continue;
        }
        let Ok((_, display_file)) = path::project(backend_root, &file, options.path) else {
            flags.path_encoding = true;
            continue;
        };
        // One additional primary proves the continuation, even across files.
        if delivery.emitted == options.limit {
            more = true;
            break;
        }

        match options.mode {
            GrepMode::Files | GrepMode::Count => {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                let path = display_file.as_str();
                let item = if options.mode == GrepMode::Count {
                    GrepItem::Count {
                        path,
                        hits: hits.count(),
                    }
                } else {
                    GrepItem::File { path }
                };
                if !delivery.accept(item, path.len(), 1)? {
                    more = true;
                    break;
                }
            }
            GrepMode::Content => {
                skip -= hits.by_ref().take(skip).count();
                selected.clear();
                selected.extend(hits.by_ref().take(options.limit - delivery.emitted));
                if selected.is_empty() {
                    continue;
                }
                if !delivery.groups(
                    &display_file,
                    text,
                    &query.regex,
                    &selected,
                    &options,
                    cancelled,
                )? || hits.next().is_some()
                {
                    more = true;
                    break;
                }
            }
        }
    }

    if cancelled() {
        return Err(GrepError::Cancelled);
    }
    let emitted = delivery.emitted;
    let next_offset = if !more {
        None
    } else if emitted == 0 {
        return Err(GrepError::ResultLimit(match options.mode {
            GrepMode::Content => {
                "grep hit/context exceeds result ceiling; use context=0, read, or narrow path"
            }
            _ => "first grep result exceeds result ceiling; narrow path",
        }));
    } else {
        Some(query.window.next(emitted).ok_or(GrepError::ResultLimit(
            "grep continuation exceeds offset limit",
        ))?)
    };
    Ok(GrepSummary {
        entries_examined,
        files_started: options.limits.scan_files - work.remaining_files(),
        content_bytes: options.limits.scan_bytes - work.remaining_bytes(),
        emitted,
        next_offset,
        incomplete: flags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_concurrent_stop_reason_survives() {
        let i = Incomplete {
            directory_budget: true,
            ignore_rules: true,
            unreadable_files: true,
            ..Incomplete::default()
        };
        assert_eq!(
            i.reasons(),
            ["directory_budget", "ignore_rules", "unreadable_files"]
        );
        assert_eq!(i.first(), Some("directory_budget"));
    }
    #[test]
    fn work_limits_do_not_skip_an_unaccounted_file() {
        let mut w = WorkBudget::new(Duration::from_secs(10), 100, 2);
        assert!(w.admit(60));
        assert!(!w.admit(41));
        assert_eq!(w.remaining_bytes(), 40);
        assert!(w.admit(40));
        assert!(!w.admit(0));
    }
    #[derive(Default)]
    struct FakeFs {
        dirs: std::collections::BTreeMap<String, Vec<walk::WalkEntry>>,
        files: std::collections::BTreeMap<String, Vec<u8>>,
    }
    impl walk::Backend for FakeFs {
        type Error = &'static str;
        fn list(&self, path: &str, _: usize) -> Result<walk::Listing, Self::Error> {
            self.dirs
                .get(path)
                .cloned()
                .map(|entries| walk::Listing {
                    entries,
                    incomplete: false,
                    path_encoding: false,
                })
                .ok_or("missing")
        }
        fn read_bytes(&self, path: &str, max: usize) -> Result<Vec<u8>, Self::Error> {
            let bytes = self.files.get(path).ok_or("missing")?;
            if bytes.len() > max {
                Err("limit")
            } else {
                Ok(bytes.clone())
            }
        }
        fn classify(&self, error: &&'static str) -> BackendErrorKind {
            match *error {
                "missing" => BackendErrorKind::Missing,
                "limit" => BackendErrorKind::Limit,
                _ => BackendErrorKind::Other,
            }
        }
    }
    impl MetadataBackend for FakeFs {
        fn entry_meta(&self, path: &str) -> Result<filesystem::EntryMeta, Self::Error> {
            if self.dirs.contains_key(path) || (path.is_empty() && self.dirs.contains_key("")) {
                return Ok(filesystem::EntryMeta {
                    kind: Kind::Dir,
                    ..Default::default()
                });
            }
            self.files
                .get(path)
                .map(|bytes| filesystem::EntryMeta {
                    kind: Kind::File,
                    size: Some(bytes.len() as u64),
                    ..Default::default()
                })
                .ok_or("missing")
        }
    }
    fn file(name: &str, path: &str) -> walk::WalkEntry {
        walk::WalkEntry {
            name: name.into(),
            path: path.into(),
            kind: Kind::File,
            hidden: false,
        }
    }
    fn dir(name: &str, path: &str) -> walk::WalkEntry {
        walk::WalkEntry {
            name: name.into(),
            path: path.into(),
            kind: Kind::Dir,
            hidden: false,
        }
    }
    fn options<'a>(pattern: &'a str) -> GrepOptions<'a> {
        GrepOptions {
            pattern,
            path: "",
            backend_path: None,
            glob: None,
            depth: 128,
            literal: true,
            ignore_case: false,
            mode: GrepMode::Content,
            before: 0,
            after: 0,
            hidden: false,
            gitignore: false,
            offset: 0,
            limit: 200,
            limits: GrepLimits {
                output_bytes: 4096,
                ..GrepLimits::default()
            },
        }
    }
    #[test]
    fn canonical_grep_respects_depth_and_coalesces_context() {
        let fs = FakeFs {
            dirs: std::collections::BTreeMap::from([
                (
                    "".into(),
                    vec![file("top.txt", "top.txt"), dir("sub", "sub")],
                ),
                ("sub".into(), vec![file("nested.txt", "sub/nested.txt")]),
            ]),
            files: std::collections::BTreeMap::from([
                ("top.txt".into(), b"a\nhit\nctx\nhit\nz\n".to_vec()),
                ("sub/nested.txt".into(), b"hit\n".to_vec()),
            ]),
        };
        let mut query = options("hit");
        query.depth = 1;
        query.before = 1;
        query.after = 1;
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(
            page.content,
            "top.txt-1-a\ntop.txt:2:hit\ntop.txt-3-ctx\ntop.txt:4:hit\ntop.txt-5-z\n"
        );
        assert!(!page.content.contains("nested"));
    }
    #[test]
    fn rooted_grep_matches_relative_globs_and_preserves_model_roots() {
        let mut fs = FakeFs::default();
        fs.dirs.insert("C:/".into(), vec![dir("src", "C:/src")]);
        fs.dirs
            .insert("C:/src".into(), vec![file("code.rs", "C:/src/code.rs")]);
        fs.files.insert("C:/src/code.rs".into(), b"hit\n".to_vec());
        let mut query = options("hit");
        query.backend_path = Some("C:/");
        query.glob = Some("src/*.rs");
        for (root, expected) in [
            ("C:/", "\"C:/src/code.rs\":1:hit\n"),
            ("/", "/src/code.rs:1:hit\n"),
            (".", "src/code.rs:1:hit\n"),
        ] {
            query.path = root;
            assert_eq!(grep(&fs, query, &|| false).unwrap().content, expected);
        }
    }
    #[test]
    fn wide_asymmetric_context_is_bounded_and_supports_direct_file() {
        let text = (1..=300)
            .map(|i| {
                if i == 151 {
                    "hit".to_owned()
                } else {
                    format!("line-{i}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let fs = FakeFs {
            dirs: Default::default(),
            files: std::collections::BTreeMap::from([("one.txt".into(), text.into_bytes())]),
        };
        let mut query = options("hit");
        query.path = "one.txt";
        query.before = 128;
        query.after = 0;
        let page = grep(&fs, query, &|| false).unwrap();
        assert!(
            page.content.contains("one.txt-23-line-23"),
            "{}",
            page.content
        );
        assert!(page.content.contains("one.txt:151:hit"), "{}", page.content);
        assert!(!page.content.contains("one.txt-152-line-152"));
        query.before = 129;
        assert!(matches!(
            grep(&fs, query, &|| false),
            Err(GrepError::Query(QueryError::InvalidContext))
        ));
    }

    #[test]
    fn grep_page_clips_unselected_matching_context_and_advances_by_primary() {
        let fs = FakeFs {
            dirs: std::collections::BTreeMap::from([("".into(), vec![file("f", "f")])]),
            files: std::collections::BTreeMap::from([("f".into(), b"hit\nhit\ntail\n".to_vec())]),
        };
        let mut query = options("hit");
        query.before = 1;
        query.after = 1;
        query.offset = 1;
        query.limit = 1;
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(page.content, "f:2:hit\nf-3-tail\n");
        assert!(!page.truncated);
    }
    #[test]
    fn grep_limit_and_output_units_never_return_nonadvancing_page() {
        let fs = FakeFs {
            dirs: std::collections::BTreeMap::from([("".into(), vec![file("f", "f")])]),
            files: std::collections::BTreeMap::from([(
                "f".into(),
                format!("{}hit\n", "x".repeat(600)).into_bytes(),
            )]),
        };
        let mut query = options("hit");
        query.limits.output_bytes = 256;
        assert!(matches!(
            grep(&fs, query, &|| false),
            Err(GrepError::ResultLimit(_))
        ));
    }

    #[test]
    fn labelled_minimum_is_not_the_typed_byte_budget() {
        let mut fs = FakeFs::default();
        fs.files.insert("f".into(), b"hit\n".to_vec());
        let mut query = options("hit");
        query.path = "f";
        query.mode = GrepMode::Files;
        query.limits.output_bytes = filesystem::status::QUERY_RESERVE;
        assert!(matches!(
            grep(&fs, query, &|| panic!("must reject before scanning")),
            Err(GrepError::Query(QueryError::InvalidLimits))
        ));
        query.limits.output_bytes = 1;
        let summary = grep_with(&fs, query, &|| false, |_| Ok(ControlFlow::Continue(()))).unwrap();
        assert_eq!((summary.entries_examined, summary.emitted), (1, 1));
        query.limits.output_bytes = filesystem::status::QUERY_RESERVE + 2;
        assert_eq!(grep(&fs, query, &|| false).unwrap().content, "f\n");
    }

    #[test]
    fn file_pages_resume_by_emitted_rows_not_hit_counts() {
        let mut fs = FakeFs::default();
        fs.dirs
            .insert("".into(), vec![file("a", "a"), file("b", "b")]);
        fs.files.insert("a".into(), b"hit\n".repeat(3));
        fs.files.insert("b".into(), b"hit\n".to_vec());
        let mut query = options("hit");
        query.mode = GrepMode::Count;
        query.limits.output_bytes = 133; // One count row and the status reserve.
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(page.content, "3  a\nmore offset=1\n");
        query.offset = 1;
        assert_eq!(grep(&fs, query, &|| false).unwrap().content, "1  b\n");
        query.mode = GrepMode::Files;
        assert_eq!(grep(&fs, query, &|| false).unwrap().content, "b\n");
    }

    #[test]
    fn content_result_budget_resume_does_not_skip_unrendered_primary() {
        let mut fs = FakeFs::default();
        fs.files.insert(
            "f.txt".into(),
            b"hit first\nhit second\nhit third\n".to_vec(),
        );
        let page = |offset, output_bytes| {
            grep(
                &fs,
                GrepOptions {
                    pattern: "hit",
                    path: "f.txt",
                    backend_path: None,
                    glob: None,
                    depth: 1,
                    literal: true,
                    ignore_case: false,
                    mode: GrepMode::Content,
                    before: 0,
                    after: 0,
                    hidden: true,
                    gitignore: false,
                    offset,
                    limit: 3,
                    limits: GrepLimits {
                        output_bytes,
                        ..Default::default()
                    },
                },
                &|| false,
            )
            .unwrap()
        };

        let first = page(0, 160);
        assert!(first.content.contains("f.txt:1:hit first"));
        assert!(first.truncated);
        let offset = first.next_offset.expect("continuation");
        assert!(first.content.ends_with(&format!("more offset={offset}\n")));
        assert!((1..3).contains(&offset), "{offset}: {}", first.content);

        let resumed = page(offset, 4096);
        let expected = match offset {
            1 => "f.txt:2:hit second",
            2 => "f.txt:3:hit third",
            _ => unreachable!(),
        };
        assert!(resumed.content.contains(expected), "{}", resumed.content);
        assert!(!resumed.content.contains("f.txt:1:hit first"));
    }

    #[test]
    fn deep_content_page_retains_only_requested_hits_and_reports_continuation() {
        let mut fs = FakeFs::default();
        fs.files.insert("f".into(), b"hit\n".repeat(10_000));
        let mut query = options("hit");
        query.path = "f";
        query.offset = 9_000;
        query.limit = 3;
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(
            page.content,
            "f:9001:hit\nf:9002:hit\nf:9003:hit\nmore offset=9003\n"
        );
    }

    #[test]
    fn touching_groups_merge_and_clipped_hits_leave_a_real_gap() {
        let mut fs = FakeFs::default();
        fs.files.insert(
            "f".into(),
            b"hit\r\nctx\nhit\nhit next-page\ntail\n".to_vec(),
        );
        let mut query = options("hit");
        query.path = "f";
        query.after = 1;
        query.limit = 2;
        let mut groups = 0;
        let summary = grep_with(&fs, query, &|| false, |item| {
            let GrepItem::Lines {
                lines, gap_before, ..
            } = item
            else {
                panic!()
            };
            groups += 1;
            assert!(!gap_before);
            assert_eq!(lines.len(), 3);
            assert_eq!(lines[0].text, "hit");
            assert!(lines[0].primary && !lines[1].primary && lines[2].primary);
            Ok(ControlFlow::Continue(()))
        })
        .unwrap();
        assert_eq!(groups, 1);
        assert_eq!((summary.emitted, summary.next_offset), (2, Some(2)));
        query.after = 2;
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(
            page.content,
            "f:1:hit\nf-2-ctx\nf:3:hit\n--\nf-5-tail\nmore offset=2\n"
        );
        assert_eq!(page.next_offset, summary.next_offset);
    }

    #[test]
    fn visitor_and_renderer_resume_before_the_whole_rejected_group() {
        let mut fs = FakeFs::default();
        fs.files
            .insert("f:a".into(), b"hit\na\nspace\nhit\nb\n".to_vec());
        let mut query = options("hit");
        query.path = "f:a";
        query.after = 1;
        let first = "\"f:a\":1:hit\n\"f:a\"-2-a\n";
        let full = grep(&fs, query, &|| false).unwrap();
        assert_eq!(
            full.content,
            format!("{first}--\n\"f:a\":4:hit\n\"f:a\"-5-b\n")
        );
        let summary = grep_with(&fs, query, &|| false, |item| {
            let GrepItem::Lines {
                path,
                lines,
                gap_before,
            } = item
            else {
                panic!()
            };
            assert_eq!(path, "f:a");
            assert_eq!(lines.len(), 2);
            assert_eq!(gap_before, lines[0].number == 4);
            Ok(if gap_before {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            })
        })
        .unwrap();
        assert_eq!((summary.emitted, summary.next_offset), (1, Some(1)));
        query.limits.output_bytes = filesystem::status::QUERY_RESERVE + full.content.len() - 1;
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(page.next_offset, summary.next_offset);
        assert_eq!(page.content, format!("{first}more offset=1\n"));
        query.offset = summary.next_offset.unwrap();
        assert_eq!(
            grep(&fs, query, &|| false).unwrap().content,
            "\"f:a\":4:hit\n\"f:a\"-5-b\n"
        );
        query.limits.output_bytes = "f:a".len() + "hit".len();
        assert!(matches!(
            grep_with(&fs, query, &|| false, |_| panic!()),
            Err(GrepError::ResultLimit(_))
        ));
        query.limits.output_bytes += 1;
        assert!(matches!(
            grep_with(&fs, query, &|| false, |_| Ok(ControlFlow::Break(()))),
            Err(GrepError::ResultLimit(_))
        ));
        let exact = grep_with(&fs, query, &|| false, |_| Ok(ControlFlow::Continue(()))).unwrap();
        assert_eq!((exact.emitted, exact.next_offset), (1, None));
    }

    #[test]
    fn typed_counts_include_non_text_and_keep_coverage_separate_from_paging() {
        let mut fs = FakeFs::default();
        fs.dirs.insert(
            "".into(),
            vec![
                file("a", "a"),
                file("b", "b"),
                file("c", "c"),
                dir("missing", "missing"),
            ],
        );
        fs.files.insert("a".into(), vec![0xff]);
        fs.files.insert("b".into(), b"hit\nhit\n".to_vec());
        fs.files.insert("c".into(), b"hit\n".to_vec());
        let mut query = options("hit");
        query.mode = GrepMode::Count;
        query.limit = 1;
        let summary = grep_with(&fs, query, &|| false, |item| {
            assert_eq!(item, GrepItem::Count { path: "b", hits: 2 });
            Ok(ControlFlow::Continue(()))
        })
        .unwrap();
        assert_eq!(
            (
                summary.entries_examined,
                summary.files_started,
                summary.content_bytes
            ),
            (4, 3, 13)
        );
        assert_eq!((summary.emitted, summary.next_offset), (1, Some(1)));
        assert!(summary.incomplete.traversal_error);
        let page = grep(&fs, query, &|| false).unwrap();
        assert_eq!(page.incomplete, summary.incomplete);
        assert_eq!(page.content, "2  b\nmore offset=1 incomplete=walk\n");
        query.mode = GrepMode::Files;
        query.limits.scan_files = 2;
        let partial = grep_with(&fs, query, &|| false, |item| {
            assert_eq!(item, GrepItem::File { path: "b" });
            Ok(ControlFlow::Continue(()))
        })
        .unwrap();
        assert!(partial.incomplete.content_budget && partial.next_offset.is_none());
        assert_eq!(
            grep(&fs, query, &|| false).unwrap().content,
            "b\nincomplete budget,walk\n"
        );
    }

    #[test]
    fn cancellation_or_visitor_error_after_a_visit_aborts_the_scan() {
        let mut fs = FakeFs::default();
        fs.files.insert("f".into(), b"hit\nhit\n".to_vec());
        let mut query = options("hit");
        query.path = "f";
        let cancel = std::cell::Cell::new(false);
        let result = grep_with(&fs, query, &|| cancel.get(), |_| {
            assert!(!cancel.replace(true));
            Ok(ControlFlow::Continue(()))
        });
        assert!(matches!(result, Err(GrepError::Cancelled)));
        assert!(matches!(
            grep_with(&fs, query, &|| false, |_| Err(GrepError::Source("visitor"))),
            Err(GrepError::Source("visitor"))
        ));
    }

    #[test]
    fn content_grep_uses_canonical_reversible_path_labels() {
        let fs = FakeFs {
            dirs: std::collections::BTreeMap::from([(
                "".into(),
                vec![file("tab\tname.txt", "tab\tname.txt")],
            )]),
            files: std::collections::BTreeMap::from([("tab\tname.txt".into(), b"hit\n".to_vec())]),
        };
        let page = grep(&fs, options("hit"), &|| false).unwrap();
        assert_eq!(page.content, "\"tab\\tname.txt\":1:hit\n");
    }

    #[test]
    fn escape_only_ambiguous_path_labels() {
        assert_eq!(content_path_label("src/file.rs"), "src/file.rs");
        assert_eq!(content_path_label("src/a:b.rs"), r#""src/a:b.rs""#);
        assert_eq!(content_path_label("tab\tname"), r#""tab\tname""#);
        assert_eq!(content_path_label(" leading"), r#"" leading""#);
        assert_eq!(content_path_label("trailing "), r#""trailing ""#);
    }
}
