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
