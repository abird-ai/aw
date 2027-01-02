//! Host-supplied durability boundary. The SDK owns no database or files.
//! A successful acknowledgement must mean the record has been committed before
//! the next billable/model/tool action. Observational callbacks are NOT a journal.
use crate::{
    input_history::Source as InputSource, retry::FailureEvidence, ContextProjection,
    HarnessExecutionPin, PendingContextCapture, PreparedContextBlocks, ToolDeclarationEvidence,
};
use crate::{
    Error, InvocationIdentity, InvocationRecord, Message, PrincipalId, Result, ToolCall,
    ToolEffect, ToolRecord, ToolSource, ToolStatus, TurnRecord as Turn,
};
use aw_agent_kernel::capability::{Source, SourceKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{future::Future, pin::Pin};

pub mod exchange;
pub use exchange::{
    Checkpoint, ClaimedExchange, CompletedReads, ExchangeBinding, ExchangeJournal, ExchangeStatus,
};

pub type JournalFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// AW-P6-10E: exact original registered Tool source pinned alongside the
/// immutable ToolStarted intent. It is factual trusted-host journal evidence,
/// NEVER a bearer grant: ToolPolicy and Actor Envelope still independently
/// authorize the live effect. Legacy intents deserialize with `None` but do
/// not satisfy newer model-origin management provenance requirements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolSourceEvidence {
    pub kind: String,
    pub id: String,
    pub epoch: u64,
    /// Stamped by the original durable source journal from its exact live
    /// registered route. Missing on legacy or ordinary intents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_route: Option<crate::tool::ToolClaimRoute>,
}
impl ToolSourceEvidence {
    pub fn from_source(source: &ToolSource) -> Self {
        Self {
            kind: match source.kind {
                SourceKind::Host => "host",
                SourceKind::Mcp => "mcp",
                SourceKind::Extension => "extension",
            }
            .into(),
            id: source.id.clone(),
            epoch: source.epoch,
            claim_route: None,
        }
    }
    pub fn trusted_host() -> Self {
        Self::from_source(&ToolSource::trusted_host())
    }
    /// Compare source identity independently from the factual dispatch contract.
    pub fn matches_source(&self, source: &ToolSource) -> bool {
        let kind = match source.kind {
            SourceKind::Host => "host",
            SourceKind::Mcp => "mcp",
            SourceKind::Extension => "extension",
        };
        self.kind == kind && self.id == source.id && self.epoch == source.epoch
    }
    pub fn is_trusted_host(&self) -> bool {
        self.matches_source(&ToolSource::trusted_host())
    }
    pub fn validate(&self) -> Result<()> {
        if self.claim_route.is_some() && !self.is_trusted_host() {
            return Err(Error::Denied(
                "claim-gated route requires trusted host source",
            ));
        }
        let kind = match self.kind.as_str() {
            "host" => SourceKind::Host,
            "mcp" => SourceKind::Mcp,
            "extension" => SourceKind::Extension,
            _ => return Err(crate::Error::Denied("unknown original tool source kind")),
        };
        Source::new(kind, &self.id, self.epoch)
            .map_err(|_| crate::Error::Denied("invalid immutable tool source identity"))?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityBoundaryKind {
    Input,
    Steer,
    Interrupt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoritySegmentEvidence {
    pub actor: PrincipalId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<InvocationIdentity>,
    pub payer_ref: String,
    pub causal_root: String,
    pub membership_epoch: u64,
    pub audience_epoch: u64,
    /// Historical segments lack this pin; readable, never fresh authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_generation: Option<[u8; 32]>,
    pub provider_model_ceiling_ref: String,
    pub tool_envelope_ref: String,
    pub disclosure_projection_ref: String,
    pub context_fingerprint: [u8; 32],
}

impl AuthoritySegmentEvidence {
    pub fn payer_ref(identity: &InvocationIdentity) -> Result<String> {
        let encoded = serde_json::to_vec(&identity.payer)
            .map_err(|_| crate::Error::Protocol("cannot fingerprint payer authority"))?;
        Ok(format!("payer:{:x}", Sha256::digest(encoded)))
    }

    pub fn provider_model_ceiling_ref(identity: &InvocationIdentity) -> Result<String> {
        let encoded = serde_json::to_vec(identity)
            .map_err(|_| crate::Error::Protocol("cannot fingerprint provider/model authority"))?;
        Ok(format!("provider:{:x}", Sha256::digest(encoded)))
    }

    pub fn validate_identity(&self, identity: &InvocationIdentity) -> Result<()> {
        if identity.actor != self.actor
            || self
                .identity
                .as_ref()
                .is_some_and(|expected| expected != identity)
            || Self::payer_ref(identity)? != self.payer_ref
            || Self::provider_model_ceiling_ref(identity)? != self.provider_model_ceiling_ref
        {
            return Err(crate::Error::Denied(
                "provider selection differs from AuthoritySegment participant/payer ceiling",
            ));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let bounded = |value: &str, max: usize| {
            !value.is_empty()
                && value.len() <= max
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if !bounded(self.actor.as_str(), 256)
            || self
                .identity
                .as_ref()
                .is_some_and(|identity| identity.actor != self.actor)
            || !bounded(&self.payer_ref, 256)
            || !bounded(&self.causal_root, 256)
            || !bounded(&self.provider_model_ceiling_ref, 512)
            || !bounded(&self.tool_envelope_ref, 512)
            || !bounded(&self.disclosure_projection_ref, 512)
            || self.membership_epoch == 0
            || self.audience_epoch == 0
            || self.access_generation == Some([0; 32])
            || self.context_fingerprint == [0; 32]
        {
            return Err(crate::Error::Denied(
                "invalid AuthoritySegment participant evidence",
            ));
        }
        if let Some(identity) = &self.identity {
            self.validate_identity(identity)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoritySegment {
    pub ordinal: u32,
    pub boundary: AuthorityBoundaryKind,
    pub boundary_id: String,
    pub fingerprint: [u8; 32],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Participant-only evidence stays off the common owner-only segment.
    pub evidence: Option<Box<AuthoritySegmentEvidence>>,
}

impl AuthoritySegment {
    pub fn validate(&self) -> Result<()> {
        if self.ordinal == 0
            || self.ordinal > 1024
            || self.boundary_id.is_empty()
            || self.boundary_id.len() > 256
            || !self.boundary_id.is_ascii()
            || self.boundary_id.chars().any(char::is_control)
            || self.fingerprint == [0; 32]
        {
            return Err(crate::Error::Denied("invalid AuthoritySegment evidence"));
        }
        if let Some(evidence) = &self.evidence {
            evidence.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelInvocationAdmission {
    pub ordinal: u32,
    pub invocation_id: String,
    pub authority_segment: u32,
    pub authority_fingerprint: [u8; 32],
    pub identity: InvocationIdentity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_declarations: Option<crate::ToolDeclarationEvidence>,
}

impl ModelInvocationAdmission {
    pub(crate) fn for_attempt(
        id: u64,
        ordinal: u32,
        identity: &InvocationIdentity,
        segment: &AuthoritySegment,
        declarations: ToolDeclarationEvidence,
    ) -> Result<Self> {
        let identity_bytes = serde_json::to_vec(identity)
            .map_err(|_| Error::Protocol("cannot encode provider admission identity"))?;
        let mut hash = Sha256::new();
        hash.update(b"aw-model-invocation-admission-v2\0");
        hash.update(id.to_be_bytes());
        hash.update(ordinal.to_be_bytes());
        hash.update(segment.ordinal.to_be_bytes());
        hash.update(segment.fingerprint);
        hash.update((identity_bytes.len() as u64).to_be_bytes());
        hash.update(identity_bytes);
        hash.update(declarations.version.to_be_bytes());
        hash.update(declarations.count.to_be_bytes());
        hash.update(declarations.sha256);
        let admission = Self {
            ordinal,
            invocation_id: format!("mi_{:x}", hash.finalize()),
            authority_segment: segment.ordinal,
            authority_fingerprint: segment.fingerprint,
            identity: identity.clone(),
            tool_declarations: Some(declarations),
        };
        admission.validate()?;
        Ok(admission)
    }

    pub fn validate(&self) -> Result<()> {
        if self.ordinal == 0
            || self.ordinal > crate::MAX_PROVIDER_ATTEMPTS_PER_TURN
            || self.invocation_id.is_empty()
            || self.invocation_id.len() > 128
            || !self.invocation_id.is_ascii()
            || !self
                .invocation_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
            || self.authority_segment == 0
            || self.authority_segment > 1024
            || self.authority_fingerprint == [0; 32]
        {
            return Err(crate::Error::Denied(
                "invalid ModelInvocationAdmission evidence",
            ));
        }
        if let Some(evidence) = &self.tool_declarations {
            evidence.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnStart {
    pub turn_id: u64,
    pub prompt: String,
    pub identity: InvocationIdentity,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JournalEntry {
    AuthoritySegmentStarted {
        segment: AuthoritySegment,
    },
    ModelInvocationAdmitted {
        admission: ModelInvocationAdmission,
    },
    InvocationStarted {
        ordinal: u32,
        identity: InvocationIdentity,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_declarations: Option<crate::ToolDeclarationEvidence>,
    },
    InvocationFinished {
        record: InvocationRecord,
    },
    Assistant {
        message: Message,
    },
    /// No-effect rejection of a complete provider-proposed call, recorded
    /// instead of a ToolStarted/Finished pair. Never implies an OS effect.
    ToolDenied {
        record: ToolRecord,
    },
    /// A host-authorized replacement of *arguments only*. Original Assistant
    /// provider proposal is immutable; the revised execution is independently
    /// checked against the same exact source, effect and grants.
    ToolRevised {
        original: ToolCall,
        revised: ToolCall,
        source_id: String,
        source_kind: String,
        source_epoch: u64,
        effect: ToolEffect,
    },
    ToolStarted {
        record: ToolRecord,
        /// Optional only so old private journal snapshots remain readable;
        /// missing provenance NEVER proves a newly requested model effect.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<ToolSourceEvidence>,
    },
    ToolFinished {
        record: ToolRecord,
    },
}

/// Live provider receipt, not proof of verified billing or permission to retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvocationTerminal {
    Response,
    NotDispatched,
    Unknown,
}

impl InvocationTerminal {
    pub fn from_record(record: &InvocationRecord) -> Result<Self> {
        match (record.outcome.as_str(), record.meta.is_some()) {
            ("response_received", true) => Ok(Self::Response),
            ("not_dispatched", false) => Ok(Self::NotDispatched),
            // A provider can ignore a rejected write and still report usage.
            ("stream_rejected", _) | ("failed_or_cancelled", false) => Ok(Self::Unknown),
            _ => Err(Error::Denied(
                "original provider terminal outcome and metadata conflict",
            )),
        }
    }
}

/// Validate an immutable no-effect rejection. There must be no ToolStarted
/// intent for this same exact call. The journal enforces the original
/// Assistant proposal and uniqueness before committing this event.
pub fn validate_denial(record: &ToolRecord) -> Result<()> {
    record.call.validate_envelope()?;
    if record.authored.is_some()
        || record.status != ToolStatus::Denied
        || record
            .output
            .as_ref()
            .is_none_or(|output| !output.is_error || output.truncated)
    {
        return Err(crate::Error::Denied("invalid no-effect tool denial record"));
    }
    record.output.as_ref().expect("checked").validate()?;
    Ok(())
}
pub fn validate_revision(
    original: &ToolCall,
    revised: &ToolCall,
    source_id: &str,
    source_kind: &str,
    source_epoch: u64,
) -> Result<()> {
    original.validate_envelope()?;
    revised.validate_envelope()?;
    if original.id != revised.id
        || original.name != revised.name
        || original.arguments == revised.arguments
        || source_id.is_empty()
        || source_id.len() > 128
        || source_epoch == 0
        || !matches!(source_kind, "host" | "mcp" | "extension")
    {
        return Err(crate::Error::Denied(
            "invalid tool argument revision identity",
        ));
    }
    Ok(())
}

// Borrow the original bounded run prefix. No copied proposal map or second ledger.
fn proposals(prior: &[JournalEntry]) -> impl Iterator<Item = &ToolCall> {
    prior
        .iter()
        .filter_map(|entry| match entry {
            JournalEntry::Assistant { message } if message.role == crate::Role::Assistant => {
                Some(&message.tool_calls)
            }
            _ => None,
        })
        .flatten()
}

fn proposed(prior: &[JournalEntry], call: &ToolCall) -> bool {
    let mut matching = proposals(prior).filter(|original| original.id == call.id);
    matching.next() == Some(call) && matching.next().is_none()
}

fn revision<'a>(prior: &'a [JournalEntry], id: &str) -> Option<&'a JournalEntry> {
    prior.iter().find(|entry| {
        matches!(entry,
            JournalEntry::ToolRevised { original, .. } if original.id == id
        )
    })
}

fn recorded(prior: &[JournalEntry], id: &str) -> bool {
    prior.iter().any(|entry| match entry {
        JournalEntry::ToolDenied { record }
        | JournalEntry::ToolStarted { record, .. }
        | JournalEntry::ToolFinished { record } => record.call.id == id,
        _ => false,
    })
}

/// Structural check of a recorded Tool start, including attributed source.
/// Not proof of an admitted proposal, original parent, grant or live authority.
pub fn validate_running(record: &ToolRecord, source: Option<&ToolSourceEvidence>) -> Result<()> {
    if let Some(origin) = record.authored.as_deref() {
        if source != Some(&origin.source) {
            return Err(Error::Denied(
                "authored Tool source differs from original intent",
            ));
        }
        record.validate_authored_origin()?;
    } else {
        record.call.validate_envelope()?;
    }
    if record.status != ToolStatus::Running || record.output.is_some() {
        return Err(Error::Denied("tool intent must be running without output"));
    }
    if let Some(source) = source {
        source.validate()?;
    }
    Ok(())
}

fn validate_proposed_start(
    prior: &[JournalEntry],
    record: &ToolRecord,
    source: Option<&ToolSourceEvidence>,
) -> Result<()> {
    if let Some(JournalEntry::ToolRevised {
        original,
        revised,
        effect,
        source_id,
        source_kind,
        source_epoch,
    }) = revision(prior, &record.call.id)
    {
        if !proposed(prior, original)
            || revised != &record.call
            || effect != &record.effect
            || source.is_some_and(|pinned| {
                pinned.id != *source_id
                    || pinned.kind != *source_kind
                    || pinned.epoch != *source_epoch
            })
        {
            return Err(Error::Denied("tool intent differs from approved revision"));
        }
    } else if !proposed(prior, &record.call) {
        return Err(Error::Denied(
            "tool intent needs an exact unique original Assistant proposal",
        ));
    }
    Ok(())
}

/// Compare the original call, effect, site and authored origin, not its
/// changing status or result. Journal order and authority are separate.
pub fn same_tool_intent(started: &ToolRecord, record: &ToolRecord) -> bool {
    started.call == record.call
        && started.effect == record.effect
        && started.execution_site == record.execution_site
        && started.authored == record.authored
}

fn open_authored_child(prior: &[JournalEntry]) -> Option<&ToolRecord> {
    for entry in prior.iter().rev() {
        match entry {
            JournalEntry::ToolStarted { record, .. } if record.authored.is_some() => {
                return Some(record)
            }
            JournalEntry::ToolFinished { record } if record.authored.is_some() => return None,
            _ => {}
        }
    }
    None
}

/// Shared exact proposal/intent/receipt validation for original Tool journal
/// entries. The durable owner supplies the committed prefix and retains its
/// writer, source/route, authority and transaction checks. Other entries have
/// their own validators. This does not execute or grant anything.
pub fn validate_tool_entry(prior: &[JournalEntry], entry: &JournalEntry) -> Result<()> {
    if let Some(child) = open_authored_child(prior) {
        if !matches!(entry, JournalEntry::ToolFinished { record } if record.call.id == child.call.id)
        {
            return Err(Error::Conflict(
                "authored Tool receipt must precede further journal work",
            ));
        }
    }
    match entry {
        JournalEntry::ToolDenied { record } => {
            validate_denial(record)?;
            let matches_proposal = match revision(prior, &record.call.id) {
                Some(JournalEntry::ToolRevised {
                    original, revised, ..
                }) => proposed(prior, original) && revised == &record.call,
                _ => proposed(prior, &record.call),
            };
            if !matches_proposal || recorded(prior, &record.call.id) {
                return Err(Error::Denied(
                    "denial must match one unstarted original or revised Assistant call",
                ));
            }
        }
        JournalEntry::ToolRevised {
            original,
            revised,
            source_id,
            source_kind,
            source_epoch,
            ..
        } => {
            validate_revision(original, revised, source_id, source_kind, *source_epoch)?;
            if !proposed(prior, original)
                || recorded(prior, &original.id)
                || revision(prior, &original.id).is_some()
            {
                return Err(Error::Denied(
                    "revision must match one unstarted original Assistant call",
                ));
            }
        }
        JournalEntry::ToolStarted { record, source } => {
            validate_running(record, source.as_ref())?;
            if recorded(prior, &record.call.id) {
                return Err(Error::Denied("tool effect intent already recorded"));
            }
            if let Some(origin) = record.authored.as_deref() {
                AuthoredToolIntent {
                    parent_call_id: &origin.parent_call_id,
                    record,
                    source: &origin.source,
                }
                .validate(prior)?;
            } else {
                validate_proposed_start(prior, record, source.as_ref())?;
            }
        }
        JournalEntry::ToolFinished { record }
            if matches!(record.status, ToolStatus::Running | ToolStatus::Denied)
                || !prior.iter().any(|event| {
                    matches!(event,
                        JournalEntry::ToolStarted { record: started, .. }
                            if same_tool_intent(started, record)
                    )
                })
                || prior.iter().any(|event| {
                    matches!(event,
                        JournalEntry::ToolFinished { record: finished }
                            if finished.call.id == record.call.id
                    )
                }) =>
        {
            return Err(Error::Denied(
                "tool receipt lacks exact unique durable effect intent",
            ));
        }
        JournalEntry::Assistant { message }
            if message.tool_calls.iter().any(|call| {
                prior.iter().any(|event| {
                    matches!(event,
                        JournalEntry::ToolStarted { record, .. }
                            if record.authored.is_some() && record.call.id == call.id
                    )
                })
            }) =>
        {
            return Err(Error::Denied(
                "provider proposal collides with an authored Tool call",
            ))
        }
        _ => {}
    }
    Ok(())
}

/// Borrowed prospective authored intent. A child is not an Assistant proposal.
/// This validates the evidence shape against a committed Turn prefix; it is
/// NOT a journal append, scope/grant, or proof that native code is executing.
/// The original journal persists the versioned child origin; a legacy
/// journal cannot acknowledge the intent by treating it as an Assistant call.
#[derive(Clone, Copy, Debug)]
pub struct AuthoredToolIntent<'a> {
    pub parent_call_id: &'a str,
    pub record: &'a ToolRecord,
    pub source: &'a ToolSourceEvidence,
}

impl AuthoredToolIntent<'_> {
    /// The same borrowed identity/effect consumed by the original TurnMachine.
    pub fn proposal(&self) -> aw_agent_kernel::turn::AuthoredCall<'_> {
        use aw_agent_kernel::turn::{AuthoredCall, ProposedCall};
        AuthoredCall {
            parent_id: self.parent_call_id,
            call: ProposedCall {
                id: &self.record.call.id,
                name: &self.record.call.name,
            },
            effect: crate::tool::kernel_effect(&self.record.effect),
        }
    }

    /// Exact record to retain for the eventual receipt. The journal still
    /// validates it under its original writer/authority transaction.
    pub fn to_record(&self) -> Result<ToolRecord> {
        validate_running(self.record, Some(self.source))?;
        if self.record.authored.is_some() {
            return Err(Error::Denied(
                "authored Tool intent must not replace an existing origin",
            ));
        }
        let mut record = self.record.clone();
        record.authored = Some(Box::new(crate::tool::AuthoredToolOrigin {
            parent_call_id: self.parent_call_id.to_owned(),
            source: self.source.clone(),
        }));
        record.validate_authored_origin()?;
        Ok(record)
    }

    pub fn validate(&self, prior: &[JournalEntry]) -> Result<()> {
        self.proposal()
            .validate()
            .map_err(|_| Error::Denied("invalid authored Read call"))?;
        validate_running(self.record, Some(self.source))?;
        if self.source.claim_route.is_some()
            || self.record.authored.as_deref().is_some_and(|origin| {
                origin.parent_call_id != self.parent_call_id || &origin.source != self.source
            })
            || proposals(prior).any(|call| call.id == self.record.call.id)
            || recorded(prior, &self.record.call.id)
            || revision(prior, &self.record.call.id).is_some()
        {
            return Err(Error::Denied(
                "authored call identity or route is unavailable",
            ));
        }
        // The original journals enforce one start and at most one matching
        // settlement for every call. At this boundary exactly one intent must
        // still be open, and it must be the named source-bearing parent.
        let mut open = 0usize;
        let mut parent = None;
        for entry in prior {
            match entry {
                JournalEntry::ToolStarted { record, source } => {
                    open += 1;
                    if record.call.id == self.parent_call_id {
                        parent = Some((record, source.as_ref()));
                    }
                }
                JournalEntry::ToolFinished { record } => {
                    if record.status == ToolStatus::Interrupted
                        && record
                            .authored
                            .as_deref()
                            .is_some_and(|origin| origin.parent_call_id == self.parent_call_id)
                    {
                        return Err(Error::Denied("authored parent has an interrupted child"));
                    }
                    open = open
                        .checked_sub(1)
                        .ok_or(Error::Denied("invalid original tool prefix"))?;
                    if record.call.id == self.parent_call_id {
                        parent = None;
                    }
                }
                _ => {}
            }
        }
        let Some((parent, Some(parent_source))) = parent else {
            return Err(Error::Denied(
                "authored call requires an open source-bearing parent",
            ));
        };
        let used = proposals(prior).count()
            + prior
                .iter()
                .filter(|entry| {
                    matches!(entry,
                        JournalEntry::ToolStarted { record, .. } if record.authored.is_some()
                    )
                })
                .count();
        if used >= aw_agent_kernel::turn::MAX_CALLS as usize {
            return Err(Error::Limit("authored Tool exceeds Turn call capacity"));
        }
        if open != 1
            || parent.authored.is_some()
            || parent.execution_site != self.record.execution_site
            || parent_source.claim_route.is_some()
        {
            return Err(Error::Denied(
                "authored call requires one original same-site singleton",
            ));
        }
        validate_running(parent, Some(parent_source))?;
        validate_proposed_start(prior, parent, Some(parent_source))
    }
}

/// Original, bounded receipt projection. Consume immutable journal entries
/// without replaying them. The durable owner selects the exact run and snapshot.
pub struct OriginalRunReceipts {
    /// Admission alone does not establish an invocation start.
    pub admissions: std::collections::BTreeMap<u32, ModelInvocationAdmission>,
    pub invocations: Vec<InvocationRecord>,
    pub tool_records: Vec<ToolRecord>,
    pub authority_segments: Vec<AuthoritySegment>,
    /// Actual provider Assistant messages stored in the SAME immutable run.
    /// A Turn's provider-bound context cannot invent System instructions,
    /// ToolCall proposals or assistant outcomes not found in this source.
    pub assistants: Vec<Message>,
    pub assistant_text: String,
    pub has_unfinished_effect: bool,
}
pub fn project_run_receipts(
    entries: impl IntoIterator<Item = Result<JournalEntry>>,
) -> Result<OriginalRunReceipts> {
    use std::collections::BTreeMap;
    let mut invocations = BTreeMap::<u32, InvocationRecord>::new();
    let mut admissions = BTreeMap::<u32, ModelInvocationAdmission>::new();
    let mut tools = BTreeMap::<String, (usize, ToolRecord)>::new();
    let mut text = String::new();
    let mut assistants = Vec::new();
    let mut authority_segments = Vec::new();
    let mut unfinished = false;
    for (i, event) in entries.into_iter().enumerate() {
        if i >= 512 {
            return Err(Error::Limit(
                "original immutable ToolJournal exceeds 512 events",
            ));
        }
        let event = event?;
        match event {
            JournalEntry::AuthoritySegmentStarted { segment } => {
                authority_segments.push(segment);
            }
            JournalEntry::ModelInvocationAdmitted { admission } => {
                if let Some(evidence) = admission.tool_declarations {
                    evidence.validate()?;
                }
                // Admission evidence constrains paid dispatch but is not itself
                // a provider result or Tool effect.
                admissions.insert(admission.ordinal, admission);
            }
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => {
                if let Some(evidence) = tool_declarations {
                    evidence.validate()?;
                }
                if admissions.get(&ordinal).is_some_and(|admission| {
                    (admission.tool_declarations.is_some() || tool_declarations.is_some())
                        && (admission.identity != identity
                            || admission.tool_declarations != tool_declarations)
                }) {
                    return Err(Error::Storage(
                        "original Tool declarations differ from admission",
                    ));
                }
                invocations.insert(
                    ordinal,
                    InvocationRecord {
                        ordinal,
                        identity,
                        tool_declarations,
                        meta: None,
                        outcome: "interrupted_unknown".into(),
                        usage_verified: false,
                    },
                );
            }
            JournalEntry::InvocationFinished { record } => {
                if !invocations.get(&record.ordinal).is_some_and(|started| {
                    started.identity == record.identity
                        && started.tool_declarations == record.tool_declarations
                }) {
                    return Err(Error::Storage(
                        "original invocation declaration evidence changed",
                    ));
                }
                invocations.insert(record.ordinal, record);
            }
            JournalEntry::ToolDenied { record } => {
                let n = tools.len();
                tools.insert(record.call.id.clone(), (n, record));
            }
            JournalEntry::ToolRevised { .. } => {
                // Proposed edits have not executed an effect or received an
                // independent OS/Tool receipt. They cannot mint Turn results.
            }
            JournalEntry::ToolStarted { record, .. } => {
                let n = tools.len();
                tools.insert(record.call.id.clone(), (n, record));
            }
            JournalEntry::ToolFinished { record } => {
                let original = tools.get(&record.call.id);
                if (record.authored.is_some()
                    || original.is_some_and(|(_, started)| started.authored.is_some()))
                    && !original.is_some_and(|(_, started)| {
                        started.status == ToolStatus::Running && same_tool_intent(started, &record)
                    })
                {
                    return Err(Error::Storage(
                        "authored receipt differs from original intent",
                    ));
                }
                let n = original.map_or(tools.len(), |x| x.0);
                tools.insert(record.call.id.clone(), (n, record));
            }
            JournalEntry::Assistant { message } => {
                if text.len().saturating_add(message.content.len())
                    <= crate::limits::MAX_OUTPUT_BYTES
                {
                    text.push_str(&message.content);
                }
                assistants.push(message);
            }
        }
    }
    let mut tool_records = tools.into_values().collect::<Vec<_>>();
    tool_records.sort_by_key(|(original_index, _)| *original_index);
    let tool_records = tool_records
        .into_iter()
        .map(|(_, mut record)| {
            if record.status == ToolStatus::Running {
                unfinished = true;
                record.status = ToolStatus::Interrupted;
            }
            record
        })
        .collect();
    if invocations
        .values()
        .any(|record| record.outcome == "interrupted_unknown")
    {
        unfinished = true;
    }
    Ok(OriginalRunReceipts {
        admissions,
        invocations: invocations.into_values().collect(),
        tool_records,
        authority_segments,
        assistants,
        assistant_text: text,
        has_unfinished_effect: unfinished,
    })
}

/// For a Turn containing authored work, retain the exact original receipts
/// (or Interrupted for an unclosed intent during failed recovery). Legacy
/// Turns keep their existing projection contract.
pub fn validate_authored_projection(entries: Vec<JournalEntry>, turn: &Turn) -> Result<()> {
    if !turn.has_authored_tools() && !entries.iter().any(entry_has_authored_tool) {
        return Ok(());
    }
    turn.validate_authored_tools()?;
    let original = project_run_receipts(entries.into_iter().map(Ok))?;
    if turn.tool_records != original.tool_records
        || (turn.outcome == crate::Outcome::Completed && original.has_unfinished_effect)
    {
        return Err(Error::Denied("authored Turn receipts differ from original"));
    }
    Ok(())
}

pub fn entry_has_authored_tool(entry: &JournalEntry) -> bool {
    match entry {
        JournalEntry::ToolStarted { record, .. }
        | JournalEntry::ToolFinished { record }
        | JournalEntry::ToolDenied { record } => record.authored.is_some(),
        _ => false,
    }
}

/// Write-only for journal callers. Only the Agent projects the admitted
/// opening into its private history after settlement.
#[doc(hidden)]
pub struct AdmittedInputSource(pub(crate) crate::input_history::Source);

impl From<crate::input_history::Source> for AdmittedInputSource {
    fn from(source: crate::input_history::Source) -> Self {
        Self(source)
    }
}

impl std::fmt::Debug for AdmittedInputSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AdmittedInputSource")
    }
}

/// One opening transaction. A capture of zero blocks is still comparison evidence.
pub struct TurnAdmission {
    start: TurnStart,
    source: InputSource,
    harness: Option<HarnessExecutionPin>,
    pending: Option<(PendingContextCapture, Option<ContextProjection>)>,
    retry_projection: Option<[u8; 32]>,
}

impl From<TurnStart> for TurnAdmission {
    fn from(start: TurnStart) -> Self {
        Self {
            start,
            source: InputSource::default(),
            harness: None,
            pending: None,
            retry_projection: None,
        }
    }
}

impl TurnAdmission {
    pub fn with_source(mut self, source: InputSource) -> Self {
        self.source = source;
        self
    }

    pub fn with_harness(mut self, harness: Option<HarnessExecutionPin>) -> Self {
        self.harness = harness;
        self
    }

    pub fn with_context(
        mut self,
        capture: Option<PendingContextCapture>,
        projection: Option<ContextProjection>,
    ) -> Result<Self> {
        self.pending = match (capture, projection) {
            (Some(capture), projection) => Some((capture, projection)),
            (None, None) => None,
            (None, Some(_)) => {
                return Err(Error::Denied(
                    "context projection requires an exact pending context capture",
                ))
            }
        };
        Ok(self)
    }

    pub fn with_retry_projection(mut self, projection: Option<[u8; 32]>) -> Self {
        self.retry_projection = projection;
        self
    }

    pub fn start(&self) -> &TurnStart {
        &self.start
    }
    pub fn source(&self) -> &InputSource {
        &self.source
    }
    pub fn harness(&self) -> Option<&HarnessExecutionPin> {
        self.harness.as_ref()
    }
    pub fn capture(&self) -> Option<PendingContextCapture> {
        self.pending.as_ref().map(|(capture, _)| *capture)
    }
    pub fn projection(&self) -> Option<&ContextProjection> {
        self.pending.as_ref()?.1.as_ref()
    }
    pub fn retry_projection(&self) -> Option<[u8; 32]> {
        self.retry_projection
    }

    /// Journals without comparison or selection support must refuse before admission.
    pub fn into_plain(self) -> Result<(TurnStart, InputSource)> {
        if self.projection().is_some() {
            return Err(Error::Denied(
                "journal does not support context projection admission",
            ));
        }
        if self.pending.is_some() {
            return Err(Error::Denied(
                "journal does not support pending context admission",
            ));
        }
        if self.harness.is_some() {
            return Err(Error::Denied("journal does not support harness admission"));
        }
        if self.retry_projection.is_some() {
            return Err(Error::Denied("journal does not support retry comparison"));
        }
        Ok((self.start, self.source))
    }
}

/// Scope of a non-consuming pending-context read. A missing segment is not
/// permission to fall back to a destination-only read.
#[derive(Clone, Copy)]
pub enum ContextRead<'a> {
    Owner,
    Destination(&'a InvocationIdentity),
    Segment(&'a InvocationIdentity, Option<&'a AuthoritySegment>),
}

#[derive(Clone, Copy)]
pub enum ContextCheck<'a> {
    Owner,
    Destination(&'a InvocationIdentity),
    Segment(&'a InvocationIdentity, Option<&'a AuthoritySegment>),
    Proposed {
        identity: &'a InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a HarnessExecutionPin>,
    },
    /// Check the retained pin and current segment together, even if either is absent.
    Admitted {
        turn_id: u64,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a HarnessExecutionPin>,
        segment: Option<&'a AuthoritySegment>,
    },
}

impl<'a> From<ContextRead<'a>> for ContextCheck<'a> {
    fn from(read: ContextRead<'a>) -> Self {
        match read {
            ContextRead::Owner => Self::Owner,
            ContextRead::Destination(identity) => Self::Destination(identity),
            ContextRead::Segment(identity, segment) => Self::Segment(identity, segment),
        }
    }
}

impl<'a> ContextCheck<'a> {
    /// Unbound, single-owner journals cannot attest a harness or shared authority.
    pub fn plain_identity(self) -> Result<Option<&'a InvocationIdentity>> {
        match self {
            Self::Owner => Ok(None),
            Self::Proposed {
                harness: Some(_), ..
            }
            | Self::Admitted {
                harness: Some(_), ..
            } => Err(Error::Denied("journal does not support harness admission")),
            Self::Segment(_, Some(segment))
            | Self::Admitted {
                segment: Some(segment),
                ..
            } if segment.evidence.is_some() => {
                Err(Error::Denied("journal does not support shared authority"))
            }
            Self::Destination(identity)
            | Self::Segment(identity, _)
            | Self::Proposed { identity, .. }
            | Self::Admitted { identity, .. } => Ok(Some(identity)),
        }
    }
}

/// The proof belongs to this attempt only. Only Core can mark a start as
/// following a settled opening refusal; this does not grant dispatch authority.
#[derive(Clone, Debug)]
pub struct InvocationStart {
    pub(crate) exchange: Option<Box<ExchangeBinding>>,
    pub(crate) managed_admission: Option<Box<ModelInvocationAdmission>>,
    ordinal: u32,
    identity: InvocationIdentity,
    tool_declarations: Option<ToolDeclarationEvidence>,
    retry_projection: Option<[u8; 32]>,
    opening_retry: bool,
}

impl InvocationStart {
    /// Only on a managed checkpoint successor. Record immediately before
    /// InvocationStarted, in the same transaction that consumes the claim.
    pub fn managed_admission(&self) -> Option<&ModelInvocationAdmission> {
        self.managed_admission.as_deref()
    }

    pub fn exchange(&self) -> Option<&ExchangeBinding> {
        self.exchange.as_deref()
    }
    pub fn new(
        ordinal: u32,
        identity: InvocationIdentity,
        tool_declarations: Option<ToolDeclarationEvidence>,
    ) -> Result<Self> {
        if !(1..=crate::MAX_PROVIDER_ATTEMPTS_PER_TURN).contains(&ordinal) {
            return Err(Error::Denied("invalid invocation ordinal"));
        }
        if let Some(evidence) = tool_declarations {
            evidence.validate()?;
        }
        Ok(Self {
            ordinal,
            identity,
            tool_declarations,
            retry_projection: None,
            opening_retry: false,
            exchange: None,
            managed_admission: None,
        })
    }

    pub fn with_retry_projection(mut self, projection: Option<[u8; 32]>) -> Self {
        self.retry_projection = projection;
        self
    }

    pub(crate) fn after_opening_refusal(mut self, prior: &InvocationRecord) -> Result<Self> {
        if InvocationTerminal::from_record(prior)? != InvocationTerminal::NotDispatched
            || prior.ordinal.checked_add(1) != Some(self.ordinal)
            || prior.identity != self.identity
            || prior.tool_declarations != self.tool_declarations
        {
            return Err(Error::Denied("opening retry differs from settled refusal"));
        }
        self.opening_retry = true;
        Ok(self)
    }

    pub fn ordinal(&self) -> u32 {
        self.ordinal
    }
    pub fn identity(&self) -> &InvocationIdentity {
        &self.identity
    }
    pub fn tool_declarations(&self) -> Option<ToolDeclarationEvidence> {
        self.tool_declarations
    }
    pub fn is_opening_retry(&self) -> bool {
        self.opening_retry
    }
    pub fn retry_projection(&self) -> Option<[u8; 32]> {
        self.retry_projection
    }
    /// Original receipt for the owner's internal append, not a generic append input.
    pub fn into_entry(self) -> JournalEntry {
        JournalEntry::InvocationStarted {
            ordinal: self.ordinal,
            identity: self.identity,
            tool_declarations: self.tool_declarations,
        }
    }
}

/// Private source of an incorporated update, indexed in the final trace.
pub type InputUpdate = (usize, InputSource, Option<PrincipalId>);

/// Settlement is factual, not permission to retry or attach the result.
pub struct TurnSettlement<'a> {
    turn: Turn,
    failure: Option<FailureEvidence>,
    updates: &'a [InputUpdate],
}

impl From<Turn> for TurnSettlement<'_> {
    fn from(turn: Turn) -> Self {
        Self::new(turn, None, &[])
    }
}

impl<'a> TurnSettlement<'a> {
    pub fn new(turn: Turn, failure: Option<FailureEvidence>, updates: &'a [InputUpdate]) -> Self {
        Self {
            turn,
            failure,
            updates,
        }
    }

    pub fn into_parts(self) -> (Turn, Option<FailureEvidence>, &'a [InputUpdate]) {
        (self.turn, self.failure, self.updates)
    }
}

/// Only a committed intent permits entering the provider.
#[must_use]
#[derive(Debug)]
pub enum JournalAppend {
    Committed,
    /// An autonomous opening retry was refused by the owner's chat budget.
    DeferredByBudget(Error),
}

impl JournalAppend {
    pub fn require_commit(self) -> Result<()> {
        match self {
            Self::Committed => Ok(()),
            Self::DeferredByBudget(reason) => Err(reason),
        }
    }
}

/// One frozen logical attempt, borrowed only through the admission decision.
/// No provider, live dispatch permit or right to retain a second transcript.
pub struct InvocationPlan<'a> {
    pub(crate) start: InvocationStart,
    pub(crate) context: &'a crate::InvocationContext,
    pub(crate) request: &'a crate::ModelRequest<'a>,
    pub(crate) remaining: usize,
}
impl<'a> InvocationPlan<'a> {
    pub fn start(&self) -> &InvocationStart {
        &self.start
    }
    pub fn context(&self) -> &'a crate::InvocationContext {
        self.context
    }
    pub fn request(&self) -> &'a crate::ModelRequest<'a> {
        self.request
    }
    /// Initial writer allowance, not a token or serialized wire budget.
    pub fn remaining_bytes(&self) -> usize {
        self.remaining
    }
    pub fn into_start(self) -> InvocationStart {
        self.start
    }
}

/// Trusted, explicitly enrolled journal for public text requests. Compare the
/// current operation, reserve and record the original start atomically before
/// returning Committed. Never dispatch here. Withhold uncertain preparations;
/// a request-dependent owner must refuse the ordinary start path.
pub trait RequestJournal: TurnJournal {
    fn start_planned_invocation<'a>(
        &'a self,
        plan: InvocationPlan<'a>,
    ) -> JournalFuture<'a, JournalAppend>;
}

