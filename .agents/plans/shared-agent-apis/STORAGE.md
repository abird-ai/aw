# Composable Agent storage

[Plan](README.md) · [Managed Sessions](SESSIONS.md) · [Durable Inputs](INPUTS.md) · [Work](TODO.md#composable-storage) · [Acceptance](TODO.md#storage-checks)

For the implemented backend profiles and gates see the
[SDK](../../docs/SDK.md#choose-a-session-store) and [rollout status](TODO.md#composable-storage).

**Design target.** Make SQLite, PostgreSQL and JSONL
first-class AW storage backends. Include all three in the standard distribution.
Keep SQLite the local default. A normal local prompt must never need a database
server.

**Adopting AW's execution semantics should not require adopting AW's persistence
implementation, and adopting AW's persistence implementation should not require
surrendering application transaction ownership.**

Three equally legitimate ways to consume AW:

1. **Use AW's Store entirely.** AW manages persistence.
2. **Embed AW's Store in an application database.** AW manages its own records
   within application-owned transactions.
3. **Bring your own Store.** Reuse AW's execution and persistence semantics without
   adopting its schema.

All three should feel like native ways to use the SDK.

| Start here if… | Reuse | Application keeps |
| --- | --- | --- |
| No existing persistence to integrate | Standalone AW Store, journal and schema | Access policy and product decisions |
| Existing SQL workflow needs atomic AW records | Same native transaction, AW operations and owned tables | Pool or connection, commit, business tables and migration window |
| Application tables already represent the facts | Core journal and shared validation and transitions | Original operation, physical schema, commit and recovery policy |

Choose per **fact**, not per product. One application might use AW branch storage
and its own accounting. Never install two owners for the same invocation.

Follow [one conversation](README.md#ask-show-interrupt-return) through the
[execution API](SESSIONS.md#start-with-the-caller), [Durable Inputs](INPUTS.md),
[live capture](REALTIME.md#from-live-to-durable), [hook decisions](HOOKS.md#recovery-and-replay)
and [specialist calls](COMPOSITION.md#one-call-from-proposal-to-result).
All six designs keep one authoritative journal per execution.

All examples are design sketches unless explicitly identified as current. Alternatives are independent; `...` elides parameters. Names,
driver types and Rust signatures are not a compatibility promise.

- [Caller experience](#start-with-the-caller) · [Shared transitions](#share-operations-not-sql) · [Application transactions](#application-owned-transactions)
- [Crates](#crate-boundaries) · [Capabilities](#capabilities) · [Backend profiles](#backend-profiles) · [Async and writer fencing](#asynchronous-storage)
- [Abird Platform](#abird-platform) · [Distribution](#support-all-three-by-default)
  · [Rollout](#rollout)

## Where we stand today

See [current SDK bindings](../../docs/SDK.md#choose-a-session-store) and
[qualification](TODO.md#storage-checks). Local changes extract SQLite,
share checked transitions and expose plain PostgreSQL Sessions, idle-head
forks and native SQL admission on application-owned projections. PostgreSQL
also supports borrowed creation and read-only inspection of a blocked
head, without adopting the claim. A fenced workflow link records local
intent, not live Queue publication. The comparison below describes the
**pre-extraction** source, not current feature availability.

Baseline: AW `6af45d4c`. See the [database design](../../docs/DATABASE-ARCHITECTURE.md), [current State](../../docs/STATE.md)
and [lifecycle holds](CONTINUITY.md).

| Component | At `6af45d4c` | Assessment |
| --- | --- | --- |
| `aw-agent-core` | Backend-independent journal contracts | Good foundation |
| `aw-store-api` | Backend-neutral Session operations and capabilities | Useful, but insufficient |
| `aw-session` | Backend-independent Session access and coordinator binding | Good direction; currently thin |
| `aw-store` | Concrete SQLite implementation | SQL and domain decisions interleaved |
| `aw-store-jsonl` | Independent append-only backend | Good lightweight implementation |
| PostgreSQL | `StoreKind::Postgres` exists | No implementation |
| `aw-host` | Rich services depend directly on SQLite's `SessionStore` | Major portability obstacle |

The existing
[`aw-store-api`](https://github.com/abird-ai/aw/blob/6af45d4c3ac5097f8ffbdeed80876680c58a14b0/crates/aw-store-api/src/lib.rs)
already defines:

```rust
StoreBackend
SessionBackend
SessionCursor
StoreCapabilities
StoreDescriptor
```

And even:

```rust
pub enum StoreKind {
    Memory,
    Jsonl,
    Sqlite,
    Postgres,
    LevelDb,
}
```

But this abstraction is primarily at the Session access layer.

The [SQLite schema](../../../crates/aw-store-sqlite/schema.sql) has **199 table
declarations** at this baseline. It covers considerably more than Sessions:

- Conversations, branches and immutable history.
- Invocation admission and effect receipts.
- Agent coordination and queues.
- Context and compaction.
- Permissions and identity.
- Budgeting and delegation.
- Credential references and custody boundaries, not a general-purpose secret vault.
- Jobs and execution ownership.
- Events and subscriptions.
- Backup, restoration and recovery.
- Collaboration and distributed resources.

Much of that code operates directly through `rusqlite::Connection` and SQLite
transactions. [Host Service](../../../crates/aw-host/src/service.rs) takes a
concrete `SessionStore`. In the [feature graph](../../../Cargo.toml), `durable`
selects SQLite; multiple Host features also depend on that implementation.
[SQLite](../../../crates/aw-store-sqlite/src/lib.rs) and
[JSONL](../../../crates/aw-store-jsonl/src/lib.rs) already implement the common
interface. [aw-session](../../../crates/aw-session/src/lib.rs) leaves membership,
history and writer claims with the actual backend.

**We cannot simply implement `SessionBackend` for PostgreSQL and claim that AW
supports PostgreSQL comprehensively.**

That would produce a working Session backend, but not a PostgreSQL-backed equivalent
of the full runtime.

## Start with the caller

Before thinking about crates or SQL engines, start with what consumers should write.
Here `access` is supplied by the authenticated owner. It scopes the service; it does
not freeze grants for the life of a handle.

### Standalone SQLite

```rust
use aw_store::Sqlite;

let store = Sqlite::open("./state").await?;

let session = store
    .sessions(&access)
    .create("Repository review", binding)
    .await?;
```

### Lightweight JSONL

```rust
use aw_store::Jsonl;

let store = Jsonl::open("./sessions").await?;

let session = store
    .sessions(&access)
    .create("Repository review", binding)
    .await?;
```

### Standalone PostgreSQL

```rust
use aw_store::Postgres;

let store = Postgres::connect(config).await?;

let session = store
    .sessions(&access)
    .create("Repository review", binding)
    .await?;
```

### Application-owned PostgreSQL

```rust
let store = Postgres::from_pool(pool.clone())
    .schema("aw")
    .open()
    .await?;
```

No requirement to launch another database, establish a separate connection pool or
run an AW persistence service.

### Bringing it together with the redesigned Session API

```rust
let branch = store
    .sessions(&access)
    .open(&session_id, &branch_id)
    .await?;

let mut session = controller.attach(
    agent,
    branch.journal(),
    verify_input,
)?;

let turn = session
    .turn(&selection)
    .cancel_on(&stop)
    .run_next()
    .await?;
```

The Agent doesn't know whether its history is persisted in SQLite, JSONL, PostgreSQL
or an application-specific database.

The stored Session and its branch are durable data. The managed `Session` is an
exclusive, live execution binding, not a second persistent record.
`branch.journal()` is the same owner's entry point. It does not silently opt into
request disclosure or recovery. An application using its own tables passes its own
journal to `attach` instead. Nothing in the simple `agent.prompt(...)` path requires
a Store.

## Separate persistence semantics from persistence mechanics

Currently, a significant amount of AW's persistence logic lives inside SQLite
implementation code.

Ideally:

```text
What must be true?
    ↓
AW's shared domain logic

How is it committed atomically?
    ↓
Backend implementation
```

For example, admitting a model invocation requires:

- The original execution owner.
- The correct writer generation.
- An active Run.
- A valid invocation ordinal.
- The expected provider and declaration evidence.
- A sufficient remaining allowance.
- No conflicting receipt.
- No unresolved previous effect.

These are **AW execution semantics**, not SQLite semantics. Implement them once.

The backend-specific parts are:

- How facts are loaded.
- How concurrent changes are excluded.
- How uniqueness is enforced.
- How writes are committed.
- How an uncertain commit is reconciled.

Those genuinely differ across engines.

### Target architecture

```text
                       aw-agent-core
                Agent · Turn · Execution
                         │
                         │ Journal
                         ▼
                   Shared semantics
            Validation · State transitions
           Receipts · Recovery · Checkpoints
                         │
            ┌────────────┼────────────┐
            │            │            │
          SQLite       Postgres      JSONL
            │            │            │
        Embedded       Server      Portable
```

And separately:

```text
                   Shared semantics
                         │
                         ▼
                 Application adapter
                         │
                         ▼
                  Application Store
```

The last path is especially important for Platform.

It permits **reuse without ownership transfer**.

## Share operations, not SQL

Don't abstract SQL — abstract operations. **Rejected** universal database API:

```rust
trait Database {
    fn query(...);
    fn execute(...);
    fn begin_transaction(...);
    fn commit(...);
}
```

Don't make all three stores implement a generic key-value database either.

That tends to produce the worst of every backend:

- SQLite loses its simple embedded execution.
- PostgreSQL loses its native concurrency and query capabilities.
- JSONL has to emulate relational transactions.
- Consumers inherit infrastructure abstractions rather than useful application
  semantics.

Instead, share operations with clear domain meaning.

```rust
sessions.create(...)
sessions.open(...)
sessions.fork(...)

journal.begin(...)
journal.record(...)
journal.admit(...)
journal.finish(...)

checkpoints.claim(...)
erasures.begin(...)
erasures.advance(...)
```

Let the implementation choose how to perform each operation safely.

### Extract pure, composable transitions

For example:

```rust
let admission = invocation.admit(&current, &limits)?;
```

Or:

```rust
let completion = group.complete(&receipts)?;
```

Or:

```rust
let transition = branch.advance(expected, next)?;
```

These should operate on borrowed facts and return checked values or narrowly scoped
changes.

The caller must obtain those facts and apply the transition under the appropriate
transaction, lock or compare-and-swap. A validated value is not a transferable
authorization.

Both [SQLite](../../../crates/aw-store-sqlite/src/journal.rs) and
[JSONL](../../../crates/aw-store-jsonl/src/lib.rs) reuse Core functions such as
`validate_tool_entry` and `project_run_receipts`. Extend that pattern. Keep one
validation implementation whether the caller uses a native AW backend or its own
tables.

These are semantic operations, not a new layer of public wrappers. In particular,
`checkpoints.claim` is an owner operation behind [explicit resume](SESSIONS.md#checkpoint-completed-work-not-a-future-send), not another way to
drive an Agent. `journal.admit` covers the existing planned-invocation boundary. Do
not issue a generic append alongside a typed start.

## Application-owned transactions

An application already using PostgreSQL wants to:

1. Reserve an application-specific budget.
2. Admit an AW invocation.
3. Update its workflow.
4. Record the execution intent.

These must either all commit or none commit. Inside one journal callback:

```rust
let mut tx = pool.begin().await?;

let reservation = billing
    .reserve(&mut tx, &operation, cost)
    .await?;

let mut aw = store.in_transaction(&mut tx);

aw.invocations()
    .admit(&access, &plan, reservation.id())
    .await?;

workflow
    .mark_prepared(&mut tx, operation)
    .await?;

tx.commit().await?;
```

Here `billing` represents an application-local reservation ledger, not a remote
network operation.

AW does not own the transaction. AW does not commit independently. AW does not
create a second application ledger.

The application controls the transaction boundary and reports committed journal
admission only after the commit is confirmed.

`in_transaction` borrows that exact native transaction for the operation. It cannot
commit it, start a second transaction, borrow another connection, retain the handle
or outlive the caller. Check the Store, namespace, tenant, operation and writer.
Sharing a pool does **not** share a transaction. A reservation ID binds to the
verified original intent; an ID alone authorizes nothing.

The local reservation, original operation identity, consumed continuation
claim (if any), exact invocation intent and workflow change belong to this
commit. The borrowed adapter finishes before `workflow` reuses `tx`.
Before committing, enforce the expected generation and current authorization
under the same transaction or an equivalent owner fence. Only the outer
owner can acknowledge success to the driver. A prepared invocation is not a
receipt for a physical send or an external charge.

### Application-owned SQLite

Give a SQLite application the same option, using its native transaction. Keep
synchronous SQLite work inside the owner's blocking boundary, not across `.await`.
Here `plan` inside a blocking worker denotes the bounded, exact admission facts
prepared by the owner, not a borrowed request sent to a detached task:

```rust
let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
let reservation = billing.reserve(&tx, &operation, cost)?;

store.in_transaction(&tx)
    .invocations()
    .admit(&access, &plan, reservation.id())?;

workflow.mark_prepared(&tx, operation)?;
access.recheck()?;
tx.commit()?;
```

This is an **embedded profile to qualify**, not permission to open an arbitrary
product database as an AW State directory. Standalone SQLite owns its file, schema
identity, version and local lock. Embedded operations must not take over application
PRAGMAs, schema version, migrations or backup policy. Prove compatible ownership,
isolation, schema names and locking before exposing this profile; otherwise use an
application journal over native tables.

### Standalone convenience

Conceptually:

```rust
store.invocations().admit(...)
```

is the convenience form of:

```rust
let mut tx = store.begin().await?;

store.in_transaction(&mut tx)
    .invocations()
    .admit(...)
    .await?;

tx.commit().await?;
```

One implementation of the database operation. Two ownership models.

### What the journal can report

| Outcome | Required behavior |
| --- | --- |
| Failure before commit or proven rollback | Neither side advances. No send. Discard provisional state. |
| Confirmed commit | Report `Committed` and release the matching preparation for current, revalidated dispatch. |
| Commit acknowledgement lost | Withhold dispatch. Inspect the original operation key, intent, owner and receipt. Do not reserve, admit or send again on a guess. |
| Dispatch or settlement uncertain | Keep the original physical identity, evidence and last known outcome. Reconcile through the responsible owner. |
| Paid completion conflicts with attachment | Keep the original result and settlement independently of branch advancement. No regeneration. |

Perform one [owner callback per atomic boundary](SESSIONS.md#one-journal-owner), not
one outer transaction per Turn. An application cannot call the standalone path from
inside its own transaction and claim atomicity. A failed admission must not leave a
committable partial reservation: propagate failure and abort the unit. Keep
preparatory bytes and fixed facts bounded; never hold a borrowed model request past
its callback.

### Important restrictions

- No open database transaction across model requests, tools or external services.
- No independent nested commit by AW.
- No automatic retry of an operation whose external effects may have started.
- No reporting a journal operation as committed before the enclosing application
  transaction commits.
- No pretending an application PostgreSQL transaction can atomically commit an
  independent SQLite store or remote billing service.

The transaction adapters should be database-native. There is no need for a universal
public transaction trait spanning all databases and JSONL.

## Crate boundaries

Proposed dependency split:

```text
aw-agent-core
    Execution and journal contracts
    Portable execution validation
    No database dependency

aw-store-api
    Storage contracts
    Shared persistence facts and transitions
    Capabilities and recovery
    Backend-neutral lifecycle operations

aw-store-sqlite
    Native SQLite implementation
    Local coordination and maintenance
    SQLite transaction composition

aw-store-postgres
    Native PostgreSQL implementation
    Pool and transaction integration
    Database-level concurrency and fencing

aw-store-jsonl
    Lightweight append-only implementation
    Single-owner locking and recovery

aw-store
    Public facade
    Selected backend exports
    Common configuration and ergonomics
```

### Why make `aw-store` the facade?

Because consumers naturally expect:

```rust
use aw_store::{Sqlite, Postgres, Jsonl};
```

Not this hypothetical import list:

```rust
use aw_store::SessionStore;
use aw_store_jsonl::JsonlStore;
use aw_store_postgres::PostgresStore;
use aw_store_api::SessionBackend;
use aw_session::Sessions;
```

The latter exposes our internal package organization unnecessarily.

The public facade should be close to free: mostly re-exports, constructors and
configuration.

The backends should **never depend on the facade**.

Review whether `aw-session` needs to remain an independent crate. It currently has a
relatively small backend-neutral surface. Move its storage-facing operations into
the appropriate shared layer if that removes an unnecessary dependency boundary,
while preserving genuinely independent coordinator contracts.

Keep the [Core journal](../../../crates/aw-agent-core/src/journal.rs) below the
storage packages. Move an operation into Core only if it is an execution rule;
storage coordination belongs in `aw-store-api`. No reverse edge from Core to the
Store, from an adapter to the facade, or from lifecycle contracts to Host. The
[erasure protocol](SESSIONS.md#erasure-belongs-to-storage) is an independent
capability, not a new database driver.

## Capabilities

Make capabilities structural. Keep `StoreCapabilities` for runtime discovery.

Rather than a single enormous Store interface with dozens of methods that might
return unsupported:

```rust
store.sessions()
store.journal()
store.coordination()
store.identity()
store.secrets()
store.erasures()
store.backups()
```

Use small, meaningful capability groups.

A generic function that only needs Sessions should require only that:

```rust
async fn inspect(
    store: &impl SessionStore,
    access: &Access,
    page: Page,
) -> Result<()> {
    let sessions = store
        .sessions(access)
        .list(page)
        .await?;

    // ...
}
```

Something requiring execution ownership asks for the additional capability:

```rust
async fn serve<S>(store: &S) -> Result<()>
where
    S: SessionStore + CoordinationStore,
{
    // ...
}
```

For runtime-selected backends, retain capability discovery and obtain the checked
service before starting work.

Static callers get straightforward compile-time composition. Dynamic callers receive
useful errors before effects.

Neither capability presence nor backend type grants access to a particular Session.

Avoid a trait per operation. Group interfaces where consumers actually use the
operations together. `SessionStore` here names a **proposed capability**, not the
current SQLite struct of the same name. Resolve names at extraction; don't ship two
competing meanings.

Keep private State authority separate from storage of user-owned history. Neither a
compiled feature, a backend name, an existing `Checkpoints` bit nor the ability to
list a branch implies permission to disclose model input, resume a paid Turn or
erase a tree. A read-only consumer need not acquire execution ownership.

### Durable Input ownership

[InputStore](INPUTS.md#one-storage-capability) groups saved drafts, pending
revisions, ordered attachment references and keyed delivery transitions.
It is not an implicit property of a Session cursor. Bind the same capability
through `store.inputs(&access, &session_id, &branch_id)?` and
`session.inputs()`. A backend can support offline composition without
having a live owner to publish controls.

Use the [pull-to-draft transition](INPUTS.md#pull-is-a-durable-transfer)
as a concrete transaction test. Transfer content references, retire the
exact unclaimed delivery and save the draft and operation outcome together.
A Store must not delete a pending item and rely on the editor to save the
only copy. [Attachment custody](INPUTS.md#attachments-belong-to-the-input)
can use native storage or an application artifact owner without duplicating
the queue or requiring a distributed commit.

### Submit and fork under the right owner

A workspace often needs to save “review requested” and submit the review
together. Use the same Input transition inside the application's existing
[transaction](#application-owned-transactions), not a post-commit enqueue:

```rust
let mut tx = pool.begin().await?;
let submission = {
    let mut aw = store.in_transaction(&mut tx);
    aw.inputs(&access, &session_id, &branch_id)?
        .enqueue(input, send_key).await?
};
workflow.link_submission(&mut tx, &ticket, &submission).await?;
tx.commit().await?;
```

- This example is PostgreSQL. The SQLite equivalent stays synchronous on
  its blocking owner. A returned identity inside a transaction is
  **provisional**. No external receipt, execution, wake or publication
  before commit. Use the original publication owner's committed wake or
  authoritative rescan. Ambiguous commit: inspect the same operation key,
  never submit a replacement. Rollback leaves neither change visible.
- Require shared native ownership of both facts. If delivery requires
  another service, store only local intent and reconcile the keyed
  handoff. No claim of atomic publication across stores. A transactional
  entry point does not turn an offline editor into a live control owner.
- Preserve enough authorized linkage for [status and wait](INPUTS.md#wait-for-my-submission)
  without retaining a second payload. A receipt can outlive a visible
  answer. New durable bindings need explicit compatibility qualification.

For “try a different approach from here”, branch explicitly instead of
overwriting history or resuming a paid operation:

```rust
let sessions = store.sessions(&access);
let fork = sessions
    .fork(&source_branch, &committed_point, "Alternate approach", fork_key)
    .await?;
let mut other = controller.attach(fresh_agent, fork.journal(), verify_input)?;
```

Use a session-qualified branch reference and an authorized, exact committed
history boundary. Refuse a mismatched head or partial Tool exchange.
Reuse [Store fork semantics](../../../crates/aw-store-sqlite/src/lib.rs) and
ordered ancestry. Do not copy pending Inputs, continuation rights,
live approvals, credentials, workers or workspace mutations. Recheck
attachment reachability, authority and budget. The example uses a new
controller binding for the destination. The old branch and its observers
stay where they were. A fork is not a switch of billing or a request to
drive either branch.

### Media and hook evidence

Persist facts at the existing [journal boundaries](SESSIONS.md#one-journal-owner),
not a parallel media or hook database. A [live take](REALTIME.md#from-live-to-durable)
may be usable once without recording its bytes. Record authorized identity,
ownership, disposition and settlement without claiming recoverable payloads.
A Store requiring full replayable inputs cannot accept that mode. Saving
a recording instead uses the attachment owner, exact timing manifest,
quota, revocation, shared-asset and erasure checks above.

Bind consequential [hook decisions](HOOKS.md#recovery-and-replay) to the
original operation and selected handler revision. Record any necessary
external intent before handoff. Do not hold a native transaction over a
callback, human decision, capture, model send or speaker drain. Do not
store transient frames, continuation tokens or per-sample notifications in
the journal. Watchers resume only authorized committed facts. A cursor,
connection ID or presentation position cannot authorize re-execution.

### Parent and specialist evidence

Keep the parent Tool proposal and result in the parent journal. Link the
original child creation or Send receipt, target, Input and admitted Turn;
the child journal owns the actual execution. Reuse native atomic operations
where both sides share a transaction. Across independent owners, commit
intent before handoff and reconcile by the original operation key. Never
hold a transaction open for a child response, copy a live resource handle
into storage or assume another owner's commit rolled back.

## Backend profiles

**Target support, not current implementation:**

| Capability | JSONL | SQLite | PostgreSQL |
| --- | :---: | :---: | :---: |
| Persistent conversations | ✓ | ✓ | ✓ |
| [Durable Inputs](INPUTS.md#backend-targets), including atomic pull | ✓ | ✓ | ✓ |
| Immutable history | ✓ | ✓ | ✓ |
| Turn journal | ✓ | ✓ | ✓ |
| Invocation receipts | ✓ | ✓ | ✓ |
| Tool receipts | ✓ | ✓ | ✓ |
| Interruption recovery | ✓ | ✓ | ✓ |
| Eligible read checkpoints | ✓ | ✓ | ✓ |
| Forking | File-based | Native | Native |
| Portable import/export | ✓ | ✓ | ✓ |
| Context compaction | Bounded | Full | Full |
| Application SQL transactions | — | ✓ | ✓ |
| Multiple concurrent writers | — | Local, coordinated | ✓ |
| Multi-user authorization | — | ✓ | ✓ |
| Durable Agent coordination | — | ✓ | ✓ |
| Durable child accounting | — | ✓ | ✓ |
| Distributed service instances | — | — | ✓ |
| Scoped erasure with independent authority | — | Conditional | Conditional |
| Backend-native backup and restore | Limited | ✓ | ✓ |

The goal is not artificial parity.

**All three should support the meaningful common Agent persistence contract.**
Richer deployments should use the backend whose actual guarantees match their needs.

A check means **intended support after qualification**. It is not a grant or a
promise that every deployment supplies the prerequisites. Interruption recovery
starts with durable evidence and reconciliation. Only a fully eligible checkpoint
with current exclusive custody permits continuation. Portable history never imports
live authority, credentials, claims or spending rights.

### JSONL

Keep it small.

- Local, portable, inspectable conversation history.
- Append-only records.
- Explicit durability before external effects.
- Single-owner execution.
- Reliable interrupted-operation evidence.

For atomic checkpointing, a completed receipt and checkpoint could be committed in
one bounded logical record, subject to explicit format evolution. Keep JSONL v1
unchanged here. Refuse torn, unprovable or competing ownership; never infer missing
completion from a transcript. If atomicity cannot be established, withhold the
capability.

No relational emulation. No distributed coordination. No pretending an ordinary
transcript file is a secure authority database.

### SQLite

Keep it the default local backend.

- Zero infrastructure.
- Fast embedded operation.
- Existing full functionality.
- Application-owned transactions where explicitly integrated.
- Single-machine deployment with existing ownership guarantees.

Do not compromise the local path to accommodate PostgreSQL. Preserve `owner.lock`,
explicit trusted direct mode and head/revision CAS. Concurrent clients do not imply
multiple unfenced writers. Preserve fresh-only SQLite v81: no older in-place upgrade
or automatic migration.

### PostgreSQL

Make it the natural server and embedded SaaS backend.

- Application-owned or AW-managed pool.
- Explicit schema namespace.
- Bounded, asynchronous operations.
- Native row-level concurrency control.
- Durable compare-and-swap and uniqueness.
- Database-enforced writer generations.
- Tenant-scoped access.
- Multiple service instances.
- Native backup, maintenance and migration integration.

Use PostgreSQL's strengths. Don't translate SQLite's `owner.lock` into a
superficially similar but weaker mechanism.

Leadership, writer fencing, uncertain commits and stale execution owners all need
proper PostgreSQL semantics. Connection loss is not proof that a transaction failed
to commit.

Use a trusted schema binding, qualified names, bounded pool waits and explicit
migration ownership. Never trust an ambient search path or leaked connection state
for tenant selection. Recheck scope on pooled reuse. Reject an incompatible database
or schema before use. Ensure uniqueness and conditional updates cover the exact
owner, branch, revision, generation and operation where applicable. Failover cannot
grant two writers. Reconcile ambiguous commits against authoritative state, not a
lagging replica.

PostgreSQL does not solve independent erasure suppression. A backup restored without
a separate suppression authority can still resurrect deleted information.

## Asynchronous storage

The current neutral
[`SessionBackend`](https://github.com/abird-ai/aw/blob/6af45d4c3ac5097f8ffbdeed80876680c58a14b0/crates/aw-store-api/src/lib.rs#L237)
API is synchronous:

```rust
fn create(...) -> Result<...>;
fn open(...) -> Result<...>;
fn list(...) -> Result<Vec<SessionInfo>>;
```

The journal interface is already asynchronous, but the surrounding storage
operations and some ownership checks are not.

Redesign I/O boundaries as part of the Rust API break:

- Async for actual persistent I/O.
- Synchronous for pure validation and in-memory facts.
- Borrow data whenever practical.
- Paginate listings instead of requiring an unbounded `Vec`.
- Keep SQLite blocking work off the async executor.
- Use native asynchronous PostgreSQL access.
- Avoid mandatory boxed futures for every operation where static dispatch suffices.
- Use dynamic dispatch at genuine runtime-selected boundaries.

One particularly important example is the existing synchronous
[`WriterEpochFence::verify()`](../../../crates/aw-agent-core/src/control.rs).

A PostgreSQL-backed controller cannot simply substitute a cached writer generation
and assume it is still authoritative.

We need to distinguish:

- Cheap local invalidation checks.
- Authoritative asynchronous admission and disclosure checks.
- Transactionally enforced generation checks at writes.

A cached fence can reject stale work quickly. It cannot independently authorize new
work. Keep the current requirement for authoritative evidence. If a synchronous site
cannot obtain it safely, move the decision to an async boundary with an enforceable
fence or refuse the operation. Do not block the executor or quietly weaken
verification.

Defer I/O until the future is polled. For a blocking owner, move only bounded owned
inputs or an exact preparation across the worker boundary; keep the native
transaction in the blocking scope. Cancellation of the waiter is not proof of
rollback. Recover the original result by key. No unbounded transcript copy or
per-event task.

## Abird Platform

**Platform should retain its own application Store. It should not have to
independently implement everything AW already knows about Agent persistence.**

The [deferred ownership decisions](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/.agents/plans/2026-w53-repository-tool-batches/README.md#deferred-ownership-changes)
reflect actual controller boundaries:

- [`store.rs`](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/pkgs/srv/abird-controller/src/store.rs)
- [`store/memory.rs`](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/pkgs/srv/abird-controller/src/store/memory.rs#L8658)
- [`conversation_exchange.rs`](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/pkgs/srv/abird-controller/src/store/memory/conversation_exchange.rs#L416)
- [`deletion.rs`](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/pkgs/srv/abird-controller/src/store/conversation/deletion.rs)

Its persistence model is deeply integrated with actual product decisions.

It includes workflow authority, memory retention, repository evidence, provider
budgets, child attempts, user-facing messages, approval records, publication and
restoration.

AW should not absorb all of that.

### What Platform should be able to reuse

| Responsibility | Preferred owner |
| --- | --- |
| Agent execution | AW |
| Turn lifecycle validation | AW |
| Ordered tool receipt semantics | AW; persist once at the journal owner |
| Complete group validation | AW |
| Checkpoint construction and restoration | AW |
| Invocation admission primitives | AW |
| General branch/history operations | AW, where adopted |
| Generic erasure coordination | AW |
| Conversation UX and product messages | Platform |
| Workflow intent and transitions | Platform |
| Repository authority and evidence | Platform |
| Application-specific reservations | Platform |
| Child funding and acceptance | Platform |
| External billing settlement | Z |
| Restoration and retention policy | Platform |

### Immediate integration without changing Stores

The [Platform S1 decision](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/.agents/plans/2026-w53-repository-tool-batches/PLATFORM.md)
is to verify the existing Store and **skip Platform S2**. No Host or Store
dependency, second database, mapping table or backend selector. These are Platform
milestone names, not the AW storage stages below.

Already available in AW, subject to coordinated Platform/Z pin selection and
verification:

```rust
Agent::load_history_with_requests(...)
RequestJournal::start_planned_invocation(...)
InvocationPlan::request()
ModelCall::require_admission()
```

Use [the actual narrowed request](CONSUMERS.md#c-admit-the-same-request-the-provider-will-see) rather than
predicting AW's message suffix. Preserve Platform's verified prefix, instructions,
encoding, reservation and authority checks. Preflight mandatory mutation receipts
with `NativeToolApproval::check_receipt` and `ToolOutput::require_exact`. This does
not require Session ownership transfer. It also does not make request-aware
admission compatible with the shipped direct exchange protocol.

### Reuse transitions in native tables

Platform is currently SQLite-based, with an explicit decision to retain its existing
Store.

Target: implement its journal using shared AW transitions against existing
transactions.

For example, Platform already has a transaction-local `prepare_provider_call`
operation underneath its asynchronous public method.

Call the [transaction-local function](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/pkgs/srv/abird-controller/src/store/memory.rs#L3823),
not the outer method that opens and commits independently. Illustrative application
adapter; `aw::invocation::validate` denotes the same shared transition as
`invocation.admit`, not a second validator. Preserve the actual dispatch guard,
immediate transaction, access and restore-epoch checks:

```rust
let tx = connection.begin_immediate()?;

let execution = load_execution(&tx, operation)?;

let admitted = aw::invocation::validate(
    &execution,
    &plan,
)?;

let prepared = prepare_provider_call(
    &tx,
    &admitted,
)?;

record_execution_admission(
    &tx,
    &admitted,
    &prepared,
)?;

access.recheck()?;
tx.commit()?;
```

The existing application tables can remain authoritative. Shared AW logic validates
execution semantics.

No second transcript. No shadow writes. No separate AW database.

- **C1.** At final `ToolFinished`, commit the verified complete, ordered exchange
  and checkpoint together with the retained successor history where required. Do not
  wait for another send to make completed work recoverable. Preserve the existing
  verified-prefix path until equivalent recovery is proved.
- **Children.** Keep workflow and child accounting with Platform. [An ordinary narrower Session](SESSIONS.md#each-child-has-its-own-session) need not transfer
  durable child ownership. AW-owned child records would require a separate ownership
  decision.
- **Deletion.** Reuse existing preflight, transactional fencing, pending cleanup,
  artifact ownership and unresolved-effect checks. Qualify independent restore
  suppression even if Platform never uses an AW table. A changed restore epoch alone
  cannot prove deletion across older copies.

### Future integration

If Platform chooses PostgreSQL for its own reasons, it could adopt the AW PostgreSQL
implementation directly within the same database.

```text
PostgreSQL
│
├── platform
│   ├── workflows
│   ├── conversations
│   ├── approvals
│   ├── repository evidence
│   └── application reservations
│
└── aw
    ├── sessions
    ├── branches
    ├── turns
    ├── invocation receipts
    └── checkpoints
```

One transaction can span both schemas.

Each fact still has exactly one authoritative owner.

The application does not have to reinvent AW's storage implementation, and AW does
not have to understand Abird's product domain.

This is an option, not a recommendation to migrate Platform to PostgreSQL. Transfer
a fact only if the change **removes** duplicate state and proves one writer, stable
identity, crash reconciliation, consistent restore and suppression across the cut.
No shadow ledger or dual-write transition. Platform eliminating custom continuation
and lifecycle algorithms while keeping its domain Store is a successful outcome.

## Support all three by default

Target **standard AW distribution** feature sketch:

```toml
[features]
default = ["full"]

full = [
    "sqlite",
    "jsonl",
    "postgres",
    # existing full capabilities
]
```

Keep SDK backend features independently selectable. These are three **alternative**
dependency fragments; supply the chosen version or path.

```toml
# Embedded local application
aw-store = { default-features = false, features = ["sqlite"] }
```

```toml
# Server application
aw-store = { default-features = false, features = ["postgres"] }
```

```toml
# Lightweight portable application
aw-store = { default-features = false, features = ["jsonl"] }
```

Proposed CLI shapes, not commands to use against the current binary:

```bash
aw
```

Uses SQLite automatically.

```bash
aw --store-backend jsonl
```

Uses lightweight portable persistence.

```bash
aw --store-backend postgres
```

Uses an explicitly configured PostgreSQL connection.

No PostgreSQL installation required for ordinary users. No network discovery or
connection attempt unless selected. No credentials in command-line arguments. No
silent fallback to SQLite if PostgreSQL is unavailable.

The examples use the discussion's `--store-backend` spelling. The [CLI taxonomy](../../../src/cli_taxonomy.rs) maps it to `--state-backend` today. Review
one canonical public spelling, help, completion and compatibility together. The Rust
source break does not authorize a silent CLI or configuration break. Selection is
explicit; changing a selector never moves or imports data.

Split `durable` capabilities from the SQLite implementation. Preserve `minimal` with
JSONL only, stateless with no backend, and Core/kernel independent of all three.
Verify single-backend builds including Host feature unification; a PostgreSQL-only
SDK must not transitively select SQLite.

## Rollout

Use PostgreSQL as a real second relational consumer to force the right abstractions.
These are AW work packages, not new repository phases or Platform milestones.

| Stage | Work |
| --- | --- |
| **S1. Ownership** | Establish the shared persistence contract, capability boundaries and transaction semantics alongside the new Session design. |
| **S2. Extraction** | Move existing SQLite mechanics into `aw-store-sqlite`. Make `aw-store` the facade. Preserve behavior and durable formats. |
| **S3. Shared operations** | Extract reusable Session, branch, journal, invocation, receipt and checkpoint transitions from existing SQLite and JSONL code. |
| **S4. PostgreSQL** | Implement the common Session and execution contract against real PostgreSQL, including application-owned transactions. |
| **S5. Rich capabilities** | Port coordination, identity, budgets, delegation, context, events and qualified lifecycle services incrementally. |
| **S6. Consumer integration** | Demonstrate embedded SQLite, embedded PostgreSQL and application-owned journal integration with real consumers. |
| **S7. Distribution** | Enable all three in the standard build after feature, portability, behavior and performance qualification. |

[Managed Session execution and recovery](SESSIONS.md#migration-boundary) land together
and inform S1 and S3. They do not wait for PostgreSQL. Extraction is not a new
execution path. Settle [Input ownership and delivery](INPUTS.md#migration-boundary)
in S1 and share the transitions in S3. Exercise them with the actual Store
and embedded owners in S4–S6. S4 can deliver a useful common backend before
rich service parity; reject operations missing a checked capability. S5 is
incremental.
Suppression qualification and external adoption have independent owners.
Use the [live work list](TODO.md#composable-storage) for dependencies and holds.

Before choosing a driver and pool adapter, exercise a real consumer's native
transaction and the standalone path. Check cancellation, borrowing, TLS, runtime and
target requirements. No universal driver abstraction in anticipation of another
driver. Resolve schema bootstrap, upgrades, runtime privileges and rollback under
separate format review before creating storage. A default build feature is not
permission to provision infrastructure, migrate user State or release.

### Verification

One shared behavioral suite for the supported common contract:

- Create, reopen, fork and continue.
- Ordered tool receipts and exact invocation admission.
- Interrupted execution and claimed checkpoint recovery.
- Conflicting and stale writers.
- Unknown outcomes and lost commit acknowledgements.
- Paid result retention after attachment conflict.

Then a small number of engine-specific checks:

- **JSONL:** interrupted append, file durability and owner exclusion.
- **SQLite:** writer contention, atomicity, reopen and existing recovery behavior.
- **PostgreSQL:** concurrent service instances, transaction rollback, connection
  loss, writer replacement and tenant isolation.
- **Application embedding:** rollback of a combined business operation and AW
  admission leaves neither independently committed.

Use real PostgreSQL instances for qualification, not a simulated SQL backend.
Measure the common workloads and preserve SQLite's local performance.

## Non-goals

Do not:

- build our own ORM.
- invent a database-independent SQL dialect.
- force all 199 SQLite tables into PostgreSQL before a usable backend exists.
- make JSONL emulate a relational database.
- introduce a generic distributed transaction coordinator.
- require application consumers to use AW's identity system.
- require AW-specific storage tables for every Agent integration.
- treat database selection as an authorization decision.
- maintain separate Agent execution semantics for each backend.
- require an external service for ordinary local AW operation.

## Intended outcome

### Execution

```text
Agent → Session → Turn → Checkpoint
```

### Persistence

```text
Shared semantics → Transactional operations → Native backend
```

Together they support:

```text
                        AW SDK
                          │
             ┌────────────┴────────────┐
             │                         │
         Execution                Persistence
             │                         │
       Agent / Session          Shared operations
             │                         │
             └────────────┬────────────┘
                          │
         ┌──────────┬─────┴─────┬──────────────┐
         │          │           │              │
       SQLite     JSONL     PostgreSQL    Custom Store
```

An application can adopt an Agent, a verified transition, a journal or a whole
backend. It should not have to reimplement one to keep control of another. One set
of execution rules, one durable owner per fact, one native commit for facts that
must succeed together.
