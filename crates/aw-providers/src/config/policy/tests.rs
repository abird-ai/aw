use super::*;
use crate::catalog::{ModelInfo, ModelOrigin, ModelView};
use crate::config::{parse, CompactMethod, ProviderKind, RouterReasoning};
use aw_agent_core::retry::Restart;

#[test]
fn scoped_retry_preferences_respect_zero_and_intersect_shared_ceilings() -> Result<()> {
    let mut file = parse(
        r#"
[model_policy.organization]
pre_dispatch_retries = 2
pre_dispatch_delay_ms = 500
[model_policy.workspaces.lab]
max_pre_dispatch_retries = 1
pre_dispatch_delay_ms = 0
[model_policy.user]
pre_dispatch_retries = 0
[model_policy.users.alice.workspaces.lab]
pre_dispatch_retries = 2
max_pre_dispatch_retries = 2
"#,
        None,
    )?;
    assert_eq!(file.retry_settings(None)?.policy.pre_dispatch_retries, 0);
    file.model_scope.user = Some(aw_agent_core::PrincipalId::new("alice")?);
    file.model_scope.workspace = Some("lab".into());
    let effective = file.retry_settings(None)?;
    assert_eq!(effective.policy.pre_dispatch_retries, 1);
    assert_eq!(effective.policy.initial_delay_ms, 0);
    assert_eq!(effective.delay_source, Some(PolicySource::Workspace));
    assert_eq!(effective.source, Some(PolicySource::UserWorkspace));
    assert_eq!(effective.limited_by, Some(PolicySource::Workspace));
    assert_eq!(file.retry_settings(Some(0))?.policy.pre_dispatch_retries, 0);
    assert!(file.retry_settings(Some(2)).is_err());
    file.model_scope.workspace = None;
    assert_eq!(file.retry_settings(None)?.policy.initial_delay_ms, 500);
    assert!(parse("[model_policy.user]\npre_dispatch_delay_ms=60001", None).is_err());
    assert_eq!(file.retry_settings(Some(2))?.policy.pre_dispatch_retries, 2);
    assert!(parse("[model_policy.user]\npre_dispatch_retries=3", None).is_err());
    assert_eq!(
        parse(&toml::to_string(&file).unwrap(), None)?.model_policy,
        file.model_policy
    );
    Ok(())
}

