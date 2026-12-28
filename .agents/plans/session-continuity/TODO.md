# Session continuity

Base: `2c6dba82e6030a05964dcdd1da90bdb600055a57`

[Proposed behavior and scope](README.md) · [Budget rules](BUDGETS.md) · [Parallel roadmap](../../docs/CURRENT_HANDOFF.md#parallel-delivery)

## Committed

### `2c6dba82` — existing building blocks, not automatic restart

- [Agent retries](../../../crates/aw-agent-core/src/retry.rs): 0–2 extra
  trusted no-dispatch attempts per round, default 0. Ordinary HTTP errors
  don't qualify. Separate [SQLite policy](../../../crates/aw-store/src/durability.rs):
  1–16 attempts, exponential delays up to 24 hours, durable schedules and claims.
  No stock consumer for due model retries. Native `/retry` is explicit.
- [Staged Inputs](../../../crates/aw-host/src/service/inputs.rs), [Actor Queue](../../../crates/aw-store/src/actor_queue.rs)
  and [web follow-ups](../../docs/BROWSER-WORKSPACE.md#recover-a-prompt-steer-it-queue-a-follow-up-or-stop-its-run)
  have distinct receipts. Eligible pending entries survive ordinary restart;
  an uncertain claim can block progression. Native busy drafts aren't receipts.
- [HTTP metering](../../docs/SDK.md#meter-http-attempts) observes attempts.
  [Delegation](../../../crates/aw-store/src/subagents.rs) shares a root's
  attempt and child limits. Sponsored forks accept a host-supplied
  [BudgetIssuer](../../../crates/aw-store/src/resources/sponsored_fork/issuer.rs).
  None supplies general recurring Session, Workspace or user spending caps.
- [#automation](../../docs/WORKSPACE.md#finding-automated-work) groups whole
  Sessions. [Native recall](../../../src/workspace/ui/interaction.rs) reads
  up to 128 recent Turns and collapses consecutive equal prompts.
  [Role and actor](../../../crates/aw-agent-core/src/conversation.rs) alone
  don't establish who supplied each message.

## Uncommitted

Start A–D in parallel. Agree first on the dispositions, stable identities and
which owner may change each one. Integrate shared changes once, then E–F.

- [ ] **A1 · Failure and policy.** Preserve bounded, sanitized provider failure
  evidence and retry timing separately from dispatch certainty. Share scoped
  preference resolution and pure limit checks with budgets. Align foreground
  and web/Agent host pre-dispatch settings. Keep reduced builds portable.
- [ ] **A2 · Budgets.** Separate defaults from shared caps. Resolve
  exact scope, unit, period and supported maximum. After compatibility review,
  reserve before dispatch and settle once per attempt across direct and derived
  calls. Preserve unresolved holds and reject unenforceable hard limits.
- [ ] **B · Recovery.** Map input → admission → Run → model round → effect
  and result. Establish the smallest sufficient restart checkpoint and claim
  fencing, including owner death after claim but before admission. Check
  claimant plus generation at admission, not just `claimed` state. Share the
  due-time calculation between settlement and explicit scheduling.
- [ ] **C1 · Queue and controls.** Reuse keyed publication and status reads.
  Close gaps before Run admission and after settlement. Keep unanswered text
  recoverable even if a Run failed. Unify native and web follow-ups, ordering,
  hold, resume, stop and stale controls. Don't let a delayed retry consume
  the next Input.
- [ ] **C2 · [Input origin and history filters](README.md#input-origin-and-history-filters).**
  Reuse submission, Queue, segment and history evidence. Cover direct,
  plugin, scheduled, Event and delegated work. Keep source and custom tags
  separate from prompt data. Share the authorized filter across SDK, CLI,
  native and browser history, previews and recall. Preserve Session grouping.
- [ ] **D · Clients.** Expose effective policy/source and a single view of
  pending work, due time, reason, attempts, blocked items and available
  actions in CLI, SDK, native and web. Show budget source, spent, held,
  available and next renewal. Start with existing receipt reads.
- [!] **Compatibility decision before persistence changes.** Review any
  required SQLite, persisted JSON, protocol or authority change explicitly.
  Include old writers, inert legacy work and unsupported continuation types.
- [ ] **E · Drive recovery.** After A–C, integrate startup and next-due wake
  into the [existing driver](../../../src/agent_lifecycle/driver.rs), not
  Store open. Revalidate claimant and authority at admission. Handle
  independent Sessions fairly. Recheck budgets on renewal and settlement
  without bypassing backoff or explicit stops. Keep one autonomous task
  occurrence; don't mint a new schedule, Alarm or prompt.
- [ ] **F · End-to-end.** Join D and E. Start with saved text and a known
  safe model boundary. Expand by demonstrated recoverability to tool loops,
  delegated work, media and questions. Surface unsupported cases explicitly.

## Tests and verification

- [x] Static source and fixture review at the base. No new runtime claim.
- [ ] Extend existing provider/Store fixtures with a controlled clock: backoff
  into periodic wait, server reset, credit pause, policy inheritance, limits
  and restart without resetting elapsed time, counters or original identity.
- [ ] Race two Agents for one remaining allowance. Include a delegated call,
  unknown hold and late settlement across midnight. Reopen after missed days;
  verify one renewal, no duplicate charge or catch-up, no monthly-cap bypass
  and ordered continuation only when allowed. Cover a local clock change and
  a request with no enforceable upper bound.
- [ ] Send identical human and loop prompts. Compare captured model requests
  with origin alone varied. After a long loop, mixed steer and restart,
  recover the human prompt in Previous/Next and previews, exclude mixed
  Turns from pure user Turns, then reveal the full unchanged history.
- [ ] Extend the [follow-up journey](../../../examples/sdk-client/test_web_followup.py)
  and native equivalent: queue two messages, steer, interrupt or kill the
  owner, reopen twice. Check ordered delivery, stale-control disposition,
  no extra charge or write, a second Session progressing and an ambiguous
  effect holding its queue. Reuse existing claim and paid-result crash tests.
