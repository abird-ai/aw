use super::{digest, CompactionPolicy, HistoryState};
use crate::{Error, Outcome, Result, TurnRecord as Turn};

/// Public attempt fields only: no journal, private continuation or uncut tail.
pub struct PrefixTurn<'a> {
    pub id: u64,
    pub outcome: Outcome,
    pub prompt: &'a str,
    pub answer: &'a str,
}

/// Borrowed from history the embedding host already authorized for this reader.
pub struct CompactionPrefix<'a> {
    turns: &'a [Turn],
    pub earlier_summary: Option<&'a str>,
    pub max_output_bytes: usize,
}

impl<'a> CompactionPrefix<'a> {
    pub fn turns(&self) -> impl ExactSizeIterator<Item = PrefixTurn<'a>> + DoubleEndedIterator {
        self.turns.iter().map(|turn| PrefixTurn {
            id: turn.id,
            outcome: turn.outcome,
            prompt: &turn.prompt,
            answer: &turn.answer,
        })
    }
}

/// Trusted synchronous projection. No Provider, Store or mutation port is passed.
pub trait Compactor: Send + Sync + 'static {
    fn project(&self, prefix: CompactionPrefix<'_>) -> Result<String>;
}

/// Read-only proposal, not a paid summary result, history change or disclosure grant.
#[derive(Debug, PartialEq, Eq)]
pub struct CompactionPreview {
    pub text: String,
    pub through_turn: u64,
    /// Digest of the canonical public evidence at this cut, not the derived text.
    pub source_sha256: String,
}

impl CompactionPolicy {
    pub(crate) fn preview(
        &self,
        history: &HistoryState,
        compactor: &(impl Compactor + ?Sized),
    ) -> Result<CompactionPreview> {
        let (cutoff, evidence) = self.materialize_prefix(history)?;
        let through_turn = history.turns[cutoff].id - 1;
        let source_sha256 = digest(evidence.as_bytes());
        drop(evidence);
        let text = compactor.project(CompactionPrefix {
            turns: &history.turns[..cutoff],
            earlier_summary: history.summary.as_deref(),
            max_output_bytes: self.max_summary_bytes,
        })?;
        if text.len() > self.max_summary_bytes {
            return Err(Error::Limit("Compactor preview exceeds output budget"));
        }
        if text.trim().is_empty() {
            return Err(Error::Protocol("empty Compactor preview"));
        }
        Ok(CompactionPreview {
            text,
            through_turn,
            source_sha256,
        })
    }
}
