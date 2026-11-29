//! Native ordering of the original owner's captured pending context.
//!
//! Programs may permute complete blocks, never omit, duplicate or edit them.
//! They receive current authorized evidence, not an independent source-read,
//! View, history or paid-work port. Native code remains trusted; this contract
//! does not promise effect-freedom. The original Agent owns admission and limits.

use crate::{ContextBlock, Error, InvocationIdentity, Result};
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
}

/// Complete ordered attachment selection. Possession confers no authority.
/// The original owner compares its capture before applying this permutation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextProjection {
    attachment_ids: Vec<String>,
}

impl ContextProjection {
    pub fn new(attachment_ids: Vec<String>) -> Result<Self> {
        if attachment_ids.len() > 8 {
            return Err(Error::Limit("at most eight pending context attachments"));
        }
        for (index, id) in attachment_ids.iter().enumerate() {
            if id.is_empty() || id.len() > 128 {
                return Err(Error::Protocol("invalid context attachment identity"));
            }
            if attachment_ids[..index].contains(id) {
                return Err(Error::Conflict(
                    "context attachment selected more than once",
                ));
            }
        }
        Ok(Self { attachment_ids })
    }

    pub fn attachment_ids(&self) -> &[String] {
        &self.attachment_ids
    }

    /// Validate the complete set before moving any original block. Text and
    /// source evidence stay unchanged; repeated artifact IDs remain distinct.
    pub fn reorder(&self, blocks: &mut [ContextBlock]) -> Result<()> {
        if self.attachment_ids.len() != blocks.len()
            || self
                .attachment_ids
                .iter()
                .any(|id| !blocks.iter().any(|block| &block.node_id == id))
        {
            return Err(Error::Conflict(
                "context projection must select every pending attachment exactly once",
            ));
        }
        for (index, id) in self.attachment_ids.iter().enumerate() {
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

/// Fixed native Agent configuration; construction never evaluates the program.
/// The original request deadline/cancellation cover its asynchronous execution.
pub trait ContextProgram: Send + Sync {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a>;
}

pub(crate) async fn project(
    program: &dyn ContextProgram,
    input: ContextInput<'_>,
) -> Result<ContextProjection> {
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
            project(&Panics, ContextInput::new("original", &identity, &[])).await,
            Err(Error::Denied("context program panicked"))
        ));
    }

    #[tokio::test]
    async fn original_owner_and_request_control_guard_native_programs() {
        use crate::{
            Agent, AgentOptions, AuthoritySegment, CompletionFuture, DeltaSink, HistoryState,
            JournalEntry, JournalFuture, Message, PendingContextCapture, PreparedContextBlocks,
            Provider, Turn, TurnJournal, TurnStart,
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
            fn stream<'a>(
                &'a self,
                _: &'a [Message],
                _: &'a str,
                _: &'a mut DeltaSink<'_>,
            ) -> CompletionFuture<'a> {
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
            fn prepare_context_for_segment<'a>(
                &'a self,
                _: &'a InvocationIdentity,
                _: Option<&'a AuthoritySegment>,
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
            fn begin<'a>(&'a self, _: TurnStart) -> JournalFuture<'a, ()> {
                self.admissions.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(()) })
            }
            fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
                Box::pin(async { Ok(()) })
            }
            fn finish<'a>(&'a self, _: Turn) -> JournalFuture<'a, ()> {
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
