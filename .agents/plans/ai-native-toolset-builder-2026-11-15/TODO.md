# Shared toolset builder

Base AW: `62b8da6babfa729d6bbb9c21e75ac89c228b22b1`
Authoritative design: [DESIGN.md](DESIGN.md)
Merged implementation: `0d2b4e3` — `Build configurable toolset and harden shared Job control`.
Review base before the signed follow-up: `7d09d5f`.

## Committed

- [x] `0d2b4e3`: B1–B5, B7–B10, R1–R4 and P1–P4 are merged on
  `main`. The historical checkpoint sections below intentionally retain their
  pre-merge wording as provenance; they are not evidence that those slices are
  still uncommitted.
- [x] `be6d48db552fd44b9dd85364cd8734454109ce68`: published signed follow-up keeps the
  shared Toolset/receipt contract aligned with the hardened Job runtime
  (`journal_unknown` typed facts and async watch support). It adds no second
  builder/authority surface. Dotlink subsequently consumed the strict shared
  follow-up `26a8c788d6dc7e0a7fe16995f8057fb332440978`.

## Reconciled scope

- [x] B6. Cross-product public defaults/metadata adoption is complete on the
  current dotlink worktree against published AW `7e6fe20`: canonical
  filesystem, shell, batch and finite Job MCP metadata share one Toolset
  projection; runtime authority remains product-owned.
- [x] Product-specific receipt/timestamp/turn-horizon behavior is now an
  explicit host decision: dotlink keeps shared receipt timestamps/checkpoint
  guidance **disabled** until it has a typed shared receipt projection. Do not
  parse/decorate its existing free-form MCP result text. The shared renderer
  remains clock-free and authority-free.
- [x] Job observation semantics remain owned by the Job output/grep plan and are
  now implemented there: settle-only event-driven `jobs_get` plus byte/EOF-aware
  finite `jobs_read`, with journal-unknown observation fences.

## Working checkpoint — 2026-11-15 (uncommitted)

- **B1 implemented:** new `crates/aw-tools/src/toolset.rs` with `Toolset::builder()`, typed `GrepProfile`, `JobProfile`, `ReceiptProfile`, enabled filesystem-tool subset and validation; no execution/authority/clock dependencies. Default 512/1024 combined Job tails, 30s waits, 128-line grep context ceiling.
- **B2 implemented:** configured `SchemaCaps.grep_context_default/max`, `GrepLimits.context_max`, canonical parser validates **all explicit context inputs**, and shared search/direct+Graph use the same bound. `Toolset::parse_filesystem` uses enabled set + configured schema; AW direct Search consumes configured work/context. The engine maximum remains 128 independent of host max.
- **B3 implemented:** canonical titles and per-field descriptions from shared schema; `Toolset::filesystem_descriptor` and `describe_operation` yield host-consumable metadata. Dormant tools can be *described* before authorization/validation without accidentally requiring unrelated disabled capabilities. AW native tool specs and Job get/read/list descriptors use the shared factory; host-specific Agent-history/control descriptions remain intact.
- **B4 implemented as pure shared opt-in:** `ReceiptProfile{unix_ts,checkpoint_minutes}`, `model_instructions()` and `render_receipt(body,host_timestamp,budget)`. No core clock/timer, no raw file decoration. **Applying host-specific receipt timestamps and full compact-result grammar is intentionally deferred**; AW/dotlink will explicitly choose renderer calls after product design.
- **B5 implemented:** AW `LocalToolOptions::with_toolset` / `LocalToolLimits::with_toolset` map canonical schema, grep work and Job profiles without issuing grants or bypassing AW's narrowing checks. AW Jobs runtime applies configured list/get/read ceilings and combined-tail defaults.
- **B6 remains:** write/review product-specific choices (multi-file edit vs Graph, output receipt grammar, full Job wait/ACK authority, timestamp host integration) before dotlink pins or code change. The predecessor Job/grep plan retains its own unresolved runtime safety gates. This builder phase makes no claim those gates passed.
- **Executed green:** `cargo test --offline --locked -p aw-tools --all-features --lib`; `AW_BASH="$(command -v bash)" cargo test --offline --locked -p aw-tools-adapter --all-features --lib` (**232 passed**); `cargo test --offline --locked -p aw-tools --features read-only --lib toolset::tests` (**4 passed**); `cargo check --offline --locked -p aw-tools --no-default-features`; strict `cargo clippy --offline --locked -p aw-tools -p aw-tools-adapter --all-targets --all-features -- -D warnings`; scoped `cargo fmt --check`, `git diff --check`. Focused configured grep parser/host integration + configurable Jobs spec tests are green.
- No commit, push, version bump, worktree change, external-provider effect, AW UX edits, or dotlink code/pin changes.