pub(crate) struct RequestBinding {
    pub journal: std::sync::Arc<dyn RequestJournal>,
    pub scope: crate::InvocationScope,
    pub owner: String,
}
impl RequestBinding {
    pub fn check(&self, context: &crate::InvocationContext) -> Result<()> {
        if context.scope.as_ref() != Some(&self.scope)
            || self.journal.owner_incarnation() != Some(&self.owner)
            || self.journal.invocation_scope()?.as_ref() != Some(&self.scope)
        {
            return Err(Error::Denied("request admission owner changed"));
        }
        Ok(())
    }
}

/// Trusted host implementation. Return errors instead of silently dropping
/// records. Dropped futures/panics leave started records for explicit recovery;
/// replaying journal data must NEVER invoke providers or tools.
pub trait TurnJournal: Send + Sync {
    /// Opt in only if each start (including start_planned_invocation) atomically
    /// consumes the exact binding, records any managed admission and reservation,
    /// and settlement invalidates open checkpoints. Never infer support.
    fn exchanges(&self) -> Option<&dyn ExchangeJournal> {
        None
    }

    /// Load the options pinned to the original Input under current Session authority.
    /// Defer the authorized read to the returned future. Represent any media as
    /// ordered parts whose text projects to `prompt`. Text-only journals skip the lookup.
    #[cfg(any(feature = "prompt-image", feature = "structured-output"))]
    fn original_turn_options<'a>(
        &'a self,
        _turn_id: u64,
        _identity: &'a InvocationIdentity,
        _prompt: &'a str,
    ) -> Option<JournalFuture<'a, crate::TurnOptions>> {
        None
    }

    /// Recheck authority before any disclosure, including to host hooks.
    fn validate_context<'a>(&'a self, check: ContextCheck<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async move { check.plain_identity().map(drop) })
    }

    /// Read ordered pending blocks and their comparison evidence under one
    /// owner gate. Repeated preparation must never consume attachments.
    fn prepare_context<'a>(
        &'a self,
        read: ContextRead<'a>,
    ) -> JournalFuture<'a, PreparedContextBlocks> {
        Box::pin(async move {
            self.validate_context(read.into()).await?;
            Ok(PreparedContextBlocks::default())
        })
    }

    /// Opt in once per Turn to opening and per-attempt request commitments.
    /// `None` at either boundary means no proof of the same request.
    fn wants_retry_projection(&self) -> bool {
        false
    }

    /// Positive immutable settlement of every native Tool in a refused
    /// round. A caller's ToolOutput alone cannot resolve a write hazard.
    fn confirm_settled_tools(&self, _turn: u64) -> JournalFuture<'_, bool> {
        Box::pin(async { Ok(false) })
    }

    /// A claimed, answer-only continuation on the original branch. Never
    /// inferred from a prompt or from the presence of a failed Turn.
    fn retry_tool_turn(&self) -> Option<u64> {
        None
    }

    /// Compare and consume in the admission transaction. Return the committed
    /// opening source, not a retry submitter's label.
    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource>;

    /// Only the exact authorized projection. Some(empty) is authoritative;
    /// None is reserved for journals without durable attribution.
    #[doc(hidden)]
    fn restore_input_sources(
        &self,
        _history: &HistoryState,
    ) -> Result<Option<crate::input_history::RestoredInputs>> {
        Ok(None)
    }

    fn requires_output_gate(&self) -> JournalFuture<'_, bool> {
        Box::pin(async { Ok(false) })
    }
    /// Incarnation of the original storage owner, if attested. A journal wrapper
    /// forwards its owner's value; this identity is not an execution grant.
    fn owner_incarnation(&self) -> Option<&str> {
        None
    }

    /// Current persisted branch identity; no credentials or mutable user defaults.
    fn invocation_scope(&self) -> Result<Option<crate::InvocationScope>> {
        Ok(None)
    }

    /// Trusted-host one-shot causal binding for the next Turn admission.
    /// Backends without typed EventInput ownership fail closed.
    fn bind_event_input(&self, _delivery_id: &str) -> Result<()> {
        Err(Error::Denied("journal does not support EventInput binding"))
    }

    /// Drop only the matching ephemeral next-Turn EventInput hint.
    fn clear_event_input(&self, _delivery_id: &str) -> Result<()> {
        Ok(())
    }

    /// Ordinary receipts only. Reject `InvocationStarted` here; it must pass
    /// through `start_invocation` and its exact budget and comparison checks.
    fn append<'a>(&'a self, turn_id: u64, entry: JournalEntry) -> JournalFuture<'a, ()>;

    fn start_invocation(
        &self,
        turn_id: u64,
        start: InvocationStart,
    ) -> JournalFuture<'_, JournalAppend>;

    /// Return the exact durably acknowledged authored intent record.
    /// Legacy journals cannot encode this evidence: never synthesize an Assistant.
    fn append_authored_tool_start<'a>(
        &'a self,
        _turn_id: u64,
        _intent: AuthoredToolIntent<'a>,
    ) -> JournalFuture<'a, ToolRecord> {
        Box::pin(async {
            Err(Error::Denied(
                "journal does not support authored Tool intents",
            ))
        })
    }

    /// Preserve paid settlement even if subsequent attachment loses authority.
    fn finish<'a>(&'a self, end: TurnSettlement<'a>) -> JournalFuture<'a, ()>;
    fn acknowledge<'a>(&'a self, note: String) -> JournalFuture<'a, ()>;
}

