//! Local composer state only. Never saved in the layout, history or a shared draft.
use super::*;
use aw::config::WorkspaceBranch;

// An Editor includes its own bounded undo and kill buffers, not just the text.
const MAX_PARKED: usize = 4;

pub(super) fn branch(s: &Snapshot) -> Option<WorkspaceBranch> {
    Some(WorkspaceBranch {
        store: s.store_id.clone()?,
        actor: s.actor.clone(),
        session: s.session.clone()?,
        branch: s.branch_id.clone()?,
    })
}

impl Ui {
    pub(super) fn has_unsent_text(&self) -> bool {
        !self.draft.is_empty() || !self.recovery.is_empty() || !self.parked.is_empty()
    }

    pub(super) fn can_leave_workspace(&mut self) -> bool {
        if self.input_pending {
            self.notice = "Wait for the Input receipt".into();
        } else if self.switching {
            self.notice = "Wait for the current Agent selection".into();
        } else if !self.parked.is_empty() {
            self.notice = "Other drafts in Command Center · resume and send or clear each before leaving Workspace".into();
        } else {
            return true;
        }
        false
    }

    pub(super) fn can_change_branch(&mut self, command: &Command) -> bool {
        if self.input_pending || self.snapshot.busy || self.snapshot.state_pending {
            self.notice = "Wait for the current Agent · draft preserved".into();
        } else if !self.recovery.is_empty() || self.recovery_seen != self.snapshot.rejected_revision
        {
            self.notice = "Resolve rejected input before changing the session or branch".into();
        } else if self.draft.is_empty() {
            return true;
        } else if !matches!(
            command,
            Command::Resume { .. } | Command::New | Command::Switch(_) | Command::Fork { .. }
        ) || branch(&self.snapshot).is_none_or(|key| self.parked.contains_key(&key))
        {
            self.notice = "Draft preserved · send or explicitly clear it before switching".into();
        } else if self.parked.len() >= MAX_PARKED {
            self.notice =
                "Four other drafts · send or clear the current draft before switching".into();
        } else {
            return true;
        }
        false
    }

    // Only an explicit selection followed by a changed owner projection enters
    // here. A rejected switch leaves the editor (including history) untouched.
    pub(super) fn exchange_branch_drafts(&mut self, next: &Snapshot) {
        let outgoing = std::mem::take(&mut self.draft);
        self.composer = ComposerInteraction::default();
        self.can_submit = false;
        if !outgoing.is_empty() {
            let key = branch(&self.snapshot).expect("only saved branches can park a draft");
            self.parked.insert(key, outgoing);
        }
        if let Some(editor) = branch(next).and_then(|key| self.parked.remove(&key)) {
            self.draft = editor;
            self.notice = "Draft restored · nothing sent".into();
        } else if !self.parked.is_empty() {
            self.notice = "Draft kept in Workspace · resume its branch to continue".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owner_confirmed_selection_exchanges_editors() {
        let mut ui = super::super::render_tests::model_with_fork();
        ui.snapshot.session = Some("user-session".into());
        ui.snapshot.branch_id = Some("main".into());
        ui.draft.left();
        let original = ui.draft.clone();
        let main = ui.snapshot.clone();
        let mut feature = main.clone();
        feature.branch_id = Some("feature".into());
        let switch = Command::Switch("feature".into());
        assert!(ui.can_change_branch(&switch));
        ui.switching = true;
        let mut pending = main.clone();
        pending.state_pending = true;
        ui.set_snapshot(pending);
        assert!(!ui.can_leave_workspace());
        ui.set_snapshot(main.clone()); // refused
        assert!(!ui.switching && ui.parked.is_empty());
        assert_eq!(ui.draft, original);

        ui.switching = true;
        ui.set_snapshot(feature.clone());
        assert!(ui.draft.is_empty() && ui.has_unsent_text());
        assert!(!ui.return_to_agent());
        ui.draft.set("fork only").unwrap();
        ui.draft.left();
        let fork = ui.draft.clone();
        let mut other = main.clone();
        other.actor = "other".into();
        ui.switching = true;
        ui.set_snapshot(other);
        assert!(ui.draft.is_empty());
        ui.switching = true;
        ui.set_snapshot(main);
        assert_eq!(ui.draft, original);
        ui.recovery = "rejected".into();
        assert!(!ui.can_change_branch(&switch));
        ui.recovery.clear();
        assert!(ui.can_change_branch(&switch));
        ui.switching = true;
        ui.set_snapshot(feature);
        assert_eq!(ui.draft, fork);
    }
}
