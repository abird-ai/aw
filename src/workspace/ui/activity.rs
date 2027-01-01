//! Activity links are local to the displayed transcript, not writer switches.
use super::*;
use crate::workspace::owner::turn_jobs;
use aw::conversation::{Outcome, Turn};
use aw::file_activity::{Observation, Version};
use aw_agent_core::{ToolRecord, ToolStatus};

pub(super) use crate::tui::prompts::Prompts;

pub(super) fn offer_prompts(query: &str, items: &mut Vec<PaletteItem>) {
    if query.is_empty() {
        return;
    }
    let mut add = |filter: Prompts, score| {
        items.push(PaletteItem {
            label: format!("Prompts · {}", filter.label()),
            category: PaletteCategory::Actions,
            description: "Filter Activity and prompt recall · type Prompts plugin:name for a tag"
                .into(),
            shortcut: "Ctrl+P / Ctrl+N".into(),
            target: PaletteTarget::Prompts(filter),
            score,
        });
    };
    for filter in [
        Prompts::All,
        Prompts::UserMessages,
        Prompts::Mine,
        Prompts::UserTurns,
        Prompts::Automation,
        Prompts::Agent,
        Prompts::Unknown,
    ] {
        if let Some(score) = palette_fuzzy_score(&format!("Prompts · {}", filter.label()), query) {
            add(filter, score);
        }
    }
    if let Some((name, tag)) = query.split_once(' ') {
        if name.eq_ignore_ascii_case("prompts") && aw::input_history::Source::valid_tag(tag) {
            add(Prompts::Tag(tag.into()), 0);
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Feed {
    All,
    Problems,
    Prompts(Prompts, Arc<str>),
    File { source: Id, key: Arc<FileKey> },
}

enum Filter {
    Feed(Feed),
    Progress,
    Jobs(Arc<turn_jobs::Check>, Origin),
    Now(Origin, Option<Box<ReturnTab>>),
}

// An unpinned preview can change targets without changing tab ID.
struct ReturnTab {
    tab: aw_workspace::Tab,
    input: bool,
    file_epoch: u64,
    git_epoch: u64,
}

impl ReturnTab {
    fn current(&self, ui: &Ui) -> bool {
        ui.layout
            .tabs
            .get(&self.tab.id)
            .is_some_and(|tab| tab.target == self.tab.target)
            && match self.tab.target {
                Target::File { .. } => self.file_epoch == ui.file_epoch,
                Target::Diff { .. } => self.git_epoch == ui.git_epoch,
                _ => true,
            }
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self::Feed(Feed::All)
    }
}

impl Filter {
    // Validate the source even while the inspector covers its feed.
    fn feed(&self) -> Option<&Feed> {
        match self {
            Self::Feed(feed) => Some(feed),
            Self::Jobs(_, origin) | Self::Now(origin, _) => Some(&origin.feed),
            Self::Progress => None,
        }
    }
}

#[derive(Clone)]
struct Origin {
    feed: Feed,
    tab: Id,
    anchor: Option<Anchor>,
    history: std::sync::Weak<Vec<Turn>>,
    scroll: Viewport,
    horizontal: u16,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Link {
    Now,
    Problems,
    Progress,
    Back,
    Jobs(usize),
    NextJobs,
    Open(Anchor),
}

#[derive(Default)]
pub(super) struct History {
    filter: Filter,
    selected: Option<Selection>,
}

struct Selection {
    tab: Id,
    anchor: Anchor,
    history: std::sync::Weak<Vec<Turn>>,
    destination: Option<Id>,
    pending: bool,
}

#[derive(Default)]
pub(super) struct Rows {
    pub lines: Vec<String>,
    pub links: Vec<(usize, Anchor)>,
    pub file_links: Vec<(usize, Anchor)>,
}

// Model-authored context only, never an approval label or file attribution.
fn execution_description(record: &ToolRecord) -> Option<&str> {
    use aw_tools::{ExecutionClass, OperationId};
    if record.execution_site != "local" || record.authored.is_some() {
        return None;
    }
    let text = record.call.arguments.get("desc")?.as_str()?;
    match OperationId::from_model_name(&record.call.name)?.class() {
        ExecutionClass::Process | ExecutionClass::Graph => {
            aw_tools::ExecutionDescription::validate(text).ok()
        }
        _ => None,
    }
}

fn problem(tool: &ToolRecord) -> bool {
    aw::presentation::tool_tone(Some(tool)) == aw::presentation::ToolTone::Failure
}

type FileEvents<'a> = Vec<(&'a str, &'a Observation)>;

// Compare only with the exact bytes of the open preview. It can predate
// the edit or outlive another write; this says nothing about disk now.
fn preview_match(
    before: Option<Version>,
    after: Version,
    preview: Option<Version>,
) -> &'static str {
    match preview {
        None => "Preview unavailable",
        Some(v) if v == after && Some(v) == before => "Preview matches both · unchanged",
        Some(v) if Some(v) == before => "Preview matches before",
        Some(v) if v == after && before.is_none() => "Preview matches after · before unknown",
        Some(v) if v == after => "Preview matches after",
        Some(_) if before.is_none() => "Preview differs from after · before unknown",
        Some(_) => "Preview matches neither version",
    }
}

// Only after the observation has joined one settled local call. Show the
// independent replacements, never a synthetic diff or another Batch node.
fn edit_pairs<'a>(
    record: &'a ToolRecord,
    event: &Observation,
    path: &str,
) -> Option<Vec<aw_tools::filesystem::exact_edit::Replacement<'a>>> {
    use aw_tools::filesystem::exact_edit::Replacement;
    use serde_json::Value::{Bool, String as Text};

    let mut args = &record.call.arguments;
    if let Some(node) = &event.touch.node {
        let op = args
            .get("ops")?
            .get(node.coordinate.checked_sub(1)?)?
            .as_array()?;
        if op.first()?.as_str()? != "edit" {
            return None;
        }
        args = op.get(1)?;
    }
    if args.get("path")?.as_str()? != path {
        return None;
    }
    let edits = args.get("edits")?.as_array()?;
    if edits.is_empty() || edits.len() > 8 {
        return None;
    }
    let mut budget = 2048usize;
    let mut pairs = Vec::with_capacity(edits.len());
    for item in edits {
        let (old, new, all) = match item.as_array()?.as_slice() {
            [Text(old), Text(new)] => (old, new, false),
            [Text(old), Text(new), Bool(all)] => (old, new, *all),
            _ => return None,
        };
        budget = budget.checked_sub(old.len() + new.len())?;
        if old.is_empty() {
            return None;
        }
        if old != new {
            pairs.push(Replacement { old, new, all });
        }
    }
    (!pairs.is_empty()).then_some(pairs)
}

#[derive(Default)]
struct FileRows<'a> {
    actor: &'a str,
    calls: BTreeMap<(u64, &'a str), FileEvents<'a>>,
    incomplete: bool,
    shown: usize,
    single: bool,
    preview: Option<Version>,
}

impl<'a> FileRows<'a> {
    fn from_activity(
        activity: &'a aw::file_activity::Activity,
        actor: &'a str,
        only: Option<&str>,
    ) -> Self {
        let mut result = Self {
            actor,
            incomplete: activity.incomplete,
            single: only.is_some(),
            ..Self::default()
        };
        for (path, timeline) in activity.paths() {
            if only.is_some_and(|file| path != file) {
                continue;
            }
            result.incomplete |= timeline.omitted;
            for event in &timeline.events {
                let touch = &event.touch;
                result
                    .calls
                    .entry((touch.turn, &touch.call))
                    .or_default()
                    .push((path, event));
            }
        }
        result
    }

    fn append(&mut self, lines: &mut Vec<String>, turn: &Turn, record: &ToolRecord) {
        let Some(events) = self.calls.get(&(turn.id, record.call.id.as_str())) else {
            return;
        };
        if turn
            .actor
            .as_ref()
            .is_none_or(|actor| actor.as_str() != self.actor)
            || record.execution_site != "local"
            || record.authored.is_some()
            || turn
                .tool_records
                .iter()
                .filter(|r| r.call.id == record.call.id)
                .count()
                != 1
        {
            self.incomplete = true;
            return;
        }
        for &(path, event) in events {
            let touch = &event.touch;
            let parent = if touch.node.is_some() {
                "batch"
            } else {
                touch.operation
            };
            // Mixed Batches retain the parent's failure and only the
            // independently observed successful nodes underneath it.
            let settled = match (&record.status, record.output.as_ref()) {
                (ToolStatus::Succeeded, Some(out)) => !out.is_error,
                (ToolStatus::Failed, Some(out)) => touch.node.is_some() && out.is_error,
                _ => false,
            };
            if self.shown >= 128 || !settled || record.call.name != parent {
                self.incomplete = true;
                continue;
            }
            let path = if path.is_empty() { "." } else { path };
            let node = touch.node.as_ref().map_or_else(String::new, |n| {
                format!(" · node {} · Job {}", n.coordinate, n.job)
            });
            lines.push(format!(
                "    ↳ {} · {}{}",
                touch.operation,
                aw_editor::display(path),
                node
            ));
            if self.single {
                if let Some((before, after)) = event.versions {
                    if touch.operation == "edit" && before.is_some_and(|v| v != after) {
                        if let Some(pairs) = edit_pairs(record, event, path) {
                            for pair in pairs {
                                let all = if pair.all { " all" } else { "" };
                                lines.push(format!("      Replace{all} {:?}", pair.old));
                                lines.push(format!("      With {:?}", pair.new));
                            }
                        } else {
                            lines.push("      Replacement details omitted · Enter for call".into());
                        }
                    }
                    let label = preview_match(before, after, self.preview);
                    lines.push(format!("      {label}"));
                }
            }
            self.shown += 1;
        }
    }
}

// Format the compiled rule, never the proposed arguments. Preserve grouping
// when the operator changes, without nesting long chains of the same operator.
fn dependency_rule(line: &mut String, expr: &aw_tools::filesystem::batch::Expr) {
    use aw_tools::filesystem::batch::{Expr, Predicate};
    use std::fmt::Write as _;
    match expr {
        Expr::Root => {}
        Expr::Atom { step, predicate } => {
            let label = match predicate {
                Predicate::Complete => "complete",
                Predicate::Ok => "ok",
                Predicate::Unchanged => "unchanged",
                Predicate::More => "more",
                Predicate::Incomplete => "incomplete",
                Predicate::Fail => "fail",
                Predicate::Mixed => "mixed",
                Predicate::Unknown => "unknown",
                Predicate::Skip => "skip",
                Predicate::Terminal => "terminal",
            };
            write!(line, "{step}: {label}").unwrap();
        }
        Expr::And(left, right) | Expr::Or(left, right) => {
            let operator = if matches!(expr, Expr::And(..)) {
                " and "
            } else {
                " or "
            };
            for (prefix, child) in [("", left.as_ref()), (operator, right.as_ref())] {
                let group = matches!(
                    (expr, child),
                    (Expr::And(..), Expr::Or(..)) | (Expr::Or(..), Expr::And(..))
                );
                line.push_str(prefix);
                if group {
                    line.push('(');
                }
                dependency_rule(line, child);
                if group {
                    line.push(')');
                }
            }
        }
    }
}

impl Rows {
    fn job_details(&mut self, job: &turn_jobs::Job, width: u16) {
        use aw_tools::filesystem::{batch::Expr, job::NodeState, job_manager::PendingCondition};
        use std::fmt::Write as _;

        let root = &job.root;
        let settlement = if root.settled { "settled" } else { "unsettled" };
        let mut heading = format!(
            "{:?} · {} · {settlement} · {}/{} finished",
            root.kind,
            root.state.as_str(),
            root.finished,
            root.total
        );
        let retention = job
            .details
            .as_ref()
            .map(|details| match details.outstanding {
                Some(pending) => format!(
                    "Owner retention · {} B unacked · {} pending streams",
                    pending.unacked_bytes, pending.pending_streams
                ),
                None => "Owner retention unavailable".into(),
            });
        // Keep a single-node Job compact on wide pages. On narrow ones
        // keep the whole reference together before the additional facts.
        let mut retention = retention.as_deref();
        if let Some(text) =
            retention.filter(|s| heading.width() + 3 + s.width() <= usize::from(width))
        {
            heading.push_str(" · ");
            heading.push_str(text);
            retention = None;
        }
        self.lines.extend(wrap(&heading, width));
        self.lines.extend(wrap(root.job_ref.as_str(), width));
        let Some(details) = &job.details else {
            self.lines.extend(wrap("  Details unavailable", width));
            return;
        };
        if let Some(text) = retention {
            self.lines.extend(wrap(text, width));
        }
        for (index, step) in details.nodes.iter().enumerate() {
            let node = &step.status;
            let mut line = match root.kind {
                aw_control::FiniteJobKind::Graph => format!("  Node {} · ", index + 1),
                aw_control::FiniteJobKind::Process => "  ".to_owned(),
            };
            line.push_str(node.tool.name());
            line.push_str(" · ");
            if node.journal_unknown {
                line.push_str("journal unknown");
            } else {
                match node.state {
                    NodeState::Pending => line.push_str("pending"),
                    NodeState::Claimed { .. } => line.push_str("claimed"),
                    NodeState::Running { .. } => line.push_str("running"),
                    NodeState::Terminal { status, .. } => {
                        line.push_str("terminal · ");
                        line.push_str(status.primary.as_str());
                        if status.more {
                            line.push_str(" · more");
                        }
                        if status.incomplete {
                            line.push_str(" · incomplete");
                        }
                    }
                }
            }
            // The owner evaluated the condition at this revision. A met
            // condition alone says nothing about capacity or permission.
            if !matches!(step.when, Expr::Root) {
                line.push_str(" · depends on ");
                dependency_rule(&mut line, &step.when);
                match &step.condition {
                    Some(PendingCondition::AwaitingResults(missing)) => {
                        line.push_str(" · awaiting results from");
                        for n in missing {
                            write!(line, " {n}").unwrap();
                        }
                    }
                    Some(PendingCondition::Met) => line.push_str(" · condition met"),
                    Some(PendingCondition::Unmet) => line.push_str(" · condition not met"),
                    None => {}
                }
            }
            self.lines.extend(wrap(&line, width));
            if let Some(process) = node.terminal {
                self.lines.extend(wrap(
                    &format!("    Process record · {}", process.status_detail()),
                    width,
                ));
                self.lines.extend(wrap(
                    &format!(
                        "    Observed · stdout {} B · stderr {} B",
                        process.output.stdout.observed_bytes, process.output.stderr.observed_bytes
                    ),
                    width,
                ));
            }
        }
    }

    fn turn_jobs(check: &turn_jobs::Check, turn: &Turn, width: u16) -> Self {
        let anchor = Anchor {
            turn: check.index,
            tool: None,
        };
        let mut rows = Self::default();
        rows.links.push((0, anchor));
        rows.lines
            .extend(wrap(&format!("  Turn {} · Local Jobs", turn.id), width));
        match check.page.get() {
            None => rows.lines.extend(wrap("Checking published Jobs…", width)),
            Some(None) => rows.lines.extend(wrap(
                "Jobs unavailable · requires the original local owner and current access",
                width,
            )),
            Some(Some(page)) => {
                rows.lines
                    .extend(wrap("Published roots at last check · status only", width));
                if page.jobs.is_empty() {
                    rows.lines
                        .extend(wrap("No published Jobs on this page", width));
                }
                for job in &page.jobs {
                    rows.job_details(job, width);
                }
                if check.has_next() {
                    rows.lines
                        .extend(wrap("More Jobs may be available · n Next page", width));
                }
            }
        }
        rows
    }

    fn tools(
        &mut self,
        tools: &[ToolRecord],
        problems: bool,
        origin: Option<(usize, &Turn)>,
        files: &mut FileRows<'_>,
    ) {
        for (index, record) in tools.iter().enumerate() {
            if problems && !problem(record) {
                continue;
            }
            let parent = self.lines.len();
            let status = crate::tui::agent_chrome::factual_tool_status(record);
            if let Some((_, source)) = origin.filter(|_| files.single) {
                if !files
                    .calls
                    .contains_key(&(source.id, record.call.id.as_str()))
                {
                    continue;
                }
                // A Batch summary may mention other files. Show just the
                // parent status and independently matched nodes here.
                self.lines.push(format!(
                    "  Turn {} · {} · {status}",
                    source.id, record.call.name
                ));
            } else {
                let mut line = format!(
                    "  {status:<13}{}  ·  {}",
                    chrome::caption(&aw::presentation::tool_label(record), 64),
                    chrome::caption(&record.execution_site, 64),
                );
                if let Some(desc) = execution_description(record) {
                    line.push_str("  ·  ");
                    line.push_str(&chrome::caption(desc, 128));
                }
                self.lines.push(line);
            }
            if let Some((turn, source)) = origin {
                let anchor = Anchor {
                    turn,
                    tool: Some(source.tool_records.len() - tools.len() + index),
                };
                files.append(&mut self.lines, source, record);
                if files.single && self.lines.len() == parent + 1 {
                    self.lines.pop();
                    continue;
                }
                self.links.push((parent, anchor));
                self.file_links
                    .extend((parent + 1..self.lines.len()).map(|row| (row, anchor)));
            }
        }
    }
}

impl Ui {
    pub(super) fn foreground_status(&self) -> String {
        use aw_tools_adapter::wait::Wait;
        if let Some(reason) = self
            .snapshot
            .live_wait
            .filter(|_| self.snapshot.busy && !self.snapshot.fatal)
        {
            let cause = match reason {
                Wait::Settlement => "Job settlement",
                Wait::Revision => "a revision change",
                Wait::Snapshot => "a Job status snapshot",
                Wait::Output => "Job output",
                Wait::GraphResult => "Graph settlement",
                Wait::ChildTurn => "the child Agent’s first Turn",
            };
            return format!("Waiting for {cause}");
        }
        let mut running = self
            .snapshot
            .live_tools
            .iter()
            .filter(|record| record.status == ToolStatus::Running);
        match (running.next(), running.next()) {
            (None, _) => chrome::caption(&self.snapshot.status, 128),
            (Some(tool), None) => format!(
                "Running {} · {}",
                aw::presentation::tool_label(tool),
                aw_editor::display(&tool.execution_site)
            ),
            _ => format!("{} tool calls running", running.count() + 2),
        }
    }

    fn now_rows(&self, width: u16) -> Rows {
        let s = &self.snapshot;
        let mut rows = Rows::default();
        let lines = &mut rows.lines;
        if s.fatal {
            lines.extend(wrap(
                "Owner failed · inspect effects before continuing",
                width,
            ));
            return rows;
        }
        if s.needs_inspection {
            lines.extend(wrap(
                "Inspection required · no effects acknowledged here",
                width,
            ));
        }
        if s.busy {
            lines.extend(wrap(&self.foreground_status(), width));
        } else if s.state_pending {
            lines.push("Owner update pending".into());
        }
        if s.live_tools_limited {
            lines.push("Some calls omitted".into());
        }
        if !s.live_tools.is_empty() {
            for (title, running) in [("Running", true), ("Recently finished", false)] {
                let mut calls = s
                    .live_tools
                    .iter()
                    .rev()
                    .filter(|r| (r.status == ToolStatus::Running) == running)
                    .peekable();
                if calls.peek().is_none() {
                    continue;
                }
                lines.push(title.into());
                for call in calls.take(if running { s.live_tools.len() } else { 4 }) {
                    let status = crate::tui::agent_chrome::factual_tool_status(call);
                    let name = chrome::caption(&aw::presentation::tool_label(call), 64);
                    let site = chrome::caption(&call.execution_site, 64);
                    lines.extend(wrap(&format!("  {name} · {site} · {status}"), width));
                    if let Some(desc) = execution_description(call) {
                        lines.extend(wrap(&format!("    {desc}"), width));
                    }
                }
            }
        } else if !s.busy && !s.state_pending && !s.needs_inspection {
            lines.push("No foreground work".into());
        }
        // These are the Agent's bindings, not the focused Files or terminal path.
        lines.extend(wrap(
            &format!(
                "Agent tools · {} · mode {}",
                chrome::caption(&s.execution_site, 128),
                s.tools
            ),
            width,
        ));
        if s.execution_site == "local" {
            let directory = chrome::caption(&s.working_directory.to_string_lossy(), 1024);
            lines.extend(wrap(&format!("Working in · {directory}"), width));
            match s.agent_root.as_deref() {
                Some(root) if root != s.working_directory => {
                    let root = chrome::caption(&root.to_string_lossy(), 1024);
                    lines.extend(wrap(&format!("Tool root · {root}"), width));
                }
                None => lines.push("Tool root unavailable".into()),
                _ => {}
            }
        }
        // A saved Turn is a link into history, not a live dependency.
        let turn = if s.needs_inspection {
            s.turns
                .iter()
                .enumerate()
                .rev()
                .take(64)
                .find(|(_, t)| t.needs_reconciliation)
        } else {
            s.turns.iter().enumerate().next_back()
        };
        if let Some((index, turn)) = turn {
            rows.links.push((
                lines.len(),
                Anchor {
                    turn: index,
                    tool: None,
                },
            ));
            let status = if turn.needs_reconciliation {
                "Needs inspection".into()
            } else {
                format!("{:?}", turn.outcome)
            };
            lines.push(format!("  Turn {} · {status} · History", turn.id));
        }
        rows
    }

    pub(super) fn show_prompts(&mut self, filter: Prompts) {
        self.search_prompts(filter, "");
    }

    pub(super) fn search_prompts(&mut self, filter: Prompts, search: &str) {
        self.set_activity_filter(Filter::Feed(Feed::Prompts(filter, search.into())));
        self.open(Target::Activity);
    }

    pub(super) fn prompt_view(&self) -> aw::input_history::View<'_> {
        match self.activity.filter.feed() {
            Some(Feed::Prompts(prompts, _)) => prompts.view(&self.snapshot.actor),
            _ => aw::input_history::View::All,
        }
    }

    fn prompt_rows(&self, filter: &Prompts, search: &str, width: u16) -> Rows {
        let s = &self.snapshot;
        let mut rows = Rows::default();
        rows.lines.push(format!(
            "{} · Ctrl+P / Ctrl+N in the composer",
            filter.label()
        ));
        if !search.is_empty() {
            rows.lines.push(format!(
                "Containing · {}",
                chrome::caption(search, width.saturating_sub(13))
            ));
        }
        let (recent, more) = filter.recent(&s.inputs, &s.turns, &s.actor, search);
        if more {
            rows.lines
                .push("Showing the latest 64 matching inputs".into());
        }
        if recent.is_empty() {
            rows.lines
                .push("No matching inputs · saved history without a source is Unknown".into());
        }
        let mut recent = recent.into_iter().rev().peekable();
        while let Some(item) = recent.next() {
            let turn = item.turn;
            if rows
                .links
                .last()
                .is_none_or(|(_, a)| a.turn != item.turn_index)
            {
                rows.links.push((
                    rows.lines.len(),
                    Anchor {
                        turn: item.turn_index,
                        tool: None,
                    },
                ));
                rows.lines.push(format!("  Turn {}", turn.id));
            }
            let source = format!("    {:?} · ", item.source.origin());
            rows.lines.push(format!(
                "{source}{}",
                chrome::caption(
                    &crate::tui::prompts::excerpt(item.text, search),
                    width.saturating_sub(source.width() as u16)
                )
            ));
            if *filter == Prompts::UserTurns
                && recent
                    .peek()
                    .is_none_or(|next| next.turn_index != item.turn_index)
            {
                for record in turn.tool_records.iter().take(4) {
                    rows.lines.push(format!(
                        "    Tool · {} · {:?}",
                        chrome::caption(&record.call.name, width.saturating_sub(24)),
                        record.status
                    ));
                }
                if turn.tool_records.len() > 4 {
                    rows.lines.push("    More tools in Conversation".into());
                }
                if !turn.answer.is_empty() {
                    rows.lines.push(format!(
                        "    Reply · {}",
                        chrome::caption(&turn.answer, width.saturating_sub(12))
                    ));
                }
            }
        }
        rows
    }

    pub(super) fn activity_rows(&self, width: u16) -> Rows {
        let s = &self.snapshot;
        if let Filter::Feed(Feed::Prompts(filter, search)) = &self.activity.filter {
            return self.prompt_rows(filter, search, width);
        }
        if matches!(self.activity.filter, Filter::Now(..)) {
            return self.now_rows(width);
        }
        let mut result = Rows::default();
        if let Filter::Jobs(check, _) = &self.activity.filter {
            if let Some(turn) = s.turns.get(check.index).filter(|_| check.current(s)) {
                // Leave room for the output inset and the scrollbar. Never
                // clip a character from a wrapped canonical reference.
                let inset = u16::from(self.ui_config.workspace_output_padding) + 1;
                return Rows::turn_jobs(check, turn, width.saturating_sub(inset).max(1));
            }
            result.lines.push("Turn history changed · Esc Back".into());
            return result;
        }
        if self.showing_progress() {
            if let Some(report) = self.session_report() {
                result.links.push((
                    0,
                    Anchor {
                        turn: report.index,
                        tool: None,
                    },
                ));
                result.lines.push(format!(
                    "  Turn {} · Agent report",
                    s.turns[report.index].id
                ));
                result.lines.push(String::new());
                result.lines.push("Summary".into());
                result.lines.extend(wrap(&report.summary, width));
                result.lines.push(String::new());
                result.lines.push(report.meter(width));
                for (done, label) in &report.tasks {
                    let mark = if *done { "[x]" } else { "[ ]" };
                    result.lines.extend(wrap(&format!("{mark} {label}"), width));
                }
            } else {
                result.lines.extend(wrap(
                    "No recent Agent report. Ask the Agent to end its reply with a ## Summary heading and short paragraph, then ## Todo and a flat checklist:\n\n- [x] Finished task\n- [ ] Next task\n\nF1 → Draft progress request inserts an editable example in an empty composer. Only completed replies count.",
                    width,
                ));
            }
            return result;
        }
        let problems = matches!(self.activity.filter, Filter::Feed(Feed::Problems));
        let activity = s.observations(&self.file_scopes);
        let only = match self.activity.filter.feed() {
            Some(Feed::File { source, key }) => {
                if !self.same_observed_file(*source, key) {
                    result
                        .lines
                        .push("File activity unavailable · f All".into());
                    return result;
                }
                Some(key.as_ref())
            }
            _ => None,
        };
        let mut files = activity
            .map(|(_, activity)| {
                FileRows::from_activity(activity, &s.actor, only.map(|key| key.path.as_str()))
            })
            .unwrap_or_default();
        if let Some(key) = only {
            files.preview = self.files.get(key).and_then(|preview| preview.version);
        }
        let mut remaining = 128;
        let mut history = Vec::new();
        for (index, turn) in s.turns.iter().enumerate().rev().take(64) {
            if remaining == 0 {
                break;
            }
            let skip = turn.tool_records.len().saturating_sub(remaining);
            let tools = &turn.tool_records[skip..];
            remaining -= tools.len();
            history.push((index, turn, tools));
        }
        if history.len() < s.turns.len()
            || history
                .last()
                .is_some_and(|(_, turn, tools)| tools.len() < turn.tool_records.len())
        {
            result
                .lines
                .push("Earlier history omitted · see Conversation".into());
        }
        for (index, turn, tools) in history.into_iter().rev() {
            if files.single {
                result.tools(tools, false, Some((index, turn)), &mut files);
                continue;
            }
            if problems
                && turn.outcome == Outcome::Completed
                && !turn.needs_reconciliation
                && !tools.iter().any(problem)
            {
                continue;
            }
            result.links.push((
                result.lines.len(),
                Anchor {
                    turn: index,
                    tool: None,
                },
            ));
            let outcome = if turn.needs_reconciliation {
                "Needs inspection".into()
            } else {
                format!("{:?}", turn.outcome)
            };
            let label = format!("  Turn {} · {outcome}", turn.id);
            let available = width.saturating_sub(label.width() as u16 + 5);
            result.lines.push(if available >= 8 {
                format!("{label} · {}", chrome::caption(&turn.prompt, available))
            } else {
                label
            });
            result.tools(tools, problems, Some((index, turn)), &mut files);
        }
        if problems && result.links.is_empty() {
            result
                .lines
                .push("No problems in recent turns · f Show all".into());
        }
        if let Some((reader, _)) = activity
            .filter(|(reader, _)| files.shown > 0 && *reader.scope_id() != ScopeId::launch())
        {
            result.lines.push(format!(
                "Files · {}",
                self.file_scope_label(reader.scope_id())
            ));
        }
        if !problems {
            files.incomplete |= files.shown != files.calls.values().map(Vec::len).sum::<usize>();
            if files.shown > 0 || files.incomplete {
                result.lines.push(
                    if files.incomplete {
                        "Local file observations · some paths or calls omitted"
                    } else {
                        "Local files · during prompts only, no shell or restored history"
                    }
                    .into(),
                );
            }
            if files.single {
                return result;
            }
            if !s.activity.is_empty() {
                result.lines.push("Recent events".into());
                result
                    .lines
                    .extend(s.activity.iter().map(|line| chrome::caption(line, 256)));
            }
            if let Some(rail) = &s.event_rail {
                for notice in rail.notices() {
                    let text: String = notice
                        .lines
                        .iter()
                        .flat_map(|row| &row.spans)
                        .map(|span| aw::presentation::safe_text(&span.text))
                        .collect();
                    if !text.is_empty() {
                        result
                            .lines
                            .extend(wrap(&format!("• {text}"), width.max(1)));
                    }
                }
            }
        }
        if s.needs_inspection || s.busy || !s.live_tools.is_empty() {
            let status = if s.needs_inspection {
                "Needs inspection".into()
            } else if s.busy {
                self.foreground_status()
            } else {
                "Latest tools".into()
            };
            result
                .lines
                .push(chrome::caption(&format!("Now · {status}"), width));
            result.tools(
                &s.live_tools[s.live_tools.len().saturating_sub(16)..],
                false,
                None,
                &mut files,
            );
        }
        if result.lines.is_empty() {
            result
                .lines
                .push("No activity yet. Turns and tool results will appear here.".into());
        }
        result
    }

    fn selection(&self) -> Option<&Selection> {
        self.activity.selected.as_ref().filter(|link| {
            link.history.ptr_eq(&Arc::downgrade(&self.snapshot.turns))
                && self
                    .layout
                    .tabs
                    .get(&link.tab)
                    .is_some_and(|tab| tab.target == Target::Activity)
        })
    }

    pub(super) fn selected_activity_link(&self, tab: Id) -> Option<Anchor> {
        self.selection()
            .filter(|link| link.tab == tab)
            .map(|link| link.anchor)
    }

    pub(super) fn activity_bar(&mut self, frame: &mut Frame<'_>, tab: Id, area: &mut Rect) {
        if area.height < 3 {
            return;
        }
        let bar = chrome::take_rows(area, 1);
        let (filter, action, link) = match &self.activity.filter {
            Filter::Jobs(check, _) => (
                "Esc Back",
                if check.continued() {
                    "b First page"
                } else {
                    "b Recheck"
                },
                Link::Jobs(check.index),
            ),
            Filter::Now(..) => ("Esc Back", "w History", Link::Now),
            Filter::Feed(Feed::Problems) => ("Problems · f All", "p Progress", Link::Progress),
            Filter::Feed(Feed::Prompts(..)) => ("Prompts · f All", "p Progress", Link::Progress),
            Filter::Feed(Feed::File { .. }) => ("File · f All", "Esc Back", Link::Back),
            Filter::Feed(Feed::All) => ("All · f Problems", "p Progress", Link::Progress),
            Filter::Progress => ("Progress · f Problems", "p All", Link::Progress),
        };
        let checking = matches!(self.activity.filter, Filter::Jobs(..));
        let now = matches!(self.activity.filter, Filter::Now(..));
        let keys = if checking {
            "Enter Open turn"
        } else if now {
            "↑↓ Select   Enter Open saved turn"
        } else {
            "w Now   ↑↓ Select   Enter Open turn/tool"
        };
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        frame.render_widget(
            Paragraph::new(format!("{filter}   {action}   {keys}"))
                .style(Style::default().fg(palette.muted)),
            bar,
        );
        if area.height >= 6 && !self.showing_progress() && !now {
            let line = chrome::take_rows(area, 1);
            let action = if checking {
                self.jobs_view(tab).filter(|c| c.has_next()).map(|_| {
                    (
                        "n Next page".to_owned(),
                        Link::NextJobs,
                        "status only · no output or waits",
                    )
                })
            } else {
                self.jobs_target(tab).map(|index| {
                    (
                        format!("b Jobs for Turn {}", self.snapshot.turns[index].id),
                        Link::Jobs(index),
                        "published roots only · no waits",
                    )
                })
            };
            let label = if let Some((label, link, hint)) = action {
                self.hit(
                    Rect {
                        width: line.width.min(label.width() as u16),
                        ..line
                    },
                    Hit::Activity {
                        tab,
                        link,
                        generation: self.snapshot.generation,
                    },
                );
                format!("{label} · {hint}")
            } else if self.snapshot.fatal {
                "Jobs unavailable · owner failed".into()
            } else if self.snapshot.check_owner_idle().is_err() {
                "Jobs: owner busy · check when idle".into()
            } else if checking {
                "No output, controls or waits in this view".into()
            } else {
                "Select a row to check Jobs for its Turn".into()
            };
            frame.render_widget(
                Paragraph::new(label).style(Style::default().fg(palette.muted)),
                line,
            );
        }
        let mut x = bar.x;
        let first = if checking || now {
            Link::Back
        } else {
            Link::Problems
        };
        let now_link = (!checking && !now).then_some(("w Now", Link::Now));
        for (label, link) in [(filter, first), (action, link)]
            .into_iter()
            .chain(now_link)
        {
            if x >= bar.right() {
                break;
            }
            let width = (bar.right() - x).min(label.width() as u16);
            self.hit(
                Rect::new(x, bar.y, width, 1),
                Hit::Activity {
                    tab,
                    link,
                    generation: self.snapshot.generation,
                },
            );
            x += width + 3;
        }
    }

    // An automatic refresh would replace the history under the inspected page.
    pub(super) fn inspecting_jobs(&self) -> bool {
        matches!(&self.activity.filter, Filter::Jobs(_, origin)
            if self.layout.active(self.layout.focused).is_some_and(|tab| tab.id == origin.tab && tab.target == Target::Activity))
    }

    fn jobs_view(&self, tab: Id) -> Option<&turn_jobs::Check> {
        match &self.activity.filter {
            Filter::Jobs(check, origin) if origin.tab == tab && check.current(&self.snapshot) => {
                Some(check)
            }
            _ => None,
        }
    }

    fn jobs_target(&self, tab: Id) -> Option<usize> {
        self.snapshot.check_owner_idle().ok()?;
        match &self.activity.filter {
            Filter::Jobs(..) => self
                .jobs_view(tab)
                .filter(|c| c.page.get().is_some())
                .map(|c| c.index),
            Filter::Feed(Feed::All) => self
                .selected_activity_link(tab)
                .map(|a| a.turn)
                .or_else(|| self.snapshot.turns.len().checked_sub(1)),
            // A filtered feed may not contain the latest Turn.
            Filter::Feed(_) => self.selected_activity_link(tab).map(|a| a.turn),
            Filter::Progress | Filter::Now(..) => None,
        }
    }

    pub(super) fn jobs_key(&self, key: KeyEvent) -> Option<(Id, turn_jobs::Check)> {
        let tab = self.layout.active(self.layout.focused)?;
        if !key.modifiers.is_empty() || tab.target != Target::Activity {
            return None;
        }
        let check = match key.code {
            KeyCode::Char('b') => turn_jobs::Check::new(&self.snapshot, self.jobs_target(tab.id)?),
            KeyCode::Char('n') => self.jobs_view(tab.id)?.next(&self.snapshot)?,
            _ => return None,
        };
        Some((tab.id, check))
    }

    pub(super) fn check_turn_jobs(&mut self, worker: &Worker, tab: Id, check: turn_jobs::Check) {
        let check = Arc::new(check);
        if self.owner(worker, Command::TurnJobs(Arc::downgrade(&check)), false)
            && check.current(&self.snapshot)
        {
            self.show_turn_jobs(tab, check);
        }
    }

    fn activity_origin(&self, tab: Id, fallback: Option<Anchor>) -> Origin {
        Origin {
            feed: self.activity.filter.feed().cloned().unwrap_or(Feed::All),
            tab,
            anchor: self.selected_activity_link(tab).or(fallback),
            history: Arc::downgrade(&self.snapshot.turns),
            scroll: self
                .scroll
                .get(&tab)
                .copied()
                .unwrap_or_else(Viewport::following_end),
            horizontal: self.horizontal.get(&tab).copied().unwrap_or_default(),
        }
    }

    pub(super) fn show_now(&mut self) {
        let from = self
            .layout
            .active(self.layout.focused)
            .filter(|t| t.target != Target::Activity)
            .map(|t| {
                Box::new(ReturnTab {
                    tab: t.clone(),
                    input: self.input && t.target == Target::Conversation,
                    file_epoch: self.file_epoch,
                    git_epoch: self.git_epoch,
                })
            });
        self.open(Target::Activity);
        let Some(tab) = self
            .layout
            .active(self.layout.focused)
            .filter(|t| t.target == Target::Activity)
        else {
            return;
        };
        let tab = tab.id;
        let origin = match &mut self.activity.filter {
            Filter::Now(origin, previous) if origin.tab == tab => {
                if from.is_some() {
                    *previous = from;
                }
                return;
            }
            Filter::Jobs(_, origin) if origin.tab == tab => origin.clone(),
            _ => self.activity_origin(tab, None),
        };
        self.set_activity_filter(Filter::Now(origin, from));
        self.scroll.entry(tab).or_default().home();
    }

    fn toggle_now(&mut self) {
        if matches!(self.activity.filter, Filter::Now(..)) {
            self.leave_inspector(false);
        } else {
            self.show_now();
        }
    }

    fn show_turn_jobs(&mut self, tab: Id, check: Arc<turn_jobs::Check>) {
        let turn = Anchor {
            turn: check.index,
            tool: None,
        };
        let origin = match &self.activity.filter {
            Filter::Progress | Filter::Now(..) => return,
            Filter::Jobs(_, origin) => origin.clone(),
            Filter::Feed(_) => self.activity_origin(tab, Some(turn)),
        };
        self.set_activity_filter(Filter::Jobs(check, origin));
        self.select_activity(tab, turn);
        self.scroll.entry(tab).or_default().home();
    }

    fn select_activity(&mut self, tab: Id, anchor: Anchor) {
        self.activity.selected = Some(Selection {
            tab,
            anchor,
            history: Arc::downgrade(&self.snapshot.turns),
            destination: None,
            pending: false,
        });
    }

    pub(super) fn showing_progress(&self) -> bool {
        matches!(self.activity.filter, Filter::Progress)
    }

    pub(super) fn show_activity(&mut self, progress: bool) {
        if progress {
            self.set_activity_filter(Filter::Progress);
        } else if matches!(
            self.activity.filter,
            Filter::Jobs(..) | Filter::Now(..) | Filter::Progress | Filter::Feed(Feed::File { .. })
        ) {
            self.set_activity_filter(Filter::default());
        }
        self.open(Target::Activity);
    }

    fn toggle_problems(&mut self) {
        self.set_activity_filter(
            if matches!(
                self.activity.filter,
                Filter::Feed(Feed::Problems | Feed::File { .. } | Feed::Prompts(..))
            ) {
                Filter::default()
            } else {
                Filter::Feed(Feed::Problems)
            },
        );
    }

    fn set_activity_filter(&mut self, filter: Filter) {
        match (&self.activity.filter, &filter) {
            (Filter::Progress, Filter::Progress) => return,
            (Filter::Feed(a), Filter::Feed(b)) if a == b => return,
            _ => {}
        }
        let prompts = |feed: Option<&Feed>| matches!(feed, Some(Feed::Prompts(..)));
        if (prompts(self.activity.filter.feed()) || prompts(filter.feed()))
            && self.activity.filter.feed() != filter.feed()
        {
            if let Err(error) = self.composer.restore_scratch(&mut self.draft) {
                self.notice = error.to_string();
            }
        }
        self.activity.filter = filter;
        self.invalidate_activity_rows();
    }

    // A grant can disappear without changing the owner's generation.
    pub(super) fn retire_observation_rows(&mut self) {
        if matches!(self.activity.filter.feed(), Some(Feed::File { .. })) {
            self.clear_activity_context();
        } else if matches!(self.activity.filter, Filter::Feed(_)) {
            self.invalidate_activity_rows();
        }
    }

    fn invalidate_activity_rows(&mut self) {
        self.hit_regions
            .retain(|r| !matches!(r.hit, Hit::Activity { .. }));
        self.activity.selected = None;
        let tabs: Vec<_> = self
            .layout
            .tabs
            .values()
            .filter(|tab| tab.target == Target::Activity)
            .map(|tab| tab.id)
            .collect();
        for tab in tabs {
            self.forget_projection(tab);
        }
    }

    pub(super) fn activity_click(
        &mut self,
        tab: Id,
        link: Link,
        generation: u64,
    ) -> Option<turn_jobs::Check> {
        let group = self.layout.group_for(tab)?;
        if self.snapshot.generation != generation
            || !self
                .layout
                .active(group)
                .is_some_and(|active| active.id == tab && active.target == Target::Activity)
        {
            return None;
        }
        self.apply(Action::Focus(group));
        match link {
            Link::Jobs(index) => {
                return (self.jobs_target(tab) == Some(index))
                    .then(|| turn_jobs::Check::new(&self.snapshot, index))
            }
            Link::NextJobs => return self.jobs_view(tab)?.next(&self.snapshot),
            Link::Open(anchor) => {
                self.select_activity(tab, anchor);
                self.open_activity_link(tab);
            }
            Link::Now => self.toggle_now(),
            Link::Progress => self.toggle_progress(),
            Link::Back => {
                self.back_to_activity();
            }
            Link::Problems => self.toggle_problems(),
        }
        None
    }

    fn toggle_progress(&mut self) {
        self.set_activity_filter(if self.showing_progress() {
            Filter::default()
        } else {
            Filter::Progress
        });
    }

    pub(super) fn activity_key(&mut self, key: KeyEvent) -> bool {
        let Some(tab) = self.layout.active(self.layout.focused) else {
            return false;
        };
        if tab.target != Target::Activity || !key.modifiers.is_empty() {
            return false;
        }
        let tab = tab.id;
        match key.code {
            KeyCode::Char('f') => self.toggle_problems(),
            KeyCode::Char('w') => self.toggle_now(),
            KeyCode::Char('p') => self.toggle_progress(),
            KeyCode::Enter => self.open_activity_link(tab),
            // Jobs has one link at the top. Let the text viewport scroll.
            KeyCode::Up | KeyCode::Down if !matches!(self.activity.filter, Filter::Jobs(..)) => {
                let Some(view) = self
                    .rendered
                    .get(&tab)
                    .filter(|v| v.revision == self.snapshot.generation)
                else {
                    return false;
                };
                let links = &view.activity_links;
                if links.is_empty() {
                    return false;
                }
                let current = self
                    .selected_activity_link(tab)
                    .and_then(|anchor| links.iter().position(|(_, target)| *target == anchor));
                let index = if key.code == KeyCode::Up {
                    current.unwrap_or(links.len()).saturating_sub(1)
                } else {
                    current.map_or(0, |n| (n + 1).min(links.len() - 1))
                };
                let (row, anchor) = links[index];
                self.select_activity(tab, anchor);
                self.scroll
                    .entry(tab)
                    .or_default()
                    .jump_to(row, SCROLLOFF_ROWS);
            }
            _ => return false,
        }
        true
    }

    fn open_activity_link(&mut self, tab: Id) {
        if self.selected_activity_link(tab).is_none() {
            self.notice = "Select a recent turn or tool with ↑ or ↓".into();
            return;
        }
        self.chrome.leave_dashboard(self.group());
        self.open(Target::Conversation);
        let Some(destination) = self
            .layout
            .active(self.layout.focused)
            .filter(|t| t.target == Target::Conversation)
        else {
            return;
        };
        self.input = false;
        let link = self.activity.selected.as_mut().expect("selected turn");
        link.destination = Some(destination.id);
        link.pending = true;
        self.notice.clear();
    }

    pub(super) fn activity_anchor(&mut self, tab: Id, starts: &[(Anchor, usize)]) -> Option<usize> {
        let link = self
            .selection()
            .filter(|link| link.pending && link.destination == Some(tab))?;
        let anchor = link.anchor;
        self.activity.selected.as_mut()?.pending = false;
        let mut rows = starts.iter().rev().filter(|(target, _)| *target == anchor);
        if let Some(&(_, row)) = rows.next() {
            if rows.next().is_none() {
                return Some(row);
            }
        }
        // A missing or ambiguous tool heading cannot identify a transcript row.
        self.notice = "Tool location unavailable · showing its turn".into();
        starts
            .iter()
            .rev()
            .find(|(target, _)| target.turn == anchor.turn && target.tool.is_none())
            .map(|(_, row)| *row)
    }

    pub(super) fn activity_return(&self) -> Option<(Id, u64)> {
        let link = self.selection()?;
        let tab = self.layout.active(self.layout.focused)?;
        (!self.input && link.destination == Some(tab.id) && tab.target == Target::Conversation)
            .then_some((link.tab, self.snapshot.turns.get(link.anchor.turn)?.id))
    }

    fn observed_file(&self, tab: Id) -> Option<(&ScopeId, &str)> {
        let Target::File { scope_id, path } = &self.layout.tabs.get(&tab)?.target else {
            return None;
        };
        let (reader, activity) = self.snapshot.observations(&self.file_scopes)?;
        (reader.scope_id() == scope_id && activity.paths().any(|(p, _)| p == path))
            .then_some((scope_id, path.as_str()))
    }

    fn same_observed_file(&self, source: Id, key: &FileKey) -> bool {
        self.observed_file(source) == Some((&key.scope_id, key.path.as_str()))
    }

    pub(super) fn focused_observation(&self) -> Option<(Id, &ScopeId, &str)> {
        let tab = self.layout.active(self.layout.focused)?;
        let (scope, path) = self.observed_file(tab.id)?;
        Some((tab.id, scope, path))
    }

    pub(super) fn show_file_activity(&mut self) {
        let Some((source, scope, path)) = self.focused_observation() else {
            return;
        };
        let filter = Filter::Feed(Feed::File {
            source,
            key: Arc::new(FileKey::new(scope.clone(), path.to_owned())),
        });
        self.open(Target::Activity);
        if self
            .layout
            .active(self.layout.focused)
            .is_some_and(|t| t.target == Target::Activity)
        {
            self.set_activity_filter(filter);
        }
    }

    pub(super) fn clear_activity_context(&mut self) {
        if matches!(
            self.activity.filter,
            Filter::Jobs(..)
                | Filter::Now(..)
                | Filter::Feed(Feed::File { .. } | Feed::Prompts(..))
        ) {
            self.set_activity_filter(Filter::default());
        }
    }

    pub(super) fn reconcile_activity_link(&mut self) {
        let retired = match &self.activity.filter {
            Filter::Jobs(..) => {
                self.selection().is_none() || self.snapshot.check_owner_idle().is_err()
            }
            Filter::Now(origin, _) => !self
                .layout
                .tabs
                .get(&origin.tab)
                .is_some_and(|t| t.target == Target::Activity),
            _ => false,
        };
        if retired {
            self.set_activity_filter(Filter::default());
        }
        if let Some(Feed::File { source, key }) = self.activity.filter.feed() {
            // A preview can change its target without changing its tab ID.
            if !self.same_observed_file(*source, key)
                || !self
                    .layout
                    .tabs
                    .values()
                    .any(|tab| tab.target == Target::Activity)
            {
                self.clear_activity_context();
            }
        }
        if self.activity_return().is_none() {
            if let Some(link) = &mut self.activity.selected {
                link.destination = None;
                link.pending = false;
            }
        }
    }

    fn leave_inspector(&mut self, back: bool) -> bool {
        let (origin, from) = match &self.activity.filter {
            Filter::Jobs(_, origin) => (origin, None),
            Filter::Now(origin, from) => (
                origin,
                from.as_ref()
                    .filter(|point| back && point.current(self))
                    .map(|point| (point.tab.id, point.input)),
            ),
            _ => return false,
        };
        let Some(tab) = self
            .layout
            .active(self.layout.focused)
            .filter(|t| t.target == Target::Activity)
        else {
            return false;
        };
        if origin.tab == tab.id {
            let origin = origin.clone();
            self.set_activity_filter(Filter::Feed(origin.feed));
            if origin.history.ptr_eq(&Arc::downgrade(&self.snapshot.turns)) {
                if let Some(anchor) = origin.anchor {
                    self.select_activity(origin.tab, anchor);
                }
                self.scroll.insert(origin.tab, origin.scroll);
                self.horizontal.insert(origin.tab, origin.horizontal);
            }
        } else {
            self.set_activity_filter(Filter::default());
        }
        if let Some((tab, input)) = from {
            if let Some(group) = self.layout.group_for(tab) {
                self.apply(Action::Select { group, tab });
                self.input = input;
            }
        }
        true
    }

    pub(super) fn back_to_activity(&mut self) -> bool {
        if self.leave_inspector(true) {
            return true;
        }
        if let Filter::Feed(Feed::File { source, key }) = &self.activity.filter {
            if self
                .layout
                .active(self.layout.focused)
                .is_some_and(|t| t.target == Target::Activity)
                && self.same_observed_file(*source, key)
            {
                let tab = *source;
                let Some(group) = self.layout.group_for(tab) else {
                    return false;
                };
                self.clear_activity_context();
                self.apply(Action::Select { group, tab });
                return true;
            }
        }
        let Some((tab, _)) = self.activity_return() else {
            return false;
        };
        let Some(group) = self.layout.group_for(tab) else {
            return false;
        };
        self.apply(Action::Select { group, tab });
        true
    }
}

