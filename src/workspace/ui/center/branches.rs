//! One explicit, bounded read. Filtering never selects a root or a writer.
use super::*;

impl Center {
    pub(super) fn filtering_machines(&self) -> bool {
        self.mode == Mode::Filter || self.machine_filter.is_some()
    }
}

impl Ui {
    pub(super) fn session_machines(&self) -> Vec<Card> {
        let mut cards = vec![Card {
            title: "This machine".into(),
            detail: "Local sessions".into(),
            group: Group::Local,
            target: Destination::Filter(None),
        }];
        if let Some(catalog) = &self.remote_catalog {
            for (index, target) in catalog.targets().iter().enumerate() {
                if !target.agents {
                    continue;
                }
                cards.push(Card {
                    title: catalog.title(index),
                    detail: if catalog.agent_admission(&target.id).is_ok() {
                        "Recent branches only".into()
                    } else {
                        "Access unavailable".into()
                    },
                    group: Group::Remote,
                    target: Destination::Filter(Some(target.id.clone())),
                });
            }
        }
        cards
    }

    pub(super) fn filter_machine_sessions(&mut self, id: String) {
        self.center.page = Some(Page::Sessions);
        self.center.switch(Mode::List);
        self.center.machine_filter = Some(id.clone());
        if !self.request_remote_agents(&id) {
            self.center.notice = Some(self.notice.clone());
        }
    }

    pub(super) fn branch_filter_label(&self) -> Option<String> {
        if self.center.page != Some(Page::Sessions) {
            return None;
        }
        let catalog = self.remote_catalog.as_ref()?;
        if self.center.mode == Mode::Filter {
            return Some("Filter sessions by machine".into());
        }
        if let Some(id) = &self.center.machine_filter {
            let name = catalog
                .targets()
                .iter()
                .position(|entry| entry.id == *id)
                .filter(|_| catalog.agent_admission(id).is_ok())
                .map(|i| catalog.title(i))
                .unwrap_or_else(|| "Unavailable".into());
            Some(format!("m Filter: {name} · Recent only"))
        } else {
            catalog
                .targets()
                .iter()
                .any(|entry| entry.agents)
                .then(|| "m Filter".into())
        }
    }

    pub(super) fn machine_branches(&self) -> Vec<Card> {
        let Some(entry) = self.remote_agent_listing().filter(|entry| {
            self.center.machine_filter.as_ref() == Some(&entry.listing.source.target_id)
        }) else {
            return vec![];
        };
        let query = self.center.query().to_lowercase();
        entry
            .listing
            .targets
            .iter()
            .enumerate()
            .filter_map(|(index, branch)| {
                let title = aw_editor::display(&branch.title);
                let detail = aw_editor::display(&branch.branch_name);
                let terms = format!("{title} {detail} {}", entry.listing.machine).to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| terms.contains(word))
                    .then(|| Card {
                        title: title.to_string(),
                        detail: detail.to_string(),
                        group: Group::Remote,
                        target: Destination::RemoteBranch {
                            generation: entry.generation,
                            index,
                        },
                    })
            })
            .collect()
    }

    pub(super) fn empty_machine_sessions(&self, frame: &mut Frame<'_>, area: Rect, p: Palette) {
        let id = self.center.machine_filter.as_deref();
        let message = if self
            .remote_agent_pending
            .as_ref()
            .is_some_and(|v| Some(v.2.as_str()) == id)
        {
            "Checking authorized remote branches…"
        } else if self
            .remote_agent_listing()
            .is_none_or(|v| Some(v.listing.source.target_id.as_str()) != id)
        {
            "Listing unavailable or expired · F5 to check access · Esc for local sessions"
        } else if self.center.query().is_empty() {
            "No recent branches returned · only authorized branches are listed"
        } else {
            "No matching recent branches · Esc clears the search"
        };
        frame.render_widget(
            Paragraph::new(message)
                .style(p.text_style())
                .wrap(ratatui::widgets::Wrap { trim: true }),
            area,
        );
    }
}