#[test]
fn scheduled_retry_requires_opt_in_and_intersects_each_scoped_limit() -> Result<()> {
    let defaults = FileConfig::default().scheduled_retry_settings()?;
    assert_eq!(defaults.limits, ScheduledRetry::default());
    assert!(!defaults.autonomous);
    assert_eq!(defaults.restart, Restart::Ask);
    assert_eq!(defaults.max_attempts, 16);
    assert_eq!(defaults.max_elapsed_ms, None);
    assert_eq!(defaults.elapsed_source, ScheduledRetrySource::default());
    assert_eq!(defaults.backoff.initial_ms, 1_000);
    assert_eq!(defaults.backoff.maximum_ms, 60_000);
    assert_eq!(defaults.backoff.periodic_ms, None);

    let timing = parse("model_policy.user.scheduled_retry.max_elapsed_ms = 1", None)?
        .scheduled_retry_settings()?;
    assert!(!timing.autonomous);
    assert_eq!(timing.max_elapsed_ms, Some(1));
    assert_eq!(timing.limits, ScheduledRetry::default());

    let mut file = parse(
        r#"
[model_policy.organization.scheduled_retry]
restart = "retry-last"
initial_ms = 2000
maximum_ms = 8000
periodic_ms = 3600000
[model_policy.organizations.team.scheduled_retry_limits]
max_attempts = 8
max_elapsed_ms = 9_223_372_036_854_775
maximum_ms = 4000
[model_policy.workspaces.lab.scheduled_retry_limits]
autonomous = true
restart = "resume-safe"
max_elapsed_ms = 120000
initial_ms = 500
periodic_ms = 1800000
[model_policy.projects."/repo".scheduled_retry_limits]
autonomous = false
restart = "off"
max_attempts = 1
[model_policy.user.scheduled_retry]
max_attempts = 12
[model_policy.users.alice.workspaces.lab.scheduled_retry]
autonomous = true
max_elapsed_ms = 180000
initial_ms = 1000
[model_policy.users.alice.workspaces.lab.scheduled_retry_limits]
autonomous = true
restart = "retry-last"
max_attempts = 16
max_elapsed_ms = 120000
maximum_ms = 10000
[model_policy.users.alice.projects."/repo".scheduled_retry]
restart = "ask"
max_elapsed_ms = 1
periodic_ms = 0
"#,
        None,
    )?;
    file.model_scope.organization = Some("team".into());
    let team = file.scheduled_retry_settings()?;
    assert_eq!(team.max_elapsed_ms, Some(i64::MAX as u64 / 1_000));
    assert_eq!(team.restart, Restart::RetryLast);
    assert_eq!(team.limits.restart, None);
    assert!(!team.autonomous);
    file.model_scope.workspace = Some("lab".into());
    let capped = file.scheduled_retry_settings()?;
    assert!(!capped.autonomous);
    assert_eq!(capped.autonomous_source.preference, None);
    assert_eq!(
        capped.limits,
        ScheduledRetry {
            autonomous: Some(true),
            restart: Some(Restart::ResumeSafe),
            max_attempts: Some(8),
            max_elapsed_ms: Some(120_000),
            initial_ms: Some(500),
            maximum_ms: Some(4_000),
            periodic_ms: Some(1_800_000),
        }
    );
    assert_eq!(capped.max_elapsed_ms, Some(120_000));
    assert_eq!(capped.elapsed_source.preference, None);
    assert_eq!(
        capped.elapsed_source.limited_by,
        Some(PolicySource::Workspace)
    );
    file.model_scope.user = Some(aw_agent_core::PrincipalId::new("alice")?);
    let settings = file.scheduled_retry_settings()?;
    assert!(settings.autonomous);
    assert_eq!(settings.limits, capped.limits);
    assert_eq!(settings.restart, Restart::ResumeSafe);
    assert_eq!(
        settings.restart_source,
        ScheduledRetrySource {
            preference: Some(PolicySource::Organization),
            limited_by: Some(PolicySource::Workspace),
        }
    );
    assert_eq!(settings.max_attempts, 8);
    assert_eq!(settings.max_elapsed_ms, Some(120_000));
    assert_eq!(
        settings.elapsed_source,
        ScheduledRetrySource {
            preference: Some(PolicySource::UserWorkspace),
            limited_by: Some(PolicySource::Workspace),
        }
    );
    assert_eq!(
        settings.attempts_source.preference,
        Some(PolicySource::User)
    );
    assert_eq!(
        settings.attempts_source.limited_by,
        Some(PolicySource::Organization)
    );
    assert_eq!(settings.backoff.initial_ms, 500);
    assert_eq!(settings.backoff.maximum_ms, 4000);
    assert_eq!(settings.backoff.periodic_ms, Some(1_800_000));
    assert_eq!(file.retry_settings(None)?.policy.pre_dispatch_retries, 0);

    file.model_scope.project = Some("/repo".into());
    let restricted = file.scheduled_retry_settings()?;
    assert!(!restricted.autonomous);
    assert_eq!(restricted.restart, Restart::Off);
    assert_eq!(
        restricted.restart_source.preference,
        Some(PolicySource::UserProject)
    );
    assert_eq!(
        restricted.limits,
        ScheduledRetry {
            autonomous: Some(false),
            restart: Some(Restart::Off),
            max_attempts: Some(1),
            ..settings.limits
        }
    );
    assert_eq!(restricted.max_attempts, 1);
    assert_eq!(restricted.max_elapsed_ms, Some(1));
    assert_eq!(
        restricted.elapsed_source.preference,
        Some(PolicySource::UserProject)
    );
    assert_eq!(restricted.backoff.periodic_ms, None);
    assert_eq!(
        restricted.autonomous_source.limited_by,
        Some(PolicySource::Project)
    );
    assert_eq!(
        parse(&toml::to_string(&file).unwrap(), None)?.model_policy,
        file.model_policy
    );
    Ok(())
}

