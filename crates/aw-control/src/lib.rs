//! Pure execution identities and bounded control contracts.
//!
//! The default crate has no dependencies. The opt-in `wire` feature adds
//! transport-neutral JSON value types, with no Store, runtime, or transport.
#[cfg(feature = "json")]
mod bounded_json;
/// Compact JSON sizing and encoding, independent of the wire protocol.
#[cfg(feature = "json")]
pub mod json {
    pub use super::bounded_json::{size, size_within, to_vec};
}
#[cfg(feature = "wire")]
pub use bounded_json::encoded_size as bounded_json_size;
#[cfg(feature = "schema")]
pub mod catalog;
#[cfg(feature = "wire")]
pub mod context;
#[cfg(feature = "wire")]
pub mod environments;
pub mod event_subject;
#[cfg(feature = "wire")]
pub mod events;
pub mod execution_ref;
#[cfg(feature = "wire")]
pub mod experiments;
#[cfg(feature = "wire")]
pub mod extensions;
mod finite_job;
#[cfg(feature = "wire")]
pub mod inference;
#[cfg(feature = "wire")]
pub mod job_contracts;
#[cfg(feature = "wire")]
pub mod operation_receipt;
#[cfg(feature = "wire")]
pub mod sources;
pub use finite_job::{FiniteJobKind, FiniteJobState};
#[cfg(feature = "wire")]
pub use operation_receipt::{Disposition, OperationReceipt, OperationRef};
#[cfg(feature = "wire")]
pub mod process_extension;

#[cfg(feature = "wire")]
pub mod tool_arguments;
#[cfg(feature = "wire")]
pub mod wire;
#[cfg(feature = "wire")]
pub use wire::*;
