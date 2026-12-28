//! Global views over the workspace owner's projection. No second Agent or scheduler.
use super::chrome::{caption, inset, take_rows};
use super::*;
use crate::tui::theme::Palette;

#[cfg(feature = "pipelines")]
mod automation;
#[cfg(all(feature = "net", feature = "surfaces"))]
mod branches;
mod machines;
use crate::workspace::owner::{SavedBranch, SavedSession};
use aw::config::{WorkspaceBranch, MAX_WORKSPACE_WATCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Sessions,
    Automations,
    Machines,
}

const PAGES: [(Page, &str); 3] = [
    (Page::Sessions, "Sessions"),
    (Page::Automations, "Automations"),
    (Page::Machines, "Machines"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    List,
    Board,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Filter,
    Watch,
    Rules,
    History,
    Machines,
}

impl Mode {
    fn choices(page: Page) -> &'static [(Self, &'static str)] {
        match page {
            Page::Sessions => &[
                (Self::List, "List"),
                (Self::Board, "Board"),
                (Self::Watch, "Watch"),
            ],
            Page::Automations => &[(Self::Rules, "Rules"), (Self::History, "History")],
            Page::Machines => &[(Self::Machines, "Configured machines")],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Back,
    Search,
    New,
    Page(Page),
    Mode(Mode),
    Open(usize),
    Pin(usize),
    SelectMachine(usize, Option<machines::View>),
    OpenView(usize, machines::View),
    #[cfg(feature = "pipelines")]
    RuleAction(bool),
}

#[derive(Clone, PartialEq, Eq)]
enum Destination {
    Session(WorkspaceBranch),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Filter(Option<String>),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    RemoteBranch {
        generation: u64,
        index: usize,
    },
    Draft,
    #[cfg(feature = "pipelines")]
    Rule(String),
    Machine(machines::Machine),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    NeedsYou,
    Working,
    Saved,
    Finished,
    #[cfg(feature = "pipelines")]
    Upcoming,
    #[cfg(feature = "pipelines")]
    Paused,
    Local,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote,
}

impl Group {
    fn heading(self, p: Palette) -> (&'static str, Color) {
        match self {
            Self::NeedsYou => ("! Needs you", p.warning),
            Self::Working => ("◐ Working", p.accent),
            Self::Saved => ("○ Saved", p.muted),
            Self::Finished => ("✓ Finished", p.success),
            #[cfg(feature = "pipelines")]
            Self::Upcoming => ("Upcoming", p.accent),
            #[cfg(feature = "pipelines")]
            Self::Paused => ("Paused", p.muted),
            Self::Local => ("Local", p.success),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote => ("Remote · read-only", p.accent),
        }
    }
}

struct Card {
    group: Group,
    title: String,
    detail: String,
    target: Destination,
}

struct DraftReturn {
    inspection: Id,
    conversation: Id,
    store: Option<String>,
    actor: String,
    session: Option<String>,
    branch: Option<String>,
}

#[derive(Default)]
pub(in crate::workspace) struct Center {
    page: Option<Page>,
    mode: Mode,
    filter: String,
    search: Option<Editor>,
    selected: usize,
    machine_view: Option<machines::View>,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    machine_filter: Option<String>,
    draft_return: Option<DraftReturn>,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    machine_paint: Option<Instant>,
    // Resolve input against the targets actually displayed, not a newer row index.
    cards: Vec<Card>,
    hits: Vec<(Rect, Link)>,
    pub(in crate::workspace) watch: BTreeSet<WorkspaceBranch>,
    notice: Option<String>,
    #[cfg(feature = "pipelines")]
    automation: automation::Panel,
}

fn resolve<'a>(
    s: &'a Snapshot,
    target: &WorkspaceBranch,
    scope: SessionScope,
) -> Option<(&'a SavedSession, &'a SavedBranch)> {
    if s.store_id.as_ref() != Some(&target.store) || s.actor != target.actor {
        return None;
    }
    let session = s
        .sessions
        .iter()
        .find(|v| v.id == target.session && scope.includes(v))?;
    let branch = session.branches.iter().find(|b| b.id == target.branch)?;
    Some((session, branch))
}

fn session_card(
    s: &Snapshot,
    store: &str,
    session: &SavedSession,
    branch: &SavedBranch,
    recovery: bool,
) -> Card {
    let current =
        s.session.as_ref() == Some(&session.id) && s.branch_id.as_ref() == Some(&branch.id);
    // A saved delegation describes a run, not a live Job or another fork.
    let child = s
        .subagents
        .iter()
        .find(|a| branch.parent.is_none() && a.child_session == session.id);
    let group = if current && (s.needs_inspection || recovery) {
        Group::NeedsYou
    } else if current && s.turn_started.is_some() {
        Group::Working
    } else if current
        && s.turns
            .last()
            .is_some_and(|t| t.outcome == aw_agent_core::Outcome::Completed)
    {
        Group::Finished
    } else {
        match child.map(|a| a.state.as_str()) {
            Some("failed" | "needs_inspection") => Group::NeedsYou,
            _ => Group::Saved,
        }
    };
    let prefix = if current {
        "● "
    } else if child.is_some() {
        "↳ "
    } else {
        ""
    };
    let recorded = child.filter(|_| !current).map_or_else(String::new, |item| {
        format!(" · Run recorded: {}", aw_editor::display(&item.state))
    });
    let turns = if session.turn_count == 1 {
        "turn"
    } else {
        "turns"
    };
    let branches = if session.branches.len() > 1 {
        format!(" · {} branches", session.branches.len())
    } else {
        String::new()
    };
    Card {
        group,
        title: format!("{prefix}{}", session.title),
        detail: format!(
            "{}{recorded}{branches} · {} session {turns} · {} · {}",
            branch.name,
            session.turn_count,
            relative_age(session.updated_at),
            session.directory
        ),
        target: Destination::Session(WorkspaceBranch {
            store: store.to_owned(),
            actor: s.actor.clone(),
            session: session.id.clone(),
            branch: branch.id.clone(),
        }),
    }
}