#[cfg(test)]
#[test]
fn rechecking_jobs_preserves_the_original_activity_viewport() {
    use super::render_tests::{model, turn_with_trace};

    let mut ui = model();
    ui.snapshot.turns = Arc::new(
        (1..=40)
            .map(|id| {
                let mut turn = turn_with_trace("inspect", "done", Outcome::Completed, None, None);
                turn.id = id;
                turn.needs_reconciliation = id != 40;
                turn
            })
            .collect(),
    );
    ui.open(Target::Activity);
    let tab = ui.layout.active(ui.layout.focused).unwrap().id;
    assert_eq!(ui.jobs_target(tab), Some(39));
    // Pending admission can precede the busy Turn. Even a previously
    // rendered action must not enqueue an inspection in that window.
    ui.snapshot.state_pending = true;
    let key = KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE);
    assert!(ui.jobs_key(key).is_none());
    assert!(ui
        .activity_click(tab, Link::Jobs(39), ui.snapshot.generation)
        .is_none());
    ui.snapshot.state_pending = false;
    ui.toggle_problems();
    assert_eq!(
        ui.jobs_target(tab),
        None,
        "never default to the unrelated last Turn"
    );
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| ui.draw(frame)).unwrap();
    ui.scroll.get_mut(&tab).unwrap().scroll(-8);
    let before = ui.scroll[&tab];
    assert!(before.offset() > 0 && !before.is_following_end());
    let anchor = Anchor {
        turn: before.offset() + 2,
        tool: None,
    };
    ui.select_activity(tab, anchor);
    assert_eq!(ui.jobs_target(tab), Some(anchor.turn));
    for _ in 0..2 {
        ui.show_turn_jobs(
            tab,
            Arc::new(turn_jobs::Check::new(&ui.snapshot, anchor.turn)),
        );
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        assert_eq!(ui.scroll[&tab].offset(), 0);
    }
    assert!(ui.back_to_activity());
    terminal.draw(|frame| ui.draw(frame)).unwrap();
    assert_eq!(ui.scroll[&tab], before);
    assert_eq!(ui.selected_activity_link(tab), Some(anchor));
    assert!(matches!(ui.activity.filter, Filter::Feed(Feed::Problems)));
    assert_eq!(ui.rendered[&tab].activity_links.len(), 39);
}

