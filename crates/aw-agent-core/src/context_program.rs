//! Native selection of the original owner's captured pending context.
//!
//! Programs select exact text prefixes and explicitly discard other blocks.
//! They receive current authorized evidence, not an independent source-read,
//! View, history or paid-work port. Native code remains trusted; this contract
//! does not promise effect-freedom. The original Agent owns admission and limits.

use crate::{
    validate_evidence_ref, ContextBlock, Error, EvidenceRef, InvocationIdentity,
    NativeToolInspection, Result, ToolSelection,
};
use futures_util::FutureExt;
use std::{future::Future, panic::AssertUnwindSafe, pin::Pin};

pub type ContextFuture<'a> = Pin<Box<dyn Future<Output = Result<ContextProjection>> + Send + 'a>>;

/// Borrowed original prompt, current destination and authorized pending blocks.
/// Attachment node IDs distinguish repeated occurrences of the same artifact.
#[derive(Clone, Copy, Debug)]
pub struct ContextInput<'a> {
    prompt: &'a str,
    identity: &'a InvocationIdentity,
    blocks: &'a [ContextBlock],
    tools: Option<NativeToolInspection<'a>>,
}

impl<'a> ContextInput<'a> {
    pub(crate) fn new(
        prompt: &'a str,
        identity: &'a InvocationIdentity,
        blocks: &'a [ContextBlock],
    ) -> Self {
        Self {
            prompt,
            identity,
            blocks,
            tools: None,
        }
    }

    pub fn prompt(&self) -> &'a str {
        self.prompt
    }
    pub fn identity(&self) -> &'a InvocationIdentity {
        self.identity
    }
    pub fn blocks(&self) -> &'a [ContextBlock] {
        self.blocks
    }
    /// Scoped current Tool metadata; visible is prospective before Prompt Hooks.
    pub fn tools(&self) -> Option<NativeToolInspection<'a>> {
        self.tools
    }
}

/// An exact byte count for a nonempty UTF-8 prefix of a context block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextPrefix {
    bytes: usize,
}

impl ContextPrefix {
    /// Use an exact size. UTF-8 boundaries and content are checked against the source text.
    pub fn new(bytes: usize) -> Result<Self> {
        if bytes == 0 || bytes > crate::context::MAX_SUMMARY_OUTPUT {
            return Err(Error::Limit("context prefix size is outside block bounds"));
        }
        Ok(Self { bytes })
    }

    /// Longest nonblank prefix within the byte budget and the context-block limit.
    /// Ends on a UTF-8 character boundary and borrows the original text for validation.
    pub fn fitting(text: &str, max_bytes: usize) -> Option<Self> {
        let mut end = max_bytes
            .min(text.len())
            .min(crate::context::MAX_SUMMARY_OUTPUT);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let prefix = Self::new(end).ok()?;
        prefix.text(text).ok()?;
        Some(prefix)
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Validate the retained prefix without allocating or altering the original.
    pub fn text<'a>(&self, text: &'a str) -> Result<&'a str> {
        let prefix = text
            .get(..self.bytes)
            .ok_or(Error::Limit("context prefix is outside exact UTF-8 bounds"))?;
        if prefix.trim().is_empty() {
            return Err(Error::Limit("context prefix must contain text"));
        }
        Ok(prefix)
    }
}

/// Ordered selection and explicit disposition of the complete pending set.
/// Possession confers no authority; the original owner first compares its capture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextProjection {
    attachment_ids: Vec<String>,
    discarded_attachment_ids: Vec<String>,
    prefixes: Vec<Option<ContextPrefix>>,
}

impl ContextProjection {
    /// Order every pending attachment without implicitly discarding any.
    pub fn new(attachment_ids: Vec<String>) -> Result<Self> {
        Self::with_discarded(attachment_ids, Vec::new())
    }

    /// Every captured attachment must be selected or explicitly discarded once.
    pub fn with_discarded(
        attachment_ids: Vec<String>,
        discarded_attachment_ids: Vec<String>,
    ) -> Result<Self> {
        if attachment_ids
            .len()
            .saturating_add(discarded_attachment_ids.len())
            > 8
        {
            return Err(Error::Limit("at most eight pending context attachments"));
        }
        let ids = attachment_ids.iter().chain(&discarded_attachment_ids);
        for (index, id) in ids.clone().enumerate() {
            if id.is_empty() || id.len() > 128 {
                return Err(Error::Protocol("invalid context attachment identity"));
            }
            if ids.clone().take(index).any(|earlier| earlier == id) {
                return Err(Error::Conflict(
                    "context attachment selected or discarded more than once",
                ));
            }
        }
        Ok(Self {
            prefixes: vec![None; attachment_ids.len()],
            attachment_ids,
            discarded_attachment_ids,
        })
    }

