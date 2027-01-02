//! Workspace command execution for the existing `Ui` state.
//! Resolved actions reuse the existing typed owner, layout, Git, file and terminal services.
use super::*;

impl Ui {
    pub(super) fn send_draft(
        &mut self,
        worker: &Worker,
        browser: &Browser,
        origin: aw::input_history::Origin,
    ) {
        if self.switching || !self.can_submit {
            self.notice =
                "Resize/focus the visible Agent composer before Send; draft preserved".into();
            return;
        }
        if self.draft.text().trim().is_empty() || !self.can_submit_input() {
            return;
        }
        let text = self.draft.text();
        let escaped = match crate::terminal::escaped_prompt(text) {
            Ok(escaped) => escaped,
            Err(message) => {
                self.notice = message.into();
                return;
            }
        };
        let live = crate::tui::live_input::split(text).is_some();
        if live || text.split_whitespace().next() == Some("/pending") {
            if origin != aw::input_history::Origin::Human {
                self.notice = "Review this Input command and submit it from the composer".into();
                return;
            }
            if live && self.snapshot.busy {
                self.publish_input(text.to_owned());
                return;
            }
            if text.contains('\n') {
                self.notice =
                    "Start Input commands with / on one line or use // for literal text".into();
                return;
            }
        }
        if text.starts_with('/') && escaped.is_none() && !text.contains('\n') {
            if exact_slash_command(text, true).is_none() {
                self.notice =
                    "Unknown slash command. Type / to search agent/session commands; use F1 for workspace actions."
                        .into();
                return;
            }
            let draft = std::mem::take(&mut self.draft);
            self.composer.reset_after_external_edit();
            if !self.command(&draft.text()[1..], worker, browser) {
                self.draft = draft;
            }
            return;
        }
        if self.snapshot.model.is_none() {
            // Leave the original draft intact. Connecting never authorizes Send.
            self.settings_input(SettingsInput::ProviderSetup);
            return;
        }
        let text = escaped.map_or_else(|| text.to_owned(), |prompt| prompt.into_owned());
        let reader = self.snapshot.observation_reader(&self.file_scopes);
        self.owner(worker, Command::Prompt(text, reader, origin), false);
    }

    fn publish_input(&mut self, line: String) {
        let Some(live) = self.snapshot.live_input.clone() else {
            self.notice = "No live Agent Turn · draft kept".into();
            return;
        };
        let out = self.background_tx.clone();
        let panic_out = out.clone();
        let task = self.background.try_submit_with_panic(
            "live Input",
            move || {
                let publish = || {
                    let publisher = live
                        .upgrade()
                        .ok_or(Error::Conflict("saved Turn changed or ended"))?;
                    let (action, args) = crate::tui::live_input::split(&line)
                        .ok_or(Error::Config("expected live Input".into()))?;
                    publisher(action, args)
                };
                let result = publish()
                    .map(|message| (line, message))
                    .map_err(|e| crate::terminal::safe_text(&e.to_string()));
                let _ = out.blocking_send(UiBackgroundResult::InputReceipt(result));
            },
            move || {
                let _ = panic_out.blocking_send(UiBackgroundResult::InputReceipt(Err(
                    "publication interrupted".into(),
                )));
            },
        );
        match task {
            Ok(()) => {
                self.input_pending = Some(PendingInput::Publication);
                self.notice = "Publishing Input · waiting for receipt".into();
            }
            Err(e) => self.notice = e.to_string(),
        }
    }

    pub(super) fn return_to_agent(&mut self) -> bool {
        if !self.can_leave_workspace() {
            return false;
        }
        if !self.recovery.is_empty() {
            self.notice =
                "Recover or discard the unsent recovery buffer before leaving; current draft preserved"
                    .into();
            return false;
        }
        self.exit = Some(Exit::Agent);
        self.notice = "Returning to the Agent application after current work settles; its configured TUI mode is preserved."
            .into();
        true
    }

