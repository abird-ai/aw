//! Git view origins bind human navigation to exact repositories, never Agent roots.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Browse {
    Open,
    Branch,
    Head,
    HeadFile,
    OtherDiff,
    Latest,
    Back,
}

impl Ui {
    pub(super) fn browse_git(&mut self, pane: Id, action: Browse) -> bool {
        if !matches!(
            self.layout.panes.get(&pane),
            Some(Pane::Navigator {
                kind: Navigator::Git
            })
        ) {
            return false;
        }
        let result = match action {
            Browse::Open => self.git.open(pane).map(|_| true),
            Browse::Branch => self.git.peek(pane, false).map(|_| true),
            Browse::Head => self.git.peek(pane, true).map(|_| true),
            Browse::HeadFile => self.git.peek_head_file(pane).map(|_| true),
            Browse::OtherDiff => self.git.open_other_diff(pane).map(|_| true),
            Browse::Latest => self.git.latest(pane).map(|_| true),
            Browse::Back => self.git.back(pane),
        };
        match result {
            Ok(false) => return false,
            Ok(true) => {
                // Git admits one pending read per pane. Bind its destination as
                // well as its source: an unpinned preview can even reuse a tab ID.
                if matches!(action, Browse::Open | Browse::OtherDiff)
                    && self.git.panes[&pane].pending.is_some()
                {
                    if let Some(group) = self.container_group(pane) {
                        self.git_previews
                            .insert(pane, (group, self.layout.active(group).cloned()));
                    }
                }
                self.notice.clear();
                self.clear_git_controls(pane);
            }
            Err(error) => self.notice = error,
        }
        true
    }

    // Row indices and an active filter refer to the page that painted them.
    pub(super) fn clear_git_controls(&mut self, pane: Id) {
        if matches!(self.search.as_ref().map(|s| &s.target),
            Some(SearchTarget::Navigator { pane: id, kind: Navigator::Git }) if *id == pane)
        {
            self.search = None;
        }
        self.hit_regions.retain(|r| {
            !matches!(r.hit,
            Hit::NavigatorRow { pane: id, kind: Navigator::Git, .. }
                | Hit::Control(Control::GitBrowse(id, _) | Control::GitChange { pane: id, .. })
                | Hit::GitDisplay { pane: id, .. }
                | Hit::GitMode { pane: id, .. } if id == pane)
        });
    }

    // The inventory ordinal survives filtering and folding; the visible row does not.
    pub(super) fn git_change_current(&self, pane: Id, revision: u64, index: usize) -> bool {
        let Some(nav) = self.git.panes.get(&pane) else {
            return false;
        };
        if self.git.revision != revision || nav.pending.is_some() {
            return false;
        }
        let Some(change) = nav.status.as_ref().and_then(|s| s.changes.get(index)) else {
            return false;
        };
        matches!(nav.rows().get(nav.selected).map(|r| &r.item),
            Some(git::Item::Change(current)) if current == change)
    }

    // Keep row hit geometry stable when the cursor moves onto a paired change.
    pub(super) fn draw_change_links(
        &mut self,
        frame: &mut Frame<'_>,
        pane: Id,
        area: &mut Rect,
        selected: Option<&git::Row>,
    ) {
        let nav = &self.git.panes[&pane];
        let Some(status) = &nav.status else { return };
        if status.changes.is_empty() || area.height < 3 {
            return;
        }
        let mut row = chrome::take_rows(area, 1);
        let change = match selected.map(|r| &r.item) {
            Some(git::Item::Change(c)) if nav.pending.is_none() => Some(c),
            _ => None,
        };
        let links = change.map(|c| nav.change_links(c)).unwrap_or_default();
        let head = links.head.is_some() && self.git.can_peek(pane);
        let other = links.other.map(|change| change.group);
        let index = change.and_then(|c| status.changes.iter().position(|row| row == c));
        let revision = self.git.revision;
        let hit = |action| {
            Some(Hit::Control(Control::GitChange {
                pane,
                action,
                revision,
                index: index?,
            }))
        };
        if let Some(group) = other {
            let label = match group {
                _ if head && row.width < 18 => "o Other",
                aw_git::ChangeGroup::Staged => "o Staged",
                _ => "o Unstaged",
            };
            self.right_label(frame, &mut row, label, hit(Browse::OtherDiff));
        }
        if head {
            self.right_label(frame, &mut row, "H HEAD", hit(Browse::HeadFile));
        }
        if let Some(branch) = self.git.panes[&pane]
            .status
            .as_ref()
            .and_then(|s| s.branch.as_deref())
            .filter(|_| row.width >= 6)
        {
            let palette = crate::tui::theme::palette_for(&self.ui_config);
            frame.render_widget(
                Paragraph::new(chrome::caption(branch, row.width))
                    .style(Style::default().fg(palette.branch)),
                row,
            );
        }
    }

    pub(super) fn git_source_open(&self, pane: Id) -> bool {
        self.git
            .panes
            .get(&pane)
            .and_then(git::Nav::peek_info)
            .is_some_and(|peek| peek.text.is_some())
    }

    // Keep committed bytes entirely inside the navigator. No File target,
    // editable Review, durable view or automatic prompt attachment.
    pub(super) fn draw_git_peek(
        &mut self,
        frame: &mut Frame<'_>,
        pane: Id,
        area: &mut Rect,
    ) -> bool {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let Some(nav) = self.git.panes.get_mut(&pane) else {
            return false;
        };
        let Some(info) = nav.peek_info() else {
            return false;
        };
        let reference = info
            .reference
            .strip_prefix("refs/heads/")
            .unwrap_or(info.reference);
        let heading = format!(
            "{:.12} · {}",
            info.commit,
            aw_git::escape_bytes(reference.as_bytes())
        );
        let width = area.width;
        frame.render_widget(
            Paragraph::new(chrome::caption(&heading, width))
                .style(Style::default().fg(palette.accent)),
            chrome::take_rows(area, 1),
        );
        frame.render_widget(
            Paragraph::new(chrome::caption(info.path, width)),
            chrome::take_rows(area, 1),
        );
        let latest = info.tip != git::Tip::Pinned;
        let incomplete = info.incomplete;
        let source = info.text.is_some();
        let mut actions = chrome::take_rows(area, 1);
        let extra = if latest && width < 18 {
            chrome::take_rows(area, 1)
        } else {
            Rect::default()
        };
        if latest || incomplete {
            let warning = match (info.tip, incomplete) {
                (git::Tip::Moved, true) => "Moved · partial list",
                (git::Tip::Moved, _) => "Ref moved · pinned",
                (git::Tip::Unavailable, true) => "No tip · partial list",
                (git::Tip::Unavailable, _) => "Tip unavailable",
                (git::Tip::Pinned, _) => "Partial listing",
            };
            frame.render_widget(
                Paragraph::new(warning).style(Style::default().fg(palette.warning)),
                chrome::take_rows(area, 1),
            );
        }
        if let Some(text) = info.text {
            let status = chrome::take_rows(area, 1);
            let total = text.len();
            let mut view = Viewport::default();
            view.configure(total, area.height.into(), false);
            view.scroll(nav.selected.min(total) as isize);
            let start = view.offset();
            let offset = nav.source_column;
            let hint = if nav.pending.is_some() {
                "Working…".into()
            } else if !nav.notice.is_empty() {
                chrome::caption(&nav.notice, width)
            } else if total == 0 {
                "Empty file".into()
            } else {
                format!("{} / {}  ←→ +{}", start + 1, total, offset)
            };
            frame.render_widget(
                Paragraph::new(hint).style(Style::default().fg(palette.muted)),
                status,
            );
            let end = offset.saturating_add(width.into());
            let visible = text
                .lines_from(start)
                .take(area.height.into())
                .map(|line| {
                    // Each projected character occupies at least one cell.
                    let limit = line.char_indices().nth(end).map_or(line.len(), |(i, _)| i);
                    let safe = aw_editor::display(&line[..limit]);
                    Line::from(cell_slice(&safe, offset, end).1)
                })
                .collect::<Vec<_>>();
            frame.render_widget(Paragraph::new(visible), *area);
            nav.selected = start;
            self.hit(*area, Hit::Pane(pane));
        }
        self.link(
            frame,
            actions,
            "Esc Back",
            Control::GitBrowse(pane, Browse::Back),
        );
        if latest {
            actions.x = actions.x.saturating_add(10);
            actions.width = actions.width.saturating_sub(10);
            if actions.width < 8 {
                actions = extra;
            }
            self.link(
                frame,
                actions,
                "V Latest",
                Control::GitBrowse(pane, Browse::Latest),
            );
        }
        source
    }
}

