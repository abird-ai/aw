# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in `/home/pvl/spaces/abird/src/aw`, existing `main`.
Typed finite Get is signed. The latest typed finite Cancel slice is qualified
and uncommitted.

## 1. Acquire complete context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md`, then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
   — §§0–17 first, then Appendices A–D. §17 is current; earlier sections retain
   their dated snapshots/history. These cover original architecture, 143 retained
   plan records, 50 exact historical live-harness commits and both later signed
   continuations, original decisions and open gates.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. That plan's DESIGN.md, IMPLEMENTATION.md, FOUNDATIONS.md, API_AND_PROTOCOLS.md
   and TODO.md, including its latest checkpoint and exact eight source hashes.
6. That plan's AUTHORING.md and LEARNING_AND_DELIVERY.md.
7. Relevant DL-200 README.md, SPEC.md, IMPLEMENTATION.md and TODO.md under
   `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
8. Actual affected source/tests, exact scoped worktree/index state and owned jobs.

Follow the comprehensive historical links for the original AW/runtime/portable
design, 143 retained records, DL-150/DL-200 chain, three bridge implementations and
the exact original 50-commit ledger. Old recovery "next" instructions are historical;
live source and §17 govern.

## 2. Exact preserved checkpoint

Signed HEAD: `60a28403b798a2e40e42decefbbf1098bb649b8a`.

Subject: `feat(jobs): expose typed finite status through the original owner`.

Exact parent: `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.
Exact tree: `e7804f9936db996f022d18f34c063f25f22d337b`.
Author/committer time: **2026-11-30 11:45:11 +08:00**.
Main is **26 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.

The exact thirteen-path Get checkpoint was committed with configured SSH signing,
then exact signature/tree/parent/paths verified before main publication. A temporary
allowed-signers file used the existing configured public key/principal without
changing Git configuration. Only owned index entries advanced; others stayed opaque.

Current **uncommitted** scope is fifteen paths: eight Rust + seven docs,
thirteen tracked modifications, two new Rust modules and an empty owned index.
The latest TODO lists all paths and current SHA-256 identities. Rust:

- `crates/aw-tools-adapter/src/finite_job_cancel.rs` (new)
- `crates/aw-tools-adapter/src/job_control.rs` (new private shared helpers)
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`

**26 distinct focused tests passed**, plus strict adapter Clippy and default/minimal
CLI checks. Minimal retains two existing warnings. The native readiness fixture was
corrected to close stdout after its short write, flushing original output while the
Process remained running; production buffering and deadline were unchanged.
Router revoke/regrant and expired factual replay review gaps were fixed and tested.

Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified. Prior strict aw-tools/minimal
aw-tools/kernel alloc and dependency cuts 94/249/1 remain retained evidence, not
reruns. Manifests/lock/toolchain, original manager and signed finite ACK/Get/Read
production modules are unchanged. All six owned durable jobs are terminal, fully
consumed and ACKed; exact IDs are in TODO.

## 3. Continue from typed Cancel

First revalidate this exact scope and hashes. Read FiniteJobCancel,
JobRuntime::cancel_finite / cancel_control_scope / cancel_checked,
JobCancelControl, PreparedCancelControl and the JobsKind::Cancel delegation.
The existing control replay owner remains the sole ledger. Native and wire callers
share finite semantics; Agent/Turn routing remains at the adapter edge.

Preserve Pending/Ready/Unknown, claim-before-resolution order, literal request
identity, wire omitted-versus-null rev distinction and original canonical target.
Native None means omitted rev. Pending/Unknown must never repeat an effect.
Known pre-effect denials use original error ToolOutput receipts; interrupted
Control still needs original journaled host reconciliation.

Exact jobs_cancel Control and original namespace/generation/host/execution owner
are captured before Actor/router callbacks and async original host queue preparation.
Invocation and causal cancellation stop queued requests before effect. Authority/
Actor commit uses nonblocking original runtime and transition locks; it preserves
optional revision validation, original revision reservation/manager intent and
the original selected runner token. No payload/producer-read grant is required.

Intent is not terminal settlement or output release. Original Process stop/reap/
drain and Job settlement remain owners. No delivery credit or ACK is created.
After revision reservation, ambiguous failures remain Unknown. Known committed
intent plus snapshot/projection failure retains factual Ready receipts; their
static facts remain available after row expiry with current original scope and
Control authorization. Ordinary Ready receipts still resolve the stored target.
Do not turn a committed effect into a fresh retry.

The public admitted native consumer proves denied/replayed/fresh authorized Cancel,
typed Get terminal observation, exact accepted replay across later revisions and
unchanged retained output. Signed Through-ACK/Finish/Get/Read must remain intact:
original delivered-prefix/OutputOwner/monotonic ACK rules; explicit unread Finish;
all-target validation and journal fences; captured Get grants/cancellation and
whole-output budgets; factual committed/uncertain outcomes. Producer proof in
ACK/Get remains preflight, not a broad atomic producer-authority fence.

Choose the next concrete original-owner operation/native consumer. Finite Send
is a candidate after auditing JobsKind::Send and JobHost::send_process_input.
Preserve original replay/optional revision, Process stdin ownership, independent
jobs_send Control and factual partial/uncertain write outcomes. The Cancel fence
does not make async stdin writes atomic.

Do not repeat resolved ordered-Hook/accessor/rollback/resolver work. Preserve fixed
host Hooks first, exact unchanged dependencies, original CAS/replay/current authority
and prompt self-MCP busy refusal during its active Turn.

Generic invocation, Hook/Context ports, callback expiry, root causal limits, broader
Route/Strategy/State, independent auxiliary selection, admitted old/new overlap,
continuation/State retirement and full HP-1–3/V1–V7 remain open.

## 4. Operating constraints

L5 only; no new branch/worktree. Never list, read, modify or inspect staging for
`.agents/plans/ux/**`. Preserve unrelated work and frozen physical Sandbox.
Original Agent/TurnMachine/journals/Store/Input/Jobs/Process/authority remain owners.

Keep Rust simple, elegant, composable and reusable. Use focused meaningful validation.
Work for about 30 minutes and checkpoint at a coherent boundary.

Commit only when the current user requests it, preserving configured signing,
expected parent and exact owned paths. Do not push, tag, release, publish, deploy
or rewrite history without explicit authorization. This handoff is not a new
commit or push request.

Report actual changes, executed validation versus retained evidence, corrected
failures, remaining gates, owned jobs and exact Git state.
