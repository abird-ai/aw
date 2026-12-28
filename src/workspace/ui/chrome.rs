//! Presentation only. Dashboard tiles borrow tabs from one group. The active tab
//! remains the sole keyboard owner; folding never rewrites the saved split tree.
use super::*;

mod dashboard;
mod location;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReviewSlot {
    Agent,
    Diff,
    Tests,
}

impl ReviewSlot {
    const ALL: [Self; 3] = [Self::Agent, Self::Diff, Self::Tests];

    fn of(target: &Target) -> Option<Self> {
        match target {
            Target::Conversation => Some(Self::Agent),
            Target::Diff { .. } => Some(Self::Diff),
            Target::Terminal { .. } => Some(Self::Tests),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Agent => "Agent",
            Self::Diff => "Diff",
            Self::Tests => "Tests",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Connect,
    StartHere(Id),
    Touched(Id),
    #[cfg(target_os = "linux")]
    Changed(Id, u64),
    GitBrowse(Id, git_views::Browse),
    GitChange {
        pane: Id,
        action: git_views::Browse,
        revision: u64,
        index: usize,
    },
    Dashboard(Id),
    Review(Id),
    Slot(Id, ReviewSlot),
    FocusTab(Id),
    ZoomTab(Id),
    OpenTab(Id),
    Resize(Split, i16),
    Library(SessionScope),
    Center(center::Page),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    MachineLocation,
    Settings,
    HideSidebar,
    Recents(Id),
    Activity,
    Now,
    Progress,
    DraftProgress(Id),
    Navigator(Navigator),
    Palette,
    Terminals,
    StartPicker,
    Explorer,
    BackDocument,
    Main,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Split {
    Layout(Id, Id),
    Documents,
    Terminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dashboard {
    Overview,
    CodeReview,
}

pub(super) struct Chrome {
    pub dashboard: Option<(Id, Dashboard)>,
    pub breakout: Option<(Id, Id)>,
    pub zoom_return: Option<(Id, bool)>,
    pub recents: Option<Id>,
    pub recent: Vec<Id>,
    pub recent_index: usize,
    pub folded: bool,
    documents: u16,
    terminal: u16,
}

impl Chrome {
    pub fn new() -> Self {
        Self {
            dashboard: None,
            breakout: None,
            zoom_return: None,
            recents: None,
            recent: Vec::new(),
            recent_index: 0,
            folded: false,
            documents: 5100,
            terminal: 6200,
        }
    }

    pub fn leave_dashboard(&mut self, group: Id) {
        if self.dashboard.is_some_and(|(id, _)| id == group) {
            self.dashboard = None;
        }
    }

    pub fn reconcile(&mut self, layout: &Workspace) {
        if self
            .dashboard
            .is_some_and(|(id, _)| !matches!(layout.panes.get(&id), Some(Pane::Group { .. })))
        {
            self.dashboard = None;
        }
        self.breakout = self
            .breakout
            .filter(|&(group, tab)| layout.group_for(tab) == Some(group));
        self.recents = self.recents.filter(|id| layout.panes.contains_key(id));
        let current = layout.active(layout.focused).map(|tab| tab.id);
        self.recent
            .retain(|id| Some(*id) != current && layout.tabs.contains_key(id));
        if let Some(id) = current {
            self.recent.insert(0, id);
            self.recent_index = 0;
        }
        self.recent_index = self.recent_index.min(self.recent.len().saturating_sub(1));
    }

    pub fn resize(&mut self, split: Split, delta: i16) {
        let ratio = match split {
            Split::Documents => &mut self.documents,
            Split::Terminal => &mut self.terminal,
            Split::Layout(..) => return,
        };
        *ratio = ratio.saturating_add_signed(delta).clamp(1000, 9000);
    }
}

pub(super) fn inset(area: Rect, padding: u16) -> Rect {
    let pad = padding.min(area.width.saturating_sub(1) / 2);
    Rect::new(area.x + pad, area.y, area.width - 2 * pad, area.height)
}

pub(super) fn take_rows(area: &mut Rect, count: u16) -> Rect {
    let height = area.height.min(count);
    let row = Rect { height, ..*area };
    area.y += height;
    area.height -= height;
    row
}

pub(super) fn caption(text: &str, width: u16) -> String {
    truncate_cells(
        &aw::presentation::safe_text(text).replace(['\r', '\n', '\t'], " "),
        usize::from(width),
    )
}

impl Ui {
    /// Typed palette entries share the same targets as the painted controls.
    /// In particular, a child PTY keeps Ctrl+K, but F1 can still switch tiles.
    pub(super) fn chrome_choices(
        &self,
        category: Option<PaletteCategory>,
        query: &str,
    ) -> Vec<PaletteItem> {
        let mut items = Vec::new();
        let mut offer = |category, label: &str, description: &str, shortcut: &str, target| {
            if let Some(score) = palette_fuzzy_score(label, query) {
                items.push(PaletteItem {
                    category,
                    label: label.into(),
                    description: description.into(),
                    shortcut: shortcut.into(),
                    target: PaletteTarget::Control(target),
                    score,
                });
            }
        };
        let group = self.group();
        let has_agent = self.review_tab(group, ReviewSlot::Agent).is_some();
        let actions = category.is_none_or(|c| c == PaletteCategory::Actions);
        if has_agent && (actions || category == Some(PaletteCategory::Windows)) {
            offer(
                category.unwrap_or(PaletteCategory::Windows),
                "Dashboard · Overview",
                "Conversation, summary, to-dos and tools",
                "/dashboard",
                Control::Dashboard(group),
            );
            offer(
                category.unwrap_or(if query.is_empty() {
                    PaletteCategory::Windows
                } else {
                    PaletteCategory::Actions
                }),
                "Dashboard · Code review",
                "Toggle Agent, Diff and Tests · existing views",
                "Ctrl+K R",
                Control::Review(group),
            );
        }
        if actions {
            if has_agent {
                offer(
                    PaletteCategory::Actions,
                    "Draft progress request",
                    "Insert an editable example in an empty Agent composer · does not send",
                    "",
                    Control::DraftProgress(group),
                );
            }
            offer(
                PaletteCategory::Actions,
                "Now",
                "Inspect current work and recent tool activity",
                "w in Activity",
                Control::Now,
            );
            offer(
                PaletteCategory::Actions,
                "Session progress",
                "Read the Agent’s latest summary and to-do list",
                "p in Activity",
                Control::Progress,
            );
            offer(
                PaletteCategory::Actions,
                "Sessions",
                "Browse sessions, branches and child agents",
                "/sessions",
                Control::Library(SessionScope::User),
            );
            for (page, name, description, shortcut) in [
                (
                    center::Page::Sessions,
                    "Command Center",
                    "All sessions and agents · List, Board, Watch",
                    "Ctrl+K C",
                ),
                (
                    center::Page::Automations,
                    "Automations",
                    "Schedule rules and run history",
                    "/automations",
                ),
                (
                    center::Page::Machines,
                    "Machines",
                    "Local and remote Workspace targets",
                    "/machines",
                ),
            ] {
                offer(
                    PaletteCategory::Actions,
                    name,
                    description,
                    shortcut,
                    Control::Center(page),
                );
            }
            offer(
                PaletteCategory::Actions,
                "Archive",
                "Browse and restore archived sessions",
                "a in Sessions",
                Control::Library(SessionScope::Archived),
            );
            offer(
                PaletteCategory::Actions,
                "Automation history",
                "Show sessions tagged #automation",
                "",
                Control::Library(SessionScope::Autonomous),
            );
        }
        if actions && !query.is_empty() {
            if has_agent {
                for (slot, label, key) in [
                    (ReviewSlot::Agent, "Review · Focus Agent", "Ctrl+K A"),
                    (ReviewSlot::Diff, "Review · Focus Diff", "Ctrl+K D"),
                    (
                        ReviewSlot::Tests,
                        "Review · Focus Tests / Terminal",
                        "Ctrl+K T",
                    ),
                ] {
                    offer(
                        PaletteCategory::Actions,
                        label,
                        "Open the picker if empty",
                        key,
                        Control::Slot(group, slot),
                    );
                }
            }
            if let Some(tab) = self.hit_regions.iter().find_map(|hit| match hit.hit {
                Hit::Control(Control::OpenTab(id)) if self.layout.group_for(id) == Some(group) => {
                    Some(id)
                }
                _ => None,
            }) {
                offer(
                    PaletteCategory::Actions,
                    "Open preview as tab",
                    "Pin the exact document",
                    "",
                    Control::OpenTab(tab),
                );
            }
            for (split, increase, decrease) in [
                (
                    Split::Documents,
                    "Resize · widen Agent",
                    "Resize · widen Diff",
                ),
                (
                    Split::Terminal,
                    "Resize · shrink Tests",
                    "Resize · grow Tests",
                ),
            ] {
                if self
                    .hit_regions
                    .iter()
                    .any(|hit| matches!(hit.hit, Hit::Divider { split: s, .. } if s == split))
                {
                    for (label, delta) in [(increase, 500), (decrease, -500)] {
                        offer(
                            PaletteCategory::Actions,
                            label,
                            "Move divider by 5%",
                            "",
                            Control::Resize(split, delta),
                        );
                    }
                }
            }
        }
        items
    }

    pub(super) fn review_tab(&self, group: Id, slot: ReviewSlot) -> Option<Id> {
        let Pane::Group { tabs, active } = self.layout.panes.get(&group)? else {
            return None;
        };
        active
            .iter()
            .chain(&self.chrome.recent)
            .chain(tabs.iter().rev())
            .copied()
            .find(|id| {
                tabs.contains(id)
                    && self
                        .layout
                        .tabs
                        .get(id)
                        .is_some_and(|tab| ReviewSlot::of(&tab.target) == Some(slot))
            })
    }

    pub(super) fn overview(&self, group: Id) -> bool {
        self.chrome.dashboard == Some((group, Dashboard::Overview))
            && self
                .layout
                .active(group)
                .is_some_and(|tab| matches!(tab.target, Target::Conversation))
    }

    pub(super) fn reviewing(&self, group: Id) -> bool {
        self.chrome.dashboard == Some((group, Dashboard::CodeReview))
            && self
                .layout
                .active(group)
                .and_then(|tab| ReviewSlot::of(&tab.target))
                .is_some()
            && self.review_tab(group, ReviewSlot::Agent).is_some()
    }

    fn split_area(
        &mut self,
        area: Rect,
        split: Split,
        ratio: u16,
        min: (u16, u16),
    ) -> (Rect, Rect) {
        let columns = split == Split::Documents;
        let (axis, span) = if columns {
            (Axis::Columns, area.width)
        } else {
            (Axis::Rows, area.height)
        };
        let first = ((u32::from(span) * u32::from(ratio) + 5000) / 10000) as u16;
        let n = first.clamp(min.0, span - min.1 - 1);
        let (a, divider, b) = if columns {
            (
                Rect { width: n, ..area },
                Rect {
                    x: area.x + n,
                    width: 1,
                    ..area
                },
                Rect {
                    x: area.x + n + 1,
                    width: span - n - 1,
                    ..area
                },
            )
        } else {
            (
                Rect { height: n, ..area },
                Rect {
                    y: area.y + n,
                    height: 1,
                    ..area
                },
                Rect {
                    y: area.y + n + 1,
                    height: span - n - 1,
                    ..area
                },
            )
        };
        self.hit(divider, Hit::Divider { split, axis, span });
        (a, b)
    }

    // Reserve the exact painted cells and leave a non-interactive gap. A
    // narrower projection can omit secondary controls without covering text.
    pub(super) fn right_label(
        &mut self,
        frame: &mut Frame<'_>,
        row: &mut Rect,
        label: &str,
        hit: Option<Hit>,
    ) {
        let width = UnicodeWidthStr::width(label) as u16;
        if width > row.width || row.height == 0 {
            return;
        }
        let area = Rect::new(row.right() - width, row.y, width, 1);
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        frame.render_widget(
            Paragraph::new(label).style(Style::default().fg(palette.muted)),
            area,
        );
        if let Some(hit) = hit {
            self.hit(area, hit);
        }
        row.width = row.width.saturating_sub(width + 2);
    }

    fn zoom_button(&mut self, frame: &mut Frame<'_>, row: &mut Rect, hit: Hit) {
        let label = match (self.maximized, row.width >= 30) {
            (true, true) => "Restore",
            (false, true) => "Maximize",
            (true, false) => "❐",
            (false, false) => "⛶",
        };
        self.right_label(frame, row, label, Some(hit));
    }

    fn project_name(&self) -> String {
        let path = std::path::Path::new(&self.snapshot.root);
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&self.snapshot.root);
        caption(name, 40)
    }

    pub(super) fn draw_title(&mut self, frame: &mut Frame<'_>, mut area: Rect, folded: bool) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let muted = Style::default().fg(palette.muted);
        let mut row = inset(take_rows(&mut area, 1), 2);
        let locations = self.header_locations();
        // Use the existing spacer row when available. On short screens
        // prefer location to the project title, never resize a pane for it.
        let reserve = if locations.is_some() && area.height == 0 {
            40
        } else {
            0
        };
        if self.return_document().is_some() && row.width >= 19 + reserve {
            let label = if row.width >= 46 + reserve {
                "‹ Back to document  Alt+←"
            } else {
                "‹ Back"
            };
            self.right_label(
                frame,
                &mut row,
                label,
                Some(Hit::Control(Control::BackDocument)),
            );
        } else if folded && row.width >= 26 + reserve {
            if matches!(
                self.layout.panes.get(&self.layout.focused),
                Some(Pane::Navigator { .. })
            ) {
                self.right_label(
                    frame,
                    &mut row,
                    "Main Alt+W",
                    Some(Hit::Control(Control::Main)),
                );
            } else {
                self.right_label(
                    frame,
                    &mut row,
                    "Sidebar Alt+E",
                    Some(Hit::Control(Control::Explorer)),
                );
            }
        }
        if row.width >= 29 + reserve
            && matches!(
                self.layout.active(self.layout.focused).map(|t| &t.target),
                Some(Target::File { .. } | Target::Diff { .. })
            )
        {
            self.right_label(
                frame,
                &mut row,
                "Reveal",
                Some(Hit::Reveal(self.layout_generation)),
            );
        }
        if row.width >= 36 + reserve && self.focused_observation().is_some() {
            self.right_label(
                frame,
                &mut row,
                "Activity  a",
                Some(Hit::FileActivity {
                    layout: self.layout_generation,
                    snapshot: self.snapshot.generation,
                }),
            );
        }
        if row.width >= 46 + reserve {
            self.right_label(
                frame,
                &mut row,
                "Search  F1",
                Some(Hit::Control(Control::Palette)),
            );
        }
        if row.width >= 54 + reserve {
            self.right_label(
                frame,
                &mut row,
                "+ Terminal ▾",
                Some(Hit::Control(Control::StartPicker)),
            );
        }
        if !folded && row.width >= 48 + reserve && self.explorer_pane().is_some() {
            self.right_label(
                frame,
                &mut row,
                "Hide sidebar",
                Some(Hit::Control(Control::HideSidebar)),
            );
        }
        if folded
            && row.width >= 34 + reserve
            && !matches!(
                self.layout.panes.get(&self.layout.focused),
                Some(Pane::Navigator { .. })
            )
        {
            self.right_label(
                frame,
                &mut row,
                "Command Center",
                Some(Hit::Control(Control::Center(center::Page::Sessions))),
            );
        }
        if let Some(locations) = locations {
            if area.height == 0 {
                self.draw_locations(frame, row, locations);
                return;
            }
            self.draw_locations(frame, inset(area, 2), locations);
        }
        let project = self.project_name();
        let remaining = row
            .width
            .saturating_sub(UnicodeWidthStr::width(project.as_str()) as u16 + 12);
        let mut spans = vec![
            Span::styled("aw", palette.user_marker_style()),
            Span::styled("  /  ", muted),
            Span::styled(project, palette.text_style().add_modifier(Modifier::BOLD)),
        ];
        let title = self
            .snapshot
            .session_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(if self.snapshot.before_first_turn() {
                "New conversation"
            } else {
                "Conversation"
            });
        if remaining >= 6 {
            spans.push(Span::styled("  /  ", muted));
            spans.push(Span::styled(
                caption(title, remaining.min(48)),
                palette.text_style(),
            ));
        }
        if self.snapshot.branch_id.is_some()
            && !self.snapshot.branch.is_empty()
            && self.snapshot.branch != "main"
        {
            spans.push(Span::styled("   ◆ ", muted));
            spans.push(Span::styled(
                caption(&self.snapshot.branch, 32),
                Style::default().fg(palette.branch),
            ));
        }
        // Only cached Git facts for this exact checkout. A Session branch is
        // not a Git branch, and an unrelated navigator is not the Agent root.
        if let Some(status) = self.git.panes.values().find_map(|nav| {
            let root = nav.repo.as_ref()?.root();
            (Some(root) == self.snapshot.agent_root.as_deref())
                .then_some(nav.status.as_ref())
                .flatten()
        }) {
            if let Some(branch) = &status.branch {
                spans.push(Span::styled(
                    format!("   Git {}", caption(branch, 32)),
                    muted,
                ));
            }
            if !status.changes.is_empty() {
                spans.push(Span::styled(
                    format!("  M{}", status.changes.len()),
                    Style::default().fg(palette.warning),
                ));
            }
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), row);
    }

    pub(super) fn draw_start(&mut self, frame: &mut Frame<'_>, mut area: Rect) {
        if area.width < 25 || area.height < 6 {
            return;
        }
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        area = inset(area, 3);
        take_rows(&mut area, 1);
        let location = extensions::compact_path(&self.snapshot.root);
        frame.render_widget(
            Paragraph::new(caption(&location, area.width))
                .style(palette.text_style().add_modifier(Modifier::BOLD)),
            take_rows(&mut area, 1),
        );
        frame.render_widget(
            Paragraph::new("Draft · Nothing sent").style(Style::default().fg(palette.muted)),
            take_rows(&mut area, 1),
        );
        take_rows(&mut area, 1);
        self.link(
            frame,
            take_rows(&mut area, 1),
            "› Browse files",
            Control::Navigator(Navigator::Files),
        );
        self.link(
            frame,
            take_rows(&mut area, 1),
            "› Browse Git",
            Control::Navigator(Navigator::Git),
        );
        let count = self
            .snapshot
            .sessions
            .iter()
            .filter(|s| SessionScope::User.includes(s))
            .count();
        let sessions = if count == 0 {
            "› Sessions".into()
        } else {
            format!("› Sessions  ·  {count} saved")
        };
        self.link(
            frame,
            take_rows(&mut area, 1),
            &sessions,
            Control::Library(SessionScope::User),
        );
        if self.snapshot.model.is_none() {
            self.link(
                frame,
                take_rows(&mut area, 1),
                "› Set up a model",
                Control::Connect,
            );
        }
    }

    pub(super) fn draw_pane(
        &mut self,
        frame: &mut Frame<'_>,
        id: Id,
        area: Rect,
        names: &TabLabels,
    ) {
        if area.is_empty() {
            return;
        }
        self.hit(area, Hit::Pane(id));
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        match self.layout.panes.get(&id).cloned() {
            Some(Pane::Navigator { kind }) => {
                frame.render_widget(
                    Block::default().style(palette.base_style().bg(palette.surface)),
                    area,
                );
                self.draw_sidebar(frame, id, kind, area, names);
            }
            Some(Pane::Group { tabs, active }) => {
                let mut body = area;
                let mut row = inset(take_rows(&mut body, 1), 1);
                let has_agent = self.review_tab(id, ReviewSlot::Agent).is_some();
                let review = self.reviewing(id);
                let overview = self.overview(id);
                if !review {
                    let zoom = if self.maximized { "Restore" } else { "⛶" };
                    self.right_label(frame, &mut row, zoom, Some(Hit::MaximizePane(id)));
                    if let Some(tab) = active.filter(|id| {
                        let tab = &self.layout.tabs[id];
                        !tab.pinned
                            && matches!(tab.target, Target::File { .. } | Target::Diff { .. })
                            && row.width >= 27
                    }) {
                        self.right_label(
                            frame,
                            &mut row,
                            "Pin",
                            Some(Hit::Control(Control::OpenTab(tab))),
                        );
                    }
                }
                let mut labels = Vec::new();
                let has_activity = tabs
                    .iter()
                    .any(|tab| matches!(self.layout.tabs[tab].target, Target::Activity));
                for tab_id in tabs {
                    let tab = &self.layout.tabs[&tab_id];
                    let dirty = self.tab_dirty(&tab.target);
                    let mut label = if matches!(tab.target, Target::Conversation) {
                        "Conversation".into()
                    } else {
                        // Leave space for strip padding, overflow arrows and dirty mark.
                        let reserve = 4 + if dirty {
                            1 + TAB_DIRTY_ICON.width() as u16
                        } else {
                            0
                        };
                        names[&tab_id].text(row.width.saturating_sub(reserve))
                    };
                    if dirty {
                        label.push(' ');
                        label.push_str(TAB_DIRTY_ICON);
                    }
                    labels.push((Control::FocusTab(tab_id), label));
                    if matches!(tab.target, Target::Conversation) {
                        labels.extend([
                            (Control::Navigator(Navigator::Files), "Files".into()),
                            (Control::Navigator(Navigator::Git), "Git".into()),
                        ]);
                        if !has_activity {
                            labels.push((Control::Activity, "Activity".into()));
                        }
                    }
                    if has_agent
                        && (matches!(tab.target, Target::Activity)
                            || (!has_activity && matches!(tab.target, Target::Conversation)))
                    {
                        labels.push((Control::Dashboard(id), "Dashboard".into()));
                    }
                }
                if !has_agent {
                    labels.push((Control::Palette, "+".into()));
                }
                let selected = if overview || review {
                    Some(Control::Dashboard(id))
                } else {
                    active.map(Control::FocusTab)
                };
                let (hits, _) =
                    super::super::tab_strip::draw(frame, row, &labels, selected, palette);
                for (rect, control) in hits {
                    let hit = match control {
                        Control::FocusTab(tab) => Hit::GroupTab { group: id, tab },
                        _ => Hit::Control(control),
                    };
                    self.hit(rect, hit);
                }
                if body.height >= 10 {
                    let rule = take_rows(&mut body, 1);
                    frame.render_widget(
                        Block::default()
                            .borders(Borders::TOP)
                            .border_style(Style::default().fg(palette.faint)),
                        rule,
                    );
                }
                if (overview || review) && body.height >= 10 {
                    self.dashboard_switch(frame, id, take_rows(&mut body, 1), review);
                }
                if overview {
                    self.draw_overview(frame, &mut body);
                }
                if review {
                    self.draw_review(frame, id, body, names);
                } else if let Some(tab) = active {
                    self.draw_tab(frame, id, tab, body);
                } else {
                    frame.render_widget(
                        Paragraph::new("Empty group · F1 to open a view")
                            .style(Style::default().fg(palette.muted)),
                        body,
                    );
                }
            }
            None => {}
        }
    }

    fn draw_review(&mut self, frame: &mut Frame<'_>, group: Id, area: Rect, names: &TabLabels) {
        let expanded = !self.maximized && area.width >= 108 && area.height >= 26;
        if expanded {
            let (left, rail) =
                self.split_area(area, Split::Documents, self.chrome.documents, (46, 44));
            let (right, bottom) =
                self.split_area(rail, Split::Terminal, self.chrome.terminal, (15, 6));
            for (slot, rect) in ReviewSlot::ALL.into_iter().zip([left, right, bottom]) {
                self.draw_tile(frame, group, slot, rect, false, names);
            }
        } else if let Some(slot) = self
            .layout
            .active(group)
            .and_then(|tab| ReviewSlot::of(&tab.target))
        {
            self.draw_tile(frame, group, slot, area, !self.maximized, names);
        }
    }

    fn draw_tile(
        &mut self,
        frame: &mut Frame<'_>,
        group: Id,
        slot: ReviewSlot,
        mut area: Rect,
        folded: bool,
        names: &TabLabels,
    ) {
        if area.is_empty() {
            return;
        }
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let tab = self.review_tab(group, slot);
        let focused = self.layout.focused == group
            && self.layout.active(group).is_some_and(|t| Some(t.id) == tab);
        if let Some(id) = tab {
            self.hit(area, Hit::Control(Control::FocusTab(id)));
        }
        let mut row = inset(take_rows(&mut area, 1), 2);
        if folded {
            if row.width >= 46 {
                self.right_label(frame, &mut row, "2 panes hidden", None);
            }
            for other in ReviewSlot::ALL
                .into_iter()
                .rev()
                .filter(|other| *other != slot)
            {
                let label = if area.width < 24 {
                    &other.label()[..1]
                } else {
                    other.label()
                };
                self.right_label(
                    frame,
                    &mut row,
                    label,
                    Some(Hit::Control(Control::Slot(group, other))),
                );
            }
        } else if let Some(id) = tab {
            self.zoom_button(frame, &mut row, Hit::Control(Control::ZoomTab(id)));
        }
        if let Some(id) = tab.filter(|_| slot == ReviewSlot::Diff && row.width >= 27) {
            self.right_label(
                frame,
                &mut row,
                "Pin",
                Some(Hit::Control(Control::OpenTab(id))),
            );
        }
        let title = match tab {
            Some(id) if slot == ReviewSlot::Tests => {
                names[&id]
                    .text(row.width)
                    .replacen("Terminal ", "Terminal · ", 1)
            }
            Some(id) if slot == ReviewSlot::Diff => names[&id]
                .text(row.width.saturating_sub(1))
                .replacen("Diff: ", "Diff · ", 1),
            Some(_) if self.snapshot.before_first_turn() => "Conversation".into(),
            Some(_) => self.snapshot.session_title.as_ref().map_or_else(
                || format!("Agent · {}", self.snapshot.branch),
                |title| format!("Agent: {title}"),
            ),
            None if slot == ReviewSlot::Tests => "Tests · Terminal".into(),
            None => slot.label().into(),
        };
        let style = Style::default()
            .fg(if focused {
                palette.accent
            } else {
                palette.foreground
            })
            .add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(caption(&title, row.width)).style(style), row);
        if let Some(id) = tab {
            if area.height >= 14 && slot != ReviewSlot::Tests {
                take_rows(&mut area, 1);
            }
            self.draw_tab(frame, group, id, area);
        } else {
            let mut body = inset(area, 2);
            if body.height >= 5 {
                take_rows(&mut body, 1);
            }
            let (empty, action, control) = if slot == ReviewSlot::Diff {
                (
                    "Select a change to preview its diff.",
                    "Browse Git changes",
                    Control::Navigator(Navigator::Git),
                )
            } else {
                (
                    "No terminal selected.",
                    "Choose a terminal",
                    Control::Terminals,
                )
            };
            frame.render_widget(
                Paragraph::new(empty).style(Style::default().fg(palette.muted)),
                take_rows(&mut body, 1),
            );
            if slot != ReviewSlot::Tests
                || self
                    .terminal_pool
                    .as_ref()
                    .is_some_and(|pool| !pool.all().is_empty())
            {
                self.link(frame, take_rows(&mut body, 1), action, control);
            }
            if slot == ReviewSlot::Tests {
                self.link(
                    frame,
                    take_rows(&mut body, 1),
                    "Start a terminal…",
                    Control::StartPicker,
                );
            }
        }
    }

    pub(super) fn link(
        &mut self,
        frame: &mut Frame<'_>,
        mut area: Rect,
        label: &str,
        control: Control,
    ) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        area.width = area.width.min(UnicodeWidthStr::width(label) as u16);
        frame.render_widget(
            Paragraph::new(label).style(Style::default().fg(palette.accent)),
            area,
        );
        self.hit(area, Hit::Control(control));
    }

