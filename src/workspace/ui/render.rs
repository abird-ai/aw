//! Workspace presentation and projection for the existing `Ui` state.
//! Owns visible rows, rendering, hit geometry and demand-driven presentation work.
use super::*;

/// Keep the reader's requested top separately from the clamped viewport. A
/// tall projection can temporarily fit the entire document. Wrapping also
/// changes row numbers, so bookmark the passage, not a fraction of the tail.
#[derive(Default)]
pub(super) struct ReadingPosition {
    painted: Option<Viewport>,
    width: u16,
    row: usize,
    passage: usize,
}

impl ReadingPosition {
    fn project(
        &mut self,
        viewport: &mut Viewport,
        area: Rect,
        count: usize,
        overscroll: bool,
        transcript: Option<&[Line<'_>]>,
    ) {
        // Soft wraps drop spaces; padding, continuations and horizontal rules
        // add them. Count a blank as one step to preserve paragraph breaks.
        let units = |line: &Line<'_>| crate::tui::agent_chrome::passage_units(line).max(1);
        let moved = self.painted != Some(*viewport);
        let requested = viewport.offset();
        let height = usize::from(area.height);
        viewport.configure(count, height, overscroll);
        let mut tail = Viewport::following_end();
        tail.configure(count, height, overscroll);
        if *viewport == tail {
            self.painted = None;
            return;
        }
        if moved {
            self.row = requested;
            if let Some(lines) = transcript {
                self.passage = lines.iter().take(self.row).map(units).sum();
            }
        } else if self.width != area.width {
            if let Some(lines) = transcript {
                let mut end = 0;
                self.row = lines
                    .iter()
                    .position(|line| {
                        end += units(line);
                        end > self.passage
                    })
                    .unwrap_or(count);
            }
        }
        if self.row != viewport.offset() {
            viewport.home();
            viewport.scroll(self.row as isize);
        }
        self.width = area.width;
        self.painted = Some(*viewport);
    }
}

impl Ui {
    pub(super) fn conversation_lines(&self, width: u16) -> Vec<String> {
        crate::tui::markdown::plain_lines(&self.transcript(width).lines)
    }

    // The tab owns the document title. View metadata retains location and
    // authority context, and is shared with background find projection.
    pub(super) fn file_key_context(&self, key: &FileKey) -> String {
        if super::super::files::remote_scope(&key.scope_id) && !self.files.contains_key(key) {
            return self.file_scope_label(&key.scope_id);
        }
        let partial = if self.files.get(key).is_some_and(|file| file.truncated) {
            "First 8192 lines · "
        } else {
            ""
        };
        let directory = key
            .path
            .rsplit_once('/')
            .map_or("", |(directory, _)| directory);
        if key.scope_id == ScopeId::launch() {
            let location = self.root.join(directory);
            let label = extensions::compact_path(&location.to_string_lossy());
            return format!(
                "{partial}Read only · not model context   {}",
                aw_workspace::editor::display(&label)
            );
        }
        format!(
            "{partial}{} · {} · read only; not model context",
            self.file_scope_label(&key.scope_id),
            aw_workspace::editor::display(if directory.is_empty() { "." } else { directory })
        )
    }

    pub(super) fn diff_context(path: &str, basis: &str, reviewed: bool) -> String {
        let directory = path
            .rsplit_once('/')
            .map_or(".", |(directory, _)| directory);
        format!(
            "{} · {basis}{}",
            aw_workspace::editor::display(directory),
            if reviewed { "  [REVIEWED]" } else { "" }
        )
    }

    pub(super) fn file_line_count(&self, key: &FileKey) -> usize {
        2 + self.files.get(key).map_or(1, |file| file.lines.len())
    }

    pub(super) fn file_view_slice(
        &self,
        key: &FileKey,
        start: usize,
        height: usize,
    ) -> Vec<Line<'static>> {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let count = self.file_line_count(key);
        let end = start.saturating_add(height).min(count);
        let highlighted = self.file_highlights.get(key);
        let source = self.files.get(key).map(|file| &file.lines);
        (start..end)
            .map(|row| match row {
                0 => Line::styled(
                    self.file_key_context(key),
                    Style::default().fg(palette.muted),
                ),
                1 => Line::default(),
                source_row => {
                    let index = source_row - 2;
                    highlighted
                        .and_then(|cache| cache.lines.get(index))
                        .and_then(|line| line.clone())
                        .or_else(|| {
                            source
                                .and_then(|lines| lines.get(index))
                                .map(|line| Line::raw(line.clone()))
                        })
                        .unwrap_or_else(|| {
                            Line::raw(if source.is_some() {
                                String::new()
                            } else {
                                match (
                                    self.file_scopes.access(&key.scope_id).is_some(),
                                    super::super::files::remote_scope(&key.scope_id),
                                ) {
                                    (true, true) => "Loading remote file preview…".into(),
                                    (true, false) => "Loading explicit local file preview…".into(),
                                    (false, true) => "Remote Files unavailable.".into(),
                                    (false, false) => {
                                        "Folder unavailable. Choose Reconnect Files folder….".into()
                                    }
                                }
                            })
                        })
                }
            })
            .collect()
    }