/// Only an active ancestry/context projection, not the complete persisted tree.
/// No provider instance, environment name, endpoint, grant or credential is restored.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryState {
    pub version: u32,
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub context_blocks: Vec<crate::ContextBlock>,
    pub next_turn_id: u64,
    pub summary: Option<String>,
    /// Last compacted attempt ID; only the active tail is in turns.
    /// A durable backend retains all original attempts in its immutable log.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub compacted_through: u64,
    /// Digest of the exact prior public evidence summarized into summary.
    /// Provenance evidence, never a restored capability/grant or instruction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_provenance_sha256: Option<String>,
    pub needs_reconciliation: bool,
}
impl Default for HistoryState {
    fn default() -> Self {
        Self {
            version: 2,
            context_blocks: Vec::new(),
            turns: Vec::new(),
            next_turn_id: 1,
            summary: None,
            compacted_through: 0,
            summary_provenance_sha256: None,
            needs_reconciliation: false,
        }
    }
}

#[cfg(test)]
mod tool_evidence_tests {
    use super::*;
    use crate::{Role, ToolOutput};
    use aw_agent_kernel::{
        capability::Effect,
        turn::{Limits, ProposedCall, TurnMachine},
    };

    fn record(id: &str) -> ToolRecord {
        ToolRecord {
            authored: None,
            call: ToolCall {
                id: id.into(),
                name: "read".into(),
                arguments: serde_json::json!({}),
            },
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            status: ToolStatus::Running,
            output: None,
        }
    }

