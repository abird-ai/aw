//! Explicit, finite owner recovery. Never rediscover targets while waiting.
use super::retry_clock;
use crate::{Error, Host, Outcome, RecoveryCheck, Result, RunArgs};
use aw_control::wire::AgentRef;
use std::{collections::BTreeSet, path::PathBuf, time::Duration};

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Off: opening only. Read-only or rw: settled native file Tools.
    /// Authorize disclosure to the same model for an answer, never Tool replay.
    #[arg(long = "tools-mode", value_parser = ["off", "read-only", "rw"])]
    tools: String,
    /// Original file declarations (comma separated). Defaults: read for
    /// read-only, read,edit for rw. Must match the original request.
    #[arg(long = "tools-allow", value_delimiter = ',')]
    tool_allow: Vec<String>,
    /// Private aw state directory.
    #[arg(long, env = "AW_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Explicit aw configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Wait for known deadlines and follow only these retry chains, including their new forks.
    #[arg(long)]
    follow: bool,
    /// After one named Tool checkpoint succeeds, run up to 32 unchanged
    /// native Auto follow-ups in order, model-only. Stops at the first hold.
    #[arg(long = "agent-continue-queue", conflicts_with = "pending")]
    continue_queue: bool,
    /// Check up to 32 private, opted-in opening retries. Requires --tools-mode off.
    #[arg(long = "agent-pending", conflicts_with = "agents")]
    pending: bool,
    /// Existing local SQLite Agents, checked once each unless following.
    #[arg(required_unless_present = "pending", value_name = "AGENT_REF", num_args = 1..=32)]
    agents: Vec<AgentRef>,
}

pub(crate) struct Target {
    reference: AgentRef,
    follow: bool,
    continue_queue: bool,
    wake: Option<Wake>,
}

#[derive(PartialEq)]
struct Pin {
    store: String,
    generation: u64,
    session: String,
    branch: String,
    actor: aw::PrincipalId,
    queue: Vec<(String, u64)>,
    head: String,
    access: [u8; 32],
    turn: u64,
}

struct Wake {
    pin: Pin,
    at: i64,
}

impl Args {
    fn selection(&self) -> Result<crate::LocalToolSelection> {
        let tools: aw::ToolMode = self.tools.parse().map_err(Error::Config)?;
        let tool_allow = match (tools, self.tool_allow.is_empty()) {
            (aw::ToolMode::ReadOnly, true) => vec!["read".to_owned()],
            (aw::ToolMode::Workspace, true) => vec!["read".to_owned(), "edit".to_owned()],
            _ => self.tool_allow.clone(),
        };
        let mut seen = BTreeSet::new();
        for name in &tool_allow {
            let permitted = match aw_agent_core::ToolEffect::checkpoint_file(name) {
                Some(aw_agent_core::ToolEffect::Read) => tools != aw::ToolMode::Off,
                Some(aw_agent_core::ToolEffect::Write) => tools == aw::ToolMode::Workspace,
                _ => false,
            };
            if !permitted || !seen.insert(name) {
                return Err(Error::Config(
                    "recovery requires distinct native file Tools in the selected mode".into(),
                ));
            }
        }
        Ok(crate::LocalToolSelection {
            tools,
            tool_allow,
            ..Default::default()
        })
    }

