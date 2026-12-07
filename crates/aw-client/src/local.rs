//! Same-user local-owner endpoint boundary. OS-specific pathname/socket
//! validation and listener cleanup live in aw-platform-*.
use crate::{Error, Result};
use aw_control::{Call, Method};
use std::{path::Path, str::FromStr};

/// Job writes selected on a local attachment. Each target remains subject to its owner's authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobWrites {
    pub ack: bool,
    pub send: bool,
    pub cancel: bool,
}

/// Original public name for the local Job write selection.
pub use JobWrites as FiniteJobWrites;

impl JobWrites {
    pub const NONE: Self = Self {
        ack: false,
        send: false,
        cancel: false,
    };
    /// Original socket and attached Work write selection.
    pub const OUTPUT_ACK: Self = Self {
        ack: true,
        ..Self::NONE
    };
    pub const ALL: Self = Self {
        ack: true,
        send: true,
        cancel: true,
    };

    /// Narrow the endpoint's existing method list. Observational methods retain their own checks.
    pub fn allows(self, method: Method) -> bool {
        match method {
            Method::JobsAck => self.ack,
            Method::JobsSend => self.send,
            Method::JobsCancel => self.cancel,
            _ => !method.is_mutating(),
        }
    }

    /// Enrolling a consumer for output delivery uses its ACK selection.
    pub fn allows_call(self, call: &Call) -> bool {
        if call.stream_read().is_some_and(|(_, _, for_ack)| for_ack) {
            self.ack
        } else {
            self.allows(call.method())
        }
    }
}

/// Write methods selected independently by a local owner or an attached MCP client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlWrites {
    pub jobs: JobWrites,
    /// Submit text to the socket's own foreground Agent.
    pub agent_send: bool,
    /// Set future delivery for an exact standing directory watch.
    pub subscribe: bool,
}

impl Default for ControlWrites {
    fn default() -> Self {
        Self {
            jobs: JobWrites::OUTPUT_ACK,
            agent_send: false,
            subscribe: false,
        }
    }
}

/// Writes selected by the running owner or an attached MCP profile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LocalWriteSelection {
    pub control: ControlWrites,
    /// Allow private child creation under the bound parent.
    pub agent_create: bool,
    /// Prepare immutable candidates scoped to the bound Agent.
    pub harness_prepare: bool,
    /// Activate a revision on a selected private child at its expected binding.
    pub harness_activate: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteScope {
    Jobs,
    Control,
    Local,
}

impl LocalWriteSelection {
    fn parse_list(value: &str, scope: WriteScope) -> std::result::Result<Self, &'static str> {
        let mut writes = Self::default();
        writes.control.jobs = JobWrites::NONE;
        if value != "none" {
            for method in value.split(',') {
                let selected = match method {
                    "jobs.ack" => &mut writes.control.jobs.ack,
                    "jobs.send" => &mut writes.control.jobs.send,
                    "jobs.cancel" => &mut writes.control.jobs.cancel,
                    "agents.send" if scope != WriteScope::Jobs => &mut writes.control.agent_send,
                    "events.subscribe" if scope != WriteScope::Jobs => &mut writes.control.subscribe,
                    "agents.create" if scope == WriteScope::Local => &mut writes.agent_create,
                    "harnesses.prepare" if scope == WriteScope::Local => &mut writes.harness_prepare,
                    "harnesses.activate" if scope == WriteScope::Local => &mut writes.harness_activate,
                    _ => return Err(match scope {
                        WriteScope::Jobs => "expected jobs.ack, jobs.send, jobs.cancel or none",
                        WriteScope::Control => "expected agents.send, jobs.ack, jobs.send, jobs.cancel, events.subscribe or none",
                        WriteScope::Local => "expected agents.create, agents.send, harnesses.prepare, harnesses.activate, jobs.ack, jobs.send, jobs.cancel, events.subscribe or none",
                    }),
                };
                if *selected {
                    return Err("duplicate write method");
                }
                *selected = true;
            }
        }
        Ok(writes)
    }
}

impl FromStr for LocalWriteSelection {
    type Err = &'static str;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse_list(value, WriteScope::Local)
    }
}

impl FromStr for ControlWrites {
    type Err = &'static str;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Ok(LocalWriteSelection::parse_list(value, WriteScope::Control)?.control)
    }
}

impl FromStr for JobWrites {
    type Err = &'static str;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Ok(LocalWriteSelection::parse_list(value, WriteScope::Jobs)?
            .control
            .jobs)
    }
}

pub fn effective_uid() -> Result<u32> {
    aw_platform::effective_uid().ok_or(Error::Unsupported)
}

pub fn private_parent(path: &Path, uid: u32) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        aw_platform::local_ipc_private_parent(path, uid).map_err(Error::Io)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, uid);
        Err(Error::Unsupported)
    }
}

pub fn socket_identity(path: &Path, uid: u32) -> Result<(u64, u64)> {
    #[cfg(target_os = "linux")]
    {
        aw_platform::local_ipc_socket_identity(path, uid).map_err(Error::Io)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, uid);
        Err(Error::Unsupported)
    }
}

#[cfg(target_os = "linux")]
pub type BoundSocket = aw_platform::LocalBoundSocket;
