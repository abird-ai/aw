//! Machine selection is local presentation state. Only opening a view starts a read.
use super::*;
#[cfg(all(feature = "net", feature = "surfaces"))]
use crate::workspace::remote::{remaining, target_active, Family, Outcome};
#[cfg(all(feature = "net", feature = "surfaces"))]
use aw_surfaces::RemoteWorkspaceTargetDescriptor as Descriptor;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Machine {
    Local,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote {
        target: Descriptor,
        expired: bool,
        open: Vec<Jump>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Local(Navigator),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(Family),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Return(Jump),
}

// A preview can reuse a tab ID for another document. Keep the layout generation
// with each hit; never keep paths, titles or remote content in return links.
#[cfg(all(feature = "net", feature = "surfaces"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Jump {
    id: Id,
    generation: u64,
    family: Family,
    kind: &'static str,
}

#[cfg(all(feature = "net", feature = "surfaces"))]
struct LiveView<'a> {
    target: &'a str,
    jump: Jump,
    title: &'a str,
    place: &'a str,
}

#[cfg(all(feature = "net", feature = "surfaces"))]
fn surfaces(
    target: &Descriptor,
) -> impl Iterator<Item = (Family, &'static str, &'static str)> + '_ {
    Family::ALL
        .into_iter()
        .filter(move |family| family.allowed(target))
        .map(|family| {
            (
                family,
                family.label(),
                match family {
                    Family::Files => "files-remote",
                    Family::Git => "git-remote",
                    Family::Agents => "agent-remote",
                },
            )
        })
}

impl Machine {
    fn views(&self) -> Vec<(View, &'static str)> {
        match self {
            Self::Local => Ui::navigator_order()
                .into_iter()
                .map(|(kind, label)| (View::Local(kind), label))
                .collect(),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote {
                target,
                expired: false,
                open,
            } => surfaces(target)
                .map(|(family, label, _)| (View::Remote(family), label))
                .chain(open.iter().map(|&jump| (View::Return(jump), jump.kind)))
                .collect(),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote { expired: true, .. } => Vec::new(),
        }
    }
}