    #[cfg(test)]
    pub(super) fn file_view_lines(&self, key: &FileKey) -> Vec<Line<'static>> {
        self.file_view_slice(key, 0, self.file_line_count(key))
    }

    pub(super) fn review_context(review: &git::ReviewDisplay<'_>, reviewed: bool) -> String {
        let context = Self::diff_context(review.path_label, review.basis, reviewed);
        if review.remote {
            format!("Remote · {} · read only · {context}", review.root_label)
        } else {
            context
        }
    }
    pub(super) fn diff_line_count(&self, review_id: &str) -> usize {
        let Some(entry) = self.git.reviews.get(review_id) else {
            return 1;
        };
        let review = entry.display();
        let comments = self
            .git
            .comments
            .get(review_id)
            .map_or(0, |items| items.len() * 2);
        git_views::REVIEW_HEADER_ROWS
            + review.lines.len()
            + comments
            + usize::from(review.truncated_display)
    }

    pub(super) fn diff_view_row(&self, review_id: &str, row: usize) -> Line<'static> {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let Some(entry) = self.git.reviews.get(review_id) else {
            return Line::styled(
                if git::remote_id(review_id) {
                    #[cfg(all(feature = "net", feature = "surfaces"))]
                    {
                        self.git.remote_review_status(review_id)
                    }
                    #[cfg(not(all(feature = "net", feature = "surfaces")))]
                    {
                        "Remote Review unavailable.".into()
                    }
                } else {
                    "Review no longer cached. Reopen from Git; no stale patch is applied automatically.".to_owned()
                },
                Style::default().fg(palette.muted),
            );
        };
        let review = entry.display();
        if row == 0 {
            let context = Self::review_context(&review, self.git.reviewed.contains(review_id));
            return Line::styled(context, Style::default().fg(palette.muted));
        }
        if row == 1 {
            return Line::styled(
                format!("Snapshot {}", review.id),
                Style::default().fg(palette.muted),
            );
        }
        let source_index = row - git_views::REVIEW_HEADER_ROWS;
        if let Some(line) = review.lines.get(source_index) {
            let old = line.old.map(|value| value.to_string()).unwrap_or_default();
            let new = line.new.map(|value| value.to_string()).unwrap_or_default();
            let prefix = format!("{:>4} {:>6} {:>6} ", source_index + 1, old, new);
            return match line.kind {
                aw_git::LineKind::Added | aw_git::LineKind::Removed | aw_git::LineKind::Context => {
                    let mut spans = vec![Span::styled(prefix, Style::default().fg(palette.muted))];
                    let code_line = self
                        .diff_highlights
                        .get(review_id)
                        .and_then(|cache| cache.lines.get(source_index))
                        .and_then(|line| line.clone())
                        .unwrap_or_else(|| syntax::plain_diff_line(line, self.ui_config.theme));
                    spans.extend(code_line.spans);
                    Line::from(spans)
                }
                aw_git::LineKind::Hunk => Line::from(vec![
                    Span::styled(prefix, Style::default().fg(palette.muted)),
                    Span::styled(
                        aw_workspace::editor::display(&line.text),
                        Style::default()
                            .fg(palette.accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                aw_git::LineKind::Header => Line::from(vec![
                    Span::styled(prefix, Style::default().fg(palette.muted)),
                    Span::styled(
                        aw_workspace::editor::display(&line.text),
                        Style::default().fg(palette.accent),
                    ),
                ]),
                aw_git::LineKind::Notice => Line::from(vec![
                    Span::styled(prefix, Style::default().fg(palette.muted)),
                    Span::styled(
                        aw_workspace::editor::display(&line.text),
                        Style::default()
                            .fg(palette.muted)
                            .add_modifier(Modifier::ITALIC),
                    ),
                ]),
            };
        }
        let mut tail = source_index - review.lines.len();
        if let Some(comments) = self.git.comments.get(review_id) {
            let comment_rows = comments.len() * 2;
            if tail < comment_rows {
                if tail.is_multiple_of(2) {
                    return Line::default();
                }
                let comment = &comments[tail / 2];
                return Line::styled(
                    format!("COMMENT row {}: {}", comment.row + 1, comment.text),
                    Style::default()
                        .fg(palette.warning)
                        .add_modifier(Modifier::BOLD),
                );
            }
            tail -= comment_rows;
        }
        if review.truncated_display && tail == 0 {
            return Line::styled(
                review.truncation_notice(),
                Style::default().fg(palette.muted),
            );
        }
        Line::default()
    }

    pub(super) fn diff_view_slice(
        &self,
        review_id: &str,
        start: usize,
        height: usize,
    ) -> Vec<Line<'static>> {
        let end = start
            .saturating_add(height)
            .min(self.diff_line_count(review_id));
        (start..end)
            .map(|row| self.diff_view_row(review_id, row))
            .collect()
    }

    pub(super) fn decorate_find_line(
        &self,
        tab: Id,
        row: usize,
        mut line: Line<'static>,
    ) -> Line<'static> {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let Some(state) = self.find.get(&tab) else {
            return line;
        };
        let Ok(match_index) = state.matches.binary_search(&row) else {
            return line;
        };
        let selected = match_index == state.selected;
        let background = if selected {
            palette.selection_background
        } else {
            palette.surface
        };
        for span in &mut line.spans {
            span.style = span.style.bg(background);
            if selected {
                span.style = span.style.add_modifier(Modifier::UNDERLINED);
            }
        }
        if state.choosing {
            if let Some(label) = FindState::LABELS.chars().nth(match_index) {
                line.spans.insert(
                    0,
                    Span::styled(format!("[{label}] "), palette.selected_style()),
                );
            }
        }
        line
    }

    pub(super) fn conversation_render_key(&self, width: u16) -> ConversationRenderKey {
        ConversationRenderKey {
            turns: self.snapshot.turns.clone(),
            resources: self.snapshot.loaded_resources.clone(),
            ui: self.ui_config.clone(),
            width,
        }
    }

    pub(in crate::workspace) fn schedule_visible_background_work(&mut self) {
        self.resize_visible_terminals();
        self.schedule_agent_views();
        let Some(view) = self.selectable_views.iter().find_map(|(id, view)| {
            matches!(
                self.layout.tabs.get(id).map(|t| &t.target),
                Some(Target::Conversation)
            )
            .then_some(view)
        }) else {
            return;
        };
        let width = view.area.width;
        let key = self.conversation_render_key(width);
        if self
            .conversation_cache
            .as_ref()
            .is_some_and(|cache| cache.key.matches(&key))
            || self.conversation_pending.is_some()
        {
            // Keep at most one expensive rich-transcript projection in flight.
            // A stale completion is ignored below; the next dirty frame then
            // schedules the newest key while plain shared-Agent geometry stays visible.
            return;
        }
        self.conversation_generation = self.conversation_generation.wrapping_add(1).max(1);
        let generation = self.conversation_generation;
        let turns = key.turns.clone();
        let resources = key.resources.clone();
        let ui = key.ui.clone();
        let result_key = key.clone();
        let performance = self.snapshot.performance.clone();
        let out = self.background_tx.clone();
        let panic_out = out.clone();
        let panic_key = key.clone();
        self.conversation_pending = Some(ConversationPending { generation, key });
        if let Err(error) = self.background.try_submit_with_panic(
            "syntax",
            move || {
                let lines = super::super::agent_view::transcript(
                    &turns,
                    &resources,
                    &ui,
                    performance.as_ref(),
                    result_key.width,
                    true,
                );
                let _ = out.blocking_send(UiBackgroundResult::Conversation {
                    generation,
                    key: result_key,
                    result: Ok(lines),
                });
            },
            move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::Conversation {
                    generation,
                    key: panic_key,
                    result: Err("Agent transcript background projection panicked; plain projection retained".into()),
                });
            },
        ) {
            self.conversation_pending = None;
            self.notice = error.to_string();
        }
    }

    fn transcript(&self, width: u16) -> Arc<super::super::agent_view::Transcript> {
        let key = self.conversation_render_key(width);
        let mut transcript = self
            .conversation_cache
            .as_ref()
            .filter(|cache| cache.key.matches(&key))
            .map(|cache| cache.transcript.clone())
            .unwrap_or_else(|| {
                Arc::new(super::super::agent_view::transcript(
                    &key.turns,
                    &key.resources,
                    &key.ui,
                    self.snapshot.performance.as_ref(),
                    width,
                    false,
                ))
            });
        if self.snapshot.auxiliary_output.is_some() || !self.snapshot.pending_prompt.is_empty() {
            super::super::agent_view::append_live(
                &mut Arc::make_mut(&mut transcript).lines,
                &self.snapshot,
                &self.ui_config,
                width,
            );
        }
        if let Some(error) = &self.snapshot.rejected_error {
            let style = crate::tui::theme::palette_for(&self.ui_config).error_style();
            let reason = chrome::caption(error, 1024);
            Arc::make_mut(&mut transcript).lines.extend(
                wrap(&format!("! Request rejected · {reason}"), width.max(1))
                    .into_iter()
                    .map(|line| Line::styled(line, style)),
            );
        }
        transcript
    }

    #[cfg(test)]
    pub(super) fn conversation_view_lines(&self, width: u16) -> Vec<Line<'static>> {
        self.transcript(width).lines.clone()
    }

    pub(super) fn content_lines(&self, target: &Target, width: u16) -> Vec<String> {
        let text=match target{
            Target::Conversation => return self.conversation_lines(width),
            Target::AgentView { .. } => return vec!["Read-only view; use its exact tab projection".into()],
            Target::ContextFlow=>if self.snapshot.context_output.is_empty(){"Use context-action {JSON} in the palette. Start with {\"op\":\"sources\"} or {\"op\":\"target\"}. Prepare/generate/preview/apply are separate. See .agents/docs/CONTEXT-FLOW-IMPLEMENTATION.md. No context action is inferred from navigation.".into()}else{self.snapshot.context_output.clone()},
            Target::SessionTree if self.snapshot.tree.is_empty() => return wrap(
                "No Session tree loaded. Use /tree to load it.\n\
                 Only safe, completed boundaries can fork.\n\
                 This is Session history, not Git.\n\
                 Inspection never runs recorded tools.",
                width.max(1),
            ),
            Target::SessionTree => self.snapshot.tree.clone(),
            Target::Activity=>return self.activity_rows(width).lines,
            Target::File{scope_id,path}=>format!("File: {} — read only; not model context\n\n{}",path,self.files.get(&FileKey::new(scope_id.clone(),path.clone())).map(|file| file.text.as_str()).unwrap_or("Loading explicit local file preview…")),
            Target::Help=>{
                let header = crate::tui::agent_chrome::AgentHeader::from_resources(&self.snapshot.loaded_resources);
                let resources = crate::tui::agent_chrome::header_lines(&header, crate::tui::agent_chrome::HeaderMode::Full, &self.ui_config);
                format!("{}\n{}\n{}\nExplicit human browsing root: {}",crate::tui::markdown::plain_lines(&resources).join("\n"),WORKSPACE_KEYMAP,HELP,self.root.display())
            },
            Target::Diff{review}=>match self.git.reviews.get(review){Some(entry)=>{let r=entry.display();let mut text=format!("{} · {} · {}{}\nSnapshot {}\n",r.root_label,r.path_label,r.basis,if self.git.reviewed.contains(review){" [REVIEWED]"}else{""},r.id);for (i,line) in r.lines.iter().enumerate(){text.push_str(&format!("{:>4} {:>6} {:>6} {}\n",i+1,line.old.map(|n|n.to_string()).unwrap_or_default(),line.new.map(|n|n.to_string()).unwrap_or_default(),line.text));}if let Some(comments)=self.git.comments.get(review){for c in comments{text.push_str(&format!("\nCOMMENT row {}: {}\n",c.row+1,c.text));}}
                if r.truncated_display{text.push_str(r.truncation_notice());text.push('\n');}text},None=>"Review no longer cached. Reopen from Git; no stale patch is applied automatically.".into()},
            Target::Terminal{..}=>"Terminal renderer unavailable; use terminal-start for an explicit new process".into(),
            Target::Settings=>"Settings are rendered as a native interactive tab.".into(),
        };
        // The full original transcript remains available through history/export.
        // Bound work per paint; explicit tail clipping is visible to the reader.
        let text = if matches!(target, Target::Conversation) && text.len() > 64 * 1024 {
            format!(
                "[display tail; use /history or export for full records]\n{}",
                aw::presentation::tail_text(&text, 64 * 1024)
            )
        } else {
            text
        };
        if matches!(
            target,
            Target::File { .. } | Target::SessionTree | Target::Diff { .. }
        ) {
            text.lines()
                .take(8193)
                .map(aw_workspace::editor::display)
                .collect()
        } else {
            wrap(&text, width.max(1))
        }
    }
    pub(super) fn rendered_lines(
        &mut self,
        id: Id,
        target: &Target,
        width: u16,
        conversation: Option<&[Line<'_>]>,
    ) -> Arc<Vec<String>> {
        if matches!(target, Target::AgentView { .. }) {
            return self.agent_view_plain(id);
        }
        let revision = match target {
            Target::File { .. } => self.file_revision,
            Target::Diff { .. } => self.git.revision,
            Target::Settings => 0,
            _ => self.snapshot.generation,
        };
        if let Some(c) = self.rendered.get(&id) {
            if c.target == *target && c.width == width && c.revision == revision {
                return c.lines.clone();
            }
        }
        let (mut lines, activity_links, activity_files) = if let Some(transcript) = conversation {
            (
                crate::tui::markdown::plain_lines(transcript),
                Vec::new(),
                Vec::new(),
            )
        } else if matches!(target, Target::Activity) {
            let rows = self.activity_rows(width);
            (rows.lines, rows.links, rows.file_links)
        } else {
            (self.content_lines(target, width), Vec::new(), Vec::new())
        };
        if lines.len() > 8192 && *target != Target::Conversation {
            lines.truncate(8192);
            lines.push("[View limited to 8192 rows; source/history is not modified.]".into());
        }
        if let Some(find) = self.find.get_mut(&id).filter(|s| !s.query.is_empty()) {
            let showing = self
                .layout
                .active(self.layout.focused)
                .is_some_and(|tab| tab.id == id)
                && self.notice == find.notice();
            find.reindex(&lines);
            if showing {
                self.notice = find.notice();
            }
        }
        while self.rendered.len() >= 8 {
            if let Some(old) = self.rendered.keys().find(|key| **key != id).copied() {
                self.rendered.remove(&old);
            } else {
                break;
            }
        }
        let lines = Arc::new(lines);
        self.rendered.insert(
            id,
            Rendered {
                target: target.clone(),
                width,
                revision,
                activity_links,
                activity_files,
                lines: lines.clone(),
            },
        );
        lines
    }
    pub(super) fn tab_dirty(&self, target: &Target) -> bool {
        match target {
            Target::Conversation => !self.draft.is_empty() || !self.recovery.is_empty(),
            Target::Diff { review } => self
                .git
                .comments
                .get(review)
                .is_some_and(|comments| !comments.is_empty()),
            Target::Activity => self.snapshot.busy || !self.snapshot.live_tools.is_empty(),
            _ => false,
        }
    }

    fn family_main(&self, session: &str) -> Option<&str> {
        self.snapshot.store_id.as_ref()?;
        let saved = self.snapshot.sessions.iter().find(|s| s.id == session)?;
        Some(&session_nav::main_branch(saved)?.id)
    }

    fn draw_agent_sidecar(&mut self, frame: &mut Frame<'_>, tab: Id, mut area: Rect) -> u16 {
        if area.width < 14 || area.height < 2 {
            return 0;
        }
        let Some(anchor) = self.family_anchor(tab) else {
            return 0;
        };
        let session_nav::Family { parent, children } = session_nav::family(
            &self.snapshot.sessions,
            &self.snapshot.subagents,
            anchor,
            false,
        );
        if parent.is_none() && children.is_empty() {
            return 0;
        }
        let writer = self.layout.tabs[&tab].target == Target::Conversation;
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let mut rows = Vec::<(Option<String>, Line<'static>)>::new();
        const INSPECT: &str = "Inspect Main";
        const RESUME: &str = "Resume Main";
        // Reserve whole labels plus right_label's gaps; drop Resume first.
        let mut content = usize::from(area.width);
        let mut reserve = |label: &str| {
            if content < 14 + label.width() + 2 {
                return false;
            }
            content -= label.width() + 2;
            true
        };
        let inspect = reserve(INSPECT);
        let resume = writer && inspect && reserve(RESUME);

        if let Some(parent) = parent {
            rows.push((
                Some(parent.id.clone()),
                Line::from(vec![
                    Span::styled("↑ ", Style::default().fg(palette.muted)),
                    Span::styled(
                        truncate_cells(&aw_editor::display(&parent.title), content - 2),
                        Style::default().fg(palette.foreground),
                    ),
                ]),
            ));
        }

        for (session, child) in children.into_iter().take(6) {
            let title = aw_editor::display(&session.title);
            let (icon, color) = match child.state.as_str() {
                "running" => ("●", palette.accent),
                "completed" => ("✓", palette.success),
                "failed" | "interrupted" => ("!", palette.danger),
                "cancelled" => ("×", palette.muted),
                _ => ("○", palette.muted),
            };
            let mut mode = format!("recorded {}", child.state);
            if child.tool_mode != "off" {
                mode.push_str(&format!(" · {} · isolated", child.tool_mode));
            }
            let mut line = Line::from(vec![
                Span::styled(format!("  {icon} "), Style::default().fg(color)),
                Span::styled(truncate_cells(&title, content - 4), palette.text_style()),
            ]);
            let quiet = Style::default().fg(palette.muted);
            let fits = line.width() + 3 + mode.width() <= content;
            if fits {
                line.spans.push(Span::styled(format!(" · {mode}"), quiet));
            }
            rows.push((Some(session.id.clone()), line));
            if !fits {
                rows.push((None, Line::styled(format!("    {mode}"), quiet)));
            }
        }

        let height = area.height;
        let mut title = "Subagents".to_owned();
        let mut detail = None;
        if let Some(budget) = self.snapshot.delegation_budget.as_ref().filter(|_| writer) {
            title.push_str(&format!(
                " {} {}/{}",
                budget.state, budget.children_created, budget.max_children_created
            ));
            let counts = format!(
                "active {}/{} · calls {}/{}",
                budget.active_children,
                budget.max_active_children,
                budget.model_attempts_started,
                budget.max_model_attempts
            );
            if title.width() + counts.width() + 3 <= usize::from(area.width) {
                title.push_str(&format!(" · {counts}"));
            } else if height >= 3 {
                detail = Some(counts);
            }
        }
        frame.render_widget(
            Paragraph::new(title).style(palette.text_style().add_modifier(Modifier::BOLD)),
            chrome::take_rows(&mut area, 1),
        );
        if let Some(detail) = detail {
            frame.render_widget(
                Paragraph::new(detail).style(Style::default().fg(palette.muted)),
                chrome::take_rows(&mut area, 1),
            );
        }
        for (session, line) in rows.into_iter().take(usize::from(area.height)) {
            let mut row = chrome::take_rows(&mut area, 1);
            if let Some(session) = session.filter(|_| inspect) {
                if let Some(branch) = self.family_main(&session).map(str::to_owned) {
                    let link = FamilyLink {
                        tab,
                        layout: self.layout_generation,
                        snapshot: self.snapshot.generation,
                        session,
                        branch,
                        resume: false,
                    };
                    if resume {
                        self.right_label(
                            frame,
                            &mut row,
                            RESUME,
                            Some(Hit::AgentSession(FamilyLink {
                                resume: true,
                                ..link.clone()
                            })),
                        );
                    }
                    self.right_label(frame, &mut row, INSPECT, Some(Hit::AgentSession(link)));
                } else {
                    self.right_label(frame, &mut row, "Unavailable", None);
                }
            }
            frame.render_widget(line, row);
        }
        height - area.height
    }

    pub(super) fn open_settings(&mut self) {
        self.open(Target::Settings);
        self.settings.get_or_insert_with(SettingsState::default);
        self.input = false;
    }

    pub(super) fn text_point_for(&self, tab: Id, column: u16, row: u16) -> Option<TextPoint> {
        let view = self.selectable_views.get(&tab)?;
        if view.area.width == 0 || view.area.height == 0 || view.lines.is_empty() {
            return None;
        }
        let local_row = row
            .saturating_sub(view.area.y)
            .min(view.area.height.saturating_sub(1));
        let local_col = column
            .saturating_sub(view.area.x)
            .min(view.area.width.saturating_sub(1));
        let line_index = usize::from(local_row).min(view.lines.len().saturating_sub(1));
        let line = &view.lines[line_index];
        let width = UnicodeWidthStr::width(line.as_str());
        let col = view
            .horizontal
            .saturating_add(usize::from(local_col))
            .min(width);
        Some(TextPoint {
            line: view.start_line.saturating_add(line_index),
            col,
        })
    }

    pub(super) fn selection_text(&self) -> Option<String> {
        let selection = self.text_selection.as_ref()?;
        if self
            .layout
            .tabs
            .get(&selection.tab)
            .is_some_and(|tab| matches!(tab.target, Target::AgentView { .. }))
            && !self.agent_view_fresh(selection.tab)
        {
            return None;
        }
        let view = self.selectable_views.get(&selection.tab)?;
        let (first, last) = if selection.anchor <= selection.current {
            (selection.anchor, selection.current)
        } else {
            (selection.current, selection.anchor)
        };
        if first == last {
            return None;
        }
        if first.line < view.start_line
            || last.line >= view.start_line.saturating_add(view.lines.len())
        {
            return None;
        }
        let mut out = String::new();
        for line_no in first.line..=last.line {
            let line = &view.lines[line_no - view.start_line];
            let width = UnicodeWidthStr::width(line.as_str());
            let start = if line_no == first.line { first.col } else { 0 };
            let end = if line_no == last.line {
                last.col.saturating_add(1).min(width)
            } else {
                width
            };
            let (_, piece) = cell_slice(line, start.min(width), end.min(width));
            if line_no > first.line {
                out.push('\n');
            }
            out.push_str(&piece);
        }
        (!out.is_empty()).then_some(out)
    }

    pub(super) fn copy_selection(&mut self) -> bool {
        let Some(text) = self.selection_text() else {
            return false;
        };
        match copy_osc52(&text) {
            Ok(()) => {
                self.notice = format!("Copied {} characters", text.chars().count());
                true
            }
            Err(error) => {
                self.notice = format!("Clipboard copy failed: {error}");
                false
            }
        }
    }

    pub(super) fn draw_text_selection(&self, frame: &mut Frame<'_>, tab: Id, style: Style) {
        let Some(selection) = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.tab == tab)
            .or_else(|| self.saved_selections.get(&tab))
        else {
            return;
        };
        let Some(view) = self.selectable_views.get(&tab) else {
            return;
        };
        let (first, last) = if selection.anchor <= selection.current {
            (selection.anchor, selection.current)
        } else {
            (selection.current, selection.anchor)
        };
        if first == last {
            return;
        }
        let visible_left = view.horizontal;
        let visible_right = visible_left.saturating_add(usize::from(view.area.width));
        for (offset, line) in view.lines.iter().enumerate() {
            let line_no = view.start_line.saturating_add(offset);
            if line_no < first.line || line_no > last.line {
                continue;
            }
            let width = UnicodeWidthStr::width(line.as_str());
            let selected_start = if line_no == first.line { first.col } else { 0 };
            let selected_end = if line_no == last.line {
                last.col.saturating_add(1).min(width)
            } else {
                width
            };
            let clipped_start = selected_start.max(visible_left).min(visible_right);
            let clipped_end = selected_end.max(visible_left).min(visible_right);
            if clipped_end <= clipped_start {
                continue;
            }
            let (actual_start, piece) = cell_slice(line, clipped_start, clipped_end);
            if piece.is_empty() {
                continue;
            }
            let x = view
                .area
                .x
                .saturating_add((actual_start.saturating_sub(visible_left)) as u16);
            let max_width = view
                .area
                .x
                .saturating_add(view.area.width)
                .saturating_sub(x);
            let width = (UnicodeWidthStr::width(piece.as_str()) as u16).min(max_width);
            if width == 0 {
                continue;
            }
            frame.render_widget(
                Paragraph::new(Span::styled(piece, style)),
                Rect {
                    x,
                    y: view.area.y.saturating_add(offset as u16),
                    width,
                    height: 1,
                },
            );
        }
    }

    // Use the same post-header rectangle as terminals::draw. No entry for a
    // folded or undersized view; a duplicate view cannot outvote the owner.
    pub(super) fn terminal_sizes(&self) -> BTreeMap<&str, (u16, u16)> {
        let focused = self.layout.active(self.layout.focused).map(|t| t.id);
        let mut sizes = BTreeMap::new();
        for (id, area) in &self.terminal_areas {
            let Some(Target::Terminal { terminal }) = self.layout.tabs.get(id).map(|t| &t.target)
            else {
                continue;
            };
            if area.width >= 4 && area.height >= 3 {
                let size = ((area.height - 1).min(120), area.width.min(300));
                if Some(*id) == focused {
                    sizes.insert(terminal.as_str(), size);
                } else {
                    sizes.entry(terminal.as_str()).or_insert(size);
                }
            }
        }
        sizes
    }

    fn resize_visible_terminals(&self) {
        if let Some(pool) = &self.terminal_pool {
            for (id, (rows, cols)) in self.terminal_sizes() {
                if matches!(
                    pool.dock_mode(id),
                    Some(
                        super::super::terminal_control::Mode::Local
                            | super::super::terminal_control::Mode::Offered
                    )
                ) {
                    let _ = pool.resize_local(id, rows, cols);
                }
            }
        }
    }

    pub(in crate::workspace) fn draw(&mut self, frame: &mut Frame<'_>) {
        self.can_submit = false;
        self.terminal_areas.clear();
        self.hit_regions.clear();
        self.selectable_views.clear();
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let area = frame.area();
        frame.render_widget(Block::default().style(palette.base_style()), area);
        if let Some(confirm) = &mut self.terminal_confirmation {
            confirm.draw(frame, area, palette.warning);
            return;
        }
        if area.height < 4 || area.width < 8 {
            return;
        }
        if self.center.is_open() {
            self.draw_center(frame, area);
            return;
        }
        let state = if self.snapshot.needs_inspection {
            "inspect"
        } else if self.snapshot.busy {
            "running"
        } else if self.snapshot.state_pending {
            "saving"
        } else {
            "ready"
        };
        let context = StatusContext {
            model: self.snapshot.model_label().into(),
            profile: self.snapshot.profile.clone(),
            provider: self.snapshot.provider.clone(),
            effort: self.snapshot.effort.clone(),
            directory: self.snapshot.root.clone(),
            agent: if self.snapshot.before_first_turn() {
                String::new()
            } else {
                self.snapshot
                    .session_title
                    .clone()
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| self.snapshot.branch.clone())
            },
            branch: self.snapshot.branch.clone(),
            tools: self.snapshot.tools.clone(),
            session: self
                .snapshot
                .session
                .clone()
                .unwrap_or_else(|| "memory".into()),
            state: state.into(),
            session_tps: self.snapshot.session_tps,
        };
        let status_lines = extensions::project_status(
            Slot::FullscreenStatus,
            &self.ui_config,
            &context,
            self.snapshot.performance.as_ref(),
            area.width,
        );
        let below_status = extensions::project_status(
            Slot::BelowStatus,
            &self.ui_config,
            &context,
            None,
            area.width,
        );
        let below_rows = below_status.len().min(2) as u16;
        let status_rows = status_lines.len().min(6) as u16;
        let activity_return = self.activity_return();
        let show_notice = self.search.is_some()
            || activity_return.is_some()
            || self.snapshot.busy
            || !self.notice.is_empty()
            || self.snapshot.needs_inspection
            || (!self.snapshot.status.is_empty()
                && self.snapshot.status != "Workspace opened without a new model request.");
        let footer_rows = status_rows + below_rows + u16::from(show_notice);
        if area.height <= footer_rows.saturating_add(1) {
            return;
        }
        // At narrow widths preserve the existing workspace pane minimums.
        // Side regions render only if explicitly configured and wide enough;
        // they are not new invisible panes or a second toolbar.
        let side_width = if area.width >= 80 {
            (area.width / 5).clamp(16, 24)
        } else {
            0
        };
        let left_status = extensions::project_status(
            Slot::LeftStatus,
            &self.ui_config,
            &context,
            None,
            side_width,
        );
        let right_status = extensions::project_status(
            Slot::RightStatus,
            &self.ui_config,
            &context,
            None,
            side_width,
        );
        let left_width = if !left_status.is_empty() {
            side_width
        } else {
            0
        };
        let right_width = if !right_status.is_empty() {
            side_width
        } else {
            0
        };
        let title_rows = u16::from(area.height >= 10) + u16::from(area.height >= 22);
        let body_height = area.height.saturating_sub(footer_rows + title_rows);
        let body = ModelRect {
            x: area.x + left_width,
            y: area.y + title_rows,
            width: area.width - left_width - right_width,
            height: body_height,
        };
        let hide_explorer = self.explorer_placement == ExplorerPlacement::Hidden;
        let mut projected_layout = None;
        if hide_explorer {
            let mut layout = self.layout.clone();
            if let Some(navigator) = self.explorer_pane() {
                let _ = layout.apply(Action::ClosePane(navigator));
            }
            if layout.panes.contains_key(&self.layout.focused) {
                let _ = layout.apply(Action::Focus(self.layout.focused));
            } else if let Some(group) = layout.groups().first().copied() {
                let _ = layout.apply(Action::Focus(group));
            }
            projected_layout = Some(layout);
        }
        let geometry_layout = projected_layout.as_ref().unwrap_or(&self.layout);
        let focus_only = body.width < 92
            || body.height < 12
            || (self.maximized && !self.reviewing(self.layout.focused));
        if let Ok(geometry) = geometry_layout.geometry(body, focus_only) {
            if title_rows != 0 {
                self.draw_title(
                    frame,
                    Rect {
                        height: title_rows,
                        ..area
                    },
                    geometry.hidden > 0 || hide_explorer,
                );
            }
            self.chrome.folded = geometry.hidden > 0;
            let tab_labels = self.tab_labels();
            for item in &geometry.visible {
                let rect = Rect {
                    x: item.area.x,
                    y: item.area.y,
                    width: item.area.width,
                    height: item.area.height,
                };
                self.draw_pane(
                    frame,
                    item.pane,
                    Self::pane_content_area(rect, &geometry.visible),
                    &tab_labels,
                );
            }
            self.record_dividers(&geometry.visible);
            // The separator is exactly the hit-tested resize cell, never a
            // second perimeter stealing a neighboring content column/row.
            for region in &self.hit_regions {
                let Hit::Divider { axis, .. } = region.hit else {
                    continue;
                };
                let symbol = match axis {
                    Axis::Columns => "│",
                    Axis::Rows => "─",
                };
                for y in region.area.y..region.area.bottom() {
                    for x in region.area.x..region.area.right() {
                        frame.buffer_mut()[(x, y)]
                            .set_symbol(symbol)
                            .set_style(Style::default().fg(palette.faint));
                    }
                }
            }
            if left_width > 0 {
                frame.render_widget(
                    Paragraph::new(left_status.clone()).style(Style::default().fg(palette.muted)),
                    Rect {
                        x: area.x,
                        y: body.y,
                        width: left_width,
                        height: body_height,
                    },
                );
            }
            if right_width > 0 {
                frame.render_widget(
                    Paragraph::new(right_status.clone()).style(Style::default().fg(palette.muted)),
                    Rect {
                        x: area.x + area.width - right_width,
                        y: body.y,
                        width: right_width,
                        height: body_height,
                    },
                );
            }
            if below_rows > 0 {
                frame.render_widget(
                    Paragraph::new(
                        below_status
                            .iter()
                            .take(usize::from(below_rows))
                            .cloned()
                            .collect::<Vec<_>>(),
                    )
                    .style(Style::default().fg(palette.muted)),
                    Rect {
                        x: area.x,
                        y: body.y + body_height,
                        width: area.width,
                        height: below_rows,
                    },
                );
            }

            frame.render_widget(
                Paragraph::new(
                    status_lines
                        .iter()
                        .take(usize::from(status_rows))
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                Rect {
                    x: area.x,
                    y: area.y + area.height - footer_rows + below_rows,
                    width: area.width,
                    height: status_rows,
                },
            );

            let notice = Rect::new(
                area.x,
                area.bottom() - 1,
                area.width,
                u16::from(show_notice),
            );
            if let Some(search) = &self.search {
                let (label, count) = match search.target {
                    SearchTarget::Navigator { .. } => ("Filter ", String::new()),
                    SearchTarget::Main { tab } => (
                        "Find ",
                        if search.editor.is_empty() {
                            String::new()
                        } else if self.find_cancel.contains_key(&tab) {
                            "Searching…".into()
                        } else {
                            self.find
                                .get(&tab)
                                .map(FindState::position)
                                .unwrap_or_default()
                        },
                    ),
                };
                let mut field = notice;
                if usize::from(field.width) >= label.len() + 4 {
                    frame.render_widget(Span::styled(label, palette.muted), field);
                    field.x += label.len() as u16;
                    field.width -= label.len() as u16;
                }
                if !count.is_empty() && usize::from(field.width) >= count.width() + 12 {
                    field.width -= count.width() as u16 + 1;
                    frame.render_widget(
                        Line::from(count).right_aligned().style(palette.muted),
                        notice,
                    );
                }
                palette::menu::field(
                    frame,
                    field,
                    palette,
                    &search.editor,
                    "Type to search",
                    None,
                );
            } else {
                let now = self.notice.is_empty()
                    && (self.snapshot.needs_inspection
                        || (self.snapshot.busy && activity_return.is_none()));
                let hint = if !self.notice.is_empty() {
                    self.notice.clone()
                } else if self.snapshot.needs_inspection {
                    "Inspection required before more model work · F1 for actions".into()
                } else if let Some((_, turn)) = activity_return {
                    format!("Turn {turn} · Esc Back to Activity · i Message")
                } else if self.snapshot.busy {
                    self.foreground_status()
                } else {
                    self.snapshot.status.clone()
                };
                let mut row = Line::default();
                if now {
                    let color = if self.snapshot.needs_inspection {
                        palette.warning
                    } else {
                        palette.accent
                    };
                    row.push_span(Span::styled("  Now ›  ", Style::default().fg(color)));
                    self.hit(notice, Hit::Control(Control::Now));
                }
                row.push_span(Span::styled(
                    aw_workspace::editor::display(&hint),
                    Style::default().fg(palette.muted),
                ));
                frame.render_widget(Paragraph::new(row), notice);
            }
        }
        if self.palette.is_some() {
            self.draw_palette(frame, area);
        }
    }
    pub(super) fn draw_navigator(
        &mut self,
        frame: &mut Frame<'_>,
        id: Id,
        kind: Navigator,
        mut rows: Rect,
    ) {
        if rows.is_empty() {
            return;
        }
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let peeking = kind == Navigator::Git
            && self
                .git
                .panes
                .get(&id)
                .is_some_and(|nav| nav.peek_info().is_some());
        if !peeking
            && kind != Navigator::Sessions
            && rows.height >= 5
            && rows.width >= 14
            && self.snapshot.session.is_none()
            && self.snapshot.turns.is_empty()
        {
            let row = Rect { height: 1, ..rows };
            if self.can_start_here(id) {
                self.link(frame, row, "s Start here · local", Control::StartHere(id));
            } else {
                frame.render_widget(
                    Paragraph::new("Browse only").style(Style::default().fg(palette.muted)),
                    row,
                );
            }
            rows.y += 1;
            rows.height -= 1;
        }
        if kind == Navigator::Git {
            if rows.height > 0 {
                let label = self
                    .layout
                    .git_context_for(id)
                    .map(|context| self.git_context_label(context))
                    .unwrap_or_else(|| "Git unavailable".into());
                frame.render_widget(
                    Paragraph::new(truncate_cells(&label, usize::from(rows.width)))
                        .style(Style::default().fg(palette.muted)),
                    Rect { height: 1, ..rows },
                );
                rows.y += 1;
                rows.height = rows.height.saturating_sub(1);
            }
            if peeking && self.draw_git_peek(frame, id, &mut rows) {
                return;
            }
            let (mode, display, info, items, selected) = {
                let nav = self.git.panes.entry(id).or_default();
                let items = nav.rows();
                let selected = nav.selected.min(items.len().saturating_sub(1));
                let info = if nav.pending.is_some() {
                    "Working…"
                } else if !nav.notice.is_empty() {
                    &nav.notice
                } else if nav.repo.is_some() {
                    match items.get(selected).map(|row| &row.item) {
                        Some(git::Item::Change(change)) => match change.group {
                            aw_git::ChangeGroup::Staged => "Enter  Staged diff",
                            aw_git::ChangeGroup::Unstaged => "Enter  Unstaged diff",
                            aw_git::ChangeGroup::Untracked => "Enter  Untracked diff",
                            aw_git::ChangeGroup::Conflicts => "Enter  Conflict diff",
                        },
                        Some(git::Item::Worktree(_)) => "Enter  Open worktree",
                        Some(git::Item::Branch(_)) => "Enter  Compare",
                        Some(git::Item::Snapshot(_)) => "Enter  Open",
                        Some(_) => "Enter  Toggle",
                        None if !nav.filter.is_empty() => "No matches",
                        None if peeking => "Empty directory",
                        None if nav.mode == git::Mode::Changes => "No changes",
                        None => "No entries",
                    }
                } else {
                    "Git not loaded"
                };
                (
                    nav.mode,
                    nav.display,
                    truncate_cells(
                        &aw_workspace::editor::display(info),
                        usize::from(rows.width),
                    ),
                    items,
                    selected,
                )
            };
            if !peeking && rows.height > 0 {
                let mode_area = rows;
                let display_toggle =
                    (mode == git::Mode::Changes && mode_area.width >= 4).then(|| Rect {
                        x: mode_area.x + mode_area.width - 2,
                        y: mode_area.y,
                        width: 2,
                        height: 1,
                    });
                let modes_area = Rect {
                    width: mode_area
                        .width
                        .saturating_sub(display_toggle.map_or(0, |area| area.width)),
                    ..mode_area
                };
                let modes = [
                    (git::Mode::Changes, "Changes"),
                    (git::Mode::Worktrees, "Worktrees"),
                    (git::Mode::Branches, "Branches"),
                ];
                let (mode_hits, consumed) = draw_segmented_control(
                    frame,
                    modes_area,
                    &modes,
                    mode,
                    palette.success,
                    palette.muted,
                );
                for (area, candidate) in mode_hits {
                    self.hit(
                        area,
                        Hit::GitMode {
                            pane: id,
                            mode: candidate,
                        },
                    );
                }
                if let Some(toggle) = display_toggle {
                    let next = if display == git::Display::Tree {
                        git::Display::List
                    } else {
                        git::Display::Tree
                    };
                    frame.render_widget(
                        Paragraph::new(format!(" {}", Self::git_display_icon(display)))
                            .style(Style::default().fg(palette.muted)),
                        toggle,
                    );
                    self.hit(
                        toggle,
                        Hit::GitDisplay {
                            pane: id,
                            display: next,
                        },
                    );
                }
                rows.y = rows.y.saturating_add(consumed);
                rows.height = rows.height.saturating_sub(consumed);
            }
            if !peeking && mode == git::Mode::Branches && self.git.can_peek(id) && rows.height > 2 {
                let mut actions = chrome::take_rows(&mut rows, 1);
                if !items.is_empty() {
                    self.link(
                        frame,
                        actions,
                        "v View",
                        Control::GitBrowse(id, git_views::Browse::Branch),
                    );
                    actions.x = actions.x.saturating_add(8);
                    actions.width = actions.width.saturating_sub(8);
                }
                self.link(
                    frame,
                    actions,
                    "H HEAD",
                    Control::GitBrowse(id, git_views::Browse::Head),
                );
            } else if !peeking && mode == git::Mode::Changes {
                self.draw_change_links(frame, id, &mut rows, items.get(selected));
            }
            if rows.height > 0 {
                frame.render_widget(
                    Paragraph::new(info).style(Style::default().fg(palette.muted)),
                    Rect { height: 1, ..rows },
                );
                rows.y += 1;
                rows.height = rows.height.saturating_sub(1);
            }
            let git_filter = self
                .git
                .panes
                .get(&id)
                .map(|nav| nav.filter.clone())
                .unwrap_or_default();
            if !git_filter.is_empty() && rows.height > 0 {
                frame.render_widget(
                    Paragraph::new(format!("filter: {git_filter}"))
                        .style(Style::default().fg(palette.muted)),
                    Rect { height: 1, ..rows },
                );
                rows.y += 1;
                rows.height = rows.height.saturating_sub(1);
            }
            let mut state = ListState::default();
            if !items.is_empty() {
                self.git.panes.entry(id).or_default().selected = selected;
                state.select(Some(selected));
            }
            frame.render_stateful_widget(
                List::new(
                    items
                        .iter()
                        .map(|row| {
                            let style = match &row.item {
                                git::Item::Heading(key) => {
                                    // Git state uses semantic palette roles in
                                    // System/Light/Dark, never fixed bright ANSI
                                    // colors that vanish on light terminals.
                                    let color = if key.contains("Conflicts") {
                                        palette.danger
                                    } else if key.contains("Staged") {
                                        palette.accent
                                    } else if key.contains("Untracked") {
                                        palette.success
                                    } else {
                                        palette.warning
                                    };
                                    Style::default().fg(color).add_modifier(Modifier::BOLD)
                                }
                                git::Item::Folder(_) => Style::default().fg(palette.accent),
                                git::Item::Change(change) => {
                                    let color = match change.code {
                                        'A' | '?' => palette.success,
                                        'D' => palette.danger,
                                        'M' => palette.warning,
                                        'R' | 'C' => palette.accent,
                                        _ => palette.foreground,
                                    };
                                    Style::default().fg(color)
                                }
                                #[cfg(all(feature = "net", feature = "surfaces"))]
                                git::Item::Remote(selection) => {
                                    let color = match selection.item.status.as_deref() {
                                        Some("A" | "?") => palette.success,
                                        Some("D") => palette.danger,
                                        Some("M") => palette.warning,
                                        Some("R" | "C" | "existing" | "locked") => palette.accent,
                                        Some("current") => palette.success,
                                        _ => palette.foreground,
                                    };
                                    Style::default().fg(color)
                                }
                                git::Item::Worktree(_) => Style::default().fg(palette.accent),
                                git::Item::Snapshot(_) => Style::default().fg(palette.foreground),
                                git::Item::Branch(branch) => {
                                    if branch.current {
                                        Style::default()
                                            .fg(palette.success)
                                            .add_modifier(Modifier::BOLD)
                                    } else {
                                        Style::default().fg(palette.muted)
                                    }
                                }
                            };
                            ListItem::new(row.label.clone()).style(style)
                        })
                        .collect::<Vec<_>>(),
                )
                .highlight_style(palette.selected_style()),
                rows,
                &mut state,
            );
            let visible_start = state.offset();
            draw_scroll_indicator(
                frame,
                rows,
                items.len(),
                usize::from(rows.height),
                visible_start,
                palette,
            );
            for (offset, _) in items
                .iter()
                .skip(visible_start)
                .take(usize::from(rows.height))
                .enumerate()
            {
                self.hit(
                    Rect {
                        x: rows.x,
                        y: rows.y + offset as u16,
                        width: rows.width,
                        height: 1,
                    },
                    Hit::NavigatorRow {
                        pane: id,
                        kind,
                        row: visible_start + offset,
                    },
                );
            }
            return;
        }

        self.nav.entry((id, kind)).or_default();

        if kind == Navigator::Files && rows.height > 0 {
            if self.nav[&(id, kind)].touched.active {
                return self.draw_touched(frame, id, rows);
            }
            if cfg!(target_os = "linux")
                && (self.pane_activity(id).is_some()
                    || self.layout.files_scope_for(id) == Some(&ScopeId::launch())
                        && !self.snapshot.turns.is_empty())
                && rows.height >= 3
            {
                self.file_filters(frame, id, chrome::take_rows(&mut rows, 1));
            }
            let (display, directory, filter) = {
                let state = self.nav.entry((id, Navigator::Files)).or_default();
                (state.display, state.directory.clone(), state.filter.clone())
            };
            let toggle = Rect {
                x: rows.x + rows.width.saturating_sub(2),
                y: rows.y,
                width: 2.min(rows.width),
                height: 1,
            };
            let root = self
                .layout
                .files_scope_for(id)
                .map(|scope| {
                    if *scope == ScopeId::launch() {
                        let name = self.root.file_name().unwrap_or(self.root.as_os_str());
                        let label = format!(
                            "All files · {}",
                            aw_workspace::editor::display(&name.to_string_lossy())
                        );
                        if label.width() + 2 <= usize::from(rows.width) {
                            label
                        } else {
                            "All files".into()
                        }
                    } else {
                        self.file_scope_label(scope)
                    }
                })
                .unwrap_or_else(|| "unavailable folder".into());
            let cwd = if directory.is_empty() {
                root
            } else {
                format!("{}/{}", root.trim_end_matches('/'), directory)
            };
            frame.render_widget(
                Paragraph::new(truncate_cells(
                    &cwd,
                    usize::from(rows.width.saturating_sub(toggle.width)),
                ))
                .style(Style::default().fg(palette.muted)),
                Rect {
                    width: rows.width.saturating_sub(toggle.width),
                    height: 1,
                    ..rows
                },
            );
            let next = if display == NavDisplay::Tree {
                NavDisplay::List
            } else {
                NavDisplay::Tree
            };
            frame.render_widget(
                Paragraph::new(format!(" {}", Self::nav_display_icon(display)))
                    .style(Style::default().fg(palette.muted)),
                toggle,
            );
            self.hit(
                toggle,
                Hit::NavigatorDisplay {
                    pane: id,
                    kind,
                    display: next,
                },
            );
            rows.y += 1;
            rows.height = rows.height.saturating_sub(1);
            if !filter.is_empty() && rows.height > 0 {
                frame.render_widget(
                    Paragraph::new(format!("filter: {filter}"))
                        .style(Style::default().fg(palette.muted)),
                    Rect { height: 1, ..rows },
                );
                rows.y += 1;
                rows.height = rows.height.saturating_sub(1);
            }
        } else if kind == Navigator::Sessions && rows.height > 0 {
            let filter = &self.nav[&(id, kind)].filter;
            if !filter.is_empty() {
                frame.render_widget(
                    Paragraph::new(format!(" / {filter}"))
                        .style(Style::default().fg(palette.muted)),
                    chrome::take_rows(&mut rows, 1),
                );
            }
        }

        let items = if kind == Navigator::Files {
            let state = self
                .nav
                .get(&(id, Navigator::Files))
                .expect("files navigator state exists");
            Self::file_rows(state)
        } else {
            self.session_rows(id)
        };
        let selected = {
            let state = self.nav.entry((id, kind)).or_default();
            if items.is_empty() {
                state.selected = 0;
                None
            } else {
                state.selected = state.selected.min(items.len() - 1);
                Some(state.selected)
            }
        };
        if kind == Navigator::Sessions && items.is_empty() && !rows.is_empty() {
            let state = &self.nav[&(id, kind)];
            let label = if self.snapshot.state_pending {
                "Loading sessions…"
            } else if !state.filter.is_empty() {
                "No matches"
            } else {
                match state.session_scope {
                    SessionScope::User => "No saved sessions",
                    SessionScope::Archived => "Archive is empty",
                    SessionScope::Autonomous => "No automated sessions",
                }
            };
            if !self.snapshot.state_pending
                && state.filter.is_empty()
                && state.display == NavDisplay::Tree
                && state.session_scope == SessionScope::User
                && self.snapshot.before_first_turn()
                && rows.height >= 4
            {
                let start = chrome::take_rows(&mut rows, 2);
                frame.render_widget(
                    Paragraph::new(" New conversation\n   └─ New draft")
                        .style(palette.text_style()),
                    start,
                );
                self.hit(start, Hit::NewConversation);
                chrome::take_rows(&mut rows, 1);
            }
            frame.render_widget(
                Paragraph::new(format!(" {label}")).style(Style::default().fg(palette.muted)),
                rows,
            );
            return;
        }
        let session_list = kind == Navigator::Sessions
            && self
                .nav
                .get(&(id, Navigator::Sessions))
                .is_some_and(|state| state.display == NavDisplay::List);
        if session_list {
            let (multi_select, selected_sessions) = self
                .nav
                .get(&(id, Navigator::Sessions))
                .map(|state| (state.multi_select, state.selected_sessions.clone()))
                .unwrap_or_default();
            let capacity = usize::from(rows.height / 2).max(1);
            let visible_start = selected
                .map(|selected| selected.saturating_sub(capacity.saturating_sub(1)))
                .unwrap_or(0)
                .min(items.len().saturating_sub(capacity));
            let active_session = self.snapshot.session.clone();
            let active_branch = self.snapshot.branch_id.clone();

            for (offset, row) in items.iter().skip(visible_start).take(capacity).enumerate() {
                let y = rows.y.saturating_add((offset as u16).saturating_mul(2));
                if y >= rows.bottom() {
                    break;
                }
                let item_height = 2.min(rows.bottom().saturating_sub(y));
                let rect = Rect {
                    x: rows.x,
                    y,
                    width: rows.width,
                    height: item_height,
                };
                let session_id = navigator_session_id(&row.item);
                let checked = session_id.is_some_and(|session| selected_sessions.contains(session));
                let active = session_id.is_some_and(|session| {
                    active_session.as_deref() == Some(session)
                        && navigator_branch(&row.item)
                            .is_none_or(|branch| Some(branch) == active_branch.as_deref())
                });
                let prefix = if multi_select {
                    if checked {
                        "☑ "
                    } else {
                        "☐ "
                    }
                } else if active {
                    "› "
                } else {
                    "  "
                };
                let saved =
                    session_id.and_then(|id| self.snapshot.sessions.iter().find(|s| s.id == id));
                let recorded = saved.and_then(|session| {
                    let root = session_nav::family_branch(session)?;
                    if navigator_branch(&row.item)? != root.id {
                        return None;
                    }
                    self.snapshot
                        .subagents
                        .iter()
                        .find(|e| e.child_session == session.id)
                });
                let notification = recorded.is_some_and(|e| e.state == "completed");
                let running = active && self.snapshot.busy;
                let marker_width = if running {
                    3
                } else if notification {
                    1
                } else {
                    0
                };
                let title_budget = usize::from(
                    rect.width
                        .saturating_sub(marker_width)
                        .saturating_sub(u16::from(marker_width > 0)),
                );
                let title = truncate_cells(
                    &format!("{prefix}{}", aw_workspace::editor::display(&row.label)),
                    title_budget,
                );
                let title_width = UnicodeWidthStr::width(title.as_str()) as u16;
                let gap = rect
                    .width
                    .saturating_sub(title_width)
                    .saturating_sub(marker_width);
                let selected_style =
                    self.layout.focused == id && selected == Some(visible_start + offset);
                let title_style = if selected_style {
                    palette.selected_style()
                } else {
                    Style::default()
                        .fg(if matches!(row.item, NavigatorItem::UnsavedSession) {
                            palette.muted
                        } else {
                            palette.accent
                        })
                        .add_modifier(Modifier::BOLD)
                };
                let notify_style = if selected_style {
                    palette.selected_style()
                } else {
                    Style::default().fg(palette.success)
                };
                let progress_elapsed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                let mut first_spans = vec![
                    Span::styled(title, title_style),
                    Span::styled(" ".repeat(usize::from(gap)), title_style),
                ];
                if running {
                    let (a, b, c) = crate::tui::agent_chrome::progress_indicator(progress_elapsed);
                    let active_style = if selected_style {
                        palette.selected_style()
                    } else {
                        Style::default().fg(palette.accent)
                    };
                    let inactive_style = if selected_style {
                        palette.selected_style()
                    } else {
                        Style::default().fg(palette.faint)
                    };
                    for glyph in [a, b, c] {
                        first_spans.push(Span::styled(
                            glyph,
                            if glyph == "▪" {
                                active_style
                            } else {
                                inactive_style
                            },
                        ));
                    }
                } else if notification {
                    first_spans.push(Span::styled("●", notify_style));
                }
                let first = Line::from(first_spans);

                let detail = match saved {
                    Some(session) => {
                        let branch = navigator_branch(&row.item).unwrap_or("main");
                        let mut detail = format!(
                            "  {} · {} turn{} · {}",
                            relative_age(session.updated_at),
                            session.turn_count,
                            if session.turn_count == 1 { "" } else { "s" },
                            branch
                        );
                        if let Some(edge) = recorded {
                            detail.push_str(&format!(" · recorded {}", edge.state));
                        }
                        detail
                    }
                    None => "  unsaved Agent".into(),
                };
                let detail = truncate_cells(&detail, usize::from(rect.width));
                let detail_style = if selected_style {
                    palette.selected_style()
                } else {
                    Style::default().fg(palette.muted)
                };
                let lines = if item_height > 1 {
                    vec![first, Line::styled(detail, detail_style)]
                } else {
                    vec![first]
                };
                frame.render_widget(Paragraph::new(lines), rect);
                self.hit(
                    rect,
                    Hit::NavigatorRow {
                        pane: id,
                        kind,
                        row: visible_start + offset,
                    },
                );
            }
            draw_scroll_indicator(
                frame,
                rows,
                items.len().saturating_mul(2),
                usize::from(rows.height),
                visible_start.saturating_mul(2),
                palette,
            );
        } else {
            let mut list_state = ListState::default();
            list_state.select(selected);
            frame.render_stateful_widget(
                List::new(
                    items
                        .iter()
                        .map(|row| {
                            let style = match &row.item {
                                NavigatorItem::Parent => Style::default().fg(palette.muted),
                                NavigatorItem::File(entry) => match entry.kind {
                                    EntryKind::Directory => Style::default()
                                        .fg(palette.accent)
                                        .add_modifier(Modifier::BOLD),
                                    EntryKind::File => Style::default().fg(palette.foreground),
                                    EntryKind::Unsupported => Style::default().fg(palette.danger),
                                },
                                NavigatorItem::UnsavedSession => Style::default().fg(palette.muted),
                                NavigatorItem::SessionRoot { session }
                                | NavigatorItem::SessionBranch { session, .. } => {
                                    if self.snapshot.session.as_ref() == Some(session)
                                        && navigator_branch(&row.item).is_none_or(|branch| {
                                            Some(branch) == self.snapshot.branch_id.as_deref()
                                        })
                                    {
                                        palette.user_marker_style()
                                    } else {
                                        palette.text_style()
                                    }
                                }
                            };
                            let mut label = aw_workspace::editor::display(&row.label);
                            if let Some(session) = navigator_session_id(&row.item) {
                                let state = &self.nav[&(id, kind)];
                                if state.multi_select {
                                    label.insert_str(
                                        0,
                                        if state.selected_sessions.contains(session) {
                                            "☑ "
                                        } else {
                                            "☐ "
                                        },
                                    );
                                }
                            }
                            ListItem::new(truncate_cells(&label, usize::from(rows.width)))
                                .style(style)
                        })
                        .collect::<Vec<_>>(),
                )
                .highlight_style(if self.layout.focused == id {
                    palette.selected_style()
                } else {
                    Style::default()
                }),
                rows,
                &mut list_state,
            );
            let visible_start = list_state.offset();
            draw_scroll_indicator(
                frame,
                rows,
                items.len(),
                usize::from(rows.height),
                visible_start,
                palette,
            );
            for (offset, _) in items
                .iter()
                .skip(visible_start)
                .take(usize::from(rows.height))
                .enumerate()
            {
                self.hit(
                    Rect {
                        x: rows.x,
                        y: rows.y + offset as u16,
                        width: rows.width,
                        height: 1,
                    },
                    Hit::NavigatorRow {
                        pane: id,
                        kind,
                        row: visible_start + offset,
                    },
                );
            }
        }
    }

    pub(super) fn draw_tab(
        &mut self,
        frame: &mut Frame<'_>,
        id: Id,
        tab_id: Id,
        content_area: Rect,
    ) {
        if content_area.is_empty() {
            return;
        }
        let Some(tab) = self.layout.tabs.get(&tab_id).cloned() else {
            return;
        };
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let focused =
            self.layout.focused == id && self.layout.active(id).is_some_and(|t| t.id == tab_id);
        if let Target::Terminal { terminal } = &tab.target {
            self.terminal_areas.insert(tab.id, content_area);
            let area = content_area;
            if let Some(t) = self.terminal_pool.as_ref().and_then(|p| p.get(terminal)) {
                terminals::draw(
                    frame,
                    area,
                    &t,
                    *self.terminal_scroll.get(&tab.id).unwrap_or(&0),
                    focused
                        && self.palette.is_none()
                        && matches!(
                            self.terminal_pool
                                .as_ref()
                                .and_then(|pool| pool.dock_mode(&t.id)),
                            Some(super::super::terminal_control::Mode::Local)
                                | Some(super::super::terminal_control::Mode::Offered)
                        ),
                    self.terminal_pool
                        .as_ref()
                        .and_then(|pool| pool.dock_mode(&t.id)),
                );
            } else {
                frame.render_widget(Paragraph::new("Terminal not live in this owner. Restoring a layout never launches a shell. Use terminal-start explicitly."),area);
            }
            return;
        }
        if matches!(tab.target, Target::Settings) {
            let area = content_area;
            let settings = self.settings.get_or_insert_with(SettingsState::default);
            settings.draw(frame, area, &self.ui_config);
            self.hit(area, Hit::Settings { group: id });
            return;
        }
        let composer = matches!(tab.target, Target::Conversation) && content_area.height >= 5;
        let slash = if composer && focused && self.input {
            self.snapshot.completions(self.draft.text())
        } else {
            Vec::new()
        };
        let live = self.snapshot.busy.then(|| {
            self.snapshot
                .turn_started
                .map_or(Duration::ZERO, |started| started.elapsed())
        });
        let draft = composer.then(|| {
            crate::tui::composer::Draft::new(&self.draft, content_area, &self.ui_config, true)
        });
        let editor_height = draft.as_ref().map_or(0, |d| {
            (d.rows() + 2 + u16::from(live.is_some())).min(content_area.height - 1)
        });
        let suggestion_height = slash
            .len()
            .min(usize::from(self.ui_config.autocomplete_max_visible))
            .min(usize::from(
                content_area.height.saturating_sub(editor_height + 1),
            )) as u16;
        let ch = editor_height + suggestion_height;
        let mut text_area = Rect {
            height: content_area.height.saturating_sub(ch),
            ..content_area
        };
        let popup = Rect {
            y: text_area.bottom(),
            height: suggestion_height,
            ..content_area
        };
        let start = crate::tui::composer::draw_slash(
            frame,
            popup,
            &slash,
            self.composer.selected,
            &self.ui_config,
            true,
        );
        for index in 0..suggestion_height {
            self.hit(
                Rect {
                    y: popup.y + index,
                    height: 1,
                    ..popup
                },
                Hit::SlashRow {
                    group: id,
                    row: start + usize::from(index),
                },
            );
        }
        if !self.snapshot.subagents.is_empty()
            && matches!(
                tab.target,
                Target::Conversation | Target::AgentView { remote: None, .. }
            )
        {
            let rail = Rect {
                height: text_area.height / 3,
                ..text_area
            };
            let used = self.draw_agent_sidecar(frame, tab.id, rail);
            chrome::take_rows(&mut text_area, used);
        }
        let hunk_row = match tab.target {
            Target::Activity => {
                self.activity_bar(frame, tab.id, &mut text_area);
                None
            }
            Target::AgentView { remote: None, .. } if text_area.height >= 3 => {
                if let Some(status) = self.agent_input_status(tab.id) {
                    frame.render_widget(
                        Paragraph::new(status).style(Style::default().fg(palette.muted)),
                        chrome::take_rows(&mut text_area, 1),
                    );
                }
                None
            }
            Target::File { .. } if text_area.height >= 3 => {
                if let Some(note) = self.file_check_note(id, tab.id) {
                    let mut line = Line::raw(note);
                    if focused {
                        line.push_span(Span::raw(" · Ctrl+R refresh"));
                    }
                    frame.render_widget(
                        Paragraph::new(line).style(Style::default().fg(palette.muted)),
                        chrome::take_rows(&mut text_area, 1),
                    );
                }
                None
            }
            Target::Diff { .. } => self.hunk_bar(frame, tab.id, &mut text_area),
            _ => None,
        };
        let transcript =
            (tab.target == Target::Conversation).then(|| self.transcript(text_area.width));
        let conversation_content = transcript
            .as_ref()
            .map(|projection| projection.lines.as_slice());
        let plain_lines = match tab.target {
            Target::File { .. } | Target::Diff { .. } => None,
            Target::Conversation if self.find.get(&tab.id).is_none_or(|s| s.query.is_empty()) => {
                None
            }
            _ => Some(self.rendered_lines(
                tab.id,
                &tab.target,
                text_area.width,
                conversation_content,
            )),
        };
        let count = match &tab.target {
            Target::Conversation => conversation_content.map_or(0, <[_]>::len),
            Target::File { scope_id, path } => {
                self.file_line_count(&FileKey::new(scope_id.clone(), path.clone()))
            }
            Target::Diff { review } => self.diff_line_count(review),
            _ => plain_lines.as_ref().map_or(0, |lines| lines.len()),
        };
        self.line_counts.insert(tab.id, count);
        if let Some(row) = transcript
            .as_ref()
            .and_then(|projection| self.activity_anchor(tab.id, &projection.starts))
        {
            let viewport = self.scroll.entry(tab.id).or_default();
            viewport.configure(count, usize::from(text_area.height), false);
            viewport.home();
            viewport.scroll(row as isize);
            self.reading.remove(&tab.id);
            self.horizontal.remove(&tab.id);
        }
        let follows_end = tab.target == Target::Conversation
            || (tab.target == Target::Activity && !self.showing_progress());
        let allow_overscroll = matches!(tab.target, Target::File { .. } | Target::Diff { .. });
        let (start, scrollbar_start) = {
            let viewport = self.scroll.entry(tab.id).or_insert_with(|| {
                if follows_end {
                    Viewport::following_end()
                } else {
                    Viewport::default()
                }
            });
            self.reading.entry(tab.id).or_default().project(
                viewport,
                text_area,
                count,
                allow_overscroll,
                conversation_content,
            );
            (viewport.offset(), viewport.source_scrollbar_offset())
        };
        let visible_height = usize::from(text_area.height);
        let padding = " ".repeat(usize::from(self.ui_config.workspace_output_padding));
        let styled_slice = match &tab.target {
            Target::Conversation => conversation_content.map(|lines| {
                lines
                    .iter()
                    .skip(start)
                    .take(visible_height)
                    .cloned()
                    .collect::<Vec<_>>()
            }),
            Target::AgentView { .. } => Some(
                self.agent_view_lines(tab.id)
                    .iter()
                    .skip(start)
                    .take(visible_height)
                    .cloned()
                    .collect::<Vec<_>>(),
            ),
            Target::File { scope_id, path } => Some(self.file_view_slice(
                &FileKey::new(scope_id.clone(), path.clone()),
                start,
                visible_height,
            )),
            Target::Diff { review } => Some(self.diff_view_slice(review, start, visible_height)),
            _ => None,
        };
        let mut visible = if let Some(lines) = styled_slice {
            lines
                .into_iter()
                .enumerate()
                .map(|(offset, mut line)| {
                    if !matches!(tab.target, Target::Conversation | Target::AgentView { .. })
                        && !padding.is_empty()
                    {
                        line.spans.insert(0, Span::raw(padding.clone()));
                    }
                    if hunk_row == Some(start + offset) {
                        line =
                            line.style(palette.selected_style().add_modifier(Modifier::UNDERLINED));
                    }
                    self.decorate_find_line(tab.id, start + offset, line)
                })
                .collect::<Vec<_>>()
        } else {
            plain_lines
                .expect("non-styled view has rendered text")
                .iter()
                .skip(start)
                .take(visible_height)
                .enumerate()
                .map(|(offset, line)| {
                    let rendered = if matches!(tab.target, Target::Help) {
                        let mut row = crate::tui::feedback::help_line(line, palette);
                        row.spans.insert(0, Span::raw(padding.clone()));
                        row
                    } else {
                        Line::styled(format!("{padding}{line}"), palette.text_style())
                    };
                    self.decorate_find_line(tab.id, start + offset, rendered)
                })
                .collect::<Vec<_>>()
        };
        let horizontal = usize::from(*self.horizontal.get(&tab.id).unwrap_or(&0));
        let selectable_lines = visible.iter().map(line_plain_text).collect::<Vec<_>>();
        self.selectable_views.insert(
            tab.id,
            SelectableView {
                area: text_area,
                start_line: start,
                horizontal,
                lines: selectable_lines,
            },
        );
        self.hit(
            text_area,
            Hit::TextView {
                group: id,
                tab: tab.id,
            },
        );
        if tab.target == Target::Activity {
            let selected = self.selected_activity_link(tab.id);
            if let Some(view) = self.rendered.get(&tab.id) {
                // File detail rows share their Tool's destination, not its
                // keyboard stop or selection highlight.
                for (&(row, anchor), file) in view
                    .activity_links
                    .iter()
                    .map(|link| (link, false))
                    .chain(view.activity_files.iter().map(|link| (link, true)))
                {
                    let Some(offset) = row.checked_sub(start) else {
                        continue;
                    };
                    let Some(line) = visible.get_mut(offset) else {
                        continue;
                    };
                    if !file && selected == Some(anchor) {
                        *line = Line::styled(
                            format!("› {}", line_plain_text(line).trim_start()),
                            palette.selected_style(),
                        );
                    }
                    if horizontal == 0 {
                        self.hit_regions.push(HitRegion {
                            area: Rect {
                                y: text_area.y + offset as u16,
                                height: 1,
                                width: if file {
                                    text_area.width
                                } else {
                                    text_area.width.min(18)
                                },
                                ..text_area
                            },
                            hit: Hit::Activity {
                                tab: tab.id,
                                link: activity::Link::Open(anchor),
                                generation: self.snapshot.generation,
                            },
                        });
                    }
                }
            }
        }
        frame.render_widget(
            Paragraph::new(visible).scroll((0, horizontal as u16)),
            text_area,
        );
        draw_scroll_indicator(
            frame,
            text_area,
            count,
            usize::from(text_area.height),
            scrollbar_start,
            palette,
        );
        self.draw_text_selection(frame, tab.id, palette.selected_style());
        if count == 0
            && matches!(tab.target, Target::Conversation)
            && self.snapshot.before_first_turn()
            && self.draft.is_empty()
            && !self.reviewing(id)
        {
            self.draw_start(frame, text_area);
        }
        if let Some(draft) = draft {
            let editor = Rect {
                y: popup.bottom(),
                height: editor_height,
                ..content_area
            };
            let editing = focused && self.input;
            let options = crate::tui::composer::Options {
                workspace: true,
                editing,
                elapsed: live,
                slash: suggestion_height != 0,
                recall: !self.snapshot.turns.is_empty(),
            };
            self.hit(editor, Hit::Composer(id));
            let cursor = crate::tui::composer::draw(frame, editor, draft, &self.ui_config, options);
            if let Some(position) = cursor.filter(|_| editing && self.palette.is_none()) {
                self.can_submit = true;
                frame.set_cursor_position(position);
            }
        }
    }
    pub(super) fn draw_palette(&mut self, frame: &mut Frame<'_>, area: Rect) {
        if self.palette.is_none() {
            return;
        }
        let (choices, mut keys) = self.palette_rows();
        let state = self.palette.as_ref().expect("open palette");
        let rows = choices
            .iter()
            .map(|choice| palette::Row {
                category: choice.category,
                label: &choice.label,
                description: &choice.description,
                shortcut: &choice.shortcut,
            })
            .collect::<Vec<_>>();
        let geometry = palette::draw(
            frame,
            area,
            state,
            &rows,
            &self.ui_config,
            "No matching resources or commands",
        );
        for (area, category) in geometry.categories {
            self.hit(area, Hit::PaletteCategory(category));
        }
        for (area, index) in geometry.rows {
            // Reuse the full reconciliation key, not the clipped display row.
            self.hit(
                area,
                Hit::PaletteRow {
                    index,
                    key: std::mem::take(&mut keys[index]),
                    layout: self.layout_generation,
                    files: self.file_epoch,
                },
            );
        }
    }
}