#[cfg(test)]
#[test]
fn turn_jobs_keep_settlement_distinct_and_do_not_follow_replaced_history() {
    use super::render_tests::{model, turn_with_trace};
    use aw_control::{FiniteJobKind, FiniteJobState, FiniteJobView};
    use aw_tools::filesystem::{
        batch::{Expr, NodeTool, Predicate, Status},
        job::NodeState,
        job_manager::{FiniteNode, FiniteRules, NodeStatus, OutputObligation, PendingCondition},
        runner::{ProcessExit, ProcessTerminal},
        schema::Tool,
        status::Primary,
    };
    let mut ui = model();
    ui.snapshot.turns = Arc::new(vec![turn_with_trace(
        "inspect",
        "done",
        Outcome::Completed,
        None,
        None,
    )]);
    ui.open(Target::Activity);
    let tab = ui.layout.active(ui.layout.focused).unwrap().id;
    let check = Arc::new(turn_jobs::Check::new(&ui.snapshot, 0));
    ui.show_turn_jobs(tab, check.clone());
    let job = |id, settled: bool| FiniteJobView {
        job_ref: format!(
            "/d:local/i:{}/p:{}/a:main/t:1/j:{id}",
            "o".repeat(32),
            "p".repeat(32)
        )
        .try_into()
        .unwrap(),
        kind: FiniteJobKind::Graph,
        state: FiniteJobState::Unknown,
        settled,
        finished: if settled { 2 } else { 0 },
        total: if settled { 2 } else { 1 },
    };
    let node = |tool, primary, terminal: Option<ProcessTerminal>| NodeStatus {
        tool,
        revision: 8,
        journal_unknown: false,
        state: NodeState::Terminal {
            sequence: 7,
            status: Status {
                primary,
                more: false,
                incomplete: terminal.is_some(),
            },
        },
        terminal,
    };
    let process = ProcessTerminal {
        exit: ProcessExit::Unknown,
        stop: None,
        cleanup: None,
        occupancy: Default::default(),
        output: Default::default(),
    };
    let atom = |step, predicate| Expr::Atom { step, predicate };
    let details = FiniteRules {
        nodes: vec![
            FiniteNode {
                status: node(NodeTool::Native(Tool::Read), Primary::Ok, None),
                when: Expr::Root,
                condition: None,
            },
            FiniteNode {
                status: node(NodeTool::Bash, Primary::Unknown, Some(process)),
                when: atom(1, Predicate::Complete),
                condition: None,
            },
        ],
        outstanding: Some(OutputObligation {
            pending_streams: 2,
            unacked_bytes: 37,
        }),
    };
    let mut live = turn_jobs::Job {
        root: FiniteJobView {
            state: FiniteJobState::Running,
            finished: 1,
            total: 3,
            ..job("live", false)
        },
        details: Some(FiniteRules {
            nodes: vec![
                FiniteNode {
                    status: details.nodes[0].status,
                    when: Expr::Root,
                    condition: None,
                },
                FiniteNode {
                    status: NodeStatus {
                        state: NodeState::Running { sequence: 7 },
                        ..details.nodes[0].status
                    },
                    when: Expr::Root,
                    condition: None,
                },
                FiniteNode {
                    status: NodeStatus {
                        state: NodeState::Pending,
                        ..details.nodes[0].status
                    },
                    when: Expr::Or(
                        Box::new(atom(1, Predicate::Ok)),
                        Box::new(Expr::And(
                            Box::new(atom(2, Predicate::Fail)),
                            Box::new(atom(2, Predicate::More)),
                        )),
                    ),
                    condition: Some(PendingCondition::AwaitingResults(vec![2])),
                },
            ],
            outstanding: None,
        }),
    };
    let mut observed = Rows::default();
    observed.job_details(&live, 24);
    assert!(observed
        .lines
        .concat()
        .contains("depends on 1: ok or (2: fail and 2: more) · awaiting results from 2"));
    live.details.as_mut().unwrap().nodes[2].condition = None;
    let mut unknown = Rows::default();
    unknown.job_details(&live, 24);
    assert!(!unknown.lines.concat().contains("awaiting results"));
    let next = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE);
    assert!(ui.jobs_key(next).is_none(), "still pending");
    assert!(check
        .page
        .set(Some(turn_jobs::Page::new(
            vec![
                turn_jobs::Job {
                    root: job("one", false),
                    details: None,
                },
                turn_jobs::Job {
                    root: job("two", true),
                    details: Some(details),
                },
            ],
            Some("private-continuation".into()),
        )))
        .is_ok());
    let rows = ui.activity_rows(100).lines.join("\n");
    assert!(rows.contains("unknown · unsettled · 0/1"));
    assert!(rows.contains("unknown · settled · 2/2"));
    assert!(rows.contains("Details unavailable"));
    let narrow = ui.activity_rows(24).lines;
    assert!(narrow.iter().all(|line| line.width() <= 24));
    let narrow = narrow.concat();
    assert!(narrow.contains("Node 2 · bash · terminal · unknown · incomplete · depends on 1"));
    assert!(narrow.contains("exit=unknown"));
    assert!(narrow.contains("37 B unacked · 2 pending streams"));
    assert!(rows.contains("n Next page"));
    assert!(!rows.contains("private-continuation"));
    // The displayed reference must survive padding and wrapping intact.
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| ui.draw(frame)).unwrap();
    let screen: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .filter(|s| *s != " ")
        .collect();
    assert!(screen.contains(job("one", false).job_ref.as_str()));
    let generation = ui.snapshot.generation;
    let link = ui
        .hit_regions
        .iter()
        .find_map(|region| match region.hit {
            Hit::Activity {
                tab: id,
                link: Link::NextJobs,
                ..
            } if id == tab => Some(Link::NextJobs),
            _ => None,
        })
        .expect("clickable continuation");
    let page = ui.activity_click(tab, link, generation).unwrap();
    assert!(page.continued());
    assert_eq!(page.index, check.index);
    ui.show_turn_jobs(tab, Arc::new(page));
    assert!(
        ui.jobs_key(next).is_none(),
        "never queue the next page twice"
    );
    let mut changed = ui.snapshot.clone();
    changed.turns = Arc::new(changed.turns.as_ref().clone());
    assert!(check.next(&changed).is_none());
    ui.set_snapshot(changed);
    assert!(ui.activity_click(tab, link, generation).is_none());
    assert!(!ui.activity_rows(100).lines.join("\n").contains("/j:"));
    assert!(matches!(ui.activity.filter, Filter::Feed(Feed::All)));
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn file_rows_link_successful_nodes_to_a_mixed_batch_but_not_an_ambiguous_call() {
    use super::render_tests::{tool_record, turn_with_trace};
    use aw_tools::filesystem::direct::FileFact;
    use aw_tools_adapter::native_filesystem::FileNode;

    let mut turn = turn_with_trace("review", "done", Outcome::Completed, None, None);
    turn.actor = Some(aw_agent_core::PrincipalId::new("owner").unwrap());
    let mut batch = tool_record(ToolStatus::Failed, true);
    batch.call.name = "batch".into();
    batch.call.arguments = serde_json::json!({"desc": "Check both inputs"});
    let mut read = tool_record(ToolStatus::Succeeded, false);
    read.call.id = "other".into();
    read.call.name = "read".into();
    turn.tool_records = vec![batch.clone(), read];

    let mut activity = aw::file_activity::Activity::default();
    for (coordinate, path) in [(1, "resolved"), (3, "resolved"), (4, "second")] {
        activity.record(
            turn.id,
            batch.call.id.clone(),
            Some(FileNode {
                job: "graph".into(),
                coordinate,
            }),
            FileFact::Read(path.into()),
        );
    }
    activity.record(
        turn.id,
        "other".into(),
        None,
        FileFact::Read("second".into()),
    );
    let rows = |turn: &Turn, only: Option<&str>| {
        let mut files = FileRows::from_activity(&activity, "owner", only);
        let mut rows = Rows::default();
        rows.tools(&turn.tool_records, false, Some((7, turn)), &mut files);
        rows
    };
    let result = rows(&turn, None);
    let filtered = rows(&turn, Some("resolved"));
    assert_eq!(filtered.lines.len(), 3);
    assert!(filtered.lines[0].contains("failed"));
    assert!(!filtered.lines.join(" ").contains("second"));
    assert!(result.lines[0].contains("Check both inputs"));
    assert!(!filtered.lines[0].contains("Check both inputs"));
    assert_eq!(filtered.links, result.links[..1]);
    assert_eq!(filtered.file_links, result.file_links[..2]);
    assert!(result.lines[0].contains("failed"));
    assert!(result.lines[1].contains("resolved · node 1 · Job graph"));
    assert!(result.lines[2].contains("resolved · node 3 · Job graph"));
    assert!(result.lines[3].contains("second · node 4 · Job graph"));
    assert!(result.lines[5].contains("read · second"));
    assert_eq!(result.links.len(), 2);
    let batch_link = result.links[0].1;
    assert_eq!(
        result.file_links,
        [
            (1, batch_link),
            (2, batch_link),
            (3, batch_link),
            (5, result.links[1].1)
        ]
    );
    assert_eq!(
        result.links[1],
        (
            4,
            Anchor {
                turn: 7,
                tool: Some(1)
            }
        )
    );
    turn.tool_records.push(batch);
    assert!(rows(&turn, Some("resolved")).lines.is_empty());
    assert!(!rows(&turn, None).lines.join(" ").contains("resolved"));
    turn.actor = None;
    assert!(!rows(&turn, None).lines.join(" ").contains("↳"));
}
