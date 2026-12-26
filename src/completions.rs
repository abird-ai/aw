//! Read-only inputs to the native slash composer. Execution still belongs to
//! the normal command handlers, including their policy and authority checks.
use crate::{
    connections::Profiles,
    tui::completion::{Choices, Value},
    Host,
};
use aw::{
    catalog::{Cache, ModelOrigin},
    config::Profile,
};

pub(crate) fn models(connection: Option<&str>, profile: &Profile) -> Vec<Value> {
    let mut rows = Vec::new();
    let configured = profile.effective_models();
    let mut add = |id: String, origin| {
        if !profile.model_allowed(&id) {
            return;
        }
        let detail = if Some(&id) == profile.model.as_ref() {
            "Current model"
        } else if configured.contains(&id) {
            "Configured model"
        } else {
            match origin {
                ModelOrigin::BundledReference => "Reference · availability unknown",
                ModelOrigin::ProviderDiscovery => "Cached from provider",
                _ => "Configured model",
            }
        };
        rows.push(Value::new(id, detail));
    };
    // Same account-scoped offline view as /models. Never refresh on completion.
    let cached = connection.and_then(|name| {
        Cache::default_user()
            .and_then(|c| c.for_connection(name))
            .and_then(|c| c.view(profile))
            .ok()
    });
    match cached {
        Some(view) => {
            for model in view.models {
                add(model.info.id, model.info.origin);
            }
        }
        None => {
            for id in aw::catalog::configured_ids(profile) {
                add(id, ModelOrigin::Configured);
            }
        }
    }
    rows.sort_by_key(|v| {
        (
            Some(&v.name) != profile.model.as_ref(),
            !configured.contains(&v.name),
        )
    });
    rows
}

#[test]
fn model_completions_filter_invalid_gemini_paths_on_cache_error() {
    let mut profile = aw::config::builtins().remove("gemini").unwrap();
    profile.api_key_env = None;
    profile.model = Some("gemini-current".into());
    profile.models = vec!["models/gemini-other".into(), "models/bad/path".into()];

    // An empty connection forces the fallback before Cache::view.
    let rows = models(Some(""), &profile);
    let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["gemini-current", "models/gemini-other"]);
}

impl Host {
    fn compaction_choices(&self) -> Vec<Value> {
        let profile = &self.settings.profile;
        let mut rows = vec![Value::new("default", "Follow the provider default")];
        if let Some(model) = &profile.model {
            if !profile.allows_session_override(model, aw::config::ModelField::Compaction) {
                return rows;
            }
        }
        #[cfg(feature = "durable")]
        let policy = &self.context_compaction_policy;
        #[cfg(all(not(feature = "durable"), feature = "jsonl"))]
        let policy = &self.compaction_policy;
        #[cfg(not(any(feature = "durable", feature = "jsonl")))]
        let policy = &aw_agent_core::CompactionPolicy::default();
        #[cfg(all(feature = "durable", feature = "jsonl"))]
        let jsonl = self.jsonl_persistent.is_some();
        #[cfg(all(not(feature = "durable"), feature = "jsonl"))]
        let jsonl = self.sessions.is_some();
        #[cfg(not(feature = "jsonl"))]
        let jsonl = false;
        for (name, _) in crate::compaction_cli::methods(profile, policy, jsonl).1 {
            if name != "summary" || jsonl {
                let detail = match name {
                    "off" => "Disable compaction",
                    "recent" => "Keep recent turns",
                    "summary" => "Summarize earlier turns",
                    "in-band" => "Provider-managed compaction",
                    _ => "Session compaction",
                };
                rows.push(Value::new(name, detail));
            }
        }
        rows
    }

