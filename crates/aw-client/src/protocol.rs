//! Versioned application commands, not arbitrary HTTP or provider requests.
//! Transport sequence IDs are NOT semantic idempotency keys.
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const VERSION: u16 = 1;
/// Read-only private Queue status for the exact saved view (Hello extension).
pub const QUEUE_STATUS: &str = "queue-status";
/// Private admission and original-delivery controls, never dispatch.
pub const QUEUE_CONTROL: &str = "queue-control";
/// Search private inputs in the exact displayed saved conversation.
pub const PROMPT_HISTORY: &str = "prompt-history";
/// The same original-Actor staged Input steering used by the web owner.
pub const PROMPT_STEER: &str = "prompt-steer";
/// Original queued Input admission, inspection and explicit resume.
pub const PROMPT_FOLLOWUP: &str = "prompt-followup";
/// Original question tool decision and receipt lookup.
pub const PROMPT_QUESTION: &str = "prompt-question";
/// Inspect and decide an original private foreground tool approval.
pub const PROMPT_APPROVAL: &str = "prompt-approval";
/// Explicit fresh admission of a proven unstarted original private text Input.
pub const PROMPT_RESUME: &str = "prompt-resume";
/// Read and migrate the exact locator of an existing durable prompt.
pub const SAVED_PROMPT_STATUS: &str = "saved-prompt-status-v2";
/// Submit on the existing foreground Actor using its canonical Agent locator.
pub const SAVED_PROMPT_SUBMIT: &str = "saved-prompt-submit-v2";
/// Explicit resume of a proven unstarted prompt by its retained locator.
pub const SAVED_PROMPT_RESUME: &str = "saved-prompt-resume-v2";
/// Follow an exact retained prompt on its live owner instance.
pub const SAVED_PROMPT_FOLLOW: &str = "saved-prompt-follow-v2";
/// Inspect a local Agent's retained ancestry without selecting it.
pub const AGENT_HISTORY_INSPECT: &str = "agent-history-inspect";
/// Explicitly select the shared foreground view by exact local Agent ref.
pub const AGENT_OPEN: &str = "agent-open";
/// Hello capability for an exclusive transition from this protocol to bound Control v2.
pub const CONTROL_V2: &str = "control-v2";
/// Same-user stream upgrade to the bound owner's MCP submission Tasks profile.
pub const MCP_TASKS: &str = "mcp-tasks";
/// Owner and client can select a Control profile with target-specific Job capabilities.
pub const CONTROL_JOB_TARGETS: &str = "control-job-targets";
/// The client understands separate finite-child and Agent-timeline list capabilities.
pub const CONTROL_TURN_TIMELINE: &str = "control-turn-timeline";
/// The owner can scope observation to the admitted initial Turn of one creation.
pub const CONTROL_CHILD_TURN: &str = "control-child-turn";
/// The owner can route a keyed send to a private child selected by its creation key.
pub const CONTROL_CHILD_SEND: &str = "control-child-send";
/// The owner can drive an accepted follow-up by its original parent-bound keys.
pub const CONTROL_CHILD_RESUME: &str = "control-child-resume";
/// The owner can observe an exact private child Agent selected by its creation key.
pub const CONTROL_CHILD_AGENT: &str = "control-child-agent";
/// The owner can page the registered private child's original Turn timeline.
pub const CONTROL_CHILD_HISTORY: &str = "control-child-history";
/// The owner offers keyed harness activation on a child selected by its creation key.
pub const CONTROL_CHILD_HARNESS: &str = "control-child-harness";
/// The owner can select a child's admitted follow-up Turn using both original operation keys.
pub const CONTROL_CHILD_SEND_TURN: &str = "control-child-send-turn";
/// The owner offers keyed cancellation of one admitted private child Turn.
pub const CONTROL_CHILD_CANCEL: &str = "control-child-cancel";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ControlProfile {
    /// The client selects Job targets using the Control greeting's advertised capabilities.
    JobTargets,
    /// All target-specific Job capabilities plus explicit jobs.list scope selection.
    TurnTimeline,
}
pub const MAX_REQUEST_BYTES: usize = 1024 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PROMPT_BYTES: usize = 128 * 1024;
pub const MAX_OUTPUT_SCHEMA_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u16,
    pub id: u64,
    pub expected_instance: Option<String>,
    pub command: Command,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Hello,
    /// Inspect the currently available local Control origin without upgrading.
    ControlOrigin,
    /// Upgrade this verified connection for the owner's exact Agent origin.
    AttachControl {
        origin: aw_control::AgentRef,
    },
    /// Upgrade with an explicitly accepted profile advertised in the native hello.
    AttachControlWith {
        origin: aw_control::AgentRef,
        accept: ControlProfile,
    },
    /// Upgrade with the initial Turn selected by its original parent-bound creation key.
    AttachChildTurn {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
    },
    /// Select a child for sending, or supply an original send key to observe its admitted Turn.
    AttachChild {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        send_key: Option<aw_control::OperationKey>,
    },
    /// Select an existing child send for an explicit retry of its original Input.
    AttachChildResume {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
        send_key: aw_control::OperationKey,
    },
    /// Select the admitted initial or follow-up Turn for keyed cancellation through its parent.
    AttachChildCancel {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        send_key: Option<aw_control::OperationKey>,
    },
    /// Observe a private child Agent through the original parent.
    AttachChildAgent {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
    },
    /// Select one private child's Turn history by its parent-bound creation key.
    AttachChildHistory {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
    },
    /// Select a child for expected-binding harness activation at the parent origin.
    AttachChildHarness {
        origin: aw_control::AgentRef,
        creation_key: aw_control::OperationKey,
    },
    /// Switch this connection to bounded MCP for submissions to the selected Agent.
    AttachMcpTasks {
        origin: aw_control::AgentRef,
    },
    Snapshot,
    Context {
        expected_revision: u64,
        command: Value,
    },
    ContextCancel {
        request_id: String,
    },
    Accounts,
    Sessions,
    Branches,
    Tree,
    Usage,
    /// Inspect another authorized ancestry without moving the active owner.
    Inspect {
        session_id: String,
        branch: String,
    },
    InspectAgentHistory {
        agent_ref: aw_control::AgentRef,
    },
    Prompt(PromptInput),
    /// Original text request plus the current idle view revision.
    ResumePrompt {
        original: PromptInput,
        expected_revision: u64,
    },
    /// Lookup only. A missing receipt never starts a call.
    PromptStatus {
        original: PromptInput,
    },
    /// Submit a new prompt or recover the original receipt; V2 only.
    SubmitSavedPrompt {
        locator: SavedPromptLocator,
    },
    /// Lookup only, under an explicitly retained versioned durable locator.
    SavedPromptStatus {
        locator: SavedPromptLocator,
    },
    /// Explicit recovery under the original locator and current idle view revision.
    ResumeSavedPrompt {
        locator: SavedPromptLocator,
        expected_revision: u64,
    },
    /// Observe only the original saved prompt, never submit or change the view.
    FollowSavedPrompt {
        locator: SavedPromptLocator,
    },
    /// Read the original scoped receipt and any settled structured result by key.
    PromptReceipt {
        request_id: String,
    },
    /// Return matching positions and origins, not another copy of the transcript.
    PromptHistory(PromptHistoryQuery),
    /// Inspect limits, retry waits, recovery and admission. No Queue actions.
    QueueStatus(QueueStatusQuery),
    QueueControl {
        target: QueueStatusQuery,
        change: QueueChange,
    },
    /// Stage/send or inspect an exact same-Turn steer.
    Steer(ComposerCommand),
    /// Queue, inspect or explicitly resume the original follow-up Input.
    Followup(ComposerCommand),
    /// Inspect or resolve the original question tool call.
    Question(QuestionCommand),
    /// Inspect or decide the exact original native tool proposal.
    Approval(ApprovalCommand),
    Cancel {
        run_id: u64,
    },
    Reset {
        expected_revision: u64,
    },
    Open {
        expected_revision: u64,
        session_id: String,
        branch: String,
    },
    /// Select an existing local Agent without submitting an Input.
    OpenAgent {
        expected_revision: u64,
        agent_ref: aw_control::AgentRef,
    },
    Fork {
        expected_revision: u64,
        name: String,
        at_node: Option<String>,
    },
    Checkpoint {
        expected_revision: u64,
        summary: String,
    },
    Acknowledge {
        expected_revision: u64,
        confirmed_inspected: bool,
    },
    /// Borrow this connection for one run's observation; End restores commands.
    Follow {
        run_id: u64,
    },
}