/// Captured on the UI thread, admitted on the executor immediately before spawn.
pub(super) struct TerminalRoot {
    pub path: PathBuf,
    access: Option<git::Access>,
}
impl TerminalRoot {
    pub(super) fn launch(
        self,
        pool: terminals::Pool,
        shell: terminals::Shell,
        owner: String,
    ) -> std::result::Result<String, String> {
        if let Some(access) = self.access {
            access.validate_binding().map_err(|error| format!("Git repository changed or unavailable; reconnect before starting a terminal: {error}"))?;
        }
        pool.launch_shell(self.path, shell, owner)
            .map_err(|error| error.to_string())
    }
}

// Positions are display rows of typed hunks in one retained Review. Scroll
// offsets alone cannot distinguish two hunks visible in the same viewport.
pub(super) const REVIEW_HEADER_ROWS: usize = 2;

#[derive(Default)]
pub(super) struct Hunks {
    starts: Vec<usize>,
    selected: Option<usize>,
    added: usize,
    removed: usize,
    truncated: bool,
}

impl Hunks {
    fn new(review: git::ReviewDisplay<'_>) -> Self {
        let mut hunks = Self {
            truncated: review.truncated_display,
            ..Self::default()
        };
        for (index, line) in review.lines.iter().enumerate() {
            match line.kind {
                aw_git::LineKind::Hunk => hunks.starts.push(index + REVIEW_HEADER_ROWS),
                aw_git::LineKind::Added => hunks.added += 1,
                aw_git::LineKind::Removed => hunks.removed += 1,
                _ => {}
            }
        }
        hunks
    }

    fn step(&mut self, forward: bool, top: usize, height: usize) -> Option<usize> {
        let len = self.starts.len();
        if len == 0 {
            return None;
        }
        let visible = top..top.saturating_add(height);
        let index = match self.selected.filter(|&i| visible.contains(&self.starts[i])) {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None if forward => self.starts.partition_point(|&row| row < top) % len,
            None => (self.starts.partition_point(|&row| row < top) + len - 1) % len,
        };
        self.selected = Some(index);
        Some(self.starts[index])
    }
}

impl Ui {
    fn review_hunks(&mut self, tab: Id) -> Option<&mut Hunks> {
        let Target::Diff { review } = &self.layout.tabs.get(&tab)?.target else {
            return None;
        };
        let entry = self.git.reviews.get(review)?;
        Some(
            self.hunks
                .entry(tab)
                .or_insert_with(|| Hunks::new(entry.display())),
        )
    }

    pub(super) fn step_hunk(&mut self, forward: bool) -> bool {
        let Some(active) = self.layout.active(self.layout.focused).cloned() else {
            return false;
        };
        let tab = active.id;
        let top = self.scroll.get(&tab).map_or(0, Viewport::offset);
        let height = self
            .selectable_views
            .get(&tab)
            .map_or(1, |view| usize::from(view.area.height));
        let Some(row) = self
            .review_hunks(tab)
            .and_then(|hunks| hunks.step(forward, top, height))
        else {
            self.notice = "No text hunks in the focused Review".into();
            return false;
        };
        self.horizontal.remove(&tab);
        // Leave room for the edit after the hunk's leading context.
        let viewport = self.configure_active_viewport(tab, &active.target);
        viewport.home();
        viewport.scroll(row as isize);
        self.notice.clear();
        true
    }

    pub(super) fn hunk_bar(
        &mut self,
        frame: &mut Frame<'_>,
        tab: Id,
        area: &mut Rect,
    ) -> Option<usize> {
        let hunks = self.review_hunks(tab)?;
        let selected = hunks.selected.map(|i| hunks.starts[i]);
        if area.height < 4 || area.width < 16 {
            return selected;
        }
        let mut bar = chrome::take_rows(area, 1);
        let count = hunks.starts.len();
        let position = match hunks.selected {
            Some(index) => format!("Hunk {}/{count}", index + 1),
            None if count == 1 => "1 hunk".into(),
            None if count == 0 => "No text hunks".into(),
            None => format!("{count} hunks"),
        };
        let partial = if hunks.truncated { "Partial · " } else { "" };
        let summary = format!("{partial}{position}  +{} −{}", hunks.added, hunks.removed);
        let generation = self.layout_generation;
        let hit = |verb| {
            Some(Hit::Review {
                tab,
                verb,
                generation,
            })
        };
        let reviewed = self
            .git_tab_bindings
            .get(&tab)
            .is_some_and(|(id, _)| self.git.reviewed.contains(id));
        if bar.width >= 38 {
            let mark = if reviewed {
                "r ✓ Reviewed"
            } else {
                "r □ Reviewed"
            };
            self.right_label(frame, &mut bar, mark, hit("reviewed"));
        }
        if count > 0 {
            let full = bar.width >= 36;
            self.right_label(
                frame,
                &mut bar,
                if full { "] Next" } else { "]" },
                hit("hunk-next"),
            );
            self.right_label(
                frame,
                &mut bar,
                if full { "[ Prev" } else { "[" },
                hit("hunk-prev"),
            );
        }
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        frame.render_widget(
            Paragraph::new(summary).style(Style::default().fg(palette.muted)),
            bar,
        );
        selected
    }

    pub(super) fn owned_navigator(&self) -> Option<Id> {
        let container = self
            .layout
            .container_for(self.layout.focused)
            .and_then(|id| self.layout.container(id))?;
        let target = self
            .layout
            .active(self.layout.focused)
            .map(|tab| &tab.target);
        let preferred = match target {
            Some(Target::File { scope_id, .. }) => container
                .navigators
                .iter()
                .find(|pane| self.layout.files_scope_for(**pane) == Some(scope_id)),
            Some(Target::Diff { review }) => self.git.review_access(review).and_then(|access| {
                container
                    .navigators
                    .iter()
                    .find(|pane| self.layout.git_context_for(**pane) == Some(access.context_id()))
            }),
            _ => None,
        };
        preferred.or_else(|| container.navigators.first()).copied()
    }

    fn git_origin(&self, pane: Id) -> git::Origin {
        git::Origin {
            container: self.layout.container_for(pane),
            pane,
            lifetime: self.git_epoch,
        }
    }

    fn git_origin_current(&self, origin: git::Origin) -> bool {
        self.git_epoch != u64::MAX
            && origin == self.git_origin(origin.pane)
            && self.layout.panes.contains_key(&origin.pane)
    }

    pub(super) fn git_context_label(&self, context: &GitContextId) -> String {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Some(label) = self.git.fresh_remote_label(context) {
            return aw_workspace::editor::display(&label);
        }
        if git::remote_id(&context.0) {
            return "Remote Git".into();
        }
        self.git
            .contexts
            .label(context)
            .map(|path| {
                let root = aw_workspace::editor::display(&path.display().to_string());
                path.file_name()
                    .map(|name| {
                        format!(
                            "{} · {root}",
                            aw_workspace::editor::display(&name.to_string_lossy())
                        )
                    })
                    .unwrap_or(root)
            })
            .unwrap_or_else(|| {
                self.layout
                    .git_labels
                    .get(context)
                    .map(|label| format!("{} [unavailable]", aw_workspace::editor::display(label)))
                    .unwrap_or_else(|| "unavailable repository".into())
            })
    }