impl Center {
    pub(super) fn is_open(&self) -> bool {
        self.page.is_some()
    }

    pub(super) fn forget_return(&mut self) {
        self.draft_return = None;
    }

    fn close(&mut self) {
        self.page = None;
        self.reset_rows();
        self.search = None;
        self.filter.clear();
        #[cfg(all(feature = "net", feature = "surfaces"))]
        {
            self.machine_filter = None;
        }
    }

    fn toggle_watch(
        &mut self,
        s: &Snapshot,
        target: WorkspaceBranch,
        worker: &Worker,
    ) -> Result<bool> {
        if resolve(s, &target, SessionScope::User).is_none() {
            return Err(Error::Conflict(
                "Watch requires a visible saved branch in Sessions",
            ));
        }
        let mut next = self.watch.clone();
        let add = !next.remove(&target);
        if add {
            if next.len() >= MAX_WORKSPACE_WATCH {
                return Err(Error::Limit("Watch is full · remove a saved branch first"));
            }
            next.insert(target);
        }
        worker.persist_watch(next.clone())?;
        self.watch = next;
        Ok(add)
    }

    fn searchable(&self) -> bool {
        matches!(
            self.mode,
            Mode::List | Mode::Board | Mode::Watch | Mode::History
        )
    }

    fn query(&self) -> &str {
        self.search
            .as_ref()
            .map_or(self.filter.as_str(), Editor::text)
            .trim()
    }

    fn start_search(&mut self) {
        self.notice = None;
        let mut editor = Editor::default();
        if let Err(error) = editor.set(self.filter.clone()) {
            self.notice = Some(error.to_string());
            return;
        }
        self.search = Some(editor);
    }

    fn reset_rows(&mut self) {
        self.selected = 0;
        self.hits.clear();
        self.cards.clear();
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(editor) = &mut self.search {
            self.notice = editor
                .insert(&text.replace(['\r', '\n', '\t'], " "))
                .err()
                .map(|e| e.to_string());
            self.reset_rows();
        }
    }

    fn search_key(&mut self, key: KeyEvent) -> bool {
        if let Some(editor) = &mut self.search {
            self.notice = None;
            match key.code {
                KeyCode::Esc => self.search = None,
                KeyCode::Enter => {
                    self.filter = editor.text().trim().to_owned();
                    self.search = None;
                }
                _ => {
                    self.notice = edit_key(editor, key, EditMode::SingleLine)
                        .err()
                        .map(|e| e.to_string())
                }
            }
            self.reset_rows();
        } else if self.searchable()
            && (key.code == KeyCode::Char('/')
                || (key.code == KeyCode::Char('f') && key.modifiers == KeyModifiers::CONTROL))
        {
            self.start_search();
        } else if key.code == KeyCode::Esc && self.searchable() && !self.filter.is_empty() {
            self.filter.clear();
            self.reset_rows();
        } else {
            return false;
        }
        true
    }

    fn switch(&mut self, mode: Mode) {
        self.notice = None;
        #[cfg(feature = "pipelines")]
        {
            self.automation = automation::Panel::default();
        }
        self.mode = mode;
        #[cfg(all(feature = "net", feature = "surfaces"))]
        {
            self.machine_filter = None;
        }
        self.search = None;
        if !self.searchable() && self.page != Some(Page::Sessions) {
            self.filter.clear();
        }
        self.machine_view = None;
        self.reset_rows();
    }

    pub(super) fn invalidate_hits(&mut self) {
        self.hits.clear();
        #[cfg(feature = "pipelines")]
        self.automation.invalidate();
    }

    pub(super) fn move_by(&mut self, delta: isize) {
        self.notice = None;
        let next = self
            .selected
            .saturating_add_signed(delta)
            .min(self.cards.len().saturating_sub(1));
        if self.selected != next {
            self.machine_view = None;
            self.selected = next;
        }
    }