## Current implementation extension — 2026-11-15

- [x] B7. Add builder-only `ToolText` overrides for title, main description, suffix and root/nested argument descriptions keyed by immutable `OperationId`; typed placeholder expansion from already-validated toolset limits.
- [x] B8. Reject malformed metadata and unknown argument paths; no schema/effect/name/authority mutations, no hidden tools made available.
- [x] B9. Wire per-tool metadata through real AW `configure_with_toolset` registration and delegate all execution/validation to the original Tool; confirm direct/Job/batch/shell descriptions are customized without changing tool results.
- [x] B10. Confirm single-file `edit` + existing Graph/multi-node composition, no new multi-file edit API; focused catalog and subset tests.

## Metadata hook checkpoint — 2026-11-15 (uncommitted)

- **B7 implemented:** `ToolText::new().title(...).description(...).description_suffix(...).argument(path,...)` and `ToolsetBuilder::tool_text(OperationId, ToolText)`, supporting all 25 canonical operation identities. Repeated calls merge field overrides, append hints and resolve validated profile placeholders once. `Toolset` is immutable; metadata is in `BTreeMap`, not a runtime callback/dispatch layer.
- **B8 implemented:** bounded single-line metadata validation, max aggregate bytes and number of entries, known typed placeholder expansion, root/nested argument JSON Pointer resolution, and strict unknown-field rejection. Filesystem argument references validate at build even when disabled; Process/Job/Graph fields validate against their host-supplied schema before registration. Only `description` text changes, never operation IDs, effects, schema shapes, default limits or grants.
- **B9 implemented:** `configure_with_toolset(builder, actor, options, &toolset)` projects toolset limits and metadata through AW's existing AgentBuilder/ToolPolicy/ToolRegistry; a thin `DescribedTool` delegates `validate`, `execute`, `is_available` and `can_run_parallel` to the original tool. `Toolset::only` restricts available AW native and Graph leaf tools, while existing AW selected names, ToolMode and positive authority remain independent. Existing `configure` behavior is unchanged. `LocalToolOptions::with_toolset` remains limits-only, not the metadata registration API. AW `ToolSpec` has no title field; the shared `Descriptor.title` is available for hosts such as MCP.
- **B10 implemented:** focused `edit` remains one file; live AW `batch` test edits two independent files in two Graph nodes, then asserts the same replay identity cannot execute them again. No import of dotlink legacy multi-file edit.
- **Executed green after hook work:** `cargo test --offline --locked -p aw-tools --all-features --lib` **318 passed**; `AW_BASH="$(command -v bash)" cargo test --offline --locked -p aw-tools-adapter --all-features --lib` **234 passed**; `cargo check --offline --locked -p aw-tools --no-default-features`; `cargo test --offline --locked -p aw-tools --features read-only --lib toolset::tests` **9 passed**; strict `cargo clippy --offline --locked -p aw-tools -p aw-tools-adapter --all-features --all-targets -- -D warnings`; crate-scoped `cargo fmt --check` and owned `git diff --check`.
- **Still pending:** user-visible receipt grammar and host-specific metadata/turn-horizon selection, plus the earlier Job authorization, ACK/delivery and finite-wait gates. Builder metadata hooks are qualified within the two affected crates; whole-product release gates, dotlink adoption and signing are **not** qualified.
- No commits, pushes, version bump, dotlink source/pin change, or changes to AW's reserved UX subtree.

## Compact receipt phase — 2026-11-15

- [x] R1. Closed typed shared `Receipt` projection with Job snapshot + ACK fact variants; no arbitrary raw text receipt API or alternate Job state.
- [x] R2. Budget-safe optional `ts` via host-supplied UTC Unix seconds and immutable `ReceiptProfile`; no clock or raw-output decoration.
- [x] R3. Use the same formatter in AW `jobs_list/get` and appropriate constructor handoffs; no change to authority, replay, exact Job state or output delivery.
- [x] R4. End-to-end adjacent status/receipt tests, strict affected-crate lint and minimal feature build.

