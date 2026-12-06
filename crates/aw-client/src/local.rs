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

impl FromStr for JobWrites {
    type Err = &'static str;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        let mut writes = Self::NONE;
        if value != "none" {
            for method in value.split(',') {
                let selected = match method {
                    "jobs.ack" => &mut writes.ack,
                    "jobs.send" => &mut writes.send,
                    "jobs.cancel" => &mut writes.cancel,
                    _ => return Err("expected jobs.ack, jobs.send, jobs.cancel or none"),
                };
                if *selected {
                    return Err("duplicate Job write method");
                }
                *selected = true;
            }
        }
        Ok(writes)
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
