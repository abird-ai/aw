# Session continuity

Base: `2c6dba82e6030a05964dcdd1da90bdb600055a57`

[Design and scope](README.md) · [Budget rules](BUDGETS.md) · [Parallel roadmap](../../docs/CURRENT_HANDOFF.md#parallel-delivery)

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

### `1a362bb7` · `9d19fade` — live ceilings and renewal

- Recheck the current retry ceilings without rewriting the saved wait.
  The installing owner can adjust limits in place, retaining usage and
  outstanding reservations. Notify waiting Queue drivers.

### `94a9e0a0` · `dfcd1b6a` · `32ac0a45` · `91509869` — private history and Queue

- Search authorized private prompts in the browser. Reconcile witnessed
  completed deliveries. Edit, reorder, copy, drop or run a pending browser
  follow-up by revision. Inspect inactive Agent Inputs from Workspace.

### `96a53bb8` · `8ad7bf3a` · `e115f422` — opt-in startup

- [Arm one exact opening](../../docs/CLI.md#try-one-due-retry-at-startup)
  now or after backoff and a known budget reset. Require original consent,
  tool-free Ollama request evidence and current permission. User input
  cancels the wake. Stop a selected saved wait from the private browser.

### `d75e0331` — missed settlement and fair retry selection

- [Close the exact delivery](../../docs/CLI.md#recover-an-interrupted-queue-delivery)
  after a verified answer or a proven failure before dispatch, including
  edits and moves. Keep the unanswered prompt. Block successors and retries
  until closure; keep Stop available. Inspection cannot rearm a Tool Turn.
- Skip blocked Sessions in the owner-wide due claim. Never change an exact
  target. Browser Hold and Resume use the displayed revision, not a new Run.

### `a9cbd1d4` · `c1b3ef71` — parked work

- Duplicate settlements don't wake drivers. An explicit schedule driver
  yields to other due intervals and can close an expired pre-intent limit
  without advancing through uncertain Agent work.

### `80dca26e` · `4fc98443` — private history and local model requests

- Compare identical prompts on the wire and after a mixed-Turn reopen.
  Extend armed startup to the two stock credential-free llama.cpp roots.
  A renamed account or a compatible dialect alone doesn't qualify.

### `6ee07352` · `84510618` · `c41968a5` — recovery across owner boundaries

- [Named recovery](../../docs/CLI.md#check-named-agents-without-opening-a-terminal)
  reopens exact selected Agents without a terminal. Follow tracks eligible
  retry forks, not new prompts. No Store lock or claim across waits.
- Preserve a typed refusal when a fast retry hits a budget. Resident
  [SDK waits](../../docs/SDK.md#bind-a-startup-retry) recheck on renewal,
  settlement and owner limit changes. Enforce due time again at admission.
  A recorded terminal failure without classification isn't a safe retry.
- Revalidate original live grants on post-Tool retries. One Read or Write,
  no repeated effect. A settled post-Tool refusal retains a hold, not an
  opening retry. No cold native grant or private continuation inferred.
- The private browser can recover unstarted text before retirement or
  close a proven missed settlement. Native stale control recovery is a
  read-only draft. Verified local IPC supports private filtered history.

### `125df79b` · `72abee72` · `89242d4e` · `cb912476` — restart decisions

- Prove complete public file rounds, including owner updates. Reuse
  the original result; never infer permission to repeat work.
- Bind two authorized balance observations to one credit hold. The SDK
  takes owner-supplied replies, not credentials or inference probes.
- Inspect lost workers and stopped questions on the original Session.
  See [restart decisions](#restart-decisions) and the
  [coding workflow](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding).

## Recovery boundaries

- [x] **A1 · Provider waits.** Bind typed credit and throttle evidence,
  reset floors and a trusted [funding transition](../../docs/SDK.md#bind-a-startup-retry)
  to the original selection. Unknown dispatch stays unknown. No inference
  probe, automatic refund or inferred access to provider accounts.
- [x] **A2 · Budgets.** Wake resident work on settlement, authorized
  changes or renewal. Private rows show used, held, remaining and next
  renewal without exposing shared totals. Enforce starts in stock hosts;
  hard tokens and money require a bounded executor.
- [x] **B · Exact checkpoint.** [Settled native file rounds](../../docs/LLM-RETRY-RECOVERY.md#answer-after-settled-tools),
  terminal non-dispatch and the original request proof. Recheck live
  disclosure, remaining limits and every receipt. No repeated Tool.
- [x] **C1 · Delivery.** A private local composer can copy proven
  unstarted text, retire it separately or close a witnessed delivery.
  Match the exact prompt, gesture, owner, branch and revision. Never
  invoke the browser editor for a native publication.
- [x] **C2 · [Private filters](README.md#input-origin-and-history-filters).**
  Separately granted remote searches return positions in the visible
  opening prompts. Local mixed-input recall, preview and reveal remain
  independent of model history. No remote draft transfer.
- [x] **D · Clients.** [Queue status and controls](../../../crates/aw-client/README.md)
  share admission and Stop checks. A view, an action and permission to
  dispatch are separate. Keep older private sockets read-compatible.
- [x] **E · [Owner](../../../src/agent_lifecycle/driver.rs).**
  Discover opted-in inactive openings, recheck resident child and
  delegated allocations, and fence distinct scheduled pipeline occurrences
  at preparation and intent. Bounded sweeps; Store open stays inert.
- [x] **F · Coding restart.** Answer on the original branch, optionally
  followed by the pinned, ordered Queue without Tool grants. See checks below.

### Restart decisions

- [x] **Public requests.** Exact stock projections for native Ollama,
  both llama.cpp roots and Ollama Chat. Also qualify tool-free openings
  for `zerogravity` and `ollama-anthropic`. Pin progress, original declarations,
  serial calls and ordered Read waves. Preserve proven owner Steer and
  text Interrupt once, including whole-proposal supersession.
- [x] **Interrupted delegation.** A live claimant needs the original
  allocation, issuer and grant. Exclusive restart consumes the allocation;
  [inspect](../../docs/SDK.md#bind-a-startup-retry) the original receipts
  and outstanding Inputs instead. Return a proven foreground constructor
  answer without relaunching work or substituting a later Turn.
- [x] **Inspection boundary.** Missing or partial receipts, uncertain
  dispatch, unanswered questions, prompt media, private continuations,
  unproven controls and non-file effects are not automatic checkpoints.
  Preserve the original outcome and Queue; no fallback submission.
  For a stopped required question, a private browser can record Session
  inspection after restart without a pending follow-up or a new call.

## Tests and verification

- [x] **2026-12-30 · offline integration.** Before the browser rebuild:
  Full build, `cargo fmt --all -- --check`, strict all-feature Clippy (core, providers,
  Store, client, surfaces, CLI), reduced Store and Workspace checks.
  Selected `cargo test` suites: core 185, providers 184, Store 547,
  client 39, CLI/HTTP/host 703 passed; five ignored. Four focused Store
  credit/settlement cases passed again after sharing the hold check.
  Verified the saved child answer, changed funding authority and reset floor.
- [x] `python3 tests/native_tui_pty.py -v` (52) and nine offline SDK
  follow-up and steer journeys passed. Restart after two edits, parallel
  Reads and supersession preserved the exact request. A denial text
  mismatch initially blocked Steer. Sharing the live Tool formatter
  fixed both Steer and text Interrupt without replay.
- [x] **Daily Full through `837be9fa`.** `node --test tests/web*.test.mjs`
  (252), Vite bundle comparison and `test_web_approval.py` (Chrome, HTTP,
  native) passed with the rebuilt browser. The original
  owner correctly blocked switching after Stop. Reopening exposed a
  missing inspection action. Verified cancel, confirm and a separate
  new prompt, with one write. No paid, hosted or two-device qualification.

- [x] Through `acc23b26` offline: formatting, strict all-feature Clippy
  (core, providers, Store, surfaces, client, CLI), reduced Store and
  Workspace checks, Full build. Selected Rust suites: core 185,
  providers 183, Store 547, client 39, CLI/HTTP/host 700; five ignored.
  Fixed a checkpoint iterator lint and passed the verified foreground
  principal to receipt lookup instead of reaching through the Store.
- [x] 251 web tests and embedded bundle comparison, 49 terminal PTYs,
  nine offline SDK journeys, Chrome Hold/Resume/Run next at 1280×900 and
  390×840. No live provider account, hosted or two-device qualification.

- [x] Through `c41968a5`: formatting, strict all-feature Clippy (core,
  client, Store, CLI), reduced Store and Workspace checks and Full build.
  Selected Rust suites: 538 Store, 645 CLI/HTTP/host Inputs, 186 core and
  client passed; five ignored. The stopped budget-deferral fixture initially
  failed closure. Requiring the original dismissed wait fixed it.
- [x] 45 terminal PTYs, seven loopback browser/native SDK journeys, 248 web
  tests and embedded bundle comparison passed. Chrome at 1280×900 and
  390×840: Hold, Resume and explicit Run next. Simulated missing delivery
  replies exposed a draft timing race. After checking the settled composer,
  closure and copy-before-retirement passed. Store tests separately used
  real lost-owner receipts. No live inference, billing or hosted run.

- [x] Through `80dca26e`: `cargo fmt --all -- --check`, strict all-feature
  Store/CLI Clippy, reduced Store and Workspace checks, Full build.
  `cargo test`: Store 536, selected CLI 644 including HTTP and host Inputs,
  four ignored. Two native-dock cases hit Linux `SUN_LEN` in the long
  scratch path; the selected binary suite passed under a short `TMPDIR`.
  The independent-Session claim failed before the fix and passed after it.
- [x] `node --test tests/web*.test.mjs`: 248 passed. Embedded Vite output
  matched. `python3 tests/native_tui_pty.py -v`: 40 passed; six focused
  reruns after final settlement and deadline changes. Seven offline SDK
  follow-up and steer journeys passed. Chrome at 1280×900 and 390×840:
  cancel/confirm Hold and Resume, draft intact, no send until explicit
  Run next, second item still pending.
- [x] `4fc98443`: `cargo test -p aw-providers --all-features --lib` (177),
  strict provider Clippy, Full build, three loopback HTTP cases and both
  cold-start Ollama PTYs passed. Direct and lazy llama.cpp projections
  matched the real encoder offline. No live inference or hosted CI.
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
- [x] A named Agent stayed blocked under a zero monthly Store ceiling.
  After an authorized increase, it waited for the Session reset and
  dispatched once. Stop from a separate open prevented dispatch.
- [x] Loopback credit and throttle waits: two missed renewals, monthly
  parent ceiling and ordered continuation after an authorized increase.
  The unknown post-Read call was not repeated.
- [x] Identical human and automation prompts produced equal loopback request
  bodies. After reopening a mixed steer or interrupt, Mine retained the
  human input, User Turns excluded the mixed Turn and full history matched.
- [x] Reloaded Workspace history skipped 130 automation Inputs between
  human prompts. Preview, reveal, Previous/Next and multiline draft
  restoration passed. Separate disk-backed mixed control and private IPC
  tests exercised cold filters.
- [x] One cold Workspace journey joined 130 automated Inputs, a mixed
  control, filtered preview and reveal, Previous/Next and draft restoration.
- [x] `python3 tests/native_tui_pty.py -v NativeTerminal.test_owner_loss_after_edit_keeps_followups_without_repeating_work`:
  interrupted second model call after a real edit; two original pending IDs
  in order on two reopens. Explicit delivery refused before inspection.
  Independent root in the same Store progressed. No repeated edit or
  request; billing remains unknown.
- [x] The restart PTY pairs this hold with a proven post-Edit refusal:
  delete the Read source, restart, compare the actual model body and
  original file edit, then answer two pinned follow-ups in order. The
  [follow-up journey](../../../examples/sdk-client/test_web_followup.py)
  separately proves a 429 is not that non-dispatch receipt.