    fn draw_destinations(&mut self, frame: &mut Frame<'_>, area: &mut Rect) {
        if area.height < 10 {
            return;
        }
        let p = crate::tui::theme::palette_for(&self.ui_config);
        let pad = if area.width >= 20 { 2 } else { 1 };
        area.height -= 5;
        let mut actions = inset(Rect::new(area.x, area.bottom() + 1, area.width, 4), pad);
        for (name, control) in [
            ("Command Center", Control::Center(center::Page::Sessions)),
            ("Automations", Control::Center(center::Page::Automations)),
            ("Machines", Control::Center(center::Page::Machines)),
            ("Settings", Control::Settings),
        ] {
            let row = take_rows(&mut actions, 1);
            frame.render_widget(
                Paragraph::new(name).style(Style::default().fg(p.muted)),
                row,
            );
            self.hit(row, Hit::Control(control));
        }
    }

    fn draw_sidebar(
        &mut self,
        frame: &mut Frame<'_>,
        pane: Id,
        kind: Navigator,
        mut area: Rect,
        names: &TabLabels,
    ) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let focused = self.layout.focused == pane;
        let mut head = inset(take_rows(&mut area, 1), 2);
        if kind != Navigator::Sessions {
            if self.chrome.folded {
                let labels = Self::navigator_order().map(|(kind, name)| (kind, name.to_owned()));
                let (hits, _) = super::super::tab_strip::mini(frame, head, &labels, kind, palette);
                for (rect, kind) in hits {
                    self.hit(rect, Hit::NavigatorKind { pane, kind });
                }
            } else {
                if head.width >= 14 {
                    let back = if head.width >= 17 {
                        "‹ Sessions"
                    } else {
                        "Sessions"
                    };
                    self.right_label(
                        frame,
                        &mut head,
                        back,
                        Some(Hit::NavigatorKind {
                            pane,
                            kind: Navigator::Sessions,
                        }),
                    );
                }
                let label = if kind == Navigator::Files {
                    "Files"
                } else {
                    "Git"
                };
                frame.render_widget(
                    Paragraph::new(label).style(palette.user_marker_style()),
                    head,
                );
            }
            self.draw_destinations(frame, &mut area);
            if area.height >= 9 && kind == Navigator::Files {
                area.height -= 1;
                let hint = inset(Rect::new(area.x, area.bottom(), area.width, 1), 1);
                let text = if hint.width >= 30 {
                    "Enter  Open    t  List / tree"
                } else if hint.width >= 18 {
                    "Enter Open  t View"
                } else {
                    "Enter Open"
                };
                frame.render_widget(
                    Paragraph::new(text).style(Style::default().fg(palette.muted)),
                    hint,
                );
            }
            self.draw_navigator(frame, pane, kind, inset(area, 1));
            return;
        }

