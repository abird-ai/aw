//! Local connection ownership. Saving settings and selecting an execution
//! profile are deliberately separate; only the latter starts a fresh context.
use crate::{model_cli, runtime, tui::onboarding::OnboardingOutcome, Host};
use aw::{
    config::{self, FileConfig, Profile, ProfileUpdate},
    Error, Result,
};
use std::collections::BTreeMap;

pub(crate) type Profiles = BTreeMap<String, Profile>;

impl Host {
    pub(crate) fn save_connections(
        &mut self,
        profiles: &mut Profiles,
        next: FileConfig,
        key: Option<&aw::connection_keys::ApiKey>,
    ) -> Result<()> {
        self.config_persistence.commit(&next, key)?;
        self.file_config = next;
        *profiles = self.file_config.connections();
        Ok(())
    }

    pub(crate) fn apply_connection(
        &mut self,
        profiles: &mut Profiles,
        update: ProfileUpdate,
        key: Option<&aw::connection_keys::ApiKey>,
    ) -> Result<Profile> {
        let (next, profile) = config::apply_profile_update(&self.file_config, update)?;
        self.save_connections(profiles, next, key)?;
        Ok(profile)
    }

    fn check_profile_change(&self) -> Result<()> {
        #[cfg(feature = "durable")]
        if self.actor_owner.is_some() {
            return Err(Error::Denied("the executing Actor owns its connection"));
        }
        if let Some(agent) = &self.agent {
            agent.check_profile_change()?;
        }
        Ok(())
    }

    pub(crate) fn select_connection(&mut self, name: &str, profiles: &Profiles) -> Result<()> {
        self.check_profile_change()?;
        let mut next = profiles
            .get(name)
            .cloned()
            .ok_or_else(|| Error::Config("unknown profile".into()))?;
        self.file_config.bind_model_policy(name, &mut next);
        model_cli::apply_startup(&mut next, None, None, true)?;
        next.validate()?;
        #[cfg(not(feature = "durable"))]
        if next.model.is_none() {
            return Err(Error::Config(
                "profile has no model; set /model or use --model-id".into(),
            ));
        }
        self.activate_profile(name.into(), next)
    }

    pub(crate) fn onboarding_update(
        &mut self,
        outcome: OnboardingOutcome,
    ) -> Result<Option<(ProfileUpdate, Option<aw::connection_keys::ApiKey>)>> {
        match outcome {
            OnboardingOutcome::Skip => Ok(None),
            OnboardingOutcome::Save(update, key) => Ok(Some((*update, key))),
            #[cfg(feature = "oidc")]
            OnboardingOutcome::ChatGptPlan { profile_name } => {
                self.flush_config()?;
                let actor = crate::sessions::actor(&self.context, false)?;
                let store = self.sqlite_store()?;
                let host_id = crate::ensure_chatgpt_host_id(
                    self.config_path.as_deref(),
                    &mut self.file_config,
                )?;
                crate::chatgpt_plan_profile_update(
                    store,
                    &actor,
                    &self.file_config,
                    host_id,
                    profile_name,
                )
                .map(|update| update.map(|u| (u, None)))
            }
            #[cfg(not(feature = "oidc"))]
            OnboardingOutcome::ChatGptPlan { .. } => {
                Err(Error::Denied("ChatGPT sign-in requires an OIDC build"))
            }
        }
    }

    pub(crate) fn configure_missing_model(&mut self, profiles: &mut Profiles) -> Result<bool> {
        self.check_profile_change()?;
        let outcome =
            crate::tui::onboarding::run_with_discovery(&self.file_config, &mut |profile| {
                runtime()?.block_on(aw::discovery::discover_models(profile))
            })?;
        let Some((update, key)) = self.onboarding_update(outcome)? else {
            return Ok(false);
        };
        let name = update.name.clone();
        let profile = self.apply_connection(profiles, update, key.as_ref())?;
        self.activate_profile(name, profile)?;
        Ok(true)
    }

    /// Always a fresh catalog request, never an inference or a fallback to the cache.
    pub(crate) async fn check_catalog(&mut self, profile: &Profile) -> Result<Vec<String>> {
        if let Some(connector) = profile.oauth_connector.as_deref() {
            #[cfg(feature = "oidc")]
            {
                if profile.discovery_mode() != config::DiscoveryMode::Online {
                    return Err(Error::Denied(
                        "online model discovery disabled by profile policy",
                    ));
                }
                let actor = crate::sessions::actor(&self.context, false)?;
                let models =
                    aw::oidc_flow::chatgpt_plan_models(&self.sqlite_store()?, &actor, connector)
                        .await?;
                return Ok(models
                    .into_iter()
                    .map(|m| m.slug)
                    .filter(|id| profile.model_allowed(id))
                    .collect());
            }
            #[cfg(not(feature = "oidc"))]
            {
                let _ = connector;
                return Err(Error::Denied(
                    "ChatGPT model discovery requires an OIDC build",
                ));
            }
        }
        aw::catalog::Cache::default_user()?
            .refresh_models(profile)
            .await
    }

    pub(crate) fn remove_connection(
        &mut self,
        profiles: &mut Profiles,
        name: &str,
    ) -> Result<Option<String>> {
        let (next, connector) = self.file_config.without_profile(name)?;
        let selected = self.settings.profile_name == name;
        if selected {
            self.check_profile_change()?;
            #[cfg(feature = "durable")]
            let bound = self.has_persistence() || self.account_selector.is_some();
            #[cfg(all(not(feature = "durable"), feature = "jsonl"))]
            let bound = self
                .sessions
                .as_ref()
                .and_then(|s| s.current_id())
                .is_some();
            #[cfg(not(any(feature = "durable", feature = "jsonl")))]
            let bound = false;
            if bound || self.agent.as_ref().is_some_and(|a| !a.turns().is_empty()) {
                return Err(Error::Denied(
                    "this Session uses the connection; switch profiles before removing it",
                ));
            }
        }
        let notice = if let Some(id) = connector {
            #[cfg(feature = "oidc")]
            {
                self.flush_config()?;
                let current = config::load(self.config_path.as_deref())?;
                if current.profiles.get(name) != self.file_config.profiles.get(name) {
                    return Err(Error::Conflict(
                        "connection changed; reopen before disconnecting",
                    ));
                }
                current.without_profile(name)?;
                let actor = crate::sessions::actor(&self.context, false)?;
                runtime()?.block_on(aw::oidc_flow::disconnect_profile(
                    &self.sqlite_store()?,
                    &actor,
                    &id,
                ))?
            }
            #[cfg(not(feature = "oidc"))]
            {
                let _ = id;
                return Err(Error::Denied("disconnect ChatGPT in an OIDC build"));
            }
        } else {
            None
        };
        self.save_connections(profiles, next, None)?;
        if selected {
            // No inherited endpoint, key, model or automatic fallback. The next
            // prompt goes through explicit setup, exactly as on first launch.
            self.activate_profile(
                "__unconfigured".into(),
                Profile::for_endpoint(self.settings.profile.kind, ""),
            )?;
        }
        Ok(notice)
    }
}