## Typed receipt checkpoint — 2026-11-15 (uncommitted)

- **R1 implemented:** `aw-tools/src/receipt.rs` exposes a closed, trusted-fact `Receipt` projection: canonical `JobStatus { ref, &Snapshot }`, `NodeStatus { ref, tool, rev, NodeState }`, and typed `Ack { ref, Finish|Through(offset), changed, released }`. No free-form raw-body receipt entry point. The manager snapshot, original NodeState, and existing Primary semantics remain authoritative; renderer never changes Job state.
- **R2 implemented:** `Toolset::render_receipt(Receipt, host_unix_ts, total_budget)` reserves the *entire* optional timestamp footer and rejects a receipt if its status or metadata cannot fit. No implicit clock, raw file / retained output decoration, partial or fabricated fields, or ACK mark. UTC timestamp is supplied by the embedding host and enabled only through `ReceiptProfile`; live product defaults remain undecided.
- **R3 implemented for status:** AW `jobs_list`/root `jobs_get`, Node `jobs_get`, and the existing Process/Graph constructor handoff now call the same pure typed status renderer rather than three divergent string formatters. Existing output-tail disclosure, replay, and ToolPolicy/Envelope paths were not changed. ACK variant is **projection-only**; live `jobs_ack` integration is deferred until ownership/preflight/delivery security gates pass.
- **R4 validated:** `aw-tools` **322 passed** (`--all-features --lib`), `aw-tools-adapter` **234 passed** (`--all-features --lib`, `AW_BASH` set); minimal `aw-tools --no-default-features` check and read-only receipt tests; strict `cargo clippy -p aw-tools -p aw-tools-adapter --all-targets --all-features -- -D warnings`, scoped fmt and diff checks. Tests include root/Graph node lifecycle, mixed/unknown *preservation*, result-size boundary, injected newline rejection, exact ACK receipt, timestamp enabled/disabled, and existing Process/handoff regressions.
- **Follow-up contract:** optional typed Process exit/stream byte facts and compact `next` guidance must come from trustworthy typed sources, not parsing `Snapshot.detail` or raw output; do not silently add these fields or consume more than configured output budgets. Graph `unknown` dominance is addressed by the separate Job/grep checkpoint; `jobs_get` settlement-only wait and ACK owner scope remain active correctness gates in Job/grep convergence.
- **No git commit/push/version/pin change**, no dotlink source changes and no changes to reserved AW UX subtree.

## Typed Process receipts checkpoint — 2026-11-15 (uncommitted)

- [x] **P1 (implementation only):** `Receipt::JobStatus` and `Receipt::NodeStatus` accept `Option<ProcessTerminal>` from the original shared `JobManager::process_terminal`; the shared formatter adds exact `exit`, raw `out`/`err` total byte counts and truthful truncation/quiescence flags. It does **not** parse `Snapshot.detail` or reclassify Primary outcomes. Process terminal facts are forbidden for running root/node status. This remains an **uncommitted** checkpoint, not a committed TODO completion.
- [x] **P2 (implementation only):** typed `NextAction::ObserveJob` adds `next=jobs_get|jobs_read no-rerun` only to constructor handoff receipts. Normal `jobs_get` / `jobs_list` do not carry a repetitive hint. Graph roots do not aggregate child output or process fields. The hint is advice, not a scheduler decision or retry command.
- [x] **P3 (implementation only):** AW `jobs_get` uses the same shared renderer for terminal Process roots and settled Process-backed Graph nodes; the existing constructor handoff queries typed Process facts for terminal single-node Jobs. AW read/ACK permissions, underlying Job transitions, replay and retained output readers remain unchanged. Running stream byte counters are **not yet exposed** by this slice; completed Process totals are factual.
- [x] **P4 (qualification only):** `cargo test --offline --locked -p aw-tools --all-features --lib` **323 passed**; `AW_BASH="$(command -v bash)" cargo test --offline --locked -p aw-tools-adapter --all-features --lib` **234 passed**; `cargo check --offline --locked -p aw-tools --no-default-features`; `cargo test --offline --locked -p aw-tools --features read-only --lib receipt::tests` passed; strict Clippy, formatting and owned diff checks passed. Specific tests cover typed exit, 20,001/732 raw byte totals, truncated retained prefix marker, unknown output, atomic result budget, forbidden nonterminal metadata and explicit no-rerun handoff.
- [x] **Former follow-up, reconciled 2026-12-10:** the separate [Job output/grep plan](../ai-native-tool-output-grep-2026-11-15/TODO.md) owns and qualifies delivery proof on actual rendered bytes, scoped output leases, unknown-dominant Graph status and event-driven finite get/read waits (`0d2b4e3`, `be6d48d`, `26a8c78`, `beef1bc`). Later typed Through-ACK/Finish and wider observation are in the original [harness/Jobs owners](../live-programmable-harness-2026-11-28/TODO.md). B6 and the shared-runtime P6 / dotlink consumer cutover resolved the metadata integration. No new renderer-side authority or remaining independent builder requirement; broader runtime authority/transport gates stay with their owners.
- No commit/push, new worktree, version/pin update, dotlink source edit or AW UX subtree modifications.

