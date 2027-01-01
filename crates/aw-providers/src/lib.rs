//! Explicit HTTP adapters for [`aw_agent_core`]. No CLI, web server or terminal
//! dependencies. Core-only consumers need not depend on this crate.
pub mod catalog;
pub mod config;
#[cfg(feature = "http")]
pub mod discovery;
pub mod metering;
pub mod provider;
#[cfg(feature = "http")]
mod request;
pub use aw_agent_core::{Error, Message, Result};
pub use provider::codec;
pub use provider::{
    DecodedResponse, PreparedRequest, ProposalFault, ResponseDecoder, ResponseEvidence,
};
#[cfg(feature = "http")]
pub use provider::{HttpProvider, LazyHttpProvider};

#[cfg(feature = "http")]
fn transport(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else if error.is_connect() {
        Error::Transport("connection failed (check endpoint, TLS trust and server availability)")
    } else {
        Error::Transport("request or response stream failed")
    }
}