        let state = self.nav.entry((pane, kind)).or_default();
        let scope = state.session_scope;
        let selecting = state.multi_select;
        let has_sessions = self.snapshot.sessions.iter().any(|s| scope.includes(s));
        let recent = self.chrome.recents == Some(pane);
        let library = scope == SessionScope::User && !recent;
        let title = if recent {
            "Recent tabs"
        } else {
            match scope {
                SessionScope::User => "Sessions",
                SessionScope::Archived => "Archive",
                SessionScope::Autonomous => "Automations",
            }
        };
        if library {
            let add = if head.width >= 16 { "+ New" } else { "+" };
            self.right_label(frame, &mut head, add, Some(Hit::NewConversation));
        } else {
            self.right_label(
                frame,
                &mut head,
                "‹ Back",
                Some(Hit::NavigatorKind {
                    pane,
                    kind: Navigator::Sessions,
                }),
            );
        }
        frame.render_widget(
            Paragraph::new(title).style(if focused {
                palette.user_marker_style()
            } else {
                palette.text_style().add_modifier(Modifier::BOLD)
            }),
            head,
        );
        if area.height >= 6 {
            let pad = if area.width >= 24 { 2 } else { 1 };
            let row = inset(take_rows(&mut area, 1), pad);
            if !recent && scope != SessionScope::Archived {
                let choices = [
                    (SessionScope::User, "Regular".into()),
                    (SessionScope::Autonomous, "#automation".into()),
                ];
                let (hits, _) = super::super::tab_strip::mini(frame, row, &choices, scope, palette);
                for (rect, kind) in hits {
                    self.hit(rect, Hit::Control(Control::Library(kind)));
                }
            }
        }
        if recent {
            self.draw_recents(frame, area, focused, names);
            return;
        }
        if area.height >= 10 {
            if library {
                self.draw_destinations(frame, &mut area);
                if area.height >= 8 {
                    area.height -= 1;
                    let mut row = inset(Rect::new(area.x, area.bottom(), area.width, 1), 2);
                    if row.width >= 18 {
                        self.right_label(
                            frame,
                            &mut row,
                            "Terminal…",
                            Some(Hit::Control(Control::Terminals)),
                        );
                    }
                    let label = if row.width >= 11 {
                        "Recent tabs"
                    } else {
                        "Recent"
                    };
                    frame.render_widget(
                        Paragraph::new(label).style(Style::default().fg(palette.muted)),
                        row,
                    );
                    self.hit(row, Hit::Control(Control::Recents(pane)));
                }
            } else if has_sessions && scope == SessionScope::Archived {
                area.height -= 1;
                let row = inset(Rect::new(area.x, area.bottom(), area.width, 1), 2);
                frame.render_widget(
                    Paragraph::new("Delete  Restore").style(Style::default().fg(palette.muted)),
                    row,
                );
            }
        }
        if (focused && has_sessions || selecting) && area.height >= 6 {
            area.height -= 1;
            let mut row = inset(Rect::new(area.x, area.bottom(), area.width, 1), 2);
            self.right_label(
                frame,
                &mut row,
                if selecting { "Done" } else { "Select" },
                Some(Hit::SessionMultiSelect { pane }),
            );
            let display = self.nav[&(pane, kind)].display;
            let choices = [
                (NavDisplay::Tree, "Tree".into()),
                (NavDisplay::List, "List".into()),
            ];
            let (hits, _) = super::super::tab_strip::mini(frame, row, &choices, display, palette);
            for (rect, display) in hits {
                self.hit(
                    rect,
                    Hit::NavigatorDisplay {
                        pane,
                        kind,
                        display,
                    },
                );
            }
        }
        self.draw_navigator(frame, pane, kind, inset(area, 1));
    }

    fn draw_recents(
        &mut self,
        frame: &mut Frame<'_>,
        mut area: Rect,
        focused: bool,
        names: &TabLabels,
    ) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let capacity = usize::from(area.height);
        let start = (self.chrome.recent_index + 1).saturating_sub(capacity);
        for index in (start..self.chrome.recent.len()).take(capacity) {
            let id = self.chrome.recent[index];
            let Some(name) = names.get(&id) else {
                continue;
            };
            let row = inset(take_rows(&mut area, 1), 2);
            let label = name.text(row.width);
            let style = if focused && index == self.chrome.recent_index {
                palette.selected_style()
            } else {
                palette.text_style()
            };
            frame.render_widget(Paragraph::new(label).style(style), row);
            self.hit(row, Hit::Control(Control::FocusTab(id)));
        }
    }
}