    fn start(record: &ToolRecord) -> JournalEntry {
        JournalEntry::ToolStarted {
            record: record.clone(),
            source: Some(ToolSourceEvidence::trusted_host()),
        }
    }

    #[test]
    fn authored_intent_proves_parent_without_creating_a_provider_proposal() {
        let parent = record("parent");
        let child = record("child");
        let sibling = record("sibling");
        let source = ToolSourceEvidence::trusted_host();
        let request = AuthoredToolIntent {
            parent_call_id: &parent.call.id,
            record: &child,
            source: &source,
        };
        let mut message = Message::text(2, Role::Assistant, "");
        message.tool_calls = vec![parent.call.clone(), sibling.call.clone()];
        let mut prior = vec![JournalEntry::Assistant { message }];
        // An admitted proposal is not yet an executing parent.
        assert!(request.validate(&prior).is_err());
        validate_tool_entry(&prior, &start(&parent)).unwrap();
        prior.push(start(&parent));
        request.validate(&prior).unwrap();
        assert!(validate_tool_entry(&prior, &start(&child)).is_err());

        // The same explicit identity fits the portable sequencer without
        // changing the pending provider suffix.
        let mut machine = TurnMachine::new(1, Limits::new(1, 3).unwrap()).unwrap();
        machine.begin_model().unwrap();
        machine
            .propose_batch(
                &[
                    ProposedCall {
                        id: &parent.call.id,
                        name: &parent.call.name,
                    },
                    ProposedCall {
                        id: &sibling.call.id,
                        name: &sibling.call.name,
                    },
                ],
                true,
            )
            .unwrap();
        machine.admit_batch().unwrap();
        machine.prepare_tool(&parent.call.id, Effect::Read).unwrap();
        machine.intent_recorded().unwrap();
        machine.start_effect(true).unwrap();
        machine.prepare_authored_tool(request.proposal()).unwrap();
        assert_eq!(machine.pending_call_id(), Some("child"));
        // Pure validation is not a durable acknowledgement.
        assert!(machine.start_effect(true).is_err());

        assert!(AuthoredToolIntent {
            record: &sibling,
            ..request
        }
        .validate(&prior)
        .is_err());
        let foreign = ToolRecord {
            execution_site: "other".into(),
            ..child.clone()
        };
        assert!(AuthoredToolIntent {
            record: &foreign,
            ..request
        }
        .validate(&prior)
        .is_err());
        // One child at a time; a factual receipt restores the original parent.
        let mut sequential = prior.clone();
        let mut first = request.to_record().unwrap();
        let first_start = start(&first);
        validate_tool_entry(&sequential, &first_start).unwrap();
        sequential.push(first_start);
        let next = record("next-child");
        let next = AuthoredToolIntent {
            record: &next,
            ..request
        };
        assert!(next.validate(&sequential).is_err());
        first.status = ToolStatus::Succeeded;
        first.output = Some(ToolOutput::text("done"));
        let finished = JournalEntry::ToolFinished { record: first };
        validate_tool_entry(&sequential, &finished).unwrap();
        sequential.push(finished);
        let mut second = next.to_record().unwrap();
        let second_start = start(&second);
        validate_tool_entry(&sequential, &second_start).unwrap();
        sequential.push(second_start);
        second.status = ToolStatus::Interrupted;
        let interrupted = JournalEntry::ToolFinished { record: second };
        validate_tool_entry(&sequential, &interrupted).unwrap();
        sequential.push(interrupted);
        let third = record("third-child");
        assert!(matches!(
            (AuthoredToolIntent {
                record: &third,
                ..request
            })
            .validate(&sequential),
            Err(Error::Denied("authored parent has an interrupted child"))
        ));
        // More than one open intent is not the singleton boundary.
        validate_tool_entry(&prior, &start(&sibling)).unwrap();
        prior.push(start(&sibling));
        assert!(request.validate(&prior).is_err());
        for record in [sibling.clone(), parent.clone()] {
            let finished = JournalEntry::ToolFinished {
                record: ToolRecord {
                    status: ToolStatus::Succeeded,
                    output: Some(ToolOutput::text("done")),
                    ..record
                },
            };
            validate_tool_entry(&prior, &finished).unwrap();
            prior.push(finished);
        }
        assert!(request.validate(&prior).is_err());
    }