    /// Request one exact prefix for a selected attachment occurrence.
    pub fn with_prefix(mut self, attachment_id: &str, prefix: ContextPrefix) -> Result<Self> {
        let index = self
            .attachment_ids
            .iter()
            .position(|id| id == attachment_id)
            .ok_or(Error::Conflict(
                "context prefix requires a selected attachment",
            ))?;
        if self.prefixes[index].is_some() {
            return Err(Error::Conflict(
                "context attachment prefix already selected",
            ));
        }
        self.prefixes[index] = Some(prefix);
        Ok(self)
    }

    /// Bounds align with attachment_ids; None preserves the full original text.
    pub fn prefixes(&self) -> &[Option<ContextPrefix>] {
        &self.prefixes
    }

    pub fn attachment_ids(&self) -> &[String] {
        &self.attachment_ids
    }

    pub fn discarded_attachment_ids(&self) -> &[String] {
        &self.discarded_attachment_ids
    }

    /// Complete ordering only; explicit discards require owner admission.
    pub fn reorder(&self, blocks: &mut [ContextBlock]) -> Result<()> {
        if !self.discarded_attachment_ids.is_empty() {
            return Err(Error::Conflict(
                "context projection requires explicit discard admission",
            ));
        }
        if self.prefixes.iter().any(Option::is_some) {
            return Err(Error::Conflict(
                "context projection requires prefix admission",
            ));
        }
        self.arrange(blocks)
    }

    /// Keep selected blocks in order with exact prefixes; return discarded originals.
    /// Every bound validates before any move or text change. Source evidence remains.
    pub fn apply(&self, blocks: &mut Vec<ContextBlock>) -> Result<Vec<ContextBlock>> {
        self.arrange(blocks)?;
        let discarded = blocks.split_off(self.attachment_ids.len());
        for (block, prefix) in blocks.iter_mut().zip(&self.prefixes) {
            if let Some(prefix) = prefix {
                block.text.truncate(prefix.bytes());
            }
        }
        Ok(discarded)
    }

    fn arrange(&self, blocks: &mut [ContextBlock]) -> Result<()> {
        let ids = self
            .attachment_ids
            .iter()
            .chain(&self.discarded_attachment_ids);
        if self.attachment_ids.len() + self.discarded_attachment_ids.len() != blocks.len()
            || ids
                .clone()
                .any(|id| !blocks.iter().any(|block| &block.node_id == id))
        {
            return Err(Error::Conflict(
                "context projection must select or discard every pending attachment exactly once",
            ));
        }
        for (id, prefix) in self.attachment_ids.iter().zip(&self.prefixes) {
            if let Some(prefix) = prefix {
                let block =
                    blocks
                        .iter()
                        .find(|block| &block.node_id == id)
                        .ok_or(Error::Conflict(
                            "context projection attachment identity changed",
                        ))?;
                prefix.text(&block.text)?;
            }
        }
        for (index, id) in ids.enumerate() {
            let position = blocks[index..]
                .iter()
                .position(|block| &block.node_id == id)
                .ok_or(Error::Conflict(
                    "context projection attachment identity changed",
                ))?;
            blocks.swap(index, index + position);
        }
        Ok(())
    }
}

/// Fixed native Agent configuration; construction never evaluates project.
/// The original request deadline/cancellation cover its asynchronous execution.
pub trait ContextProgram: Send + Sync {
    /// Exact host-captured disclosure scope; metadata grants no Tool execution.
    fn tool_scope(&self) -> Option<&ToolSelection> {
        None
    }
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a>;
}

