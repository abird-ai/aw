# Continuing and erasing Sessions

[Shared Agent APIs](README.md#settlement-and-lifecycle) · [Work and checks](TODO.md#current-work) · [Restore hold](../restored-state-authority/TODO.md)

**SDK mechanisms implemented; production holds remain.** [Direct exchange](../../../crates/aw-agent-core/src/agent/exchange.rs)
and [enrolled erasure](../../../crates/aw-host/src/service/erasure.rs) are
opt-in Rust ports, not wire operations. Stock journals do not opt in;
SQLite v81 cannot establish an independent restore barrier. No migration,
automatic requeue, ownership transfer or restored-State activation.

## Ownership

- One durable owner per fact. A host can keep its Store and implement the
  exchange extension on its existing `TurnJournal`. It need not adopt AW
  Sessions, mirror a queue, or participate in AW erasure. Conversely, erasure
  does not require model continuation. Unsupported operations fail closed.
- Bind trusted identity outside model input. Resolve the exact tenant, store
  lineage, principal, Session, branch, owning Run, writer generation and
  operation with the original owner. Recheck access on lookup as well as
  mutation. A locator is not a grant. A fresh authorized owner after restart
  is not the original process; both identities must be accounted for.
- Keep request keys stable across lost acknowledgements. In the authenticated
  origin namespace, same key + same intent finds original custody; changing a
  target, comparison or intent conflicts. Absence is not proof of no effect.
  Generation changes fence stale commits, not completed external work.
- Erasure dominates continuation. Serialize admission, sealing, claims, child
  creation, disclosure and erasure fences at the owner. Do not hold a Store
  transaction across process, provider, filesystem or other service I/O.

## Sealed successor, not transcript replay

The only initial cut is **between** a fully receipted Tool batch and the
next model invocation of the **same open Turn**. Start with bounded text,
public history and successful read-only Tools with exact replayable results.
No arbitrary writes, unresolved approvals, revised or authored children,
private continuation, media, compaction or steering across the cut until
their custody and comparison can be proved. No recovery from a partial
parallel wave. Do not reissue even a Read.

```rust
// aw_agent_core::journal. Existing journals default to None.
// On TurnJournal:
fn exchanges(&self) -> Option<&dyn ExchangeJournal> { None }

pub trait ExchangeJournal: Send + Sync {
    fn head(&self, turn: u64) -> Result<[u8; 32]>;
    fn inspect(&self, turn: u64) -> JournalFuture<'_, ExchangeStatus>;
    fn seal<'a>(&'a self, next: Successor<'a>) -> JournalFuture<'a, ExchangeBinding>;
    fn claim<'a>(&'a self, expected: &'a ExchangeRef, operation: &'a str)
        -> JournalFuture<'a, ClaimedExchange>;
    fn revalidate(&self, binding: &ExchangeBinding) -> Result<()>;
}

pub enum ExchangeStatus {
    Unavailable,
    Sealed(ExchangeRef),
    Claimed,
    Advanced,
    Reconcile,
}

impl InvocationStart {
    pub fn exchange(&self) -> Option<&ExchangeBinding>;
}
impl ExchangeBinding {
    pub fn reference(&self) -> &ExchangeRef;
}

// Explicit owner entry for an Agent already bound to its journal.
impl Agent {
    pub async fn continue_exchange<F>(
        &mut self, expected: &ExchangeRef, operation: &str,
        selected: &ProviderSelection, cancel: CancellationToken, on_event: F,
    ) -> Result<Turn>
    where F: FnMut(&AgentEvent) -> Result<()> + Send;
}
```

- `inspect` returns a bounded, authorized comparison, not messages or a
  resume token. `ExchangeRef` identifies the exact immutable seal and head
  revision. The operation is the owner's stable **resume** intent, not a
  model request key. `head` binds the immutable original Run, receipts,
  funding, branch and deadline; it is not the replacement writer epoch.
  `revalidate` checks consumed admission before dispatch and on revalidation.
- The [journal extension](../../../crates/aw-agent-core/src/journal/exchange.rs)
  supports a scoped direct Agent, versioned trusted host Reads, a plain text
  Turn, public history, one attempt per round and zero automatic retries.
  `RoundPolicy` can narrow the offer. No Actor, resident, approval,
  delegation, Hook, context program, compaction or retry projection capture.
  Actor continuation would require the original controller writer/claim
  gate; there is no direct fallback.
- `Successor<'a>` is a borrowed view of the next `ModelRequest`, original
  scope, identity, Turn, next round/ordinal, current declaration evidence,
  completed group and remaining limits. It is **not** a `ModelCall`.
  The journal calls `next.verify(entries)?` on its own records before sealing. Use the same deterministic
  request projection as the provider. An adapter unable to compare the
  precise successor cannot opt in. Never infer equality from `model` alone.
- `ClaimedExchange` is an owned, non-clonable snapshot returned only by the
  trusted journal. `ClaimedExchange::new(binding, prefix, source, deadline,
  entries)` checks the bounded original receipts. Supply the remaining
  absolute deadline, never a new timeout. Core validates the
  shape; the journal attests durable custody. No public Agent method accepts
  this snapshot, a `Vec<Message>`, a raw kernel state or a claimed grant.
  The binding compares seal, original Run, current owner, writer epoch and
  claim generation. Keep it private to the execution path, not serializable
  through clients. Reject journal/scope replacement and stale bindings.

### What is sealed

In the existing owner's transaction, bind these facts to one prefix, not a
second history database. References to immutable records suffice while those
records remain available and authorized.

1. Original input, source, attribution, parent/child and delegation relation,
   branch head, Run, revision and authority segments. Include the exact
   system/context projection, attachment references and ordering.
2. All model admissions and terminal receipts; exact executor, payer,
   model, destination and settings. Include the original and effective
   declaration sets and component/source pins. Distinguish the verified
   request from the declaration digest. Bind byte identity through the
   actual encoder; no guessed reconstruction from normalized messages.
3. Each original Assistant proposal, ordered call IDs, names, argument
   objects, approved revisions if supported, exact intent, source revision,
   result bytes, status and release proof. For N calls require N matching
   ordered results, no gaps, duplicate, extra or clipped result. A denial,
   progress notification or child receipt cannot stand in for completion.
4. Consumed rounds and invocations, all previously used IDs, Tool and output
   budgets, physical sends including repairs and rate limits, reservations,
   external receipts, deadlines and cancellation. Bind the next frozen offer,
   next exchange and canonical request projection using only the verified
   prefix. Account for any prepared row exactly once. A correction stays on
   its exchange; only a completed group advances it.

### One drive path

1. **Live.** Append Assistant, Tool intents and receipts in normal order.
   At `ReadyModel` after the final receipt, perform the normal authority and
   offer checks. Before admitting the next invocation, call `seal` on the
   opted-in journal. Verify or reuse a successor already retained by the
   host. A lost seal acknowledgement is resolved by lookup. Do not seal a
   prefix discovered opportunistically on restart. The live owner retains
   its original claim. `seal` returns that owner's live binding, not a
   second claim. A recovered binding can come only from `claim`.
2. **Interrupted.** Pause. Require explicit host authorization to continue,
   the same current head and a revalidated caller, parent, selection, source,
   registrations, disclosures and remaining budget. `claim` atomically
   compares the seal, fences the previous writer, verifies no intervening
   successor or active effect and binds one new claim. Prove old work
   stopped or is fenced at every effect boundary. A lease timeout or worker
   replacement alone cannot do this. Do not invalidate historical evidence
   just because the old lease expired.
3. **Rehydrate.** Core checks the exact original journal and ordered trace
   using [existing receipt checks](../../../crates/aw-agent-core/src/journal.rs).
   Derive the one legal `ReadyModel` state by a bounded, pure fold under
   [TurnMachine](../../../crates/aw-agent-kernel/src/turn.rs) rules, preserving
   the Turn ID, counters, previous IDs and reconciliation obligations.
   Never invoke Tools, callbacks, approvals, hooks or providers in this fold.
   Rebuild only the current request. Require the same offer and projection;
   current policy may deny, not expand or silently substitute. No new input,
   `TurnJournal::begin`, grant, fresh Turn, synthetic assistant or budget.
4. **Consume.** The live and recovered paths join the existing
   [driver](../../../crates/aw-agent-core/src/agent/drive.rs) before the
   next invocation. Core attaches the seal and live or recovered claim to
   `InvocationStart`. `start_invocation` compares and consumes it **in the
   same transaction** as ordinal admission, request comparison and budget
   reservation. Do not convert a delegated allocation into a direct one.
   No `commit_claim()` after sending. Revalidate `ModelCall` and external
   authority and deadline at each handoff. Settle through the original journal.
5. **Failure.** A live veto before sealing settles the failed Turn. An
   uncertain seal or interrupted claim requires reconciliation; dropping a
   claim never rearms it. After a crash before
   consumption only a fenced owner proving the original claim unused can
   authorize reacquisition. After consumption inspect the exact operation;
   an unknown handoff requires reconciliation. Duplicate resume requests
   may recover status or a settled result, never a second dispatch. A stale
   resident process cannot resume from its in-memory cursor.

| Last reliable fact | Action |
| --- | --- |
| Paid group without the complete sealed successor, even with some good receipts | Hold. No partial evidence, reread or automatic reconstruction |
| Verified successor, no later work | Continue only through the explicit claim and live checks |
| Still-prepared unsent row with exact proof | Owner may reuse its bytes, ordinal and reservation, not reserve twice |
| Confirmed rejection or rate limit | Owner's existing correction/backoff rules; not a sealed Tool successor |
| Unknown payment, effect, admission or next send | Reconcile the original operation, never infer non-dispatch |
| Final result retained | Resolve the original result, do not request it again |

Keep [answer-only retry](../../../crates/aw-agent-core/src/agent/tool_checkpoint.rs),
`RetryClaim`, Queue recovery, delegated continuation reservations and this
operation distinct. None authorizes another. A controller retaining workflow
intent and physical accounting supplies those comparisons through its own
journal. It keeps its current recovery until equivalent behavior is proved.

## Restartable Session erasure

Erase **one owned tree**, not a path or a caller-supplied list of objects.
Archiving changes visibility only. Withhold the capability unless a host can
prove independent suppression across restore and control every covered
disclosure path. Never claim physical destruction of external copies.

```rust
// aw_host::service::erasure, with the service feature
impl<'a> Erasures<'a> {
    pub fn open(store: &'a dyn ErasureStore, authority: &'a dyn ErasureAuthority)
        -> Result<Self>;
    pub fn inspect<'c>(&self, ctx: impl Into<ScopedCall<'c>>, root: &str)
        -> Result<ErasureTarget>;
    pub fn begin<'c>(&self, ctx: impl Into<ScopedCall<'c>>,
        key: &OperationKey, expected: &ErasureTarget) -> Result<ErasureStatus>;
    pub fn status<'c>(&self, ctx: impl Into<ScopedCall<'c>>,
        key: &OperationKey) -> Result<ErasureStatus>;
    pub fn advance<'c>(&self, ctx: impl Into<ScopedCall<'c>>,
        key: &OperationKey, max_items: NonZeroUsize) -> Result<ErasureStatus>;
}

pub enum ErasureStatus {
    Fencing, Fenced, Cleaning, Blocked(ErasureBlock), Complete,
}
pub enum ErasureBlock {
    ActiveCustody, SharedOwnership, UnsettledEffect, SuppressionUnavailable,
    RetentionConflict, InconsistentState,
}
```

- `inspect` returns an opaque comparison for one canonical Session root,
  owner/tenant, scope, lineage and membership generation. No file paths or
  secret-bearing inventory. Only the authenticated host decides who may
  request deletion, consent, applicable retention and child ownership. A
  generic AW grant to read, archive or stop an Agent does not grant erasure.
- Check Stop and deadline after inspection, before independent preparation
  or a cleanup step. Once admitted, finish fencing or recording the bounded
  step even if the caller disconnects.
- `begin` requires a live writer fence, compares scope, records one
  irreversible intent and closes local admission atomically. Prevent new
  links or descendants racing the cut. Reject overlapping incompatible
  requests. Lookup and advancement use **operation custody** independent
  of the erased target, with fresh permission checks. An authorized
  maintenance owner can take over after a crash without reviving the
  deleted Agent or depending on its credentials.
- Use an internal Store-owned `ErasureClaim` per bounded step, bound to
  the operation, exact manifest generation and maintenance writer. Keep
  `ErasureStore::erase_session_tree(&ErasureClaim)` behind the authenticated
  service. Compare generations on every commit. Store progress and remaining
  obligations transactionally. Permit one current maintainer; cap work per
  call and persist the cursor internally. No general-purpose delete trait,
  path walker, ambient filesystem grant or permanent cleanup daemon.

### Required host boundary

The host supplies a non-rollback authority at **Store enrollment/open**, not
per delete request. The native owner port is independent of the database
backend. These are bounded owner operations, never callbacks inside a SQL
transaction. A remote implementation needs the equivalent fenced protocol.

```rust
pub trait ErasureAuthority: Send + Sync {
    fn reconcile(&self, store: StoreIdentity, after: u64) -> Result<SuppressionPage>;
    fn enroll(&self, store: StoreIdentity, high_water: u64) -> Result<()>;
    fn lookup(&self, store: StoreIdentity, origin: ErasureOrigin,
        key: &OperationKey) -> Result<Option<Barrier>>;
    fn prepare(&self, store: StoreIdentity, caller: CallContext<'_>,
        intent: &ErasureIntent) -> Result<Barrier>;
    fn confirm(&self, store: StoreIdentity, barrier: &Barrier, fence: &TreeFence)
        -> Result<()>;
}
```

- Open under quarantine. `StoreIdentity` combines stable lineage with a
  non-reusable writer generation. Replay contiguous append-only pages
  (at most 128 events each) from zero. `enroll` must atomically compare the
  final high-water and require all future barriers. A race refuses open.
  Check local rollback evidence and manifest custody in `suppress`. No
  enrollment on an already-active unprotected SQLite `Service`.
- The same `ErasureStore` owns inspection, operation authorization, atomic
  fencing, status and the bounded cleanup cursor (at most 256 items per
  `advance`). Verify the actual membership commitment, nonzero writer
  epoch and authority in the owner transactions, not just at the facade.
- `prepare` durably excludes conflicting activation and new access for the
  exact authorized target and key. It is idempotent. Compare membership
  again while installing the local fence. A race or ambiguous acknowledgement
  leaves the barrier pending for owner reconciliation, not silent rollback.
  `confirm` binds the actual fenced membership and generation. `lookup`
  recovers both pending and confirmed barriers, even without a local row.
- `reconcile` reads bounded pages at an authoritative high-water mark.
  Enumerate from the trusted baseline on restore, not a caller-supplied
  "already applied" offset. Catch up and serialize the final comparison
  with the host's existing generation/activation fence. A snapshot read
  alone cannot protect against a concurrent delete. Every enrolled opener
  and active holder must participate, including direct clients and older
  copies. If this cannot be guaranteed, refuse enrollment. A local flag in
  the image or an optional callback on one `Service` is not sufficient.
- This port records **suppression**, not customer consent, ledger retention,
  user-facing deletion policy or permission to activate. The contract is
  unavailable without a real, independent host implementation.

### Ordering and restore

1. **Fencing.** After `prepare`, the local intent blocks new reads, exports,
   replay, writes, claims, child work and continuations. Invalidate writer epochs, readers,
   caches and outstanding views. Stop or drain workers, Jobs, subscriptions
   and external owners; continue accepting narrow settlement of old work
   without disclosing content. Unknown effects, outstanding child funding or
   unproven retirement block completion. A blocked operation keeps its fences.
2. **Independent suppression.** Confirm the local fence against the pending
   barrier. Keep the tombstone keyed by stable lineage, owner, root and
   deletion generation, including covered descendant identities. On a gap
   between owners, reconcile by original key; no timeout clears suppression.
   An ordinary table in the same restorable SQLite file is insufficient.
3. **Fenced.** Report only after authoritative suppression, local and
   cross-copy fences and old-reader retirement are confirmed. This means
   inaccessible, **not** purged. Keep a restartable, owner-derived inventory
   of branches, owned children and descendants, pending and delivered inputs,
   history, context, attachments, generated outputs, Tool/Job payloads,
   provider-private material, vault references, caches and derived indexes.
   Block unresolved ownership; never follow arbitrary references into
   another tenant or assume every linked Session belongs to this tree.
4. **Cleaning.** Retire references and revoke access before reclaiming
   bytes. For shared blobs, remove only this tree's links and key access.
   Reclaim a last reference only under an exclusive generation fence against
   new links and verified object identity. Record intent before external
   cleanup and confirm its receipt after. Resolve lost acknowledgements by
   inspection; absence alone is not success. Keep minimal non-content
   operation, suppression and explicitly permitted settlement records.
   Retention incompatible with the claimed scope blocks that claim.
5. **Complete.** Require all in-scope cleanup receipts, no live references or
   pending custody and a durable suppression barrier. Keep the redacted keyed
   result and the barrier after deleting the tree. Report scope explicitly;
   logical erasure is not disk sanitization, deletion at upstream providers,
   revocation of prior exports or erasure of independent users' assets.
6. **Restore.** Before opening any restored generation for use, reconcile
   all suppression records, including newer operations absent from that
   backup, against Store, vault, indexes and descendant lineage. Missing,
   stale or inconsistent authority means quarantine. Keep erased material
   inaccessible and resume outstanding cleanup. This is a necessary check,
   **never** activation authority or a substitute for human review, clone
   fencing or external-effect reconciliation.

## Local qualification

- [Read waves](../../../crates/aw-agent-core/tests/parallel_read_waves.rs):
  live and claimed two-Read Turns, stale live owner, cancellation, lost
  admission acknowledgement, incomplete receipts and revoked Read access.
- [Erasure owners](../../../crates/aw-host/src/service/erasure/tests.rs):
  independent in-memory log and images, stale writer, lost prepare/confirm,
  active reader, interrupted cleanup, older backup, authority outage,
  shared link, owned child, settlement and redacted keyed result.
- These are protocol fixtures, not physical crash tests, disk cleanup,
  live billing, a real cross-copy fence or activation evidence.

## Qualification before lifting either hold

- Exercise one live and interrupted multi-Read group through the same driver.
  Compare original receipt order, IDs, exact successor and remaining limits.
  Cut before sealing, after claiming and around invocation admission. Race
  two owners, revoke access, cancel and lose an acknowledgement. Only the
  fully sealed, currently authorized case can advance once. Verify no Tool
  or paid send repeats.
- Exercise two tenants with a shared attachment and a child. Race reader,
  continuation and erasure, interrupt cleanup, then present an older backup
  with and without the independent barrier. Preserve the other tenant,
  settlement and quarantine; never resurrect content. Verify the original key
  remains inspectable after deletion.
- No adoption until a real owner supplies these guarantees and the change
  removes duplicate state. Keep external workflow, identity, credential,
  retention, funding, backup and restoration decisions with that owner.
