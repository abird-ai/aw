# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in `/home/pvl/spaces/abird/src/aw`, existing `main`.
**Current:** start at the [Agent-root tree checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md#agent-root-tree-listing), signed implementation through `b375ea9`. No carry-forward of uncommitted checkpoint files is needed. Agent, Turn and finite Job trees share native/wire traversal through their original owners. Address the recorded direct-child authority gaps separately; do not infer a Turn timeline from an Agent work tree. No commit/push without a current request.

The remainder is the **prior Send → List handoff**, retained for provenance, not current instructions.

## 1. Acquire complete context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md`, then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
   — §§0–19 first, then Appendices A–D. §19 is current; earlier sections retain
   dated snapshots/history: original architecture, 143 retained plan records,
   50 exact historical live-harness commits and four later signed continuations.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. That plan's DESIGN.md, IMPLEMENTATION.md, FOUNDATIONS.md, API_AND_PROTOCOLS.md
   and TODO.md, including the latest checkpoint and exact nine source hashes.
6. That plan's AUTHORING.md and LEARNING_AND_DELIVERY.md.
7. Relevant DL-200 README.md, SPEC.md, IMPLEMENTATION.md and TODO.md under
   `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
8. Actual affected source/tests, exact scoped worktree/index state and owned jobs.

Follow the comprehensive historical links for original AW/runtime/portable design,
143 retained records, the DL-150/DL-200 chain, three bridge implementations and all
50 original exact commit identities. Old recovery next instructions are historical;
current source and §19 govern.

## 2. Exact preserved checkpoint

Signed HEAD: `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b`.
Subject: `feat(jobs): expose typed finite input through the original owner`.
Exact parent: `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`.
Exact tree: `7e88527b7b059f5445fdd66edc52ad7d68f82f78`.
Author/committer instant: **2026-11-30 12:53:05 +08:00** (04:53:05Z in Git).
Main is **28 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.

All seventeen prior paths and ten source hashes matched before the authorized
Send commit. Configured SSH signing, exact parent/tree/path verification and
atomic main publication were preserved. Only owned index entries advanced;
unrelated staging stayed opaque. The temporary verification file used the existing
configured public key/principal without changing configuration.

Current **uncommitted** scope is sixteen paths: nine Rust + seven docs,
fourteen tracked modifications, two new files and an empty owned index.
The latest TODO lists every path and SHA-256 source identity. Rust:

- `crates/aw-tools-adapter/src/exposure.rs`
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/jobs_list.rs` (new)
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`
- `tests/jobs_list.rs` (new)

**17 distinct focused tests passed (eight new)**, plus strict adapter Clippy and
default/minimal CLI. These include five grouped List tests, host retirement/ref
checks, original exposure/schema checks, six existing/new finite native consumers
and a real Store-backed mixed List consumer. The adapter proves 512-byte paging;
the durable consumer declares 1024 bytes for canonical refs and original cursors.
Minimal retains its two prior warnings. Initial Read-denial fixture assumptions,
later-row Limit, retirement projection and original-host capture were corrected.
All five owned jobs are terminal, fully consumed and ACKed.

Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified. Earlier Send-specific
queue/core/Process, aw-tools/minimal aw-tools/kernel alloc and dependency cuts
94/249/1 are retained evidence. Manifests/lock/toolchain, original manager, core/
Process and signed finite operation modules are unchanged. Wider qualification
remains open.

## 3. Preserve typed List and qualify the next boundary

First revalidate the exact scope and hashes. Read JobsList, JobRuntime::list_jobs,
list_jobs_with_host, JobListRead/list_read, JobHost::list_jobs_page/list_job_snapshot,
ExposureItem::cursor, JobsKind::List and the actual focused/native tests.

Preserve independent exact jobs_list Read and original context/generation/host/
namespace/owner across router list/get waits, including invocation and causal
cancellation. Retain the original router Arc and original Store/Agent ACL status
projection. This is an observation through original owners, not an atomic
multi-owner snapshot. Keep the wire's already captured host.

Keep whole content-byte bounds, original provenance and a cursor after each
consumed root. A non-fitting row remains unconsumed; an oversized first live row
returns Limit when no earlier position was consumed. Known retired/unexposed roots
advance. Unexpected manager failures
remain errors; the general resolver and legacy list method remain unchanged.
Listing grants no payload, delivered credit, ACK or release and adds no ledger/index.

The delivered request is cursor+limit over exposed roots. DL-200 ref and
scope=children|tree|turns, publication high-water snapshots, Store restore fencing,
full tuple/ancestor migration and broader snapshot guarantees remain open.

Next qualify typed finite Subscribe through JobsKind::Subscribe,
JobHost::subscribe_finite/FiniteSubscriptionRequest, SourceEventBook::replace,
original Control replay and AgentJobRouter wake-recipient admission. Keep this a
bounded transitional source-wake operation; generic events_subscribe is separate.

Source audit, requiring runtime qualification: the current wire path needs original
jobs_subscribe Control/namespace/cancellation captured before callbacks and fenced
through source commit. Wake-recipient minting persists original Store admission;
claim-before-mint and admitted Control order matter. Retain host-minted recipient
and original revalidation; never expose caller-provided recipient authority.
The current Ready branch also expects recipient fields for denials written before
recipient minting; add the focused replay test before extracting.

Preserve canonical event order, omitted/explicit Auto equivalence, absent/null rev
equivalence and Auto/Queue distinction. Root-only finite Result/Settled rules,
producer preflight, optional revision, empty clear, unchanged-rule idempotence and
original source-book generation stay original; subscription does not bump Job rev.
Do not invert locks by wrapping the blocking existing subscribe method in new
authority/runtime guards. Qualify compatible original preflight/nonblocking commit
composition, factual installed/cleared outcomes and existing Unknown replay.
Later receiver ACL/Input admission remains its own owner; no atomic Store+JobHost
transaction or broader producer-authority fence is implied.

Preserve signed Send's inert queue reservation, synchronous original handoff and
asynchronous Process response distinction, exact jobs_send/process.input grants,
original replay and factual versus uncertain outcomes. Through-ACK retains original
delivery proof, OutputOwner and monotonic ACK. Finish explicitly releases unread
output with all-target validation/stable locks/journal fences and factual partial
cleanup. Get keeps independent status/payload authority; Cancel keeps original
intent/runner owner. Interrupted Control still requires original journaled host
reconciliation. Producer runtime proof remains preflight.

Do not repeat resolved ordered-Hook/accessor/rollback/resolver work. Fixed host
Hooks first, exact unchanged dependencies, original CAS/replay/current authority
and active-Turn self-MCP busy refusal remain. Generic invocation, Hook/Context
execution ports, callback expiry, root causal limits, broader Route/Strategy/State,
independent auxiliary selection, admitted old/new overlap, continuation/State
retirement and full HP-1–3/V1–V7 remain open.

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
