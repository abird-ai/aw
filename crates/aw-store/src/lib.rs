//! Opt into local mechanics independently. No runtime fallback between stores.
pub use api::{workflow::Fork, SessionAccess};
pub use aw_store_api as api;
#[cfg(feature = "erasure")]
pub use aw_store_api::erasure;
#[cfg(feature = "sqlite")]
pub use aw_store_sqlite::*;
#[cfg(any(feature = "sqlite", feature = "jsonl"))]
mod local;
#[cfg(any(feature = "sqlite", feature = "jsonl"))]
pub use local::{Local, Sessions};
#[cfg(feature = "sqlite")]
pub type Sqlite = Local<aw_store_sqlite::SessionStore>;
#[cfg(feature = "jsonl")]
pub type Jsonl = Local<aw_store_jsonl::JsonlStore>;
#[cfg(feature = "postgres")]
pub use aw_store_postgres::{self as postgres, Postgres};
