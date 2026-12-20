//! Presentation only. Review tiles borrow tabs from one group. The active tab
//! remains the sole keyboard owner; folding never rewrites the saved split tree.
use super::*;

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
    Review(Id),
    Slot(Id, ReviewSlot),
    FocusTab(Id),
    ZoomTab(Id),
    OpenTab(Id),
    Resize(Split, i16),
    Projects(Id),
    Recents(Id),
    Activity,
    Navigator(Navigator),
    Palette,
    Terminals,
    StartPicker,
    Explorer,
    Main,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Split {
    Layout(Id, Id),
    Sidebar,
    Documents,
    Terminal,
}

pub(super) struct Chrome {
    pub review: Option<Id>,
    pub breakout: Option<(Id, Id)>,
    pub zoom_return: Option<(Id, bool)>,
    pub recents: Option<Id>,
    pub recent: Vec<Id>,
    pub recent_index: usize,
    pub activity_visible: bool,
    sidebar: u16,
    documents: u16,
    terminal: u16,
}

impl Chrome {
    pub fn new(layout: &Workspace) -> Self {
        let groups = layout.groups();
        Self {
            review: (groups.len() == 1).then_some(groups[0]),
            breakout: None,
            zoom_return: None,
            recents: None,
            recent: Vec::new(),
            recent_index: 0,
            activity_visible: false,
            sidebar: 5100,
            documents: 5100,
            terminal: 7200,
        }
    }

    pub fn reconcile(&mut self, layout: &Workspace) {
        if self
            .review
            .is_some_and(|id| !matches!(layout.panes.get(&id), Some(Pane::Group { .. })))
        {
            self.review = None;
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
            Split::Sidebar => &mut self.sidebar,
            Split::Documents => &mut self.documents,
            Split::Terminal => &mut self.terminal,
            Split::Layout(..) => return,
        };
        *ratio = ratio.saturating_add_signed(delta).clamp(1000, 9000);
    }
}

