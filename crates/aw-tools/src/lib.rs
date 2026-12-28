//! Shared native tool algorithms without a model, MCP transport, journal,
//! credential store, provider or ambient filesystem authority.
//! Synchronous operations are default; async, durable tasks, and sandboxing
//! are explicit host-selectable features. No implicit tool execution.

/// Shared engine-safety ceiling for one mutation's aggregate source/working
/// bytes. Schema admission uses the same invariant even in read-only builds.
pub const MAX_MUTATION_PLAN_BYTES: usize = 64 * 1024 * 1024;
/// Shared raw read-window safety ceiling, independent of the optional read module.
pub const MAX_READ_WINDOW_BYTES: usize = 64 * 1024 * 1024;
/// Shared binary splice-count safety ceiling, independent of the binary feature.
pub const MAX_BINARY_EDIT_RANGES: usize = 32;

#[cfg(feature = "binary")]
pub mod binary;
pub mod budget;
#[cfg(feature = "conformance")]
pub mod conformance;
pub mod coordination;
pub mod diagnostic;
pub mod event_subject;
pub mod execution_ref;
pub mod execution_stop;
pub mod filesystem;
pub mod job_event;
pub mod jobs_list;
pub mod operation;
#[cfg(feature = "read")]
pub mod receipt;
pub mod receipt_policy;
pub mod remote_start;
#[cfg(feature = "read")]
pub mod toolset;
pub use operation::{ExecutionClass, ExecutionDescription, OperationId};
#[cfg(feature = "write")]
pub mod matching;
#[cfg(feature = "binary")]
pub mod media;
#[cfg(feature = "write")]
pub mod mutation;
#[cfg(feature = "write")]
pub mod patch;
#[cfg(feature = "read")]
pub mod read;
#[cfg(feature = "sandbox")]
pub mod sandbox;
#[cfg(all(feature = "sandbox", target_os = "linux"))]
pub mod sandbox_linux;
#[cfg(feature = "read")]
pub mod search;
#[cfg(feature = "durable")]
pub mod task;
#[cfg(feature = "durable")]
pub mod task_checkpoint;
#[cfg(feature = "durable")]
pub mod task_fence;
#[cfg(feature = "durable")]
pub mod task_ops;
#[cfg(feature = "durable")]
pub mod task_retention;
#[cfg(feature = "durable")]
pub mod task_spool;
#[cfg(any(feature = "read", feature = "write"))]
pub mod text;

/// The host supplies pinned filesystem capabilities and exact grants.
pub trait ToolAuthority {
    type Error;
    fn check_read(&self, path: &str) -> Result<(), Self::Error>;
    fn check_write(&self, path: &str) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolEffect {
    Read,
    Write,
    Process,
    Control,
    Unknown,
}

pub trait StopRequested {
    fn stopped(&self) -> bool;
}
impl StopRequested for () {
    fn stopped(&self) -> bool {
        false
    }
}
impl<F: Fn() -> bool> StopRequested for F {
    fn stopped(&self) -> bool {
        self()
    }
}

#[cfg(feature = "async")]
pub mod asynchronous {
    //! Optional offloading; never introduces a second durable task ledger.
    pub async fn run_blocking<T: Send + 'static>(
        operation: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, tokio::task::JoinError> {
        tokio::task::spawn_blocking(operation).await
    }
}
