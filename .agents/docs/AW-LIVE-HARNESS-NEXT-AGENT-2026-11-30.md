# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in `/home/pvl/spaces/abird/src/aw`, existing `main`.
The user-authorized Through-ACK/Finish checkpoint is signed. The latest typed
finite Get slice is validated and uncommitted.

## 1. Acquire the complete context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md`, then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
   — §§0–16 first, then Appendices A–D. §16 is the current signed ACK/Finish and
   typed Get continuation. Earlier sections retain their dated entry/history.
   These cover original architecture, 143 retained records, the 50 exact historical
   live-harness commits and this next signed continuation, and open gates.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. That plan's DESIGN.md, IMPLEMENTATION.md, FOUNDATIONS.md, API_AND_PROTOCOLS.md
   and TODO.md, including the latest checkpoint and its exact source hashes.
6. That plan's AUTHORING.md and LEARNING_AND_DELIVERY.md.
7. Relevant DL-200 README.md, SPEC.md, IMPLEMENTATION.md and TODO.md under
   `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
8. Actual affected source/tests, exact scoped worktree/index state and owned jobs.

Follow the comprehensive handoff's historical links for original context:
143 retained plan files, earlier AW/runtime/portable design, DL-150/DL-200 chain,
three bridge implementations and the exact original fifty-commit ledger.
Old recovery "next" instructions are historical; live source and §16 govern.

## 2. Exact current checkpoint

Signed HEAD: `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.

Subject: `feat(jobs): expose typed finite output acknowledgment`.

Exact parent: `9db1145abcce328c48c7ade1f1046509d3d39a13`.
Exact tree: `3b71160ab75c4305d2f16e95491377682b960308`.
Author/committer time: **2026-11-30 11:21:05 +08:00**.
Main is **25 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push.

The exact sixteen-path ACK/Finish tree was verified and committed with configured
SSH signing. Its configured allowed-signers file was absent; verification used a
temporary file with the already configured public key/principal. Git configuration
was unchanged. Only exact owned index entries advanced; other staging stayed opaque.

Current **uncommitted** scope is thirteen paths: six Rust plus seven docs,
twelve tracked modifications, one new Rust file and an empty owned index.
The latest TODO lists all paths and six SHA-256 hashes. Rust:

- `crates/aw-tools-adapter/src/finite_job_get.rs` (new)
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`

**20 distinct focused tests passed**, plus strict adapter Clippy and default/minimal
CLI checks. The missing AW_BASH test setup and below-minimum budget fixture were
corrected. A reviewed Actor Envelope gap after tail callbacks was closed and tested.
Minimal CLI retains its two existing warnings. Rust/Cargo 1.95.0; pinned 1.98.1 remains
unqualified. Prior strict aw-tools/minimal aw-tools/kernel alloc and dependency
counts 94/249/1 are retained evidence, not reruns. Manifests/lock/toolchain and signed
manager/ACK/read production source are unchanged. All six owned jobs are terminal,
fully read and ACKed; exact IDs are in the latest TODO.

## 3. Continue after typed Get

First revalidate the exact current scope and source hashes. FiniteJobGet and
JobRuntime::get_finite share original finite status, settle-or-deadline waits,
provenance and Process tails with JobsKind::Get. Agent routing stays at the edge
and the original pre-router host remains bound.

Preserve independent exact jobs_get Read authority, original runtime generation/
host/scope/execution owner and both invocation/causal cancellation across waits.
Regrant or A→B→A cannot reopen held observations. Metadata stays independent of
jobs_read/producer grants and inspectable while closing. Cancelling observation
does not cancel the Job. Revision is compatibility input, not a revision wait.

Optional tails retain original jobs_read before waiting, preserve default denial
versus explicit refusal and never create delivery credit or ACK. Final original
Actor conjunction checks status plus disclosed tail after payload callbacks;
callback-free exact binding/scope checks follow. Metadata-only custom Read gates
remain supported; tails need conjunction support. Producer proof remains preflight,
not a broad atomic producer-authority/delivery fence. Whole-output budgets include
status/provenance with tail=0. Journal uncertainty still requires original owners.

The real admitted native Finish consumer now uses typed Get(tail=0), proves zero
delivery credit and preserves original reconciliation after independent Get/ACK
denial. Keep signed Through-ACK/Finish intact: original Control context, exact
jobs_ack, namespace/cancellation through commit, original OutputOwner/delivered
prefix/monotonic ACK/replay, and factual committed/uncertain outcomes.

Finish releases unread known-terminal output without Through-ACK delivery proof.
Preserve all-target writer/owner/known-terminal checks before any logical ACK,
stable locks, same-Job scope, empty-Skip replay and original journal/transition
fences. Logical completion survives later partial cleanup/projection failure.

Select the next concrete original-owner operation/native consumer. Typed Cancel
is a bounded candidate, but audit existing control replay, target resolution,
async runner cancellation and factual unknown outcomes before extraction.
Do not add a second ledger or weaken original journaled reconciliation.

Typed Cancel's next audit starts at JobsKind::Cancel, control_fingerprint /
claim_control_replay / bind_control_replay_target / finish_control_error,
JobRuntime::cancel_checked and JobHost::cancel_control. Reuse existing
Pending/Ready/Unknown replay and claim-before-resolution order, optional revision
checks and node refusal. Current Cancel recaptures a host and later selects a
runner token without the new exact namespace fence; qualify both against captured
generation/host and independent jobs_cancel Control authority. Await original host
preparation outside authority locks, then retain original transition/intent owner.
Cancellation intent is not terminality or output release. Preserve factual effect
and original replay after projection failure or caller interruption; stopping work
must not require payload/producer-read authority.

Do not repeat resolved ordered-Hook/accessor/rollback/resolver work. Preserve fixed
host Hooks first, exact unchanged dependencies, original CAS/replay/current authority
and prompt self-MCP busy refusal during its active Turn.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.

## 4. Operating constraints

L5 only; no new branch/worktree. Never list, read, modify or inspect staging for
`.agents/plans/ux/**`. Preserve unrelated work and frozen physical Sandbox.
Original Agent/TurnMachine/journals/Store/Input/Jobs/Process/authority remain owners.

Keep Rust simple, elegant, composable and reusable. Use focused meaningful
validation. Work for about 30 minutes and checkpoint at a coherent boundary.

Commit only when the current user requests it, preserving configured signing,
expected parent and exact owned paths. Do not push, tag, release, publish, deploy
or rewrite history without explicit authorization. This handoff is not a new
commit or push request.

Report actual changes, executed validation versus retained evidence, corrected
failures, remaining gates, owned jobs and exact Git state.