fn inset(area: Rect, padding: u16) -> Rect {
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

fn caption(text: &str, width: u16) -> String {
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
                category.unwrap_or(if query.is_empty() {
                    PaletteCategory::Windows
                } else {
                    PaletteCategory::Actions
                }),
                "Review",
                "Agent, Diff and Tests · existing views",
                "Ctrl+K R",
                Control::Review(group),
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
                (
                    Split::Sidebar,
                    "Resize · grow Projects",
                    "Resize · shrink Projects",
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

    pub(super) fn reviewing(&self, group: Id) -> bool {
        self.chrome.review == Some(group)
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
    fn right_label(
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

    pub(super) fn draw_title(&mut self, frame: &mut Frame<'_>, area: Rect, folded: bool) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let muted = Style::default().fg(palette.muted);
        let mut row = inset(area, 2);
        if folded && row.width >= 26 {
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
        if row.width >= 46 {
            self.right_label(frame, &mut row, "Local workspace", None);
        }
        let project = self.project_name();
        let mut spans = vec![
            Span::styled("aw", palette.user_marker_style()),
            Span::styled("  /  ", muted),
            Span::styled(project, palette.text_style().add_modifier(Modifier::BOLD)),
        ];
        if !self.snapshot.branch.is_empty() {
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

    pub(super) fn draw_pane(&mut self, frame: &mut Frame<'_>, id: Id, area: Rect) {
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
                self.draw_sidebar(frame, id, kind, area);
            }
            Some(Pane::Group { tabs, active }) => {
                let mut body = area;
                let mut row = inset(take_rows(&mut body, 1), 1);
                let has_agent = self.review_tab(id, ReviewSlot::Agent).is_some();
                let review = self.reviewing(id);
                if !review {
                    self.zoom_button(frame, &mut row, Hit::MaximizePane(id));
                    if let Some(tab) = active.filter(|id| {
                        let tab = &self.layout.tabs[id];
                        !tab.pinned
                            && matches!(tab.target, Target::File { .. } | Target::Diff { .. })
                            && row.width >= 27
                    }) {
                        self.right_label(
                            frame,
                            &mut row,
                            "↗ Open",
                            Some(Hit::Control(Control::OpenTab(tab))),
                        );
                    }
                }
                if row.width >= 59 {
                    self.right_label(
                        frame,
                        &mut row,
                        "F1 palette",
                        Some(Hit::Control(Control::Palette)),
                    );
                }
                let mut labels = Vec::new();
                if has_agent {
                    labels.push((Control::Review(id), "Review".to_owned()));
                }
                for tab_id in tabs {
                    let tab = &self.layout.tabs[&tab_id];
                    let mut label = if matches!(tab.target, Target::Conversation) && review {
                        "Agent".to_owned()
                    } else {
                        self.tab_label(&tab.target, tab.pinned)
                    };
                    if self.tab_dirty(&tab.target) {
                        label.push(' ');
                        label.push_str(TAB_DIRTY_ICON);
                    }
                    labels.push((Control::FocusTab(tab_id), label));
                    if matches!(tab.target, Target::Conversation) {
                        labels.extend([
                            (Control::Navigator(Navigator::Files), "Files".into()),
                            (Control::Navigator(Navigator::Git), "Git".into()),
                            (Control::Terminals, "Build".into()),
                            (Control::Palette, "+".into()),
                        ]);
                    }
                }
                if !has_agent {
                    labels.push((Control::Palette, "+".into()));
                }
                let selected = if review {
                    Some(Control::Review(id))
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
                if review {
                    self.draw_review(frame, id, body);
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

    fn draw_review(&mut self, frame: &mut Frame<'_>, group: Id, area: Rect) {
        let expanded = !self.maximized && area.width >= 108 && area.height >= 26;
        if expanded {
            let (top, bottom) =
                self.split_area(area, Split::Terminal, self.chrome.terminal, (15, 6));
            let (left, right) =
                self.split_area(top, Split::Documents, self.chrome.documents, (46, 44));
            for (slot, rect) in ReviewSlot::ALL.into_iter().zip([left, right, bottom]) {
                self.draw_tile(frame, group, slot, rect, false);
            }
        } else if let Some(slot) = self
            .layout
            .active(group)
            .and_then(|tab| ReviewSlot::of(&tab.target))
        {
            self.draw_tile(frame, group, slot, area, !self.maximized);
        }
    }

    fn draw_tile(
        &mut self,
        frame: &mut Frame<'_>,
        group: Id,
        slot: ReviewSlot,
        mut area: Rect,
        folded: bool,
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
                "↗ Open",
                Some(Hit::Control(Control::OpenTab(id))),
            );
        }
        let title = match tab.map(|id| &self.layout.tabs[&id]) {
            Some(tab) if slot == ReviewSlot::Tests => self
                .tab_label(&tab.target, tab.pinned)
                .replacen("Terminal ", "Terminal · ", 1),
            Some(tab) if slot == ReviewSlot::Diff => self
                .tab_label(&tab.target, tab.pinned)
                .replacen("Diff: ", "Diff · ", 1),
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
                    "No terminal selected. Tests never run automatically.",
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

    fn link(&mut self, frame: &mut Frame<'_>, mut area: Rect, label: &str, control: Control) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        area.width = area.width.min(UnicodeWidthStr::width(label) as u16);
        frame.render_widget(
            Paragraph::new(label).style(Style::default().fg(palette.accent)),
            area,
        );
        self.hit(area, Hit::Control(control));
    }

    pub(super) fn paired_sidebar(&self, pane: Id, height: u16) -> bool {
        height >= 19 && !(self.maximized && self.layout.focused == pane)
    }

    fn draw_sidebar(&mut self, frame: &mut Frame<'_>, pane: Id, kind: Navigator, area: Rect) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let focused = self.layout.focused == pane;
        let paired = self.paired_sidebar(pane, area.height);
        let (mut upper, mut lower) = if paired {
            self.split_area(area, Split::Sidebar, self.chrome.sidebar, (9, 8))
        } else if kind == Navigator::Sessions {
            (area, Rect::default())
        } else {
            (Rect::default(), area)
        };
        let mut row = inset(take_rows(&mut upper, 1), 1);
        if !row.is_empty() {
            if !self.maximized || focused {
                self.zoom_button(frame, &mut row, Hit::MaximizePane(pane));
            }
            let projects = Control::Projects(pane);
            let recents = Control::Recents(pane);
            let labels = [(projects, "Projects".into()), (recents, "Recents".into())];
            let selection = if self.chrome.recents == Some(pane) {
                recents
            } else {
                projects
            };
            let (hits, _) = super::super::tab_strip::mini(frame, row, &labels, selection, palette);
            for (rect, target) in hits {
                self.hit(rect, Hit::Control(target));
            }
            if self.chrome.recents == Some(pane) {
                self.draw_recents(frame, upper, focused && kind == Navigator::Sessions);
            } else {
                if upper.height >= 10 {
                    let head = inset(take_rows(&mut upper, 1), 2);
                    frame.render_widget(
                        Paragraph::new(format!("▾ {}", self.project_name()))
                            .style(palette.text_style()),
                        head,
                    );
                    let branch = inset(take_rows(&mut upper, 1), 2);
                    frame.render_widget(
                        Paragraph::new(format!(
                            "  ◆ {}",
                            caption(&self.snapshot.branch, branch.width)
                        ))
                        .style(palette.tab_active_style()),
                        branch,
                    );
                    if let Some(agent) = self.review_tab(self.group(), ReviewSlot::Agent) {
                        self.hit(branch, Hit::Control(Control::FocusTab(agent)));
                    }
                    take_rows(&mut upper, 1);
                }
                let sessions = inset(take_rows(&mut upper, 1), 1);
                let color = if focused && kind == Navigator::Sessions {
                    palette.accent
                } else {
                    palette.foreground
                };
                frame.render_widget(
                    Paragraph::new("Sessions")
                        .style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
                    sessions,
                );
                self.hit(
                    sessions,
                    Hit::NavigatorKind {
                        pane,
                        kind: Navigator::Sessions,
                    },
                );
                self.draw_navigator(frame, pane, Navigator::Sessions, inset(upper, 1));
            }
        }
        if lower.is_empty() {
            return;
        }
        let mut row = inset(take_rows(&mut lower, 1), 1);
        if !paired {
            self.zoom_button(frame, &mut row, Hit::MaximizePane(pane));
        }
        let labels = [
            (Navigator::Sessions, "Activity".into()),
            (Navigator::Git, "Git".into()),
            (Navigator::Files, "Files".into()),
        ];
        let (hits, _) = super::super::tab_strip::mini(frame, row, &labels, kind, palette);
        for (rect, candidate) in hits {
            if candidate == Navigator::Sessions && kind == Navigator::Sessions {
                self.hit(rect, Hit::Control(Control::Activity));
            } else {
                self.hit(
                    rect,
                    Hit::NavigatorKind {
                        pane,
                        kind: candidate,
                    },
                );
            }
        }
        if kind == Navigator::Sessions {
            self.draw_activity(frame, inset(lower, 2));
        } else {
            self.draw_navigator(frame, pane, kind, inset(lower, 1));
        }
    }

    fn draw_recents(&mut self, frame: &mut Frame<'_>, mut area: Rect, focused: bool) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let capacity = usize::from(area.height);
        let start = (self.chrome.recent_index + 1).saturating_sub(capacity);
        for index in (start..self.chrome.recent.len()).take(capacity) {
            let id = self.chrome.recent[index];
            let Some(tab) = self.layout.tabs.get(&id) else {
                continue;
            };
            let row = inset(take_rows(&mut area, 1), 2);
            let label = caption(&self.tab_label(&tab.target, tab.pinned), row.width);
            let style = if focused && index == self.chrome.recent_index {
                palette.selected_style()
            } else {
                palette.text_style()
            };
            frame.render_widget(Paragraph::new(label).style(style), row);
            self.hit(row, Hit::Control(Control::FocusTab(id)));
        }
    }

    fn draw_activity(&mut self, frame: &mut Frame<'_>, mut area: Rect) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        self.hit(area, Hit::Control(Control::Activity));
        if area.height >= 8 {
            take_rows(&mut area, 1);
        }
        let (state, color) = if self.snapshot.needs_inspection {
            ("! Inspect", palette.warning)
        } else if self.snapshot.busy {
            ("● Working", palette.accent)
        } else if self.snapshot.state_pending {
            ("Saving", palette.warning)
        } else {
            ("Ready", palette.muted)
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Now   ", palette.text_style().add_modifier(Modifier::BOLD)),
                Span::styled(state, Style::default().fg(color)),
            ])),
            take_rows(&mut area, 1),
        );
        let active = self
            .snapshot
            .session_title
            .as_deref()
            .unwrap_or(&self.snapshot.branch);
        frame.render_widget(
            Paragraph::new(format!("◆ {}", caption(active, area.width)))
                .style(palette.text_style()),
            take_rows(&mut area, 1),
        );
        let used = self.draw_agent_sidecar(frame, area);
        take_rows(&mut area, used);
        if area.height >= 4 {
            take_rows(&mut area, 1);
        }
        let len = self.snapshot.activity.len();
        for event in self
            .snapshot
            .activity
            .iter()
            .skip(len.saturating_sub(usize::from(area.height)))
        {
            let row = take_rows(&mut area, 1);
            frame.render_widget(
                Paragraph::new(caption(event, row.width)).style(Style::default().fg(palette.muted)),
                row,
            );
        }
    }
}
