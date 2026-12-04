//! Pure execution identities and bounded control contracts.
//!
//! The default crate has no dependencies. The opt-in `wire` feature adds
//! transport-neutral JSON value types, with no Store, runtime, or transport.
#[cfg(feature = "wire")]
mod bounded_json;
pub mod execution_ref;
#[cfg(feature = "wire")]
pub mod process_extension;

#[cfg(feature = "wire")]
pub mod wire;
#[cfg(feature = "wire")]
pub use wire::*;