    #[test]
    fn original_intent_requires_unambiguous_assistant_and_no_existing_output() {
        let record = record("same-id");
        let mut message = Message::text(2, Role::User, "");
        message.tool_calls.push(record.call.clone());
        assert!(validate_tool_entry(
            &[JournalEntry::Assistant {
                message: message.clone()
            }],
            &start(&record)
        )
        .is_err());
        message.role = Role::Assistant;
        let proposal = JournalEntry::Assistant {
            message: message.clone(),
        };
        validate_tool_entry(std::slice::from_ref(&proposal), &start(&record)).unwrap();
        let prefilled = ToolRecord {
            output: Some(ToolOutput::text("not executed")),
            ..record.clone()
        };
        assert!(validate_tool_entry(std::slice::from_ref(&proposal), &start(&prefilled)).is_err());
        assert!(validate_tool_entry(
            &[proposal, JournalEntry::Assistant { message }],
            &start(&record)
        )
        .is_err());
    }
}

#[cfg(test)]
mod r10_wire_tests {
    use super::*;
    #[test]
    fn old_history_wire_omits_new_checkpoint_metadata_until_compacted() {
        let original = HistoryState::default();
        let value = serde_json::to_value(&original).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("compacted_through"));
        assert!(!object.contains_key("summary_provenance_sha256"));
        let restored: HistoryState = serde_json::from_value(value).unwrap();
        assert_eq!(restored.compacted_through, 0);
        assert!(restored.summary_provenance_sha256.is_none());
        let mut compacted = original;
        compacted.compacted_through = 12;
        compacted.summary = Some("unverified summarized history".into());
        compacted.summary_provenance_sha256 = Some("a".repeat(64));
        let value = serde_json::to_value(&compacted).unwrap();
        assert_eq!(value["compacted_through"], 12);
        let restored: HistoryState = serde_json::from_value(value).unwrap();
        assert_eq!(restored.compacted_through, 12);
        assert_eq!(restored.summary_provenance_sha256, Some("a".repeat(64)));
    }
}

