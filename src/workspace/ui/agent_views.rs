//! Read-only, exact-resource views. The existing owner remains the only executor.
use super::super::branch_view;
use super::*;
use crate::workspace::owner::{SavedBranch, SavedSession};

#[cfg(all(feature = "net", feature = "surfaces"))]
use super::super::remote::ReadFailure;

const REFRESH: Duration = Duration::from_secs(1);
const FRESH_FOR: Duration = Duration::from_secs(3);
const MAX_CACHE_BYTES: usize = 8 * 1024 * 1024;
const MAX_VIEW_BYTES: usize = 2 * 1024 * 1024;
const MAX_RENDER_INPUT: usize = 64 * 1024;
const MAX_ROWS: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadMode {
    Snapshot,
    Live,
    Inputs(u64),
}

pub(super) struct ViewCache {
    pub title: String,
    pub lines: Arc<Vec<Line<'static>>>,
    pub plain: Arc<Vec<String>>,
    bytes: usize,
    revision: Option<u64>,
}

enum Projection {
    Transcript(ViewCache),
    Inputs(InputCheck),
}

// Never enter transcript, Find or copy. Transcript revalidation does not
// repeat the mailbox scan or renew this check's disclosure window.
struct InputCheck {
    started: Instant,
    actor: aw_agent_core::PrincipalId,
    revision: u64,
    label: String,
}

fn input_label(
    activity: &aw_store::InputActivity,
    retry: Option<&aw_store::PendingRetry>,
) -> String {
    use aw_store::{QueueState, TurnStatus};
    let mut labels = Vec::new();
    let has = |state| activity.outstanding.iter().any(|item| item.state == state);
    if has(QueueState::Pending) {
        labels.push("Pending");
    }
    if has(QueueState::Claimed) {
        labels.push("Claimed · inspect");
    }
    if has(QueueState::Accepted) {
        let unconfirmed = activity.outstanding.iter().any(|item| {
            item.state == QueueState::Accepted
                && activity
                    .accepted_executions
                    .get(&item.request_id)
                    .is_none_or(|run| run.status != TurnStatus::Completed)
        });
        labels.push(if unconfirmed {
            "Accepted · no confirmed answer"
        } else {
            "Accepted · delivery not finalized"
        });
    }
    let wait;
    if let Some(retry) = retry {
        labels.push(if retry.is_expired() {
            "Retry expired"
        } else if retry.policy_blocked {
            "Retry blocked"
        } else if !retry.at_head {
            "Retry · earlier Turn"
        } else if retry.claimed {
            "Retry claimed"
        } else {
            wait = format!(
                "Retry scheduled · {}/{} · {}",
                retry.next_attempt,
                retry.max_attempts,
                crate::Host::relative_deadline(retry.due_at)
            );
            &wait
        });
    }
    if activity.recent.iter().any(|item| {
        item.state == QueueState::Settled
            && item.execution.is_some_and(|run| {
                !matches!(run.status, TurnStatus::Completed | TurnStatus::Running)
            })
    }) {
        labels.push("Recent delivery · no confirmed answer");
    }
    if labels.is_empty() {
        "Inputs and retries checked".into()
    } else {
        labels.join(" · ")
    }
}

pub(super) struct Pending {
    generation: u64,
    mode: ReadMode,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Resource {
    pub store_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub remote: Option<aw_workspace::RemoteAgentSource>,
}
impl Resource {
    fn branch_target(&self) -> branch_view::Target {
        branch_view::Target {
            store_id: self.store_id.clone(),
            session_id: self.session_id.clone(),
            branch_id: self.branch_id.clone(),
        }
    }
    fn refresh_interval(&self) -> Duration {
        if self.remote.is_some() {
            Duration::from_secs(5)
        } else {
            REFRESH
        }
    }
    fn freshness(&self) -> Duration {
        if self.remote.is_some() {
            super::super::REMOTE_VIEW_FRESHNESS
        } else {
            FRESH_FOR
        }
    }
}

#[cfg(all(feature = "net", feature = "surfaces"))]
pub(super) struct Discovery {
    pub generation: u64,
    pub started: Instant,
    pub listing: super::super::remote::AgentCatalog,
}
#[cfg(all(feature = "net", feature = "surfaces"))]
pub(super) struct DiscoveryReply {
    pub generation: u64,
    pub started: Instant,
    pub result: std::result::Result<super::super::remote::AgentCatalog, String>,
}

pub(super) struct View {
    pub(super) target: Resource,
    generation: u64,
    pending: Option<Pending>,
    pub(super) cache: Option<ViewCache>,
    checked: Option<Instant>,
    inputs: Option<InputCheck>,
    attempted: Option<Instant>,
    live: bool,
    owner_generation: u64,
    width: u16,
    config: aw::config::UiConfig,
    error: String,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    failure: Option<ReadFailure>,
}

pub(super) enum ViewError {
    Other(String),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(ReadFailure),
}
impl From<&str> for ViewError {
    fn from(s: &str) -> Self {
        Self::Other(s.into())
    }
}
pub(super) struct Reply {
    pub tab: Id,
    pub target: Resource,
    pub generation: u64,
    pub mode: ReadMode,
    pub owner_generation: u64,
    result: std::result::Result<Projection, ViewError>,
}

pub(super) fn resource(target: &Target) -> Option<Resource> {
    match target {
        Target::AgentView {
            store_id,
            session_id,
            branch_id,
            remote,
        } => Some(Resource {
            store_id: store_id.clone(),
            session_id: session_id.clone(),
            branch_id: branch_id.clone(),
            remote: remote.clone(),
        }),
        _ => None,
    }
}

fn bounded_turns(
    turns: &[aw::conversation::Turn],
) -> (Vec<aw::conversation::Turn>, bool, Option<progress::Report>) {
    let mut out = Vec::new();
    let mut used = 0;
    for turn in turns.iter().rev().take(16) {
        let size = serde_json::to_vec(turn).map_or(MAX_RENDER_INPUT + 1, |bytes| bytes.len());
        if used + size <= MAX_RENDER_INPUT {
            used += size;
            out.push(turn.clone());
        } else if out.is_empty() {
            // Retain the authoritative answer when a single turn exceeds the
            // presentation budget. Partial traces are never presented as full.
            let mut tail = turn.clone();
            tail.prompt = aw::presentation::tail_text(&tail.prompt, 8 * 1024).to_owned();
            tail.answer = aw::presentation::tail_text(&tail.answer, 16 * 1024).to_owned();
            tail.model = aw::presentation::tail_text(&tail.model, 256).to_owned();
            tail.profile = aw::presentation::tail_text(&tail.profile, 256).to_owned();
            tail.error = tail
                .error
                .map(|error| aw::presentation::tail_text(&error, 256).to_owned());
            tail.context_messages.clear();
            tail.tool_records.clear();
            tail.invocations.clear();
            // A clipped answer could hide a fence or qualification.
            return (vec![tail], true, None);
        } else {
            break;
        }
    }
    let limited = out.len() < turns.len();
    out.reverse();
    let report = progress::Report::latest(&out);
    (out, limited, report)
}

fn report_preview(
    lines: &mut Vec<Line<'static>>,
    turns: &[aw::conversation::Turn],
    report: Option<progress::Report>,
    width: u16,
) {
    let Some(report) = report else { return };
    let label = format!(
        "Turn {} · Summary: {}",
        turns[report.index].id, report.summary
    );
    lines.push(Line::raw(chrome::caption(&label, width)));
    lines.push(Line::raw(report.meter(width)));
}

fn lines_bytes(lines: &Vec<Line<'static>>, plain: &Vec<String>, title: &String) -> usize {
    std::mem::size_of::<ViewCache>()
        + title.capacity()
        + lines.capacity() * std::mem::size_of::<Line<'static>>()
        + lines
            .iter()
            .map(|line| {
                line.spans.capacity() * std::mem::size_of::<Span<'static>>()
                    + line
                        .spans
                        .iter()
                        .map(|span| match &span.content {
                            std::borrow::Cow::Owned(text) => text.capacity(),
                            _ => 0,
                        })
                        .sum::<usize>()
            })
            .sum::<usize>()
        + plain.capacity() * std::mem::size_of::<String>()
        + plain.iter().map(String::capacity).sum::<usize>()
}

fn cache(title: String, mut lines: Vec<Line<'static>>) -> ViewCache {
    // Keep a bounded recent display, with both styled and searchable owned
    // allocations included. The immutable Store history remains authoritative.
    let mut bytes = 0usize;
    let mut keep = 0;
    for line in lines.iter().rev().take(MAX_ROWS - 1) {
        let cost = std::mem::size_of::<Line<'static>>()
            + line.spans.capacity() * std::mem::size_of::<Span<'static>>()
            + line
                .spans
                .iter()
                .map(|span| span.content.len() * 2)
                .sum::<usize>()
            + std::mem::size_of::<String>();
        if bytes.saturating_add(cost) > MAX_VIEW_BYTES - 2048 {
            break;
        }
        bytes += cost;
        keep += 1;
    }
    if keep < lines.len() {
        lines.drain(..lines.len() - keep);
        lines.insert(
            0,
            Line::raw(
                "[Read-only recent display bounded; use history/export for complete records.]",
            ),
        );
    }
    lines.shrink_to_fit();
    lines.shrink_to_fit();
    let mut plain = crate::tui::markdown::plain_lines(&lines);
    while lines_bytes(&lines, &plain, &title) > MAX_VIEW_BYTES && lines.len() > 2 {
        lines.remove(1);
        plain.remove(1);
    }
    let bytes = lines_bytes(&lines, &plain, &title);
    ViewCache {
        title,
        lines: Arc::new(lines),
        plain: Arc::new(plain),
        bytes,
        revision: None,
    }
}

fn render_snapshot(
    snapshot: branch_view::Snapshot,
    ui: &aw::config::UiConfig,
    width: u16,
    remote_omitted: Option<usize>,
) -> std::result::Result<ViewCache, String> {
    let (turns, limited, report) = bounded_turns(&snapshot.turns);
    let resources = crate::tui::agent_resources::LoadedResourceSummary::default()
        .with_context_blocks(&snapshot.context_blocks);
    let mut lines = vec![Line::raw(format!(
        "{}Read only · {} · {} · revision {}{}",
        if remote_omitted.is_some() {
            "Remote · "
        } else {
            ""
        },
        snapshot.title,
        snapshot.branch_name,
        snapshot.revision,
        if snapshot.needs_inspection {
            " · inspection required"
        } else {
            ""
        }
    ))];
    lines.push(Line::raw(format!(
        "Session {} · branch {} · head {}",
        snapshot.target.session_id, snapshot.target.branch_id, snapshot.head
    )));
    if limited
        || snapshot.retained_bytes > MAX_RENDER_INPUT
        || remote_omitted.is_some_and(|omitted| omitted > 0)
    {
        lines.push(Line::raw(if remote_omitted.is_some() {
            "[Bounded recent committed remote transcript; earlier content not shown.]"
        } else {
            "[Recent transcript display; earlier/oversized content remains in history/export.]"
        }));
    }
    report_preview(&mut lines, &turns, report, width);
    lines.extend(super::super::agent_view::settled_lines(
        &turns, &resources, ui, None, width, false,
    ));
    let mut view = cache(
        format!(
            "{}{} · {}",
            if remote_omitted.is_some() {
                "Remote · "
            } else {
                ""
            },
            snapshot.title,
            snapshot.branch_name
        ),
        lines,
    );
    view.revision = remote_omitted.is_none().then_some(snapshot.revision);
    Ok(view)
}

impl Ui {
    fn current_resource(&self, target: &Resource) -> bool {
        target.remote.is_none()
            && self.snapshot.store_id.as_deref() == Some(target.store_id.as_str())
            && self.snapshot.session.as_deref() == Some(target.session_id.as_str())
            && self.snapshot.branch_id.as_deref() == Some(target.branch_id.as_str())
    }

