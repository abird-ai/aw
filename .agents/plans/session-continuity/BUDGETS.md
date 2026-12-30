# Optional budgets and scheduled renewal

Author: OpenAI
Owner: @pvl

[Session continuity](README.md) · [Work and checks](TODO.md) · [Accounting contract](../../docs/LLM-RETRY-RECOVERY.md#12-accounting-and-budgets)

**Target behavior.** The [current contract](../../docs/STATE.md#chat-attempt-budgets)
supports UTC and anchored windows, with monetary limits only for
[bounded executors](../../docs/SDK.md#bound-chat-spend-in-sqlite).
The installing owner can change amounts without resetting balances.
A new settlement wakes observers; repeating the same receipt doesn't.
[Armed startup](../../docs/CLI.md#try-one-due-retry-at-startup) can wait
for a known reset without shortening provider backoff. General unattended
resumption and local time zones remain proposals.

Give a Session $5 a day. At the
limit, stop advancing the Agent, keep its work and follow-ups, and show when
it can continue. At renewal, resume eligible work without a new prompt or
an open client. Without a budget, keep existing behavior and limits.

## Where a rule is set vs. who shares it

Reuse the [configuration layers](../../../crates/aw-providers/README.md#layer-model-settings)
and trusted scope selection. Distinguish defaults from binding limits:

| Example rule | Who draws from the same allowance |
|---|---|
| Workspace: $100 per calendar month | All its users, Sessions and Agents together |
| User: $20 per day | That principal across Workspaces under the same budget owner |
| User in Workspace: $8 per day | Only that user's work in that Workspace |
| Workspace default for each Session: $5 per day | Each Session separately, shared by its branches |
| Specific Session: $3 per day plus $25 total | Its daily and lifetime limits both apply |
| One Agent: $2 total | The exact [Session and branch](../../../crates/aw-store/src/agent_owner.rs) and work it delegates |

- A Session may replace its *default* where permitted. It cannot remove a
  binding cap. An omitted rule adds no limit; zero stops progression.
  Clearing an override restores inheritance, not fresh funds. Apply the
  same distinction to organization, project, task and Turn settings.
- Every applicable cap must admit the work. Don't collapse different owners,
  units or periods to the smallest configured number. Charge each distinct
  allowance once per attempt; a $1 call counts toward both Session and
  Workspace but is still **one** $1 expense.
- Bind the work to stable owner, scope and budget identities. Resolve the
  Workspace when a budget needs it even if model settings don't. Keep limits
  through delegation, retry forks, routing and model switches. Don't copy a
  balance to a child. An authorized limit change keeps usage and outstanding
  reservations. A viewer, project file or model cannot increase spending.
- Start with one authoritative owner. A shared limit across independent
  stores requires a common issuer, not a separate counter per device.
  Keep actor, account, payer and executor distinct. New allowance grants
  neither access nor permission to switch payer.

## Stop before crossing a limit

1. Check before each new step, not just when starting a Turn. At exhaustion,
   start no new Agent work, including Tools, children or retries. Allow
   cancellation, safe cleanup, settlement, inspection and saving results.
   Already dispatched work cannot be recalled. Queuing is not spending.
2. For each billable attempt, reserve a conservative maximum against **all**
   applicable balances before dispatch. Deduct settled spend and outstanding
   holds from each limit. Reserve together under one owner or not at all.
   With $1 left, two Agents needing $0.60 each cannot both start. A hold
   may clear on settlement; a request larger than the entire allowance
   needs correction, not another identical wake every day.
3. Cover each model round, retry, child, classifier, side request, title,
   summary and compaction. A paid Tool needs its own enforceable bound.
   Keep existing [delegation limits](../../../crates/aw-store/src/subagents.rs)
   and device grants. Cap money, tokens or calls in explicit units; a per-call
   output limit is not a cumulative token budget.
4. Use the original durable attempt and period for idempotent settlement.
   Replace its hold with authoritative usage or charge; release unused
   capacity. Proven non-dispatch releases the spend reservation. A lost
   response, cancellation or crash is not proof of zero. Preserve unknown
   holds and reconcile late receipts against the original period. Never
   charge twice for a recovered answer.
5. A configured hard cap requires a trustworthy upper bound for the prepared
   request, including fees and additional work. If absent, block and explain
   why. Keep [estimates](../../docs/SDK.md#meter-http-attempts), reported
   charges and final settlement separate. Use checked integer units; never
   silently equate credits and USD or downgrade a hard limit to a warning.

Reuse [journal admission](../../../crates/aw-store/src/journal.rs) for local
reservations with dispatch intent. For sponsored work, keep the existing
[issuer](../../../crates/aw-store/src/resources/sponsored_fork/issuer.rs)
authoritative, outside Store locks. No dispatch on partial or uncertain
reservation; reconcile holds before reuse. Don't infer available funds by
summing past receipts or introduce a second billing authority.

## Renewal and resumption

- **Total:** no renewal. Wait for an authorized change or released hold.
- **Fixed interval:** e.g. every six hours from a stable anchor, not from
  the last spend or restart.
- **Calendar:** e.g. daily at midnight or monthly on the first, in the
  configured time zone (UTC if unspecified). A local day need not be 24
  hours. Resolve a skipped time at the first valid instant, a repeated time
  once at its first occurrence. Show the next actual reset with its zone.
- Open a new period, never erase history. No carryover by default. Use the
  dispatch reservation time, not queue submission or completion. Clock
  rollback and repeated wakes must not refill spent periods. Skip missed
  periods; don't accumulate unused days or run catch-up calls.
- Derive the current period on admission and restart. Use the owner's next
  wake only for blocked work. Recheck on settlement or authorized change.
  No per-budget cron job, polling loop or synthetic task occurrence.
- By default resume only work waiting on the budget once **all** constraints
  pass. Allow a manual-resume preference. A daily reset cannot clear a spent
  monthly cap, Stop, uncertain effect, expired grant, provider backoff or
  task deadline. Waiting consumes no attempt and never resets retry counts.
- Show authorized scope, limit, spent, held, available, blocking reason and
  next renewal, plus the preserved queue. Don't disclose another user's
  activity or promise a start time when another limit can still block it.
