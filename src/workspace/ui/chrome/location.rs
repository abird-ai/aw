//! Focused human view and Agent tool binding are independent. Display only
//! known locations; never resolve a layout hint, launch a job or probe a peer.
use super::*;
use std::path::Path;

struct Place {
    site: String,
    root: Option<String>,
    link: Option<Control>,
}

impl Place {
    fn named(site: &str) -> Self {
        Self {
            site: site.into(),
            root: None,
            link: None,
        }
    }

    fn local(root: &Path) -> Self {
        Self {
            site: "local".into(),
            root: Some(extensions::compact_path(&root.to_string_lossy())),
            link: None,
        }
    }

    // Reserve room for both parts. Prefer the end of a long path over a
    // common prefix that would make different checkouts look identical.
    fn label(&self, width: u16) -> String {
        let Some(root) = self.root.as_deref().filter(|_| width >= 10) else {
            return caption(&self.site, width);
        };
        let separator = if width >= 24 { " · " } else { ":" };
        let room = width - separator.width() as u16;
        let root_budget = root.width().min(usize::from(room / 2)) as u16;
        let site = caption(&self.site, room - root_budget);
        let limit = room - site.width() as u16;
        let tail = if root.width() > usize::from(limit) {
            let mut parts = root.trim_end_matches('/').rsplit('/');
            let mut tail = parts.next().unwrap_or(root).to_owned();
            for part in parts {
                if tail.width() + 3 + part.width() > usize::from(limit) {
                    break;
                }
                tail = format!("{part}/{tail}");
            }
            if tail.width() + 2 <= usize::from(limit) {
                format!("…/{tail}")
            } else {
                tail
            }
        } else {
            root.to_owned()
        };
        format!("{site}{separator}{}", caption(&tail, limit))
    }
}

pub(super) struct Locations {
    view: Option<Place>,
    tools: Place,
}

impl Ui {
    fn multiple_machines(&self) -> bool {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if self
            .remote_catalog
            .as_ref()
            .is_some_and(|c| !c.targets().is_empty())
        {
            return true;
        }
        self.snapshot.execution_site != "local"
    }

    fn local_view(&self, root: Option<&Path>) -> Option<Place> {
        match root {
            None => Some(Place::named("unavailable")),
            Some(path)
                if Some(path) == self.snapshot.agent_root.as_deref()
                    && !self.multiple_machines() =>
            {
                None
            }
            Some(path) => Some(Place::local(path)),
        }
    }

    fn focused_place(&self) -> Option<Place> {
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Some((site, root)) = self.remote_location(self.focused_surface()) {
            return Some(Place {
                site,
                root: root.map(str::to_owned),
                link: Some(Control::MachineLocation),
            });
        }
        let pane = self.layout.focused;
        let unavailable = || Some(Place::named("Remote unavailable"));
        let files = |id: &ScopeId| {
            if crate::workspace::files::remote_scope(id) {
                unavailable()
            } else {
                self.local_view(self.file_scopes.label(id))
            }
        };
        match self.layout.panes.get(&pane)? {
            Pane::Navigator {
                kind: Navigator::Files,
            } => files(self.layout.files_scope_for(pane)?),
            Pane::Navigator {
                kind: Navigator::Git,
            } => {
                let context = self.layout.git_context_for(pane)?;
                if git::remote_id(&context.0) {
                    unavailable()
                } else {
                    self.local_view(self.git.contexts.label(context))
                }
            }
            Pane::Navigator {
                kind: Navigator::Sessions,
            } => None,
            Pane::Group { .. } => match &self.layout.active(pane)?.target {
                Target::File { scope_id, .. } => files(scope_id),
                Target::Diff { review } if git::remote_id(review) => unavailable(),
                Target::Diff { review } => {
                    let access = self.git.review_access(review);
                    self.local_view(
                        access
                            .as_ref()
                            .and_then(|a| a.local_repo())
                            .map(|r| r.root()),
                    )
                }
                Target::AgentView {
                    remote: Some(_), ..
                } => unavailable(),
                Target::AgentView { remote: None, .. } => Some(Place::named("Local session")),
                // The PTY footer owns the site and shell identity. Its root
                // is a launch directory, never a claim about the current cwd.
                Target::Terminal { .. } => Some(self.terminal().map_or_else(
                    || Place::named("Terminal unavailable"),
                    |pty| Place {
                        site: "Terminal launch".into(),
                        root: Some(pty.root.display().to_string()),
                        link: None,
                    },
                )),
                _ => None,
            },
        }
    }

    pub(super) fn header_locations(&self) -> Option<Locations> {
        let view = self.focused_place();
        let tools = match self.snapshot.execution_site.as_str() {
            "local" => match self.snapshot.agent_root.as_deref() {
                Some(path) => {
                    if view.is_none() && path == self.root && !self.multiple_machines() {
                        return None;
                    }
                    Place::local(path)
                }
                None => Place::named("local · root unavailable"),
            },
            // Never append the local tool root to a remote execution site.
            site => Place::named(site),
        };
        Some(Locations { view, tools })
    }

    pub(super) fn draw_locations(
        &mut self,
        frame: &mut Frame<'_>,
        row: Rect,
        locations: Locations,
    ) {
        let palette = crate::tui::theme::palette_for(&self.ui_config);
        let muted = Style::default().fg(palette.muted);
        let compact = row.width < 64;
        let tools = if compact { "Agent " } else { "Agent tools: " };
        let mut spans = Vec::new();
        let mut remaining = row.width;
        if let Some(view) = locations.view {
            let linked = view.link.is_some();
            let prefix = match (compact, linked) {
                (true, _) => "View ",
                (false, true) => "Remote view: ",
                (false, false) => "View: ",
            };
            let suffix = if linked { " ▾" } else { "" };
            let divider = if compact { " │ " } else { "  │  " };
            let available = usize::from(row.width)
                .saturating_sub(prefix.width() + suffix.width() + divider.width() + tools.width());
            let limit = available.saturating_sub((available * 2 / 5).min(40)) as u16;
            let label = format!("{prefix}{}{suffix}", view.label(limit));
            let width = label.width() as u16;
            if let Some(control) = view.link {
                self.hit(
                    Rect {
                        width: width.min(row.width),
                        ..row
                    },
                    Hit::Control(control),
                );
            }
            let style = if linked {
                Style::default().fg(palette.accent)
            } else {
                palette.text_style()
            };
            spans.push(Span::styled(label, style.add_modifier(Modifier::BOLD)));
            spans.push(Span::styled(divider, muted));
            remaining = remaining.saturating_sub(width + divider.width() as u16);
        }
        spans.push(Span::styled(tools, muted));
        spans.push(Span::styled(
            locations
                .tools
                .label(remaining.saturating_sub(tools.width() as u16)),
            palette.text_style(),
        ));
        frame.render_widget(Paragraph::new(Line::from(spans)), row);
    }
}
