//! Local staged plans only. Send requires the original live recipient.

use super::{print, InspectionArgs};
use aw::{Error, Result};
use aw_control::{AgentRef, InputId, OperationKey};
use aw_host::{service::Inputs, CallContext, Service};
use aw_store::{AgentInputAdd, AgentInputEdit};
use clap::{Args, Subcommand};
use std::io::{self, IsTerminal, Read};
use zeroize::Zeroizing;

#[derive(Args, Debug)]
pub(crate) struct Plan {
    #[command(flatten)]
    options: InspectionArgs,
    #[arg(value_name = "AGENT_REF")]
    reference: AgentRef,
}

impl Plan {
    fn run<T: serde::Serialize>(
        &self,
        call: impl FnOnce(Inputs<'_, ()>, &CallContext<'_>, &str) -> Result<T>,
    ) -> Result<()> {
        let (store, actor) = self.options.open()?;
        let reference = self.reference.as_str();
        let origin =
            CallContext::from_trusted_host(&actor, reference, self.reference.project_ref())?;
        let service = Service::from_store(store);
        let value = call(service.drafts(), &origin, reference)?;
        print(&value, self.options.json)
    }
}

#[derive(Args, Debug)]
pub(crate) struct Change {
    #[command(flatten)]
    plan: Plan,
    /// Observed inputs_rev, not the Agent revision.
    #[arg(long = "agent-inputs-rev", value_parser = clap::value_parser!(u64).range(1..))]
    rev: u64,
    /// Fresh Host operation key. Repeat the exact command and body to recover a lost reply.
    #[arg(long = "agent-operation-key", value_name = "KEY")]
    key: OperationKey,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// List ordered staged IDs and intents without reading private text by default.
    List {
        #[command(flatten)]
        plan: Plan,
        /// Decrypt and print all staged text and author metadata.
        #[arg(long = "agent-include-text")]
        include_text: bool,
    },
    /// Stage a batch from stdin: a JSON array of {text, intent, before? or after?}.
    Add(Change),
    /// Edit or reorder one draft. Pipe a JSON object with text, intent, before or after.
    Edit {
        #[command(flatten)]
        change: Change,
        #[arg(value_name = "INPUT_ID")]
        id: InputId,
    },
    /// Delete exactly these staged IDs together. Never deletes admitted work.
    Delete {
        #[command(flatten)]
        change: Change,
        #[arg(value_name = "INPUT_ID", required = true, num_args = 1..)]
        ids: Vec<InputId>,
    },
}

// Keep private text out of argv and parser diagnostics. Finish reading
// before taking the exclusive Store lock.
fn body<T: serde::de::DeserializeOwned>() -> Result<T> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        return Err(Error::Config("pipe staged Input JSON on stdin".into()));
    }
    let mut bytes = Zeroizing::new(Vec::new());
    stdin
        .lock()
        .take(aw_control::MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > aw_control::MAX_REQUEST_BYTES {
        return Err(Error::Limit("staged Input JSON exceeds the request limit"));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| Error::Config("invalid staged Input JSON on stdin".into()))
}

impl Command {
    pub(super) fn run(self) -> Result<()> {
        match self {
            Self::List {
                plan,
                include_text: false,
            } => plan.run(|inputs, origin, target| inputs.plan(origin, target)),
            Self::List {
                plan,
                include_text: true,
            } => plan.run(|inputs, origin, target| inputs.list(origin, target)),
            Self::Add(Change { plan, key, rev }) => {
                let items = body::<Vec<AgentInputAdd>>()?;
                plan.run(|inputs, origin, target| {
                    inputs.add_keyed(origin, key.as_str(), target, &items, rev)
                })
            }
            Self::Edit {
                change: Change { plan, key, rev },
                id,
            } => {
                let edit = body::<AgentInputEdit>()?;
                plan.run(|inputs, origin, target| {
                    inputs.edit_keyed(origin, key.as_str(), target, id.as_str(), edit, rev)
                })
            }
            Self::Delete {
                change: Change { plan, key, rev },
                ids,
            } => {
                let ids: Vec<_> = ids.into_iter().map(InputId::into_string).collect();
                plan.run(|inputs, origin, target| {
                    inputs.delete_keyed(origin, key.as_str(), target, &ids, rev)
                })
            }
        }
    }
}
