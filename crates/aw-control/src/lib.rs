//! Pure execution identities and bounded control contracts.
//!
//! The default crate has no dependencies. The opt-in `wire` feature adds
//! transport-neutral JSON value types, with no Store, runtime, or transport.
pub mod execution_ref;

#[cfg(feature = "wire")]
pub mod wire;
#[cfg(feature = "wire")]
pub use wire::*;
