//! Explicit, finite recovery of named opening retries. No discovery or queue drain.
use super::retry_clock;
use crate::{Error, Host, Outcome, RecoveryCheck, Result, RunArgs};
use aw_control::wire::AgentRef;
use std::{collections::BTreeSet, path::PathBuf, time::Duration};

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Explicitly require model-only execution.
    #[arg(long = "tools-mode", value_parser = ["off"])]
    tools: String,
    /// Private aw state directory.
    #[arg(long, env = "AW_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Explicit aw configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Wait for known deadlines and follow only these retry chains, including their new forks.
    #[arg(long)]
    follow: bool,
    /// Existing local SQLite Agents, checked once each unless following.
    #[arg(required = true, value_name = "AGENT_REF", num_args = 1..=32)]
    agents: Vec<AgentRef>,
}

pub(crate) struct Target {
    reference: AgentRef,
    follow: bool,
    wake: Option<Wake>,
}

#[derive(PartialEq)]
struct Pin {
    store: String,
    generation: u64,
    session: String,
    head: String,
    access: [u8; 32],
    turn: u64,
}

struct Wake {
    pin: Pin,
    at: i64,
}

impl Args {
    pub(crate) fn run(self) -> Result<u8> {
        let mut selected = BTreeSet::new();
        if !self.agents.iter().all(|a| selected.insert(a.as_str())) {
            return Err(Error::Config("duplicate recovery Agent".into()));
        }
        let mut pending: Vec<_> = self
            .agents
            .into_iter()
            .map(|reference| Target {
                reference,
                follow: self.follow,
                wake: None,
            })
            .collect();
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
                crate::ToolCliArgs::serial(crate::LocalToolSelection::default()),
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
            head: snapshot.history_head,
            access: snapshot.access_generation,
            turn,
        })
    }

    pub(crate) fn check(&mut self, host: &mut Host) -> Result<u8> {
        let previous = self.wake.take();
        let Some((turn, at)) = host.startup_retry_check(RecoveryCheck::Wait)? else {
            if let Some(notice) = host.stored()?.handle.head_recovery_notice()? {
                self.notice(&crate::terminal::safe_text(&notice));
            } else {
                self.notice("no pending opening retry at head");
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
            Outcome::Completed => Ok(0),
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