#[test]
fn scheduled_retry_rejects_invalid_layers_and_incompatible_inheritance() -> Result<()> {
    for patch in [
        "max_attempts = 0",
        "max_attempts = 17",
        "max_elapsed_ms = 0",
        "max_elapsed_ms = 9_223_372_036_854_776",
        "initial_ms = 0",
        "maximum_ms = 86400001",
        "initial_ms = 500\nmaximum_ms = 400",
        "maximum_ms = 500\nperiodic_ms = 400",
        "periodic_ms = 86400001",
        "retry_unknown = true",
        "restart = true",
    ] {
        let text = format!("[model_policy.workspaces.other.scheduled_retry]\n{patch}");
        assert!(parse(&text, None).is_err(), "{patch}");
    }
    for field in ["max_attempts", "max_elapsed_ms"] {
        let invalid_cap = format!("model_policy.user.scheduled_retry_limits.{field} = 0");
        assert!(parse(&invalid_cap, None).is_err());
    }
    let mut file = parse(
        r#"
[model_policy.organization.scheduled_retry]
maximum_ms = 120000
[model_policy.workspaces.lab.scheduled_retry]
periodic_ms = 60000
"#,
        None,
    )?;
    assert!(file
        .scheduled_retry_settings()?
        .backoff
        .periodic_ms
        .is_none());
    file.model_scope.workspace = Some("lab".into());
    assert!(file.scheduled_retry_settings().is_err());
    Ok(())
}

