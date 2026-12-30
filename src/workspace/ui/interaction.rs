//! Workspace input and interaction reducer for the existing `Ui` state.
//! Agent composer editing still delegates to the shared `tui::composer::Interaction`.
use super::*;

impl FindState {
    // "n" is always Next, including while choosing a label.
    pub(super) const LABELS: &str = "asdfghjklqwertyuiopzxcvbm1234567890";

    pub(super) fn position(&self) -> String {
        if self.matches.is_empty() {
            "No matches".into()
        } else {
            format!("{} of {}", self.selected + 1, self.matches.len())
        }
    }

    pub(super) fn notice(&self) -> String {
        if self.committed || self.matches.is_empty() {
            Ui::find_notice(self.matches.len())
        } else {
            format!("Match {} · n/N", self.position())
        }
    }

    // Reindex on projection changes, but scroll only for a user action.
    pub(super) fn reindex(&mut self, lines: &[String]) {
        self.matches.clear();
        if !self.query.is_empty() {
            let lowered = self.query.to_lowercase();
            self.matches.extend(
                lines.iter().enumerate().filter_map(|(row, line)| {
                    line.to_lowercase().contains(&lowered).then_some(row)
                }),
            );
        }
        self.selected = self.selected.min(self.matches.len().saturating_sub(1));
        self.choosing = self.committed && !self.matches.is_empty();
    }
}

impl Ui {
    pub(super) fn navigator_page(&mut self, down: bool) -> bool {
        let pane = self.layout.focused;
        let Some(Pane::Navigator { kind }) = self.layout.panes.get(&pane).cloned() else {
            return false;
        };
        let height = if kind == Navigator::Git && self.git_source_open(pane) {
            self.hit_regions
                .iter()
                .rev()
                .find(|r| matches!(r.hit, Hit::Pane(id) if id == pane))
                .map_or(1, |r| usize::from(r.area.height))
        } else {
            self.hit_regions.iter().filter(|region| matches!(region.hit, Hit::NavigatorRow { pane: id, kind: k, .. } if id == pane && k == kind)).count()
        };
        let step = height.saturating_sub(1).max(1);
        if kind == Navigator::Git {
            let state = self.git.panes.entry(pane).or_default();
            state.selected = if down {
                state.selected.saturating_add(step)
            } else {
                state.selected.saturating_sub(step)
            };
        } else {
            let selected = self.nav.entry((pane, kind)).or_default().selection();
            *selected = if down {
                selected.saturating_add(step)
            } else {
                selected.saturating_sub(step)
            };
        }
        true
    }

    pub(super) fn start_search(&mut self) {
        let pane = self.layout.focused;
        let (target, original) = match self.layout.panes.get(&pane).cloned() {
            Some(Pane::Navigator { kind }) => {
                let current = if kind == Navigator::Git {
                    if self
                        .git
                        .panes
                        .get(&pane)
                        .is_some_and(git::Nav::peek_pending)
                    {
                        self.notice = "Wait for Git before filtering".into();
                        return;
                    }
                    if self.git_source_open(pane) {
                        self.notice = "Esc to filter the committed directory".into();
                        return;
                    }
                    self.git.panes.entry(pane).or_default().filter.clone()
                } else {
                    self.nav.entry((pane, kind)).or_default().query().to_owned()
                };
                (SearchTarget::Navigator { pane, kind }, current)
            }
            Some(Pane::Group { .. }) => {
                let Some(tab) = self.layout.active(pane).map(|tab| tab.id) else {
                    return;
                };
                if matches!(
                    self.layout.tabs[&tab].target,
                    Target::Terminal { .. } | Target::Settings
                ) {
                    self.notice = "Find is unavailable in this view.".into();
                    return;
                }
                let current = self
                    .find
                    .get(&tab)
                    .map(|state| state.query.clone())
                    .unwrap_or_default();
                (SearchTarget::Main { tab }, current)
            }
            None => return,
        };
        let mut editor = Editor::default();
        if let Err(error) = editor.set(original.clone()) {
            self.notice = error.to_string();
            return;
        }
        let origin = match target {
            SearchTarget::Main { tab } if self.layout.tabs[&tab].target == Target::Conversation => {
                Some((
                    self.scroll
                        .get(&tab)
                        .copied()
                        .unwrap_or_else(Viewport::following_end),
                    self.input,
                ))
            }
            _ => None,
        };
        self.input = false;
        self.search = Some(SearchState {
            editor,
            target,
            origin,
            original,
        });
    }

