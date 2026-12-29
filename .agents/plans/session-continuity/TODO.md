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

### `5861ac67` — Session continuity and live history

- [x] **A1** · Scope pre-dispatch counts and delays independently, intersect
  ceilings, inherit the selected policy in children. Classify a refused
  connection separately from ambiguous dispatch, throttle, quota and access.
  Reuse the original deadline. [Settings](../../../crates/aw-providers/README.md#retry-before-dispatch).
- [x] **A2** · [Journaled chat starts](../../docs/STATE.md#chat-attempt-budgets)
  with binding caps, replaceable defaults, UTC and anchored renewal, linked
  identities, retry and delegation ancestry, pipeline runs and Agent steps.
  Recheck under the writer; park queued work before claim.
- [x] **B** · Check claim owner, actor, generation and next attempt at Run
  admission. Fence unused previous-owner claims. Respect both Agents'
  holds, Stop and server waits. Explicitly run one due opening step.
- [x] **C1** · Commit Queue ACK and finalization with their Actor transitions.
  Distinguish delivery from the actual Turn. Stop automatic drain on failure.
  [Terminal and Workspace controls](../../docs/CLI.md#inspect-and-queue-work-on-the-current-agent)
  share keyed publication with the browser. Show exact recent delivery
  outcomes, unknown usage and inspection holds; resume one Input at a time.
- [x] **C2** · Live private source and tag filters in core, standalone Agent
  and Workspace. Filter mixed Turns before limiting previews or recall.
  Both native clients search before preview truncation. Carry matching
  inputs across live SQLite forks; cold origin is Unknown.
- [x] **D** · Inspect pending Queue entries and retry deadlines without
  dispatch, and show current budget blocks.

### `727b18a8` — native onboarding

- Separate ChatGPT sign-in, encrypted keys and environment references.

### `dbe7e756` — browser delivery

- Separate browser delivery and exact visible result.

### `f33e2be8` — private journal sources

- Bind opening and update attribution to admission and settlement. Verify
  delegated tasks after claim. Separate model admission from start.

### `225e0695` — scheduled retry preferences

- Resolve scoped attempt, elapsed and delay limits independently of
  in-Turn retry policy. Periodic waits require explicit configuration.

### `c5f7e80c` — fresh SQLite v81

- Initialize one private [schema](../../../crates/aw-store/schema.sql).
  Refuse older or malformed State. Retain backup, ownership and quarantine.
- Persist authorized Input origins and tags across reloads, retries and forks.
  Keep Queue custody, control boundaries and Run disposition distinct.
- Reserve recurring [bounded spend](../../docs/SDK.md#bound-chat-spend-in-sqlite)
  before invocation. Exchange Queue and Run holds; settle once or retain
  uncertainty. Refuse units the executor cannot bound.

### `e948cad6` — execution-owner policy

- Propagate scoped durable retries to web, Team, RPC, child and local
  journals. Rebind on context changes. Keep a single SQLite owner through
  explicit resumption of an occurrence parked before Agent intent.

### `f2d387a3` — native Queue management

- Edit, reorder, drop, pull or run one exact revision. Recover proven
  unstarted deliveries as unsent drafts. Preserve newer edits; never
  interpret returned text as a command. Show exact application, provider
  and answer evidence. Load cold retry and prompt history on demand.

## Uncommitted

- [ ] **A1 · Failure and policy.** Recheck tightened limits before retry.
  Add restart choices and failure eligibility for each class of work.
- [ ] **A2 · Budgets.** Recheck after authorized changes, including
  parked work. Stock hard spend requires enforceable executor bounds;
  estimates and output limits aren't sufficient.
- [ ] **B · Recovery.** Retain the exact model-round checkpoint after a
  Tool, steer or earlier output. Recover the saved result first; never
  reconstruct a private continuation from transcript text.
- [ ] **C1 · Queue and controls.** Reconcile post-admission owner loss
  and unanswered Inputs. Align browser backlog, Stop and successor
  controls without retargeting stale work or losing a pulled draft.
- [ ] **C2 · [Input origin and history filters](README.md#input-origin-and-history-filters).**
  Extend the authorized native history view to browser and remote clients.
- [ ] **D · Clients.** Unify policy, budget, blocked work, due time and
  permitted actions across CLI, SDK, native and browser views.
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

- [x] `f2d387a3` local integration: formatting, strict all-feature Clippy
  (core, providers, Store, host, CLI), reduced Store and Workspace checks,
  Full build. `cargo test`: Store 528, selected CLI 532, Minimal 18,
  host Inputs 3, isolated native-source RPC opt-in 1 (three ignored in
  the combined selection). Separate core and provider tests: 350 passed,
  one ignored. Unix-only budget fixture passed again after cfg correction.
- [x] Full refused a real v80 fixture with unchanged database bytes and
  no SQLite sidecars. `python3 tests/native_tui_pty.py -v`: 38 passed
  after correcting readiness checks and schedule owner handoff. Includes
  genuine connection refusal → reopen → explicit retry, preserved Queue,
  literal slash draft, reordered delivery, and same-occurrence resumption.
  Four offline browser/native follow-up and steer journeys passed.
- [x] Earlier `c67ce0a4` [hosted CI](https://github.com/abird-ai/aw/actions/runs/52425542170)
  passed. That run does **not** cover SQLite v81.
- [x] Earlier local development check: `cargo fmt --all -- --check`, strict
  all-feature Clippy on core, providers, Store and CLI, reduced Store and
  Workspace checks, selected `cargo test` suites including Minimal
  (873 passed, two ignored), Full build and `python3 tests/native_tui_pty.py -v`
  (35 passed). Four offline follow-up and steer journeys passed across
  browser and native clients. Separate browser suite: 246 passed.
- [x] Loopback HTTP refusal vs 429/failed streams; Store retry settlement
  and claim replacement; two linked identities race for one last start.
- [x] Core SDK: identical model-facing input, 130 automation prompts and
  mixed-Turn filtering. Native PTYs: live Queue vs Steer/Interrupt, stale
  refusal, changed key, Hold, Discard, exact order and cold Unknown.
- [x] Browser model tests: delivery without a visible authorized matching
  Turn never implies success. Embedded Vite build matches the checked output.
- [x] Store/provider coverage: periodic wait, elapsed limit from original
  admission, server wait, competing roots, held unknown spend, late
  settlement in the original windows, overrun and unsupported bounds.
- [ ] Join missed renewals, credit pause and ordered continuation under a
  monthly parent ceiling in the recovery journey.
- [ ] Send identical human and loop prompts. Compare captured model requests
  with origin alone varied. After a long loop, mixed steer and restart,
  recover the human prompt in Previous/Next and previews, exclude mixed
  Turns from pure user Turns, then reveal the full unchanged history.
- [x] `python3 tests/native_tui_pty.py -v NativeTerminal.test_owner_loss_after_edit_keeps_followups_without_repeating_work`:
  interrupted second model call after a real edit; two original pending IDs
  in order on two reopens. Explicit delivery refused before inspection.
  Independent root in the same Store progressed. No repeated edit or
  request; billing remains unknown.
- [ ] Combine this hold with a recoverable post-Tool checkpoint and
  provider throttle in the [follow-up journey](../../../examples/sdk-client/test_web_followup.py).
  Verify original authority, no repeated dispatch and ordered continuation.