    pub(super) fn command(&mut self, line: &str, worker: &Worker, browser: &Browser) -> bool {
        let (raw_verb, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let verb = crate::tui::commands::canonical_slash_name(raw_verb).unwrap_or(raw_verb);
        let rest = rest.trim();
        if let Some(accepted) = self.extra_command(verb, rest, worker) {
            return accepted;
        }
        let mut accepted = true;
        let pane = self.layout.focused;
        let side = |s: &str| match s {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            "above" => Some(Side::Above),
            "below" => Some(Side::Below),
            _ => None,
        };
        match verb {
            "connections" => {
                self.settings_input(SettingsInput::ProviderSetup);
                accepted = self.exit == Some(Exit::ConfigureProvider);
            }
            "settings" => {
                self.open_settings();
                self.notice.clear();
            }
            "theme" => {
                if rest.is_empty() {
                    self.notice = format!(
                        "Theme: {}",
                        match self.ui_config.theme {
                            aw::config::ThemeMode::System => "auto",
                            aw::config::ThemeMode::Dark => "dark",
                            aw::config::ThemeMode::Light => "light",
                        }
                    );
                } else {
                    let theme = match rest {
                        "auto" | "system" => Some(aw::config::ThemeMode::System),
                        "dark" => Some(aw::config::ThemeMode::Dark),
                        "light" => Some(aw::config::ThemeMode::Light),
                        _ => None,
                    };
                    if let Some(theme) = theme {
                        if self.ui_config.theme != theme {
                            self.ui_config.theme = theme;
                            self.refresh_file_highlights_for_theme();
                            if let Err(error) = worker.persist_ui(self.ui_config.clone()) {
                                self.notice = error.to_string();
                            }
                        }
                        self.notice = format!("Theme: {rest}");
                    } else {
                        self.notice = "/theme auto|dark|light".into();
                        accepted = false;
                    }
                }
            }
            "think" => {
                if rest.is_empty() {
                    self.notice = if self.snapshot.effort.is_empty() {
                        "Thinking effort: provider default".into()
                    } else {
                        format!("Thinking effort: {}", self.snapshot.effort)
                    };
                } else if let Some(effort) = aw::config::ReasoningEffort::parse(rest) {
                    accepted = self.owner(worker, Command::Think(effort), false);
                } else {
                    self.notice = "/think instant|low|med|high|xhigh|max".into();
                    accepted = false;
                }
            }
            "prompts" => match activity::Prompts::query(rest) {
                Ok((filter, search)) => self.search_prompts(filter, search),
                Err(message) => {
                    self.notice = message.into();
                    accepted = false;
                }
            },
            "steer" | "interrupt" => {
                self.notice =
                    "Use the composer during a saved Agent Turn · no follow-up queued".into();
                accepted = false;
            }
            "queue" | "pending" => {
                if !self.can_submit_input() {
                    return false;
                }
                let command = match (verb, rest.split_whitespace().next()) {
                    ("pending", Some("pull" | "recover" | "saved")) => {
                        if !self.draft.is_empty()
                            || !self.recovery.is_empty()
                            || self.exit.is_some()
                        {
                            self.notice = "Pull needs an empty composer and recovery buffer · Queue unchanged".into();
                            return false;
                        }
                        let (tx, rx) = tokio::sync::oneshot::channel();
                        self.input_pending = Some(PendingInput::Pull(rx));
                        Command::Inputs(line.trim().into(), Some(tx))
                    }
                    ("pending", Some("run" | "run-id")) => Command::RunQueued(
                        rest.into(),
                        self.snapshot.observation_reader(&self.file_scopes),
                    ),
                    ("pending", Some("retry")) => {
                        self.notice = "Use the Agent terminal to fork for a due retry".into();
                        return false;
                    }
                    ("pending", _) => Command::Inputs(line.trim_start().into(), None),
                    _ => Command::Inputs(line.trim().into(), None),
                };
                accepted = self.owner(worker, command, false);
                if !accepted {
                    self.input_pending = None;
                }
            }
            "btw" => {
                if rest.is_empty() {
                    self.notice = "/btw QUESTION".into();
                    accepted = false;
                } else {
                    accepted = self.owner(worker, Command::Side(rest.into()), false);
                }
            }
            "status" => {
                self.notice = format!(
                    "{} · branch:{} · user:{} · profile:{} · model:{} · tools:{}",
                    self.snapshot.session.as_deref().unwrap_or("memory"),
                    self.snapshot.branch,
                    self.snapshot.actor,
                    self.snapshot.profile,
                    self.snapshot.model_label(),
                    self.snapshot.tools
                );
            }
            "title" | "title-generate" => {
                let Some(target) = self.snapshot.title_target.clone() else {
                    self.notice = "Select a readable saved Agent first".into();
                    return false;
                };
                if verb == "title" && rest.is_empty() {
                    self.notice = format!("Agent: {}", crate::terminal::safe_text(&target.title));
                } else {
                    let edit = match (verb, rest) {
                        ("title", text) => crate::TitleEdit::Set(text.into()),
                        ("title-generate", "") => crate::TitleEdit::Generate,
                        _ => {
                            self.notice = "/title-generate takes no arguments".into();
                            return false;
                        }
                    };
                    accepted = self.owner(worker, Command::Title(target, edit), false);
                }
            }
            "open-agent-view" => self.open_selected_agent_view(),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            "agent-remote" => accepted = self.discover_remote_agents(rest),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            "agent-remote-open" => accepted = self.open_remote_agent(rest),
            "keymap" => self.open(Target::Help),
            "context" => self.open(Target::ContextFlow),
            "context-action" => match serde_json::from_str::<aw::context_flow::Command>(rest) {
                Ok(command) => {
                    let moving = command.mutates_view();
                    self.open(Target::ContextFlow);
                    self.owner(worker, Command::Context(command), moving);
                }
                Err(_) => {
                    self.notice =
                        "context-action requires the strict JSON command; no actor/key/endpoint fields"
                            .into();
                    accepted = false;
                }
            },
            "help" => self.open(Target::Help),
            "conversation" => {
                self.chrome.leave_dashboard(self.group());
                self.open(Target::Conversation);
            }
            "activity" => self.show_view(WorkspaceView::Activity),
            "dashboard" => self.show_view(WorkspaceView::Dashboard),
            "center" => self.show_view(WorkspaceView::Center),
            "automations" => self.show_view(WorkspaceView::Automations),
            "machines" => self.show_view(WorkspaceView::Machines),
            "tree" => {
                self.open(Target::SessionTree);
                self.owner(worker, Command::Tree, false);
            }
            "files" => self.show_view(WorkspaceView::Files),
            "back-document" => accepted = self.back_to_document(),
            "files-reveal" | "git-reveal" => {
                if let Err(error) = self.reveal_document(browser, verb) {
                    self.notice = error;
                    accepted = false;
                }
            }
            "sessions" => {
                self.set_library(SessionScope::User);
                self.owner(worker, Command::Refresh, false);
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            "git-remote" => accepted = self.authorize_remote_git(rest),
            "git-open" | "git-reconnect" => {
                accepted = self.authorize_git(rest, verb == "git-reconnect");
            }
            "git" => {
                self.show_view(WorkspaceView::Git);
                let p = self.layout.focused;
                self.clear_git_controls(p);
                let result = match rest {
                    "changes" => self.git.set_mode(p, git::Mode::Changes),
                    "worktrees" => self.git.set_mode(p, git::Mode::Worktrees),
                    "branches" => self.git.set_mode(p, git::Mode::Branches),
                    "list" | "tree" => {
                        let nav = self.git.panes.entry(p).or_default();
                        if nav.mode != git::Mode::Changes {
                            Err("Git List/Tree applies only to Changes".into())
                        } else {
                            nav.set_display(if rest == "list" {
                                git::Display::List
                            } else {
                                git::Display::Tree
                            });
                            Ok(())
                        }
                    }
                    "" => Ok(()),
                    _ => Err("git changes|worktrees|branches|list|tree".into()),
                };
                if let Err(e) = result {
                    self.notice = e;
                }
            }
            "split" => {
                if let Some(side) = side(rest) {
                    self.apply(Action::SplitGroup {
                        pane: self.group(),
                        side,
                    });
                    self.input = false;
                } else {
                    self.notice = "split left|right|above|below".into();
                    accepted = false;
                }
            }
            "add-nav" => {
                let mut parts = rest.split_whitespace();
                let kind = match parts.next() {
                    Some("files") => Some(Navigator::Files),
                    Some("git") => Some(Navigator::Git),
                    Some("sessions") => Some(Navigator::Sessions),
                    _ => None,
                };
                if let (Some(kind), Some(side)) = (kind, side(parts.next().unwrap_or("left"))) {
                    self.apply(Action::AddNavigator {
                        beside: pane,
                        side,
                        kind,
                    });
                    self.input = false;
                } else {
                    self.notice = "add-nav files|git|sessions left|right|above|below".into();
                    accepted = false;
                }
            }
            "focus" => {
                if let Ok(id) = rest.parse() {
                    self.apply(Action::Focus(id));
                    self.input = false;
                } else {
                    self.notice = "focus PANE_ID".into();
                    accepted = false;
                }
            }
            "move-pane" => {
                let p = rest.split_whitespace().collect::<Vec<_>>();
                if p.len() == 4 && p[1] == "beside" {
                    if let (Ok(id), Ok(beside), Some(side)) =
                        (p[0].parse(), p[2].parse(), side(p[3]))
                    {
                        self.apply(Action::MovePane {
                            pane: id,
                            beside,
                            side,
                        });
                    } else {
                        self.notice = "Invalid pane IDs/side".into();
                        accepted = false;
                    }
                } else {
                    self.notice = "move-pane ID beside ID left|right|above|below".into();
                    accepted = false;
                }
            }
            "move-tab" => {
                if let (Some(tab), Ok(group)) =
                    (self.layout.active(pane).map(|t| t.id), rest.parse())
                {
                    self.apply(Action::MoveTab { tab, group });
                } else {
                    self.notice = "Focus a content tab; move-tab GROUP_ID".into();
                    accepted = false;
                }
            }
            "close-tab" => {
                if let Some(t) = self.layout.active(pane) {
                    self.apply(Action::CloseTab {
                        group: pane,
                        tab: t.id,
                    });
                }
            }
            "close-pane" => self.apply(Action::ClosePane(pane)),
            "resize" => {
                if let Ok(delta) = rest.parse::<i16>() {
                    self.apply(Action::ResizeParent { pane, delta });
                } else {
                    self.notice = "resize +500 or -500 basis points of first child".into();
                    accepted = false;
                }
            }
            "maximize" => self.toggle_maximize(pane),
            "explorer-left" => self.set_explorer_placement(ExplorerPlacement::Left),
            "explorer-right" => self.set_explorer_placement(ExplorerPlacement::Right),
            "explorer-hide" => self.set_explorer_placement(ExplorerPlacement::Hidden),
            "explorer-show" => {
                if self.explorer_pane().is_some() {
                    self.reveal_explorer();
                } else {
                    self.set_explorer_placement(ExplorerPlacement::Left);
                }
            }
            "pin" => {
                if let Some(t) = self.layout.active(pane) {
                    self.apply(Action::Pin {
                        tab: t.id,
                        pinned: !t.pinned,
                    });
                }
            }
            "find" => {
                self.start_search();
            }
            "filter" => {
                if matches!(
                    self.layout.panes.get(&pane),
                    Some(Pane::Navigator {
                        kind: Navigator::Git
                    })
                ) {
                    let n = self.git.panes.entry(pane).or_default();
                    if n.peek_pending() || n.peek_info().is_some_and(|info| info.text.is_some()) {
                        self.notice = "Filter a loaded Git directory or inventory".into();
                        accepted = false;
                    } else {
                        n.filter = rest.into();
                        n.selected = 0;
                    }
                } else if let Some(Pane::Navigator { kind }) = self.layout.panes.get(&pane).cloned()
                {
                    let n = self.nav.entry((pane, kind)).or_default();
                    n.set_query(rest.into());
                    if kind == Navigator::Sessions {
                        n.selected_sessions.clear();
                    }
                    if kind == Navigator::Files {
                        self.search_file_filter(browser, pane, rest);
                    }
                } else {
                    self.notice = "Focus Files, Git or Sessions before filtering".into();
                    accepted = false;
                }
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            "files-remote" => accepted = self.authorize_remote_files(browser, rest),
            "files-open" => accepted = self.authorize_files(browser, rest, false),
            "files-reconnect" => accepted = self.authorize_files(browser, rest, true),
            "file" => {
                if rest.is_empty() {
                    self.notice = "file RELATIVE_PATH".into();
                    accepted = false;
                } else {
                    self.read_file(browser, rest.into());
                }
            }
            "refresh" => {
                if matches!(
                    self.layout.panes.get(&pane),
                    Some(Pane::Navigator {
                        kind: Navigator::Git
                    })
                ) {
                    if let Err(e) = self.git.refresh(pane) {
                        self.notice = e;
                    }
                } else if let Some(Pane::Navigator {
                    kind: Navigator::Files,
                }) = self.layout.panes.get(&pane)
                {
                    let path = self
                        .nav
                        .entry((pane, Navigator::Files))
                        .or_default()
                        .directory
                        .clone();
                    self.refresh_files_navigator(browser, pane, path);
                } else if let Some(Target::File { scope_id, path }) =
                    self.layout.active(pane).map(|t| t.target.clone())
                {
                    self.refresh_file(browser, FileKey::new(scope_id, path));
                } else if let Some(Target::Diff { review }) =
                    self.layout.active(pane).map(|t| t.target.clone())
                {
                    #[cfg(all(feature = "net", feature = "surfaces"))]
                    if git::remote_id(&review) {
                        match self.git.refresh_review(&review) {
                            Ok(()) => self.notice = "Checking exact remote Review…".into(),
                            Err(error) => {
                                self.notice = error;
                                accepted = false;
                            }
                        }
                        return accepted;
                    }
                    let _ = review;
                    self.notice =
                        "Local Review is immutable; reopen from Git for a new snapshot.".into();
                } else if let Some(tab) = self
                    .layout
                    .active(pane)
                    .filter(|tab| matches!(tab.target, Target::AgentView { .. }))
                {
                    self.refresh_agent_view(tab.id);
                } else {
                    self.owner(worker, Command::Refresh, false);
                }
            }
            "new" => accepted = self.owner(worker, Command::New, true),
            "resume" => {
                if rest.is_empty() {
                    self.open_palette();
                    if let Some(editor) = self.palette.as_mut() {
                        let _ = editor.set("#");
                    }
                    self.notice = "Choose a saved Session to resume".into();
                } else if let Some((session, branch)) =
                    crate::tui::commands::parse_resume_args(rest)
                {
                    accepted = self.owner(
                        worker,
                        Command::Resume {
                            session: session.into(),
                            branch: branch.into(),
                        },
                        true,
                    );
                } else {
                    self.notice = "/resume SESSION [BRANCH]".into();
                    accepted = false;
                }
            }
            "switch" => {
                if rest.is_empty() {
                    self.notice = "/switch BRANCH".into();
                    accepted = false;
                } else {
                    accepted = self.owner(worker, Command::Switch(rest.into()), true);
                }
            }
            "fork" => {
                if let Some((name, at)) = crate::tui::commands::parse_fork_args(rest) {
                    accepted = self.owner(
                        worker,
                        Command::Fork {
                            name: name.into(),
                            at: at.map(str::to_owned),
                        },
                        true,
                    );
                } else {
                    self.notice = "/fork NAME [NODE]".into();
                    accepted = false;
                }
            }
            "checkpoint" => {
                if rest.is_empty() {
                    self.notice = "/checkpoint SUMMARY".into();
                    accepted = false;
                } else {
                    accepted = self.owner(worker, Command::Checkpoint(rest.into()), true);
                }
            }
            "model" => {
                if rest.is_empty() {
                    self.notice = format!("Current model: {}", self.snapshot.model_label());
                } else if let Err(e) = aw::config::validate_model(rest) {
                    self.notice = e.to_string();
                    accepted = false;
                } else {
                    accepted = self.owner(worker, Command::Model(rest.into()), false);
                }
            }
            "acknowledge" => {
                let note = if rest.is_empty() {
                    crate::tui::commands::DEFAULT_ACKNOWLEDGEMENT
                } else {
                    rest
                };
                accepted = self.owner(worker, Command::Acknowledge(note.into()), false);
            }
            "layout-save" | "layout-load" => {
                if self.layout_pending {
                    self.notice = "A layout operation is still running".into();
                    return false;
                }
                let Some(path) = self.layout_file.clone() else {
                    self.notice = "Set --workspace-layout PATH to save/reload view state".into();
                    return false;
                };
                let root = self.root.clone();
                let layout = self.layout.clone();
                let base_generation = self.layout_generation;
                let save = verb == "layout-save";
                self.notice = "Layout I/O pending; agent/context/draft remain unchanged".into();
                self.layout_pending = true;
                let out = self.background_tx.clone();
                let panic_out = out.clone();
                if let Err(error) = self.background.try_submit_with_panic(
                    "layout",
                    move || {
                        let result = if save {
                            persistence::save(&path, &root, &layout)
                                .map(|_| None)
                                .map_err(|e| e.to_string())
                        } else {
                            persistence::load(&path, &root, &ScopeId::launch())
                                .and_then(|layout| {
                                    layout.map(Some).ok_or_else(|| {
                                        Error::Config("No saved layout exists".into())
                                    })
                                })
                                .map_err(|e| e.to_string())
                        };
                        let _ = out.blocking_send(UiBackgroundResult::Layout {
                            base_generation,
                            result,
                        });
                    },
                    move || {
                        let _ = panic_out.blocking_send(UiBackgroundResult::Layout {
                            base_generation,
                            result: Err("layout background job panicked; retry explicitly".into()),
                        });
                    },
                ) {
                    self.layout_pending = false;
                    self.notice = error.to_string();
                    accepted = false;
                }
            }
            "recover-draft" => {
                if !self.draft.is_empty() {
                    self.notice =
                        "Newer draft preserved · clear it first to recover the unsent text".into();
                    accepted = false;
                } else {
                    self.open(Target::Conversation);
                    self.recover_draft();
                }
            }
            "discard-recovery" => {
                self.recovery.clear();
                self.notice = "Discarded the unsent recovery buffer only".into();
                self.receive_owner_draft();
            }
            "minimal" => accepted = self.return_to_agent(),
            "quit" | "quit-discard" | "quit-terminals" | "quit-all" => {
                if matches!(self.input_pending, Some(PendingInput::Pull(_))) {
                    self.notice = "Wait for the pulled draft before quitting".into();
                    return false;
                }
                if self.terminal_pending {
                    self.notice = "Wait for terminal launch before quitting".into();
                    return false;
                }
                let discard_text = matches!(verb, "quit-discard" | "quit-all");
                let terminate_terminals = matches!(verb, "quit-terminals" | "quit-all");
                if !terminate_terminals && self.terminal_pool.as_ref().is_some_and(|p| p.running())
                {
                    self.notice="Live terminals remain. Hide/return inline keeps them; use quit-terminals to confirm termination.".into();
                    return false;
                }
                if self.switching {
                    self.notice = "Wait for the current Agent selection".into();
                    return false;
                }
                if !discard_text && self.has_unsent_text() {
                    self.notice="Unsent text remains. Use quit-discard to discard all branch drafts and exit, or keep editing.".into();
                    return false;
                }
                self.draft.clear();
                self.composer.reset_after_external_edit();
                self.recovery.clear();
                self.parked.clear();
                self.exit = Some(Exit::Quit);
                worker.projection.cancel();
                self.notice =
                    "Cancellation requested; waiting for native journal settlement before exiting."
                        .into();
            }
            _ => {
                self.notice =
                    "Unknown workspace command. Ctrl+Shift+P/F1 opens commands; ? shows shortcuts."
                        .into();
                accepted = false;
            }
        }
        accepted
    }
    pub(super) fn palette_item_allowed(&self, item: &PaletteItem) -> bool {
        if !self.snapshot.busy && !self.snapshot.state_pending {
            return true;
        }
        match &item.target {
            PaletteTarget::Control(_)
            | PaletteTarget::Prompts(_)
            | PaletteTarget::File(_)
            | PaletteTarget::Window { .. }
            | PaletteTarget::Terminal(_) => true,
            PaletteTarget::Session { session, branch } => {
                self.snapshot.session.as_deref() == Some(session.as_str())
                    && self.snapshot.branch_id.as_deref() == Some(branch.as_str())
            }
            PaletteTarget::Command(command) | PaletteTarget::Slash(command) => {
                let raw = command.split_whitespace().next().unwrap_or("");
                let verb = crate::tui::commands::canonical_slash_name(raw).unwrap_or(raw);
                matches!(
                    verb,
                    "conversation"
                        | "open-agent-view"
                        | "agent-remote"
                        | "agent-remote-open"
                        | "settings"
                        | "connections"
                        | "status"
                        | "theme"
                        | "keymap"
                        | "help"
                        | "activity"
                        | "dashboard"
                        | "center"
                        | "automations"
                        | "machines"
                        | "tree"
                        | "files"
                        | "back-document"
                        | "files-reveal"
                        | "git-reveal"
                        | "files-open"
                        | "files-remote"
                        | "git-remote"
                        | "files-reconnect"
                        | "sessions"
                        | "git"
                        | "split"
                        | "add-nav"
                        | "focus"
                        | "move-pane"
                        | "move-tab"
                        | "close-tab"
                        | "close-pane"
                        | "resize"
                        | "maximize"
                        | "explorer-left"
                        | "explorer-right"
                        | "explorer-hide"
                        | "explorer-show"
                        | "pin"
                        | "find"
                        | "filter"
                        | "file"
                        | "terminal"
                        | "terminal-start-settings"
                        | "terminal-open"
                        | "terminals"
                        | "terminal-promote"
                        | "terminal-dock"
                        | "terminal-dock-cancel"
                        | "terminal-scroll"
                        | "terminal-live"
                        | "hunk-next"
                        | "hunk-prev"
                        | "reviewed"
                        | "cancel-agent"
                )
            }
        }
    }
    pub(super) fn execute_palette_item(
        &mut self,
        item: PaletteItem,
        worker: &Worker,
        browser: &Browser,
    ) {
        if !self.palette_item_allowed(&item) {
            self.notice =
                "This command is available after the current turn settles; no command queued"
                    .into();
            return;
        }
        match item.target {
            PaletteTarget::Control(control) => self.activate_control(control),
            PaletteTarget::Prompts(filter) => self.show_prompts(filter),
            PaletteTarget::Command(command) => {
                let _ = self.command(command.trim_end(), worker, browser);
            }
            PaletteTarget::Slash(command) => {
                let _ = self.command(command.trim_end(), worker, browser);
            }
            PaletteTarget::File(key) => {
                let group = self.group();
                self.read_file_key(browser, key.clone());
                self.focus_palette_file(group, &key);
            }
            PaletteTarget::Session { session, branch } => {
                if !self.focus_current_agent(&session, &branch)
                    && self.owner(worker, Command::Resume { session, branch }, true)
                {
                    self.open(Target::Conversation);
                }
            }
            PaletteTarget::Window { group, tab } => {
                self.chrome.leave_dashboard(group);
                self.apply(Action::Select { group, tab });
                self.input = matches!(
                    self.layout.active(group).map(|tab| &tab.target),
                    Some(Target::Conversation)
                );
            }
            PaletteTarget::Terminal(terminal) => self.open(Target::Terminal { terminal }),
        }
    }

    pub(super) fn send_review_feedback(&mut self) -> bool {
        if self.switching {
            self.notice = "Wait for the current Agent selection".into();
            return false;
        }
        let Some(id) = self.review_id() else {
            self.notice = "Focus a diff before sending review feedback".into();
            return false;
        };
        let Some(agent_root) = self.snapshot.agent_root.as_deref() else {
            self.notice = "Current Agent root unavailable; feedback remains local.".into();
            return false;
        };
        match self.git.feedback(&id, agent_root) {
            Ok(text) => {
                let addition = if self.draft.is_empty() {
                    text
                } else {
                    format!("\n\n{text}")
                };
                if let Err(error) = self.draft.insert(&addition) {
                    self.notice = error.to_string();
                    return false;
                }
                self.open(Target::Conversation);
                self.notice =
                    "Feedback inserted into unsent composer. Inspect and Send explicitly.".into();
                true
            }
            Err(error) => {
                self.notice = error;
                false
            }
        }
    }

    pub(super) fn extra_command(
        &mut self,
        verb: &str,
        rest: &str,
        worker: &Worker,
    ) -> Option<bool> {
        let mut accepted = true;
        match verb {
            "cancel-agent" => {
                worker.projection.cancel();
                self.notice = "Agent cancellation requested, separate from terminal input".into();
            }
            "terminal" => self.toggle_terminal(),
            #[cfg(unix)]
            "terminal-dock" => {
                let id = self.terminal().map(|terminal| terminal.id.clone());
                match (&self.terminal_pool, id) {
                    (Some(pool), Some(id)) => {
                        match super::super::native_dock::invite(pool.clone(), &id) {
                            Ok(invite) => {
                                self.notice = format!(
                                    "Dock: {}",
                                    super::super::native_dock::attach_hint(&invite)
                                )
                            }
                            Err(error) => {
                                self.notice = error.to_string();
                                accepted = false;
                            }
                        }
                    }
                    _ => {
                        self.notice = "Focus a running terminal before docking".into();
                        accepted = false;
                    }
                }
            }
            #[cfg(unix)]
            "terminal-dock-cancel" => {
                let id = self.terminal().map(|terminal| terminal.id.clone());
                match (&self.terminal_pool, id) {
                    (Some(pool), Some(id)) => match pool.cancel_dock(&id) {
                        Ok(()) => {
                            self.notice =
                                "Unused native PTY invitation revoked; shell remains owned here"
                                    .into()
                        }
                        Err(error) => {
                            self.notice = error.to_string();
                            accepted = false;
                        }
                    },
                    _ => {
                        self.notice = "Focus a terminal with a pending invitation".into();
                        accepted = false;
                    }
                }
            }
            #[cfg(target_os = "linux")]
            "terminal-promote" => {
                if self.terminal_pending {
                    self.notice = "Terminal operation already pending".into();
                    return Some(false);
                }
                let Some(pool) = self.terminal_pool.clone() else {
                    return Some(false);
                };
                let Some(id) = self.terminal().map(|terminal| terminal.id.clone()) else {
                    self.notice = "Focus a running locally controlled terminal".into();
                    return Some(false);
                };
                self.terminal_pending = true;
                self.notice =
                    "Moving original PTY custody; input paused until owner outcome is known".into();
                let out = self.background_tx.clone();
                let panic_out = out.clone();
                if let Err(error) = self.background.try_submit_with_panic(
                    "terminal",
                    move || {
                        let result = super::super::native_dock::promote(&pool, &id).map_err(|error| error.to_string());
                        let _ = out.blocking_send(UiBackgroundResult::TerminalMigration(result));
                    },
                    move || { let _ = panic_out.blocking_send(UiBackgroundResult::TerminalMigration(Err(
                        "Migration worker failed; custody UNKNOWN. Inspect original terminal and transaction; never replay input".into(),
                    ))); },
                ) {
                    self.terminal_pending = false;
                    self.notice = error.to_string();
                    accepted = false;
                }
            }
            "terminal-start"
            | "terminal-start-session"
            | "terminal-start-host"
            | "terminal-start-clean" => {
                accepted = self.request_terminal(verb);
            }
            "terminal-start-settings" => {
                self.open_settings();
                self.settings = Some(SettingsState::terminal());
                self.notice.clear();
            }
            "terminal-open" => {
                let id = self.terminal_pool.as_ref().and_then(|p| {
                    p.get(rest).map(|t| t.id.clone()).or_else(|| {
                        rest.parse::<usize>()
                            .ok()
                            .and_then(|n| n.checked_sub(1))
                            .and_then(|n| p.all().get(n).map(|t| t.id.clone()))
                    })
                });
                if let Some(terminal) = id {
                    self.open(Target::Terminal { terminal });
                } else {
                    self.notice="Unknown or restored terminal ID. Only explicit terminal-start creates a shell.".into();
                    accepted = false;
                }
            }
            "terminals" => {
                let lines = self
                    .terminal_pool
                    .as_ref()
                    .map(|p| {
                        p.all()
                            .iter()
                            .enumerate()
                            .map(|(i, t)| {
                                format!(
                                    "#{} {} {} {:?} {}",
                                    i + 1,
                                    t.id,
                                    t.site,
                                    t.status(),
                                    t.root.display()
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                self.notice = if lines.is_empty() {
                    "No terminals started".into()
                } else {
                    lines.join(" | ")
                };
            }
            "terminal-stop" => {
                if let (Some(pool), Some(t)) = (&self.terminal_pool, self.terminal()) {
                    match pool.terminate_local(&t.id) {
                        Ok(()) => {
                            self.notice =
                                "PTY termination requested; inspect commands with uncertain effects"
                                    .into()
                        }
                        Err(error) => {
                            self.notice = error.to_string();
                            accepted = false;
                        }
                    }
                } else {
                    self.notice = "Focus a terminal tab".into();
                    accepted = false;
                }
            }
            "terminal-forget" => {
                let current = self.terminal().map(|t| t.id.clone());
                let id = if rest.is_empty() {
                    current.as_deref().unwrap_or("")
                } else {
                    rest
                };
                if let Some(pool) = &self.terminal_pool {
                    match pool.forget(id) {
                        Ok(()) => {
                            self.notice =
                                "Forgot terminal resource; existing views show unavailable".into();
                        }
                        Err(e) => {
                            self.notice = e.to_string();
                            accepted = false;
                        }
                    }
                } else {
                    self.notice = "Terminal service not attached".into();
                    accepted = false;
                }
            }
            "terminal-scroll" | "terminal-live" => {
                if let Some(t) = self.layout.active(self.layout.focused) {
                    if matches!(t.target, Target::Terminal { .. }) {
                        let offset = self.terminal_scroll.entry(t.id).or_default();
                        if verb == "terminal-live" {
                            *offset = 0;
                        } else if let Ok(delta) = rest.parse::<isize>() {
                            *offset = offset
                                .saturating_add_signed(delta)
                                .min(aw_terminal::SCROLLBACK);
                        } else {
                            self.notice =
                                "terminal-scroll -20|20; positive means older rows".into();
                            accepted = false;
                        }
                    } else {
                        self.notice = "Focus a terminal tab".into();
                        accepted = false;
                    }
                } else {
                    self.notice = "Focus a terminal tab".into();
                    accepted = false;
                }
            }
            "stage" | "unstage" => {
                if let Some(id) = self.review_id() {
                    let action = if verb == "stage" {
                        aw_git::IndexAction::Stage
                    } else {
                        aw_git::IndexAction::Unstage
                    };
                    match self.git.index_request(&id, action) {
                        Ok(request) => {
                            accepted = self.owner(worker, Command::GitIndex(request), false)
                        }
                        Err(error) => {
                            self.notice = error;
                            accepted = false;
                        }
                    }
                } else {
                    self.notice =
                        "Focus an exact changed-file diff. No stage-all operation.".into();
                    accepted = false;
                }
            }
            "comment" => {
                if let (Some(id), Some((number, text))) = (self.review_id(), rest.split_once(' ')) {
                    match number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
                        Some(row) => match self.git.comment(&id, row, text) {
                            Ok(()) => {
                                self.notice = "Comment attached to this exact snapshot; send-review copies to composer".into();
                            }
                            Err(e) => {
                                self.notice = e;
                                accepted = false;
                            }
                        },
                        None => {
                            self.notice = "comment DIFF_ROW TEXT (rows start at 1)".into();
                            accepted = false;
                        }
                    }
                } else {
                    self.notice = "Focus diff; comment DIFF_ROW TEXT".into();
                    accepted = false;
                }
            }
            "send-review" => accepted = self.send_review_feedback(),
            "reviewed" => {
                if let Some(id) = self
                    .review_id()
                    .filter(|id| self.git.review_access(id).is_some())
                {
                    if !self.git.reviewed.remove(&id) {
                        self.git.reviewed.insert(id);
                    }
                    self.git.revision = self.git.revision.wrapping_add(1);
                    self.notice.clear();
                } else {
                    self.notice = "Focus an available diff before marking it reviewed".into();
                    accepted = false;
                }
            }
            "hunk-next" | "hunk-prev" => accepted = self.step_hunk(verb == "hunk-next"),
            _ => return None,
        }
        Some(accepted)
    }
}
