//! Local owner controls. Never turn a choice into a paid request.
use crate::tui::feedback::Feedback;
use aw::{
    config::{ModelField, Profile},
    provider::compaction::Mode,
    Agent, Error, Result,
};
use aw_agent_core::{
    compaction::live::{Menu, Method},
    CompactionMode, CompactionPolicy,
};

pub enum Command<'a> {
    Ensure,
    Interactive(Option<&'a str>, &'a mut Feedback),
}

impl Command<'_> {
    pub fn requested(&self, initial: &Option<String>, profile: &Profile) -> bool {
        matches!(self, Self::Interactive(..))
            || initial.is_some()
            || profile.selected_compaction().is_some()
    }
}

pub(crate) fn methods(
    profile: &Profile,
    policy: &CompactionPolicy,
    jsonl: bool,
) -> (&'static str, Vec<(&'static str, Method)>) {
    let settings = profile.selected_compaction().unwrap_or_default();
    let enabled = policy.mode != CompactionMode::Off;
    let default = if !enabled {
        "off"
    } else if let Some(method) = settings.method {
        method.name()
    } else if jsonl {
        "summary"
    } else {
        "off"
    };
    let mut methods = vec![("off", Method::Off)];
    if enabled {
        methods.push((
            "recent",
            Method::Recent {
                keep: settings.keep_recent.unwrap_or(policy.keep_recent),
            },
        ));
        if jsonl || default == "summary" {
            methods.push(("summary", Method::Summary));
        }
        if let Some(compact_threshold) = settings.compact_threshold {
            methods.push(("in-band", Mode::InBand { compact_threshold }.method()));
        }
    }
    (default, methods)
}

pub fn configure(
    agent: Option<&mut Agent>,
    profile: &Profile,
    policy: &CompactionPolicy,
    jsonl: bool,
    initial: &mut Option<String>,
    command: Command<'_>,
) -> Result<()> {
    if !command.requested(initial, profile) {
        return Ok(());
    }
    let agent = agent.ok_or(Error::Denied("configure a provider and model first"))?;
    let selected = agent.default_selection()?;
    let owner = agent.actor().clone();
    let requested = match &command {
        Command::Interactive(Some(name), _) => Some(*name),
        _ => initial.as_deref(),
    };
    let name = requested.filter(|&n| n != "default");
    if name.is_some()
        && !profile.allows_session_override(&selected.identity().model, ModelField::Compaction)
    {
        return Err(Error::Denied(
            "Session compaction is managed by model policy",
        ));
    }
    let choice = match agent.compaction_choice(&selected)? {
        Some(choice) if requested.is_some() => {
            agent.select_compaction(&selected, &owner, choice.revision, name)?
        }
        Some(choice) => choice,
        None => {
            let (default, methods) = methods(profile, policy, jsonl);
            let mut menu = Menu::new(default, move |access| {
                if access.controller != &owner || access.identity.actor != owner {
                    return Err(Error::Denied("compaction requires the local Session owner"));
                }
                if access.method == "summary" && !jsonl {
                    return Err(Error::Denied("summary requires a durable JSONL Session"));
                }
                Ok(())
            });
            for (name, method) in methods {
                menu = menu.with(name, method)?;
            }
            agent.install_compaction_with(&selected, menu, name)?
        }
    };
    *initial = None;
    if let Command::Interactive(_, feedback) = command {
        feedback.line(format_args!(
            "compaction: {} ({}, default: {}, revision: {})\nmethods: {}; /compaction default to reset",
            choice.active,
            if choice.inherited { "inherited" } else { "Session override" },
            choice.default, choice.revision, choice.methods.join(", ")
        ));
    }
    Ok(())
}