/// The displayed Queue target, independently of the transport handshake.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueStatusQuery {
    pub expected_instance: String,
    pub expected_revision: u64,
    pub session_id: String,
    pub branch_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum QueueChange {
    Hold {
        agent_revision: u64,
    },
    Resume {
        agent_revision: u64,
    },
    StopRetry {
        turn: u64,
    },
    Delivery {
        request_id: String,
        key: String,
        revision: u64,
        step: DeliveryStep,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStep {
    Copy,
    RetireAfterCopy,
    Reconcile,
}

/// The snapshot being searched, independently of the transport handshake.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptHistoryQuery {
    pub expected_instance: String,
    pub expected_revision: u64,
    pub session_id: String,
    pub branch_id: String,
    pub filter: String,
    pub search: String,
}

impl PromptHistoryQuery {
    pub fn validate_search(&self) -> Result<(), &'static str> {
        if self.search.chars().count() > 1024 {
            return Err("prompt search too long");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComposerCommand {
    Inspect {
        request_id: String,
        key: String,
    },
    Send {
        request_id: String,
        key: String,
        expected_instance: String,
        run_id: u64,
        turn_id: u64,
        inputs_revision: u64,
        text: String,
    },
    Resume {
        request_id: String,
        key: String,
        expected_instance: String,
        expected_revision: u64,
    },
}

impl ComposerCommand {
    pub fn validate(&self) -> Result<(), &'static str> {
        let (request, key) = self.ids();
        validate_prompt_id(request)?;
        validate_prompt_id(key)
    }

    pub fn ids(&self) -> (&str, &str) {
        match self {
            Self::Inspect { request_id, key }
            | Self::Send {
                request_id, key, ..
            }
            | Self::Resume {
                request_id, key, ..
            } => (request_id, key),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum QuestionCommand {
    Inspect {
        request_id: String,
        call_id: String,
    },
    Skip {
        request_id: String,
        call_id: String,
        expected_instance: String,
        run_id: u64,
        turn_id: u64,
    },
    Answer {
        request_id: String,
        call_id: String,
        expected_instance: String,
        run_id: u64,
        turn_id: u64,
        inputs_revision: u64,
        text: String,
    },
}

impl QuestionCommand {
    pub fn ids(&self) -> (&str, &str) {
        match self {
            Self::Inspect {
                request_id,
                call_id,
            }
            | Self::Skip {
                request_id,
                call_id,
                ..
            }
            | Self::Answer {
                request_id,
                call_id,
                ..
            } => (request_id, call_id),
        }
    }

    pub fn target(&self) -> Option<(&str, u64, u64)> {
        match self {
            Self::Inspect { .. } => None,
            Self::Answer {
                expected_instance,
                run_id,
                turn_id,
                ..
            }
            | Self::Skip {
                expected_instance,
                run_id,
                turn_id,
                ..
            } => Some((expected_instance, *run_id, *turn_id)),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalAction {
    Inspect,
    Approve,
    Decline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalCommand {
    pub action: ApprovalAction,
    pub request_id: String,
    pub call_id: String,
    pub request_sha256: String,
    pub expected_instance: Option<String>,
    pub run_id: Option<u64>,
    pub turn_id: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PromptInput {
    pub request_id: String,
    pub expected_revision: u64,
    pub prompt: String,
    /// Both are explicit: recovery must not resolve changed owner defaults.
    pub account_id: String,
    pub model: String,
    pub session_id: Option<String>,
    pub branch_id: Option<String>,
    #[serde(default)]
    pub retry_operation_id: Option<String>,
    /// Optional strict final-answer schema for the original durable Turn.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_value"
    )]
    pub output_schema: Option<Value>,
}

/// Exact retained prompt. Only V1 accepts backing Session/branch coordinates.
/// V2 resolves the original Agent on the owner, not the connection's active view.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "version", rename_all = "snake_case", deny_unknown_fields)]
pub enum SavedPromptLocator {
    V1 {
        original: PromptInput,
    },
    V2 {
        agent_ref: aw_control::AgentRef,
        original: PromptInput,
    },
}

impl SavedPromptLocator {
    fn validated_original(&self) -> Result<&PromptInput, &'static str> {
        let (original, legacy) = match self {
            Self::V1 { original } => (original, true),
            Self::V2 { original, .. } => (original, false),
        };
        original.validate()?;
        if legacy != original.session_id.is_some() {
            return Err("saved prompt locator has the wrong target for its version");
        }
        Ok(original)
    }
}

/// Initial result for an exact follow. Only `Following` enters stream mode.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedPromptFollow {
    Following(u64),
    Status(Value),
}

fn present_value<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(de).map(Some)
}

/// A client-selected key for prompt submission and receipt recovery.
pub fn validate_prompt_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err("invalid semantic request ID");
    }
    Ok(())
}

impl PromptInput {
    pub fn validate(&self) -> Result<(), &'static str> {
        validate_prompt_id(&self.request_id)?;
        if self.prompt.trim().is_empty() || self.prompt.len() > MAX_PROMPT_BYTES {
            return Err("prompt outside byte limit");
        }
        if let Some(schema) = &self.output_schema {
            if !schema.is_object()
                || serde_json::to_vec(schema).map_or(true, |v| v.len() > MAX_OUTPUT_SCHEMA_BYTES)
            {
                return Err("invalid or oversized output schema");
            }
        }
        label(&self.account_id, 128)?;
        label(&self.model, 256)?;
        if self.session_id.is_some() != self.branch_id.is_some() {
            return Err("saved session and branch must be selected together");
        }
        for text in [&self.session_id, &self.branch_id, &self.retry_operation_id]
            .into_iter()
            .flatten()
        {
            label(text, 256)?;
        }
        Ok(())
    }

    fn validate_resume_options(&self) -> Result<(), &'static str> {
        if self.output_schema.is_some() || self.retry_operation_id.is_some() {
            return Err("resume requires an original saved plain-text Input");
        }
        Ok(())
    }
}

fn saved_view(instance: &str, session: &str, branch: &str) -> Result<(), &'static str> {
    label(instance, 64)?;
    label(session, 256)?;
    label(branch, 256)
}

