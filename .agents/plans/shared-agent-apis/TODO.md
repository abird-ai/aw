# Shared Agent APIs

Base: `8cfbbb30fab41ffc42c2a87385ca71b7d8ba5e21`

[Design and API boundaries](README.md) · [Provider work](../provider-contracts-2026-12-20/TODO.md#remaining-work)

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

## Current work

- [x] **[Admitted text](README.md#selection-on-admitted-text).** Share
  borrowed whole-line windows and matching without changing file admission.
- [x] **[Lifecycle SDK](CONTINUITY.md).** Direct journal claims and enrolled
  Host erasure ports; isolated owners only. No SQLite, Actor or worker opt-in.
- [ ] **Held: production continuation and erasure.** Require
  approved owner, claim, retirement and restore guarantees. No new replay
  or transfer.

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
