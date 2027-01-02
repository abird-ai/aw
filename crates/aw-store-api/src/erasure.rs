//! Logical Session-tree erasure for independently fenced owners.
//!
//! This is not a facet on an arbitrary open SQLite Store. Obtain the port
//! while opening the owner *under quarantine*. Every copy, including active
//! readers, exports, child creation and exchange admission, must participate
//! in the same suppression authority. Enrollment is not activation.
use aw_agent_core::{Error, Result};
pub use aw_control::OperationKey;
use std::num::{NonZeroU64, NonZeroUsize};

/// Host-authenticated scope, never a wire claim. The Store authorizes each target.
#[derive(Clone, Copy)]
pub struct Maintenance<'a> {
    pub principal: &'a aw_agent_core::PrincipalId,
    pub agent: &'a str,
    pub project: &'a str,
    pub state_writer_epoch: Option<u64>,
}

/// Admit once. Recheck Stop/deadline before disclosure and irreversible cuts;
/// never interpret a late cancellation as rollback of an entered mutation.
pub trait ErasureRequest {
    fn admit(&self) -> Result<Maintenance<'_>>;
    fn check(&self) -> Result<()>;
}
impl ErasureRequest for &Maintenance<'_> {
    fn admit(&self) -> Result<Maintenance<'_>> {
        Ok(**self)
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
}

const INCONSISTENT: Error = Error::Denied("inconsistent Session erasure custody");
pub const MAX_PAGE: usize = 128;
pub const MAX_STEP: usize = 256;

/// Opaque stable owner namespace, including tenant and authenticated origin.
/// Authorized maintenance can recover this namespace without the erased Agent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ErasureOrigin(pub [u8; 32]);

/// A durable lineage survives backup; the writer generation must not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StoreIdentity {
    pub lineage: [u8; 32],
    pub generation: NonZeroU64,
}

/// The owning Store supplies a canonical root and a non-content commitment
/// to all branches and owned descendants at this exact generation.
#[derive(Clone, PartialEq, Eq)]
pub struct TreeFence {
    pub root: String,
    pub generation: NonZeroU64,
    pub membership: [u8; 32],
}

#[derive(Clone, PartialEq, Eq)]
pub struct ErasureTarget {
    lineage: [u8; 32],
    origin: ErasureOrigin,
    tree: TreeFence,
}
impl ErasureTarget {
    pub fn lineage(&self) -> [u8; 32] {
        self.lineage
    }
    pub fn origin(&self) -> ErasureOrigin {
        self.origin
    }
    pub fn tree(&self) -> &TreeFence {
        &self.tree
    }
    /// Reconstruct owner evidence from authoritative records. This never
    /// authorizes a change: begin compares it to an independently read tree.
    pub fn new(lineage: [u8; 32], origin: ErasureOrigin, tree: TreeFence) -> Result<Self> {
        if lineage == [0; 32] || origin.0 == [0; 32] || tree.membership == [0; 32] {
            return Err(INCONSISTENT);
        }
        check_root(&tree.root)?;
        Ok(Self {
            lineage,
            origin,
            tree,
        })
    }
}

