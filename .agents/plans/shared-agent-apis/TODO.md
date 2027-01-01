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

## Uncommitted

- [x] **Review fixes.** Recheck frozen grants at dispatch and effect entry,
  pair approval with the concrete tool, and retain original output faults.
  Preserve reported usage without clearing uncertain sends. Reject duplicate
  JSONL settlements. Correct discovery continuation and bounded MCP output.
- [ ] **Held: open exchanges and scoped erasure.** Require approved owner,
  claim, retirement and restore guarantees. No new replay or transfer.

### Execution placement

[Host API and failure boundaries](EXECUTION.md) · base `4f186dbf`

**Opt-in checkpoint** · `pvl-a1`, AW `main`, working tree only. No staging,
publication or deployment. Use [current support](EXECUTION.md#current-support)
and the [CLI](../../docs/CLI.md#session-execution) /
[SDK](../../docs/SDK.md#hosted-session-workers) guides. Continue in the main
session; no additional subagents.

- Review fixes: revalidate installed grants at provider disclosure, preserve
  exact per-call denials, distinguish incomplete replies from EOF and keep a
  lost or abandoned generation fenced. Changed history invalidates warm
  state even without a new Turn ID. A new Agent cannot inherit another
  Agent's private Tool team.
- The original Store ticket now disarms only its own pending retry under
  the writer fence, even if failure settlement already committed. Web and
  Actor callers no longer look it up again using the journal owner.
- Fresh verification: locked offline core, host, Store and CLI including
  rustdoc: **2,017 passed, 15 ignored, 0 failed**, plus both harness-free
  process tests. After moving retry cleanup into Store, seven relevant
  tests and both executables passed again. Covered cancellation, default
  stack use and invalidating a claimed retry without touching a second wait.
- Separate checks: 17 Node-backed Rust cases (overlap with ignored tests),
  226 Node web/SDK and 8 release-output tests passed. Formatting and strict
  all-target workspace Clippy passed with `aw-host/worker,aw-host/linux-sandbox`.
  Reduced kernel, embedded `alloc`, stateless/minimal/durable/web CLI and
  standalone host worker checks passed, plus three no-default core generation
  tests. Durable and web cuts still report dead-code warnings.
- Previous opt-in checkpoint: locked offline workspace sweep plus corrected
  CLI target (workspace observation driver pinned on the default stack):
  **3,641 passed, 30 ignored, no remaining failures**. Both harness-free
  process executables passed.
- Prior local debug sample: durable SQLite `aw agent`, Tools off, loopback
  SSE through Follow end. Three launches per mode, 10 warm Turns each;
  99 replies, one stable worker PID per process-mode Session. Median
  first/warm ms: direct 45.9/34.4, process 65.8/36.3, sandboxed 49.3/38.8.
  Median worker RSS after 11 Turns: 26.7/27.0 MiB (includes shared pages).
  Not remeasured in review; not release, load or long-history qualification.

- [x] Opt-in host composition: exact selectors, scoped groups, minimum
  profiles, harness/placement grants. Preserve default direct CLI and SDK calls.
- [x] Private worker and explicit child groups: retain the guest Agent and
  installed Tools across successful Turns. Original owner keeps claim,
  journal, provider and capability checks. Actor loss fences the incarnation;
  exact Store recovery preserves committed results without replay.
- [x] Bounded component teams, stateless Read callbacks, ABI 3 per-installation
  launch, Linux Compute and explicit CLI placement. See
  [supported contracts](EXECUTION.md#current-support).
- [ ] **Before default cutover:** Replace mirrored Agent control flow
  with one worker-driven generation and scoped owner services. Preserve
  authority updates, continuation, paid results and cancellation. Cover
  reviewed writes, authored Read/State, shell, Jobs, routed effects, hooks,
  non-text options and independent placement inside resident Sessions.
- [ ] Finish cross-controller accounting, quiescent retirement, managed
  child reactivation and loss during an outstanding nested port request.
  Qualify long-history and concurrent costs. Keep server defaults unchanged
  until [cutover criteria](EXECUTION.md#cutover-criteria) pass. No Wasm engine
  selected. Prior migration results below do not qualify this rollout.

## Tests and verification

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
