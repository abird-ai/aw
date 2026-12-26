//! Local owner controls for the selected provider. The durable configuration
//! and account registry are not an editable Session preferences store.
use crate::{model_cli, tui::feedback::Feedback, Host};
use aw::{
    config::{Profile, ReasoningEffort},
    terminal, Error, Result,
};

impl Host {
    pub(super) fn model_policy_command(
        &mut self,
        input: Option<&str>,
        feedback: &mut Feedback,
    ) -> Result<()> {
        let profile = &self.settings.profile;
        if let Some(value) = input {
            let policy = match value {
                "default" => None,
                _ => Some(model_cli::parse_policy(value)?),
            };
            let next = profile.with_session_policy(policy)?;
            self.install_runtime_profile(next)?;
        }
        let profile = &self.settings.profile;
        let model = profile
            .model
            .as_deref()
            .ok_or(Error::Denied("select a model first"))?;
        let view = serde_json::json!({
            "model": model,
            "discovery": profile.discovery_mode(),
            "layers": profile.policy_sources(model),
            "effective": profile.resolve_model(model)?,
            "policy": profile.explain_model(model)?,
            "session": profile.session_policy(),
        });
        if feedback.is_fullscreen() {
            return feedback.json(&view);
        }
        feedback.line(format_args!("{}", terminal::safe_text(&view.to_string())));
        Ok(())
    }

    pub(super) fn set_reasoning_effort(&mut self, effort: ReasoningEffort) -> Result<()> {
        let profile = &self.settings.profile;
        let mut policy = profile.session_policy().cloned().unwrap_or_default();
        let model = profile
            .model
            .clone()
            .ok_or(Error::Denied("select a model first"))?;
        policy.models.entry(model).or_default().reasoning_effort = Some(effort);
        self.install_runtime_profile(profile.with_session_policy(Some(policy))?)
    }

    #[cfg(feature = "durable")]
    pub(super) fn select_runtime_model(&mut self, model: &str) -> Result<()> {
        self.settings.profile.resolve_model(model)?;
        if let Some(agent) = &mut self.agent {
            agent.set_model(model)?;
        }
        self.record_model_selection(model.into());
        Ok(())
    }

    #[cfg(feature = "durable")]
    pub(super) fn record_model_selection(&mut self, model: String) {
        let previous = self.settings.profile.model.replace(model);
        self.clear_stale_compaction(previous.as_deref());
    }

    fn clear_stale_compaction(&mut self, previous: Option<&str>) {
        // A startup override may precede the first model selection.
        if previous.is_some() && previous != self.settings.profile.model.as_deref() {
            self.initial_compaction = None;
        }
    }

    pub(super) fn install_runtime_profile(&mut self, next: Profile) -> Result<()> {
        #[cfg(feature = "durable")]
        if self.actor_owner.is_some() || self.account_selector.is_some() {
            return Err(Error::Denied(
                "model settings belong to the executing Agent",
            ));
        }
        next.validate()?;
        let model = next
            .model
            .as_deref()
            .ok_or(Error::Denied("select a model first"))?;
        next.resolve_model(model)?;
        let mut method = None;
        if let Some(agent) = self.agent.as_ref() {
            agent.check_profile_change()?;
            if self.settings.profile.model == next.model {
                method = agent
                    .compaction_choice(&agent.default_selection()?)?
                    .filter(|c| !c.inherited)
                    .map(|c| c.active);
            }
        }
        let previous = std::mem::replace(&mut self.settings.profile, next);
        if let Err(error) = self.rebuild_agent_for_runtime_profile() {
            self.settings.profile = previous;
            return Err(error);
        }
        if method.is_some() {
            self.initial_compaction = method;
        } else {
            self.clear_stale_compaction(previous.model.as_deref());
        }
        Ok(())
    }

    pub(super) fn reset_memory_session(&mut self) -> Result<()> {
        if self.settings.profile.session_policy().is_some() {
            self.install_runtime_profile(self.settings.profile.with_session_policy(None)?)?;
        }
        if let Some(agent) = &mut self.agent {
            agent.reset()?;
        }
        self.initial_compaction = None;
        Ok(())
    }

    /// Switch a durable target without letting a previous Session's policy
    /// escape. Restore both the old Agent and settings on failed admission.
    #[cfg(feature = "durable")]
    pub(super) fn with_new_model_scope(
        &mut self,
        scope: aw::config::ModelScope,
        switch: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        if let Some(agent) = &self.agent {
            agent.check_profile_change()?;
        }
        let previous = self.settings.profile.clone();
        let old_scope = std::mem::replace(&mut self.file_config.model_scope, scope);
        let pending = self.initial_compaction.take();
        self.file_config
            .bind_model_policy(&self.settings.profile_name, &mut self.settings.profile);
        if let Err(error) = switch(self) {
            self.settings.profile = previous;
            self.file_config.model_scope = old_scope;
            self.initial_compaction = pending;
            return Err(error);
        }
        Ok(())
    }
}
