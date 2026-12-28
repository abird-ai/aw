//! Back follows existing tabs. Their readers, viewports and editor stay in place.
use super::*;
use aw_workspace::Tab;

pub(super) struct Trail {
    store: Option<String>,
    actor: String,
    session: Option<String>,
    branch: Option<String>,
    input: bool,
    sessions: Option<(Id, SessionScope)>,
    tabs: Vec<Tab>,
}

impl Trail {
    fn hint(&self) -> &'static str {
        match self.tabs.last().map(|tab| &tab.target) {
            Some(Target::AgentView { remote: None, .. }) => "Read only · & family · Esc back",
            _ if self.tabs.len() == 2 && self.tabs[0].target == Target::Conversation => {
                "Read-only branch · Esc returns to the local draft"
            }
            _ => "Read-only branch · Esc back",
        }
    }

    fn current(&self, ui: &Ui) -> bool {
        let s = &ui.snapshot;
        self.store == s.store_id
            && self.actor == s.actor
            && self.session == s.session
            && self.branch == s.branch_id
            && self.tabs.last().is_some_and(|last| {
                ui.layout
                    .active(ui.layout.focused)
                    .is_some_and(|t| t.id == last.id && t.target == last.target)
            })
    }
}

impl Ui {
    pub(super) fn inspect_branch(&mut self, open: impl FnOnce(&mut Ui) -> bool) {
        self.inspect_from(None, open);
    }

    pub(in crate::workspace::ui) fn inspect_from(
        &mut self,
        sessions: Option<(Id, SessionScope)>,
        open: impl FnOnce(&mut Ui) -> bool,
    ) -> bool {
        let trail = self.center.inspection.as_ref().filter(|t| t.current(self));
        let continuing = trail.is_some();
        let input = self.input;
        let origin = self
            .layout
            .active(self.layout.focused)
            .filter(|t| matches!(t.target, Target::Conversation | Target::AgentView { .. }));
        let start = (!continuing && (origin.is_some() || sessions.is_some())).then(|| Trail {
            store: self.snapshot.store_id.clone(),
            actor: self.snapshot.actor.clone(),
            session: self.snapshot.session.clone(),
            branch: self.snapshot.branch_id.clone(),
            input,
            sessions,
            tabs: origin.cloned().into_iter().collect(),
        });
        // Revisiting an open tab can otherwise grow the trail past the tab limit.
        let full = trail.is_some_and(|t| t.tabs.len() >= aw_workspace::MAX_TABS);
        if full {
            self.notice = "Inspection limit · Esc to go back first".into();
        }
        if full || !open(self) {
            self.input = input;
            if self.center.is_open() {
                self.center.notice = Some(self.notice.clone());
            }
            return false;
        }
        if self.center.is_open() {
            self.center.close();
        }
        if !continuing {
            self.center.inspection = start;
        }
        if let (Some(trail), Some(tab)) = (
            &mut self.center.inspection,
            self.layout.active(self.layout.focused),
        ) {
            if trail.tabs.last().is_none_or(|last| last.id != tab.id) {
                trail.tabs.push(tab.clone());
            }
            self.notice = trail.hint().into();
        }
        true
    }

    pub(in crate::workspace::ui) fn back_to_center_draft(&mut self) -> bool {
        // Esc in Help or a sibling pane belongs to that view, not this trail.
        if !self
            .center
            .inspection
            .as_ref()
            .is_some_and(|t| t.current(self))
        {
            return false;
        }
        let mut trail = self.center.inspection.take().expect("current trail");
        let current = trail.tabs.pop().expect("current tab checked");
        self.notice.clear();
        if let Some(previous) = trail.tabs.last() {
            let tab = previous.id;
            let Some(group) = self.layout.group_for(tab).filter(|_| {
                self.layout
                    .tabs
                    .get(&tab)
                    .is_some_and(|t| t.target == previous.target)
            }) else {
                self.notice = "Original view changed · select it explicitly".into();
                return true;
            };
            self.apply(Action::Select { group, tab });
            self.input = trail.input && previous.target == Target::Conversation;
            if trail.tabs.len() > 1 || trail.sessions.is_some() {
                self.notice = trail.hint().into();
                self.center.inspection = Some(trail);
            }
        } else if let Some((pane, scope)) = trail.sessions {
            if !self.return_to_sessions(pane, scope, &current.target) {
                self.notice = "Original Sessions row changed · select it explicitly".into();
            }
        }
        true
    }

    fn return_to_sessions(&mut self, pane: Id, scope: SessionScope, target: &Target) -> bool {
        let Target::AgentView {
            session_id,
            branch_id,
            ..
        } = target
        else {
            return false;
        };
        let key = (pane, Navigator::Sessions);
        if !matches!(
            self.layout.panes.get(&pane),
            Some(Pane::Navigator {
                kind: Navigator::Sessions
            })
        ) || self
            .nav
            .get(&key)
            .is_none_or(|state| state.session_scope != scope)
        {
            return false;
        }
        let Some(index) = self.session_rows(pane).iter().position(|row| {
            matches!(&row.item, NavigatorItem::SessionBranch { session, branch }
                if session == session_id && branch == branch_id)
        }) else {
            return false;
        };
        self.nav.entry(key).or_default().selected = index;
        if self.explorer_pane() == Some(pane) {
            self.reveal_explorer();
        }
        self.apply(Action::Focus(pane));
        true
    }
}
