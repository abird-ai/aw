//! Optional recorded model-specific facts. Transport-independent; no provider
//! secret, continuation data, remote operation handle or dispatch authority.

/// An exact pin is provider-issued (not an AW account or adapter revision).
/// `Exact` means the selected adapter binds this model to the immutable revision
/// or refuses dispatch. A mutable alias's last observed digest is not exact.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ModelPin {
    #[default]
    Unknown,
    AliasOnly,
    Exact {
        issuer: String,
        revision: String,
    },
}

/// Model-specific facts, not promises about a particular call. Unknown is
/// independent per capability. A continuation is scoped to the original
/// executor/model/receipt. Acknowledged cancellation need not stop billing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelFacts {
    pub pin: ModelPin,
    pub supports_tools: Option<bool>,
    pub supports_image_input: Option<bool>,
    pub supports_audio_input: Option<bool>,
    pub supports_video_input: Option<bool>,
    pub supports_continuation: Option<bool>,
    /// With declarations or past calls, every assistant message needs private context.
    pub requires_tool_continuation: Option<bool>,
    pub supports_remote_cancel: Option<bool>,
    pub reports_token_usage: Option<bool>,
    pub context_tokens: Option<u32>,
}
