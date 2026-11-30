# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in `/home/pvl/spaces/abird/src/aw`, existing `main`.
Typed finite Cancel is signed. The latest typed finite Send slice is qualified
and uncommitted.

## 1. Acquire complete context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md`, then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
   — §§0–18 first, then Appendices A–D. §18 is current; earlier sections retain
   dated snapshots/history: original architecture, 143 retained plan records,
   50 exact historical live-harness commits and three later signed continuations.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. That plan's DESIGN.md, IMPLEMENTATION.md, FOUNDATIONS.md, API_AND_PROTOCOLS.md
   and TODO.md, including the latest checkpoint and exact ten source hashes.
6. That plan's AUTHORING.md and LEARNING_AND_DELIVERY.md.
7. Relevant DL-200 README.md, SPEC.md, IMPLEMENTATION.md and TODO.md under
   `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
8. Actual affected source/tests, exact scoped worktree/index state and owned jobs.

Follow the comprehensive historical links for original AW/runtime/portable design,
143 retained records, the DL-150/DL-200 chain, three bridge implementations and all
50 original exact commit identities. Old recovery next instructions are historical;
current source and §18 govern.

## 2. Exact preserved checkpoint

Signed HEAD: `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`.
Subject: `feat(jobs): expose typed finite cancellation through the original owner`.
Exact parent: `60a28403b798a2e40e42decefbbf1098bb649b8a`.
Exact tree: `2db2ce222aa5b5c460c56a4a344927e32a85c900`.
Author/committer time: **2026-11-30 12:20:37 +08:00**.
Main is **27 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.

All fifteen prior paths and eight source hashes matched before the authorized
Cancel commit. Configured SSH signing, exact parent/tree/path verification and
atomic main publication were preserved. Only owned index entries advanced;
unrelated staging stayed opaque. The temporary verification file used the existing
configured public key/principal without changing configuration.

Current **uncommitted** scope is seventeen paths: ten Rust + seven docs,
sixteen tracked modifications, one new Rust module and an empty owned index.
The latest TODO lists every path and SHA-256 identity. Rust:

- `crates/aw-agent-core/src/tool.rs`
- `crates/aw-process/src/lib.rs`
- `crates/aw-tools-adapter/src/finite_job_send.rs` (new)
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/src/process.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`

**25 distinct focused tests passed (12 new)**, plus strict core/Process/adapter
Clippy and default/minimal CLI. Minimal retains two existing warnings. An initial
owner-loss wait hung and was cancelled; original queue closure now resolves it,
with an available factual response taking precedence. Review also corrected
post-handoff Actor-error reply loss and Graph/mode validation order. Final tests
cover exact grants, queue waits, replay, actual Process bytes, EOF, uncertainty and
factual post-success failures. All six owned jobs are terminal, consumed and ACKed.

Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified. Earlier aw-tools/minimal
aw-tools/kernel alloc and dependency cuts 94/249/1 are retained evidence. Manifests/
lock/toolchain, original manager and signed Read/ACK/Finish/Get/Cancel modules are
unchanged. Broader workspace/platform/performance qualification remains open.

## 3. Continue from typed Send

First revalidate the exact scope and hashes. Read FiniteJobSend, JobSendControl,
JobRuntime::send_control_scope, PreparedSendControl, ProcessInput::prepare and
ProcessInputReceipt::wait, the original mixed authority fence, JobsKind::Send,
and their actual focused/native tests.

Preserve original Pending/Ready/Unknown replay and claim-before-resolution order.
Native requests borrow Text or EOF plus optional nonzero revision; native Auto is
implicit. Native serialization is input/ref/rev; wire null/omitted/explicit-mode
identities remain distinct. Finite Graph roots refuse before mode validation;
explicit interactive node refs and Process root node 1 preserve current behavior.
Agent modes/routing remain at the original edge. Pending/Unknown never resubmit.

Capture exact jobs_send Control, independent process.input capability and original
namespace/generation/host/execution owner/cancellation before callbacks and waits.
Retain the original Process endpoint. Reserve original queue capacity outside
synchronous authority/runtime guards; submit the original command synchronously
under the existing Tool/capability/Actor and nonblocking namespace/transition/
registry fences. Keep the original async control queue across the response wait.
Do not add another ledger or queue.

Authority fencing ends at handoff to the original Process owner. Actual OS writes
are asynchronous and can partially complete. Producer runtime proof remains
preflight; the exact node Tool publication fence does not make all shell/runtime
proof atomic. Never classify post-handoff InputClosed as known no-effect Denied.
Caller interruption after handoff retains Unknown even if the Process later writes.
A ready original response wins over later owner closure or Actor-gate return error.

Successful write/EOF followed by snapshot/provenance/budget failure retains a
factual committed Ready result. Static facts remain replayable after row expiry
under current original namespace/Control; ordinary receipts resolve the stored
target. Original journaled host reconciliation still governs Interrupted Control.
Send grants no output read, delivered-prefix credit, ACK or retained-output release.

Preserve signed Through-ACK/Finish/Get/Read/Cancel: original delivered-prefix proof,
OutputOwner, monotonic ACK and replay; explicit unread Finish with all-target
validation/stable locking/journal fences; factual logical completion after partial
cleanup; captured Get status/payload authority; original Cancel intent/runner owner.
Through-ACK/Get producer proof remains preflight, not a broader atomic fence.

Select the next concrete original-owner operation or actual native consumer from
the foundation queue. Do not repeat resolved ordered-Hook/accessor/rollback/resolver
work. Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/
current authority and active-Turn self-MCP busy refusal remain.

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