/// Prefer whole pending attachments from one exact ordered evidence list (e.g.
/// a prepared plan's dependencies). A pin is a filter, never a disclosure grant.
///
/// Work backwards in the owner's capture order. By default, skip nonmatches and
/// any body that exceeds the remaining budget. [`Self::with_prefixes`] also
/// admits fitting prefixes of matching blocks. Emit retained occurrences in
/// capture order, including repeats. Admission discards the other occurrences.
/// An empty selection is valid.
///
/// The budget is for attachment bodies only. Labels, conversation, instructions
/// and the final message budget remain the original Agent's responsibility.
///
/// ```
/// # use aw_agent_core::{AgentBuilder, EvidenceRef, Result};
/// use aw_agent_core::context_program::RecentPinnedContext;
/// # fn configure(builder: AgentBuilder, reviewed_dependencies: Vec<EvidenceRef>) -> Result<AgentBuilder> {
/// let notes = RecentPinnedContext::new(reviewed_dependencies, 4096)?;
/// Ok(builder.context_program(notes))
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct RecentPinnedContext {
    sources: Vec<EvidenceRef>,
    max_text_bytes: usize,
    allow_prefixes: bool,
}

/// The pinned recipe's decision for one occurrence in the owner's capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedContextDecision {
    /// The complete UTF-8 body fits and consumes that many bytes.
    Selected,
    /// The retained prefix of this occurrence consumes its exact byte count.
    SelectedPrefix(ContextPrefix),
    /// The block's ordered evidence refs differ from the recipe's pin.
    SourceMismatch,
    /// The source matches, but the size policy admits none of this body's text.
    OverBudget { remaining_bytes: usize },
}

impl RecentPinnedContext {
    pub fn new(sources: Vec<EvidenceRef>, max_text_bytes: usize) -> Result<Self> {
        if sources.is_empty() || sources.len() > crate::context::MAX_EVIDENCE_REFS {
            return Err(Error::Limit(
                "context recipe requires a bounded evidence pin",
            ));
        }
        for source in &sources {
            validate_evidence_ref(source)?;
        }
        if !(1..=crate::limits::MAX_CONTEXT_BYTES).contains(&max_text_bytes) {
            return Err(Error::Limit("invalid pending context text budget"));
        }
        Ok(Self {
            sources,
            max_text_bytes,
            allow_prefixes: false,
        })
    }

    /// Keep a literal UTF-8 prefix when a matching body exceeds the remaining budget.
    /// Charge only the retained bytes. If no nonblank prefix fits, keep looking at older blocks.
    #[must_use]
    pub fn with_prefixes(mut self) -> Self {
        self.allow_prefixes = true;
        self
    }

    /// Project the owner's capture and observe each tentative decision, newest first.
    /// A skipped block consumes no bytes, so an older, smaller block can still fit.
    /// The returned projection preserves owner order. The observer borrows each
    /// block before projection validation; the original Agent subsequently checks
    /// the capture and authority at admission. Provider delivery is a later step.
    pub fn project_with(
        &self,
        input: ContextInput<'_>,
        mut observe: impl FnMut(&ContextBlock, PinnedContextDecision),
    ) -> Result<ContextProjection> {
        let mut remaining_bytes = self.max_text_bytes;
        let (mut selected, mut discarded) = (Vec::new(), Vec::new());
        let mut prefixes = Vec::new();
        for block in input.blocks().iter().rev() {
            let over_budget = PinnedContextDecision::OverBudget { remaining_bytes };
            let decision = if block.sources != self.sources {
                PinnedContextDecision::SourceMismatch
            } else if block.text.len() <= remaining_bytes {
                PinnedContextDecision::Selected
            } else if self.allow_prefixes {
                ContextPrefix::fitting(&block.text, remaining_bytes)
                    .map_or(over_budget, PinnedContextDecision::SelectedPrefix)
            } else {
                over_budget
            };
            observe(block, decision);
            let bytes = match decision {
                PinnedContextDecision::Selected => block.text.len(),
                PinnedContextDecision::SelectedPrefix(prefix) => {
                    prefixes.push((block.node_id.as_str(), prefix));
                    prefix.bytes()
                }
                PinnedContextDecision::OverBudget { .. }
                | PinnedContextDecision::SourceMismatch => {
                    discarded.push(block.node_id.clone());
                    continue;
                }
            };
            selected.push(block.node_id.clone());
            remaining_bytes -= bytes;
        }
        selected.reverse();
        discarded.reverse();
        let mut projection = ContextProjection::with_discarded(selected, discarded)?;
        for (id, prefix) in prefixes {
            projection = projection.with_prefix(id, prefix)?;
        }
        Ok(projection)
    }
}

impl ContextProgram for RecentPinnedContext {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move { self.project_with(input, |_, _| {}) })
    }
}