    pub(super) fn open_selected_agent_view(&mut self) {
        let pane = self.layout.focused;
        if !matches!(
            self.layout.panes.get(&pane),
            Some(Pane::Navigator {
                kind: Navigator::Sessions,
                ..
            })
        ) {
            self.notice = "Select an exact branch in the Sessions navigator, then Open read-only Agent view (o).".into();
            return;
        }
        let state = self.nav.entry((pane, Navigator::Sessions)).or_default();
        let (selected, scope) = (state.selected, state.session_scope);
        let Some(NavigatorRow {
            item: NavigatorItem::SessionBranch { session, branch },
            ..
        }) = self.session_rows(pane).into_iter().nth(selected)
        else {
            self.notice = "Select a saved branch to open its read-only view; Enter still activates the Agent.".into();
            return;
        };
        self.inspect_from(Some((pane, scope)), |ui| {
            ui.open_local_agent_view(session, branch)
        });
    }

    fn family_writer(&self) -> Option<&str> {
        let s = &self.snapshot;
        let id = s.session.as_deref()?;
        // The active owner need not be in the bounded library page.
        (!s.sessions
            .iter()
            .any(|v| v.id == id && !SessionScope::User.includes(v)))
        .then_some(id)
    }

    fn family_pin(&self, tab: Id) -> Option<(&SavedSession, &SavedBranch)> {
        let Target::AgentView {
            store_id,
            session_id,
            branch_id,
            remote: None,
        } = &self.layout.tabs.get(&tab)?.target
        else {
            return None;
        };
        let s = &self.snapshot;
        if s.store_id.as_ref() != Some(store_id) || !self.agent_view_fresh(tab) {
            return None;
        }
        let session = s
            .sessions
            .iter()
            .find(|v| &v.id == session_id && SessionScope::User.includes(v))?;
        let branch = session.branches.iter().find(|b| &b.id == branch_id)?;
        Some((session, branch))
    }

    pub(super) fn family_anchor(&self, tab: Id) -> Option<&str> {
        match self.layout.tabs.get(&tab)?.target {
            Target::Conversation => self.family_writer(),
            Target::AgentView { .. } => Some(&self.family_pin(tab)?.0.id),
            _ => None,
        }
    }

    // Only explicit & search follows the inspected branch. A stale or remote
    // pin cannot silently redirect the query to a different local family.
    pub(super) fn palette_family<'a>(&'a self, descendants: bool, query: &str) -> Vec<PaletteItem> {
        let s = &self.snapshot;
        let writer = self.family_writer().zip(s.branch_id.as_deref());
        let mut rows = Vec::new();
        let category = PaletteCategory::Agents;
        let mut writer_seen = false;
        let mut add = |id: &'a str, branch: &'a str, label: &'a str, mut description: String| {
            let current = writer == Some((id, branch));
            if current {
                if writer_seen {
                    return;
                }
                writer_seen = true;
                description.push_str(if s.busy {
                    " · writer working"
                } else {
                    " · writer"
                });
            }
            description.push_str(" · ");
            description.push_str(id);
            let score = if descendants && query.is_empty() {
                // Keep writer, anchor and parent ahead of a broad subtree.
                if current {
                    0
                } else {
                    rows.len() + 1
                }
            } else if let Some(score) = palette_resource_score(category, label, &description, query)
            {
                score
            } else {
                return;
            };
            rows.push((score, label, description, id, branch));
        };
        let pin = self
            .layout
            .active(self.layout.focused)
            .filter(|t| descendants && matches!(t.target, Target::AgentView { .. }));
        let anchor = if let Some(tab) = pin {
            let Some((session, branch)) = self.family_pin(tab.id) else {
                return Vec::new();
            };
            add(
                &session.id,
                &branch.id,
                &session.title,
                format!("view · {}", branch.name),
            );
            session.id.as_str()
        } else if let Some((id, _)) = writer {
            id
        } else {
            return Vec::new();
        };