## Tests and verification

- [x] Validate preset/default/narrowed/invalid profiles and no feature/authority expansion.
- [x] Direct/Graph shared grep/schema parity and output-limit continuity.
- [x] Exact docs/title fields, including dynamic numbers and no undocumented properties/placeholder drift.
- [x] Shared receipt timestamp/size/disabled-mode behavior and current product
  selection qualified at the 2026-12-10 closeout below; AW default remains
  disabled and dotlink selects scoped typed timestamps with its own handback
  policy. No new global clock, timeout, or product default.
- [x] `cargo fmt --check`, strict affected-crate Clippy, targeted
  `aw-tools` + `aw-tools-adapter` suites and minimal feature build.
- [x] Merge review preserves independent work; no push/version/pin change.

## Post-merge review — 2026-11-16

- [x] Revalidated merged commit `0d2b4e3` from current `7d09d5f`: Toolset
  subsets constrain both direct registration and Graph native leaves; metadata
  wrappers remain projection-only and delegate original validation/execution;
  AW ToolMode/selection/ToolPolicy/Actor authority remain independent.
- [x] Fixed four Rust-1.98 strict-Clippy `chunks_exact(2)` findings in shared
  hex/digest parsing using `slice::as_chunks::<2>()`. Rust documents that API
  as stable since 1.88, matching the declared repository MSRV.
- [x] Fixed stale hard-coded Job-profile diagnostics: tail and wait validation
  already used configured ceilings but no longer falsely reports fixed
  1024-byte/30-second limits.
- [x] Fresh stable-tree gates: `aw-tools` **327/327**,
  `aw-tools-adapter` **242/242**, Agent core **90 passed / 1 ignored**,
  read-only Toolset **9/9**, minimal `aw-tools`, strict affected-crate
  all-target/all-feature Clippy, rustfmt, plus downstream `aw-mcp`,
  `aw-host` and `aw-cli --lib` checks.
- [x] B6 cross-product adoption checkpoint below is complete for the current
  product surfaces.
  Product-neutral grep work hard maxima still need design only if a consumer
  intentionally configures budgets above the current shared defaults; dotlink
  does not, so this checkpoint does not invent wider ceilings.

## B6 cross-product Toolset adoption — 2026-11-18

- [x] **Dotlink-selected shared profile:** one immutable shared `Toolset` now
  projects its canonical filesystem MCP title/description/argument metadata and
  the six finite Job-control descriptors. Dotlink keeps its own policy,
  transport, sandbox, replay and execution authority; Toolset remains
  presentation/limit configuration only.
- [x] **One Job default source:** dotlink's runtime and Toolset consume one
  `DOTLINK_JOB_PROFILE`: combined Process tail **512 default / 1024 max**,
  `jobs_get` / `jobs_read` wait ceiling **30 s**, and list page maximum
  **256**. Grep remains shared default context **0**, hard context **128** and
  existing shared `GrepLimits::default()`; no wider work budget is requested.
- [x] **Receipt decision:** dotlink explicitly builds `ReceiptProfile::default()`
  (`unix_ts=false`, no checkpoint horizon). Its current status/control strings
  are not parsed back into shared typed receipts merely to add `ts`; future
  timestamp/checkpoint adoption requires a typed factual projection.
