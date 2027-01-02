# Execution hooks and lifecycle events

[Plan](README.md) · [Sessions](SESSIONS.md) · [Inputs](INPUTS.md) · [Realtime](REALTIME.md) · [Work](TODO.md#execution-hooks) · [Checks](TODO.md#hook-checks)

**Target design.** See [native selectors](../../docs/SDK.md#gate-an-action-and-observe-its-result)
for the implemented subset. A small authoring surface
over the existing execution owners. Users should be able to review writes,
add context, wait for a human, run a completion check or notify another
application without replacing the Agent loop.

> Before an action, a hook may influence only the decision still open.
> After an action, an event reports what actually happened. No callback
> can rewrite a receipt, manufacture permission or prevent Stop.

- [Caller API](#start-with-the-caller) · [Current AW contracts](#build-on-what-ships)
- [Typed decisions](#one-flow-two-verbs) · [Lifecycle coverage](#lifecycle-catalog)
- [Completion](#finishing-is-not-stopping) · [Ordering](#ordering-and-failure)
- [Commands and extensions](#command-and-extension-adapters) · [Recovery](#recovery-and-replay)
- [Codex and Claude Code comparison](#reference-crosswalk) · [Rollout](#delivery-order)

## Current implementation

- [Native SDK selectors](../../docs/SDK.md#gate-an-action-and-observe-its-result)
  use the original control and Tool gates. Logical attempt preparation is
  distinct from physical sends. Whole-answer release currently requires
  direct local text without Tools, journal or worker. Runtime deferral
  preserves participant evidence through the one-shot continuation.
- [Native HTTP](../../docs/SDK.md#meter-http-attempts) checks a metadata
  veto before final dispatch checks and observes first poll and outcome
  for generation and standalone Responses compaction.
- [Independent private SQLite Asks](../../docs/SDK.md#review-one-private-action)
  expose the exact enrolled action and original policy decision, not
  browser or provider approvals. `with_child` composes explicitly bound
  reviewers and verifies each private path on display and decision.
  The original executor retains consumption.
- The broader catalog, other review owners, live media, durable command
  delivery and attributed follow-ups below remain target behavior. Never
  infer support from the presence of a selector at another boundary.

## Start with the caller

Examples are proposed Rust unless marked current. `before` selects a typed
decision; `on` subscribes to a fact. They are registration methods, **not**
new hook return verbs. Selectors belong to the subsystem that can actually
make the decision or attest the outcome.

### Protect writes and observe results

```rust
let hooks = Hooks::new()
    .before(tool::call().writes(), review_write)
    .before(media::transmit().screen(), check_recipient)
    .before(turn::finish(), verify_completion)
    .on(tool::finished(), show_result)
    .on(turn::finished(), show_summary);

let controller = controller.with_hooks(hooks)?;
let mut session = controller.attach(agent, journal, verify_input)?;
```

Two simple registration methods:

- **`before`** — review, restrict, transform or defer an eligible pending decision.
- **`on`** — observe something that actually happened.

Cover Session, Input, model, Tool, approval, child Agent, Job, compaction,
media, completion and recovery lifecycle events while retaining AW's
existing `Next`/`Defer` semantics.

Read the example as one policy for the [shared-window conversation](REALTIME.md#ask-about-what-you-see).
Use the [same controller binding](README.md#ask-show-interrupt-return), not two attachments:

1. `check_recipient` receives the authorized source and destination before
   the first screen byte leaves the approved boundary. Refusal withholds
   transmission. A later Tool or completion gate is too late for this.
2. If the answer only explains the jump, there is no write to review.
   If the user asks for a fix and the Agent proposes a write, `review_write`
   inspects that proposal. Continuing is not a grant or an approval.
3. `show_result` observes the actual Tool outcome. If the model asks for
   another round, the first receipt still stands. A failed notification
   never retries the write.
4. `verify_completion` checks a normal finish candidate. Whole-answer
   review means withholding playback and display until release. A user
   interrupt bypasses normal finish review, not factual settlement.
5. `show_summary` reports the final disposition, even when no answer was
   accepted. It does not infer completion from text, silence or disconnect.

Registration order applies to handlers **at the same decision**, not the order
of the lifecycle. All three gates and both observers are attached once.
The controller binds each to its actual owner. This example requires a
Host that can enforce media disclosure as well as Agent decisions. Never
silently ignore an unsupported required gate.

### A write gate and its observer

```rust
fn review_write(cx: Gate<'_>, call: ProposedCall<'_>) -> Result<HookFlow<ToolDecision>> {
    if call.touches_protected_source()? {
        return Ok(cx.deny("This source is read-only"));
    }
    Ok(cx.next())
}

fn show_result(event: ToolFinished<'_>) {
    progress(event.call_id(), event.status());
}
```

The predicate uses authorized, validated resource metadata, not a regex
over model text. If the actual scope cannot be proved, refuse or request
review. Passing a hook means **continue checking**, never “approved”.
The Tool still checks the resolved source at execution. A failed observer
cannot turn a successful write into a retry.

### Add context at the point it is useful

```rust
let hooks = Hooks::new()
    .before(context::prepare(), |cx, context| {
        let note = guidance.for_task(context.task_kind())?;
        Ok(cx.prepend_system(note))
    });
```

An explicitly selected handler can propose bounded system context. It
cannot edit the user's Input, replace history, reveal hidden messages or
grant a Tool. Record the exact effective contribution and source where
required. Scope it to this preparation; do not append it to the transcript
again for every retry. Retrieval itself needs authority.

### Match one operation, not every string

```rust
let hooks = Hooks::new()
    .before(tool::call().named("write"), check_patch)
    .before(tool::call().mcp(&server, &operation), review_remote)
    .on(tool::finished().failed(), record_failure)
    .on(job::settled(), update_status)
    .on(approval::requested(), notify_reviewer);
```

A name is a convenience filter on an already resolved, permitted identity.
Prefer effect class or exact registered source and operation. A display
alias, similarly named MCP Tool or unknown process is not the same target.
Resolve ambiguous names explicitly. No callback gets a broader grant by
matching more things. A filter is not a sandbox or an authorization check.

### Keep simple Agents simple

```rust
let turn = agent.prompt("Explain the change").await?;
```

No registry setup when hooks aren't needed. A standalone Agent can select
only hooks it can honor. For example, a direct native Tool gate with
the [current builder](../../docs/SDK.md#port-a-rust-host):

```rust
let agent = Agent::builder()
    .model(provider, options)
    .hook(review_write_hook)
    .build()?;
```

Keep the existing single-hook path. Build a set only for composition.
A managed binding resolves the selected definitions once to the original
Agent, controller, Host services and observers. Reject a missing required
owner, unsupported selector, conflicting ID or duplicate installation
before activation. Do not attach a second copy in the worker. No global
mutable list, hidden background runtime or blanket lifecycle manager.

### Author a command hook without writing Rust

Illustrative trusted configuration, not a current file format:

```toml
[[hooks]]
id = "review-writes"
before = "tool.call"
match = { effect = "write" }
command = ["/opt/team/bin/review-write"]
timeout_ms = 1500

[[hooks]]
id = "notify-on-finish"
on = "turn.finished"
command = ["/opt/team/bin/notify"]
timeout_ms = 1000
```

The host binds these definitions to reviewed executable identities and
explicit permissions. Arrays are literal arguments, not interpolated shell
commands. The same selectors, scopes and validation apply as in Rust.
See [command adapters](#command-and-extension-adapters) for the response
contract and trust boundary.

## Build on what ships

At AW `6af45d4c`, this is **not** a greenfield hook implementation.

| Current owner | What to retain |
| --- | --- |
| [Kernel Hook contract](../../../crates/aw-agent-kernel/src/hook_contract.rs) | Typed stages; Observe, Transform and Gate capabilities; `Next` and `Defer` |
| [Agent Hook](../../../crates/aw-agent-core/src/extension.rs) | One `on_hook` callback; Turn, Input, Prompt, ToolCall, ToolResult and auxiliary Step; validate against the original event |
| [Runtime hooks](../../../crates/aw-agent-core/src/hooks.rs) | Addressed Message handling, bounded ordered dispatch, owner-issued continuations, deadlines and cancellation |
| [Hook registry](../../../crates/aw-agent-core/src/hook_registry.rs) | Exact definition, source and revision; publication is not selection |
| [Agent events](../../../crates/aw-agent-core/src/agent.rs) and [Host Events](../../../crates/aw-host/src/service/events.rs) | Permitted progress and durable facts, not retroactive vetoes |
| [Hosted execution](EXECUTION.md) | Original owner retains policy, grants, journal and checks, even when the driver lives in a worker |

Current SDK example, **not** the proposed shorthand:

```rust
let key = registry.install("example-policy", "v1", Some(0), &PolicyExtension)?;
let builder = builder.shared_hook(registry.snapshot()?.hook(&key)?);
```

[Agent and Runtime Hooks](../../docs/SDK.md#migrate-agent-and-runtime-hooks)
are different interception points. Native Agent hooks opt into Turn/Input
admission; Context, Tool and auxiliary Step are the normal default stages.
An Agent Input gate cannot rewrite admitted text. A Runtime pre-commit
message transform is not authority to mutate a saved revision. Runtime
notifications are observe-only. Neither can consume, rewrite or defer
authenticated cancellation.

Existing native provider and process hooks have narrow integrations, not
universal network or spawn coverage. Existing ABI and process offers do
not acquire all new selectors or ports automatically. Keep the actual
[registry activation contract](../../docs/SDK.md#install-a-compiled-in-extension-and-select-a-hook).
Expose gaps explicitly; do not label them as implemented because there is
an event with a similar name.

## One flow, two verbs

```rust
pub enum HookFlow<M> {
    Next(Option<M>),
    Defer(Continuation),
}
```

Keep this kernel algebra. `ToolDecision` here is the checked Tool-stage
proposal, not a permission. The typed `Gate` helpers only construct
legal outcomes for their selector. They do not add a third verb, a new
approval engine or a giant enum of optional fields.

| Author action | Meaning at the existing owner |
| --- | --- |
| `cx.next()` | `Next(Some(...))` with the unchanged checked candidate |
| `cx.prepend_system(note)` | Next with a bounded context contribution, only at an authorized context stage |
| `cx.revise(args)` | Next with a candidate argument revision, not a replacement historical proposal |
| `cx.redact(visible)` | Next with a permitted projection, never a changed factual Tool receipt |
| `cx.deny(reason)` | Stop the current proposal where veto is supported, using the existing consumed/denied path and a bounded reason |
| `cx.defer(request)` | Park at an allowed decision using the owning Runtime's one-shot continuation |
| `on(..., handler)` | No decision result. Observe a released fact. Use authorized durable delivery for external work. |

Prefer borrowed immutable views and a small typed change. No serialization
or cloning the transcript to inspect a name. Expose only actions legal at
that point: a notification has no veto handle, a final outcome cannot be
changed into success and a context handler cannot spawn a process through
its view. An invalid response is an error, never an implicit allow.

### Review a changed Tool call

```rust
let hooks = Hooks::new()
    .before(tool::call().named("format"), |cx, call| {
        let args = restrict_to_workspace(call.arguments()?)?;
        Ok(cx.revise(args))
    })
    .before(tool::result(), |cx, result| {
        Ok(cx.redact(public_projection(result.visible())?))
    });
```

The original provider call is already evidence. Follow the existing
[batch proposal path](../../../crates/aw-agent-core/src/agent/services/batch.rs):
validate envelope, schema, exact identity, effect and revision policy.
Recompute resource scope, source bindings, budgets, preflight and approval
against the final candidate. Commit `ToolRevised` evidence before effect.
No silent retarget, switch of Tool, hidden grant or reuse of an approval
for different arguments. A later hook cannot launder a prior invalid edit.

A result hook sees the permitted view of a **recorded** outcome. It can
restrict what is sent onward, not change status, usage, truncation or the
receipt. If a required projection fails, withhold the next disclosure;
never rerun the Tool. An edit suggestion for a queued prompt must instead
use [the Input revision and authoring checks](INPUTS.md#an-editable-collection).

### Ask once and wait safely

```rust
let hooks = Hooks::new()
    .before(approval::request(), |cx, request| {
        if request.needs_designated_reviewer() {
            return cx.defer(request.review_with(&team)?);
        }
        Ok(cx.next())
    });
```

The owner issues the continuation; the hook cannot invent a key. Bind to
the exact operation, stage, candidate, authority generation, writer,
reviewer and deadline. Release locks while waiting. Allow only the original
authorized reply, once, then validate and resume the same chain. Recheck
current authority immediately before effect. A deferral is not itself
approval. A real permission grant still needs the original authenticated
approval service and exact evidence.

A stale, late, duplicate, forged or nested continuation cannot run the
action. Timeout, revocation, Stop and owner loss invalidate the live wait.
Direct Agents without the port must refuse required deferral, not proceed.
A pending human decision, a deferred callback and a durable Read checkpoint
are different things. Never persist a callback pointer or treat it as
authority to resume after restart.

### Review pending actions

A hook can ask for review. A reviewer should not have to replay an
Event stream or parse Tool text to find the pending actions.
Use an [independent scoped client](SESSIONS.md#bind-only-what-the-caller-needs)
of the actual approval owner:

```rust
let approvals = session.approvals();

let page = approvals.pending().await?;

show_requests(page.items());
```

After an authenticated user selects the exact displayed request and
chooses to approve it once, submit that decision. Here `request` is the
reference retained from the displayed page, not a newly fetched row
(`let request = selected_request(&page)?;`). The two decisions below
are mutually exclusive:

```rust
let receipt = approvals
    .decide(
        request,
        ApprovalDecision::ApproveOnce,
        decision_key,
    )
    .await?;
```

Alternatively, if the user declines, send only the denial:

```rust
let receipt = approvals.decide(request, ApprovalDecision::Deny, decision_key).await?;
```

This includes recursively nested specialists, while preserving each
operation's original approval authority. The UI doesn't need to implement
an execution hook simply to answer an approval request.

- Show a bounded current view, with the authorized subject, original
  request identity, parent/child path, effective action, target,
  consequence, deadline and revision. Retain the exact review reference
  displayed, not a row number. Notify via [watch](REALTIME.md#watch-without-driving)
  only once that owner accepts the request; persist before publishing a
  durable request. A dropped notification must not lose the decision.
- `ApprovalDecision::ApproveOnce` and `ApprovalDecision::Deny` belong
  to the **approval service**. Neither adds a hook flow verb. An answer to a question,
  an Input, a voice transcript or a hook's `next` is not a vote.
  A standalone host without a review channel refuses a required review.
- Allow one display of a group with an individual decision per original
  call. Preserve order, conflicting dependencies and existing whole-group
  preflight. A partial response settles only those decisions; it cannot
  start work that requires the unresolved group. No sticky grant by name.
- A parent's permission to create a worker, a child's write request and
  a remote MCP approval are separate. Aggregate only requests the reviewer
  can see and decide. Route each answer to the exact original owner, not
  the controller currently on screen. Never import the parent's approval
  into a child or accept an opaque provider approval as local authority.
- Key submissions and recover their factual dispositions. Check reviewer,
  writer, generation, deadline, target state and current grants again.
  Stop, revocation or a changed proposal fences late votes. A stale
  approval cannot wake a replaced worker. A committed decision does not
  prove dispatch. A live-only decision cannot survive owner loss.
- Do not serialize the executable Agent to implement this feature.
  Recover unresolved facts only when the existing owner can prove them.
  No automatic continuation across restart and no widening of the
  [checkpoint](SESSIONS.md#checkpoint-completed-work-not-a-future-send).

## Lifecycle catalog

**Target coverage by actual decision owner.** Each row names representative
selectors. `before` means a bounded in-flight decision. `on` means a
notification of an observed fact, not necessarily retained or replayable.
Expose the actual delivery class and supported payload at registration.
These groups are not additional kernel stages or a new trait per row.

### Session, Input, context and live media

| Owner | Before | On | Invariant |
| --- | --- | --- | --- |
| Host / Session | `session.open`, `session.attach` | `session.started`, `session.resumed`, `session.forked`, `session.closed` | Distinguish create, bind, reopen and checkpoint resume. Closing a viewer is not closing the Session. |
| Setup / instructions | `context.load` | `setup.completed`, `instructions.loaded` | Authorized source and revision only; no automatic repository code execution |
| Input owner | `input.submit` | `input.staged`, `input.edited`, `input.moved`, `input.pulled`, `input.removed`, `input.queued` | Submission once per selected revision; saving and typing are not submission |
| Controller | `control.apply` for eligible steer or interrupt | `input.claimed`, `control.accepted`, `control.applied`, `control.expired`, `admission.changed` | Exact Turn and boundary; authenticated Stop is never gated |
| Agent | `turn.start`, `input.admit` | `turn.started`, `turn.rejected` | Original verified claim once before Begin, not once per model round |
| Prompt / context | `context.prepare`, `skill.expand` | `context.prepared`, `skill.expanded` | Bounded contributions before freeze, no mutation of accepted history |
| Conversation | `conversation.open`, `track.add` | `conversation.opened`, `track.added`, `track.stopped`, `conversation.closed` | Exact source, destination, purpose and generation. No veto on stop-sharing. |
| Media | `media.capture`, `media.transmit`, `media.retain` | `take.sealed`, `utterance.finalized`, `presentation.interrupted` | Per admitted operation, not per frame. Use `output.release` for presentation. |

Saving a dictated draft does not fire `input.submit`. One confirmed
utterance submitted hands-free follows that same hook and normal admission.
Gate capture before acquiring a source, transmission before **any** remote
byte, and retention before saving. A submit hook cannot protect video or
speech already sent. Denying an added camera leaves previously authorized
tracks alone. Review authority again when the audience or binding changes.
Observe only permitted IDs, status and timing by default, never a raw
frame, transcript or screen. Partial recognition and VAD are transient UI
signals. Mute, stop-sharing, revoke and Stop never wait for hooks.

```rust
let hooks = Hooks::new()
    .before(media::transmit().screen(), check_recipient)
    .on(track::stopped(), clear_indicator)
    .on(presentation::interrupted(), reconcile_view);
```

A handler may require local processing or a redacted region by **refusing**
a mismatched destination. It cannot turn on a different camera, silently
select another model or install a screen tap. The [live track owner](REALTIME.md#one-conversation-many-tracks)
must admit the actual route. No callback in the sample loop.

### Generation, Tools and effects

| Owner | Before | On | Invariant |
| --- | --- | --- | --- |
| Selection | `model.switch` | `model.switched` | Cannot change account, payer or model underneath an existing admission |
| Agent invocation | `model.prepare` | `invocation.admitted`, `invocation.finished` | Once per logical invocation, explicit request disclosure only |
| Physical sender | `model.send` | `attempt.started`, `attempt.finished` | Each real attempt, including corrections and eligible retries; no credential or body access by default |
| Auxiliary decision | `step.decide` | `step.decided` | Side, title, summary or routing; distinguish auxiliary work from an ordinary Turn |
| Tool owner | `tool.call` | `tool.started`, `tool.finished` | One canonical proposal per call ID through native, Graph, shell and MCP layers |
| Approval service | `approval.request` | `approval.requested`, `approval.resolved`, `permission.denied` | Only for a real request or decision; never an ambient grant |
| Process / Job | `process.launch`, `job.submit` | `job.started`, `job.progress`, `job.settled` | Launch, handle acceptance and terminal outcome are distinct |
| Result projection | `tool.result` | `tool.finished().failed()`, `tool.batch_finished` | Immutable physical outcome; project before model release. Batch closes only after all ordered members settle. |
| Questions / MCP | `question.ask`, `question.deliver` | `question.opened`, `question.answered`, `question.closed` | Bind the question, originating call and answering principal; a response is not approval |
| Output / UI | `output.release` | `message.displayed`, `notification.sent` | Suppress unreleased material; display cannot rewrite the answer or undo a previous disclosure |

Logical invocation and physical attempt hooks must not fire twice because
a wrapper delegated the same send. Use one canonical owner per boundary.
An attempt may be prepared but withheld; record no-dispatch, failure,
cancellation, unknown handoff and success distinctly. Settlement evidence
is unconditional, including when a gate or notification fails.

Filter `tool.finished` by status rather than dispatching an independent
failure callback a second time. A returned Job handle is not process exit.
A denial before execution is not a successful Tool invocation. A completed
wave is not a completed proposal group. Keep required group validation
ahead of the next paid request. Preserve controls during parallel reads.

### Completion and host lifecycle

| Owner | Before | On | Invariant |
| --- | --- | --- | --- |
| Agent finish | `turn.finish` | `turn.finished` filtered by completed, failed, interrupted or incomplete | Candidate review before release, observation after actual outcome |
| Stop / failure | None for authenticated Stop or mandatory cleanup | `turn.interrupted`, `turn.finished().failed()`, `execution.lost` | No veto, silent restart, suppressed uncertainty or fabricated terminal event |
| Context owner | `context.compact` | `context.compacted`, `context.compaction_failed` | Reuse paid summary and compare-and-swap; no history rewrite |
| Child / team | `child.start`, `child.accept` | `child.started`, `child.finished`, `agent.idle` | Ordinary narrower Session; parent checks and settlement remain independent |
| Workflow / task | `task.create`, `task.complete` | `task.created`, `task.completed` | Application-defined task owner, not another Agent scheduler |
| Host environment | `config.apply`, `workspace.create` | `config.changed`, `directory.changed`, `directory.added`, `file.changed`, `workspace.created`, `workspace.removed` | Observe only admitted sources; no default watcher or workspace provisioning |
| Recovery / maintenance | `checkpoint.claim` only with separately qualified support | `checkpoint.committed`, `recovery.blocked`, `session.fenced`, `erasure.completed` | Never gate suppression, revocation or required accounting; no synthetic replay |

A hook cannot bind a lifecycle point the runtime does not own. A child
does not inherit all registrations, media devices or permissions merely
because its parent has them. Bind explicit narrower scopes. A missing
end event after a crash does not prove a Session or Process is still
alive; ask its owner.

For [recursive Agent Tools](COMPOSITION.md#one-call-from-proposal-to-result),
run the parent Tool gate on the real proposal. A named offer and its
catalog resolution are not two calls. Check the actual child start or
existing Session delivery at its owner, then check disclosure before the
parent accepts the result. Do not copy the parent's private handlers or
re-run a child on an observation failure.

## Finishing is not stopping

Several coding tools call the normal completion check “Stop”. Keep the
experience without confusing completion with the user's Stop button.

```rust
let hooks = Hooks::new()
    .before(turn::finish(), |cx, candidate| {
        if candidate.requires_checks() && !candidate.has_current_test_receipt() {
            return Ok(cx.request_follow_up("Run the required checks first"));
        }
        Ok(cx.next())
    })
    .on(turn::finished(), summarize_outcome);
```

- **Normal finish.** At an eligible candidate, check current evidence,
  not model claims. A pure validator may veto release or request a bounded
  follow-up. Use a typed proposal in `Next`, not another control verb.
  A check needing an external job must use the ordinary authorized Job
  path and its evidence, not secretly launch one from an observer.
- **Follow-up.** The hook does not start another Agent or issue a recursive
  prompt. The application must explicitly permit the request. Keep the
  current provider outcome and settlement. A subsequent Input must be
  separately attributed and keyed to this completion and handler, with
  ordinary queue priority, approval, current authority and remaining
  budget. No forged human attribution or mutation of the original Turn.
  Distinguish “needs more work” from suppressing an already released result.
- **Bound it.** Carry causal lineage across parent, child and follow-up.
  Default to no automatic follow-up. With opt-in, allow at most one per
  chain initially, shared by all reviewers. Stop on repetition, no progress,
  exhausted allowances or expiry. A request that cannot be admitted is
  reported, never retried behind the user's back.
- **Stop, interrupt, failure or loss.** Do not run normal-completion gates
  to restart work. Cancel immediately and let the owner drain, record the
  actual disposition and settle. No follow-up after user Stop. A cleanup
  observer cannot block cancellation, erase paid output or report success.
- **Streaming.** A mandatory whole-answer review rules out unreviewed
  streaming display, video or speech. Stage output within bounds until released,
  or reject that combination **before dispatch**. Post-finish handlers
  cannot retract content already delivered.

## Ordering and failure

The [caller comparison](AUTHORING.md#openai-distinguish-delegation-handoff-and-intervention)
makes the latency trade explicit. Never race a mandatory gate against
the very action it must prevent. Parallel diagnostics may advise, not
retroactively veto a disclosure, upload, payment or released preview.

```text
draft → submit gate → durable publication → exclusive claim
  → verify actual Input → Turn/Input gates → Begin
  → context contributions → narrow and freeze request → invocation admission
  → per-attempt checks → physical handoff → factual provider outcome
  → complete proposal → Tool review → policy/approval → intent → effect
  → factual receipt → permitted result projection → next model round
  → eligible finish review → settle → authorized outcome observation
```

This is the durable path, not a single transaction. A [use-once take](REALTIME.md#from-live-to-durable)
goes from submission to an exclusive claim without becoming editable
Pending. Capture and remote transmission may precede that submission;
their own decision points must precede the first affected frame.
Only a real pending decision can be gated. Commit the exact delivery at
its owner. Commit exact intent and reservation at admission. Never perform
external I/O under a database transaction or Runtime mutex. Revalidate
current grants, writer, selection, cancellation and deadline after awaits
and immediately before disclosure or effect. Do not accidentally move
[receipt preflight](CONSUMERS.md) after approval or execution.

- **Pin once.** A trusted owner selects an ordered list of exact definitions
  and implementation revisions. Installation grants nothing. Resolve
  filters once where possible; dispatch matching gates in declared order.
  Validate each change against the original and current scope. Never widen
  a prior restriction. A veto ends the proposal. An observer cannot reopen
  it. No unspecified priority contest or last-writer-wins permission model.
- **Bound work.** Enforce per-callback and aggregate deadlines, count,
  byte and depth limits, causal recursion guards and cancellation. Do not
  reset the Turn deadline. Follow the existing Runtime and Agent limits.
  Don't invoke the same chain recursively for its own diagnostic events.
- **Required gate.** Unsupported capability, timeout, panic, malformed
  reply, failed required delivery or lost owner prevents the pending
  action. Record a bounded reason and uncertain effects where applicable.
  Never silently fail open or turn a post-effect error into a retry.
- **Optional observation.** Authorized in-process observation is cheap and
  isolated. Report a dropped or failed observer without changing the
  outcome. Preserve existing fallible UI/output callback semantics at
  their adapters. Reliable background work uses the existing Event owner,
  not an unbounded spawned callback or a new durable scheduler.
- **Fast path.** No selected hooks means no extra task, JSON conversion,
  request clone or mandatory registry walk per packet. Borrow selective
  fields. Copy only to cross an authorized lifetime or transport boundary.
  Never run user code in the hard realtime sample callback.

## Command and extension adapters

Use the same checked operation for native Rust, trusted installed
Extensions and explicitly approved external handlers. Start with a bounded
process adapter over existing supervision. A project file may **propose**
a definition, not execute code on opening a repository. Show the source,
handler revision, match, privileges, data released and enablement state.
Review changed executables, arguments, policy, scope or destination before
activation. A mandatory untrusted definition makes that route unavailable.

Example minimum **proposed** stdin/response for one pre-call handler:

```json
{
  "event": "tool.call",
  "delivery": "d_28",
  "tool": { "name": "write", "effect": "write" },
  "deadline_ms": 1200
}
```

```json
{ "next": null, "reason": "Writes are held during release review" }
```

- Negotiate a supported adapter contract before supplying work. The
  example omits negotiated framing and owner-private binding. The owner
  supplies only the authorized typed projection. A returned string or
  caller-supplied ID is not a permission, continuation or receipt.
- Parse one bounded typed response for a gate. Reject invalid messages,
  unexpected fields, ambiguous actions, wrong identities, trailing output
  and unsupported operations. Keep diagnostics separate, private and
  bounded. Exit success alone is not permission. No shell interpolation,
  credential inheritance, arbitrary transcript path or implicit project
  execution. No response body from an observer can alter execution.
- A reviewed handler executable is itself an effect. Apply the existing
  Process, authority, intent, resource, environment and cleanup controls.
  No recursive pre-launch hook on its own adapter. A timeout is not proof
  the process did nothing. In-process code is trusted code, not a sandbox.
- Keep HTTP, MCP, prompt/model and child-Agent handlers optional and
  explicitly selected. Use existing authenticated clients, Tool gates,
  restricted senders, child bindings and accounting. No automatic server
  startup, ambient URL fetch, unbounded callback chain or free hidden
  model call. A background handler cannot become a synchronous approval.
- Give operators an authorized inventory and a no-effects explanation:
  which hooks would match, which are disabled, where the decision belongs
  and why a required capability is missing. Never run the command to
  discover whether the user trusts it.

## Recovery and replay

Associate a delivery with the original owner, operation, exact boundary,
handler identity and revision, ordinal and causal parent. Use opaque
references at lesser disclosure levels. Separate the host's recorded
decision from any external effect performed by the handler.

| Interruption | Owner response |
| --- | --- |
| Mutation receipt replay or queue reopen | Return existing evidence. Do not fire submit or start hooks again. |
| Deferred decision loses owner | Invalidate the live continuation; inspect the original operation. No assumed approval. |
| Command started, reply missing | Preserve uncertain effect. Reconcile by original delivery, not a new process. |
| Tool succeeded, result filter failed | Keep receipt and cost. Block dependent disclosure, never repeat the Tool. |
| Retry or correction within one invocation | No new Input or Turn admission. Check each new physical handoff independently. |
| Observer offline | Resume authorized durable facts from its cursor if supported; deduplicate externally by delivery ID. No exactly-once network promise. |
| Crash before completion | Recover factual custody. Do not invent `turn.finished` or use a close hook for required cleanup. |
| Checkpoint continuation | Do not replay original hooks, events, Tools or payments. Execute only genuinely new admitted boundaries. |

The initial [Read checkpoint design](SESSIONS.md#checkpoint-completed-work-not-a-future-send)
excludes unsupported hook combinations. A later implementation must prove
the retained transformation, handler revision, order, receipts, cancellation
and non-replay properties before allowing a hook-bearing cut. Otherwise
refuse that route. Merely subscribing to committed facts does not make a
subscriber an in-flight hook.

## Reference crosswalk

Compared with the published [Codex hooks](https://developers.openai.com/codex/hooks/)
and [Claude Code hooks](https://code.claude.com/docs/en/hooks) references.
Use them for coverage and ergonomics, not as wire formats, dependency
requirements or promises of equivalent permissions. Names here are discovery
aids, **not** proposed AW compatibility aliases.

| Familiar lifecycle point | AW home and intentional distinction |
| --- | --- |
| `SessionStart`, `SessionEnd`, `Setup`, `InstructionsLoaded` | Session and context owners. Separate attach, resume, fork and actual close. |
| `UserPromptSubmit`, `UserPromptExpansion`, `PreSkillShellCommand` | Input submission, skill expansion and normal authorized process launch. Never execute while composing. |
| `PreModelRequest`, `PostModelRequest`, `PreModelSwitch`, `PostModelSwitch` | Per-attempt observation and selection boundaries. No model or payer substitution by a handler. |
| `PreToolUse`, `PermissionRequest`, `PermissionDenied` | Typed proposal review, actual approval service and denial observation. A hook cannot grant itself a capability. |
| `PostToolUse`, `PostToolUseFailure`, `PostToolBatch` | Factual result, status filter and completed group. Restrict only unreleased output. |
| `Elicitation`, `ElicitationResult`, `Notification`, `MessageDisplay` | Question owner, disclosure and presentation. Not authority to answer, approve or access a full transcript. |
| `SubagentStart`, `SubagentStop`, `SubagentHandback`, `TeammateIdle`, `TaskCreated`, `TaskCompleted` | Narrower child Sessions and application workflow boundaries. No shadow scheduler. |
| `Stop`, `StopFailure`, `Interrupt` | Review normal completion before release, observe terminal failure and honor immediate user interruption. |
| `PreCompact`, `PostCompact` | Gate the original compaction; observe the actual result without repeating a paid summary. |
| `ConfigChange`, `CwdChanged`, `DirectoryAdded`, `FileChanged`, `WorktreeCreate`, `WorktreeRemove` | Authorized Host events and explicit workspace operations only. No automatic filesystem access. |

## Delivery order

1. Selectors and registration over existing Agent, Runtime and Event paths.
   Port real native hooks, verify ordering, cancellation and immutable facts.
2. Fill missing high-value boundaries: Input submission, physical sends,
   approvals, normal finish, batch completion, children and compaction.
3. Integrate live media, questions, Jobs and explicitly owned Host capabilities.
   Add process/config adapters only under qualified trust and transport
   contracts. Prefer one complete route to a list of inert hook names.
4. Port callers and examples in one Rust migration per boundary. Keep old
   durable evidence and supported wire readers until separately authorized.
   See the [implementation checks](TODO.md#hook-checks).
