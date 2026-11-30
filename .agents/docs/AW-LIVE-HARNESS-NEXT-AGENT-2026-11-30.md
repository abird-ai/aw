# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in `/home/pvl/spaces/abird/src/aw`, existing `main`.
The latest checkpoint implements typed Finish and updates its documentation;
Through-ACK and Finish remain validated and uncommitted.

## 1. Acquire the complete context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md`, then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
   — §§0–15 first, then Appendices A–D. §15 is the current Finish continuation;
   earlier sections retain the entry snapshot and history. These cover the original
   architecture, retained records, all 50 live-harness commits and open gates.
   Current source hashes and executed commands are in the latest live-plan TODO.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. That plan's `DESIGN.md`, `IMPLEMENTATION.md`, `FOUNDATIONS.md`,
   `API_AND_PROTOCOLS.md` and `TODO.md`, including the latest dated checkpoint.
6. That plan's `AUTHORING.md` and `LEARNING_AND_DELIVERY.md`.
7. Relevant DL-200 `README.md`, `SPEC.md`, `IMPLEMENTATION.md` and `TODO.md`
   under `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
8. Actual affected source/tests, exact scoped worktree/index state and owned jobs.

Follow the comprehensive handoff's historical links for original context:
143 retained plan files, the earlier AW/runtime/portable design, the full
DL-150/DL-200 chain, three bridge implementations and all 50 exact live-harness
commit identities. Old recovery “next” instructions are historical; current
source and the November 30 active sections govern continuation.

## 2. Exact preserved checkpoint

Last verified signed HEAD:

`9db1145abcce328c48c7ade1f1046509d3d39a13`

`feat(jobs): expose typed finite reads through the original owner`

Exact parent: `90c3ff9d23487b6e24e41f96de637799d7bf969b`.
Main is **24 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push.

Typed Through-ACK and Finish remain **validated and uncommitted**.
Entry revalidation matched all seven original source hashes. The Finish
continuation changes six of those files; lib.rs remains unchanged from entry:

- `crates/aw-tools/src/filesystem/job_manager.rs`
- `crates/aw-tools-adapter/src/finite_job_ack.rs` (new)
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs` (new)

The final owned scope is **16 paths: 7 Rust + 9 docs**, with 12 tracked
modifications, 4 new files and an empty owned index. Appendix D lists every path
in the entry snapshot. The latest live-plan TODO lists all seven current source
hashes. Preserve unrelated work/staging as opaque.

The latest turn executed **23 distinct focused tests**, strict adapter/aw-tools
Clippy, default/minimal CLI, minimal aw-tools and kernel alloc checks; all passed.
One old direct fixture's Unknown effect/flattened-error expectation was corrected
to match admitted Control and the original Actor gate. The skipped-node direct
fixture also supplies Control. Original authority/reconciliation rules remain.
Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified. Dependency counts 94/249/1
are retained evidence from unchanged manifests. All three latest owned durable
jobs are terminal, fully read and ACKed; exact IDs are in the latest TODO.

## 3. Continue after typed Finish

First revalidate the exact preserved scope. Keep typed Through-ACK intact:
original Control context, independent exact jobs_ack grant, original runtime
generation/host/scope/owner and cancellation at commit, original delivered-prefix
proof/OutputOwner/monotonic ACK/replay, and factual committed/uncertain outcomes.

Typed Finish is now qualified through the original owner. Read
finite_job_ack::FiniteJobFinish, JobRuntime::finish_finite /
with_finite_ack_commit, JobsKind::Ack delegation and
JobManager::finish_output_for_owner. The obsolete with_control_commit was removed;
its two policy/fault-gate tests now exercise the shared production fence.

Revalidate the exact current scope, then select the next concrete original-owner
operation or actual native host-port consumer from the foundation queue. No
mandatory next leaf is prescribed after Finish. Do not repeat delivered work or
infer generic nested execution/callback expiry from these typed methods.

Finish explicitly releases unread retained output; do not implement it as a
loop of Through-ACK calls requiring delivery proof. Preserve all-target owner/
known-terminal/writer validation before any logical acknowledgment, stable
stream locking, same-Job scope, idempotent empty-Skip behavior and original
journal/transition fences. Bind original namespace/cancellation/Control through
commit and preserve factual logical completion if later cleanup or projection
fails. Physical cleanup may fail after some streams release. Finish now refuses
in-flight journal transitions before logical ACK and uses OutputAckCommitted for
partial cleanup failure; receipt/provenance/budget failure preserves commitment.
Empty settled Skip and exact owner replay retain original semantics.

Reuse existing owners and replay; add no second ledger. Interrupted Control
still requires original journaled host reconciliation after inspection. Producer
proof in the current Through-ACK path remains preflight; do not claim broader
atomic producer-authority fencing.

Do not repeat resolved ordered-Hook/accessor/rollback/resolver work or the
corrected ACK fixture assumptions. Preserve fixed host Hooks first, exact
unchanged dependencies, original CAS/replay/current authority, and prompt
self-MCP busy refusal during its own active Turn.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.

## 4. Operating constraints

L5 only; no new branch/worktree. Never list, read, modify or inspect staging for
`.agents/plans/ux/**`. Preserve the frozen physical Sandbox and unrelated work.
Original Agent/TurnMachine/journals/Store/Input/Jobs/Process/authority remain owners.

Keep Rust simple, elegant, composable and reusable. Use focused, meaningful
validation and stop optional testing when the concrete boundary is sufficiently
qualified. Work for about 30 minutes and checkpoint coherently.

Commit only when the current user requests it, preserving configured signing,
expected parent and exact owned paths. Do not push, tag, release, publish, deploy
or rewrite history without explicit authorization. This handoff is not a commit
or push request.

Report actual changes, executed validation versus retained evidence, corrected
failures, remaining gates, owned jobs and exact Git state.