#[cfg(test)]
mod context_capture_tests {
    use super::*;
    use crate::{
        AccountOwner, BillingOwner, ContextBlock, ContextBlockKind, CredentialCustody,
        HarnessExecutionPin, PendingContextCapture, PrincipalId,
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder {
        admissions: Mutex<Vec<u64>>,
        reads: Mutex<Vec<String>>,
    }

    fn block() -> ContextBlock {
        ContextBlock {
            before_turn: 0,
            node_id: "pending-original".into(),
            artifact_id: "artifact-original".into(),
            kind: ContextBlockKind::Import,
            text: "original attributed source".into(),
            sources: Vec::new(),
        }
    }

    impl TurnJournal for Recorder {
        fn prepare_context<'a>(
            &'a self,
            read: ContextRead<'a>,
        ) -> JournalFuture<'a, PreparedContextBlocks> {
            Box::pin(async move {
                let ContextRead::Segment(identity, None) = read else {
                    return Err(Error::Denied("expected segment check"));
                };
                self.reads.lock().unwrap().push(identity.account_id.clone());
                Ok(PreparedContextBlocks {
                    blocks: vec![block()],
                    capture: None,
                })
            })
        }

        fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
            Box::pin(async move {
                let (start, source) = input.into_plain()?;
                self.admissions.lock().unwrap().push(start.turn_id);
                Ok(source.into())
            })
        }

        fn start_invocation(&self, _: u64, _: InvocationStart) -> JournalFuture<'_, JournalAppend> {
            panic!("preparation must not dispatch")
        }

        fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }

        fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }

    fn start(turn_id: u64) -> TurnStart {
        let actor = PrincipalId::new("context-owner").unwrap();
        TurnStart {
            turn_id,
            prompt: "original prompt".into(),
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "original-account".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor),
                credential_custody: CredentialCustody::UserDevice("local".into()),
                credential_version: None,
                inference_executor: "local".into(),
                model: "model".into(),
                grant_revision: 1,
            },
        }
    }

    fn harness() -> HarnessExecutionPin {
        HarnessExecutionPin {
            revision: "native-r1".into(),
            digest: "a".repeat(64),
            binding_revision: 3,
        }
    }

    #[tokio::test]
    async fn uncaptured_preparation_preserves_blocks_and_scope() {
        let journal = Recorder::default();
        let identity = start(1).identity;
        let prepared = journal
            .prepare_context(ContextRead::Segment(&identity, None))
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&prepared.blocks).unwrap(),
            serde_json::to_value([block()]).unwrap()
        );
        assert!(prepared.capture.is_none());
        assert_eq!(&*journal.reads.lock().unwrap(), &["original-account"]);
    }

    #[tokio::test]
    async fn plain_journal_refuses_stronger_admission_before_recording() {
        let journal = Recorder::default();
        let owner: &dyn TurnJournal = &journal;
        let capture = PendingContextCapture::new([0; 32]);
        assert!(TurnAdmission::from(start(1))
            .with_context(None, Some(ContextProjection::default()))
            .is_err());
        for input in [
            TurnAdmission::from(start(1)).with_harness(Some(harness())),
            TurnAdmission::from(start(1)).with_retry_projection(Some([0; 32])),
            TurnAdmission::from(start(1))
                .with_context(Some(capture), None)
                .unwrap(),
            TurnAdmission::from(start(1))
                .with_context(Some(capture), Some(ContextProjection::default()))
                .unwrap(),
        ] {
            assert!(matches!(owner.begin(input).await, Err(Error::Denied(_))));
        }
        assert!(journal.admissions.lock().unwrap().is_empty());
        let source = InputSource::new(crate::input_history::Origin::Agent);
        let input = TurnAdmission::from(start(1)).with_source(source.clone());
        assert!(owner.begin(input).await.unwrap().0 == source);
        assert_eq!(&*journal.admissions.lock().unwrap(), &[1]);
    }

    #[test]
    fn opening_retry_requires_the_exact_preceding_refusal() {
        let identity = start(1).identity;
        let mut prior = InvocationRecord {
            ordinal: 1,
            identity: identity.clone(),
            tool_declarations: None,
            meta: None,
            outcome: "response_received".into(),
            usage_verified: false,
        };
        let next = || InvocationStart::new(2, identity.clone(), None).unwrap();
        assert!(!next().is_opening_retry());
        assert!(next().after_opening_refusal(&prior).is_err());
        prior.outcome = "not_dispatched".into();
        assert!(next()
            .after_opening_refusal(&prior)
            .unwrap()
            .is_opening_retry());
        prior.meta = Some(Default::default());
        assert!(next().after_opening_refusal(&prior).is_err());
        prior.meta = None;
        prior.ordinal = 2;
        assert!(next().after_opening_refusal(&prior).is_err());
        prior.ordinal = 1;
        prior.identity.grant_revision += 1;
        assert!(next().after_opening_refusal(&prior).is_err());
    }
}