fn label(text: &str, max: usize) -> Result<(), &'static str> {
    if text.is_empty() || text.len() > max || text.chars().any(char::is_control) {
        Err("invalid bounded label")
    } else {
        Ok(())
    }
}

impl Command {
    /// Origin and accepted profile for a request to upgrade this socket to Control.
    pub fn control_upgrade(&self) -> Option<(&aw_control::AgentRef, Option<ControlProfile>)> {
        match self {
            Self::AttachControl { origin } => Some((origin, None)),
            Self::AttachControlWith { origin, accept } => Some((origin, Some(*accept))),
            Self::AttachChildTurn { origin, .. }
            | Self::AttachChild { origin, .. }
            | Self::AttachChildResume { origin, .. }
            | Self::AttachChildCancel { origin, .. }
            | Self::AttachChildAgent { origin, .. }
            | Self::AttachChildHistory { origin, .. }
            | Self::AttachChildHarness { origin, .. } => {
                Some((origin, Some(ControlProfile::TurnTimeline)))
            }
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Context { command, .. } => {
                if !command.is_object()
                    || serde_json::to_vec(command).map_or(true, |v| v.len() > 256 * 1024)
                {
                    Err("context envelope outside bounds")
                } else {
                    Ok(())
                }
            }
            Self::ContextCancel { request_id } => label(request_id, 128),
            Self::PromptReceipt { request_id } => validate_prompt_id(request_id),
            Self::QueueStatus(query) | Self::QueueControl { target: query, .. } => {
                if let Self::QueueControl {
                    change:
                        QueueChange::Delivery {
                            request_id, key, ..
                        },
                    ..
                } = self
                {
                    validate_prompt_id(request_id)?;
                    validate_prompt_id(key)?;
                }
                saved_view(
                    &query.expected_instance,
                    &query.session_id,
                    &query.branch_id,
                )
            }
            Self::PromptHistory(query) => {
                saved_view(
                    &query.expected_instance,
                    &query.session_id,
                    &query.branch_id,
                )?;
                if !query.filter.is_empty() {
                    label(&query.filter, 96)?;
                }
                query.validate_search()
            }
            Self::Steer(command) | Self::Followup(command) => command.validate(),
            Self::Question(command) => validate_prompt_id(command.ids().0),
            Self::Approval(command) => validate_prompt_id(&command.request_id),
            Self::Prompt(p) | Self::PromptStatus { original: p } => p.validate(),
            Self::SubmitSavedPrompt { locator } => {
                let original = locator.validated_original()?;
                if !matches!(locator, SavedPromptLocator::V2 { .. })
                    || original.retry_operation_id.is_some()
                {
                    return Err("submission requires a v2 locator and no retry operation");
                }
                Ok(())
            }
            Self::SavedPromptStatus { locator } | Self::FollowSavedPrompt { locator } => {
                locator.validated_original().map(|_| ())
            }
            Self::ResumeSavedPrompt { locator, .. } => {
                locator.validated_original()?.validate_resume_options()
            }
            Self::ResumePrompt { original, .. } => {
                original.validate()?;
                if original.session_id.is_none() {
                    return Err("resume requires an original saved plain-text Input");
                }
                original.validate_resume_options()
            }
            Self::Inspect { session_id, branch }
            | Self::Open {
                session_id, branch, ..
            } => {
                label(session_id, 256)?;
                label(branch, 256)
            }
            Self::Fork { name, at_node, .. } => {
                label(name, 256)?;
                if let Some(node) = at_node {
                    label(node, 256)?;
                }
                Ok(())
            }
            Self::Checkpoint { summary, .. } => {
                if summary.trim().is_empty() || summary.len() > MAX_PROMPT_BYTES {
                    Err("checkpoint outside byte limit")
                } else {
                    Ok(())
                }
            }
            Self::Cancel { run_id } | Self::Follow { run_id } if *run_id == 0 => {
                Err("run ID is zero")
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub version: u16,
    pub id: u64,
    pub packet: Packet,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Packet {
    Result {
        value: Value,
    },
    Error {
        code: u16,
        message: String,
    },
    Event {
        sequence: u64,
        event: String,
        data: Value,
    },
    End {
        reason: String,
    },
}

/// The owner's canonical origin at inspection or a successful Control upgrade.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlAttachment {
    pub origin: aw_control::AgentRef,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u16,
    pub instance: String,
    pub principal: String,
    pub owner_uid: u32,
    pub package_version: String,
    pub capabilities: Vec<String>,
    /// Additional offers. Older v1 clients ignore this field and cap `capabilities` at 32.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
    pub shared_active_view: bool,
    pub inference_location: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub run_id: u64,
    pub revision: u64,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema_sha256: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedSelection {
    pub session_id: String,
    pub branch_id: String,
    pub branch_name: String,
    pub head: String,
    pub branch_revision: u64,
    pub title: String,
    pub imported: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountChoice {
    pub id: String,
    pub allowed_models: Vec<String>,
    pub account_kind: String,
    pub payer: Value,
    pub credential_custody: Value,
    pub inference_executor: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SteerTarget {
    pub request_id: String,
    pub turn_id: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApprovalRef {
    pub call_id: String,
    pub request_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub run_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steer: Option<SteerTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ApprovalRef>,
    pub prompt: String,
    pub answer: String,
    #[serde(default)]
    pub tool_records: Vec<Value>,
    pub identity: Option<Value>,
}
/// History records are preserved as version-matched JSON, without requiring an
/// embedding reader to link the execution engine, tool I/O or SQLite.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub instance: String,
    pub sequence: u64,
    pub revision: u64,
    pub model: String,
    pub profile: String,
    pub turns: Vec<Value>,
    pub pending: Option<Pending>,
    /// Foreground occupancy when reported by the owner. Older owners only report web prompts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy: Option<bool>,
    #[serde(default)]
    pub structured_answers: bool,
    pub last_error: Option<String>,
    pub identity: Option<Value>,
    #[serde(default)]
    pub accounts: Vec<AccountChoice>,
    #[serde(default)]
    pub tools: Vec<String>,
    pub tool_host: String,
    pub needs_reconciliation: bool,
    pub saved: Option<SavedSelection>,
    pub context_checkpoint: bool,
    #[serde(default)]
    pub context_blocks: Vec<Value>,
    #[serde(default)]
    pub recovery_hints: Vec<Value>,
}
impl Snapshot {
    /// Whether a foreground run occupies the Agent in this snapshot.
    pub fn is_busy(&self) -> bool {
        self.busy == Some(true) || self.pending.is_some()
    }

    pub fn prepare(
        &self,
        request_id: String,
        prompt: String,
        account: Option<(&str, &str)>,
    ) -> Result<PromptInput, &'static str> {
        if self.is_busy() || self.needs_reconciliation {
            return Err("owner busy or awaiting inspection");
        }
        let (account_id, model) = match account {
            Some((id, model)) => (id.to_owned(), model.to_owned()),
            None => {
                let identity = self
                    .identity
                    .as_ref()
                    .ok_or("default account unavailable")?;
                let id = identity
                    .get("account_id")
                    .and_then(Value::as_str)
                    .ok_or("account identity unavailable")?;
                let model = identity
                    .get("model")
                    .and_then(Value::as_str)
                    .ok_or("model identity unavailable")?;
                (id.to_owned(), model.to_owned())
            }
        };
        let command = PromptInput {
            request_id,
            expected_revision: self.revision,
            prompt,
            account_id,
            model,
            session_id: self.saved.as_ref().map(|s| s.session_id.clone()),
            branch_id: self.saved.as_ref().map(|s| s.branch_id.clone()),
            retry_operation_id: None,
            output_schema: None,
        };
        command.validate()?;
        Ok(command)
    }
}
