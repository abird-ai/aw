# Durable Inputs

[Plan](README.md) · [Managed Sessions](SESSIONS.md) · [Composable storage](STORAGE.md) · [Work](TODO.md#durable-inputs) · [Checks](TODO.md#durable-input-checks)

**Target design.** See the [private SQLite text profile](../../docs/SDK.md#edit-and-follow-a-native-submission)
for implemented operations and limits. A prompt should be an independently
editable, durable object **before it becomes an execution**. Reuse the existing
Input, Queue, controller and journal owners. Do not build another queue.

> An Input is durable, editable intent. A Turn is an admitted execution. A
> Journal is immutable evidence. Moving from one to the next must never lose
> work, duplicate effects or silently change what the user authorized.

This is the promise for saved and queued Inputs. A [use-once take](REALTIME.md#from-live-to-durable)
can instead enter an immediate, exclusive claim without recording the
source. It cannot masquerade as a recoverable draft. See [one conversation
from capture to reopening](README.md#ask-show-interrupt-return).

- [Caller experience](#start-with-the-caller) · [Current implementation](#what-already-exists)
- [Composition](#one-input-abstraction) · [Editing](#an-editable-collection) · [Steering](#steering-and-follow-ups)
- [Delivery](#when-editing-stops) · [Status and wait](#wait-for-my-submission) · [Pull to draft](#pull-is-a-durable-transfer) · [Attachments](#attachments-belong-to-the-input)
- [Crash recovery](#after-a-crash) · [Store capability](#one-storage-capability) · [Migration](#migration-boundary)

## Start with the caller

While the Agent is working, steer it towards a different approach. Queue
five prompts. Attach screenshots to the third and a specification to the
fourth. Move the fifth to the front. Combine two. Pull one back into the
editor. Change a follow-up into a steer. Hold future execution, close the
laptop and restart AW tomorrow.

Find the same saved prompts, in the same committed order, with the same
attachments. See exactly what was delivered, what is still editable and
what needs inspection. Nothing runs just because the queue was reopened.

The Rust below illustrates the target API. Examples are independent unless
connected explicitly. Variables such as `operation` stand for a fresh, stable
key per logical change, retained across lost replies. Return types, borrowing
and capability bounds are illustrative. Not every deployment supports every
operation.

```rust
let inputs = session.inputs();

let first = inputs
    .enqueue(Input::follow_up("Review this").attach(image), key1)
    .await?;

let second = inputs
    .enqueue(Input::follow_up("Fix the issues"), key2)
    .await?;

inputs.move_before(&second, &first, key3).await?;

let draft = inputs.pull(&first, key4).await?;
```

Meanwhile the Agent simply continues using:

```rust
let turn = session
    .turn(&selection)
    .run_next()
    .await?;
```

No special queue driver, second execution engine or duplicated transcript.
The caller does not synchronize a mailbox with a database. If a claim wins
the race with the move or pull, the edit conflicts rather than changing
the work in flight.

### Queue ordinary follow-ups

```rust
let inputs = session.inputs();

let first = inputs
    .enqueue(Input::follow_up("Review the implementation"), key1)
    .await?;

let second = inputs
    .enqueue(Input::follow_up("Write the tests"), key2)
    .await?;

let third = inputs
    .enqueue(Input::follow_up("Update the documentation"), key3)
    .await?;
```

Reorder them by identity:

```rust
let second = inputs
    .move_before(&second, &first, operation)
    .await?;
```

Modify one:

```rust
let third = inputs
    .replace(
        &third,
        Input::follow_up("Update the README and SDK examples"),
        operation,
    )
    .await?;
```

Pull one back into the editor:

```rust
let draft = inputs.pull(&third, operation).await?;
```

Or remove an unclaimed item without creating a draft:

```rust
inputs.remove(&first, operation).await?;
```

Pause or resume future admission:

```rust
inputs.hold(hold_key).await?;

inputs.resume(resume_key).await?;
```

Inspect the queue without opening anyone's attachments:

```rust
let queue = inputs.list().await?;

for item in queue.pending() {
    // Stable identity, revision, intent, position and metadata.
}
```

- Return a bounded, authorized snapshot. Distinguish saved drafts, pending
  entries, outstanding deliveries and the actual next eligible item. Text,
  filenames, previews and bytes require separate authorized reads. Never
  infer the head from the first visible row.
- References carry stable identity, scope and the relevant observed revision.
  Use the reference returned by a mutation for the next change to that item.
  A reference is neither a grant nor a live mutable pointer. A successful
  enqueue acknowledges publication, not application or a successful answer.
- `inputs.hold` stops future Turn admission; draft changes and eligible
  same-Turn controls remain possible. Stop addresses the running Turn, not
  the queue. Closing freezes new edits and delivery. `inputs.resume` only
  releases the corresponding admission hold. It cannot override another
  pause, restore gate or inspection requirement, and is not Turn recovery.

### Keep the handle usable during a Turn

```rust
let inputs = session.inputs();

let running = session
    .turn(&selection)
    .run_next();
```

Give the scoped `Inputs` handle to the UI, another task or an authenticated
client adapter. Drive `running` to completion on the original owner. Taking
the handle must not keep an immutable borrow of the Session alive for the
duration of the drive. It confers no mutable Agent access and starts no task.
The owner remains responsible for revalidation, including after a reconnect.

## What already exists

At AW `6af45d4c` the foundations are real, but split across several paths.

| Owner | Current behavior | Boundary to address |
| --- | --- | --- |
| [Staged plan](../../../crates/aw-store-sqlite/src/agent_input_plan.rs) and [Host Inputs](../../../crates/aw-host/src/service/inputs.rs) | Ordered drafts, keyed Add/Edit/Delete/Send, intent changes, revisions and compact receipts | Text bodies; staging is not submission |
| [SQLite Actor Queue](../../../crates/aw-store-sqlite/src/actor_queue.rs) | Encrypted payload custody, move, edit, discard, pull, claim and reconciliation | Only eligible unclaimed work; not a general multimodal editor |
| [Private browser controls](../../../src/web/followup_queue.rs) | Hold, resume, preview, move, edit, copy, drop, run and inspect selected follow-ups | Registered browser items and native editor items have different eligibility |
| [Steering receipts](../../../crates/aw-store-sqlite/src/actor_authority_steer.rs) | Durable same-Turn preparation and acceptance, journal proof of application | Not a reorderable list of future Turns |
| [Controller](../../../crates/aw-agent-core/src/control.rs) and [mailbox](../../../crates/aw-agent-kernel/src/message.rs) | Priority, safe boundaries, controls and exclusive claims | Live delivery, not the durable authoring API |
| [Ordered prompt parts](../../../crates/aw-agent-core/src/provider/input.rs) and [private Input media](../../../crates/aw-store-sqlite/src/input_media.rs) | Original bytes, ordered descriptors and checks for supported private submissions | Does not extend to arbitrary queued files or media steering |

Keep the distinctions that protect work today:

- [Draft operations](../../docs/SDK.md#stage-inputs-without-a-runtime)
  use `inputs_rev`, not the Agent revision. The text plan holds up to 256
  drafts. An edit can change intent, text and anchored placement together.
  Selected Send currently permits at most one steer or interrupt. Offline
  composition is not an offline Send.
- [The pending editor](../../docs/SDK.md#inspect-the-current-agents-mailbox)
  observes individual Queue revisions. Native `inputs.read_pending(&item)`
  opens a working copy of an exact editable private self-Followup. It does
  not withdraw or lock it. Save against the same revision or use `pull`
  before editing to remove it from delivery. [Browser editing](../../docs/BROWSER-WORKSPACE.md#manage-pending-browser-follow-ups)
  checks the original registration and predecessor. An arbitrary sender,
  event, retry, exact blocker or another user's Input is not editable just
  because it is visible. Preserve capacity, priority and fairness rules.
- SQLite can reopen unclaimed work. A backup of draft IDs and revisions
  alone cannot recover unavailable vault contents. The [local editor](../../../src/workspace/ui/drafts.rs)
  keeps unsaved text in memory. Neither an editable multimodal queue nor
  a crash-safe composer transfer is a shipped cross-backend guarantee.

## One Input abstraction

Use the same composition for standalone prompts, queued follow-ups, saved
drafts and eligible controls. The consumer should not have to build a web
submission, an Actor message and a separate persistence payload.

```rust
pub struct Input {
    intent: Intent,
    parts: Vec<InputPart>,
}
```

```rust
pub enum Intent {
    FollowUp,
    Steer(TurnId),
    Interrupt(TurnId),
}
```

```rust
pub enum InputPart {
    Text(String),
    Media(MediaRef),
    File(FileRef),
    Data(DataRef),
}
```

These are logical shapes, not three new serialization formats. `FollowUp`
shows the common untargeted case. Preserve the existing optional predecessor
(`Followup { after: ... }`), exact target and scheduling constraints in the
actual binding. A bare Turn number is meaningful only in its original scope.
Draft is a delivery state, not a fourth intent.

### Simple text stays simple

```rust
let input = Input::follow_up("Review the implementation");
```

### A prompt with an image

```rust
let input = Input::follow_up("What's wrong with this layout?")
    .attach(screenshot);
```

### A prompt with several files

```rust
let input = Input::follow_up("Compare these specifications")
    .attach(original)
    .attach(revised)
    .attach(notes);
```

### Fully ordered multimodal input

```rust
let input = Input::follow_up([
    Part::text("Here is the original design:"),
    Part::media(&before),
    Part::text("Here is the new design:"),
    Part::media(&after),
    Part::text("Explain the differences."),
]);
```

Ordering is meaningful. Preserve leading media, intervening text, adjacent
parts of the same kind and repeated references. Do not flatten a prompt to
a string with an unrelated attachment list.

Reuse the [ordered model I/O design](../provider-contracts-2026-12-20/MULTIMODAL.md#small-rust-surface).
`Part::text` is shorthand for a borrowed text part. `Generate` can borrow
the live parts; a saved Input must outlive the borrow. Normalize once at
ingress into bounded text and immutable, owner-scoped references. Admit the
bytes before acknowledging a durable save. The manifest's `MediaRef` denotes
retained identity, not a persisted Rust borrow. Reconstruct authorized views
only when needed. No second model request or copy of the transcript.

A typed file or data attachment is not automatically model input. Require
an explicitly supported representation, purpose and recipient. Do not
implicitly execute a file, grant a Tool filesystem access, extract text,
fetch a URL, switch providers or discard unsupported parts. A saved draft
may need a different authorized selection before it can be sent.

### Live composition

[Live tracks](REALTIME.md#one-conversation-many-tracks) are sources of
content, not new intents. Dictation edits a particular text range. A
camera and microphone can contribute one synchronized clip. A pointer
annotation refers to an exact source frame. Keep part order **and** the
[timeline within each segment](REALTIME.md#what-does-this-mean).
Do not persist a device handle, mutable URL or a “latest frame” lookup.

- For editing, delayed delivery or pull, [save authorized content](REALTIME.md#from-live-to-durable)
  into ordinary immutable references. Require the whole representation
  at every owner, including synchronization and original attribution.
- Without recording consent, a complete take can only be claimed for
  immediate use under the same authority and scheduling rules. It never
  enters editable Pending. If held or busy, report that outcome instead
  of storing or replaying it. A lost response still uses the original key.
- A [submission hook](HOOKS.md#session-input-context-and-live-media)
  sees the exact revision or sealed take. No submit hook for keystrokes,
  frames, partial transcripts or draft saves. Separate capture and
  disclosure checks apply before any external transmission.

## An editable collection

### Stage or enqueue

**Stage** saves intent without requesting delivery:

```rust
let draft = inputs
    .stage(Input::follow_up("Investigate the regression"), key)
    .await?;
```

Later **enqueue** that exact saved revision:

```rust
let pending = inputs.enqueue_draft(&draft, operation).await?;
```

Or take the common path directly to pending:

```rust
let pending = inputs
    .enqueue(Input::follow_up("Investigate the regression"), key)
    .await?;
```

Both paths use the same composition and transition checks. Publishing
selected drafts consumes only those revisions and creates their delivery
bindings and original operation receipt together. No visible half-send.
A Store-only editor can stage offline; publication needs the authorized
delivery owner. Do not wake it until the publication has committed.

### Edit content and attachments together

Today `Input::replace_parts` and `move_part` edit ordered **in-memory**
content by occurrence. The proposed persistent attachment workflow below
still needs revision-bound custody; SQLite v81 accepts one text part.

```rust
let mut draft = inputs.edit(&pending).await?;

draft.set_text("Investigate the regression in the renderer");
draft.attach(screenshot);
draft.remove_attachment(old_attachment);
draft.move_attachment_before(log, screenshot_id);

let pending = draft.save(operation).await?;
```

An edit is a local working copy of a manifest, not a lock or a second
runnable Input. `set_text` changes the simple caption, preserving the other
parts. For interleaved text use an explicit part edit or replace the ordered
body; never guess which passage to overwrite. Attachment edits address a
part occurrence, not all references with the same digest. The same editor
can change a saved draft without submitting it.

Save checks the original revision, scope, editor, authorizations, custody
and current state and commits the replacement atomically. If somebody
else edited or claimed the Input first:

```rust
Err(Error::Conflict(...))
```

Keep the local work available for comparison. Refresh the observed state;
do not silently overwrite, retarget, resubmit or rebase a conflicting edit.
A move preserves provenance. A content edit records the actual editor and
must not inherit unverified author labels, even for identical text.

### Reorder by identity

```rust
inputs.move_before(&third, &first, before_key).await?;

inputs.move_after(&first, &second, after_key).await?;
```

Not an index operation:

```rust
queue.move_item(3, 0)
```

Indexes become stale as soon as another client edits the queue or the Agent
consumes something. Check the moved item and the observed anchor in one
transaction. Preserve sender sequence, priority class, exact target and
predecessor constraints. An anchored move should not copy payload bytes or
mint a new delivery. It changes the moved item's revision, not its anchor's.

Order inside an editable class is not a promise to bypass the scheduler.
Reflect blockers, holds and actual eligibility without disclosing hidden
payloads. Reordering cannot jump an outstanding uncertain delivery.

### Commit a batch atomically

```rust
let mut edit = inputs.edit_queue().await?;

edit.move_before(&third, &first)?;
edit.replace(&second, updated)?;
edit.remove(&fourth)?;

edit.commit(operation).await?;
```

An edit session records a bounded proposal against one observed snapshot.
Validate the complete proposed result, including all touched revisions,
anchors, permissions, order, quotas and attachment references. Apply the
whole batch or none of it. Do not hold a database transaction across user
interaction.

Drag-and-drop, multiple selection, bulk editing, merging and splitting
prompts should compose from the same operations. A merge or split retires
the selected editable revisions and creates the replacements together,
preserving provenance, part order and restrictions. No hidden duplicate
submission. Reject incompatible owners, targets or scheduling constraints.
Do not promise atomic edits across unrelated Stores.

## Steering and follow-ups

**Share composition, not execution semantics.**

| Intent | Delivery |
| --- | --- |
| Follow-up | Request a new Turn when eligible, preserving any required predecessor |
| Steer | Influence an exact running Turn at a permitted execution boundary |
| Interrupt | Request an explicit intervention against that exact Turn |
| Saved draft | Retain the intended delivery mode; request nothing yet |

```rust
let input = Input::steer(
    active_turn,
    "Don't change the public API.",
);

inputs.enqueue(input, operation).await?;
```

Same composition, if the complete route supports it:

```rust
let input = Input::steer(
    active_turn,
    "Use this screenshot as the reference.",
)
.attach(screenshot);
```

An interrupt uses the same exact targeting:

```rust
let input = Input::interrupt(active_turn, "Pause the rollout and reassess.");
inputs.enqueue(input, operation).await?;
```

These are not disguised high-priority follow-ups. A control may go
straight from preparation to exclusive delivery without a publicly editable
pending interval. The existing text path does not support the screenshot
example. Before extending it, require Core, Host, storage, worker transport,
policy, selected adapter and model to preserve the ordered parts and exact
authority boundary. Otherwise refuse explicitly before handing anything off.

### Change intent before delivery

```rust
let mut draft = inputs.edit(&pending).await?;

draft.set_intent(Intent::Steer(active_turn));

draft.save(operation).await?;
```

- On a draft, update the intent only. Check authority for the old and new
  intent; permission to contribute or submit a follow-up is not Control.
- On eligible published work, changing intent means **atomic withdrawal
  and newly authorized submission**, not rewriting the original Send
  receipt. Preserve the old identity and link the replacement. Exclude a
  simultaneous claim. If the route cannot guarantee the transition, refuse
  it; offer a durable pull and a separate explicit submission instead.
- If the Turn finishes, never retarget the steer or silently turn it into
  a future prompt. Preserve provably unsent work as a draft or expired
  intent for review. If delivery may have begun, inspect the original facts.
- Keep [control publication](../../docs/SDK.md#recover-a-same-turn-steer-or-interrupt)
  fenced against live Steps. Commit before the Runtime can expose the update.
  Acceptance is not incorporation. Only an exact journal boundary proves
  application; even that does not prove the model answered the control.
  A missing boundary alone does not prove non-delivery.
- Stop, pause, approval, question replies and notifications keep their own
  semantics. A full prompt queue must not prevent authenticated Stop.
  Never let an edit change an accepted answer, grant or execution receipt.

## When editing stops

**Pending intent is editable. Execution history is immutable.**

```text
                         Draft
                           │
                        Submit
                           │
                           ▼
                        Pending ◄──── Edit / Reorder
                           │
           ┌───────────────┼───────────────┐
           │               │               │
          Pull           Remove           Claim
           │               │               │
           ▼               ▼               ▼
         Draft          Removed         Claimed
                                           │
                                        Admission
                                           │
                                           ▼
                                        Accepted
                                           │
                              ┌────────────┴────────────┐
                              │                         │
                          Applied                  Uncertain
                              │                         │
                           Settled                  Inspect
```

This is a public projection, not a universal database enum. A draft can be
removed without submission. A control can skip Pending. Uncertainty can
arise at *any* handoff, including a lost claim or commit acknowledgement.
Do not wait for a visible `Accepted` state to freeze edits. For a follow-up,
execution and settlement refer to its witnessed Run; for a steer, application
refers to incorporation into the original Turn.

| Operation | Draft | Eligible pending | Claimed | Executing |
| --- | :---: | :---: | :---: | :---: |
| Edit text or attachments | ✓ | ✓ | — | — |
| Reorder | ✓ | ✓ | — | — |
| Change intent | ✓ | Conditional | — | — |
| Pull into composer | Already draft | ✓ | Proven recovery only | — |
| Remove | ✓ | ✓ | — | — |
| Stop execution | — | — | Separate control | Separate control |

### One logical Input, exact delivery receipts

1. **Compose.** Bind the owner, Session, branch, origin, author, intent,
   target and ordered part identities. Keep the authoring ID stable through
   ordinary revisions. Keep content identity, plan revision, Queue revision,
   Agent revision, operation key and execution claim distinct. The facade
   carries the appropriate fences; the durable owner checks them.
2. **Publish.** Authorize the exact revision and original recipient. Keep
   the existing mapping from draft to published Queue or control receipt;
   a common API does not make their IDs interchangeable. A later edit
   cannot change what an old key published or authorize running the edit
   under an old automatic-delivery decision.
3. **Claim.** Select the true next eligible revision under the original
   scheduling constraints. Check live binding, current writer and authority.
   Atomically take exclusive custody against edit, removal and competing
   claim. A wake is a hint, not a second order or permission to dispatch.
4. **Admit.** The [managed Turn](SESSIONS.md#one-journal-owner) verifies the
   actual envelope once. Bind the exact claimed revision, manifest, input
   attribution, effect scope and original execution claim at journal Begin.
   Link delivery to its own Run, never the latest Run by position. No
   transaction spans a provider call or Tool effect.
5. **Settle.** Retain original evidence even after a conflict, cancellation
   or payment. Advance only on the authorized disposition, not on a lost
   worker, timeout, status refresh or accepted command. New work cannot
   bypass unresolved effects. Explicit checkpoint resume consumes **no**
   queued Input and does not repeat the original Begin.

A [persistent specialist](COMPOSITION.md#continuing-an-existing-specialist)
uses this same delivery path. Pin the exact submitted Input and resulting
Turn to the caller's Tool proposal. A queue acceptance is not an answer;
another caller's later Turn cannot satisfy this request.

Each mutation key identifies one operation under the original caller and
target. Bind the exact request, selection, revisions and content. Same key
and same intent recover the original receipt under current disclosure;
different intent conflicts. A receipt is not a fresh edit token. Never drop
a protection because the client lost a response. A delayed successful reply
can describe a revision that has since been retired.

## Wait for my submission

A queue position is not an execution handle. The lesson from
[Pi Durable](AUTHORING.md#pi-keep-the-loop-small-and-the-submission-addressable)
is to let callers await the **exact submitted Input**. The value returned
by `enqueue` or `enqueue_draft` already identifies it. No separate
correlation ID or shared Event consumer required.

Here a separate owner drives the Session:

```rust
let pending = inputs
    .enqueue(Input::follow_up("Check the build"), key)
    .await?;

let current = inputs.status(&pending).await?;

let outcome = inputs.wait(&pending)
    .cancel_on(&leave_view)
    .await?;
```

If the disposition includes a Turn, display that reference:

```rust
if let Some(turn) = outcome.turn_ref() {
    show_turn(turn);
}
```

For example, another caller's build finishes first. Yours moves up
the queue, waits for review and outlives the window where you submitted
it. Leaving the view cancels observation, not execution. On reconnect,
recover your submission, inspect the pending decision or result, and
wait again if needed. No polling the latest Turn and hoping it belongs
to your request.

After losing the reply, recover the **original** publication under current
access. The private SQLite client can inspect a single native self-Send
by key without reconstructing an edit token. `receipt` returns the original
`Submission` directly if a local handle is needed. In the terminal,
[`/pending delivery KEY`](../../docs/CLI.md#manage-a-pending-follow-up)
checks both original operations and the same disposition in one snapshot.
`/pending show KEY` still describes the publication, not a refreshed claim.

```rust
let current = inputs.status_keyed(&original_key).await?;
let outcome = inputs.wait_keyed(&original_key).cancel_on(&leave_view).await?;
```

- **Identity.** Bind the original target and publication to the submitted
  content revision and, once admitted, the exact Run and Turn. Order-only
  moves change edit fences, not the submitted content. Content replacement
  supersedes the old wait; follow the returned replacement explicitly.
  Do not report that a new version answered the old question. A batch has
  one result per submitted member, not a guessed first child.
- **Observation.** `status` reads the current authorized disposition.
  `wait` uses the same projection, a consistent sample and bounded wakes
  with rechecks. Return on settlement, withdrawal, supersession, rejection,
  expiry or a condition requiring caller intervention or reconciliation.
  Expose the actual reason, not a Boolean success. A pending approval can
  be inspected and answered separately, then wait again. Held or queued
  status is not settlement. Expired evidence is not proof of non-start.
- **Content.** Return references and status, not hidden answers or bytes.
  A Turn reference identifies work even if it failed. An applied steer
  identifies its original target, not a new answer. Read any released
  result through its owner with fresh disclosure checks.
- **Independence.** Waiting neither drives nor holds the queue lock.
  Cancelling the wait detaches the observer; it cannot withdraw, Stop or
  refund work. Avoid waiting on a Session only this same task can drive.
  Reuse [watch](REALTIME.md#watch-without-driving) for progress and the
  [specialist result path](COMPOSITION.md#one-call-from-proposal-to-result)
  for delegated submissions. No new task or durable log per waiter.
- **Answer selection.** Where supported, bind the checked
  [schema](AUTHORING.md#typed-answers-without-prompt-engineering) at
  publication, e.g. `Input::follow_up(text).schema(&review)`. This is
  a delivery option, not another content part or intent. Freeze it in
  the delivery identity; replacing it requires a new authorized revision.
  The worker may not infer the contract from the current UI. A missing
  codec, store or worker capability rejects publication before dispatch.

## Pull is a durable transfer

At the design baseline, the SQLite [native pull](../../../crates/aw-store-sqlite/src/actor_queue.rs)
verifies the text, commits retirement and can remove the vault payload
before returning a string. The composer then receives it in memory. This
prevents execution, but a crash after retirement and before the editor
saves the text can lose the user's only editable copy. The browser's
separate copy and retirement checks are not a durable draft handoff either.

The native SQLite text client now commits a private-audience staged Agent
draft with retirement, keyed by the observed Queue ID and revision. Lost
replies reopen the unchanged draft. `pull_head` reselects the eligible
head in that transaction, but requires an observed reference. No blind
empty-pop receipt in v81. [Actual API](../../docs/SDK.md#edit-and-follow-a-native-submission).
The following remains the wider target contract:

```rust
let draft = inputs.pull(&pending, operation).await?;
```

```text
Begin transaction

    Verify exact pending revision
    Verify ownership and edit authority

    Transfer content and attachment custody
    from Pending to Draft

    Retire pending delivery
    Record operation result

Commit
```

The result is a reference to an independently recoverable **unsent draft**,
not just a returned string. Create or transfer its durable manifest and
references in the same commit as retiring that exact pending delivery.
If the transaction fails, the original item stays pending. If it succeeds
but the response is lost, the original operation identifies the saved
draft. Do not delete the last content reference between those steps.

```rust
let content = inputs.read(&draft).await?;
```

The crash-safe equivalent of popping an item off the queue:

```rust
let draft = inputs.pull_next(operation).await?;
```

`pull_next` selects and transfers the actual eligible head in one owner
operation. If no work exists, return an explicit empty result. If a hidden,
protected or unsettled head blocks transfer, do not skip it or reveal its
contents. Replaying the key recovers the same result, **never the next
prompt**. Use `pull(&observed, key)` when the user selected a specific row.

| Gesture | Durable effect |
| --- | --- |
| Preview / copy | Read under current access; original delivery unchanged |
| Edit | Replace a still-editable revision; do not take it out of its queue |
| Pull | Retire pending delivery and retain one unsent draft atomically |
| Remove | Retire eligible work without creating a draft; apply retention rules |
| Recover | Only with proof that the exact abandoned claim never started |
| Reconcile | Close a witnessed delivery; never recreate an unanswered prompt as runnable |

### A lost reply must not pop twice

Suppose A and B are pending. A client calls `pull_next` and disconnects.
After reconnecting to the **same** owner and branch, look up the original
key. This is an inspection of the existing mutation receipt, not another
mutation or a new operation log:

```rust
let inputs = store.inputs(&access, &session_id, &branch_id)?;
let receipt = inputs.receipt(&original_key).await?;
if let Some(draft) = receipt.pulled_draft()? {
    let content = inputs.read(&draft).await?;
    // Offer the recovered draft. Do not enqueue it.
}
```

If the transfer committed, return the original draft reference for A.
B is still pending. If the draft has since changed or access was revoked,
the read may fail; this never selects B. An empty selection is a recorded
outcome, not the absence of a receipt. Missing or ambiguous evidence needs
inspection, not a fresh head-relative command. Use the observed-item form
to guarantee a specific selection.

Never overwrite a newer composer draft. Offer the pulled draft separately.
Treat recovered text literally, even if it looks like an editor command.
Private composer autosave is explicit, scoped and visibly acknowledged.
Restore the last **saved** revision, not a promise about unsaved keystrokes.
A saved working copy must not create a second runnable item.

## Attachments belong to the Input

Do not persist this as the content of a queued screenshot:

```rust
PathBuf::from("/home/user/Desktop/screenshot.png")
```

The original may be replaced or gone tomorrow. Import once under explicit
read authority and capture the immutable bytes:

```rust
let screenshot = store
    .attachments(&access)
    .import_file(path)
    .await?;
```

```rust
let input = Input::follow_up("Review this screenshot")
    .attach(screenshot);
```

The Input owns an ordered manifest of references:

```text
Input #42
│
├── Text: "Compare these images"
├── Attachment: image A
├── Text: "with this one"
└── Attachment: image B
```

- Stable identity, verified content digest, media or content type, byte
  length, source and ownership restrictions, optional protected display
  metadata, retention and disclosure policy. Keep names private by default.
  **A digest identifies bytes; it does not grant access.**
- Bounded admission for each part, total bytes, count, manifest and owner
  quota. Validate actual formats and selected capabilities. Keep the
  [private prompt](../../docs/BROWSER-WORKSPACE.md#attach-media-to-a-private-prompt)
  distinction: history labels are not the original bytes or permission
  to send those bytes on another Turn.
- Editing text, reordering or pulling must not rewrite the payload. Share
  immutable content only within permitted ownership boundaries. Do not
  copy base64 into every revision, receipt, log or event. No ambient path
  reopen, network fetch or global cross-tenant content lookup.
- For external storage, prepare and verify the immutable upload first.
  Protect it against collection until the owner commits the exact manifest
  and reference transfer. Expose only complete committed revisions.
  Abandoned preparations can be reclaimed after proving inactivity and
  absence of references. Retry cleanup, not submission, on cleanup failure.
- Check current read and send authority, writer, source, target, retention,
  model and ordered-part support at disclosure and dispatch. If content is
  missing, changed, revoked or unsupported, hold the exact item with an
  actionable reason. No text-only fallback. Editing to remove it is an
  explicit new revision, not an implicit retry.
- Erasure fences previews, draft recovery, pending claims and downloads.
  Preserve shared assets and required settlement records. Removing an item
  is not [tree erasure](SESSIONS.md#erasure-belongs-to-storage) or proof of
  physical destruction. Do not let restore resurrect suppressed content.

## After a crash

| State at interruption | On reopening |
| --- | --- |
| Saved draft | Restore its exact committed content, intent and attachment order |
| Pending follow-up | Restore the exact committed revision, position and constraints |
| Edit in progress | Keep the last commit and any independently saved private working copy |
| Reorder, merge or split | Either the old collection or the entire committed change |
| Upload in progress | Expose committed manifests only; reclaim abandoned preparations safely |
| Pull to composer | Either still pending or available as one unsent durable draft |
| Submission acknowledgement lost | Inspect the original keyed outcome, not the latest row |
| Claimed, proven unstarted | Allow explicit recovery to unsent custody under the authorized owner |
| Claimed, possibly started | Fence further dispatch and inspect original admission and effect evidence |
| Steer accepted, application uncertain | Inspect the original Turn and exact authority segment; do not redirect |
| Model or Tool may have run | Reconcile; never automatically repeat the effect |
| Turn completed, settlement reply lost | Recover the original witnessed result and settlement evidence |
| Eligible Read checkpoint committed | Explicitly resume the original Turn under its own claim and checks |

Restoring the queue and authorizing execution are different operations.

```rust
let inputs = session.inputs();

let pending = inputs.list().await?;
```

This lookup never starts a Turn. Restore admission holds and blockers.
A reconnect does not grant a replacement writer permission to run an
edited prompt. Preserve existing, explicitly authorized live delivery for
unchanged work; restarting is not itself authorization. Require the exact
current owner and policy before any subsequent delivery. A restored backup
remains [quarantined](../restored-state-authority/TODO.md) independently
of ordinary process restart.

An attached Input does not expand the [Read checkpoint contract](SESSIONS.md#checkpoint-completed-work-not-a-future-send).
Media, steering across the cut and uncertain effects remain excluded until
separately qualified. A recovered draft is not a resumed Turn.

## One storage capability

Add a backend-independent capability to the [Store design](STORAGE.md#capabilities):

```rust
pub trait InputStore {
    // Durable input composition and ownership operations.
}
```

Alongside the other capability groups:

```text
SessionStore
InputStore
CoordinationStore
ErasureStore
```

An application with a Store should not have to adopt Host just to edit
durable Inputs:

```rust
let inputs = store
    .inputs(&access, &session_id, &branch_id)?;
```

A managed Session with that capability exposes the same scoped handle:

```rust
let inputs = session.inputs();
```

The constructor binds scope, not a permanent grant. A Store-only handle
can inspect or compose where authorized. It cannot invent a live controller
or send a steer without its owner. Static callers require the capability;
dynamic callers check support before use. Direct `agent.prompt(...)`
remains independent of queues and persistence.

```text
                        Application
                              │
              ┌───────────────┴───────────────┐
              │                               │
           Inputs                         Controller
              │                               │
       ┌──────┴──────┐                  Live execution
       │             │                    authority
     Drafts       Pending                     │
       │             │                        │
       └──────┬──────┘                        │
              │                               │
         Attachments                          │
              │                               │
              └───────────────┬───────────────┘
                              │
                           Session
                              │
                            Agent
                              │
                             Turn
                              │
                         Invocation
                              │
                          Journal
                              │
                         Checkpoint
```

The diagram shows ownership, not a mandatory pipeline. Attachments and
checkpoints are optional. The journal participates throughout execution.
The runtime mailbox is an internal delivery mechanism, not an authoritative
second copy of the user's queue.

```text
                   Shared persistence semantics
                                │
          ┌──────────┬──────────┴───────┬────────────┐
          │          │                  │            │
        SQLite     JSONL           PostgreSQL    Custom Store
```

| Concept | Responsibility |
| --- | --- |
| Agent | How work is executed |
| Session | The bound execution context |
| Input | What the user wants done |
| Inputs | Composition, ordering and pending delivery |
| Attachment | Durable content custody |
| Controller | Live execution and intervention |
| Turn | One admitted unit of execution |
| Invocation | One model invocation, not necessarily one physical send |
| Journal | Immutable execution evidence |
| Checkpoint | Verified continuation position |
| Store | Durable persistence |

### Backend targets

**Proposed support after qualification, not current behavior.** A check
does not authorize a caller. In particular, collaborative editing still
requires current membership, permission for both old and new intent and
authority over the other author's work.

| Capability | JSONL | SQLite | PostgreSQL |
| --- | :---: | :---: | :---: |
| Persistent drafts and pending prompts | ✓ | ✓ | ✓ |
| Edit and reorder | ✓ | ✓ | ✓ |
| Crash-safe pull | ✓ | ✓ | ✓ |
| Ordered media manifests | ✓ | ✓ | ✓ |
| Exact submission receipts | ✓ | ✓ | ✓ |
| Single-owner crash recovery | ✓ | ✓ | ✓ |
| Concurrent writers | — | Coordinated | ✓ |
| Collaborative queue editing | — | Conditional | ✓ |

| Backend | Candidate attachment custody and commit boundary |
| --- | --- |
| JSONL | Explicit protected companion directory and qualified single-owner logical commits; a transcript alone is insufficient |
| SQLite | Protected immutable content or native database storage; retain local locking and one native transaction |
| PostgreSQL | Native binary storage or application-owned immutable objects; enforce scope, generation and revisions in the transaction |
| Custom Store | Original application artifact custody and journal; reuse transitions without a second queue |

JSONL v1 does not acquire mutable queue semantics by appending ordinary
conversation messages. Require explicit format approval, torn-write handling,
durability before acknowledgement and qualified vault or content custody.
SQLite v81 remains fresh-only. Withhold any capability the owner cannot
prove. No new database, automatic upgrade or backend enrollment here.

For [Abird Platform](STORAGE.md#abird-platform), keep the application's
operation, authority, artifacts, accounting and transaction. Persist each
fact once. The same transition checks should serve an AW-managed backend,
an application-native transaction and a journal over existing tables.
Do not require a synchronized AW queue or a cross-database commit.

## Migration boundary

1. **Design the boundaries together.** [Sessions](SESSIONS.md) bind one
   execution owner. [Storage](STORAGE.md) supplies atomic operations.
   Inputs own editable intent up to the exclusive handoff. Preserve real
   Actor, controller, provider and journal constraints, including private
   input attribution and source checks.
2. **Prove the text path first.** Reuse the staged plan, encrypted Queue,
   existing control receipts, fairness and live owner. Unify the public
   operations and close the pull-to-composer gap without replacing the
   execution engine. Keep protected and ordinary work distinct.
3. **Extend composition.** Share the ordered manifest and immutable content
   path. Qualify queued follow-ups before enabling media at same-Turn
   boundaries. Keep unsupported transports explicitly unavailable.
4. **Port actual callers.** Terminal, browser, native, RPC and SDK use the
   same operations. Keep capability negotiation, current grants, durable
   identities, original mutation receipts and wire behavior. A deliberate
   Rust source break is not permission to rewrite State, change schemas,
   drop old readers or break existing clients.
5. **Qualify each owner.** Reuse the [storage rollout](STORAGE.md#rollout).
   Keep production recovery, erasure, downstream adoption and distribution
   decisions independent. See [live work and checks](TODO.md#durable-inputs).

No parallel web and TUI queues, sidecar scheduler, generic message broker,
text-only queue with attachment metadata bolted on, or new per-gesture
persistence engine. Keep the common case as simple as `session.inputs()`
and `session.turn(&selection).run_next()`.
