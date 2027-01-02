# Managed Sessions and read checkpoints

[Plan](README.md) · [Work and checks](TODO.md#managed-sessions) ·
[Current lifecycle contracts](CONTINUITY.md) · [Durable Inputs](INPUTS.md) · [Composable storage](STORAGE.md)

**Design and implementation boundary.** See the [SDK](../../docs/SDK.md)
for implemented direct calls, managed execution and checkpoints. Keep the same Agent and [Turn driver](../../../crates/aw-agent-core/src/agent/drive.rs).
An application can use AW to run and continue a Turn without giving AW its
database, workflow, queue or payment ledger.

## Start with the caller

Design examples. Three natural ways to use AW.
All return the same [Turn with accepted parts and evidence](AUTHORING.md#one-way-to-ask-one-kind-of-result).
A [typed answer](AUTHORING.md#typed-answers-without-prompt-engineering)
changes the answer contract, not how a Turn is run.

### Simple standalone Agent

```rust
let mut agent = Agent::builder()
    .provider(provider)
    .tools(tools)
    .build()?;

let reply = agent.prompt("Explain this repository").await?;
```

No concepts of persistence, ownership, journals, mailboxes or recovery
unless needed. For [incremental display](AUTHORING.md#stream-without-a-second-run),
add a preview sink to this call; do not start a second prompt.

### Application-managed Agent

```rust
let mut session = controller.attach(agent, journal, verify_input)?;

let turn = session
    .turn(&selection)
    .cancel_on(&stop)
    .on_event(report)
    .run_next()
    .await?;
```

Bind once. The result is `Option<Turn>`: there might be nothing to claim.
This drives the next eligible Input, not necessarily yours. When another
task owns the drive, [wait by submission](INPUTS.md#wait-for-my-submission)
instead. A waiting caller does not need a mutable Session.

### Recovering an interrupted Agent

Look up the original checkpoint under current access:

```rust
let checkpoint = journal.checkpoint(turn_id).await?;
```

Reattach to the same owner. This must not create a new Turn, take the
next queued Input or synthesize a prompt.

```rust
let mut session = controller.attach(agent, journal, verify_input)?;
```

Then explicitly resume the original Turn:

```rust
let turn = session
    .turn(&selection)
    .cancel_on(&stop)
    .on_event(report)
    .resume(&checkpoint, operation)
    .await?;
```

Resume yields a `Turn`. Stale, missing or unauthorized work is an error,
not an empty queue. A direct Agent with an eligible bound journal uses
the same continuation machinery without a controller or mailbox:

```rust
let turn = agent.turn(&selection)
    .cancel_on(&stop)
    .on_event(report)
    .resume(&checkpoint, operation)
    .await?;
```

Same execution machinery. Same ownership checks. Same cancellation and
event handling. Two explicit ways to enter a managed Turn. Direct execution
cannot claim controller-owned work or bypass a managed admission.

## Replace the controller method family

The [bound Session](../../../crates/aw-agent-core/src/control/session.rs)
replaces seven controller methods from `6af45d4c`:

```text
run_once(...)
run_once_selected(...)
run_once_selected_with_cancel(...)
run_once_verified(...)
run_once_verified_with_cancel(...)
run_once_verified_selected(...)
run_once_verified_selected_with_cancel(...)
```

At that baseline the direct exchange excluded execution bindings and
scopes, controller step gates, request-aware journals, resident and
delegated execution. Platform needs the first three.

**Rejected alternative.** The initial proposal was to add another overload:

```rust
controller
    .continue_exchange_verified(
        &mut agent,
        &selected,
        &exchange,
        resume_operation,
        cancellation,
        &verify,
        on_event,
    )
    .await?;
```

That fits one combination, but repeats binding, cancellation and verification
at every call. Adding another journal extension and a delegation framework
would compound the problem. Replace the family, don't extend it. Separate
configuration by its natural lifetime:

| Lifetime | Configure here | Not here |
| --- | --- | --- |
| Agent | Provider capabilities, Tools, policy, limits | Durable queue or credentials in history |
| Session | Controller binding, journal, input verifier, writer fence | A second persistent Session record |
| Turn | Selection, cancellation, observation, entry point | A new executor or ownership transfer |
| Invocation | Frozen request, admission and settlement | A single assumed billable send |

- **Direct.** Keep the one-line text call and explicit cancellation and
  observation for callers that need them. Keep ordered `Generate` and trusted
  provenance. Default selection only where already permitted. Never silently
  drop an existing caller's cancellation, event errors or output gate.
- **Attach.** Consume the Agent. Check the journal scope, branch, execution
  binding, principal and current writer together. No retargeting, unguarded
  mutable Agent access or fallback to standalone dispatch. Keep the controller
  independently usable for Stop, pause and steering. This Session is the live
  binding, not the Host's [placement record](../../../crates/aw-host/src/execution.rs).
- **Turn.** Borrow the Session exclusively for one drive. Consume the short-lived
  configuration at either entry. Borrow the selection and callbacks; no new
  task, mailbox, transcript clone or boxed configuration. Keep `Turn` as the
  result, not the builder. Signal Stop and drain the drive; dropping it is
  abandonment, not rollback. A returned Turn can still need reconciliation.
- **New input.** Claim by mailbox priority, then verify the actual envelope
  against its current durable acceptance before any effect. Bind the verifier
  once, not a stale receipt. Preserve the [owner's](../../../src/actor_owner.rs)
  per-input transition to dispatching. A failed verification leaves an
  uncertain claim, never an automatically requeued prompt.
- **Resume.** Verify the original input, attribution and authority segment
  against the retained claim. Do **not** repeat the acceptance transition,
  consume the next queued input, call `begin` again or reset the Turn ID.
  Re-enter through the same controller step gate, writer checks, cancellation
  and settlement path. This is distinct from unpausing a live Actor.

### Bind only what the caller needs

Resolve capabilities when attaching. A journal that can record Turns
need not own an Input queue, approval service, event history or devices.
For a host with application-managed services:

```rust
let controller = controller
    .with_inputs(queue)?
    .with_approvals(reviewer_port)?;

let mut session = controller.attach(agent, journal, verify_input)?;
let inputs = session.inputs();
let approvals = session.approvals();
```

The examples omitting these steps assume an appropriately configured
controller. The service setters configure the controller before binding;
`attach` borrows it or retains a scoped control handle, never consumes
the caller's only means of sending Stop. Supply the original services, not a second queue or reviewer.
Check owner, principal, branch, incarnation and compatibility with the
journal at attach. Binding the same owner twice must not double-register
anything. Reject competing owners.

- The handles are independently usable, scoped clients, not mutable borrows
  of the driver. Obtaining one is cheap and grants nothing. When a service
  is absent, its operations report unsupported, never empty, approved or
  silently backed by a new in-memory service. Required capabilities fail
  at binding, not midway through a Tool call.
- Keep the plain live mailbox usable without durable Inputs. Direct use
  needs no controller. A caller driving an in-memory Session explicitly
  selects volatile services; do not claim crash recovery for them.
- Observe, withdraw a queued submission, resolve a pending review, cancel
  work and close an owner separately. Close fences new admission, requests
  cancellation as selected and drains owned work before relinquishing
  resources. It does not erase history. Reattachment, fork and collaborator
  replacement never redirect an outstanding handle.

## Editing while a Turn runs

[Durable Inputs](INPUTS.md#keep-the-handle-usable-during-a-turn) give the
application a scoped editing handle independent of the exclusive drive:

```rust
let inputs = session.inputs();
let running = session.turn(&selection).run_next();
```

The handle does not borrow the Agent across the drive. Bind it to the
original Input owner, not to the UI's current selection. The controller
still owns live control and the mailbox. A caller without persistent Inputs
can continue to use the simple standalone Agent.

- [Claim](INPUTS.md#when-editing-stops) the exact eligible revision against
  concurrent edits and pulls. Verify the actual envelope and ordered part
  identities, not just a caption. The journal links Begin to that delivery.
- [Steer or interrupt](INPUTS.md#steering-and-follow-ups) only the targeted
  live Turn. A lost acknowledgement does not authorize a new submission.
- Reopening admission with `inputs.resume(key)` is not
  `turn.resume(&checkpoint, operation)`. The latter continues the original
  Turn without taking a new Input. Neither queue persistence nor attachment
  custody relaxes checkpoint eligibility.

## Live conversation and execution hooks

A [conversation](REALTIME.md#start-with-the-caller) borrows the same
exclusive drive across multiple Turns. Its [tracks](REALTIME.md#one-conversation-many-tracks)
carry synchronized media, not a separate execution history. Obtain
`session.inputs()` and `session.watch()` before lending it the driver.
Neither a viewer nor a device owns a writer claim. A control handle is
independent, scoped to one live generation and revocable.

- Verify one exact submitted Input, including an immediately claimed
  [use-once take](REALTIME.md#from-live-to-durable). Preserve consent and
  any physical send evidence even if the user abandons an upload.
- Select [hooks](HOOKS.md#start-with-the-caller) at their actual decision
  owners. The original controller and journal still authorize every
  handoff. Don't replay Input hooks on model retry or duplicate a gate
  in a worker. A subscriber is not a gate.
- A presentation position, viewer cursor, deferred question or transport
  reconnect is not a Read checkpoint. Do not widen the initial resume set.
  Stop remains available under backpressure or a deferred decision.

## How the pieces fit

```text
                     Application
              Authority · Domain · Billing
                         │
              ┌──────────┴──────────┐
              │                     │
          Controller             Journal
          Live ownership         Durable facts
          Mailbox                Admission
          Cancellation           Checkpoints
              │                     │
              └──────────┬──────────┘
                         │
                      Session
                         │
                       Agent
                         │
                   One Turn driver
                    /           \
               Provider         Tools
```

- **Input** — what the user wants done; **Inputs** manage editable intent.
- **Agent** — how execution happens.
- **Controller** — who currently controls execution.
- **Journal** — what durably happened.
- **Application** — what is authorized and what the results mean.
- **Store** — how application facts are persisted.
- **Erasure authority** — what must never become available again.

These compose without requiring one component to take ownership of another.
The controller is a live control handle, not the durable queue owner by
definition. The journal can use [native application transactions](STORAGE.md#application-owned-transactions)
without a second AW database.

## One journal owner

Keep [TurnJournal](../../../crates/aw-agent-core/src/journal.rs) authoritative.
Recording, request admission and recovery are capabilities of the **same**
owner, not competing journals. A small journal can record facts without
seeing requests or accepting checkpoints. Enroll public-text request access
explicitly; do not infer it from persistence or recovery. Reject unsupported
combinations before disclosure or effects. No weaker start path on refusal.

The three interfaces cannot all compose on one execution today:

```text
TurnJournal
RequestJournal
ExchangeJournal
```

The target is one owner with independent capabilities:

```text
Journal
├── Record execution facts
├── Admit invocations
└── Recover checkpoints
```

Conceptual owner operations:

```rust
journal.begin(admission)
journal.record(entry)
journal.admit(invocation)
journal.finish(settlement)
```

Optionally, behind authorized lookup and the driver's resume path:

```rust
journal.checkpoint(turn)
journal.claim(checkpoint, operation)
```

These name the semantics, not a required method list. Do not expose claim
material to the application caller or create a public second way to resume.
**An operation that must commit atomically must have one callback into
the owning application.**

| Operation | Commit together at the owner |
| --- | --- |
| Begin | Original Input, exact delivery revision and part binding where present, attribution and execution claim |
| Record | Ordered facts; final eligible `ToolFinished` and completed group checkpoint |
| Admit | Exact attempt, consumption of its continuation claim if present, original reservation or proven reuse |
| Finish | Factual Turn outcome, settlement evidence and retirement of outstanding continuation rights |

These are transaction boundaries, not four new traits. Do **not** require:

```rust
journal.record_tool_finished(...).await?;
journal.save_checkpoint(...).await?;
```

That creates a crash window. Give the final receipt operation a borrowed
view of the completed group. A wave ending is not group completion.
[Dispatch](../../../crates/aw-agent-core/src/agent/services/dispatch.rs) can
record facts before output release. Keep those facts even on veto. If the
owner cannot prove the complete, publishable result at that commit, record
the receipt **without** a checkpoint. Never hold a transaction across a
model send, Tool execution or other external effect.

Use [request-aware admission](CONSUMERS.md#c-admit-the-same-request-the-provider-will-see)
after narrowing the offer. Carry the claim on the existing `InvocationStart`
inside `InvocationPlan`. Verify and consume it in that one admission, never
after dispatch. Reject generic appends of invocation starts. Match the
admitted call, revalidate authority and mark possible dispatch on the
original writer at each physical handoff. One AW invocation can include a
correction or a proven capacity retry. The application budgets and settles
each physical send separately.

## Checkpoint completed work, not a future send

The [existing exchange machinery](../../../crates/aw-agent-core/src/journal/exchange.rs)
has reasons for each of these concepts:

```text
ExchangeJournal
ExchangeRef
ExchangeBinding
ExchangeStatus
ClaimedExchange
Successor
```

An application should not have to understand all of them just to continue
an interrupted Agent. The public concept is a **checkpoint**. The journal
and controller must still establish exclusive custody, fence the previous
owner and verify the original work. The public API gets simpler. The
underlying guarantees do not get weaker. Where explicit cancellation and
observation are unnecessary, the caller's choice reduces to:

```rust
session
    .turn(&selection)
    .resume(&checkpoint, operation)
    .await?;
```

Managed recovery additionally requires the original verified Runtime claim.
It pins the journal object, scope, owner incarnation and Tool issuer. Neither
a matching transcript nor a replacement Runtime supplies those checks.

Separate what already happened from the next decision:

```text
Completed work                 Future work
──────────────                 ───────────
Verified tool results          Next model request
Original call IDs              Current effective offer
Consumed allowances            Remaining allowance
Original authority             Current authority
Committed receipts             New reservation
```

The [direct protocol](CONTINUITY.md#sealed-successor-not-transcript-replay)
seals the next request at model preparation. Move the recoverable cut earlier:
commit the complete verified Read group **before** preparing another paid call.
Retain the exact comparison rules for any projection already fixed by the owner.

```text
proposal → ordered Reads → final receipt + verified group checkpoint
                                      ├─ live: retain original claim
                                      └─ interrupted: pause → explicit fenced claim
both paths → ReadyModel → narrow offer → admit → dispatch
```

1. **Record.** Initially only bounded public text and successful, versioned,
   trusted Reads. Match every original call ID, argument, source, registration,
   intent and untruncated ordered result. Require the owner's proofs and full
   retained successor history where applicable. Exclude writes, approvals,
   private context, media, compaction, hooks, steering across the cut,
   delegated or resident recovery and unresolved effects. Never infer a
   checkpoint from a partial wave or a later scan of history.
2. **Identify.** Expose an opaque, bounded `Checkpoint` reference through
   authorized journal lookup. Bind the immutable owner, Run, Session, branch,
   Turn and receipt head. No content, grant, live lease or serializable machine.
   Keep claim generation and current writer separate from historical identity.
3. **Claim.** Live execution keeps its original claim. On interruption pause.
   Require explicit resume authority and a stable operation key. Compare the
   exact head, prove no competing or later work, fence the previous writer
   and acquire one exclusive claim. A timeout alone is insufficient. Recheck
   actor, parent, segment, source, grants, selection, Stop and original deadline.
   Erasure wins. Duplicate requests recover status, not another live claim.
   Reusing the key with different intent conflicts.
4. **Continue.** Verify original receipts, including controller admission and
   authority records. Fold only to `ReadyModel` under existing kernel rules.
   Restore used IDs, rounds, calls and remaining budgets. One completed group
   advances one exchange; N Reads consume N calls. Preserve physical send
   ordinals separately. No replayed events, Tools, provider calls or synthetic
   history during the fold. If no request was prepared, derive it once from
   the verified prefix under the original constraints and current checks.
   Never expand authority or silently substitute a different request.
5. **Reconcile.** A provably unsent preparation can reuse only its exact bytes,
   ordinal and reservation through its original owner. A consumed checkpoint
   cannot authorize a second admission. A lost commit acknowledgement,
   abandoned claim, unknown handoff or paid group missing its checkpoint
   requires inspection of the original operation. No automatic retry. A
   terminal result is recovered from its receipt, not another model call.

Keep claim material private to the owner and driver. No public snapshot import,
`resume(messages)`, answer-only retry fallback or second recovery driver.

## Each child has its own Session

**A child is an ordinary Agent with a narrower execution binding.**

[Agent composition](COMPOSITION.md#reusable-agents-versus-running-agents)
offers this through normal Tool calls. A reusable configuration creates
a fresh child for each new call. A Session binding targets existing work
through an authorized Send. Sharing the [parent's execution environment](COMPOSITION.md#execution-environments-are-an-independent-choice)
does not collapse two Sessions into one or grant concurrent workspace writes.

Reuse [child binding](../../../crates/aw-agent-core/src/runtime.rs) for an
already admitted child. Same-site and explicitly authorized cross-site
alternatives, not two calls for one child:

```rust
HostRuntime::bind_child_agent(...)
HostRuntime::bind_site_child_agent(...)
```

Bind the child's controller to that exact Actor. Attach and drive it like
any other Agent:

```rust
let mut child = child_controller.attach(
    agent,
    journal,
    verify_input,
)?;

let result = child
    .turn(&selection)
    .cancel_on(&parent_cancel)
    .run_next()
    .await?;
```

| AW enforces | Application owns |
| --- | --- |
| Child Agent execution | Workflow step and attempt identity |
| Narrowed Tool capabilities | Parent and child authorization |
| Execution cancellation | Durable cancellation and recovery |
| Runtime limits | Funding and allocation |
| Result validation | Evidence acceptance and workflow progression |
| Invocation facts | Physical provider settlement with its gateway |

Platform can keep `run_child_agent` as the workflow owner. Executing a child
does not require AW to own the child's durable lifecycle. Transferring the
durable records would be an independent [ownership decision](STORAGE.md#abird-platform).

Narrow authority, source, site, deadline, depth and allocation. Preserve
explicit cross-site transfer checks. Recheck parent liveness at admission,
disclosure and settlement. No child-specific executor, scheduler or shadow
balance. A lost worker requires reconciliation, not a replacement attempt
under a new identity. Running a child does not enable recovery of a delegated Turn.

## Erasure belongs to storage

The backend-neutral [erasure protocol](CONTINUITY.md#restartable-session-erasure)
lives in [aw-store-api](../../../crates/aw-store-api/Cargo.toml) with feature
`erasure`. The [Host adapter](../../../crates/aw-host/src/service/erasure.rs)
retains request admission, deadlines and cancellation without a reverse dependency. Keep `Erasures::open`, `inspect`, keyed `begin` and `status`, and bounded
`advance`. Host authenticates the caller; AW Store or an application implements
the native transactions. No `Agent::delete` or ambient deletion by ID.

Keep the existing shape. The improvement is its dependency and ownership
boundary, not renaming everything. The administrative calls below show the
synchronous form; adapt real persistent I/O at the [async boundary](STORAGE.md#asynchronous-storage).

```rust
let erasures = Erasures::open(&store, &authority)?;

let target = erasures.inspect(&caller, session_id)?;

let status = erasures.begin(
    &caller,
    operation,
    &target,
)?;
```

After an interruption, look up the original key. Only the current
maintenance writer advances bounded work:

```rust
let status = erasures.status(&caller, operation)?;
```

Only if that status calls for more work:

```rust
let status = erasures.advance(&writer, operation, limit)?;
```

Inspect status before advancing; stop on completion or a block that needs
intervention. `Fenced` is not `Complete`.

```text
                Storage lifecycle
                         │
                     Erasures
                    /        \
                 Store      Suppression
                            authority
```

Keep `ErasureStore` and `ErasureAuthority` separate. Their independent
failure and rollback domains are the reason the design works.

```text
Monday     Backup created
Tuesday    Conversation permanently deleted
Wednesday  Monday's backup restored
```

A tombstone inside Tuesday's database cannot prevent Monday's backup from
resurrecting the conversation. Keep stable Store lineage separate from the
current writer generation. Keep suppression independent of the protected
backup's rollback domain.

Open under quarantine, reconcile through a trusted high-water mark and enroll
before use. Block on missing or inconsistent evidence. Fence disclosure,
claims and descendants across copies before cleanup. Preserve shared assets
and permitted settlement facts. A second file in the same restore set is
insufficient. Extraction does not qualify a backend, activate restored State
or authorize a schema change.

## Deliberate exclusions

No universal `LifecycleManager`, `ExternalAgent` or `EmbeddedAgent` engine.
No separate hosted and standalone Turn machines. No generic workflow engine,
AW billing abstraction, hierarchy of child types or second durable execution
database. No compatibility layer preserving each historical method
combination. No serializable Agent snapshot, trait per callback or elaborate
typestate builder for ordinary optional settings.

Use Rust ownership, borrowing, small value types and private constructors
where they naturally express the guarantees. Prefer ordinary methods and
concrete types when there is only one meaningful implementation.

## Migration boundary

| Workstream | Outcome |
| --- | --- |
| Execution API | One bound Session and borrowed Turn configuration |
| Durable execution | One authoritative continuation mechanism |
| Live interaction | One Session driver with typed media tracks, explicit release and independent controls |
| Hooks | One decision per boundary; observations never rewrite outcomes |
| Storage lifecycle | Independently consumable erasure protocol; qualify each owner separately |
| Consumer integration | Demonstrably less execution and recovery code in a real application |

- Port the [public direct API](AUTHORING.md#one-way-to-ask-one-kind-of-result)
  and managed callers to one Turn result. Preserve the current serialized
  evidence and authorized media lifetimes; do not let a move to a common
  result lose ephemeral parts or introduce recording.
- Land execution and checkpoint changes together. Replace the seven
  [controller variants](../../../crates/aw-agent-core/src/control.rs) and the
  separate direct exchange entry with one configuration and shared continuation
  machinery. For an eligible direct journal, `agent.turn(&selection)` uses
  the same `resume` method without a mailbox. Only the managed form offers
  `run_next`. Neither form may bypass the other's ownership checks.
- Port real callers, Store and JSONL journals, owner wrappers, workers, CLI,
  examples and SDK guidance in the same change. Do not opt a backend into
  recovery merely by porting it. Remove superseded Rust paths without
  aliases or a parallel v2 family. Preserve durable formats, wire behavior,
  receipts and paid outcomes. Keep minimal, stateless and kernel builds lean.
- Storage extraction can land independently. Consumer adoption is separate.
  [Platform](https://github.com/abird-ai/abird-platform/blob/866924576eb5c07a022fad1103e4adb1cba74a79/.agents/plans/2026-w53-repository-tool-batches/README.md#deferred-ownership-changes)
  can use request-aware admission first. Keep its S1 checks, C1 resume gate,
  Store, child accounting and Z settlement. C1 still needs its verified
  retained history at the final Read, not a promise to reconstruct it.
  Keep the existing recovery path until equivalence is proved. No AW Store
  transfer is required.

Design around a single executable Agent, a bound Session, a configurable
Turn and a durable checkpoint. Claims, writer epochs, authority segments,
receipt validation, recovery fencing and execution projections remain
precisely enforced at the narrow boundaries where they matter. The outcome
should be **more capability with fewer concepts, fewer methods and less
integration code**.