        let family = session_nav::family(&s.sessions, &s.subagents, anchor, descendants);
        let parent = family.parent.map(|session| (session, None));
        let children = family.children.into_iter().map(|(s, edge)| (s, Some(edge)));
        for (session, edge) in parent.into_iter().chain(children) {
            let Some(branch) = session_nav::family_branch(session) else {
                continue;
            };
            let detail = if let Some(edge) = edge {
                let role = if edge.parent_session == anchor {
                    "child"
                } else {
                    "descendant"
                };
                format!(
                    "{role} · {} · recorded {} · {} · d{}",
                    branch.name, edge.state, edge.mode, edge.depth
                )
            } else {
                format!("parent · {}", branch.name)
            };
            add(&session.id, &branch.id, &session.title, detail);
        }
        if let Some((id, branch)) = writer {
            let label = s
                .sessions
                .iter()
                .find(|v| v.id == id)
                .map_or(id, |v| v.title.as_str());
            add(id, branch, label, format!("current · {}", s.branch));
        }
        rows.sort_by_key(|row| (row.0, row.1));
        rows.into_iter()
            .take(24)
            .map(|(score, label, description, id, branch)| PaletteItem {
                category,
                label: label.into(),
                description,
                shortcut: String::new(),
                target: PaletteTarget::Session {
                    session: id.into(),
                    branch: branch.into(),
                },
                score,
            })
            .collect()
    }

    pub(super) fn open_local_agent_view(&mut self, session: String, branch: String) -> bool {
        let Some(store_id) = self.snapshot.store_id.clone() else {
            self.notice =
                "Read-only Agent views require an existing local SQLite State reader.".into();
            return false;
        };
        let target = Target::AgentView {
            store_id,
            session_id: session,
            branch_id: branch,
            remote: None,
        };
        self.open(target.clone());
        if self
            .layout
            .active(self.layout.focused)
            .is_some_and(|tab| tab.target == target)
        {
            self.input = false;
            self.notice = "Read-only Agent view opened; active Agent and draft unchanged.".into();
            true
        } else {
            false
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn discover_remote_agents(&mut self, id: &str) -> bool {
        if !self.request_remote_agents(id) {
            return false;
        }
        self.open_palette();
        if let Some(palette) = &mut self.palette {
            let _ = palette.set(">remote agent view");
        }
        true
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn request_remote_agents(&mut self, id: &str) -> bool {
        let Some(selection) = self
            .remote_catalog
            .as_ref()
            .and_then(|catalog| catalog.select(id, super::super::remote::Family::Agents))
        else {
            self.notice = self
                .remote_catalog
                .as_ref()
                .and_then(|c| c.agent_admission(id).err())
                .map_or_else(
                    || "Select an admitted remote Agent target from the palette.".into(),
                    |f| f.message().into(),
                );
            return false;
        };
        // Reuse the same pending read. A different explicit selection supersedes
        // it only after the bounded executor accepts the new generation.
        if self
            .remote_agent_pending
            .as_ref()
            .is_some_and(|p| p.2 == id)
        {
            return true;
        }
        let Some(generation) = self.agent_view_generation.checked_add(1) else {
            self.notice = "Agent view request IDs exhausted.".into();
            return false;
        };
        self.agent_view_generation = generation;
        self.remote_agent_listing = None;
        let started = Instant::now();
        let out = self.background_tx.clone();
        let panic_out = out.clone();
        if let Err(error) = self.background.try_submit_with_panic(
            "agent-view",
            move || {
                if started.elapsed() >= super::super::REMOTE_VIEW_FRESHNESS {
                    return;
                }
                let result = selection.open().and_then(|reader| {
                    if started.elapsed() >= super::super::REMOTE_VIEW_FRESHNESS {
                        return Err(
                            "Remote Agent discovery is stale; select the target again.".into()
                        );
                    }
                    reader.agent_targets()
                });
                let _ =
                    out.blocking_send(UiBackgroundResult::RemoteAgentDiscovery(DiscoveryReply {
                        generation,
                        started,
                        result,
                    }));
            },
            move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::RemoteAgentDiscovery(
                    DiscoveryReply {
                        generation,
                        started,
                        result: Err("Remote Agent discovery failed".into()),
                    },
                ));
            },
        ) {
            self.notice = error.to_string();
            return false;
        }
        self.remote_agent_pending = Some((generation, started, id.to_owned()));
        self.notice = "Discovering authorized remote Agents…".into();
        true
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn apply_remote_agent_discovery(&mut self, reply: DiscoveryReply) {
        if self.remote_agent_pending.as_ref().map(|p| p.0) != Some(reply.generation) {
            return;
        }
        self.remote_agent_pending = None;
        match reply.result {
            Ok(listing)
                if reply.started.elapsed() < super::super::REMOTE_VIEW_FRESHNESS
                    && self.remote_catalog.as_ref().is_some_and(|catalog| {
                        catalog.retained_agent(&listing.source).is_some()
                    }) =>
            {
                self.notice = format!(
                    "{} authorized remote Agents · read only",
                    listing.targets.len()
                );
                self.remote_agent_listing = Some(Discovery {
                    generation: reply.generation,
                    started: reply.started,
                    listing,
                });
            }
            Ok(_) => {
                self.notice = "Remote Agent discovery expired; select the target again.".into()
            }
            Err(error) => self.notice = format!("Remote Agent discovery unavailable: {error}"),
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn remote_agent_listing(&self) -> Option<&Discovery> {
        self.remote_agent_listing.as_ref().filter(|entry| {
            entry.started.elapsed() < super::super::REMOTE_VIEW_FRESHNESS
                && self.remote_catalog.as_ref().is_some_and(|catalog| {
                    catalog
                        .agent_admission(&entry.listing.source.target_id)
                        .is_ok()
                })
        })
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn open_remote_agent(&mut self, selected: &str) -> bool {
        let Some((generation, index)) = selected
            .split_once(':')
            .and_then(|(g, i)| Some((g.parse().ok()?, i.parse().ok()?)))
        else {
            self.notice = "Invalid remote Agent selection.".into();
            return false;
        };
        self.inspect_from(None, |ui| ui.inspect_remote_agent(generation, index))
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn inspect_remote_agent(&mut self, generation: u64, index: usize) -> bool {
        let Some(target) = (|| {
            let entry = self.remote_agent_listing()?;
            if generation != entry.generation {
                return None;
            }
            let item = entry.listing.targets.get(index)?;
            Some(Target::AgentView {
                store_id: entry.listing.store_id.clone(),
                session_id: item.session_id.clone(),
                branch_id: item.branch_id.clone(),
                remote: Some(entry.listing.source.clone()),
            })
        })() else {
            self.notice = "Remote Agent selection expired; select its target again.".into();
            return false;
        };
        self.open(target.clone());
        let opened = self
            .layout
            .active(self.layout.focused)
            .is_some_and(|tab| tab.target == target);
        if opened {
            self.notice = "Remote Agent view opened; Local Agent and draft unchanged.".into();
        }
        opened
    }

    pub(super) fn refresh_agent_view(&mut self, tab: Id) {
        if let Some(view) = self.agent_views.get_mut(&tab) {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            if view.target.remote.is_some() {
                if view.pending.is_some() || view.failure.is_some_and(|f| !f.retryable()) {
                    return;
                }
                view.failure = None;
            }
            view.attempted = None;
        }
        self.schedule_agent_views();
    }

    fn clear_agent_view_content(&mut self, tab: Id) {
        if let Some(view) = self.agent_views.get_mut(&tab) {
            view.cache = None;
            view.inputs = None;
            view.checked = None;
            view.live = false;
        }
        self.rendered.remove(&tab);
        if let Some(cancel) = self.find_cancel.remove(&tab) {
            cancel.store(true, Ordering::Release);
        }
        self.find_generation.remove(&tab);
        if let Some(find) = self.find.get_mut(&tab) {
            find.matches.clear();
            find.selected = 0;
            find.choosing = false;
        }
        self.discard_selection(tab);
    }

    pub(super) fn reconcile_agent_views(&mut self) {
        let removed = self
            .agent_views
            .iter()
            .filter_map(|(id, view)| {
                (self
                    .layout
                    .tabs
                    .get(id)
                    .and_then(|tab| resource(&tab.target))
                    .as_ref()
                    != Some(&view.target))
                .then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in removed {
            self.clear_agent_view_content(id);
            self.agent_views.remove(&id);
        }
        self.saved_selections
            .retain(|id, _| self.layout.tabs.contains_key(id));
        if let Some(selection) = self.text_selection.take() {
            if self.layout.tabs.contains_key(&selection.tab) {
                if self
                    .layout
                    .active(self.layout.focused)
                    .is_none_or(|tab| tab.id != selection.tab)
                {
                    self.selection_dragging = false;
                    self.selection_moved = false;
                }
                self.saved_selections.insert(selection.tab, selection);
            } else {
                self.selection_dragging = false;
                self.selection_moved = false;
            }
        }
        if let Some(tab) = self.layout.active(self.layout.focused) {
            self.text_selection = self.saved_selections.get(&tab.id).cloned();
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn suspend_remote_agent(&mut self, id: Id, failure: ReadFailure, cancel: bool) {
        self.clear_agent_view_content(id);
        self.forget_find(id);
        self.scroll.remove(&id);
        let view = self.agent_views.get_mut(&id).expect("remote view checked");
        if cancel {
            view.pending = None;
        }
        view.failure = Some(failure);
        view.error = format!(
            "Remote Agent view unavailable: {}. {}",
            failure.message(),
            if failure.retryable() {
                "Refresh this exact branch to retry."
            } else {
                "Select a newly authorized view."
            }
        );
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn fail_remote_agent(&mut self, id: Id, failure: ReadFailure) {
        use aw_surfaces::RemoteWorkspaceTargetErrorCode as Code;
        let target = &self.agent_views[&id].target;
        let Some(source) = &target.remote else { return };
        if self
            .remote_agent_listing
            .as_ref()
            .is_some_and(|entry| entry.listing.source == *source)
        {
            self.remote_agent_listing = None;
        }
        if failure.retryable() {
            self.suspend_remote_agent(id, failure, true);
            return;
        }
        let affected: Vec<_> = self
            .agent_views
            .iter()
            .filter(|(_, v)| {
                v.target.remote.as_ref().is_some_and(|r| {
                    r.target_id == source.target_id
                        && r.source_id == source.source_id
                        && (matches!(failure, ReadFailure::Read(Code::SourceChanged, _))
                            || (r.scope_id == source.scope_id
                                && (matches!(failure, ReadFailure::Read(Code::ScopeChanged, _))
                                    || v.target == *target)))
                })
            })
            .map(|(id, _)| *id)
            .collect();
        if self
            .remote_agent_pending
            .as_ref()
            .is_some_and(|p| p.2 == source.target_id)
        {
            self.remote_agent_pending = None;
        }
        for tab in affected {
            self.suspend_remote_agent(tab, failure, true);
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn expire_remote_agents(&mut self) -> bool {
        let mut changed = false;
        if self
            .remote_agent_pending
            .as_ref()
            .is_some_and(|(_, at, id)| {
                at.elapsed() >= super::super::REMOTE_VIEW_FRESHNESS
                    || self
                        .remote_catalog
                        .as_ref()
                        .is_none_or(|c| c.agent_admission(id).is_err())
            })
        {
            self.remote_agent_pending = None;
            self.notice =
                "Remote Agent discovery is no longer fresh. Select the target again.".into();
            changed = true;
        }
        if self.remote_agent_listing.is_some() && self.remote_agent_listing().is_none() {
            self.remote_agent_listing = None;
            changed = true;
        }
        let expired: Vec<_> = self
            .agent_views
            .iter()
            .filter_map(|(id, view)| {
                let source = view.target.remote.as_ref()?;
                if view.failure.is_some_and(|f| !f.retryable()) {
                    return None;
                }
                let admission = self
                    .remote_catalog
                    .as_ref()
                    .ok_or(ReadFailure::Read(
                        aw_surfaces::RemoteWorkspaceTargetErrorCode::Denied,
                        "exact remote Agent grant is not admitted",
                    ))
                    .and_then(|c| c.agent_admission(&source.target_id));
                if let Err(f) = admission {
                    return Some((*id, f, true));
                }
                let overdue = view
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.started.elapsed() >= view.target.freshness());
                if overdue {
                    return Some((
                        *id,
                        ReadFailure::Read(
                            aw_surfaces::RemoteWorkspaceTargetErrorCode::Unavailable,
                            "remote Agent read timed out",
                        ),
                        true,
                    ));
                }
                view.checked
                    .is_some_and(|t| t.elapsed() >= view.target.freshness())
                    .then_some((*id, ReadFailure::Stale, false))
            })
            .collect();
        changed |= !expired.is_empty();
        for (id, failure, cancel) in expired {
            self.suspend_remote_agent(id, failure, cancel);
        }
        changed
    }

    pub(super) fn expire_agent_views(&mut self) {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        self.expire_remote_agents();
        let stale = self
            .agent_views
            .iter()
            .filter_map(|(id, view)| {
                (view.target.remote.is_none()
                    && ((!self.published_source_matches(&view.target))
                        || (view.live && !self.current_resource(&view.target))
                        || view
                            .checked
                            .is_some_and(|at| at.elapsed() >= view.target.freshness())))
                .then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in stale {
            self.clear_agent_view_content(id);
            if let Some(view) = self.agent_views.get_mut(&id) {
                view.pending = None;
                view.attempted = None;
                view.error = "Revalidating read-only view…".into();
            }
        }
    }

    pub(super) fn agent_input_status(&self, tab: Id) -> Option<&str> {
        let view = self.agent_views.get(&tab)?;
        let reader = self.branch_reader.as_ref()?;
        let revision = view.cache.as_ref()?.revision?;
        if self.current_resource(&view.target)
            || !self.agent_view_fresh(tab)
            || reader.actor().as_str() != self.snapshot.actor
        {
            return None;
        }
        if matches!(
            view.pending.as_ref().map(|p| p.mode),
            Some(ReadMode::Inputs(_))
        ) {
            return Some("Checking Inputs and retries…");
        }
        let check = view.inputs.as_ref().filter(|check| {
            check.started.elapsed() < FRESH_FOR
                && check.revision == revision
                && &check.actor == reader.actor()
        });
        Some(check.map_or("p · Check Inputs and retries", |c| c.label.as_str()))
    }

    pub(super) fn check_agent_inputs(&mut self) {
        let Some(tab) = self.layout.active(self.layout.focused).map(|t| t.id) else {
            return;
        };
        if self.agent_input_status(tab).is_none() {
            return;
        }
        self.schedule_agent_reads(Some(tab));
        if !matches!(
            self.agent_views[&tab].pending.as_ref().map(|p| p.mode),
            Some(ReadMode::Inputs(_))
        ) {
            self.notice = "View busy or changed · press p to check again".into();
        }
    }

    pub(super) fn schedule_agent_views(&mut self) {
        self.schedule_agent_reads(None);
    }

    fn schedule_agent_reads(&mut self, inputs: Option<Id>) {
        self.expire_agent_views();
        let visible = self
            .selectable_views
            .iter()
            .filter_map(|(id, view)| {
                self.layout
                    .tabs
                    .get(id)
                    .and_then(|tab| resource(&tab.target))
                    .map(|target| (*id, target, view.area.width))
            })
            .collect::<Vec<_>>();
        for (tab, target, width) in visible {
            if inputs.is_some_and(|id| id != tab) {
                continue;
            }
            if self
                .agent_views
                .values()
                .filter(|view| view.pending.is_some())
                .count()
                >= 4
            {
                break;
            }
            let live = self.current_resource(&target);
            let owner_generation = self.snapshot.generation;
            let state = self.agent_views.entry(tab).or_insert_with(|| View {
                target: target.clone(),
                generation: 0,
                pending: None,
                cache: None,
                checked: None,
                inputs: None,
                attempted: None,
                live: false,
                owner_generation: 0,
                width,
                config: self.ui_config.clone(),
                error: "Loading authorized read-only view…".into(),
                #[cfg(all(feature = "net", feature = "surfaces"))]
                failure: None,
            });
            #[cfg(all(feature = "net", feature = "surfaces"))]
            if state.failure.is_some() {
                continue;
            }
            if state.pending.is_some() {
                continue;
            }
            let geometry_changed = state.width != width || state.config != self.ui_config;
            // Resizing may reflow a Local view, but cannot accelerate remote reads.
            if inputs.is_none()
                && (!geometry_changed || target.remote.is_some())
                && state
                    .attempted
                    .is_some_and(|at| at.elapsed() < target.refresh_interval())
                && !(live && state.owner_generation != owner_generation)
            {
                continue;
            }
            let reader = self
                .branch_reader
                .clone()
                .filter(|_| target.remote.is_none());
            #[cfg(all(feature = "net", feature = "surfaces"))]
            let remote_reader = target
                .remote
                .as_ref()
                .and_then(|source| self.remote_catalog.as_ref()?.retained_agent(source));
            #[cfg(all(feature = "net", feature = "surfaces"))]
            let has_remote = remote_reader.is_some();
            #[cfg(not(all(feature = "net", feature = "surfaces")))]
            let has_remote = false;
            if reader.is_none() && !has_remote {
                state.error = if target.remote.is_some() {
                    "Remote Agent view unavailable: exact target grant is not admitted; reopen explicitly.".into()
                } else {
                    "Read-only Agent views unavailable: no existing local SQLite reader.".into()
                };
                continue;
            }
            let mode = if inputs.is_some() {
                let Some(revision) = state.cache.as_ref().and_then(|cache| cache.revision) else {
                    continue;
                };
                if live || geometry_changed || reader.is_none() || state.target != target {
                    continue;
                }
                state.inputs = None;
                ReadMode::Inputs(revision)
            } else if live {
                ReadMode::Live
            } else {
                ReadMode::Snapshot
            };
            if geometry_changed {
                self.clear_agent_view_content(tab);
            }
            let Some(generation) = self.agent_view_generation.checked_add(1) else {
                self.clear_agent_view_content(tab);
                self.agent_views.get_mut(&tab).expect("view inserted").error =
                    "Read-only view request IDs exhausted; restart the workspace.".into();
                continue;
            };
            self.agent_view_generation = generation;
            let state = self.agent_views.get_mut(&tab).expect("view inserted");
            state.generation = generation;
            state.width = width;
            state.config = self.ui_config.clone();
            let started = Instant::now();
            if inputs.is_none() {
                state.attempted = Some(started);
            }
            let generation = state.generation;
            let cancel = Arc::new(AtomicBool::new(false));
            state.pending = Some(Pending {
                generation,
                mode,
                cancel: cancel.clone(),
                started,
            });
            let ui = self.ui_config.clone();
            // Arc transcript clones are bounded owner projections; only these
            // presentation fields cross the read executor, never owner commands.
            let live_data = live.then(|| {
                (
                    self.snapshot.turns.clone(),
                    self.snapshot.loaded_resources.clone(),
                    self.snapshot.pending_prompt.clone(),
                    self.snapshot.live.clone(),
                    self.snapshot.live_tools.clone(),
                    self.snapshot.branch.clone(),
                )
            });
            let out = self.background_tx.clone();
            let panic_out = out.clone();
            let panic_target = target.clone();
            if let Err(error) = self.background.try_submit_with_panic("agent-view", move || {
                if cancel.load(Ordering::Acquire) || (target.remote.is_some() && started.elapsed() >= target.freshness()) { return; }
                let branch_target = target.branch_target();
                #[cfg(all(feature = "net", feature = "surfaces"))]
                let remote_result = remote_reader.map(|reader| reader.read_agent(&branch_target).map_err(ViewError::Remote).and_then(|(snapshot, omitted)| render_snapshot(snapshot, &ui, width, Some(omitted)).map_err(ViewError::Other)));
                #[cfg(not(all(feature = "net", feature = "surfaces")))]
                let remote_result: Option<std::result::Result<ViewCache, ViewError>> = None;
                let result = if let (ReadMode::Inputs(revision), Some(reader)) = (mode, reader.as_ref()) {
                    let label = match reader.inspect_inputs(&branch_target, revision) {
                        Ok((activity, retry)) => input_label(&activity, retry.as_ref()),
                        Err(_) => "Inputs and retries unavailable".into(),
                    };
                    Ok(Projection::Inputs(InputCheck {
                        started, revision, actor: reader.actor().clone(), label,
                    }))
                } else if let Some(result) = remote_result {
                    result.map(Projection::Transcript)
                } else if let (Some(reader), Some((turns, resources, pending, answer, tools, branch))) = (reader.as_ref(), live_data) {
                    reader.authorized_title(&branch_target).map_err(|error| ViewError::Other(error.to_string())).map(|title| {
                        let (turns, limited, report) = bounded_turns(&turns);
                        let pending = aw::presentation::tail_text(&pending, 8 * 1024);
                        let answer = aw::presentation::tail_text(&answer, 16 * 1024);
                        let tools_size = serde_json::to_vec(tools.as_slice()).map_or(MAX_RENDER_INPUT + 1, |bytes| bytes.len());
                        let tools = if tools_size <= MAX_RENDER_INPUT { &tools[..tools.len().min(8)] } else { &[] };
                        let mut lines = vec![Line::raw(format!("Read only · {title} · {branch} · exact current Agent branch")),
                            Line::raw(format!("Session {} · branch {}", target.session_id, target.branch_id))];
                        if limited { lines.push(Line::raw("[Recent transcript display; full history/export is unchanged.]")); }
                        report_preview(&mut lines, &turns, report, width);
                        lines.extend(super::super::agent_view::settled_lines(&turns, &resources, &ui, None, width, false));
                        if !pending.is_empty() {
                            let inner = usize::from(width).saturating_sub(usize::from(ui.workspace_output_padding) * 2).max(1);
                            lines.extend(crate::tui::agent_chrome::prompt_lines(pending, &ui, inner));
                            lines.extend(crate::tui::agent_chrome::live_lines(&crate::tui::agent_chrome::LiveProjection { answer, tools }, &ui, inner));
                        }
                        if tools_size > MAX_RENDER_INPUT { lines.push(Line::raw("[Live tool details bounded; inspect the current Agent for complete details.]")); }
                        Projection::Transcript(cache(format!("{title} · {branch}"), lines))
                    })
                } else if let Some(reader) = reader {
                    reader.read(&branch_target).map_err(|error| error.to_string()).and_then(|snapshot| render_snapshot(snapshot, &ui, width, None)).map(Projection::Transcript).map_err(ViewError::Other)
                } else {
                    Err("Exact Agent reader unavailable".into())
                };
                if !cancel.load(Ordering::Acquire) { let _ = out.blocking_send(UiBackgroundResult::AgentView(Reply { tab, target, generation, mode, owner_generation, result })); }
            }, move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::AgentView(Reply { tab, target: panic_target, generation, mode, owner_generation, result: Err("Read-only view reader failed; no Agent action was taken.".into()) }));
            }) {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if self.agent_views[&tab].target.remote.is_some() {
                    self.suspend_remote_agent(tab, "remote Agent read queue unavailable".into(), true);
                    continue;
                }
                if let Some(state) = self.agent_views.get_mut(&tab) { state.pending = None; state.error = error.to_string(); }
            }
        }
    }

    pub(super) fn apply_agent_view_reply(&mut self, reply: Reply) {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        self.expire_remote_agents();
        let Some(view) = self.agent_views.get(&reply.tab) else {
            return;
        };
        if view.target != reply.target
            || self
                .layout
                .tabs
                .get(&reply.tab)
                .and_then(|tab| resource(&tab.target))
                .as_ref()
                != Some(&reply.target)
            || view.pending.as_ref().is_none_or(|pending| {
                pending.generation != reply.generation
                    || pending.mode != reply.mode
                    || pending.cancel.load(Ordering::Acquire)
            })
        {
            return;
        }
        if !self.published_source_matches(&reply.target) {
            self.clear_agent_view_content(reply.tab);
            let view = self
                .agent_views
                .get_mut(&reply.tab)
                .expect("validated view");
            view.pending = None;
            view.attempted = None;
            view.error = "Read-only view unavailable: the State reader changed.".into();
            return;
        }
        if reply.mode == ReadMode::Live
            && (!self.current_resource(&reply.target)
                || self.snapshot.generation < reply.owner_generation)
        {
            self.clear_agent_view_content(reply.tab);
            let view = self
                .agent_views
                .get_mut(&reply.tab)
                .expect("validated view");
            view.pending = None;
            view.attempted = None;
            return;
        }
        let started = view.pending.as_ref().expect("pending checked").started;
        if started.elapsed() >= reply.target.freshness() {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            if reply.target.remote.is_some() {
                self.suspend_remote_agent(reply.tab, ReadFailure::Stale, true);
                return;
            }
            self.clear_agent_view_content(reply.tab);
            let view = self
                .agent_views
                .get_mut(&reply.tab)
                .expect("validated view");
            view.pending = None;
            view.attempted = None;
            view.error = "Read-only view reply expired; revalidating…".into();
            return;
        }
        let old_plain = view.cache.as_ref().map(|cache| cache.plain.clone());
        self.agent_views
            .get_mut(&reply.tab)
            .expect("validated view")
            .pending = None;
        let result = match reply.result {
            Ok(Projection::Inputs(check)) => {
                // Never refresh the transcript's authorization from a metadata read.
                if self.agent_input_status(reply.tab).is_some() {
                    self.agent_views
                        .get_mut(&reply.tab)
                        .expect("validated view")
                        .inputs = Some(check);
                }
                return;
            }
            Ok(Projection::Transcript(cache)) => Ok(cache),
            Err(error) => Err(error),
        };
        let other_bytes: usize = self
            .agent_views
            .iter()
            .filter(|(id, _)| **id != reply.tab)
            .filter_map(|(_, view)| view.cache.as_ref())
            .map(|cache| cache.bytes)
            .sum();
        let result = result.and_then(|cache| {
            if other_bytes + cache.bytes <= MAX_CACHE_BYTES {
                Ok(cache)
            } else {
                Err("Read-only view cache is full (8 MiB); close another view to refresh.".into())
            }
        });
        match result {
            Ok(cache) => {
                let changed = old_plain
                    .as_ref()
                    .is_none_or(|plain| **plain != *cache.plain);
                if changed {
                    self.clear_agent_view_content(reply.tab);
                }
                let view = self
                    .agent_views
                    .get_mut(&reply.tab)
                    .expect("validated view");
                view.cache = Some(cache);
                view.checked = Some(started);
                #[cfg(all(feature = "net", feature = "surfaces"))]
                {
                    view.failure = None;
                }
                view.live = reply.mode == ReadMode::Live;
                view.owner_generation = reply.owner_generation;
                view.error.clear();
                if changed {
                    if let Some(find) = self
                        .find
                        .get(&reply.tab)
                        .filter(|find| !find.query.is_empty())
                    {
                        let query = find.query.clone();
                        let committed = find.committed;
                        let target = self.layout.tabs[&reply.tab].target.clone();
                        self.schedule_find(reply.tab, target, query, committed);
                    }
                }
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Err(ViewError::Remote(failure)) => self.fail_remote_agent(reply.tab, failure),
            Err(ViewError::Other(error)) => {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if reply.target.remote.is_some() {
                    self.fail_remote_agent(reply.tab, "remote Agent projection unavailable".into());
                    return;
                }
                self.clear_agent_view_content(reply.tab);
                self.agent_views
                    .get_mut(&reply.tab)
                    .expect("validated view")
                    .error = format!("Read-only view unavailable: {error}");
            }
        }
    }

    fn published_source_matches(&self, target: &Resource) -> bool {
        if let Some(source) = &target.remote {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            return self
                .remote_catalog
                .as_ref()
                .is_some_and(|catalog| catalog.agent_admission(&source.target_id).is_ok());
            #[cfg(not(all(feature = "net", feature = "surfaces")))]
            {
                let _ = source;
                return false;
            }
        }
        self.branch_reader
            .as_ref()
            .is_some_and(|reader| reader.store_id() == target.store_id)
    }

    pub(super) fn agent_view_fresh(&self, tab: Id) -> bool {
        self.agent_views.get(&tab).is_some_and(|view| {
            self.layout
                .tabs
                .get(&tab)
                .and_then(|tab| resource(&tab.target))
                .as_ref()
                == Some(&view.target)
                && self.published_source_matches(&view.target)
                && view.cache.is_some()
                && view
                    .checked
                    .is_some_and(|at| at.elapsed() < view.target.freshness())
                && (!view.live || self.current_resource(&view.target))
        })
    }

    pub(super) fn agent_view_lines(&self, tab: Id) -> Arc<Vec<Line<'static>>> {
        match self.agent_views.get(&tab) {
            Some(view) if self.agent_view_fresh(tab) => view
                .cache
                .as_ref()
                .expect("fresh cache checked")
                .lines
                .clone(),
            Some(view) => Arc::new(vec![Line::raw(
                if view.target.remote.is_some() && !view.error.is_empty() {
                    view.error.clone()
                } else if !self.published_source_matches(&view.target) {
                    if view.target.remote.is_some() {
                        "Remote Agent view unavailable: exact target grant is not admitted; reopen explicitly.".into()
                    } else {
                        "Read-only view unavailable: the State reader changed.".into()
                    }
                } else if view.error.is_empty() {
                    "Revalidating read-only view…".into()
                } else {
                    view.error.clone()
                },
            )]),
            None => Arc::new(vec![Line::raw("Loading authorized read-only view…")]),
        }
    }

    pub(super) fn agent_view_plain(&self, tab: Id) -> Arc<Vec<String>> {
        if self.agent_view_fresh(tab) {
            return self.agent_views[&tab]
                .cache
                .as_ref()
                .expect("fresh cache checked")
                .plain
                .clone();
        }
        Arc::new(crate::tui::markdown::plain_lines(
            &self.agent_view_lines(tab),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{HistoryState, PrincipalId};
    use aw_store::{SessionBinding, SessionStore};
    use aw_store_api::{PortableSession, PortableSessionSource, SessionBackend, StoreKind};
    use ratatui::backend::TestBackend;

    fn seed(store: &SessionStore, owner: &PrincipalId, member: &PrincipalId, word: &str) -> Target {
        let answer = format!(
            "answer {word}\n{}## Summary\nReady for review.\n## Todo\n- [x] Fix\n- [ ] Verify",
            "readable row\n".repeat(40)
        );
        let turn = super::super::render_tests::turn_with_trace(
            &format!("question {word}"),
            &answer,
            aw::conversation::Outcome::Completed,
            None,
            Some(&answer),
        );
        let document = PortableSession {
            version: 1,
            title: "Same title".into(),
            cwd: None,
            source: PortableSessionSource {
                backend: StoreKind::Sqlite,
                session_id: "seed".into(),
                branch_id: "seed".into(),
                parent_session: None,
            },
            history: HistoryState {
                turns: vec![turn],
                next_turn_id: 2,
                ..HistoryState::default()
            },
        };
        let (session, branch, _) = store
            .import_document(
                owner,
                document,
                SessionBinding {
                    working_directory: PathBuf::from("/fixture"),
                    tool_root: PathBuf::from("/fixture"),
                    system_prompt: String::new(),
                    profile_hint: "fixture".into(),
                    model_hint: "fixture".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        store
            .grant(owner, &session.id, member, Some(false))
            .unwrap();
        store
            .set_agent_collaboration_access(
                owner,
                &session.id,
                &branch.id,
                member,
                aw_store::SessionParticipationPermissions::VIEW_ONLY,
                store
                    .agent_public_revision(owner, &session.id, &branch.id)
                    .unwrap(),
            )
            .unwrap();
        Target::AgentView {
            store_id: store.store_id().unwrap(),
            session_id: session.id,
            branch_id: branch.id,
            remote: None,
        }
    }

    fn fixture() -> (Ui, SessionStore, PrincipalId, PrincipalId, Target, Target) {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("fixture-owner").unwrap();
        let member = PrincipalId::new("fixture-reader").unwrap();
        let a = seed(&store, &owner, &member, "ALPHA");
        let b = seed(&store, &owner, &member, "BETA");
        let mut ui = super::super::render_tests::model();
        ui.snapshot.actor = member.as_str().into();
        ui.branch_reader = Some(branch_view::Reader::new(store.clone(), member.clone()).unwrap());
        ui.snapshot.store_id = Some(store.store_id().unwrap());
        ui.snapshot.session = Some("paused-current-owner".into());
        ui.snapshot.branch_id = Some("paused-current-branch".into());
        ui.snapshot.busy = true;
        ui.snapshot.state_pending = true;
        ui.snapshot.pending_prompt = "Owner's pending turn stays local".into();
        ui.draft.left();
        (ui, store, owner, member, a, b)
    }

    fn draw(ui: &mut Ui) {
        let mut terminal = Terminal::new(TestBackend::new(160, 40)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
    }

    fn replies(ui: &mut Ui, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut seen = 0;
        while seen < count && Instant::now() < deadline {
            if let Ok(reply) = ui.background_rx.try_recv() {
                if matches!(reply, UiBackgroundResult::AgentView(_)) {
                    seen += 1;
                }
                ui.apply_background_result(reply);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(seen, count, "actual bounded reader jobs completed");
    }

    fn read_two(ui: &mut Ui, a: Target, b: Target) -> (Id, Id) {
        ui.open(a);
        let group_a = ui.layout.focused;
        let tab_a = ui.layout.active(group_a).unwrap().id;
        ui.apply(Action::SplitGroup {
            pane: group_a,
            side: Side::Right,
        });
        ui.open(b);
        let tab_b = ui.layout.active(ui.layout.focused).unwrap().id;
        draw(ui);
        ui.schedule_agent_views();
        replies(ui, 2);
        draw(ui);
        (tab_a, tab_b)
    }

    #[test]
    fn readonly_agent_view_refresh_preserves_committed_find_until_consumed() {
        fn finish_find(ui: &mut Ui, tab: Id) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while ui.find_cancel.contains_key(&tab) && Instant::now() < deadline {
                if let Ok(reply) = ui.background_rx.try_recv() {
                    ui.apply_background_result(reply);
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            assert!(!ui.find_cancel.contains_key(&tab));
        }

        let (mut ui, _, _, _, a, _) = fixture();
        let target = resource(&a).unwrap();
        ui.snapshot.session = Some(target.session_id);
        ui.snapshot.branch_id = Some(target.branch_id);
        ui.snapshot.live = "ALPHA initial".into();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        let view_group = ui.layout.focused;
        ui.apply(Action::SplitGroup {
            pane: view_group,
            side: Side::Right,
        });
        ui.open(Target::Help);
        let other_group = ui.layout.focused;
        ui.apply(Action::Focus(view_group));
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        draw(&mut ui);

        // A genuine changed, authorized live frame can already be waiting when
        // Enter commits Find. Deliver that frame before either Find completion.
        ui.snapshot.live = "ALPHA changed".into();
        ui.snapshot.generation += 1;
        ui.schedule_agent_views();
        let deadline = Instant::now() + Duration::from_secs(5);
        let frame = loop {
            if let Ok(UiBackgroundResult::AgentView(reply)) = ui.background_rx.try_recv() {
                break reply;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        ui.update_find(tab, "ALPHA".into(), true);
        assert_eq!(ui.notice, "Searching…");
        let cancelled = ui.find_cancel[&tab].clone();
        let stale_generation = ui.find_generation[&tab];
        ui.apply_agent_view_reply(frame);
        assert!(cancelled.load(Ordering::Acquire));
        assert_ne!(ui.find_generation[&tab], stale_generation);
        finish_find(&mut ui, tab);
        assert_eq!(ui.find[&tab].matches.len(), 1);
        assert_eq!(ui.notice, "1 match · press a flash label or n/N");
        assert!(ui.find[&tab].choosing);

        // A committed miss retains its intent too: later live content may add
        // a match, even though there was no active flash selection beforehand.
        ui.update_find(tab, "GAMMA".into(), true);
        finish_find(&mut ui, tab);
        assert_eq!(ui.notice, "No matches");
        assert!(!ui.find[&tab].choosing);
        draw(&mut ui);
        ui.apply(Action::Focus(other_group));
        ui.notice = "Other pane retains its status".into();
        ui.snapshot.live = "GAMMA newly arrived".into();
        ui.snapshot.generation += 1;
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert_eq!(ui.notice, "Other pane retains its status");
        finish_find(&mut ui, tab);
        assert_eq!(ui.find[&tab].matches.len(), 1);
        assert_eq!(ui.layout.focused, other_group);
        assert_eq!(ui.notice, "Other pane retains its status");
        assert!(ui.find[&tab].choosing);
        ui.apply(Action::Focus(view_group));

        // Once n/N or a flash label consumes that mode, another live refresh
        // keeps the query but must not capture the user's ordinary keys again.
        assert!(ui.cycle_find(true));
        draw(&mut ui);
        ui.snapshot.live = "GAMMA another refresh".into();
        ui.snapshot.generation += 1;
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        finish_find(&mut ui, tab);
        assert_eq!(ui.find[&tab].matches.len(), 1);
        assert!(!ui.find[&tab].choosing);
    }

    #[test]
    fn readonly_agent_view_restored_tab_rejects_find_from_previous_lifetime() {
        let (mut ui, _, _, _, a, b) = fixture();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        let saved = ui.layout.clone();
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        draw(&mut ui);
        ui.update_find(tab, "ALPHA".into(), true);
        let deadline = Instant::now() + Duration::from_secs(5);
        let old = loop {
            if let Ok(reply @ UiBackgroundResult::Find { .. }) = ui.background_rx.try_recv() {
                break reply;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(matches!(&old, UiBackgroundResult::Find { matches, .. } if !matches.is_empty()));

        ui.apply(Action::CloseTab {
            group: ui.layout.group_for(tab).unwrap(),
            tab,
        });
        ui.layout = saved;
        ui.layout.tabs.get_mut(&tab).unwrap().target = b;
        ui.reconcile_layout_state();
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        draw(&mut ui);
        ui.update_find(tab, "ALPHA".into(), true);
        ui.apply_background_result(old);
        assert!(
            ui.find[&tab].matches.is_empty(),
            "old resource's match rows stay inert"
        );
        assert!(
            ui.find_cancel.contains_key(&tab),
            "old lifetime cannot settle the replacement search"
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while ui.find_cancel.contains_key(&tab) && Instant::now() < deadline {
            if let Ok(reply) = ui.background_rx.try_recv() {
                ui.apply_background_result(reply);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(!ui.find_cancel.contains_key(&tab));
        assert!(ui.find[&tab].matches.is_empty());
        assert_eq!(ui.notice, "No matches");
    }

    #[test]
    fn family_inspection_returns_to_the_busy_writer_without_activation() {
        use crate::workspace::owner::{SavedBranch, SavedSession, SavedSubagent};
        let (mut ui, _store, _owner, member, a, b) = fixture();
        ui.snapshot.actor = member.as_str().into();
        let child = resource(&a).unwrap();
        let parent = ui.snapshot.session.clone().unwrap();
        // A projected family edge selects a real view-only branch, not the first fork.
        ui.snapshot.sessions.push(SavedSession {
            id: child.session_id.clone(),
            title: "Same title".into(),
            directory: "/fixture".into(),
            archived: false,
            autonomous: false,
            updated_at: 0,
            turn_count: 1,
            branches: vec![
                SavedBranch {
                    id: "another".into(),
                    name: "fork".into(),
                    parent: Some("main".into()),
                },
                SavedBranch {
                    id: child.branch_id,
                    name: "main".into(),
                    parent: None,
                },
            ],
        });
        ui.snapshot.subagents.push(SavedSubagent {
            parent_session: parent.clone(),
            child_session: child.session_id,
            state: "completed".into(),
            mode: "foreground".into(),
            tool_mode: "off".into(),
            depth: 1,
        });
        ui.open(Target::Conversation);
        let draft = ui.draft.clone();
        draw(&mut ui);
        let inspect = ui
            .hit_regions
            .iter()
            .find_map(|r| match &r.hit {
                Hit::AgentSession(link) if !link.resume => Some(link.clone()),
                _ => None,
            })
            .unwrap();
        assert!(ui.family_action(inspect).is_none());
        let tab = ui.layout.active(ui.layout.focused).unwrap();
        assert_eq!(tab.target, a);
        let id = tab.id;
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        draw(&mut ui);
        assert!(ui.agent_view_plain(id).join("\n").contains("ALPHA"));
        ui.open(Target::Help);
        assert!(!ui.back_to_center_draft() && ui.close_help_on_escape());
        assert_eq!(ui.layout.active(ui.layout.focused).unwrap().id, id);
        assert!(!ui.input && ui.back_to_center_draft());
        assert!(ui.input && ui.snapshot.busy && !ui.switching && ui.parked.is_empty());
        assert_eq!(ui.snapshot.session.as_ref(), Some(&parent));
        assert_eq!(ui.draft, draft);

        // Explicit family search can reach the grandchild through the child,
        // but must not turn a disappeared relation into another selection.
        let leaf = resource(&b).unwrap();
        let mut saved = ui.snapshot.sessions.last().unwrap().clone();
        saved.id = leaf.session_id.clone();
        saved.title = "Leaf review".into();
        saved.branches[1].id = leaf.branch_id;
        ui.snapshot.subagents.push(SavedSubagent {
            parent_session: ui.snapshot.sessions.last().unwrap().id.clone(),
            child_session: leaf.session_id,
            depth: 2,
            ..ui.snapshot.subagents.last().unwrap().clone()
        });
        let middle = ui.snapshot.sessions.len() - 1;
        ui.snapshot.sessions.push(saved);
        ui.open_palette();
        ui.palette.as_mut().unwrap().set("&Leaf review").unwrap();
        let choices = ui.palette_choices();
        assert_eq!(choices.len(), 1);
        assert!(choices[0].description.contains("descendant"));
        assert!(
            !ui.palette_item_allowed(&choices[0]),
            "cannot resume while busy"
        );
        ui.snapshot.sessions[middle].archived = true;
        assert!(ui.palette_choices().is_empty());
        ui.snapshot.sessions[middle].archived = false;
        let choices = ui.palette_choices();
        ui.inspect_palette_branch(&choices);
        assert!(ui.palette.is_some(), "restored row must be reselected");
        ui.palette.as_mut().unwrap().set("&Leaf review").unwrap();
        let choices = ui.palette_choices();
        ui.inspect_palette_branch(&choices);
        let tab = ui.layout.active(ui.layout.focused).unwrap();
        assert_eq!(tab.target, b);
        let id = tab.id;
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        draw(&mut ui);
        assert!(ui.agent_view_plain(id).join("\n").contains("BETA"));

        // Follow the leaf's parent, not the writer's child. Back visits the
        // exact leaf viewport before the busy composer's independent caret.
        ui.scroll.get_mut(&id).unwrap().scroll(5);
        let offset = ui.scroll[&id].offset();
        ui.open_palette();
        ui.palette.as_mut().unwrap().set("&Same title").unwrap();
        let choices = ui.palette_choices();
        assert!(choices[0].description.starts_with("parent"));
        ui.inspect_palette_branch(&choices);
        assert_eq!(ui.layout.active(ui.layout.focused).unwrap().target, a);
        assert!(ui.back_to_center_draft() && !ui.input);
        assert_eq!(ui.layout.active(ui.layout.focused).unwrap().id, id);
        assert_eq!(ui.scroll[&id].offset(), offset);
        assert!(ui.back_to_center_draft() && ui.input);

        ui.set_library(SessionScope::User);
        let pane = ui.layout.focused;
        let leaf = resource(&b).unwrap();
        let row = ui
            .session_rows(pane)
            .iter()
            .position(|row| {
                matches!(&row.item, NavigatorItem::SessionBranch { session, branch }
                if session == &leaf.session_id && branch == &leaf.branch_id)
            })
            .unwrap();
        ui.nav
            .get_mut(&(pane, Navigator::Sessions))
            .unwrap()
            .selected = row;
        ui.open_selected_agent_view();
        assert_eq!(ui.layout.active(ui.layout.focused).unwrap().id, id);
        ui.set_explorer_placement(ExplorerPlacement::Hidden);
        assert!(ui.back_to_center_draft());
        draw(&mut ui);
        assert_eq!(ui.layout.focused, pane);
        assert!(ui.pane_visible(pane) && !ui.input);
        assert_eq!(ui.nav[&(pane, Navigator::Sessions)].selected, row);
        assert!(ui.snapshot.busy && !ui.switching && ui.parked.is_empty());
        assert_eq!(ui.snapshot.session.as_ref(), Some(&parent));
        assert_eq!(ui.draft, draft);
    }

    #[test]
    fn readonly_agent_views_two_real_targets_keep_owner_draft_and_independent_state() {
        let (mut ui, store, owner, _, a, b) = fixture();
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        let agent = (
            ui.snapshot.session.clone(),
            ui.snapshot.branch_id.clone(),
            ui.snapshot.pending_prompt.clone(),
            ui.snapshot.generation,
        );
        let sessions = store.list(&owner).unwrap();
        let heads = sessions
            .iter()
            .map(|session| store.branches(&owner, &session.id).unwrap())
            .collect::<Vec<_>>();
        let (ta, tb) = read_two(&mut ui, a, b);
        // View permits the transcript, not the Session owner's mailbox.
        let checked = ui.agent_views[&tb].checked;
        ui.check_agent_inputs();
        replies(&mut ui, 1);
        assert_eq!(ui.agent_views[&tb].checked, checked);
        assert_eq!(
            ui.agent_input_status(tb),
            Some("Inputs and retries unavailable")
        );
        assert!(ui.agent_view_plain(ta).join("\n").contains("ALPHA"));
        assert!(!ui.agent_view_plain(ta).join("\n").contains("BETA"));
        let rows = ui.agent_view_plain(ta);
        assert!(rows[2].contains("Summary: Ready for review."));
        assert!(rows[3].contains("1/2 done"));
        assert!(ui.agent_view_plain(tb).join("\n").contains("BETA"));
        assert!(!ui.can_submit && !ui.input, "pinned views have no composer");
        ui.scroll.get_mut(&ta).unwrap().scroll(5);
        assert_ne!(ui.scroll[&ta].offset(), ui.scroll[&tb].offset());
        assert!(ui.schedule_find(
            ta,
            ui.layout.tabs[&ta].target.clone(),
            "ALPHA".into(),
            false
        ));
        assert!(ui.schedule_find(tb, ui.layout.tabs[&tb].target.clone(), "BETA".into(), false));
        let deadline = Instant::now() + Duration::from_secs(5);
        while (ui.find[&ta].matches.is_empty() || ui.find[&tb].matches.is_empty())
            && Instant::now() < deadline
        {
            if let Ok(reply) = ui.background_rx.try_recv() {
                ui.apply_background_result(reply);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(!ui.find[&ta].matches.is_empty() && !ui.find[&tb].matches.is_empty());
        let ga = ui.layout.group_for(ta).unwrap();
        let gb = ui.layout.group_for(tb).unwrap();
        ui.apply(Action::Focus(ga));
        ui.text_selection = Some(TextSelection {
            tab: ta,
            anchor: TextPoint { line: 0, col: 0 },
            current: TextPoint { line: 0, col: 3 },
        });
        ui.apply(Action::Focus(gb));
        ui.text_selection = Some(TextSelection {
            tab: tb,
            anchor: TextPoint { line: 1, col: 0 },
            current: TextPoint { line: 1, col: 5 },
        });
        ui.apply(Action::Focus(ga));
        assert_eq!(ui.text_selection.as_ref().unwrap().tab, ta);
        assert_eq!(ui.saved_selections[&tb].anchor.line, 1);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert_eq!(
            (
                ui.snapshot.session.clone(),
                ui.snapshot.branch_id.clone(),
                ui.snapshot.pending_prompt.clone(),
                ui.snapshot.generation
            ),
            agent
        );
        for (session, before) in sessions.iter().zip(heads) {
            let after = store.branches(&owner, &session.id).unwrap();
            assert_eq!(after[0].head, before[0].head);
            assert_eq!(after[0].revision, before[0].revision);
            assert!(after[0].active_run.is_none());
            assert_eq!(store.usage(&owner, &session.id).unwrap().model_calls, 0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn inactive_inputs_are_an_explicit_check_not_a_transcript_subscription() -> Result<()> {
        let root = crate::test_support::temp_dir("inactive-inputs");
        let store = SessionStore::open(&root)?;
        let owner = PrincipalId::new("fixture-owner")?;
        let member = PrincipalId::new("fixture-reader")?;
        let target = seed(&store, &owner, &member, "ALPHA");
        let pin = resource(&target).unwrap();
        let session = store.session(&owner, &pin.session_id)?;
        let mut ui = super::super::render_tests::model();
        ui.snapshot.store_id = Some(pin.store_id);
        ui.snapshot.actor = owner.as_str().into();
        ui.branch_reader = Some(branch_view::Reader::new(store.clone(), owner.clone())?);
        let draft = ui.draft.clone();
        let writer = ui.snapshot.session.clone();
        ui.open(target);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert!(ui.agent_views[&tab].inputs.is_none());

        let fact = store.actor_queue_enqueue(
            &owner,
            aw_store::ActorQueueRequest {
                request_id: "private-id".into(),
                session_id: pin.session_id.clone(),
                branch_id: pin.branch_id,
                recipient_site: "local".into(),
                sender: "private-sender".into(),
                message_id: 1,
                writer_epoch: store
                    .workspace_writer(&owner, None, &session.workspace_id)?
                    .writer_epoch,
                target: aw_store::QueueTarget::Auto,
                priority: 0,
            },
            "private-body",
        )?;
        draw(&mut ui);
        ui.agent_views.get_mut(&tab).unwrap().attempted = None;
        ui.schedule_agent_views(); // ordinary transcript revalidation
        replies(&mut ui, 1);
        assert!(ui.agent_views[&tab].inputs.is_none());
        draw(&mut ui);
        let checked = ui.agent_views[&tab].checked;
        ui.check_agent_inputs();
        replies(&mut ui, 1);
        assert_eq!(ui.agent_input_status(tab), Some("Pending"));
        assert_eq!(ui.agent_views[&tab].checked, checked);
        assert!(!ui.agent_view_plain(tab).join("\n").contains("private-"));
        assert_eq!(ui.snapshot.session, writer);
        assert_eq!(ui.draft, draft);
        assert_eq!(
            store.actor_queue_fact(&owner, &pin.session_id, "private-id")?,
            fact
        );
        ui.snapshot.actor = member.as_str().into();
        assert!(ui.agent_input_status(tab).is_none());
        drop(ui);
        drop(store);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn readonly_agent_views_revocation_without_head_change_erases_derived_state() {
        let (mut ui, store, owner, member, a, b) = fixture();
        let target = resource(&a).unwrap();
        let head = store.branches(&owner, &target.session_id).unwrap()[0]
            .head
            .clone();
        let (ta, tb) = read_two(&mut ui, a, b);
        ui.find.insert(
            ta,
            FindState {
                query: "ALPHA".into(),
                matches: vec![1],
                selected: 0,
                choosing: false,
                committed: false,
            },
        );
        ui.saved_selections.insert(
            ta,
            TextSelection {
                tab: ta,
                anchor: TextPoint { line: 0, col: 0 },
                current: TextPoint { line: 0, col: 2 },
            },
        );
        store
            .grant(&owner, &target.session_id, &member, None)
            .unwrap();
        ui.agent_views.get_mut(&ta).unwrap().attempted = None;
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert!(ui.agent_view_plain(ta).join("\n").contains("unavailable"));
        assert!(!ui.agent_view_plain(ta).join("\n").contains("ALPHA"));
        assert!(!ui.agent_view_plain(ta).join("\n").contains("1/2 done"));
        assert!(ui.find[&ta].matches.is_empty());
        assert!(!ui.saved_selections.contains_key(&ta));
        assert!(!ui.selectable_views.contains_key(&ta));
        assert!(ui.agent_view_plain(tb).join("\n").contains("BETA"));
        assert_eq!(
            store.branches(&owner, &target.session_id).unwrap()[0].head,
            head
        );
    }

    #[test]
    fn readonly_agent_views_closed_delayed_and_wrong_resource_replies_stay_inert() {
        let (mut ui, _, _, _, a, _) = fixture();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        draw(&mut ui);
        ui.schedule_agent_views();
        let deadline = Instant::now() + Duration::from_secs(5);
        let reply = loop {
            if let Ok(UiBackgroundResult::AgentView(reply)) = ui.background_rx.try_recv() {
                break reply;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        ui.agent_views
            .get_mut(&tab)
            .unwrap()
            .pending
            .as_mut()
            .unwrap()
            .started = Instant::now() - FRESH_FOR;
        ui.apply_agent_view_reply(reply);
        assert!(
            ui.agent_views[&tab].cache.is_none(),
            "delayed initial read never renews stale authorization"
        );
        draw(&mut ui);
        ui.schedule_agent_views();
        let pending = ui.agent_views[&tab].pending.as_ref().unwrap();
        let mut wrong = ui.agent_views[&tab].target.clone();
        wrong.branch_id = "wrong-branch".into();
        let generation = pending.generation;
        ui.apply_agent_view_reply(Reply {
            tab,
            target: wrong,
            generation,
            mode: ReadMode::Snapshot,
            owner_generation: ui.snapshot.generation,
            result: Ok(Projection::Transcript(cache(
                "wrong".into(),
                vec![Line::raw("WRONG CONTENT")],
            ))),
        });
        assert!(ui.agent_views[&tab].cache.is_none());
        let target = ui.agent_views[&tab].target.clone();
        let focus = ui.layout.focused;
        ui.apply(Action::CloseTab {
            group: ui.layout.group_for(tab).unwrap(),
            tab,
        });
        ui.apply_agent_view_reply(Reply {
            tab,
            target,
            generation,
            mode: ReadMode::Snapshot,
            owner_generation: 0,
            result: Ok(Projection::Transcript(cache(
                "closed".into(),
                vec![Line::raw("CLOSED CONTENT")],
            ))),
        });
        assert!(!ui.agent_views.contains_key(&tab));
        assert_eq!(ui.layout.focused, focus);
        assert!(!ui.selectable_views.contains_key(&tab));
    }

    #[test]
    fn readonly_agent_views_current_live_frame_survives_token_generation_and_drops_on_identity_change(
    ) {
        let (mut ui, _, _, _, a, _) = fixture();
        let target = resource(&a).unwrap();
        ui.snapshot.session = Some(target.session_id.clone());
        ui.snapshot.branch_id = Some(target.branch_id.clone());
        ui.snapshot.live = "Authorized live answer".into();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        draw(&mut ui);
        ui.schedule_agent_views();
        ui.snapshot.generation += 100; // ordinary token updates do not change authority/resource
        replies(&mut ui, 1);
        assert!(ui
            .agent_view_plain(tab)
            .join("\n")
            .contains("Authorized live answer"));
        ui.snapshot.branch_id = Some("different-owner-branch".into());
        ui.expire_agent_views();
        assert!(ui.agent_views[&tab].cache.is_none());
        assert!(!ui
            .agent_view_plain(tab)
            .join("\n")
            .contains("Authorized live answer"));
        draw(&mut ui);
        ui.schedule_agent_views();
        // A repeated scheduler pass must not cancel the replacement strict read
        // because the previous cache used to follow the current owner.
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert!(ui.agent_view_plain(tab).join("\n").contains("ALPHA"));
        assert!(!ui.agent_views[&tab].live);
    }

    #[test]
    fn readonly_agent_views_large_unicode_history_keeps_bounded_recent_answer() {
        let mut turn = super::super::render_tests::turn_with_trace(
            "large prompt",
            &"界🙂".repeat(100_000),
            aw::conversation::Outcome::Completed,
            None,
            None,
        );
        turn.answer
            .push_str("\n## Summary\nIncomplete\n## Todo\n- [ ] LATEST ANSWER");
        let (turns, limited, report) = bounded_turns(&[turn]);
        assert!(report.is_none());
        assert!(limited);
        assert!(turns[0].answer.ends_with("LATEST ANSWER"));
        assert!(turns[0].context_messages.is_empty());
        for width in [0, 1, 80] {
            let lines = super::super::super::agent_view::settled_lines(
                &turns,
                &Default::default(),
                &Default::default(),
                None,
                width,
                false,
            );
            let cache = cache("bounded".into(), lines);
            assert!(cache.bytes <= MAX_VIEW_BYTES);
            assert!(cache.lines.len() <= MAX_ROWS);
            let letters = cache
                .plain
                .concat()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>();
            assert!(
                letters.contains("LATESTANSWER"),
                "latest authoritative answer survives width {width}: {:?}",
                cache.plain.iter().rev().take(20).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn readonly_agent_views_layout_reopen_aba_and_retarget_cancel_auxiliary_state() {
        let (mut ui, _, _, _, a, b) = fixture();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        let saved = ui.layout.clone();
        draw(&mut ui);
        ui.schedule_agent_views();
        let deadline = Instant::now() + Duration::from_secs(5);
        let old = loop {
            if let Ok(UiBackgroundResult::AgentView(reply)) = ui.background_rx.try_recv() {
                break reply;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        ui.apply(Action::CloseTab {
            group: ui.layout.group_for(tab).unwrap(),
            tab,
        });
        ui.layout = saved; // saved layout legitimately reuses the exact tab/resource identity
        ui.reconcile_layout_state();
        draw(&mut ui);
        ui.schedule_agent_views();
        assert_ne!(
            ui.agent_views[&tab].pending.as_ref().unwrap().generation,
            old.generation
        );
        ui.apply_agent_view_reply(old);
        assert!(
            ui.agent_views[&tab].cache.is_none(),
            "old lifetime reply cannot match restored tab"
        );
        replies(&mut ui, 1);
        draw(&mut ui);
        ui.find.insert(
            tab,
            FindState {
                query: "ALPHA".into(),
                matches: vec![1],
                selected: 0,
                choosing: false,
                committed: false,
            },
        );
        let cancel = Arc::new(AtomicBool::new(false));
        ui.find_cancel.insert(tab, cancel.clone());
        ui.find_generation.insert(tab, 10);
        ui.text_selection = Some(TextSelection {
            tab,
            anchor: TextPoint { line: 0, col: 0 },
            current: TextPoint { line: 0, col: 4 },
        });
        ui.layout.tabs.get_mut(&tab).unwrap().target = b;
        ui.reconcile_layout_state();
        assert!(cancel.load(Ordering::Acquire));
        assert!(ui.text_selection.is_none());
        assert!(!ui.selectable_views.contains_key(&tab));
        assert!(!ui.agent_views.contains_key(&tab));
        ui.apply_background_result(UiBackgroundResult::Find {
            tab,
            generation: 10,
            query: "ALPHA".into(),
            matches: vec![2],
            choosing: true,
            error: None,
        });
        assert!(
            ui.find[&tab].matches.is_empty(),
            "old target's find reply stays inert"
        );
    }

    #[test]
    fn readonly_agent_views_expired_last_frame_cannot_be_copied_before_timer() {
        let (mut ui, _, _, _, a, b) = fixture();
        let (tab, _) = read_two(&mut ui, a, b);
        ui.text_selection = Some(TextSelection {
            tab,
            anchor: TextPoint { line: 0, col: 0 },
            current: TextPoint { line: 0, col: 4 },
        });
        assert!(ui.selection_text().is_some());
        ui.agent_views.get_mut(&tab).unwrap().checked = Some(Instant::now() - FRESH_FOR);
        assert!(
            ui.selection_text().is_none(),
            "copy uses freshness rather than only last painted geometry"
        );
    }

    #[test]
    fn readonly_agent_views_open_action_uses_ids_and_preserves_limit_error() {
        let (mut ui, store, owner, _, a, _) = fixture();
        let target = resource(&a).unwrap();
        let info = store.session(&owner, &target.session_id).unwrap();
        ui.snapshot.sessions = vec![super::super::super::owner::SavedSession {
            id: target.session_id.clone(),
            title: info.title,
            directory: "/fixture".into(),
            autonomous: false,
            archived: false,
            updated_at: 0,
            turn_count: 1,
            branches: vec![super::super::super::owner::SavedBranch {
                id: target.branch_id.clone(),
                name: "display name, not ID".into(),
                parent: None,
            }],
        }];
        let nav = ui.explorer_pane().unwrap();
        ui.apply(Action::SetNavigator {
            pane: nav,
            kind: Navigator::Sessions,
        });
        ui.nav
            .entry((nav, Navigator::Sessions))
            .or_default()
            .display = NavDisplay::List;
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        ui.apply(Action::Focus(nav));
        ui.open_selected_agent_view();
        assert_eq!(ui.layout.active(ui.layout.focused).unwrap().target, a);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        // A different exact target cannot replace an existing view at the global limit.
        while ui.layout.tabs.len() < 32 {
            ui.open(Target::File {
                scope_id: ScopeId::launch(),
                path: format!("fixture-{}.txt", ui.layout.tabs.len()),
            });
        }
        ui.snapshot.sessions[0].branches[0].id = "different-branch".into();
        ui.apply(Action::Focus(nav));
        ui.open_selected_agent_view();
        assert!(!ui.notice.contains("view opened"));
        assert!(
            ui.notice.contains("limit") || ui.notice.contains("32"),
            "{}",
            ui.notice
        );
    }

    #[test]
    fn readonly_agent_views_published_reader_loss_or_store_change_hides_immediately() {
        let (mut ui, _, _, member, a, b) = fixture();
        let (tab, _) = read_two(&mut ui, a, b);
        ui.text_selection = Some(TextSelection {
            tab,
            anchor: TextPoint { line: 0, col: 0 },
            current: TextPoint { line: 0, col: 4 },
        });
        let original = ui.branch_reader.take().unwrap();
        assert!(!ui.agent_view_plain(tab).join("\n").contains("ALPHA"));
        assert!(ui.selection_text().is_none());
        ui.branch_reader =
            Some(branch_view::Reader::new(SessionStore::in_memory().unwrap(), member).unwrap());
        assert!(!ui.agent_view_fresh(tab));
        ui.expire_agent_views();
        assert!(ui.agent_views[&tab].cache.is_none());
        ui.branch_reader = Some(original);
        assert!(
            !ui.agent_view_fresh(tab),
            "restoring a reader does not resurrect the old grant"
        );
    }

    #[test]
    fn readonly_agent_views_current_live_authorization_revokes_without_new_head() {
        let (mut ui, store, owner, member, a, _) = fixture();
        let target = resource(&a).unwrap();
        ui.snapshot.session = Some(target.session_id.clone());
        ui.snapshot.branch_id = Some(target.branch_id.clone());
        ui.snapshot.live = "LIVE PRIVATE ANSWER".into();
        ui.open(a);
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        draw(&mut ui);
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert!(ui
            .agent_view_plain(tab)
            .join("\n")
            .contains("LIVE PRIVATE ANSWER"));
        let before = store.branches(&owner, &target.session_id).unwrap()[0].clone();
        store
            .grant(&owner, &target.session_id, &member, None)
            .unwrap();
        draw(&mut ui);
        ui.agent_views.get_mut(&tab).unwrap().attempted = None;
        ui.schedule_agent_views();
        replies(&mut ui, 1);
        assert!(!ui
            .agent_view_plain(tab)
            .join("\n")
            .contains("LIVE PRIVATE ANSWER"));
        assert!(ui.agent_view_plain(tab).join("\n").contains("unavailable"));
        let after = &store.branches(&owner, &target.session_id).unwrap()[0];
        assert_eq!(
            (&after.head, after.revision),
            (&before.head, before.revision)
        );
    }
}