#[test]
fn personal_preferences_follow_the_target_without_bypassing_shared_policy() -> Result<()> {
    let mut file = parse(
        r#"
[profiles.work]
kind = "openai"
base_url = "http://localhost:1234/v1"
model = "writer"
models = ["reader"]
[model_policy.organization.all.defaults]
max_tokens = 4096
temperature = 0.2
constraints = { max_tokens = 16384, temperature = [0.0, 1.0] }
overrides = { temperature = ["workspace", "user"], max_tokens = ["workspace", "user", "session"] }
[model_policy.workspaces.lab.kinds.openai.defaults]
max_tokens = 2048
constraints.max_tokens = 8192
overrides.temperature = ["session"]
[model_policy.workspaces.lab.providers.work.models.reader]
max_tokens = 512
overrides.max_tokens = []
[model_policy.user.all.defaults]
max_tokens = 5000
temperature = 0.6
[model_policy.user.workspaces.lab.providers.work.defaults]
max_tokens = 6000
[model_policy.users.alice.projects."/lab".all.defaults]
max_tokens = 7000
"#,
        None,
    )?;
    let free = file.connection("work").unwrap();
    assert_eq!(free.resolve_model("reader")?.max_tokens, Some(5000));
    assert_eq!(free.resolve_model("reader")?.temperature, Some(0.6));
    file.model_scope.workspace = Some("lab".into());
    let lab = file.connection("work").unwrap();
    assert_eq!(lab.resolve_model("writer")?.max_tokens, Some(6000));
    let mut different_api = lab.clone();
    different_api.apply_api_overrides(Some(ProviderKind::Anthropic), None, None)?;
    assert_eq!(
        different_api.resolve_model("writer")?.temperature,
        Some(0.6)
    );
    file.model_scope.project = Some("/lab".into());
    file.model_scope.user = Some(aw_agent_core::PrincipalId::new("alice")?);
    let project = file.connection("work").unwrap();
    let writer = project.resolve_model("writer")?;
    assert_eq!(writer.max_tokens, Some(7000));
    assert_eq!(writer.temperature, Some(0.2));
    let report = project.explain_model("writer")?;
    assert_eq!(
        report.sources[&ModelField::MaxTokens],
        PolicySource::UserProject
    );
    assert_eq!(report.constraints.max_tokens, Some(8192));
    assert!(!report.allows(OverrideScope::Session, ModelField::Temperature));
    assert!(report
        .inactive
        .contains(&(ModelField::Temperature, PolicySource::User)));
    assert_eq!(project.resolve_model("reader")?.max_tokens, Some(512));
    let session = |json| project.with_session_policy(Some(serde_json::from_str(json).unwrap()));
    let local = session(r#"{"models":{"writer":{"max_tokens":8000}}}"#)?;
    assert_eq!(local.resolve_model("writer")?.max_tokens, Some(8000));
    assert_eq!(
        local.with_session_policy(None)?.resolve_model("writer")?,
        writer
    );
    for patch in [
        r#"{"models":{"writer":{"max_tokens":8193}}}"#,
        r#"{"models":{"reader":{"max_tokens":1024}}}"#,
        r#"{"defaults":{"temperature":0.4}}"#,
        r#"{"defaults":{"reset":["all"]}}"#,
        r#"{"defaults":{"limits":{"tools":true}}}"#,
        r#"{"defaults":{"overrides":{"temperature":["session"]}}}"#,
    ] {
        assert!(session(patch).is_err(), "{patch}");
    }
    assert_eq!(
        parse(&toml::to_string(&file).unwrap(), None)?.model_policy,
        file.model_policy
    );
    Ok(())
}

#[test]
fn same_api_move_keeps_only_unmanaged_generation_defaults() -> Result<()> {
    let file = parse(
        r#"
[profiles.work]
kind = "openai"
base_url = "https://a.invalid/v1"
model = "reader"
api_key_env = "AW_FIXTURE_ORIGINAL"
[profiles.work.policy]
discovery = "manual"
catalog = ["reader"]
[profiles.work.policy.defaults]
max_tokens = 512
temperature = 0.25
capabilities.tools = false
compaction.keep_recent = 3
[profiles.work.policy.models.reader]
max_tokens = 64
[model_policy.organization.providers.work.models.reader]
overrides.max_tokens = []
"#,
        None,
    )?;
    let work = file.connection("work").unwrap();
    let before = work.resolve_model("writer")?;
    assert_eq!(
        (before.max_tokens, before.temperature),
        (Some(512), Some(0.25))
    );
    assert_eq!(work.resolve_model("reader")?.max_tokens, Some(64));

    let mut moved = work.clone();
    let new_url = Some("https://b.invalid/v1");
    moved.apply_api_overrides(Some(ProviderKind::Openai), new_url, None)?;
    let after = moved.resolve_model("writer")?;
    assert_eq!(
        (after.max_tokens, after.temperature),
        (before.max_tokens, before.temperature)
    );
    assert!(moved.api_key_env.is_none() && moved.model.is_none());
    assert_eq!(moved.resolve_model("reader")?.max_tokens, Some(512));
    assert_eq!(
        moved.policy,
        ModelPolicy {
            defaults: ModelSettings {
                max_tokens: Some(512),
                temperature: Some(0.25),
                ..Default::default()
            },
            ..Default::default()
        }
    );
    assert!(!moved
        .explain_model("reader")?
        .allows(OverrideScope::Request, ModelField::MaxTokens));

    let mut same = work.clone();
    same.apply_api_overrides(None, Some(&work.base_url), None)?;
    assert!(same.api_key_env.is_none());
    assert_eq!(same.policy, work.policy);
    same.apply_api_overrides(Some(ProviderKind::Anthropic), new_url, None)?;
    assert!(same.policy.empty());

    let mut managed = work.clone();
    managed
        .policy
        .defaults
        .overrides
        .insert(ModelField::Temperature, BTreeSet::new());
    managed.apply_api_overrides(None, new_url, None)?;
    assert!(managed.policy.empty());
    let mut bounded = work;
    bounded.policy.defaults.constraints.max_tokens = Some(512);
    bounded.apply_api_overrides(None, new_url, None)?;
    assert!(bounded.policy.empty());
    Ok(())
}

#[test]
fn same_api_move_keeps_native_controls_and_generation_resets() -> Result<()> {
    let file = parse(
        r#"
[profiles.work]
kind = "gemini"
base_url = "https://a.invalid/v1beta"
max_tokens = 4096
temperature = 0.75
[profiles.work.policy.defaults]
reset = ["all"]
max_tokens = 128
options = {type = "gemini", thinking_budget = 0}
"#,
        None,
    )?;
    let mut work = file.connection("work").unwrap();
    let model = "gemini-2.5-flash";
    let before = work.resolve_model(model)?;
    assert_eq!(before.thinking, Some(false));
    assert_eq!(before.temperature, None);
    work.apply_api_overrides(None, Some("https://b.invalid/v1beta"), None)?;
    assert_eq!(work.resolve_model(model)?, before);
    assert_eq!(
        work.policy.defaults.reset,
        [
            Reset::MaxTokens,
            Reset::Temperature,
            Reset::Reasoning,
            Reset::Options
        ]
        .into()
    );
    Ok(())
}

#[test]
fn bounded_temperature_reset_uses_the_adapter_default_when_available() -> Result<()> {
    let file = parse(
        r#"
[profiles.text]
kind = "openai"
dialect = "deterministic-text"
base_url = "http://localhost:1234/v1"
[profiles.chat]
kind = "openai"
temperature = 0.2
base_url = "http://localhost:1234/v1"
[model_policy.organization.all.models.writer]
constraints.temperature = [0.0, 1.0]
[model_policy.organization.all.models.locked]
constraints.temperature = [0.0, 1.0]
overrides.temperature = []
[model_policy.user.all.models.writer]
reset = ["temperature"]
"#,
        None,
    )?;
    let text = file.connection("text").unwrap();
    let chat = file.connection("chat").unwrap();
    let field = ModelField::Temperature;
    assert_eq!(
        text.explain_model("writer")?.sources.get(&field),
        Some(&PolicySource::User)
    );
    assert!(chat
        .explain_model("writer")?
        .inactive
        .contains(&(field, PolicySource::User)));
    assert_eq!(chat.resolve_model("writer")?.temperature, Some(0.2));

    let session =
        serde_json::from_str::<ModelPolicy>(r#"{"models":{"writer":{"reset":["temperature"]}}}"#)
            .unwrap();
    let live = text.with_session_policy(Some(session.clone()))?;
    assert_eq!(
        live.explain_model("writer")?.sources[&field],
        PolicySource::Session
    );
    assert!(chat.with_session_policy(Some(session)).is_err());

    for reset in [Reset::Temperature, Reset::All] {
        let request = RequestOptions {
            reset: [reset].into(),
            ..Default::default()
        };
        assert_eq!(
            live.resolve_request("writer", &request)?.temperature,
            Some(0.0)
        );
        assert_eq!(
            live.explain_request("writer", &request)?.sources[&field],
            PolicySource::Request
        );
        assert!(live.resolve_request("locked", &request).is_err());
        assert!(chat.resolve_request("writer", &request).is_err());
    }
    let replacement = RequestOptions {
        reset: [Reset::Temperature].into(),
        temperature: Some(0.3),
        ..Default::default()
    };
    assert_eq!(
        chat.resolve_request("writer", &replacement)?.temperature,
        Some(0.3)
    );
    assert!(live.resolve_request("writer", &replacement).is_err());
    let mut incompatible = text.clone();
    incompatible.policy.defaults.constraints.temperature = Some([0.1, 0.9]);
    assert!(incompatible.resolve_model("writer").is_err());
    Ok(())
}

#[test]
fn personal_native_budget_at_or_above_the_shared_ceiling_is_inactive() -> Result<()> {
    for name in ["anthropic", "openrouter"] {
        let budget = |tokens| {
            Some(match name {
                "anthropic" => GenerationOptions::Anthropic {
                    budget_tokens: tokens,
                },
                _ => GenerationOptions::Openrouter {
                    reasoning: RouterReasoning::MaxTokens(tokens),
                },
            })
        };
        let mut file = FileConfig::default();
        let shared = &mut file.model_policy.organization.all.defaults;
        shared.constraints.max_tokens = Some(2048);
        shared.options = budget(1024);
        let models = &mut file.model_policy.user.base.all.models;
        for (id, tokens) in [("below", 1536), ("equal", 2048), ("above", 3072)] {
            models.entry(id.into()).or_default().options = budget(tokens);
        }
        let profile = file.connection(name).unwrap();
        profile.validate()?;
        let field = ModelField::Options;
        let active = profile.resolve_model("below")?;
        assert_eq!(active.options, budget(1536));
        assert_eq!(active.thinking, Some(true));
        let report = profile.explain_model("below")?;
        assert_eq!(report.sources[&field], PolicySource::User);
        assert!(report.inactive.is_empty());
        let request = RequestOptions {
            max_tokens: Some(1536),
            ..Default::default()
        };
        assert!(matches!(
            profile.resolve_request("below", &request),
            Err(Error::Config(_))
        ));

        for id in ["equal", "above"] {
            let resolved = profile.resolve_model(id)?;
            assert_eq!(resolved.max_tokens, Some(2048));
            assert_eq!(resolved.options, budget(1024));
            let report = profile.explain_model(id)?;
            assert_eq!(report.sources[&field], PolicySource::Organization);
            assert!(report.inactive.contains(&(field, PolicySource::User)));
        }
    }
    Ok(())
}

#[test]
fn personal_native_budget_does_not_mask_invalid_combinations() -> Result<()> {
    let file = parse(
        r#"
[model_policy.organization.all.defaults]
constraints.max_tokens = 2048
max_tokens = 1280
[model_policy.user.providers.anthropic.models.writer]
options = { type = "anthropic", budget_tokens = 1536 }
[model_policy.user.providers.anthropic.models.conflict]
options = { type = "anthropic", budget_tokens = 2048 }
temperature = 0.2
[model_policy.user.providers.anthropic.models.impossible]
options = { type = "anthropic", budget_tokens = 4294967295 }
"#,
        None,
    )?;
    let profile = file.connection("anthropic").unwrap();
    for model in ["writer", "conflict", "impossible"] {
        assert!(
            matches!(profile.resolve_model(model), Err(Error::Config(_))),
            "{model}"
        );
    }
    Ok(())
}

#[test]
fn request_cap_reset_respects_the_lower_messages_default_before_admission() -> Result<()> {
    let reset = RequestOptions {
        reset: [Reset::MaxTokens].into(),
        ..Default::default()
    };
    let mut info = ModelInfo::configured("writer".into());
    info.output_tokens = Some(4096);
    for (kind, ceiling, expected) in [
        (ProviderKind::Anthropic, 8192, 4096),
        (ProviderKind::Anthropic, 3072, 3072),
        (ProviderKind::Openai, 8192, 8192),
        (ProviderKind::Openai, 3072, 3072),
    ] {
        let mut p = Profile::for_endpoint(kind, "https://example.invalid/v1");
        p.policy.defaults.constraints.max_tokens = Some(ceiling);
        p.policy
            .models
            .entry("writer".into())
            .or_default()
            .max_tokens = Some(2048);
        let contract = p.resolve_request("writer", &reset)?;
        assert_eq!(contract.max_tokens, Some(expected));
        // The snapshot checks the resolved cap; it does not lower it.
        assert_eq!(info.admit(contract).is_ok(), expected <= 4096);
        assert_eq!(p.resolve_model("writer")?.max_tokens, Some(2048));
    }
    Ok(())
}

#[test]
fn request_can_change_generation_only_under_exact_model_delegation() -> Result<()> {
    let file = parse(
        r#"
[profiles.work]
kind = "anthropic"
base_url = "http://localhost:1234"
model = "writer"
[model_policy.organization.all.defaults]
constraints.max_tokens = 4096
overrides.max_tokens = ["session", "request"]
overrides.reasoning = ["session"]
[model_policy.organization.all.models.reader]
overrides.max_tokens = ["session"]
overrides.options = ["session"]
"#,
        None,
    )?;
    let profile = file.connection("work").unwrap();
    let request = RequestOptions {
        max_tokens: Some(3000),
        ..Default::default()
    };
    let report = profile.explain_request("writer", &request)?;
    assert_eq!(
        report.sources[&ModelField::MaxTokens],
        PolicySource::Request
    );
    assert_eq!(
        profile.resolve_request("writer", &request)?.max_tokens,
        Some(3000)
    );
    assert!(profile.resolve_request("reader", &request).is_err());
    let schema = serde_json::from_str(r#"{"schema_protocol":"messages"}"#).unwrap();
    assert_eq!(
        profile.explain_request("writer", &schema)?.sources[&ModelField::Options],
        PolicySource::Request
    );
    assert!(profile.resolve_request("reader", &schema).is_err());
    for patch in [
        r#"{"schema_protocol":"chat"}"#,
        r#"{"max_tokens":4097}"#,
        r#"{"reset":["reasoning"]}"#,
        r#"{"reset":["capabilities"]}"#,
        r#"{"options":{"type":"anthropic","budget_tokens":1024}}"#,
        r#"{"reasoning_effort":"high"}"#,
    ] {
        let request = serde_json::from_str(patch).unwrap();
        assert!(
            profile.resolve_request("writer", &request).is_err(),
            "{patch}"
        );
    }
    assert!(serde_json::from_str::<RequestOptions>(r#"{"limits":{"tools":true}}"#).is_err());
    Ok(())
}

#[test]
fn sparse_personal_settings_and_managed_caps_require_no_extra_layers() -> Result<()> {
    let file = parse("model_policy.user.all.defaults.max_tokens = 1024", None)?;
    let profile = file.connection("openai").unwrap();
    assert_eq!(profile.resolve_model("writer")?.max_tokens, Some(1024));
    assert!(parse("model_policy.user.unrecognized = true", None).is_err());
    assert!(parse(
        "model_policy.user.all.defaults.overrides.max_tokens = []",
        None
    )
    .is_err());
    let mut file = parse(
        r#"
[model_policy.organization.all.defaults]
constraints.max_tokens = 768
[model_policy.user.all.defaults]
max_tokens = 1024
[model_policy.user.workspaces.lab.all.defaults]
max_tokens = 128
[model_policy.user.workspaces.lab.all.models.clear]
reset = ["max_tokens"]
[model_policy.user.workspaces.lab.all.models.high]
reset = ["max_tokens"]
max_tokens = 1024
"#,
        None,
    )?;
    assert!(file.model_policy.needs_workspace());
    let profile = file.connection("openai").unwrap();
    assert_eq!(profile.resolve_model("writer")?.max_tokens, Some(768));
    file.model_scope.workspace = Some("lab".into());
    let lab = file.connection("openai").unwrap();
    assert_eq!(lab.resolve_model("writer")?.max_tokens, Some(128));
    assert_eq!(lab.resolve_model("clear")?.max_tokens, Some(768));
    // Filtering an inactive replacement must not raise the inherited cap.
    assert_eq!(lab.resolve_model("high")?.max_tokens, Some(128));
    assert!(lab
        .explain_model("high")?
        .inactive
        .contains(&(ModelField::MaxTokens, PolicySource::UserWorkspace)));
    assert_eq!(profile.resolve_model("writer")?.max_tokens, Some(768));
    Ok(())
}

#[test]
fn layers_resolve_once_per_model_without_granting_names_or_rewriting_evidence() -> Result<()> {
    let mut file = parse(
        r#"
[model_policy.organization.all]
discovery = "cached"
include = ["a", "b", "c"]
[model_policy.organization.all.defaults]
max_tokens = 10
limits = { tools = false, context_tokens = 16384 }
[model_policy.organizations.team.providers.work.defaults]
temperature = 0.1
[model_policy.users.alice.providers.work]
default_model = "b"
[model_policy.users.alice.providers.work.defaults]
temperature = 0.5
[model_policy.user.providers.work.defaults]
max_tokens = 20
temperature = 0.25
[profiles.work]
kind = "openai"
base_url = "http://127.0.0.1:1234/v1"
model = "a"
models = ["b", "forbidden"]
max_tokens = 30
[profiles.work.policy.models.a]
capabilities = { thinking = true, context_tokens = 8192 }
[model_policy.workspaces.lab.providers.work.defaults]
max_tokens = 40
compaction = { method = "recent", keep_recent = 4 }
[model_policy.projects."/project".all]
exclude = ["b"]
[model_policy.projects."/project".all.models.a]
max_tokens = 50
compaction = { keep_recent = 2 }
"#,
        None,
    )?;
    let mut named = file.model_policy.resolve(
        &ModelScope {
            organization: Some("team".into()),
            user: Some(aw_agent_core::PrincipalId::new("alice")?),
            ..Default::default()
        },
        "work",
        file.profiles["work"].clone(),
        None,
    )?;
    let allowed = named.effective_models();
    named.select_policy_default()?;
    assert_eq!(named.model.as_deref(), Some("b"));
    assert_eq!(named.effective_models(), allowed);
    assert_eq!(named.resolve_model("a")?.temperature, Some(0.5));
    let original = file.connection("work").unwrap();
    assert_eq!(original.resolve_model("a")?.max_tokens, Some(20));
    file.model_scope.workspace = Some("lab".into());
    assert_eq!(
        file.connection("work")
            .unwrap()
            .resolve_model("a")?
            .max_tokens,
        Some(20)
    );
    file.model_scope.project = Some("/project".into());
    let profile = file.connection("work").unwrap();
    let project = profile.resolve_model("a")?;
    assert_eq!(project.max_tokens, Some(20));
    assert_eq!(project.temperature, Some(0.25));
    assert_eq!(
        project.compaction.unwrap().method,
        Some(CompactMethod::Recent)
    );
    assert_eq!(project.compaction.unwrap().keep_recent, Some(2));
    let mut info = ModelInfo::configured("a".into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(false);
    info.context_tokens = Some(1024);
    let view = ModelView::new(&profile, info.clone(), None)?;
    assert_eq!(view.info, info);
    assert_eq!(view.projected.thinking, Some(true));
    assert_eq!(view.projected.context_tokens, Some(8192));
    let session = profile.with_session_policy(Some(
        serde_json::from_str(
            r#"{
            "discovery":"online",
            "defaults":{"max_tokens":60},
            "models":{"a":{"reset":["all"],"max_tokens":70,
                "capabilities":{"tools":true,"context_tokens":65536}}}
        }"#,
        )
        .unwrap(),
    ))?;
    assert_eq!(session.discovery_mode(), DiscoveryMode::Cached);
    assert_eq!(
        session.policy_sources("a"),
        [
            PolicySource::Provider,
            PolicySource::Organization,
            PolicySource::Workspace,
            PolicySource::Project,
            PolicySource::User,
            PolicySource::Session
        ]
    );
    let resolved = session.resolve_model("a")?;
    assert_eq!(resolved.max_tokens, Some(70));
    assert_eq!(resolved.temperature, None);
    assert_eq!(resolved.compaction, None);
    assert_eq!(resolved.capabilities.context_tokens, Some(16384));
    assert_eq!(resolved.capabilities.tools, Some(false));
    assert_eq!(
        ModelView::new(&session, info, None)?.projected.thinking,
        None
    );
    assert!(session.resolve_model("forbidden").is_err() && session.resolve_model("b").is_err());
    assert_eq!(session.effective_models(), BTreeSet::from(["a".into()]));
    assert_eq!(
        session.with_session_policy(None)?.resolve_model("a")?,
        project
    );
    assert_eq!(profile.resolve_model("a")?, project);
    assert_eq!(original.resolve_model("b")?.temperature, Some(0.25));
    let encoded = toml::to_string(&file).unwrap();
    assert_eq!(parse(&encoded, None)?.model_policy, file.model_policy);
    assert!(!encoded.contains("model_scope"));
    Ok(())
}
