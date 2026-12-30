# Session continuity — budgets, retries, restart and pending input

Author: OpenAI
Owner: @pvl

[Work and checks](TODO.md) · [Recovery contract](../../docs/LLM-RETRY-RECOVERY.md) · [Current SQLite behavior](../../docs/STATE.md#phase-12--schema-3-amendment--first-class-durable-operations-and-retries)

**[Verified scope and limits](TODO.md#recovery-boundaries).** [SQLite](../../docs/STATE.md) persists private
Input evidence and can reserve bounded spend for trusted executors. The
stock CLI caps chat starts. Ordinary reopen never dispatches.
[Armed startup](../../docs/CLI.md#try-one-due-retry-at-startup) checks
one exact opening. [Named recovery](../../docs/CLI.md#check-named-agents-without-opening-a-terminal)
checks private opted-in openings without an open terminal. A named Agent
can also [answer after settled Tools](../../docs/LLM-RETRY-RECOVERY.md#answer-after-settled-tools)
and explicitly continue the original Queue without Tool grants.
[Open Queue](../../docs/BROWSER-WORKSPACE.md#manage-pending-browser-follow-ups)
manages private pending follow-ups, missed deliveries and future admission.
[Missed deliveries](../../docs/CLI.md#recover-an-interrupted-queue-delivery)
can close without another model request when the journal proves the result.

Restart the execution owner
and account for every in-flight item it owned, including unattended work and
Sessions with no open tab. Continue from the last proven safe point. Keep
later messages intact. If something cannot continue, say why and what would
unblock it. No second Agent loop, queue, scheduler or conversation store.

## Example

An Agent has edited a file. Its next model call is throttled. The user queues
“run the tests” and “review the diff”. AW dies during backoff. Restarting
the owner shows the same edit, retry deadline, attempts and ordered messages.
Resume the model round **after** the edit if the exact continuation is
available. Don't reapply the edit. If its outcome or the model context can't
be verified, hold that work with both messages visible. Other eligible
Sessions continue. A missed deadline earns one due check, not a burst.

## Policy

**Decision:** retry after restart requires original consent and an
explicitly armed execution owner. The automatic defaults and cadence
below are design proposals, not stock settings. See
[effective policy](../../docs/CLI.md#scheduled-opening-step-retries).

- Resolve preferences field by field using the existing [model scopes](../../../crates/aw-providers/src/config/policy.rs):
  host/connection → organization → Workspace → project → user → user in
  Workspace → user in project → Session → Agent → task/step → Input/Turn.
  Use host-selected identities and exact project roots, not the focused
  checkout, a viewer's identity or a file in the project.
- [Optional budgets and scheduled renewal](BUDGETS.md): preferences inherit;
  binding limits apply together. A Workspace can set both a shared monthly
  cap and a daily default for each Session. Recheck available funds at
  dispatch, not just when saving a policy or queuing a message.
- All scopes can tune restart mode, eligible failures, fast delays, periodic
  interval, attempt/time/cost limits and queue progression after failure or
  interruption. Show effective values and sources. Support inherit/reset and
  explicit off. Preferences never expand grants, payer limits or host ceilings.
  Freeze the effective choice with the work it governs, not a mutable
  “next request” slot shared by concurrent submissions. Subsequent preference
  edits affect future work. Explicit pause/stop, revocation and tighter limits
  apply immediately. Never silently upgrade old work to automatic dispatch.
  Expose the same choices for both interactive and autonomous work. Tasks
  inherit their admitted owner's policy, not a later viewer's preferences.
- Separate **restart** (ask / resume safe work / also retry the last eligible
  step) from **retry** (off / short / short then periodic), and from what
  happens to follow-ups after a stop. Proposed default for newly admitted saved work:
  automatically resume and retry safe failures, hold on explicit stop or
  uncertainty, and continue the queue after success. “Retry last” creates
  a new accounted attempt at the same checkpoint. A whole prompt is eligible
  only if its original inputs are available and re-execution is proven safe.
  Never repeat a whole tool-using Turn merely because its last model call failed.
- Proposed timing for eligible transients: 2, 4, 8, 16, 32, 60 seconds with
  jitter, then every 30 minutes (one hour or custom interval selectable).
  Respect server not-before times including `Retry-After`, attempt and elapsed
  limits, and cumulative usage/spend. Persist the chosen absolute due time
  once. Exhaustion pauses visibly without dropping work. Avoid multiplying
  transport, Turn and task retry counts. A delay must not hold a worker,
  transaction or execution permit. No polling when idle.
- Start with SQLite plus its matching SecretStore. Memory-only work and
  JSONL history do not provide this durable Queue. Label those limits rather
  than silently writing prompts to disk or offering false recovery.

## Input origin and history filters

**Different in AW, identical to the model.** If a person and a loop both send
“continue”, both become ordinary `user` messages. For the same content and
context, changing only origin or tags must not change the model request.
No automatic prefix, name, wrapper, system hint, Tool result or source tag.
A plugin can identify itself in its own prompt. Keep existing explicit
[Event payloads](../../../crates/aw-store/src/event_input.rs) intact.

- Record origin **per submitted Input**, including queued follow-ups and
  same-Turn steer/interrupt text. Separate who supplied it from how it
  arrived. A person's queued message stays human; an automatic follow-up
  under that person's account stays automation.
- Reserve origin tags for the admitting host: human, automation, other Agent
  or unknown. Derive them from the submission path, not words, role, payer,
  Session type or caller ID alone. Keep optional bounded, namespaced tags
  such as `plugin:ralph` separate. No built-in loop or special plugin role.
  A tag cannot claim human origin, grant authority or prove approval.
- Bind attribution to the exact input revision and resulting Turn or
  [segment](../../../crates/aw-agent-core/src/journal.rs). Keep it through
  queue delivery, restart, retry and inherited history. A retry isn't a new
  user message. Don't guess missing or imported provenance. Do not keep
  another copy of the prompt to tag it.
- Offer **All**, **User messages**, **User turns** and source/tag filters.
  **User messages** shows human inputs only, optionally just mine. **User
  turns** includes replies and Tools when all contributing inputs are human.
  A human steer during an automated Turn appears in **User messages**, not
  **User turns**. Don't label mixed or unknown text as purely human.
- Apply the selected view to transcript search, previews and Previous/Next
  prompt recall. In a user-only view, skip loop prompts on Ctrl+P/Ctrl+N.
  Filter before truncating or collapsing repeated text. Page within existing
  bounds so a long loop doesn't bury the last human prompt.
  Restore the draft when leaving recall. Reveal the original Turn in place.
- Filter authorized history only. Hidden items stay in model context, usage,
  budgets and recovery. Never expose private tag details or hidden counts
  to unauthorized readers. Keep tags out of provider messages, public
  message digests, automatic summaries and model-facing history tools.

## Decide from evidence, not an error string

| Evidence | Owner action |
|---|---|
| Confirmed no dispatch, retryable rejection or known temporary outage | Retry the affected model step under policy. Throttle per affected destination, not across unrelated work. |
| Rate limit with a known reset | Wait at least until reset; do not mistake every 429 for rate limiting. |
| AW budget spent or reserved | Pause the affected work, preserve its queue and recheck on renewal, settlement or authorized change. Do not consume a retry. |
| Confirmed depleted credit or exhausted quota | Keep queued; wake on replenishment, known reset or explicit retry. Use periodic authorized read-only status checks where available, not paid inference as a balance probe. |
| Invalid credentials, revoked grant, invalid input, unsupported request | Wait for correction; no silent provider, model or payer switch. |
| Saved result, including a lost client reply or attachment conflict | Reuse the result, reconcile attachment or show conflict; no regeneration. |
| Timeout after possible dispatch, partial stream or unclear charge | Reconcile by exact receipt where supported. Preserve unknown usage; don't treat a 5xx or disconnect as proof of no dispatch. Require a decision if ambiguous. |
| Uncertain Tool, Process, write, delegation or control | Inspect the original outcome. No automatic repeat, queue advance or implicit acknowledgement. |

## Recovery and input ownership

1. Keep Store opening and inspection inert. After the authorized execution
   owner starts, reconcile its original active set, including child work and
   task occurrences. Distinguish a crash from a clean stop, hold, closure,
   detached view or quarantined restore. Never infer authority from a lease
   timeout, tab reopen or copied database.
2. Recover results first; then live attachments, proven unstarted Inputs,
   eligible checkpoints and due retries. Verify the exact Actor, branch/head,
   writer, account, model, payer, executor, harness, tool/effect grants and
   remaining budget. One live claimant per operation. Reclaim a stranded
   pre-admission claim only after proving owner loss and no dispatch.
   A Job may have outlived its observer: reattach to the proven original
   execution or show its last state. Don't launch a replacement on silence.
3. The existing [journal](../../../crates/aw-store/src/journal.rs) binds retry
   lineage to Runs, not arbitrary intermediate model rounds. A retry fork
   does not inherit the queue. Don't advance a different branch or reconstruct
   private continuations, media, approvals or unanswered questions from
   transcript text. If the required checkpoint is missing, preserve and hold.
   For [native Tool recovery](../../docs/LLM-RETRY-RECOVERY.md#answer-after-settled-tools),
   require an exact public file trace and a positively undispatched next
   call. Bind each proposal, effect, result, incorporated control and
   authority at its original boundary. Never repeat a Tool to recover it.
4. **Queue** creates a distinct future Input. Confirm only after durable
   publication. Reconcile lost replies by the same key. Respect the owner's
   stable priority/order, exact targets and holds. Never claim past an
   unresolved predecessor. Keep the body and position through retry, crash,
   stop and reconnect. Reject over-capacity submissions before acceptance;
   never evict older messages. An unsent draft is not a queued Input.
5. **Steer** and a text-bearing **Interrupt** target one live Turn at a safe
   boundary. Preserve the text and distinguish publication, application and
   inclusion in a model request. Carry an already incorporated update only in
   its exact checkpoint. If proven unapplied and stale, offer to queue the text
   explicitly as a follow-up; unresolved delivery stays inspectable.
6. **Stop** cancels the current work and disarms its pending retry, not the
   queue. Preserve a paused queue across restart. Discard is separate.
   Pending follow-up, retry, control and terminal stdin are not interchangeable.

A Queue acknowledgement proves mailbox admission, **not** an answer. A Run
can settle failed or cancelled. Keep the user's unanswered intent recoverable
through claim, acceptance, journal admission and finalization. Resolve from
the original receipts; close a missed acknowledgement without re-executing.
Retain protected text only as required by its disposition and custody rules.
Don't use diagnostic logs, plaintext preferences or client tab storage as a queue.
