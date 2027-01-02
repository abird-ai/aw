# Shared Agent APIs

Base: `8cfbbb30fab41ffc42c2a87385ca71b7d8ba5e21`

[Caller journey](README.md#ask-show-interrupt-return) · [Design and API boundaries](README.md) · [Provider work](../provider-contracts-2026-12-20/TODO.md#remaining-work)

## Committed

### `1185d1f6` — coordinated Agent and Provider migration

- [x] **Agent and consumers.** One Turn loop for `prompt`, `generate` and trusted
  `generate_from`. Separate selection, provenance, observation, delivery and
  control. Only a completed final round supplies `answer()`. Ported CLI, Actor,
  hosts, examples, fixtures and auxiliary callers with the
  [Provider migration](../provider-contracts-2026-12-20/MULTIMODAL.md#one-provider-invocation).
- [x] **Shared validation.** Kernel call checks, bounded duplicate-safe
  `json::object`, strict borrowed `OrderedMessages` groups alongside compatible
  history checks. Local schema assertions require selected codec support.
- [x] **Repository tools.** Whole-line reads, consistent binary guard, typed
  `grep_with` groups, ranked discovery and checked offsets. Graph status and
  job replay use typed facts, not rendered text. Backend I/O accounting and
  containment remain with the owner.
- [x] **Round and dispatch.** Shrink each offer before disclosure. Validate
  original, revised and final proposals. One paired approval/dispatch port,
  separate State and child-read ports. Bounded job and MCP projection.
- [x] **Journal and settlement.** Typed admission, invocation start, context
  check/read and settlement through Store, JSONL, delegates and host wrappers.
  Keep original ordered receipts, paid results and retry fences.
- [x] **One Rust source change.** Replaced the old implementor methods and
  migrated in-tree callers. [Host migration](../../docs/SDK.md#port-a-rust-host).
  No lockfile, product pin, durable format, release or deployment change.

### `4f186dbf` — grant and failure review

- [x] **Review fixes.** Recheck frozen grants at dispatch and effect entry,
  pair approval with the concrete tool, and retain original output faults.
  Preserve reported usage without clearing uncertain sends. Reject duplicate
  JSONL settlements. Correct discovery continuation and bounded MCP output.

### `8c3ff7b6` — managed Sessions and selectable Stores

- [x] Ported Agents, owners, adapters and examples to one Turn API.
  Bound native Inputs, approvals, lifecycle gates, specialists and finite
  timed media to existing authority. Extracted SQLite and added optional
  backend profiles without changing stored or wire formats.
  [Host migration](../../docs/SDK.md#port-a-rust-host).

### `cbc8761f` — independent MCP selections

- [x] Separated Tool installation, prompt resolution and resource reads
  on one selected peer. Recheck the original offer on use.

### `d19d6cc4` through `4e67bc19` — local SDK profiles

- [x] Managed delivery, per-call specialist reservations, keyed self-Sends,
  private child approval review and foreground reconciliation. Fenced SQL
  links and forks, connected MCP selections and native HTTP send hooks.
  [Local validation](#a1-integration-after-9c13c942). No backend enrollment.

### `48a7a7c7` through `f9e9de2f` — ordered Inputs and exact delivery

- [x] Immediate and sealed live Inputs use the same borrowed drive.
  Precompiled Read factories, exact draft and child delivery, named MCP
  template selection and retained PostgreSQL result inspection.
  [Local checks](#a1-checkpoint-f9e9de2f). Signed and pushed on `main`.

### `33e9a090` through `fa593453` — worker trees and finite guidance

- [x] Rank before cloning. Place a prepared branch under its immediate
  parent. Gate indexed-window highlights and final speech separately.
  [Local checks](#a1-checkpoint-fa593453). Signed and pushed on `main`.

## Current work

- [x] **[Admitted text](README.md#selection-on-admitted-text).** Share
  borrowed whole-line windows and matching without changing file admission.
- [x] **[Lifecycle SDK](CONTINUITY.md).** Direct journal claims and enrolled
  Host erasure ports; isolated owners only. No SQLite, Actor or worker opt-in.
- [ ] **Held: production continuation and erasure.** Require
  approved owner, claim, retirement and restore guarantees. No new replay
  or transfer.

### Caller API

[Proposed Rust](AUTHORING.md) · [Pi, Goose, Rig and OpenAI](AUTHORING.md#what-the-other-libraries-teach-us) · [Checks](#caller-checks)

- [x] Design review at `6af45d4c`: compared direct use, typed Tools,
  submission identity, specialist calls, human review and live assistance.
  Distinguished Skydive product behavior from public developer APIs.
  No runtime, performance or parity claim.
- [x] **One coordinated Rust migration.** Use one awaitable prompt or
  ordered request, optional borrowed callbacks and one accepted-part
  Turn view. Port direct, managed and trusted callers together. Preserve
  fallible events, attribution, usage and existing serialized records.
- [x] **Thin typed adapters.** Compile a checked answer contract once;
  use it in direct and supported managed requests. Map a Rust function
  and a typed specialist through the same validation, Tool dispatch and
  release policies. Keep derive and remote dependencies optional.
- [x] **Bound clients.** Attach scoped Inputs and approvals once. Take
  the private watcher before the Session drive. No ambient discovery.
- [~] **Remaining bindings.** Direct and managed drives compose lifecycle
  observation with one preview or combined sink, including a sealed take.
  Local Read factories accept derived or precompiled schemas. Other
  component types, delivery owners and allocation comparisons remain open.

### Managed Sessions

[Target API and migration boundary](SESSIONS.md) · [Acceptance checks](#managed-session-checks)

- [x] Design: one bound Session, two Turn entries, one journal owner.
  Rust source breaks are intentional; durable and wire changes are not.
- [x] **Execution and recovery — one coordinated change.** Replace the
  `run_once*` family with `attach`, borrowed Turn configuration, `run_next`
  and explicit `resume`. Port the Actor owner and child callers first.
  Keep independent controls and the original claim and step gates.
- [x] In that change, commit the checkpoint with the final eligible Read
  receipt. Compose request-aware admission with exclusive claim consumption
  and reservation. Share the fold and driver with direct journals. Migrate
  adapters, examples and SDK guidance; remove superseded entry points.
- [x] Extract backend-neutral erasure without Host or SQLite dependencies.
- [~] **Read recovery.** Pin the verified claim to its journal, scope,
  incarnation and Tool issuer. Revalidate model Tool disclosure for enrolled
  exchanges. A dropped recovery future fences the Agent from claim through
  settlement. No reconstruction after losing that live Runtime.
- [ ] **Storage — independent.** Implement and qualify the Store adapter and
  independent suppression authority under separate backend approval.
- [ ] **Consumer adoption — separate owner.** Demonstrate a smaller
  controller integration with the application's Store, resume authority and
  child accounting. Retire duplicate execution logic only after equivalence.
  No implicit downstream migration or transfer of Session ownership.

### Durable Inputs

[API and lifecycle](INPUTS.md) · [Migration](INPUTS.md#migration-boundary) · [Acceptance checks](#durable-input-checks)

- [x] Design: one scoped Inputs handle, editable ordered content and
  a durable pending-to-draft transfer.
- [x] **SQLite private text.** Bind the current local writer, journal and
  managed client. Use existing keyed Add/Send, revisioned edits, atomic
  pending batches, hold and release, witnessed status and cancellable wait.
  Save an encrypted unsent Agent draft on native pull or proven pre-Run
  recovery. Recheck an observed head under the writer. No implicit driver.
  See [SDK](../../docs/SDK.md#edit-and-follow-a-native-submission).
- [x] **Draft operations.** Anchored stage/move, combined intent and text
  edits, keyed delete, selected and observed-head pull, lost-response
  lookup and fenced pre-Run recovery. The terminal can reopen a transfer
  with `/pending saved ID REV`.
- [~] **Handoffs.** `send_draft` binds one observed private draft to its
  original Host, Store and writer, including live controls. Pull, intent
  change and Send are explicit separate operations, never retargeting a
  claim. Extend exact claim-at-Begin checks to other owners.
- [ ] **Empty selection.** A key can recover a transferred revision.
  No unobserved pop or durable empty outcome until its owner can record
  one without losing the original delivery. Keep autosave separate.
- [~] **Ordered content.** Attached memory Sessions, browser attachments
  and finite takes share `Input::bind_immediate`; `replace_text`,
  `replace_parts` and `move_part` edit a working copy without copying media.
  `read_pending` opens only the observed editable private revision; it
  does not withdraw it. SQLite v81 pending items and drafts
  hold one text payload; immediate web parts do not identify queued revisions.
  No attaching by predecessor receipt or implicit format change. Reuse [model parts](../provider-contracts-2026-12-20/MULTIMODAL.md#small-rust-surface)
  and existing private media custody. Bind immutable attachments to each
  revision; cover authorization, quota, cleanup, suppression and restore.
  Qualify queued media first. Gate files, typed data and same-Turn media
  independently on complete support; no text-only fallback.
- [~] **[Exact delivery](INPUTS.md#wait-for-my-submission).** Private
  `status_keyed` and cancellable `wait_keyed` follow a self-Send across
  moves; even equal-text replacement supersedes it. Private child and
  control waits share the observation loop. Terminal control inspection
  and `/pending delivery KEY` read Add, Send and the matching journal
  evidence in one snapshot. Other backends and remote observers remain open.
- [~] **Callers and backends.** SDK and terminal share control inspection.
  Port the remaining browser, terminal and remote adapters. Distinguish
  admission Hold, Stop, checkpoint resume and delivery reconciliation. Preserve existing
  formats, negotiation and receipts. Qualify each [backend target](INPUTS.md#backend-targets)
  under the storage rollout; require separate format and consumer approval.

### Live multimodal

[Conversation design](REALTIME.md) · [Delivery order](REALTIME.md#delivery-order) · [Checks](#realtime-checks)

- [x] Design: simultaneous tracks, ordered parts, one bounded take per
  submission, explicit recording and one Session driver. No live support
  or device-policy change implied.
- [x] **Finite in-memory binding.** Optional `realtime`: explicitly
  authorized tracks and provider, bounded encoded segments, ordered
  references, timed points and a manual cut. One immediate Runtime
  claim or refusal. Return accepted parts to the caller. Private scoped
  watch over existing wake and Agent events, with gaps on stale cursors.
- [~] **Device and saved boundaries.** Finite takes accept a trusted
  window index with point and pixel checks. Explicit endpoint release
  tracks queued vs presented progress; cancellation, a fresh take or source
  change interrupts old sinks. Verify actual devices, decoders and timing.
  Save explicitly through qualified attachment custody. Integrate durable
  Host Event checkpoints without a second event log.
- [~] **Composition.** Caller-fed `Transcript` replaces partials and
  deduplicates confirmed spans. `inputs.dictate` pins the private draft
  and UTF-8 selection for one keyed save. No recognizer. Clip retention,
  typed data and live capture adapters remain open.
- [~] **Conversation.** Manual takes and whole-route track changes
  between takes use the existing driver. Endpoint progress rechecks consent
  and the Actor Envelope. `call.speech` releases final text only to an
  explicitly authorized synthesis and speaker route. Hands-free capture,
  actual speech adapters and synchronized interruption remain open. Gate continuous
  context and native duplex on disclosure, usage, Tool custody and settlement.
- [~] **[Live tasks and guidance](REALTIME.md#talk-while-work-runs).**
  `take.guide` binds an explicit host Write to one indexed window. An
  [overlay](../../docs/SDK.md#highlight-one-window-without-control) receives
  only the latest eligible highlight. Bind task revision, authorized
  progress, commentary and results. Qualify the actual drawing surface
  separately. No action driver.
- [ ] **Qualification.** Keep hardware, browser permissions, live providers,
  transport changes, storage formats and deployment independently gated.

### Execution hooks

[Typed registration](HOOKS.md) · [Coverage](HOOKS.md#lifecycle-catalog) · [Checks](#hook-checks)

- [x] Design: one selection surface for typed gates and observation,
  preserving runtime authority, Next/Defer and factual Event delivery.
  [Codex and Claude Code comparison](HOOKS.md#reference-crosswalk) is
  not a claim of implemented parity.
- [x] Native SDK profile: [Agent decision and release selectors](../../docs/SDK.md#gate-an-action-and-observe-its-result),
  independent [private local Ask client](../../docs/SDK.md#review-one-private-action),
  exact display, natural vote key and original one-shot consumption.
  No automatic enrollment of existing browser or worker approvals.
- [x] **Native lifecycle.** Add model switch and admission, media
  descriptors, approval, Tool group completion, specialist review and
  live compaction selectors. Preserve observer failures without giving
  observers a veto or a new dispatch path.
- [~] **Remaining hook owners.** Exact recipient hooks share the Runtime
  registry and expire on retirement. Deferral preserves participant
  evidence. Native HTTP chat and standalone compaction support
  metadata-only send veto, first poll and final metering. Project additional
  senders and Runtime, Event and Host lifecycle bindings. Port actual
  handlers with exact registration and continuation custody. Reject
  unsupported required selectors before effects. Never defer Stop.
- [~] **[Review pending actions](HOOKS.md#review-pending-actions).**
  Explicitly composed live SQLite clients recheck private creation paths
  and route decisions to the original service. Other specialist, worker and
  browser approval owners remain separate.
- [ ] **External adapters.** Qualify supervised commands with explicit
  trust, disclosure, resource and recovery rules. Keep other transports
  and side-effecting handlers separate until their owners can prove them.

### Agent composition

[Proposed Rust and MCP APIs](COMPOSITION.md) · [Source boundaries](COMPOSITION.md#what-we-have-and-what-we-need) · [Checks](#composition-checks)

- [x] Design: one Agent usable directly, as a Tool or through MCP.
  Separate reusable configuration from live Session ownership, and
  execution placement from authority.
- [x] **[Implemented profiles](COMPOSITION.md#current-implementation).**
  Fresh direct and typed specialists, named and bounded catalog offers,
  metadata search, progress, exact grants, local recursion and budgets.
  Prepared workers support parent, private and authorized shared groups.
  A private collaborator returns a keyed submission; inspect the same
  child delivery separately. Connected MCP Tools, prompts and resource
  reads are independent. No automatic foreground change or new wire.
- [~] **Reusable bindings and placement.** Repeated `Group::place`
  reserves distinct Sessions in order. Batch preflight pins one lane per
  call; no fallback on denial. `place_nested` consumes a prepared branch,
  preserving its immediate parent, distinct lanes and root accounting.
  `place_each` reserves fresh model-only Sessions on demand in an authorized
  parent or shared group. Reject aliases of the parent or any live or
  retiring member. Discovery holds no worker slot. Private-process
  and nested factories and workspace waits remain open. Negotiate additions
  to the existing `agent` schema separately.
- [x] **[Handoff](COMPOSITION.md#who-answers-next).** The [application
  coordinator](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
  fences its planner before the send and selects the reviewer only after
  exact Turn and binding reconciliation. No Session or driver transfer.
- [~] **MCP integration.** Pin connected selections to one source and
  original revisions; recheck on peer entry, pagination and release.
  Template reads require both name and exact expanded URI. `PinnedData`
  rechecks the selection around an explicit host projection. Revocation
  retires data and installed Tools. Compose with actual approved local
  skills under the application’s disclosure checks.
  Separate consuming remote content from serving an existing Agent.
  Gate richer media and server prompt publication on explicit support.

### Composable storage

[Design and examples](STORAGE.md) · [Rollout](STORAGE.md#rollout) · [Acceptance checks](#storage-checks)

- [x] Design: first-class SQLite, PostgreSQL and JSONL; standalone,
  application-owned transaction and bring-your-own-Store paths. No
  implementation, schema change or downstream adoption implied.
- [x] **S1 · Ownership.** Review real caller and Host dependencies alongside
  [managed Sessions](#managed-sessions). Specify who reads, checks, commits
  and reconciles each fact. Group capabilities by consumer, not by engine.
  Identify authoritative async checks and native transaction boundaries.
- [x] **S2 · Extraction.** Move SQLite mechanics to `aw-store-sqlite`; make
  `aw-store` a thin facade. Migrate existing imports and feature forwarding.
  Keep the SQLite directory, lock, schema, JSONL records and wire behavior.
  Retain independent coordinator contracts when reviewing `aw-session`.
- [x] **Local SDK profile.** Shared transitions, bounded async Session
  access, scoped listing and exact idle-head forks on SQLite and JSONL.
  Native borrowed transaction admission on both SQL adapters. PostgreSQL
  additionally supports single-owner text Sessions on provisioned relations.
- [ ] **S3 · Remaining owner services.** Qualify final Read receipts,
  claim consumption, reservations, application-transaction submission
  and forks under proven schema, writer and application ownership.
  A backend accepting ordinary Turns has not proven recovery.
- [~] **S4 · PostgreSQL.** Standalone and borrowed forks copy only
  settled history at an exact idle head. Transaction-local creation and
  read-only blocked-head inspection cover the original receipts and
  detached result. Both SQL adapters fence workflow links; these are not
  delivered Inputs. Resolve schema, Queue publication and migration approval.
  Implement the common contract on real PostgreSQL, including scoped pool
  reuse, concurrent access, fencing and ambiguous commit reconciliation.
  No claim of full Host support at this stage.
- [ ] **S5 · Rich services.** Remove concrete SQLite assumptions at actual
  Host call sites as coordination, identity, budget and child accounting,
  context, events, maintenance and lifecycle services qualify. Require the
  supported service before effects. Leave unqualified operations unavailable.
- [~] **S6 · Consumers.** Both borrowed SQL paths run with a private
  application ticket. Demonstrate an application-owned journal in a real
  consumer over existing records. Compare the ownership
  and integration code removed, not the number of tables adopted.
  [Platform](STORAGE.md#abird-platform) keeps its own S1 decision; any
  Platform/Z change requires separate authorization and qualification.
- [ ] **S7 · Distribution.** Separate capabilities from backend features.
  After qualification include all three in Full, SQLite selected locally;
  keep independent SDK features and minimal and stateless builds. Review CLI
  spelling, compatibility, startup failures, help and operator guidance.
- [ ] **Held independently.** Durable format and schema changes require
  explicit approval. No implicit migration, recovery enrollment, erasure,
  [restored-State activation](../restored-state-authority/TODO.md) or release.

### Consumer APIs

- [x] [Consumer contracts and migration paths](CONSUMERS.md) for Platform
  and Dotlink. Published through `02ad6798`; Dotlink adopted that revision
  separately in `7ff01c4`.
- [x] AW exact receipt checks, finite Job parsing, pinned reads and staged
  credit, request-aware journal, Process capture and sinks, filesystem
  preflight, line spans, runtime exports and shared bounded JSON.

### Execution resources

[Enforcement and boundaries](RESOURCES.md) · [CLI](../../docs/CLI.md#resource-limits) · [SDK](../../docs/SDK.md#hosted-session-workers)

- [x] Optional trusted limits; Linux delegated cgroup v2 and pre-exec
  placement. Separate workload, Session and worker envelopes; shared
  processes are collective, owner work stays outside.
- [x] Carry private domains through Tool and Job launches, local MCP and
  child placement. Retain ABI 3 installation identity through replacement.
  Inspect live kernel counters and final Process leaf samples.
- [x] A1 disposable units: native task admission including migration at
  capacity, CPU throttling, bounded 32 MiB OOM, per-device bandwidth and
  IOPS control readback, controller write denial and group retirement.
- [x] Locked offline tests across eight affected crates: 1,827 passed,
  33 ignored, no failures, plus both process suites. Separately ran
  the delegated Session/Tool/MCP/Job suite and three ignored tests
  (ABI 3 installation, controller tree and Process OOM).
- [x] Fixed the public parser's command-specific profile prefix. Confirmed
  `--resource-profile` on agent, serve, web and team serve. A1 debug
  loopback: two Turns, one worker, 384 MiB / 125% CPU / 33 tasks read
  back from the kernel. Verified shutdown and refusal without delegation
  or with direct execution before opening a listener or sending a request.
- [x] Follow-up: new Session identities get fresh budgets; explicitly
  bound children share their parent. Standalone per-call placement needs
  no Agent. Rechecked core, managed creation, worker loss, default stack,
  placement, both process suites, delegated execution and named launch.
- [x] Formatting, strict workspace all-target Clippy, kernel, embedded
  `alloc`, worker-only host, stateless, minimal, durable and web CLI,
  generation without defaults, scoped diff and documentation links passed.
  Durable/web cuts retain dead-code warnings.
  No disk throughput, hostile same-UID isolation, remote enforcement,
  production load or deployment qualification.

### Execution placement

[Host API and failure boundaries](EXECUTION.md) · [CLI](../../docs/CLI.md#session-execution) · [SDK](../../docs/SDK.md#hosted-session-workers)

- [x] Published the opt-in checkpoint on `main`: signed `2e4bdb9f` and
  `1bd7ef4a`. Verified the server-default changes below on `pvl-a1`.
- [x] One Agent generation driver, local or resident. Original owner retains
  TurnMachine, claims, provider, live grant/approval pins and journal. Retain
  only a settled reusable worker. Scope loss and retry disarm to the original Run.
- [x] Worker contracts: reviewed filesystem writes, shell, Graph/Jobs,
  routed operations, authored Reads, typed State, hooks, round/revision
  checks, steering, media and structured options. Preserve wave admission and
  ordered receipts. Independent Reads keep the installing authority, including
  under an authored parent. Source-pinned MCP Tools retain the original
  connection and descriptor epoch in the owner.
- [x] Bound host-wide worker processes and lanes through reap. Join private
  shutdown and group member retirement. Lost managed children withdraw
  their original live owner; reactivation requires a fresh authorized entry.
  ABI 3 loss while a UI request is parked retires the connection.
- [x] Private processes by default for server commands, explicit direct and
  Linux Compute choices. Ordinary CLI/RPC and SDK calls remain direct.
  Stock A1 debug launches: no-flag Agent worker death during an outstanding
  provider request left the listener and original receipt intact. Paired web
  and two paired team participants reused distinct private workers across
  Turns and reaped them at shutdown. Team's same-root Store lock correctly
  refused an overlapping Run; interleaved Turns passed.
- Final A1 debug sample, Tools off: 227 verified durable loopback SSE
  replies. Three launches per mode, ten warm Turns each. First/warm median
  ms: direct 49.0/48.9, no-flag process 61.5/53.6, sandboxed 61.3/47.3.
  Worker RSS ~26 MiB including shared pages. Last ten of forty longer
  prompts: 58.1/71.5 ms direct/default. Four concurrent owners, distinct
  workers: 54.9 ms warm median. Local samples, not a speed ranking.
- [x] A1 locked offline workspace with worker, Linux sandbox and native UI:
  3,646 passed, 32 ignored, no failures (including Rustdoc), plus the two
  harness-free process suites. Ran 19 of those ignored Node-backed tests
  separately. Kernel, embedded `alloc`, stateless, minimal, durable, web
  and worker-only cuts passed; durable/web retain dead-code warnings.
  Release-output (8) and web/TypeScript (226) passed.
- [x] After the final handshake and authored Read fixes: both process suites,
  including a real stdio MCP Tool and a nested per-call process, plus nine
  focused tests (HTTP death, managed children, media, structured options,
  stack, placement and ABI 3). Core/MCP: 379 passed, 3 ignored.
  Generation without defaults: 3 passed.
  Formatting, strict workspace all-target Clippy (`--no-deps`) and
  scoped diff checks passed. No-flag paired web and team rerun: six
  replies, stable worker identities and confirmed shutdown.
- No Wasm engine, MCP resource worker or generic plugin cohosting. No live
  providers, release performance, production load or deployment qualification.

## Tests and verification

### A1 working tree after `fa593453`

Linux, Rust 1.95, locked/offline Cargo. Coverage overlaps. The workspace
run preceded the final group-wide alias check, terminal delivery command
and typed specialist preflight.

- [x] `cargo test --workspace --locked --offline --no-fail-fast` with
  [test-only Git isolation](../../docs/BUILD-STATUS.md#validate-the-current-candidate):
  177 libtest suites including Rustdoc; 3,677 passed, 0 failed, 27 ignored.
  Both harness-free process suites passed.
- [x] Formatting, scoped diff and strict all-target Clippy (`--no-deps`) for
  the workspace and all-feature Core, Host, SQLite and MCP passed.
- [x] `cargo test -p aw-agent-core -p aw-store-sqlite --all-features`:
  1,034 passed, 2 ignored. Core `--no-default-features` authoring, generation
  and specialists: 14 passed. Reopened Actor delivery check passed.
- [x] Host `--features worker --test component_workers`: native and sandboxed
  batches reused one reviewer offer. Aliased bindings and a second-call
  veto each denied both calls; the next batch acquired both slots. Six
  completed children observed, none invented on denial. Revocation stopped
  further allocation. Rechecked strict Host lint on this fixture.
- [x] MCP `--test connected -- --ignored` (local Node): ordered prompt
  review, expiry before projection and revocation during resource projection.
  Release-output (8) and the six browser suites (206) passed.
- [x] Final alias and delivery changes: reran both strict Clippy profiles,
  native and sandboxed workers, Host placement (5), Core specialists (9),
  SQLite Queue/control (14) and the reopened Actor. A mismatched Add and
  Send was refused. Rebuilt `aw`: four native PTY tests passed, including
  live and stale steer/interrupt. After restart, the original keys found
  Turns 2 and 3 separately; an edit superseded the original submission
  and a pull withdrew it.
- [x] After typed preflight and waiter cancellation: all-feature Core
  (394 passed, 0 failed, 1 ignored), reduced Core callers (14), reopened
  Actor, native and sandboxed component workers, both strict Clippy
  profiles, formatting and diff checks passed. [Caller cases](#caller-checks).

### A1 checkpoint `fa593453`

Linux, Rust 1.95, locked/offline Cargo. Overlapping local coverage.

- [x] `cargo test --workspace --locked --offline --no-fail-fast` with
  [test-only Git isolation](../../docs/BUILD-STATUS.md#validate-the-current-candidate):
  177 libtest suites including Rustdoc; 3,676 passed, 0 failed, 27 ignored.
  Both harness-free process suites passed.
- [x] `cargo fmt --all -- --check`, `git diff --check` and strict Clippy
  (`--all-targets --no-deps -- -D warnings`) for the workspace and
  all-feature Core and Host passed.
- [x] `cargo test -p aw-agent-core --all-features`: 393 passed, 1 ignored.
  Core `--no-default-features` authoring, generation and specialists: 14 passed.
  `cargo test -p aw-host --features worker --test component_workers` passed.
- [x] Offline `bash scripts/bootstrap.sh`, release-output (8) and the six
  [browser suites](../../docs/BUILD-STATUS.md#validate-the-current-candidate)
  (206) passed. No hardware, live provider, schema or deployment change.

### A1 checkpoint `f9e9de2f`

Linux, Rust 1.95, locked/offline Cargo. Overlapping coverage, not additive.

- [x] `cargo test --workspace --locked --offline --no-fail-fast` with
  [test-only Git isolation](../../docs/BUILD-STATUS.md#validate-the-current-candidate):
  3,676 passed, 27 ignored, 0 failed. Both process suites passed.
- [x] `bash scripts/bootstrap.sh`, `cargo fmt --all -- --check`, `git diff --check`, strict
  workspace Clippy (`--all-targets --no-deps -- -D warnings`) and strict
  all-feature Clippy on Core, Store, SQLite, PostgreSQL and MCP passed.
  Release-output (8) and the six browser suites (206) passed.
- [x] `cargo test -p aw-agent-core --all-features` (393 passed, 1 ignored),
  Core authoring/generation/specialists without defaults (14) and
  `cargo test -p aw-store-sqlite --all-features --lib` (406) passed.
- [x] `cargo test -p aw-cli --test host_inputs` (3),
  `cargo test -p aw-host --features worker --test component_workers` and
  `cargo test -p aw-mcp --test connected -- --ignored` (Node) passed.
  No live provider, hardware or remote execution.
- [x] SDK client `test_owner_join.py --restart-pending --drive-pending`
  and `test_owner_join_binding.py` passed with the local debug owner. The
  saved key drove the original request; a changed reviewer stayed fenced.
- [x] `cargo test -p aw-store --all-features --test admission` on SQLite
  and the ignored PostgreSQL case on an isolated local socket passed.
  Uncommitted creation stayed invisible. Writer loss retained the result
  for inspection, not adoption. No product schema or recovery change.

### A1 integration after `9c13c942`

Local Linux working tree, locked offline Cargo. The pinned Nix shell lacked
its cached bootstrap dependency; used the available Rust 1.95 toolchain.
No production schema, owner enrollment, paid provider or device activation.

- [x] `bash scripts/bootstrap.sh`, `python3 tests/release_output.test.py`
  (8) and the six [browser suites](../../docs/BUILD-STATUS.md#validate-the-current-candidate)
  (206) passed.
- [x] `cargo test --workspace --locked --offline --no-fail-fast`:
  3,676 passed, 27 ignored, 0 failed, plus `session_residency` and
  `component_workers`. Used [test-only Git isolation](../../docs/BUILD-STATUS.md#validate-the-current-candidate).
  Without isolation 16 synthetic Git tests hit the missing signing socket;
  the ABI 3 unsolicited-output assertion also failed once, then passed
  unchanged. No signing configuration change or flake fix claimed.
- [x] `cargo test -p aw-agent-core --all-features`: 393 passed, 1 ignored.
  `cargo fmt --all -- --check`, `git diff --check` and strict
  `cargo clippy --workspace --all-targets --no-deps -- -D warnings` passed;
  also all-feature Clippy on Core, Store, SQLite, PostgreSQL, MCP and the SDK host.
- [x] Reduced `cargo check --no-default-features`: kernel, embedded `alloc`,
  stateless and minimal CLI, Store alone and each of `sqlite`, `jsonl`,
  `postgres`, `erasure`. Normal dependency trees excluded unselected engines.
  Core authoring, generation and specialists without defaults: 14 passed.
- [x] `cargo run -p aw-sdk-example` with and without `--features media`:
  one completed Turn each, the ordered request included the 501-byte WebM.
  Default graph excluded media, HTTP, SQLite and schema derivation.
- [x] `cargo test -p aw-store --all-features --test admission` and its
  ignored PostgreSQL case on an isolated socket. Two services, independent
  fork advancement, stale/busy source refusal, borrowed rollback and
  same-key inspection. No fault injection or application migration.
- [x] `cargo test -p aw-host --features worker --test component_workers`,
  `cargo test -p aw-mcp --test connected -- --ignored` (local Node) and
  `cargo test -p aw-cli --test http_providers` (68) passed. The worker
  case exercised two reservations for the same Tool in one batch.
- [x] `examples/sdk-client/test_owner_harness.py`: the warm worker initially
  refused the changed Tool declarations after activation. Retire its old
  image on install, not preparation. Fresh run: six Turns, nine fixture
  calls; empty offer, sibling isolation, withdrawal and restart passed.
- [x] [SDK handoff](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children):
  `test_owner_join.py` default, `--restart-owner`, `--restart-pending`
  with and without `--drive-pending`, and `test_owner_join_binding.py`
  passed against local owners. Recheck the publication receipt, not the
  create response's Agent view. A later admitted binding stays fenced.
  `test_owner_siblings.py` and `test_owner_resume_run.py` also passed:
  shared root, restart, exact child cancellation and successor isolation.

### Shared SDK checkpoint

A1 Linux, combined source through `cbc8761f`. Suites overlap. Cargo ran
locked and offline. No hardware capture, live provider or deployment.

- [x] [Shared gate](../../docs/BUILD-STATUS.md#validate-the-current-candidate):
  `bash scripts/bootstrap.sh`, `cargo fmt --all -- --check`,
  `python3 tests/release_output.test.py` (8) and the six listed
  `node --test` suites (206) passed.
- [x] `cargo test --workspace --locked --offline --no-fail-fast`:
  3,676 passed, 27 ignored, 0 failed. Both process suites
  (`session_residency`, `component_workers`) passed separately from
  the libtest count.
- [x] `cargo test -p aw-agent-core --all-features`: 393 passed, 1 ignored,
  including the finite take, typed specialists and lifecycle gates.
- [x] `cargo clippy --workspace --all-targets --no-deps -- -D warnings`
  and all-feature Core and Store Clippy passed. Rechecked all-feature
  Core after the final capture and observer edits.
- [x] `cargo check --no-default-features`: `aw-agent-kernel`, `aw-embedded`
  with `alloc`, `aw-cli` stateless and `minimal`. Checked `aw-store` with
  no features and each of `sqlite`, `jsonl`, `postgres`, `erasure` alone;
  `cargo tree -e normal` excluded unselected engines and SQL clients.
- [x] `cargo test -p aw-store --all-features --test local --test admission`:
  2 passed, 1 ignored. SQLite and JSONL scoped forks, original receipts,
  independent advancement and stale-head rejection. No new PostgreSQL run;
  [earlier fixture and limits](#storage-checks).
- [x] `cargo test -p aw-agent-core --no-default-features --test authoring
  --test generation --test specialists`: 14 passed.
- [x] `cargo test -p aw-mcp --test connected -- --ignored`: one local Node
  stdio peer passed, including list invalidation and exact resource reads.

### Caller checks

- [x] **Public Rust examples.** The [SDK host](../../../examples/sdk-host/README.md)
  shares cancellation, preview and final-result handling between text
  and optional ordered media. Core tests exercise direct, managed and
  trusted submission, ordered callbacks and one preview copy. Cancelling
  the parent after the review or rejecting its preview kept the settled
  child attempts without a retry.
- [ ] **Keep the common path cheap.** Compare the same in-memory
  provider and Tool workload before and after migration: allocations,
  first released delta and total drive time with observation off and on.
  Check one invocation, no hidden background task and no per-token
  allocations introduced by the facade. Record actual results before
  claiming a performance improvement.
- [x] **Direct and delegated review.** [One closed schema](../../../crates/aw-agent-core/tests/specialists.rs)
  with a granted lookup. Only the summary reached the parent. Refusal,
  incomplete and invalid answers retained the original finish and usage
  without retry or private disclosure. A local type mismatch did not
  rerun the review. Unsupported schema or fixed Tool combination: no
  parent or child invocation. Registration alone granted nothing.
- [ ] **Other callers.** Follow the [same review](AUTHORING.md#follow-one-review-through-the-library)
  through [submission wait](#durable-input-checks), [nested approval](#hook-checks)
  and [guidance without control](#realtime-checks) as each owner becomes
  available. Check that an MCP Tool cannot acquire host provenance.

### Managed Session checks

- [x] Local fixtures: direct claim race, cancellation, revocation, lost
  admission ACK, retained managed Input, two Reads and request-aware
  successor. No production enrollment.

Reuse these fixtures for the remaining qualification:

- [~] **One interrupted two-Read Turn.** Lost claim ACK leaves the
  journal claimed, the caller fenced, two original Reads and one provider
  invocation. Extend the
  [sealed Read](../../../crates/aw-agent-core/tests/parallel_read_waves.rs)
  and [controller](../../../crates/aw-agent-core/src/control.rs) cases.
  Cut between Reads, after the checkpoint and around admission. Race claims,
  lose an ACK, revoke access and Stop. Compare live and resumed IDs, ordered
  results, remaining allowances and exact prepared send. No repeated Input
  transition, Tool or payment. Leave the queued follow-up untouched.
- [ ] **Child.** Cancel or replace the parent across correction, proven
  capacity retry and interrupted settlement. Count each physical send once,
  reject stale results and preserve the original authority ceiling.
- [ ] **Erasure.** Extend the [owner cases](../../../crates/aw-store-api/src/erasure/tests.rs)
  with two tenants, a child and a shared asset on disposable persistence.
  Race recovery with deletion, interrupt cleanup and restore an older copy
  with and without the barrier. No resurrection or lost settlement;
  preserve the other tenant and quarantine an unprovable restore.
- [ ] Qualify external adoption against its selected build and real owner,
  independently of the [local gate](#shared-sdk-checkpoint).

### Durable Input checks

Use existing [Queue tests](../../../crates/aw-store-sqlite/src/actor_queue/tests.rs),
[owner restart](../../../src/actor_owner.rs), [controller](../../../crates/aw-agent-core/src/control.rs)
and [composer](../../../src/workspace/ui/drafts.rs) cases. These target
outcomes are not current qualification.

- [x] Native SQLite Queue and drafts: 13 cases passed, including activated managed
  client, equal-text replacement versus move, stale batch rollback, lost
  reply, restart and vault sweep, exact witnessed Run and cancellation.
  Core/SQLite strict lint and text-only checks passed. No media, blind
  pop, independent remote authority or other-backend qualification.
- [ ] **Edit while running.** Queue five prompts, attach different content,
  move, merge and pull, then hold and reopen. Compare exact saved order,
  revisions, provenance and part identities. Race a stale batch against a
  claim: one wins, no partial edits. Hidden or protected work is not a move
  anchor or a bypass. Stop still works when the queue is full.
- [x] **Wait for the right answer — private SQLite.** On the reopened
  [Actor](../../../src/actor_owner.rs), cancelling the waiter at admission
  left the driver running. The original key found the moved submission's
  settled Turn, not a sibling's. The old execution key stayed fenced.
  An edit superseded the observation. Terminal lookup checked the original
  Add/Send pair across restart. No remote waiter qualification.
- [ ] **Lose the pull response.** Cut before commit, after commit and
  before the composer receives the draft. Reopen to exactly one pending
  item or one unsent saved draft with intact attachments. Repeat the same
  key: never pop the next item or overwrite a newer draft. No dispatch.
- [~] **Live delivery.** Private tests cover both control kinds and a
  pull-to-steer with lost acknowledgement. Distinguish blocked delivery,
  an applied control and a settled Turn. Race intent changes with Turn
  completion and cancellation. Keep the exact boundary
  and original receipts; no retargeting, repeated work or double charge.
  Distinguish proven unstarted recovery from a witnessed Run and an
  unknown effect. Reuse the [checkpoint scenario](#managed-session-checks).
- [ ] **Content and owners.** Interrupt an upload, revoke access, remove
  a shared reference and reopen with a missing payload. Check ordered
  delivery or explicit refusal, no unauthorized disclosure or lost shared
  bytes. Run across qualified owners with the [storage checks](#storage-checks);
  verify that reopening or inspecting alone cannot start work.

### Realtime checks

- [x] Design review at `6af45d4c`: checked live media and Hook examples
  against the current kernel, Agent, provider and Event boundaries.
  Preserved the seven caller examples for queueing, Turn execution,
  conversation, dictation, recording, mixed takes and hook selection.
  Markdown, local links, sample JSON/TOML and scoped whitespace checked
  locally. Proposed Rust APIs, not compiled or runtime evidence.

- [x] [Finite journey](../../../crates/aw-agent-core/src/control/tests/capture.rs):
  real Actor and scripted provider, original audio and window clips,
  pointer and typed text; microphone denial, held mailbox, incomplete
  interval, stale key, cancellation, watcher gap, separate caption and
  speech revocation and silent video answer. The same Session accepts an
  ordinary ordered Input next.
  This checks normalized input, not the capture device or a live service.

Use bounded synthetic sources and real owners first.
Keep live provider, device, privacy and latency claims separate.

- [ ] **[One demonstration](README.md#ask-show-interrupt-return).**
  Carry one shared-window question from capture to answer. Point at a
  moving object, interleave audio, video, pen, still and typed text.
  Verify the exact frame, geometry, interval, part order and single claim.
  Deny screen transmission before the first remote byte, then exercise
  an authorized take. Interrupt playback, explicitly save a separate draft
  and reopen it with devices off. Check the same [hook decisions](#hook-checks)
  and [delivery receipts](#durable-input-checks), not a second test harness.
  Also submit silent video and get a non-text answer. Reject missing
  tracks, incompatible combinations or ambiguous timing without substitution.
- [~] **Show, guide, act.** The finite journey denied a nonexistent frame,
  queued the corrected mark at the original timestamp and expired the
  viewer at Turn end. The Tool was hidden on unbound Turns. Verify actual
  rendering. With a fake driver, change focus during review, take over
  mid-batch and finish a superseded delegation late. No stale action,
  suppressed settlement, duplicate effect or stale success announcement.
  Reject a route that cannot withhold automatic speech or dispatch.
- [ ] **Control and latency.** Delay the display and reorder frames under
  load. Measure capture-to-preview, end-of-take to first released response,
  synchronization error, interruption-to-silence and peak buffered bytes.
  Revoke a source and confirm no new frames; fence late data and old IDs.
  Stop and mute still work during a stalled hook, Tool or saturated link.
- [~] **Compose and recover.** Private draft checks cover stale edits,
  repeated finals and partial dictation. Lose a save or submit reply and
  reconnect a viewer across a gap. Check original receipts, no accidental
  recording or replay, and
  [durable Input recovery](#durable-input-checks). A hold blocks immediate
  delivery. Reopening never restarts a device.
- [ ] **One paid outcome.** Interrupt mixed audio and video with a Tool
  outstanding. Check actual per-sink positions, bounded context, no
  duplicate execution, accurate charge or explicit uncertainty. Reuse
  [Session checks](#managed-session-checks) for fencing and settlement.

### Hook checks

- [x] Native gate: original retry ordinals, Tool receipt versus model
  projection, withheld answer and broadcast, Stop after receipt, observer
  panic, three concurrent Asks, closed/foreign displays, conflicting vote
  and consume-once replay.
- [~] **Same decision, one owner.** The resident parent exercised a named
  `child::start` veto and `child::finished` observation. Compare direct and
  resident Turns with admission, changed arguments, approvals, a completed
  group, model retry and result filtering. Observe each actual boundary
  once; never reuse stale approval or rewrite the receipt. Compare the
  disabled path with existing behavior and allocations.
- [ ] **Nested review.** Approve creation, deny one child effect and
  leave another pending. Lose the reply and replace the reviewer or
  writer. No blanket approval, stale vote or second dispatch.
- [ ] **Fail safely.** Race Stop, lost owner and revocation with Defer.
  Cover a timeout, invalid response, late continuation and failed
  post-effect delivery. No unauthorized action, blocked cleanup, replay
  or skipped settlement. A viewer cannot veto a completed operation.
- [ ] **Completion and children.** Bound a requested follow-up across a
  narrower child and a parent. No feedback loop, inherited device or
  implicit execution after failure, cancellation or user interruption.
- [ ] **Real adapter.** Reject an untrusted or changed command and an
  unsupported required selector before activation. Exercise a bounded
  supervised handler, changed recipient and lost acknowledgement. Keep
  private content out of payloads, errors and ordinary diagnostics.

### Composition checks

- [x] Design review against `6af45d4c`: checked native recursion, placement,
  root exclusion, MCP client/server and child-grant boundaries. Matched
  all 32 original examples and diagrams to the discussion. Documentation
  only; no compiled, device or provider qualification.

- [x] Direct specialists: nested accounting, typed projection, Stop,
  original offer revocation/regrant and bounded discovery. A1 placement
  suite: parent, private and shared workers. Private child submission
  and original Turn lookup survived worker change. A scoped wait checks
  the second Send. Connected stdio peer: separate Tool, prompt, template
  and exact resource grants.

Extend [recursive delegation](../../../src/subagents.rs), [worker groups](../../../crates/aw-host/tests/component_workers.rs)
and [the child handoff](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children).
Use [one end-to-end interaction](COMPOSITION.md#bring-everything-together)
for the joint checks, not a new test matrix.

- [ ] **Two specialists, one parent.** Ask about the animation. Route
  research to a dedicated worker and review to the actual parent.
  Verify the query and exact diff each sees, permitted result and
  original Turn. No microphone, transcript, extra grants or ambient
  MCP credentials in either child.
- [~] **Recurse without widening.** Native and sandboxed process fixtures:
  catalog research called a named checker in the researcher's private
  group, refused root substitution and returned an unused lane. Five
  delegations, six child calls on one original Turn. Still check nested
  approval, live revocation and harness replacement during work.
- [ ] **Progress under contention.** With the parent holding its root,
  exercise a permitted immutable review and a conflicting write. No
  nested wait on the parent's own claim. Keep Stop responsive, preserve
  unrelated group members, and settle original effects after cancellation.
- [ ] **Fresh versus persistent.** Distinct fresh calls share no private
  state. Address an existing Session twice, lose a reply, interleave an
  unrelated Input and reconnect. Recover only the original correlated
  result, without re-creation, replay or answering from the latest Turn.
- [~] **Discovery and handoff.** A retained metadata Read let the original
  group reuse its slot. Revoke or replace a ranked Tool between
  disclosure and entry. No hidden name or fallback by alias. Interrupt
  a recipient change at enqueue; reconcile one foreground owner or
  leave routing fenced, never two speakers.
- [~] **MCP boundaries.** Exercise a prepared child Tool and bounded
  prompt/resource reads. Reject stale, ungranted or unsupported content.
  Check current server advertisements independently. No implicit model
  call, privilege change, silent media conversion or duplicate charge.

### Storage checks

Use one behavioral suite for supported operations, not an engine-by-feature
matrix. Extend the [managed scenarios](#managed-session-checks); test the
real ownership boundary. Current local coverage:

- Same scripted Core Agent on SQLite, JSONL and PostgreSQL: create,
  first Turn, reopen, original receipt and scoped listing. PostgreSQL 18.7
  on a disposable local socket: two service instances, one winning claim,
  stale cursor rejection, tenant checks and writer replacement. A successor
  inspected the detached fixture result without claiming the blocked head.
- Borrowed SQLite and PostgreSQL transactions: reservation, admission
  and workflow rollback or commit together; exact lookup and duplicate
  refusal. These are owner-provisioned fixture relations, **not** AW DDL,
  an enrolled payment system or a fault-injected ambiguous commit.
- Optional erasure protocol passes suppression and interrupted cleanup
  fixture. No stock enrollment. Host still owns its authenticated calls.
  See [engine limits](../../docs/SDK.md#choose-a-session-store).

- [ ] **Common contract.** Create, list a bounded page, reopen, fork and
  advance history. Compare ordered receipts and exact admission across
  owners. Race stale writers; keep a paid result if attachment loses CAS.
  Refuse unsupported capabilities before disclosure or side effects.
- [ ] **Application transaction.** In each SQL engine, abort after AW
  admission but before workflow completion: no intent, consumed claim,
  reservation or workflow change survives. On commit all survive once.
  Lose the ACK and reconcile by the original key without another send.
  Include [workflow-linked enqueue and fork](STORAGE.md#submit-and-fork-under-the-right-owner):
  no wake before commit or on rollback; no live obligations on the fork.
  Check the same semantics against a journal over application-native facts.
- [ ] **Engine-specific.** JSONL: interrupted append, durable-before-effect
  ordering, owner exclusion. SQLite: contention, reopen and recovery,
  standalone file identity and no application schema takeover. PostgreSQL:
  two real service instances, writer replacement, connection loss, rollback,
  migration exclusion and tenant isolation on pooled reuse.
- [ ] **Integration.** Exercise actual CLI and Host callers. Select each
  SDK backend independently, inspect dependency cuts, and verify Full,
  minimal, stateless and kernel builds. No PostgreSQL connection at local
  startup or fallback on explicit configuration failure. Run the combined
  workspace gate and compare representative admission, append, reopen and
  listing costs against the SQLite baseline before changing defaults.
- [ ] **Qualification.** Distinguish backend support, native platform and
  distribution checks, consumer migration, recovery and erasure approval.
  A passing shared suite alone qualifies none of the latter.

### Consumer API checks

- [x] A1 locked/offline workspace: 3,659 passed, 26 ignored, no failures;
  both worker programs, formatting, strict workspace Clippy, release checks
  (8) and web tests (206) passed. Covered pre-approval refusal, lost start
  ACK, tight timestamped MCP pages, skipped/replaced Jobs, delivery gaps,
  Process overflow and resolved mutation checks.
- [x] Reduced builds: Control without dependencies and with JSON only;
  Tools Job wire and async manager separately; Process without Agent;
  text Core and HTTP-free provider codecs. Control wire (35), finite
  Tools (280) and Job-output Process (19, one ignored) suites overlap.
- [x] After review: validated resident Job profiles, preserved Tools JSON
  overflow errors and checked controller writer loss and uncertain launch.
  Strict workspace and reduced Process Clippy, formatting, six library
  suites (954 passed, 4 ignored) and Session residency passed. Not a second
  full workspace run.
- [x] Local review: keep text continuations on scalar boundaries at raw
  page cuts and live writer tails. Finish never grants delivery credit.
  Spool failure wakes readers before drain completion. Durable tasks can
  use Process facts without the batch compiler (111 durable-only tests).
  A1 Rust 1.95: formatting, strict all-target Clippy and locked/offline
  library tests for Tools, Tools adapter and MCP passed (753 passed,
  2 ignored). Both stdio tests passed separately on Linux. Offline Nix
  shell realization hit a fixed-output hash mismatch before Cargo.
- [ ] Verify the corrected Job APIs in final
  [consumer builds](CONSUMERS.md#what-would-qualify-adoption) at their
  selected pins. Platform integration and live rollout remain separate.

### Local SDK mechanisms

- [x] Review on A1: strict workspace Clippy, formatting, 746 Core/provider/Tools
  tests (1 contention measurement ignored), scoped erasure and 68 HTTP
  loopbacks passed. Reduced suites overlap. Live vetoes settle before
  sealing; failed claims stay fenced. No production lifecycle opt-in.
- [x] A1, locked offline: workspace 3,652 passed, 26 ignored, no failures;
  both process suites, strict all-target Clippy and formatting passed.
  After tightening approval and terminal checks, Core/provider Clippy,
  420 focused tests (1 ignored) and 9 reduced codec tests passed, including
  native reader parity. Overlapping suites, not a second workspace run.

- [x] A1: `aw-tools` read-only library (114), no-default Core generation,
  parallel Read waves and retry (39). [Lifecycle fixtures](CONTINUITY.md#local-qualification)
  exercise the direct journal and independently enrolled Host protocol.
  No stock backend opt-in or restored-State activation.

### Original migration and review

- [x] `cargo test --workspace --locked --offline --no-fail-fast`:
  3,625 passed, 24 ignored, 0 failed after review.
  Includes SDK fixtures, loopback codecs, legacy history, Store, JSONL,
  delegation, owner reopen and ordered parallel tool receipts.
- [x] `cargo run --locked --offline -p aw-sdk-example`: local fixture
  completed one Turn through the registered provider and extension.
- [x] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked --offline -- -D warnings` and `git diff --check` (owned paths).
  [Shared gate](../../docs/BUILD-STATUS.md#validate-the-current-candidate):
  bootstrap before migration checks; release-output (8) and six Node
  suites (206) passed again after review.
- [x] Locked offline `cargo check --no-default-features`: kernel, embedded
  with `alloc`, CLI stateless and `minimal`. Core without default features:
  `cargo test -p aw-agent-core --no-default-features --test generation` (3).
- [x] Covered escaped and nested duplicate keys, joined arguments, swapped
  IDs, unsupported assertions, CRLF, form feed, oversized later lines,
  atomic grep groups, cancellation, paging limits, literal truncation suffixes
  and typed Graph dependencies.
- [x] Round-policy veto, empty follow-up, revisions, reviewed dispatch, authored
  reads, State and no-effect denials. Journal capture vs absence, projection
  without capture, refusal proof, authority segments and paid results crossing
  writer epochs. Owner reopen passes on default stacks; cancellation uses the
  exposed revision, not the internal event sequence.
- [x] Review regressions: revoke/regrant before send and effect, substituted
  approval, rejected streams with usage, duplicate settlement, cancelled
  preflight, device limits, MCP text, JSON scalars and clipped ranked pages.
- [x] Local test-profile scan probe, same in-memory 4,096 lines, limit 200,
  median of three 100-scan trials. Typed vs rendered: sparse (1/32)
  76 vs 87 allocation calls and 1.07 vs 1.12 ms/scan; dense (every line)
  77 vs 89 and 0.224 vs 0.290 ms/scan. Not a release benchmark or a
  before/after speedup claim.
- [ ] Before lifting lifecycle holds: crash during cleanup, restore older
  backups, check unrelated tenants, shared assets, stale claims, unknown
  sends and missing successor evidence. No live qualification implied.