- [x] **Metadata/conformance boundary:** the dotlink differential gate still
  compares the complete structural schema to linked `aw-tools`, stripping only
  `description` fields because B6 intentionally adds shared documentation.
  A separate projection regression requires exact shared titles, descriptions
  and annotation titles.
- [x] **Shared defect found red/green:** `Toolset::describe_operation(JobsList)`
  applied the configured page maximum but omitted the universal runtime
  `minimum=1`. Published AW `7e6fe20a95640e32610819ce94b61a121e165dea`
  adds a shared lower-bound projection that preserves any stricter host
  minimum. Focused Toolset **12/12**, full
  `aw-tools` **341/341**, strict all-target/all-feature Clippy, fmt and diff
  checks are green.
- [x] **Dotlink repin + metadata completion:** all three shared dependencies and
  lock records now use published AW `7e6fe20`; the temporary local
  `jobs_list minimum=1` shim is removed. One generic shared metadata
  projection now covers shell, batch and finite Jobs after host dynamic limits,
  so `list_tools`, `get_tool` and inspection agree on canonical titles while
  preserving dotlink descriptions/schema shape. Current dotlink binary
  **685 passed / 1 ignored**, integrations **36/36**, locked all-target/all-
  feature check, strict Clippy, fmt and diff checks are green.
- [x] **B6 scoped decision complete:** shell/batch consume shared canonical
  metadata; dotlink keeps `ReceiptProfile::default()`; no wider grep work
  ceiling is requested. No version/tag/release action belongs to this B6
  checkpoint.

## Scoped implementation closeout — 2026-12-10

Owner requested this work first, before shared-runtime convergence, workspace
views, DL-200 and the remaining programmable harness. The two historical
open entries above are now resolved; all 36 original checkbox entries are
checked. Current signed source reviewed: AW `abf9d718a22fec7b7cbc8429593da6c46ec64990`;
dotlink `85ceccc1088e201c98c994a46a68834440eeab32` consuming exact AW
`20a63a4d4547cc20b2a154787823125b82f5e385`.

- The builder is immutable catalog/limit/presentation data, not authority.
  Current shared manager and adapter own delivery evidence, independent
  consumers, unknown-result retention, contiguous-prefix ACK, terminal Finish,
  conditional waits and byte/EOF waits. The original Job/grep checklist is
  complete for its accepted scope. Later R6/host authority, traversal and
  runtime qualification remain independent.
- The earlier B6 default-disabled decision is historical. AW default stays
  timestamp/checkpoint disabled. The actual dotlink consumer opts in to
  Process/Batch/Jobs receipt timestamps, excludes Filesystem, preserves
  stored replay time and raw/structured/media payloads, uses the shared
  result fitter and adds its own instructions only for a capped transport.
  Current dotlink instructions use a 35-minute horizon, 10-minute handback
  reserve, 25-minute checkpoint/1500-second command cap. Its shared
  `checkpoint_minutes: None` avoids duplicate guidance. Do not reinstate the
  older 30-minute/disabled settings from dated prose.
- Executed L5 checks on unchanged AW source:
  `scripts/aw-cargo test --locked --offline -j 4 -p aw-tools --all-features --lib`
  (358 passed), `-p aw-mcp-protocol --lib` (12 passed),
  `-p aw-tools-adapter --all-features --lib` (363 passed);
  strict affected all-feature library Clippy with `-D warnings` and
  minimal `aw-tools --no-default-features` check passed.
  These include actual delivered-prefix/lease, unknown Graph, terminal
  Finish, stream wait, authority revoke and receipt/budget tests.
- On the exact dotlink consumer, executed
  `cargo test --locked --offline -j 4 --all-features --bin dotlink`
  filtered to each of
  `mcp::tests::scoped_receipt_metadata_is_visible_replay_stable_and_payload_preserving`,
  `mcp::tests::receipt_metadata_is_bounded_replay_stable_and_not_duplicated`,
  `mcp::tests::server_instructions_add_turn_policy_only_on_a_handback_surface`,
  and
  `mcp::tools::shared_native::tests::projected_default_schemas_and_metadata_are_exact_shared_toolset`.
  All four passed. No dotlink source/config/pin changes or service launch.

No production change needed for this closeout. The source checkpoints above
remain the implementation provenance. Broader platform/runtime/security gates
are not passed by these checks. Coordinator queue closeout follows the next
authorized signed checkpoint; leave unrelated root queue/staging intact.