    pub(super) fn reconcile_git_views(&mut self) {
        let bindings = self
            .layout
            .panes
            .keys()
            .copied()
            .filter_map(|pane| {
                Some((
                    self.layout.container_for(pane)?,
                    pane,
                    self.layout.git_context_for(pane)?.clone(),
                ))
            })
            .collect::<Vec<_>>();
        if bindings != self.git_bindings {
            self.git.bindings_changed();
            self.git_bindings = bindings;
        }
        let reviews = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| match &tab.target {
                Target::Diff { review } => Some(review.clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let retained = self
            .layout
            .containers
            .values()
            .flat_map(|container| container.git_contexts.values().cloned())
            .collect::<BTreeSet<_>>();
        if self.git_epoch == u64::MAX {
            self.git
                .sync(self.git_epoch, &[], &BTreeSet::new(), &retained);
            self.notice = "Git request lifetime exhausted; restart the workspace.".into();
        } else {
            self.git
                .sync(self.git_epoch, &self.git_bindings, &reviews, &retained);
        }
        self.git_previews.retain(|pane, _| {
            self.git
                .panes
                .get(pane)
                .is_some_and(|nav| nav.pending.is_some())
        });
        let bindings = self
            .layout
            .tabs
            .iter()
            .filter_map(|(id, tab)| match &tab.target {
                Target::Diff { review } => Some((
                    *id,
                    (
                        review.clone(),
                        self.layout
                            .group_for(*id)
                            .and_then(|group| self.layout.container_for(group)),
                    ),
                )),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        let changed = bindings
            .iter()
            .filter_map(|(tab, binding)| {
                let old = self.git_tab_bindings.get(tab);
                let resource_changed = old.is_some_and(|old| old.0 != binding.0)
                    || self.git.review_access(&binding.0).is_none();
                let owner_changed = old.is_some_and(|old| old.1 != binding.1);
                (resource_changed || owner_changed).then_some((
                    *tab,
                    binding.0.clone(),
                    resource_changed,
                ))
            })
            .collect::<Vec<_>>();
        for (tab, review, resource_changed) in changed {
            if resource_changed {
                if git::remote_id(&review) {
                    self.forget_find(tab);
                }
                self.discard_git_derived(tab);
            } else if self.find_cancel.contains_key(&tab) {
                if let Some(find) = self.find.get(&tab).cloned() {
                    self.schedule_find(tab, Target::Diff { review }, find.query, find.committed);
                }
            }
        }
        self.git
            .reviewed
            .retain(|id| self.git.reviews.contains_key(id));
        self.hunks.retain(|tab, _| bindings.contains_key(tab));
        self.git_tab_bindings = bindings;
        self.diff_highlights
            .retain(|id, _| self.git.review_access(id).is_some());
        for context in retained {
            if !git::remote_id(&context.0) && self.git.contexts.access(&context).is_none() {
                continue;
            }
            let mut label = if git::remote_id(&context.0) {
                "Remote Git".into()
            } else {
                self.git_context_label(&context)
            };
            if label.len() > aw_workspace::MAX_GIT_LABEL_BYTES {
                let mut end = aw_workspace::MAX_GIT_LABEL_BYTES - '…'.len_utf8();
                while !label.is_char_boundary(end) {
                    end -= 1;
                }
                label.truncate(end);
                label.push('…');
            }
            if self.layout.git_labels.get(&context) != Some(&label) {
                match self.layout.apply(Action::SetGitLabel {
                    context_id: context,
                    label,
                }) {
                    Ok(()) => self.layout_generation = self.layout_generation.wrapping_add(1),
                    Err(error) => self.notice = error.to_string(),
                }
            }
        }
    }

    fn discard_git_derived(&mut self, tab: Id) {
        self.hunks.remove(&tab);
        if let Some(cancel) = self.find_cancel.remove(&tab) {
            cancel.store(true, Ordering::Release);
        }
        self.find_generation.remove(&tab);
        if let Some(find) = self.find.get_mut(&tab) {
            find.matches.clear();
            find.selected = 0;
        }
        self.discard_selection(tab);
        self.rendered.remove(&tab);
    }

    pub(super) fn reset_git_lifetime(&mut self) {
        self.document_return = None;
        self.git_epoch = self.git_epoch.saturating_add(1);
        self.diff_highlights.clear();
        let tabs = self
            .layout
            .tabs
            .values()
            .filter_map(|tab| matches!(tab.target, Target::Diff { .. }).then_some(tab.id))
            .collect::<Vec<_>>();
        for tab in tabs {
            self.discard_git_derived(tab);
        }
    }

    pub(super) fn terminal_root(&self, use_git: bool) -> std::result::Result<TerminalRoot, String> {
        let session = || TerminalRoot {
            path: self.snapshot.working_directory.clone(),
            access: None,
        };
        if self.layout.active(self.layout.focused).is_some_and(|tab| {
            matches!(
                tab.target,
                Target::AgentView {
                    remote: Some(_),
                    ..
                }
            )
        }) {
            return Err(
                "Remote Agent view is read-only; focus a Local view before starting a terminal."
                    .into(),
            );
        }
        if super::super::files::remote_scope(&self.current_file_scope()) {
            return Err(
                "Remote Files is read-only; focus a Local view before starting a terminal.".into(),
            );
        }
        if let Some(context) = self.layout.git_context_for(self.layout.focused) {
            if git::remote_id(&context.0) {
                return Err(
                    "Remote Git is read-only; focus a Local view before starting a terminal."
                        .into(),
                );
            }
            if !use_git {
                return Ok(session());
            }
            let access = self.git.contexts.access(context).ok_or_else(|| {
                "Git repository unavailable. Reconnect it before starting a terminal.".to_string()
            })?;
            let path = self
                .git
                .contexts
                .label(context)
                .ok_or_else(|| {
                    "Git repository unavailable. Reconnect it before starting a terminal."
                        .to_string()
                })?
                .to_owned();
            return Ok(TerminalRoot {
                path,
                access: Some(access),
            });
        }
        if let Some(Target::Diff { review }) = self
            .layout
            .active(self.layout.focused)
            .map(|tab| &tab.target)
        {
            if git::remote_id(review) {
                return Err(
                    "Remote Review is read-only; focus a Local view before starting a terminal."
                        .into(),
                );
            }
            if !use_git {
                return Ok(session());
            }
            let access = self.git.review_access(review).ok_or_else(|| {
                "Git review unavailable. Reopen it before starting a terminal.".to_string()
            })?;
            let path = access
                .local_repo()
                .ok_or(
                    "Remote Review is read-only; focus a Local view before starting a terminal.",
                )?
                .root()
                .to_owned();
            return Ok(TerminalRoot {
                path,
                access: Some(access),
            });
        }
        Ok(session())
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn authorize_remote_git(&mut self, id: &str) -> bool {
        let Some(selection) = self
            .remote_catalog
            .as_ref()
            .and_then(|catalog| catalog.select(id, crate::workspace::remote::Family::Git))
        else {
            self.notice = "Select an admitted remote Git target from the palette.".into();
            return false;
        };
        if self.git_epoch == u64::MAX {
            self.notice = "Git request lifetime exhausted.".into();
            return false;
        }
        match self
            .git
            .open_remote(self.git_origin(self.layout.focused), selection)
        {
            Ok(()) => {
                self.notice = "Opening read-only remote Git…".into();
                true
            }
            Err(error) => {
                self.notice = error;
                false
            }
        }
    }
    pub(super) fn authorize_git(&mut self, path: &str, reconnect: bool) -> bool {
        if path.is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
            self.notice = if reconnect {
                "git-reconnect REPOSITORY_PATH"
            } else {
                "git-open REPOSITORY_PATH"
            }
            .into();
            return false;
        }
        if self.git_epoch == u64::MAX {
            self.notice = "Git request lifetime exhausted.".into();
            return false;
        }
        let origin = self.git_origin(self.layout.focused);
        let context = if reconnect {
            let Some(context) = self.layout.git_context_for(origin.pane).cloned() else {
                self.notice = "Focus a Git navigator before reconnecting its repository.".into();
                return false;
            };
            Some(context)
        } else {
            None
        };
        let path = PathBuf::from(path);
        let path = if path.is_absolute() {
            path
        } else {
            self.root.join(path)
        };
        match self.git.open_root(origin, path, context) {
            Ok(()) => {
                self.notice = "Opening Git repository…".into();
                true
            }
            Err(error) => {
                self.notice = error;
                false
            }
        }
    }

    pub(super) fn git_response(&mut self, reply: git::Reply) {
        // A refresh may arrive after its previous cache aged out between UI ticks.
        #[cfg(all(feature = "net", feature = "surfaces"))]
        self.expire_remote_documents();
        let pane = reply.origin.pane;
        let revision = self.git.revision;
        let peeking = self
            .git
            .panes
            .get(&pane)
            .is_some_and(|nav| nav.peek_pending() || nav.peek_info().is_some());
        let Some(event) = self.git.response(reply) else {
            if peeking && revision != self.git.revision {
                self.clear_git_controls(pane);
            }
            // Lazy launch discovery updates inventory without opening a document.
            self.reconcile_git_views();
            return;
        };
        match event {
            git::Event::Opened { origin, result } => {
                if !self.git_origin_current(origin) {
                    return;
                }
                let grant = match result {
                    Ok(grant) => grant,
                    Err(error) => {
                        self.notice = error;
                        return;
                    }
                };
                let context = match self.git.contexts.install(grant) {
                    Ok(context) => context,
                    Err(error) => {
                        self.notice = error;
                        return;
                    }
                };
                let focused = self.layout.focused;
                let input = self.input;
                match self.layout.apply(Action::AddGit {
                    beside: origin.pane,
                    side: Side::Right,
                    context_id: context.clone(),
                }) {
                    Ok(()) => {
                        self.layout_generation = self.layout_generation.wrapping_add(1);
                        self.reconcile_layout_state();
                        if focused != origin.pane && self.layout.panes.contains_key(&focused) {
                            self.apply(Action::Focus(focused));
                            self.input = input;
                        } else {
                            self.input = false;
                        }
                        self.notice =
                            "Git repository opened; Agent and Files folders unchanged.".into();
                    }
                    Err(error) => {
                        self.git.contexts.close(&context);
                        self.notice = error.to_string();
                    }
                }
            }
            git::Event::Reconnected {
                origin,
                context_id,
                result,
            } => {
                if !self.git_origin_current(origin)
                    || self.layout.git_context_for(origin.pane) != Some(&context_id)
                {
                    return;
                }
                match result.and_then(|grant| self.git.contexts.rebind(&context_id, grant)) {
                    Ok(()) => {
                        self.reset_git_lifetime();
                        self.reconcile_layout_state();
                        self.notice =
                            "Git repository reconnected; Agent and Files folders unchanged.".into();
                    }
                    Err(error) => self.notice = error,
                }
            }
            git::Event::Selected { origin, result } => {
                if !self.git_origin_current(origin)
                    || self.layout.git_context_for(origin.pane).is_none()
                {
                    return;
                }
                let grant = match result {
                    Ok(grant) => grant,
                    Err(error) => {
                        self.notice = error;
                        return;
                    }
                };
                let context = match self.git.contexts.install(grant) {
                    Ok(context) => context,
                    Err(error) => {
                        self.notice = error;
                        return;
                    }
                };
                match self.layout.apply(Action::SetGitContext {
                    navigator: origin.pane,
                    context_id: context.clone(),
                }) {
                    Ok(()) => {
                        self.layout_generation = self.layout_generation.wrapping_add(1);
                        self.reconcile_layout_state();
                        self.notice = "Git worktree selected; existing diffs, Agent and Files folders unchanged.".into();
                    }
                    Err(error) => {
                        self.git.contexts.close(&context);
                        self.notice = error.to_string();
                    }
                }
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            git::Event::ReviewChecked { review, result } => {
                self.reconcile_git_views();
                if self.review_id().as_deref() == Some(&review) {
                    self.notice = match result {
                        Ok(()) => "Exact remote Review verified; snapshot unchanged.".into(),
                        Err(error) => error,
                    };
                }
            }
            git::Event::ReviewReady {
                origin,
                context_id,
                access,
                review,
            } => {
                if !self.git_origin_current(origin)
                    || self.layout.git_context_for(origin.pane) != Some(&context_id)
                    || !self
                        .git
                        .contexts
                        .access(&context_id)
                        .is_some_and(|current| current.same_binding(&access))
                {
                    return;
                }
                let Some((group, active)) = self.git_previews.remove(&origin.pane) else {
                    self.reconcile_git_views();
                    return;
                };
                let focused = self.layout.focused;
                // Restoring pane focus would still replace the user's active tab.
                if self.container_group(origin.pane) != Some(group)
                    || self.layout.active(group) != active.as_ref()
                    || (focused == group
                        && (self.input
                            || matches!(
                                active.as_ref().map(|t| &t.target),
                                Some(Target::Conversation)
                            )))
                {
                    self.reconcile_git_views();
                    return;
                }
                let open = Action::Open {
                    group,
                    target: Target::Diff {
                        review: review.clone(),
                    },
                    pinned: false,
                };
                let follow = focused == origin.pane
                    && !self.maximized
                    && self.pane_visible(focused)
                    && !self.pane_visible(group)
                    && self.git.selection_matches(focused, &review);
                if follow || focused == group {
                    self.apply(open);
                } else {
                    // Publish only the final focus. A background preview must not
                    // interrupt the composer, zoom or Back in another container.
                    if let Err(error) = self.layout.apply(open) {
                        self.notice = error.to_string();
                        return;
                    }
                    self.layout.focused = focused; // Open retains every pane.
                    self.layout_generation = self.layout_generation.wrapping_add(1);
                    self.reconcile_layout_state();
                }
                self.schedule_diff_highlight(&review);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use std::process::Command as Process;

    struct Repo {
        base: PathBuf,
        a: PathBuf,
        b: PathBuf,
        git: PathBuf,
    }
    impl Repo {
        fn new() -> Self {
            let base = std::env::temp_dir().join(format!(
                "aw-native-git-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&base).unwrap();
            let repo = Self {
                a: base.join("checkout alpha雪"),
                b: base.join("checkout betaλ"),
                base,
                git: git::fixture_git(),
            };
            std::fs::create_dir(&repo.a).unwrap();
            repo.run(&repo.a, &["init", "-b", "main"]);
            std::fs::create_dir(repo.a.join("src")).unwrap();
            std::fs::write(
                repo.a.join("src/lib.rs"),
                (0..120)
                    .map(|row| format!("// BASE {row}\n"))
                    .collect::<String>(),
            )
            .unwrap();
            repo.run(&repo.a, &["add", "src/lib.rs"]);
            repo.run(&repo.a, &["commit", "-m", "fixture"]);
            repo.run(
                &repo.a,
                &["worktree", "add", "-b", "other", repo.b.to_str().unwrap()],
            );
            for (root, prefix) in [(&repo.a, "ALPHA雪"), (&repo.b, "BETAλ")] {
                std::fs::write(
                    root.join("src/lib.rs"),
                    (0..120)
                        .map(|row| format!("// {prefix} {row}\n"))
                        .collect::<String>(),
                )
                .unwrap();
            }
            repo
        }
        fn run(&self, root: &std::path::Path, args: &[&str]) -> String {
            let output = Process::new(&self.git)
                .current_dir(root)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_COMMON_DIR")
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Git {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        }
    }
    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn fixture(repo: &Repo) -> Ui {
        let mut snapshot = super::super::render_tests::projection();
        snapshot.root = repo.a.display().to_string();
        snapshot.agent_root = Some(repo.a.clone());
        snapshot.working_directory = repo.a.clone();
        let mut ui = Ui::new(
            Workspace::default(),
            "draft 界 keep caret".into(),
            None,
            repo.a.clone(),
            snapshot,
            aw::config::UiConfig::default(),
        )
        .unwrap();
        ui.draft.left();
        ui.set_navigator(Navigator::Git);
        settle(&mut ui);
        ui
    }
    fn next(ui: &mut Ui) -> git::Reply {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(8), ui.git.next())
                    .await
                    .unwrap()
                    .unwrap()
            })
    }
    fn settle(ui: &mut Ui) {
        while ui.git.panes.values().any(|nav| nav.pending.is_some()) {
            let reply = next(ui);
            ui.git_response(reply);
        }
    }
    fn open_other(ui: &mut Ui, repo: &Repo) -> Id {
        assert!(ui.authorize_git(repo.b.to_str().unwrap(), false));
        let reply = next(ui);
        ui.git_response(reply);
        let pane = ui.layout.focused;
        ui.git.ensure(pane);
        settle(ui);
        pane
    }
    fn request_review(ui: &mut Ui, pane: Id) {
        if !ui.git.panes[&pane].loaded {
            ui.git.ensure(pane);
            while ui.git.panes[&pane].pending.is_some() {
                let reply = next(ui);
                ui.git_response(reply);
            }
        }
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        nav.selected = nav
            .rows()
            .iter()
            .position(|row| matches!(row.item, git::Item::Change(_)))
            .unwrap();
        ui.browse_git(pane, Browse::Open);
    }
    fn review_tab(ui: &Ui, group: Id) -> (Id, String) {
        let tab = ui.layout.active(group).unwrap();
        let Target::Diff { review } = &tab.target else {
            panic!("expected Diff")
        };
        (tab.id, review.clone())
    }
    fn draw(ui: &mut Ui) -> String {
        let mut terminal = Terminal::new(TestBackend::new(240, 48)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn next_hunk_advances_even_when_both_headers_fit_without_scrolling() {
        let repo = Repo::new();
        let path = repo.a.join("src/lib.rs");
        let contents = (0..120)
            .map(|row| {
                if matches!(row, 12 | 103) {
                    format!("// EDIT {row}\n")
                } else {
                    format!("// BASE {row}\n")
                }
            })
            .collect::<String>();
        std::fs::write(&path, contents).unwrap();
        let mut ui = fixture(&repo);
        let pane = ui.layout.focused;
        let group = ui.group();
        request_review(&mut ui, pane);
        settle(&mut ui);
        let (tab, review) = review_tab(&ui, group);
        ui.apply(Action::Focus(group));
        assert!(draw(&mut ui).contains("2 hunks  +2 −2"));
        std::fs::write(path, "unrelated replacement\n").unwrap();
        for (forward, expected) in [(true, 1), (true, 2), (true, 1), (false, 2)] {
            assert!(ui.step_hunk(forward));
            assert!(draw(&mut ui).contains(&format!("Hunk {expected}/2")));
            assert_eq!(ui.scroll[&tab].offset(), 0);
        }
        assert_eq!(review_tab(&ui, group).1, review);
        assert_eq!(ui.draft.text(), "draft 界 keep caret");
        ui.apply(Action::CloseTab { group, tab });
        assert!(!ui.hunks.contains_key(&tab));
    }

    #[test]
    fn folded_git_only_follows_the_row_that_requested_the_review() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let pane = ui.layout.focused;
        let group = ui.group();
        let mut terminal = Terminal::new(TestBackend::new(38, 24)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        assert!(ui.pane_visible(pane) && !ui.pane_visible(group));

        request_review(&mut ui, pane);
        let delayed = next(&mut ui);
        ui.open(Target::Conversation);
        let layout = ui.layout.clone();
        let draft = ui.draft.clone();
        ui.git_response(delayed);
        assert_eq!(ui.layout, layout);
        assert!(ui.input && ui.draft == draft);

        ui.apply(Action::Focus(pane));
        request_review(&mut ui, pane);
        ui.open(Target::Help);
        ui.apply(Action::Focus(pane));
        settle(&mut ui);
        assert_eq!(ui.layout.active(group).unwrap().target, Target::Help);

        request_review(&mut ui, pane);
        ui.git.panes.get_mut(&pane).unwrap().selected = 0;
        settle(&mut ui);
        assert_eq!(ui.layout.focused, pane, "cursor moved while loading");
        request_review(&mut ui, pane);
        settle(&mut ui);
        assert_eq!(ui.layout.focused, group);
        assert_eq!(ui.preview_navigator(), Some(pane));
    }

    #[test]
    fn two_git_containers_route_delayed_reviews_to_their_own_recent_groups() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let a_container = ui.layout.container_for(a).unwrap();
        let a1 = ui.group();
        ui.apply(Action::SplitGroup {
            pane: a1,
            side: Side::Below,
        });
        let a2 = ui.layout.focused;
        assert_ne!(a1, a2);
        let b = open_other(&mut ui, &repo);
        let b_group = ui.group();
        let b_context = ui.layout.git_context_for(b).unwrap().clone();
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        let agent = (ui.snapshot.actor.clone(), ui.snapshot.agent_root.clone());
        let files_scope = ui.current_file_scope();
        ui.apply(Action::Focus(a));
        request_review(&mut ui, a);
        let a_reply = next(&mut ui);
        ui.apply(Action::Focus(b));
        request_review(&mut ui, b);
        let b_reply = next(&mut ui);
        ui.apply(Action::Focus(a));
        ui.git_response(b_reply);
        ui.git_response(a_reply);
        assert_eq!(ui.layout.focused, a, "preview preserves Explorer focus");
        assert_eq!(ui.container_last_group.get(&a_container), Some(&a2));
        let (a_tab, a_review) = review_tab(&ui, a2);
        let (b_tab, b_review) = review_tab(&ui, b_group);
        assert_ne!(a_review, b_review);
        assert_eq!(
            ui.git
                .review_access(&a_review)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.a
        );
        assert_eq!(
            ui.git
                .review_access(&b_review)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.b
        );
        let mut a_viewport = Viewport::default();
        a_viewport.configure(260, 20, false);
        a_viewport.jump_to(31, 0);
        ui.scroll.insert(a_tab, a_viewport);
        let mut b_viewport = Viewport::default();
        b_viewport.configure(260, 20, false);
        b_viewport.jump_to(7, 0);
        ui.scroll.insert(b_tab, b_viewport);
        ui.schedule_find(
            a_tab,
            Target::Diff {
                review: a_review.clone(),
            },
            "ALPHA雪".into(),
            false,
        );
        ui.schedule_find(
            b_tab,
            Target::Diff {
                review: b_review.clone(),
            },
            "BETAλ".into(),
            false,
        );
        let deadline = Instant::now() + Duration::from_secs(8);
        while ui.find_cancel.contains_key(&a_tab) || ui.find_cancel.contains_key(&b_tab) {
            while let Ok(result) = ui.background_rx.try_recv() {
                ui.apply_background_result(result);
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(ui.find[&a_tab].matches.len(), 120);
        assert_eq!(ui.find[&b_tab].matches.len(), 120);
        ui.git.panes.get_mut(&a).unwrap().filter = "lib".into();
        ui.git.panes.get_mut(&b).unwrap().filter = "src".into();
        let text = draw(&mut ui);
        assert!(text.contains("checkout alpha雪") && text.contains("checkout betaλ"));
        let labels = ui.tab_labels();
        assert_eq!(labels[&a_tab].text(48), "Diff: lib.rs · checkout alpha雪");
        assert_eq!(labels[&b_tab].text(48), "Diff: lib.rs · checkout betaλ");
        assert!(text.contains("ALPHA雪") && text.contains("BETAλ"));
        assert_eq!(ui.find[&a_tab].query, "ALPHA雪");
        assert_eq!(ui.find[&b_tab].query, "BETAλ");
        assert_eq!(ui.layout.git_context_for(b), Some(&b_context));
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert_eq!(
            (ui.snapshot.actor.clone(), ui.snapshot.agent_root.clone()),
            agent
        );
        assert_eq!(ui.current_file_scope(), files_scope);
        ui.layout.validate().unwrap();
    }

    #[test]
    fn explicit_open_preserves_new_focus_and_rejects_closed_or_restored_origins() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let group = ui.group();
        assert!(ui.authorize_git(repo.b.to_str().unwrap(), false));
        let reply = next(&mut ui);
        ui.apply(Action::Focus(group));
        ui.input = true;
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        ui.git_response(reply);
        assert_eq!(ui.layout.focused, group);
        assert!(ui.input);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert_eq!(ui.layout.containers.len(), 2);
        ui.apply(Action::Focus(a));
        assert!(ui.authorize_git(repo.b.to_str().unwrap(), false));
        let reply = next(&mut ui);
        ui.apply(Action::ClosePane(a));
        let before = ui.layout.clone();
        ui.git_response(reply);
        assert_eq!(ui.layout, before);
        assert!(ui.authorize_git(repo.a.to_str().unwrap(), false));
        let reply = next(&mut ui);
        ui.reset_git_lifetime();
        ui.layout = before.clone();
        ui.reconcile_layout_state();
        ui.git_response(reply);
        assert_eq!(ui.layout, before);
    }

    #[test]
    fn worktree_selection_keeps_old_diff_exact_and_stages_only_its_index() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let group = ui.group();
        request_review(&mut ui, a);
        let reply = next(&mut ui);
        ui.git_response(reply);
        let (old_tab, old_review) = review_tab(&ui, group);
        ui.apply(Action::Pin {
            tab: old_tab,
            pinned: true,
        });
        ui.git.set_mode(a, git::Mode::Worktrees).unwrap();
        settle(&mut ui);
        let nav = ui.git.panes.get_mut(&a).unwrap();
        nav.selected = nav
            .rows()
            .iter()
            .position(
                |row| matches!(&row.item, git::Item::Worktree(worktree) if worktree.path == repo.b),
            )
            .unwrap();
        ui.git.open(a).unwrap();
        let reply = next(&mut ui);
        ui.git_response(reply);
        ui.git.set_mode(a, git::Mode::Changes).unwrap();
        settle(&mut ui);
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.b);
        assert_eq!(
            ui.terminal_root(false).unwrap().path,
            ui.snapshot.working_directory
        );
        request_review(&mut ui, a);
        let reply = next(&mut ui);
        ui.git_response(reply);
        let (_, new_review) = review_tab(&ui, group);
        let header = draw(&mut ui).chars().take(480).collect::<String>();
        assert!(
            header.contains("View: local")
                && header.contains("checkout betaλ")
                && header.contains("Agent tools: local"),
            "{header}"
        );
        assert_ne!(old_review, new_review);
        assert_eq!(
            ui.git
                .review_access(&old_review)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.a
        );
        assert_eq!(
            ui.git
                .review_access(&new_review)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.b
        );
        // The former navigator now owns beta. Reveal alpha without reusing it.
        let browser = Browser::new(ui.background.clone());
        let beta = ui.layout.git_context_for(a).unwrap().clone();
        ui.apply(Action::Select {
            group,
            tab: old_tab,
        });
        assert_eq!(ui.palette_items(">reveal")[0].label, "Reveal in Git");
        ui.reveal_document(&browser, "git-reveal").unwrap();
        let original = ui.layout.focused;
        assert_ne!(original, a);
        assert_eq!(ui.return_document(), Some((group, old_tab)));
        assert_eq!(ui.layout.git_context_for(a), Some(&beta));
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.a);
        ui.apply(Action::Focus(a));
        settle(&mut ui);
        assert_eq!(ui.layout.focused, a);
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.b);
        let nav = &ui.git.panes[&original];
        assert!(
            matches!(&nav.rows()[nav.selected].item, git::Item::Change(c) if c.path.label() == "src/lib.rs")
        );
        assert_eq!(ui.snapshot.agent_root.as_ref(), Some(&repo.a));
        let head_a = repo.run(&repo.a, &["rev-parse", "HEAD"]);
        let head_b = repo.run(&repo.b, &["rev-parse", "HEAD"]);
        let file_a = std::fs::read(repo.a.join("src/lib.rs")).unwrap();
        let file_b = std::fs::read(repo.b.join("src/lib.rs")).unwrap();
        ui.git
            .index_request(&old_review, aw_git::IndexAction::Stage)
            .unwrap()
            .apply()
            .unwrap();
        assert!(repo
            .run(&repo.a, &["diff", "--cached", "--", "src/lib.rs"])
            .contains("ALPHA雪"));
        assert!(repo.run(&repo.b, &["diff", "--cached"]).is_empty());
        ui.git
            .index_request(&new_review, aw_git::IndexAction::Stage)
            .unwrap()
            .apply()
            .unwrap();
        assert!(repo
            .run(&repo.b, &["diff", "--cached", "--", "src/lib.rs"])
            .contains("BETAλ"));
        assert_eq!(repo.run(&repo.a, &["rev-parse", "HEAD"]), head_a);
        assert_eq!(repo.run(&repo.b, &["rev-parse", "HEAD"]), head_b);
        assert_eq!(std::fs::read(repo.a.join("src/lib.rs")).unwrap(), file_a);
        assert_eq!(std::fs::read(repo.b.join("src/lib.rs")).unwrap(), file_b);
        ui.apply(Action::Focus(group));
        ui.apply(Action::Select {
            group,
            tab: old_tab,
        });
        // The pinned Review owns its checkout even after the navigator changes.
        let header = draw(&mut ui).chars().take(480).collect::<String>();
        assert!(
            header.contains("checkout alpha雪") && !header.contains("checkout betaλ"),
            "{header}"
        );
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.a);
    }

    #[test]
    fn committed_source_does_not_replace_the_draft_or_live_bindings() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let pane = ui.layout.focused;
        ui.git.set_mode(pane, git::Mode::Branches).unwrap();
        settle(&mut ui);
        let layout = ui.layout.clone();
        let draft = (ui.draft.text().to_owned(), ui.draft.cursor());
        let files = ui.current_file_scope();
        let root = ui.snapshot.agent_root.clone();
        let head = repo.run(&repo.a, &["rev-parse", "HEAD"]);
        assert!(draw(&mut ui).contains("v View"));
        ui.activate_control(Control::GitBrowse(pane, Browse::Branch));
        settle(&mut ui);
        for label in ["src/", "lib.rs"] {
            assert!(draw(&mut ui).contains(label));
            ui.git.open(pane).unwrap();
            settle(&mut ui);
        }
        let source = draw(&mut ui);
        assert!(source.contains("// BASE 0"));
        assert!(!source.contains("ALPHA雪"));
        assert!(ui.git_source_open(pane));
        assert!(ui.navigator_page(true));
        assert!(!draw(&mut ui).contains("// BASE 0"));
        assert_eq!(ui.layout, layout);
        assert_eq!(ui.snapshot.agent_root, root);
        assert_eq!(ui.current_file_scope(), files);
        assert_eq!((ui.draft.text().to_owned(), ui.draft.cursor()), draft);
        assert!(ui.git.reviews.is_empty());
        assert_eq!(repo.run(&repo.a, &["rev-parse", "HEAD"]), head);

        let row = ui.git.panes[&pane].selected;
        open_other(&mut ui, &repo);
        assert!(ui.git_source_open(pane));
        assert_eq!(ui.git.panes[&pane].selected, row);
        ui.apply(Action::Focus(pane));
        for _ in 0..2 {
            assert!(ui.browse_git(pane, Browse::Back));
            settle(&mut ui);
        }
        assert!(draw(&mut ui).contains("src/"));
        ui.start_search();
        assert!(ui.search.is_some());
        ui.activate_control(Control::GitBrowse(pane, Browse::Back));
        assert!(ui.search.is_none());
        assert!(ui.git.panes[&pane].peek_info().is_none());
        assert!(!ui.hit_regions.iter().any(|r| matches!(r.hit,
            Hit::NavigatorRow { pane: id, .. } if id == pane)));
    }

    #[test]
    fn reveal_git_selects_exact_change_group_and_branch_across_modes() {
        let repo = Repo::new();
        repo.run(&repo.a, &["mv", "src/lib.rs", "src/current.rs"]);
        std::fs::write(repo.a.join("src/current.rs"), "also unstaged\n").unwrap();
        std::fs::write(repo.a.join("src/lib.rs"), "untracked replacement\n").unwrap();
        let mut ui = fixture(&repo);
        let browser = Browser::new(ui.background.clone());
        let pane = ui.layout.focused;
        let group = ui.group();
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        nav.display = git::Display::Tree;
        nav.filter = "lib.rs".into(); // Search by the old name.
        nav.collapsed.insert("Unstaged/src".into());
        nav.selected = nav
            .rows()
            .iter()
            .position(|row| {
                matches!(&row.item, git::Item::Change(c) if c.group == aw_git::ChangeGroup::Staged)
            })
            .unwrap();
        let staged = nav.selected;
        assert!(draw(&mut ui).contains("o Unstaged"));
        let other = ui
            .hit_regions
            .iter()
            .find_map(|r| match r.hit {
                Hit::Control(
                    c @ Control::GitChange {
                        action: Browse::OtherDiff,
                        ..
                    },
                ) => Some(c),
                _ => None,
            })
            .unwrap();
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        nav.collapsed.remove("Unstaged/src");
        nav.selected = nav.rows().iter().position(|row| {
            matches!(&row.item, git::Item::Change(c) if c.group == aw_git::ChangeGroup::Unstaged)
        }).unwrap();
        ui.activate_control(other);
        assert!(
            ui.git.panes[&pane].pending.is_none(),
            "stale click reversed the diff"
        );
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        nav.selected = staged;
        nav.collapsed.insert("Unstaged/src".into());
        ui.activate_control(other);
        settle(&mut ui);
        let reviewed = review_tab(&ui, group);
        let diff = ui.git.reviews[&reviewed.1].display();
        assert_eq!(diff.path_label, "src/current.rs");
        assert_eq!(diff.basis, "index → working tree");
        let row = ui.git.panes[&pane].selected;
        ui.activate_control(Control::GitBrowse(pane, Browse::HeadFile));
        settle(&mut ui);
        let info = ui.git.panes[&pane].peek_info().unwrap();
        assert_eq!(info.path, "src/lib.rs");
        assert_eq!(info.text.unwrap().lines_from(0).next(), Some("// BASE 0"));
        assert!(ui.browse_git(pane, Browse::Back));
        assert_eq!(review_tab(&ui, group), reviewed);
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        assert_eq!((nav.selected, nav.filter.as_str()), (row, "lib.rs"));
        nav.filter = "hidden".into();
        nav.collapsed.extend([
            "group:Unstaged".into(),
            "Unstaged/src".into(),
            "Staged/src".into(),
        ]);
        ui.apply(Action::Focus(group));
        ui.reveal_document(&browser, "git-reveal").unwrap();
        assert_eq!(ui.layout.focused, pane);
        let nav = &ui.git.panes[&pane];
        assert!(nav.collapsed.contains("Staged/src"));
        assert!(
            matches!(&nav.rows()[nav.selected].item, git::Item::Change(c) if c.group == aw_git::ChangeGroup::Unstaged)
        );

        repo.run(&repo.a, &["commit", "-m", "rename"]);
        ui.activate_control(Control::GitBrowse(pane, Browse::HeadFile));
        settle(&mut ui);
        let nav = &ui.git.panes[&pane];
        assert!(nav.peek_info().is_none() && nav.notice.contains("HEAD moved"));

        ui.git.set_mode(pane, git::Mode::Branches).unwrap();
        settle(&mut ui);
        let nav = ui.git.panes.get_mut(&pane).unwrap();
        nav.selected = nav
            .rows()
            .iter()
            .position(|row| matches!(&row.item, git::Item::Branch(b) if !b.current))
            .unwrap();
        let expected = nav.rows()[nav.selected].item.clone();
        ui.browse_git(pane, Browse::Open);
        settle(&mut ui);
        ui.git.set_mode(pane, git::Mode::Changes).unwrap();
        settle(&mut ui);
        ui.apply(Action::Focus(group));
        ui.reveal_document(&browser, "git-reveal").unwrap();
        settle(&mut ui);
        let nav = &ui.git.panes[&pane];
        assert_eq!(nav.rows()[nav.selected].item, expected);
    }

    #[test]
    fn reconnect_and_restore_reject_held_reviews_and_queued_index_requests() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let group = ui.group();
        request_review(&mut ui, a);
        let old_reply = next(&mut ui);
        assert!(ui.authorize_git(repo.a.to_str().unwrap(), true));
        let grant = next(&mut ui);
        ui.git_response(grant);
        ui.git_response(old_reply);
        assert!(ui
            .layout
            .active(group)
            .is_none_or(|tab| !matches!(tab.target, Target::Diff { .. })));
        ui.git.ensure(a);
        settle(&mut ui);
        request_review(&mut ui, a);
        let reply = next(&mut ui);
        ui.git_response(reply);
        let (tab, review) = review_tab(&ui, group);
        let queued = ui
            .git
            .index_request(&review, aw_git::IndexAction::Stage)
            .unwrap();
        ui.find.insert(
            tab,
            FindState {
                query: "ALPHA雪".into(),
                matches: vec![4],
                ..Default::default()
            },
        );
        let layout = ui.layout.clone();
        ui.reset_git_lifetime();
        ui.layout = layout;
        ui.reconcile_layout_state();
        assert!(queued.apply().is_err());
        assert!(ui.find[&tab].matches.is_empty());
        assert!(repo.run(&repo.a, &["diff", "--cached"]).is_empty());
        ui.git.ensure(a);
        settle(&mut ui);
        request_review(&mut ui, a);
        let held = next(&mut ui);
        ui.apply(Action::ClosePane(a));
        ui.git_response(held);
        assert_eq!(review_tab(&ui, group).1, review);
    }

    #[test]
    fn moving_immutable_diff_preserves_completed_find_selection_and_viewport() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let a_group = ui.group();
        let b = open_other(&mut ui, &repo);
        let b_group = ui.group();
        ui.apply(Action::Focus(a));
        request_review(&mut ui, a);
        let reply = next(&mut ui);
        ui.git_response(reply);
        let (tab, review) = review_tab(&ui, a_group);
        ui.apply(Action::Pin { tab, pinned: true });
        let target = Target::Diff {
            review: review.clone(),
        };
        ui.schedule_find(tab, target.clone(), "ALPHA雪".into(), false);
        let deadline = Instant::now() + Duration::from_secs(8);
        while ui.find_cancel.contains_key(&tab) {
            while let Ok(result) = ui.background_rx.try_recv() {
                ui.apply_background_result(result);
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        ui.find.get_mut(&tab).unwrap().selected = 12;
        let find = ui.find[&tab].clone();
        let mut viewport = Viewport::default();
        viewport.configure(260, 20, false);
        viewport.jump_to(160, 0);
        ui.scroll.insert(tab, viewport);
        ui.horizontal.insert(tab, 3);
        let selection = TextSelection {
            tab,
            anchor: TextPoint { line: 150, col: 2 },
            current: TextPoint { line: 151, col: 8 },
        };
        ui.saved_selections.insert(tab, selection.clone());
        ui.apply(Action::MoveTab {
            tab,
            group: b_group,
        });
        assert_eq!(ui.find[&tab].matches, find.matches);
        assert_eq!(ui.find[&tab].selected, 12);
        assert_eq!(ui.find[&tab].query, "ALPHA雪");
        assert_eq!(ui.scroll[&tab], viewport);
        assert_eq!(ui.horizontal[&tab], 3);
        assert_eq!(ui.saved_selections[&tab].anchor, selection.anchor);
        assert_eq!(ui.saved_selections[&tab].current, selection.current);
        assert_eq!(
            ui.git
                .review_access(&review)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.a
        );
        assert!(ui
            .git
            .index_request(&review, aw_git::IndexAction::Stage)
            .is_ok());
        assert!(draw(&mut ui).contains("ALPHA雪"));
        ui.schedule_find(tab, target, "ALPHA雪 11".into(), false);
        let held = loop {
            if let Ok(result) = ui.background_rx.try_recv() {
                if matches!(result, UiBackgroundResult::Find { .. }) {
                    break result;
                }
                ui.apply_background_result(result);
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        ui.apply(Action::MoveTab {
            tab,
            group: a_group,
        });
        ui.apply_background_result(held);
        assert!(
            ui.find[&tab].matches.is_empty(),
            "held old-owner Find cannot attach"
        );
        while ui.find_cancel.contains_key(&tab) {
            while let Ok(result) = ui.background_rx.try_recv() {
                ui.apply_background_result(result);
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(ui.find[&tab].matches.len(), 11);
        ui.apply(Action::MoveTab {
            tab,
            group: b_group,
        });
        ui.apply(Action::ClosePane(a));
        assert_eq!(ui.layout.focused, b_group);
        assert_eq!(ui.layout.group_for(tab), Some(b_group));
        assert!(ui
            .git
            .index_request(&review, aw_git::IndexAction::Stage)
            .is_ok());
        assert!(ui.layout.git_context_for(b).is_some());
    }

    #[test]
    fn file_in_git_only_group_keeps_its_files_scope_and_derived_view_state() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let b = open_other(&mut ui, &repo);
        let group = ui.group();
        let container = ui.layout.container_for(group).unwrap();
        assert!(ui
            .layout
            .container(container)
            .unwrap()
            .files_scope
            .is_none());
        let key = FileKey::new(ScopeId::launch(), "src/lib.rs".into());
        let mut browser = Browser::new(ui.background.clone());
        ui.read_file_key(&browser, key.clone());
        let tab = ui.layout.active(group).unwrap().id;
        let reply = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(8), browser.replies.recv())
                    .await
                    .unwrap()
                    .unwrap()
            });
        ui.response(reply);
        assert!(ui.files[&key].text.contains("ALPHA雪"));
        assert!(!ui.files[&key].text.contains("BETAλ"));
        assert_eq!(ui.layout.focused, b);
        assert_eq!(ui.file_bindings[&tab].1, Some(container));
        assert!(ui.schedule_find(tab, key.target(), "// ALPHA雪 ".into(), false));
        let deadline = Instant::now() + Duration::from_secs(8);
        while ui.find_cancel.contains_key(&tab) || !ui.file_highlights[&key].complete {
            while let Ok(result) = ui.background_rx.try_recv() {
                ui.apply_background_result(result);
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(ui.find[&tab].matches.len(), 120);
        assert!(ui.file_highlights[&key].lines.iter().any(Option::is_some));
        assert!(draw(&mut ui).contains("ALPHA雪"));
        // Reconnecting the independent Files scope cannot cancel a Git read.
        request_review(&mut ui, b);
        let held_git = next(&mut ui);
        let epoch = ui.git_epoch;
        ui.apply(Action::Focus(group));
        assert!(ui.authorize_files(&browser, repo.a.to_str().unwrap(), true));
        let grant = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(8), browser.replies.recv())
                    .await
                    .unwrap()
                    .unwrap()
            });
        ui.response(grant);
        assert_eq!(ui.git_epoch, epoch);
        ui.git_response(held_git);
        assert_eq!(
            ui.git
                .review_access(&review_tab(&ui, group).1)
                .unwrap()
                .local_repo()
                .unwrap()
                .root(),
            repo.b
        );

        assert_eq!(
            ui.layout
                .git_context_for(b)
                .and_then(|id| ui.git.contexts.label(id)),
            Some(repo.b.as_path())
        );
    }

    #[test]
    fn terminal_executor_denies_replaced_or_revoked_git_roots_before_spawn() {
        for replace in [true, false] {
            let repo = Repo::new();
            let mut ui = fixture(&repo);
            let b = open_other(&mut ui, &repo);
            let context = ui.layout.git_context_for(b).unwrap().clone();
            let root = ui.terminal_root(true).unwrap();
            let pool = terminals::Pool::new();
            let worker_pool = pool.clone();
            let shell = terminals::Shell::Local {
                path: None,
                startup: aw::config::ShellStartup::Clean,
                confirm: false,
            };
            let (started_tx, started_rx) = std::sync::mpsc::channel();
            let (resume_tx, resume_rx) = std::sync::mpsc::channel();
            let (result_tx, result_rx) = std::sync::mpsc::channel();
            ui.background
                .try_submit("terminal", move || {
                    started_tx.send(()).unwrap();
                    resume_rx.recv_timeout(Duration::from_secs(8)).unwrap();
                    let result = root.launch(worker_pool, shell, "fixture-owner".into());
                    result_tx.send(result).unwrap();
                })
                .unwrap();
            started_rx.recv_timeout(Duration::from_secs(8)).unwrap();
            if replace {
                std::fs::rename(&repo.b, repo.base.join("retained old beta")).unwrap();
                std::fs::create_dir(&repo.b).unwrap();
                repo.run(&repo.b, &["init", "-b", "replacement"]);
                assert!(
                    ui.git.contexts.access(&context).is_some(),
                    "physical replacement leaves the captured Access live until worker validation"
                );
            } else {
                ui.apply(Action::ClosePane(b));
                assert!(ui.git.contexts.access(&context).is_none());
            }
            assert!(pool.all().is_empty());
            resume_tx.send(()).unwrap();
            let result = result_rx.recv_timeout(Duration::from_secs(8)).unwrap();
            assert!(result
                .unwrap_err()
                .contains("Git repository changed or unavailable"));
            assert!(
                pool.all().is_empty(),
                "denial must precede retained terminal creation"
            );
        }
    }

    #[test]
    fn dormant_bindings_keep_authority_and_terminal_roots_never_cross_containers() {
        let repo = Repo::new();
        let mut ui = fixture(&repo);
        let a = ui.layout.focused;
        let a_context = ui.layout.git_context_for(a).unwrap().clone();
        let b = open_other(&mut ui, &repo);
        let b_context = ui.layout.git_context_for(b).unwrap().clone();
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.b);
        ui.git.panes.get_mut(&b).unwrap().filter = "lib".into();
        ui.apply(Action::SetNavigator {
            pane: b,
            kind: Navigator::Sessions,
        });
        assert!(ui.git.contexts.access(&b_context).is_some());
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.a);
        ui.apply(Action::SetNavigator {
            pane: b,
            kind: Navigator::Git,
        });
        ui.git.ensure(b);
        settle(&mut ui);
        assert_eq!(ui.git.panes[&b].filter, "lib");
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.b);
        ui.apply(Action::Focus(a));
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.a);
        assert_eq!(ui.layout.git_context_for(a), Some(&a_context));
        let unavailable = GitContextId("saved-external-context".into());
        ui.apply(Action::SetGitContext {
            navigator: b,
            context_id: unavailable.clone(),
        });
        ui.apply(Action::SetGitLabel {
            context_id: unavailable,
            label: "checkout betaλ · saved label".into(),
        });
        ui.apply(Action::Focus(b));
        ui.git.ensure(b);
        assert!(ui.git.panes[&b].notice.contains("unavailable"));
        assert!(ui.terminal_root(true).is_err());
        assert_eq!(
            ui.git_context_label(ui.layout.git_context_for(b).unwrap()),
            "checkout betaλ · saved label [unavailable]"
        );
        assert!(draw(&mut ui).contains("checkout betaλ"));
        assert!(ui.authorize_git(repo.b.to_str().unwrap(), true));
        let grant = next(&mut ui);
        ui.git_response(grant);
        ui.git.ensure(b);
        settle(&mut ui);
        assert_eq!(ui.terminal_root(true).unwrap().path, repo.b);
        assert_eq!(ui.layout.git_context_for(a), Some(&a_context));
    }
}