fn tool_scope(program: &dyn ContextProgram) -> Result<Option<&ToolSelection>> {
    std::panic::catch_unwind(AssertUnwindSafe(|| program.tool_scope()))
        .map_err(|_| Error::Denied("context Tool scope panicked"))
}

pub(crate) fn validate_tool_scope(
    program: &dyn ContextProgram,
    authority: &crate::tool::ToolBindingAuthority,
    registry: &crate::ToolRegistry,
) -> Result<()> {
    if let Some(scope) = tool_scope(program)? {
        scope.validate_for(authority, registry)?;
    }
    Ok(())
}

pub(crate) async fn project<'a>(
    program: &'a dyn ContextProgram,
    mut input: ContextInput<'a>,
    host: Option<crate::tool::NativeToolInspectionHost<'a>>,
) -> Result<ContextProjection> {
    input.tools = if let Some(host) = host {
        if !host.is_prompt() {
            return Err(Error::Denied(
                "context Tool inspection requires Prompt preparation",
            ));
        }
        tool_scope(program)?
            .map(|scope| host.scoped(scope))
            .transpose()?
    } else {
        None
    };
    AssertUnwindSafe(async { program.project(input).await })
        .catch_unwind()
        .await
        .unwrap_or(Err(Error::Denied("context program panicked")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccountOwner, BillingOwner, ContextBlockKind, CredentialCustody, PrincipalId};

    fn block(id: &str) -> ContextBlock {
        ContextBlock {
            before_turn: 0,
            node_id: id.into(),
            artifact_id: "same-artifact".into(),
            kind: ContextBlockKind::Import,
            text: format!("text for {id}"),
            sources: Vec::new(),
        }
    }

    #[test]
    fn complete_permutation_preserves_blocks_and_rejects_partial_mutation() {
        let mut blocks = vec![block("first"), block("second")];
        for ids in [vec!["first"], vec!["second", "unknown"]] {
            let projection =
                ContextProjection::new(ids.into_iter().map(str::to_owned).collect()).unwrap();
            assert!(projection.reorder(&mut blocks).is_err());
            assert_eq!(
                blocks
                    .iter()
                    .map(|b| b.node_id.as_str())
                    .collect::<Vec<_>>(),
                ["first", "second"]
            );
        }
        assert!(ContextProjection::new(vec!["first".into(), "first".into()]).is_err());
        assert!(ContextProjection::new((0..9).map(|n| n.to_string()).collect()).is_err());
        assert!(ContextProjection::new(vec![String::new()]).is_err());
        ContextProjection::new(vec!["second".into(), "first".into()])
            .unwrap()
            .reorder(&mut blocks)
            .unwrap();
        assert_eq!(blocks[0].node_id, "second");
        assert_eq!(blocks[0].text, "text for second");
        assert_eq!(blocks[1].node_id, "first");
        assert_eq!(blocks[1].text, "text for first");
        assert_eq!(blocks[0].artifact_id, blocks[1].artifact_id);
        ContextProjection::default().reorder(&mut []).unwrap();
    }

    #[test]
    fn explicit_partition_preserves_selected_and_discarded_blocks() {
        let mut original = vec![block("first"), block("second"), block("third")];
        original[0].sources.push(crate::EvidenceRef {
            authority: "source".into(),
            session_id: "session".into(),
            node_id: "node".into(),
            sha256: "a".repeat(64),
        });
        let before = serde_json::to_value(&original).unwrap();
        let mut blocks = original.clone();
        for projection in [
            ContextProjection::with_discarded(vec!["first".into()], vec!["second".into()]).unwrap(),
            ContextProjection::with_discarded(
                vec!["first".into(), "third".into()],
                vec!["unknown".into()],
            )
            .unwrap(),
        ] {
            assert!(projection.apply(&mut blocks).is_err());
            assert_eq!(serde_json::to_value(&blocks).unwrap(), before);
        }
        for (selected, discarded) in [
            (vec!["first".into()], vec!["first".into()]),
            (Vec::new(), vec!["first".into(), "first".into()]),
            (Vec::new(), vec![String::new()]),
            (Vec::new(), vec!["x".repeat(129)]),
            (
                (0..4).map(|n| n.to_string()).collect(),
                (4..9).map(|n| n.to_string()).collect(),
            ),
        ] {
            assert!(ContextProjection::with_discarded(selected, discarded).is_err());
        }

        let projection = ContextProjection::with_discarded(
            vec!["third".into(), "first".into()],
            vec!["second".into()],
        )
        .unwrap();
        assert_eq!(projection.attachment_ids(), ["third", "first"]);
        assert_eq!(projection.discarded_attachment_ids(), ["second"]);
        assert!(projection.reorder(&mut blocks).is_err());
        assert_eq!(serde_json::to_value(&blocks).unwrap(), before);
        let discarded = projection.apply(&mut blocks).unwrap();
        assert_eq!(
            serde_json::to_value(&blocks).unwrap(),
            serde_json::to_value([&original[2], &original[0]]).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&discarded).unwrap(),
            serde_json::to_value([&original[1]]).unwrap()
        );

        let discard_all =
            ContextProjection::with_discarded(Vec::new(), vec!["first".into(), "third".into()])
                .unwrap();
        let discarded = discard_all.apply(&mut blocks).unwrap();
        assert!(blocks.is_empty());
        assert_eq!(
            serde_json::to_value(&discarded).unwrap(),
            serde_json::to_value([&original[0], &original[2]]).unwrap()
        );
        assert!(ContextProjection::default()
            .apply(&mut blocks)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn fitting_prefix_respects_utf8_content_and_block_limits() {
        let text = " 🦀ok";
        for (budget, expected) in [
            (0, None),
            (1, None),
            (4, None),
            (5, Some(" 🦀")),
            (usize::MAX, Some(text)),
        ] {
            let retained =
                ContextPrefix::fitting(text, budget).map(|prefix| prefix.text(text).unwrap());
            assert_eq!(retained, expected);
        }

        let limit = crate::context::MAX_SUMMARY_OUTPUT;
        let text = "x".repeat(limit - 1) + "é";
        assert_eq!(
            ContextPrefix::fitting(&text, usize::MAX).unwrap().bytes(),
            limit - 1
        );
    }

    #[test]
    fn exact_prefixes_validate_before_mutation_and_retain_original_evidence() {
        let mut original = vec![block("first"), block("second"), block("omitted")];
        for block in &mut original {
            block.text = "é🦀tail".into();
        }
        original[0].sources.push(crate::EvidenceRef {
            authority: "source".into(),
            session_id: "session".into(),
            node_id: "node".into(),
            sha256: "a".repeat(64),
        });
        let partition = ContextProjection::with_discarded(
            vec!["second".into(), "first".into()],
            vec!["omitted".into()],
        )
        .unwrap();
        let short = ContextPrefix::new(2).unwrap();
        let long = ContextPrefix::new(6).unwrap();
        assert_eq!(short.text(&original[0].text).unwrap(), "é");
        assert!(ContextPrefix::new(0).is_err());
        assert!(ContextPrefix::new(crate::context::MAX_SUMMARY_OUTPUT + 1).is_err());
        for id in ["unknown", "omitted"] {
            assert!(partition.clone().with_prefix(id, short).is_err());
        }
        assert!(partition
            .clone()
            .with_prefix("first", short)
            .unwrap()
            .with_prefix("first", long)
            .is_err());

        // A valid earlier bound cannot mutate input before a later bound refuses.
        for (text, bytes) in [("é🦀tail", 3), ("é🦀tail", 25), ("  x", 2)] {
            let mut blocks = original.clone();
            blocks[0].text = text.into();
            let before = serde_json::to_value(&blocks).unwrap();
            let projection = partition
                .clone()
                .with_prefix("second", short)
                .unwrap()
                .with_prefix("first", ContextPrefix::new(bytes).unwrap())
                .unwrap();
            assert!(projection.apply(&mut blocks).is_err());
            assert_eq!(serde_json::to_value(&blocks).unwrap(), before);
        }

        let projection = partition
            .with_prefix("first", short)
            .unwrap()
            .with_prefix("second", long)
            .unwrap();
        assert_eq!(projection.prefixes(), [Some(long), Some(short)]);
        let mut blocks = original.clone();
        let discarded = projection.apply(&mut blocks).unwrap();
        let mut expected = vec![original[1].clone(), original[0].clone()];
        expected[0].text = "é🦀".into();
        expected[1].text = "é".into();
        assert_eq!(
            serde_json::to_value(&blocks).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&discarded).unwrap(),
            serde_json::to_value([&original[2]]).unwrap()
        );

        // A full-length request is valid; durable owners may canonicalize it to full.
        let full =
            ContextProjection::new(original.iter().map(|block| block.node_id.clone()).collect())
                .unwrap()
                .with_prefix("first", ContextPrefix::new(original[0].text.len()).unwrap())
                .unwrap();
        let mut blocks = original.clone();
        assert!(full.reorder(&mut blocks).is_err());
        assert_eq!(
            serde_json::to_value(&blocks).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        assert!(full.apply(&mut blocks).unwrap().is_empty());
        assert_eq!(
            serde_json::to_value(&blocks).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
    }

    #[tokio::test]
    async fn native_callback_panic_is_a_refusal() {
        struct Panics;
        impl ContextProgram for Panics {
            fn project<'a>(&'a self, _: ContextInput<'a>) -> ContextFuture<'a> {
                panic!("native fixture")
            }
        }
        let actor = PrincipalId::new("author").unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "personal".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        };
        assert!(matches!(
            project(&Panics, ContextInput::new("original", &identity, &[]), None).await,
            Err(Error::Denied("context program panicked"))
        ));
    }

    #[tokio::test]
    async fn scoped_context_recipe_keeps_original_tools_and_live_authority() {
        use crate::tool::{NativeToolDeclarations, NativeToolInspectionHost, ToolBindingAuthority};
        use crate::{
            Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolPolicy, ToolRegistry,
            ToolSpec,
        };
        use std::sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Arc,
        };

        struct ReadTool(&'static str, Arc<AtomicBool>);
        impl Tool for ReadTool {
            fn spec(&self) -> ToolSpec {
                ToolSpec {
                    name: self.0.into(),
                    description: "context guidance fixture".into(),
                    parameters: serde_json::json!({"type":"object"}),
                    effect: ToolEffect::Read,
                }
            }
            fn is_available(&self) -> bool {
                self.1.load(Ordering::SeqCst)
            }
            fn validate(&self, _: &serde_json::Value) -> Result<()> {
                Ok(())
            }
            fn execute<'a>(&'a self, _: ToolContext, _: &'a serde_json::Value) -> ToolFuture<'a> {
                Box::pin(async { Ok(ToolOutput::text("unused")) })
            }
        }
        struct Recipe {
            scope: Option<ToolSelection>,
            calls: AtomicUsize,
            available: Arc<AtomicBool>,
            revoke: bool,
            panic_scope: bool,
        }
        impl ContextProgram for Recipe {
            fn tool_scope(&self) -> Option<&ToolSelection> {
                assert!(!self.panic_scope, "scope fixture");
                self.scope.as_ref()
            }
            fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
                Box::pin(async move {
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    let Some(tools) = input.tools() else {
                        return ContextProjection::new(
                            input
                                .blocks()
                                .iter()
                                .map(|block| block.node_id.clone())
                                .collect(),
                        );
                    };
                    let names = |specs: Vec<ToolSpec>| {
                        specs.into_iter().map(|spec| spec.name).collect::<Vec<_>>()
                    };
                    assert_eq!(names(tools.registered()), ["a", "b"]);
                    assert_eq!(names(tools.callable()), ["a", "b"]);
                    if self.revoke {
                        self.available.store(false, Ordering::SeqCst);
                        tokio::task::yield_now().await;
                        assert!(tools.callable().is_empty());
                        assert!(tools.visible().is_empty());
                    }
                    let selected = names(tools.visible());
                    let discarded = input
                        .blocks()
                        .iter()
                        .filter(|block| !selected.contains(&block.node_id))
                        .map(|block| block.node_id.clone())
                        .collect();
                    let mut projection =
                        ContextProjection::with_discarded(selected.clone(), discarded)?;
                    for id in &selected {
                        projection = projection.with_prefix(id, ContextPrefix::new(7)?)?;
                    }
                    Ok(projection)
                })
            }
        }

        let actor = PrincipalId::new("author").unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "personal".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        };
        let available = Arc::new(AtomicBool::new(true));
        let mut registry = ToolRegistry::default();
        let mut policy = ToolPolicy::default();
        for name in ["a", "b", "hidden"] {
            registry
                .register(Arc::new(ReadTool(name, available.clone())))
                .unwrap();
            policy
                .permit_host(actor.clone(), name, &ToolEffect::Read)
                .unwrap();
        }
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let scope = authority.select_tools(&["a", "b"]).unwrap();
        let selected_a = authority.select_tools(&["a"]).unwrap();
        let selected_b = authority.select_tools(&["b"]).unwrap();
        let host = NativeToolInspectionHost {
            registry: &registry,
            authority: &authority,
            actor: &actor,
            policy: &policy,
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&selected_a),
                visibility: None,
            },
            gate: None,
        };
        let blocks = ["a", "b", "hidden"].map(|name| {
            let mut block = block(name);
            block.text = format!("{name} brief; detailed original guidance");
            block
        });
        let input = ContextInput::new("original", &identity, &blocks);
        let recipe = |scope, revoke, panic_scope| Recipe {
            scope,
            calls: AtomicUsize::new(0),
            available: available.clone(),
            revoke,
            panic_scope,
        };

        let plain = recipe(None, false, false);
        validate_tool_scope(&plain, &authority, &registry).unwrap();
        let unchanged = project(&plain, input, Some(host)).await.unwrap();
        assert_eq!(unchanged.attachment_ids(), ["a", "b", "hidden"]);

        let scoped = recipe(Some(scope.clone()), false, false);
        validate_tool_scope(&scoped, &authority, &registry).unwrap();
        assert_eq!(scoped.calls.load(Ordering::SeqCst), 0);
        for (selected, expected) in [(&selected_a, "a"), (&selected_b, "b")] {
            let host = NativeToolInspectionHost {
                declarations: NativeToolDeclarations::Prompt {
                    selected: Some(selected),
                    visibility: None,
                },
                ..host
            };
            let projection = project(&scoped, input, Some(host)).await.unwrap();
            let mut captured = blocks.to_vec();
            let discarded = projection.apply(&mut captured).unwrap();
            assert_eq!(projection.attachment_ids(), [expected]);
            assert_eq!(projection.discarded_attachment_ids().len(), 2);
            assert_eq!(captured.len(), 1);
            assert_eq!(captured[0].text, format!("{expected} brief"));
            assert_eq!(captured[0].artifact_id, "same-artifact");
            assert_eq!(discarded.len(), 2);
        }
        assert_eq!(scoped.calls.load(Ordering::SeqCst), 2);

        let foreign = ToolBindingAuthority::default();
        foreign.publish(&registry, &policy).unwrap();
        for denied in [
            recipe(Some(foreign.select_tools(&["a"]).unwrap()), false, false),
            recipe(Some(scope.clone()), false, true),
        ] {
            assert!(validate_tool_scope(&denied, &authority, &registry).is_err());
            assert!(project(&denied, input, Some(host)).await.is_err());
            assert_eq!(denied.calls.load(Ordering::SeqCst), 0);
        }
        let no_probe = recipe(Some(scope.clone()), false, true);
        let mut inherited = input;
        inherited.tools = Some(host.scoped(&scope).unwrap());
        assert_eq!(
            project(&no_probe, inherited, None)
                .await
                .unwrap()
                .attachment_ids(),
            ["a", "b", "hidden"],
        );
        assert_eq!(no_probe.calls.load(Ordering::SeqCst), 1);
        assert!(project(
            &scoped,
            input,
            Some(NativeToolInspectionHost {
                declarations: NativeToolDeclarations::Invocation(&[]),
                ..host
            })
        )
        .await
        .is_err());
        assert_eq!(scoped.calls.load(Ordering::SeqCst), 2);

        let revoked = recipe(Some(scope), true, false);
        let projection = project(&revoked, input, Some(host)).await.unwrap();
        assert!(projection.attachment_ids().is_empty());
        assert_eq!(projection.discarded_attachment_ids(), ["a", "b", "hidden"]);
        assert_eq!(revoked.calls.load(Ordering::SeqCst), 1);
        assert!(blocks
            .iter()
            .all(|block| block.text.ends_with("detailed original guidance")));
    }

    #[tokio::test]
    async fn original_owner_and_request_control_guard_native_programs() {
        use crate::{
            AdmittedInputSource, Agent, AgentOptions, ContextRead, HistoryState, InvocationStart,
            JournalAppend, JournalEntry, JournalFuture, ModelCall, ModelFuture, ModelOutput,
            PendingContextCapture, PreparedContextBlocks, Provider, TurnAdmission, TurnJournal,
            TurnSettlement,
        };
        use std::{
            future::pending,
            sync::{
                atomic::{AtomicUsize, Ordering},
                Arc,
            },
            time::Duration,
        };
        use tokio::sync::Notify;

        struct UnusedProvider(Arc<AtomicUsize>);
        impl Provider for UnusedProvider {
            fn invoke<'a>(
                &'a self,
                _: ModelCall<'a>,
                _: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Err(Error::Denied("unexpected provider entry")) })
            }
        }
        struct Journal {
            captured: bool,
            invalid: bool,
            admissions: Arc<AtomicUsize>,
        }
        impl TurnJournal for Journal {
            fn prepare_context<'a>(
                &'a self,
                _: ContextRead<'a>,
            ) -> JournalFuture<'a, PreparedContextBlocks> {
                Box::pin(async move {
                    let blocks = if self.invalid {
                        let mut invalid = block("invalid");
                        invalid.before_turn = 1;
                        vec![invalid]
                    } else {
                        Vec::new()
                    };
                    Ok(PreparedContextBlocks {
                        blocks,
                        capture: self.captured.then(|| PendingContextCapture::new([1; 32])),
                    })
                })
            }
            fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
                Box::pin(async move {
                    let (_, source) = input.into_plain()?;
                    self.admissions.fetch_add(1, Ordering::SeqCst);
                    Ok(source.into())
                })
            }
            fn start_invocation(
                &self,
                _: u64,
                _: InvocationStart,
            ) -> JournalFuture<'_, JournalAppend> {
                panic!("unexpected Turn invocation")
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
        struct Dropped(Arc<AtomicUsize>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        struct Program {
            wait: bool,
            calls: Arc<AtomicUsize>,
            dropped: Arc<AtomicUsize>,
            entered: Arc<Notify>,
        }
        impl ContextProgram for Program {
            fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
                Box::pin(async move {
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(input.prompt(), "original");
                    assert_eq!(input.identity().account_id, "personal");
                    assert!(input.blocks().is_empty());
                    assert!(input.tools().is_none());
                    if self.wait {
                        let _dropped = Dropped(self.dropped.clone());
                        self.entered.notify_one();
                        pending::<()>().await;
                    }
                    Ok(ContextProjection::default())
                })
            }
        }
        // Missing capture and invalid original blocks never reach the program.
        // Unsupported admission, timeout and cancellation never reach begin/provider.
        for case in 0..5 {
            let calls = Arc::new(AtomicUsize::new(0));
            let dropped = Arc::new(AtomicUsize::new(0));
            let admissions = Arc::new(AtomicUsize::new(0));
            let provider_calls = Arc::new(AtomicUsize::new(0));
            let entered = Arc::new(Notify::new());
            let mut options = AgentOptions::new("personal", "model");
            options.request_timeout = Duration::from_millis(30);
            let mut agent =
                Agent::builder(Arc::new(UnusedProvider(provider_calls.clone())), options)
                    .context_program(Program {
                        wait: case >= 3,
                        calls: calls.clone(),
                        dropped: dropped.clone(),
                        entered: entered.clone(),
                    })
                    .build()
                    .unwrap();
            agent
                .load_history(
                    HistoryState::default(),
                    Some(Arc::new(Journal {
                        captured: case != 0,
                        invalid: case == 1,
                        admissions: admissions.clone(),
                    })),
                )
                .unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            let result = if case == 4 {
                agent
                    .prompt("original", async { entered.notified().await }, |_| Ok(()))
                    .await
            } else {
                agent.prompt("original", pending::<()>(), |_| Ok(())).await
            };
            match case {
                0 => assert!(matches!(
                    result,
                    Err(Error::Denied(
                        "context program requires captured owner context"
                    ))
                )),
                1 => assert!(matches!(result, Err(Error::Limit(_)))),
                2 => assert!(matches!(
                    result,
                    Err(Error::Denied(
                        "journal does not support context projection admission"
                    ))
                )),
                3 => assert!(matches!(result, Err(Error::Timeout))),
                4 => assert!(matches!(result, Err(Error::Cancelled))),
                _ => unreachable!(),
            }
            assert_eq!(calls.load(Ordering::SeqCst), usize::from(case >= 2));
            assert_eq!(dropped.load(Ordering::SeqCst), usize::from(case >= 3));
            assert_eq!(admissions.load(Ordering::SeqCst), 0);
            assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
            assert!(agent.history_state().turns.is_empty());
        }
    }
}