    fn visible_watch<'a>(
        &'a self,
        s: &'a Snapshot,
    ) -> impl Iterator<Item = (&'a SavedSession, &'a SavedBranch)> + 'a {
        self.watch
            .iter()
            .filter_map(move |target| resolve(s, target, SessionScope::User))
    }

    fn sessions(
        &self,
        s: &Snapshot,
        draft: bool,
        recovery: bool,
        parked: &BTreeMap<WorkspaceBranch, Editor>,
    ) -> Vec<Card> {
        let history = self.mode == Mode::History;
        let scope = if history {
            SessionScope::Autonomous
        } else {
            SessionScope::User
        };
        let query = self.query().to_lowercase();
        let mut cards = Vec::new();
        if !history
            && ("draft".contains(&query) || s.root.to_lowercase().contains(&query))
            && self.mode != Mode::Watch
            && s.session.is_none()
            && (draft || recovery || !s.before_first_turn())
        {
            cards.push(Card {
                group: if s.needs_inspection || recovery {
                    Group::NeedsYou
                } else if s.busy {
                    Group::Working
                } else {
                    Group::Saved
                },
                title: "Draft".into(),
                detail: s.root.clone(),
                target: Destination::Draft,
            });
        }
        let Some(store) = &s.store_id else {
            return cards;
        };
        if self.mode == Mode::Watch {
            let mut rows = self.visible_watch(s).collect::<Vec<_>>();
            rows.sort_by_key(|(session, _)| std::cmp::Reverse(session.updated_at));
            for (session, branch) in rows {
                if session_nav::matches_session(session, &query)
                    || branch.name.to_lowercase().contains(&query)
                {
                    cards.push(session_card(s, store, session, branch, recovery));
                }
            }
        } else {
            for session in s.sessions.iter().filter(|session| scope.includes(session)) {
                if !query.is_empty() {
                    let all = session_nav::matches_session(session, &query);
                    for branch in &session.branches {
                        if all || branch.name.to_lowercase().contains(&query) {
                            cards.push(session_card(s, store, session, branch, recovery));
                        }
                    }
                } else if let Some(branch) = session_nav::primary_branch(
                    session,
                    s.session.as_deref(),
                    s.branch_id.as_deref().unwrap_or_default(),
                ) {
                    cards.push(session_card(s, store, session, branch, recovery));
                }
            }
        }
        // Keep parked forks reachable even when List collapses to the primary branch.
        for key in parked.keys() {
            if let Some(card) = cards
                .iter_mut()
                .find(|c| matches!(&c.target, Destination::Session(target) if target == key))
            {
                card.detail.insert_str(0, "Draft · ");
            } else if query.is_empty() && self.mode != Mode::Watch {
                if let Some((session, branch)) = resolve(s, key, scope) {
                    let mut card = session_card(s, store, session, branch, recovery);
                    card.detail.insert_str(0, "Draft · ");
                    cards.push(card);
                }
            }
        }
        cards.sort_by_key(|c| c.group);
        cards
    }
}

impl Ui {
    pub(super) fn show_center(&mut self, page: Page) {
        self.center.page = Some(page);
        self.center.filter.clear();
        self.center.switch(Mode::choices(page)[0].0);
    }

    pub(super) fn family_action(&mut self, link: FamilyLink) -> Option<Command> {
        if self.switching
            || self.layout_generation != link.layout
            || self.snapshot.generation != link.snapshot
        {
            return None;
        }
        let group = self.layout.group_for(link.tab)?;
        if !self
            .layout
            .active(group)
            .is_some_and(|tab| tab.id == link.tab && tab.target == Target::Conversation)
        {
            return None;
        }
        self.apply(Action::Focus(group));
        let FamilyLink {
            session, branch, ..
        } = link;
        if link.resume {
            return Some(Command::Resume { session, branch });
        }
        self.inspect_branch(|ui| ui.open_local_agent_view(session, branch));
        None
    }

    pub(super) fn inspect_palette_branch(&mut self, choices: &[PaletteItem]) {
        if self.switching {
            return;
        }
        let Some(index) = self
            .palette
            .as_ref()
            .and_then(|p| p.selected(choices.len()))
        else {
            return;
        };
        let PaletteTarget::Session { session, branch } = &choices[index].target else {
            return;
        };
        self.close_palette();
        self.inspect_branch(|ui| ui.open_local_agent_view(session.clone(), branch.clone()));
    }

    fn inspect_branch(&mut self, open: impl FnOnce(&mut Ui) -> bool) {
        let origin = self
            .layout
            .active(self.layout.focused)
            .filter(|tab| matches!(tab.target, Target::Conversation))
            .map(|tab| tab.id);
        if !open(self) {
            if self.center.is_open() {
                self.center.notice = Some(self.notice.clone());
            }
            return;
        }
        if self.center.is_open() {
            self.center.close();
        }
        self.center.draft_return =
            origin
                .zip(self.layout.active(self.layout.focused))
                .map(|(conversation, tab)| DraftReturn {
                    inspection: tab.id,
                    conversation,
                    store: self.snapshot.store_id.clone(),
                    actor: self.snapshot.actor.clone(),
                    session: self.snapshot.session.clone(),
                    branch: self.snapshot.branch_id.clone(),
                });
        if self.center.draft_return.is_some() {
            self.notice = "Read-only branch · Esc returns to the local draft".into();
        }
    }