    pub(crate) fn run(self) -> Result<u8> {
        let selection = self.selection()?;
        if self.continue_queue && (self.agents.len() != 1 || self.tools == "off") {
            return Err(Error::Config(
                "--agent-continue-queue requires one named Tool checkpoint".into(),
            ));
        }
        let mut pending: Vec<_> = if self.pending {
            if self.tools != "off" {
                return Err(Error::Config(
                    "--agent-pending requires --tools-mode off".into(),
                ));
            }
            let dir = self
                .state_dir
                .clone()
                .map(Ok)
                .unwrap_or_else(aw::sessions::default_directory)?;
            crate::private_approval::require_existing_store(&dir)?;
            let actor = aw::PrincipalId::new(aw_platform::local_principal()?)?;
            let store = aw::sessions::open_sqlite_owner(&dir)?;
            // Snapshot once. Reopen and check every pin immediately, even for
            // future waits: only the live owner can calculate a safe wake.
            store
                .pending_startup_retries(&actor)?
                .into_iter()
                .map(|item| Target {
                    reference: item.reference,
                    follow: self.follow,
                    continue_queue: false,
                    wake: Some(Wake {
                        at: 0,
                        pin: Pin {
                            store: item.store_id,
                            generation: item.store_generation,
                            session: item.session_id,
                            branch: item.branch_id,
                            actor: item.actor,
                            queue: Vec::new(),
                            head: item.head,
                            access: item.access_generation,
                            turn: item.turn,
                        },
                    }),
                })
                .collect()
        } else {
            let mut selected = BTreeSet::new();
            if !self.agents.iter().all(|a| selected.insert(a.as_str())) {
                return Err(Error::Config("duplicate recovery Agent".into()));
            }
            self.agents
                .into_iter()
                .map(|reference| Target {
                    reference,
                    follow: self.follow,
                    continue_queue: self.continue_queue,
                    wake: None,
                })
                .collect()
        };
        let mut status = 0;
        // Unchecked targets first, then earliest absolute deadline. Never retain
        // an owner, a claim, a permit or prompt text across a timer.
        while let Some((index, _)) = pending
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| t.wake.as_ref().map(|w| w.at))
        {
            let mut target = pending.remove(index);
            if let Some(wake) = &target.wake {
                let delay = wake.at.saturating_sub(retry_clock()?);
                if delay > 0
                    && !crate::runtime()?.block_on(async {
                        tokio::select! {
                            biased;
                            _ = crate::interrupt() => false,
                            _ = tokio::time::sleep(Duration::from_micros(delay as u64)) => true,
                        }
                    })
                {
                    return Ok(130);
                }
            }
            let mut run = RunArgs::compose(
                Vec::new(),
                false,
                false,
                crate::ProviderCliArgs {
                    config: self.config.clone(),
                    ..Default::default()
                },
                crate::ToolCliArgs::serial(selection.clone()),
                crate::TargetCliArgs {
                    state_dir: self.state_dir.clone(),
                    ..Default::default()
                },
                Default::default(),
                Default::default(),
                Default::default(),
                None,
                false,
                false,
            );
            run.agent_ref = Some(target.reference.clone());
            match crate::run_agent_with_shell_containment(
                run,
                aw::context::local_shell_containment_from_env()?,
                None,
                Some(&mut target),
            ) {
                Ok(130) => return Ok(130),
                Ok(0) => {
                    if let Some(wake) = &target.wake {
                        target.notice(&format!(
                            "waiting for retry of Turn {} · {}",
                            wake.pin.turn,
                            Host::relative_deadline(wake.at)
                        ));
                        pending.push(target);
                    }
                }
                Ok(code) => status = status.max(code),
                Err(error) => {
                    // Do not print dynamic provider errors or response text.
                    let reason = match error {
                        Error::Denied(reason) | Error::Conflict(reason) | Error::Limit(reason) => {
                            reason
                        }
                        _ => "recovery unavailable",
                    };
                    target.notice(&format!("{reason}; inspect this Agent and /pending"));
                    status = status.max(1);
                }
            }
        }
        Ok(status)
    }
}

impl Target {
    fn notice(&self, message: &str) {
        eprintln!(
            "Agent {} · {message}",
            crate::terminal::safe_text(self.reference.as_str())
        );
    }

    fn pin(&self, host: &Host, turn: u64) -> Result<Pin> {
        let saved = host.stored()?;
        let snapshot = saved.agent_snapshot()?;
        if snapshot.canonical_ref != self.reference.as_str() {
            return Err(Error::Conflict("recovery Agent changed"));
        }
        Ok(Pin {
            store: saved.store.store_id()?,
            generation: saved.store.local_process_info()?.store_generation,
            session: saved.handle.session_id().to_owned(),
            branch: saved.handle.branch()?.id,
            actor: saved.actor.clone(),
            queue: if self.continue_queue {
                saved
                    .handle
                    .input_activity()?
                    .outstanding
                    .into_iter()
                    .take(32)
                    .take_while(|item| {
                        item.state == aw_store::QueueState::Pending
                            && item.target == aw_store::QueueTarget::Auto
                            && item.revision == 1
                    })
                    .map(|item| (item.request_id, item.revision))
                    .collect()
            } else {
                Vec::new()
            },
            head: snapshot.history_head,
            access: snapshot.access_generation,
            turn,
        })
    }