    // Bracketed paste belongs to the active search editor, never the draft or PTY.
    pub(super) fn paste_search(&mut self, text: &str, browser: &Browser) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if let Err(error) = search.editor.insert(&text.replace(['\r', '\n', '\t'], " ")) {
            self.notice = error.to_string();
            return;
        }
        self.apply_search_editor();
        self.sync_file_filter(browser);
    }

    fn sync_file_filter(&mut self, browser: &Browser) {
        let pane = self.layout.focused;
        if matches!(
            self.layout.panes.get(&pane),
            Some(Pane::Navigator {
                kind: Navigator::Files
            })
        ) {
            let query = self
                .nav
                .get(&(pane, Navigator::Files))
                .map(|n| n.filter.clone())
                .unwrap_or_default();
            self.search_file_filter(browser, pane, &query);
        }
    }

    pub(super) fn schedule_find(
        &mut self,
        tab: Id,
        target: Target,
        query: String,
        choosing: bool,
    ) -> bool {
        if !matches!(
            target,
            Target::File { .. } | Target::Diff { .. } | Target::AgentView { .. }
        ) {
            return false;
        }
        if let Some(cancel) = self.find_cancel.remove(&tab) {
            cancel.store(true, Ordering::Release);
        }
        let active = self
            .layout
            .active(self.layout.focused)
            .is_some_and(|active| active.id == tab);
        let Some(generation) = self.find_request_generation.checked_add(1) else {
            self.find_generation.remove(&tab);
            self.find.insert(
                tab,
                FindState {
                    query,
                    ..FindState::default()
                },
            );
            if active {
                self.notice = "Find request IDs exhausted; restart the workspace.".into();
            }
            return true;
        };
        self.find_request_generation = generation;
        self.find_generation.insert(tab, generation);
        let cancel = Arc::new(AtomicBool::new(false));
        self.find_cancel.insert(tab, cancel.clone());
        self.find.insert(
            tab,
            FindState {
                query: query.clone(),
                matches: Vec::new(),
                selected: 0,
                choosing: false,
                committed: choosing,
            },
        );
        if query.is_empty() {
            self.find_cancel.remove(&tab);
            self.find_generation.remove(&tab);
            if choosing && active {
                self.notice = Self::find_notice(0);
            }
            return true;
        }
        let agent_lines =
            matches!(target, Target::AgentView { .. }).then(|| self.agent_view_plain(tab));
        let lowered = query.to_lowercase();
        let file = match &target {
            Target::File { scope_id, path } => {
                let key = FileKey::new(scope_id.clone(), path.clone());
                self.files
                    .get(&key)
                    .map(|file| (file.lines.clone(), self.file_key_context(&key)))
            }
            _ => None,
        };
        let diff = match &target {
            Target::Diff { review } => self.git.reviews.get(review).cloned(),
            _ => None,
        };
        let comments = match &target {
            Target::Diff { review } => self.git.comments.get(review).cloned().unwrap_or_default(),
            _ => Vec::new(),
        };
        let reviewed = match &target {
            Target::Diff { review } => self.git.reviewed.contains(review),
            _ => false,
        };
        let out = self.background_tx.clone();
        let panic_out = out.clone();
        let panic_query = query.clone();
        if let Err(error) = self.background.try_submit_with_panic(
            "find",
            move || {
                let mut matches = Vec::new();
                if let Some(lines) = agent_lines {
                    for (index, line) in lines.iter().enumerate() {
                        if cancel.load(Ordering::Acquire) {
                            return;
                        }
                        if line.to_lowercase().contains(&lowered) {
                            matches.push(index);
                        }
                    }
                } else if let Some((lines, header)) = file {
                    if header.to_lowercase().contains(&lowered) {
                        matches.push(0);
                    }
                    for (index, line) in lines.iter().enumerate() {
                        if cancel.load(Ordering::Acquire) {
                            return;
                        }
                        if line.to_lowercase().contains(&lowered) {
                            matches.push(index + 2);
                        }
                    }
                } else if let Some(entry) = diff {
                    let review = entry.display();
                    let header = Self::review_context(&review, reviewed).to_lowercase();
                    if header.contains(&lowered) {
                        matches.push(0);
                    }
                    if format!("Snapshot {}", review.id)
                        .to_lowercase()
                        .contains(&lowered)
                    {
                        matches.push(1);
                    }
                    for (index, line) in review.lines.iter().enumerate() {
                        if cancel.load(Ordering::Acquire) {
                            return;
                        }
                        let old = line.old.map(|v| v.to_string()).unwrap_or_default();
                        let new = line.new.map(|v| v.to_string()).unwrap_or_default();
                        if format!("{:>4} {:>6} {:>6} {}", index + 1, old, new, line.text)
                            .to_lowercase()
                            .contains(&lowered)
                        {
                            matches.push(index + git_views::REVIEW_HEADER_ROWS);
                        }
                    }
                    let base = git_views::REVIEW_HEADER_ROWS + review.lines.len();
                    for (index, comment) in comments.iter().enumerate() {
                        if cancel.load(Ordering::Acquire) {
                            return;
                        }
                        if format!("COMMENT row {}: {}", comment.row + 1, comment.text)
                            .to_lowercase()
                            .contains(&lowered)
                        {
                            matches.push(base + index * 2 + 1);
                        }
                    }
                    if review.truncated_display {
                        let row = base + comments.len() * 2;
                        if review.truncation_notice().contains(&lowered) {
                            matches.push(row);
                        }
                    }
                }
                if !cancel.load(Ordering::Acquire) {
                    let _ = out.blocking_send(UiBackgroundResult::Find {
                        tab,
                        generation,
                        query,
                        matches,
                        choosing,
                        error: None,
                    });
                }
            },
            move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::Find {
                    tab,
                    generation,
                    query: panic_query,
                    matches: Vec::new(),
                    choosing,
                    error: Some("Find failed; try the search again"),
                });
            },
        ) {
            if active {
                self.notice = error.to_string();
            }
            self.find_cancel.remove(&tab);
            self.find_generation.remove(&tab);
        } else if choosing && active {
            self.notice = "Searching…".into();
        }
        true
    }

    pub(super) fn find_notice(count: usize) -> String {
        if count == 0 {
            "No matches".into()
        } else {
            let label = if count == 1 { "match" } else { "matches" };
            format!("{count} {label} · press a flash label or n/N")
        }
    }

    pub(super) fn update_find(&mut self, tab: Id, query: String, choosing: bool) {
        let Some(target) = self.layout.tabs.get(&tab).map(|tab| tab.target.clone()) else {
            return;
        };
        if self.schedule_find(tab, target.clone(), query.clone(), choosing) {
            return;
        }
        let width = self
            .selectable_views
            .get(&tab)
            .map(|view| view.area.width)
            .or_else(|| self.rendered.get(&tab).map(|view| view.width))
            .unwrap_or(120);
        let mut state = self.find.remove(&tab).unwrap_or_default();
        if state.query != query {
            state.selected = 0;
        }
        state.query = query;
        state.committed = choosing;
        state.reindex(&self.rendered_lines(tab, &target, width, None));
        if let Some(&row) = state.matches.get(state.selected) {
            self.jump_to_row(tab, row);
        }
        if choosing {
            self.notice = Self::find_notice(state.matches.len());
        }
        self.find.insert(tab, state);
    }

    pub(super) fn apply_search_editor(&mut self) {
        let Some(search) = self.search.as_ref() else {
            return;
        };
        let query = search.editor.text().to_owned();
        match search.target {
            SearchTarget::Navigator { pane, kind } => {
                if kind == Navigator::Git {
                    let state = self.git.panes.entry(pane).or_default();
                    state.filter = query;
                    state.selected = 0;
                } else {
                    let state = self.nav.entry((pane, kind)).or_default();
                    state.set_query(query);
                    if kind == Navigator::Sessions {
                        state.selected_sessions.clear();
                    }
                }
            }
            SearchTarget::Main { tab } => self.update_find(tab, query, false),
        }
    }

    pub(super) fn search_key(&mut self, key: KeyEvent) -> bool {
        let Some(mut search) = self.search.take() else {
            return false;
        };
        match key.code {
            KeyCode::Esc => {
                match search.target {
                    SearchTarget::Navigator { pane, kind } => {
                        if kind == Navigator::Git {
                            self.git.panes.entry(pane).or_default().filter = search.original;
                        } else {
                            let state = self.nav.entry((pane, kind)).or_default();
                            state.set_query(search.original);
                            if kind == Navigator::Sessions {
                                state.selected_sessions.clear();
                            }
                        }
                    }
                    SearchTarget::Main { tab } => {
                        self.update_find(tab, search.original, false);
                        if let Some((viewport, input)) = search.origin {
                            self.scroll.insert(tab, viewport);
                            self.reading.remove(&tab);
                            self.input = input
                                && self
                                    .layout
                                    .active(self.layout.focused)
                                    .is_some_and(|t| t.id == tab);
                        }
                    }
                }
                self.notice.clear();
                true
            }
            KeyCode::Enter => {
                let query = search.editor.text().to_owned();
                match search.target {
                    SearchTarget::Navigator { .. } => {
                        self.search = Some(search);
                        self.apply_search_editor();
                        self.search = None;
                    }
                    SearchTarget::Main { tab } => {
                        self.update_find(tab, query, true);
                    }
                }
                true
            }
            _ => {
                if let Err(error) = edit_key(&mut search.editor, key, EditMode::SingleLine) {
                    self.notice = error.to_string();
                }
                self.search = Some(search);
                self.apply_search_editor();
                true
            }
        }
    }

    pub(super) fn cycle_find(&mut self, forward: bool) -> bool {
        let Some(tab) = self.layout.active(self.layout.focused).map(|tab| tab.id) else {
            return false;
        };
        let Some(state) = self.find.get_mut(&tab) else {
            return false;
        };
        if state.matches.is_empty() {
            return false;
        }
        state.selected = if forward {
            (state.selected + 1) % state.matches.len()
        } else if state.selected == 0 {
            state.matches.len() - 1
        } else {
            state.selected - 1
        };
        state.choosing = false;
        state.committed = false;
        let row = state.matches[state.selected];
        self.notice = state.notice();
        self.jump_to_row(tab, row);
        true
    }

    pub(super) fn flash_jump(&mut self, key: char) -> bool {
        let Some(tab) = self.layout.active(self.layout.focused).map(|tab| tab.id) else {
            return false;
        };
        let Some(state) = self.find.get_mut(&tab) else {
            return false;
        };
        if !state.choosing {
            return false;
        }
        let Some(index) = FindState::LABELS
            .chars()
            .position(|candidate| candidate == key)
        else {
            return false;
        };
        let Some(row) = state.matches.get(index).copied() else {
            return false;
        };
        state.selected = index;
        state.choosing = false;
        state.committed = false;
        self.notice = state.notice();
        self.jump_to_row(tab, row);
        true
    }

    pub(super) fn settings_active(&self) -> bool {
        matches!(
            self.layout
                .active(self.layout.focused)
                .map(|tab| &tab.target),
            Some(Target::Settings)
        )
    }

    pub(super) fn settings_input(&mut self, action: SettingsInput) {
        match action {
            SettingsInput::Close => {
                self.settings = None;
                self.notice.clear();
                if let Some(group) = self.layout.groups().into_iter().find(|group| {
                    matches!(
                        self.layout.active(*group).map(|tab| &tab.target),
                        Some(Target::Settings)
                    )
                }) {
                    if let Some(tab) = self.layout.active(group).map(|tab| tab.id) {
                        self.apply(Action::CloseTab { group, tab });
                    }
                }
            }
            SettingsInput::ProviderSetup => {
                if !self.can_leave_workspace() {
                    return;
                }
                // The exit barrier waits for pending owner work, including
                // the projection refresh issued on entering Workspace.
                if self.snapshot.busy || !self.recovery.is_empty() {
                    self.notice = "Finish current work and resolve rejected input before managing connections".into();
                    return;
                }
                if self.settings.is_some() {
                    self.settings_input(SettingsInput::Close);
                }
                self.exit = Some(Exit::ConfigureProvider);
            }
            SettingsInput::Handled => {}
        }
    }

    fn focus_tab(&mut self, tab: Id) {
        let Some(group) = self.layout.group_for(tab) else {
            return;
        };
        self.apply(Action::Select { group, tab });
        self.input = matches!(
            self.layout.active(group).map(|tab| &tab.target),
            Some(Target::Conversation)
        );
    }

    fn picker(&mut self, query: &str) {
        self.open_palette();
        if let Some(palette) = &mut self.palette {
            let _ = palette.set(query);
        }
    }

    pub(super) fn activate_control(&mut self, control: Control) {
        self.last_tab_click = None;
        match control {
            Control::Connect => self.settings_input(SettingsInput::ProviderSetup),
            Control::GitChange {
                pane,
                revision,
                index,
                ..
            } if !self.git_change_current(pane, revision, index) => {}
            Control::GitBrowse(pane, action) | Control::GitChange { pane, action, .. } => {
                if self.browse_git(pane, action) && self.layout.focused != pane {
                    self.apply(Action::Focus(pane));
                }
            }
            Control::StartHere(pane) => self.start_here(pane),
            Control::Touched(pane) => self.toggle_touched(pane),
            #[cfg(target_os = "linux")]
            Control::Changed(pane, generation) => {
                if generation == self.snapshot.generation {
                    self.check_edits(pane);
                }
            }
            Control::Center(page) => self.show_center(page),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Control::MachineLocation => self.show_focused_machine(),
            Control::Dashboard(group) => {
                if let Some(agent) = self.review_tab(group, ReviewSlot::Agent) {
                    self.focus_tab(agent);
                } else {
                    self.open(Target::Conversation);
                }
                self.chrome.dashboard = Some((self.group(), Dashboard::Overview));
            }
            Control::Review(group) => {
                let Some(agent) = self.review_tab(group, ReviewSlot::Agent) else {
                    return;
                };
                self.maximized = false;
                self.chrome.zoom_return = None;
                if self.reviewing(group) {
                    self.chrome.dashboard = None;
                    return;
                }
                self.chrome.dashboard = Some((group, Dashboard::CodeReview));
                if !self.reviewing(group) || self.layout.focused != group {
                    self.focus_tab(agent);
                }
            }
            Control::Slot(group, slot) => {
                if let Some(tab) = self.review_tab(group, slot) {
                    self.chrome.dashboard = Some((group, Dashboard::CodeReview));
                    self.focus_tab(tab);
                } else {
                    match slot {
                        ReviewSlot::Agent => self.open(Target::Conversation),
                        ReviewSlot::Diff => {
                            self.activate_control(Control::Navigator(Navigator::Git))
                        }
                        ReviewSlot::Tests => self.activate_control(Control::Terminals),
                    }
                }
            }
            Control::FocusTab(tab) => self.focus_tab(tab),
            Control::ZoomTab(tab) => {
                if let Some(group) = self.layout.group_for(tab) {
                    let current = self.layout.active(self.layout.focused).map(|t| t.id);
                    if current != Some(tab) {
                        let editing = self.input;
                        self.focus_tab(tab);
                        self.chrome.zoom_return = current.map(|id| (id, editing));
                    }
                    self.toggle_maximize(group);
                }
            }
            Control::OpenTab(tab) => {
                // Pin in place: no duplicated buffer or second resource read.
                if let Some(group) = self.layout.group_for(tab) {
                    self.apply(Action::Pin { tab, pinned: true });
                    if self.reviewing(group) {
                        self.chrome.breakout = Some((group, tab));
                        self.chrome.dashboard = None;
                    }
                    self.maximized = false;
                    self.chrome.zoom_return = None;
                    self.focus_tab(tab);
                }
            }
            Control::Resize(split, delta) => self.chrome.resize(split, delta),
            Control::Library(scope) => self.set_library(scope),
            Control::Settings => self.open_settings(),
            Control::HideSidebar => self.set_explorer_placement(ExplorerPlacement::Hidden),
            Control::Recents(pane) => {
                self.focus_navigator_kind(pane, Navigator::Sessions);
                self.chrome.recents = Some(pane);
                self.chrome.recent_index = 0;
            }
            Control::Activity => self.show_activity(false),
            Control::Now => self.show_now(),
            Control::Progress => self.show_activity(true),
            Control::DraftProgress(group) => {
                let Some(agent) = self.review_tab(group, ReviewSlot::Agent) else {
                    return;
                };
                if !self.draft.is_empty()
                    || !self.recovery.is_empty()
                    || self.snapshot.busy
                    || self.switching
                {
                    self.notice =
                        "Progress request needs an empty, idle composer. Draft preserved.".into();
                    return;
                }
                let request = include_str!("../progress-request.txt").trim();
                if let Err(error) = self.draft.set(request) {
                    self.notice = error.to_string();
                    return;
                }
                self.focus_tab(agent);
                self.composer.reset_after_external_edit();
                self.notice = "Draft only · edit before sending".into();
            }
            Control::Navigator(kind) => self.set_navigator(kind),
            Control::Palette => self.open_palette(),
            Control::Terminals => {
                if self
                    .terminal_pool
                    .as_ref()
                    .is_some_and(|pool| !pool.all().is_empty())
                {
                    self.picker("$");
                } else {
                    self.picker(">terminal-start");
                }
            }
            Control::StartPicker => self.picker(">terminal-start"),
            Control::Explorer => self.focus_explorer(),
            Control::Main => self.focus_main(),
            Control::BackDocument => {
                self.back_to_document();
            }
        }
    }

    pub(super) fn select_or_close_tab(&mut self, group: Id, tab: Id, now: Instant) {
        self.chrome.leave_dashboard(group);
        self.maximized = false;
        self.chrome.zoom_return = None;
        let double = self.last_tab_click.is_some_and(|(g, t, at)| {
            g == group && t == tab && now.duration_since(at) <= Duration::from_millis(450)
        });
        let closable = self
            .layout
            .tabs
            .get(&tab)
            .is_some_and(|tab| !matches!(tab.target, Target::Terminal { .. }));
        if double && closable {
            let was_settings = self
                .layout
                .tabs
                .get(&tab)
                .is_some_and(|tab| matches!(tab.target, Target::Settings));
            self.apply(Action::CloseTab { group, tab });
            if was_settings {
                self.settings = None;
            }
            self.last_tab_click = None;
        } else {
            self.apply(Action::Select { group, tab });
            self.last_tab_click = Some((group, tab, now));
        }
        self.input = matches!(
            self.layout.active(group).map(|tab| &tab.target),
            Some(Target::Conversation)
        );
    }

    pub(super) fn scroll_hit(&mut self, hit: Option<Hit>, down: bool) {
        match hit {
            Some(
                Hit::NavigatorRow { pane, kind, .. }
                | Hit::NavigatorDisplay { pane, kind, .. }
                | Hit::NavigatorKind { pane, kind },
            ) => self.scroll_navigator(pane, kind, down),
            Some(Hit::SessionMultiSelect { pane }) => {
                self.scroll_navigator(pane, Navigator::Sessions, down)
            }
            Some(
                Hit::TextView { tab, .. }
                | Hit::Activity { tab, .. }
                | Hit::Review { tab, .. }
                | Hit::Control(Control::FocusTab(tab)),
            ) => self.scroll_tab(tab, down),
            Some(Hit::Composer(group)) => {
                if let Some(agent) = self.review_tab(group, ReviewSlot::Agent) {
                    self.scroll_tab(agent, down);
                }
            }
            Some(
                Hit::Pane(pane)
                | Hit::GitMode { pane, .. }
                | Hit::GitDisplay { pane, .. }
                | Hit::GroupTab { group: pane, .. }
                | Hit::SlashRow { group: pane, .. },
            ) => match self.layout.panes.get(&pane) {
                Some(Pane::Navigator { kind }) => self.scroll_navigator(pane, *kind, down),
                Some(Pane::Group {
                    active: Some(tab), ..
                }) => self.scroll_tab(*tab, down),
                _ => {}
            },
            Some(Hit::Settings { group }) => {
                self.apply(Action::Focus(group));
                if let Some(settings) = self.settings.as_mut() {
                    let key = KeyEvent::new(
                        if down { KeyCode::Down } else { KeyCode::Up },
                        KeyModifiers::NONE,
                    );
                    let _ = settings.handle(key, &mut self.ui_config);
                }
            }
            _ => {}
        }
    }

    fn scroll_navigator(&mut self, pane: Id, kind: Navigator, down: bool) {
        let selected = if kind == Navigator::Git {
            &mut self.git.panes.entry(pane).or_default().selected
        } else {
            self.nav.entry((pane, kind)).or_default().selection()
        };
        *selected = if down {
            selected.saturating_add(WHEEL_ROWS)
        } else {
            selected.saturating_sub(WHEEL_ROWS)
        };
    }

    // A wheel over a sibling must never transfer keyboard input to its PTY.
    fn scroll_tab(&mut self, tab: Id, down: bool) {
        let Some(target) = self.layout.tabs.get(&tab).map(|tab| tab.target.clone()) else {
            return;
        };
        if matches!(target, Target::Terminal { .. }) {
            let offset = self.terminal_scroll.entry(tab).or_default();
            *offset = if down {
                offset.saturating_sub(WHEEL_ROWS)
            } else {
                offset
                    .saturating_add(WHEEL_ROWS)
                    .min(aw_terminal::SCROLLBACK)
            };
        } else {
            self.configure_active_viewport(tab, &target)
                .scroll(if down {
                    WHEEL_ROWS as isize
                } else {
                    -(WHEEL_ROWS as isize)
                });
        }
    }

    pub(super) fn resize_to(&mut self, current: u16) {
        let Some(mut drag) = self.resize_drag else {
            return;
        };
        let movement = i32::from(current) - i32::from(drag.start);
        let total = (movement * 10_000 / i32::from(drag.span.max(1))).clamp(-10_000, 10_000) as i16;
        let delta = total - drag.applied;
        if delta == 0 {
            return;
        }
        match drag.split {
            Split::Layout(first, second) => self.apply(Action::ResizeBetween {
                first,
                second,
                delta,
            }),
            split => self.chrome.resize(split, delta),
        }
        drag.applied = total;
        self.resize_drag = Some(drag);
    }

    pub(super) fn mouse(&mut self, event: MouseEvent, worker: &Worker, browser: &Browser) {
        if self.terminal_confirmation.is_some() {
            return;
        }
        let point = (event.column, event.row);
        if self.center.is_open() {
            self.center_mouse(event, worker, browser);
            return;
        }
        if self.palette.is_some()
            && !matches!(
                event.kind,
                MouseEventKind::ScrollUp
                    | MouseEventKind::ScrollDown
                    | MouseEventKind::Down(MouseButton::Left)
            )
        {
            return;
        }
        match event.kind {
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(drag) = self.resize_drag {
                    let current = match drag.axis {
                        Axis::Columns => event.column,
                        Axis::Rows => event.row,
                    };
                    self.resize_to(current);
                    return;
                }
                if self.selection_dragging {
                    let tab = self.text_selection.as_ref().map(|selection| selection.tab);
                    if let Some(tab) = tab {
                        if let Some(point) = self.text_point_for(tab, event.column, event.row) {
                            if let Some(selection) = self.text_selection.as_mut() {
                                if selection.current != point {
                                    selection.current = point;
                                    self.selection_moved = true;
                                }
                            }
                        }
                    }
                    return;
                }
                return;
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if self.resize_drag.take().is_some() {
                    return;
                }
                if self.selection_dragging {
                    let tab = self.text_selection.as_ref().map(|selection| selection.tab);
                    if let Some(tab) = tab {
                        if let Some(point) = self.text_point_for(tab, event.column, event.row) {
                            if let Some(selection) = self.text_selection.as_mut() {
                                if selection.current != point {
                                    selection.current = point;
                                    self.selection_moved = true;
                                }
                            }
                        }
                    }
                    self.selection_dragging = false;
                    if self.selection_moved {
                        let _ = self.copy_selection();
                    } else {
                        if let Some(selection) = self.text_selection.take() {
                            self.saved_selections.remove(&selection.tab);
                        }
                    }
                    return;
                }
                return;
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let down = matches!(event.kind, MouseEventKind::ScrollDown);
                if self.palette.is_some() {
                    let (_, keys) = self.palette_rows();
                    let len = keys.len();
                    if len > 0 {
                        let selected = self
                            .palette
                            .as_ref()
                            .expect("open palette")
                            .selected(len)
                            .unwrap_or(0);
                        let next = if down {
                            selected.saturating_add(WHEEL_ROWS).min(len - 1)
                        } else {
                            selected.saturating_sub(WHEEL_ROWS)
                        };
                        if let Some(state) = self.palette.as_mut() {
                            state.select(next);
                            state.reconcile(&keys);
                        }
                    }
                    return;
                }
                let hit = self
                    .hit_regions
                    .iter()
                    .rev()
                    .find(|region| rect_contains(region.area, point))
                    .map(|region| region.hit.clone());
                self.scroll_hit(hit, down);
                return;
            }
            MouseEventKind::Down(MouseButton::Left) => {}
            _ => return,
        }

        let hit = self
            .hit_regions
            .iter()
            .rev()
            .find(|region| {
                rect_contains(region.area, point)
                    && (self.palette.is_none()
                        || matches!(region.hit, Hit::PaletteCategory(_) | Hit::PaletteRow { .. }))
            })
            .map(|region| (region.hit.clone(), region.area));
        let Some((hit, area)) = hit else {
            if self.palette.is_some() {
                return;
            }
            if let Some(selection) = self.text_selection.take() {
                self.saved_selections.remove(&selection.tab);
            }
            self.selection_dragging = false;
            self.selection_moved = false;
            return;
        };
        if self.palette.is_none() && !matches!(hit, Hit::TextView { .. }) {
            if let Some(selection) = self.text_selection.take() {
                self.saved_selections.insert(selection.tab, selection);
            }
            self.selection_dragging = false;
            self.selection_moved = false;
        }
        match hit {
            Hit::Control(control) => self.activate_control(control),
            Hit::Activity {
                tab,
                link,
                generation,
            } => {
                if let Some(check) = self.activity_click(tab, link, generation) {
                    self.check_turn_jobs(worker, tab, check);
                }
            }
            Hit::Review {
                tab,
                verb,
                generation,
            } => {
                if generation == self.layout_generation && self.git_tab_bindings.contains_key(&tab)
                {
                    if self
                        .layout
                        .active(self.layout.focused)
                        .is_none_or(|t| t.id != tab)
                    {
                        self.focus_tab(tab);
                    }
                    if self
                        .layout
                        .active(self.layout.focused)
                        .is_some_and(|t| t.id == tab)
                    {
                        self.command(verb, worker, browser);
                    }
                }
            }
            Hit::FileActivity { layout, snapshot } => {
                if layout == self.layout_generation && snapshot == self.snapshot.generation {
                    self.show_file_activity();
                }
            }
            Hit::Reveal(generation) => {
                if generation == self.layout_generation {
                    let verb = if self.review_id().is_some() {
                        "git-reveal"
                    } else {
                        "files-reveal"
                    };
                    self.command(verb, worker, browser);
                }
            }
            Hit::Divider { split, axis, span } => {
                self.resize_drag = Some(ResizeDrag {
                    split,
                    axis,
                    applied: 0,
                    start: match axis {
                        Axis::Columns => event.column,
                        Axis::Rows => event.row,
                    },
                    span,
                });
            }
            Hit::MaximizePane(pane) => {
                self.toggle_maximize(pane);
                self.notice.clear();
            }
            Hit::Pane(pane) => {
                self.apply(Action::Focus(pane));
                self.input = false;
            }
            Hit::NavigatorKind { pane, kind } => {
                self.apply(Action::Focus(pane));
                if kind == Navigator::Sessions {
                    self.set_library(SessionScope::User);
                    self.owner(worker, Command::Refresh, false);
                } else {
                    self.set_navigator(kind);
                }
            }
            Hit::NavigatorDisplay {
                pane,
                display,
                kind,
            } => {
                self.focus_navigator_kind(pane, kind);
                self.set_navigator_display(browser, pane, kind, display);
            }
            Hit::NewConversation => self.new_conversation(worker),
            Hit::SessionMultiSelect { pane } => {
                self.focus_navigator_kind(pane, Navigator::Sessions);
                let state = self.nav.entry((pane, Navigator::Sessions)).or_default();
                state.multi_select = !state.multi_select;
                if !state.multi_select {
                    state.selected_sessions.clear();
                }
            }
            Hit::GitMode { pane, mode } => {
                self.apply(Action::Focus(pane));
                self.clear_git_controls(pane);
                if let Err(error) = self.git.set_mode(pane, mode) {
                    self.notice = error;
                }
            }
            Hit::GitDisplay { pane, display } => {
                self.apply(Action::Focus(pane));
                let nav = self.git.panes.entry(pane).or_default();
                if nav.mode == git::Mode::Changes {
                    nav.set_display(display);
                }
            }
            Hit::NavigatorRow { pane, kind, row } => {
                self.focus_navigator_kind(pane, kind);
                if matches!(self.layout.panes.get(&pane), Some(Pane::Navigator { kind: current }) if *current == kind)
                {
                    if kind == Navigator::Git {
                        self.git.panes.entry(pane).or_default().selected = row;
                    } else {
                        *self.nav.entry((pane, kind)).or_default().selection() = row;
                    }
                    if kind == Navigator::Sessions
                        && self
                            .nav
                            .get(&(pane, Navigator::Sessions))
                            .is_some_and(|state| state.multi_select)
                    {
                        let session = self
                            .session_rows(pane)
                            .get(row)
                            .and_then(|row| navigator_session_id(&row.item))
                            .map(str::to_owned);
                        if let Some(session) = session {
                            let state = self.nav.entry((pane, Navigator::Sessions)).or_default();
                            if !state.selected_sessions.insert(session.clone()) {
                                state.selected_sessions.remove(&session);
                            }
                        }
                    } else {
                        self.navigator_open(worker, browser);
                    }
                }
            }
            Hit::AgentSession(link) => {
                if let Some(command) = self.family_action(link) {
                    if self.owner(worker, command, true) {
                        self.open(Target::Conversation);
                        self.input = false;
                    }
                }
            }
            Hit::TextView { group, tab } => {
                self.apply(Action::Select { group, tab });
                self.input = false;
                if let Some(point) = self.text_point_for(tab, event.column, event.row) {
                    self.text_selection = Some(TextSelection {
                        tab,
                        anchor: point,
                        current: point,
                    });
                    self.selection_dragging = true;
                    self.selection_moved = false;
                }
            }
            Hit::GroupTab { group, tab } => {
                self.select_or_close_tab(group, tab, Instant::now());
            }
            Hit::Composer(group) => {
                if let Some(tab) = self.review_tab(group, ReviewSlot::Agent) {
                    self.focus_tab(tab);
                }
            }
            Hit::SlashRow { group, row } => {
                if self.switching {
                    return;
                }
                self.apply(Action::Focus(group));
                self.input = true;
                let choices = self.snapshot.completions(self.draft.text());
                if let Some(item) = choices.get(row) {
                    let _ = self.draft.set(item.complete(self.draft.text()));
                    self.composer.reset_after_external_edit();
                }
            }
            Hit::Settings { group } => {
                self.apply(Action::Focus(group));
                let previous_ui = self.ui_config.clone();
                let previous_theme = self.ui_config.theme;
                let action = self.settings.as_mut().map(|settings| {
                    settings.click(area, (event.column, event.row), &mut self.ui_config)
                });
                if self.ui_config.theme != previous_theme {
                    self.refresh_file_highlights_for_theme();
                }
                if self.ui_config != previous_ui {
                    if let Err(error) = worker.persist_ui(self.ui_config.clone()) {
                        self.notice = error.to_string();
                    }
                }
                if let Some(action) = action {
                    self.settings_input(action);
                }
            }
            Hit::PaletteCategory(category) => {
                self.toggle_palette_category(category, browser);
            }
            Hit::PaletteRow {
                index,
                key,
                layout,
                files,
            } => {
                // Preview tab IDs and Files scope IDs can be reused.
                if layout != self.layout_generation || files != self.file_epoch {
                    return;
                }
                if let Some(item) = self.palette_click(index, &key) {
                    self.execute_palette_item(item, worker, browser);
                }
            }
        }
    }

    fn focus_navigator_kind(&mut self, pane: Id, kind: Navigator) {
        self.apply(Action::Focus(pane));
        self.input = false;
        if !matches!(self.layout.panes.get(&pane), Some(Pane::Navigator { kind: current }) if *current == kind)
        {
            self.set_navigator(kind);
        }
    }

    pub(super) fn key(&mut self, key: KeyEvent, worker: &Worker, browser: &Browser) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        if self.terminal_confirmation.is_some() {
            self.confirm_terminal_key(key);
            return;
        }
        if self.center.is_open() {
            self.center_key(key, worker, browser);
            return;
        }
        if palette::is_open_key(&key) {
            self.open_palette();
            return;
        }
        if self.palette_key(key, worker, browser) {
            return;
        }
        if self.search_key(key) {
            self.sync_file_filter(browser);
            return;
        }
        if self.settings_active() {
            let previous_ui = self.ui_config.clone();
            let previous_theme = self.ui_config.theme;
            let settings = self.settings.get_or_insert_with(SettingsState::default);
            let action = settings.handle(key, &mut self.ui_config);
            if self.ui_config.theme != previous_theme {
                self.refresh_file_highlights_for_theme();
            }
            if self.ui_config != previous_ui {
                self.rendered.clear();
                if let Err(error) = worker.persist_ui(self.ui_config.clone()) {
                    self.notice = error.to_string();
                }
            }
            self.settings_input(action);
            return;
        }
        // Metadata-rich Ctrl+Shift+P and F1 are always global. A terminal
        // that collapses Ctrl+Shift+P to Ctrl+P may use that fallback only in
        // navigation mode; a composer or child PTY owns ordinary Ctrl+P.
        let collapsed_palette_fallback = !self.input && self.terminal().is_none();
        if is_command_palette_key(&key, collapsed_palette_fallback) || key.code == KeyCode::F(1) {
            self.open_palette();
            return;
        }
        self.expire_chord();
        if let Some(started) = self.chord.take() {
            if chord_is_live(started) {
                match key.code {
                    KeyCode::Char('c' | 'C') => {
                        self.notice.clear();
                        self.show_center(center::Page::Sessions);
                    }
                    KeyCode::Char('r' | 'R') => {
                        self.activate_control(Control::Review(self.group()));
                        self.notice.clear();
                    }
                    KeyCode::Char(c @ ('a' | 'A' | 'd' | 'D' | 't' | 'T')) => {
                        let slot = match c.to_ascii_lowercase() {
                            'a' => ReviewSlot::Agent,
                            'd' => ReviewSlot::Diff,
                            _ => ReviewSlot::Tests,
                        };
                        self.notice.clear();
                        self.activate_control(Control::Slot(self.group(), slot));
                    }
                    KeyCode::Char('z') | KeyCode::Char('Z') => {
                        self.toggle_maximize(self.layout.focused);
                        self.notice.clear();
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') => {
                        self.command("layout-save", worker, browser);
                    }
                    KeyCode::Esc => self.notice.clear(),
                    _ => {
                        self.notice = "Unknown Ctrl+K chord. F1 opens the command palette.".into();
                    }
                }
                return;
            }
        }
        if is_ctrl_shift_char(&key, '`') || is_ctrl_shift_char(&key, '~') {
            if key.kind == KeyEventKind::Press {
                self.request_terminal("terminal-start");
            }
            return;
        }
        if is_ctrl_char(&key, '`') {
            self.toggle_terminal();
            return;
        }
        if let Some(forward) = tab_cycle_direction(&key) {
            let group = if matches!(
                self.layout.panes.get(&self.layout.focused),
                Some(Pane::Group { .. })
            ) {
                self.layout.focused
            } else {
                self.group()
            };
            self.apply(Action::CycleTab { group, forward });
            self.input = false;
            return;
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            match key.code {
                KeyCode::Char('e' | 'E') => {
                    self.focus_explorer();
                    return;
                }
                KeyCode::Left if self.return_document().is_some() => {
                    self.back_to_document();
                    return;
                }
                KeyCode::Char('w' | 'W') => {
                    self.focus_main();
                    return;
                }
                KeyCode::Char(c @ '1'..='9') => {
                    self.activate_number((c as u8 - b'0') as usize, worker);
                    return;
                }
                _ => {}
            }
        }

        // A focused embedded terminal owns ordinary Ctrl/Alt/Esc/Tab/editor
        // input. We reserve only the explicit global workspace chords above.
        if let Some(t) = self.terminal() {
            if let Some(bytes) = terminals::key(key, t.input_modes().0) {
                if let Some(pool) = &self.terminal_pool {
                    if let Err(error) = pool.input_local(&t.id, bytes) {
                        self.notice = error.to_string();
                    }
                }
            }
            return;
        }

        if matches!(
            self.layout
                .active(self.layout.focused)
                .map(|tab| &tab.target),
            Some(Target::Conversation)
        ) {
            match key.code {
                KeyCode::F(6) => {
                    self.ui_config.show_thinking = !self.ui_config.show_thinking;
                    self.rendered
                        .retain(|_, view| view.target != Target::Conversation);
                    self.notice = format!(
                        "Thinking activity {}",
                        if self.ui_config.show_thinking {
                            "expanded"
                        } else {
                            "collapsed"
                        }
                    );
                    return;
                }
                KeyCode::F(7) => {
                    self.ui_config.show_tool_calls = !self.ui_config.show_tool_calls;
                    self.rendered
                        .retain(|_, view| view.target != Target::Conversation);
                    self.notice = format!(
                        "Tool details {}",
                        if self.ui_config.show_tool_calls {
                            "expanded"
                        } else {
                            "collapsed"
                        }
                    );
                    return;
                }
                _ => {}
            }
        }

        if is_ctrl_shift_char(&key, 'e') {
            self.set_navigator(Navigator::Files);
            return;
        }
        if is_ctrl_shift_char(&key, 'g') {
            self.set_navigator(Navigator::Git);
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if self.text_selection.is_some() && !self.input && self.copy_selection() {
                return;
            }
            if self.snapshot.busy || self.snapshot.state_pending {
                worker.projection.cancel();
                self.notice = "Cancellation requested; remote billing/effects may remain.".into();
            } else if self.input {
                self.draft.clear();
                self.composer.reset_after_external_edit();
                self.notice = "Draft cleared".into();
            }
            return;
        }

        if is_ctrl_char(&key, 'k') {
            self.chord = Some(Instant::now());
            self.notice =
                "Ctrl+K…  C Command Center · R Code review · A Agent · D Diff · T Terminal · Z maximize · S save layout"
                    .into();
            return;
        }

        if is_ctrl_char(&key, 'r') {
            self.command("refresh", worker, browser);
            return;
        }
        if is_ctrl_char(&key, '\\') {
            self.command("split right", worker, browser);
            return;
        }
        if is_ctrl_char(&key, 'w') {
            if matches!(
                self.layout.panes.get(&self.layout.focused),
                Some(Pane::Group { .. })
            ) {
                self.command("close-tab", worker, browser);
            }
            return;
        }

        if !self.input {
            if key.code == KeyCode::Char(':')
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                self.open_palette();
                return;
            }
            if key.code == KeyCode::Char('?')
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                self.open(Target::Help);
                return;
            }
        }

        let pane = self.layout.focused;
        if self.chrome.recents == Some(pane)
            && matches!(
                self.layout.panes.get(&pane),
                Some(Pane::Navigator {
                    kind: Navigator::Sessions
                })
            )
        {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.chrome.recent_index = self.chrome.recent_index.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.chrome.recent_index = (self.chrome.recent_index + 1)
                        .min(self.chrome.recent.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    if let Some(&tab) = self.chrome.recent.get(self.chrome.recent_index) {
                        self.focus_tab(tab);
                    }
                }
                KeyCode::Esc | KeyCode::Char('r') => self.chrome.recents = None,
                KeyCode::Tab => self.focus_main(),
                _ => {}
            }
            return;
        }
        if !self.input {
            if (key.modifiers == KeyModifiers::CONTROL && is_ctrl_char(&key, 'f'))
                || (key.modifiers.is_empty() && key.code == KeyCode::Char('/'))
            {
                self.start_search();
                return;
            }
            if let KeyCode::Char(label) = key.code {
                if KeyModifiers::SHIFT.contains(key.modifiers) && label.eq_ignore_ascii_case(&'n') {
                    if self.cycle_find(label == 'n' && key.modifiers.is_empty()) {
                        return;
                    }
                } else if key.modifiers.is_empty() && self.flash_jump(label) {
                    return;
                }
            }
        }

        match key.code {
            KeyCode::PageUp => {
                if !self.navigator_page(false) {
                    self.page_scroll(false);
                }
                return;
            }
            KeyCode::PageDown => {
                if !self.navigator_page(true) {
                    self.page_scroll(true);
                }
                return;
            }
            KeyCode::Esc => {
                if self.browse_git(pane, git_views::Browse::Back) {
                    return;
                }
                if self.back_to_center_draft() {
                    return;
                }
                if self.back_to_activity() {
                    return;
                }
                if let Some(nav) = self.preview_navigator() {
                    self.reveal_explorer();
                    self.apply(Action::Focus(nav));
                    return;
                }
                if matches!(
                    self.layout.panes.get(&pane),
                    Some(Pane::Navigator {
                        kind: Navigator::Sessions
                    })
                ) {
                    let state = self.nav.entry((pane, Navigator::Sessions)).or_default();
                    if state.multi_select {
                        state.multi_select = false;
                        state.selected_sessions.clear();
                        self.notice.clear();
                        return;
                    }
                    if state.session_scope != SessionScope::User {
                        self.set_library(SessionScope::User);
                        return;
                    }
                    if !state.filter.is_empty() {
                        state.filter.clear();
                        state.selected = 0;
                        return;
                    }
                }
                self.input = false;
                self.composer.reset_after_external_edit();
                self.close_help_on_escape();
                return;
            }
            KeyCode::Tab if !self.input => {
                let mut next = self.layout.focus_next();
                if next.is_ok()
                    && self.explorer_placement == ExplorerPlacement::Hidden
                    && self.explorer_pane() == Some(self.layout.focused)
                {
                    next = self.layout.focus_next();
                }
                if let Err(e) = next {
                    self.notice = e.to_string();
                } else {
                    self.maximized = false;
                    self.chrome.zoom_return = None;
                    self.chrome.recents = None;
                    self.layout_generation = self.layout_generation.wrapping_add(1);
                    self.reconcile_layout_state();
                }
                return;
            }
            _ => {}
        }

        if let Some(Pane::Navigator { kind }) = self.layout.panes.get(&self.layout.focused).cloned()
        {
            let pane = self.layout.focused;
            if matches!(kind, Navigator::Files | Navigator::Git)
                && self.snapshot.before_first_turn()
                && key.code == KeyCode::Char('s')
                && key.modifiers.is_empty()
                && key.kind == KeyEventKind::Press
            {
                self.activate_control(Control::StartHere(pane));
                return;
            }
            if kind == Navigator::Git {
                let n = self.git.panes.entry(pane).or_default();
                let source = n.peek_info().is_some_and(|p| p.text.is_some());
                let changes = n.mode == git::Mode::Changes
                    && n.peek_info().is_none()
                    && key.kind == KeyEventKind::Press;
                match key.code {
                    KeyCode::Char('o') if changes && key.modifiers.is_empty() => {
                        self.browse_git(pane, git_views::Browse::OtherDiff);
                    }
                    KeyCode::Char('H')
                        if changes && KeyModifiers::SHIFT.contains(key.modifiers) =>
                    {
                        self.browse_git(pane, git_views::Browse::HeadFile);
                    }
                    KeyCode::Char('v')
                        if n.mode == git::Mode::Branches && key.modifiers.is_empty() =>
                    {
                        self.browse_git(pane, git_views::Browse::Branch);
                    }
                    KeyCode::Char('H')
                        if n.mode == git::Mode::Branches
                            && KeyModifiers::SHIFT.contains(key.modifiers) =>
                    {
                        self.browse_git(pane, git_views::Browse::Head);
                    }
                    KeyCode::Char('V')
                        if KeyModifiers::SHIFT.contains(key.modifiers)
                            && n.peek_info().is_some_and(|p| p.tip != git::Tip::Pinned) =>
                    {
                        self.browse_git(pane, git_views::Browse::Latest);
                    }
                    KeyCode::Left if source => n.source_column = n.source_column.saturating_sub(8),
                    KeyCode::Right if source => n.source_column = n.source_column.saturating_add(8),
                    KeyCode::Home if source => {
                        n.selected = 0;
                        n.source_column = 0;
                    }
                    KeyCode::End if source => n.selected = usize::MAX,
                    KeyCode::Enter | KeyCode::Char('l') if source => {}
                    KeyCode::Up | KeyCode::Char('k') => n.selected = n.selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => n.selected = n.selected.saturating_add(1),
                    KeyCode::Char('t') if n.mode == git::Mode::Changes => {
                        n.set_display(if n.display == git::Display::Tree {
                            git::Display::List
                        } else {
                            git::Display::Tree
                        });
                    }
                    KeyCode::Enter | KeyCode::Char('l') => {
                        self.browse_git(pane, git_views::Browse::Open);
                    }
                    _ => {}
                }
                return;
            }
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    let selected = self.nav.entry((pane, kind)).or_default().selection();
                    *selected = selected.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let selected = self.nav.entry((pane, kind)).or_default().selection();
                    *selected = selected.saturating_add(1);
                }
                KeyCode::Char('r') if kind == Navigator::Sessions => {
                    self.activate_control(Control::Recents(pane))
                }
                KeyCode::Char('a') if kind == Navigator::Sessions => {
                    self.set_library(SessionScope::Archived)
                }
                KeyCode::Char(' ') if kind == Navigator::Sessions => {
                    self.toggle_selected_session(pane)
                }
                KeyCode::Char('w')
                    if kind == Navigator::Sessions
                        && key.modifiers.is_empty()
                        && key.kind == KeyEventKind::Press =>
                {
                    self.watch_selected_branch(pane, worker)
                }
                KeyCode::Char('o') if kind == Navigator::Sessions => {
                    self.open_selected_agent_view()
                }
                KeyCode::Delete if kind == Navigator::Sessions => {
                    let archived = self
                        .nav
                        .get(&(pane, Navigator::Sessions))
                        .is_none_or(|state| state.session_scope != SessionScope::Archived);
                    self.set_selected_sessions_archived(pane, worker, archived);
                }
                KeyCode::Enter
                    if kind == Navigator::Sessions
                        && self
                            .nav
                            .get(&(pane, Navigator::Sessions))
                            .is_some_and(|state| state.multi_select) =>
                {
                    self.toggle_selected_session(pane);
                }
                #[cfg(target_os = "linux")]
                KeyCode::Char('c')
                    if kind == Navigator::Files
                        && key.modifiers.is_empty()
                        && key.kind == KeyEventKind::Press =>
                {
                    self.check_edits(pane);
                }
                KeyCode::Char('f')
                    if kind == Navigator::Files
                        && key.modifiers.is_empty()
                        && key.kind == KeyEventKind::Press =>
                {
                    self.toggle_touched(pane);
                }
                KeyCode::Char('t' | 'h') | KeyCode::Backspace
                    if kind == Navigator::Files
                        && self
                            .nav
                            .get(&(pane, kind))
                            .is_some_and(|n| n.touched.active) =>
                {
                    self.set_touched(pane, false);
                }
                KeyCode::Char('t') => {
                    let display = self
                        .nav
                        .get(&(pane, kind))
                        .map_or(NavDisplay::Tree, |state| state.display);
                    let next = if display == NavDisplay::Tree {
                        NavDisplay::List
                    } else {
                        NavDisplay::Tree
                    };
                    self.set_navigator_display(browser, pane, kind, next);
                }
                KeyCode::Enter | KeyCode::Char('l') => self.navigator_open(worker, browser),
                KeyCode::Backspace | KeyCode::Char('h') if kind == Navigator::Files => {
                    let n = self.nav.entry((pane, kind)).or_default();
                    let parent = n
                        .directory
                        .rsplit_once('/')
                        .map_or(String::new(), |(p, _)| p.into());
                    self.list_files(browser, pane, parent);
                }
                _ => {}
            }
            return;
        }

        let conversation = matches!(
            self.layout.active(self.layout.focused).map(|t| &t.target),
            Some(Target::Conversation)
        );
        if let Some((tab, check)) = self.jobs_key(key) {
            self.check_turn_jobs(worker, tab, check);
            return;
        }
        if self.activity_key(key) {
            return;
        }
        if conversation && self.input {
            if self.switching {
                self.notice = "Switching Agent · wait to edit the draft".into();
                return;
            }
            let history = if matches!(key.code, KeyCode::Up | KeyCode::Down)
                || (key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('p' | 'n')))
            {
                self.prompt_history()
            } else {
                Vec::new()
            };
            let choices = self.snapshot.completions(self.draft.text());
            match self
                .composer
                .handle(&choices, &mut self.draft, key, &history)
            {
                Ok(ComposerAction::Handled) => {}
                Ok(ComposerAction::OpenSettings) => self.open_settings(),
                Ok(ComposerAction::Submit(_)) => {
                    self.send_draft(worker, browser, aw::input_history::Origin::Human)
                }
                Ok(ComposerAction::SubmitWhileBusy) => {
                    self.notice = "Current Agent input is busy; draft preserved".into();
                }
                Err(error) => self.notice = error.to_string(),
            }
        } else {
            match key.code {
                KeyCode::Left | KeyCode::Char('h') => {
                    if let Some(t) = self.layout.active(self.layout.focused) {
                        let n = self.horizontal.entry(t.id).or_default();
                        *n = n.saturating_sub(4);
                    }
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if let Some(t) = self.layout.active(self.layout.focused) {
                        let n = self.horizontal.entry(t.id).or_default();
                        *n = n.saturating_add(4);
                    }
                }
                KeyCode::Char(c @ ('[' | ']' | 'r'))
                    if key.modifiers.is_empty()
                        && matches!(
                            self.layout
                                .active(self.layout.focused)
                                .map(|tab| &tab.target),
                            Some(Target::Diff { .. })
                        ) =>
                {
                    let verb = match c {
                        'r' => "reviewed",
                        ']' => "hunk-next",
                        _ => "hunk-prev",
                    };
                    self.command(verb, worker, browser);
                }
                KeyCode::Char('&')
                    if KeyModifiers::SHIFT.contains(key.modifiers)
                        && matches!(
                            self.layout.active(pane).map(|t| &t.target),
                            Some(Target::AgentView { remote: None, .. })
                        ) =>
                {
                    self.picker("&");
                }
                KeyCode::Char('p') if key.modifiers.is_empty() => self.check_agent_inputs(),
                KeyCode::Char('a') if key.modifiers.is_empty() => self.show_file_activity(),
                KeyCode::Char('i') if conversation => {
                    self.input = true;
                    self.reconcile_activity_link();
                    if let Some(t) = self.layout.active(self.layout.focused) {
                        self.scroll.entry(t.id).or_default().end();
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => self.scroll_by(-1),
                KeyCode::Down | KeyCode::Char('j') => self.scroll_by(1),
                KeyCode::End => self.scroll_end(),
                KeyCode::Home => self.scroll_home(),
                _ => {}
            }
        }
    }
    pub(super) fn new_conversation(&mut self, worker: &Worker) {
        if self.snapshot.before_first_turn() || self.owner(worker, Command::New, true) {
            self.chrome.leave_dashboard(self.group());
            self.open(Target::Conversation);
        }
    }

    pub(super) fn open_palette(&mut self) {
        if self.palette.is_some() {
            return;
        }
        self.palette_file_scope = self.current_file_scope();
        self.palette_file_container = self.layout.container_for(self.layout.focused);
        self.palette = Some(palette::State::default());
        self.palette_file_query.clear();
        self.palette_file_results.clear();
        self.palette_file_pending = None;
        self.chord = None;
    }

    pub(super) fn finish_palette_dispatch(&mut self, invoking: palette::State, accepted: bool) {
        if !accepted {
            if self.palette.is_none() {
                self.palette = Some(invoking);
            }
        } else if self.palette.is_none() {
            self.close_palette();
        } else {
            // A successful command may itself open a fresh palette (resume).
            // Cancel the old query without closing that new invoking surface.
            self.cancel_file_searches(None);
        }
    }

    pub(super) fn close_palette(&mut self) {
        self.cancel_file_searches(None);
        self.palette = None;
        self.palette_file_query.clear();
        self.palette_file_results.clear();
        self.chord = None;
    }

    pub(super) fn sync_palette_file_search(&mut self, browser: &Browser, raw_query: &str) {
        let parsed = palette::parse(raw_query);
        // Unqualified command text never leaves the local palette.
        if parsed.category == Some(PaletteCategory::Files)
            || (parsed.category.is_none()
                && !super::super::files::remote_scope(&self.palette_file_scope))
        {
            self.search_palette_files(browser, parsed.text);
        } else {
            self.search_palette_files(browser, "");
        }
    }

    pub(super) fn toggle_palette_category(&mut self, category: PaletteCategory, browser: &Browser) {
        if let Some(state) = self.palette.as_mut() {
            if let Err(error) = state.category(category) {
                self.notice = error.to_string();
                return;
            }
            let query = state.text().to_owned();
            self.sync_palette_file_search(browser, &query);
        }
    }

    pub(super) fn expire_chord(&mut self) -> bool {
        if self
            .chord
            .is_some_and(|started| started.elapsed() >= KEY_CHORD_TIMEOUT)
        {
            self.chord = None;
            if self.notice.starts_with("Ctrl+K…") {
                self.notice.clear();
            }
            return true;
        }
        false
    }

    pub(super) fn palette_click(&mut self, index: usize, key: &str) -> Option<PaletteItem> {
        let query = self.palette.as_ref()?.text();
        let item = self.palette_items(query).into_iter().nth(index)?;
        if item.key(&self.snapshot) != key {
            return None;
        }
        let completion = match &item.target {
            PaletteTarget::Command(command) if command.ends_with(' ') => Some(command.clone()),
            PaletteTarget::Slash(command) if command.ends_with(' ') => Some(format!("/{command}")),
            _ => None,
        };
        if let Some(completion) = completion {
            let _ = self.palette.as_mut()?.set(&completion);
            return None;
        }
        self.close_palette();
        Some(item)
    }

    pub(super) fn palette_key(
        &mut self,
        key: KeyEvent,
        worker: &Worker,
        browser: &Browser,
    ) -> bool {
        if self.palette.is_none() {
            return false;
        }
        if is_ctrl_char(&key, 'c') {
            if self.snapshot.busy || self.snapshot.state_pending {
                worker.projection.cancel();
                self.notice = "Cancellation requested; remote billing/effects may remain.".into();
            } else {
                self.close_palette();
            }
            return true;
        }
        let typed = self
            .palette
            .as_ref()
            .map(|editor| editor.text().to_owned())
            .unwrap_or_default();
        let parsed = palette::parse(&typed);
        let choices = self.palette_choices();
        if is_ctrl_char(&key, 'o') {
            self.inspect_palette_branch(&choices);
            return true;
        }
        let intent = match self
            .palette
            .as_mut()
            .expect("open palette")
            .key(key, choices.len())
        {
            Ok(intent) => intent,
            Err(error) => {
                self.notice = error.to_string();
                return true;
            }
        };
        match intent {
            palette::Intent::Close => self.close_palette(),
            palette::Intent::Handled => {}
            palette::Intent::Unmatched => {
                // Keep the existing ':' typed-command contract even when an
                // action is contextually absent from search (e.g. quit-discard
                // with no draft). Missing selected resources remain disarmed.
                let body = parsed.text.trim();
                if parsed.category.is_none_or(|category| {
                    matches!(
                        category,
                        PaletteCategory::Actions | PaletteCategory::Commands
                    )
                }) {
                    let item = PaletteItem {
                        category: PaletteCategory::Actions,
                        label: body.into(),
                        description: String::new(),
                        shortcut: String::new(),
                        target: PaletteTarget::Command(body.into()),
                        score: 0,
                    };
                    if !self.palette_item_allowed(&item) {
                        self.notice="This command is available after the current turn settles; no command queued".into();
                        return true;
                    }
                    let invoking = self.palette.take().expect("open palette");
                    let accepted = self.command(body, worker, browser);
                    self.finish_palette_dispatch(invoking, accepted);
                }
            }
            palette::Intent::Changed => {
                let query = self
                    .palette
                    .as_ref()
                    .expect("open palette")
                    .text()
                    .to_owned();
                self.sync_palette_file_search(browser, &query);
            }
            palette::Intent::Complete(index) => {
                if let Some(item) = choices.get(index) {
                    let completion = match &item.target {
                        PaletteTarget::Command(command) => {
                            if parsed.category == Some(PaletteCategory::Actions) {
                                Some(palette::with_category(
                                    command,
                                    Some(PaletteCategory::Actions),
                                ))
                            } else {
                                Some(command.clone())
                            }
                        }
                        PaletteTarget::Slash(command) => {
                            let resolved = palette::resolve_slash(parsed.text, command);
                            Some(if resolved.has_args {
                                format!("/{}", resolved.command)
                            } else {
                                format!("/{command}")
                            })
                        }
                        _ => None,
                    };
                    if let (Some(editor), Some(completion)) = (self.palette.as_mut(), completion) {
                        let _ = editor.set(&completion);
                    }
                }
            }
            palette::Intent::Activate(index) => {
                let typed_body = parsed.text.trim().to_owned();
                let selected = choices.get(index).cloned();
                if let Some(mut item) = selected {
                    match &mut item.target {
                        PaletteTarget::Command(command) => {
                            let base = command.trim_end().to_owned();
                            let has_inline_args =
                                typed_body.strip_prefix(&base).is_some_and(|rest| {
                                    rest.starts_with(' ') && !rest.trim().is_empty()
                                });
                            if command.ends_with(' ') && !has_inline_args {
                                if let Some(editor) = self.palette.as_mut() {
                                    let completion =
                                        if parsed.category == Some(PaletteCategory::Actions) {
                                            palette::with_category(
                                                command,
                                                Some(PaletteCategory::Actions),
                                            )
                                        } else {
                                            command.clone()
                                        };
                                    let _ = editor.set(&completion);
                                }
                                return true;
                            }
                            *command = if has_inline_args {
                                typed_body.clone()
                            } else {
                                base
                            };
                        }
                        PaletteTarget::Slash(command) => {
                            let resolved = palette::resolve_slash(&typed_body, command);
                            if command.ends_with(' ') && !resolved.has_args {
                                if let Some(editor) = self.palette.as_mut() {
                                    let _ = editor.set(format!("/{command}"));
                                }
                                return true;
                            }
                            *command = resolved.command;
                        }
                        _ => {}
                    }
                    self.close_palette();
                    self.execute_palette_item(item, worker, browser);
                }
            }
        }
        self.palette_choices();
        true
    }

    pub(super) fn prompt_history(&self) -> Vec<String> {
        let mut history =
            self.snapshot
                .inputs
                .recall(&self.snapshot.turns, self.prompt_view(), 128);
        history.iter_mut().for_each(crate::terminal::escape_prompt);
        history
    }

    pub(super) fn configure_active_viewport(&mut self, tab: Id, target: &Target) -> &mut Viewport {
        // Even Home on a temporarily clamped first row is new reading intent.
        self.reading.remove(&tab);
        let total = self.line_counts.get(&tab).copied().unwrap_or(0);
        let height = self
            .selectable_views
            .get(&tab)
            .map_or(5, |view| usize::from(view.area.height).max(1));
        let follows_end = matches!(target, Target::Conversation | Target::Activity);
        let allow_overscroll = matches!(target, Target::File { .. } | Target::Diff { .. });
        let viewport = self.scroll.entry(tab).or_insert_with(|| {
            if follows_end {
                Viewport::following_end()
            } else {
                Viewport::default()
            }
        });
        viewport.configure(total, height, allow_overscroll);
        viewport
    }

    pub(super) fn scroll_by(&mut self, delta: isize) {
        let Some(tab) = self.layout.active(self.layout.focused).cloned() else {
            return;
        };
        if matches!(tab.target, Target::Terminal { .. }) {
            let offset = self.terminal_scroll.entry(tab.id).or_default();
            *offset = offset
                .saturating_add_signed(delta)
                .min(aw_terminal::SCROLLBACK);
            self.input = false;
            return;
        }
        self.configure_active_viewport(tab.id, &tab.target)
            .scroll(delta);
        self.input = false;
    }

    pub(super) fn page_scroll(&mut self, down: bool) {
        let Some(tab) = self.layout.active(self.layout.focused).cloned() else {
            return;
        };
        if matches!(tab.target, Target::Terminal { .. }) {
            let step = self.selectable_views.get(&tab.id).map_or(20, |view| {
                usize::from(view.area.height).saturating_sub(2).max(1)
            });
            self.scroll_by(if down {
                step as isize
            } else {
                -(step as isize)
            });
            return;
        }
        self.configure_active_viewport(tab.id, &tab.target)
            .page(down);
        self.input = false;
    }

    pub(super) fn jump_to_row(&mut self, tab: Id, row: usize) {
        let Some(target) = self.layout.tabs.get(&tab).map(|tab| tab.target.clone()) else {
            return;
        };
        let total = self
            .line_counts
            .get(&tab)
            .copied()
            .unwrap_or(0)
            .max(row.saturating_add(1));
        let height = self
            .selectable_views
            .get(&tab)
            .map_or(5, |view| usize::from(view.area.height).max(1));
        let follows_end = matches!(target, Target::Conversation | Target::Activity);
        let allow_overscroll = matches!(target, Target::File { .. } | Target::Diff { .. });
        let viewport = self.scroll.entry(tab).or_insert_with(|| {
            if follows_end {
                Viewport::following_end()
            } else {
                Viewport::default()
            }
        });
        viewport.configure(total, height, allow_overscroll);
        viewport.jump_to(row, SCROLLOFF_ROWS);
        self.reading.remove(&tab);
    }

    pub(super) fn scroll_home(&mut self) {
        let Some(tab) = self.layout.active(self.layout.focused).cloned() else {
            return;
        };
        self.configure_active_viewport(tab.id, &tab.target).home();
    }

    pub(super) fn scroll_end(&mut self) {
        let Some(tab) = self.layout.active(self.layout.focused).cloned() else {
            return;
        };
        self.configure_active_viewport(tab.id, &tab.target).end();
    }

    pub(super) fn preview_file(&mut self, browser: &Browser, pane: Id, path: String) {
        // Explicit open on a folded rail must reveal the result.
        // Wide previews keep the explorer ready for the next row.
        let group = self.group();
        let folded = self.pane_visible(pane) && !self.pane_visible(group);
        let Some(scope) = self.layout.files_scope_for(pane) else {
            return;
        };
        let key = FileKey::new(scope.clone(), path);
        self.read_file_key(browser, key.clone());
        if folded
            && self
                .layout
                .active(group)
                .is_some_and(|tab| tab.target == key.target())
        {
            self.focus_main();
        }
    }

    pub(super) fn navigator_open(&mut self, worker: &Worker, browser: &Browser) {
        let pane = self.layout.focused;
        let Some(Pane::Navigator { kind }) = self.layout.panes.get(&pane).cloned() else {
            return;
        };
        if kind == Navigator::Git {
            self.browse_git(pane, git_views::Browse::Open);
            return;
        }

        self.nav.entry((pane, kind)).or_default();
        let selected = match kind {
            Navigator::Files => {
                let n = self
                    .nav
                    .get(&(pane, Navigator::Files))
                    .expect("files navigator state exists");
                if n.touched.active {
                    return self.open_touched(browser, pane);
                }
                Self::file_rows(n).get(n.selected).cloned()
            }
            Navigator::Sessions => {
                let selected = self
                    .nav
                    .get(&(pane, Navigator::Sessions))
                    .map_or(0, |state| state.selected);
                self.session_rows(pane).get(selected).cloned()
            }
            Navigator::Git => None,
        };
        let Some(selected) = selected else {
            let state = &self.nav[&(pane, kind)];
            if kind == Navigator::Sessions
                && state.session_scope == SessionScope::User
                && state.filter.is_empty()
                && self.snapshot.before_first_turn()
            {
                self.new_conversation(worker);
            }
            return;
        };

        match selected.item {
            NavigatorItem::Parent => {
                let directory = self
                    .nav
                    .get(&(pane, Navigator::Files))
                    .map(|state| state.directory.clone())
                    .unwrap_or_default();
                let parent = directory
                    .rsplit_once('/')
                    .map_or(String::new(), |(path, _)| path.to_owned());
                self.list_files(browser, pane, parent);
            }
            NavigatorItem::File(entry) => match entry.kind {
                EntryKind::Directory => {
                    let tree = self
                        .nav
                        .get(&(pane, Navigator::Files))
                        .is_some_and(|state| state.display == NavDisplay::Tree);
                    if !tree {
                        self.list_files(browser, pane, entry.path);
                        return;
                    }
                    let cached = {
                        let state = self.nav.entry((pane, Navigator::Files)).or_default();
                        if state.expanded.remove(&entry.path) {
                            return;
                        }
                        state.expanded.insert(entry.path.clone());
                        state.directories.contains_key(&entry.path)
                    };
                    if !cached {
                        self.list_files(browser, pane, entry.path);
                    }
                }
                EntryKind::File => {
                    self.preview_file(browser, pane, entry.path);
                }
                EntryKind::Unsupported => {
                    self.notice = "Unsupported/symlink/hardlinked entry was not followed.".into()
                }
            },
            NavigatorItem::UnsavedSession => {
                self.open(Target::Conversation);
                self.input = true;
            }
            NavigatorItem::SessionRoot { session } => {
                let state = self.nav.entry((pane, Navigator::Sessions)).or_default();
                if !state.collapsed.remove(&session) {
                    state.collapsed.insert(session);
                }
            }
            NavigatorItem::SessionBranch { session, branch } => {
                if self.nav[&(pane, Navigator::Sessions)].session_scope == SessionScope::Archived {
                    self.notice = "Delete restores this session to its library".into();
                    return;
                }
                if self.focus_current_agent(&session, &branch) {
                    return;
                }
                if self.owner(worker, Command::Resume { session, branch }, true) {
                    self.open(Target::Conversation);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn human_preview_and_recall_reach_past_a_long_automation_loop() -> Result<()> {
        use super::super::render_tests::{model, tool_record};
        use aw::actor_owner::ForegroundReceiver;
        use aw::input_history::{Origin, Source, View};
        use aw::sessions::PersistentSession;
        use aw_agent_core::{
            Agent, AgentEvent, AgentOptions, CompletionFuture, CompletionMeta, DeltaSink, Message,
            ModelFuture, ModelReply, Provider, ToolSpec, ToolStatus,
        };
        use aw_store::{AgentInputAdd, AgentInputIntent, SessionStore};
        use ratatui::backend::TestBackend;

        struct Reply;
        impl Provider for Reply {
            fn supports_tools(&self) -> bool {
                true
            }
            fn stream_tools<'a>(
                &'a self,
                messages: &'a [Message],
                model: &'a str,
                _: &'a [ToolSpec],
                sink: &'a mut DeltaSink<'_>,
            ) -> ModelFuture<'a> {
                Box::pin(async move {
                    // A denied proposal gives the steer a Step boundary without any Tool grant.
                    if messages.last().is_some_and(|m| m.content == "loop 0") {
                        return Ok(ModelReply {
                            meta: CompletionMeta {
                                finish_reason: "tool_calls".into(),
                                ..Default::default()
                            },
                            tool_calls: vec![tool_record(ToolStatus::Denied, true).call],
                            ..Default::default()
                        });
                    }
                    Ok(ModelReply {
                        meta: self.stream(messages, model, sink).await?,
                        ..Default::default()
                    })
                })
            }
            fn stream<'a>(
                &'a self,
                messages: &'a [Message],
                _: &'a str,
                sink: &'a mut DeltaSink<'_>,
            ) -> CompletionFuture<'a> {
                Box::pin(async move {
                    sink(match messages.last() {
                        Some(m) if m.content == "change course" => "redirected",
                        _ => "done",
                    })?;
                    Ok(CompletionMeta {
                        finish_reason: "stop".into(),
                        ..Default::default()
                    })
                })
            }
        }

        let build = || Agent::builder(Arc::new(Reply), AgentOptions::new("fixture", "m")).build();
        let root = crate::test_support::temp_dir("workspace-recall");
        let mut agent = build()?;
        let saved = PersistentSession::create(
            SessionStore::open(&root)?,
            agent.actor().clone(),
            aw_store::SessionBinding {
                working_directory: root.clone(),
                tool_root: root.clone(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "m".into(),
                destination_fingerprint: "0".repeat(64),
            },
            "prompt recall",
        )?;
        saved.apply(&mut agent)?;
        let branch = saved.handle.branch()?;
        let owner = aw::actor_owner::Service::attach_for_agent(
            saved.store.clone(),
            &branch.session_id,
            &branch.id,
            &agent,
        )?;
        // Deduplicating before filtering would lose the first human prompt.
        for origin in [Origin::Human, Origin::Automation] {
            owner.submit_bound_text_from(&agent, "first", Source::new(origin))?;
            owner.run_once(&mut agent, |_| Ok(())).await?.unwrap();
        }

        let target = saved.agent_snapshot()?;
        let current = target.canonical_ref.as_str();
        let context =
            aw_host::CallContext::from_trusted_host(&saved.actor, current, &target.project_ref)?;
        owner.submit_bound_text_from(&agent, "loop 0", Source::new(Origin::Automation))?;
        let mixed = owner
            .run_once(&mut agent, |event| {
                let AgentEvent::ToolFinished { turn_id, .. } = event else {
                    return Ok(());
                };
                let service = aw_host::Service::from_store(saved.store.clone());
                let drafts = service.drafts();
                let (added, disposition) = drafts.add_keyed_with_disposition(
                    &context,
                    "stage",
                    ".",
                    &[AgentInputAdd {
                        text: "change course".into(),
                        intent: AgentInputIntent::Steer { turn: *turn_id },
                        before: None,
                        after: None,
                    }],
                    drafts.plan(&context, ".")?.revision,
                )?;
                let receiver = ForegroundReceiver::new(
                    current,
                    &owner,
                    disposition,
                    Source::new(Origin::Human),
                );
                receiver.inputs(&service).send_keyed(
                    &context,
                    "publish",
                    ".",
                    Some(&added.input_ids),
                    added.resulting_revision.unwrap(),
                )?;
                Ok(())
            })
            .await?
            .unwrap();
        assert_eq!(mixed.outcome, aw::conversation::Outcome::Completed);
        assert_eq!(mixed.answer, "redirected");
        drop(owner);

        // Bury the mixed Turn beyond both the preview and recall limits.
        let selected = agent.default_selection()?;
        let inputs = (1..=128)
            .map(|i| (Origin::Automation, format!("loop {i}")))
            .chain([(Origin::Human, "last".into())]);
        for (origin, text) in inputs {
            agent
                .prompt_from(
                    &selected,
                    text,
                    Source::new(origin),
                    &Default::default(),
                    std::future::pending(),
                    |_| Ok(()),
                )
                .await?;
        }

        drop((selected, agent, saved));
        let mut resumed = build()?;
        PersistentSession::open_saved(
            SessionStore::open(&root)?,
            resumed.actor().clone(),
            &branch.session_id,
            &branch.id,
        )?
        .apply(&mut resumed)?;
        assert_eq!(
            resumed
                .input_history()
                .select(resumed.turns(), View::Origin(Origin::Automation))
                .count(),
            130
        );
        let mut ui = model();
        ui.snapshot.actor = resumed.actor().as_str().into();
        ui.snapshot.turns = Arc::new(resumed.turns().to_vec());
        ui.snapshot.inputs = resumed.input_history().clone();
        let draft = "unsent\ndraft";
        ui.draft.set(draft).unwrap();
        ui.show_prompts(activity::Prompts::UserTurns);
        let pure = ui.activity_rows(80);
        assert_eq!(pure.links.len(), 2);
        assert_eq!(ui.prompt_history(), ["first", "last"]);
        let text = pure.lines.join("\n");
        assert_eq!(text.matches("Reply · done").count(), 2);
        assert!(!text.contains("change course") && !text.contains("redirected"));

        ui.show_prompts(activity::Prompts::UserMessages);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| ui.draw(f)).unwrap();
        let tab = ui.layout.active(ui.layout.focused).unwrap().id;
        let preview = &ui.rendered[&tab];
        assert_eq!(preview.activity_links.len(), 3);
        let text = preview.lines.join("\n");
        assert!(text.contains("Human · first") && text.contains("Human · change course"));
        assert!(!text.contains("Automation ·"));
        let reveal = |ui: &mut Ui, terminal: &mut Terminal<TestBackend>, turn| {
            for code in [KeyCode::Down, KeyCode::Enter] {
                assert!(ui.activity_key(KeyEvent::new(code, KeyModifiers::NONE)));
            }
            terminal.draw(|f| ui.draw(f)).unwrap();
            assert_eq!(ui.activity_return(), Some((tab, turn)));
            let chat = ui.layout.active(ui.layout.focused).unwrap().id;
            ui.selectable_views[&chat].lines.join("\n")
        };
        assert!(reveal(&mut ui, &mut terminal, 1).contains("first"));

        let messages = ui.prompt_history();
        assert!(ui.back_to_activity());
        ui.search_prompts(activity::Prompts::Mine, "course");
        terminal.draw(|f| ui.draw(f)).unwrap();
        let preview = &ui.rendered[&tab];
        assert_eq!(preview.activity_links.len(), 1);
        let text = preview.lines.join("\n");
        assert!(text.contains("Human · change course") && !text.contains("loop 0"));
        let linked = &ui.snapshot.turns[preview.activity_links[0].1.turn];
        assert!(linked.same_inputs(&mixed));
        assert_eq!(linked.answer, mixed.answer);
        let shown = reveal(&mut ui, &mut terminal, mixed.id);
        assert!(shown.contains("loop 0"));

        // Search narrows the preview, not Previous/Next in the composer.
        let history = ui.prompt_history();
        assert_eq!(history, messages);
        for (key, expected) in [
            ('p', "last"),
            ('p', "change course"),
            ('p', "first"),
            ('n', "change course"),
            ('n', "last"),
            ('n', draft),
        ] {
            let key = KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL);
            assert!(matches!(
                ui.composer.handle(&[], &mut ui.draft, key, &history)?,
                ComposerAction::Handled
            ));
            assert_eq!(ui.draft.text(), expected);
        }
        drop(resumed);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn committed_async_find_reports_only_its_validated_completion() {
        fn commit(ui: &mut Ui, tab: Id, query: &str) {
            let mut editor = Editor::default();
            editor.set(query).unwrap();
            ui.search = Some(SearchState {
                editor,
                target: SearchTarget::Main { tab },
                origin: None,
                original: String::new(),
            });
            assert!(ui.search_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
            assert_eq!(ui.notice, "Searching…");
        }

        fn complete(ui: &mut Ui, tab: Id) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while ui.find_cancel.contains_key(&tab) && Instant::now() < deadline {
                while let Ok(result) = ui.background_rx.try_recv() {
                    ui.apply_background_result(result);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(!ui.find_cancel.contains_key(&tab));
        }

        let mut ui = super::super::render_tests::model();
        let path = "src/find-status.txt".to_owned();
        ui.open(Target::File {
            scope_id: ScopeId::launch(),
            path: path.clone(),
        });
        let tab = ui.layout.active(ui.group()).unwrap().id;
        ui.files
            .insert(path.into(), Preview::new("before\nneedle".into(), None));
        commit(&mut ui, tab, "needle");
        let generation = ui.find_generation[&tab];
        complete(&mut ui, tab);
        assert_eq!(ui.find[&tab].matches, vec![3]);
        assert_eq!(ui.notice, "1 match · press a flash label or n/N");

        // Even a same-generation duplicate cannot overwrite a completed search.
        ui.apply_background_result(UiBackgroundResult::Find {
            tab,
            generation,
            query: "needle".into(),
            matches: vec![],
            choosing: true,
            error: Some("stale failure"),
        });
        assert_eq!(ui.notice, "1 match · press a flash label or n/N");
        commit(&mut ui, tab, "absent");
        ui.apply_background_result(UiBackgroundResult::Find {
            tab,
            generation,
            query: "needle".into(),
            matches: vec![99],
            choosing: true,
            error: None,
        });
        assert_eq!(ui.notice, "Searching…");
        assert_eq!(ui.find[&tab].query, "absent");
        complete(&mut ui, tab);
        assert!(ui.find[&tab].matches.is_empty());
        assert_eq!(ui.notice, "No matches");

        // The executor's panic completion is a failure, never a zero-match claim.
        commit(&mut ui, tab, "needle");
        ui.apply_background_result(UiBackgroundResult::Find {
            tab,
            generation: ui.find_generation[&tab],
            query: "needle".into(),
            matches: vec![],
            choosing: true,
            error: Some("Find failed; try the search again"),
        });
        assert_eq!(ui.notice, "Find failed; try the search again");
        assert!(!ui.find_cancel.contains_key(&tab));
        assert!(ui.find[&tab].matches.is_empty());

        commit(&mut ui, tab, "needle");
        ui.open(Target::Help);
        complete(&mut ui, tab);
        assert!(
            ui.notice.is_empty(),
            "an inactive tab cannot publish a count"
        );
    }
}