    pub(super) fn back_to_center_draft(&mut self) -> bool {
        let Some(link) = &self.center.draft_return else {
            return false;
        };
        if !self.layout.active(self.layout.focused).is_some_and(|tab| {
            tab.id == link.inspection && matches!(tab.target, Target::AgentView { .. })
        }) {
            return false;
        }
        let tab = link.conversation;
        let group = self.layout.group_for(tab).filter(|_| {
            self.layout
                .tabs
                .get(&tab)
                .is_some_and(|t| matches!(t.target, Target::Conversation))
                && self.snapshot.store_id == link.store
                && self.snapshot.actor == link.actor
                && self.snapshot.session == link.session
                && self.snapshot.branch_id == link.branch
        });
        self.center.draft_return = None;
        if let Some(group) = group {
            self.apply(Action::Select { group, tab });
            self.input = self
                .layout
                .active(self.layout.focused)
                .is_some_and(|t| t.id == tab);
            self.notice.clear();
        } else {
            self.notice = "Original conversation changed · select it explicitly".into();
        }
        true
    }
    fn center_open(&mut self, worker: &Worker, browser: &Browser, resume: bool) {
        let Some(card) = self.center.cards.get(self.center.selected) else {
            return;
        };
        if resume && !matches!(card.target, Destination::Session(_)) {
            return;
        }
        match card.target.clone() {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Destination::Filter(id) => match id {
                Some(id) => self.filter_machine_sessions(id),
                None => self.center.switch(Mode::List),
            },
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Destination::RemoteBranch { generation, index } => {
                self.inspect_branch(|ui| ui.inspect_remote_agent(generation, index))
            }
            Destination::Session(target) => {
                let scope = if self.center.mode == Mode::History {
                    SessionScope::Autonomous
                } else {
                    SessionScope::User
                };
                if resolve(&self.snapshot, &target, scope).is_none() {
                    return;
                }
                let WorkspaceBranch {
                    session, branch, ..
                } = target;
                if self.focus_current_agent(&session, &branch) {
                    self.center.close();
                } else if resume {
                    if self.owner(worker, Command::Resume { session, branch }, true) {
                        self.center.close();
                        self.open(Target::Conversation);
                    } else {
                        self.center.notice = Some(self.notice.clone());
                    }
                } else {
                    self.inspect_branch(|ui| ui.open_local_agent_view(session, branch));
                }
            }
            Destination::Draft => {
                self.center.page = None;
                self.open(Target::Conversation);
            }
            #[cfg(feature = "pipelines")]
            Destination::Rule(id) => self.center.review_rule(&self.snapshot, &id),
            Destination::Machine(_) => self.open_machine_view(browser),
        }
    }

    pub(super) fn watch_selected_branch(&mut self, pane: Id, worker: &Worker) {
        let Some(state) = self.nav.get(&(pane, Navigator::Sessions)) else {
            return;
        };
        let rows = self.session_rows(pane);
        let (Some(store), Some(NavigatorItem::SessionBranch { session, branch })) = (
            &self.snapshot.store_id,
            rows.get(state.selected).map(|row| &row.item),
        ) else {
            self.notice = "Select Main or a fork in Sessions to watch it.".into();
            return;
        };
        self.toggle_watch(
            WorkspaceBranch {
                store: store.clone(),
                actor: self.snapshot.actor.clone(),
                session: session.clone(),
                branch: branch.clone(),
            },
            worker,
        );
    }

    fn toggle_watch(&mut self, target: WorkspaceBranch, worker: &Worker) {
        let result = self.center.toggle_watch(&self.snapshot, target, worker);
        if self.center.is_open() {
            self.center.notice = result.err().map(|error| error.to_string());
        } else {
            self.notice = match result {
                Ok(true) => "Watching branch · Ctrl+K C → Watch".into(),
                Ok(false) => "Removed branch from Watch".into(),
                Err(error) => error.to_string(),
            };
        }
    }

    fn center_link(&mut self, link: Link, worker: &Worker, browser: &Browser) {
        match link {
            Link::Back => self.center.close(),
            Link::Search => self.center.start_search(),
            Link::New => {
                self.center.page = None;
                self.new_conversation(worker);
            }
            Link::Page(page) => self.show_center(page),
            Link::Mode(mode) => self.center.switch(mode),
            Link::Open(index) => {
                self.center.selected = index;
                self.center_open(worker, browser, false);
            }
            Link::Pin(index) if self.center.page == Some(Page::Sessions) => {
                if let Some(Card {
                    target: Destination::Session(target),
                    ..
                }) = self.center.cards.get(index)
                {
                    self.toggle_watch(target.clone(), worker);
                }
            }
            Link::Pin(_) => (),
            Link::SelectMachine(index, view) => self.center.select_machine(index, view),
            Link::OpenView(index, view) => {
                self.center.select_machine(index, Some(view));
                self.open_machine_view(browser);
            }
            #[cfg(feature = "pipelines")]
            Link::RuleAction(apply) => self.finish_rule_review(worker, apply),
        }
    }