impl Ui {
    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn machine_targets(&self) -> impl Iterator<Item = (String, &Descriptor)> {
        self.remote_catalog.iter().flat_map(|catalog| {
            catalog
                .targets()
                .iter()
                .enumerate()
                .map(move |(i, target)| (catalog.title(i), target))
        })
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(in crate::workspace::ui) fn remote_surfaces(
        &self,
    ) -> impl Iterator<Item = (String, &'static str, String)> + '_ {
        self.machine_targets()
            .filter(|(_, t)| target_active(t))
            .flat_map(|(host, target)| {
                surfaces(target).map(move |(_, name, verb)| {
                    (host.clone(), name, format!("{verb} {}", target.id))
                })
            })
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn live_machine_view(&self, id: Id) -> Option<LiveView<'_>> {
        // Pane and tab IDs share one layout namespace. Only loaded, current
        // projections qualify; a saved descriptor alone never supplies a route.
        let (target, family, kind, title, place) = match self.layout.panes.get(&id) {
            Some(Pane::Navigator {
                kind: Navigator::Files,
            }) => {
                let nav = self.nav.get(&(id, Navigator::Files)).filter(|n| n.loaded)?;
                let reader = self
                    .file_scopes
                    .fresh_remote(self.layout.files_scope_for(id)?)?;
                let directory = if nav.directory.is_empty() {
                    "/"
                } else {
                    nav.directory.as_str()
                };
                (
                    reader.target_id(),
                    Family::Files,
                    "Folder",
                    directory,
                    reader.scope_label(),
                )
            }
            Some(Pane::Navigator {
                kind: Navigator::Git,
            }) => {
                let (reader, root) = self
                    .git
                    .fresh_navigator(id, self.layout.git_context_for(id)?)?;
                let mode = match self.git.panes[&id].mode {
                    git::Mode::Changes => "Changes",
                    git::Mode::Worktrees => "Worktrees",
                    git::Mode::Branches => "Branches",
                };
                (reader.target_id(), Family::Git, "Git", mode, root)
            }
            Some(_) => return None,
            None => match &self.layout.tabs.get(&id)?.target {
                Target::File { scope_id, path } => {
                    let reader = self.file_scopes.fresh_remote(scope_id)?;
                    self.files
                        .get(&FileKey::new(scope_id.clone(), path.clone()))?;
                    (
                        reader.target_id(),
                        Family::Files,
                        "File",
                        path.as_str(),
                        reader.scope_label(),
                    )
                }
                Target::Diff { review } => {
                    let reader = self.git.fresh_review(review)?;
                    let git::ReviewEntry::Remote(display) = self.git.reviews.get(review)? else {
                        return None;
                    };
                    (
                        reader.target_id(),
                        Family::Git,
                        "Review",
                        display.path_label.as_str(),
                        display.root.as_str(),
                    )
                }
                Target::AgentView {
                    remote: Some(source),
                    branch_id,
                    ..
                } if self.agent_view_fresh(id) => {
                    let cache = self.agent_views.get(&id)?.cache.as_ref()?;
                    (
                        source.target_id.as_str(),
                        Family::Agents,
                        "Agent",
                        cache.title.as_str(),
                        branch_id.as_str(),
                    )
                }
                _ => return None,
            },
        };
        Some(LiveView {
            target,
            jump: Jump {
                id,
                generation: self.layout_generation,
                family,
                kind,
            },
            title,
            place,
        })
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(in crate::workspace::ui) fn focused_surface(&self) -> Id {
        let pane = self.layout.focused;
        self.layout.active(pane).map_or(pane, |tab| tab.id)
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn admitted_machine_view(&self, id: Id) -> Option<(usize, LiveView<'_>)> {
        let catalog = self.remote_catalog.as_ref()?;
        let view = self.live_machine_view(id)?;
        let index = catalog.targets().iter().position(|target| {
            target.id == view.target && view.jump.family.allowed(target) && target_active(target)
        })?;
        Some((index, view))
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(in crate::workspace::ui) fn remote_location(
        &self,
        id: Id,
    ) -> Option<(String, Option<&str>)> {
        let (index, view) = self.admitted_machine_view(id)?;
        // An Agent branch has no authorized checkout label.
        let root = (view.jump.family != Family::Agents
            && !view.place.is_empty()
            && view.place.len() <= 1024)
            .then_some(view.place);
        Some((self.remote_catalog.as_ref()?.title(index), root))
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(in crate::workspace::ui) fn show_focused_machine(&mut self) {
        let Some((index, jump)) = self
            .admitted_machine_view(self.focused_surface())
            .map(|(i, v)| (i, v.jump))
        else {
            self.notice = "Remote view no longer available · open Machines to check access".into();
            return;
        };
        self.show_center(Page::Machines);
        // Local precedes the catalog in the machine list.
        self.center
            .select_machine(index + 1, Some(View::Return(jump)));
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn machine_jumps(&self) -> BTreeMap<&str, Vec<Jump>> {
        let mut by_target = BTreeMap::<_, Vec<_>>::new();
        if self.remote_catalog.is_some() {
            for &id in self.layout.panes.keys().chain(self.layout.tabs.keys()) {
                if let Some(view) = self.live_machine_view(id) {
                    by_target.entry(view.target).or_default().push(view.jump);
                }
            }
        }
        by_target
    }

    pub(super) fn machines(&self) -> Vec<Card> {
        let mut cards = Vec::new();
        cards.push(Card {
            group: Group::Local,
            title: "This machine".into(),
            detail: format!("{} · {}", self.root.display(), self.snapshot.actor),
            target: Destination::Machine(Machine::Local),
        });
        #[cfg(all(feature = "net", feature = "surfaces"))]
        let mut jumps = self.machine_jumps();
        #[cfg(all(feature = "net", feature = "surfaces"))]
        cards.extend(self.machine_targets().map(|(title, target)| {
            let left = remaining(target.expires_at);
            let expired = left.is_zero();
            let mut open = jumps.remove(target.id.as_str()).unwrap_or_default();
            open.retain(|jump| !expired && jump.family.allowed(target));
            Card {
                group: Group::Remote,
                title,
                detail: if expired {
                    "Expired".into()
                } else if open.is_empty() {
                    format!("Read-only · {} left", span(left))
                } else {
                    format!("Read-only · {} left · {} open", span(left), open.len())
                },
                target: Destination::Machine(Machine::Remote {
                    target: target.clone(),
                    expired,
                    open,
                }),
            }
        }));
        cards
    }

    // SetNavigator alone would reuse the focused container's Files/Git binding,
    // which may point at a remote source or a different local worktree.
    fn open_local_navigator(&mut self, kind: Navigator) -> bool {
        if kind == Navigator::Sessions {
            self.show_view(WorkspaceView::Sessions);
        } else {
            let files = ScopeId::launch();
            let git = GitContextId::launch();
            let local = self.layout.panes.iter().find_map(|(&id, pane)| {
                if !matches!(pane, Pane::Navigator { .. }) {
                    return None;
                }
                let container = self
                    .layout
                    .container_for(id)
                    .and_then(|id| self.layout.container(id));
                let launch = match kind {
                    Navigator::Files => container
                        .and_then(|c| c.files_scope.as_ref())
                        .is_none_or(|scope| scope == &files),
                    Navigator::Git => container
                        .and_then(|c| c.git_contexts.get(&id))
                        .is_none_or(|context| context == &git),
                    Navigator::Sessions => unreachable!(),
                };
                launch.then_some(id)
            });
            if let Some(pane) = local {
                self.apply(Action::Focus(pane));
                self.set_navigator(kind);
            } else {
                let beside = self.group();
                self.apply(if kind == Navigator::Files {
                    Action::AddFiles {
                        beside,
                        side: Side::Left,
                        scope_id: files,
                    }
                } else {
                    Action::AddGit {
                        beside,
                        side: Side::Left,
                        context_id: git,
                    }
                });
            }
        }
        let pane = self.layout.focused;
        let opened = match kind {
            Navigator::Files => self.layout.files_scope_for(pane) == Some(&ScopeId::launch()),
            Navigator::Git => self.layout.git_context_for(pane) == Some(&GitContextId::launch()),
            Navigator::Sessions => matches!(
                self.layout.panes.get(&pane),
                Some(Pane::Navigator {
                    kind: Navigator::Sessions
                })
            ),
        };
        if !opened {
            return false;
        }
        self.reveal_explorer();
        self.input = false;
        if kind == Navigator::Git {
            self.git.ensure(pane);
        }
        true
    }

    pub(in crate::workspace::ui) fn open_machine_view(&mut self, _browser: &Browser) {
        let index = self.center.selected;
        let Some(Card {
            target: Destination::Machine(machine),
            ..
        }) = self.center.cards.get(index)
        else {
            return;
        };
        let Some(view) = self
            .center
            .machine_view
            .or_else(|| machine.views().first().map(|v| v.0))
        else {
            self.center.notice = Some("No active read grant for this target".into());
            return;
        };
        if !self
            .center
            .hits
            .iter()
            .any(|(_, link)| *link == Link::OpenView(index, view))
        {
            self.center.notice = Some("Reveal the selected view before opening it".into());
            return;
        }
        let accepted = match (machine, view) {
            (Machine::Local, View::Local(kind)) => self.open_local_navigator(kind),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            (
                Machine::Remote {
                    target,
                    expired: false,
                    open,
                },
                view,
            ) => {
                if !target_active(target)
                    || !self
                        .remote_catalog
                        .as_ref()
                        .is_some_and(|c| c.targets().contains(target))
                {
                    self.center.notice = Some(
                        "Remote grant expired or changed · reopen with a current grant".into(),
                    );
                    return;
                }
                match view {
                    View::Return(jump) => {
                        if !open.contains(&jump)
                            || !self
                                .live_machine_view(jump.id)
                                .is_some_and(|v| v.jump == jump && v.target == target.id)
                        {
                            self.center.notice =
                                Some("View changed or expired · select another view".into());
                            return;
                        }
                        self.return_to_view(jump.id)
                    }
                    View::Remote(family) => {
                        let id = target.id.clone();
                        match family {
                            Family::Files => self.authorize_remote_files(_browser, &id),
                            Family::Git => self.authorize_remote_git(&id),
                            Family::Agents => {
                                self.filter_machine_sessions(id);
                                return;
                            }
                        }
                    }
                    View::Local(_) => return,
                }
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            _ => return,
        };
        if accepted {
            self.center.page = None;
        } else {
            self.center.notice = Some(self.notice.clone());
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn return_to_view(&mut self, id: Id) -> bool {
        self.chrome.recents = None;
        self.input = false;
        if let Some(group) = self.layout.group_for(id) {
            self.chrome.leave_dashboard(group);
            self.apply(Action::Select { group, tab: id });
            self.layout.focused == group
                && self.layout.active(group).is_some_and(|tab| tab.id == id)
        } else {
            self.reveal_explorer();
            self.apply(Action::Focus(id));
            self.layout.focused == id
        }
    }
}

#[cfg(all(feature = "net", feature = "surfaces"))]
fn span(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match seconds {
        0 => "<1s".into(),
        1..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        3600..=86399 => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
        _ => format!("{}d {}h", seconds / 86400, seconds / 3600 % 24),
    }
}

impl Ui {
    pub(super) fn machine_details(&mut self, frame: &mut Frame<'_>, body: &mut Rect, p: Palette) {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        {
            self.center.machine_paint = Some(Instant::now());
        }
        let Some(card) = self.center.cards.get(self.center.selected) else {
            return;
        };
        let Destination::Machine(machine) = &card.target else {
            return;
        };
        if body.height < 7 {
            return;
        }

        // Keep the list and its click targets stationary when switching machines.
        let compact = body.height < 10;
        let height = if compact { 4 } else { 6 };
        body.height -= height;
        let mut panel = Rect::new(body.x, body.bottom() + 1, body.width, height - 1);
        let selected = self
            .center
            .machine_view
            .or_else(|| machine.views().first().map(|v| v.0));
        let mut row = |text: &str, style: Style| {
            frame.render_widget(
                Paragraph::new(caption(text, panel.width)).style(style),
                take_rows(&mut panel, 1),
            );
        };
        let muted = Style::default().fg(p.muted);
        match machine {
            Machine::Local => {
                row("Local workspace", p.markdown_strong_style());
                row(
                    &format!("Folder    {}", self.root.display()),
                    p.text_style(),
                );
                if !compact {
                    row(
                        &format!("Actor     {}", self.snapshot.actor),
                        p.text_style(),
                    );
                    row("", muted);
                }
                let tip = match selected {
                    Some(View::Local(Navigator::Files)) => {
                        "Browse the launch folder · Agent root unchanged"
                    }
                    Some(View::Local(Navigator::Git)) => {
                        "Inspect the launch repository · checkout unchanged"
                    }
                    _ => "Browse saved sessions and branches",
                };
                row(tip, muted);
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Machine::Remote {
                target,
                expired,
                open,
            } => {
                let left = remaining(target.expires_at);
                if *expired || left.is_zero() {
                    row("Read grant expired", Style::default().fg(p.warning));
                    row("No remote views available", muted);
                    row("Reopen with a new grant", muted);
                    return;
                }
                row(
                    &format!("Read-only · {} left · {}", span(left), card.title),
                    p.markdown_strong_style(),
                );
                if let Some(View::Return(jump)) = selected {
                    if let Some(live) = self
                        .live_machine_view(jump.id)
                        .filter(|v| open.contains(&jump) && v.jump == jump && v.target == target.id)
                    {
                        row(
                            &format!("{} {} · {}", jump.kind, jump.id, live.title),
                            p.text_style(),
                        );
                        if !compact {
                            row(live.place, muted);
                            row("", muted);
                        }
                        row(
                            "Enter · Return to the open view",
                            Style::default().fg(p.accent),
                        );
                    } else {
                        row("View changed or expired", Style::default().fg(p.warning));
                        row("← → Select another view", muted);
                    }
                    return;
                }
                let mut tip = if open.is_empty() {
                    "Open a view to check access · no background probe"
                } else {
                    "← → Choose ↩ to return without opening a new view"
                };
                for family in Family::ALL {
                    let active = selected == Some(View::Remote(family));
                    if compact && !active {
                        continue;
                    }
                    let (text, color) = if !family.allowed(target) {
                        ("Not granted".into(), p.muted)
                    } else if let Some(last) = self
                        .remote_catalog
                        .as_ref()
                        .and_then(|c| c.latest(target, family))
                    {
                        let elapsed = last.at.elapsed();
                        let status = match last.outcome {
                            Outcome::Checking | Outcome::Reading
                                if elapsed >= crate::workspace::REMOTE_VIEW_FRESHNESS =>
                            {
                                Outcome::Stale
                            }
                            outcome => outcome,
                        };
                        let (label, hint) = status.description();
                        if active {
                            tip = hint;
                        }
                        let color = match status {
                            Outcome::Read | Outcome::Checked => p.success,
                            Outcome::Checking | Outcome::Reading => p.accent,
                            _ => p.warning,
                        };
                        let suffix = if matches!(status, Outcome::Checking | Outcome::Reading) {
                            "elapsed"
                        } else {
                            "ago"
                        };
                        (format!("{label} · {} {suffix}", span(elapsed)), color)
                    } else {
                        ("Not checked".into(), p.muted)
                    };
                    let mark = if active { "›" } else { " " };
                    row(
                        &format!("{mark} {:8}{text}", family.label()),
                        Style::default().fg(color),
                    );
                }
                row(tip, muted);
            }
        }
    }
}

impl Center {
    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(in crate::workspace::ui) fn machine_refresh_due(&self) -> bool {
        if self.page != Some(Page::Machines) {
            return false;
        }
        let tick = self
            .machine_paint
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1));
        self.cards.iter().any(|card| {
            matches!(&card.target, Destination::Machine(Machine::Remote { target, expired: false, .. }) if tick || !target_active(target))
        })
    }

    pub(super) fn select_machine(&mut self, index: usize, view: Option<View>) {
        self.notice = None;
        self.selected = index;
        self.machine_view = view;
    }

    pub(in crate::workspace::ui) fn cycle_view(&mut self, forward: bool) {
        let Some(Card {
            target: Destination::Machine(machine),
            ..
        }) = self.cards.get(self.selected)
        else {
            return;
        };
        let views = machine.views();
        if views.is_empty() {
            return;
        }
        let current = self.machine_view.unwrap_or(views[0].0);
        let next = match views.iter().position(|v| v.0 == current) {
            Some(i) if forward => (i + 1) % views.len(),
            Some(i) => (i + views.len() - 1) % views.len(),
            None if forward => 0,
            None => views.len() - 1,
        };
        self.select_machine(self.selected, Some(views[next].0));
    }
}
impl Ui {
    pub(super) fn machine_card(
        &mut self,
        frame: &mut Frame<'_>,
        mut area: Rect,
        i: usize,
        p: Palette,
    ) {
        let card = &self.center.cards[i];
        let Destination::Machine(machine) = &card.target else {
            return;
        };
        let selected = i == self.center.selected;
        let title = take_rows(&mut area, 1);
        // Resolve display text only while painting. The retained click targets
        // contain no path, review or conversation title.
        let views: Vec<_> = machine
            .views()
            .into_iter()
            .filter_map(|(view, label)| {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if let View::Return(jump) = view {
                    let live = self.live_machine_view(jump.id).filter(|v| v.jump == jump)?;
                    let name = if jump.family == Family::Agents {
                        live.title.strip_prefix("Remote · ").unwrap_or(live.title)
                    } else {
                        live.title
                            .rsplit('/')
                            .next()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(live.title)
                    };
                    return Some((
                        view,
                        format!("↩ {label} {} · {}", jump.id, caption(name, 16)),
                    ));
                }
                Some((view, label.to_owned()))
            })
            .collect();
        let style = if selected {
            p.selected_style()
        } else {
            p.text_style()
        };
        let name = caption(&card.title, title.width);
        let detail = caption(
            &format!("   {}", card.detail),
            title.width.saturating_sub(name.width() as u16),
        );
        let line = Line::from(vec![
            Span::styled(name, style.add_modifier(Modifier::BOLD)),
            Span::styled(detail, if selected { style } else { style.fg(p.muted) }),
        ]);
        frame.render_widget(Paragraph::new(line).style(style), title);
        self.center.hits.push((title, Link::SelectMachine(i, None)));
        if views.is_empty() {
            frame.render_widget(
                Paragraph::new("Grant expired · reopen with a current grant")
                    .style(Style::default().fg(p.warning)),
                area,
            );
            return;
        }
        let active = selected.then_some(self.center.machine_view.unwrap_or(views[0].0));
        let (hits, _) = crate::workspace::tab_strip::draw(frame, area, &views, active, p);
        for (rect, view) in hits {
            // Overflow arrows move the selection; only a complete label opens a reader.
            let full = views
                .iter()
                .any(|(v, label)| *v == view && label.width() + 2 <= usize::from(rect.width));
            self.center.hits.push((
                rect,
                if full {
                    Link::OpenView(i, view)
                } else {
                    Link::SelectMachine(i, Some(view))
                },
            ));
        }
    }
}
