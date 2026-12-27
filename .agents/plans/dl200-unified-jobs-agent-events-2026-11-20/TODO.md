# DL-200 — R6 simplification review + implementation queue

Base: `f035a00031b8f5879f4d77f3fd14bfe02b89305c`

**19 December 2026 — L5 qualification on top of AW `main` `d2ba4427`.**
**43/43 checked for the approved DL-200 R6 implementation and local
qualification.** See the [current handoff](../../docs/CURRENT_HANDOFF.md).
Local qualification is not a release. The strong launcher,
production grants and physical cleanup approvals remain independent.

See the Linux workspace, SDK, package and [dotlink](#dotlink-candidate-check)
results below. Preserve live v54 delivery, replay and disclosure.

**Architecture review — stop the optimization pass here.** No blocking
split in ownership found in the paths traced. Build the next approved
feature on the [existing owners](README.md#concrete-crate-ownership):

- The Agent drives the Turn; TurnJournal records intent and receipts.
  Chat and delegation share route consumption, not their admission checks.
- Direct and Graph filesystem calls share parsing and execution. Keep
  ambient and named-source authority separate. `aw-process` owns child
  lifetime; Job settlement alone cannot release a Sandbox claim.
- Reads, subscriptions and Handlers share EventScan. Agent Input decides
  admission; Queue projects the accepted fact. Host Views and extension
  State recheck access after callbacks. No second queue or recovery ledger.

**Consumer check · `17ef436e`.** In Linux Workspace, a local `rw` grant
limited to `batch,edit` admitted two nodes. A failed match enabled the
second edit via `1.fail`. Only that settled edit entered Changed. After
external restoration, Activity still showed node 2 under the failed
parent. `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`
passed 21/21. At `69d59e98`, the same check separated a restored edit
from pre-existing staged and unstaged Git changes (24/24 plus three
repeats). At `767d1104`, a Batch of 33 edits verified that Recheck
prioritizes the selected file within 32 reads and reports partial
coverage. Inspection adds no ACK path or recovery owner.

**Native Activity consumer · `fda85f97`.** The SQLite owner admitted a background
read Graph with only `batch,read` selected. After another Turn, Activity
checked the original publication via Control `jobs.list` + `jobs.get`, not
the tool handoff text. It rejected a replaced history and did not expose
hidden synchronous success. A separate Bash run followed one Process
through settlement without a stream read, ACK or recovery action.
At `71e2aab3`, nine Graphs paged 8 → 1 → 8 through the original Turn
continuation and fresh checks. At `384e796a`, File Activity returned an
empty page for a failed synchronous Batch with an observed successful
edit. A node observation is not a publication grant. At `b59f50b3`, holding
the second Turn's response kept the feed readable but disabled Job checks.
Only an explicit selection after release opened the first Turn's Graph.
[Linux checks](../session-workspace-ux/TODO.md#tests-and-verification).

**Process Action consumer · `f99cbb37`.** The [opt-in Node checks](../harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification)
read a selected Turn through its original Actor and journal. A separate
stop Action could not substitute a Graph or node for the Process root.
Separately, `cargo build --locked --offline -j 2 -p aw-owner-client-example
--example copy_finite` and the workspace `jobs_list` binary with
`AW_COPY_FINITE_EXAMPLE` set and `--ignored copy_finite::` passed.
A lost ACK reply and a later unsent ACK needed different recovery;
the SDK exported the original 32,775 bytes after reopening. Neither
operation grants Activity control or delivery credit.

**Linux consumer rerun · `b59f50b3`.** Both Actions and the SDK copy
passed again. The `aw-mcp` tests `--ignored live_dotlink_stdio` passed
with `AW_DOTLINK_STDIO_TEST_BIN` pointing to the local working-tree build.
Typed media survived transport. Reading the tail and a later range did
not authorize ACK across an unread prefix. Not a clean dotlink build.

Both `sandbox_repository --ignored` and `sandbox_bash --ignored` passed
with `AW_TEST_BWRAP` and `AW_TEST_BASH` set and `AW_TEST_RUNTIME_DIRS`
limited to Bash and its loader/libraries. Verified read-only input,
writable output, loopback isolation and the same profile for direct and
Graph Bash. Not strong containment or approval to release a physical claim.

**Consumer rule:** trace admission, effect and recovery.
Change the shared owner only if the consumer would duplicate policy or
custody, bypass a lifetime or replay check, or inherit unbounded work.
Cover that boundary with an existing integration test where possible,
then stop. The wider harness and §10.4 remain paused.

**Later, on demand:** pinned-revision SQL in `routing_resolve`, other
module-local query, allocation and serialization tuning. Revisit against
a measured workload or a concrete defect, not as prerequisites.

**Post-qualification cleanup:** direct and Graph filesystem
tools share the strict `aw-tools` parser and executor. No fallback for old
[arguments](../../docs/TOOLS.md#filesystem-conventions). New CLI grants
use `rw`/`full`; stored labels are unchanged. Ambient and source startup
are separate, with no fallback. Only migration fixtures build v53 Agent
source books. Live and test publishers use the same Event revision owner.
The wake router recovers translated Inputs alongside ordinary subscriptions.
Retained Process pipes select a host spool or Job sink once at spawn.
One filesystem selection drives direct registration and eligible Graph
nodes. [Host pages](../../../crates/aw-tools/README.md#page-sizes) share
defaults and ceilings across schemas and admission. Omitted binary windows
respect smaller format caps. No storage, grant, replay or disclosure migration.

- Linux offline: `cargo test --locked --offline -p aw-tools -p aw-tools-adapter
  -p aw-store -p aw-cli --features aw-tools-adapter/conformance --lib
  --test jobs_list` passed (1,403 passed, 6 ignored; 393 Store including
  both v54 cutovers). Reduced `aw-cli` checks with no defaults, with
  `durable` and with `minimal` passed with dead-code warnings. Strict
  Clippy (`--lib --tests -- -D warnings`) passed for the two tools crates
  with conformance and for Store.
- First cleanup: CLI libraries/binaries, Jobs integration and both tools
  crates passed (1,449 passed, 7 ignored). Stock CLI rejected both obsolete
  mode spellings. Four local SDK fixtures passed: owner harness, siblings,
  finite copy and native steer.
- Follow-up limits and registration: 757 tests passed across `aw-tools`,
  `aw-tools-adapter` (conformance) and `aw-tools-fs-unix`. Format, strict
  tools Clippy, `aw-tools` checks without defaults and with `rw`, and
  `cargo check -p aw-cli --bin aw` passed.
- Grep paging: AW applies the smaller of the configured grep and native
  result caps; direct calls also honor the invocation budget. Graphs seal
  that node cap and preflight the largest enabled reservation. File/count
  pages render as they scan; content lookahead stops at the next hit.
  Both tools suites passed (711 tests), plus format, strict Clippy and the
  shared read-only and `aw-host` library build checks.
- [Catalog composition](../../../crates/aw-tools-adapter/README.md#shared-catalogs):
  host and catalog ceilings intersect for filesystem, grep and Jobs.
  Tool text variables use the registered limits. Direct reads accept
  `parallel` only when advertised.
- Jobs schemas use the runtime `JobProfile` directly, without a temporary
  `Toolset`. Host bounds also narrow defaults and help text. All six
  registered effects match their Actor bindings. Both tools suites passed
  (711 tests), plus format, strict Clippy, `aw-tools` checks without
  defaults and with `read-only`, and `cargo check -p aw-host --lib`.
- One typed Jobs list drives selection and registration. Standalone and
  constructor tests cover the public names, effects and component versions.
- Local constructors drive Jobs registration and Graph size. Direct-only
  catalogs need no Jobs runtime unless requested by a durable owner.
  Bash requiring approval needs spool space for one Process, not a
  Graph of shell nodes. Adapter conformance suite (353 tests), format, strict
  adapter Clippy and `cargo check -p aw-host --lib` passed.
- Routed and reviewed tools reuse one declaration for catalog text and
  admission. A counted native `read` built its schema once through Agent
  registration. Agent core counts compact JSON for schemas and call
  arguments without buffering either encoding. Each retains its own
  inclusive 64 KiB limit. Core and adapter libraries (conformance):
  504 passed, 1 ignored. Format, strict Clippy and `aw-host` check passed.
- Context and history budgets use the same JSON counters. Imported blocks
  are measured from their message parts. Store projects already-checked
  paths and charges source bytes before deduplication. Core and Store
  libraries, both context-flow suites, journal and parallel waves:
  605 passed, 1 ignored. Format, strict Clippy and `aw-host` check passed.
- Summary preparation hashes original nodes directly and reuses each
  selected reference for the dependency check and ordered evidence.
  Typed decoding consumes owned payloads after disclosure checks. Store
  context tests (35), format, strict Clippy and `aw-host` check passed.
- Planning and execution digest the prepared public summary messages
  directly. Journal and device checks still bind their own inputs.
  Core and Store context flow plus inference (112 tests), format, strict
  Clippy and `aw-host` check passed.
- The routing executor hashes the same validated JSON it dispatches.
  Main and child admissions compute both digests from one preparation.
  Store verifies the input against the active strategy and reuses that
  revision only within the transaction. Working Chat and child routes
  share a one-shot receipt update; preflight never consumes the route.
  Routing preparation (19 tests) and the Store follow-up (17 routing,
  journal and harness tests with pipelines) passed, plus format, strict
  library Clippy and default Store and CLI checks.
- Combined cleanup: formatting, 8 release-output and 171 Node tests passed.
  `cargo check --workspace --offline --locked --tests --bins` passed;
  the full Rust test run below predates cleanup.
- Store lists the latest active strategy revisions and the creator's
  bindings in one query per list. Lists and single rows share decoders.
  Binding writes use `RETURNING`; the active scope/role indexes reject
  duplicates and updates check creator and revision before replacement.
  Binding resolution checks the Session index first and probes the user
  index only on a miss. Disabled bindings remain visible to their creator.
  Publication hashes the same validated JSON it inserts. Republishing an
  older definition returns its original revision without changing the latest.
  Routing library (5 tests) and Store routing with pipelines (11) passed,
  plus format, strict library Clippy and the CLI check. After binding
  changes, `cargo check --workspace --offline --locked --tests --bins`
  passed (compilation only).

**Phase 3 checkpoint ([SPEC §18](SPEC.md#18-host-checkpoint-api),
[§25.4](SPEC.md#254-logical-sandbox-resource)):** the Store now fences
exact known layout aliases and all backing Sessions of sharing Agents.
Routed direct and finite native filesystem workers and Linux file
observers hold that fence until their actual work or kernel queue is gone.
Source-aware Processes keep their original durable release path. Routed
legacy shell nodes under `ClosedDescendants` now claim both layout paths
through the original finite Job before spawn. The runner must prove no-start
or permanent private-scope emptiness. Job settlement cannot release a claim.
The [native handoff](../../docs/SDK.md#release-an-unarmed-finite-process-layout)
keeps queued work unarmed. At synchronous spawn both shell policies check
the Tool grant, router registration, original Job, writer epoch, Actor
access generation and current Agent/Sandbox admission. The exclusive
owner retains its Store connection through launch. Best effort has only
a teardown pin. After restart, armed and legacy claims stay blocked by
default. [Manual release](../../docs/CLI.md#release-one-abandoned-process-layout)
records an operator decision, never a Process result.

- **3:** Retained Git history baselines, exact recovery and abandonment
  (`72009f9a`) and opt-in foreground native Graphs on approved Git roots.
  Native Turn reconciliation covers mixed direct and Graph calls over
  named Git roots. Fixed Process-only, mixed and Graph routes share
  the Host Git checks and original Process recovery owner. For those
  Runs use `source-turn-reconcile` after release, not the native-only
  command. A Host or `source-process-release` can finish one missed
  Process release from recorded quiescence only. No general shell or
  containment approval.
  Configured mutations keep the Actor's original writer epoch. Settled
  requests recheck disclosure. Git resume checks publication authority
  when reclaiming the operation, before physical approval. Writer transfer
  and lower source limits do not discard cleanup evidence. Prepared checkpoint
  restore, standalone Sandbox baseline creation and derivation reserve both
  destination paths in the existing source claim. Publication or proven
  abandonment releases the reservation.
  Taskless history import across one owner's Projects in one Domain can
  inherit the complete current View-only ACL or use an exact approved list
  of View grants. Provider-free Vault maintenance covers redacted metadata,
  withdrawal and receipt replay. Live Git retention can be verified under
  the original captured-restore policy. Broader audiences, dispatch and
  structural changes remain. No production containment, cleanup approval
  or Project retention issuance is implied.
  - **16 December, Prepared restore layout:** claim the tool root and
    working directory with the original source set before materialization.
    In the existing Store fixture, a second Agent could not claim either
    path during preparation or after restart. Publication failure kept all
    claims, exact recovery published once, and a proven abandonment let a
    new restore claim the layout. Older receipts keep source-only custody.
    Locked/offline Linux: Store `checkpoint_owner source_barrier sandbox_owner`
    11/11, Git Host `git_restore_composes_prepared_custody` 1/1 and stdio
    `configured_construction_and_retention_stdio` 1/1. The first Store run
    needed a fixture cleanup fix for the separate working directory; scoped
    rustfmt/diff passed. No new ledger, schema or physical containment claim.
  - **16 December, Prepared Sandbox layout:** standalone baseline creation and
    derivation reuse the destination reservation. The real Git fixture refused
    an ambient Agent after baseline restart and before derive materialization,
    recovered the original baseline, and admitted a new review at the same
    destination after proven derive abandonment. Locked/offline Linux: Store
    `checkpoint_owner source_barrier sandbox_owner` 11/11 and Git Host
    `git_restore_composes_prepared_custody` 1/1; scoped rustfmt/diff passed.
    New private destination claims use lexical Unix keys for both slots so an
    ambient alias cannot interpose before publication, including after restart.
    Publication still requires the exact layout digest. Older receipts retain
    their original raw keys or source-only scope. The existing fixture covers
    both spellings and crossed slots; 11 Store tests and the real Git lifecycle
    passed. New first-source attachment reuses the same reservation on an
    existing empty Sandbox. Older attachment receipts recover their original
    raw keys; non-first attachments claim only sources. All 11 focused Store
    tests and the real Git lifecycle passed. No new wire, SQLite schema or
    physical containment claim.
  - **16 December, explicit viewers:** stdio admitted the exact View ACL
    even though the source group had Submit. It refused Submit on the
    destination and refused replay with a different approval. Exact replay
    worked after the source grant was removed and with no root to inspect.
    Locked/offline: Store `checkpoint_owner::restore::tests::` 2/2 and
    `native_source_rpc configured_` 3/3 (SQLite fault fixture opt-in not run).
    Scoped rustfmt/diff passed. No schema, task or source authority change.
- **4:** Fixed-cut pages, ancestor rechecks, repair catch-up and bounded
  shared disclosure (`865e2564`) are qualified in the scopes below.
  Native status and versioned reads share disclosure checks (`297f651f`).
  The follow-up rechecks active principals, scopes mixed cursors to the
  caller and writer, retains exact child and tree ordering keys, and
  recovers keyed group creation.
  Native `jobs_get` compares the owning Agent, Process or Graph revision
  per §§6, 12 and 27.2. Snapshot comparisons remain independent.
- **5–6:** Atomic native binding (`d1c60f64`) and explicit ABI 3 Tool/gate
  dispatch (`68c05049`) reuse the original Agent and Process. Hosts can
  supervise Handler loss, pull Agent Views and publish typed mixed offers
  including semantic status. Local hosts can replace typed definitions
  atomically or explicitly restart a retired Process, retaining the exact
  inert keys in a mixed offer. Handler reattachment and fresh authority
  remain separate. Native Actions support bounded typed completions and
  one host-approved current-Agent Send. The original receipt verifies
  the supplied Action identity without a live registry or runtime.
  ABI 3 Actions support typed inputs and results. Explicit Tool views
  reach Process gates and Actions. Scoped releases include Prompt
  narrowing, a journaled native Read, run-local model selection, typed Event pages,
  keyed publication, UI and one Process stop. No general Tool dispatch
  or Process launch grant. Stock CLI ABI 3 remains discovery-only.
  Native Hosts can bind a typed per-Agent State key to the original SQLite
  Store and append snapshots with CAS. Async native callers and explicitly
  scoped standalone ABI 3 Actions use the same binding. Process-local
  publishers and unbound Process declarations remain separate.
- **7:** Model Send has no mode; only Send advances to interface 2.
  Same-Turn steer and interrupt use host Inputs, not a Jobs grant.
  The Runtime cannot expose staged control before Send commits.
  Exact Turn cancellation and finite controls retain the original writer;
  receipt recovery cannot repeat a signal or stdin write. Close cancels
  waiting alarms, file predicates and directory watches on its own branch.
  Rust, stdio and MachineLink share the public Actor receipt projection.
  Bound observations no longer reread unfiltered Queue or Notice facts.
  The full CLI and inline UI use Project-scoped Agent discovery and
  canonical snapshots. SQLite title edits use the selected Agent's
  revision and authority. Preserve private history and v1 prompt locators.
  Only live source rules translate; old native cursors skip pre-cutover
  revisions. Replacement retires the wake. Identical Result/Settled Input
  keys coalesce in both scan orders. Accepted Inputs keep an independent
  audience check, including after the Turn result is sealed for a different
  viewer. Prior-grant checks seek exact prompt membership without scanning
  every Run in the grant. Six locked/offline Store tests, including both v54
  cutover cases, and strict Store Clippy passed. Preserve accepted Inputs,
  still-live translations, finite Job wakes, lower custody and historical
  recovery. No schema contraction, pause conversion or dotlink repin.

**Scope and verification** ([handoff §10.3](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#103-following-priority--dl-200-r6)):

- **3:** The exclusive owner can release a complete unarmed reservation
  after restart. For an armed or legacy hazard, `process-layout-release
  --agent-confirm-quiescent` requires the original Actor and writer epoch,
  current Agent Manage, live Project and one exact Job generation and node.
  It records independent operator confirmation for the original paths,
  never changes Job or Run status and cannot clear mixed claims. Automatic
  recovery of armed claims belongs to the separate launcher gate (§25.11).
  The exclusive owner can [recover a lost router generation](../../docs/SDK.md#release-an-unarmed-finite-process-layout)
  from one exact canonical Job. A changed writer projection or a second
  reservation, even withdrawn, refused lookup. The original selector still
  released only the unarmed node. Eight Store tests (both v54 cutovers),
  strict Store Clippy and format/diff passed locked/offline.
  Acquisition, arming, live settlement and cold recovery check the same
  Node inventory. Settlement matches each lease's original run ID. In the
  restart fixture a mixed arm state or extra path blocked live release
  without losing either claim. Only the intact unarmed pair recovered;
  the armed sibling still blocked close. Locked/offline: 13 Store tests
  (both v54 cutovers, auxiliary test lint fix), two routed Jobs tests,
  strict Store test Clippy and format/diff passed. No physical backend
  qualified.
  A retained Turn journal rechecks its original Project for new work.
  Archive blocked a second write; reopening preserved the first receipt
  or left the outcome unknown. A live side prompt also refused a new
  attempt and withheld the paid answer while recording reported usage.
  Workers and Process reservations reuse admitted paths; recovery reads
  the original keys. Locked/offline: 14 Store and three routed Jobs
  tests passed, then ten Store and four saved prompt tests for the
  auxiliary change. Strict Store Clippy and format/diff passed.
  Best-effort shell pins last through managed Process teardown. Descendants
  beyond that lifetime and other non-native ambient Tools remain outside
  the fence. Quiescence checks exact roots, bound Sessions and lexical
  aliases for Runs and unresolved hazards first. One pass over historical
  Session layouts then covers both durable Process aliases (original raw
  lease keys) and Actor custody. Worker-only isolation skips that pass
  without Process claims and never consults Actor ledgers.
  Input, Control and Queue share a bounded Session audit scan. The fold
  retains current custody, not settled history, and preserves Input overlap
  checks. Pending Queue work does not block; Claimed or Accepted does.
  The cold fixture preserved its original claim while live inspection and
  subsequent Input rejection cleared the alias fence. A hazard still
  blocked close after the Turn ended. Separate restart checks passed for
  sibling close with outstanding Input inspection and clearing Cancelling
  without settling the Turn. Locked/offline: 17 Store tests (both v54
  cutovers and managed checkout cleanup), the real Git Host lifecycle,
  strict Store Clippy and format/diff passed.
  Normalized admission checks Store-known open Sandbox aliases when layout
  custody is outstanding, using the original raw lease keys. Before the fix
  the existing barrier fixture missed the legacy conflict. It now refuses
  both spellings until exact settlement. Closing a quiescent, already-interposed
  empty alias keeps the original close fence and does not settle the claim
  or release a backing Session. Eight Store tests (both v54 cutovers), the
  real Git Host lifecycle, and strict Store Clippy passed locked/offline.
  Admission now skips normalization and hashing when no competing layout
  claim exists, and streams exact keys when one does. The existing barrier
  fixture refused the legacy alias while admitting an unrelated layout.
  Thirteen Store tests (both v54 cutovers), the real Git Host lifecycle,
  strict Store Clippy and format/diff passed locked/offline. Close and
  physical release rules are unchanged.
  Sandbox source summaries and retained checkpoint bindings use the same
  bounded scan. They retain only the final projections and still validate
  undisclosed rows. Seven Store tests (both v54 cutovers), the real Git
  restore lifecycle, the routed stdio metadata authority test, strict Store
  Clippy and format/diff passed locked/offline.
  Captured restore moves its original anchors into Prepared custody and
  reuses the preflight source scopes only after exact boundary revalidation.
  A competing lease on the second source still refused the whole claim; after
  settlement the same request ID prepared normally. Five Store tests (both
  v54 cutovers), the real Git restore lifecycle, strict Store Clippy and
  format/diff passed locked/offline.
  Named Sandbox selection retains only matching bindings after checking the
  whole bounded durable layout. Startup still checks complete release recipes.
  A malformed unselected later binding blocked an otherwise valid one-source
  selection. Six Store tests (both v54 cutovers), the real Git restore
  lifecycle, strict Store Clippy and format/diff passed locked/offline.
  Logical Sandbox close retains only canonical source lease keys. The disk
  fixture still refused an active lease and rejected a malformed later
  binding before checking custody. Thirteen Store tests (both v54 cutovers),
  strict test Clippy and format/diff passed locked/offline. No physical
  release rule changed.
  Checkpoint metadata, restore, cleanup and driver maintenance share one
  bounded anchor read and the same SourceSet validation. A malformed later
  sibling blocked maintenance before the first dependency visit. Two Core
  and eight Store tests (both v54 cutovers), the real Git restore lifecycle,
  strict Core/Store Clippy and format/diff passed locked/offline.
  Retired checkpoint cleanup reads its anchors once. Cold reopen kept the
  original capture coverage and skipped the settled cleanup callback.
  Thirteen Store tests (both v54 cutovers), strict test Clippy and
  format/diff passed locked/offline. No effect fence or release changed.
  Retained compatibility checks borrow driver keys without changing durable
  pins. A recovery recipe still refuses an original input from a different
  driver before calling the implementation. Two Core and eight Store tests
  (both v54 cutovers), the real Git exact-tree restore, strict Core/Store
  Clippy and format/diff passed locked/offline.
  Store diagnostics and compatible replacement use Core's same borrowed
  retained pins. Diagnostics own one driver key per schema group. Cold
  capture still reported separate binding and recovery dependencies with no
  driver installed. Two Core and eight Store tests (both v54 cutovers), the
  real Git restore lifecycle, strict test Clippy and format/diff passed
  locked/offline. No durable format or authority change.
  Live Git retention rechecks the original restore scope after acquiring
  whole-set protection, before inspecting Git. A layout occupied during
  approval blocked inspection; retirement during inspection still withheld
  the result. Eight Store tests (both v54 cutovers), the real Host lifecycle
  with `git-source-effects` and `AW_GIT` (Git 2.54.0), strict Store Clippy and
  format/diff passed locked/offline. No physical release or new grant.
  Retired checkpoint driver validation runs outside the Store lock; the
  reader pins the validated drivers through the exact whole-set claim.
  The restart fixture checked both validation calls and preserved the
  original retry. Eight Store tests (both v54 cutovers), the real Git
  lifecycle, strict Store Clippy and format/diff passed locked/offline.
  Same-Store restore now invalidates retired checkpoint cleanup approval
  even with identical writer and anchors. The disk fixture refused before
  physical release, left no hazard, and retried normally. Eight Store unit
  tests (both v54 cutovers), eight Queue/legacy pause tests, strict Store
  Clippy and format/diff passed locked/offline.
  Closed Sandbox cleanup and named source release also pin the Store
  generation across independent approval. Real restores refused both stale
  approvals before release; the original keyed Git request still admitted
  cleanly. Eight Store tests (both v54 cutovers), the real Git lifecycle,
  strict Store Clippy and format/diff passed locked/offline.
  Closed Sandbox cleanup claims the original writer, full bindings and
  exact retained recipes. A writer epoch change refused release; both
  driver validation passes ran outside the Store lock. Eight Store tests
  (both v54 cutovers), the real Git lifecycle, strict Store Clippy and
  format/diff passed locked/offline.
  Owner-private Sandbox recipes validate outside the Store lock and recheck
  the original generation, writer and provenance before returning. A real
  restore during validation withheld the stale refusal; a fresh read
  returned the original recipes. Eight Store tests (both v54 cutovers), the
  real Git lifecycle, strict Store Clippy and format/diff passed locked/offline.
  Named source release validates the original full recipe set outside the
  Store lock, including before claim and publication. Compatibility refusal
  after approval left the request unclaimed. Eight Store tests (both v54
  cutovers), the real Git lifecycle and strict Store Clippy passed; the
  fixture now expects the registry's redacted denial. Format/diff passed.
  Fresh named release and keyed replay share the exact post-validation fence.
  Restore during validation withheld both stale results before approval or
  claim; the key still preflighted normally. Eight Store unit tests (both v54
  cutovers), the real Git lifecycle, eight legacy Queue/pause tests, strict
  Store Clippy and format/diff passed locked/offline.
  Retained recipes merge the ordered bindings and original Applied recipes
  without cloning originals or repeating release lookups. The real Git
  fixture retained the replacement Restore and original Derive in order
  and cleaned up both. Eight Store tests (both v54 cutovers), strict Store
  Clippy and format/diff also passed locked/offline.
  Fresh attachment planning validates the retained layout outside the
  Store lock. Restore during validation withheld the stale replacement
  before planning; the same key reached the planner on retry. Eight Store
  tests (both v54 cutovers), the real Git lifecycle, strict Store Clippy and
  format/diff passed locked/offline. Prepared claim and recovery are unchanged.
  Fresh configured attachment preflight and keyed binding misses share the
  planner's fence. Restore during validation withheld both stale results;
  the exact request was still unclaimed. Eight Store tests (both v54
  cutovers), the real configured Git stdio fixture, strict Store Clippy
  and format/diff passed locked/offline.
  Incoming attachment recovery validation runs before the atomic Prepared
  claim. Restore during that callback blocked the stale claim and left the
  exact key retryable. Nine Store tests (both v54 cutovers), the real Git
  lifecycle, strict Store Clippy and format/diff passed locked/offline.
  Prepared inspection and publication keep the original receipt, lease,
  writer and physical proof fences around unlocked driver validation. A
  refusal left the exact Prepared receipt available to revalidate and
  abandon without altering the old binding. Nine Store tests (both v54
  cutovers), the real Git lifecycle, strict Store Clippy and format/diff
  passed locked/offline.
  Attachment recovery rechecks the original receipt and layout after
  unlocked validation, before reclaiming the same source custody. The
  fixture recovered the original Unknown receipt after refusal, without
  rerunning the effect. Nine Store tests (both v54 cutovers), the real Git
  lifecycle, eight legacy Queue/pause tests, strict Store Clippy and
  format/diff passed locked/offline.
  Prepared checkpoint capture validates retained bindings, recovery recipes
  and anchors outside SQLite. The original receipt, writer, history and
  binding set fence publication; the provider guard still outlives commit.
  The recovered capture fixture exercised unlocked validation and atomic
  rollback. Nine Store tests (both v54 cutovers), the real Git lifecycle,
  strict Store Clippy and format/diff passed locked/offline.
  Fresh capture and exact recovery validate before claiming custody. A
  binding change inside the validator refused the claim; the same key
  could retry. Historical receipts still decode and report dependencies.
  Nine Store tests (both v54 cutovers), the real Git lifecycle, eight
  legacy Queue/pause tests, strict Store Clippy and format/diff passed
  locked/offline.
  Prepared restore checks anchors, recipes and bindings outside SQLite.
  The original receipt, layout, history audience and live provider proof
  still fence the joint Agent, Sandbox and task commit. The recovered
  fixture verified unlocked validation, rollback and exact publication.
  Nine Store tests (both v54 cutovers), the real Git lifecycle, strict
  Store Clippy and format/diff passed locked/offline.
  Restore planning, live retention inspection and recovery also validate
  outside SQLite. A driver refusal left the fresh request retryable; live
  inspection withheld results after retirement. Exact recovery rechecks
  the original receipt, anchors and writer before reclaiming custody.
  Nine Store tests (both v54 cutovers), the real Git lifecycle, strict
  Store Clippy and format/diff passed locked/offline.
  Standalone Sandbox baseline and derivation validate retained sources
  outside SQLite. Planning and recovery recheck the original writer,
  parent and destination; publication keeps the physical proof through
  commit. The Store fixture reclaimed and published the original baseline
  without another plan. Nine Store tests (both v54 cutovers), the real Git
  lifecycle, eight legacy Queue/pause tests, strict Clippy and format/diff
  passed locked/offline.
  The trusted `sandbox_grant_sources` read validates the named bindings
  outside SQLite. A fresh snapshot rechecks the exact manager and Actor,
  Sandbox identity and revision, and full selected binding values before
  release. The reused fixture withholds results after authority withdrawal,
  a same-revision locator change, or a Sandbox revision change during driver
  validation. Grant issuance, revocation and effect custody are unchanged.
  Locked/offline Linux: Store lib `sandbox_owner:: v54_cutover` 7/7, Git Host
  `git_restore_composes_prepared_custody` 1/1, Store integration
  `aw_p6_9b2_queue aw_p6_9d2b2b2_model_agent` 8/8. Strict Store test Clippy,
  workspace formatting and scoped diff check passed.
  Named Sandbox grant publication validates drivers outside SQLite. The
  write transaction still checks Store generation, exact Agent/Sandbox,
  grant CAS, manager/actor authority and full selected bindings. A private
  locator changed at the same binding revision during validation left no
  grant; restoring it admitted the original policy. Three Store tests (both
  v54 cutovers), two native Git stdio startup tests, strict Store Clippy and
  format/diff passed locked/offline. No new grant or execution authority.
  Trusted Sandbox grant preflight now validates drivers outside SQLite and
  rechecks the entire selected set before projecting the tool ceilings.
  Changing a locator omitted by the tool withheld the read; restoring it
  returned only the requested source at the original grant revision. The
  in-transaction effect check keeps the same selection and validation.
  Locked/offline: three Store tests (both v54 cutovers), two native Git stdio
  tests, strict Store Clippy and format/diff passed.
  Linux DirectScope refuses `ClosedDescendants`; L5 has no writable
  delegated cgroup. No native Windows proof, general physical cleanup,
  broader shared or cross-Domain restore, or production Vault approval.
  [Checkpoint retirement](../../docs/SDK.md#create-or-retire-a-checkpoint-and-close-a-sandbox)
  stays source-Agent Manage only; Project-wide authority is deferred.
- **5–6:** [Linux ABI 3](../../docs/SDK.md#run-an-abi-3-extension-in-a-linux-sandbox)
  reuses the pinned Bubblewrap plan and original Process owner. Discovery,
  installation and explicit restart ran with a read-only package and
  fresh private tmpfs. The peer could not see the host manifest or marker,
  reach host loopback or read an unreleased setting. Restart refused a
  downgrade to trusted-host execution. No change to CLI trust, 017 or
  Phase 3 physical release. L5 after fixing module visibility: `cargo test
  --locked --offline` with `-p aw-process --test sandbox_repository -- --ignored`
  1/1; with `-- --include-ignored`, `-p aw-extensions --all-features` 38/38
  and `-p aw-host --features process-handler-events,process-views
  --test process_handler --test service` 19/19 (Bubblewrap 0.13.1, Node 24).
  Strict extension Clippy, lean check, fmt and diff passed.
  The earlier combined native UI, Store Events/State, and Host Handler/View
  gate found a stack overflow at supported ABI 3 callback depth. The shared
  dispatch pins one exchange future on the heap; the existing ten-peer test
  now reaches the allowed depth, rejects the next level, and preserves
  shared credit and separate releases on the default stack. Qualification:
  323 unchanged Core tests, 88 affected Host/extension tests, 20 Node SDK
  tests, offline TypeScript check (`--no-remote --no-npm` on Deno 2.8), strict
  affected Clippy and format/diff passed. No new port or OS isolation claim.
  The approved [native-first State cut](../../docs/SDK.md#keep-durable-state-for-one-agent-in-a-native-host)
  (§25.6) uses one empty append log (SQLite v78), with bounded snapshots
  and exact expected-sequence CAS under the original Store, Agent writer,
  Manage authority and live registration. No backfill, inheritance or
  implicit schema conversion. The scoped Process port lends a same-extension
  key to one standalone Action; read and append need the declared ports and
  append needs explicit host approval. No model, Tool, Hook or Handler access.
  Scoped State and standalone typed Event publication share a bounded Store
  worker wait; deadline and cancellation still fence the original commit.
  Locked/offline: 5 Store tests (busy-Store expiry and both v54 cases),
  3 Process Action tests with Node 24 enabled, and strict Store Clippy passed.
  Released Event reads use that same window. Dropping a running wait closes
  the window without cancelling its caller token; abandoned reads skip
  further projection when they reach the fence. The final original scope
  checks and write fences are unchanged. Three Core, six Store (both v54
  cutovers), 18 Action, three Process page and nine Host Handler tests
  (Node 24), strict test Clippy, lean extension check and format/diff passed
  locked/offline.
  StateGet encodes present and absent replies before the final original
  scope check. Revoking Manage during absent projection withheld the reply;
  withdrawing the key still withheld a written value. Four Store tests
  (both v54 cutovers), eighteen Action tests (Node 24), strict Store/extension
  Clippy and format/diff passed locked/offline. State decode and projection
  refusals also pass through the final original binding. A current binding
  returned the projector's error; mid-read Manage revocation withheld it.
  Six Store (both v54 cutovers), thirteen Node 24 Action tests and strict
  Store/extension Clippy passed after fixing the test closure's lifetime;
  format/diff passed after a whitespace-only fix. Write CAS is unchanged.
  Model reads frame replies outside the account publication lock, then check
  the original grant. Account comparisons borrow every identity field except
  the model. Revocation and same-name reinstall still withhold the reply
  without Handler ACK. Two Core, eighteen Action, and nine Handler tests
  (Node 24), strict Core/extension Clippy and format/diff passed locked/offline.
  ABI 3 restart shares the exact Tool pin check with atomic replacement.
  After retirement, a live binding refused before launching the candidate;
  releasing it let the original offer restart without rebind or replay.
  Eleven Core capability-source, four Agent member and nine Host Handler
  tests (Node 24), strict Core/extension Clippy and format/diff passed locked/offline.
  Callbacks and restart selections share immutable declarations without
  pinning the Process for metadata. The mixed Node peer refused a changed
  contract, accepted an exact reordered offer and worked after the old
  installation was dropped. Eighteen Action, four Agent member and nine
  Host Handler tests, strict extension test Clippy, lean check and format/diff
  passed locked/offline.
  The ABI 3 decoder checks the existing object envelope before Serde. The
  stdio peer's valid discovery reply passed; its positional array was
  refused. Three wire/schema, 37 extension and nine Host Handler tests,
  strict Clippy, the lean extension check and format/diff passed locked/offline.
  Typed ABI 3 callback decoder refusals pass through the original deadline
  and cancellation fence before returning. A failing decoder that cancelled
  the call returned `Cancelled` and still retired the sibling. Eighteen
  Action, four Agent member, three Event page, nine Host Handler (Node 24)
  and both v54 Store tests, strict extension Clippy and format/diff passed.
  SQLite v79 adds exact Group/Sandbox `changed` Handlers; v80 adds
  [subscriptions](../../docs/SDK.md#subscribe-an-agent-to-metadata-changes)
  using the same source visibility. Handler poll/ACK and subscription admission
  resolve structural placement and selector authority together. Hidden metadata
  blocks delivery without discarding a receipt; visible remote placement lags it.
  Locked/offline: 6 Store tests (including both v54 cutover cases), 2 Process
  Handler tests with Node 24, and strict Store Clippy passed.
  Attached Handler poll and ACK reuse the selector parsed at activation, not
  a placement or authority decision. Administrative descriptors still validate
  on each call. Existing fixtures rechecked withdrawal and resumed the original
  receipt. Five Store tests (including both v54 cases), two Process Handler
  tests (one Node 24 peer) and strict Store Clippy passed locked/offline.
  Handler keys and weak commit fences share their exact registration index.
  A sibling descriptor and a replacement both failed the retained fence.
  Three Core, seven Store (both cold v54 cutovers) and nine Node 24 Host
  Handler tests, strict Core/Store Clippy and format/diff passed locked/offline.
  The shared Event scan validates skipped index rows without owning their
  identities. A malformed nonmatch failed before progress or authorization.
  Twelve Store (both cold v54 cutovers) and nine Node 24 Host Handler tests,
  strict Store Clippy and format/diff passed locked/offline.
  Typed Event pages recheck origin, source and disclosure manifests after
  native decoding begins. A decoder-triggered revocation withheld the page;
  restored access replayed the same Event from the original checkpoint.
  Eight Store tests (including both v54 cases), two Host tests (one Node 24
  peer), and strict Store Clippy passed locked/offline. Decode refusals also
  pass through the original fences before release, including the failed row's
  disclosure manifest. Revoking source access withheld the codec error;
  withdrawing the key returned stale instead of a type mismatch. Four Core,
  nine Store (both v54 cutovers), three Node 24 Event page and one Host
  Handler test, strict test Clippy and format/diff passed locked/offline.
  Typed pages and waits move owned JSON into the shared decoder without
  cloning each payload. Key withdrawal during decode withheld the page;
  a compatible reinstall replayed the same Event from the same checkpoint.
  Eight Store tests, one Host Handler test with Node 24 and strict Core/Store
  Clippy passed locked/offline. Exact Event registration checks now borrow
  the canonical wire token instead of cloning namespace and local ID. The
  original listing order and both conflict checks remain; a retired key
  cannot resolve a different definition with the same wire token. Four
  Core, seven Store (both v54 cutovers), three Process page and nine Host
  Handler tests (Node 24), strict Core/Store test Clippy and format/diff
  passed locked/offline. Typed keys and snapshots share the immutable
  registration entry without pinning the publisher or Process. A cloned
  key remained stale after a same-schema reinstall. Four Core, nine Store
  (both v54 cutovers), seven extension and nine Host Handler tests
  (Node 24), strict test Clippy and format/diff passed locked/offline.
  Registration-only checks in typed decode, durable publish and released
  Event reads share the exact lookup without copying descriptors. The
  original publisher commit fence is unchanged; retired keys still fail.
  Four Core, nine Store (both v54 cutovers), three Process page and one Host
  Handler test (Node 24), strict test Clippy and format/diff passed locked/offline.
  ABI 3 Event reads now finish the bounded reply
  frame before the final original access and registration check.
  Three extension and nine Host Handler tests (Node 24), strict extension
  Clippy and format/diff passed locked/offline. Fixtures cover page bounds,
  hidden release, replay and independent Handler receipts, not mid-frame
  revocation timing. Read-only ABI 3 Tool inspection checks its selected
  registrations before probes and again after framing. Removing the Tool
  execution grant still permits the separately released registered view;
  replacing the Agent does not. Eighteen Actions, four Agent member tests
  (Node 24), strict extension Clippy and format/diff passed locked/offline.
  Native pages and Handler polls move validated JSON from the scanned Event
  into the result. Schema skips and Handler ACK do not copy data; EventInput
  admission and v54 still compare the original envelopes. The restart fixture
  replayed the payload and preserved an absent payload on the next row.
  Ten Store tests (both v54 cutovers), two Host tests (one Node 24 peer),
  and strict Store Clippy passed locked/offline.
  EventInputs retain the exact metadata ref, check the recipient audience
  before admission and recovery, and retain the source dependency for ACL
  and history sharing. No metadata wildcard or new wake grant.
  Bound native Agent reads can include one View with a typed query and result,
  without serialization. The Host rechecks origin and target around the
  callback on the same captured snapshot. The existing service fixture
  returned the original core with `Unknown` for a registered but unapproved
  name and ran the exact approved handle once. Three Core and two Host tests
  (one Node 24 Process View), and strict Core/Host Clippy passed locked/offline.
  Native Checkpoint and Sandbox Views recheck origin and resource access
  around callbacks without reloading layout or sources. Mid-read revocation
  withheld the result and skipped the next View; retirement withheld the live
  Checkpoint projection. Twelve Store tests (including both v54 cases), three
  service tests and strict Store/Host Clippy passed locked/offline.
  Checkpoint and Sandbox reads can now include one native typed View without
  a wire codec. They share the Agent typed View path, use one admission, and
  recheck origin and resource disclosure around the callback on the same
  redacted snapshot. The reused fixture withheld a Checkpoint retired during
  the callback. Locked/offline: `aw-host --features process-views --test service`
  10/10 (Node 24 included), service-only `cargo check`, strict Host service-test
  Clippy and format/diff passed.
  Native full and status-only Job snapshots accept one typed View over the
  captured value, without a codec or a new grant. The wait and callback share
  one admission. The existing scorer fixture saw no result in status, kept its
  `Unchanged` version without a View, and withheld the full snapshot after
  callback-time revocation. Locked/offline: 15 Host tests (including Node 24),
  service-only check, strict Host test Clippy and format/diff passed.
  Native Domain, Principal and Project Views share the same callback guard.
  Exact Store checks revalidate origin and target without rebuilding summaries.
  Archiving a separate Project during a View withheld the entire result and
  skipped the next callback while the origin remained readable. Six Store tests
  (including both v54 cases), three service tests and strict Store/Host Clippy
  passed locked/offline.
  Native Source Job Views recheck the exact parent and file registration's
  original caller without decoding the private condition or stream checkpoint.
  A second principal for the same user could read the parent but not release
  the file Job View. The original caller kept the captured status after
  settlement. Eleven Store tests (including both v54 cases), two Host tests
  and strict Store Clippy passed locked/offline.
- **7:** Final Linux checks on the uncommitted candidate over `d2ba4427`:
  `cargo fmt --all -- --check` and `cargo test -j 2 --workspace --locked
  --offline --no-fail-fast` passed on rerun after an interrupted run:
  **3,223 tests + 12 doctests, 0 failures, 24 ignored**. Includes Git restore
  recovery, both v54 cutovers and the Store/CLI layout checks. On isolated
  matching inputs, offline `bash scripts/bootstrap.sh`,
  `python3 tests/release_output.test.py` (8) and the six [Node suites](../../docs/BUILD-STATUS.md#validate-the-current-candidate)
  (171) passed.
  `nix build --offline --no-write-lock-file --no-link --print-out-paths`
  on matching prepared inputs built `aw` and `cross-linux-x86_64`. Both ran
  `--version` (0.15.0), showed the recovery flag and passed
  `python3 examples/sdk-client/test_owner_copy.py --aw BIN --copy COPY_FINITE`
  with the rebuilt SDK example: 32,771-byte copy, interactive Process/Graph
  input, cancellation and lost replies. Local fixtures only.
  Earlier targeted checks covered owner Turn, join-binding and harness
  workflows, five CLI opt-ins, Stateless, Minimal and Durable builds.
  The [corrected dotlink](#dotlink-candidate-check) checks ran separately.
  The original portable link failed on musl's missing `renameat2` symbol.
  Private files and composite Store directories now share the platform's
  `RENAME_NOREPLACE` syscall; no overwrite fallback. The portable binary had
  no ELF interpreter or `DT_NEEDED` entries. The fix passed 8 private artifact
  and 87 composite Store tests, format and diff. No signing or publication.
  Stdio v1 and Control v2 share the count-only Sandbox list read.
  No layouts or binding locators are loaded. The original CLI fixture checked
  both revision encodings, v1's 256-row limit, the final empty page, and
  cross-Project refusal. Locked/offline: seven Store tests (both v54 cutovers),
  one CLI test, Store Clippy, CLI Clippy with the existing `nonminimal_bool`
  warning excluded, and format/diff passed.
  Queue projection and journal binding share the exact unconsumed EventInput
  lookup, keeping separate payload and causal projections and the original v54
  Queue overlap check. Four Store tests and one CLI restart test passed
  locked/offline, including native refusal of translated payload bytes.
  Queue admission borrows source and payload fields from the original row;
  live compatibility uses a cached lookup. The cold fixture admitted the
  original native payload and refused translated text on the same receipt.
  Nine Store unit (both v54 cutovers), eight Queue/pause integration and
  nine Node 24 Host Handler tests, strict Store Clippy and format/diff passed
  locked/offline. The Queue integration build retried after a missing Rust
  incremental object; no source fix or cache cleanup was needed.
  Native wake recovery reuses identical manifest decisions only within one
  page's Store snapshot, caller and recipient audience. Nine Inputs shared
  one manifest; after the source ACL changed, only the new generation was
  projected. Forty-two Store unit (both cold v54 cutovers), eight Queue/pause
  integration and two CLI tests (group revocation and the original causal
  continuation), strict Store Clippy and format/diff passed locked/offline.
  Event reads likewise reuse an exact manifest decision for one caller in
  one SQLite read snapshot. Envelopes still validate per row; later wakes
  and post-decode fences reauthorize. Nine Store tests (both cold v54
  cutovers), eight Queue/pause tests and three Node 24 Event page tests,
  strict Store Clippy and format/diff passed locked/offline after a format fix.
  Exact Queue/Turn reads and pending translated wakes match the sidecar to
  the original Input and unchanged delivery ID. A sidecar-only revision
  change cannot bypass pre-cutover Queue custody. Translated deduplication
  now checks the original accepted source, revision and recipient in the
  same read as its sidecar. Both replay scan orders still coalesce with the
  original IDs. Each gate passed nine Store tests (both v54 cutovers),
  strict Store Clippy and format/diff locked/offline. Native deduplication
  compares the exact selection in SQLite; the translated candidate seek
  borrows its selector. Both cold scan orders kept a separate native receipt
  at its original generation, with no translated sidecar. Four Store unit
  tests (both v54 cutovers), eight Queue/pause integration tests, nine Host
  Handler tests (Node 24), strict Store test Clippy and format/diff passed
  locked/offline. The wake scan borrows
  skipped IDs and validates them with the original digest; a sidecar-only
  generation change failed exact admission. Eight Store tests (both v54
  cutovers), strict Store Clippy and format/diff passed locked/offline.
  The wake scan keeps only the first continuation's custody proof and the
  latest disposition of translated IDs. In the cold fixture, a conflicting
  later disposition did not replace the original proof in the wake window
  or exact admission. Seven Store unit tests (both v54 cutovers), nine Queue
  and legacy pause integration tests, strict test Clippy and format/diff
  passed locked/offline. Both overlap paths now use the Queue owner's
  revision-1 Pending custody check. The cold fixture refused a matching
  revision-2 claim to original custody. It appends and rolls back that case;
  the audit immutability guard rejected the first fixture's update. Thirteen
  Store unit tests (both v54 cutovers), eight Queue/pause integration tests,
  nine Node 24 Host Handler tests, strict Clippy and format/diff passed.
  Cold v54 audience verification joins the original audited user and the
  recorded audience in one grouped read. The fixture refused an extra row
  as ambiguous and a wrong-user row at reopen. Forty-one Store unit tests
  (both v54 cutovers), eight Queue/pause integration tests, strict test
  Clippy and format/diff passed locked/offline. No history or grants rewritten.
  The authority walk borrows SQLite node kinds and links, owning only new
  digests. Shared roots counted once and a missing required ancestor still
  failed closed. Forty-one Store unit tests (both v54 cutovers), four context
  integration tests, strict test Clippy and format/diff passed locked/offline.
  Cold v54 provenance streams bounded source and Session IDs and shares the
  original Queue sender derivation with live overlap checks. Cutover still
  reads the original custody and accepted Input in the schema-owner
  transaction. Forty-one Store unit tests (both v54 cutovers), strict test
  Clippy and format/diff passed locked/offline. The cold bridge now reads
  the first Queue sender and the latest delivery in the same bounded scan.
  A later fact still matching the accepted Input could not redirect its
  disclosure dependency to another Agent. Missing original custody keeps
  the conservative ceiling. Forty Store unit tests (both v54 cutovers),
  eight Queue/pause integration tests, nine Node 24 Host Handler tests,
  strict Clippy and format/diff passed. Existing sidecars are unchanged.
  v54 translation borrows the original source book and checks recipient
  authority once per subscription, with placement still checked for each
  rule. The owned adapter is unchanged; noncanonical stored rule order is
  refused. Four Tools, five Store (both cold cutovers) and eight Queue/pause
  integration tests, strict test Clippy and format/diff passed locked/offline.
  Event source construction validates and encodes once. Parsing borrows
  unescaped handles and retains the existing `%2E` and Node grammar. The
  original spelling round-tripped; pre-escaped refs and invalid Nodes
  were refused. Eleven Control, nine Store unit (both v54 cutovers), eight
  Queue/pause and nine Host Handler tests (Node 24), strict test Clippy
  and format/diff passed locked/offline. No wire or authority change.
  v54 uses the validated concrete subject for placement and borrows the
  original Agent prefix for bridge and accepted-history provenance. A
  Domain, Principal or Sandbox still has no Agent prefix. Eleven Control,
  43 Store unit (both v54 cutovers), eight Queue/pause integration tests,
  strict test Clippy and format/diff passed locked/offline.
  Accepted v54 provenance
  and exact Input reads/inspection share the bounded audit scan and retain
  only the selected facts. A malformed later Input still blocked the exact
  read. Twenty-five Store unit tests (both v54 cutovers), five restart/Queue/
  pause integration tests, strict Store Clippy and format/diff passed locked/offline.
  Queue ACK and finalization now use the same exact Input lookup. Model
  disposition checks the running Input and prior settled proof in one audit
  scan. Accepted Input alone could not finalize Queue custody. Eleven Store
  unit tests (both v54 cutovers), twelve integration tests (including legacy
  pause), strict Store Clippy and format/diff passed locked/offline.
  Legacy pause and model Process intent share exact Input selection. Pause
  release keeps the settled original and unresolved siblings, preserving the
  full audit check and existing release rules. Six Store unit tests (both v54
  cutovers), seven pause/Process intent integration tests, strict Store Clippy
  and format/diff passed locked/offline. No armed Process release claim.
  Turn admission and historical source proof stream the original dispatch
  audit. The same Input became `Unknown`: it no longer admitted a Turn,
  but remained historical dispatch evidence. Eleven Store unit tests (both
  v54 cutovers), two live CLI participant Turn tests, strict Store Clippy
  and format/diff passed locked/offline.
  Status reads fold the same bounded Queue ledger without retaining unrelated
  or retired facts. A sibling claim still blocks Agent status until inspected;
  deleting a matching Input clears next-Turn waiting without dropping other
  queued work. Nine Store tests (including both v54 cutover cases), one routed
  Jobs test and strict Store Clippy passed locked/offline.
  Fresh Control and Notify preparation fold the bounded Queue audit once for
  request IDs and sender sequences, including historical recipient claims.
  In the restart fixture, a deleted sibling Queue item still reserved both its
  ID and sequence; the next Control prepared and remained inspect-only after
  restart. Four Store unit tests (including both v54 cutovers), ten Store
  integration tests and strict Store Clippy passed locked/offline.
  Notify now streams its original bounded audit. Preparation keeps only
  live Notices for capacity checks; exact reads and mutations retain only
  the selected fact. Inspecting the newest Notice freed a mailbox slot
  without freeing its request ID or sender sequence. Seven Store tests
  (both v54 cutovers), two CLI Runtime tests, strict Store Clippy and
  format/diff passed locked/offline. No delivery, ACK or custody change.
  Control and Queue sequence allocation share a streaming maximum over the
  original bounded Actor audits. An inspected Queue claim and an inspected
  Notice still reserve their sender sequences; a different recipient Actor
  starts its own sequence. Eleven Store tests (both v54 cutovers), two CLI
  Runtime tests and strict Store Clippy passed locked/offline; format/diff passed.
  Fresh Queue and Notify check cross-class IDs and sender sequences in one
  pass per ledger. Input and Control no longer retain Notice facts for those
  checks. With the vault offline, Notify still refused both a duplicate
  Control ID and a stale Control sequence. Eleven Store tests (both v54
  cutovers), four CLI Runtime tests and strict Store Clippy passed
  locked/offline; format/diff passed.
  Ordinary and Prepared Queue admission share one bounded fold for capacity,
  replay and sender sequence. Bound foreground Send and claim share mailbox
  ordering, retaining only current recipient slots for selection. The full
  audit still determines sender sequences and the urgent-claim streak.
  Replaced two driver claim wrappers with `QueueDriverInput` selection.
  A priority edit kept FIFO ties; deletion freed a slot, not its request ID.
  Locked/offline: 15 Store tests (both v54 cutovers), eight CLI/foreground
  tests, strict Store Clippy and format/diff passed.
  Same-Turn steering uses the shared bounded Actor audit. Exact reads and
  journal projection retain only relevant current receipts; settlement keeps
  original audit order and requires the original segment. A malformed later
  row still refused an exact read. Six Store tests (both v54 cutovers), five
  CLI Runtime tests, strict Store Clippy and format/diff passed locked/offline.
  Run append shares one prior-history read across its validators. Append and
  recovery decode borrowed SQLite rows, keeping the original order and bound.
  Nine Store unit tests (both v54 cutovers), four authored Tool and delegation
  integration tests, five same-Turn Runtime tests, strict Store Clippy and
  format/diff passed locked/offline.
  Input preparation folds the bounded Queue audit once, keeping only the
  latest facts relevant to the ID or sequence. It reuses the exact claim
  match; an inspected receipt cannot authorize its derived Input, while
  the next current claim still prepares and ACKs. Locked/offline: six Store
  unit tests (including both v54 cases), seven Store integration tests, one
  CLI restart test and strict Store Clippy passed.
  Native wake recovery streams each bounded page and reuses recipient audience
  and exact-source checks within the attached writer snapshot. Each Input still
  checks its captured source generation and disclosure manifest. A source ACL
  change hid old Inputs without stopping recovery after fully hidden pages.
  Six Store tests (including both v54 cutover cases), one CLI restart test and
  strict Store Clippy passed locked/offline. The current CLI drains the migrated
  Queue bridge once across restart; the stock v53 CLI refuses Show and Title
  on migrated v78 State. Neither permits retiring v54: live delivery, replay
  and disclosure still use it. The v54 migration decodes one source book
  and backlog at a time and retains only continuation Queue facts for
  legacy sidecars. A bad later book rolled back the earlier cutover and left
  v53 intact; retry preserved the original revisions. Four Store tests, one
  CLI restart test and strict Store Clippy passed locked/offline after fixing
  the rollback fixture's type import. Live translated wake recovery now folds
  the bounded Queue audit once per requested window. It keeps the first legacy
  custody fact and checks the latest translated disposition; admission and Turn
  binding still seek exact original proof. After restart, deleting the original
  Pending continuation did not re-signal its translated duplicate. Seven Store
  tests, one CLI restart test and strict Store Clippy passed locked/offline.
  The exact EventInput read now joins v54 provenance once for Queue and journal
  binding. Pre-cutover delivery still seeks the original Queue fact and rejects
  a sidecar naming a different Agent. The restart fixture verified both
  refusals. Eight Store tests, one CLI restart test and strict Store Clippy
  passed locked/offline after qualifying the fixture's connection type.
  Native Event scans and the live v54 exact seek share one index row
  decoder and cached queries. Candidate loading parses the immutable
  payload directly from the SQLite row; the v54 seek no longer collects
  or clones projected rows. The existing scan fixture checked that both
  paths find the same Event and that an ambiguous v54 seek still fails
  closed. No change to source-first checks, progress or v54 provenance.
  Locked/offline: 12 Store tests (both v54 cutovers), one Node Process
  Handler integration, strict Store Clippy and format/diff passed.
  System and custom Events share the publication envelope. Source
  transitions encode each subject once before reserving a revision.
  Locked/offline: 23 Control and Store tests passed, including typed
  Host/Turn registration and both v54 cutovers; strict library Clippy
  and format/diff passed.
  EventInput admission now shares the validated metadata envelope used by
  reads and Handlers. It rechecks the data without cloning it and serializes
  from the exact admitted candidate, including the canonical v54 substitute.
  The existing fixtures retained the redacted Sandbox data and kept private
  file-change detail out of EventInputs. Locked/offline: 14 Store tests
  (both v54 cutovers), one Node Process Handler integration, strict Store
  Clippy and format/diff passed. Authority and durable formats are unchanged.
  Removed the unused in-memory Agent publication path. The local fallback
  indexes only finite Job IDs, preserving producer and route checks and
  cursor positions across retirement. Mixed roots still use Store ordering.
  Twelve adapter tests, two routed Jobs listing tests and strict adapter
  Clippy passed locked/offline.
  Bound native subscription listing reuses the Store pager. One snapshot
  checks origin View, recipient Control or Manage, and the subject cursor.
  The replay fixture paged live rules and refused recipient View alone, a
  disabled cursor, and an origin whose View had been revoked. Two Host tests,
  four Store tests (both v54 cutovers), and strict Host/Store Clippy passed
  locked/offline.
  Legacy pause recovery streams the original bounded audit through the shared
  Actor scanner. Admission retains only active pauses for its branch; release
  finds the exact intent and counts rows in one pass. The restart fixtures
  still refused Unknown Turns and kept legacy release independent of canonical
  admission. Six Store tests (both v54 cutovers), one adapter surface test,
  and strict Store Clippy passed locked/offline. No pause conversion or API
  retirement.
  Removed fresh legacy pause creation and the test-only model Tool shim.
  Hosts use `agent.admission` Hold/Open; retained Armed facts still gate
  Input and Queue until exact-owner release. Existing restart cases cover
  Unknown refusal and independence from canonical admission. Locked/offline:
  two v54 cutovers, eight Queue/pause, one canonical adapter and two CLI
  Queue regressions passed, with strict Store test Clippy and format/diff.
  No schema, v54 delivery or historical pause format change.
  Removed fresh legacy Process intent creation and the test-only Tool
  installer. Existing receipts retain same-incarnation settlement and
  inspection-only recovery after restart; canonical Jobs own EOF and cancel.
  The shared Actor scan now counts all rows while retaining only the
  selected Process receipt. Settlement and inspection refuse a 4,097th
  row, leaving the ledger readable. Process and pause recovery reject
  facts filed under another Session. Locked/offline: 31 Store tests
  (both v54 cutovers), strict Store Clippy and format/diff passed after
  formatting the Notice wrapper. Earlier live EOF and CLI owner-fence
  tests passed. No physical release change.
  Removed the superseded model Queue write port and test-only installer.
  The original Queue owner still reads retained IDs and facts. An edited
  pre-cutover item kept its exact revision through offline-vault failure;
  deletion survived restart and the custody sweep left a second item intact.
  Locked/offline: seven Store unit (both v54 cutovers), thirteen Store
  integration, one adapter and three CLI tests passed, with strict Store
  test Clippy and format/diff. No schema or v54 consumer change.
  [Saved-prompt lookup](../../docs/LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
  migrates the locator without changing receipt identity. Explicit resume
  and exact live Follow accept it; a replaced instance only reads status.
  Further downstream work and repins need separate approval.

Keep the wider harness paused. The separate [Linux mounts and dotlink v13](../017-sandbox-mount-convergence-2026-11-18/TODO.md)
work was later promoted and published. Reuse the existing owners,
grants and receipts; no new runtime or implied authority.

Historical Phase 3 checkpoint: manifest-preserving private manual context transfer (local parent `ff12f14cbd429b6fc3c5713df3e3eaf7ec0c1c10`). See [CURRENT_HANDOFF](../../docs/CURRENT_HANDOFF.md) for the latest delta and validation. Store v62 (authority-compatibility epoch), Git recovery v4. Independently verified published AW remote main `0f9807f4` before this local slice. The signed chronology through `38c4775`, current owner map and historical design lineage are in the [November 27 late comprehensive handoff](../../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md), with the [copy-ready next-agent prompt](../../archive/2026-q4/notes/AW-DL200-PHASE3-NEXT-AGENT-2026-11-27-LATE.md); CURRENT_HANDOFF supersedes historical next steps.

## Committed

### `736285e0` — signed AW checkpoint, 16 December 2026

- Published the original-owner changes (`3dc6b3f2`), finite Job controls,
  Git retention checks, typed extensions, CLI/MCP integrations and tests.
  Agent close now cancels branch-local waits with their terminal Events;
  accepted Inputs and sibling waits survive. See Phase 7 for focused results.
- `git verify-commit` passed for the signed merge. All 19 commits in
  `ef297427..736285e0` had valid signatures. `git ls-remote` confirmed
  GitHub `main` matched local `main` and `origin/main`. No downstream repin.
- The earlier 3,226-pass Linux run predates later changes. No consolidated
  run or hosted CI result is claimed for this revision.

### Earlier publications

- [x] `132bfd7` — published R1 DL-200 seal/implementation-plan baseline.
- [x] `7c3800c` — R6 architecture sealed.
- [x] AW shared Process runtime published through `7c16708`; AW main `59d67ba` adds the
      focused bounded-drain regression test only.
- [x] dotlink source `16475e4` + handoff/main `fb1b7b9` — repinned to AW `7c16708`, real
      `aw-process` consumer cutover complete, old shell Process owner deleted.
- [x] AW corrective R6/Phase-0 publication `20a63a4d4547cc20b2a154787823125b82f5e385`.
- [x] dotlink R6 consumer/product-policy publication `85ceccc1088e201c98c994a46a68834440eeab32`,
      atomically repinned to AW `20a63a4`; ordinary pinned qualification green.

## R6 design approval and real implementation queue

- [x] Write one R6 normative owner/locality model and six descriptive internal roles in
      `SPEC.md`, keeping global IDs distinct from transactional/ordering boundaries.
- [x] Propose `Occupancy` instead of Process `Tree`, with unchanged dotlink `tree`
      compatibility wire and existing physical-exit/stop/output semantics.
- [x] Specify one internal store-local `StorePos`, replay/effect vocabulary,
      non-secret ExternalEvidence, projection safe-prefix+swap, cursor envelope,
      EventScan, DriverKey and typed registry staging; no generic manager or new ledger.
- [x] Choose **`aw-process`** as the dedicated Agent-neutral async Process/pipe lifetime
      crate shared by AW and dotlink; retain only policy, output storage and transport at edges.
- [x] Integrate those primitives into existing Phases 0–7, preserving R5 security,
      disclosure, migration, causal, failure and retirement contracts.
- [x] Reduce `README.md` to the developer mental model, shared roles, crate boundaries
      and phase map. Keep detailed normative owner semantics only in `SPEC.md`.
- [x] Make the SPEC single-definition normative: replace the repeated invariant restatement
      with a section index and move R1–R5 resolution history to the archived checklist.
- [x] **R6 design approval/reseal** — explicitly approved 2026-11-21 after the final
      live-owner review. R6 is normative; implementation status remains independently proven.

**Next implementation slices (R6 sealed; no extra phase):**

- [x] **Phase 0 shared corrective convergence published** — `Occupancy`, `aw-process`, the stable
      Linux Spawn Facility/linearizable pre-spawn gate, strict child-terminal proof, stop/exit
      reconciliation and Windows source correction are live in AW `20a63a4`; no parallel Process
      owner was introduced.
- [x] **dotlink-main v0.17.9 convergence + product policy + shared-Process consumer published** —
      dotlink `85ceccc` pins AW `20a63a4`; exact release reference remains v0.17.9 `576d0a1`.
      Ordinary pinned all-target/all-feature build, shell **86/86**, Graph **13/13**, queued real
      Spawn-Lane cancellation, pre-spawn timeout/no-Process projection, canonical spawn refusal,
      strict Clippy, fmt and diff-check are green. Real Bubblewrap worker-retirement and
      Windows-native qualification were explicitly deferred by the user and remain follow-up evidence.
- [x] **Phase 0B COMPLETE and published** — existing policy/guardian/Remote Start owners now carry
      original-invocation, actor, disclosure and lifetime replay correctness without a global replay
      database. Consumed AW policy rows compact only after a durable/effect recovery boundary into a
      <256-byte indexed tombstone while immutable audit retains full evidence; dotlink full Remote
      Start receipts compact after ordinary retention to payload-free never-retry tombstones rather
      than deleting the authorization identity. Unknown outcomes remain tombstones. Long-lived
      admission no longer depends on Session-lifetime audit/event scans, and live capacities remain
      explicitly scoped to active Turns/subscriptions/exposures rather than retained history.
- [x] **Phase 1 COMPLETE and published** — private `StoreScope` reuses existing `store_id` + nonzero
      `restore_generation`; transparent `StorePos(u64)` carries internal `commit_log.seq`; exact
      Agent lookup reuses indexed `job_exposure_current` with current-authority recheck. **v38
      owner cutover landed:** one exclusive migration transaction creates/seeds
      `agent_state_current` + `agent_acl_current`, freezes exact canonical/backing identity,
      legacy initial rev/title/owner/lifecycle/parent lineage and conservative five-permission direct
      ACL, validates completeness/FKs, then activates epoch 38. New creation/fork/Turn/Input-Accepted/
      Applied-Control/subscription/child/close/recovery paths mutate the exact owner; hot ordinary
      paths remain allocation-free and recovery alone deduplicates arbitrary changed Agents. Agent
      Jobs/history/wake/list authority now uses direct Agent ACL revisions rather than Session
      participation; exact title/access compatibility mutations CAS Agent rev and ACL changes advance
      `acl_rev + rev` together. Legacy Session title/participation remain backing compatibility only.
      Populated v37->v38 seed, branch-local rev/title isolation, direct ACL revoke/regrant fencing,
      mixed exposure, coordination 24/24 and stable lifecycle/control regressions are green. **v39
      principal/group owner landed:** one Domain-scoped user/group handle namespace, stable-user
      backfill from Domain/Agent/ACL ownership, membership-insert registration, lazy authenticated
      user registration for group/direct grants, simple owner-managed non-nested groups with bounded
      complete-set replacement + monotonic rev, tombstone/no-handle-reuse deletion and no Agent-rev
      fanout. Populated v38->v39 backfill and grouped lifecycle tests are green. **Group-aware Agent
      access landed:** one bounded owner/direct-user/group-union authorization path, group-owner
      membership support, shared direct/group compatibility ACL mutation primitive, and 32-byte
      `access_generation` derived from Agent acl_rev + actor security epoch + exact grant/group
      revisions + effective permissions. History cursors and wake v3 authority digests bind to it;
      wake mint->persist revalidates the full generation without a new durable column; mixed exposure
      candidate filtering is group-aware before authoritative recheck. End-to-end group removal/re-add
      proves wake/history fencing with unchanged Agent rev. New group audience expansion is
      intentionally fresh/quiescent-branch-only until HistoryGrant/share closure lands. **v40
      immutable history owner landed:** additive lazy `HistorySpan`/`HistoryBase`/`HistoryGrant`
      storage; normalized grant principals; persistent SHA-256 content-addressed DisclosureManifest
      leaves/branches + authority roots with fanout 64; conservative extraction of exact legacy-node
      and materialized-fact provenance; parent/local structural manifest composition; exact checkpoint
      seal memoization in the existing transaction with no Agent rev/Event. **Full seven-permission
      Agent ACL landed:** one `AgentPermissions`/authorization owner for view/contribute/submit/control/
      derive/share/manage; bounded `agent_access_list`; canonical principal-ref `agent_access_set`
      replacing complete user/group grants under rev CAS; old five-permission setters reduced to thin
      adapters over the same path. New history audience expansion requires current Agent share,
      bounded manifest-root reauthorization and mints one immutable superseding HistoryGrant in the
      same transaction; already-disclosed principals can be re-added without share, narrowing never
      rewrites grants, and materialized external-policy expansion fails closed pending a reviewed
      source-share contract. Same-branch base layers are replaced rather than duplicated on reseal.
      Existing HistoryGrant/group AgentJobs/principal tests + strict aw-store/aw-cli Clippy remain
      green. **Exact Agent-ref history fork landed:** one lower
      `create_agent_from_agent_history(private|inherit)` transaction requires current derive, seals
      latest committed source history (using active run `produced_from_head`/turn when source is busy),
      validates disclosure roots, creates a physically fresh destination Session/Agent, fresh rev/
      runtime/input state, fresh independent ACL rows, new destination HistoryGrant lineage, inherited
      `next_turn`, and no copied history nodes. `history_in`/activation now resolve structurally shared
      HistoryBase spans + local tail with recorded-node digest verification. Inherit/private ACL
      profiles are non-broadening; source/destination ACLs diverge independently. **Exact `from`
      selectors/adapters landed:** canonical Store `create_agent_from_history_ref` accepts Agent or
      settled-Turn refs; settled Turn resolution handles both local attached runs and inherited
      HistoryBase facts while active/unsettled Turns fail closed. Model `agent(...,from?)` resolves the
      existing contextual ref grammar to a same-Project canonical source, fingerprints that canonical
      identity, and attaches history inside the existing durable child-allocation transaction before
      publication. `from="."` and equivalent absolute refs replay identically; no-`from` fingerprint
      shape stays backward-compatible. Focused Store/model/no-from replay tests and strict Clippy are
      green. **First external host Agent state-shell cut landed locally:** project-scoped row-authorized
      list/get, title edit, admission, canonical access list/set adapters and the lower close-request
      seam compose `agent_state_current`; fresh/exact-history create keeps trusted current Project +
      execution binding outside caller/model fields and installs private/inherit/custom access inside
      the same immediate existing-constructor transaction. Real Actor future-Input admission now checks
      Agent lifecycle/admission before the legacy pause gate. **Stable-Agent active close is now
      preemptive:** one shared close/cancellation primitive tracks only the current Turn token; close
      cancels that token before worker settlement, background construction arms it before handoff, and
      repeated close does not enqueue duplicate close commands. One real blocking-provider regression
      proves the child reaches factual cancelled settlement instead of waiting forever. **Durable
      receiver retirement is also complete without a new Event schema:** close removes the receiver
      from existing source books, drops pending deliveries + durable wake admission, bumps each affected
      source Agent once, and delegated close evicts its cached wake admission before signalling the
      worker. Replay repairs retirement idempotently. The transitional implementation intentionally uses
      a cold close-path scan rather than prebuilding Phase-2 indexing. **Finite Job close ownership is
      now reusable too:** the canonical per-Agent `JobRuntime` can be retained by the host via
      `configure_with_runtime`; `close_owner` fences new finite work, cancels through the existing
      JobHost/JobManager + exact runner tokens, waits for quiescence, and refuses terminal success while
      JobManager still reports ambiguous/in-flight/live-writer state. No parallel Job lifecycle or index
      was added. **Stable-child terminal composition is now complete:** preparation retains the exact
      configured JobRuntime; close awaits finite-work quiescence before the existing atomic child/Agent
      settlement, keeps the live worker in durable `closing` on unresolved work, and permits one later
      close retry without duplicate in-flight close commands. **Root/default lower close seams are now
      complete without a new lifecycle owner:** trusted host close can cancel the exact active Actor Turn
      through the existing durable Actor Control owner keyed by close revision, and the Store can publish
      `closed` only from `closing` after rechecking that no journaled Turn is active. The Store terminal
      seam deliberately does not inspect finite Jobs. **Current-root terminal composition is now complete:**
      native Host retains one `RootAgentClose` that composes durable close request + pending queue retirement,
      exact pre-claim withdrawal/active-Turn Control, retained JobRuntime `close_owner`, factual Turn
      quiescence, terminal Store close and live-router retirement. Stdio exposes the same current-root owner
      concurrently as `agent_close(ref="."|canonical, rev?)` with no authority-bearing fields. **Taskless
      host-created Agent activation is now reusable too:** `HostAgentActivation` reconstructs only an
      already-published Agent into the normal Actor/Router/JobRuntime worker, and stable + host-created
      workers share one live-control/wake primitive. This is reconstructible post-commit runtime state,
      not another publication path. **Prepared/atomic initial `task` custody + dispatch is now complete as
      a lower host primitive:** candidate Agent IDs + an audit-backed preparation receipt are claimed before
      encrypted SecretStore custody; one final Store transaction publishes Agent + ordinary Pending queue
      + Applied receipt; exact Applied replay returns the same Agent and uncertain outcomes never auto-retry;
      activation wakes the normal queue owner only after worker readiness. **Native/public current-Project
      `agent.create` is now composed too:** trusted provider selection is rebuilt for the destination
      canonical stable-user principal (personal/OAuth stay owner-only; persisted server accounts retain
      current Store grants), `Router::for_actor` gives root/local and child/stable principals exact-actor
      facades over one shared live registry, exact replay uses live-owner fast-path + insert-if-absent, and
      stdio exposes only the sealed create fields with RPC id as durable request identity. **Logical Sandbox
      ownership + Agent binding are now implemented in v41:** canonical SandboxRef is the durable ID;
      Project+layout state owns `rev/open|closed`, migration binds every existing Agent without collapsing
      distinct layouts, generic constructors auto-bind only once v41 exists, trusted `sandbox=auto` uses the
      current Agent's immutable Sandbox, explicit refs must be open + exact destination Project + exact
      trusted layout, and no Agent rebind verb exists. Store `sandbox_get/list/create_fresh/close` primitives
      are present; SourceBindings/SandboxGrant/driver realization remain deferred and frozen 017 is untouched.
      **Native/stdio Sandbox list/get/close is now exposed for the trusted current Project** through one
      concurrent `SandboxPort`; it accepts no raw layout/mount/provider authority, supports bounded list
      continuation + logical snapshot reads, and refuses cross-Project refs. `include=["sources"]` is empty
      until SourceBindings exist. `sandbox_create` is deliberately advertised unavailable: a reviewed
      row-local replay shortcut was rejected because true fresh/derived Sandbox materialization needs the
      sealed Prepared claim before external SourceDriver/filesystem effects, and the current lower logical
      helper must not falsely promise isolation. **Host non-current Agent close routing is now complete:**
      one `HostAgentClose` preserves full root composition for `.` while other canonical live Agents pass
      Agent-control/revision preflight before Router topology lookup, atomically enter `closing/held` through
      the existing Store owner, then signal their existing live close controller; host-created and delegated
      runtimes retain their separate factual settlement owners. Already-closed replay is authorized and
      idempotent; a post-request controller race remains inspectable `closing` rather than fake success.
      **Cross-Project host `agent.create` redirect is now implemented for the native/public trust model:**
      destination `i:` must equal the authenticated stable user, active destination Domain membership and
      current Workspace writer are revalidated before preparation and final publication, history redirect
      additionally requires source `share` plus `derive`, and the shared lower history constructor validates
      the destination owner/audience disclosure closure. Redirected create requires an explicit open Sandbox
      in the destination Project; `auto` fails until Phase-3 materialization can truthfully create/derive one.
      Task-bearing redirected create reuses the existing Project+Sandbox fingerprinted Prepared receipt and
      stable-principal activation path. Raw `project=` never impersonates another principal. **The v42
      staged input-plan owner is now implemented:** one per-Agent `inputs_rev`, opaque `q:` IDs, encrypted
      SecretStore text, sparse ordered drafts with transactional rebalance, immutable creator/source +
      last-editor provenance, followup/contribute vs steer|interrupt/control permissions, manage for other
      users' drafts, exact Turn validation, close freeze, and one `agent.changed aspect=inputs` fact per
      successful mutation without Agent-rev churn. **Atomic staged Send is now internally complete:** v43
      adds one stable-user/request replay owner; `HostAgentInputs` authorizes the complete set before Router
      lookup; any number of followups plus at most one Runtime-pending steer/interrupt are supported; control
      uses existing Prepared AuthoritySteer + live staging + transactional accept/withdraw/Unknown semantics;
      followups publish through existing prepared ActorQueue custody; the final transaction removes every
      selected draft, advances `inputs_rev` and Agent `rev` exactly once, emits the input-change fact and
      records Applied replay. Same-request followup Send replay is proven not to duplicate execution, and
      existing steer/interrupt segmented-custody regressions remain green. **All five native host input
      methods are now exposed together** through one `AgentInputsPort`; add/edit/delete share the same v43
      stable-user/request replay owner, exact replays perform no new SecretStore write or revision bump, and
      changed semantics under the same request ID conflict. RPC frame ID is the mutation identity, strict
      field whitelists block authority-bearing extras, and only Send touches Router/live Runtime.
      **Committed Turn/Tool/model provenance is now projected from the existing v40 history owner:** one
      batched `TurnFactProvenance` preserves original canonical Agent/Turn/actor/timestamp through exact
      forks, `jobs_read` explicit history records carry it, default result reads remain unchanged, and
      `llm.attempt_settled` commit evidence now names canonical Agent + Turn while retaining internal
      Session/branch locators. No new provenance schema or hot Tool/Invocation fields were added.
      **Finite Process/Job provenance is now complete without a new owner:** immutable finite exposure
      reservations carry canonical Job + original Agent/Turn + initiating actor, publish/release cannot
      rewrite that actor, old events derive the same provenance from typed ref + original commit actor, and
      the hot exposure projection remains unchanged. `JobHost` projects the same value from immutable
      TaskIdentity for bounded finite list/get/ack/send/cancel receipts; raw `jobs_read` bytes and
      `ProcessTerminal` remain untouched. `ModelProcessFact` freezes canonical Agent/Turn/actor at Prepared
      and reduced close/terminate receipts expose it without private Process metadata.
      **Agent exposure/index normalization is now complete:** `agent_state_current` remains authoritative;
      owner-locked Store open compares the rebuildable mixed exposure projection and, only on mismatch,
      replaces Agent rows from authoritative state while recovering immutable original positions from
      `session.created`/`branch.created` commit evidence. No synthetic events/revs/clocks are created, finite
      Job rows are preserved, and exact projections are a zero-write no-op. **Native Agent state RPC
      exposure is now complete:** one concurrent `AgentStatePort` directly composes the existing Store
      `agent.list/get/edit/admission/access.list/access.set` operations; strict headless whitelists reject
      provider/model/Sandbox/owner or other unknown authority-bearing fields before dispatch; only `.` or
      canonical Agent roots are accepted; list/get/access-list remain pure projections; and title/admission/
      ACL mutations stay in their existing owners. The existing host state-shell regression now exercises a
      real group ACL grant through `agent_access_set_ref`; the existing strict headless regression exercises
      all six methods, capability advertisement and authority-field rejection. A fresh SPEC §28 audit found
      no remaining Phase-1 owner/surface gap. Event provenance/cutover remains Phase 2; Vault bindings and
      public fresh/derived `sandbox.create` remain Phase 3; View/Extension enrichment and Phase-4 Jobs
      traversal remain in their sealed later phases. No Phase-2 source was started in this checkpoint.
      Defer reachability/flatten acceleration until a real consumer requires it.
- [x] **Phase 2 COMPLETE and published** — v44 lands the scan prerequisite first: one canonical
      `aw-tools::event_subject` grammar, one rebuildable parsed `event_projection_index`, and one
      StoreScope-bound contiguous `event_projection_state` watermark over immutable `commit_log`.
      Literal handle `.` encodes as uppercase `%2E`; malformed hierarchy/escaping fails closed.
      The existing commit writer advances the watermark for every row and projects only reserved v4
      DL-200 Event markers; Event-marked writes require an existing transaction. Pre-v44 rows remain
      non-Events. Projection-local dirty triggers make healthy open O(1) while any out-of-band
      insert/update/delete forces owner-open rebuild from immutable truth; rebuild changes only
      projection generation/scope/watermark and creates no Event/resource revision. Focused subject
      and projection regressions are 1/1 each; current-schema aw-tools/aw-store all-target check +
      strict Clippy are green. Broad aw-store lib is 226 green / 4 historical stale-downgrade reds.
      **EventScan boundary landed locally:** one absolute typed `EventPattern` matcher implements
      one-token typed `*` + terminal one-or-more `>` with canonical encoded handles; one bounded private
      scanner rechecks StoreScope/projection generation plus caller-owned placement `Current/Stale/Unknown`
      before scan and before returning candidate/progress. Pattern nonmatch and proven source/deeper deny
      advance privately; Unknown never advances; dirty/rebuilt/scope/placement mismatch is stale. Immutable
      payload is loaded only after matching source allow. Source and deeper checks are statically dispatched
      `Allow(evidence)|Deny|Unknown`; both preliminary evidence values travel with an allowed candidate for
      mandatory consumer-side final reauthorization. The visible candidate alone is boxed to keep skip/
      blocked/end outcomes small. Focused pattern 2/2, scanner 1/1 and projection 1/1 are green with strict
      current-schema all-target Clippy/check. The temporary reachability allowance is now removed by the
      real v46 read consumer below; no fake/public scanner surface was introduced.
      **v45 source-local Event authorship landed locally:** one generic `event_sources_current` owns
      exact source ref + first-unissued event_rev + nullable future delivery cutover. Migration seeds every
      legacy SourceEventBook at its exact next revision without rewriting Event history. New legacy source
      books align from the generic counter, and Agent/Turn result/settled transitions dual-write real
      immutable DL-200 envelopes in the same authoritative transaction while legacy delivery ownership
      remains unchanged. One transition reserves one revision; Turn result+settled share it; legacy and
      generic revisions must match exactly or the transaction aborts. System envelopes retain canonical
      subject, factual actor/Turn provenance and source-only disclosure for these metadata facts. Focused
      legacy 4/4 + subject 2/2 + scanner 1/1 + projection 1/1 + attached-Turn coexistence/migration 1/1 are
      green with strict current-schema all-target Clippy/check.
      **v46 first EventScan consumer landed locally:** one opaque durable read cursor binds principal +
      canonical selector hash + exact-Agent placement + StoreScope + private position; 24h idle/64-principal
      bounds and the seven-day-or-newest-65,536 replay floor are enforced. The first read scope is
      intentionally exact-Agent only: broader selectors fail closed until the placement owner can prove
      one-store completeness. `after=Now` captures the current safe watermark; cursor reads scan <=4096
      rows for <=256 visible Events. One Store transaction caches current Agent-view evidence for the page
      and rechecks it once before visible progress commits; proven denial/nonmatch advances privately,
      protected/indeterminate deeper authority returns candidate-oblivious AuthorizationUnavailable without
      progress, and scope/placement changes stale the cursor. The existing attached-Turn regression now
      proves owner read-once semantics plus revoke->private-skip->regrant non-retroactivity and
      v44→v45→v46 migration. EventScan is production-reachable and its dead-code allowance is gone.
      **Exact-Agent wait/wake landed locally:** `SessionStore::events_read` composes
      `wait_ms=0..30000` around the same single-attempt cursor read using one process-local Tokio watch
      generation. Registration happens before the first durable recheck; committed Agent/Turn Event
      producers signal only after transaction commit; wakes re-run the same bounded source-first scanner;
      timeout performs one final durable recheck, so trusted-local commits from another process remain
      correct without polling/new IPC even though their wake latency may reach the deadline. The existing
      attached-Turn regression proves the reader is pending before publication, commit wakes it to the
      three Events, and a drained 1ms wait returns empty. No Event worker/per-Agent waiter registry was
      added; Tokio `time` is the only runtime feature addition.
      **v47 exact-Project wildcard placement landed locally:** opaque cursors now persist generic
      `placement_kind/ref`; migration preserves existing exact-Agent cursor tokens. The only new broad
      selector shape is exact Domain + Principal + Project with one-token `a:*`; Project-level Events and
      wildcard Project/Principal/Domain remain fail-closed. The Project handle is the existing Workspace ID;
      admission proves the exact Workspace is active/local-hosted in the selector Domain and requires active
      Domain membership as a conservative discovery gate. Concrete matching sources still authorize through
      current Agent `view`, cached once per Agent per page and rechecked before progress. ACL-only
      collaborators retain exact-Agent reads but cannot broaden Project discovery. Missing Agent authority
      is Unknown, not proven deny; Workspace move/archive/Domain deactivation stales Project cursors.
      Existing attached-Turn coverage now proves exact-Project `a:*` returns the same three Events,
      ACL-only observer broad admission is denied, exact-Agent wait/revocation semantics remain intact, and
      v44→v45→v46→v47 migration is green under strict all-target Clippy/check.
      **v48 durable subscription state owner landed locally:** the second selector consumer extracts one
      shared private `event_placement` primitive for exact-Agent/exact-Project same-Store affinity. One
      subscription row is keyed by recipient Agent + normalized subject and stores StoreScope/placement,
      monotonic generation, private baseline+scan, creator/host authority provenance, recipient management
      evidence and active|lagged|disabled state; backlog remains only the shared immutable Event log.
      Enable requires open recipient + current control/manage + selector placement admission. First enable
      baselines at the safe Event tail; repeated current active enable is a zero-write no-op; disabled,
      lagged or stale-affinity re-enable increments generation and rebaselines; disable tombstones without
      changing generation. Every Agent close path disables live rows in the same lifecycle transaction.
      Management-only bounded inspection exposes no baseline/scan/StoreScope/token. The existing attached-
      Turn regression proves baseline/scan equality, active replay timestamp/position stability,
      disable→generation-2 rebaseline, close fencing, private inspection, and
      v44→v45→v46→v47→v48 migration under strict all-target Clippy/check.
      **v49 typed EventInput + subscription delivery landed locally:** `event_authority` shares exact
      Agent source-first evidence + immutable envelope/data validation across read/delivery, while
      `event_retention` shares only the sealed logical retention floor. `agent_event_inputs` is append-only
      typed Agent input fact storage, not a second Event queue; deterministic delivery IDs bind recipient +
      normalized subscription + generation + Event.id. One same-Store admission transaction reloads the
      active generation/affinity, rechecks creator control-or-manage plus recipient submit, source Agent
      view and preliminary envelope evidence, suppresses self-delivery, dedupes before charging the durable
      causal root, inserts the EventInput and advances recipient Agent rev. Fresh Event.id is the causal root
      when none is inherited; the current projection counts <=256 accepted deliveries/root and max hop<=16.
      The explicit lower `event_subscription_deliver` host-scheduler sweep is bounded/no-worker/no-polling:
      accepted/deduped/proven-denied may advance; Unknown holds; proven placement/retention failure lags the
      generation. Current metadata-only system Events deliver; any DisclosureManifest remains Unknown.
      Existing combined Event coverage proves 3 real EventInputs to a separate recipient, 3 self-suppressed
      skips to the source Agent, drained replay no-op, 3 fresh causal roots at count1, all prior privacy/state
      contracts, and v44→v45→v46→v47→v48→v49 migration under strict all-target Clippy/check.
      **v50 disclosure + causal execution closure landed locally:** accepted EventInputs now retain the
      existing v40 manifest DAG plus a concrete `agent_source` authority root and immutable normalized
      recipient audience. Reader authorization rechecks the current reader; delivery snapshots the recipient
      Agent's current owner/view ACL audience and requires source `share` when that audience broadens beyond
      source viewers. Agent-source and legacy-session roots reauthorize through existing owners; exact active
      materialized policy can authorize an individual reader, while whole-recipient provider/materialized
      expansion remains Unknown until a principal-level provider fence exists. History sealing unions
      EventInput manifests from causal prompt ancestry, retaining source/share dependencies across forks.
      `event_subscription_deliver` returns stable ready input IDs; host-only
      `SessionHandle::bind_event_input` binds one to the normal begin transaction, which records exact
      delivery/root/parent-hop on the run. Descendant system Events inherit the root and increment hop once;
      parent hop16 suppresses hop17 while still reserving source revision. Count256 or hop exhaustion emits
      exactly one non-deliverable host-visible attention commit fact. Combined coverage proves retained
      source-manifest denial after revocation, EventInput→real Turn binding, descendant root/hop 0→1 with
      publication-time max-hop projection, retry inheritance without reusing the EventInput ID, all prior
      Event semantics and v44→…→v50 migration; focused history disclosure tests + strict Clippy/check are
      green.
      **v51 EventTypeRegistry + custom publication landed locally:** the first definition leaf introduces
      one shared private staged-registry primitive over the existing left-right immutable publication owner:
      complete successor build+validation once, exact base-generation CAS publish, lock-free registered
      readers, no placeholder root clock. EventType durable identity is Extension/local id + schema version;
      typed Rust handles pin registration revision/TypeId so unrelated definitions do not stale them while
      exact remove/re-register does. Schema tags ride ordinary Event envelopes/read/EventInput metadata;
      same-subject raw Events remain generic and cannot typed-decode. Host custom publication requires exact
      open Agent + current control and derives the Agent disclosure ceiling. Lower Turn/model publication
      derives source/actor from the exact running Turn, inherits v50 disclosure+causal scope and durably caps
      successful custom publishes at 32/Turn. Pre-cutover custom revisions advance an existing legacy
      SourceEventBook without fabricating legacy deliveries, so the next system transition stays on one
      source-local sequence. Combined coverage proves generic+typed model publication, raw host collision on
      the typed subject, schema-only decode, causal inheritance, legacy revision alignment, and
      v44→…→v51 migration; EventType staging **1/1**, Job Event **4/4**, strict all-target Clippy/check green.
      **model Events tool exposure landed locally:** `aw-tools-adapter::events` adds only
      `events_publish` + `events_subscribe` definitions and a composition-only EventRouterSlot. They use
      normal exact Host/Control ToolPolicy grants + Actor Envelope; no Store capability registry and no fake
      OperationId/OperationRouter entry. The existing durable Agent router is reused as the Store-backed
      EventRouter and rechecks exact Host/Control provenance, ToolContext actor, journal scope, canonical
      execution owner and Store binding. Host-created root + stable delegated Agents install that same router
      in both Jobs/Events slots; legacy one-shot children stay unchanged. The existing durable top-level
      Agent, whose router is available only after persistence load, registers the same two trusted host tools
      at that bind point; remote MCP execution-site owners leave them unavailable rather than mislabel local
      Store effects as remote. Model publish has implicit current source/actor/Turn and reaches the v51
      running-Turn owner directly; this fixed the rejected re-activate-during-active-Turn seam by extracting
      `SessionStore::events_publish_turn`, with SessionHandle remaining a convenience delegate. Model
      subscribe has implicit current recipient, resolves Agent/Project-relative patterns and permits only
      exact same-Project Agent or current-Project `a:*` placement; wider scope stays fail-closed. Focused
      adapter **1/1** proves exact grants/installed-router gating/unchanged ToolContext, Store-backed router
      **1/1** proves relative subscription + real Turn publication/readback + cross-Project denial, and the
      existing v51 combined Event lifecycle remains green. Zero-test filtered historical subagent commands
      are not counted as evidence.
      **v52 EventHandler third consumer landed locally:** EventHandlerRegistry is the second typed leaf on
      the same staged-registry core and owns inert definitions only; registration creates no cursor/authority.
      Store activation persists one authority/StoreScope/placement-bound cursor plus at most one deterministic
      in-flight receipt keyed by activation generation + Event.id, with no payload/output/product-state copy.
      `now|earliest_available` baselines reuse the shared logical retention floor. Poll is EventScan's third
      consumer: proven skips may advance only before a receipt, Unknown holds, structural placement loss
      lags, while service-authority loss blocks. A receipt replays the same immutable Event until explicit ACK;
      ACK re-runs exact source + DisclosureManifest authorization before deleting the receipt/advancing the
      cursor. Suspend preserves cursor/receipt but stops delivery/pinning; compatible activation resumes the
      same generation; lag requires explicit rebaseline/new generation. Handler callback/product state and
      external-effect idempotency stay host-owned; no EventInput/Agent rev/causal budget or second Event
      queue exists. Shared selector hashing/public Event projection/earliest-retained-floor mechanics were
      reused rather than cloned. Focused Handler registry **1/1**, real receipt lifecycle **1/1**, EventScan
      **1/1**, projection **1/1**, EventType **1/1**, combined Event migration/lifecycle **1/1** and strict
      affected Clippy/check are green; migration now reaches v52.
      **v53 same-store cross-Domain Event universes landed locally:** the reviewed broad Agent-subtree
      grammar is exact/wildcard Domain + exact/wildcard Principal + wildcard Project + wildcard Agent. One
      private `universe` placement shape reuses StoreScope and the existing Domain/Workspace owners; for the
      scanning principal it enumerates only currently-authorized active Domains and requires each included
      Domain's authority Store to equal this StoreId and every active Workspace to be locally hosted.
      Hidden remote Domains do not perturb affinity; an authorized remote Domain makes read stale and
      subscription/Handler lagged rather than returning a partial world. Concrete source membership + Agent
      view + DisclosureManifest checks remain per Event, and EventInput admission rechecks the same placement-
      aware source evidence after scan. No topology generation or merged cursor was added: production
      Domain/Workspace owners do not retarget Event-store placement in place; Workspace writer epochs are
      intentionally not misused as Event placement generations. v53 only widens the existing three durable
      placement-kind CHECKs to include `universe` while preserving progress/receipts. Model contextualization
      now exposes only these same provable exact/Project/universe shapes. One grouped regression uses real
      Agents in two distinct local Domains: read sees both Events, subscription self-suppresses one and admits
      the cross-Domain EventInput, Handler ACKs both; hidden remote Domain is invisible to affinity, while an
      authorized remote fixture stales/lags all three. EventSubject **2/2**, cross-Domain grouped **1/1**,
      Handler lifecycle **1/1**, combined migration/lifecycle **1/1**, model contextualizer **1/1**, model
      router **1/1**, affected all-target check and strict Clippy are green; migration now reaches v53.
      **v54 final Event delivery cutover landed locally / Phase 2 complete:** one schema-owner IMMEDIATE
      transaction proves each legacy SourceEventBook next revision equals `event_sources_current.next_event_rev`,
      writes `delivery_cutover_rev = current next_event_rev`, translates exact result/settled/attention rules,
      bridges only genuinely pending pre-cutover rows through the normal typed EventInput owner, clears old
      pending JSON and fences all later non-empty legacy subscription admission. Whole revisions stay on one
      owner. Same-revision same-effective-mode legacy names coalesce under deterministic
      source/revision/recipient/generation/mode identity; existing ordinary exact DL-200 subscriptions are
      preserved via a `shadow_existing` compatibility overlay rather than overwritten. Already-accepted
      legacy `qi_...` Inputs keep their exact factual identity and receive only an immutable
      `legacy_protected` disclosure sidecar. Its frozen ceiling contains only the factual recipient actor;
      a later ACL viewer is not inferred as historical audience. Where the legacy sender hash uniquely
      reconstructs the source Agent, the normal `agent_source` root is retained so future view/share can
      explicitly reauthorize expansion; otherwise the fact stays hard-frozen. New v54 sources are born with
      cutover rev 1. Runtime reconciliation is worker-free: existing source-transition wake points drive only
      translated compatibility subjects, accepted EventInputs project into existing ActorQueue custody under
      their exact `edi_...` ID, and live-owner registration/restart reprojects any unconsumed compatibility
      Input with no factual run binding. Focused cutover **1/1**, combined v44→...→v54 migration/lifecycle
      **1/1**, Agent Jobs group-authority **1/1**, affected all-target check and strict Clippy are green; generic
      zero-test name filters are not counted.
      **EventInput adapter reconciliation:** the three uncommitted forwarding
      edits required by original v54 Actor queue calls are retained in signed
      history; BudgetJournal now forwards both trusted causal-binding methods
      to the original SQLite owner. Real stable child accepted EventInput
      reaches its original budgeted Turn and descendant result, with exact
      causal root/hop, duplicate suppression and no next-Turn hint leakage.
      No new schema/owner/scheduler. Journal 14/14, Store Event
      2/2, Actor queue and wake/disclosure 1/1 each, stable child 2/2,
      strict affected Clippy, durable-only and minimal all-target checks,
      full CLI and scoped fmt/diff passed. Restore workspace-only child
      private-state feature guard; the previous durable-only binary
      compilation blocker is corrected without widening runtime authority.
      Exact mechanical formatting follows in a separate commit.
      **Next:** begin sealed Phase 3 — one durable DriverKey plus shared Prepared/ExternalEvidence contracts
      for bounded SourceSet capture/restore, checkpoint constructors and driver recovery. Legacy cutover
      contraction remains Phase 7 after cross-version drain/restart proof.
- [x] **Phase 3** — logical Sandbox, Sources, Checkpoints and Vault grants.
  Bounded capture and restore share DriverKey, Prepared/ExternalEvidence
  and the original construction and recovery owners.
  - **19 December, offline layout recovery:** the compiled CLI refused an
    armed claim by default and a different node even with confirmation.
    Exact confirmation released only the selected claim. The disk Store
    test rejected mixed paths atomically and recorded one resolution per
    path across retries, without reporting no-start. The routed no-start
    test passed on Linux without a strong backend.
  - **Driver retirement (§25.4):** removal and dependency-free replacement
    stop at the first exact retained artifact without running the driver's
    compatibility checker. Diagnostics and compatible replacement still
    validate retained artifacts; an empty inventory still requires the
    original unresolved-mutation fence. The checkpoint fixture observed
    no validator call on refused removal. Three Store tests and the real
    Git Host recovery test passed locked/offline.
  - **Driver validation batches:** startup checks retained bindings,
    checkpoint anchors and unresolved receipts against one immutable
    definition version. The original registry writer fences the diagnostic
    commit against that exact SourceDriver revision; a busy writer or
    changed driver leaf refuses the commit, unrelated leaves do not stale
    it. Diagnostics and managed binding/materialization checks reuse the
    borrowed view, with no writer lock held during validation. Two Core,
    13 Store (including incompatible reopen) and one real Git Host
    recovery test passed locked/offline. No new driver or source authority.
  - **Checkpoint retirement:** one exact original/current restore receipt
    check covers source-bearing and task-only claims. An unresolved
    restore pins its checkpoint even without a driver. Retiring another
    checkpoint no longer visits unrelated source inputs or invokes a
    compatibility checker. Physical retention cleanup keeps independent
    admission and proof. Six Store tests and the real Git Host recovery
    test passed locked/offline.
  - **Sandbox layout users (§§18, 25.4):** close, capture, derive and source
    mutations consult one Store check for both layout paths and the backing
    Sessions of every sharing Agent. A live file observer or routed finite
    native node pins the layout in the original Store connection through
    kernel queue/worker release, including detached blocking reads. No
    durable schema, new lease owner, or alternate authority. The pin applies
    to in-process work only; source Processes retain the original durable
    claims. Never-managed ambient layouts cannot first attach a source
    through the metadata setter merely because another Sandbox was closed.
    Locked/offline Linux: 10 Store checkpoint/Sandbox tests, 12 Agent Jobs
    tests and two routed native Graph integration tests passed. Existing
    fixtures cover two sharing users, a working-directory alias, refusal
    with a real directory watch, and keyed close after release. Scoped
    rustfmt and diff checks passed; consolidated qualification deferred.
    Worker pins and finite Process claims block either lexical layout path.
    Structural checks compare live pin paths directly, without scanning
    Session history for worker pins. Durable Process claims still use the
    original spelling and keep fencing across restart. The migrated close
    fixture refused an alias until both sharing pins dropped, then closed
    while an unrelated pin stayed live. Six Store and three Jobs tests
    passed; the alias, restart and live shell regressions passed again with
    the idle fast path. Unix live pins now share the lexical layout helper
    and use the temp table's primary key for both paths. In the same close
    fixture, each worker's root and cwd spelled one path differently:
    dropping one worker still blocked close; dropping both allowed it while
    an unrelated pin remained. Locked/offline: seven Store and two routed
    Jobs tests, strict Store library Clippy and format/diff passed. No
    durable rekey, symlink resolution or physical-release change.
    The same lexical Session comparison now covers active branches/Runs and
    unresolved hazards, without rekeying original Run roots. Closing a
    source Sandbox also checks live Agents on those paths. The capture
    fixture's original live Turn blocks an empty Sandbox on an alternate
    cwd spelling; the same close succeeds after the Turn settles.
    Locked/offline Linux: eight Store tests and one real Git Host lifecycle
    test passed; scoped format/diff passed.
    Ambient selection and legacy Session execution now fence lexical aliases
    of source-bearing or open held-empty layouts. Closed source custody also
    blocks fresh construction through either path. The existing migration
    fixture covers open admission, legacy execution and closed construction.
    Locked/offline Linux: five Store and one real Git stdio regression passed.
    [Child routing](../../docs/SDK.md#run-a-child-under-the-parents-delegation-budget)
    binds the exact operation to the allocation before classifier intent.
    The original journal result must match before usage settles. Route-once
    publication and child selection require settled accounting and the live
    parent. A second operation and ordinary Chat cannot reuse the reservation.
    Locked/offline: 18 Store tests (both v54 cutovers), three CLI tests,
    strict Store and CLI Clippy and format/diff passed.
    Managed creation pins the ambient parent through Git preparation.
    Planning and publication require live delegation, admission and the
    original writer epoch. Expiry, parent Hold and writer failback blocked
    new work but preserved paid results. Fresh stable children require the
    original Store and Actor router before allocation. Only the matching
    child can consume a ready checkout. Its file workers use that router
    to pin the checkout through worker exit, without new Tool grants.
    Cancelled cleanup restores the prior reservation; uncertain creation
    or removal keeps it across restart.
    [Cleanup](../../docs/CLI.md) checks the entire checkout and both Session
    paths. Detached workers, nested Sandboxes and recursive Git dependencies
    block removal. New sources cannot materialize inside a bound checkout;
    the same nested path passed preflight after removal. Git creation,
    cleanup and source recovery share one registration check. Even explicit
    discard refuses a nested registration, an index lock or leftover AW
    private indexes. Git removes the linked admin directory too. Abandonment
    now checks the candidate before reconciling its own scratch. Failed
    inspection after removal still reports Unknown.
    Locked/offline: the Store lifecycle and admission groups passed, including
    leaf-first cleanup, restart and both v54 cutovers. The Jobs tree
    passed before the registration change. With shared removal checks,
    35 Git tests, Git Host recovery and strict Git Clippy passed.
    With child worker pins, 5 Store and 22 CLI
    tests passed, including both real Git child modes, missing-router
    refusal, replay and cleanup after logical close. Strict Store/CLI
    Clippy and format/diff passed. Unpublished exact-path claims cannot
    identify ancestors. Physical isolation and descendant containment
    still need separate proof.
    An unused open Sandbox still owns its layout: source construction,
    managed mutation and named execution check both lexical paths even with
    no Session. Fresh empty publication cannot interpose on an open
    source-bearing or held source-only layout. The restore fixture checks
    both orderings and preserves checks against a legacy alias. Locked/offline
    Linux: 10 Store, one native Graph stdio and one real Git Host lifecycle
    test passed; scoped format/diff passed. First/last metadata transitions
    and closed cleanup now check unused open aliases too. Cleanup preserves
    exact backing dependencies and checks closed managed provenance on both
    lexical paths. The same Store fixture verifies refusal before physical
    approval, then resumes after logical close of the empty alias. Ten Store
    tests and the real Git Host lifecycle passed; scoped format/diff passed.
    Structural quiescence reuses the original Actor Queue/Input/Control
    check for Sessions sharing the layout. Pending Queue work does not
    block; claimed or accepted delivery does, even without an active Run.
    The existing cold fixture exercises Pending, cross-Sandbox close refusal
    after the real claim, and preserved inspection custody after restore.
    Locked/offline Linux: 11 Store tests and one real Git Host lifecycle
    test passed; scoped format/diff passed.
  - **Direct native Tools (§§18, 25.4):** before Graph footprint or shell
    path probes, the stock router checks the configured root, exact caller,
    Agent View and local Workspace writer in the same transaction as the
    layout pin. Revoking group membership refused preflight for the same
    caller and root. Direct and Graph workers retain the pin through blocking
    work even if the awaiter leaves. Unrouted work has no Store pin; named
    sources retain their separate claims.
    Direct and Graph workers recheck the original router, writer epoch,
    Actor grant and current Agent, Project and Sandbox admission on entry.
    Mismatched callers, reinstalling the same router, holding the Agent
    and rotating the Actor grant all refused work despite a valid root.
    No Store lock during filesystem I/O or physical containment claim.
    Direct workers recheck the pre-queue Tool grant before I/O, including
    without a Store router. Reissuing the same grant refused the queued
    read; a fresh Graph ran. Invocation and parent cancellation also apply
    at cooperative I/O boundaries. Cancelling the parent after queueing
    left the file absent on both write paths.
    Graphs pin before footprint reads and recheck the original finite Job,
    Tool grant and sealed footprint after queueing. Scope comparison
    borrows both sorted lists. Retargeting a symlink at worker startup
    skips the node with both files unchanged. The shell fixture separately
    refuses missing planning, worker and durable guards.
    SQLite `aw web` and Host activation without Agent routing use the same
    Store through `AgentJobRouterSlot::finite_only`.
    The bound Graph remained listable; Agent children and wrong-root work
    were refused. Standalone web Bash ran once under Bubblewrap, then
    recovered its receipt with read-only Tools and no further mock call.
    Local web approval recovered all three decisions after restart;
    declined and stale writes preserved the file. Locked/offline Linux:
    163 adapter, 12 CLI and 4 Jobs tests, strict adapter Clippy and
    format/diff passed. Earlier: 181 adapter, 28 CLI, 24 Jobs (3 opt-in
    ignored), 10 Store (both v54 cutovers), 88 Tools, 5 Core and strict
    CLI Clippy after correcting the attached and launch fixtures.
    Linux file observers check the root at probe, registration and
    reattachment. Fresh work checks the issuing Turn, Control and original
    writer before path I/O. Directory workers recheck the waiting Job
    after queueing, without decoding the watch on each notification.
    A stale writer and missing Turn refused preflight. A wrong root left
    the predicate waiting until reattachment on its original root. Archive
    stopped new observations and publication, not keyed replay or close.
    Locked/offline Linux: 12 Store (both v54 cutovers), 12 CLI (real watch,
    close refusal and rearm), strict Store/CLI Clippy and format/diff passed.
    Earlier: 5 Sandbox, 2 routed Jobs and 9 Store/3 CLI tests passed.
  - **Metadata-only Sandbox sources (§25.4):** publishing an already-materialized
    SourceSet requires an isolated layout, with no open alias or past Session
    on either path. It reuses the destination and first-source checks; empty
    logical Sandbox creation is unchanged. The existing Store fixture denies
    an alias both while open and after close, and accepts an unused layout.
    Locked/offline Linux: 11 Store and three Host tests passed, including
    real Git recovery; scoped format and diff checks passed.
    Isolated source-bearing restore, baseline creation and derivation also
    refuse either path from a prior ambient Session after logical close.
    Existing factual release allows reuse of a closed source layout; a later
    ambient Session does not inherit that release. The reused Store fixture
    checks both cases, including a cwd offered as the new root. Exact
    abandonment and source-free construction are unchanged. Locked/offline
    Linux: 11 Store tests and one real Git Host test passed; scoped format
    and diff checks passed.
    Capture, parent derivation, source effect preparation and changes to
    existing bindings now check the same prior use as managed changes and
    cleanup. Either lexical path counts. Only the original Sandbox's exact
    binding is exempt. Direct execution checks prior use once per handle.
    An idle open alias blocked capture; a closed ambient Session blocked
    derivation and final detach before host verification. Logical close
    still allowed; no physical release inferred. The capture and Process
    fixtures retain their original Sandbox rather than creating two owners
    for one layout. Locked/offline Linux: 12 Store tests (both v54 cutovers),
    three Host tests including Git recovery and one Actor lifecycle passed,
    plus strict Store test Clippy and format/diff. Four affected Store cases
    and the Git lifecycle passed again with the metadata guard.
  - **Routed legacy finite Processes (§§18, 25.4):** the explicit closed
    profile uses existing execution coordination, with the original finite
    Job generation/ref/node and both Store-known layout paths. Closed shell
    plans pin the configured root before cwd/footprint preparation; the
    original finite owner rechecks before node preparation and holds the pin
    until durable custody is acquired. Both use lexical root equality without
    changing stored keys. The reused integration fixture rejects a wrong-root
    shell-only Graph and exercises no-start release with a trailing separator.
    Locked/offline Linux: 24 Jobs integrations (3 opt-in ignored), 49 adapter
    tests and one Store restart test passed. Best-effort shell uses the same
    root check before planning and node preparation. The original spawn lane
    transfers the local pin into the managed Process for both policies.
    The reused between-Turns fixture refuses alias close after pipe output
    confirms handoff and allows it after teardown. Locked/offline Linux:
    3 Jobs, 16 Process and 44 adapter tests passed; the pipe regression passed
    on the affected rerun. Wrong-root refusal before cwd lookup is unchanged.
    Exact no-start and private Windows Job emptiness are distinct release facts;
    interruption or uncertainty retains the claim. Job/Turn settlement,
    leader exit, Unix process-group scans and raw hazard acknowledgement
    cannot release it. Linux, pinned dev shell, `cargo test --locked`:
    11 Store (Sandbox/checkpoint and `finite_process_layout_release`),
    2 `aw-process` (closed-refusal and weak Unix observation), 1 adapter
    (`configured_shell_containment_refuses`), and 2 `jobs_list`
    (`routed_closed_process_no_start`, `queued_process_settles_between_turns`).
    Routed finite and Graph no-start release both leave maintenance admissible;
    an armed claim still blocks a shared cwd after Job settlement and Store
    reopen. New reservations explicitly record unarmed custody; the original
    owner commits both layout keys as armed before launch handoff. The trusted
    Store API releases only the intact, exact unarmed set from the prior
    exclusive owner and original writer epoch, without rerunning or settling
    the Job. Armed and older claims are refused. Locked/offline Linux: 2 Store tests,
    24 Jobs integration tests (3 opt-in ignored), and 1 adapter test passed;
    scoped rustfmt/diff passed. No native Windows execution, live Linux closed
    Process, post-restart release of an armed claim, or physical cleanup qualified.
    After another cold reopen, exact unarmed recovery confirms the released
    pair without appending another release. The armed sibling still blocks
    alias close. Selection and recovery verify the original reservation,
    writer and first closure. Legacy derived provenance permits owner
    recovery, not new disclosure. A missing index row cannot authorize
    a duplicate reservation or confirm release. At spawn the same indexed
    lookup as the pager accepts publication while queued, but refuses
    release even if the projection reverts to reserved. Locked/offline:
    37 Store tests (including lost index and both v54 cutovers), six
    routed Jobs tests, strict Store Clippy and format/diff passed.
    No new release for armed, legacy or mixed claims.
    The shared Process owner distinguishes proven pre-spawn refusal from
    opaque Tokio spawn I/O, which can fail during setup after child creation.
    The latter retains both finite layout and named-source custody. The
    existing launch fixture checks that an opaque I/O error remains Unknown
    while unsupported containment and pre-spawn cancellation still release.
    Locked/offline Linux: 16 runtime, 30 adapter, one source Host, and one
    routed Jobs test passed; scoped format/diff passed.
    The original lane now checks immediately before dispatch even without
    an external launch fence. The existing Process test cancels after queue
    admission and lane entry, before OS spawn; the fenced path still checks
    after its authority callback. Locked/offline Linux: 16 runtime, 51
    adapter, one source Host and two routed Jobs tests passed. No new release
    fact for post-spawn errors or armed restart hazards.
    Local finite shell handoff now checks the original Tool grant under its
    publication lock, after Job Start. A revoked grant leaves the one-shot
    token unused (proven no-start), not an attempted OS launch. Locked/offline
    Linux: 68 adapter and 24 Jobs integrations passed (3 opt-in ignored).
    An installed route must now supply a closed Process layout claim.
    An unsupported route records a proven no-start skip rather than
    sending the command to the backend without custody. Unrouted shells
    and best-effort policy are unchanged. Seven adapter, one Store and
    two routed Jobs tests passed locked/offline. The arming transaction
    now rechecks the original writer epoch. The existing disk fixture
    refused an old claim after a simulated failback, and close remained
    blocked until the original claim recorded no start. The adapter
    reports no start on arm refusal; failed settlement retains custody.
    Six Store, one adapter and two routed Jobs tests passed locked/offline.
    Local pins for routed native and shell nodes now check the original
    finite reservation and writer in the admission transaction. The disk
    fixture refused the old reservation after failback; a fresh Job's pin
    blocked alias close. Nine Store, one adapter and three routed Jobs
    tests passed. Layout admission and arming now also reject a released
    unpublished reservation or the original Job's terminal Event watermark.
    Arm refusal retains custody until the exact no-start settlement.
    Unsupported containment now discards the command before arming.
    After exclusive reopen, the routed Linux fixture confirmed one finite
    and two Graph node reservations remained unarmed. Three Jobs, two
    Process, 35 adapter and one Store restart test passed locked/offline,
    plus strict Process and adapter Clippy and format/diff. Job settlement
    cannot release physical claims. Initial stdin observes the original
    deadline and stop signal. A failed write requests a runtime stop
    through `Process::wait_with_stop` without replay. An already exited
    child retained its exit and drained output, not a cancellation or
    Unix containment claim. The Job cannot report successful delivery
    on a failed write. Interactive EOF drains queued input without starving
    exit. Locked/offline: 18 Process, 42 adapter and two routed Jobs tests,
    strict Process and adapter Clippy and format/diff passed.
    The native router now arms inside
    the final Tool and registration fences. Best effort uses the same
    admission check without a durable claim. The spawn lane checks the
    original selection instead of resolving the Agent and rereading the
    reservation history. Writer failback and Actor generation change each
    blocked a queued local launch. Six Store tests (both v54 cutovers),
    five adapter and three routed Jobs tests passed, plus strict Store,
    adapter and CLI Clippy and fmt/diff. Live closed containment and
    armed restart release remain unqualified.
  - **[Agent creation after writer transfer](../../docs/SDK.md#creation-after-writer-transfer) (§§17.1, 25.3, 28.3):**
    Stdio and Control retain the origin Actor epoch through provider
    selection. Fresh publication checks origin View and writer. Initial
    task custody also pins the independent destination writer. Activation
    rechecks both before worker registration, including on exact retry.
    A stale binding could read publication without waking the child.
    19 focused tests and service-only Host passed, including transfer
    away and back, revoked origin, rejection after preparation, lost
    replies and one initial Input. No new receipt, grant or wire field.
  - **[Sandbox change Events](../../docs/SDK.md#observe-sandbox-changes) (§§25.4, 26.1–2, 26.5–6):**
    Effective binding changes, settled write-capable effects, close and
    retained binding release emit redacted invalidations in their owning
    transactions. No Agent fanout or duplicate on replay. Exact reads
    check current Project visibility and local placement. Bound Host
    markers keep origin-scoped checkpoints. Durable Sandbox routing
    needs a migration decision; no storage, grant or wire change.
    19 focused tests and service-only Host passed, including Git/stdio
    recovery after Unknown, direct and Graph paths, closed retention,
    revocation, hidden moves and visible remote refusal.
  - **[Logical Checkpoint and Sandbox changes](../../docs/SDK.md#create-or-retire-a-checkpoint-and-close-a-sandbox) (§§17.1, 18.4, 18.7, 25.4):**
    Bound Rust Host and stdio share history-only or empty Auto creation,
    retirement and quiescent close. The original transaction now checks
    origin View for other targets and for receipt disclosure.
    A fresh request needs the original writer; an exact retry after
    transfer returned the original Checkpoint and current tombstones.
    15 focused tests and service-only Host passed, including revoked
    View, delegated Manage, revision conflicts and configured Git/stdio.
    No new physical operation, grant, storage or wire change.
  - **[Recorded Process release](../../docs/SDK.md#release-a-recorded-process-effect):**
    one exact claim, no inspector. After owner loss, direct release left
    the Queue Accepted. A reaped Graph Process without proof stayed fenced
    until independent recovery. Wrong selectors and a former viewer were
    refused. Five focused Linux tests and scoped fmt/diff passed.
    [source-process-release](../../docs/CLI.md#release-a-recorded-source-process)
    uses the same Store method. On L5 the built CLI released and replayed
    the missed direct effect, refused a different driver namespace and
    refused a Graph node without proof. Cold release required the Git
    definition. Native writes still needed their own approval. Four Linux
    tests passed (lifecycle, CLI schema, stdio across standalone, linked
    and named roots) after correcting the fixture to use canonical flags.
    Two fixed-size hex loops needed typed byte pairs for pinned Clippy.
    Remote Start replay, stdio signing, CLI Clippy (existing
    `nonminimal_bool` exception), format and scoped diff passed.
  - **Offline source Runs (§§25.4, 25.11):** [source-turn-reconcile](../../docs/CLI.md#reconcile-a-process-capable-source-turn)
    delegates to the original Store owner. No fallback from native-only
    recovery or substitute for an effect release. The cold product Store
    replayed direct and mixed Process dispositions and reconciled Graphs
    after independent recovery or no-spawn. A former viewer was refused.
    On native Runs both commands refused an unresolved write and replayed
    one another’s disposition. Four focused Linux tests and scoped
    fmt/diff passed. No CLI Process launch or physical inspection.
    Whole-Run checks now pair original intents and receipts in one bounded
    journal pass under the verified owner Input. A denied constructor
    counted toward neither total; the next Graph retained three releases
    and one skipped node without changing its settled Input or Queue.
    Locked/offline Linux: 15 stdio, lifecycle and Store checks passed,
    including both v54 cutovers. After using fixed-size chunks in the
    Agent tree cursor and Remote Start digest loops, nine affected tests,
    strict Store Clippy, workspace format and scoped diff passed.
  - **Live retention (§18.7):** [checkpoint-verify](../../docs/CLI.md#verify-a-live-git-checkpoint)
    checks a live captured set under the same restore authority, without
    preparing a candidate. Missing blob and missing ref each reported
    damage without repair. The intact set verified with the destination
    empty and index unchanged. Incomplete or substituted named approvals
    failed. Retirement during inspection prevented returning a stale
    result. Inconclusive checks are errors, not damage or cleanup grants.
    Locked/offline Linux: 8/8 focused tests passed. Scoped fmt/diff passed.
  - **Vault custody (§§25.5, 28.10):** [explicit maintenance](../../docs/CLI.md#maintain-vault-bindings-without-a-provider)
    on the original local Actor lists redacted bindings, recovers prior
    receipts and admits only removal. With provider files offline, stdio
    replayed an attachment, refused replacement and withdrew the binding.
    The original writer check survived failover; closed-Agent removal
    advanced the revision once. A live Process received two broker replies,
    then EOF after withdrawal and regrant of the same entry. Replaying the
    withdrawal left the new grant intact. No new launch or projection kind.
    Locked/offline Linux: 9 passed; the stdio fixture initially retained
    the old Store through cloned tool routers. With fresh slots per host,
    that test passed on rerun (10/10 total). Scoped fmt/diff passed.
  - **Protected history import (§§18.6, 19.3):** [explicit viewer inheritance](../../docs/CLI.md#import-checkpoint-history-into-an-empty-sandbox)
    checks the full current direct ACL before pinning the empty root and
    again at publication. Adding Submit between checks prevented publication.
    Stdio inherited a group added after capture, retained its independent
    View after source withdrawal, and replayed without the root. A bare
    Project port could not replay the import. No task or Sandbox grant.
    Locked/offline Linux: 7/7 passed, including private task recovery,
    protected history and metadata. Scoped fmt/diff passed.
  - **Structural recovery (§§17.1, 25.4):** Git restore, Sandbox creation,
    derivation, attachment and replacement check the original writer,
    destination and full source limit in the reclaim transaction before
    physical approval. Inspection and authorized cleanup remain distinct.
    Wrong layouts and lowered limits preserved the original hazards;
    writer transfer blocked attachment recovery and replacement continuation
    before opening policy, not exact cleanup of intact candidates.
    Locked/offline Linux: 6/6 passed (Store, Host, stdio and offline CLI).
  - **Named Git Process dispatch and recovery (§25.4):** the registered
    Process can run alone or alongside native peers with the same Git
    fence. The Actor fixture used read-only `docs` under a writable
    binding maximum, wrote only in `code` and refused activation without
    the sibling. A reaped Graph Process with missing proof retained both
    scopes. Incomplete and substituted checkout approvals failed; exact
    Git pins plus independent quiescence allowed settlement without a new
    execution approval. Recorded direct and node releases replayed without
    the driver. The original Turn and next pending Input survived.
    Locked/offline Linux: 5/5 passed (one Actor lifecycle, two Host
    handoff/receipt and two native stdio tests). Scoped fmt/diff passed.
    Fixed builtin fixture only; no general Process policy or CLI launch.
  - **Native Graph Run recovery:** `native-turn-reconcile` checks the
    original constructor, not just which nodes ran. Direct and node claims
    share one transaction-local snapshot of the complete versioned layout.
    A missing release blocks disposition unless exact claim-gated no-start
    holds. No new effect, grant, receipt format or physical proof.
    In `tests/native_source_rpc.rs` the named Git fixture lost the owner
    after two Graph reads, a skipped write and an unresolved direct write.
    The read-only sibling stayed fenced; partial approval and premature
    reconciliation failed. Exact recovery then accounted for three claims
    and one no-start, preserved the Turn and unknown provider outcome,
    replayed without changes and ran only the next pending Input.
    Locked/offline Linux: 9/9 passed (one Actor lifecycle, three native
    stdio/maintenance, three Host Process/restore and two Store barrier
    and effect tests). Scoped rustfmt and diff checks passed.
    Startup and offline Run reconciliation now reuse the checked Graph
    through its node scan; offline recovery reads the outer terminal once.
    Recovery scans distinct original fact and lease keys, not every
    possible coordinate. Only absent keys count as no-start. Each present
    key needs its exact node claim, release and quiescence for disposition.
    Startup, Agent close and history disclosure share indexed direct-key
    and node-range lookups. SQLite showed both seeks instead of scanning
    all source facts. Five Store, two Host and three Actor lifecycle tests,
    strict Store Clippy and format/diff passed locked/offline.
    Direct release and replay share one outcome check:
    independent inspection worked without a worker fact; a conflicting
    fact blocked replay without reinspection. Open intents share one
    interrupted Turn projection and Core's exact call/effect/site/origin
    comparison. Locked/offline: seven Core, six Store (both v54 cutovers),
    two Host and the sparse/mixed Actor lifecycle passed. Strict library
    Clippy and format/diff passed after the Host byte-pair lint fix.
    The linked Git case now reconciles while the Agent is closing. Admission
    stayed held; close succeeded after the owner retired the pending
    successor. A closed Agent refused reconciliation. Locked/offline: two CLI
    `native_source_rpc` and four Store tests passed, including both v54
    cutovers. Strict Store library Clippy, format and diff checks passed.
  - **Configured source transports (§17.1):** stdio Sandbox creation,
    derivation, close, attach, replace, release and checkpoint creation
    and restore carry the bound Project writer into Store admission.
    Capture also rechecks the live epoch through publication. Settled
    requests survive failover under current disclosure. Replaying
    retention cleanup still requires matching approval but skips Git.
    All 12 focused fixtures passed, including writer transfer after Git
    capture and explicit recovery of original custody.
  - **Git recovery preflight (§17.1):** configured capture, restore and
    Sandbox construction refuse a missing local writer before opening
    private policy. Restore and construction cannot publish across a writer
    epoch change. The current writer can still reconcile the original
    unpublished candidate with exact approval. 11 focused tests passed,
    including real Git, stdio, failover and recovery after restart.
  - **Checkpoint retirement (§18.7):** fresh retirement and new tombstone
    acknowledgements require the source writer. Exact replay rechecks
    Manage and the live Project, not the writer. Configured Git cleanup
    checks eligibility before opening approval and rechecks the original
    set and writer before release. Writer transfer invalidated the old
    stdio port even after return. Locked/offline: 9 Store, Host and CLI
    tests passed, including Git recovery and configured maintenance.
  - **Signing Vault (§§17.1, 28.10):** fresh attachments check Store
    ownership, Manage, revision, writer, Project and lifecycle before
    entry lookup and again at publication. A writer transfer away and
    back invalidates the stdio port for changes, not authorized receipt
    replay. Closed-Agent removal remains available. `job-3702-838`:
    5 Store, CLI and Host tests passed, including Git and Process custody.
  - **Sandbox setter preflight (§17.1):** reject impossible offline
    attach, replace and recovery requests before private policy. Keyed
    setter misses check the requested layout and retained leases. Only
    approval supplies an offline anchor and CAS, even on settled replay.
    Shared caller checks reuse the authenticated user in one snapshot.
    Locked/offline: 13 focused tests passed; both Git and stdio cases
    passed again after removing redundant caller and snapshot reads.
  - **Git policy preflight:** after a replay miss, CLI/stdio check the
    destination writer before opening private approval. Restore reuses
    the live checkpoint and history audience checks; derivation checks
    the complete quiescent parent and source leases. An empty parent and
    transferred writer were refused despite a missing approval file.
    Exact published restore and derivation still replayed without the
    writer, file or driver. Archived source refused fresh preflight.
    Locked/offline `job-3702-631`: 12 passed (3 CLI, 1 maintenance
    stdio, 7 Store, 1 Git Host). No additional physical authority.
  - **14 December, lower source limit after restart:** Sandbox creation,
    derivation and attachment publication use the current whole-layout cap.
    Exact restore compares retained evidence under the hard bound; failed
    revalidation returns the live claim to Unknown. Reopening at 2 → 1
    refused a second binding without changing its sibling; the original
    claim published at 2. The same limited owner refused a two-source
    versioned restore before physical inspection and then abandoned it
    under exact approval. Locked/offline `job-3702-338`: 12 Store tests
    and the local Git Host lifecycle passed, plus workspace format and
    scoped diff. No new driver, cleanup authority or containment claim.
  - **14 December, Project withdrawal and exact offline recovery:** share
    the canonical user-backed Project check across Sandbox and Agent
    construction. Capture, grant use and restore recheck the live Project;
    an archived source cannot publish a cross-Project restore after preflight.
    An unavailable Project blocks signing and attachment, redacts stale
    Vault entries and still permits authorized removal. Sandbox get/list
    read authority and bindings in one snapshot.
    Offline recovery no longer catches arbitrary conflicts. Only a matching
    Prepared/Unknown receipt proceeds to inspection; missing, changed and
    rejected requests stop. Applied results still require disclosure.
    Attach/replace reads its semantic revision and anchor before replay.
    Locked/offline `job-3702-268`: 22 Store, 1 Git Host, 3 CLI and 3
    native-source stdio tests passed; one SQLite opt-in deferred. Store
    Clippy passed. The log ended during CLI Clippy; no combined success
    claimed. These results precede the lowered-limit follow-up.
  - **13 December, stdio signing Vault:** the SQLite opener supplies
    the original native root to the selected port. Broker selection
    checks the exact Actor, writer, Store and provider before publication;
    a missing entry left the root unchanged. Success published once and
    both readers resolved the same provider. Restart refused the old
    handle and grant; receipt replay did not regrant. Locked/offline:
    two CLI and two Store tests, durable-only CLI (existing dead-code
    warnings), strict CLI/Store Clippy and scoped format/diff passed.
    No extra credential, Process projection or containment grant.
  - **13 December, production native Graphs:** explicit `batch` plus
    eligible peers uses the original Git approval, source Actor, JobRuntime
    and per-node claim/settlement. The real stdio owner read one named
    repository and wrote another. The parent read and read-only sibling
    write failed without disclosure or mutation. Known filesystem refusals
    now project as failed nodes, not lost execution; `1.fail` actually ran.
    Uncertain mutation or cleanup still requires inspection. Partial
    approval, shell, background and constructor without peers refused.
    Locked/offline Linux: two stdio tests (named, standalone and linked),
    one Actor recovery and five adapter tests; strict CLI/host/adapter
    Clippy and scoped format/diff passed. No Process, extension, background
    or stronger physical containment grant.
  - **2026-12-13, retained Git versions for history-only restore:** CLI/stdio
    approval v2 requires the exact destination Project and required-only
    SourceSet. Captured v1 and independent v2 cannot substitute for each other.
    Recovery and abandonment compare the original request, binding and entire
    baseline before inspecting worktrees. Maintenance stdio restored the retained
    dirty version into a private same-Domain Project, held one Pending task,
    rejected changed access on both interrupted routes, preserved retention on
    cleanup and replayed terminal receipts without the approval. Offline Git
    lifecycle, host Git recovery and Store restore owner also passed (4/4
    locked/offline); strict affected Clippy and scoped format/diff passed.
    No new grant, execution, cross-Domain or containment proof.

      **2026-12-11, empty-baseline restore ordering:** the authenticated host now checks the original Store's history/audience, destination Project and logical baseline before inspecting its private root. Exact Applied replay still precedes preflight; publication rechecks current authority. The stdio fixture returned the Store audience denial even with a missing root. Stdio, Store restore-owner and explicit native empty-baseline task recovery/abandonment tests passed (one each); strict Store/Host/CLI all-target Clippy, touched-file rustfmt and diff checks passed. Workspace rustfmt still reports six unchanged files. No cross-Project admission, new grant or schema change here.
      **2026-12-11, private taskless cross-Project history restore:** `aw rpc --agent-stdio --agent-actor-owner --agent-checkpoint-restore-root ROOT --agent-checkpoint-restore-history CHECKPOINT` restricts fresh restore to that exact source-free checkpoint and an explicit destination matching the controller Project, within the same Store and Domain. The existing root flag alone remains same-Project. The real two-Project stdio fixture verified an empty Sandbox, no queued task, and exact replay with the layout absent. Wrong checkpoint/Project, implicit destination, inherited access, initial task, captured sources and a real foreign Domain were refused. The construction/retention and explicit same-Project task recovery executables passed; strict Host/CLI all-target Clippy, durable/minimal binaries and scoped format/diff passed. Cross-Project task custody and cross-Domain transfer remain open. Physical Process containment was not qualified: no effective capabilities, writable current cgroup subtree control or `bwrap` in this environment.
      **2026-12-11, private cross-Project initial task:** add `--agent-checkpoint-restore-task-sha256 HEX` to the exact history selector to admit only those task bytes, not a taskless request. Offline `checkpoint-restore` requires the controller, explicit Project, original checkpoint/request/task and that independently selected digest. In the two-Project stdio fixture, interrupted publication resumed with the original queue ID and ciphertext ref; Applied replay needed no directory and could not be abandoned. Root alone, taskless selector and a different digest were refused. Moving the destination writer away and back in disposable State fenced the stale receipt; ciphertext remained until exact abandonment. No provider request, new permission, schema or physical containment claim. Empty-baseline fault, maintenance/construction, Store restore-owner and stdio authority fixtures each passed 1/1; strict Store/Host/CLI all-target Clippy, durable/minimal CLI checks (existing warnings), scoped rustfmt/diff passed. Cross-Domain transfer, broader audiences and source-bearing authority remain separate.
      **first SourceDriver leaf/prerequisite landed locally:** `aw-agent-core::source_driver` reuses the
      Phase-2 private staged-registry core; durable `DriverKey` is stable built-in/Extension namespace +
      local ID only, while `DriverSchemaPin` keeps binding/anchor/recovery schema adjacent and independent
      of runtime registry generation. Exact typed handles pin registration revision/type; durable resolve
      uses DriverKey + artifact schema and survives unrelated leaf publication. The leaf is deliberately
      add-only until Store can prove the complete live binding/anchor/unresolved-recovery dependency set;
      no caller-supplied incomplete pin list can authorize replacement/removal. Shared validated vocabulary
      now includes SourceName/access/checkpoint policy, symmetric Capture/Restore Prepared descriptors,
      `NotStarted|Completed(evidence)|Unknown` inspection, typed non-secret recovery fields and immutable
      vs opaque-held-fence ExternalEvidence. Opaque fence handle is not publication authority; later
      constructor must hold the live provider fence through AW commit. Host effective SourceSet limit
      defaults to 128 and may only be lowered; absolute safety ceiling remains 1024. Focused SourceDriver
      **1/1** + repository fmt, full workspace all-target check, strict aw-agent-core Clippy and scoped diff-check are green.
      **v55 binding/restart owner landed locally:** `sandbox_source_bindings_current` retains exact
      named SourceBinding identity, DriverKey + binding_schema, access, checkpoint policy and binding_rev;
      v54 migration seeds empty SourceSets. Trusted fresh Sandbox publication atomically admits the
      complete already-materialized set under the effective host limit, with absolute bounded decoding.
      Owner/direct startup and staged SQLite backup restore resolve every live binding through the
      installed registry; incompatible/missing pins retain their exact rows with durable recovery_required
      diagnostics, and compatible reinstall revalidates without advancing revisions. Snapshot metadata
      omits protected source/locator values. Agent selection and source-bearing close fail closed until
      realization/lifecycle support; no implicit replacement, rebind or external effect.
      Grouped Sandbox owner **2/2** and SourceDriver **1/1** are green. Full workspace all-target
      check, strict affected-crate all-target Clippy, repository fmt and scoped diff-check are green.
      **Git clean/dirty capture and retention landed locally:** concrete `aw-git/source-driver`
      registers builtin/git (binding schema 1, anchor 1–2, recovery 1–3) in the existing leaf;
      the default Git library stays Agent-independent. Shared bounded tree observation and read-only
      Prepared planning bind exact source/checkout/base, Git-normalized tree and index/untracked
      fingerprints. Two independent private indexes seeded from HEAD produce the same dirty tree;
      the deterministic synthetic commit binds the preparation identity and original base parent.
      Final tracked contents/deletions and nonignored untracked regular files are captured; tracked
      symlinks are entries, untracked links are not traversed. Clean initialized gitlinks capture
      exact nested HEAD, uninitialized empty gitlinks retain the indexed OID; dirty nested sources
      fail closed. Clean/dirty capture uses one create-only private retention ref, immutable content
      anchor and exact read-only recovery inspection, including schema-1 compatibility. Missing,
      changed or damaged retention is Unknown; no blind retry, original HEAD/index mutation or
      retention cleanup. Snapshot-local object closure and synthetic identity are verified; ref
      retention and live AW barriers remain the future publication owner's responsibility.
      **Isolated Prepared Git restore landed locally:** recovery schema 3 binds exact retained anchor,
      origin checkout, absent private destination and parent identity. The fresh linked worktree
      remains detached at original base HEAD with its real index based on that commit. Dirty content
      is materialized through a private index; synthetic HEAD is never exposed. Shared tree observation
      verifies captured contents including formerly tracked additions, independent of base index.
      Unchanged gitlinks are empty/uninitialized; new/changed gitlinks and ambiguous directory
      replacements fail closed before materialization. No submodule fetch/initialization. Recovery
      requires exact operation-marked registration and complete matching materialization; absence,
      partial or changed effects are Unknown, no automatic retry or removal. HeldFence is identity
      only; the future Store owner must hold the live local source/destination barrier through commit.
      Real Git suite **32/32**, grouped capture/restore, retention, restart, legacy schema and failure
      boundaries. Workspace all-target check, strict Git feature Clippy, default-feature check,
      repository fmt and scoped diff-check are green on L5.
      **v56 checkpoint storage landed locally:** common validated SourceAnchor/SourceSet, typed
      Git anchor roundtrip (no Store Git dependency), immutable checkpoints and checkpoint_sources
      with live HistoryBase retention, captured layout, version/retention identities and independently
      versioned driver schemas. Retirement preserves replay identity without a live history root.
      The private complete-set publication helper is qualified at the storage boundary only;
      source-bearing production publication remains closed pending Prepared/fences. Trusted Rust
      history-only construction uses the latest settled HistoryBase, current view, and indexed
      stable authenticated request provenance; replay precedes ref resolution and rechecks disclosure,
      no Agent revision mutation. Metadata reads omit protected source identities. Owner/direct
      startup and staged backup restore use the same registry snapshot/compatibility transaction
      for bindings and retained anchors; retired rows awaiting cleanup remain dependencies.
      Missing/incompatible schema keeps exact anchors and marks recovery_required, not materialization
      authority. Grouped checkpoint owner **1/1**, Sandbox owner **2/2**, SourceDriver **1/1**, real
      Git suite **32/32** (typed anchor roundtrip). Strict affected-crate all-target Clippy with
      Git source-driver, full workspace all-target check, repository fmt and scoped diff-check
      are green.
      **v57 construction receipt/source recovery custody landed locally:** existing immutable
      construction audit owner now has one indexed replay lookup across historical task-only and
      current typed receipts. Task-bearing Agent construction uses the shared claim/CAS transition;
      legacy receipts decode their original stable creator without rewriting audit. Named
      PreparedSourceSet uses the common source bound, exact operation/preparation ID, unique names/
      effect identities and driver recovery schema. The indexed prepare identity is reserved once.
      Unresolved capture/restore receipts retain private candidates/descriptors; history-only/
      task-free constructors cannot bypass a consumed effectful request. Security audit metadata
      omits protected descriptors. Startup/staged restore resolve current unresolved dependencies
      from indexed original claims and the same SourceDriver snapshot as bindings/anchors.
      Missing/incompatible definitions leave exact Prepared/Unknown custody; no blind retry,
      external effect or terminal source transition. Grouped construction receipt **1/1**, actual
      task-bearing Agent create/replay **1/1**, checkpoint owner **1/1**, Sandbox owner **2/2**,
      SourceDriver **1/1**, strict affected-crate Clippy, workspace all-target check, fmt and
      scoped diff-check are green. Broader Agent-host **1/2**: unchanged legacy
      subscription fixture refuses at v54 cutover (not claimed green).
      **Store-local source mutation barrier landed:** validated binding/anchor sets share
      DriverKey + SourceRef scopes, deduplicated after the original source-count bound. Existing
      coordination execution leases acquire the whole set atomically for the exclusive owner
      incarnation and preparation identity (no timed renewal); active or hazard conflicts refuse,
      independent sets proceed. Exact live token revalidation and settlement in the publication
      transaction, rollback retains claims, Unknown/abandon/restart preserve hazards. Generic raw
      lease APIs cannot bypass reserved source scopes. Existing fresh Sandbox source metadata
      admission checks the same scopes transactionally. No new lease table, migration or driver
      effect. Source-bearing Agent execution remains closed; cross-Store/external fences and
      full runtime writer/structural mutation participation are not yet implemented.
      Grouped source barrier **1/1**, affected coordination **3/3**, Sandbox **2/2**,
      construction receipt **1/1**, strict Store Clippy, workspace all-target check, fmt and
      scoped diff-check are green.
      **Receipt-bound checkpoint capture preparation landed:** trusted source-bearing planning
      selects the current required or explicit named bindings, resolves exact binding schemas,
      checks current Agent view/open same-Project placement and settled HistoryBase/run hazards.
      Read-only host planning runs outside SQLite with the owner-minted candidate ID. Final
      pre-effect transaction reobserves exact binding/Sandbox revisions, history and access
      generation and commits the complete source barrier and Prepared receipt together. Replay
      precedes planning; missing, partial, incompatible and stale inputs refuse. Additive capture
      boundary retains selected bindings and note in the existing receipt; startup resolves
      binding and recovery dependencies. Live Prepared capture rechecks the exact receipt and
      complete barrier; Unknown settles all scopes as hazards atomically. Source grants/external
      fences remain separately authorized by the trusted host; production source-bearing
      realization/publication stays closed. Empty automatic selection routes to the future
      history-only wrapper. Grouped capture preparation **1/1** (test-only source-bearing fixture),
      checkpoint owner **1/1**, source barrier **1/1**, construction receipt **1/1**, Sandbox
      **2/2**, task-bearing Agent create **1/1**, strict Store Clippy, workspace all-target check,
      fmt and scoped diff-check are green.
      **Exact Prepared capture inspection/recovery landed:** authenticated original receipt lookup,
      current view and compatible driver schema checks; complete same-generation hazard set
      reclamation in one existing coordination transaction, with no new operation or live-token
      theft. Read-only host inspection receives the exact original named bindings/descriptors
      under the barrier; only the complete matching Completed set returns an inspected token.
      Missing, partial, NotStarted/Unknown and mismatched results preserve unresolved custody;
      no blind replay or generic release. Evidence is not authority. Stale original boundary
      can be inspected but fails publication revalidation. Grouped capture owner **2/2** covers
      real disk restart and fixture effects (source-bearing association test-only).
      Source barrier **1/1**, construction receipt **1/1**, checkpoint owner **1/1**,
      coordination **1/1**, strict Store Clippy, workspace all-target check, fmt and
      scoped diff-check are green.
      **Evidence-fenced checkpoint publication landed:** generic core SourcePublicationProof
      distinguishes immutable/non-revocable evidence from a live provider-owned fence guard.
      Trusted verifier revalidates exact descriptors/results/fingerprints/current authority;
      saved HeldFence handles cannot substitute for guards. Shared private construction receipt
      publication owns the complete matching proof set through commit/rollback and checks
      the exact unresolved receipt/preparation barrier. Checkpoint owner rechecks current
      Store authority/history/binding boundary in the final transaction; all anchors, local
      provenance, Applied receipt and lease settlement commit together. Failure preserves
      Unknown custody; replay uses original fingerprint and current disclosure without effects.
      No new registry or migration; reviewed concrete external fences and runtime realization
      remain separate. Grouped capture-owner **2/2** includes final authority revocation,
      live guard lifetime, saved handle refusal, atomic rollback and exact replay. Checkpoint
      owner, receipt, barrier, task-bearing Agent create and SourceDriver **1/1 each**;
      strict Core/Store Clippy, workspace all-target check, fmt and scoped diff-check green.
      **Receipt-bound restore preparation/inspection landed:** exact live checkpoint HistoryBase,
      retained named SourceSet and current Derive/Share/HistoryGrant checks use the existing
      history owner, current destination Project writer and fresh Agent/root/branch/Sandbox IDs.
      Receipt references retained checkpoint anchors, pins exact source set/layout and original
      literal request, preserves captured layout and complete restore descriptors; startup
      resolves anchor/recovery schemas. Capture/restore share claim, exact receipt/barrier check,
      Unknown settlement and existing hazard recovery. Planning is read-only; restart inspection
      never replans/reexecutes. Complete matching bindings/evidence only; retired checkpoint
      blocks publication. Grouped restore **1/1**, including source history advance, rollback
      of the ordinary exact-history constructor, private candidate identity, partial effects
      and restart. History owner **4/4**, capture owner **2/2**, checkpoint, receipt, barrier
      and task-bearing Agent create **1/1 each**; strict Store Clippy, workspace all-target
      check, fmt and scoped diff-check green. Source-bearing Agent realization/publication
      remains closed; no migration.
      **Atomic source-bearing restore publication landed:** existing Sandbox owner publishes
      fresh candidate bindings; constructor-owned FreshSandbox selection enters the ordinary
      resource/Agent/exact-history constructor without an intermediate auto Sandbox. Complete
      live driver proof set, current retained history/destination/writer/registry checks,
      fresh layout, new Agent/Sandbox/HistoryGrant, commit-log provenance, Applied receipt and
      complete lease settlement share one commit. Rollback preserves unresolved custody.
      Original fingerprint replay survives checkpoint retirement. Restored Agents are readable
      but held; direct Session activation/model-context admission, Actor/queue admission and
      reopening refuse pending actual source-aware execution authority. Startup accepts only
      held quiescent exact-layout associations; missing drivers degrade metadata. No copied
      grants/secrets/live state or new visibility owner. Grouped restore **1/1** includes actual
      publication/rollback/restart; capture **2/2**, checkpoint **1/1**, Sandbox **2/2**,
      History **4/4**, receipt/barrier/task-bearing create **1/1 each**, Actor admission **2/2**,
      Session view **6/6**, strict Store Clippy, workspace all-target check, fmt/diff-check green.
      **V58 independent SandboxGrant evidence landed:** one row per exact Agent/Sandbox,
      no implicit grants; trusted exact actor/stable user + host policy/authority identity,
      current Agent access-generation dependency, bounded exact source binding pins.
      Project writer-authorized CAS issue/revoke with retained revisions and no Agent/Sandbox
      revision fanout. Issuance refuses stale host subject or binding; current read-only
      preflight checks actor/access/host identity and binding compatibility, intersects
      binding/grant/current host/tool source ceilings, denies omitted names. Direct exact
      actor ceiling; no group-wide expansion or new physical policy owner. Runtime
      source-bearing execution remains held; observation is not an effect capability.
      Grouped grant **1/1** covers v57 migration, same-Sandbox independent authority, ACL
      broadening, narrowing, stale source/authority rejection, revoke/reissue/restart.
      Sandbox **2/2**, checkpoint/capture/restore **4/4**, receipt/barrier/SourceDriver
      **1/1 each**, strict Core/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Typed SandboxDriver and fenced host effect handoff landed:** native typed leaf
      reuses StagedRegistry and NativeDefinition with SourceDriver, registry-bound handles,
      add-only dependency policy. Trusted live policy/tool guard, exact requested source
      modes and Store/writer/layout observation precede inert driver preparation outside
      SQLite. One-shot start rechecks the boundary and claims the whole read/write source
      set before handing off to the original effect owner. Guard survives start, not
      Process lifetime. Caller owns durable intent/identity; no separate execution ledger.
      Factual settlement releases claims and advances Sandbox rev once for settled write
      capability; NotStarted is neutral and Unknown preserves hazards. No runtime dispatch
      promotion, concrete containment claim or Agent rev fanout. Grouped effect **1/1**
      with real fixture file effects, revocation race, full barrier, guard and restart.
      Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, receipt/barrier/SourceDriver
      **1/1 each**, strict Core/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Original Process host composition landed:** SQLite-only aw-host source-effects
      consumes the prepared driver command through the shared PipeProcess/aw-process
      path. ProcessToolAuthority reuses the existing exact authenticated tool binding
      and synchronous publication fence for the Store claim; revocation after admission
      uses original cancellation/watch semantics. Typed launch pins and source-policy
      guard transfer into the actual spawn lane, including dropped awaiters. No second
      Process or policy owner; ordinary PipeSpec/driver launches share output setup.
      Definite no-spawn vs uncertain setup preserved without invented ProcessTerminal.
      Original effect owner records actual facts before settlement; known terminal plus
      driver-confirmed source quiescence required for release, otherwise Unknown.
      Grouped real host Process **1/1** covers revocation, pre-cancel/OS refusal, actual
      mutation and terminal, lease release/revision, unknown restart. Fixed fixture
      command is not arbitrary shell containment; frozen physical plan untouched.
      Host **14/14**, PipeProcess **27/27**, Sandbox **4/4**, strict Host/Adapter/Store
      Clippy, workspace all-target check, minimal check/no SQLite dependency, fmt/diff-check
      green (minimal retains two existing CLI dead-code warnings).
      **Direct journal-linked source custody landed:** exact active original ToolStarted
      (Turn/call/source/effect/site/actor/writer epoch) identifies one source effect.
      ProcessToolAuthority supplies the live binding; tool origins cannot use the generic
      Host ID namespace. One immutable local commit-log custody fact plus existing
      source barrier commit before launch; exact named modes and versioned-binding digest,
      no duplicated ToolRecord or Process lifecycle. Original intent cannot relaunch.
      Matching ToolFinished and factual quiescence/no-start are required for release;
      release fact references original terminal and commits with barrier/rev settlement.
      Missing terminal/uncertainty preserves hazards. Terminal-linked recovery reclaims
      exact set under current disclosure/Project writer and compatible drivers, not a
      new grant/effect; released replay performs no inspection/write. Existing host
      regression uses real TurnJournal and real Process, including duplicate start,
      missing terminal, unproven quiescence, restart and idempotent release.
      Host **14/14**, Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt
      **1/1 each**, strict Host/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Pinned native filesystem route landed:** shared original canonical request/engine/
      limits/output over existing platform CapabilitySet. One exact independently resolved
      source directory and tool-root identity, effective read/write capability, no ambient
      or legacy fallback, no multi-source/Graph/Process admission. Original host router
      and ToolResult hook, exact bound Agent/Turn/ToolCall including actual arguments,
      current ToolBinding + Actor Envelope commit; shared SourceToolAuthority for native
      and Process. Weak registration-side authority prevents router/registry ownership
      cycle; explicit install refuses mismatched owner or occupied slot. Pinned capability
      and host guard follow blocking worker. Positive quiescence is durably recorded
      before original ToolFinished with complete claims retained; post-receipt hook or
      restart uses the same release transaction, no pending completion map/duplicate
      receipt. Unknown stays fenced. Grouped native regression uses real pinned read/
      write, symlink escape refusal, changed arguments, post-journal hook and missed-hook
      restart. Actual Actor Service installation/materialization authority still pending.
      Host **15/15**, native adapter **99/99**, router **3/3**, tool authority **6/6**,
      Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**;
      strict Core/Host/Adapter/Store Clippy, workspace all-target, minimal/no SQLite,
      fmt/diff-check green (minimal retains two existing CLI dead-code warnings).
      **Concrete Git native resolver + root-free host builder landed:** actual Store
      registered typed Git driver verifies independently approved checkout path/physical
      identity and original source/materialization stamps before realizing native capability.
      Existing Repository pins survive until the narrowed capability pins the same root.
      Git admin/common/pointer exclusions use platform CapabilitySet; host live policy
      and private-artifact registry remain independent. Resolver runs on blocking worker;
      final effect admission revalidates original Store boundary. SourceFilesystemRoute
      configure uses the original registration/policy/parallelism/router/hook owners,
      explicit canonical native-only selection, exact authority/limits, no ambient root
      open or fallback, no shell/Jobs/control/remove. Optional Git source-effects feature.
      Existing grouped native regression uses real Git when enabled; original restore
      regression qualifies exact restored materialization and wrong root/identity/admin
      mapping refusal. Held production admission stays closed. Git **32/32**, Host
      **15/15** with Git and **15/15** without, native adapter **99/99**, router **3/3**,
      Sandbox/checkpoint **4/4 each**; strict Git/Host/Adapter/Store Clippy, workspace
      all-target, minimal/no Git or SQLite dependencies, fmt/diff-check green.
      **Live native approval and Actor host selection landed:** independent exact
      directory/source/Agent/actor/Store approval with retained physical pin, real policy
      digest and existing CAS grant publication. Live revocation waits for original
      guards and permanently withdraws the approval; persisted grant alone insufficient.
      GitNativeSourceHost composes the existing driver handles, live approval, root-free
      builder and fresh per-build router. HostAgentActivation selects it explicitly and
      checks the original Store gate before any ambient tool-root realization. No native
      Job/control/wake grant or production source-bearing admission opened. Grouped
      native regression covers separate publication, exact owner/backing binding,
      tool selection and withdrawal in both feature variants; source-free task activation
      remains green. Revalidated interrupted work without touching concurrent journals:
      Host **15/15** with Git and **15/15** without, Sandbox/checkpoint **4/4 each**,
      router **3/3**, task-bearing activation **1/1**. Strict Host/Store/Adapter
      Clippy, workspace all-target, durable-only/minimal and minimal dependency
      exclusion, fmt/diff-check green (two existing minimal CLI warnings).
      **Quiescent metadata-only source binding mutation landed:** trusted host
      sandbox_sources_set uses original Project writer + Sandbox rev CAS, compatible
      incoming driver, bounded selection, and complete old/incoming source scopes free
      of active/Unknown claims in the same transaction. Shared legacy run/hazard
      quiescence check with capture includes all backing Sessions of sharing Agents.
      First attach only unused isolated known layout; existing source-bearing Agents
      held; final removal blocked pending safe source-free layout. Caller verifies
      complete physical layout and independent source authority; no external effect
      or new durable receipt for metadata-only changes. Changed binding uses next
      Sandbox rev, never reuse name generations; unaffected binding and Agent revs
      unchanged, idempotent no-op, local source-change provenance. Grouped grant
      regression now uses real mutation, including remove/reinsert identical source,
      complete-set barriers, stale grant/CAS and restart. Sandbox **4/4**,
      checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**, real Host
      source effects **2/2**; strict Store Clippy, workspace all-target, fmt/diff-check green.
      **Checkpoint retirement and retention reconciliation landed:** bounded live
      list (current View, exact immutable cursor), current Manage idempotent retirement
      retains tombstone/replay identity, no Agent rev fanout; unresolved restore
      pins history/anchors and blocks retirement. Trusted cleanup uses retired anchor
      rows as original intent and existing complete source claims; no second ledger.
      Current Manage, independently authorized external cleanup/fences, compatible
      schemas and no shared live retention. Inspect outside SQLite; exact Unknown
      hazards recover with original set even under lowered limit; final complete
      row deletion + claim settlement atomic, replay no inspection. Actual Git ref
      release verifies repository identity and exact private ref, no-deref expected
      OID CAS + absence verification; changed/symbolic refs fail closed, no worktree/
      object/HEAD/index deletion. Existing grouped checkpoint/restore and Git
      regressions exercise retirement, shared/unknown custody, restart and CAS release.
      Trusted driver/Store seam only; automated production cleanup and RPC pending.
      Git **32/32**, checkpoint/capture/restore **4/4**, Sandbox **4/4**, barrier/
      receipt **1/1 each**; strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Source-bearing Sandbox logical close landed:** original Project writer and
      exclusive Store owner; all bound Agents closed, no live exact-path sharing
      Agent, legacy layout quiescence and whole retained-source set unleased. Missing
      driver or lowered admission limit cannot prevent metadata retirement; original
      binding/dependency rows remain, closed compatibility revalidated on restart.
      Exact known closed retained cwd/tool-root paths fenced across Store constructors,
      automatic/explicit selection, legacy execution and binding mutation (physical
      alias/ancestor/cross-Store authority remains host-owned). No ambient reuse,
      physical deletion or new lifecycle owner. Existing restore regression exercises
      close/refusal, Unknown recovery, missing driver, retained files/pins and restart.
      Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**,
      real Host source effects **2/2**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Closed-Sandbox retained-layout release landed:** trusted reconciliation of
      exact original versioned bindings and closed layout; shared existing close/run/
      hazard checks, compatible driver, open shared-materialization/known layout/child
      dependencies and complete source barrier. Checkpoint and Sandbox cleanup reuse
      one claim-or-recover helper; retained rows are intent, no new ledger. Caller proves
      exact physical release and whole layout safe, retaining returned external guard
      through commit. Unknown retains complete bindings/claims; successful atomic
      release removes bindings, advances Sandbox rev once and records provenance.
      Historical source Session remains fenced by immutable release fact; fresh clean
      baseline may reuse released layout. Existing grouped restore regression covers
      open dependency, partial cleanup, restart, lowered limit and idempotency.
      Trusted seam only; actual managed Git worktree cleanup and production physical
      authority remain pending. Sandbox **4/4**, checkpoint/capture/restore **4/4**,
      barrier/receipt **1/1 each**, real Host source effects **2/2**; strict Store
      Clippy, workspace all-target, fmt/diff-check green.
      **Managed Git restore-materialization release landed:** original Prepared
      descriptor + exact published binding, existing parent/source/checkout identity,
      detached base/operation lock, exact original tree/index verification. Unchanged
      clean/captured-dirty release via exact Git worktree removal under independent
      physical fences; later edits, extra files, changed identity/marker/index, missing
      content or relocated registration fail closed. No broad prune or shared backing
      deletion. Require absent target/registration/operation marker, including restart.
      Checkpoint ref may already be retired. Original Applied restore preparation
      resolves through existing indexed claim/current receipt and exact candidate/
      bound Agent/result identity; compatible recovery schema, retained closed Sandbox
      and trusted Project/source authority. No new durable ledger. Existing Git/Store
      grouped regressions cover actual cleanup, changed/foreign worktrees, absent
      replay and exact provenance after retired anchor cleanup/restart. Git **32/32**,
      checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**;
      strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Metadata-only fresh baseline restore landed:** explicit None/empty Auto
      capture shares immutable checkpoint owner; empty Auto verifies no required
      bindings and keeps Auto replay identity/coverage, latest committed history.
      Restore exact history through ordinary fresh Agent/Sandbox constructor, same
      candidate checks and literal replay as captured-source restore. Independently
      authorized fresh current baseline may contain already-materialized sources
      (only ephemeral for empty Auto); no captured-source fallback. Complete incoming
      scopes unleased, source-bearing admission held, known exact open/retained
      execution paths excluded across Store. One atomic Applied receipt without
      fictitious Prepared or empty descriptors, no new ledger/schema. Existing grouped
      regressions cover latest history, required-source refusal, authority, current
      baseline, original replay after retirement/restart. Effectful baseline materialization
      and production policy remain with their Prepared/host owners.
      Checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**,
      real Host source effects **2/2**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Unpublished capture/restore candidate reconciliation landed:** original
      Prepared live abandon or exact restart hazard recovery; current inspection and
      independent cleanup authority, indexed initial/current receipt and unpublished
      candidate checks, complete source set. Trusted proof of release/absence with
      external guard held through atomic Rejected + barrier settlement. Unknown
      retains original custody; Rejected replay never inspects/replans; Applied
      cannot abandon. Reuse candidate absence and recovery primitives; no new ledger.
      Git releases exact prepared capture retention using original descriptor and
      conditional ref deletion; exact completed or untouched registered restore
      candidates use existing verified removal. Foreign/modified/partial content,
      changed refs and uncertain scratch/registration remain fenced. Existing
      grouped regressions qualify partial cleanup/restart, lowered limits, replay
      and real Git release. Production reconciliation/physical authority and
      arbitrary partial/scratch cleanup remain pending. Git **32/32**,
      checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**;
      strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Shared custom initial history ACL landed:** ordinary history-derived
      agent.create and both restore paths use existing AgentCreateAccessGrant,
      destination principal resolution, current manifest disclosure and initial ACL
      owner. One complete HistoryGrant + initial ACL, no sequential expansions or
      source authority. AgentHistoryForkAccess Custom (Clone, existing unit encoding
      unchanged); literal receipt semantics; current preflight and final revalidation.
      Grouped history/restore tests exercise actual custom viewer history, invalid
      audiences before planning, one grant and no source grant. Unchanged broad
      agent_host state-shell test hits retired legacy Job Event admission; original
      task-bearing creation passes. Initial task integration remains separate.
      Final focused checkpoint **4/4**, history **4/4**, task creation **1/1**,
      Sandbox **4/4**, receipt **1/1**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Captured-source restore initial task landed:** shared InitialTask mints
      original candidate queue identity, encrypted custody and trusted site, used
      by ordinary Agent create and restore. Optional task digest in request
      fingerprint, old taskless serialization unchanged. Prepared receipt + complete
      source barrier before task write, verify custody before final commit, one
      ordinary Pending input atomic with fresh Agent/Sandbox/history/ACL/Applied.
      Held source admission remains; abandon releases private task only after
      complete source cleanup, Unknown/replay preserve original custody. No new
      queue owner or ledger. Existing grouped restore covers restart, rollback
      after queue insertion, exact pending input, replay and abandonment.
      Baseline task explicitly unsupported until task-only Prepared recovery.
      Checkpoint **4/4**, task creation **1/1**, receipt **1/1**, Sandbox **4/4**,
      encrypted queue restart **1/1**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Task-only baseline restore landed:** None/empty Auto with optional initial
      task through original InitialTask/Prepared/queue owners; trusted site, exact
      original layout and canonical baseline digest, no source lease. Existing
      exclusive Store connection serializes bounded local vault write + recovery
      + publication; shared custody methods on original vault, no connection reentry
      or external callbacks. Missing master refuses regeneration; unresolved task
      receipts retain checkpoint history. Resume verifies original ciphertext and
      current exact baseline authority, never rewrites missing input or materializes.
      Abandon deletes only private task, Rejected replay inert, Applied protected.
      Atomic Agent/Sandbox/history/ACL/Pending/Applied, ordinary source-free
      admission or held source-bearing admission. Grouped restore covers failure,
      restart, retained history, exact selection, abandonment and replay.
      Checkpoint **4/4**, receipt **1/1**, task create **1/1**, Sandbox **4/4**,
      SecretStore **6/6**, queue restart/missing master **2/2**; strict Store Clippy,
      workspace all-target, fmt/diff-check green.
      **Fenced Git checkpoint restore host consumer landed:** registered driver +
      original Store Prepared/recovery/publication/cleanup owners, no extra ledger.
      Replay before layout/approval; exact whole-set live independent host fence
      covers repository administration, retention, source disclosure and fresh
      destination isolation. Approved canonical checkout/parent identities and
      original descriptor/anchor/target checked before effects or inspection.
      Restore only after Prepared; resume inspects without executing/replanning;
      publish revalidates under the actual live guard through Applied; abandon
      releases only original unpublished candidates through Rejected. Two real
      dirty Git sources, incomplete approval, failed commit, restart, wrong
      destination refusal, original recovery, replay, abandonment and unchanged
      source HEAD/index in one grouped Host regression. Host **16/16**,
      Git **32/32**, checkpoint owner **4/4**; strict affected all-target/all-feature
      Clippy, workspace all-target/all-feature check, scoped fmt/diff green.
      Trusted captured-Git composition
      only: actual production physical/provider approval provisioning, mixed
      drivers, effectful baseline, partial/scratch cleanup and RPC remain open;
      source-bearing execution stays held, schema v58 unchanged.
      **Managed closed-Sandbox Git retirement consumer landed:** reuse original
      retained bindings, Applied descriptors, source barrier, independent live
      whole-layout fence and Store settlement; exact approved origin/target
      verification shared with restore. Require unchanged initial binding
      generations and complete disjoint locations. One checkout root or a
      private parent containing only direct managed checkout children; cwd must
      be contained. Refuse foreign entries, verify exact releases and absent/empty
      whole root; never delete extra files or shared backing. Partial release
      retains whole-set custody across restart/lowered source limit. Released
      replay performs no authority/driver call. Extended real grouped Host
      regression covers checkpoint-retention release, ordinary close, wrong
      locations, foreign files, later work and partial cleanup/recovery.
      Host **16/16**, Git **32/32**, strict affected Clippy, workspace all-target/
      all-feature check and scoped fmt/diff passed. Other layouts, changed bindings, mixed drivers and production physical/
      provider authority provisioning remain separate. Schema v58 unchanged.
      **Effectful versioned baseline restore landed:** original Prepared restore
      constructor and source barrier cover independently selected retained destination
      versions without altering the checkpoint SourceSet or coverage. None permits
      required/ephemeral sources; empty Auto only ephemeral; captured sources cannot
      be replaced. Receipt owns exact baseline selection; startup compatibility,
      recovery, encrypted initial task, fenced publication and abandonment reuse
      existing owners. Git host shares replay-first restore flow. Extended grouped
      regression covers real dirty Git baseline, forbidden substitution/Auto,
      failed commit, history retention, missing-driver restart, exact resume/replay,
      and task-free ephemeral Auto abandonment. Host **16/16**, checkpoint
      **4/4**, construction receipt **1/1**, strict affected Clippy, workspace
      all-target/all-feature check and scoped fmt/diff passed. No schema or second ledger. Selection/retention authority is independently supplied; new snapshot creation
      and unversioned baseline effects are still pending.
      **Fenced Git capture and retired retention host consumer landed:** registered
      driver, exact whole-set approved checkout identities, shared canonical
      checkout pin/descriptor checks, replay-first read-only planning, durable
      Prepared before capture, inspect-only resume and exact abandon. Real
      independent GitSourceFence held through capture publication and retired
      retention settlement; content OID alone is not authority. Retired refs
      are conditionally released, including proven absence on recovery; no
      backing GC or new ledger. Grouped Host lifecycle uses the actual host,
      covers incomplete approval, failed capture commit/restart, wrong location,
      exact recovery/replay, separate abandon and failed retirement commit with
      already-absent refs. Host **16/16**, Git **32/32**, strict affected Clippy,
      workspace all-target/all-feature check and scoped fmt/diff passed. No schema
      change, source admission remains held.
      **v59 Vault references + actual broker consumer landed:** final staged typed
      VaultProvider leaf, named Agent grants, exact provider projection/entry/scope,
      actor stable identity/access generation and original Store scope. Manage plus
      independent live provider attach authority and Agent CAS; one rev advance,
      idempotent no-op and null cleanup even closed. Bounded redacted metadata,
      no raw secret/target/key locator, no ACL/history/Sandbox inheritance. Concrete
      registered SigningVaultProvider uses existing encrypted SecretStore under its
      provider-owned root. Real live provider guard and Store writer transaction
      fence bounded domain-separated HMAC; no secret-read/model/Process route.
      Rotation/revoke/restart cannot silently reactivate old grant or fanout Agent
      writes. Grouped real migration/broker regression covers independent attach,
      actor/generation/rotation/restart, non-inheritance and held/closed boundaries.
      Final focused Vault **1/1**, checkpoint **4/4**, construction **1/1**,
      Sandbox **4/4**, Host **16/16**, strict affected all-target/all-feature
      Clippy, workspace check and scoped fmt/diff passed. Broad Store lib **235/244** before
      four obsolete v58 assertion corrections (all four passed on rerun); five
      unchanged legacy Event/ACL/remote fixtures still fail, not claimed green.
      See CURRENT_HANDOFF for exact failures and limits; no unrelated repair.
      **Fenced Process Vault proof projection landed:** opt-in Agent-neutral one-shot
      SpawnControl fence at the original OS spawn/attachment, final cancellation and
      deadline check, exact factual no-spawn/uncertainty and driver pins retained.
      Original source claim/ToolStarted, complete lease pin, Sandbox/tool/writer
      authority and current VaultGrant revalidated under actual provider and Store
      fences. Concrete SigningVaultProvider Env projection uses fixed
      AW_VAULT_SIGNING_PROOF, domain-separated exact-effect proof only; no key,
      arbitrary targets, reserved-name overwrites, alternate Process or ledger.
      Real grouped source Process regression covers stale rotation, collision,
      successful proof-bearing child and original settlement. Shared Process
      regression covers cancellation inside fence. Process **7/7**, adapter
      Process **27/27**, Vault **1/1**, Sandbox **4/4**, Host **16/16**, strict
      affected Clippy, workspace all-target/all-feature check and scoped fmt/diff
      passed. No schema or held-admission change; relying-service freshness,
      Windows runtime and production containment remain separate.
      **Interrupted source custody recovery landed:** one original release owner
      accepts exact settled Interrupted Turn when ToolFinished is missing; numeric
      ToolFinished release encoding remains compatible. No synthesized terminal,
      inferred physical result or Run-hazard acknowledgement. Independent positive
      quiescence/no-start proof still required; Unknown retains claims. Exclusive
      Store reopen permits only held unresolved Runs with original source custody
      for their exact Agent/Sandbox/scope; direct/staged paths remain quiescent-only.
      Grouped real Process regression covers missing terminal, original owner reopen,
      missing driver, Unknown, release and degraded-reopen replay with unchanged
      journal/history/hazard. Sandbox **4/4**, checkpoint **4/4**, source barrier
      **1/1**, Host **16/16**, strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. No schema or held-admission change.
      **Queued source work (§18):** native and finite Process workers take
      inert preparation and claim on entry. A stopped Tokio runtime discarded
      the task without claiming its Tool intent. Detached live workers still
      recorded their original proof; no new release for armed Processes.
      Locked/offline Linux: three Host, six Store and four CLI tests passed,
      including Git restore, Graph peers and Process restart. Strict Host
      and Store Clippy and format/diff passed.
      **Worker-owned native quiescence landed:** existing non-cloneable source
      barrier owns one cheap Store reference, lease uses the same owner, and
      Prepared admission can transfer the actual capability/authority/lease to
      its worker. Native blocking executor commits quiescence or Unknown before
      releasing live authority/returning, even if async awaiter disappeared.
      No new ledger, lease owner or schema. Existing grouped native regression
      pauses real staged write, drops awaiter, checks active exclusion/withdrawal,
      completes worker, reopens original interrupted Run and reuses recorded proof
      without inspection. Normal missed-hook recovery and Git exclusions preserved.
      Source barrier **1/1**, construction **1/1**, checkpoint **4/4**, Sandbox
      **4/4**, Host **16/16**, strict affected Clippy, workspace check and scoped
      fmt/diff passed. Actual process loss/failed proof commit remain unresolved; no arbitrary
      Process containment, artifact GC or whole-Run hazard acknowledgement.
      **Worker-owned finite Process quiescence landed:** ordinary source launch
      shares the Vault final exact-intent/grant/lease/tool authority fence, so
      revoke/regrant after admission cannot follow the queued launch. Original
      launch boundary + lease transfer by value to one finite PipeProcess owner;
      dropped result awaiter cancels only that execution, not the parent Turn.
      Wait/stop/reap and driver-proven physical settlement continue independently.
      Factual receipt and deferred proof result remain distinct; refusal/panic
      preserves Unknown, no synthesized ToolFinished. Existing grouped regression
      covers post-claim revocation, definite no-start, factual terminal with proof
      refusal, dropped live Process awaiter and original interrupted Turn recovery
      from worker-recorded proof. Sandbox **4/4**, Vault **1/1**, Host **16/16**,
      strict affected Clippy, workspace check and scoped fmt/diff passed.
      No new persistence, Process owner or admission.
      Production containment and interactive/Vault automatic settlement remain open.
      **Marked Git private-index scratch reconciliation landed:** original Prepared
      operation, shared capture/restore private-index primitive, synced bounded
      sibling ownership marker before index writes; exact protected parent/directory
      identity. Successful execution requires explicit known cleanup. Failed subprocess
      preserves scratch for original abandonment; no recursive Drop deletion. Read-only
      inspection/revalidation require absence. Authorized recovery removes only known
      regular index/lock files and exact directory before marker retirement. Same-mode
      replacement, unexpected entries, unmarked/malformed evidence or surviving writers
      remain unresolved. Grouped real Git tests inject failure after index write and
      checkout, preserve original checkout/index and settle exact scratch. No schema,
      descriptor or dependency change. Final Git repository **32/32**, Git library/doc
      tests, Host **16/16**, strict affected Clippy, workspace check and scoped fmt/diff
      passed. Independent physical namespace authority required; legacy/pre-marker
      gaps and partial checkout cleanup still open at that checkpoint.
      **Exact-subset unpublished restore abandonment landed:** shared bounded physical
      tree verification, exact base index/registration, absent unresolved index lock;
      expected directories/leaves only, empty unchanged gitlinks, no followed links or
      ignored/empty foreign content. Missing leaves allowed only for original unpublished
      private candidate cleanup; raw partial blob equality, complete Git normalization
      preserved. Published retirement/publication still require full tree. Original
      scratch and worktree release owners reused. Real grouped regression exercises
      partial Git checkout, changed/foreign refusal, exact abandonment/replay, and
      published missing-leaf refusal. Final Git repository **32/32**, Git library/doc
      tests, Host **16/16**, strict affected Clippy, workspace check and scoped fmt/diff
      passed. No new descriptor, schema or dependency. Host namespace protection
      remains required; ambiguous/truncated partial content and uncertain registration
      remain Unknown.
      **Verified metadata-only final detach landed:** existing source mutation owner
      accepts final-null only with exact sole binding, unused isolated Sandbox, CAS,
      Project writer, complete old source exclusion and legacy quiescence. Live verifier
      guard spans original transaction; no extra receipt. Concrete registered Git host
      verifies independently approved canonical private empty unchanged cwd/root,
      disjoint from the exact old checkout and administration/backing by path/identity.
      No physical deletion, layout change, Agent rebind or admission. Normal unverified
      final-null still refuses; current-rev empty no-op skips verification, reattachment
      gets fresh binding revision. Grouped real Store/Host tests cover existing Agent,
      shared layout, active claim, stale rev, wrong pin, nonempty root and exact detach/
      reattach preserving original Git state. Sandbox **4/4**, Git repository **32/32**,
      Git library/doc tests, Host **16/16**, strict affected Clippy, workspace check
      and scoped fmt/diff passed. Physical alias/writer/mount exclusion is
      independently host-owned; effectful final removal still pending. Frozen lower
      mount convergence remains untouched.
      **Named multi-source native realization landed:** one live approval/guard and
      canonical bounded root set with per-root artifact owner, original whole-root
      single-source encoding retained. Disjoint direct named children, no parent
      capability; exact physical pins and current source grants checked by original
      driver/route. Git resolver verifies each checkout and excludes administration
      across the selected roots. Reads narrow to RO; mutation requires writable
      source and preserves RO ceilings. Original journal effect claims every exposed
      root. Grouped native regression covers mixed RO/RW, unapproved sibling/parent,
      Git exclusions, per-root barriers, worker ownership and interrupted recovery;
      non-Git native variant exercises same primitives. Unreleased host API unified
      around the set. Final non-Git native **1/1**, Host **16/16**, strict Host
      Clippy for both feature variants, workspace check and scoped fmt/diff passed.
      No schema/new executor/admission or lower mount changes. General Process
      containment and independent host provisioning still pending.
      **Durable native artifact custody/recovery landed:** same adapter FileStore and
      cache, persistent source-owner discriminator prevents ambient cleanup of that
      namespace on reopen. Explicit durable provisioning/recovery-only open, no
      source-file cleanup during opening or silent volatile fallback. Native worker
      keeps unresolved writable artifact custody Unknown even with factual successful
      ToolOutput. Existing Git native resolver composes original journal recovery,
      exact registered driver/intent/set, independent permanent quiescence and original
      durable namespace authority, shared physical pin/admin exclusions and existing
      exact artifact reconciler. No new operation ledger, Run acknowledgement or
      execution admission. Missing namespace/RO records/protected administration
      refuse; writable records must retire before release. Adapter real durable
      reopen plus grouped native fixture simulate private Stage loss under original
      claim, preserve successful terminal/unowned files, recover/replay and retain
      detached-worker tests using actual native mutation lock. Host must independently
      establish exact original state and physical exclusion; not automatic recovery
      or authority from empty registry. Unsupported private-file platforms deny.
      Artifact owner **8/8**, non-Git native **1/1**, Host **16/16**, strict affected
      Clippy (including Host source-effects-only), workspace and scoped fmt/diff
      passed. Adapter broad **254/255**; unchanged `skipped_node_read_does_not_wait_for_sibling`
      acknowledgement assertion fails isolated rerun too; parent not rerun, no
      full adapter green or proven pre-existing failure claim at that checkpoint.
      **Exact Store-backed native approval provisioning landed:** trusted read of
      exact named bindings from original owner, Project writer + actor Submit + open
      canonical Agent/Sandbox + rev + registered schemas; independent host must
      authorize metadata and exact physical location/revision/modes. Git resolver
      checks whole selection before durable artifact provisioning, pins through live
      approval creation, verifies actual roots and exact current Store observation.
      Existing grant publication CAS remains separate and revalidates the actual
      source/actor pins. No raw public metadata, implicit grant, new persistence or
      admission. Original generic approval spec reused; no separate policy registry.
      Existing Store/Host regressions cover wrong manager, stale/duplicate selection,
      wrong physical pin, no state on refusal, actual two-source grant and recovery.
      Previous Job ACK failure was an obsolete suffix assertion; corrected to verify
      ACK and canonical provenance together, with no runtime change. Final adapter
      **255/255**, Sandbox **4/4**, non-Git native **1/1**, Host **16/16**, strict
      affected Clippy (both Host feature variants), workspace check and scoped
      fmt/diff passed. Earlier Store-wide legacy failures not rerun.
      **Shared finite Vault Process settlement landed:** ordinary/Vault interactive
      start and finite run share one statically selected private spawn projection
      and the existing finite worker. `run_source_process_with_vault` retains
      original lease through wait/stop/reap and physical proof even on awaiter loss;
      factual result remains separate from deferred quiescence. Grouped real
      Process regression exercises stale Vault/collision no-spawn, interactive
      proof success, actual finite proof-bearing child, provider withdrawal,
      dropped awaiter/local cancellation and original interrupted recovery.
      No extra Process/Job/receipt owner, dependency or schema. Independent
      quiescence/containment required, no retroactive proof erasure. Interactive
      settlement remains explicit. Standalone effectful Sandbox construction
      needs Project-owned receipt scope, not synthetic Agent audit origin.
      Final Host **16/16**, strict Host Clippy (both feature variants), workspace
      check and scoped fmt/diff passed. Unchanged Store/adapter suites not repeated.
      **Standalone Project-scoped versioned Sandbox construction landed:** v60 widens
      the existing immutable audit/receipt origin (Session XOR Project) with legacy
      seq/data and indexes preserved. No synthetic Agent, Session or new ledger.
      Exact Project writer/creator/request/fingerprint/candidate/layout and independently
      retained baseline versions plus original Restore descriptors are held by the
      common Prepared/source barrier. Existing inspection validation, fenced publication,
      replay, Unknown recovery and Rejected cleanup reused. Final transaction publishes
      only fresh Sandbox + bindings + Applied receipt; same Git driver materialization
      and physical fences as checkpoint restore. Original standalone Applied provenance
      supports closed retirement. Real grouped Host lifecycle tests failed publication,
      missing driver, restart/resume, exact replay, retirement, no fabricated Agent/
      Session and no-start abandonment. Existing receipt regression preserves legacy facts.
      Broad Store **239/244**, exact same five previously recorded legacy failures.
      Final Host **16/16**, strict Store/Host all-target/all-feature Clippy,
      workspace check and scoped fmt/diff passed. Fresh retained versions only; mutable parent derive, unversioned baseline effects,
      effectful structural mutation and public RPC remained open at that checkpoint.
      **Same-Project required-source Sandbox derivation landed:** same Project receipt,
      barrier, inspection/publication and exact cleanup; original versioned required
      parent bindings and rev, current writer/quiescence, fresh isolated destination,
      exact parent fingerprint and lineage. One `Derive` descriptor, Git recovery
      schema 4 (schemas 1–3 unchanged): original capture + destination fixed before
      effects, reuse deterministic retained snapshot and original RestorePlan/outer
      lock identity, no new planner on inspection. No Agent/Session/public checkpoint
      or extra ledger. Release child before private retention; missing retention
      requires original target and marked registration absent. Parent physical
      retirement and binding mutations blocked by retained children even after
      logical close; derived binding edits held pending effectful structural custody.
      Real grouped Git capture-only failure and Host dirty linked-parent derive,
      partial-set abandonment, failed publication/reopen/resume/replay, exact child
      and parent retirement; no parent HEAD/index rewrite. Baseline encoding retained.
      First realization nonempty all-required same-SourceRef Git; ephemeral/source-free
      parents/new backing identities need explicit policy. Independent physical authority
      remains mandatory. Schema v60 unchanged. Validation: core 1/1, Git 33/33,
      construction 1/1, Sandbox 4/4, Checkpoint 4/4, Host 16/16; strict Clippy,
      workspace all-target/all-feature check, scoped fmt/diff passed. Earlier
      broad Store 239/244 was not rerun.
      **Exact managed-source structural removal landed:** one original Applied
      restore/derive descriptor + reserved exact Sandbox CAS release claim in the
      existing complete-set source coordinator. No fresh materialization plan,
      parallel receipt ledger or schema. Independent read-only preflight, same
      writer/revision/layout/binding/dependency checks at claim/commit; old rows
      and hazard retained on uncertainty. Shared sources.changed mutation CAS
      publishes the factual release; stable original-descriptor event ID proves
      which original descriptors may be omitted during later closed retirement.
      Managed metadata edits cannot discard original custody. Concrete Git
      removal limited to unused private named-child layouts, cwd=root, independent
      complete physical fence. Only selected original worktree/derived retention
      released; sibling identity retained without requiring unchanged content.
      Final removal keeps original empty directory. Grouped Host lifecycle covers
      failed publication/restart, wrong claim refusal, independently edited sibling,
      exact subset retirement and final-source removal. Attachment/replacement and
      other removal cases still open. Final construction 1/1, Sandbox 4/4,
      Checkpoint 4/4, source barrier 1/1, Host 16/16; strict affected Clippy,
      workspace all-target/all-feature check and scoped fmt/diff passed.
      Earlier broad Store 239/244 not rerun. Schema v60 unchanged.
      **Versioned managed-source attachment landed:** original Project-scoped
      Prepared receipt with private attachment candidate, exact old Sandbox
      CAS/writer/layout/bindings and incoming retained anchor; one Restore
      descriptor + complete old/incoming mutation claim before external effect.
      Resume inspects and abandon reconciles the exact original candidate.
      Atomic source.changed publication + Applied receipt + claim settlement;
      new binding rev equals next Sandbox rev. Exact per-binding materialization
      provenance via original construction or attachment changed fact + existing
      Prepared index. Reattach requires proven prior release; heterogeneous
      release/retirement uses actual original descriptor per binding. Existing
      homogeneous view remains compatible. Shared managed observation and
      mutation CAS; no schema, driver operation or parallel ledger. Concrete
      Git path: nonempty already-managed unused named-child layout, cwd=root,
      fresh independently authorized incoming retained version and full-set
      physical fence. Grouped Host lifecycle covers abandoned candidate,
      failed publication/restart, missing driver, exact replay, dirty sibling,
      reattached name/new rev and mixed-origin retirement. Replacement,
      empty-layout attachment and bound-Agent mutation remain held. Final
      construction 1/1, Sandbox 4/4, Checkpoint 4/4, source barrier 1/1,
      Host 16/16; strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. Earlier broad Store 239/244 not rerun.
      Schema v60 unchanged.
      **Atomic versioned managed-source replacement landed:** same attachment
      Prepared owner (explicit replace selection, old attach encoding preserved),
      original old bindings + exact incoming Restore descriptor, complete old/
      incoming backing identity claim at resulting named-slot limit. Reuse
      original release and materialization; single binding CAS, old-release
      identity + incoming provenance in same changed fact, Applied and barrier
      settlement. Git permits occupied destination only when exact old checkout
      releasable; independently authorized complete physical fence covers both
      origins. Reject old edits and incoming dependence on released derive
      retention. Publication proves exact new checkout and old registration/
      retention gone. Inspect-only resume; untouched abandon only; explicit
      post-release gap continuation requires positive absence of surviving new
      effects and reconciles original release before original restore. Unknown
      partial incoming remains held. Real grouped Host lifecycle covers old
      dirty refusal, untouched abandon, third backing at two-name limit,
      gap/unsafe-abandon refusal, continuation, failed publication/restart,
      exact replay, preserved sibling, derive retention release, mixed-origin
      retirement and same-common replacement/final removal. Schema unchanged;
      first realization unused private named layout, cwd=root. Empty-layout
      attachment, partial replacement recovery and bound-Agent cases remain.
      Final Git 33/33, construction 1/1, Sandbox 4/4, Checkpoint 4/4, source
      barrier 1/1, Host 16/16; strict affected Clippy, workspace all-target/
      all-feature check and scoped fmt/diff passed. Earlier broad Store
      239/244 not rerun.
      **First-source attachment landed:** same Project Prepared attachment and
      original Restore descriptor, with exact root/cwd layout scopes in the
      existing source claim when the old set is empty. No new schema/ledger;
      scopes do not consume named-source slots. Reserve before effects, block
      competing backing selection, Sandbox create/close, metadata changes and
      ambient Agent binding/execution. Empty preflight refuses retained Agent
      or Session aliases at either exact path; after publication legacy
      ambient alias admission remains denied. Independent physical fence
      still required for alias/ancestry/mount/cross-Store exclusion. Recover
      original layout/source hazard together; settle on Applied or proven
      abandonment. Per-binding provenance permits no initial construction
      receipt, while legacy rev-1 without original descriptor remains held.
      Managed attachment facts prevent metadata-only custody loss after
      final release. Grouped Host lifecycle covers empty/private layout,
      competing first attachment, abandonment, failed publication/restart/
      missing driver, exact replay, replacement/removal, reattachment and
      closed retirement. Bound-Agent and partial replacement cases remain.
      Stronger ambient alias gate updated the existing checkpoint regression
      and two Host source-effect fixture publication orders, not runtime bypasses.
      Broad Store 231/244 initial; corrected alias 1/1 and stable-executable
      coordination 24/24 resolved one old expectation and seven spawn ENOENTs
      from overlapping rebuild; five known legacy failures remain (239/244
      combined). Host 14/16 initial + corrected fixture retest 2/2. Strict
      affected Clippy, workspace all-target/all-feature and scoped fmt/diff passed.
      **Exact partial replacement recovery landed:** explicit continuation uses
      original Prepared + live complete-set fence, verifies incoming registration
      and old release (shared publication proof), retains a completed candidate
      or reconciles exact unpublished partial effects with existing restore
      cleanup. Re-execute original descriptor only after positive target and
      registration absence. Foreign/ambiguous/modified effects stay held;
      normal resume remains inspect-only. No new schema, operation or state
      machine. Existing grouped real Host lifecycle covers partial checkout,
      foreign entry refusal/preservation, recovery, failed publication,
      completed candidate retention and restart inspection. Host 16/16,
      Git 33/33, strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. Broad Store not rerun.
      **Enforced minimum Process containment landed:** one reusable
      aw-process ContainmentRequirement and spawn_with_containment. Strict
      closed descendants refuses Direct Unix before fence/lane/OS spawn;
      existing Windows suspended Job is the current closed backend, runtime
      qualification still deferred. No weaker fallback or terminal evidence
      changes. PreparedPipeLaunch preserves requirement through custody
      and both adapter launch routes. Independent SourceToolAuthority minimum
      combines monotonically at shared finite/interactive/Vault handoff;
      unsupported becomes original factual NotStarted and source settlement.
      Existing weak path still needs independent quiescence. Runtime/adapter
      regression and grouped Host journaled refusal; no lower mount changes,
      new backend, schema, dependency or Process owner. Production physical
      authority/provider configuration and source-aware dispatch remain held.
      Process 8/8, adapter 258/258, Host 16/16, source-effects-only Host 2/2;
      strict affected Clippy, workspace all-target/all-feature and scoped
      fmt/diff passed. Broad Store not rerun.
      **Trusted local shell containment landed:** configured host-native shell
      minimum (default BestAvailable) feeds the same PreparedPipeLaunch for
      direct/finite/Graph dispatch, with typed Job launch failure and factual
      retained diagnostics. Strict minimum enters sealed runtime identity;
      legacy identities stay exact. No Unix strict fallback, Process terminal
      invention, model selector, new execution owner or source-admission
      promotion. Grouped real no-spawn regression 1/1, adapter 259/259,
      original source Process host 2/2, strict adapter Clippy, full/minimal
      CLI all-target checks and scoped fmt/diff passed on L5's installed
      Rust 1.95.0 (pinned Nix shell unavailable offline; minimal two existing
      warnings). Shared checkout includes concurrent dependency work; exact
      owned tree only for signing. Windows/Bubblewrap and broad Store/workspace
      runtime not requalified. Original journal owners still occupied.
      **Production Git SourceDriver owner-open registration landed:** existing
      typed leaf installed before startup compatibility on eager/lazy main,
      OAuth, scheduled and realm-checked team owners. Trusted executable
      selection only; missing driver degrades, invalid explicit executable
      refuses before Store open. Typed installed handle resolution reuses the
      original leaf. No source probe/grant/activation, new registry or schema.
      Real Git/SQLite restart, registry and Store migration regressions **1/1**
      each; strict AgentCore/Store Clippy, full/durable-only/minimal product
      checks and scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix shell not
      qualified, existing durable/minimal dead-code warnings). Resource CLI
      owner remains occupied, so its separate open paths still need composition.
      Original source-bearing admission stays held; no automatic recovery or
      physical authority from the installed definition.
      **Persistent signing Vault provisioning landed:** explicit trusted
      existing private config/key backend activation, no initialization or
      secret copies. Reuses exact provider policy/registry/grants, broker and
      Process projection. Configured keys remain with configuration owner;
      live revoke does not delete them. Host must withdraw live authority
      before editing persistent config. Fresh authority on explicit restart,
      old grants stale, key-ref substitution denied at attach/use. No implicit
      product startup/CLI grant, physical isolation or new schema. Signing
      2/2, SecretStore 6/6, original source Process host 2/2, strict Store/Host
      Clippy, full product check and scoped fmt/diff passed (L5 Rust 1.95.0;
      pinned Nix and platform-native qualification not rerun). Journal and
      resource-CLI owners remain occupied. Source-bearing admission held.
      **Exact SourceDriver ownership and artifact-state preflight landed:**
      runtime handles pin their live registry owner without changing durable
      schema compatibility. Complete verified Git source/admin set checked
      before provision/reopen of artifact namespaces; duplicate physical
      checkout identities denied, existing recovery custody and verified repo
      pins reused. Actual mount/ancestor-alias and external-writer exclusion
      remains the independent host's responsibility; no source admission
      promotion. Registry 1/1, private artifacts 8/8, source Process/native
      route 2/2, grouped Git checkpoint/restore/construction 1/1, product
      restart 1/1, strict affected core/adapter/Host Clippy, full product
      check, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and native
      platform qualification not rerun). Journal and resource CLI occupied.
      **Trusted native-shell startup minimum landed:** explicit host-only
      `AW_LOCAL_SHELL_CONTAINMENT` selects the existing typed minimum before
      Agent setup or scheduled claims; full/minimal/stateless and web-owner
      composition preserve it through existing tool options. Default unchanged,
      invalid fails startup, strict unsupported Unix launches refused by the
      original shared Process owner. No global containment, model selector,
      grant, external route or schema change. Full/stateless config 1/1 each,
      original direct/finite/Graph regression 1/1, full/minimal all-target
      checks, strict full-product Clippy, full binary build + metadata-only
      startup smoke, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and
      platform-native qualification not rerun). Source admission still held.
      **Source-aware single-link native capability landed:** opt-in Unix
      link-count policy in original descriptor-rooted content, metadata,
      staged publication and bounded lifecycle engine; ordinary capability
      behavior unchanged. Actual source approval/layout and recovery consume
      it; aliases to unapproved/protected Git files denied. Independent host
      exclusion of concurrent external writers/mount aliases remains required;
      Windows strict constructor refuses unsupported mode. Unix filesystem
      42/42, Git source Process/native 2/2, non-Git native 1/1, strict affected
      Clippy, full product check and scoped fmt/diff passed (L5 Rust 1.95.0;
      pinned Nix and native cross-platform qualification not rerun). No schema,
      admission or frozen physical Sandbox change.
      **Configured Git native source authority landed:** explicit owner-private
      `git-native.json` host selection, exact Store generation/manager/Agent/
      Sandbox and named physical roots, original typed Git driver and approval
      owner, complete layout/administration/host state checks. Fresh live
      authority per activation; separate grant CAS; no implicit discovery,
      grant, automatic reload or Agent admission. The independent host must
      still protect physical roots/state and revoke before config changes.
      Configured real native regression 1/1, Git Process/native 2/2, non-Git
      native 1/1, strict Host Clippy, full and durable-only checks and scoped
      fmt/diff passed (L5 Rust 1.95.0; pinned Nix/native cross-platform gates
      not rerun; existing durable dead-code warning). No schema change.
      **Protected source metadata and checkpoint reads landed:** existing
      Sandbox read port projects actual redacted bindings and supports
      `sandbox_sources_list`; optional checkpoint read port uses the same
      authenticated current-Project state owner and original Store view,
      immutable history, source summaries and cursor. Raw paths, source/
      anchor/provider identities withheld; no driver effects or mutations,
      independent protected disclosure remains held. Bounded response and
      capability negotiation. Real Store-backed port 1/1, headless protocol
      8/8, full/minimal checks, strict full-product Clippy, scoped fmt/diff
      passed (L5 Rust 1.95.0; pinned Nix/platform gates not rerun). No schema
      or source-bearing admission change.
      **Replay-safe history checkpoint construction landed:** explicit local
      Actor-owner stdio `--agent-checkpoint-create` capability, original Store
      history/empty-Auto publication and caller-scoped receipt. Literal ref
      fingerprint/replay precedes current Agent resolution, current view and
      Project checks, no retarget after rebind or retirement. Ordinary RPC
      request-ID gate before constructor; default off; required/selected source
      capture and restore/delete RPC remain held. No new schema or authority.
      Original checkpoint owner 1/1, grouped Store-backed port 1/1, headless
      8/8, full/minimal checks, strict Store/full-product Clippy, binary build
      and opt-in smoke, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and
      native platform gates not rerun).
      **Replay-safe empty-baseline checkpoint restore landed:** explicit
      local Actor-owner `--agent-checkpoint-restore-root` host-selected
      existing canonical private empty layout, task-less history-only/empty
      Auto restore through original constructor and receipt, same Project and
      current disclosure. Replay before physical layout probe; ordinary RPC
      ID gate, no caller path or implicit materialization/activation. Host
      protection of all other physical layouts and external writers remains
      required; known exact occupied roots denied by original Store. Captured
      source/task-bearing restore and retirement RPC remain held. Headless
      8/8, Store-backed port 1/1, original restore owner 1/1, strict Host/full
      Clippy, durable/minimal checks, full binary build + opt-in smoke and
      scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix/platform qualification
      not rerun). No schema/admission/frozen Sandbox change.
      **Replay-safe logical checkpoint retirement landed:** explicit local
      Actor-owner stdio `--agent-checkpoint-delete`, default off, `id` only,
      ordinary RPC gate; current Project/Manage in the original retirement
      transaction, unresolved restore refusal and unchanged history/Agent
      rev. Existing indexed immutable commit-log identity retains caller +
      request semantics, including new idempotent acknowledgements on
      retired rows. Exact replay appends nothing; mismatch denied, current
      disclosure loss returns opaque `prior_invocation`. No new ledger,
      schema, physical effect or release authority. Original retained anchors
      and independent cleanup owner unchanged. Checkpoint owner 4/4, headless
      8/8, Store-backed port 1/1, strict Store/CLI all-target/all-feature Clippy,
      durable/minimal checks, full binary build/opt-in smoke and scoped fmt/diff
      passed (L5 Rust 1.95.0; pinned Nix/platform qualification not rerun).
      **Configured signing Vault activation + binding RPCs landed:** explicit
      local Actor-owner `--agent-signing-vault-root`, original tool-free
      durable binding and typed provider registry/handle. No implicit grant;
      host protects the provider root independently. Redacted current-Agent
      list and exact typed set/null removal require current Manage; fresh
      attach retains live configured provider authority through the original
      Store grant commit. Indexed immutable replay fact covers literal
      selector, full request semantics and original resulting revision;
      mismatch denied, lost disclosure opaque, replay never regrants. No
      new schema/ledger or broker/Process admission. Corrected tools-off
      local startup's unintended model Event registration to permit the
      existing Actor-owner guard. Signing Vault owner 2/2,
      headless 8/8, source-Process 2/2, actual configured Host/Actor/stdio
      1/1; strict Store/Host/CLI Clippy, durable/minimal checks, binary build,
      actual flag/Actor-owner smoke and scoped fmt/diff passed (L5 Rust
      1.95.0; pinned Nix/platform qualification not rerun).
      **Offline Git checkpoint retention reconciliation landed:** the original
      retired-source owner authorizes read-only outside SQLite before the
      cleanup claim, then atomically rechecks exact anchors/current authority.
      Denied preflight creates no new Unknown custody; actual failure retains
      original set and hazard. Original Git host uses pinned checked Repository
      objects and exact conditional retention release; lazy registered-driver
      lookup skips settled replay. Explicit workspace CLI `checkpoint-retention`
      accepts only a private, exact Store/manager/checkpoint approval file;
      live advisory approval lease, ordinary private checkout roots and
      independent host exclusion required. No Agent activation, deletion of
      live checkpoints/worktrees, GC, general containment or new schema/ledger.
      Store checkpoint 4/4, real Git 33/33, Host lifecycle 1/1, offline
      reconciliation 1/1; strict Store/Git/Host/CLI Clippy, durable/minimal
      checks, full binary build and required-approval CLI smoke passed.
      See CURRENT_HANDOFF for validation corrections and remaining
      platform/inventory qualification.
      **Configured offline Git checkpoint capture/recovery landed:** the existing
      configured native approval acquires a separate exact host-operation
      fence after Store source selection, before physical probes. Explicit
      offline `checkpoint-capture` uses original capture Prepared/inspect/
      publication owners with the live approval guard, advisory config lease
      and private ordinary checkout pins. Manager/actor/current OS principal
      and complete named selection must match; no SandboxGrant or activation.
      Exact Applied replay before config/driver lookup; explicit recover
      matches original semantic fingerprint before receipt/barrier reclamation,
      never recaptures an unresolved invocation. Shared offline Git maintenance
      helpers, no new schema/ledger/config format. Independent host physical
      exclusion remains mandatory. Store checkpoint 4/4, Host lifecycle 1/1,
      native source Process 2/2, grouped offline capture/recovery/retention
      1/1; strict Store/Host/CLI Clippy, durable/minimal checks, full binary,
      actual command help/required-argument smoke and scoped fmt/diff passed.
      See CURRENT_HANDOFF for remaining platform qualification.
      **Offline captured Git restore/recovery landed:** exact independent
      private Store/manager/checkpoint/layout/backing approval and held file
      lease, private named destination, taskless same-Project/private history,
      original Prepared/inspect/publication owners; restored Agent remains held,
      no inherited grants or credentials. Replay before config/Git probes;
      exact recovery checks original request fingerprint and layout digest,
      excludes baseline substitution before original receipt reclamation;
      hold fence through failed inspection settlement too. Shared offline Git
      approval loader/Store scope and checkout pins. No new durable schema,
      recovery descriptor or ledger. External exclusion remains host-owned.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Host
      checkpoint lifecycle 1/1; strict Store/Host/CLI Clippy, durable/minimal
      checks, full CLI build, actual command/required-argument smoke and
      scoped fmt/diff passed. See CURRENT_HANDOFF for limitations.
      **Offline original capture/restore abandonment landed:** explicit mutually
      exclusive recover/abandon modes on the original commands, same private
      approvals and exact request namespace. Original semantic fingerprint,
      plus captured restore layout digest, checked before original custody
      reclamation; published candidates refused and Rejected replay skips
      config/driver/physical selection. Existing exact Git release and
      all-source barrier; guards survive Unknown settlement after cleanup or
      final settlement failure. Modified/ambiguous effects remain held. No new
      schema/ledger/config format. Continuous host exclusion mandatory.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Host lifecycle 1/1;
      strict Store/Host/CLI Clippy, durable/minimal checks, full CLI build,
      actual mode-conflict smoke and scoped fmt/diff passed.
      **Exact closed Git Sandbox retention reconciliation landed:** explicit
      offline private named-child layout approval pins closed revision and
      complete retained original Applied descriptors. Fenced authorization
      before the original cleanup claim, exact whole-set/current authority
      recheck before effect, same Git release and original custody settlement.
      Refused preflight creates no new Unknown hazard; partial or uncertain
      release retains the closed reservation. Exact terminal replay verifies
      existing release fact/revision, skips driver/physical probes. Shared
      named-layout validation with restore; no new durable owner or schema.
      No automatic closure, shared object pruning, checkpoint release or
      execution authority. Independent host exclusion remains mandatory.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Store Sandbox 4/4,
      Host lifecycle 1/1; strict Store/Host/CLI Clippy, durable/minimal
      checks, full CLI build, actual required-approval smoke and scoped
      fmt/diff passed. See CURRENT_HANDOFF for remaining limitations.
      **Production signing broker consumer landed:** separate explicit local
      stdio startup entry selection for one exact configured provider decision,
      current authenticated Actor/Agent and writer epoch. No implicit grant,
      generic Vault invoke or model-facing tool. The original live provider
      guard and immediate Store transaction revalidate current exact grant,
      admission, actor/access generation, Store scope and owning writer epoch
      at actual HMAC use. Shared SDK and host signing implementation; per-call
      reader on the original registry, no second owner. Strict bounded
      grant_rev/message RPC returns only derived tag, no client selectors or
      protected metadata. Revoke/rotation/restart require current authority;
      no durable replay ledger or Process admission change.
      Configured Host broker 1/1, Store Vault 2/2, headless 8/8, source Process
      2/2; strict affected all-feature Clippy, durable library/minimal checks,
      full CLI and startup dependency smoke passed. Expanded durable-only
      binary check blocked by existing non-workspace subagent field error;
      see CURRENT_HANDOFF for qualification and corrections.
      **Provider-authorized Vault entry metadata landed:** existing configured
      signing provider per-entry disclose_entry_ref defaults false; distinct
      from grant attach/use and binding metadata authority. Existing stdio
      list uses original Store Manage/bounded snapshot and actual provider
      read guard, current exact policy, stable manager and grant generation.
      Optional typed entry ref only when approved, default/stale/revoked/
      wrong manager stays redacted; no secret/backend/scope disclosure,
      new RPC/registry/schema or execution admission. Real L5 cgroup v2
      read-only/no effective capabilities; strict closed-descendant Process
      remains unsupported, original journal paths occupied.
      Store Vault 2/2, real Host/stdio lifecycle 1/1, strict Store/CLI Clippy,
      durable library/minimal checks, full CLI/help and scoped fmt/diff
      passed; see CURRENT_HANDOFF for held boundaries.
      **Protected source identity metadata landed:** explicit local stdio
      private approval file selects exact Store scope/actor/stable user/Project
      and named Sandbox binding revisions or immutable checkpoint anchor
      versions. Reread actual policy under held private lease per read;
      original current Project/Agent View + same snapshot/owner, exact
      typed identity only, default unselected/stale redacted. No retention,
      materialization, private descriptor or backing lookup; no new RPC,
      schema or execution grant. Shared bounded approval loader with
      previous Git maintenance. Unavailable driver/objects do not make
      authorized metadata into a materialization proof.
      Grouped offline lifecycle 1/1, actual stdio 2/2, Store checkpoint 4/4,
      Store Sandbox 4/4; strict affected Clippy, durable library/minimal
      checks, full CLI/startup dependency smoke and scoped fmt/diff passed.
      See CURRENT_HANDOFF for scope and remaining limitations.
      **Standalone Git Sandbox derive consumer landed:** explicit offline
      exact same-Project parent/request and independently approved current
      parent rev, complete required Git set, private named-child destination.
      Existing Prepared owner/claim/driver/held publication; exact original
      parent rev/layout checked before recovery reclaim. Recover inspects,
      abandon releases only original unpublished effects, terminal replay
      requires no driver/config; ambiguous/modified candidates stay held.
      No Agent, public checkpoint, grant, model tool, new schema or owner.
      Only ordinary private parent checkouts, independent host exclusion.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Standalone retained-version Git baseline consumer landed:** explicit
      offline exact Project/request and private complete selected required
      anchor set, independent original retention and materialization
      approval. Shared original Prepared constructor, exact baseline/
      parent and layout check before recovery claim, common Git inspector
      and held settlement; no blind retry, new retention/Agent/checkpoint/
      grant or schema. Shared lease-backed pinned named-layout guard for
      restore, derive, baseline and closed-Sandbox maintenance.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox Git attachment consumer landed:** exact private host
      approval for incoming retained anchor, original Sandbox CAS revision,
      whole named layout and original retained sibling provenance. Shared
      original Prepared owner and first-source layout claim, exact semantic
      fingerprint before inspection/abandonment, terminal replay under exact
      request without Git/physical layout. Actual approval held through
      failed inspection/cleanup Unknown as well as publication/Rejected.
      No replacement/removal, bound-Agent mutation, grant, schema or RPC.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox Git replacement consumer landed:** shared attachment
      approval/owner, explicit original old origin plus complete incoming/
      sibling layout and exact original anchor/CAS fingerprint. Separate
      continuation flag and default-deny host continuation decision;
      original exact request checked before recovery reclaim, inspect-only
      ordinary recovery, intact predecessor required for abandonment, actual
      driver-proven post-release continuation, no blind retry or new owner.
      Terminal replay under original semantic approval without Git/layout.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox exact Git source release consumer landed:** existing
      original Applied descriptor and full retained layout under separate
      named-removal approval, original CAS and release claim/reconciliation,
      final empty named parent preserved. Exact immutable release fact
      acknowledges original name/revision, not metadata deletion or
      replacement; replay needs no driver/layout, never touches later
      attachment. Original strict-CAS SDK retained, no new schema/ledger.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/unsupported-mode smoke, scoped fmt/diff passed.
      **Authenticated Git Sandbox source setter landed:** existing sealed
      stdio sandbox_sources_set, explicit exact local Actor-owner startup
      and private existing attachment/replacement or named-removal approval.
      Only ref/name/typed opaque SourceRef/policy/rev or explicit null;
      no path/version/mode/recovery selectors. Actual host verifies original
      owner, holds reread approval lease and independent layout exclusions,
      original Store/driver owners do all effects. Exact shared materialization
      RPC request namespace, explicit offline original-ID recovery only;
      release retains original CAS/factual replay. No new resource owner,
      schema, ledger or source-bearing execution.
      Grouped actual stdio 3/3, offline lifecycle 1/1, headless 8/8;
      strict CLI Clippy, durable library/minimal checks, full CLI and
      required/recovery-only flag smoke, scoped fmt/diff passed. See handoff
      for corrected fixture ownership and boxed approval variants.
      **Live native source Actor/Turn admission landed:** one owner-local
      exact source scope under actual independent live policy; explicit
      Manage/CAS open, original journal activation, original queue claim
      and Input prepare/accept/dispatch, exact original dispatch proof at
      Turn begin, current context/model/tool admission, original native
      effect guard and factual terminal settlement. Configured Git host
      builds original native Agent and scope; original HostAgentActivation
      runs it. Owner Input without participant evidence corroborated by
      immutable original dispatch/Run anchor and segment, no new ledger.
      Real Git-backed Actor test proves read/write, held/revoked pending
      queue, no ambient activation, fresh restart grant, original queued
      Turn settlement and close. Grouped Agent lifecycle 3/3, Sandbox
      4/4, Host native/Process 2/2; strict affected Clippy and durable/minimal
      all-target checks green. Broader Actor 44/46: legacy queue-revision
      and shared-session Agent permission failures at unchanged sites;
      parent not independently re-run, qualification unresolved (see handoff).
      **Actor qualification corrective checkpoint:** historical pre-native
      binary reproduces both legacy failures. Ordinary Pending queue
      publication advances exact Agent rev once, optional compatibility
      CAS in original transaction; no revision change on replay/refusal,
      no staged Send/construction double increment. Shared fixture
      grants explicit Agent ACL independently of Session participation.
      Own local disclosure seal no longer duplicates inherited history;
      use same actual inherited-base selector for projection/provenance/
      sealing, preserve original immutable grants and exact Turn lookup.
      Final Actor 46/46, History 4/4, Store queue 8/8, staged plan 1/1,
      checkpoint 4/4, Agent lifecycle 3/3, stable child 2/2; strict affected
      Clippy, durable/minimal targets, full all-feature executable and
      actual version smoke, scoped fmt/diff passed. Prior timeout resolved.
      Historical binary reproduction is not an exact parent rebuild.
      **Production native source-root stdio landed:** exact saved local
      Agent, existing private v1 Git approval directory, explicit grant
      CAS and separate held-open CAS, original current provider and
      native-only tool selection. Reuse the actual qualified source
      execution scope/SessionHandle/Actor owner and stdio transport;
      no ambient tool builder or duplicate Runtime, no additional
      resource mutations or automatic event/wake dispatch. Raw prompt
      capability and dispatch disabled at the original Actor transport
      gate. Real executable/private Git/SQLite/loopback provider test
      qualifies read/write and queued continuation across fresh
      approval/regrant at restart. Executable native root 1/1, headless 8/8, prior stdio 3/3,
      Agent lifecycle 3/3; strict CLI Clippy, durable/minimal all
      targets, full executable, actual version/help/required-flag
      smoke and scoped fmt/diff passed.
      **Live native source withdrawal landed:** permanent monotonic
      request closes new actual policy admission immediately, original
      read guards retained through factual effects; async revoke drains.
      Exact configured local stdio owner only, no selector, signals
      current cooperative cancellation via the original verified Actor
      Turn rather than dropping future. Live withdrawal, stop evidence,
      durable grant mutation and reconciliation remain distinct.
      Connection ID/budget gate now precedes concurrent reader effects.
      Actual executable regression covers active provider cancellation,
      duplicate/malformed refusal, pending next Input, original
      unverified attempt and unchanged durable grant/Git state.
      Executable native RPC 1/1, headless 8/8, Actor 46/46,
      Agent lifecycle 3/3, Host native/Process 2/2, prior stdio 3/3,
      Core journal 14/14; strict affected Clippy, durable/minimal
      targets, full executable/version and scoped fmt/diff passed.
      **Pre-tool restart/native artifact recovery landed:** exact
      direct original owner Input/Run without any tool intent can
      reopen exclusive Store and use existing interrupted Turn recovery;
      paid attempt remains unknown, no queue replay. Unclaimed tool
      intent still held. Driver/Sandbox-specific original recovery checks
      exact selection before recorded proof or release replay. Actual
      offline native-source-recover with private approval in original
      artifact root, exact complete named ordinary checkout custody,
      actual registered driver and original artifact records. Independent
      host permanent quiescence/exclusion required; wrong identity
      refuses, exact owned stage only cleaned, no history/hazard rewrite.
      Real executable crash and native artifact recovery regression.
      Actual executable recovery 1/1, Host native/Process 2/2,
      Sandbox 4/4, source barrier 1/1, Actor 46/46, Agent lifecycle
      3/3; strict affected Clippy, durable/minimal targets, full CLI
      version/help, scoped fmt/diff passed. No whole-Run clearance.
      **Whole-Run native reconciliation landed:** original terminal
      attached direct native Git Run, prior exclusive owner/Store scope,
      current exact Manager/Project/Session writer and original Input.
      Every ToolStarted must have its matching complete native claim,
      exact original versioned binding digest and positive release.
      Partial/unknown/unclaimed/unsupported intent refuses. Original
      Run hazard only + exact Input/queue disposition in one owner
      transaction; Inspected is not success/retry, already-settled
      Input supports missed queue ACK. Original payload unlink after
      terminal fact, exact replay idempotent. No source barrier release,
      provider/Turn rewrite, grant, or generic note-based acknowledgement.
      Actual offline native-turn-reconcile; real process crash after
      read/write, partial-proof refusal, per-effect cleanup, exact Run
      reconciliation and next pending Input only.
      Executable recovery 1/1, Agent lifecycle 3/3, Sandbox 4/4,
      Input admission 2/2, Store queue 8/8 and recovery 2/2, Host
      native/Process 2/2, Actor 46/46; strict affected Clippy,
      durable/minimal targets, full executable/version/help,
      scoped fmt/diff passed. Signed `a747e78`; independent locked/offline
      all-feature executable native_source_rpc rerun 1/1 (19.82s).
      **Original native no-start proof landed:** fixed claim-gated native
      route contract in exact registered binding, original source journal
      stamps optional ToolStarted route fact; reject caller-supplied proof.
      Never infer no-start from missing claim alone. Exact original
      marked intent with no contradictory custody/success can attach on
      owner restart and reconcile through the same whole-Run owner;
      actual claims still require original positive release. Unmarked and
      unsupported intents refuse. Report no-start count separately; no
      physical release fabrication, history rewrite or new grant. Real
      Actor task loss after intent acknowledgement before read/write
      worker, actual exclusive Store restart, immutable Turn and queue
      disposition, exact replay and fresh-granted later Input only.
      Agent lifecycle 3/3, executable recovery 1/1, Host native/Process
      2/2, core journal 14/14, router 3/3, SQLite/JSONL provenance 1/1 each;
      strict affected Clippy, durable/minimal checks, actual version/help
      and scoped fmt/diff passed.
      **Exact linked Git native recovery landed:** existing offline effect
      recovery accepts v2 independently approved private standard linked
      worktree backing; v1 ordinary layout unchanged. Canonical root,
      common/worktree admin and objects identity pins, bounded single-link
      mapping/backlink checks before Git discovery, disjoint private
      backing; original driver binding/source stamp still authoritative.
      Hold independent approval and original driver/capability pins
      through settlement, reopen only existing original artifact namespace,
      exact cleanup/release and terminal replay without old backing.
      Actual executable ordinary+linked grouped lifecycle, altered marker/
      wrong ID/substituted backing refusal, original artifact custody and
      both Git indexes preserved, whole-Run and next Input unchanged.
      Executable 1/1 (both layouts), Host native/Process 2/2, strict
      affected Clippy, durable/minimal all-target checks, version/help
      and scoped fmt/diff passed.
      **Exact Process receipt custody and independent recovery fence:**
      source lease binds to actual PipeProcess receipt or captured launch
      failure; no foreign terminal or failure-kind proof. Original
      driver-supplied RAII proof held through release/deferred quiescence,
      factual Process terminal remains independent. Trusted registered
      local Process recovery uses exact original effect/source/site/driver/
      Sandbox selector before any replay or inspection, no new owner or
      ledger. Refusal preserves Unknown, no broad Run clearance. Grouped
      real fixed-child regression covers wrong receipt, actual no-spawn,
      missing driver, proof refusal/held release, lost awaiter and replay.
      Host native/Process 2/2, adapter Process 29/29, aw-process 8/8,
      actual executable recovery 1/1, strict affected Clippy, durable/minimal
      checks, version/help and scoped fmt/diff passed.
      **Source-aware foreground Process Job dispatch:** registered
      physical driver + independent live source decision compose the original
      Agent, source scope and root-free one-node Job runtime. Fixed
      `ProcessSourceV1` route, original journal/source claim/fenced spawn,
      original Job-owned stream writers and terminal, held independent
      proof and post-journal release; no ambient fallback or new owner.
      Actual Actor regression exercises reviewed fixed child and strict
      containment refusal/no-spawn, original stream/result/claim settlement,
      revision and queue preservation, runtime retirement and reopen.
      Actor lifecycle 3/3, adapter 259/259, shared Process 8/8.
      Host native/Process 2/2, executable recovery 1/1, strict affected
      Clippy, durable/minimal checks, version/help and scoped fmt/diff passed.
      **Exact original Process Run/Input/queue reconciliation:** shared
      bounded scan and original logical recovery transaction; native-only
      API/CLI stays narrow. Fixed original local `ProcessSourceV1` admits
      positive claim-gated no-start (never absent-claim alone) and exact
      claimed positive release; actual quiescence must first be consumed
      by the original per-effect owner. Reject legacy/unmarked Process,
      mixed routes and unsupported intents. Real Actor losses at original
      intent ACK and after actual reaped Process, quiescence + ToolFinished
      ACK before release; exact Store restart, release refusal/recovery,
      immutable Turn, hazard/Input/queue Inspected, idempotent replay and
      later pending Input only. Actor lifecycle 3/3 passed.
      Host native/Process 2/2, native executable 1/1, Store Sandbox
      owner 4/4, strict affected Clippy, durable/minimal checks, version/help
      and scoped fmt/diff passed.
      **Mixed direct native/Process source execution:** shared fixed-tool
      adapter composition, one original Agent/registry/approval and Git
      execution fence, one foreground Process constructor, serial source
      tool ceiling; no ambient root or fallback. Exact marked native and
      Process bindings may coexist, with original per-effect custody and
      post-journal release. Shared whole-Run recovery consumes each exact
      release or positive original no-start; native-only API stays narrow.
      Real mixed Actor regression: native read + actual reviewed Process +
      interrupted unclaimed write, original releases preserved, exact
      Store reopen/replay/queue retirement and later pending Input only.
      Refuse missing grant, batch and second shell. Actor lifecycle 3/3,
      adapter 259/259 passed.
      Host native/Process 2/2, Store Sandbox owner 4/4, native executable
      1/1, strict affected Clippy, durable/minimal checks, version/help and
      scoped fmt/diff passed.
      **Foreground native Graph node source custody:** original marked
      constructor, actual sealed RunningNode/JobManager transition identity,
      combined constructor+peer authority, serial root-free Git native Graph.
      Exact per-node source claim/quiescence/terminal release in the original
      owner; full named source set, no ambient fallback or extra ledger.
      Bounded startup/Run reconciliation counts original releases/no-start
      by coordinate, exact positive recorded-proof recovery, immutable history
      and original Input/queue disposition. Grouped Actor loss before claims,
      after actual Graph results, and actual callback loss after physical
      write/positive proof (foreign transition refused). Actor lifecycle 3/3,
      adapter 259/259, binding authority 6/6, Host 2/2, standalone Store 4/4,
      native executable 1/1, strict affected Clippy, durable/minimal checks,
      CLI version/help and scoped fmt/diff passed. Explicit Store batch/durable
      dependency avoids relying on combined feature unification. Wider
      shared Job suite 88/89: unchanged 64-Process-node compact status fixture
      exceeds 8 KiB (8,458 bytes); assertion retained, parent not independently
      executed, correction open. 363 passed, one failed overall.
      **Compact Job status correction + exact native Graph physical
      recovery:** original shared 8 KiB bound preserved with exact compact
      affected-stream lists; direct result and typed receipt unchanged.
      Strengthened original worst-case assertion; shared Job 89/89,
      runner 4/4 passed. One original Store recovery transaction for direct
      and exact claimed Graph node; actual outer records plus exact native
      node recovery view, no fabricated receipts. Shared original Git/
      artifact inspector holds independent pins through positive proof/
      release/revision commit. Missing proof refuses recorded-only recovery;
      fresh claimed no-start denied; exact replay no inspection. Private
      native recovery approval v3 selects exact Graph node; v1/v2 stay direct.
      Real Stage fault + Graph write/Actor loss, wrong selector/physical
      identity refusal and actual owned artifact cleanup, unowned lookalike,
      original Turn/queue and index preserved; Actor lifecycle 3/3,
      adapter 259/259, Host 2/2 passed. Standalone Store
      4/4, actual executable 1/1 (v3 selector refuses direct tool),
      strict affected Clippy, durable/minimal checks, version/help and
      scoped fmt/diff passed. 362 selected tests green. Private offline
      recovery settlement preserves original live node callback boundary.
      **Registered foreground Process Graph:** distinct marked mixed
      constructor, one fixed registered shell route with native peers,
      same root-free original JobRuntime, direct Process still works.
      Exact sealed RunningNode+constructor/peer authority at claim and
      final launch, both grant watches, actual receipt/output owner,
      deferred proof and original node terminal persist release. Reuse
      same native route/approval and exact source driver, complete source
      barrier. Shared exact node view/recovery typed Process inspector,
      original no-start/positive release and one-shell Run reconciliation.
      Grouped real Actor cuts: direct Process then mixed Graph, strict
      containment refusal, actual reaped Process with missing independent
      proof and exact physical recovery, immutable history and queue.
      Actor lifecycle 3/3, adapter 259/259, binding authority 6/6,
      Host 2/2, standalone Store 4/4, shared Job 89/89, runner 4/4,
      actual native executable 1/1, strict affected Clippy,
      durable/minimal, version/help and scoped fmt/diff passed.
      368 selected tests green.
      **Provider-selected derived signing Env projection:** actual
      local encrypted provider and host-only typed fixed selection in
      registered direct/Graph Process route; reviewed driver opt-in,
      sealed runtime identity, original one-shot spawn/source/Actor/
      tool/provider/VaultGrant gate, no key or arbitrary target, no
      unprojected fallback. Real grouped Actor cuts: stale rotation,
      reserved-name collision and valid proof-bearing direct+mixed
      Graph, exact no-start/release/revision, original history and
      later pending Input; wrong registry refused. Actual Process
      authority required at Vault launch. Actor lifecycle 3/3,
      Host 2/2, Vault signing 2/2, Sandbox owner 4/4, adapter 259/259,
      native executable 1/1, strict affected Clippy, durable/minimal,
      actual version/help and scoped fmt/diff passed. 271 tests green.
      **Derived signing File/Socket projection:** Linux sealed anonymous
      non-executable memfd and already-connected one-shot socket with EOF,
      child-only inherited capability through existing SpawnOnce/Process
      owner. Parent CLOEXEC, exact descriptor retirement, no pathname
      artifacts/listener/extra lifetime. Explicit exact projection kind,
      driver opt-in, distinct HMAC domains, all reserved integration
      collision checks inside original provider/source/Actor launch
      fence. Existing Env unchanged. Real Process child consumption,
      refusal/cancel cleanup and grouped Actor direct/Graph file/socket,
      cross-kind/collision refusals, original no-start/releases/history/
      queue/index. Actor lifecycle 3/3, shared Process 9/9,
      Unix platform 14/14, Host 2/2, Vault signing 2/2, Sandbox 4/4,
      adapter 259/259, native executable 1/1, strict affected Clippy,
      durable/minimal and fmt/diff passed. 294 selected tests green.
      Obsolete Socket advertisement assertion updated for Linux only;
      actual cross-kind grant refusal separately qualified.
      **Protected source/Vault disclosure custody:** original source
      claims atomically seal exact immutable source and optional Vault
      fact edges into the existing disclosure DAG, with the independent
      whole-Session stable-actor ceiling before activation and claim.
      Existing Session/Agent/participant/draft owners and prior history
      grant shortcuts enforce it. Exact history forks and Event manifests
      inherit it; broader recipient audiences and legacy transfers/exports
      without manifest support refuse. Actual Vault projection selection
      committed before admission; mismatched or downgraded launch refuses.
      Old unmarked custody remains decodable, not retroactively qualified.
      Actual source Actor/fork and Host no-start tests plus manifest/Event
      authority-owner tests passed. History owner 5/5,
      Actor 3/3, Host Process 2/2, native executable 1/1, strict affected
      Clippy, durable/minimal and scoped fmt/diff passed. Full Store
      272/277: the same five documented legacy failures (closed Agent
      shell subscription, principal/remote-start downgrade, remote-view
      reconnect and downgrade); no new failure identified. 278 distinct
      selected tests green; full Store suite remains not green.
      **Live provider-owned Broker:** explicitly selected Broker grant
      (distinct from one-shot Socket), Linux connected anonymous duplex
      socket and bounded fixed-challenge request/reply in original
      finite Process wait. No listener/task/second lifetime; actual
      launch pins held until retirement, original cancellation probe
      rechecked before response. Non-cloneable original effect live-use
      fence, exact source/lease/ToolBinding/Actor/Store/provider/grant
      held through synchronous response. Shared proof derivation,
      reserved integration collision refusal, no arbitrary message/key
      export. Actual provider and Store revoke cuts, direct+Graph
      consumers, invalid request/cancel cleanup, existing independently
      authorized metadata redaction revalidated. 300 selected locked/offline tests passed;
      strict affected Clippy, durable/minimal all-target and scoped format/diff
      checks passed. Prior five known full-Store failures were not rerun.
      **Explicit source construction RPC:** serialized sandbox_create
      baseline/parent and captured checkpoint create/restore using
      configured independent private approvals and the original durable
      receipt/physical Git owners. Current Project scope, complete
      required sources, private taskless captured restore; no paths
      or authority supplied by RPC. Same original semantic namespace,
      replay before approval, no unresolved retry/rematerialization.
      Offline --agent-rpc-request only with explicit recover/abandon;
      existing CLI namespaces unchanged. Actual Git lifecycle through
      ports and transport duplicate/path/advertisement checks.
      Headless 8/8, native executable 1/1, recovery namespace 1/1,
      actual Git lifecycle 1/1; strict Clippy, durable/minimal,
      CLI help/parse gates and scoped fmt/diff passed. 11 selected tests.
      Prior five legacy Store failures not rerun.
      **Explicit physical retention reconciliation:** separate
      Actor-owner maintenance RPC for exact retired checkpoint and
      original closed Sandbox revision, independent private approval,
      current Project/writer, original source leases/provenance/driver
      release and bounded redacted projection. No automatic deletion.
      Writer observed before approval and rechecked at checkpoint claim;
      closed managed alias retained custody versus passive closed alias,
      existing child/live-anchor gates, canonical and directory-identity
      exclusion of current controller layout. Real Store writer refusal,
      actual managed-alias collision, exact Git maintenance/Unknown
      recovery and headless capability/parameter/duplicate checks.
      13 selected tests passed (headless 8, Store 2, Host Git 1, CLI Git 1,
      native executable 1); strict Clippy, durable/minimal, help/flag
      conflicts, scoped formatting/diff passed. Separate flattened
      retention approval group and fixture lifetime corrections verified.
      Real maintenance stdio subprocess qualification is completed in
      the later executable gate below.
      **Quiescent registry maintenance:** existing staged typed leaves
      and exact registration handles, exclusive registry/Store owner,
      reader and native Arc/Weak user fences. Aggregate exact retained
      binding, checkpoint, managed recovery and unresolved construction
      schema pins; absent/incompatible definitions remain diagnostic/
      recovery-required. Current owner/process/SQL fence and unresolved
      source mutation custody exclude removal/replacement. First cut
      blocks any dependency-bearing SourceDriver replacement; no generic
      semantic compatibility declaration. Vault withdrawal preserves
      attached grants and actual encrypted key custody, with aggregate
      projection diagnostics and exact current authority revalidation.
      Core 102 passed/1 ignored; Store maintenance 1, checkpoint 4,
      Vault 2; Host Git 1, Process 2; Actor 3, native executable 1:
      116 distinct selected tests passed. Strict affected Clippy,
      durable/minimal and scoped fmt/diff passed; five prior historical
      full-Store failures not rerun.
      **Held isolated Agent managed source replacement:** original
      Project-owned source receipt/barrier/descriptor/CAS reused with
      an exact nonempty managed layout, one bound Agent and held
      admission. Reject other branches/Session aliases, shared
      materialization, active Run/hazard, unresolved Input/Control and
      Claimed/Accepted queue work; Pending remains untouched. Original
      preparation/inspection/restart continuation and settlement
      revalidate the bound Agent. Agent close cannot strand Prepared
      custody while Sandbox close stays fenced. Exact replacement
      advances the selected binding/Sandbox revision once, invalidates
      old binding-revision grants, preserves unaffected source,
      Agent/history/queue and requires explicit new authority.
      No automatic opening, schema change or new owner.
      Final locked/offline Store 9, Host Git 1, configured CLI Git 1,
      Actor 3, native executable 1: 15 selected tests passed; strict
      affected Clippy, durable/minimal all-target and scoped fmt/diff
      checks passed. Prior five historical Store failures not rerun.
      First cut restricted to replacement; subsequent managed attachment
      and partial release are qualified below.
      **Held isolated Agent managed attachment and partial release:**
      one original Project-owned observation distinguishes materialize
      (existing nonempty set) from remove (at least two original names).
      Same exact held Agent/immutable layout/queue/Run/hazard/alias and
      source-custody checks at planning, Prepared, recovery and commit.
      Original old+incoming claim and original release descriptor/CAS
      reused; no new receipt, schema or Agent owner. Configured offline
      and separate-controller authenticated setter use existing physical
      approval. Preserve Pending work, sibling edits and unaffected
      pins; old grant does not expand, removed/re-added pin refuses.
      Actual Git interrupted attachment and partial-release recovery,
      fresh reattachment and old release replay qualified.
      Locked/offline Store 8, Host Git 1, configured setter 1,
      expanded CLI Git 1, Actor 3, native executable 1: all 15
      selected tests passed. Strict affected Clippy, durable/minimal
      all-target checks, executable help and scoped fmt/diff passed.
      Five historical Store failures not rerun.
      First cut held first/final-source transitions; the protected
      managed-empty boundary is qualified below.
      **Held source-only empty Sandbox + first reattachment:**
      original managed final removal from a single isolated held
      Agent atomically publishes the original release fact with
      immutable held_source_boundary. Empty is not ambient:
      ordinary opening/activation and exact open-layout aliases
      refuse, while original closure/custody checks apply. Unused
      final release unchanged. First reattachment to the protected
      empty layout uses the original Prepared/layout reservation and
      exact recovery. Preserve Agent/history/queue, revoke no facts
      but old pins cannot authorize new materializations. No new
      receipt/table/owner or synthetic binding. Store v61 epoch
      prevents v60 writer bypass; one partial event index through
      original migration lease, no product/recovery format bump.
      Locked/offline Store 9, expanded configured CLI Git 1,
      Host Git 1, configured setter 1, Actor 3, native executable 1:
      all 16 selected tests passed. Actual v60 executable -> v61
      migration and old executable refusal passed; strict affected
      Clippy, durable/minimal all-target, executable help and scoped
      fmt/diff passed. Five historical Store failures not rerun.
      Never-managed ambient bound first attach, implicit source-free
      opening and shared/participant source execution remain held.
      **Actual maintenance/construction executable gate:** grouped
      real native integration target covers configured capture, captured
      restore, baseline, derive, held final release/reattachment and both
      retention methods through the compiled AW stdio process. Explicit
      capability/parameter/duplicate/Project/task gates, absent-approval
      applied replay, recovery-only original RPC namespace, actual
      offline Prepared baseline inspection after original effect/Unknown,
      retained edited checkout/Unknown cleanup and exact restart settlement,
      redacted responses, unchanged unrelated materializations/Agent
      authority, no model call. Correct stale source setter help. No new
      behavior owner, receipt/schema or actual strong Process proof.
      Fix obsolete cross-lane total-order assertion, preserving each
      lane's exact dispatch count/order (no dispatch change).
      Locked/offline headless 8, namespace 1, configured setter 1,
      executable 2: all 12 selected tests passed. Strict aw-cli
      Clippy, durable/minimal all-target, scoped fmt/diff passed.
      Five historical Store failures not rerun.
      **Configured task-bearing captured-source restore:** promote optional
      initial task through the existing same-Project/private Git restore
      and authenticated stdio port. Original InitialTask/encrypted custody,
      semantic digest, Prepared/physical barrier and atomic held Agent/
      Sandbox/history/ACL/Pending/Applied reused; no new owner or schema.
      Bounded exact UTF-8 `--agent-task-stdin` before Store lock; original
      bytes required for recovery/abandonment, no task in argv/result.
      Actual stdio restore, wrong/missing task refusal, terminal replay,
      original Prepared real Git task recovery and abandonment; preserve
      Pending across protected empty and reattachment; no implicit activation.
      Explicit independent native grant/open and actual restored read +
      task delivery/settlement once; next Actor step idle.
      Locked/offline stdin 1, namespace 1, Store checkpoint 4,
      Host Git 1, executable 2: all nine selected tests passed.
      Strict aw-cli Clippy, durable/minimal all-target and scoped
      fmt/diff/help checks passed. Historical Store failures not rerun.
      **Explicit cross-Project captured restore:** same Store/Domain,
      private destination; exact optional destination_project in private
      approval and original request, default source Project unchanged.
      RPC controller must be current destination. Original history
      View/Derive/Share, destination writer/owner, complete captured
      physical Git fence and exact receipt/held task publication reused.
      Actual two-Project executable restore, old approval/implicit/
      wrong-controller refusals, exact replay, original task-bearing
      Prepared recovery with missing/changed Project refusal, no grant
      or implicit activation. No schema or new owner. Correct previous
      stale taskless fixture assertion. Never-managed ambient first
      attach remains held: legacy external authority retirement is not
      proven by Store lock, held admission or ToolBinding revocation.
      Actual separate Domain with matching valid destination approval
      refused. Locked/offline configured CLI Git 1, stdin 1, namespace 1,
      Store checkpoint 4/history 5, executable 2: all 14 selected
      tests passed. Strict aw-cli Clippy, durable/minimal all-target,
      scoped fmt/diff/help passed; historical Store failures not rerun.
      **Configured task-bearing empty-baseline restore:** original
      task-only receipt, exact request/Project/empty source digest,
      encrypted custody and original atomic source-free Agent/Pending
      publication. Workspace-enabled configured stdio with saved
      controller template; offline exact RPC recovery/abandon via
      --agent-baseline-controller and original stdin task. No layout
      effects, grant or activation. Abandon original task only.
      Dedicated executable lifecycle with explicit fixture-only SQLite
      publication failure plus grouped Store recovery regression.
      Locked/offline explicit executable fault 1, checkpoint owner 4,
      CLI metadata/restore 1, native executable pair 2: all eight passed.
      Strict aw-cli/aw-store/aw-host Clippy, durable/minimal all-target,
      scoped fmt/diff/help passed. Historical Store failures not rerun.
      **Typed protected Views:** first ViewRegistry leaf using existing
      staged native registry/publication core; typed native and optional
      bounded wire codec, exact typed handles and quiescent withdrawal.
      Agent/Sandbox/checkpoint get includes return per-View extensions
      without hiding authorized core. First protected aw.source_metadata
      View reuses original independent approval/Store identity projection,
      exact core snapshot and bounded encoding; no new authority or
      model/durable disclosure. Existing inline/page metadata falls back
      to redacted core on optional read/lease failure. Actual configured
      executable and Store-backed host regressions.
      Locked/offline typed registry 1, bounded projection 1, CLI
      metadata 1, configured Git lifecycle 1, executable pair 2:
      all six passed. Strict core/CLI Clippy, durable/minimal
      all-target, scoped fmt/diff passed. Prior opt-in fault test and
      historical Store failures not rerun.
      **Manifest-preserving private manual context transfer:** Store v62
      immutable plan/node manifest links; original artifact-plan FK,
      exact selected local source provenance and original source
      ceiling plus manual-only marker in same DAG. Same stable user/
      Workspace, private exact target append; original evidence and
      share checks. History/Event inheritance preserves restriction;
      no paid summary, provider dispatch, audience expansion or
      legacy protected export. Actual native Git fixture reuses
      real protected Turns, validates manual edit, exact replay,
      shared destination refusal and protected exact history fork.
      Older synthetic migration fixtures remove v62 empty tables.
      Locked/offline native executable 1, context flow 29, history 5,
      ordinary migration 1, context 2, application CAS 1, source
      binding 1, checkpoint 4, construction 1, Sandbox grant 1,
      Vault grant 1: all 47 passed. Strict Store/CLI Clippy,
      durable/minimal all-target and scoped fmt/diff passed.
      Historical Store failures not rerun.
      **Semantic dependency-bearing SourceDriver replacement:** original
      exclusive Store/process/SQL and staged registry CAS fences; exact
      typed native candidate validation of actual retained bindings,
      checkpoint anchors, managed release recipes and unresolved original
      typed inputs. Both registrations must cover retained schema pins.
      Git first consumer: same compiled type and canonical trusted
      executable configuration; canonical actual v1/v2 capture, v3
      restore, v4 derive identity/cleanup decoders. No schema-only
      acceptance, source probes, durable rewrites or authority expansion.
      Generic replacement/removal remain dependency-free; live/weak users,
      stale handles/revisions, changed configuration, invalid retained
      semantics and active/hazard source mutation custody refuse.
      Actual Host lifecycle preserves recovery/replay and subsequent cleanup.
      Validation: locked/offline Core 103 (+1 ignored benchmark), Git 33,
      Store maintenance 1, checkpoint 4, construction 1, exact binding
      restart 1, Host lifecycle 1, native executable 2 (+1 ignored
      opt-in fault fixture): all 146 selected tests passed. Strict affected
      all-target Clippy, durable/minimal all-target and scoped fmt/diff
      passed. Existing profile warnings and historical Store failures
      remain separate; no schema bump or full suite claim.
      **Exact participant Agent ACL execution generation:** explicit
      owner-bound source-free participant Actor intersects existing
      Session Submit/Control and audience with exact canonical Agent
      ACL generation; immutable Input/Control/segment fingerprints pin
      it. Historical no-pin facts readable, fresh authority refused.
      Original Dispatching receipt matches Run and initial segment;
      Prepared/Accepted Control and exact accepted segment/target checked.
      Existing Runtime lock publishes pending Control only after Store
      commit; refused acceptance cannot consume next ordinal. Original
      journal transaction gates new model/tool intents; consistent
      projection/dispatch read checks retain all independent disclosure,
      account and tool constraints. Acknowledge Tool intent before
      publishing factual record; denied intent cannot fabricate an
      interrupted effect. Real group revoke/regrant with unchanged Agent
      revision, stale prepared/accepted controls/input, private source
      release and midflight ACL revocation preserve original paid/tool
      receipts and prevent next effect. Validation: final
      locked/offline Actor 47, Core 103, Store units 12, original
      receipt integrations 26, context flow 29, native executable 2:
      all 219 selected tests passed (+2 ignored). Strict affected
      all-target Clippy, durable/minimal and scoped fmt/diff passed.
      Initial projection regression and segment-size lint fixed;
      optional participant evidence boxed without serde shape change.
      Existing profile warnings/historical Store failures separate.
      No schema bump, broader execution or full workspace claim.
      **Protected inherited context selection:** explicit whole sealed
      inherited prefix or exact inclusive Turn range, original HistoryGrant
      and Agent Derive, no local head override or divergent tail, private
      same actor/Workspace and exact backing evidence. Sealed span aggregate
      membership and individual node digests verified. Immutable optional
      grant/content/manifest pin and original v62 disclosure link retain
      entire inherited closure plus selected original facts and manual-only
      ceiling. Revalidate original scope, base/grant, backing refs and
      manifest reachability on plan/artifact reuse; consistent reads.
      Actual native-source fixture covers whole/range/nested prefix,
      unchanged pin despite local tail, carried context import, duplicate
      and invalid selection, cross-Workspace/shared target refusal, manual
      edit/replay and provider/export denial. Validation: locked/offline
      history 5, context unit 2, context flow 29, Actor owner 47,
      native executable 2: all 85 selected passed (+1 ignored).
      Strict affected Clippy, durable/minimal all-target, scoped
      fmt/diff passed. Prior Actor authority revalidated. Existing
      warnings/historical broad Store failures separate.
      No mixed local/inherited selection, broad provider release or schema bump.
      **Next:** production reviewed physical Process containment/dispatch,
      never-managed ambient first-source authority retirement and other
      independent host gates. Both physical/ambient cases remain held.
      Explicit typed upgrades and semantic startup are covered below.
      Unattributed cleanup custody, broader protected metadata/Views,
      manifest-preserving transfer/export and independent source/provider share policy remain. Raw file/env and arbitrary secret exposure
      remain held; live broker is bounded fixed-challenge only. No arbitrary shell CLI
      or strong Unix backend promoted; nonstandard/overlapping linked
      layouts and unmarked legacy native/Process no-start remain held.
      Broader legacy web/direct-append participant dispatch, general
      shared/source-bearing participant authority and independent
      provider/source disclosure policy remain unqualified. No generic
      shared/forked/participant or non-native execution promotion.
      Complete source-aware Job/Process/extension containment/dispatch, broader Run-hazard reconciliation,
      general multi-source Process policy, other baseline effects, unmarked/ambiguous scratch and
      non-exact partial checkout cleanup, physical authority/production cleanup, never-managed
      bound ambient first-source transition and broader structural cases remain. Configured signing and Git approval loaders, local
      shell minimum, single-link native policy, redacted read/list and history/empty-Auto create +
      empty-baseline task-less restore, logical checkpoint retirement and configured signing
      activation/local binding RPCs, provider-authorized Vault entry metadata,
      independent source identity metadata and explicit local signing broker,
      offline Git capture/restore/exact
      recovery/abandonment, live Git retention verification and narrow
      retired checkpoint/closed Sandbox reconciliation, standalone Git derivation and retained-version
      baseline construction/recovery/abandonment and unused-Sandbox
      attachment/recovery/abandonment, replacement/recovery/continuation
      and exact named/final-source release, plus authenticated Git source setter
      and isolated held-Agent managed attachment/replacement/partial/final release
      and protected empty-layout reattachment are landed; do not repeat.
      Vault maintenance does not require provider activation. Production
      Process dispatch needs an approved consumer, containment, output
      policy and live grants. Raw credentials and interactive brokers
      are outside this signing profile and remain unauthorized.
      Broader provider-specific protected metadata/Views, general physical retention authority/Project retention-admin authorization,
      cross-Domain or broader-than-View cross-Project restore, custom import ACLs, broader source capture/restore authority,
      ambiguous/non-exact or changed-binding cleanup and remaining Sandbox/Vault host RPCs held.
      See [November 27 late comprehensive handoff](../../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md) §5 and CURRENT_HANDOFF for next cuts, limitations and acceptance. Schema v62.
      At that historical cut, verified AW main was `0f9807f4` and dotlink
      main was `85ceccc1`. See [Committed](#committed) for the current AW checkpoint.
  - **19 December, checkpoint retirement (§18.7):** approved release scope
    is current source-Agent Manage only. Defer the optional Project-wide
    grant. Project creation, Domain administration, metadata approval and
    enabling the stdio port do not substitute for Manage. Physical cleanup
    still needs independent authorization. Locked/offline: Store restart, Host
    origin/ACL and stdio writer-transfer tests passed. View could not retire;
    delegated Manage could. Revocation reduced replay to `prior_invocation`.
    Writer transfer blocked fresh deletion, not authorized receipt reads.
  - **14 December, Sandbox setter replay (§§17.1, 25):** match the
    caller's public selection against the original versioned receipt
    before reopening private approval. With approval busy, real Git/stdio
    returned current redacted snapshots for four settled changes without
    disturbing a later attachment. Fresh removal and changed access were
    refused. Offline recovery still needs independent approval. Locked/offline:
    15 CLI, Store and core tests, strict Clippy, format and durable CLI
    passed (two existing reduced-build warnings).
  - **14 December, signing Vault (§§25.5, 28.10):** check the manager,
    Agent, writer, recipient, projection and capacity before reading a
    key on attach. Broker selection and Process launch validate the key
    inside their original authority checks. Wake on committed revision
    changes only. A replaced key blocked a fresh no-op; the settled ID
    still replayed without regrant. Locked/offline: 14 Store, Host and
    CLI tests passed, including live Process revocation and configured
    stdio. Strict Clippy, format and durable CLI passed (two existing
    warnings). No new projection or launch authority.
  - **14 December, Sandbox close and source reads (§§17.1, 25):** stock
    stdio binds close to the caller, ID, canonical Sandbox and optional
    revision in the existing commit log. Replay after separate Git cleanup
    returned the current tombstone; a changed revision or target failed.
    No inferred ID for old closes. Share streamed request hashing with
    checkpoint retirement, source removal and Vault set. Charge each View's
    encoded size, not another full page. Store, CLI, protocol and real
    Git/stdio checks passed (17), including escaped output at the wire limit.
    Strict Clippy, durable CLI (two existing warnings) and format passed.
  - **14 December, Git capture replay (§17.1):** the stdio port had
    fingerprinted the resolved Agent for `.`. Keep the original selector
    in the ordinary checkpoint fingerprint. Resolve only on a fresh
    request; pass the canonical Agent from the Store boundary to the
    physical approval. Replay rechecks View and the current Project.
    Offline inspection/abandonment must name that exact canonical Agent
    even for a contextual request. No alias inferred for older receipts.
    Locked/offline: four Store tests plus CLI Git lifecycle/metadata,
    native stdio and Host Git recovery passed (8 distinct). Reconnect
    with another current Agent and no config returned the same checkpoint;
    changing selector or Project failed. The lifecycle first exposed a
    stale cleanup expectation after `68424ab7`: switched to explicit
    maintenance and proved the original removal IDs replay after
    reattachment. Strict Clippy, durable CLI (two existing warnings)
    and workspace formatting passed.
  - **14 December, authenticated Sandbox source removal (§17.1):**
    The original stdio Git fixture accepted `binding:null` under the ID of a
    previous replacement. Reproduced before the fix; both directions now
    refuse without modifying the checkout. Resolve attach/replace receipts
    and keyed removal intents in one caller namespace. Commit the local
    intent and fresh source leases together before physical cleanup. Replay
    requires the exact Sandbox, name, revision and original release event.
    No new ledger or migration. Historical unkeyed facts remain available
    for explicit maintenance, not proof of an RPC identity.
    Cold Git restart after lost publication refused both duplicate and
    fresh RPCs; explicit maintenance reconciled the original release.
    Locked/offline: 11 passed (stdio, Host, Store, native RPC), strict
    Clippy, durable CLI and format passed (two existing reduced warnings).
  - **14 December, retained cleanup hazards:** match one immutable
    retired checkpoint and anchor set, closed Sandbox layout, or open
    Sandbox revision and exact Applied release recipe. Stream owning rows
    only for outstanding cleanup families. Duplicate, missing or incomplete
    matches block globally. No new cleanup grant, retry or receipt.
    Real Git: after named release and checkpoint publication faults and
    partial closed-Sandbox cleanup, fresh owners withdrew an unrelated
    driver but refused compatible Git replacement. Original recovery
    preserved sibling edits and user work. Locked/offline: 3 Host and
    13 Store passed; strict affected Clippy and workspace format passed.
  - **14 December, interrupted Tool and Graph hazards:** share the original
    closed-Run and Input checks with reconciliation. Match lease holder,
    journal claim and terminal evidence, exact Agent/Sandbox and complete
    binding digest and scopes. Cold Git Actor fixtures refused compatible
    Git replacement, withdrew an unrelated driver and still recovered
    the original direct Process and Graph node. No physical settlement by
    inference. Unattributed cleanup/release leases still block globally.
    Locked/offline: 17 tests (13 Store, 3 Host, 1 Actor; Actor rerun after
    factoring), strict Store/Host/CLI Clippy and workspace format passed.
  - **14 December, protected source View:** select `aw.source_metadata`
    by exact handle on the SQLite host's opening registry. A sibling
    wire renderer of the same type gets no disclosure; Agent reads
    select neither. Original approval lease, snapshot checks and inline
    compatibility retained. Six checks passed (incl. real Git, configured
    stdio, Vault and bounded failure isolation), strict CLI Clippy,
    durable/minimal builds and workspace format.
  - **14 December, attachment hazards:** extend exact attribution to
    unresolved attachments and replacements. Verify the original unpublished
    layout and ordered bindings, fence old and incoming drivers, and rebuild
    first-source layout scopes from digest-checked paths. After publication
    faults, cold owners withdrew an unrelated definition but refused Git
    replacement. Both original claims still recovered. Active, raw, partial
    or ambiguous leases still block globally. Locked/offline: 13 Store tests
    and the real Git Host lifecycle passed, plus strict Store/Host Clippy,
    workspace format and scoped diff.
  - **13 December, construction hazards:** unrelated driver maintenance
    requires every outstanding source lease to match a complete unresolved
    capture, restore or standalone construction. Rebuild the exact scopes
    from the immutable claim and current receipt; verify one owner, Store
    generation and every hazard. No schema change, lease transfer or recovery
    effect. Active, raw, attachment and ambiguous custody still block globally.
    Cold capture allowed unrelated withdrawal but refused a different scope
    under the same preparation ID and count. Incompatible recovery remained
    blocked. Real Git restore still refused replacement of its own driver.
    13 Store tests and the Git Host lifecycle passed locked/offline; strict
    Store Clippy, workspace format and scoped diff passed.
  - **13 December, SourceDriver compatibility:** every registration supplies
    effect-free retained-artifact validation. The Store checks actual bindings,
    checkpoint anchors, managed cleanup recipes and unresolved descriptors with
    their original inputs at startup and before use. A semantic refusal degrades
    the dependency without replay. Upgrades require explicit support for the
    predecessor type and configuration. A mismatched cross-type candidate left
    the old handle and revision intact; an exact candidate published once.
    Cold Git reopen rejected both an invalid locator and a valid locator for
    the wrong checkout before planning. Unrelated sources stayed usable.
    32 distinct locked/offline tests passed across Store, Core, Host, Git and
    CLI (including the SQLite fault fixture), plus strict affected Clippy,
    workspace format and scoped diff. Repeated 13 Store tests after final
    receipt-shape checks. No migration or change to mutation exclusion.
  - **2026-12-11, SourceDriver maintenance after cold reopen:** reopened the same private Store under `owner.lock` with freshly registered compatible driver definitions. An unresolved source mutation had no enumerable driver pins, yet the Store refused both replacement and removal of an unrelated driver. Recovery with a different request ID failed. Only after the original set/request was recovered and explicitly settled did removal succeed at the unchanged registry revision. Maintenance, complete-set barrier and incompatible-binding restart tests passed 1/1 each; strict Store all-target Clippy and scoped format/diff passed. Store/registry qualification only: no driver effect replay, production proof of physical settlement, or new maintenance authority.
  - **Source Turn recovery with the Queue vault offline (#137):** after exclusive Store reopen, `reconcile_native_turn` verified the original journaled but unclaimed read. With the original master key offline, cleanup returned `Error::Io(_)`, but the Queue was already `Inspected` and a parked local status reader saw the Agent revision advance once. No replacement key appeared; the ciphertext remained. After restoring the key, exact reconciliation unlinked that item with `changed=false`. The immutable failed Turn, sibling pending Input, Sandbox and Git index remained intact. The shared `reconcile_source_turn` path signals only after a changed commit and opens existing custody only for cleanup. `job-3914-1620`, `DL200_RECOVERED_SOURCE_CUSTODY_EXIT=0`: 3/3 locked/offline (original source Actor lifecycle, staged Input Send/wake, offline Notice ACK); strict Store all-feature/all-target and CLI library/tests Clippy, scoped format/diff. The missing-key fault was exercised for the native read, not all Process or Graph effects. No new recovery authority, cross-process wake, physical containment proof or effect replay.
  - **Grouped source recovery (#119, `d5d92d62`):** `job-3914-1500` exited 0; 13/13 locked/offline tests passed. Four Git fixtures covered exact clean/dirty capture (including gitlinks), restoring the captured tree without exposing the synthetic HEAD, and reconciling an interrupted derive without replay. Seven Store tests covered checkpoint capture/restore/restart (4), named construction dependencies, complete-set mutation barriers and exclusive driver maintenance with unresolved custody. Both private stdio fixtures passed: configured construction/retention and, with `sqlite3` and explicit `--ignored`, recovery/abandonment of the original encrypted empty-baseline task. Strict Clippy passed for the Git source driver, Store and CLI stdio test. No production code changed. This qualifies local recovery under the existing approvals, not broader source-bearing/cross-Domain authority, Project retirement grants, Vault dispatch or physical containment.
- [x] **Phase 4** — Jobs consume the store-local position/cursor/projection helpers with
      their own high-water and ancestor-fenced tree traversal.
  - **Agent state after failover (§§17.1, 28.4–8):** bound edits, admission,
    ACL changes and close require the origin Actor's original writer epoch,
    independently of target authority. Returning the writer no longer revives
    a stale stdio port. Transfer during routed close left the request ID
    unused; settled replay still checks current View. 10 focused Store,
    Host, CLI and attached Control tests passed.
  - **Graph continuations (§5.4):** direct Agent and Turn child pages
    verify the original host publication before treating a missing Job
    as retired. An empty replacement manager on the same Session and
    branch had returned false EOF. Actual expiry skipped the remaining
    Nodes and reached the next Graph at the original cut. Locked/offline:
    57 adapter, 8 journaled/attached CLI and 6 Store tests passed,
    including hidden-ancestor pruning and registration changes.
  - **Staged Input permissions (§§15.7, 28.9):** reuse current target
    permissions and Turn bounds across each batch, never across transactions.
    Mixed Send required Submit alongside Control; losing group Manage blocked
    deletion and publication of another user's draft despite retained View.
    Locked/offline: 5 Store and 5 CLI tests passed.
  - **Staged Send after View withdrawal (§§15.7, 28.9):** live binding,
    publication and receipt reads still require current access. The
    original owner can settle an unpublished control against its exact
    locator and selection without disclosing it. Regrant exposed the
    original Unknown, not a retry. Closing blocked a bound follow-up
    without consuming either draft or adding a Queue item.
    Locked/offline: 4 Store and 3 CLI integration tests passed.
  - **Child and tree cursors (§5.4):** direct Agent/Turn and tree pages
    resume by publication descending, canonical ref ascending. The sealed
    key pairs the publication with the original finite reservation or
    delegation admission. Resolve refs independently of the last row's
    exposure projection and View. Recheck each ancestor's exact edge and
    View; prune the hidden subtree. Resuming inside a Graph still requires
    that exact publication. Store row seals are 70 characters for children
    and 156 for Agent trees; the public cursor limit stays 512.
    Locked/offline `job-3702-650`: 50 passed (15 Store unit, 20 Store
    integration, 11 adapter, 4 journaled Jobs). Covered equal-position
    merge and boundary comparisons, missing projections, revoked ancestors,
    restore and late admission. Actual creation/publication commits remain
    distinct; no invented log entries or legacy Turn reconstruction.
  - **14 December, Jobs disclosure and mixed cursors (§§5.4, 24.2–7):**
    - Recheck the active Domain user principal for Agent access and
      inherited HistoryGrant disclosure, including group paths. Seal the
      same live group revision that authorized the reader. Project role,
      roster and harness authority stay separate; no enrollment on read.
      Bound the shared manifest frontier when scheduling nodes, deduplicate
      pending work and reuse prepared statements through the walk.
    - The native finite reservation seek now filters each owning Agent
      under the same snapshot as the caller. Mixed rows check the exact
      Project and owner, not merely View on the projected Session. The
      Agent-position lookup checks the original ref in that snapshot.
    - Mixed-root cursors retain the publication position and exact
      Project-relative canonical ref, fixed-width and encrypted. Seek
      position descending, ref ascending, with the original Store cut,
      caller View and optional admitted writer epoch. No cursor adoption
      after caller revoke/regrant or writer transfer. Distinct raw seeks
      still order by reservation. Actual publications have unique
      positions; no synthetic tied commits, schema change or legacy
      Turn reconstruction.
    - Locked/offline: after fixing a missing test trait import, 55
      Store unit and 28 integration tests passed, including rebuild
      catch-up, ancestor withdrawal and the 4,097-fact manifest. Kept
      Project membership separate from Agent View; the overlapping
      rerun passed 18 Store unit, 4 integration and 2 CLI library tests.
      Five of six journaled Jobs cases passed. The original padded
      root key put a row plus continuation over 512 bytes. Encode the
      Turn number with its decimal width instead of padding a third
      handle. No increase to the output budget.
      Corrected focused rerun (`job-3702-455`): 7/7 passed (4 Store,
      1 CLI library, 2 journaled Jobs), including the 512-byte listing
      and foreign-manager continuation. Workspace formatting and scoped
      diff passed. No full workspace rerun for this change.
  - **Group creation and Domain authority (§§17.1, 24.6):** native
    [`group_create_host`](../../docs/SDK.md#recover-a-group-after-a-lost-reply)
    binds the stable caller and envelope ID to one indexed creation fact.
    Compare exact Domain, name and user-ref set before fresh admission.
    Replay returns only the original principal, even after deletion, or
    `None` after disclosure loss. New group writes require Domain authority.
    Principal/group lookups no longer enroll callers; default provisioning
    cannot reactivate revoked membership. The unkeyed local constructor
    can bootstrap the first Domain in the same transaction on an empty
    Store without a selector. No new schema, transport, group Event API
    or replay guarantee for that adapter.
    Initial locked/offline `cargo test -p aw-store --all-features --lib
    --test resources --no-fail-fast -j 2`: 374 library and 33 resource
    passes, six Turn history failures on first-use creation. After the
    bootstrap fix, 51 affected tests passed: 44 Store library, 4 resource
    and 3 CLI library cases. Includes all six regressions, Store reopen,
    revocation and quorum loss. Strict Store Clippy (`--all-features
    --all-targets -- -D warnings`), workspace format and scoped diff passed.
    No full workspace rerun for this change.
  - **14 December, pending Job disclosure (§§6, 24.5):** device and
    OIDC binding changes, applied identity snapshots and Workspace
    archive signal the existing local Store wake after commit. Compare
    origin and target independently; reuse the same View and harness
    check for identical refs and the same ceiling for identical Sessions
    within a read. No cache across transactions or Agent revision fanout.
    Linking OIDC and archiving the origin Workspace each woke a parked
    cross-Agent read with `Stale`. The archive hid the target harness;
    a source requester's device change invalidated a retained Turn
    version. Repeating verification sent no wake. Locked/offline
    `cargo test -p aw-store --all-features --lib --test resources`
    with observation, OIDC, auth session, harness binding and replica
    identity filters: 14 passed. Strict Store Clippy (`--all-features
    --all-targets -- -D warnings`), format and scoped diff passed.
    No cross-process wake or finite-wait change.
  - **14 December, Job read authority (`297f651f`, #186, §§6, 24.5, 25.1):** native
    Agent/Turn status and versioned reads share one Store projection.
    Group withdrawal woke both pending readers and denied access without
    advancing Agent rev. No owner Queue details for a group viewer.
    A Store-only title edit woke the revision reader; an unrelated edit
    did not finish it. Finite waits unchanged. Resumed locked/offline gate:
    43 passed (12 CLI, 7 Jobs, 11 Store, 13 Control), strict Clippy,
    format and durable CLI passed (two existing reduced-build warnings).
  - **14 December, model Agent constructor (§§17.1, 19.1):** verify
    parent binding and read the original ToolCall receipt before account
    selection or history resolution. A canonical ref could not replace
    `.`. After account withdrawal a new call failed; the original still
    returned the first child answer with no additional allocation or
    inference. No-fork hashes are unchanged. Older resolved-only fork
    hashes cannot authenticate a literal selector. Shared binding
    conversion carries identity, not execution authority. Locked/offline:
    39 Store and CLI tests passed, including delegation, Graph, history
    and legacy Event cutover. Strict Clippy, format and durable/minimal
    CLI passed (existing reduced-build warnings).
  - **14 December, staged Send and retries (§§15–17):** full-plan host
    calls bind origin and literal selector. Recheck both Views, the exact
    live Agent, Store, writer and ordered selection. Missing selected
    ciphertext rolls back transfer. A failed remaining-plan read cannot
    withdraw an accepted steer; withdrawal requires both original facts
    still Prepared. Cancellation before the journal boundary did not
    prove application. Direct Store and keyed Control keep their own
    receipt semantics. Locked/offline: 33 Store, CLI and host tests passed,
    including both concurrent fault fixtures. Strict Clippy, format and
    durable CLI passed (two existing warnings).
  - **14 December, draft custody (§§15–17):** Add/Edit/Delete share one
    writer transaction. Check the whole batch, authority, lifecycle, plan
    revision, capacity and placement before writing ciphertext. A failed
    write discards earlier unpublished items; never unlink on an ambiguous
    commit. Wake readers after publication, not replay. Locked/offline:
    29 Store and host tests passed, including invalid placement before
    first key creation and stale edits, close and replay with the vault
    offline. Strict all-feature Store Clippy and workspace formatting passed.
  - **14 December, close admission (§§17.1, 28.7):** stock stdio and
    `Agents::close_keyed` record the caller's request with the admission
    fence. Only the winner contacts the live owner. Retries observe
    authorized state or an opaque acknowledgement, never reissue
    cancellation. Only `closed` proves settlement. Locked/offline: 31
    Store, service, CLI and Control tests passed, including racing
    admission, blocked settlement, routed close and withdrawn View.
    Strict Clippy, formatting and durable CLI passed (two existing warnings).
  - **14 December, Agent state replay (§17.1):** stock stdio and
    `Agents::change_keyed` bind edit, admission and access changes to
    caller, operation, ID, origin and literal request. Even a no-op hold
    cannot undo a later reopen. Fresh changes check the current writer;
    replay returns current authorized state or an opaque acknowledgement.
    Control CAS and unkeyed native calls stay separate. Locked/offline:
    24 Store, service, CLI and host Control tests passed, including
    restart, self-revocation and native source admission. Strict Clippy,
    formatting and durable CLI passed (two existing reduced warnings).
  - **14 December, taskless Agent publication (§17.1):** a stable request
    ID on the bound host API had fenced earlier task custody but was
    otherwise discarded. Record taskless publication atomically with
    the Agent, using the same indexed construction receipt as a
    metadata-only restore. Keep the literal history selector and exact
    Sandbox. Control operation keys, historical task evidence and
    calls without a bound request ID retain their separate semantics.
    Historical taskless publications without IDs cannot be identified
    retrospectively. An Applied receipt never proves activation.
    Locked/offline: 9 Store tests, the CLI activation fixture and all
    13 host Control tests passed. Restart returned the edited original;
    selector and task changes refused. Two failed activation attempts
    published one idle Agent without inference. Strict Clippy, durable
    CLI (two existing warnings) and workspace formatting passed.
  - **13 December, indexed ownership:** host exact reads, mutations and
    list cursors seek the published key and verify the original Agent in
    one indexed join. Lookup never falls back to a scan. Direct reads
    snapshot access with state; Project paging seeks the creation tuple.
    A wrong candidate failed despite View on both Agents. The v37 disk
    fixture's second connection saw v37 but could not write during seeding;
    rollback retained v37, commit exposed v38 with both branches and ACLs.
    Separately, current-schema backup/restore recovered the exact Held
    snapshot and fenced the old handle. Store 68 library + 10 integration
    tests passed locked/offline, including projection catch-up, cursor
    resumption, ancestor withdrawal and Event disclosure. Strict Store
    Clippy and scoped format/diff passed; no new schema or wait change.
  - **2026-12-13, disclosure scale and traversal:** charge source input work
    before deduplication or creating a ceiling, bound unique roots per walk,
    seal each Session/policy revision once and hash borrowed fact references.
    The owner fixture retained 4,097 reachable facts under one private root.
    Incremental union wrote only one branch and its two edges; a second user
    was denied. Over-budget input left no ceiling. Locked/offline Store 61/61:
    history/exposure 51 (including rebuild and Turn disclosure), tree/mixed 8
    (including ancestor withdrawal and post-cut admission), materialization 2.
    Strict Store Clippy and scoped format/diff passed. Existing Store-local
    pager retained; no guessed legacy Turn, cursor or finite-wait change.
  - **2026-12-11, mixed-root publication order:** fixed-cut `jobs_list` pages rank a finite Job by its original publication commit, not its earlier reservation. Root/child queries use the same bounded first-closure probe. An old cursor omitted the late publication; fresh one-row pages returned Job → intervening Agent → original Agent. The separate raw Store seek retains reservation order. Current View, foreign manager, writer and Store generation fences remain. Locked/offline: mixed Store 3/3, exposure 12/12, Agent tree 4/4 (including hidden parent with directly visible grandchild), children 17/17, Turn tree 2/2, journaled foreign-manager consumer 1/1; strict Store all-target Clippy and scoped format/diff passed. No schema change or cross-store traversal. This does not close the rebuild/swap or all Phase 4 gates.
  - **2026-12-11, Agent exposure rebuild/swap:** compare the private replacement and projection in one read transaction. The final immediate transaction accepts it only for the same Store/restore generation and commit tail; a newer tail makes it recompute from the original Agent owner before replacing any rows. The Store fixture created a third Agent and published a previously reserved finite Job after the two-Agent snapshot. Both remained at their original positions, the earlier Agent state and finite exposure survived, and repair emitted no commit. Final interleaving 1/1, exposure suite 12/12, mixed Store pages 3/3 (including restored-generation cursor refusal), named backup fixture 1/1, strict Store Clippy and scoped format/diff passed. No new index, generation table or online service. This qualifies the Agent projection swap, not every Phase 4 surface.
  - **Native revision waits (§§6, 12, 27.2):** model `rev` selects
    compact status from the original Agent (including Turns), Process
    or Graph owner. Compare after subscribing; recheck the original
    registration, grant and disclosure before release. Both transitions
    and control reservations signal the Job watch. Output alone does not
    advance rev. Without `rev`, finite waits still observe settlement;
    journal uncertainty returns promptly. Snapshot `after` compares
    visible data, not native control reservations.
    Locked/offline: 27 focused tests passed, including a running Process
    woken by stdin alone, a stale Graph revision, journaled Turn status,
    group withdrawal, cancellation, and unchanged attached SDK/MCP status.
    Scoped formatting and diff checks passed.
  - **2026-12-11, Graph construction under node ownership:** direct `batch`, operation routing and the original `JobHost` Graph preparation all reject inherited node contexts. The actual node context could not prepare another Graph while a descendant held its lease or after the node settled; a retained context is not independent admission. Standalone Process work still held the scope until terminal. The journaled CLI fixture ran a Graph Agent and its depth-two child under one budget without advertising `batch` to either; after settlement a separate parent Turn ran its own read Graph. The positive case is the already-authorized parent, not a new grant to a child. Five named local fixtures passed, strict adapter/CLI Clippy and scoped format/diff passed. No new manager, grant, scope, or wait semantics.
  - **2026-12-11, inherited Turn without ghost Jobs:** the journaled source published a real two-node read Graph, then forked sealed history. The source could page its original Graph and Node. The group viewer could read the same immutable fact through destination `t:1` without source attribution; both children and tree were empty. The source cursor did not work at the destination, direct source traversal was denied, and neither node’s output was read or acknowledged. Extended sealed-timeline and local Turn-tree fixtures 2/2, strict CLI test Clippy and scoped format/diff passed. Qualification only; no reader, runtime or grant change.
  - **2026-12-11, conditional Agent observation:** native Agent/Turn `jobs_get` with `after` uses `get_snapshot` → Host `status_snapshot` → Store `observation_watch`. An edit committed after subscription but before the first authorized read returned immediately on that read. The Session/branch title setter now signals the same Store watch after commit; an already parked comparison returned the edited title before its 30s deadline. Revoking View while parked denied the reread; regrant did not revive the old version. Full journaled Jobs target at `7d2b480`: 22 passed/1 existing ignore. After the fix: Store conditional comparison, journaled Turn consumer and separate numeric revision waiter passed 1/1 each; strict Store all-target Clippy and scoped format/diff passed. No polling, extra notifier, output grant or native finite-wait change. Other processes may still require the deadline reread.
  - **2026-12-11, Store-local tree traversal:** two independent Stores each published a Graph under Turn 1 for the same principal and filesystem root. The router refused the other Store's live manager; the peer's canonical Turn was unavailable locally, and neither Store accepted the other's tree cursor. The peer resumed its own cursor at the original node without reading or acknowledging output. The fixture checks canonical Graph provenance separately from the local `j:…/n:1` display ref. Journaled Jobs: 22 passed by default; the separately built SDK consumer passed the 23rd (lost-ACK binary copy) explicitly. Original Store delegated-edge proof 1/1, strict Jobs test Clippy and scoped format/diff passed. No runtime change, federation or change to finite wait behavior.
  - **2026-12-11, staged Input Send wakes Agent status:** a parked status reader timed out at the fixture's three-second bound even though the follow-up Send had committed. Signal the existing Store watch after the queue, Agent revision and Applied receipt commit together. The same reader then saw queued count 0 → 1 and one revision increment, with no active Turn. An already prepared competing Send could not enqueue another item. Staged input replay, conditional observation, journaled Jobs branch/Turn attribution and uncertain host Send tests each passed 1/1; strict Store all-target Clippy and scoped format/diff passed. This does not claim execution, wake another process or change finite Job waits.
  - **Jobs tree continuation after ancestor regrant (#127):** a one-row Store page returned the parent with the grandchild next. After parent View was revoked, direct status still returned the grandchild under its own View, without a parent ref. The tree skipped to the older sibling. A new finite Job then published under that sibling; after parent View was restored, continuing from the **sibling’s** cursor returned only the oldest original Job. A fresh traversal included the restored subtree and both post-cut publications. `-1550` correctly refused an attempted sibling Turn before its original delegation was marked running; the fixture now uses the normal transition. `job-3914-1551` exited 0: Store tree 5/5, adapter tree 6/6, journaled CLI tree 1/1, strict Store test Clippy and scoped format/diff. The grant toggles ran at the Store boundary, not on a remote client. No runtime, cursor-format or access change.
  - **2026-12-11, direct Actor queue and Control status:** direct queue activity and Control mutations signal the existing Store watch after commit. A parked Turn reader saw `waiting` on its exact enqueue; a sibling claim changed the observed Agent to `blocked` without changing its queued count of two. A parked running Turn reader saw `cancelling` on the durable Prepared intent, before Runtime delivery. Reopening did not authorize applying or replaying that intent. Queue attribution, Control restart, encrypted queue restart/writer CAS and live owner cancellation each passed 1/1; strict Store all-target and CLI Jobs-test Clippy plus scoped format/diff passed. The first build lacked a fixture trait import; after three passes a missing incremental object interrupted the CLI lib build. The outstanding test and checks passed on an unchanged-code retry. No queue claim, ACK, execution, or cross-process notification is implied by waking a status reader.
  - **2026-12-11, grouped local Jobs qualification (`081f0bd`):** 145/145 passed, none ignored: canonical model surface (1), full native `job_tools::tests` module (121), and CLI `jobs_list` target (23). The last ran with `--include-ignored` and the separately built `copy_finite` client: it resumed binary output after losing the original ACK reply. Coverage includes tree continuation after authority changes, cancelled reads without delivery credit, and uncertain Send without resubmission. Strict adapter all-target and CLI Jobs-test Clippy passed. The configured surface omits the retired Job names tested. Legacy Queue/hold installers are now test-only (`src/lib.rs`); recovery still reads their receipts. Local Linux only; no production change.
  - **2026-12-11, persisted holds (§§28.8, 28.11):** put canonical admission on hold during a Turn with an armed legacy pause. The current Turn settled normally. After cold reopen, canonical `open` did not release the legacy intent. With canonical admission held again, releasing that exact settled intent did not admit the next Actor Input or create a Prepared fact. Only after explicit canonical reopen did the same Input reach Prepared. The separate crash fixture kept an uncertain pause armed. Four Store tests passed (settled restart, uncertain restart, writer/owner release and host admission), plus strict Store all-target Clippy and scoped checks. This qualifies coexistence on Actor Input admission, not removal of either owner, a new Turn dispatch or automatic migration.
  - **2026-12-11, ordinary journal Turn admission (§28.8):** check the Agent owner's current lifecycle and admission when committing any fresh SQLite Turn, not only a Turn with a selected harness. A previously selected journal passed preflight; a later hold refused its start without changing the Agent snapshot or consuming Turn 1. Explicit reopen let the original Agent complete Turn 1. After close, another prompt made no provider call and did not consume Turn 2. Six named tests passed: retained journal, stale handle, branch Turn IDs, independent legacy pause, first Turn through shared Control, and configured native source stdio. Strict Store all-target Clippy and scoped checks passed. This is the final Turn-start fence, not a claim about earlier Prompt callbacks, Input acceptance or active Turn cancellation.
  - **2026-12-11, Actor Input acceptance and dispatch (§28.8):** the Store rechecks current admission in the same transaction as `Prepared → Accepted` and `Accepted → Dispatching`, including source-free Inputs. A hold at either transition preserved the original fact and Agent snapshot. After explicit reopen, acceptance woke a parked status reader with one new Agent revision and no active Turn. A later hold did not prevent recording `Dispatching → Unknown`; opening admission did not clear that hazard. Six named locked/offline tests passed: transition CAS/wake, cold reopen without replay, independent legacy pause, original Actor Turn, participant withdrawal and native-source stdio. Strict Store all-target Clippy and scoped checks passed. This covers durable transitions and a process-local wake, not Runtime delivery, automatic replay or cancellation of active work.
  - **Live mailbox on a known admission hold (§28.8):** before the fix, a held drive was denied but consumed the live claim: after reopen the owner required inspection. The Actor now checks the original owner, writer, branch anchor, participant (if any) and Agent admission before claiming Runtime mail. `exact_sqlite_accepted_input_drives_one_original_agent_turn_and_receipt` kept the same Accepted fact and held Agent snapshot, with zero provider calls. After explicit reopen, one drive of the same message produced Turn 1 and its receipt without resubmission. Eight named locked/offline tests passed: original Actor, participant withdrawal, cancelled dispatch, web driver/account, transition CAS, cold restart, Host Control and native-source stdio. Strict Store all-target and CLI lib/tests Clippy plus scoped format/diff passed. This read is not a reservation across races: dispatch and Turn start still recheck; cold or uncertain work is not replayed.
  - **Delegated Agent close and settlement:** the Store resolves the child branch from the recorded parent relation before a close request, receipt replay or terminal settlement. A sibling history fork could not receive the child’s close or settlement; the refused requests recorded no close intent and left one active allocation. On the original branch a parked Viewer saw `closing`, then `closed` on legacy settlement, each one revision later. Exact close replay added no revision, the sibling snapshot was unchanged and the root released the active allocation once. Notifications use the original process-local Store wake after commit. Locked/offline: Agent tree 5/5, relation and cold restart 1/1 each, shipping stable-Agent continuation/close and active-Turn cancellation 2/2; strict Store Clippy and scoped format/diff passed. No new close authority, rollback of a settled Turn, cross-process notification or change to finite Job waits.
  - **Visible parent shorthand (`^`):** native Jobs and model history-source navigation read the exact current Agent snapshot’s `parent_agent_ref`, not its Session’s delegation. Native `jobs_get("^")` reached the original parent without a live child route. A history-only sibling in the same Session had no parent; a child-only Viewer could not resolve the alias until separately granted parent View. Target access and history-source restrictions still apply. Locked/offline: delegated Jobs tree, settled-Turn observation, canonical model history replay, immutable-parent Turn page and bound source navigation each passed (5/5); strict CLI Clippy and scoped format/diff passed. No change to attached canonical refs, control grants or Store schema.
  - **Direct-parent Jobs controls:** parent-to-child `jobs_send` checks the receiving Service’s exact child branch before queue replay or capacity reservation. `jobs_cancel` uses the same Store relation, including for an already-terminal child. The shipping stable child continued on its original allocation, closed and returned `unchanged` on repeat. Its history-only sibling was refused by the relation check while the child was running and by terminal cancel after close; the fork snapshot was unchanged. Locked/offline: stable continuation/close and active cancellation 2/2; Store lifecycle/wake, delegation budget and parent relation 3/3; strict Store and CLI Clippy plus scoped format/diff passed. The sibling send gate was checked at the shared Store lookup, not via a second live worker. No new control authority, queue transaction, budget format or recovery rule.
  - **Direct Queue writes after admission (#139):** the common enqueue path checks the original writer, recipient, lifecycle, optional Agent revision, request identity, capacity, sequence and any foreground selection before opening the vault. A stale first Send did not initialize the master key. After restart with the original key offline, a duplicate enqueue and stale host edit returned their respective conflicts; an exact pending edit returned `Error::Io(_)` and left the original receipt untouched. Restoring the key allowed the original text to be claimed without model dispatch. `job-3914-1631`, `DL200_QUEUE_WRITE_ADMISSION_EXIT=0`: 8/8 locked/offline (five Store Queue regressions, close/hold, direct host Send/cancel replay and uncertain staged Send), strict Store all-feature/all-target Clippy and scoped format/diff. No new claim, automatic retry or cross-store atomicity; the offline fault was tested at the Store, not injected into a live host Send. Legacy model disposition and prepared construction custody are separate paths.
  - **Legacy model Queue disposition and offline cleanup (#140):** the original writer validates the current Dispatching Input, earlier enqueue Tool receipt, once-per-Turn limit and exact Pending revision before touching ciphertext. With the original key and items offline, a stale update conflicted; an exact update failed with I/O and left the fact intact. An authorized delete then returned I/O **after** committing `Deleted` and its disposition marker. Another write from that Turn conflicted. After restoring the vault and reopening, the original fact was `Deleted` at revision 2; the owner sweep examined and unlinked exactly one item, retaining the sibling user Input and its ciphertext. `job-3914-1636`, `DL200_MODEL_QUEUE_CUSTODY_EXIT=0`: 11/11 locked/offline (two Store disposition tests, three enqueue provenance tests, close/hold, five CLI model-effect/Actor tests), strict Store all-feature/all-target Clippy and scoped format/diff. Missing custody was injected at the Store boundary, not during live model execution. This does not expose legacy verbs on the sealed Jobs surface, replay an uncertain Tool, or retire compatibility state.
  - **Pending Queue edits during close (§§28.7–8):** host and legacy model replacement now check the stored recipient branch’s lifecycle inside the Queue revision transaction, as fresh enqueue does. With admission held, the owner edited a Pending item from revision 1 to 2. After close began, the exact-revision host and model edits both failed; the original Queue fact, saved private payload, closing snapshot and independently Dispatching Input stayed intact. Explicit deletion of the unclaimed item still retired its payload. Locked/offline: close/hold regression, two model dispositions, encrypted edit, restart/claim barrier and staged-plan freeze passed (6/6); strict Store all-target Clippy and scoped format/diff passed. No new grant, close-driven deletion, change to active Turn settlement or claim about physical erasure.
  - **Exact Turn for steer/interrupt (§28.9):** Store preparation and positive acceptance now compare the canonical target with the branch’s journaled running Turn in the writer transaction, for owner and participant requests. During Turn 1, an owner request naming Turn 2 was refused; correcting the ref under the same request ID produced `Prepared`. After settlement, acceptance failed both while idle and during Turn 2, leaving the original receipt available for explicit rejection. Both Turns completed with one local fixture invocation each. Locked/offline: Store target regression 1/1, original Runtime steer/interrupt 2/2, participant control/revocation 4/4 and uncertain Send 1/1; strict Store Clippy and scoped format/diff passed. No retarget, automatic retry, new grant or change to settlement of an already-accepted segment.
  - **Close fences same-Turn steer custody (#136, §§28.7–9):** the original Store checks lifecycle alongside the exact running Turn at preparation and positive acceptance. Preparation uses the same writer transaction for authority, audit capacity, bounded vault write and receipt publication. An idle request left no master key. Holding admission during Turn 1 allowed preparation and acceptance; after close began, fresh preparation and acceptance of the earlier `Prepared` both failed. No late receipt appeared. The owner could still reject the prepared request and mark the earlier acceptance `Unknown`. `job-3914-1613`, `DL200_CLOSING_STEER_EXIT=0`: 11/11 locked/offline (two steer unit tests, two Store Turn/settlement tests, two Runtime same-Turn controls, four participant controls, one uncertain Send), strict all-feature/all-target Store Clippy and scoped format/diff. Close was injected at the Store boundary, not during a live Runtime delivery. No cancellation, replay or physical cleanup inferred.
  - **Steer receipt settlement (§28.9):** Turn finalization considers only the latest immutable fact per request before matching `Accepted` to the original journal. In one cancelled Turn, both a steer and an interrupt had matching segments. Before the fix, finalization replaced the steer’s newer `Unknown` receipt with `Applied` at the same revision. After the fix, its note and revision survived; the accepted interrupt became `Applied`, and a read-only audit count found exactly one `Applied` row after repeated finalization. Locked/offline: mixed-receipt regression 1/1, shared Queue selection 5/5, Runtime steer/interrupt 2/2, uncertain Send 1/1; strict Store Clippy and scoped format/diff passed. No uncertainty reconciliation, journal rewrite, payload replay or retroactive repair of old receipts.
  - **Steer audit capacity for overlapping requests (#125, §28.9):** before writing `Prepared`, count the Session’s immutable records plus the longest remaining path of each current receipt (`Prepared`: two more; `Accepted`: one). A new steer needs three slots. With the same Store transaction scaled to eight records, two pending requests refused a third, even after one was accepted. Rejecting the other freed exactly enough room. Both accepted requests could still record `Unknown`; at eight records both remained readable, a fresh request had no fact, and a duplicate ID still conflicted. `job-3914-1536` failed the pre-fix refusal assertion; `-1539` exited 0, 6/6 (capacity, exact Turn, factual settlement, live steer/interrupt, uncertain staged Send), strict Store library/test Clippy and scoped format/diff. The production limit stays 4,096. This reserves audit space, not Turn or delivery authority; no pruning, reconciliation or repair of already overcommitted histories.
  - **Actor Control audit capacity (#126):** unlike steer, the existing Control owner refuses new admission while any prior `Prepared` or `Unknown` still needs inspection. Reserve three records for a new Control (`Prepared → Unknown → Inspected`) before recording intent. On an active Turn with its original Dispatching Input, `Unknown` blocked a second cancel. After explicit inspection, two free slots still refused that cancel without recording it; three admitted it and both inspected receipts fit in six records. `job-3914-1543` failed the pre-fix two-slot assertion. Corrected `-1544` exited 0: 6/6 (scaled boundary, restart without replay, exact Input/Store cancel, original writer, live cancellation and revision-fenced replay), strict Store library/test Clippy and scoped format/diff. The production cap remains 8,192; no change to replay, effect authority, inspection semantics or already-full histories.
  - **Steer payload custody (§28.9):** the host-only read checks the active Session writer and exact current `Accepted` fact before opening the existing vault, holding the writer fence through decryption and digest verification. With the disposable vault moved aside, a changed revision returned a receipt conflict and the exact receipt failed without initializing a replacement. Moving the same vault back restored the exact read. Historical acceptances could not read either the `Unknown` steer or the `Applied` interrupt. Locked/offline: expanded mixed-receipt regression, missing-master SecretStore, missing-master Queue restart and uncertain host Send passed (4/4); strict Store Clippy and scoped format/diff passed. No new CLI read, cold dispatch, historical key recovery or ciphertext deletion.
  - **SQLite-only Input custody recovery:** missing-master initialization now also checks current staged drafts and immutable notice/steer facts. Listing an empty draft plan needed no key. With only the original maintenance fence in place, a real same-Store backup/restore recovered the first draft’s ID and revision, not the post-cut draft. Reading text failed and a new Add was refused specifically for the missing original key; neither key nor items were created. Returning the original material recovered exactly the saved draft. Independent notice and steer fixtures also refused vault initialization and read their original text after recovery. Locked/offline: 14 distinct tests passed (draft restore, two notices, steer, missing-master Queue, six SecretStore, staged plan, uncertain Send and opted-in stock stdio checkpoint-task recovery); strict Store all-target Clippy and scoped format/diff passed. Two initial fixture borrow errors executed no tests; the draft reran with the exact denial, and the ignored stdio selection counts only its explicit `--ignored` run. No new backup format, ciphertext cleanup authority, physical key recovery or replay.
  - **Queue retirement with the vault offline:** explicit delete, terminal Turn settlement and inspection commit/wake before opening the existing vault to unlink the item. With the fixture key/items withheld, the original delete blocked on its own Store lock (three-second test deadline). It now returns an I/O error; `Deleted` is committed one revision later. After the original material returned, the file still contained the last edited payload. The existing owner sweep unlinked it and two other proven-retired files, preserved live Queue/notice/unrelated custody, and did not revise the deletion. Locked/offline: reclamation, restart/inspection, close/delete and original Runtime Queue Turn settlement passed (4/4); strict Store all-target Clippy and scoped format/diff passed. Missing-vault failure was exercised through explicit delete, not at all three callers. No automatic sweep, physical-erasure guarantee or new interpretation of an active Turn.
  - **Retired-custody sweep never initializes a vault (#129):** before the fix, a refused non-owner sweep created `secrets/master.key` in a fresh Store (`job-3914-1561`, exit 101). Check the Session owner, active writer, immutable Queue/notice facts and sweep receipts before opening existing material. With candidates but no key/items, the non-owner got a permission denial and the owner got an I/O error, not an `already_absent` receipt. Restoring the same material allowed three retired files to be unlinked; live Queue, notice and unrelated custody survived. Both a fresh empty sweep and a fully reviewed sweep with material offline returned zero counts. `-1563` exited 0: reclamation, missing-key Queue restart, private Notice restart and restored draft 4/4; strict Store all-target Clippy and scoped checks passed. `-1565` rechecked the nonempty, non-owner case in the same reclamation test (1/1). No orphan scan, key recovery, broader deletion authority or physical-erasure guarantee.
  - **Queue claims open only existing, selected custody (#130):** before the fix, denied/idle claims in a fresh mailbox left a master key (`job-3914-1569`, exit 101). Read ciphertext only after writer, mailbox, receiver and root checks in the claim transaction. With the fixture key withheld, an unmatched site returned `Idle`; the matching site returned `Deferred` while another Session held the same root. After release, the matching claim failed on the missing key, left the original fact `Pending` and did not retain the root reservation. Returning the same key allowed the driver to claim the original request, payload ref and text with zero provider calls. `job-3914-1570` exited 0: Queue integration 5/5, root reservation/readiness 5/5, strict Store all-target Clippy and scoped format/diff. No automatic retry, ACK, Turn admission or new key recovery.
  - **Notice preparation before vault I/O (#143):** `actor_notice_prepare` checks the original writer, owner Process, branch, cross-class request ID, closure/live capacity and sender sequence in the same writer transaction as `Prepared`. An unknown branch created no key or items. With the original vault offline, a duplicate ID conflicted, a stale sequence was denied, and a full 32-Notice mailbox returned its capacity error without eviction. An otherwise eligible prepare failed for missing original custody, leaving only the first fact; after restoration, that same ID/sequence prepared successfully. `job-3914-1652`, `DL200_NOTICE_PREPARE_CUSTODY_EXIT=0`: 6/6 locked/offline (three Store Notice/custody, offline ACK/reopen, two Runtime sender/delivery tests), strict Store all-feature/all-target Clippy and scoped format/diff. Missing material was injected at the Store, not during Runtime delivery. No new Notify grant, implicit delivery, ACK or replay.
  - **Private Notice ACK with the vault offline (#133):** after private observation, a stale ACK left `Accepted` unchanged. The exact ACK returned an I/O error during unlink; repeating it conflicted. With the original vault restored and the Store reopened, the fact was `Read` at the next revision. The sweep unlinked only its file (`examined=1`, `already_absent=0`); a second sweep did nothing. The sibling `Unknown` receipt and file survived. `job-3914-1595` exited 0: 6/6 locked/offline tests (new Store recovery, three Notice/custody regressions, two original Actor/Runtime delivery tests), strict all-feature Store integration-test Clippy and scoped format/diff. The offline failure was exercised at the Store, not through Runtime delivery; no redelivery, ACK replay, or physical-erasure guarantee.
  - **Grouped Jobs controls and custody (#121, `43ae8c8f`):** `job-3914-1513` exited 0; 28/28 locked/offline tests passed. Four Store fixtures covered cold admission without replay, Queue edits on Hold versus close, refusal to retarget a Prepared steer, and finalization preserving Unknown. The live Actor drove one original Accepted input to one Turn/receipt. All 23 `jobs_list` integration tests ran, including the separately built `copy_finite` client resuming after a lost ACK, interactive Send without duplicate bytes, exact cancellation receipts and foreign-manager traversal. Strict Clippy passed for the Store test, CLI library/Jobs target and copy client. Evidence only; native finite positive waits remain settle-only pending the compatibility decision. No new control authority, replay or Phase 4 closure.
- [x] **Phases 5–6** — one staging core for the typed registries and one
      shared Process owner for dynamic Extensions. Linux Rust hosts can
      select isolated ABI 3 execution or explicit trusted-host compatibility.
      Default Sandbox rollout remains conditional on lower-layer promotion.
  - **Native durable State (§25.6):** SQLite v78 adds an empty append log.
    The existing registry issues typed keys; the original Store fences
    exact registration, Agent Manage access, writer epoch and Store scope.
    Locked/offline Core and Store: eight tests passed, including the v77
    fixture upgrade, stale CAS, unchanged history and Agent revision,
    fork isolation, cold reopen, authority loss and v54 Event cutover.
    This checkpoint did not expose a Process/runtime port or change Event
    placement, backfill or replica transfer.
  - **Scoped v78 State:** typed async native access and explicitly lent
    `ctx.state.get`/`append` share the original Store transaction. A weak exact
    registration fence needs no thread-local reader and permits withdrawal
    without reviving stale bindings. Standalone Process Actions may use one
    same-extension key, with separately approved append. No migration, schema
    or ABI change. Grouped locked/offline Linux tests: 29 passed (Store
    `agent_extension_state` 2, Core `state_registry` 1, extension `actions`,
    `agent_members`, `event_page` 24 with Node opt-ins, and `extension_contract`
    2). Covered withdrawal/re-registration, stale CAS and loss of the Action
    reply after the Store committed. The no-default-features extension check,
    strict Clippy and format/diff passed; the State Action fixture passed again
    after the lint fix. The [TypeScript/JavaScript Action SDK](../../docs/SDK.md#release-one-state-key-to-a-process-action)
    now uses the same port and Store CAS. The counter fixture verified
    absent, denied and stale writes, one commit, and same-peer readback.
    Node preserved a sequence above the safe integer limit and refused a
    mismatched reply. Node 24 SDK 20/20, locked/offline Action tests 18/18,
    and format/diff passed. State reads recheck authorization after native
    decoding and projection. Removing Manage or withdrawing the exact key
    during projection withheld the value; reinstalling the same key did not
    revive the old binding. Locked/offline: 2 Store tests, 18 Process Action
    tests, strict library Clippy and format/diff passed. No new grant, format
    change or downstream gate. `append_from_scoped` decodes native values
    on the same worker as the original State CAS, without holding Store or
    registry locks. The reused Store fixture transferred the writer during
    decoding and refused the write without advancing the sequence. Invalid
    Process values still fail before CAS; lost replies still need inspection.
    Locked/offline: two Store tests and 25 extension tests (`actions`,
    `agent_members`, `event_page`, Node 24 opt-ins) passed, with strict
    all-feature library Clippy, lean extension check and format/diff.
    An incompatible State read now returns `conflict` without retiring the
    ABI 3 peer. The existing Rust/Node counter fixture reproduced
    `unknown_outcome` before the fix; after it, the same peer read `1:8`
    through the original binding. Stale append CAS and lost-reply handling
    are unchanged. Locked/offline `aw-extensions` (`store-events,store-state`,
    `actions`, `agent_members`, `event_page`, `--include-ignored`): 20 passed.
    Node 24 SDK: 20 passed. Strict extension library Clippy and format/diff
    passed. No new wire fault, grant or format change.
  - **Exact metadata Handler placement:** SQLite v79 preserves existing Handler
    cursors and receipts and accepts exact Group/Sandbox `changed` selectors.
    Reads, poll and fresh ACK share source visibility; no roster, source or
    Agent Input grant. `aw-store --lib`: 9 locked/offline tests passed, including
    a pending v78 receipt replayed after upgrade, exact Group and Sandbox
    delivery, authority-move ACK refusal, v78 State and v54 compatibility.
    `aw-host --features process-handler-events --test process_handler` with
    Node opt-ins: 9 passed. Strict Store Clippy and format/diff passed.
  - **Exact metadata subscriptions:** SQLite v80 preserves ordinary and
    translated rules, one-shot custody and immutable Input identities.
    Group wake recovery returned the original Input, then withheld it
    after authority moved. Sandbox delivery skipped a newly unauthorized
    audience, then admitted a later redacted Event and refused ACL expansion
    to that viewer. The focused Store rerun passed 9/9, including v54 bridge
    and overlap, v78 State and v79 placement upgrades, and one-shot restart.
    CLI model routing passed 2/2. The initial broader Store unit run passed
    354/359; three affected tests and both original owner-lock process tests
    passed on focused reruns. Strict library Clippy, scoped Store/Control
    test Clippy with two baseline lint categories allowed, and format/diff
    passed. Unfiltered test lint hit existing Store and CLI binary warnings.
    No consolidated candidate, downstream run or automatic Turn grant.
    Native admission reuses the exact source and validated envelope in its
    transaction; translated delivery still checks the substituted Event.
    Recovery and recipient disclosure still recheck current authority.
    `cargo test -p aw-store --lib --locked --offline`: 7 focused tests passed
    (Group recovery, Sandbox audience, disclosure, wake fencing, one-shot
    replay and both v54 cutover cases); strict Store Clippy and format/diff
    passed. No acceptance count or schema change.
  - **Process dispatch readiness (§25.10):** the existing transport checks
    the original leader after preparation, before allocating the request ID
    or writing. Positive idle poison or leader exit observed through
    availability retires that peer and wakes its existing supervisor.
    Busy and observation errors are not loss evidence. Existing fixtures
    retained the last valid reply and refused the next dispatch without
    consuming an ID. ABI 3 now borrows the checked request through reply
    correlation, avoiding a second validation of the original payload.
    Cancellation ready before dispatch leaves the ID and peer intact;
    in-flight cancellation and uncertain replies still retire the peer.
    Locked/offline with Node 24: three wire, 35 extension and nine Host
    Handler tests passed. No restart, replay or containment change.
    ABI 3 Describe and Invoke now count the outer frame while encoding it,
    rather than serializing it twice. Reply correlation reuses the checked
    request. An escaped input at 64 KiB round-tripped; one more escaped
    character was refused. Three wire, 37 extension and nine Host Handler
    tests passed locked/offline with Node 24. Strict Clippy, the lean
    `aw-control` check and format/diff passed. No wire or dispatch change.
    ABI 2 requests, checked ABI 3 requests and host replies share one
    newline-inclusive frame encoder. The live ABI 2 peer accepted the
    exact-limit frame; over-limit and serialization refusals kept its
    next request ID unused. Two wire, 37 extension and nine Host Handler
    tests passed locked/offline with Node 24, along with strict Clippy,
    the lean `aw-control` check and format/diff.
    Nested requests reuse their wire validation; dispatch still checks the
    original invocation, declared port and scoped owner release. The live
    peer's undeclared call was denied and spent its last credit. The next
    request retired that peer. Three wire, 37 extension and nine Host Handler
    tests passed locked/offline with Node 24, plus strict Clippy, the lean
    extension check, shell syntax and format/diff.
  - **ABI 3 offer staging (§25.10):** Action-only install, mixed install and
    restart share one publication path. Check the original peer before
    staging, then once at root commit after validation and the exact-base
    comparison. A stale stage skips the check. Refusal drops the candidate
    outside the writer and publishes nothing; inert-only offers are unchanged.
    The existing Action-only shell peer retired during staging without
    advancing the root. Install and restart check the whole selection
    before compiling child-supplied schemas. An extra Action with an
    invalid schema was refused at selection; the same schema was rejected
    at compilation when explicitly selected. Locked/offline with Node 24:
    three Core, 35 extension and nine Host Handler tests passed. No new
    port, activation or liveness guarantee.
    Mixed install borrows inert and status declarations for one bounded
    preflight, without cloning schemas. The Node fixture refused a changed
    State contract before staging, then installed and restarted the exact
    offer with the same inert keys. 34 extension and nine Host Handler tests
    passed locked/offline with Node 24; strict Clippy and format/diff passed.
  - **[Bound Process Agent Views](../../docs/SDK.md#include-process-views-in-a-bound-agent-read) (§§25.7, 25.10, 28.2):**
    One admitted Agent read, then independent approval for that public
    snapshot. Node saw the original title across a concurrent edit.
    Origin or target denial skipped approval. Stale handles and View
    expiry preserved the core. No launch, new port or model disclosure.
    11 focused tests passed; service-only Host checked without
    `aw-extensions`. The Host now uses the original Store View checks
    before Process release and before returning the same snapshot. Return
    also checks disclosure of any included Turn without reading its answer.
    In the existing Node fixture, revoking target View during approval
    refused release; revoking origin View with no selected peer withheld the
    result. A rename still preserved the original snapshot. Locked/offline:
    10 Host and one Store test passed, with strict library Clippy, the lean
    Host check and format/diff. No new Process field, port or grant.
  - **[Native Agent Views](../../docs/SDK.md#enrich-exact-agent-and-job-reads):**
    The shared native View runner checks the original read before each
    callback and before return. Agent inspection also rechecks the original
    work audience without reading the Queue or rebuilding the summary.
    Revoking origin View inside the existing inspection fixture withheld the
    result and skipped the second callback; the target remained readable
    independently. Locked/offline: 10 Host tests (including Node 24 Process
    Views) and three Store tests passed; strict library Clippy, service-only
    Host, format and diff checks passed. No new grant, ABI or format.
    Exact `jobs().get_with_views` now reuses the same runner and Store Turn
    disclosure gate without reading the answer again. Revoking origin View
    inside the scorer fixture withheld both the reply and callback text;
    the original owner context still read the same Turn. A target Agent
    View grant alone did not satisfy the fixture's retained Session gate.
    Locked/offline: 15 Host tests (including Node 24) and two Store tests
    passed, plus strict library Clippy, service-only Host and format/diff.
    Versioned Job Views now recheck the captured fields and, for finite
    Jobs, the original manager's authority before callbacks and release.
    Revoking origin View in the scorer withheld the full snapshot. The
    routed Process fixture preserved the distinct full/status versions
    and original finite Job observation. Four Store tests (including both
    v54 cases), two Host tests, one routed Jobs test and strict Store/Host
    Clippy passed locked/offline. No output, replay or containment change.
  - **[Attached Handler delivery](../../docs/SDK.md#poll-and-acknowledge-an-attached-handler) (§§25.7, 26.2):**
    Native and Process executors now fence poll and explicit ACK at the
    original Store commit. Removing a registration rolled back a fresh
    receipt and refused an outstanding ACK. Compatible reattachment
    preserved the pending Event; only the first accepted ACK advanced.
    Rebaseline, restore and reopen did not revive an executor. Observed
    Process loss refused delivery without suspending a sibling. Service
    administration stays independent. 16 focused tests and lean
    Process Handler Host passed. Process attachment also rechecks the
    selected connection before committing an active cursor. The original
    Store fixture verified refusal rolls back first attachment and resume,
    preserving the pending receipt for a compatible replacement. Attached
    Process attachment, poll and ACK check readiness only at active commit.
    Refusal rolls back receipt creation or ACK. The reused Process loss
    fixture refused active delivery, then archived the selected Project
    and committed `Lagged` without an available peer. Suspension left it
    lagged. Three Store and nine real Process Handler tests passed in the
    locked, offline run with Node 24. No cursor format, grant or wire change.
  - **Native Action Input (§§17.1, 25.6):** [one approved text](../../docs/SDK.md#submit-one-agent-input-from-a-native-action)
    goes through the original Send and ActorQueue. The same operation key
    conflicts for a plain Send, another principal of the same user or a
    different Extension, Action or version. Losing the callback reply
    left one Input and one wake attempt. Regrant and Store restore did not
    revive a pending release. Current View allowed factual replay after
    withdrawal. A saved definition and submission verified against the
    restored locator without a registry. The fingerprint cannot enumerate
    names or prove callback completion. No wire, storage or authority
    change. Five focused tests passed; both affected fixtures passed again
    with read-only verification. Scoped fmt/diff passed.
  - **Native Action help (§§25.6, 25.8):** [typed completions](../../docs/SDK.md#complete-a-native-action-without-invoking-it)
    attach to the original Action, not a separate command catalog.
    A displayed choice survived an unrelated publication, not identical
    reinstall. UI withdrawal invalidated bound help only. Invalid choices
    aborted the whole stage. The same Service rename choice worked only
    while the caller had edit access. No callback during lookup,
    automatic CLI binding or ABI change. Nine focused tests passed, plus three headless reruns.
  - **Typed Action results (§§25.6, 25.10):** [`invoke_typed`](../../docs/SDK.md#invoke-a-pinned-abi-3-action)
    compares the host-selected schema before disclosure and decodes under the
    original dispatch lock. An incompatible Rust type retired the sibling too.
    Invalid, pending, lossy or oversized JS results stopped queued work.
    Node `counts@demo.6` needed a two-row release. Its structured summary
    matched the earlier text peer's row IDs and total; both independently
    salted checkpoints resumed at the same third Event. No new ABI or port.
    After fixing TS inference, lint, the parser diagnostic and the fixture's
    cursor comparison: 13 Rust and 19 Node tests passed, plus offline Deno
    author checks, lean extension check and scoped fmt/diff.
    Process Handlers now share this decoder. The existing two-Handler peer
    refused a different schema before dispatch, returned typed text, then
    retired on a schema-valid reply that failed Rust decoding. Both
    receipts survived explicit compatible reattachment. Only an explicit
    ACK advanced the accepted one. Locked/offline with Node 24: 35 extension
    and nine Host Handler tests passed. No ABI, grant or activation change.
  - **Mixed restart (§§25.6, 25.10):** [the existing Process installation](../../docs/SDK.md#restart-one-retired-abi-3-member-set)
    stages inert definitions with callbacks. Restart checks original inert
    and executable keys together before candidate launch; describe and
    the root revision still fence the complete offer. A live Action pin
    blocked publication. After release, Node `greeter@demo.2` kept its
    Resource, Event, Setting and State owner through one Action/status
    update. Old UI bindings failed. Reinstalling an identical Event
    refused restart before launcher validation and preserved the root.
    Locked/offline Linux: 35 extension and 9 Host Handler tests passed
    with Node 24. No migration, release or replay.
  - **Process Tool gates (§§25.6, 25.10):** [explicit Agent binding](../../docs/SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host)
    releases one Tool view to a Prompt, proposal or result gate. Only
    Prompt can also narrow visibility with a separate matching permit.
    Node `scribe@demo.3` refused an ungranted Tool, hid it for one Prompt,
    then observed one successful call and result on the same connection.
    Revocation was effective on the next Prompt. A bare binding, foreign
    permit, wrong view and Tool-stage restriction failed. No execution
    grant or wire change. Locked/offline Linux: 17 Rust and 18 Node tests
    passed; offline Deno check/lint and scoped formatting/diff passed.
  - **Handler supervision (§25.10):** idle bytes or EOF now make the
    shared Process unavailable. The existing reader wakes host supervision
    even if the leader stays alive. A valid reply and the pending receipt
    survive; busy is not loss. 14 focused tests passed, including explicit
    restart and cancellation of the suspension wait.
  - **VaultProvider withdrawal (§§25, 28.10):** a live provider pin
    blocked the entire Extension update. Once idle, the provider and
    sibling Event left in one generation. The Agent revision, grant and
    provider key survived; reinstall required fresh authority. 6 focused
    Core, Host and Store tests passed, including built-in isolation.
  - **ABI 3 expiry (§25.10):** recheck the live callback chain before
    each poll. A parked UI effect no longer resumes on the deadline;
    the connection retires without replay. 13 focused tests passed,
    including committed Event recovery and Handler suspension.
  - **Native hook preflight (§25):** a ProcessHook panic escaped the
    prepared launch. Both native preflights now turn unwinds into fixed
    protocol errors. Process refusal releases launch pins; summary refusal
    settles the original intent without inference. Locked/offline: 31 tests
    passed, including payer/source withdrawal, reload and spawn fencing.
  - **ABI 3 nested calls (§25.10):** synchronous SDK returns close the
    context before queued microtasks. Child IDs advance across callbacks;
    a duplicate fault no longer settles another invocation or admits queued
    work. Locked/offline: 17 Node and 9 Rust tests passed; Deno checked
    four modules. No protocol change or inherited grant.
  - **[Native metadata Views](../../docs/SDK.md#include-optional-native-views) (§§24.7, 25.7):**
    Domain, Principal and Project reads can include bounded synchronous
    text from explicitly approved handles. One root resolution after
    authorization, no Store lock during callbacks. Per-name failures
    preserve the core and siblings; cancellation stops further release.
    8 focused tests passed, including replacement, panic, size refusal,
    Store reentry, wire and Process compatibility. Lean Core passed.
    No roster release, wire change or model admission.
  - **[Agent and Job Views](../../docs/SDK.md#enrich-exact-agent-and-job-reads) (§§6, 12, 25.7, 28.2):**
    One admitted native read releases only the selected projection
    after authorization and any wait. Plain exact Agent reads now share
    active-source redaction with detailed reads and Jobs. No comparison
    token, implicit result read, missing observation or stale/unchanged
    reply reaches a callback. No change to wire, revision or wake owners.
    19 focused tests and lean Core passed, including origin withdrawal,
    hidden Queue, status versus answer, finite settlement and cancellation.
  - **[Checkpoint and Sandbox reads](../../docs/SDK.md#inspect-checkpoints-and-sandboxes) (§§18.5, 25.4, 25.7):**
    Rust Host and stdio share redacted metadata. Each read checks origin
    View plus source Agent View or Sandbox Project authority in one Store
    snapshot. Stdio rechecks both for approved identities; native Views
    see only the public core. No layout, creator or protected identity
    release, materialization, new grant or wire route. 14 focused tests
    and service-only Host passed, including withdrawal, retired cursors,
    exact View approval and the configured Git and stdio paths.
  - **[Bound typed Event reads](../../docs/SDK.md#read-typed-events-from-a-bound-agent) (§§25.6–7, 26.2):**
    The same checkpoint codec binds both origin and schema. Each Store
    read rechecks origin View; one wait shares admission and scan budget.
    Hidden sources skip privately. Cancellation between decoded rows
    left the Handler receipt intact. No new wire, progress or grants.
    16 focused tests and service-only Host passed, including origin
    withdrawal, stale keys, replay, ordinary Control and Node releases.
  - **[Keyed native Event publication](../../docs/SDK.md#publish-a-typed-event-from-a-bound-agent) (§§17.1, 25.6, 26.5):**
    The bound Agent is the only source. Native payloads and Process
    releases share the prepared publication, original operation and
    registration fence. Reentrant serialization cannot replace the
    selected source or key. A matching retry while busy or closing
    returned the same ID without another wake. Cold lookup checks
    Control and disclosure. No new wire, grant, receipt or Handler path.
    12 focused tests and service-only Host passed, including cancellation,
    key and data conflicts, typed readback, Control and real Node reply loss.
  - **[Bound Vault maintenance](../../docs/SDK.md#inspect-and-withdraw-vault-bindings) (§§17.1, 25.5, 28.10):**
    Native Host and provider-free stdio share the redacted binding
    reader and original keyed withdrawal. The metadata guard is independent
    of Manage and drops after Store unlock. Fresh work requires the bound
    Actor epoch and Agent CAS. Exact replay never reapplies a removal.
    7 focused tests and service-only Host passed: guard reentry and
    cancellation, literal ref, origin, failover, no-op replay and cleanup
    while held, closing and closed. Empty bindings; no provider or grant.
  - **Typed View isolation (§25.7):** `read_included_view` catches unwinds
    while constructing or polling the callback. An async panic after yielding
    returned `ExecutionFailed`; the resource and sibling View stayed readable.
    Locked/offline: 7 Core, Process and CLI tests passed, including wire bounds.
  - **Status renderer restart (§25.10):** `install_with_status` takes
    the exact UI declaration and host slot. Missing renderer or changed
    ports left the original keys intact. One update replaced a reordered
    Node offer including the renderer, Tool, Hook, View and Action.
    The old UI key and Action binding failed; only the original slot
    rendered the fresh text. No migration of host-owned definitions.
    Locked/offline: five passes across four scenarios, including the
    restart fixture with and without native UI and mixed Handler recovery.
  - **Handler ACK after restore (§25.7):** a restored Store replayed the
    same Event and activation number. New receipts bind Store ID and
    restore generation; the prior ACK cannot advance the replay. Existing
    receipts keep their IDs. Ordinary activation no longer rolls back the
    registration or drops a pending receipt on a service, selector or
    schema change. Poll and ACK share the same placement check.
    Locked/offline: 4 Store and 3 Host tests passed, including placement
    loss, compatible reinstall and independent Process Handler receipts.
  - **Idle Process output (§25.10):** `job-3702-681` reproduced a sibling
    Action accepting `"unsolicited"` from the previous callback's read-ahead.
    Keep the valid first reply but retire that connection on trailing bytes.
    Reject buffered tails at ABI 3 discovery. The shared Client checks for
    immediately readable idle output or EOF before allocating another ID or
    writing another top-level request. No change to nested scope or grants.
    Locked/offline `job-3702-684`: 37 passed (11 unit, 15 Action, 3 Agent
    members, 8 Host Handler), including partial output, original final
    reply, restart and suspension. Boundary checks only, not a continuous
    monitor or proof against output racing a write.
    The shared transport reads into caller-owned scratch. ABI 3 duplex
    callbacks reuse it across nested frames and the final reply, then drop
    it. The existing peer test now rejects a schema-invalid final reply
    after a successful nested read. Frame bounds and retirement are unchanged.
    Locked/offline all-feature `aw-extensions`: 37 tests with Node 24 opt-ins;
    strict library Clippy, shell syntax and format/diff passed.
  - **Native State contention (§25.6):** `job-3702-665` reproduced an
    Actor blocked until the service publisher's safety timeout. Under the
    Tool and Actor authorization locks, `NativeToolWrite` now refuses a busy
    publisher on snapshot or exact-base CAS. The original publisher still
    owns the value and sequence. Both journaled Writes returned before
    release: unchanged generation/value, one model call each, interrupted
    receipts and Accepted Inputs pending inspection, no replay. Locked/offline
    `job-3702-668`: 23 passed (8 CLI integration, 13 Core, 2 Host), including
    stale and successful publication, revocation and cold rebind refusal.
    Process-local only; durable per-Agent State and migration remain open.
  - **14 December, exact ABI 3 restart (§25.10):** a cached rejected
    port Promise reproduced a stale `permission_denied` and a third
    callback. The SDK now propagates only the latest request's own
    refusal; a stale rejection ends dispatch with `unknown_outcome`.
    `ProcessInstallation` keeps the executable offer's original typed
    keys, declarations and weak connection identity. Confirm loss,
    re-describe a pinned peer and publish the complete replacement with
    one registry update. No replay, inherited releases or implicit grant.
    The Node offer refused live/pinned replacement, reused epoch and
    changed ports; reordered declarations restarted with a fresh Tool
    epoch. Explicit Handler reattachment preserved the original pending
    receipt and separate subscription. No implicit activation or ACK.
    Local checks: `job-3702-520` passed 17 Node tests and four offline
    Deno checks before a Handler borrow error. Owning the pin fixed it.
    `-524` passed 10 adapter tests, then the Host fixture failed to
    compile with a temporary descriptor. Retaining it fixed the test;
    `-528` passed 8 Host tests, workspace format and scoped diff. No
    automatic restart, host-bound offer migration, durable State CAS
    or OS containment claim.
  - **14 December, atomic native reload (§§25.6–7):** `ExtensionRegistry::update`
    stages exact withdrawals, Tool replacements and ordinary additions for
    one Extension at an expected root revision. Same leaf checks and one
    publication; author callbacks still get additive access only. Caught
    cross-namespace removal, stale root and retained native pins left the
    original definitions intact. Replacing two Tools advanced the catalog
    twice and root once; a retained selection blocked the second change,
    and the previous epoch granted nothing. Reloading Event, Handler and
    View together neither resumed nor ACKed a suspended delivery. Explicit
    compatible activation recovered the original receipt and projection.
    Frozen Host dependencies blocked combined Setting, Resource and Action
    withdrawal until released. Locked/offline `job-3702-488`: 18/18 passed
    (14 Core, 2 Store, 2 Host), workspace format and scoped diff passed.
    No durable per-Agent State CAS/migration, driver removal, implicit
    activation, general Tool dispatch or Process launch authority added.
  - **14 December, ABI 3 preflight:** check host-bound roles, wire
    declarations and schemas before spawning. An invalid Resource port
    and a non-compiling schema left the peer trace empty. Reuse compiled
    validators by exact declaration, not offer order. A changed State schema
    and incomplete binding still failed before publication. Locked/offline:
    109 Control, adapter, Host Handler, core and Rust peer tests passed
    including Node opt-ins. Strict Clippy, reduced builds and format passed.
  - **14 December, Process framing:** ABI 2 borrows Tool, Hook and render
    inputs and uses Control's bounded byte counter for schemas and
    arguments. Both ABIs share the newline-inclusive encoder. Existing
    peers covered escaped 64 KiB arguments, exact 256 KiB frames, unsent
    refusals without ID loss and cancellation after dispatch. Locked/offline:
    99 Control, adapter and Rust peer tests passed including Node opt-ins,
    plus strict Clippy, reduced builds and formatting.
  - **14 December, Agent callback deadlines:** inline dispatch exposes
    only the earliest absolute deadline across Turn, Tool, Hook chain and
    auxiliary timers. ABI 3 no longer substitutes the ABI 2 timeout.
    One Node connection reported distinct 12 s Hook and 35 s Tool budgets
    and capped both on a 5 s Turn. Retained clocks expired; no ports
    released. The original owners still cancel, settle and fence replies.
    Locked/offline: 29 adapter, 37 core, 3 CLI Jobs and 16 Node passed,
    plus strict core/adapter Clippy, reduced adapter, offline Deno and
    workspace format/diff.
  - **14 December, Action Process stop:** `Router::prepare_process_stop`
    captures one running Process, original publication, `jobs_cancel` grant,
    View and Control. The standalone Action gets only an invocation-local
    alias and Applied request ID. The normal finite claim and handoff fence
    the effect; inspect the host key on loss. Node: Graph/Node refusal,
    revoke/regrant, substitution then correction, misleading text, success
    and exit after the request. Attached SDK replay and cold reopen agreed
    with both receipts; settlement was observed separately. No launch,
    signal selection or new ledger. Locked/offline: 6 CLI Jobs, 2 Store,
    28 adapter, 3 wire and 16 Node passed; strict affected Clippy, reduced
    adapter, offline Deno, workspace format and scoped diff passed.
  - **13 December, synchronous ABI 3 callbacks:** same-task host calls
    share the enclosing deadlines, cancellation and at most 256 requests.
    Real peers verified depths 0–8, refusal before dispatch at 9, shared
    credit including a denied read, no inherited setting, and independent
    fresh invocation. No child-selected Action route or detached delegation.
    Locked/offline: 28 adapter, 9 host Handler, 1 journaled Action Read and
    16 Node tests passed; strict adapter Clippy, reduced build, offline
    Deno, shell and fmt/diff passed.
  - **13 December, journaled Action Read:** only an admitted Unknown-effect
    native parent can lend a pinned Read leaf and one complete typed request
    to an isolated Action. `PreparedNativeRead` keeps the original dispatch
    borrowed through selection, intent and receipt. Real Actor/SQLite and
    Node: no grant, Read-only parent, plain Action, changed pin and changed
    ref refused. Exact `jobs_get` projected only the parent result to the
    provider. Exit after Read preserved the successful child, interrupted
    parent, required inspection and Dispatching Input. No generic Tool
    execution, re-entry, write or Control. Locked/offline: 3 CLI Jobs, 2
    Store (including cancellation), 27 adapter, 3 wire and 16 Node passed;
    strict affected Clippy, reduced adapter, offline Deno and fmt/diff passed.
  - **13 December, Action model selection:** the host lends its run-local
    `ProviderSelection` and one authorized target, not an account editor.
    Recheck both grants under the original account publisher before changing
    just that model. No inference, payer change or Agent preference write.
    Node selected the approved model. A substituted allowed name consumed
    the offer; a misleading return changed nothing. Exit after selection
    left the original host choice inspectable. Foreign and replaced accounts
    refused. Locked/offline: 9 account (one contention measurement ignored),
    27 adapter including opt-ins, 3 wire and 16 Node tests passed. Strict
    affected Clippy, reduced adapter, fmt/diff and offline Deno passed.
  - **13 December, Action Tool visibility:** inspection and restriction
    must cover one Prompt and the same registrations. Read-only dispatch
    could not hide Tools. A wrong revision consumed the offer before a
    second request. Real Node retained the host-qualified Tool by exact
    local pin, then hid it without changing callability or permitting
    re-expansion. No execution port. Locked/offline: 8 core, 27 adapter
    (including opt-ins), 3 wire and 16 Node tests passed. Strict affected
    Clippy, reduced adapter, workspace fmt/diff and offline Deno passed.
  - **13 December, host Event publication:** one isolated ABI 3 Action
    can request the exact public object and Event pin approved by the host.
    The original operation and typed page agree on the durable Event ID.
    Real Node: substitution consumed the offer, revoked Control, a replaced
    codec and a restored Store refused stale preparations. A lost reply
    left one publication, inspectable after reopen without a codec. No
    Handler port, Turn, child-chosen data, new ledger or Control v2 change.
    The in-place restore test exposed a stale Event index: rebuild in staging
    before activation, wake existing readers, reject old checkpoints and
    return original IDs under a fresh baseline. Locked/offline: 43 distinct
    Rust tests passed across adapter, Store, restore and CLI, including
    crash and original vault fence coverage. Affected reruns, strict Clippy,
    reduced adapter, fmt/diff, 16 Node tests and offline Deno checks passed.
  - **13 December, Action UI:** `invoke_with_ui` selects one exact public
    notice, confirmation or ordered label selection. An expired invocation,
    sibling without the port, changed prompt or order, or second request
    could not display it. An invalid surface response retired the Process.
    No automatic display, Action authority, Handler port or consent inferred
    from an answer. Locked/offline: 26 adapter (including real Node), 12 UI,
    9 host Handler and 3 wire tests passed; two selection tests repeated
    after adding expiry/sibling checks. Reduced adapter, strict UI/adapter
    Clippy, workspace fmt, scoped diff, 16 Node tests and offline Deno
    check/lint/format passed.
  - **13 December, Rust SDK names:** core and CLI export the installed
    `Extension` and the in-flight `Hook` separately. Removed hook-only
    compatibility spellings and migrated the builder, live binding, frozen
    harness, Process adapter and Rust examples. The Agent limit stays 32,
    independent of Runtime handlers. The native authoring example confirmed
    that publication does not activate its Hook. Strict Clippy across the
    affected crates and examples passed. Minimal CLI passed with two existing
    dead-code warnings. All nine opt-in extension tests passed with Node.
  - **13 December, in-flight Hooks (§25):** native Turn/Input opt-in
    before initial Context. Denial, timeout or rewriting admitted text
    stopped before inference; the two-invocation Tool Turn delivered
    Turn/Input once and no post-commit labels. Presentation refusal did
    not veto settlement. Runtime now selects the original Message class,
    not Agent stages: Notify is observe-only, Control cancellation stays
    mandatory. No Signal stage, Process ABI or durable Event change.
    Locked/offline: kernel core-only check and 35 alloc tests, 211 core
    tests (one separate contention measurement ignored), 24 extensions
    including Node peers and 8 CLI/host/Store consumers. Strict affected
    Clippy, workspace fmt and scoped diff passed.
  - **13 December, live Tool inspection:** one `with_tool_view` release
    borrows the original native callback's scope. Node `inventory@demo.3`
    saw the exact local Tool pin, not offline or ungranted Tools. A Prompt
    restriction made an already prepared Visible read empty; Callable
    still returned that pin. Wrong-view and duplicate releases refused.
    No schema, call, visibility mutation or inference. Locked/offline:
    24 extension, 3 core and 2 Hook integration tests, 16 Node, offline
    Deno check/lint/format, strict affected Clippy, reduced adapter and
    scoped format/diff passed.
  - **13 December, mixed ABI 3 definitions:** `install_process_offer`
    staged the selected Action, Event codec, Resource, Agent-local State
    contract, ordinary Setting and UI in one native generation. Changed
    schema or incomplete binding published nothing. Node `greeter@demo.2`
    received only released status text and slot. Wrong slot, bidi output
    and withdrawn UI were refused; withdrawal invalidated its binding,
    not the Action. No setting disclosure from registration. Locked/offline:
    extensions 23, UI 12, native authoring 2, host 9, wire 3; Node 16,
    Deno check/lint/format, strict affected Clippy, no-default adapter and
    scoped format/diff passed. One renderer per Extension. No durable State,
    port grant, stock CLI attachment or OS sandbox.
  - **13 December, Process Agent Views:** `read_included_view` resolves
    the stable name within the host's exact typed selection. `AsyncView`
    shares the native registry; no synchronous Process wait. Node
    `scribe@demo.2` accepted only title, lifecycle and admission; denied,
    expired, unknown and withdrawn reads left the resource and sibling
    Action intact. A live View blocked removal. Wire accepted 32 KiB
    encoded text and refused one byte more. Locked/offline: 22 extension,
    9 host, 3 core and 3 wire tests; 16 Node, Deno check/lint, strict
    affected Clippy and scoped format/diff passed. Host-approved
    presentation only; no ports, automatic CLI path or model admission.
  - **14 December, Handler attachment:** executor attachment now takes
    the selected registry reader and typed key, not a descriptor alone.
    Check exact registration under the existing publication fence at
    Store commit. Withdrawal after resolution rolled back resume despite
    a still-live Process. A fresh registration retained the baseline
    and original receipt. Locked/offline: 9 real Process Handler tests
    (including opt-ins), 2 core and 2 Store passed; strict affected
    Clippy, reduced Host build and workspace format passed.
  - **13 December, Process loss:** the host can drive
    `ProcessHandlerBinding::suspend_on_retirement` alongside dispatch.
    Subscribe before checking the exact Process; await idle exit or a
    sticky connection failure without holding the I/O lock. Confirmed
    loss suspends only the selected activation. The final reply survived
    exit, sibling Action uncertainty woke the Handler, cancelling a busy
    wait left the receipt and one-use target intact. Compatible reload
    preserved the outstanding receipt without replay. Locked/offline
    Linux: 9 host + 22 extension + 16 Process tests, strict affected
    Clippy, minimal host and scoped format/diff passed. No implicit
    watcher, ACK, restart or non-Unix execution claim.
  - **2026-12-13, explicit ABI 3 Agent members:** `install_process_members`
    publishes the whole pinned offer in one generation. Real Node `scribe`
    and an in-memory Agent: partial offer and wrong source epoch refused,
    Prompt veto before Turn, malformed arguments and Tool veto with zero
    executions, then one admitted Tool and result gate. Revocation hid
    `ext__scribe__count`; the independent same-ID Action reported `1/1`.
    Locked/offline: extensions 22, host Handlers 9, wire 3, core capability
    tests 11; Node SDK 16, offline Deno check/lint, strict affected Clippy
    and scoped format/diff passed. Object→text Tools and allow/veto gates
    only, no ports. No stock ABI 3 attachment, durable State, sandbox or
    general cross-extension dispatch.
  - **2026-12-13, native Agent binding:** `bind_agent_set` resolves typed
    Tool and Hook keys from one registry snapshot, then reuses the original
    Agent batch. Foreign Hook and duplicate Tool left the other list untouched;
    ordered Hook selection did not grant the Tool. Only the exact separate
    source epoch grant enabled dispatch. Core all-feature library, capability
    and native author tests: 165 passed, one ignored; strict Clippy and scoped
    format/diff passed. No durable State migration or rebind of another Agent.
  - Native SourceDriver, SandboxDriver and VaultProvider now publish with the other composed leaves through `ExtensionRegistry`. Original Store maintenance, schema compatibility, grants and Process custody are unchanged. The Host consumer uses the composed Source/Sandbox handles and signing-provider facade. Locked/offline: Core `--all-features --lib` 155 passed/1 ignored, Store driver maintenance and signing 3 passed, Host `source_process::tests::` 2 passed; strict Core/Store/Host Clippy (libs/tests) and minimal Core/Host check passed. Remaining families and dynamic dispatch stay open.
  - **2026-12-11, shipping native source startup:** the Workspace CLI opens SQLite with the configured Git definition, then passes the Sandbox leaf from that same `ExtensionRegistry` to the explicitly selected native Actor startup. No registration/grant is inferred from a Store reader. The opening-owner test verified an older snapshot lacked the native Sandbox definition while the later snapshot resolved it and the original Store Git implementation. The real stdio fixture passed for both standalone and linked Git layouts under the original Actor/grant. Owner and stdio fixtures 1/1 each; strict CLI all-target Clippy, durable/minimal CLI checks (existing warnings) and scoped format/diff passed. No new physical authority or provider selection; other families remain separate.
  - **2026-12-11, Process Extension cancellation (trusted ABI 2):** a queued request that times out before touching stdin leaves the original connection usable. Once a frame may have been written, an incomplete call marks that connection dead and requests termination of the original child before yielding its I/O lock. No automatic reconnect or retry. A real stdio child acknowledged the next probe after an unsent timeout; dropping a dispatched call refused further use and the child exited. Extension tests 3/3, Rust example tests 2/2, strict extension all-target Clippy and scoped format/diff passed. Stock CLI discovery and explicit inert rendering passed against the built Rust child. ABI 2 retains its documented local alias; this is not stable manifest-ID binding for a newer ABI, durable handler suspension, or physical isolation.
  - **2026-12-11, complete ABI 2 tool offer:** describe validates every advertised tool schema with the existing local-only compiler, not just tools selected for use. Attachment retains the matching compiled validator; registration and grants are still separate. The stock CLI accepted the Rust fixture for discovery/render, and rejected both operations for an otherwise valid child whose unselected tool had an invalid schema. No render callback was sent. Extension tests 3/3, strict all-target Clippy, stock CLI/Rust child builds and scoped format/diff passed. This does not implement dynamic registration for additional roles or ABI negotiation.
  - **2026-12-11, shared lifetime for trusted ABI 2:** `aw-process` owns the original Scope, stdin and stdout reader. The extension keeps framing and serializes up to 256 KiB (newline included) as bounded 64 KiB writes under one deadline. No second transcript, child handle, retry or grant. A real child round-tripped a 128 KiB payload after an unsent timeout; dropping the dispatched call fenced the connection and its exact Linux pidfd showed exit. A dropped protocol reader still drained 128 KiB to EOF without retaining stdout or stderr. Stock CLI discovery/render passed with the Rust child; immediate EOF preserved an exact-limit reply and rejected over-limit and unterminated replies. A disposable environment sentinel did not reach the child. Extension 3/3, Process 16/16 (with approved Bash), Rust example 2/2, strict affected all-target Clippy and scoped format/diff passed. Best-available Linux lifetime only: no Sandbox, descendant-closure, other-platform, full-duplex or durable reload qualification.
  - **2026-12-11, typed callback failure ordering:** keep the ABI 2 connection lock and original dispatch fence through reply decoding, not just envelope validation. A real child issued a well-formed hook veto, then a matching tool reply missing `is_error`. The veto left it usable; the malformed result retired the Process before a queued caller acquired a request ID. No retry or new grant. Extension tests 4/4, strict extension all-target Clippy, stock Rust-child discovery/render and scoped format/diff passed. This does not qualify durable handler suspension or a newer ABI.
  - **2026-12-11, atomic trusted ABI 2 attachment:** `Agent::install_source_batch` validates selected hooks, external registrations and independent grants before publishing once through the original ToolBindingAuthority. A wrong epoch on the final grant left the prior hook and binding unchanged; the rejected Actor grant did not reappear after successful registration. The success case retained source/epoch, Actor, site and Unknown effect. Publication revision exhaustion also left the previous view intact. Stock stdio attached two Rust ABI 2 children: the hook-only alias contributed no model tool, the tool-selected alias contributed only `ext__right__echo`, and the Session had zero Turns. Core lib 150 passed/1 existing ignore, capability sources 9/9, extensions 4/4, strict affected all-target Clippy and scoped format/diff passed. Atomicity covers Agent installation, not child startup/describe effects, durable reload or OS isolation.
  - **2026-12-11, JS/TS SDK for shipping ABI 2:** `examples/process-extension-ts` supplies a dependency-free stdio SDK and typed author. Tools have a JSON Schema plus a typed argument parser; hooks and inert prompt renderers use the same wire as the Rust child. Five real-child Node tests passed: an exact-limit describe and subsequent calls, domain rejection, invalid plain-JS output with one observed callback, duplicate-ID refusal, and framing/unsafe-ID rejection. Offline Deno type-check, lint and scoped format passed. Stock CLI discovery/render succeeded; stdio attachment with `box:echo` exposed only `ext__box__echo`, while hook-only attachment exposed no tools, both at zero Turns. No package installation, provider call, reconnect or grant from discovery. This qualifies SDK authoring for trusted ABI 2, not full-duplex `ctx.*`, stable-ID negotiation, durable handlers, or isolation.
  - **2026-12-11, native Extension authoring:** `extension_registry::Extension` publishes a host-selected native ID/revision through the existing root CAS; `Hook` is the in-flight callback. The SDK host fixture rejected wrong ID/revision, kept the old snapshot unchanged after install and the current generation unchanged after a duplicate. On the same Agent the marker reached the local echo fixture before Hook selection, then was denied with no new Turn. SDK host 1/1, core lib 150 passed/1 existing ignore (including atomic multi-leaf rejection), original SDK 14/14, offline example, strict affected Clippy and scoped formatting passed. The root `aw_agent_core::Extension` remains a compatibility alias for `Hook`. No durable unit catalog, Process ABI change, grant or code attestation.
  - **2026-12-11, durable Handler recovery (§25.7):** disabling a lagged Handler leaves its original cursor, lag reason and activation generation intact; only active cursors become suspended. Restored a private SQLite backup with an unacknowledged Event under `owner.lock`: poll reported `lagged`; disable and compatible activation after cold reopen did not change it. The old receipt could not advance. Explicit rebaseline `Now` advanced the generation once, skipped the pre-baseline Event and accepted a fresh Event/ACK. The separate active → suspended → compatible resume fixture retained its original outstanding receipt. Both Store fixtures, strict Store all-target Clippy and scoped format/diff passed. No automatic recovery, external callback, Process death notification or schema change.
  - **2026-12-11, idle ABI 2 process exit:** availability checks the idle original Process leader, not EOF or the numeric PID. Dispatch rechecks under the serialized I/O lock before allocating an ID. Busy is not exit; a complete in-flight typed response still decodes. An exact Linux pidfd confirmed natural exit after the final reply; the next call consumed no ID. Stock private JSONL stdio showed `ext__box__echo` before exit and no tools afterward on the same Session, zero Turns. Extension 5/5, strict extension all-target Clippy, stock build and scoped format/diff passed. No reconnect, grant mutation, extra waiter or claim of descendant closure. Process-to-durable-handler suspension and explicit reload remain separate.
  - **2026-12-11, causal cancellation of ABI 2 tools:** `RemoteTool` observes both the invocation and its original execution scope. In the real stdio fixture, cancelling the scope while the request waited on the I/O lock consumed no ID; the same child answered request 2. Cancelling the scope with request 3 in flight (invocation token still live) retired the connection, refused the next call and the exact Linux leader exited. No reply or completion inferred for request 3; no retry. Extension 5/5, strict all-target Clippy, stock CLI/Rust child build, discovery/render and scoped format/diff passed. Adapter-level evidence, not durable Handler suspension or descendant closure.
  - **2026-12-11, failed host tool grants:** host registration, regrant of an existing Tool, and a non-model capability now stage additions until the original `ToolBindingAuthority` publishes them. With grant generations exhausted, all three requests failed: the Agent kept its original registered names, visible Tool and exact binding. Revoking that original Tool then succeeded without publishing a rejected grant. Core all-feature lib 151 passed/1 existing ignore, capability sources 9/9, SDK host 1/1; strict all-feature/all-target core Clippy and scoped checks passed. No new grant route, change to revocation, provider call or root catalog migration.
  - **2026-12-11, explicit ABI 2 manifest pin:** `--extension-pin ID=REVISION` requires the selected child to describe that exact name and revision before its offer is accepted. Duplicate, invalid and unknown pins fail host preflight. Unpinned ABI 2 aliases still work; there is no wire change or fallback. Stock Rust-child discovery/render accepted `box` unpinned and `rust-hello=v1` pinned; wrong name and wrong revision refused. In private stock JSONL Sessions the matching pin alone exposed no tools, a separate `rust-hello:echo` selection exposed one, and a wrong revision refused attachment: zero Turns in all cases. Extension 6/6, strict extension all-target Clippy, minimal CLI check (existing warnings), stock builds and scoped format/diff passed. Metadata matching is not executable attestation; child startup/describe already occurred. No durable reload or full-duplex protocol claim.
  - **2026-12-11, compatible native Handler reinstall:** suspended with one unacknowledged typed Event, removed the executable from the original registry and registered a distinct compatible implementation. Mere registration did not authorize polling. Explicit activation retained generation 1 and the original Event ID/receipt; the old descriptor could neither poll nor ACK. The replacement applied the Event to the same product-owned state, then ACKed it. Reinstall/replay, restored lag/rebaseline and exact registry-handle tests passed 1/1 each; strict Store all-target Clippy and scoped format/diff passed. No Process callback, automatic restart, or external-effect replay was tested.
  - **2026-12-11, Handler retention at ACK (§25.7):** an Event can leave the promised history after delivery but before ACK while its journal row remains. In the ACK transaction, check the same retention floor as poll before advancing. Expiry marks the cursor `lagged`; a previously completed ACK remains a no-op. Poll and ACK require a usable projection before making that retention decision. The SQLite fixture used four typed Events, a one-row minimum and a future retention clock: a dirty projection preserved the receipt; after owner normalization the same ACK reported expiry, ordinary activation kept generation 1 lagged, and explicit rebaseline advanced to generation 2. Handler, restored lag, retained read and projection rebuild tests each passed; strict Store all-target Clippy and scoped format/diff passed. Production still retains the union of seven days and 65,536 Events; this is not a volume benchmark, physical pruning or Process integration.
  - **2026-12-11, ABI 2 host preflight:** Tool and Hook approvals use their own name rules. A scoped model name must fit the kernel limit and must not collide with another selected name. Render checks the host-supplied prompt name and variable syntax/count before startup; comparing names against the offer still requires `describe`. A stock CLI probe counted actual Rust-child starts: four malformed render requests, a hook-only spelling as a Tool, and two colliding Tool approvals started no child. A well-formed but unadvertised variable started one child and was refused; a separate valid request rendered `Hello, Ada!`. Seven extension tests, strict all-target Clippy, stock builds and scoped checks passed. No model call, new grant, executable attestation or wire change.
  - **2026-12-11, Domain placement between delivery and ACK (§25.7):** a broad Handler held its second Domain's receipt while a hidden Domain changed authority Store. Poll returned the identical delivery and ACK advanced it. When an authorized Domain changed Store, ACK of a new, still-local Event failed *before any intervening poll*; the Handler was lagged, the read checkpoint stale and the Agent subscription lagged. Repeating the last successful ACK did not advance. Two named Store tests passed (placement/completeness and Handler replay/retention), strict Store all-target Clippy and scoped format/diff passed. Qualified with one disposable SQLite Store and changed placement records, not remote execution, federation or a runtime change.
  - **2026-12-11, optional wire Views (§25.7):** resolve all requested names against one definition snapshot after the core read. A fixture published a new View during its callback and unwound: its wire result was `execution_failed` without the diagnostic, the new name was `unknown` until the next snapshot, and the other View still returned `denied`. The core was unchanged. Two CLI projection tests, the typed registry test and the stock SQLite stdio source-metadata approval fixture passed (4/4); strict core all-feature/all-target and CLI binary Clippy, scoped formatting and diff checks passed. This contains Rust unwinding at the wire boundary, not aborts, side effects or process failure. The CLI still uses a fixed host installation; neither a definition snapshot nor a requested name grants source disclosure.
  - **2026-12-11, outbound ABI 2 frame bound:** request encoding uses the same bounded JSON writer as wire Views and reserves the newline before writing to the original Process. Under the I/O lock, advance the sequence only after encoding and checking the deadline. After a 128 KiB round trip, a one-byte-oversize escaped frame and a zero-deadline call left request ID 3 unused; the same child then received exactly 262,143 bytes plus newline at ID 3. Cancellation after dispatch still retired the connection. Seven extension tests, the typed View test and two CLI projection tests passed (10/10), as did strict all-feature/all-target Clippy for core/extensions and scoped checks. The stock CLI and Rust example built; discovery and rendering passed with the canonical `--output-json` discovery flag after the example's obsolete `--json` was refused. No model call, retry, ABI change or containment claim.
  - **2026-12-11, standalone Rust ABI 2 peer:** the example requires `describe` first and strictly increasing request IDs; it checks callback fields and the advertised `echo`/`hello` inputs instead of substituting empty strings. The built child returned a valid Hook veto, then echoed 80 Unicode characters and acknowledged the result Hook. A stale ID stopped it without dispatching a queued callback. A call before `describe` got no reply; an unknown Tool after `describe` got one correlated `ok:false` with no private data or subsequent reply. Rust example 3/3, adapter 7/7, strict example Clippy, stock pinned discovery/alias render and scoped checks passed. This is per-connection example behavior, not a host grant, replay protection across restarts, or a new ABI.
  - **2026-12-11, ABI 2 attachment against an existing Agent:** compare selected Tool names and one Hook registration per selected source with the Agent’s existing registrations and capacity before starting *any* child in the batch. A real child installed one Tool and two Hook phases. A duplicate Tool, a new phase on the same occupied Hook name, and 32 more Tools with only 31 slots free started zero additional children, even with a different process first in the batch. A fresh but unadvertised selection started one child for `describe` and left the Agent unchanged. Adapter 8/8, capability sources 9/9, Rust peer 3/3; final expanded capacity fixture, strict adapter Clippy and scoped checks passed. Stock private JSONL stdio exposed only `ext__box__echo`, not a Tool for the hook-only peer, with zero Turns. The default backend refused `new_session`; the probe used explicit JSONL. Offer validation and final Agent installation remain separate; later refusals do not undo startup.
  - **2026-12-11, external Agent Hook role:** renamed the private ABI 2 adapter `RemoteHook` and used the canonical `Hook` trait. Selecting `tool.call` subscribes to the Agent Tool stage but does not construct or send the `tool.result` payload. In the real-child fixture the excluded phase left request ID 2 free; the child received `tool.call` as request 2, vetoed it and remained usable. A later malformed Tool reply still fenced the connection. Adapter 8/8, typed Hook pipeline 12/12 and Rust peer 3/3 passed, as did strict adapter Clippy, stock CLI build and scoped format/diff checks. No wire change, Process launch hook, new grant or durable Handler activation.
  - **2026-12-11, exact Event reauthorization while a receipt is outstanding (§25.7):** a Handler skipped a hidden Agent’s Event and issued a receipt for the next Event. Granting View of the earlier Agent made both Events visible to a fresh read but incorrectly blocked the outstanding receipt. Poll and ACK now recheck a one-row window at the original Event position through the same source/disclosure scanner, with unchanged placement and retention checks. Revoking View of the pending Event still blocked poll and ACK; restoring it returned the identical Event and receipt. ACK advanced once, replay did not advance, and the earlier Event was not delivered retroactively. Six locked/offline Store tests passed (exact receipt, reinstall/retention, source-first scan, placement, protected disclosure and restored lag), plus strict all-target Clippy and scoped checks. No schema change, new cursor, authority from receipt possession or external-effect replay.
  - **Native Provider publication and account binding (§25):** the SDK host stages a typed local adapter on the Extension root. The old snapshot listed none; a duplicate Provider rolled back the staged Resource. Publication alone exposed no account. The root owner bound the exact handle through `ProviderAccounts::register_versioned`; foreign handles, wrong executor, unauthorized Actor and unlisted model failed. The selected pin reached one local echo Turn. Revocation denied another Turn without fallback. The initial withdrawal test found the account publisher’s stale slot retained the adapter; revoke now clears that slot, but a retained selection still prevents removal. After the last user dropped, removal and same-pin reinstall succeeded without reviving the old handle. Locked/offline: SDK host 2/2, Core lib 151 passed/1 existing ignore, native authoring 2/2, SDK 14/14; strict Core/SDK-host Clippy, example execution and scoped format/diff passed. No remote provider call, credential transfer, ABI change or durable catalog.
  - **JSONL compaction input and paid intent (§25):** new journal admission compares the proposed evidence bytes and complete prefix reference with the authorized history cut. `stale_plan_never_spends_or_mutates_a_different_head` refused bytes or provenance from another cut, a changed output budget, and a retained journal after the head advanced; zero provider calls. A competing handle with the same request ID and messages but a different budget could not settle the original intent. The exact finished result survived reopen and applied once without regeneration. The 520-Turn fixture retained all original Turn records across projection and restart. Locked/offline: Core compaction 3/3, JSONL compaction 5/5, strict Core/JSONL all-target Clippy, minimal CLI check (two existing warnings) and scoped format/diff passed. Historical replay keeps its original source checks. No log format change, extension activation, new spend route or physical history pruning.
  - **Replacing a local Provider binding (§25):** publishing v2 left v1 selectable. Explicit binding on the same account invalidated the v1 selection. Before the fix, even dropping that selection left v1 pinned by the account publisher’s inactive slot. Local registration now releases that slot as revocation does. `retire_replaced_provider_without_revoking_the_current_account` still refused removal while the old selection existed; after it dropped, v1 retired without revoking or re-registering v2. The original v2 invocation identity reselected exactly and its Agent completed one local echo Turn. SDK host 3/3, Core account 9 passed/1 opt-in benchmark ignored, publication 7/7, strict Core/SDK-host Clippy, local executable and scoped checks passed. No delegated replacement, automatic model migration, throughput measurement or remote provider call.
  - **Model changes on a selected Agent (§25):** an Agent built from a Provider selection retains that registration for shorthand prompts. Selecting an already-granted second model kept the v1 grant revision; an unlisted model was refused without changing the preference. After the account was rebound to v2 with the same models, the v1 Agent could neither switch back nor start a Turn. An explicitly selected v2 Agent completed the local echo Turn. Configured local defaults, delegated allowlists, and explicit-only payers retain their distinct behavior. Locked/offline: SDK host 3/3, Core lib 151 passed/1 existing ignore, delegated defaults 9/9, SDK 14/14; retained child, web Actor/payer, shared Control and native-source stdio each 1/1. The child ran on `--bin aw`; the `--lib` filter ran zero and is not counted. Strict Core/SDK-host Clippy and scoped format/diff passed. This checks new Agent selections, not the settlement of an active inference or external credential revocation.
  - **Payer for fresh JSONL compaction (§25):** the shared full/minimal entry point asks the Agent for its default selection instead of looking up an account by profile/model name. Rebinding the account did not let the stale Agent pay; an Agent requiring an explicit payer could not pay either. Both refusals left the three-Turn log byte-for-byte unchanged and made zero calls to the replacement. An explicitly selected current Agent compacted once. After a second summary settled, revocation and cold reopen, the no-default-payer Agent applied that result without another call; next Turn remained 4. Locked/offline: `fresh_compaction_needs_the_retained_payer_but_apply_does_not` passed on full and minimal, JSONL compaction 5/5, SDK replacement 1/1. Strict CLI lib/tests Clippy, minimal binary check (two existing warnings), scoped format/diff passed. Disposable JSONL and in-process Provider only; no new account grant, paid retry or storage format change.
  - **Selected native Project prompt Resource (#135, §25):** `compose_project_resource` takes an exact `ResourceHandle<PromptRegistry>` and renders host text through the existing Project catalog and prompt renderer. A foreign key, empty bundle, inline content or another Extension’s contribution failed before Project I/O. The approved two-line template rendered as quoted data. Editing it invalidated Project approval; reapproval alone still failed the registered template digest. After withdrawal and same-name/revision reinstall, only the fresh key rendered the new text. Restoring those bytes after trust revocation did not restore access. `job-3914-1605` exited 0: 7/7 locked/offline (3 host prompt, 3 UI prompt, 1 native authoring), strict durable CLI library Clippy, minimal library check and scoped format/diff. One existing durable test warning and two existing minimal warnings. Host rendering only: no Process Resource install, model-context admission, Tool grant or revocation of already returned text.
  - **Read-only native Compactor (§25):** `stage.compactor` publishes a typed definition on the Extension root. The host explicitly selects it against already-authorized history. Preview and paid planning use the same policy cut and canonical public prefix. An old snapshot, disabled policy and private continuation all refused before callback. The fixture saw Turns 1–2, not the retained third Turn; its preview matched the paid plan’s cut and source digest. An oversized result was refused, and same-pin reinstall did not revive the old handle. The SDK `prefix_outline` executable reported “Remember blue” from Turn 2 and all three original Agent Turns. Core compaction 4/4, native authoring 2/2, JSONL 5/5, minimal payer/reopen 1/1 and SDK host 3/3 passed locked/offline; strict affected Clippy and scoped format/diff passed. Native trusted code only; the output budget bounds what is returned, not callback resources. Preview neither grants history access nor applies a result, inserts model context, or invokes a paid summarizer.
  - **JSONL compaction destination (§25):** compaction checks the bound Session/branch and attached journal before fresh inference or applying a settled result. Each open JSONL owner has one in-memory incarnation shared by its cursors. `compaction_is_not_a_session_or_storage_owner_switch` refused a different bound branch, a sibling Session and a second private owner with an identical log. The second owner’s log stayed byte-for-byte unchanged on fresh and apply-only refusals; its settled request remained ready. A new cursor from the original owner compacted through Turn 2. Cold reopen with an unbound Agent still applied a settled result after payer revocation. Locked/offline: full and minimal CLI compaction 2/2 each, minimal activation/resume 1/1, JSONL lib 7/7 and integration 5/5; strict affected Clippy and scoped format/diff passed. Two existing minimal dead-code warnings. No persisted owner ID, format change, grant, network call or cross-process transfer.
  - **Native ProcessHook (§25):** the host explicitly selects a registered hook for one prepared pipe launch. It receives only `stdin_open` and may veto, not spawn. `native_process_hook_can_veto_but_cannot_authorize_spawn` ran an unselected interactive launch with zero callbacks, rejected the selected interactive preparation, and observed `NotStarted` when the hook continued but the final fence withheld spawn. The accepting fence received the original custody pin, the child printed `original` and exited 0. Foreign and retired same-pin handles did not enter the callback. Locked/offline: adapter Process 30/30, Process runtime 16/16, native authoring 2/2, ABI 2 extension 8/8; strict affected Clippy and scoped format/diff passed. Trusted native preflight only: no global activation, command/environment disclosure, executable transformation, containment upgrade or change to ABI 2.
  - **Native ProviderHook for a summary (§25):** the host selects one exact hook and payer for one `SummaryExecutor` request. `summary_provider_hook_sees_only_the_model_and_cannot_authorize_dispatch` refused a foreign handle, and denied source access caused neither intent nor callback. After checked intent the hook saw only `summary-model`. A veto or revoking the account inside the callback settled the original request as failed with no candidate or reported usage and zero Provider calls. Continuing with live authority made one tool-free call on the original identity and retained its reported usage without creating a Turn. Locked/offline: context flow 25/25, native authoring 2/2, JSONL compaction 5/5, minimal compaction 2/2 and native ProcessHook 1/1; strict Core Clippy and scoped format/diff passed. Two existing minimal warnings. This is an opt-in model-only summary preflight, not a chat/transport hook, request transformation, new paid route or retry.
  - **Grouped native registry qualification (§25, `e89bf69`):** 236 tests passed locked/offline; only the opt-in account contention benchmark was ignored. Core lib 152; capability sources 9, context flow 25, native authoring 2, SDK 14 and typed Hook pipeline 12; UI 12 and SDK host 3. Store Handler poll/ACK 2, SourceDriver maintenance 1, restored Handler lag/rebaseline 1; prepared ProcessHook 1 and CLI View isolation 2. The SDK `prefix_outline` executable used two earlier attempts and retained all three original Turns. Strict Clippy passed for Core, UI, SDK host, Store, tools adapter and the CLI binary; scoped format/diff passed. This qualifies the current native consumers together, not the missing staged Tool catalog, scoped durable State, dynamic Handler/ABI or physical containment and final release gates.
  - **Staged native Tool catalog (§25):** `PreparedExtensionTool` captures metadata once for a host-issued Extension source/epoch. The root stages the original `ToolRegistry` entry alongside other leaves; the host binds that same entry into an Agent without changing `ToolPolicy`. `staged_tool_binds_the_original_definition_not_an_actor_grant` rolled back a mixed-namespace registration, refused old/foreign keys and duplicate binding, and bound two Agents without another `Tool::spec` call. The wrong epoch granted nothing; the correct grant permitted one Write fixture call on the first Agent only. Revocation hid it again. Locked/offline: Core lib 152 passed/1 existing benchmark ignored, capability sources 10/10, native authoring 2/2, Tool loop 15/15, typed Hooks 12/12, ABI 2 extension 8/8 and SDK host 3/3. Strict Core Clippy, scoped format/diff and minimal CLI check passed (two existing warnings). Additive, trusted native publication only; no catalog removal, implicit activation, durable Tool migration or Process manifest change.
  - **Quiescent native Tool replacement (§25):** `replace_tool` checks the exact key, root revision, name, Extension and strictly newer host source epoch. Exclusive maintenance releases the inactive publication slot before checking live registration pins; this does not advance the root or leaf. `replacing_an_idle_catalog_tool_requires_a_fresh_source_epoch` refused a bound Agent, then its retained Tool selection after the Agent dropped. A retained snapshot, stale root, another Extension and reused epoch also failed. Success advanced root/leaf 2→3 with the sibling intact. Neither the old key nor the prior Write grant authorized the replacement; an exact epoch-8 grant made one new call and no old call. Locked/offline: Core 152 passed/1 opt-in benchmark ignored, capability sources 11/11, context flow 25/25, native authoring 2/2, SDK host 3/3 and ProcessHook 1/1; strict Core Clippy, scoped format/diff and minimal CLI check passed (two existing warnings). Native replacement only; no hot retargeting, grant migration, durable catalog removal or Process reload.
  - **Typed Event publication at Store commit (#106, Phase 5):** host and running-Turn publication check the exact `EventKey` before native encoding and hold its original registry fence only for the SQLite commit. Removing and reinstalling the same name/schema during encoding refused the old key and left the Store tail unchanged on both paths. Publishing an unrelated definition during encoding allowed the Event, advanced the tail and preserved its typed schema and host/Turn provenance. An idle Event reader neither pins Tool maintenance nor admits a commit after its publisher closes. `job-3914-1337` and `-1347` exited 0: 13 distinct locked/offline tests (Store hot reload, attached Turn, 2 Handler, 7 publication, native Event key and Tool replacement), strict all-feature/all-target core/Store Clippy, final Store test-target Clippy and scoped checks passed. `-1342` failed a fixture assertion: semantic-sync rows redact Event markers. The final test compares `through_seq` and checks that success advances it; no redaction policy changed. No schema migration, Process Event port, new Event authority or retry.
  - **Typed Event pages (#108, Phase 5):** `events_read_typed_page` uses the original Store scan, placement, disclosure and retention checks for one Agent and live Event key. At limit 1 a manual Event carrying `{n:99}` under the same subject did not displace the typed `{n:7}`; its ID matched the second ordinary row. Typed and ordinary checkpoints were not interchangeable. After Store reopen, a compatible reinstall replayed the original typed ID/value; the withdrawn handle, incompatible Rust payload and different schema checkpoint were refused. A different Actor could not establish a baseline. The typed checkpoint authenticates the stable schema, not the installation. `job-3914-1372` and final `-1374` exited 0: 5 distinct locked/offline tests (2 Event reader, placement, attached Turn/ACK, typed publication), strict all-feature/all-target Store/Host Clippy and scoped format/diff passed. Native non-waiting page only; no Process port, durable progress, Handler ACK or new storage format.
  - **Native typed checkpoint waits (#132, §§25–26.2):** `events_read_typed` uses the Store’s existing Event watch, exact typed registration and authorized page scan. A same-subject manual publication left the wait parked; typed `{n:7}` returned on wake. Replacing the key without a Store wake refused the old wait at timeout; the new compatible key replayed the original ID/value from the starting checkpoint. Native, host-origin and typed waits share one 4,096-row allowance across wakes and the deadline read. With a private two-row test ceiling, two nonmatches across wakes returned an empty page before `#ready`; its checkpoint resumed at `#ready`. `job-3914-1586` exited 0: 12/12 locked/offline (Event reads 5, scan 1, Handlers 2, attached Turn 1, host File replay 1, Store/Node Process pages 2). Final `-1589` repeated the five read tests with immediate-wake assertions; strict all-feature/all-target Store Clippy and scoped format/diff passed. Earlier `-1584` exited 101 while Clippy observed incomplete `End` pattern updates. No Process wait, cursor-format change, durable progress or ACK. The parking deadline does not bound trusted decoder runtime.
  - **Native Handler decoding during Event withdrawal (#124):** `EventTypeRegistryReader::decode` checks the exact registration again after native `Deserialize`, without retaining a registry snapshot across the codec. An unrelated registration during decode allowed count 1; removing the selected type during count 2 refused the value and preserved the original Event and pending receipt. A fresh key for the same schema decoded that receipt; the index contained `[1, 2]`, and the host ACKed separately. `job-3914-1528` reproduced the stale return; `-1530` caught a later fixture publication still using the withdrawn key. Corrected `-1531` exited 0: 9/9 (Store Handlers 2, Event reads 3, native key 1, typed publication 1, Store/Node pages 2), strict core/Store library and test Clippy, scoped format/diff. No native sandbox, rollback of codec effects or change in disclosure authority.
  - **Delayed Handler suspension (§25.7):** `events_handler_prepare_suspend` targets an active registration and baseline on the original open Store. `target.suspend` requires current service authority, checks Store/restore generation, registration and activation generation in the same immediate transaction as administrative suspension, and never consumes a receipt. The Handler fixture refused wrong service authority, suspended with a receipt outstanding and resumed that exact receipt after compatible reinstall. A late suspension for the old registration could not stop the replacement at generation 1; a late generation-1 target could not stop the same registration after rebaseline to 2. A private backup restore invalidated the old StoreScope and cold reopen did not revive the weak owner. Locked/offline: Handler 2/2, restore/reopen 1/1, placement 1/1 and native Handler leaf 1/1; strict Store Clippy and scoped format/diff passed. This fences a durable selection, not a Process incarnation or proof of exit. No new wire field, cursor baseline, ACK, automatic restart or schema change.
  - **ABI 2 manifest byte limit:** `describe` checks the received JSON object before typed decoding, rather than re-encoding a normalized value. A real child sent the same pinned offer with whitespace inside its object: 131,072 bytes passed; 131,073 bytes returned the manifest limit error. The outer 256 KiB frame bound and serialized, correlated reply fence remain. Locked/offline: adapter 9/9, Rust peer 3/3, strict adapter Clippy, stock builds and pinned discovery passed. The initial render assertion omitted the peer’s literal untrusted-data suffix; the unchanged binaries returned the exact `Hello, Ada! (untrusted extension data)` on recheck. Scoped format/diff passed. No new callback, grant, ABI or retry.
  - **ABI 3 discovery (Phase 6 item 1):** explicit `--extension-abi 3` sends one `describe` per selected child on the bounded Process transport. The wire decoder checks correlation and manifest identity; discovery checks the optional revision and compiles every input and result schema offline. A real peer advertised `review/brief` with a requested read port. An invalid result schema, wrong revision and mismatched reply were refused. Stock CLI discovered `review@demo.1`; rendering, discovery with a grant, and an ABI 2 peer under ABI 3 selection all failed without fallback. ABI 2 pinned discovery and alias rendering still passed. Locked/offline: adapter 10/10, wire contract 3/3, Rust peer 3/3; strict adapter/CLI Clippy, minimal CLI check (two existing warnings), scoped format/diff passed. Inspection starts trusted code but neither publishes a definition nor grants ports. ABI 3 invocation, nested calls and durable reload remain open.
  - **TypeScript ABI 3 View offer (Phase 6 item 10):** `serveViewOffer` reuses the ABI 2 SDK’s bounded UTF-8 JSONL framing, but answers only one ABI 3 `describe` for the selected name. The Node child echoed `h:18446744073709551615` exactly, sent one reply for two queued requests and disclosed no offer on a name mismatch. Plain JS could not advertise a write port through this View helper. Stock `aw` received `review/brief@v1` with a requested `state_read` port; wrong name, wrong revision and ABI 3 render were refused. ABI 2 alias rendering still returned `Hello, Ada!`. Node real-child tests 6/6, locked/offline Rust discovery test 1/1, offline Deno type/lint/format, stock CLI build and scoped diff passed. View metadata only: no View execution, State read, port grant or broader ABI 3 author-role claim.
  - **Mixed TypeScript ABI 3 offers (Phase 6 items 8–10):** `serveDefinitionOffer` describes the existing dynamic roles in one manifest. Plain JS advertised all twelve roles together; duplicate `(role,id)`, native-only Provider, malformed State, invalid ports and excess Tool/Hook/View counts each rejected the whole offer. Stock `aw` discovered `notes@demo.1`: Event and State both named `count`, State schema 2 distinct from interface version 1, and `indexer` requesting `state_append`. Wrong pin, grant and render were refused; View-only discovery and ABI 2 rendering still passed. Node 7/7, locked/offline Rust discovery 1/1 and wire contract 3/3, offline Deno type/lint/format, strict adapter Clippy, stock build and scoped diff passed. This is declaration authoring, not registry publication, callback dispatch, port access, durable State or Handler activation.
  - **Pinned ABI 3 Actions with one scoped setting (#97):** `install_process_actions` publishes one explicitly pinned, Action-only offer at the expected native registry revision. A real Node child returned `permission_denied` with no setting release, then `Welcome, Ada!` with the exact key/value on a fresh invocation. Shell peers exercised an undeclared port, wrong key, stale scope, duplicate ID, exhausted credit, malformed result, correlated unknown outcome, busy reentry and cancellation. Uncertain dispatch retired sibling Actions on the same connection, without retry. `job-3914-1204` and `-1210`: adapter 10, Actions 4 (including opted-in Rust-to-Node), wire contract 3, port validators 5, Node 8 distinct tests passed; strict adapter/control Clippy, offline Deno type/lint/format, scoped Rust format/diff and stock CLI discovery/render-refusal checks passed. Only the SDK invokes; no cross-Action recursion, other port service, durable Handler activation, automatic reload or stronger OS containment.
  - **Explicit Process Action reload (#98, Phase 6 item 7):** a real peer recorded invocation and exited before reply. Dead sibling definitions stayed unavailable; an outstanding implementation pin refused withdrawal. Stale-root install started no child. A freshly described candidate conflicting on its second Action published neither; a wrong pin left the empty registry unchanged. Explicit install of the same advertised revision published both at root 4, neither former handle resolved, and the child trace showed four describes and one invocation before the host initiated any new calls. A new call still needed its own setting release. `job-3914-1226`: five Action integration tests passed locked/offline (Rust-to-Node included), strict all-target adapter Clippy, shell syntax, scoped format/diff passed. Withdrawals are per handle; replacement publication is atomic. No automatic restart, Handler resume, process-tree exit proof or uncertain-effect reconciliation.
  - **Process Handler loss and explicit attachment (#99, Phase 6 item 7):** `install_process_handler` publishes one pinned Handler definition; the host separately selects the Event pattern, delivery schema and service authority. The real peer returned a result and exited before ACK. Host-driven suspension preserved the outstanding receipt. An active cursor, an equal registration revision from a fresh registry and an incompatible delivery schema each refused attachment. A newly described compatible registration resumed generation 1 with the same Event and receipt; only the host ACKed, without invoking the replacement for that Event. During the next callback, busy was not loss; cancellation retired the connection and the exact activation was suspended. `job-3914-1246` and `-1248` exited 0: 19 distinct locked/offline tests (real-child Handler 1, Store Handler 2, restored lag 1, adapter 10, Actions 5 including Rust-to-Node). Strict all-target Store/Host/adapter Clippy, minimal host build, shell syntax and scoped format/diff passed. `-1240` failed on a newline in a fixture argument; the corrected peer uses a script path, not relaxed validation. No unattended watcher, automatic restart, cross-platform containment claim or reconciliation of an uncertain effect.
  - **TypeScript Process Handler (#100, Phase 6 items 7–10):** `serveEventHandler` shares the scoped Action dispatcher. The pinned `ready/report` peer received only `{count:3}` and returned `Ready: 3`; the full Event payload with an extra field failed the selected schema before dispatch. The host polled the same receipt after success, ACKed it separately and then saw an empty cursor. A plain-JS peer recorded zero callback entries for invalid input or a wrong role; a thrown callback returned `unknown_outcome`, recorded one entry and did not process the queued call. `job-3914-1258` exited 0: Node 9, locked/offline host Handler 2 and adapter Actions 5 passed, including both opted-in Rust-to-Node tests. Strict host test-target Clippy, offline Deno type/lint/format, scoped Rust format/diff and stock CLI discovery passed. This author path returns text; it does not grant Event reads, ACKs, side-effect idempotency or Process containment.
  - **Atomic mixed executable offer (#101, Phase 6 items 1, 3, 7–8):** `install_process_callbacks` checks every selected Action pin and one Handler pin against one complete offer. The fixture used the same local ID for both roles. A conflict registering the Handler left zero new Actions and no root revision change; missing or wrong Action selection also published nothing. The exact set advanced the root once without activating a subscription. After explicit attachment, the Handler returned on `h:2`; its sibling Action returned correlated `unknown_outcome` on `h:3`. Both became unavailable. The host suspended the bound Handler only; an unrelated active Handler still polled its original receipt. `job-3914-1263` exited 0: host Handler 3, adapter 10, Action 5 (18 locked/offline tests), strict all-target host/adapter Clippy, shell syntax and scoped Rust format/diff passed. One Handler plus Actions only; no mixed-port grants, automatic ACK/replay or general multi-Handler installer.
  - **Typed mixed callback routing (#102, Phase 6 items 8–10):** `serveActionHandler` shares one dispatcher but selects the parser and callback by role and local ID. The real `ready@demo.2` peer advertised an Action and a Handler both named `report`. The Handler received only the released count and returned `Ready: 3`; the Action on the same connection was denied the unreleased setting, then returned `Operator: review` with an explicit prefix release. The same durable receipt remained pending until explicit ACK. Handler-only `ready@demo.1` still ran. `job-3914-1269` exited 0: 9 Node tests, 4 host Handler tests and 5 adapter Action tests passed (Rust-to-Node included); strict host test-target Clippy, offline Deno type/lint/format, scoped Rust format/diff, stock build and discovery of the two distinct port lists passed. No other role, new grant, durable State or implicit delivery.
  - **Scoped Process model choices (#103, §§25.6/25.7, Phase 6 duplex):** `ProcessInvocation::with_models` accepts the caller's current `ProviderSelection` and explicitly released alternatives from that exact registration. `ctx.models.read()` checks the selected definition’s port and live account grant at each read. The real `choices@demo.1` Action returned only `work, review` (selected `work`), omitting another allowed model. A prepared release was denied after revoke/same-name reinstall; a fresh release on the same Process returned only `review`. Wrong caller, foreign pool, duplicate model, undeclared read, unreleased read and declared-but-ungranted select were refused. No provider call, account enumeration, model change, inference authority or durable State. `job-3914-1290`: 6 adapter Actions and 4 host Handlers including Rust-to-Node, 9 Node tests, strict adapter/control/host all-target Clippy, stock build/discovery (`models_read` only), offline Deno, shell and scoped checks passed. The default-feature port filter ran zero and is not counted; `job-3914-1297` with `wire` passed 5 port validators and 2 wire contracts (26 tests total). This qualifies read-only disclosure on an Action, not separate Handler model-read delivery or general nested cross-extension calls.
  - **Multiple exact Process Handler selections (#104, Phase 6 items 1, 3, 7–8):** `install_process_callback_set` publishes every selected Action and Handler or none. Each Handler has its own selector and delivery schema. A duplicate, a one-Handler selection from a two-Handler offer, and a conflict staging the second Handler all failed without leaking the first. With reversed selection order, both handles returned in manifest order at one new root revision; neither cursor existed until separately attached. A real shell Process returned `received` for the first Event and `unknown_outcome` for the second. Both callbacks retired; suspending the first left the second receipt pollable until its own binding suspended it. After explicit withdrawal, fresh describe and separate reattachment, both original receipts resumed at generation 1. Sibling ACKs failed. The host ACKed only the successful result, without re-invoking either callback. Corrected `job-3914-1312` exited 0: 5 host Handler and 6 adapter Action tests including Node peers, strict affected all-target Clippy, shell syntax and scoped format/diff passed. `-1310` did not compile and is not counted. No group activation, automatic watcher/replay, new Store authority or multi-Handler TypeScript helper in this checkpoint.
  - **Typed Handler sets (#105, Phase 6 items 8–10):** `defineEventHandler` binds each typed parser to its callback; `serveHandlerSet` serves those pairs over one connection. The real `ready@demo.3` peer received a count object for `report` and a string for `title`, returning `Ready: 4` and `Title: Draft`. The host released only those fields of the same Event and each original Store receipt stayed pending. Passing the count object to `title` returned `invalid_argument`; the queued callback was not serviced. Stock discovery reported the two distinct schemas with empty requested port lists. `job-3914-1319` exited 0: 10 Node, 6 locked/offline host Handler and 6 adapter Action tests passed, including Rust-to-Node; strict host test-target Clippy, offline Deno type/lint/format, stock build and scoped Rust format/diff passed. No group ACK, automatic activation, new port or wider containment claim.
  - **Model reads during Handler delivery (#107, Phase 6 duplex):** the real `ready@demo.4` / `report@v2` Handler requested only `models_read`. A release prepared before revoke/same-name reinstall returned `permission_denied`; a fresh release on that same Process returned count 3 and only the selected name `draft`, not another allowed model or private Event field. A subsequent plain invocation was refused. The same original Event/receipt was still pending until a separate host ACK. `job-3914-1359` exited 0: 7 locked/offline host Handler tests, the exact Action model-read regression, 10 Node tests, strict host test-target Clippy, offline Deno and scoped checks passed; the stock CLI described the exact offer. No inference, model selection, receipt-based model grant, new port or change to Handler activation.
  - **One released Process Event page (#109, Phase 6 duplex):** optional `aw-extensions/store-events` serves `ctx.events.read` from one original Store, exact Actor grant, Agent, pinned `EventKey<Value>`, typed checkpoint and row limit. The real `counts@demo.1` Action read typed `{n:7}` with the original ID, not the preceding same-subject manual Event. No release, wrong pin/position, second read under the same release, revoked/regranted access and a replaced registration were refused. A malformed Store checkpoint returned `unavailable`; a fresh release of the returned cursor read `{n:8}`. `job-3914-1393` and final `-1397` exited 0: 30 distinct checks (1 Rust-to-Node Event page, 6 Actions, 5 wire port validators, 7 host Handlers, 11 Node tests), strict adapter/control all-feature/all-target Clippy, offline Deno, stock discovery and scoped checks passed. No default normal Store dependency. Full authorized payloads, no field masking, baseline selection, wait, publication, durable progress or ACK. A cancelled blocking Store read may finish locally; it cannot write a receipt or send a reply itself. No separate Handler Event-read delivery or general cross-extension dispatch qualified.
  - **Typed Process Action inputs (#110, Phase 6 authoring):** `defineAction`/`serveActions` pair each input schema and synchronous parser with its typed callback; existing text Actions and heterogeneous Handlers use the same dispatcher. `counts@demo.2` advertised a string `read` and an object `page({after,limit})`, both returning text. In the Rust/Node Store fixture sibling inputs failed host validation; asking for two rows under a one-row release was denied. A 34-row authorized page exceeded the wire body: `limit_exceeded`, not a partial result. A new two-row release at the original checkpoint returned the first two original IDs and payloads; its cursor resumed at row three. Plain JS invalid/rejected-Promise parses never entered the callback or served queued input. `job-3914-1414` exited 0: 27 tests (2 Store/Node pages, 6 Actions, 7 host Handlers, 12 Node), strict affected test Clippy, offline Deno, stock two-Action discovery and scoped checks. No extra port, ACK, automatic retry, generic typed result or cross-extension dispatch.
  - **Handler receipt versus Event page grant (#111, Phase 6):** `counts@demo.3 --handler` received only a checkpoint from an inbox delivery. Revoking the Actor’s View of a different Agent (meter) prevented creating a page release without disturbing that delivery. After regrant, both the checkpoint alone and the old release returned `permission_denied` on the same child. A fresh release returned the original meter Event ID and full `{count:7,unit:"watts"}`; its cursor reached the end of that stream. The original inbox Event/receipt remained pending until separate host ACK. `job-3914-1423` exited 0: 8 host Handler tests, 2 adapter Event pages and 12 Node tests passed, with strict affected test Clippy, offline Deno, stock Handler discovery, minimal host dependency tree and scoped checks. One Store, two Agents, no cross-Store grant, port addition or implicit progress. The `process-handler-events` host feature composes the existing opt-ins; neither Store nor adapter became a direct default host dependency.
  - **Process Event pin versus durable checkpoint (#142):** the Node `counts@demo.1` Action requested `meter/count@native.1`; the host returned `permission_denied` even though the released `native.0` registration was still live. The native Store reader refused the old checkpoint with schema 2. With `native.1` explicitly registered at the original schema 1, a fresh release let the same peer read the original `native.0` row ID and `{n:7}`, not the untyped `{n:99}`. A page released before the next publish saw `{n:8}` at read time; fresh authorized replay retained that row’s ID and data across Store reopen. `job-3914-1647`, `DL200_PROCESS_EVENT_REVISION_EXIT=0`: 7/7 locked/offline (two real Node Action page fixtures, five Store Event-read tests), strict adapter Event-page test Clippy, scoped format/diff. No production, wire or durable format change; no Process wait, ACK, rebind or schema migration.
  - **Unused Event page does not own the Store (#112):** `job-3914-1427` reproduced the exclusive reopen conflict with one idle `ReleasedEventPage`. It now keeps a `WeakSessionStore`, also used by delayed Handler suspension. Only the read worker upgrades the original handle; no path reopen or successor lookup. With the old release still held, ordinary `SessionStore::open` reacquired the same directory’s `owner.lock`. The same child got `unavailable` for the old release; a freshly authorized release replayed the original Event ID and `{n:8}` at the saved checkpoint. `job-3914-1429` exited 0: 2 Rust-to-Node Event pages, 1 Store restore/lag/reopen and 8 host Handler tests passed; strict all-feature/all-target Store/adapter Clippy and scoped format/diff passed. In-flight reads may retain the Store until they finish. No lock deletion, restore-generation bypass, progress or ACK.
  - **Scoped registered Tool pins (#113, Phase 6):** `with_registered_tools(&caller,&agent,names)` selects at most 32 exact, version-pinned Extension Tool registrations through the Agent’s original `ToolBindingAuthority`. The real `inventory@demo.1` Action saw `metrics/count@r2` only, without a Tool grant, schema or availability callback. Withheld release denied; explicit empty returned `[]`. Wrong Actor, duplicate/unknown name and an unversioned member refused preparation. A peer requesting undeclared inspection, callable/visible lists or a visibility change got `permission_denied`. Rebinding the same Tool for the same Actor on a successor Agent did not revive the closed owner’s selection; fresh release worked on the same child. `job-3914-1439` exited 0: 46 tests (7 Actions, 5 wire port validators, 11 native capability sources, 2 Event pages, 8 host Handlers, 13 Node), strict adapter all-feature/all-target Clippy, offline Deno, stock discovery and scoped checks. Selected definitions are pinned while held; inspection neither enumerates the catalog nor grants model visibility, Tool execution or inference.
  - **Combined callback read releases (#114, Phase 6):** one `ScopedProcessInvocation` can carry explicit model, Tool registration and optional Event page releases. A second release of the same kind or a different Actor is refused before dispatch. `inventory@demo.2 --with-models` needed both releases; either construction order returned only `metrics/count@r2` and the selected `model`. With one credit, a second peer verified its model reply, then asked for registered Tools: `nested callback calls exhausted` retired only that connection. The Event regression used the scoped builder and rejected a second page release. `job-3914-1447` exited 0: 8 Action, 2 Event page, 8 host Handler and 13 Node tests (31 total); strict adapter all-feature/all-target Clippy, offline Deno, stock discovery and scoped checks passed. Shared Actor, credit and deadline are not substitute grants. No general cross-extension dispatch, extra credit, inference or Tool invocation.
  - **Exact Action-only selection (#115, Phase 6):** `install_process_callback_set` accepts a nonempty set of individual Action pins without a Handler. It uses the same complete-offer comparison and atomic root publication as mixed sets. With `demo=v1`, omitting `read` or changing the selected contract version of `plain` left the root at revision 0 with no Actions. Supplying both pins in reverse order published revision 1 with handles in manifest order (`read`, `plain`) and no Handlers; `read` still needed its own released setting to return `brief`. `job-3914-1459` exited 0: 9 Action and 8 host Handler tests, strict adapter all-feature/all-target Clippy and scoped format/diff. Existing whole-package Action installation is unchanged. Member pins identify advertised versions, not code integrity, schema digests or grants.
  - **Custom Event payload bounds (#116, Phases 5–6):** the Store and ABI 3 use `validate_custom_event_data` on the canonical JSON value. It checks object shape and depth with bounded traversal, then counts compact bytes without allocating a second encoded copy. `typed_event_data_counts_escaped_bytes_before_committing` rejected 4097 bytes, depth nine and a scalar without advancing the Store tail; the exact 4096-byte escaped value and depth-eight object committed and replayed unchanged. `job-3914-1468` exited 0: 5 ABI 3 port tests, 3 Store page tests, 1 host/Turn registration-fence test and 2 Rust-to-Node page tests. Strict all-target/all-feature Control and Store Clippy and scoped format/diff passed. This bounds payload validation, not trusted native serialization, Process resource use or authorization.
  - **Grouped Process host/author qualification (#117, `39594ff3`):** `job-3914-1480` exited 0. All 64 tests passed: Process owner 16, ABI 2 Rust peer 3, ABI 3 wire/schema 3, adapter unit 10, Actions 9, opt-in Event pages 2, host Handlers 8 and Node SDK 13. Offline Deno checked the TypeScript authors. The rebuilt minimal CLI rendered both ABI 2 greetings, described ABI 3 `ready@demo.2` with Action and Handler both named `report`, and refused ABI 3 rendering and a mismatched ABI 2 child. Minimal Host has no direct Store/adapter dependency; the default adapter has no Store dependency. Strict Clippy passed for Process, adapter, Rust peer and the opted-in host Handler test. The minimal CLI build retained its two known dead-code warnings. This covers the shipping ABI 2 path and explicit ABI 3 subset on this host, not OS containment, all dynamic roles, durable State or nested cross-extension calls.
  - **Host resolution of an exact ordinary setting (#118):** `aw::extension_settings::resolve_key` rejects a same-named foreign key before opening config. The `greeter@demo.1` fixture resolved the saved user value, refused an unapproved Project, then returned `Welcome` from `TrustedProject` after explicit approval. The real Action returned `permission_denied` without a release and `Welcome, Ada!` with that one value. Editing the approved file blocked fresh resolution even with a CLI override; the next invocation without a release was denied. A copied scalar is not revocable; no automatic config disclosure, Vault access or new CLI grant. `job-3914-1490` exposed a missing explicit config file in the fixture. With a saved user setting, `job-3914-1493` passed 7/7 (host settings 4, typed registry 2, adapter/Node Action 1), strict durable CLI library Clippy and scoped format/diff. The durable-only library test build warned about the unrelated unused `resume_web_text` method.
  - **Native ordinary setting to ABI 3 scalar (#144):** opt-in `aw-cli/native-ui` prepares one `ReleasedSetting` from the original `PinnedSetting<T>` and returns its source to the host. It rechecks definition membership after config/Project I/O without holding a registry snapshot during the scan. A same-name, same-version reinstall did not revive the old key; unset stayed unset, `2^53−1` was exact and `2^53` refused rather than rounded. The real `greeter@demo.1` Action returned `Welcome, Ada!` only with the released value; a changed Project source prevented fresh preparation even with a CLI override. `job-3914-1656`, `DL200_NATIVE_SETTING_RELEASE_EXIT=0`: 9/9 locked/offline (five host settings including Node, two UI settings, two native authoring), strict UI all-target and opted-in durable CLI library Clippy, minimal library check, scoped format/diff. Existing unused-method warning in the durable test build and two minimal warnings remain. The copied scalar is not revocable; no recipient selection, automatic transfer, secret port or new default feature.
  - **Secret-setting Store identity and revision before vault I/O (#141):** the host Service refused a private read against a different Store; the registered setting remained readable through its own Store until the Actor settled. SET checks owner, writer, branch, expected revision and capacity in one writer transaction before opening the vault. A stale first SET created neither key nor items. With existing material offline, a stale replacement conflicted and an exact replacement returned I/O with the original redacted fact unchanged. `job-3914-1641`, `DL200_SECRET_SET_SCOPE_EXIT=0`: 5/5 locked/offline (offline settings, real disk CAS/restart, direct Queue and model disposition through the shared publication helper, host Service/manifest), strict Store all-feature/all-target and CLI library/tests Clippy; scoped format/diff passed. No Process secret port, State storage, power-loss cleanup or physical erasure claim.
  - **Host-only secret-setting recovery (#131):** private read, post-reset unlink and retired-file cleanup open existing vault material without reacquiring the Store connection. An empty retirement sweep created neither key nor items. With the fixture key/items withheld, redacted metadata remained readable; the private read failed, and the revision-fenced reset committed `Removed` before reporting an I/O error. Cleanup failed while the vault was offline. Restoring the same material let the host unlink the retired file once; a sibling setting remained readable. `job-3914-1575` exited 0: offline reset and existing disk/CAS/restart 2/2, SecretStore 6/6, typed settings registry 2/2, strict Store all-target Clippy and scoped format/diff. Store-boundary recovery only; no Process secret port, ordinary setting disclosure, physical key recovery or erasure guarantee.
  - **Synchronous ABI 2 Tool input parsing (#120):** `defineTool` uses the same synchronous parser-result check as ABI 3 Actions/Handlers. Before the fix, the fixture entered `run` three times: for a valid input, a rejected parser Promise and the queued successor. With the fix, a valid input still completed an async `run`; a Promise or thenable produced the ABI 2 failure reply, with no subsequent callback entry. This guards dispatch, not the behavior of trusted parser code. `job-3914-1508` exited 0: Node SDK 14/14, adapter 10/10 and Actions 9/9, offline Deno check, scoped fmt/lint/diff and strict adapter Clippy passed. The stock minimal CLI rendered `Hello, Ada!` with its two existing build warnings. No wire, grant or retry change.
  - **Typed Event rows in a Process callback (#122):** `defineEventReader(pin, parse)` captures the selected pin and parses one complete page in the child. The `counts@demo.4` Action requested two rows; a one-row release was denied. With a fresh two-row release it returned the original two IDs and total `1`; the Store resumed its cursor at count `2`. Plain JS retained the original pin after its input object changed and returned no page on a malformed second row or rejected parser Promise; each attempt made one read. Parsing is after full payload disclosure, not a field mask, automatic next page or ACK. `job-3914-1518` exited 0: Node SDK 15/15, real Store/Node pages 2/2, host Handlers 8/8. Offline Deno, strict Event-page test Clippy and scoped format/lint/diff passed. The minimal CLI described `total` with just `events_read` and retained its two existing build warnings.
  - **Voluntary suspension of one live Process Handler (#123):** after `ready@demo.2` returned `Ready: 3`, the host consumed its binding with `suspend(&authority)`. The original Store reported `Suspended` and refused ACK; the still-live sibling Action refused a missing setting and returned `Operator: review` with its own release. After explicit Handler removal, fresh `describe` and compatible attachment, the original generation, Event and receipt were unchanged. The host ACKed that receipt once without invoking the replacement. Both voluntary suspension and observed loss use the one-use target captured at attachment; neither suspends by name. `job-3914-1524` exited 0: opted-in host Handlers 8/8, Store Handler unit tests 2/2 and restored lag/rebaseline 1/1. Strict host library/test Clippy, minimal host check and scoped format/diff passed. No automatic restart, cancellation, receipt settlement or Process termination guarantee.
  - **Native name checks before ABI 3 callback startup (#138):** installation uses the original native registry’s namespace validator and, for individually selected Actions/Handlers, its local ID validator. In the traced peer fixture, the `Demo` namespace and `local.part` Action/Handler selections started no child and left registry revision zero. A valid selection still started and described the Process; wrong package revision and a registration conflict discovered after `describe` did not publish. Discovery alone still accepted the wire-only `brief.v1` View ID. `job-3914-1625`, `DL200_CALLBACK_NAME_PREFLIGHT_EXIT=0`: 29/29 locked/offline (10 adapter, 9 Action, 9 Process Handler, 1 native authoring), strict core/extension all-feature/all-target Clippy and scoped format/diff. No wire grammar change, executable attestation, preflight of unadvertised names, or new installation/port authority.
  - **Process Handler component pin versus delivery schema (#134):** `install_process_callback_set` retains the selected member revision/interface in the original Handler key, independently of the host’s delivery schema. The checked host resolver returned the same `Arc` for `review/indexer@r1`, interface 2, schema 7. It refused package revision `v1`, interface 7, schema 8 and the equal-version shorthand. Store attachment still refused an incompatible delivery schema and resumed the suspended generation and original receipt on a compatible reinstall; resolution alone did not attach, invoke or ACK. `job-3914-1600` exited 0: 15/15 locked/offline (native Handler leaf 1, frozen host composition 3, Process Handlers 9 including Node peers, Store Handlers 2), strict core/extension/host Clippy, minimal host build check and scoped format/diff. No wire or durable descriptor migration, code-integrity guarantee or change to Process lifetime.
  - **Typed Actions alongside Process Handlers (#128):** the TypeScript mixed-offer helpers accept `defineAction(...)` as well as text Actions. On one `ready@demo.5` connection, Handler `report@v1` parsed `{count:3}` and returned `Ready: 3`; Action `report@v2` parsed `{title:"review"}`, refused a missing setting and returned `Operator: review` only with its own release. Neither return ACKed the receipt. The Node peer rejected each sibling’s input before requesting a port or handling the queued call. `job-3914-1556` exited 0: Node SDK 16/16, opted-in host Handlers 9/9, Actions 9/9; offline Deno, strict host test Clippy and scoped format/lint/diff passed. No wire, grant, cross-callback invocation or durable cursor change.
- [x] **Phase 7** — [migration cleanup and final qualification](IMPLEMENTATION.md#phase-7--migration-cleanup-and-final-qualification).
  - [§26.7](SPEC.md#267-migration-from-the-v36-job-only-event-substrate):
    only old-writer fixtures still publish legacy subscription/pending JSON.
    New revisions use the Event source owner. Migrated sources keep the
    settlement watermark, live translations and Input provenance needed for
    recovery and disclosure. No second delivery, replay or migration owner.
  - The six Jobs tools use Agent refs. `jobs_subscribe` survives only as a
    historical grant digest label and in tests. Private Session backing,
    v1 recovery locators and signed peer grants are not DL-200 addresses.
    Keep original Queue and pause recovery; no automatic conversion, storage
    contraction or 017 mount/config-v13 change.
  - <a id="dotlink-candidate-check"></a>**27 December, signed tail reads.**
    AW `1b2eb4f4`, dotlink working tree at `e067370` with the original
    local Job edits and published AW pin `20f42f2d`. Built with
    `cargo test --no-run -p aw-mcp --lib`; ran `--ignored live_dotlink_stdio`
    on the test binary. Typed media and Graph node output passed. The
    shared manager reads without credit; dotlink credits only the raw
    bytes fitted into the reply.
    A tail followed by another nonzero offset could not ACK the gap.
    Reading the prefix permitted explicit ACK. No new delivery owner.
  - **19 December, offline dotlink qualification passed.**
    Dotlink 0.14.3 with approved local fixes over `c054bccf`; no repin.
    Tested its original AW `20a63a4` lock and the same source in a disposable
    workspace with a Cargo patch for this AW candidate. Linux `cargo tree`
    confirmed local AW throughout. No third-party version changes: allowing
    compatible `rustix` in `aw-tools-fs-unix` retained AW’s 1.1.3 (47 tests)
    and dotlink’s 1.1.5 (`tempfile` 3.27.0 requires `^1.1.4`).
    Two initial failures reproduced on the original pin. A Graph shell now
    reserves its drain pair without sealing registration for later nodes;
    Job completion and shutdown still seal and wait. The sibling test
    checks actual output. Unproven stop plus unknown exit retains the
    request but asserts `Unknown` and incomplete, not a known failure.
    Locked/offline with `AW_BASH`: **each** build passed 149 `--bin dotlink`
    tests (Jobs, Graph, Process, Remote Start, shared conformance) and all
    10 `--test stdio_tools` cases. Original pin: strict all-target Clippy
    and format passed. AW `-p aw-mcp --lib live_dotlink_stdio_preserves_ -- --ignored`
    passed 2/2 against the candidate-linked binary (typed media, Graph
    read/ACK credit). No HTTP, real-provider or release claim.
  - **Bounded native Event delivery:** retired the epoch-free host scheduler
    entry point. `deliver_event_wake_window` carries the selected rule and
    recipient writer epoch into the same Store scan as attached recovery.
    It accepts Inputs only; it does not project Queue work or signal. The
    separate offline v54 path still requires a live translation, and
    directory watches still need their original file grant. Locked/offline:
    22 Store and CLI tests passed, including stale-writer rejection, v54
    cutover, one-shot recovery and causal Turn binding. Watch delivery
    now rechecks the issuing Project before accepting a pending marker.
    Archive refused catch-up and re-enable; earlier Inputs, keyed replay
    and disable survived. Twelve Store tests, strict Store Clippy and
    format/diff passed. No schema change.
  - **Exact Queue fact reads:** the Queue owner selects the current audit
    fact for owner metadata and Send receipt replay, and the original fact
    for v54 overlap. Exact reads decode one selected fact without opening
    the payload. The full custody scan still owns Queue capacity and
    admission. Seventeen Store and two CLI tests passed locked/offline,
    including encrypted reopen, v54 overlap and keyed Send replay.
    The bounded audit scan decodes directly from SQLite and moves facts
    into the current-by-ID projection. Single-fact mutations keep only the
    selected receipt when they do not need the full history. Audit order,
    capacity checks, v54 overlap and original writer gates are unchanged.
    Locked/offline: seven Store unit tests (`v54_cutover_`, `queue_execution`),
    six Store integration tests (`aw_p6_9b2_queue_`, `model_queue`) and two
    CLI `host_control` replay/disposition tests passed; strict Store Clippy
    and format/diff passed. The first CLI command used the binary name
    instead of the `aw-cli` package; no tests ran on that attempt.
    The Queue owner also supplies the original Pending fact and current
    disposition in one branch-bound read for Send, initial tasks, staged
    Followup, paired trials and cancellation. Only the Send projection
    formats the audit timestamps; its proof still derives from the
    original ciphertext reference. Locked/offline: 17 Store, two CLI and
    three MCP Task tests passed, including edits and reconnect. No wire,
    schema or authority change.
  - **Source Job and Agent observation:** versioned Source Job reads reuse
    the exact parent Turn's View and disclosure checks in the original
    snapshot. Source registration and settlement reuse the original Control
    and writer checks in their transaction. Compact Agent reads skip the
    digest used only for version comparison. The existing fixture kept the
    same stopped-Job version when the parent settled, and matched compact
    and versioned active Agent values before source revocation. Locked/offline:
    11 Store tests (`observation`, `host_operation::sources`, both v54 cutovers)
    and three CLI library tests (bound source, live file watch, Agent wait)
    passed. Strict Store Clippy and format/diff passed; no version, schema,
    grant or physical release change.
  - **Event source revisions:** system and custom Events reserve a revision
    with one bounded SQLite statement in their original publication
    transaction. Native writers no longer supply an expected revision;
    finite and clock Jobs retain their first-transition fences. The v53
    fixture still checks alignment. The v54 fixtures verified a preserved
    cutover, revision exhaustion without wrap, and original Input replay.
    Locked/offline: 22 Store and three CLI tests passed (including the
    optional schedule emitter and real file watch). No schema or wire change.
    Agent and Turn settlement use the exact Agent key and canonical ref,
    not a reconstructed Session/branch binding. The emitter borrows the
    one or two sibling Events; the migrated watermark and original View
    check remain. Ten Store tests passed, including delegated lifecycle,
    unattached results and both v54 cutovers, plus strict Store Clippy
    and format/diff.
  - **Child listing router:** removed six pre-observer Agent/Turn page and
    proof hooks. Local and foreign Agent children and local Turn children
    use the original observed contracts, including writer and lookahead.
    The Store pager, foreign Turn proof, cursors and wire are unchanged.
    18 adapter and 24 CLI Jobs tests passed locked/offline (three opt-in
    tests skipped). Local finite rows and anchors now share `finite_list_scope`;
    row proof receives the original writer, not just the final page proof.
    The Store test refused a stale writer and wrong provenance. 20 adapter,
    one CLI library and six routed Jobs tests passed locked/offline.
    No retired hook references in tracked dotlink or Histate Rust source;
    not downstream build or runtime qualification.
  - **Mixed root listing:** removed the ref-only `AgentJobRouter::list`
    callback and parallel projection. `MixedRootReader` supplies one draft
    with exact producer identity, lookahead and the final Store proof. Hosts
    without it keep local finite-only listing. Store paging primitives and
    the stock wire path are unchanged. Seven adapter, one CLI library and
    four routed Jobs tests passed locked/offline, covering retired roots,
    budget boundaries, cursors, cancellation and foreign manager proofs.
    Removed the Store's ref-only `JobRootPager::page` as well. Existing
    fixtures now use draft selection and final proof; they reject stale
    cursors and drafts after restore, and refuse open Agent status to a
    View-only caller. 18 Store and three routed CLI tests passed. Lower
    exposure seeks and the stock wire contract are unchanged.
  - **Finite dispatch:** Graphs share the sealed steps and lazy fingerprint.
    Claim, Start and dispatch borrow the original node plans without
    copying sibling arguments or footprints. Conditions read only their
    dependencies, without building a status vector. Even OR waits for
    both branches. Conflicts are filtered before applying width: with
    two slots, nodes 1 and 3 were ready while 2 waited for 1. At global
    capacity, runners wait for a slot, Job change or cancellation, then
    recheck admission. With the only permit held, two writes cancelled
    without effects and a hidden read resumed after release. Authority
    checks stay live. A missing Agent owner before Start skipped the node
    and freed its permit without a constructor call.
    Configured foreground, background and Graph shells use the original
    Job owner. Foreground replies use the typed Process exit and borrow
    stream bytes for rendering. Only a failed launch without a terminal
    needs the retained diagnostic. Graph status, receipts and results share
    exit and stop formatting. The Job manager commits Process facts and
    node status under one lock before waking revision readers. A rejected
    journal write publishes neither. Locked/offline: 115 Tools, 68 adapter
    and four routed Jobs tests passed for conflict ordering; 80, 63 and five
    for capacity waits. Synchronous Tools, strict Tools and adapter Clippy
    and format/diff passed. No new containment or physical release.
  - **[Local Agent discovery](../../docs/CLI.md#discover-local-agents) (§§24–25, 28):**
    the full CLI replaces root `--session-list` with caller-owned Project
    discovery and explicit Project-scoped Agent pages. Inline reads
    recheck the selected branch without activating or switching it.
    Agent cursors require current View; the CLI, UI and stdio share
    one snapshot and page projection. Twelve focused tests passed
    after correcting a fixture: a frozen non-primary Agent handle can
    match its branch handle. Don't expose a separate raw locator or
    rekey the ref. Includes exclusive-owner refusal, held status,
    View filtering, pagination, branch selection, JSONL and CLI roles.
    Project pages stream the creation index until enough Agents are
    visible. Revoking a Turn source now hides its number on list, branch
    and exact reads; the hidden Turn still blocks idle-only publication.
    Locked/offline: 11 Store, three Host and two CLI tests, strict Store
    Clippy and format/diff passed. Keep private `session list/show` for
    history and exact recovery.
    [JSONL](../../docs/CLI.md#lightweight-local-build) Agent discovery
    retains creation keys, not decoded histories. Full and minimal hosts
    check same-owner, same-root siblings on creation and activation.
    An interrupted write blocked a sibling until acknowledgement; the
    original settled summary applied after restart without a second call.
    Locked/offline: 12 JSONL, three minimal and four full tests, strict
    JSONL Clippy and format/diff passed. Two existing minimal warnings.
  - **[Attached Agent history](../../docs/CLI.md#inspect-an-attached-agents-history):**
    the private native owner resolves the exact local Agent and checks
    View and retained-history disclosure in one Store read. Its output
    omits backing coordinates, invocations and provider-context messages.
    The existing sibling fixture distinguished an empty branch from a
    settled Turn, refused an unknown ref, and left the active projection
    and provider call count unchanged. Locked/offline: 36 client and 14
    native-owner tests passed (the latter after fixing the fixture import),
    strict library Clippy and format/diff passed. CLI compile-checked only.
    Legacy inspect, storage formats and recovery grants are unchanged.
  - **[Offline Agent history](../../docs/CLI.md#inspect-an-agents-history):**
    `aw agent history AGENT_REF` shares that Store read and redacted
    projection. The existing native CLI fixture read a held Agent and
    refused its raw Session ID and a concurrent owner. Attached inspection
    still withheld invocation and provider-context fields without selecting
    a branch. Both locked/offline tests and format/diff passed. CLI Clippy
    passed with only the pre-existing `nonminimal_bool` diagnostic excluded.
    JSONL and exact saved-locator recovery are unchanged.
  - **[Explicit attached Agent selection](../../docs/CLI.md#inspect-an-attached-agents-history):**
    `/open AGENT_REF` uses the original startup pin, configured binding and
    idle view revision. On the framed cold-reopen fixture a stale revision
    left the view unchanged; the exact revision selected the sibling and
    retired the prior foreground Actor binding without another provider
    call. The original receipt still resolved after reopen. Locked/offline:
    59 client (including doctests), 14 native-owner and one Store startup
    test passed, with strict library Clippy and format/diff. The CLI compiled
    but the interactive command was not run. No change to legacy `open`,
    recovery grants, storage or v54 consumers.
  - **[Local Agent startup](../../docs/CLI.md#start-a-local-agent-by-ref) (§§25.3, 28.11):**
    Full local Agent, stdio and long-lived owner accept `--agent-ref`.
    The [Store pin](../../docs/SDK.md#select-a-local-agent-for-startup)
    requires the original owner and writer, not just View. No creation,
    name fallback, default harness substitution or change to saved v1
    recovery. 20 focused tests passed, including exact non-primary
    selection, independent Actor opt-in, approved Git, archive, writer
    turnover, held admission, native binding, Fleet and JSONL. Minimal
    reported two unused provider helpers in `src/lib.rs`.
  - **[Standalone MCP selection](../../docs/CLI.md#serve-an-existing-agent-over-mcp) (§§25.3, 28.11):**
    A canonical origin needs an explicit profile. Inspect checks the
    original startup pin without a journal handle, Actor registration
    or driver. Driving profiles fence registration on that binding and
    writer. 21 focused Rust tests and both loopback
    [submission paths](../../../examples/sdk-mcp-tasks/README.md)
    passed: non-primary origin, lost and delivered replies, sibling
    isolation, private-pair compatibility, receipt and opaque Task
    recovery with one fixture request per run. No attached protocol change.
  - **[Offline Agent management](../../docs/CLI.md#change-admission-or-access-offline) (§§17.1, 28.6, 28.8, 28.11):**
    Exact local admission and direct ACL changes use the [original receipt](../../docs/SDK.md#change-an-agent-offline),
    Manage, writer, Agent CAS and disclosure checks. No Principal
    registration, execution, Queue drive or legacy pause release.
    After fixing CLI JSON parsing, 16 focused tests passed. Covered
    Manage via group on a non-primary Agent without Session ownership,
    self-revocation, replay, Pending custody, writer loss, HistoryGrants,
    source refusal, stdio and Control. No wire or storage change.
    Native creation, unkeyed changes and terminal close project the
    written revision before commit. Removing one's own View commits
    even when the reply is denied. Close preflight reuses the same
    target and permissions for the revision check and route selection.
    Locked/offline: 13 Store, two Host and two CLI tests, strict Store
    Clippy and format/diff passed.
  - **[Group management](../../docs/CLI.md#manage-local-groups) (§§17.1, 24.6, 26):**
    [Bound Host and offline changes](../../docs/SDK.md#change-a-group-by-principal-ref)
    share the original Domain owner, CAS and commit facts. No enrollment,
    name fallback, new grants, wire or schema change. Current HistoryGrants
    block deletion even after ACL removal; retired provenance does not.
    17 focused tests passed, including lost replies after tombstoning,
    self-removal, exact membership Events, Domain placement, quorum loss,
    original writer, inherited disclosure and executable commands.
  - **[Staged Agent Inputs](../../docs/CLI.md#edit-staged-agent-inputs) (§§15, 17.1, 26, 28.9, 28.11):**
    [Runtime-free drafts](../../docs/SDK.md#stage-inputs-without-a-runtime)
    share metadata, encrypted reads, keyed batch add, edit/reorder and
    selected deletion with the original owners. Fresh bound edits now
    fence the origin epoch as well as the target writer. No redundant
    local Queue editor found: admitted work, live Send, Control and
    recovery still need their original paths. 21 focused tests passed,
    including held non-primary CLI edits, creator/editor, stale CAS,
    revocation, retries and uncertain Send. Built help and refusals passed.
  - **[Direct and staged Send](../../docs/SDK.md#send-after-a-writer-transfer) (§§15, 17.1, 28.9, 28.11):**
    Host, Control and stdio retain the bound origin epoch. Fresh Send
    pins the independent recipient writer before live lookup and
    rechecks both at admission, including encrypted steer preparation.
    Authorized replay does not wake work. Pending child drive checks
    the parent again at claim. 21 focused tests and service-only Host
    passed, including independent failback, replacement Actor, stale
    preparation, lost replies, Action and paired submissions, withdrawal
    and Unknown custody. No new receipt, schema, wire field or grant.
  - **[Event mutations](../../docs/SDK.md#event-mutations-after-a-writer-transfer) (§§17.1, 26.3–6):**
    Fresh Host mutations check the original Actor and current source
    or recipient writer. Keyed typed publication pins the source across
    native encoding or Process preparation. Turn publication checks the
    Run writer. Automatic selection follows receipt lookup; the stock
    router persists the grant with the changed rule. Attached scans
    fence the recipient writer. Replay neither notifies nor rearms.
    23 focused tests and service-only Host passed, including independent
    failback, grant rollback, lost replies, one-shot recovery, original
    watches and v54 cutover. The stdio case passed again after removing
    an unused test import. Unkeyed native typed publication also retains the
    initial Workspace writer across encoding. The existing writer fixture
    transferred away and back during encoding and found no Event. Nine
    Store integration tests (legacy Queue/pause), nine unit tests (both
    cold v54 cutovers), three Node 24 Event page tests and strict Store
    Clippy and format/diff passed locked/offline. No new ledger, wire field
    or migration.
  - **Policy and remote Start (§17.1):** the CLI reads Submit and the
    exact Project writer together. Fresh admission rechecks the Project
    and running Turn's original writer. Archiving the Project blocked a
    new ToolCall without hiding the receipt. Authority and Turn Event
    reads skip the import audit scan; Session reads retain the marker.
    After 8,205 audit rows a local-only decision refused delegation,
    admitted one executor under the live ToolBinding and rejected a second.
    A legacy full consumption requires current policy and participation
    before a first Start. With compaction unavailable, exact recovery
    returned the same Start and a second attempt ID failed. Locked/offline:
    16 Store (both v54 cutovers, Session disclosure, imports and replay)
    and three CLI tests passed. Strict Store and CLI Clippy and format/diff
    passed.
  - **[Exact Turn cancellation](../../docs/SDK.md#cancel-an-exact-turn-after-a-writer-transfer) (§§9, 17.1, 27.6, 28.11):**
    Fresh Host preparation pins the Store scope, original Actor writer
    and independent target writer. The original Control owner rechecks
    the exact Run, Input and authority before handing off a durable
    intent. A transfer at that boundary left Prepared for inspection.
    Model cancellation checks the canonical binding and any supplied
    Agent revision at admission. No replay signal or inferred settlement.
    22 focused tests and service-only Host passed, including independent
    failback, restore, child, paired, foreground, stdio and MCP recovery.
  - **[Agent close and settlement](../../docs/SDK.md#finish-an-agent-close) (§§17.1, 28.7, 28.11):**
    The original controller and writers fence handoff. Pending cleanup
    stays on the target branch. Terminal publication checks the Run,
    hazards, Actor Input, Queue and Control custody, finite settlement
    and journaled source releases. One terminal Event cannot certify
    two published finite generations. Interrupted delegation holds the
    child at `closing`, not `closed`. No inferred Process quiescence.
    30 distinct focused tests passed across the grouped run and seven
    affected reruns, plus service-only Host. Two older fixtures now
    finish their child Turns with the original invocation receipts.
  - **[Same-Turn steer and interrupt](../../docs/SDK.md#recover-a-same-turn-steer-or-interrupt) (§§15, 28.7–9, 28.11):**
    Staged Send and participant Control commit before Step visibility.
    Fresh acceptance requires the running Turn's writer. The current
    owner can finalize proven original segments after failback without
    decrypting text. A missing sibling segment leaves its own receipt
    Accepted; Unknown stays Unknown. Prepared or Accepted steering
    blocks terminal close independently of Actor Input inspection.
    20 distinct focused tests and service-only Host passed across the
    grouped run and affected Runtime and journal checks.
  - **[Agent Input and work summaries](../../docs/SDK.md#inspect-staged-inputs-and-work) (§§15, 28.2):**
    opt-in exact Rust and [local CLI](../../docs/CLI.md#inspect-staged-inputs-and-work)
    reads combine bounded plan counts with original Job activity in one
    snapshot. Agent View does not grant Queue access. Source revocation
    hides active Turn and work together. 12 focused tests passed, including
    missing draft payload, Send transfer, blocked sibling, origin
    revocation and unchanged list, receipt and stdio projections.
    The executable fixture now uses the canonical `--agent-summaries`
    flag. No wire or storage change.
  - **[Agent access and audience](../../docs/SDK.md#inspect-an-agents-audience) (§§19.5, 24, 28.6):**
    Rust and [local CLI](../../docs/CLI.md#inspect-an-agents-audience)
    read grants and current View principals under Manage. A distinct
    active viewer count also needs Domain access and every roster.
    No partial totals, expanded grants or wire changes. 13 focused
    tests passed, including overlapping grants, membership changes,
    suspension, private rosters, origin revocation and existing clients.
  - **[Selected Agent titles](../../docs/CLI.md#rename-a-local-agent) (§§25.3, 28.4):**
    offline `agent edit`, inline and Workspace use the existing Agent CAS.
    Live edits retain the original writer epoch. Exact views use current
    Agent View. Session recovery labels and JSONL remain separate.
    A rename emits one native `changed` with `aspect=title`. Explicit
    generation checks the selection before provider admission; a
    concurrent edit wins without losing reported usage or retrying.
    19 focused tests and two minimal tests passed, including mock
    inference, sibling isolation, web and Workspace reads, and CLI stale
    edit rejection. The Event test resumes a pre-edit checkpoint.
    No live provider or signed peer trial.
  - **[Agent change Events](../../docs/SDK.md#observe-agent-changes) (§§15, 24, 26):**
    title, direct ACL and staged Inputs publish through one Agent helper
    in the owner transaction. Drafts and Send share the plan CAS; only
    transfer also advances Agent revision. Preserve the private plan fact,
    ACL audit and original replay receipts. 24 focused tests passed,
    including resumed reads, live subscription delivery, revocation,
    no group fanout, uncertain Send and migration.
  - **[Admission and close Events](../../docs/SDK.md#observe-agent-changes) (§§26, 28.7–8):**
    Holds and reopen publish admission changes. Closing and terminal
    close each publish one lifecycle change in the transition transaction.
    Delegated Job settlement shares the terminal Event revision. The
    private close audit pins the originating parent Tool Turn; recovery
    supplies no actor. No Event from migration, no-op or replay.
    21 focused tests passed, including live cancellation, delegated
    causality, restart, Queue custody, recipient retirement and cutover.
  - **[Group membership Events](../../docs/SDK.md#observe-a-group-membership-change) (§§24, 26):**
    a changed member set publishes one Principal Event with group revision,
    not a roster or editor login. The shared reader checks active Domain
    membership and exact local group authority. Revocation skips privately;
    visible relocation stales the checkpoint. 20 focused tests passed.
    Durable Principal subscription and Handler placement require a migration
    decision. No persisted placement or wire changes.
  - **[Principal and group discovery](../../docs/SDK.md#inspect-principals-and-groups) (§§24.6–7):**
    bounded Store and [offline CLI](../../docs/CLI.md#inspect-principals-and-groups)
    reads check exact active Domain membership and reauthorize canonical
    anchors. Group summaries and rosters require owner/admin authority.
    14 focused tests passed, including rename, deletion, name collision,
    revocation and executable inspection. No enrollment or new grants.
  - **[Domain and Project metadata](../../docs/SDK.md#inspect-domains-and-projects) (§24.7):**
    bounded active Domain pages, exact reads and optional caller Principal
    filtering use existing membership and Workspace authority. Agent View
    does not grant Project access. [Offline discovery](../../docs/CLI.md#inspect-domains-and-projects)
    preserves the administrative Domain list and name selectors.
    12 focused tests passed, including revoked anchors, name collision,
    shared Agent access and the executable.
  - **[Bound Host metadata](../../docs/SDK.md#read-metadata-from-a-bound-agent) (§§24.6–7):**
    the Rust Host admits one read per operation. The same Store readers
    check origin View, target authority and page anchors in one snapshot.
    9 focused tests passed, including shared budgets, cancellation,
    independent Domain access after origin revocation and offline clients.
    No new wire route, permission or persistent state.
  - **Bound Actor observers (§§25.3, 28.11):** [one projection](../../docs/SDK.md#inspect-a-bound-actor-receipt)
    replaces raw Rust result serialization and duplicate stdio handlers.
    The original owner filters one read by branch and applicable site
    before the 128-row limit, checks dispositions before mutation and
    rechecks the live Actor and writer before disclosure. A sibling site's
    Pending item stayed private and could not be deleted. Cold stdio
    queried an original settled Input, refused deletion via Query and
    ran the next pending Input. 16 focused tests passed; scoped fmt/diff
    passed. MachineLink request validation only, not a live peer trial.
    A current Agent ref cannot replace an original prompt locator. Keep
    the saved Session/branch pair for older owners. No pause translation
    or persisted fact change.
  - **Saved prompt locator migration and explicit recovery:** read-only v1
    lookup checks the original fingerprint and branch View before returning
    the canonical Agent. v2 lookup uses that ref and the same receipt and
    Turn link, independent of the selected view. Canonical resume is a
    separate capability and uses the existing private idle-view and writer
    fences. The framed cold-reopen fixture refused changed text, a missing
    key, a stale revision and a sibling Agent; v2 resume and v1 replay
    shared one provider call and one settled Turn across restart. Legacy
    status also recovered from a Store with no saved view. Exact live Follow
    uses the same locator and stream, filters to the original branch/run,
    and rechecks branch View and context. The gated provider fixture saw a
    matching live snapshot on the admitted instance, no events with the old
    instance or after settlement, and the same Turn as legacy status.
    Locked/offline: 36 client and 14 native-owner tests passed; strict
    library Clippy, `cargo check -p aw-cli --bin aw`, and format/diff passed.
    CLI adapter compile-checked only. No format bump, data rewrite or
    implicit recovery.
    Interactive sends and `--attach-send` now use the SDK's exact saved
    Follow when offered. `Client::start_saved_prompt_follow` returns status
    or hands the matching stream to `next_event`; no fallback after refusal.
    Explicit `/follow` still observes a run. Locked/offline: 60 Client and
    14 native-owner tests (library, not binary), strict Client/CLI Clippy
    and format/diff passed. The stock Rust/MCP Turn workflow passed live
    CLI sends, exact cancellation, history resume and restart on loopback.
  - **[Canonical prompt submission](../../docs/LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt):**
    the v2 locator can submit on the exact selected idle Actor with the
    original admission and fingerprint. The framed fixture refused a missing
    Actor and a sibling target. One fresh text Input settled; equivalent
    legacy and v2 requests returned its original receipt without another
    provider call. Locked/offline: 59 client and 14 native-owner tests,
    strict library Clippy, binary check and format/diff passed. The stock
    Linux Turn workflow discarded the v2 `--attach-submit` reply, observed
    the original Turn and recovered identical status after restart on a
    different Agent. Five mock calls for five Turns; no extra dispatch,
    implicit open, storage change or v54 retirement.
  - **Read-only attached recovery:** `/recover` retains the original owner
    instance with the exact Input and uses one SDK receipt lookup. It no
    longer feeds an accepted receipt's run number into generic Follow.
    The framed regression returned a durable accepted receipt from a
    replacement owner and rejected a volatile receipt with the same run
    number. Only status requests reached the peer. Locked/offline: 60
    client and 14 native-owner tests, strict library Clippy, binary check
    and format/diff passed; interactive terminal not run. Explicit Follow,
    cancellation, resume and v54 compatibility are unchanged.
    [Batch `--attach-status`](../../docs/LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
    uses the same SDK lookup, with no follow or submit. After a real owner
    restart, the existing editor fixture migrated its v1 Input and read the
    same durable status through the v2 Agent locator, with no Session
    coordinates in the receipt and no additional provider calls.
    Locked/offline: 60 Client tests including doctests, strict Client library
    Clippy, full CLI build/help, the loopback fixture and format/diff passed.
  - **Delivery ownership and disclosure (§§19, 26.3, 26.7):** pending
    JSON no longer installs rules. Only an admitted, matching source
    generation may bridge below cutover. Native scans skip that interval.
    Typed and historical Inputs enter the same bounded disclosure walk
    before adding a viewer, even before a Turn or after an older grant.
    Only committed prompt ancestry enters HistoryBase, in the original
    digest order. Preserve live translations, scheduling receipts and the
    v54 decoder for immutable historical roots. No storage changes.
    42 focused Store tests passed after restoring the shared context
    validator and checking translation before recipient custody. Includes
    v44 migration, two on-disk cutovers and regrant after a later Input.
  - **[Live wake catch-up](../../docs/SDK.md#migrating-older-model-tools) (§§26.3–4, 26.7, 28.11):**
    Live and translated rules share the Store's bounded scan loop.
    Each captured rule stops at its observed tail. Recovery visits
    disjoint ranges of accepted Inputs without advancing a durable ACK.
    In a 32-candidate window, 31 self-skips left one Input. The driver
    signalled it once, then recovered the same ID on a later wake.
    16 focused tests passed, including reentrant publication, racing
    admission, one-shot rearm, both disk cutovers and source wake grants.
  - **Translated wake backlog (§§26.7, 28.11):** a source wake now
    follows bounded scans to the observed tail. The original recipient
    recovers one ActorQueue window at a time. A disk migration with 33
    queue Inputs and a steer hint preserved Pending IDs, skipped the
    control and exposed the next Input after deletion. 10 focused Store
    and CLI tests passed, including lost-ACK and child Agent recovery.
  - **Agent and Job refs (§§25.3, 28.11):** direct and list lookups
    now check exposure before reporting a wrong Turn. Only an authorized
    publication can report pending exposure. Stable Agent creation and
    replay share one answer formatter. Removed the discarded Session
    receipt and unreachable non-Actor fallback for policy delegates.
    72 focused tests passed, including hidden refs, keyed replay, Graph
    delegation and attached Rust/MCP paging.
  - **[Finite Job controls](../../docs/SDK.md#keep-finite-controls-on-the-original-owner) (§§8–9, 17.1, 27.4, 28.11):**
    An attached mutation cannot borrow a replacement Actor's epoch.
    Model stdin and EOF check the original shell and Send together.
    Deferred Control requires the original open Store, restore generation
    and writer. A disclosure change between claim and cancellation
    prevents the signal. Lost replies recover under current disclosure;
    unconfirmed input stays Unknown. 25 focused tests and service-only
    Host passed, including Process/Graph, writer failback, Store reopen
    and restore. The Node Action rerun confirms both old observations
    go stale on publisher replacement; fresh snapshots verify settlement.
    The [native catalog](../../docs/TOOLS.md) uses the Control Job method
    for schema and parsing. Selection no longer builds a throwaway schema.
    Routing and custom descriptions preserve the registered read limit;
    a one-byte page still fits its response envelope. Locked/offline:
    132 adapter and seven CLI tests passed, including allowlists, stream
    delivery, ACK and Process input. Strict adapter Clippy and fmt/diff passed.
    Native `jobs_read` now retains its original grant through history routing
    and finite fallback. Reinstalling the same router refused history;
    regranting Read during fallback left delivery credit at zero. Fresh reads
    succeeded. Locked/offline: 125 adapter and 18 CLI tests, strict adapter
    Clippy and format/diff passed. No new grant or ACK behavior.
  - **[Durable source Jobs](../../docs/SDK.md#close-an-agent-with-waiting-source-jobs) (§§9, 17.1, 26, 28.7):**
    Closing could leave a wait with no eligible driver. Close now
    retires this recipient and cancels its waiting sources in the same
    transaction as terminal Job Events. Accepted Inputs and sibling
    waits survive. Fresh attached mutations check the original writer;
    model cancellation checks the invoking Run. 23 focused tests and
    service-only Host passed, including rollback, cold reopen, clock
    and Linux file monitors. Two fixture corrections: read after the
    earliest checkpoint and distinguish the interrupted Turn’s result
    from the lifecycle change. No physical release or old-row backfill.
  - **Process control (§28.11):** EOF reserved revision 8 but reported
    settlement revision 9. Canonical Send now uses the original writer's
    confirmed revision. Retired the singular `job_*` adapter and unused
    public input/cancel shortcuts; runner cleanup stays internal. No
    automatic replay on uncertainty. `job-3702-928`: 143 adapter and
    3 attached Send/Cancel tests passed, including Node Action stop.
  - **Same-Turn control (§28.11):** Removed the unused public Jobs
    steer/interrupt paths. Host staged Send now covers both intents in
    the live Turn fixture, with one shared receipt lookup. `job-3702-810`:
    9 CLI/Store tests passed, including keyed replay, private custody,
    uncertainty, close, queued Send and exact cancellation. No rewrite
    of historical controls, pause state or accepted Inputs.
  - **Live Job wake overlap (§§26.4, 28.11):** `job-3702-696` reproduced
    SQLite 2067 on Result-first scans with matching and distinct native
    generations. A translated Input now records the canonical rule's
    subject and original generation, not the first scanner's key. Check
    both routes under their own authority before deduplication. Preserve
    the translated scheduling hint on new shared Inputs and leave prior
    facts and sidecars untouched. Both scan orders with a reopen between
    scans produced one Input and causal charge per exact key, separate
    receipts for distinct generations and no duplicate queue projection.
    Locked/offline `job-3702-703`: 9 Store and 2 CLI tests passed, including
    original receipt recovery, one-shot rearm and group withdrawal.
  - **14 December, retire superseded Job wakes (§§26.4, 28.11):**
    `job-3702-545` reproduced SQLite 2067 after unsubscribe, rearm
    and reopen: the old shadow tried to admit the new generation's
    Event again. Disable, lag, replacement and recipient close now
    retire only translated rules within the subscription writer.
    The Agent scheduler passes a captured rule, not a reusable
    recipient/subject pair. The Store resolves translation
    once per scan; only migration can bridge below the cutover. Frozen
    books, accepted Inputs, disclosure sidecars, pending receipts and
    finite constructor wakes are not rewritten. The reopened fixture refused both
    captured rules and accepted one native Result after rearm. No
    inference about old shadows missing a lifecycle record. See the
    later live-overlap check above for still-active rules.
  - **14 December, consolidated Linux check (`job-3702-556`):**
    pending R6 changes over `297f651f`, before the two CI corrections
    below. Rust 1.95.0, four test threads, isolated synthetic Git config;
    Cargo `-j 2 --locked --offline`. Workspace `test --workspace
    --no-fail-fast`: 3,214 non-doc + 12 doctests passed, 0 failed,
    21 ignored (41 rustdoc targets). Includes the on-disk wake regression
    and real local dotlink stdio. Separately:
    - Five exact CLI opt-ins passed (setting, journaled Read, Process
      stop, lost-ACK copy and SQLite baseline custody), as did all four
      Rust/MCP owner fixtures: copy, Turn, join/binding and harness.
    - With `--include-ignored`: `aw-extensions --all-features --tests`
      30 passed; `aw-host --features process-handler-events,native-ui,service
      --test process_handler --test native_action` 11 passed. These groups
      overlap default coverage; 13 workspace ignores matched later passes.
      Four measurements, two Bubblewrap fixtures, a UID map and private
      two-node fixture not run.
    - Eight Python release checks, installed web dependency check, 188
      Node tests (171 product, 17 SDK) and offline Deno checks for 19
      Process modules passed. Workspace format and scoped diff passed.
    - Strict all-target Clippy passed for default CLI and all-feature
      Core, Store, Extensions and Host. Minimal, stateless and durable
      CLI `check` passed with two existing dead-code warnings per cut.
  - **14 December, read-only CI review:** GitHub main `533717a4`
    [run 49215879658](https://github.com/abird-ai/aw/actions/runs/49215879658)
    failed at the native replay test (socket path over 100 bytes) and
    portable Linux build (`aw-tools-fs-unix` used libc statx bindings
    unavailable on musl). The native Nix binary reported `aw 0.15.0`.
    No runs for local `297f651f`; hosted results do not cover this tree.
  - **15 December, CI corrections on local GNU/Linux (`job-3702-593`):**
    shorter, exclusively created fixture directory; unchanged production
    socket check. Linux metadata uses the already locked rustix 1.1.3
    `statx` API with the pinned parent and no-follow flag. No dependency
    version changed. Passed: 47 `aw-tools-fs-unix` tests including symlink
    timestamps and 14 CLI `web::native::tests` under a longer private
    `TMPDIR`, including owner reopen. Strict all-target Clippy for both,
    workspace format, scoped diff and the three reduced CLI checks passed
    (same warnings). Affected rerun only. No local musl standard library;
    Nix prerequisites below still missing. No package, cross-target,
    hosted rerun, downstream change, release or deployment claimed.
  - **14 December, Linux qualification with the pending Store and Turn
    example changes over `297f651f` (#185):** after an interrupted Store
    run, `cargo fmt --all -- --check` and the full Git-isolated
    `cargo test --workspace --locked --offline --no-fail-fast -j 2`
    passed in one run: 3,211 non-doc + 12 doctests, 0 failed, 20 ignored,
    41 rustdoc targets. Includes actual local dotlink stdio. Separately,
    all 5 CLI and 12 all-feature Process opt-ins below passed. Four
    `examples/sdk-client/test_owner_*.py` workflows passed: `copy`,
    `turn`, `join_binding` and `harness` (lost replies, cancellation,
    history resume, stale binding refusal and scoped child tools).
    Not all ignores selected. No packaging or external qualification.
  - **14 December, integrated replay at `297f651f` (#185):**
    `cargo fmt --all -- --check` passed. Linux
    `cargo test --workspace --locked --offline --no-fail-fast -j 3`
    exited 101: 3,195 non-doc + 12 doctests passed, 15 failed, 20
    ignored, 41 rustdoc targets. Actual dotlink stdio passed. All 15
    failures were synthetic Git commits without a signing agent. With
    [test-only isolation](../../docs/BUILD-STATUS.md#validate-the-current-candidate)
    the same binaries passed the nine CLI cases and all 35 surfaces
    tests, including the other six failures. Not a green single run.
    Separate opt-ins passed: five CLI cases (setting, journaled Read,
    Process stop, lost-ACK copy and baseline custody) and 12 Process
    cases (`cargo test --locked --offline -j 2 -p aw-extensions
    --all-features --tests -- --ignored`). Not all ignores selected.
    Release Python (8), product Node (171), Process SDK Node (16) and
    offline Deno passed. Stock owner copy and join-binding passed.
    The Turn example caught an idle revision before admission; a
    conditional reread while the provider was parked restored agreement
    with the MCP resource. Cancellation and history recovery passed.
  - **14 December, integrated replay gate at `8b09472e`:**
    `cargo fmt --all -- --check` and serialized
    `cargo test --workspace --locked --offline --no-fail-fast` passed:
    3,208 non-doc tests and 12 doctests, 0 failures, 20 ignored, 41
    rustdoc targets. Verified the keyed setter, Git capture/recovery,
    taskless publication and activation, disk cutover and actual local
    dotlink peer. Python release checks (8), product Node suites (171),
    offline Deno and Process SDK Node tests (16) passed. Separate
    locked/offline opt-ins passed: 5 CLI (setting, journaled Read,
    Process stop, lost-ACK copy, baseline custody) and 12 all-feature
    Process adapter tests. Not all ignored tests were selected.
    Packaging prerequisites below remain unresolved.
  - **14 December, Linux product gate at `d9c2d706`:**
    `cargo fmt --all -- --check` and serialized
    `cargo test --workspace --locked --offline --no-fail-fast` passed
    (3,208 non-doc + 12 doctests, 0 failed, 20 ignored, 41 rustdoc
    targets). Includes both corrected failures and the real local dotlink
    stdio peer via `AW_DOTLINK_STDIO_TEST_BIN`. Revalidated from the
    same Cargo artifacts: 12 Jobs contracts, 2 payloads, disk cutover,
    local peer and 3 CLI approval/View/Git tests passed (19/19).
    Separate opt-ins: 5 CLI
    tests (setting, journaled Read, Process stop, lost-ACK copy, baseline
    recovery) and 12 all-feature Process adapter tests passed. Not additive
    to the default total or a claim that all ignored tests ran.
    Fresh tracked-copy offline `bash scripts/bootstrap.sh` installed 68
    packages. `python3 tests/release_output.test.py` (8), the six
    [product Node suites](../../docs/BUILD-STATUS.md#validate-the-current-candidate)
    (171), offline Deno check and Process SDK Node suite (16) passed.
  - **Packaging remains open:** the native build at `d9c2d706` stopped
    before AW on a tinycc bootstrap hash mismatch. At `297f651f` the
    selected tinycc archive and stage0 source both verify against their
    pins. Offline `nix build --dry-run --no-link` still needs 934 native
    (`aw`) and 784 portable (`cross-linux-x86_64`) derivations. Both
    need the gawk 5.4.1 archive; the local output is empty and invalid.
    No package built here, hash override, lock change, repin or release.
  - **14 December, native `jobs_send` (§§8, 27.4):** no model `mode`
    (including null), Turn, Graph, Node or durable-source writes. Only
    `jobs_send` advances to `aw-jobs-v2`, interface 2. Agent text requires
    current Submit and Control Tool authority, not stdin access. Report
    submission, not a waiting state, queue index or item revision. Process
    roots still require independent `process.input`. Preserve optional
    revision checks, uncertain-write handling, host steer/interrupt and
    attached typed interactive-node requests. Locked/offline: 12 Control
    contracts, 6 adapter, 5 Actor/child, 36 Host/Jobs integration passed;
    3 opt-ins skipped here. Strict affected Clippy, reduced adapter and
    workspace format passed. No downstream edit or finite-wait change.
  - **Agent/Turn delivery cutover, 13 December:** on-disk v53 → current,
    reopen before projection and again after delivery. A lost ACK kept the
    original `jc_`/Input, genuine pending Result + Settled bridged once,
    and the next revision used the translated subscription. Older bridge
    overlap is refused at claim/Turn binding; inspect both facts. A union
    with another Agent’s root did not expand a protected Input. Recipient
    close retired wake authority, not accepted Inputs or the frozen book.
    The existing disk fixture now also retires the translated rules and
    drains their Queue work through explicit discard. After cold reopen,
    the original bridge disposition was still `Deleted`, no compatibility
    wake reappeared, and only the new native generation delivered. Three
    Event and two Queue tests passed. An independently compiled Store test
    at the last v53 revision (`8fc29093`) also wrote the pre-cutover database
    through the original owners, without a schema downgrade. The current
    Store preserved the accepted Input, bridged only revision 2, retained
    its explicit Queue discard across reopen, and delivered one new native
    Input. A fresh database from the same v53 writer was opened directly by
    the current native Linux CLI (v77), without an intervening Store probe.
    `aw agent get` returned the original Agent; tool-free stdio `actor_query`
    returned the original accepted Input and Queue receipts unchanged across
    cold attachment. One revision-2 bridge remained, without replay. The CLI
    probe verified migration and receipt reads, not live wake dispatch,
    old-CLI runtime, or cross-repo qualification. Production no longer
    drains or updates old books.
    Removed the unused all-modes compatibility inspection API. The remaining
    recovery scan visits Queue work only, suppresses original custody and
    discarded work, and keeps non-Queue hints as facts. Three Store and two
    CLI wake/causal tests passed. Native and translated EventInput projection
    share atomic Queue admission: concurrent attempts returned one fresh
    receipt and one replay, mismatched content failed, and a deleted wake
    replayed as deleted after reopen. Six Store tests and the causal CLI
    fixture passed. Finite Job wakes and direct-parent sends now reserve
    delegated capacity in the same transaction that admits Queue custody.
    Concurrent Result/Settled delivery kept one `jc_` Input and one model
    continuation; a replay cannot cancel its reservation. Four Store and
    two CLI tests passed. Pending Queue discard now releases the original
    reservation with `Deleted` rather than calling split cancellation.
    Replay kept `Deleted`; a fresh direct-parent send used the freed final
    slot. The CLI fixture and three Store cutover tests passed. The Queue
    now binds the reservation to the exact child branch and Turn at claim.
    An older item without a live reservation stayed Pending and could be
    discarded. Removed unused split reserve/claim/consume entry points;
    provider attempts still consume in the original journal transaction.
    Ordinary and prepared Queue writes cannot mint `jc_` IDs. The causal
    CLI fixture refused a plain write, then admitted the same ID with its
    original reservation and discarded it. The v54 disk fixture still
    migrates older accepted custody. Four Store and three CLI tests passed
    locked/offline, including ordinary Queue and prepared follow-up recovery.
    Native and translated wakes now emit one `EventReadyInput` projection;
    the historical text and non-Queue hints stay unchanged. Before fresh
    custody the Queue verifies the exact unbound Input and refuses original
    legacy overlap. The migration fixture proved refusal on an open recipient
    after restart. Three Store and two CLI tests passed. Watermarks, live
    translations, finite continuations and historical custody remain.
    Translated readiness now checks the exact open recipient and Session
    owner in the same read snapshot as accepted Input and Queue custody.
    The v54 fixture denied a non-owner and stopped projecting on close
    without changing accepted Inputs, the source book or discard receipts.
    Five Store and two CLI tests passed locked/offline, including cold wake
    and encrypted Queue recovery. Live wake reconciliation now requires the
    original recipient writer epoch. Retired the unbound reconciliation and
    single-window wake APIs. Epoch-free catch-up checks for a live v54
    translation in the Store writer; it cannot scan a native-only rule
    or project Queue work. The existing fixture refused stale and unbound
    native wake attempts, then recovered the original Input without moving
    this wake's fixed tail. Seven Store and three CLI tests passed, including
    v54, one-shot rearm, revocation and the file watcher. Removed the
    remaining epoch-free native readiness reader. Both native and
    translated readiness now check the attached writer in the same
    snapshot as accepted Inputs. Existing one-shot and v54 fixtures
    refused a stale epoch and recovered under the original epoch.
    Seven Store and three CLI tests passed, including delegated causal
    delivery. The attached driver’s existing reconciliation pass now
    recovers already-accepted translated Queue work after the native scan,
    including if that scan fails. No new scan of legacy books, grant or
    storage change. Three Store and three CLI tests passed.
  - **v54 bridge drain through a Turn:** the existing disk fixture refused
    claim while the older accepted Input was unresolved. After explicit
    inspection, the exact bridge payload was claimed, bound to one
    provider-free cancelled Turn and settled by the original Queue owner.
    Cold reopen kept the settled Queue receipt and refused rebinding.
    The companion case still refused legacy overlap. Three Store tests
    passed locked/offline. With the migrated fixture's original private
    State and vault, current native MCP Work sent exactly one request to
    the existing loopback mock, using the original revision-2 payload,
    and attached one completed Turn to the bridge. Queue settlement
    survived a cold second Work attachment with no dispatch. That probe
    did not run the old CLI or qualify downstream.
  - **Old private CLI boundary:** the locked/offline stock v53 Linux CLI
    (`8fc29093`) imported one dialogue Turn and changed its Session title
    before upgrade. The current v78 CLI migrated the disposable Store and
    read the same Session, branch head, title and Turn. The v53 Show and
    Title commands then refused at the unsupported-schema gate. The v78
    CLI reopened the same facts and schema epoch. No provider call, old
    wake dispatch, downgrade, live State change or downstream qualification.
  - **Generic Event wake admission:** retired the split runtime callback
    and keyed Store method for pre-issued subscription grants. Portable and
    model calls select the exact live admission and recipient writer without
    persisting it. The original keyed write installs it only with a changed
    rule; replay skips selection. Existing subscriptions, source/finite Job
    constructors and historical recovery retain their authority. Nine focused
    Host, Store and CLI tests passed: replay, grant rollback, no-op, rearm,
    one Input after router restart, revocation, live file watch and v54 cutover.
  - **Exact EventInput Queue custody:** admission and claim check the
    original sender and payload, using the same rendering as native and
    translated readiness. Generic enqueue cannot reuse an EventInput ID.
    Pending Event wakes can be discarded, not edited; non-Queue historical
    hints cannot become automatic work. No migration or historical rewrite.
    Seven focused Store and CLI tests passed, including changed sender/text,
    edit refusal, concurrent exact replay, causal settlement and disk cutover.
  - **Locked/offline checks:** Store 59 library + 2 integration, then the
    strengthened restart pair + 6 Queue integrations. Adapter 3/3. CLI 41
    library + 38 integrations + 4 binary tests including publication order,
    host control, Input, execution, lost binary-copy ACK and live Agent close.
    Real local dotlink stdio peer 1/1: typed media and node read/ACK credit;
    a tail read did not release the prefix. Strict affected Clippy, minimal
    and no-default CLI checks, scoped format/diff passed. No HTTP, downstream
    edit or repin.
  - **Audited legacy audience, 13 December:** v53 → current now uses the
    same delivery match as Queue ACK/finalization and the original admission’s
    immutable security audit, not a current login matching a Runtime address.
    The real encrypted claim and accepted Input survived restart. A later
    namesake with View was outside the historical audience. Owner reopen
    refused a mismatched old sidecar; the same guard precedes trusted direct
    access and staged restore. No history rewrite, schema change or replay.
    Locked/offline: 3 Store library and 6 Queue/disposition tests passed.
  - **14 December, workspace corrections:** concurrent Cargo writers
    left 16 rustdoc targets with mismatched artifacts after 3,207 non-doc
    passes. Serialized at `9d529e96`: all 12 doctests passed; 3,205
    non-doc passed, 20 ignored, 2 failed. Fixed the stale Send fixture
    (`89da4daf`) and reproduced a private approval lock outliving its
    owner via a duplicated descriptor. Explicit unlock on lease drop
    preserves immediate exclusion without waiting or retry. Locked/offline
    `job_payloads` 2/2 and CLI approval, protected View and Git lifecycle
    3/3 passed. Strict affected Clippy, format and durable build passed
    (two pre-existing dead-code warnings in the reduced build).
  - **Product gate, 13 December:** `cargo fmt --all -- --check` after
    five scoped rustfmt corrections, `python3 tests/release_output.test.py`
    (8), and the six BUILD-STATUS Node suites (171) passed. The first
    `cargo test --workspace --locked --offline --no-fail-fast` had
    3205 passes, 15 failures, 16 ignored. Corrected private fixture roots,
    current shell assertions, no-publisher MCP refusal and the test-only
    receipt’s comparison with the original Store schema. Focused rerun:
    7 composite + 9 CLI library + 5 binary passed, including unchanged
    checkpoint approval exclusion (initially busy). Strict CLI/Store/adapter
    Clippy passed together after a lost incremental-cache directory interrupted
    standalone Store Clippy. Not a full workspace rerun.
  - **Product rerun, 13 December:** workspace fmt and
    `cargo test --workspace --locked --offline --no-fail-fast`
    (`RUST_TEST_THREADS=4`, local dotlink stdio peer) passed:
    3,219 passed, 0 failed, 17 ignored. All 15 previous failures
    ran and passed. The extra ignored test is the opt-in live Tool
    inspection above, separately passed with Node. Fresh offline
    `bash scripts/bootstrap.sh` in a disposable copy of the tracked
    build inputs installed 68 packages; npm dependency check passed.
  - **Native package, 13 December:** offline `nix build .#aw --no-link
    --print-out-paths --no-update-lock-file` at `1350eb9f` passed;
    the output’s `bin/aw --version` printed `aw 0.15.0`. No Nix test
    phase. Portable Linux is unverified: the offline dry run needs
    513 derivations, including missing stage0 bootstrap source.
  - **Disclosure convergence, 13 December:** decode the existing v54
    dependency once per manifest into ordinary Agent authority or a private
    stable-user ceiling. Removed separate legacy readers and duplicate
    fork policy. Forks walk the new manifest once across viewers; prior
    coverage applies only to the exact old Session roots for covered
    principals. Current View, Share, source privacy and continuity fences
    remain independent. The disk fixture refused a late viewer, allowed
    current Share on the reconstructed source, and denied delivery of the
    incomplete dependency despite an unrelated visible source. No changes
    to stored roots, digests or receipts. Locked/offline: 49 Store library
    + 17 integration tests, strict Store Clippy, workspace fmt and scoped
    diff passed after the full product rerun.
  - Keep the pre-cutover Input sidecar decoder, original pause inspection
    and release, and the v3 constructor wake hash (historical label only).
    No public `jobs_subscribe` operation. Legacy Workspace/attached prompt
    locators are not DL-200 addresses. No storage contraction, automatic
    pause translation or release.

**Qualification policy:** One grouped failure-boundary check per affected owner and one
cross-repo integration gate at coherent checkpoints. No fixture explosion, artificial
evidence pinning or repeated qualification of unchanged primitives. R5's original gates
remain binding wherever R6 only refactors mechanics.

## Historical R1–R5 design resolutions

The complete prior checked design checklist (including the original Phase-0 and
seal-gate decisions) is preserved in
[`DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md`](../../archive/2026-q4/notes/DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md).
It is **not** implementation evidence. Follow the actual R6 queue above and
the grouped phase gates in `IMPLEMENTATION.md` instead.

## Tests and verification

- [x] Design work performed on L5 only.
- [x] AW R6 Process runtime is published and grouped-check green: `Occupancy`, `aw-process`,
      weak-Unix Unknown, AW adapter consumption, global bounded drain and flush-on-bound.
- [x] Phase-0B source checkpoint from the prior owner-hardening slice is preserved.
- [x] dotlink shared-Process consumer/projection source cut is published at `16475e4`; all AW
      Git deps pin exactly `7c16708`; old `shell_process`/ManagedProcessGuard owner is gone.
- [x] No AW `.agents/plans/ux/**` content inspected or modified.
- [x] The original DL-200 work did not change sandbox mounts or config v13.
- [x] DL-200 R5 amendment/reseal recorded; R1–R4 retained as historical provenance.
- [x] R6 design written across README/SPEC/IMPLEMENTATION/TODO and explicitly sealed;
      Phase 0 + 0B are published and Phase 1 is underway.
- [x] `IMPLEMENTATION.md` updated for R6; implementation remains separately promoted on
      2026-11-21 and proceeds under sealed R6.
- [x] R6 comprehensive handoff + copy-ready next-agent prompt created under `.agents/docs/`.
- [x] 2026-11-22 handoff refresh records the full Phase-1 implementation ledger through
      `0f3f3eb` (`Wire Agent from refs`), current cross-repo refs, validation, exact pending work and
      copy-ready onboarding prompt; AW `CURRENT_HANDOFF` + DL-200 README point to the refreshed docs.
- [x] 2026-11-23 final Phase-1 native state cut exposes `agent.list/get/edit/admission/access.list/
      access.set` through one `AgentStatePort` over the authoritative Store, extends only the existing
      state-shell/headless regressions, and passes strict all-target Clippy. Fresh SPEC §28 audit closes
      Phase 1 locally; Phase 2 is next and was not started in this checkpoint.
- [x] Phase 0 shared convergence corrective published after the v0.17.7 worker-retirement finding;
      historical v0.17.6 evidence remains provenance for unchanged semantics, while the stable Spawn
      Facility/launch-gate correction is live in AW `20a63a4` and consumed by dotlink `85ceccc`.
- [x] Phase-0 shared Process/release-correction gate — **design SEALED / AW `20a63a4` + DOTLINK `85ceccc` PUBLISHED AND PINNED; real-Bubblewrap + Windows-native evidence explicitly deferred**: one private logical Linux
      Spawn Facility in `aw-process`, with O(1) fixed/add-only process-lifetime Spawn Lanes and
      **N=1 initially**, not one thread per Process. Spawn admission is async + bounded; only
      `Command::spawn` + exact `DirectScope` attach runs on a lane, while `Process: Send` remains an
      O(n) lightweight Tokio-owned lifetime that can migrate across workers. Transfer private
      `Spawned { Child, DirectScope, pid }` with cancellation-safe RAII; closed-before-spawn means
      no effect, lost receiver after spawn cleans the new scope and never retries. Lanes never
      retire/shrink; per-request panic poisons launch admission but leaves lifetime-anchor threads
      alive for existing `PDEATHSIG` children. N>1 is internal/benchmark-driven only (concurrency
      1/8/32/128 × lanes 1/2/4; throughput, queue p50/p99, handshake p50/p99, CPU), never public
      configuration. Also require strict non-reaping main-child `waitid` before cleanup (pidfd
      readiness is wake only), reconcile stop vs physical exit without `StopRecord`-only causal
      attribution, use Windows `CREATE_SUSPENDED | CREATE_NO_WINDOW`, and port post-v0.17.8
      `81ef891` plus v0.17.9 Windows occupancy settling: exact Job accounting is sampled after
      main exit until Empty, error=>Unknown, or nonzero survives the full **uninterrupted** bounded
      settle window=>Live; cancellation/deadline interrupts grace and sweeps immediately with
      Unknown unless Empty was already proven. Async settle lives in `aw-process`, cheap synchronous
      accounting in `aw-platform-win`, with no process-name exemptions/blocking Tokio sleep.

      Also port v0.17.9 stale-launch admission into the sealed Spawn Facility: the runner
      establishes one absolute execution deadline when entering Running; the lane rechecks both
      cancellation and expiry immediately before fork via a private linearizable launch gate.
      Cancelled/expired before `Launching` => no child, no ProcessTerminal/StopRecord/kill claim;
      once `Launching` wins, a real Process follows normal RAII/stop settlement. Spawn-lane queueing
      consumes that same execution deadline; pre-Running product queue time does not. Dotlink main
      is repinned; stale-launch tests are green while real Bubblewrap + Windows remain deferred. No `spawn_blocking`/
      `block_in_place` lifetime shortcut, local dotlink Process owner, launcher-process detour,
      generic spawn/pool framework, or thaw of frozen 017 sandbox/mount work. Local L5 evidence:
      aw-process 7/7; aw-platform-unix 18 executed + 1 explicit cross-UID ignore; aw-tools 126/126;
      adapter Process 27/27; focused foreground/Graph shell smokes green; aw-cli tests type-check;
      affected strict all-target/all-feature Clippy + fmt/diff green. L5 has no Windows target, so
      Windows native/cross execution remains pending rather than inferred.
- [x] Phase-0B replay disclosure: immutable replay/no-rerun is preserved while current
      disclosure is composed at the real owners—AW Session audience + ToolBinding/Actor Envelope,
      then dotlink current issuer trust + prepared filesystem/shell/Job authority. Withheld replay
      is one opaque/minimal non-retryable acknowledgement. No cross-host preflight protocol,
      generic Tool hook or duplicate replay/resource owner was added.
- [x] Phase-0B participant Provider/payer: one full-identity `select_exact` owner is reused at
      fresh policy/subagent/participant admission; Alice retains Session/delegation resource
      ownership while Bob's exact provider/payer identity remains independent, with no owner
      fallback. Participant policy delegates are top-level/current-Submit/non-routed only; Store
      model attempts bind to the child relation identity and lifecycle binds to the resource owner.
- [x] Phase-0B compact replay/lifetime gate: AW policy current rows retain exact replay identity in
      indexed columns and compact consumed detail only post-boundary; grouped store qualification
      proves fresh policy admission after 8,205 unrelated audit rows. Remote Start owner tests 5/5
      and policy-runtime 4/4 are green. Dotlink keeps authorization-id tombstones across receipt TTL,
      uses HashMap lookup + amortized FIFO compaction (no lifetime O(n) scan), excludes payload-free
      tombstones from the active/full 4,096 receipt budget, and consolidated remote_start tests are
      16/16. Strict AW root + dotlink all-target/all-feature Clippy, test-graph checks, fmt/diff are
      green. Publication/repin is complete; real Bubblewrap and Windows-native qualification were
      explicitly deferred by the user and no longer block Phase 1.
- [x] Phase 1/4: exclusive activation, indexed ownership, bounded shared disclosure,
      StoreScope-bound high-water pages, swap catch-up and ancestor rechecks qualified
      above. Mixed roots, direct children and tree frontiers retain both
      ordering fields. Equal-position merge and seek boundaries tested;
      no current Store publisher produces tied sibling positions.
      Native revision observation qualified on Agent/Turn and running
      Process/Graph Jobs. No-`rev` settlement and SDK `after` preserved.
- [x] Phase 2: gap-free Event projection progress, authority-scoped EventStore affinity, same-store Event→Agent Input transaction boundary, source-first candidate-oblivious retryable auth-unavailable with external authority fence semantics, exact source-owner delivery cutover rev + legacy accepted-input provenance sidecars, subscription/admission race linearization and explicit cross-store refusal/rebaseline.
- [x] Phase 3: the scoped Store, Host, CLI and real Git checks above cover
      driver compatibility on reopen, bounded all-or-nothing capture,
      retained clean/dirty trees and gitlinks, shared construction,
      publication fences, exact recovery, grant revocation and layout custody.
      Cross-Project captured restore requires explicit authority in the same
      Domain. Shared history import is limited to approved View-only audiences.
      Checkpoint retirement requires source-Agent Manage. Vault projections
      use the configured signing profile, not general credential delegation.

**Independent gates, not qualified by this checklist:** automatic recovery
of armed/legacy claims and strong containment (§25.11), native Windows proof,
production Process dispatch, source/provider and physical cleanup approvals,
Project-wide retirement and broader shared or cross-Domain restore.
Do not infer quiescence for other ambient Tools, ambiguous Run hazards or
partial scratch; never-managed ambient first attachment, unapproved baseline
effects, broader structural changes and additional host RPCs remain held.