    fn followups(&self, host: &mut Host, pin: Pin) -> Result<u8> {
        if pin.queue.is_empty() {
            return Ok(0);
        }
        let agent = host.agent.as_mut().ok_or(Error::Storage("agent missing"))?;
        let selected = agent.default_selection()?;
        // Disclosure consent on the preceding Attempt is not permission to
        // execute Tools for subsequent Inputs. Narrow before any Queue claim.
        let declarations = agent.tool_specs();
        agent.revoke_registered_source_tools(
            &pin.actor,
            declarations.iter().map(|spec| spec.name.as_str()),
            &aw_agent_core::ToolSource::trusted_host(),
        )?;
        for (id, revision) in pin.queue {
            let saved = host.stored()?;
            let agent = host.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
            if saved.handle.session_id() != pin.session
                || saved.handle.branch()?.id != pin.branch
                || saved.actor != pin.actor
                || saved.agent_snapshot()?.access_generation != pin.access
                || !agent.tool_specs().is_empty()
                || !selected.same_selection(&agent.default_selection()?)
            {
                return Err(Error::Conflict("follow-up owner changed; check /pending"));
            }
            selected.revalidate()?;
            let item = saved.handle.pending_followup_revision(&id, revision)?;
            let result = host.prompt_with(
                "Queued input".into(),
                super::PromptSource::Queued(Box::new(item)),
                aw::CancellationToken::new(),
                |_| Ok(()),
            )?;
            self.notice(&format!(
                "Follow-up Turn {} · {:?}",
                result.id, result.outcome
            ));
            match result.outcome {
                Outcome::Completed => (),
                Outcome::Cancelled => return Ok(130),
                Outcome::Incomplete => return Ok(3),
                Outcome::Failed => return Ok(1),
            }
        }
        Ok(0)
    }

    pub(crate) fn check(&mut self, host: &mut Host) -> Result<u8> {
        let previous = self.wake.take();
        let Some((turn, at)) = host.startup_retry_check(RecoveryCheck::Wait)? else {
            if let Some(notice) = host.stored()?.handle.head_recovery_notice()? {
                self.notice(&crate::terminal::safe_text(&notice));
            } else {
                self.notice("no pending retry at head");
            }
            return Ok(0);
        };
        let pin = self.pin(host, turn)?;
        if previous.is_some_and(|w| w.pin != pin) {
            return Err(Error::Conflict("recovery target changed while waiting"));
        }
        if at > retry_clock()? {
            if self.follow {
                self.wake = Some(Wake { pin, at });
            } else {
                self.notice(&format!(
                    "Turn {turn} · retry {}",
                    Host::relative_deadline(at)
                ));
            }
            return Ok(0);
        }
        let (prompt, source) = host.prepare_startup_retry(turn)?;
        let fork = host.stored()?;
        if fork.handle.session_id() != pin.session {
            return Err(Error::Conflict("recovery Session changed"));
        }
        self.reference = fork
            .agent_snapshot()?
            .canonical_ref
            .parse()
            .map_err(|_| Error::Storage("invalid retry Agent"))?;
        let result = host.prompt_with(prompt, source, aw::CancellationToken::new(), |_| Ok(()))?;
        self.notice(&format!("Turn {} · {:?}", result.id, result.outcome));
        match result.outcome {
            Outcome::Completed => self.followups(host, pin),
            Outcome::Cancelled => Ok(130),
            Outcome::Incomplete => Ok(3),
            Outcome::Failed => {
                if self.follow {
                    if let Some((turn, at)) = host.startup_retry_check(RecoveryCheck::Wait)? {
                        if turn == result.id {
                            self.wake = Some(Wake {
                                pin: self.pin(host, turn)?,
                                at,
                            });
                            return Ok(0);
                        }
                    }
                }
                Ok(1)
            }
        }
    }
}
