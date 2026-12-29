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

    pub(super) fn can_submit_input(&mut self) -> bool {
        if self.input_pending.is_some() {
            self.notice = "Waiting for Input receipt · draft kept".into();
        } else if self.recovery_seen != self.snapshot.rejected_revision {
            self.notice =
                "Resolve the earlier draft with F1 → Recover Draft or Discard Recovery first"
                    .into();
        } else {
            return true;
        }
        false
    }

    pub(super) fn receive_owner_draft(&mut self) {
        // The owner sends the private text before clearing state_pending. A
        // rejected pull instead uses the ordinary command recovery path.
        if !self.snapshot.state_pending {
            if let Some(PendingInput::Pull(rx)) = &mut self.input_pending {
                let result = rx.try_recv();
                if matches!(
                    result,
                    Err(tokio::sync::oneshot::error::TryRecvError::Empty)
                ) {
                    return;
                }
                self.input_pending = None;
                if let Ok(mut text) = result {
                    crate::terminal::escape_prompt(&mut text);
                    self.restore_unsent(text, "Pulled to composer · nothing sent");
                }
            }
        }
        if self.snapshot.rejected_revision != self.recovery_seen {
            if self.exit == Some(Exit::ConfigureProvider) {
                self.exit = None;
            }
            // A later rejection must not evict a pulled draft. Keep it in
            // the owner projection until the first recovery is resolved.
            if !self.draft.is_empty() && !self.recovery.is_empty() {
                self.notice = "Newer draft retained · recover the earlier draft first, then the rejected input".into();
                return;
            }
            self.recovery_seen = self.snapshot.rejected_revision;
            let mut text = self.snapshot.rejected_prompt.clone();
            // A rejected literal prompt can itself look like a management command.
            let notice = if self.rejection_is_command {
                "Input command returned · check /pending before retrying"
            } else {
                crate::terminal::escape_prompt(&mut text);
                "Preflight failed; rejected input returned to your composer. No automatic retry."
            };
            self.restore_unsent(text, notice);
        }
    }

    pub(super) fn recover_draft(&mut self) {
        if !self.recovery.is_empty() && self.draft.is_empty() {
            let text = std::mem::take(&mut self.recovery);
            self.restore_unsent(text, "Draft recovered · nothing sent");
            self.receive_owner_draft();
        }
    }

    fn restore_unsent(&mut self, text: String, notice: &str) {
        if !self.draft.is_empty() {
            self.recovery = text;
            self.notice =
                "Newer draft retained · clear it, then F1 → Recover Draft for the unsent text"
                    .into();
        } else if text.len() > aw_editor::MAX_DRAFT_BYTES {
            self.recovery = text;
            self.notice = "Unsent text exceeds the composer limit · kept in recovery".into();
        } else {
            self.draft.set(text).expect("checked draft length");
            self.composer.reset_after_external_edit();
            self.notice = notice.into();
        }
    }

    pub(super) fn can_leave_workspace(&mut self) -> bool {
        if self.input_pending.is_some() {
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
        if self.input_pending.is_some() || self.snapshot.busy || self.snapshot.state_pending {
            self.notice = "Wait for the current Agent · draft preserved".into();
        } else if !self.recovery.is_empty() || self.recovery_seen != self.snapshot.rejected_revision
        {
            self.notice =
                "Resolve unsent recovery text before changing the session or branch".into();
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
    fn pulled_text_is_literal_and_never_overwrites_a_newer_edit() {
        let mut ui = super::super::render_tests::model();
        let (tx, rx) = tokio::sync::oneshot::channel();
        ui.input_pending = Some(PendingInput::Pull(rx));
        assert!(!ui.can_leave_workspace());
        ui.draft.set("newer edit").unwrap();
        ui.draft.left();
        let newer = ui.draft.clone();
        let text = "/pending hold";
        tx.send(text.to_owned()).unwrap();
        ui.set_snapshot(ui.snapshot.clone());
        assert_eq!(ui.draft, newer);
        assert_eq!(ui.recovery, "//pending hold");
        ui.draft.clear();
        ui.recover_draft();
        let choices = ui.snapshot.completions(ui.draft.text());
        assert!(choices.is_empty());
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let action = ui
            .composer
            .handle(&choices, &mut ui.draft, enter, &[])
            .unwrap();
        assert_eq!(action, ComposerAction::Submit("//pending hold".into()));
        let prompt = crate::terminal::escaped_prompt(ui.draft.text()).unwrap();
        assert_eq!(prompt.as_deref(), Some(text));
        assert!(ui.input_pending.is_none() && ui.exit.is_none());
    }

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