    // Streaming borrows the Host mutably. Capture only the pre-turn choices.
    pub(crate) fn live_choices<'a>(&self, profiles: &'a Profiles) -> Choices<'a> {
        let mut choices = Choices::default();
        let name = self.settings.profile_name.clone();
        let profile = self.settings.profile.clone();
        choices.add("model", move || models(Some(&name), &profile));
        let current = self.settings.profile_name.clone();
        let saved = self
            .file_config
            .profiles
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        choices.add("profile", move || {
            let mut rows: Vec<_> = profiles
                .iter()
                .map(|(name, profile)| {
                    let kind = profile.kind.label();
                    let detail = if *name == current {
                        format!("Current · {kind}")
                    } else if saved.contains(name) {
                        format!("Saved · {kind}")
                    } else {
                        format!("Built-in · {kind}")
                    };
                    Value::new(name, detail)
                })
                .collect();
            rows.sort_by_key(|v| (v.name != current, !saved.contains(&v.name)));
            rows
        });
        choices
    }

    pub(crate) fn prompt_choices<'a>(&'a self, profiles: &'a Profiles) -> Choices<'a> {
        let mut choices = self.live_choices(profiles);
        if let Some(project) = &self.project {
            for (command, detail) in [
                ("prompt", "Approved prompt"),
                ("skill", "Approved skill"),
                ("theme", "Project theme"),
            ] {
                choices.add(command, move || {
                    if self.verify_project().is_err() {
                        return Vec::new();
                    }
                    let row = |name: &String| Value::new(name, detail);
                    match command {
                        "prompt" => project.templates.keys().map(row).collect(),
                        "skill" => project.skills.keys().map(row).collect(),
                        _ => project
                            .themes
                            .keys()
                            .filter(|s| !matches!(s.as_str(), "auto" | "system" | "dark" | "light"))
                            .map(row)
                            .collect(),
                    }
                });
            }
        }
        choices.add("compaction", || self.compaction_choices());
        #[cfg(feature = "durable")]
        {
            if let Some(p) = &self.persistent {
                choices.current_session = Some(p.handle.session_id().to_owned());
                choices.add("resume", || sqlite_session_rows(&p.store, &p.actor));
                choices.add("switch", || branch_rows(p.branches()));
            } else if let Some(store) = &self.sqlite_store {
                choices.add("resume", || {
                    aw::sessions::actor(&self.context, false)
                        .map(|actor| sqlite_session_rows(store, &actor))
                        .unwrap_or_default()
                });
            }
            #[cfg(feature = "jsonl")]
            if let Some(p) = &self.jsonl_persistent {
                choices.current_session = Some(p.session_id().to_owned());
                choices.add("resume", || session_rows(p.list()));
                choices.add("switch", || branch_rows(p.branches()));
            } else if self.jsonl_store.is_some() {
                choices.add("resume", || session_rows(self.jsonl_histories()));
            }
        }
        #[cfg(all(feature = "jsonl", not(feature = "durable")))]
        if let Some(sessions) = &self.sessions {
            choices.add("resume", || session_rows(sessions.list()));
        }
        choices
    }
}

#[cfg(feature = "durable")]
fn sqlite_session_rows(
    store: &aw_store::SessionStore,
    actor: &aw_agent_core::PrincipalId,
) -> Vec<Value> {
    // Match the normal /resume picker. The full picker owns #automation.
    let rows = store.list(actor).map(|rows| {
        rows.into_iter()
            .take(200)
            .filter(|s| matches!(store.session_is_autonomous(actor, &s.id), Ok(false)))
            .collect()
    });
    session_rows(rows)
}

#[cfg(any(feature = "durable", feature = "jsonl"))]
fn session_rows(rows: aw::Result<Vec<aw_store_api::SessionInfo>>) -> Vec<Value> {
    rows.unwrap_or_default()
        .into_iter()
        .take(200)
        .map(|s| Value::new(s.id, crate::terminal::safe_text(&s.title)))
        .collect()
}

#[cfg(feature = "durable")]
fn branch_rows(rows: aw::Result<Vec<aw_store_api::BranchInfo>>) -> Vec<Value> {
    rows.unwrap_or_default()
        .into_iter()
        .map(|b| Value::new(b.name, "Branch"))
        .collect()
}
