//! Public classifications shared by the finite Job owner and wire projections.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "wire",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FiniteJobKind {
    Process,
    Graph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "wire",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FiniteJobState {
    Running,
    Cancelling,
    Revoking,
    Ok,
    Unchanged,
    Fail,
    Mixed,
    Unknown,
    Skip,
    Cancelled,
    Revoked,
}

impl FiniteJobState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Cancelling => "cancelling",
            Self::Revoking => "revoking",
            Self::Ok => "ok",
            Self::Unchanged => "unchanged",
            Self::Fail => "fail",
            Self::Mixed => "mixed",
            Self::Unknown => "unknown",
            Self::Skip => "skip",
            Self::Cancelled => "cancelled",
            Self::Revoked => "revoked",
        }
    }
}