fn check_root(root: &str) -> Result<()> {
    if root.is_empty()
        || root.len() > 256
        || root == "."
        || root == ".."
        || root
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
    {
        return Err(Error::Denied("expected canonical Session identity"));
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
pub struct ErasureIntent {
    pub target: ErasureTarget,
    pub key: OperationKey,
}

/// The original non-reusable deletion generation, *not* the current writer.
#[derive(Clone, PartialEq, Eq)]
pub struct Barrier {
    pub intent: ErasureIntent,
    pub generation: NonZeroU64,
    pub confirmed: bool,
}

/// Append-only suppression events, including pending preparations. Each event
/// consumes one position. A confirmation never replaces or hides a preparation.
pub struct SuppressionPage {
    pub after: u64,
    pub high_water: u64,
    pub records: Vec<Barrier>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureStatus {
    Fencing,
    Fenced,
    Cleaning,
    Blocked(ErasureBlock),
    Complete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureBlock {
    ActiveCustody,
    SharedOwnership,
    UnsettledEffect,
    SuppressionUnavailable,
    RetentionConflict,
    InconsistentState,
}

/// Non-rollback host service. All operations validate the Store generation.
/// Missing enrollment or lost log continuity is an error, not an empty log.
/// prepare excludes overlapping work and disclosures across all copies before
/// returning. Operations compare the full intent and are idempotent by key.
pub trait ErasureAuthority: Send + Sync {
    fn reconcile(&self, store: StoreIdentity, after: u64) -> Result<SuppressionPage>;
    /// Compare the current high-water atomically with enrolling this generation
    /// in all future barriers. An older or concurrently replaced copy must fail.
    fn enroll(&self, store: StoreIdentity, high_water: u64) -> Result<()>;
    fn lookup(
        &self,
        store: StoreIdentity,
        origin: ErasureOrigin,
        key: &OperationKey,
    ) -> Result<Option<Barrier>>;
    /// Recheck current writer and target authority at the irreversible cut.
    fn prepare(
        &self,
        store: StoreIdentity,
        caller: Maintenance<'_>,
        intent: &ErasureIntent,
    ) -> Result<Barrier>;
    /// Check the actual local fence and cross-copy retirement. An ambiguous
    /// result stays suppressed. Lookup must recover the actual committed state.
    fn confirm(&self, store: StoreIdentity, barrier: &Barrier, fence: &TreeFence) -> Result<()>;
}

/// A short-lived maintenance handoff, never a path or a transfer of ownership.
/// Revalidate all fields in the same transaction as the bounded cursor advance.
pub struct ErasureClaim<'a> {
    store: StoreIdentity,
    caller: Maintenance<'a>,
    writer: NonZeroU64,
    barrier: &'a Barrier,
    limit: NonZeroUsize,
}
impl ErasureClaim<'_> {
    pub fn store(&self) -> StoreIdentity {
        self.store
    }
    pub fn caller(&self) -> Maintenance<'_> {
        self.caller
    }
    pub fn writer(&self) -> NonZeroU64 {
        self.writer
    }
    pub fn barrier(&self) -> &Barrier {
        self.barrier
    }
    pub fn limit(&self) -> NonZeroUsize {
        self.limit
    }
}

/// Native owner transactions. Never retain a lock across authority calls.
/// Each port rechecks authorization, writer (for changes), lineage and
/// operation identity, including after deletion. No automatic release.
pub trait ErasureStore: Send + Sync {
    fn identity(&self) -> Result<StoreIdentity>;
    /// Apply pending and confirmed lineage suppression to Store, vault,
    /// descendants and indexes before any opening. Idempotent on restart.
    fn suppress(&self, store: StoreIdentity, page: &SuppressionPage) -> Result<()>;
    /// Authorize this caller for erasure, independently of read/archive grants.
    /// For keyed lookups authorize the original operation's namespace.
    fn authorize(
        &self,
        caller: Maintenance<'_>,
        key: Option<&OperationKey>,
    ) -> Result<ErasureOrigin>;
    fn inspect(&self, caller: Maintenance<'_>, root: &str) -> Result<TreeFence>;
    /// Atomically compare membership, persist intent, block all access and
    /// pin the actual manifest. Recover the same fence on duplicate delivery.
    fn fence(
        &self,
        store: StoreIdentity,
        caller: Maintenance<'_>,
        barrier: &Barrier,
    ) -> Result<TreeFence>;
    /// No row after prepare means Fencing. Require actual reader retirement
    /// before Fenced. Preserve blockers and minimal keyed receipts indefinitely.
    fn status(
        &self,
        store: StoreIdentity,
        caller: Maintenance<'_>,
        barrier: &Barrier,
    ) -> Result<ErasureStatus>;
    /// Exclusive bounded progress. Charge every visited item. Unlink only
    /// owned references; require last-link proof before reclaiming a blob.
    /// Keep outstanding obligations and external intent/receipt custody.
    /// Complete only after all receipts, reference and retirement checks.
    fn erase_session_tree(&self, claim: &ErasureClaim<'_>) -> Result<ErasureStatus>;
}

pub struct Erasures<'a> {
    store: &'a dyn ErasureStore,
    authority: &'a dyn ErasureAuthority,
    identity: StoreIdentity,
}

impl<'a> Erasures<'a> {
    /// Replay from the trusted baseline, not a position in the restored image.
    /// A raced high-water fails closed; reopen under quarantine and catch up.
    pub fn open(store: &'a dyn ErasureStore, authority: &'a dyn ErasureAuthority) -> Result<Self> {
        let identity = store.identity()?;
        if identity.lineage == [0; 32] {
            return Err(INCONSISTENT);
        }
        let mut after = 0;
        let mut high_water = None;
        loop {
            let page = authority.reconcile(identity, after)?;
            let next = after
                .checked_add(page.records.len() as u64)
                .ok_or(INCONSISTENT)?;
            if page.after != after
                || page.records.len() > MAX_PAGE
                || next > page.high_water
                || *high_water.get_or_insert(page.high_water) != page.high_water
                || (page.records.is_empty() && next != page.high_water)
                || page
                    .records
                    .iter()
                    .any(|b| b.intent.target.lineage != identity.lineage)
            {
                return Err(INCONSISTENT);
            }
            store.suppress(identity, &page)?;
            after = next;
            if after == page.high_water {
                break;
            }
        }
        if identity != store.identity()? {
            return Err(INCONSISTENT);
        }
        authority.enroll(identity, after)?;
        Ok(Self {
            store,
            authority,
            identity,
        })
    }

    fn scope(&self, caller: Maintenance<'_>, key: Option<&OperationKey>) -> Result<ErasureOrigin> {
        if self.store.identity()? != self.identity {
            return Err(INCONSISTENT);
        }
        self.store.authorize(caller, key)
    }

    fn target(
        &self,
        caller: Maintenance<'_>,
        origin: ErasureOrigin,
        root: &str,
    ) -> Result<ErasureTarget> {
        check_root(root)?;
        let tree = self.store.inspect(caller, root)?;
        if tree.root != root {
            return Err(INCONSISTENT);
        }
        ErasureTarget::new(self.identity.lineage, origin, tree)
    }

    pub fn inspect(&self, ctx: impl ErasureRequest, root: &str) -> Result<ErasureTarget> {
        let caller = ctx.admit()?;
        let target = self.target(caller, self.scope(caller, None)?, root)?;
        ctx.check()?;
        Ok(target)
    }

    fn lookup(&self, origin: ErasureOrigin, key: &OperationKey) -> Result<Option<Barrier>> {
        let found = self.authority.lookup(self.identity, origin, key)?;
        if let Some(b) = &found {
            let target = &b.intent.target;
            if target.lineage != self.identity.lineage
                || target.origin != origin
                || &b.intent.key != key
            {
                return Err(INCONSISTENT);
            }
        }
        Ok(found)
    }

    fn progress(&self, caller: Maintenance<'_>, barrier: &Barrier) -> Result<ErasureStatus> {
        let status = self.store.status(self.identity, caller, barrier)?;
        if !barrier.confirmed
            && !matches!(status, ErasureStatus::Fencing | ErasureStatus::Blocked(_))
        {
            return Err(INCONSISTENT);
        }
        Ok(status)
    }

    pub fn status(&self, ctx: impl ErasureRequest, key: &OperationKey) -> Result<ErasureStatus> {
        let caller = ctx.admit()?;
        let origin = self.scope(caller, Some(key))?;
        let barrier = self.lookup(origin, key)?.ok_or(INCONSISTENT)?;
        let status = self.progress(caller, &barrier)?;
        ctx.check()?;
        Ok(status)
    }

    fn confirm(&self, caller: Maintenance<'_>, mut barrier: Barrier) -> Result<ErasureStatus> {
        let fence = self.store.fence(self.identity, caller, &barrier)?;
        if fence != barrier.intent.target.tree {
            return Err(INCONSISTENT);
        }
        if !barrier.confirmed {
            self.authority.confirm(self.identity, &barrier, &fence)?;
            barrier.confirmed = true;
        }
        self.progress(caller, &barrier)
    }

    pub fn begin(
        &self,
        ctx: impl ErasureRequest,
        key: &OperationKey,
        expected: &ErasureTarget,
    ) -> Result<ErasureStatus> {
        let caller = ctx.admit()?;
        writer(caller)?;
        let origin = self.scope(caller, Some(key))?;
        if expected.lineage != self.identity.lineage || expected.origin != origin {
            return Err(INCONSISTENT);
        }
        let intent = ErasureIntent {
            target: expected.clone(),
            key: key.clone(),
        };
        let barrier = match self.lookup(origin, key)? {
            Some(existing) => existing,
            None => {
                if &self.target(caller, origin, &expected.tree.root)? != expected {
                    return Err(INCONSISTENT);
                }
                // Inspection may block. Check Stop at the irreversible cut,
                // then finish fencing even if the caller loses the reply.
                ctx.check()?;
                self.authority.prepare(self.identity, caller, &intent)?
            }
        };
        if barrier.intent != intent {
            return Err(Error::Conflict("erasure key already bound"));
        }
        self.confirm(caller, barrier)
    }

    pub fn advance(
        &self,
        ctx: impl ErasureRequest,
        key: &OperationKey,
        max_items: NonZeroUsize,
    ) -> Result<ErasureStatus> {
        if max_items.get() > MAX_STEP {
            return Err(Error::Limit("erasure step too large"));
        }
        let caller = ctx.admit()?;
        let writer = writer(caller)?;
        let origin = self.scope(caller, Some(key))?;
        let barrier = self.lookup(origin, key)?.ok_or(INCONSISTENT)?;
        if !barrier.confirmed {
            return self.confirm(caller, barrier);
        }
        let status = self.progress(caller, &barrier)?;
        if !matches!(status, ErasureStatus::Fenced | ErasureStatus::Cleaning) {
            return Ok(status);
        }
        ctx.check()?;
        self.store.erase_session_tree(&ErasureClaim {
            store: self.identity,
            caller,
            writer,
            barrier: &barrier,
            limit: max_items,
        })
    }
}

fn writer(caller: Maintenance<'_>) -> Result<NonZeroU64> {
    caller
        .state_writer_epoch
        .and_then(NonZeroU64::new)
        .ok_or(Error::Denied("erasure requires a maintenance writer"))
}

#[cfg(test)]
mod tests;