    pub(super) fn center_mouse(&mut self, event: MouseEvent, worker: &Worker, browser: &Browser) {
        #[cfg(feature = "pipelines")]
        if self.center.automation.reviewing()
            && event.kind != MouseEventKind::Down(MouseButton::Left)
        {
            return;
        }
        match event.kind {
            MouseEventKind::ScrollUp => self.center.move_by(-1),
            MouseEventKind::ScrollDown => self.center.move_by(1),
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(&(_, link)) = self
                    .center
                    .hits
                    .iter()
                    .find(|(rect, _)| rect_contains(*rect, (event.column, event.row)))
                {
                    if self.center.search.is_some() {
                        if link == Link::Search {
                            return;
                        }
                        self.center.filter = self.center.query().to_owned();
                        self.center.search = None;
                    }
                    self.center_link(link, worker, browser);
                }
            }
            _ => (),
        }
    }

    pub(super) fn center_key(&mut self, key: KeyEvent, worker: &Worker, browser: &Browser) {
        let Some(page) = self.center.page else {
            return;
        };
        if self.center.search_key(key) {
            return;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return;
        }
        #[cfg(feature = "pipelines")]
        if self.center.automation.reviewing() {
            match key.code {
                KeyCode::Esc | KeyCode::Char('n' | 'N') => self.finish_rule_review(worker, false),
                KeyCode::Char('y' | 'Y') if key.kind == KeyEventKind::Press => {
                    self.finish_rule_review(worker, true)
                }
                _ => (),
            }
            return;
        }
        match key.code {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            KeyCode::Char('m') if self.branch_filter_label().is_some() => {
                self.center.switch(Mode::Filter)
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            KeyCode::Esc if self.center.filtering_machines() => self.center.switch(Mode::List),
            KeyCode::Esc | KeyCode::Char('q') => self.center.close(),
            KeyCode::F(1) => {
                self.center.close();
                self.open_palette();
            }
            KeyCode::F(5) => {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if let Some(id) = self.center.machine_filter.clone() {
                    self.filter_machine_sessions(id);
                    return;
                }
                self.center.notice = None;
                if !self.owner(worker, Command::Refresh, false) {
                    self.center.notice = Some(self.notice.clone());
                }
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let ix = PAGES
                    .iter()
                    .position(|(p, _)| *p == page)
                    .unwrap_or_default();
                let delta = if key.code == KeyCode::BackTab {
                    PAGES.len() - 1
                } else {
                    1
                };
                self.show_center(PAGES[(ix + delta) % PAGES.len()].0);
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            KeyCode::Left | KeyCode::Right | KeyCode::Char('n' | '+')
                if self.center.filtering_machines() => {}
            KeyCode::Left | KeyCode::Right if page == Page::Machines => {
                self.center.cycle_view(key.code == KeyCode::Right);
            }
            KeyCode::Left | KeyCode::Right => {
                let choices = Mode::choices(page);
                let ix = choices
                    .iter()
                    .position(|(m, _)| *m == self.center.mode)
                    .unwrap_or_default();
                let delta = if key.code == KeyCode::Left {
                    choices.len() - 1
                } else {
                    1
                };
                self.center.switch(choices[(ix + delta) % choices.len()].0);
            }
            KeyCode::Up | KeyCode::Char('k') => self.center.move_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.center.move_by(1),
            KeyCode::Home => self.center.move_by(isize::MIN),
            KeyCode::End => self.center.move_by(isize::MAX),
            KeyCode::Char(' ') if key.kind == KeyEventKind::Press => {
                self.center_link(Link::Pin(self.center.selected), worker, browser)
            }
            KeyCode::Char('n' | '+') if page == Page::Sessions => {
                self.center_link(Link::New, worker, browser)
            }
            KeyCode::Enter => self.center_open(worker, browser, false),
            KeyCode::Char('r') if key.modifiers.is_empty() => {
                self.center_open(worker, browser, true)
            }
            _ => (),
        }
    }

    pub(super) fn draw_center(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let Some(page) = self.center.page else {
            return;
        };
        let p = crate::tui::theme::palette_for(&self.ui_config);
        let mode = self.center.mode;
        #[cfg(feature = "pipelines")]
        if mode == Mode::Rules && self.center.draw_review(frame, area, &self.snapshot, p) {
            return;
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        let machine_line = self.branch_filter_label();
        let cards = match mode {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Mode::Filter => self.session_machines(),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Mode::List if self.center.machine_filter.is_some() => self.machine_branches(),
            Mode::Machines => self.machines(),
            #[cfg(feature = "pipelines")]
            Mode::Rules => automation::cards(&self.snapshot),
            #[cfg(not(feature = "pipelines"))]
            Mode::Rules => Vec::new(),
            _ => self.center.sessions(
                &self.snapshot,
                !self.draft.is_empty(),
                !self.recovery.is_empty(),
                &self.parked,
            ),
        };
        let c = &mut self.center;
        c.hits.clear();
        c.selected = c
            .cards
            .get(c.selected)
            .and_then(|old| cards.iter().position(|v| v.target == old.target))
            .unwrap_or(c.selected)
            .min(cards.len().saturating_sub(1));
        c.cards = cards;
        let mut body = inset(area, if area.width >= 76 { 3 } else { 1 });
        if body.height >= 20 {
            take_rows(&mut body, 1);
        }
        let mut top = take_rows(&mut body, 1);
        if top.width >= 35 {
            c.button(frame, &mut top, "‹ Workspace", Link::Back, p);
        }
        frame.render_widget(
            Paragraph::new("aw  /  Command Center").style(p.markdown_strong_style()),
            top,
        );
        let pages = PAGES.map(|(p, n)| (p, n.to_owned()));
        let (hits, _) =
            super::super::tab_strip::mini(frame, take_rows(&mut body, 1), &pages, page, p);
        c.hits
            .extend(hits.into_iter().map(|(r, p)| (r, Link::Page(p))));
        if body.height >= 12 {
            take_rows(&mut body, 1);
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        let remote = c.filtering_machines();
        #[cfg(not(all(feature = "net", feature = "surfaces")))]
        let remote = false;
        let mut row = take_rows(&mut body, 1);
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Some(label) = machine_line {
            let label = caption(
                &label,
                row.width.saturating_sub(if remote { 26 } else { 54 }),
            );
            if !label.is_empty() {
                c.button(frame, &mut row, &label, Link::Mode(Mode::Filter), p);
            }
        }
        if !remote && page == Page::Sessions && row.width >= 42 {
            c.button(frame, &mut row, "+ New session", Link::New, p);
        }
        if c.searchable() && row.width >= 37 {
            c.button(frame, &mut row, "/ Search  ", Link::Search, p);
        }
        let modes = Mode::choices(page)
            .iter()
            .map(|&(m, n)| {
                (
                    m,
                    if m == Mode::Watch {
                        format!("Watch {}", c.visible_watch(&self.snapshot).count())
                    } else {
                        n.to_owned()
                    },
                )
            })
            .collect::<Vec<_>>();
        if remote {
            c.button(frame, &mut row, "Local  ", Link::Mode(Mode::List), p);
        } else {
            let (hits, _) = super::super::tab_strip::mini(frame, row, &modes, mode, p);
            c.hits
                .extend(hits.into_iter().map(|(r, m)| (r, Link::Mode(m))));
        }
        if let Some(editor) = &c.search {
            let line = take_rows(&mut body, 1);
            crate::tui::palette::menu::field(
                frame,
                line,
                p,
                editor,
                if remote {
                    "Recent title or branch"
                } else {
                    "Title, folder or branch"
                },
                None,
            );
            c.hits.push((line, Link::Search));
        } else if c.searchable() && !c.filter.is_empty() {
            let line = take_rows(&mut body, 1);
            frame.render_widget(
                Paragraph::new(caption(
                    &format!("Filter: {}  ·  Esc clear", aw_editor::display(&c.filter)),
                    line.width,
                ))
                .style(Style::default().fg(p.accent)),
                line,
            );
            c.hits.push((line, Link::Search));
        } else if body.height >= 12 {
            take_rows(&mut body, 1);
        }
        if body.height > 3 {
            body.height -= 1;
            let help = match mode {
                _ if c.search.is_some() => "Enter Apply filter   Esc Cancel",
                #[cfg(all(feature = "net", feature = "surfaces"))]
                Mode::Filter => "↑↓ Machine   Enter Filter sessions   Esc Local   q Back",
                _ if remote => "Enter Inspect   / Search   F5 Refresh   m Filter   Esc Clear   q Back",
                _ if !c.filter.is_empty() => "Esc Clear   / Edit   ↑↓ Select   Enter Open   r Resume",
                #[cfg(feature = "pipelines")]
                Mode::Rules if !c.cards.is_empty() => c.rule_help(body.width),
                Mode::Rules => "Esc Back   ← → History   F5 Refresh   Tab Page",
                Mode::History => "Esc Back   Tab Page   ← → Rules / History   Enter View   r Resume",
                #[cfg(all(feature = "net", feature = "surfaces"))]
                Mode::Machines if matches!(c.machine_view, Some(machines::View::Return(_))) => "↑↓ Machine  ←→ View  Enter Return  Esc Back",
                Mode::Machines if body.width < 58 => "↑↓ Machine  ←→ View  Enter Open  Esc Back",
                Mode::Machines => "↑ ↓ Machine   ← → View   Enter Open   Tab Page   Esc Back",
                Mode::Watch if body.width < 60 => "Esc Back  Space Remove  Enter Open  ← → View",
                Mode::Watch => "Esc Back   Space Remove   Enter Open   ← → View   r Resume   F5 Refresh",
                _ if body.width < 60 => "Esc Back  Space Watch  Enter Open  ← → View",
                _ if body.width < 98 => "Esc Back  Tab Page  ← → View  Enter Open  Space Watch  r Resume  n New",
                _ => "Esc Back   Tab Page   ← → View   ↑ ↓ Select   Enter Open   Space Watch   r Resume   n New   F5 Refresh",
            };
            frame.render_widget(
                Paragraph::new(caption(c.notice.as_deref().unwrap_or(help), body.width)).style(
                    Style::default().fg(if c.notice.is_some() {
                        p.warning
                    } else {
                        p.muted
                    }),
                ),
                Rect::new(body.x, body.bottom(), body.width, 1),
            );
        }
        #[cfg(feature = "pipelines")]
        if mode == Mode::Rules && body.height >= 9 {
            c.rule_details(frame, &mut body, p);
        }
        if mode == Mode::Machines {
            self.machine_details(frame, &mut body, p);
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if remote && self.center.cards.is_empty() {
            self.empty_machine_sessions(frame, body, p);
            return;
        }
        let c = &mut self.center;
        if c.cards.is_empty() {
            let (title,hint) = match mode {
                _ if self.snapshot.state_pending => ("Refreshing…", ""),
                _ if !c.query().is_empty() => ("No matching branches", "Search by session title, folder or branch."),
                Mode::Watch => ("Nothing on watch", "Space or ☆ in List · w on a branch in Sessions."),
                Mode::History => ("No automation sessions", "Sessions tagged #automation appear here, separate from your sessions."),
                #[cfg(feature = "pipelines")]
                Mode::Rules if self.snapshot.store_id.is_some() && self.snapshot.schedules.is_none() => ("Schedules unavailable", "F5 refreshes the current actor’s schedule inventory."),
                #[cfg(feature = "pipelines")]
                Mode::Rules => ("No pipeline schedules", "Define a rule with aw schedule define. This view does not start a scheduler."),
                #[cfg(not(feature = "pipelines"))]
                Mode::Rules => ("Schedules unavailable", "This build does not include pipelines."),
                _ => ("No sessions yet", "Press n to start a conversation. Automation runs live under Automations → History."),
            };
            frame.render_widget(
                Paragraph::new(title).style(p.markdown_strong_style()),
                take_rows(&mut body, 1),
            );
            frame.render_widget(
                Paragraph::new(hint)
                    .style(Style::default().fg(p.muted))
                    .wrap(ratatui::widgets::Wrap { trim: true }),
                body,
            );
        } else if mode == Mode::Board && body.width >= 46 && body.height >= 8 {
            c.board(frame, body, p);
        } else {
            self.center_list(frame, body, p);
        }
    }
}

impl Center {
    fn board(&mut self, frame: &mut Frame<'_>, body: Rect, p: Palette) {
        let columns = if body.width >= 96 { 4 } else { 2 };
        let mut start = 0;
        for (column, group) in [
            Group::NeedsYou,
            Group::Working,
            Group::Saved,
            Group::Finished,
        ]
        .into_iter()
        .enumerate()
        {
            let count = self.cards[start..]
                .iter()
                .take_while(|v| v.group == group)
                .count();
            let width = body.width / columns;
            let height = body.height / (4 / columns);
            let mut lane = Rect::new(
                body.x + (column as u16 % columns) * width,
                body.y + (column as u16 / columns) * height,
                width - 1,
                height,
            );
            self.heading(frame, take_rows(&mut lane, 1), group, count, p);
            let visible = usize::from(lane.height / 3).max(1);
            let offset = if (start..start + count).contains(&self.selected) {
                (self.selected - start + 1).saturating_sub(visible)
            } else {
                0
            };
            for i in (start + offset..start + count).take(visible) {
                self.card(frame, take_rows(&mut lane, 3), i, p);
            }
            start += count;
        }
    }

    fn button(
        &mut self,
        frame: &mut Frame<'_>,
        area: &mut Rect,
        label: &str,
        link: Link,
        p: Palette,
    ) {
        let w = area.width.min(label.width() as u16);
        area.width -= w;
        let r = Rect::new(area.right(), area.y, w, area.height);
        frame.render_widget(
            Paragraph::new(label).style(Style::default().fg(p.accent)),
            r,
        );
        self.hits.push((r, link));
    }

    fn heading(&self, frame: &mut Frame<'_>, area: Rect, group: Group, count: usize, p: Palette) {
        let (mut heading, color) = group.heading(p);
        if group == Group::Saved
            && self
                .cards
                .iter()
                .any(|c| c.group == group && matches!(c.target, Destination::Draft))
        {
            heading = "○ Draft & saved";
        }
        frame.render_widget(
            Paragraph::new(format!("{heading}  {count}"))
                .style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
            area,
        );
    }
}
impl Ui {
    fn center_list(&mut self, frame: &mut Frame<'_>, mut area: Rect, p: Palette) {
        let height = if area.height >= 3 { 2 } else { 1 };
        let mut start = self.center.selected;
        let mut used = height + 1;
        while start > 0 {
            used += height
                + u16::from(self.center.cards[start].group != self.center.cards[start - 1].group);
            if used > area.height {
                break;
            }
            start -= 1;
        }
        for i in start..self.center.cards.len() {
            let c = &self.center;
            let group = c.cards[i].group;
            if (i == start || c.cards[i - 1].group != group) && area.height > height {
                let count = c.cards.iter().filter(|v| v.group == group).count();
                c.heading(frame, take_rows(&mut area, 1), group, count, p);
            }
            if area.height < height {
                break;
            }
            let row = take_rows(&mut area, height);
            if c.mode == Mode::Machines {
                self.machine_card(frame, row, i, p);
            } else {
                self.center.card(frame, row, i, p);
            }
        }
    }
}

impl Center {
    fn card(&mut self, frame: &mut Frame<'_>, mut area: Rect, i: usize, p: Palette) {
        let card = &self.cards[i];
        let selected = self.selected == i;
        let style = if selected {
            p.selected_style()
        } else if self.mode == Mode::Board {
            p.text_style().bg(p.surface)
        } else {
            p.text_style()
        };
        let mut title = take_rows(&mut area, 1);
        let detail = take_rows(&mut area, 1);
        if self.page == Some(Page::Sessions)
            && matches!(card.target, Destination::Session(_))
            && title.width > 4
        {
            let star = Rect::new(title.x, title.y, 3, title.height);
            let mark = if matches!(&card.target, Destination::Session(target) if self.watch.contains(target))
            {
                " ★ "
            } else {
                " ☆ "
            };
            frame.render_widget(Paragraph::new(mark).style(style.fg(p.warning)), star);
            self.hits.push((star, Link::Pin(i)));
            title.x += 3;
            title.width -= 3;
        }
        frame.render_widget(
            Paragraph::new(caption(&card.title, title.width))
                .style(style.add_modifier(Modifier::BOLD)),
            title,
        );
        let muted = if selected { style } else { style.fg(p.muted) };
        frame.render_widget(
            Paragraph::new(caption(&format!("   {}", card.detail), detail.width)).style(muted),
            detail,
        );
        self.hits.push((title, Link::Open(i)));
        self.hits.push((detail, Link::Open(i)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    #[test]
    fn search_reveals_the_exact_fork_without_changing_the_draft_or_scope() {
        let mut ui = super::super::render_tests::model_with_fork();
        ui.show_center(Page::Sessions);
        let c = &mut ui.center;
        let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert!(c.search_key(press(KeyCode::Char('/'))));
        c.paste("FEATU");
        assert!(c.search_key(press(KeyCode::Char('r'))));
        assert!(c.search_key(press(KeyCode::Enter)));
        c.switch(Mode::Board);
        let cards = c.sessions(&ui.snapshot, true, false, &ui.parked);
        assert_eq!(cards.len(), 1);
        assert!(matches!(&cards[0].target, Destination::Session(target)
            if target.session == "user-session" && target.branch == "feature"));
        c.switch(Mode::Watch);
        assert!(c.sessions(&ui.snapshot, true, false, &ui.parked).is_empty());
        c.start_search();
        c.paste("\nextra");
        assert!(c.search_key(press(KeyCode::Esc)));
        assert_eq!(c.query(), "FEATUr");
        assert!(c.search_key(press(KeyCode::Esc)));
        assert_eq!(c.query(), "");
        assert_eq!(ui.draft.text(), "draft remains local");
    }

    #[test]
    fn inspect_a_parked_fork_returns_to_the_calling_composer() {
        let mut ui = super::super::render_tests::model_with_fork();
        ui.open(Target::Conversation);
        ui.snapshot.session = Some("user-session".into());
        ui.snapshot.branch_id = Some("feature".into());
        let mut main = ui.snapshot.clone();
        main.branch_id = Some("main".into());
        ui.switching = true;
        ui.set_snapshot(main);
        ui.draft.set("main text").unwrap();
        ui.draft.left();
        let draft = ui.draft.clone();
        ui.show_center(Page::Sessions);
        let cards = ui.center.sessions(&ui.snapshot, true, false, &ui.parked);
        assert!(cards
            .iter()
            .any(|card| card.detail.starts_with("Draft · feature")));
        ui.inspect_branch(|ui| ui.open_local_agent_view("user-session".into(), "feature".into()));
        assert!(!ui.input && !ui.center.is_open());
        assert!(ui.back_to_center_draft());
        assert!(ui.input && ui.snapshot.branch_id.as_deref() == Some("main"));
        assert_eq!(ui.draft, draft);
    }

    #[test]
    fn a_recorded_run_is_not_a_live_job_or_a_fork_status() {
        let mut ui = super::super::render_tests::model_with_fork();
        let s = &mut ui.snapshot;
        let session = &s.sessions[0];
        s.subagents.push(crate::workspace::owner::SavedSubagent {
            parent_session: "parent".into(),
            child_session: session.id.clone(),
            state: "running".into(),
            mode: "background".into(),
            tool_mode: "off".into(),
            depth: 1,
        });
        let card = |i| session_card(s, "fixture", session, &session.branches[i], false);
        assert!(card(0).group == Group::Saved && card(0).detail.contains("Run recorded: running"));
        assert!(!card(1).detail.contains("Run recorded"));
    }

    #[test]
    fn watch_resolves_only_the_saved_actor_store_and_branch_in_regular_sessions() {
        let mut ui = super::super::render_tests::model_with_fork();
        let target = WorkspaceBranch {
            store: "fixture".into(),
            actor: ui.snapshot.actor.clone(),
            session: "user-session".into(),
            branch: "feature".into(),
        };
        ui.center.watch.insert(target.clone());
        let rows = ui.session_rows(ui.explorer_pane().unwrap());
        let marked = rows
            .iter()
            .filter(|r| r.label.contains('★'))
            .collect::<Vec<_>>();
        assert_eq!(marked.len(), 1);
        assert!(marked[0].label.contains("feature"));

        ui.snapshot.session = Some(target.session.clone());
        ui.snapshot.branch_id = Some("main".into());
        ui.snapshot.needs_inspection = true;
        ui.show_center(Page::Sessions);
        ui.center.switch(Mode::Watch);
        let mut terminal = Terminal::new(TestBackend::new(52, 16)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(
            text.contains("Watch 1") && text.contains("feature") && text.contains("Space Remove"),
            "{text}"
        );
        assert!(ui.center.cards[0].group == Group::Saved);
        assert!(ui.center.cards[0].target == Destination::Session(target.clone()));

        let s = &mut ui.snapshot;
        let cards = |s: &Snapshot| ui.center.sessions(s, true, true, &ui.parked);
        s.actor = "other".into();
        assert!(cards(s).is_empty());
        s.actor = target.actor.clone();
        s.store_id = Some("other".into());
        assert!(cards(s).is_empty());
        s.store_id = Some(target.store.clone());
        s.sessions[0].archived = true;
        assert!(cards(s).is_empty());
        s.sessions[0].archived = false;
        s.sessions[0].autonomous = true;
        assert!(cards(s).is_empty());
        s.sessions[0].autonomous = false;
        s.sessions[0].branches[1].id = "new-branch-same-name".into();
        assert!(cards(s).is_empty());
        s.sessions[0].branches[1].id = target.branch.clone();
        s.sessions[0].branches[1].name = "renamed".into();
        assert!(cards(s)[0].detail.starts_with("renamed"));
        assert_eq!(ui.draft.text(), "draft remains local");
    }
}
