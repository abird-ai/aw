# aw live programmable harness — full comprehensive handoff (2026-12-03)

Date: 2026-12-03, Asia/Singapore. Repository: `/home/pvl/spaces/abird/src/aw`.
Branch: existing `main`. Scope: live-programmable harness + original DL-200 R6 owners.

**Subsequent Dec 3 continuations:** see [CURRENT_HANDOFF](CURRENT_HANDOFF.md)
and the latest live TODO after reading this recovery baseline. Redacted Jobs,
the opted-in native consumer, borrowed receipt and bounded sequential native
Read siblings are qualified. For the later typed Read request/Jobs Get slice,
current scope, verification and open gates, use CURRENT_HANDOFF. Appendix D
records the unchanged display/wire baseline, not the entire working tree.

This is the **active comprehensive handoff**, superseding only the active-state
instructions in the November 30/29 handoffs and the interrupted December 2
session. Original design, all decisions, implementation checkpoints, prior
qualification, and incomplete work are preserved in their original documents
and Git. This volume consolidates the beginning-to-current orientation and
adds the exact continuation through native authored Read execution and recovered
display/HTTP/headless integration. It is not a release qualification report.

**Truth hierarchy:** AGENTS.md, live source and executed tests, current plan
queue, exact Git objects; dated prose explains intent/history. A proposed
contract, old test result, or a delivered subset is not broad acceptance.

## Contents

- §§0–1: current verified boundary, instructions, reading order.
- §§2–4: original product/architecture, design and beginning-to-current history.
- §§5–6: every implementation era, current supported contracts and authored path.
- §§7–9: format compatibility, recovered code and actual qualification.
- §10: next executable work, with deliberate restrictions and gates.
- §§11–14: source map, complete open-work boundary, recovery history and handoff state.
- Appendices A–B: retained historical reading map and all 143 original-plan records.
- Appendix C: exact 78-commit live-harness ledger, including design/docs commits.
- Appendix D: exact scope and source identities of the recovered, unstaged slice.
- Appendix E: checkpoint concordance and complete current unchecked live-plan list.

## 0. Current checkpoint and reading contract

### 0.1 Exact state (local, no remote freshness claim)

| Item | Fact |
|---|---|
| HEAD / branch | `2075a072539202a043e0a3aec51b8b2a4b66b4e6` / `main` |
| Parent | `42cda6b90eace23f63f5fc674a9c0c3f79312774` |
| HEAD subject | feat(core): expose scoped native authored Read calls |
| Recorded origin/main | `f9afafdba1817b42e4054e655cfb8b40946086ef` |
| Local comparison | 16 ahead / 0 behind; no fetch or push |
| Signed history | Configured SSH signer independently verified for HEAD |
| Recovered source | 13 owned tracked implementation files, verified and unstaged |
| Documentation | Live TODO + CURRENT_HANDOFF + this volume + copy-ready prompt (4 owned docs) |
| Index | Owned paths empty; unrelated staging/work remains opaque |
| Product | 0.15.0; SQLite physical schema 71 |
| Toolchain actually used | Rust/Cargo 1.95.0; installed AW_BASH and AW_GIT |
| Repository toolchain pin | 1.98.1; not qualified here |

HEAD contains the opt-in native singleton Read port. The interrupted turn
committed that slice, then left twelve display/wire implementation files.
Recovery found no retained bridge job for that attempt. We reran the tests,
rebuilt the web bundle, and completed the missed inline terminal view with the
same factual renderer. All 13 implementation files remain unstaged. **No new
commit, push, tag, release, deployment or default Tool registration.**

Do not restart native admission or durable-origin implementation as though it
were missing. Read actual source and the recent checkpoint chain. The only
next boundary is the remaining reader/public host qualification, followed by
general typed scoped invocation and foundation completion.

### 0.2 Required reading order

Read relative to AW (do not read/list the reserved live UX plan subtree):

1. `AGENTS.md`.
2. [Plan index](../plans/README.md), then only the active DL-200 ownership line
   in `.agents/plans/TODO.md`.
3. This handoff §§0–14, then Appendices A–E. Check Appendix D against the actual
   owned working tree and HEAD before editing. The brief
   [CURRENT_HANDOFF](CURRENT_HANDOFF.md) points here; its later sections remain
   historical.
4. The original [live-plan README](../plans/live-programmable-harness-2026-11-28/README.md),
   [DESIGN](../plans/live-programmable-harness-2026-11-28/DESIGN.md),
   [IMPLEMENTATION](../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md),
   [FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md),
   [API_AND_PROTOCOLS](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md),
   and [TODO](../plans/live-programmable-harness-2026-11-28/TODO.md). The TODO is
   the live chronological detail, including all old implementation groups,
   tests and open gates; do not read an isolated early checklist as current.
   Read [TURN_TIMELINE](../plans/live-programmable-harness-2026-11-28/TURN_TIMELINE.md)
   for Jobs timeline semantics.
5. [AUTHORING](../plans/live-programmable-harness-2026-11-28/AUTHORING.md)
   and [LEARNING_AND_DELIVERY](../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md).
   HP-4–10 are still part of the architecture; foundation work must not defer
   required common contracts to optional engine implementations.
6. The original DL-200 [README](../plans/dl200-unified-jobs-agent-events-2026-11-20/README.md),
   [SPEC](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md),
   [IMPLEMENTATION](../plans/dl200-unified-jobs-agent-events-2026-11-20/IMPLEMENTATION.md)
   and [TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md).
   Read the affected R6 contract before editing any shared owner.
7. [November 30 comprehensive volume](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md):
   §§2–7, 12–19 and Appendices A–D retain the early design, all original
   checkpoints and exact historical decisions, including ACK/Finish/Get/Cancel/Send/List.
   For full historical reconstruction read the complete prior volume, including
   its dated verification and incident sections; it is intentionally unchanged.
   Follow its links to the November 29 handoff, original DL-200 chain and 143
   archived plan records as needed. Old resume instructions are not current.
8. Read the affected source and tests using §11. Revalidate the actual
   implementation slice, not just a source check or a report.

The copy-ready next prompt is
[AW-LIVE-HARNESS-NEXT-AGENT-2026-12-03.md](AW-LIVE-HARNESS-NEXT-AGENT-2026-12-03.md).

## 1. Operating instructions and ownership

- Use **dotlink---l5 as the ONLY source-authoring connector**, for repository
  reads/writes, Git and validation. Existing checkout only; no branch or
  worktree, no alternate authoring host. A1/X2 are execution/testing hosts only
  when explicitly needed/authorized, not a source of changes.
- Do not list, read, write, stage, reset, stash or commit the reserved
  `.agents/plans/ux/**`, or inspect its index entries. Preserve other work as
  opaque. Scope all Git queries/mutations to owned paths. The DL-200 root line
  belongs to @pvl; the live plan identifies its own plan coordinator. Do not
  independently reconcile the root queue or mark other owners done.
- Commits signed, exact owned paths, expected parent and actual tree; verify
  signature. Commit only with current authorization, no push inferred from
  commit. Never disable signing, rewrite history, delete locks, change frozen
  physical containment or run destructive recovery. Never copy raw WAL.
- Target **~30 minutes per implementation user turn**, stop at a coherent
  checkpoint, reserve time for actual tests and documentation. Keep no owned
  test job outstanding at handoff where possible; a returned job handle is not
  success. Inspect that exact job, read relevant output, ACK only your own
  finished job. A lost job needs fresh evidence; don't blindly repeat mutation.
- User engineering direction: simple, elegant, clean, composable and reusable
  Rust primitives; maximal reuse across libraries; zero-cost abstractions where
  straightforward. Favor concrete types, borrowed inputs and static dispatch
  where natural. Use existing dynamic dispatch at real extension/provider
  boundaries. Bound allocations and output, prepare immutable state outside hot
  paths, reuse indexes/queues and short original authority fences. Prefer clean
  maintenance over speculative optimization, optimize actual hot paths without
  convoluted machinery. Avoid per-noun traits, second ledgers/managers/engines,
  complex type-level machinery or exhaustive evidence granularity.
- Focus on real owner/public-consumer regressions and the meaningful failure
  boundary. No large test/evidence framework or redundant per-adapter matrix.
  Record commands/results and honest gaps in the existing TODO/handoff. Never
  claim a filtered zero-test run, a compile check or an unavailable feature as
  runtime proof. Keep unrelated failures with their owners.
- Preserve no_std/alloc and minimal/stateless/full cuts, current account/payer/
  custody/source authority, original cancellation and factual receipts. No
  provider-private reasoning, credentials, real grants, transcripts, runtime
  DBs, cache or accidental build output in commits. The tracked web/dist
  assets are the repository's explicitly embedded bundle, not arbitrary output.

**Original architectural baseline follows.** §§2–4 retain the November 30
synthesis of the initial design and earlier historical work. References there
to an earlier current state, its checkpoint counts, or its section numbers
are dated and subordinate to §0 and the later sections of this volume.

## 2. Product intent and original architectural decisions

### 2.1 What AW is becoming

AW is a live programmable agent harness and environment. A person, their software through an SDK, or an authorized agent through MCP can inspect, compose, revise and activate its behavior, then build, learn and iterate its harness as work proceeds, including between Turns.

The complementary boundaries are intentional:

| Layer | Responsibility |
|---|---|
| AW | Harness, context, strategies, coordination, tools, agentic environment and authorization |
| ZeroGravity | Inference execution and its programmable inference stack |
| dotlink | Remote/local tool and Process connectivity under the shared runtime/authority model |
| Applications above them | Autonomous products composed from independent reusable layers |

The user explicitly moved this work to AW. Do not transplant ZeroGravity's scheduler/model execution architecture into the harness or begin unrelated ZeroGravity work.

The mature README's approved narrative is **“the harness you can program live”**, with the agent-facing wording “your agent can program live,” graph-native execution and AI-native tools. The first FAQ explains human/SDK/MCP authoring and iteration between Turns while admitted work retains its revision. The README intentionally presents the target product; illustrative fluent SDK examples are not proof that every facade already exists.

### 2.2 The original runtime remains the execution authority

| Concern | Original owner / invariant |
|---|---|
| Agent execution | One original `Agent` and `TurnMachine`; one admitted Turn may contain multiple model invocations |
| Semantic runtime | `Runtime`, `Actor`, `Message`, `Envelope`; Hook verbs `Next` and `Defer` |
| Tools | Original `ToolRegistry`, `ToolPolicy`, exact grants and execution-site/source checks |
| Effects | Intent journaled before model/tool effects; original operation/attempt/receipt custody |
| History | Immutable `TurnJournal`, original accepted conversation and source-backed history |
| State | Authoritative `SessionStore`; canonical Agent surface over existing Session/history compatibility |
| User model | Domain → Workspace → Session remains the broader model; canonical Agent references govern new Agent-facing operations |
| Jobs | Original JobManager/Graph runner and six model-facing operations |
| Process | `aw-process` owns spawn, streams, stop, reap, drain and Occupancy |
| PTY | `aw-terminal` owns transferable PTY custody separately from ordinary Process jobs |
| Events | Immutable source-scoped Store facts, source-first scans/cursors, subscriptions and original EventInput scheduling |
| Source/environment | Original SourceDriver, checkpoints, construction receipts, logical Sandbox, Vault and physical environment owners |
| Clients | CLI/TUI/web/native SDK/attached SDK/MCP project the same owners |

The four primitives are semantic boundaries, not an instruction to collapse physical modules. Hosted Tokio and host-pumped embedded variants reuse the same transitions. Mandatory authority and journaling remain outside optional Hook behavior.

### 2.3 Identity, authority and effects

Keep these distinct: canonical reference, implementation revision, private registration identity, schema version, registry publication generation, harness binding generation, Store position, access generation, operation key, request ID and execution/Turn reference.

- A handle or exact revision is not a grant.
- A retained immutable composition does not retain revoked permissions.
- Account, payer, secret custodian, inference executor and tool execution site stay separate.
- Provider credentials remain with the configured executor/SecretStore.
- Exact replay returns original facts before considering new execution. Historical replay must not reinstall an old candidate.
- Unknown effects stay unknown; inspect the original receipt. Never silently retry, erase uncertainty or invent zero usage.
- Preserve paid results even if later attachment fails.
- Source read permission does not authorize target audience expansion, model/provider release, export, replication or declassification.
- Immutable disclosure manifests remain transitive through source, context, Event and inherited-history composition.
- Restored State/Queue effects remain inert until their original authority prerequisites pass.
- Owner services retain exclusive `owner.lock`; trusted direct access is explicit. Never remove locks, copy raw WAL or bypass quarantine as recovery.

### 2.4 Deliberately rejected architectures and shortcuts

Do not reintroduce a second Agent, journal, Process executor, Job executor, source registry, Session/Project database or authority service. Do not add a universal revision clock, global replay ledger, TransactionManager/OperationManager, generic `Any` execution bus, or combined Jobs-and-Events traversal engine.

No Agent-to-Sandbox rebinding, implicit tool fallback, implicit service/listener, automatic paid request or credential projection. No “latest” alias that substitutes a different implementation behind an exact reference. Same-name tool rebinding waits for affected original Turns/Jobs/continuations unless distinct live registration identities have actually been implemented under the original authority.

Cancellation, leader exit, an idle Agent or a Store lock is not proof that descendants or previously issued native handles have retired. Definition publication is not activation, physical containment, permission or dependency readiness.

Preserve no_std/alloc, full/minimal/stateless feature boundaries and the distinction between supported optional contracts and installed engines.

## 3. Complete live-harness design

### 3.1 Small candidate lifecycle

The agreed initial lifecycle is:

1. Edit a local definition.
2. Normalize and prepare an immutable candidate revision.
3. Inspect/get/fork/diff it.
4. Resolve concrete dependencies in the trusted host.
5. Activate with expected-binding CAS at an eligible original admission boundary.
6. Observe actual execution and preserve original receipt/recovery semantics.

There is no separate persistent draft subsystem. Native `PreparedHarness<T>` custody and portable revision/preparation references are different things. Metadata preparation alone never downloads code, resolves arbitrary native implementations, starts an Agent or grants authority.

Normalization gives deterministic immutable identity: component/dependency sets are canonical, instructions preserve their meaning/order, settings are bounded typed values, and schema-2 Hook invocation order is explicit. Candidate digest, durable candidate reference and grant are not interchangeable.

### 3.2 Activation, admission and recovery

The binding CAS chooses desired future behavior. The next eligible admitted Turn captures its exact revision/binding generation; existing pipeline/controller/retry constraints retain precedence. Current permissions are rechecked at original fences.

The current implementation uses conservative quiescence: it refuses activation while original active/claimed/uncertain execution, relevant workflows or eligible retries retain custody. Sequential R1/R2 replacement does **not** establish the target ability to overlap independently retained older closures.

Staged native installation prepares fallible work before durable binding commit. Only a newly applied commit installs; a failed preparation/CAS or dropped guard leaves the old chain intact. Replay returns the original receipt without rewinding the current Agent.

Restart must restore the exact current generation with a matching native preparation or refuse execution. Missing implementation custody cannot be replaced by a same-name/default/latest implementation.

### 3.3 Foundation completeness has two parts

**Executable common substrate:** the original owners behind one shared Service, a default and independently composed native harness, prepare/activate/recovery, typed embedded/attached operations, bounded observations and real explicitly started MCP tools.

**Complete declared boundaries:** compiled public request/result/reference types, bounded schemas, component/host ports, owner/authority/budget/lifecycle/state/provenance/version rules for every already-planned family, including optional evaluation/promotion/inference/dynamic components whose engines arrive later.

A trait or manifest field alone is not completion. Optional engines need not all exist, but their absence must be truthful in capabilities and must not spawn placeholders or services. A supported operation with missing resources is unavailable; an absent implementation is unsupported before new effects.

### 3.4 Phase map and dependencies

| Phase | Intended result | Current interpretation |
|---|---|---|
| HP-1 | Typed host Service and all declared public operation/data contracts | Many real native/shared operations delivered; full facet/contract inventory remains open |
| HP-2 | Immutable composition/persistence, exact references, typed components, state/ports/compatibility | Candidates, native preparation and seven typed registry families plus checked original Toolset/Route selections delivered; complete contracts remain open |
| HP-3 | Atomic publication/activation/admission/recovery and common embedded/attached/MCP foundation | Supported original-driver Hook/Context/loop Strategy/Toolset/same-account Route replacement exists; whole foundation gate open |
| HP-4 | Client ergonomics, export profiles, qualified transports/authentication/Tasks | Independent after foundation |
| HP-5 | Richer context projection/recipes, strategies, routing, bounded plan/work/review/delegation | Foundation contracts first; richer algorithms later |
| HP-6 | Process Extension ABI 3 runtime, ABI 2 compatibility and TS/JS authoring | Original Process lifetime and bounded full-duplex ports; implementation open |
| HP-7 | Experiments, case execution, evaluation and reports | Ordinary Agents/Jobs/pipelines and isolated trial state; open |
| HP-8 | Bounded improvement controller and policy-driven promotion | Depends on HP-7 plus foundation, not on new clients or a dynamic language runtime |
| HP-9 | Optional inference capabilities, exact revisions and continuations | Ordinary Provider belongs to foundation; richer adapters optional |
| HP-10 | Incremental migration, public examples and qualification of selected delivery | Accompanies each delivered subset; no all-components barrier |

After HP-1–3, HP-4/5/6/7/9 can proceed independently. A chosen dynamic evaluator may need HP-6; the native experiment engine does not. HP-8 requires HP-7 reports. No component may invent a competing envelope, cancellation owner, state model or activation ledger.

### 3.5 Milestones

- **M1, complete programmable foundation:** real default/custom native composition, complete declared contracts and independent public authoring; embedded/attached/MCP discover/create/send/observe/cancel/prepare/inspect/activate; retained revisions/recovery and honest unavailable dependencies.
- **M2, richer authoring and clients:** HP-4/5/6 ship their supported subsets and examples independently.
- **M3, measured improvement:** explicit cases and independent scoring; truthful quality/cost/latency/usage/coverage; promotion through fresh policy and binding CAS; compatible future rollback.
- **M4, complementary stack/delivery:** optional inference integration and incremental qualification of the selected product subset. No implicit cross-service atomicity.

M1 needs V1/V2/V7 plus the public native-composition scenario from V3. V4–V6 qualify optional implementations when they exist.

### 3.6 Canonical specifications

The eight-file bundle is complete and retained:

| File | Responsibility |
|---|---|
| [README](../plans/live-programmable-harness-2026-11-28/README.md) | Intent, status, key decisions and navigation |
| [DESIGN](../plans/live-programmable-harness-2026-11-28/DESIGN.md) | Architecture rationale, invariants, source-at-design evidence and rejected alternatives |
| [IMPLEMENTATION](../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md) | Dependencies, milestones, engineering contract, DL-200 crosswalk and verification |
| [FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md) | HP-1/2/3 ownership, public contracts, composition, lifecycle and exit criteria |
| [API_AND_PROTOCOLS](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md) | Exact proposed native/wire names, receipts, errors, capabilities, MCP and ABI 3 |
| [AUTHORING](../plans/live-programmable-harness-2026-11-28/AUTHORING.md) | HP-4/5/6 client/transport, context/strategy and dynamic runtime |
| [LEARNING_AND_DELIVERY](../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md) | HP-7/8/9/10 experiments, improvement, inference and migration |
| [TODO](../plans/live-programmable-harness-2026-11-28/TODO.md) | Every committed group, preserved uncommitted work, open gates and exact historical commands/results |

Do not infer current implementation from a design-at-base sentence or a mature README example. Current source, explicit implemented subsections and actual checkpoint results settle that question.

## 4. Beginning-to-current history and DL-200 continuity

### 4.1 Original development eras

The original detailed records survive under [archive/history](../plans/archive/history/ROADMAP.md), the live architecture documents and cumulative handoffs. Appendix B lists every one of the **143 archived Markdown records** using its current path.

| Era / phase family | Preserved design and outcome |
|---|---|
| Phases 0–3 | Typed Agent/tool loop, bounded context, journal/host seams, SQLite/JSONL durability, provider/account/credential separation and intent before effect |
| Phases 4–7 | Native Workspace, Git/PTY/browser surfaces and authenticated same-user attachment over the same execution owners |
| Phases 8–11 | Explicit device inference, private team gateway, source-aware ContextFlow, revocation and disclosure hardening |
| Phases 12–25 | Durable logical operations/attempts/retries; Domain/Workspace/Machine/Fleet identity; pinned QUIC/pairing; routes, exact remote scopes, federation and semantic synchronization |
| Phases 26–35 | Domain authority/failover, writer epochs, semantic Workspace handoff, stable User identity, encrypted SecretStore/auth, materialized context, paid-result preservation and trusted-local direct access |
| Phases 36–50 | Canonical CLI, onboarding, collaboration, bounded pipelines, routing, subagents, budgets, planner and review behavior |
| Phases 51–68 | Unified native/browser presentation and resource services; 64/65 indexing/LSP remain parked |
| R0–R14.5 / E1–E5 | Portable no_std+alloc kernel, provider/MCP integration, original Agent reuse, embedded/WASM/libc-free/C ABI work; no complete AgentC equivalence claim; E6 remains parked |
| AW-P6 8–10 | Four primitives; encrypted Input/Control custody; exact actor/source/provider/tool receipts; final Turn coherence; backup/restore quarantine; nonexecuting cold reconciliation; independent human/cross-clone authority requirements |

The accepted rebuilt-history checkpoint is `47ee8a03abecbb3aee84a49c0a590096d76ed1a7`. Acceptance preserves previously verified work; it does not close unchecked release/security/external gates.

The six model-facing Jobs verbs remain `jobs_list`, `jobs_get`, `jobs_read`, `jobs_send`, `jobs_ack` and `jobs_cancel`. An Agent is the continuing collaboration/security/history envelope; a Turn is an admitted user cycle. One provider invocation is not a Turn.

### 4.2 DL-150, unified Jobs and DL-200 R6

The relevant historical chain is retained in Appendix A. Its major transitions are:

1. DL-150 established exact tool/remote/source authority and replay boundaries.
2. November 9–14 unified continuing Agents and finite Jobs while preserving one executor and output/ACK owner.
3. November 15–17 converged shared tools, output/grep, first-principles toolset construction and bounded controls.
4. November 18–20 converged release/0.17 shared runtime and stop provenance while freezing physical mount/config-v13 behavior.
5. DL-200 R1–R5 resolved the Agent/Jobs/Events and extension/source model.
6. R6 sealed the specification and promoted implementation. Its six internal responsibility names—Owner, Fact, Operation, Projection, Cursor, Scope—do not imply six new managers.
7. Phase 0/0B delivered shared Process/Occupancy, replay/disclosure/provider/compact-replay work. Stronger physical containment and Windows-native qualification remained separate.
8. Phase 1 delivered canonical Agent identity/ACL/state, immutable history/disclosure, logical Sandbox and original staged Input/Queue custody.
9. Phase 2 delivered Events/handlers, source-first same-Store scans/delivery and causal EventInput.
10. Phase 3 added source/checkpoint/construction/Vault integration, protected history/disclosure and conservative replacement/retirement. It remains open.
11. The live harness plan supplies concrete portions of DL-200 Phases 4–6, especially shared APIs and native typed-root composition, without declaring the parent phases complete.

Historical first-parent ledgers are preserved in the [November 24 late handoff](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md), §8:

- Phase 1: `9784619` through `7f4724f`.
- Phase 2: `14b5387` through `e0c6bb3`.
- Initial Phase 3: `184ea6b` through `0bf9bf6`.

The November 25/26/27 cumulative handoffs preserve every later cut. The [November 27 late handoff](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md) records nine additional checkpoints in §8; its Appendix A contains the preceding November 27 handoff with 16 earlier checkpoints and the nested November 26/25/24 records. Read those exact ledgers for a previous implementation rather than guessing from current prose.

### 4.3 The final three bridge implementations

The old comprehensive pointer stopped at `38c4775`; `06d3d99` refreshed that handoff. The following three implementations connect that history to the live-harness design baseline.

| Commit | Implemented boundary | Historical validation |
|---|---|---|
| `d511720c446023a362a1a15613d5a1150a4f24ff` | Explicit same-native-type `SourceDriverCompatibility`; validate previous implementation/configuration and every retained binding/anchor/materialization/recovery artifact under original exclusive Store/maintenance/staged-CAS fences. GitSourceDriver checks exact executable configuration, schemas and real decoder semantics. No dependency-bearing removal, cross-type upgrade or new physical proof. | 146 selected tests passed, two ignored; strict affected all-target Clippy and durable/minimal checks |
| `bf6792a81ff747633162ed11b9b9999c32d820cf` | Source-free participant Actor admission intersects Session rights with exact Agent ACL `access_generation`; pin Input/Control/AuthoritySegment, recheck claim and model/tool intent. Correct pre-ack Tool projection so denied intent cannot appear as interrupted effect. Preserve paid/factual receipts after revocation. | 219 selected tests passed, two ignored; initial regression/layout issues corrected before final checks |
| `a47492f45813f1e85f85e706e7f33292f0c3e6f0` | Protected inherited whole-prefix/exact inclusive Turn-range context selection; original HistoryGrant/Derive, backing facts/digests, same private actor/Workspace, retained entire disclosure DAG and manual-only ceiling. No divergent tail, mixed selectors, expanded audience/provider/export permission. | 85 selected tests passed, one ignored; affected strict checks |

The full deltas remain in [CURRENT_HANDOFF](CURRENT_HANDOFF.md) below the new orientation and in the DL-200 TODO. These figures are historical records, not reruns from this documentation turn.

### 4.4 Current relationship to DL-200 phases

| Parent phase | State to carry forward |
|---|---|
| 0/0B | Substantial shared runtime convergence delivered/published; physical descendant containment and some platforms remain independently unqualified |
| 1 | Delivered original Agent/history/ACL/state foundation, plus subsequent corrections |
| 2 | Delivered Event/handler/source-first same-Store foundation, plus subsequent corrections |
| 3 | Substantial source/checkpoint/Vault/protection implementation; held gates below remain |
| 4 | Live harness delivers many Agent/control consumers; final complete Jobs high-water/cursor/projection, ancestor-fenced traversal, controls and compatibility acceptance remain open |
| 5 | Native atomic EventType/EventHandler/View/Hook/State/ContextProgram/LoopStrategy root exists; remaining declared families/ports, full activation/lifetime integration and whole phase acceptance remain open |
| 6 | ABI 3 contracts and dynamic Process Extension/TS SDK work remain open |
| 7 | Compatibility contraction, cleanup and grouped cross-repository/native qualification remain open |

Some root queue and old handoff text still names earlier phase states. Do not interpret that as a regression in delivered source or silently reconcile another owner's plan. Use the source/checkpoint crosswalk and coordinate the shared queue.

### 4.5 Initial protocol and storage design anchors

The original architecture is also directly recoverable through these existing
documents; none is replaced by the current live-harness synthesis:

| Subject | Exact retained records |
|---|---|
| Original database design | [DATABASE-ARCHITECTURE](DATABASE-ARCHITECTURE.md), [refinement V2.1](DATABASE-DESIGN-REFINEMENT-V2.1.md), [refinement V2.2](DATABASE-DESIGN-REFINEMENT-V2.2.md) |
| Local owner/attachment | [LOCAL-OWNER](LOCAL-OWNER.md), [LOCAL-PROTOCOL](LOCAL-PROTOCOL.md) |
| Team identity and protocol | [TEAM-IDENTITY](TEAM-IDENTITY.md), [TEAM-PROTOCOL](TEAM-PROTOCOL.md) |
| Device inference | [DEVICE-INFERENCE](DEVICE-INFERENCE.md), [DEVICE-PROTOCOL](DEVICE-PROTOCOL.md) |
| Fleet design | [FLEETS](FLEETS.md), [FLEET-ADAPTATION-MATRIX](FLEET-ADAPTATION-MATRIX.md) |
| Credential placement | [CREDENTIAL-PLACEMENT](CREDENTIAL-PLACEMENT.md) |
| Logical model retries/recovery | [LLM-RETRY-RECOVERY](LLM-RETRY-RECOVERY.md) |

There are no retained standalone documents for phases 0, 1, 3–10 or 29. Their
design is represented in [HANDOFF](HANDOFF.md), the
[October comprehensive synthesis](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md),
live architecture/protocols and accepted history. Phase 29's semantic Workspace
handoff story is retained in
[PHASE19-23-CONTINUATION-STATUS](../plans/archive/history/PHASE19-23-CONTINUATION-STATUS.md).
Do not invent missing phase files or imply one archive file per phase.

## 5. Implementation history and current delivery order

Appendix C is the complete ordered Git ledger from the initial design commit
`746101e` (on `a47492f`) through `2075a07`: **78 commits including the design
and documentation checkpoints**, not 78 distinct fully qualified features.
The November 30 volume's original 50-commit ledger is retained unchanged;
its §§15–19 and the live TODO contain later continuations. The current ledger
includes all subsequent work. Appendix E maps the live plan's chronological
headings and all open checklist lines; the full TODO retains the original
test/decision details. Do not collapse or delete historical records.

### 5.1 From first design to typed original owners (November 28–29)

- `746101e` establishes approved product design, public contracts, ten HP
  phases, README and graph-native narrative. Design baseline `a47492f` includes
  protected inherited history, preceding DL-200 source compatibility and
  source-free participant admission. No second runtime.
- `22bdf9d` through `e046cf4`: native host Agent state, staged Inputs, creation,
  close, direct submit/cancel; common control v2/typed stdio, exact original
  operation lookup, Turn result, access, keyed creation, MCP adapter, original
  Queue driver with joined shutdown, repeatable snapshots, close and staged
  Inputs. Public APIs project their original owners rather than an independent
  Service state store.
- `d08cdb3` through `bcb1dc1`: normalized immutable composition, private
  candidates, prepare/get/fork/diff, native adoption, exact Turn association,
  original pipeline/retry constraints and paid routing authority; binding CAS
  activation, driver wiring, atomic typed registry publication, coherent
  preparation. Freeze immutable closure and check live authority separately.
- `484c75c` through `c36009d`: exact native Hook registry, schema-2 ordered
  managed suffix (fixed host hooks first; schema-1 hash stable), ordered
  installation at safe between-Turn boundaries, routing/planner/reviewer/
  Summary/side/title admission and reserved custody, close refusal on retained
  Hook custody, checked native State owner declarations, selected auxiliary
  Prompt inheritance. Does not implement arbitrary live overlap or State values.
- `d0b1fd5` through `bfcb442`: typed native instruction programs, exact pending
  Context selection, durable original prompt projection ordering, native
  ordering/selection/discard, bounded exact prefixes, checked native Context
  activation and retention across authority segments.
- `8e8afc4` through `3486a5a`: native loop scheduling/parallelism, exact
  Toolset selection and same-account Route, per-invocation declaration evidence,
  scoped inspection for Prompt, instruction, Tool callback and ContextProgram,
  restrictive Prompt visibility. Inspection is not execution authority.

### 5.2 Original typed Jobs, work graph and timeline (November 30–December 1)

- `90c3ff9`, `9db1145`: exact finite read lifetime and native payload read
  through original finite owner, retaining namespace/grant/cancellation.
- `e434b0f`: typed Through-ACK and Finish; original delivery proof, all-target
  terminal/writer checks, factual post-ACK/partial physical cleanup and replay.
  No delivery credit for metadata observations.
- `60a2840`, `5abaf42`, `05ac5f3`, `9904772`: native typed Get/Cancel/Send/
  unified List through original runtime/Control/registered router, with exact
  owner and current authority and bounded conditional waits/input outcomes.
- `75a33c9`, `3037cd9`, `0708a9c`, `c8525f5`, `5d7b249`, `b375ea9`:
  preserve original Actor/Envelope evidence for peer Reads, typed metadata and
  admission-bound kind, Store fixed-cut publication pages, finite Subscribe
  with original Control/replay, registered-host child/tree traversal and
  router replacement fences. Foreign rows use canonical refs; caller-local
  flat refs stay compatible. Marker and cursor don't confer View/Read/Control.
- `f9afafd`: documentation checkpoint. `bb1006f`: exact committed Turn fact
  membership, fact identity and original attribution, including inheritance.
  `507e080`: final direct-child disclosure/writer proof. `8bcdcd9`: fixed-cut
  Store timeline order/pages. `45913c6`: native `list_agent_turns` and wire
  `jobs_list(scope="turns")` reuse owner prepare/finish and bounded renderer.
  Native/wire markers interoperate, metadata-only, no payload or ACK. Empty
  EOF/no-fit/rewound lookahead remain guarded. `26dbb00` records this scope.
- Canonical detailed source: [TURN_TIMELINE](../plans/live-programmable-harness-2026-11-28/TURN_TIMELINE.md)
  and TODO headings Signed List and typed finite Subscribe through Signed Jobs
  listing checkpoint. All direct children and tree variants (Agent, Turn,
  finite Job, foreign roots), actual byte-fit and disclosure decisions are
  recorded there; no new graph/Jobs/Event traversal owner.

### 5.3 Status corrections and original owner performance (December 1–2)

The following signed commits are not speculative optimizations; each fixes an
observed behavior or unnecessary history read. Exact test results and earlier
isolated commit-tree checks remain in the TODO.

| Commit | Completed boundary / decision |
|---|---|
| `941adaf` | Exact branch activity, idle reconciliation without hydrating sibling/history payload. Active-run marker remains distinct from idle. |
| `5e955d3` | Branch-local outstanding Input count and exact next-Turn waiting attribution; pending Auto follows allocator, accepted Auto retains claimed Turn. Sibling queue does not become caller count. |
| `906ab3b` | Transactional live numeric position seek for public compatibility; fixed-cut authenticated pager remains distinct. |
| `ca2ed9f` | Mixed foreign-root List through the original registered manager, including first omitted lookahead, returned prefix, EOF/retirement and final Store disclosure; no target grant. |
| `d8b2ab0` | Record signed status/paging fixes. |
| `6c92c4e` | Reserve bounded revision watchers only for real waits; immediate/stale-revision Get does not consume capacity. Recheck revision before sleeping, evict idle senders only. |
| `3226520` | Settled Turn Get while another Turn is active: exact committed membership/outcome-only lookup, no transcript hydration or new authority. |

Keep live numeric positions distinct from fixed-cut cursors; do not claim one
atomic snapshot across independent managers. No changes to Job payload Read,
ACK, delivery credit or grant semantics. Historical 367 adapter tests, Store
facts/reconciliation tests and journaled default/durable CLI tests are recorded
with their actual version and scope in the plan.

### 5.4 Authored invocation foundation (December 2)

| Commit | Actual implemented contract |
|---|---|
| `9052eeb` | Unify native invocation/causal-owner cancellation; each callback expires independently including parallel waves; original Jobs reuse; pin large Turn future once to avoid debug-stack overflow. |
| `468c3f0` | Portable explicit authored Read child admission in original TurnMachine, exact parent, existing budget and reserved provider suffix; shared SQLite/JSONL proposal/intent/receipt validation. Initial append remained fail-closed until persistence. |
| `42cda6b` | Versioned causal parent and exact source persist in original intent, receipt, settled Turn, recovery, archive/portable/replica; shared original receipt projector. |
| `2075a07` | Opt-in borrowed native singleton Read port through original Agent, machine, journal, exact registration and current grants, shared cancellation/deadline/call/output capacity; drain pending acknowledgements and settle factual child before parent. |
| Recovered unstaged | Authored label, full/inline terminal receipt display, headless origin v1, workspace activity, browser label + rebuilt embedded bundle, real persistent HTTP regression. See §§8–9. |

Each previous slice's revalidation and signed scope is in the live TODO,
including failures corrected along the way. The implementation constraints
and precise remaining work are detailed in §6, not inferred from commit names.

## 6. Current executable surfaces and precise authored contract

### 6.1 Existing shared foundations

- Host/Service/control v2, attached Rust and minimal MCP use original Agent,
  Input/Queue, Store and receipt operations. Working Agent lifecycle and exact
  observation are subsets, not all thirteen public facets. Capability discovery
  must be honest about implementation vs dependency readiness.
- Immutable candidate preparation/fork/diff, ordered Hooks, exact registered
  native Context/Instruction/Toolset/Strategy/Route and State declarations,
  original-driver activation CAS and restart restoration exist for supported
  native closures. Fixed host hooks retain their order; managed Hook suffix
  is exact schema-2 order. Schema-1 identity remains unchanged. No generic
  reload or cross-type migration promise; busy/in-doubt/custody blocks matter.
- Typed State declaration is owner/schema compatibility, **not** typed mutable
  state reads/writes/CAS, isolation, sharing/migration or experiment State.
- Native observation, Tool inspection and model declaration projection are
  distinct from actual invocation grants. Tools can be hidden from a provider
  without granting some other path execution. Current Toolset/Route/Context
  programs stay on their original admission/provenance.
- Jobs Get/Read/ACK/Finish/Cancel/Send/List/Subscribe and fixed-cut
  graph/timeline observation reuse finite owner and registered Service. The
  model-facing six verbs remain list/get/read/send/ack/cancel. Native Finish and
  Subscribe are typed original owner operations, not a seventh/eighth model
  tool. No global revision clock or second Job executor.

### 6.2 Cancellation and causal admission

A live `ToolContext` checks both invocation and bound causal-owner tokens.
Native Agent dispatch observes original causal cancellation; parallel Tool
callbacks expire on their own completion/drop, not wave settlement. Peer
observation/commit checks current authority and refuses expired callback.
Do not cancel an underlying producer merely because a Get/Read observer
expires. Preserve pre-effect Cancelled vs uncertain write/interrupt vs known
post-commit fact. Cancellation composition polls existing pinned futures by
reference, no extra task or token. One pinned allocation per Turn corrects
debug stack footprint; do not advertise zero allocations for the whole Turn.

Portable `AuthoredCall` and `TurnMachine::prepare_authored_tool` permit one
Read child under the exact executing singleton parent; no wave/recursion/
collision/unstarted parent. The admitted provider suffix already reserves
call capacity. Child uses the original intent acknowledgement, current grant,
effect, factual receipt transitions, distinct authored trace ordinal;
acknowledged receipt resumes the parent. Do not fake an Assistant proposal,
alter provider batch order or invent a second journal/sequence.

### 6.3 Durable causal identity

`ToolRecord.authored: Option<Box<AuthoredToolOrigin>>` contains same-Turn parent
ID and exact child `ToolSourceEvidence`; one optional pointer in ordinary
records, allocation only for origin-bearing records. Legacy serialized shape
and field order remain unchanged. An authored record uses required versioned
`authored_call_v1: { call, origin: { parent_call_id, source } }` instead of
legacy `call`. Older typed readers fail rather than discard origin. No new
table or schema migration for this feature.

Original `AuthoredToolIntent` requires an open source-bearing exact parent and
same-site singleton, one valid Read child, no claim route, no preexisting ID.
The shared core journal validator checks exact original Assistant proposal or
approved revision, source/effect/site, unique intent and exact receipt; authored
origin cannot be stripped/replaced. No new provider proposal or unrelated
journal work while an authored child remains open. Child receipt precedes
parent receipt. Both SQLite and JSONL reuse `project_run_receipts`.
Settled Turn records preserve parent membership, unique IDs, child and parent
order and factual output/interruption; no child provider Tool message.
JSONL explicit acknowledgement/recovery retains the failed original Turn
rather than replaying; SQLite owner restart retains both successful/uncertain
facts and missing-finish interruption. Authority remains original writer/
transaction and current grant, not serialized evidence.

### 6.4 Actual native port

`ToolBindingAuthority::authorize_authored_read(parent, target)` captures one
exact distinct native non-claim Read leaf for one exact native parent.
`AuthoredReadScope` uses weak owner/registration pins (no retention cycle);
selection isn't a grant. An explicitly opting Tool implements
`authored_read_scope` and `execute_with_read`; ordinary `execute` remains.
`NativeReadPort<'_>` is borrowed/non-clonable, minted only inside original
singleton dispatch. Scoped parent excluded from parallel wave. Current
parent/child registration, Actor Envelope and exact grants rechecked through
original context validation before entry/child effect/publication. One selected
leaf, one attempted child, no recursion, original journal mandatory, no active
Tool-stage hooks, no source-bound/claim-gated routes. Reuse parent deadline,
cancellation, original Turn call reservations and shared result budget.
Child receives the original bounded context and is executed through admitted
native Tool path; native result does not become provider dialogue.

Pending intent/receipt acknowledgement is kept by the borrowed port when the
child future is dropped. Parent callback authority expires before draining.
If cancelled/abandoned with acknowledged open child, record Interrupted
before parent; preserve a previously committed successful child even if its
acknowledgement or parent is cancelled. Ambiguous journal failure is fail-closed,
no duplicate append/replay. Test includes success, exhaustion, cancel during
child effect, cancel after intent commit before ACK and after receipt commit
before ACK. No default consumer registered. General `ctx.tools.call` for
arbitrary authored components is **not** complete.

### 6.5 Complete target facet inventory

All thirteen facets remain part of foundation contract completion. This is a
**target inventory**, not an advertisement that every method executes now.

| Facet | Declared operations |
|---|---|
| System | `system.describe` |
| Agents | `agents.list/get/create/edit/admission/access.list/access.set/send/close` |
| Inputs | `inputs.list/read/add/edit/delete/send` |
| Jobs | `jobs.list/get/read/send/ack/cancel` |
| Harnesses | `harnesses.list/get/fork/prepare/diff/binding/activate` |
| Extensions | `extensions.list/get/reload/withdraw` |
| Observation | `observations.read/watch` |
| Events | `events.read/subscribe/publish` |
| Context | `context.inspect/prepare/apply` |
| Environment | `sandboxes.list/get`, `checkpoints.get/create/restore` |
| Experiments | `experiments.compare/list/get/report/cancel` |
| Operations | `operations.get` |
| Inference | `inference.capabilities/resolve` |

Every declared family needs small compiled contracts, bounded encoded schemas
where applicable, original owner/authority/effect/budget/lifetime/state/provenance
mapping and explicit compatibility. Optional engines may remain absent;
capability discovery must distinguish unsupported implementations from supported
operations with unavailable dependencies. Do not add placeholder services.

The eleven component groups remain: instructions/context; strategies/actions;
routing/inference; tools/Hooks/resources; Events/observation; State/settings;
Views/semantic UI; evaluation; promotion; dynamic extension bridge; environment/
source access. Exact names and request semantics belong to
[API_AND_PROTOCOLS](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md)
and the HP-2E matrix in
[FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md).

The native and dynamic host-port contracts have deliberately different scopes.
Native role-scoped ExtensionContext may include Agent/Input operations, tools,
state, events, settings, models, process and UI under original cancellation,
deadline and causal budgets; Views receive the narrower read context. The initial
dynamic ABI 3 subset is only `ctx.tools/state/events/settings/models/process/ui`
under a host-minted invocation scope. Dynamic `ctx.agent/ctx.inputs` would need an
explicit supported versioned schema and authority contract; native ports do not
implicitly grant them. Agent/Input submission retains canonical Service/Input
ownership. These are target contracts, not additional implemented APIs.

Native registrations retain concrete Rust input/output types and need no serde
bound or wire schema. A codec and explicit schema version belong at an actual
encoded, storage or model boundary. Typed handles invoke their original owners;
metadata supports discovery without making native callers downcast descriptors
or serialize through `serde_json::Value`. Private erasure remains confined to the
actual heterogeneous dispatch boundary. The canonical detail is
[Typed contributor and host-port boundaries](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md#typed-contributor-and-host-port-boundaries).

### 6.6 Later designs that must not disappear from the handoff

- **HP-4:** ergonomic public clients, export profiles, authentication, Tasks and
  additional qualified transports use established operations. No implicit
  listener or migration of all old surfaces.
- **HP-5:** richer Context/strategy/routing/controller behavior retains source
  evidence, original paid-model admission, bounded work and original receipts.
- **HP-6:** explicitly selected Process Extension ABI 3, ABI-2 compatibility,
  bounded full-duplex callbacks, host-minted scopes, cancellation/deadlines,
  forbidden re-entry, poison/drain/recovery and TS/JS authoring. Target limits
  include one top-level callback, eight cross-extension levels, 256 nested calls
  per root/deadline, 256 KiB frames and 128 KiB manifests. These are planned
  contracts, not a claim that ABI 3 executes. Native-only Provider/ProviderHook/
  ProcessHook/Compactor/SourceDriver/SandboxDriver/VaultProvider/TrustPolicy stay
  excluded from the generic dynamic subset.
- **HP-7:** ordinary Agents/Jobs/pipelines compare exact baseline/candidate/cases;
  isolate mutable trial state, keep every case in denominators, score independently,
  preserve unknown usage as unknown and paid results even if reporting fails.
- **HP-8:** an ordinary bounded controller with allowed edits, total budget and
  stopping rules; candidate, evaluator and promoter have separate authority.
  Expensive eligibility work stays outside commit; current policy/evidence/
  authority/binding checks guard original activation. Rollback selects compatible
  future behavior and does not undo effects or data migration.
- **HP-9:** original Provider owns execution; optional exact/alias-only target
  provenance, cancellation/usage/unknown outcomes remain honest. AW/inference
  changes are staged independently, with no implicit distributed transaction,
  fallback or zero-billing promise.
- **HP-10:** incremental migration and public examples qualify the selected
  shipping subset. Remove duplicate paths only after real consumers use the
  original owners; publication is separately authorized.

## 7. Versions, storage and compatibility

| Boundary | Actual current behavior |
|---|---|
| Product | 0.15.0 |
| SQLite schema | 71 (actual LATEST_SCHEMA_VERSION); older AGENTS paragraph is historical guidance, not an instruction to downgrade |
| Harness definition | Schema 2 ordered Hooks; old schema-1 identity remains stable |
| Control wire | v2 typed shared control; legacy compatibility preserved |
| Ordinary Tool record | Exact prior shape; no origin allocation |
| Authored Tool record | Explicit authored_call_v1; missing legacy call makes unsupported old readers fail |
| JSONL | Conditional format 3 for authored evidence (append-only upgrade/fork); declaration-only format 2 and legacy retained |
| Portable AW | Conditional 3 for authored evidence, older ordinary formats retained |
| Native session archive | Conditional 6 for authored evidence, declaration-only 5 retained |
| Signed workspace replica | Conditional 7 for authored evidence, declaration-only 6 retained; exact signature transcript and downgrade refusal |
| Pi export | Refuses authored history rather than lose causal identity |
| Headless | Existing frame v1; additive authored_origin_v1 only on authored start/finish |
| Embedded FFI | Reserved additive authored trace event codes, no v1 authored producer |
| Process Extensions | ABI 2 remains existing contract; ABI 3 is planned, not implemented |

No source or wire API stability promise beyond documented version contract.
No implicit provider/authority fallback. Preserve exact old history and reject
unsupported new shapes; the fact an old binary can open schema 71 does not mean
it can read authored records. SQLite non-Tool append has the bounded authored
existence query, unbenchmarked. Ordinary dispatch gains a scope getter/optional
batch pointer; do not claim measured zero-cost or throughput gains.

## 8. Stuck-session recovery: authored observation/display

### 8.1 Actual entry and corrections

User supplied the previous session's progress summary. We checked actual
HEAD/parent/SSH signature, exact owned diff, and job custody. The native
Read slice was already signed; previous display/wire slice was twelve
tracked files. No retained prior test job/output available. We did not rerun
the mutation or re-create the native port. Rebuilt browser assets and
executed the actual tests. One first command filtered the HTTP test on the
binary (zero tests); corrected to library. Found additional separate inline
terminal live/settled reader and reused the original factual renderer.

### 8.2 Supported projection path

| Owner | Implementation |
|---|---|
| `web/model.js` | `toolRecordLabel`: explicit child/parent label, exact identifier validation, reject malformed or dual ordinary/authored shape, no arguments/output |
| `web/app.js`, `web/src/main.jsx`, `web/workspace.js`, `web/workspace-sidebars.js` | Share label in legacy browser, SolidJS, logs and sidebar; render actual bounded owner snapshots |
| `web/dist/app.js` | Rebuilt tracked embedded Vite output; other dist files unchanged |
| `src/headless.rs` | One event projection helper; ordinary v1 unchanged, authored_origin_v1 on start and finish; no arguments; bounded UTF-8-safe result |
| `src/presentation.rs` | Shared Cow label: borrow ordinary name, format authored parent; original title sanitization |
| `src/tui/agent_chrome.rs`, `src/tui/inline.rs` | Factual Tool receipt rendering independent of provider trace; shared append helper for settled authored children, live labels/collapsed output retained; no fake provider result |
| `src/workspace/owner.rs` | Activity/status labels identify authored child and parent |
| `src/web.rs` | Real original SQLite-bound HTTP fixture: exact native parent/leaf registration, live running child with parent/source, settled receipt equality, original parent-only provider result |
| `tests/web_model.test.mjs` | Ordinary/authored/invalid labels; privacy of label |

No separate DTO, event stream or execution ledger for the typed snapshot.
Existing owner pairing, scoped observation, authority and disclosure remain.
The persistent HTTP test is in-process actual Router request/response and real
Store/Agent execution, not a live external browser automation run.

### 8.3 Remaining reader and host limits

The distinct redacted Jobs history projection
`src/agent_jobs.rs::tool_call_records` still emits flat call ID/name/status/
provenance and intentionally redacts arguments. It is not the typed HTTP
snapshot or headless event contract. Before broader authored exposure, decide
and test its permitted causal metadata under the **original** Read/Turn
disclosure contract. Do not expose arbitrary source or arguments as a side
effect of a display change. Native port currently only trusted native
non-claim Read leaf; still no default host consumer, generic Hook/Context
invocation, recursive execution, broader effects or source-bound routes.

## 9. Actual validation and limits

Recovery executed on L5, installed Rust/Cargo 1.95.0, locked/offline:

| Command / test | Result |
|---|---|
| `node --test tests/web_model.test.mjs` | 40 passed |
| `cd web && npm run build` | Vite 8.3.2 build passed, tracked app bundle refreshed |
| `cargo test --locked --offline -p aw-cli --lib persistent_browser_preserves_authored_tool_origin_live_and_settled -- --nocapture` | 1 passed; actual persistent HTTP/SQLite/Agent fixture |
| `cargo test --locked --offline -p aw-cli --bin aw tui::agent_chrome::tests::` | 8 passed |
| `cargo test --locked --offline -p aw-cli --bin aw tui::inline::tests::` | 18 passed |
| `cargo test --locked --offline -p aw-cli --lib headless::tests::` | 4 passed |
| `cargo test --locked --offline -p aw-cli --lib web::tests:: -- --skip web::tests::embedded_browser_shell_is_solid_abird_and_workspace_first` | 102 passed, 1 ignored (explicit publication measurement); authored fixture included |
| `cargo check --locked --offline -p aw-cli --no-default-features --features minimal` | Passed, two pre-existing dead-code warnings |
| `cargo clippy --locked --offline -p aw-cli --lib --bin aw --no-deps -- -D warnings -A clippy::large_enum_variant` | Passed with documented existing DriverCommand size exception |
| Scoped Rust formatting, whitespace | Passed |
| HEAD signature/parent, exact owned index | Verified |

Counts overlap: standalone HTTP/headless/TUI focused tests are included in
their broader suites. Do not sum them as independent tests. Initial binary
filter ran zero tests (not a pass). Initial web suite 95 pass/8 fail/1 ignored;
seven fixtures explicitly require AW_GIT and passed after setting
`AW_GIT="$(command -v git)"` alongside installed AW_BASH. One existing
shell/layout assertion expects `--sidebar-width: 286px`; actual source and
committed HEAD CSS both use 292px. Neither CSS nor that unrelated assertion
was changed. It remains open, excluded from the rerun; do not call the whole
web suite green. Vite reports existing npm store-dir config and large chunk
warnings. Minimal warnings: configured_agent_options and local_provider_account.

Historical selected checks (see exact TODO checkpoint for commands/evidence):
- Signed causal expiry slice: core 179/1 ignored, adapter 367, CLI Jobs 14,
  minimal build and strict affected libraries. Corrected pre-effect ACK/Finish
  cancellation flattening, AW_BASH fixture and debug-stack overflow.
- Signed authored admission slice: kernel 35, core 197/1 ignored, SQLite
  27, JSONL 6, embedded/FFI 10, CLI Jobs 14, alloc-only/minimal and strict
  affected libraries. This was pre-persistence; append intentionally denied.
- Signed durable origin slice: core 195/1 ignored, SQLite 28, JSONL 7,
  archive 1, replica 2, portable 5, CLI Jobs 14, minimal/host/CLI test-target
  check and strict libraries. Real owner reopen and downgrade tests.
- Signed native port slice: core 197/1 ignored, SQLite native integration
  five scenarios, strict core all-features Clippy, minimal check. Interrupted
  turn recorded native regression/Clippy revalidation before commit. Recovery
  verified signature and re-exercised the live native path in HTTP.
Earlier comprehensive volume and chronological TODO retain the earlier native
Service, SDK/MCP, Hook/Context/Jobs/Turn tests and their scope.

No full workspace/native release, Rust 1.98.1 pinned-toolchain, cross-platform,
stress/concurrent-writer, performance benchmark, actual external provider or
release qualification was done by this recovery. Do not transfer prior
focused results to a changed source tree without relevant rerun.

## 10. Next executable work

1. On next turn **revalidate exact owned checkpoint**. Read the current TODO,
   this document and actual source; check HEAD/signature and Appendix D
   scope. Re-run small relevant regressions (real HTTP authored path,
   headless/inline if changed). Do not re-run the whole history. If explicitly
   authorized to commit, commit only the owned implementation and four docs,
   signed, on exact expected parent. No push inferred. If a concurrent owner
   changed a scoped file, reconcile before staging; never overwrite it.
2. **Remaining authorized reader and opt-in host integration.** Review
   `AgentJobs::tool_call_records` and relevant control projections under
   existing Tool history disclosure. Preserve child identity/causal relationship
   without broadening payload, source, actor or provider disclosure. Reuse a
   shared projection only where semantics really match. Qualify one meaningful
   opt-in native consumer via the original host/service and public contract,
   maintaining exact registration, current authorization, journal-first
   effects and no provider child proposal. No default consumer until its
   host/reader/authority behavior is clear. Browser persistent fixture already
   proves one authorized consumer, not all transports.
3. **General role-scoped invocation.** Move from single native Read leaf toward
   the declared typed host ports; choose the smallest useful boundary. Original
   TurnMachine/TurnJournal remain authority, not a second execution loop.
   If adding active Tool-stage Hook support, specify exact authored provenance,
   ordering and bounded re-entry; no optional Hook may bypass required
   authority/journaling. Preserve current callback and both cancellation
   sources, causal deadline/budgets, parent settlement ordering. Wider effects
   require explicit current authority, uncertainty and source/effect custody.
4. **Complete HP-1–3:** all declared facets/roles, reusable typed State values,
   access/CAS/scope/compatibility/migration; independent auxiliary selection;
   live old/new admitted revision coexistence, continuation custody, retirement
   and exact restart/refusal; original public embedded, attached and MCP
   integrated common path, truthful capability/version/absence behavior.
   Use V1/V2/V7 and public native composition portion of V3 for M1. Do not let
   optional dynamic/evaluation/inference engines invent the common contract.
5. Then HP-4/5/6/7/9 independently, HP-8 after HP-7, HP-10 incrementally.
   Existing DL-200 external/physical/source gates remain independently open.

Keep each implementation turn ~30 minutes, with a real useful checkpoint.
No requirement to resolve every broad gate in the next turn; no need for a
separate test/evidence subsystem. Do not prematurely expand source-bound
authored operations, recursive invocation, mutation effects, or dynamic ABI 3.

## 11. Source map

All paths below are relative to AW. This map identifies owners; it is not an
instruction to edit every file.

| Concern | Primary source/tests |
|---|---|
| Shared method enum and wire envelope | `crates/aw-control/src/wire.rs` |
| Normalized definition/order/diff | `crates/aw-control/src/wire/harness.rs` |
| Candidate/activation contracts and schemas | `crates/aw-control/src/wire/candidates.rs`; `crates/aw-control/src/wire/schema.rs` |
| Canonical execution references | `crates/aw-control/src/execution_ref.rs` |
| Native Service and shared dispatch | `crates/aw-host/src/service.rs`; `crates/aw-host/src/service/control.rs` |
| Lifecycle, Inputs and execution | `crates/aw-host/src/service/lifecycle.rs`; `crates/aw-host/src/service/inputs.rs`; `crates/aw-host/src/service/execution.rs` |
| Receipts and repeatable observations | `crates/aw-host/src/service/operations.rs`; `crates/aw-host/src/service/observations.rs` |
| Native snapshot/preparation/selection | `crates/aw-host/src/harness.rs` |
| Original bind/activate/restore/CAS compatibility | `crates/aw-host/src/service/harnesses.rs` |
| Original Agent/admission/selected roots | `crates/aw-agent-core/src/agent.rs`; `crates/aw-agent-core/src/harness.rs` |
| Atomic typed definitions | `crates/aw-agent-core/src/extension_registry.rs` |
| Exact Hooks and dispatch | `crates/aw-agent-core/src/hook_registry.rs`; `crates/aw-agent-core/src/extension.rs`; `crates/aw-agent-core/src/hooks.rs` |
| Instruction/Context authoring | `crates/aw-agent-core/src/instructions.rs`; `crates/aw-agent-core/src/context_program.rs`; `crates/aw-agent-core/src/context_registry.rs` |
| Loop Strategy and State handles | `crates/aw-agent-core/src/loop_strategy_registry.rs`; `crates/aw-agent-core/src/state_registry.rs` |
| Original Tools, invocation scope and commit gates | `crates/aw-agent-core/src/tool.rs` |
| Provider/Route owner | `crates/aw-agent-core/src/provider.rs`; original Agent/host preparation |
| Durable harness candidates and bindings | `crates/aw-store/src/harness.rs`; `crates/aw-store/src/harness_binding.rs` |
| Original host-operation receipts | `crates/aw-store/src/host_operation/harness.rs`; `crates/aw-store/src/host_operation/harness_activation.rs` |
| Context/Tool evidence and formats | Original Store/journal owners; `crates/aw-store/src/archive.rs`; `crates/aw-store/src/workspace_replica.rs`; `crates/aw-store-jsonl/` |
| Store schema/migrations | `crates/aw-store/src/lib.rs`; `crates/aw-store/migrations/` |
| Original adopted Agent driver | `src/agent_lifecycle/driver.rs`; `src/agent_lifecycle/driver_tests.rs` |
| CLI/stdio integration | `src/main_full.rs`; `tests/host_control.rs` |
| Attached Rust client | `crates/aw-client/src/control.rs`; `crates/aw-client/tests/control.rs` |
| MCP adapter | `crates/aw-mcp/src/server.rs`; `crates/aw-mcp/src/server/tests.rs`; `crates/aw-mcp/src/server/bounds_tests.rs`; `crates/aw-mcp/src/server/framing.rs` |
| Native harness scenarios | `crates/aw-host/tests/harness.rs`; `crates/aw-host/tests/harness_admission.rs`; `crates/aw-agent-core/tests/sdk.rs` |
| Original finite Job host/runtime | `crates/aw-tools-adapter/src/job_host.rs`; `crates/aw-tools-adapter/src/job_runtime.rs` |
| Typed finite read / Through-ACK | `crates/aw-tools-adapter/src/finite_job_read.rs`; `crates/aw-tools-adapter/src/finite_job_ack.rs` |
| Wire Jobs and focused regressions | `crates/aw-tools-adapter/src/jobs_tools.rs`; `crates/aw-tools-adapter/src/job_tools.rs` |
| Real native consumers | `crates/aw-tools-adapter/tests/finite_job_read.rs`; `crates/aw-tools-adapter/tests/finite_job_ack.rs` |
| Original output/proof/ACK/Finish | `crates/aw-tools/src/filesystem/job_manager.rs` |
| Feature/toolchain boundaries | `Cargo.toml`, `Cargo.lock`, affected crate manifests, `rust-toolchain.toml` |

For older source/environment/runtime phases, use the source maps in the linked
DL-200 handoffs and normative plan. Search within the specific allowed owner
directories; do not scan the reserved UX subtree.

| Additional current concern | Source / tests |
|---|---|
| Portable authored sequencing | `crates/aw-agent-kernel/src/turn.rs` |
| Cancellation and native dispatch | `crates/aw-agent-core/src/cancellation.rs`, `agent.rs`, `tool.rs` |
| Borrowed native authored Read | `crates/aw-agent-core/src/agent/authored_read.rs`, `tool.rs`, `lib.rs` |
| Shared journal validation/receipt projection and Turn | `crates/aw-agent-core/src/journal.rs`, `conversation.rs` |
| SQLite original journal and history | `crates/aw-store/src/journal.rs`, `history_owner/`, `turn_observation.rs`, `actor_queue.rs`, `job_exposure.rs`, `job_exposure/mixed_roots.rs` |
| JSONL owner and recovery | `crates/aw-store-jsonl/src/lib.rs` |
| Versioned archive/replica/portable | `crates/aw-store/src/archive.rs`, `workspace_replica.rs`, `crates/aw-session-format/src/lib.rs` |
| Original native authored integration | `crates/aw-store/tests/store.rs` (native_authored_read and recovery); `tests/resources.rs` (replica) |
| Existing Jobs redacted history view | `src/agent_jobs.rs` (tool_call_records); `tests/jobs_list.rs` |
| Browser owner + persistent fixture | `src/web.rs`; typed snapshot existing path |
| Browser labels and tracked bundle | `web/model.js`, `web/app.js`, `web/workspace.js`, `web/workspace-sidebars.js`, `web/src/main.jsx`, `web/dist/app.js`, `tests/web_model.test.mjs` |
| Headless and terminal views | `src/headless.rs`, `src/presentation.rs`, `src/tui/agent_chrome.rs`, `src/tui/inline.rs`, `src/workspace/owner.rs` |

## 12. Open work and acceptance

### 12.1 Foundation state

HP-1–3 are advanced, **not closed**. The outstanding work includes complete
public request/result/schema/capability inventory and common CallContext
semantics; generic role-scoped invocation and complete callback/resource/
causal limits; typed mutable State, sharing/compatibility/migration; independent
auxiliary selection, old/new admitted closure coexistence, continuation custody,
retirement and exact restart; complete public embedded/attached/MCP common
path and honest optional-engine absence. The new native Read port addresses a
small supported subset, not the whole host-port family. Read HP-2E and HP-3B–E
in FOUNDATIONS and the canonical API_AND_PROTOCOLS matrix.

### 12.2 Later components and independent validation

- HP-4: public client ergonomics/profiles, supported transports/auth/Tasks,
  compatibility and examples. No default listener.
- HP-5: useful context/strategy/controller and routing recipes, bounded work/
  review/delegation; shared original provenance and paid-model admission.
- HP-6: actual Process Extension ABI 3 + ABI 2 compatibility, bounded
  bidirectional scopes, poison/drain/reload/recovery, TS/JS SDK and real Process.
- HP-7: exact comparable cases/trials, isolated State, evaluator/scoring/report
  operations, bounded projections and honest incomplete usage/coverage.
- HP-8: bounded improvement controller, explicit edit space/budget/stops,
  independent evaluator/promotion checks and fresh CAS; future rollback only.
- HP-9: optional richer Provider/ZeroGravity capability/exact revision/
  continuation support, honest target/usage/uncertainty, no implicit fallback.
- HP-10: actual subset migration, compatibility, examples/qualification,
  duplicate removal only after original owners are used.

V1 Shared operations; V2 live revision lifecycle; V3 public composition and
State; V4 extension callbacks/poison/reload; V5 evaluation/promotion; V6
inference; V7 product/efficiency. M1 = V1/V2/V7 plus native composition portion
of V3, not all optional engine tests. All broad checkbox gates stay open
unless their stated integration has been executed. Appendix E preserves
every current unchecked line of the live TODO. The DL-200 parent TODO is
separately owned; inspect its own exact open checklist and do not mark it
closed. Retain the external/source gates below.

### 12.3 Independent historical gates

These remain separate from typed Jobs and native harness replacement:

- Reviewed physical Process containment and actual ClosedDescendants proof.
  Earlier L5 had no effective capabilities, NoNewPrivs and read-only cgroup;
  do not repeat failed privilege probes without new evidence.
- Never-managed ambient first-source transition. Held/idle Agents and logical
  revocation do not establish retirement of old native/Process/Job handles or
  physical descendants.
- Cross-type/changed-code SourceDriver upgrade, unresolved/hazard attribution,
  startup semantic upgrade proof and dependency-bearing removal.
- Broader source-bearing/shared/participant paths, legacy web/direct-append
  authority and independent provider disclosure.
- General multi-source Process policy, arbitrary Vault env/file/path/mount
  projection, interactive brokers and wider provider metadata.
- Unsupported linked layouts, ambiguous unmarked/no-start recovery, non-exact
  cleanup and general physical retention administration.
- Cross-Domain/cross-Project empty-baseline restore and broader capture/restore/
  share authority.
- Broader protected resource/View metadata and model/durable admission.
- Manifest-preserving provider release, cross-Workspace transfer, explicit
  declassification and export/replication. Protected export remains refused
  without actual release authority.
- Restored-State activation beyond qualified nonexecuting inspection/reconciliation.
- Final full Jobs acceptance, dynamic Process Extensions/TS SDK and grouped
  cross-repository/native delivery qualification.
- Parked indexing/LSP phases 64/65 and embedded E6.

## 13. Historical incident recovery and preservation

- Ordered Hook schema-2 replacement recovery, failed empty suffix/accessor
  warnings, revision pin and exact original driver work are historical resolved
  subsets. Read November 29/30 volumes before reopening them. Don't recreate
  obsolete plan TODO status from an early paragraph.
- Native finite reads/ACK/Finish and mixed-page fixes preserve actual original
  owner/grant/namespace/replay; earlier test fixture corrections remain in
  their original TODO checkpoints.
- December 2 authored implementation exposed causal cancellation flattening,
  independent parallel callback expiry and debug stack footprint; fix uses
  existing tokens, one pinned Turn future, no production stack-size workaround.
- Durable origin adds explicit version gates and shared original receipt
  projection; do not replace them with an optional old-reader-ignored origin
  field or fake provider ToolCall.
- Native borrowed port keeps pending journal acknowledgement and expires
  callback before draining; known child receipt not overwritten by parent
  cancellation. Do not detach future or replay an unknown effect.
- December 3 display recovery: prior job unavailable, correct library-vs-binary
  test target, supply AW_GIT and AW_BASH, preserve unrelated committed sidebar
  mismatch, add inline renderer reuse. Record actual excluded test. Do not
  alter UX source/plan to get an unrelated green check.
- Git, source and executed results outrank dated handoff counts. Use exact
  local ref, do not infer remote freshness. Commit only owned scope and
  signature with expected parent. Avoid unscoped staging/reset or inspecting
  protected UX. No push.
- Historical docs are retained as provenance, not deleted or rewritten.
  All 143 archived original-plan Markdown records exist (checked now); their
  original relocation and missing pre-rewrite evidence caveats are preserved
  in Appendices A/B and the November 30 volume. The off-repo pre-rewrite bundle
  locator was not recovered; no claim of verbatim conversations or missing
  standalone phase files. Source/Git object locators give the surviving
  original record. Do not reconstruct unavailable material by invention.

## 14. Handoff consolidation

This turn updates the owned live TODO and replaces only the introductory
current-state pointer in CURRENT_HANDOFF. Its long prior historical body
remains unchanged. The new full handoff and starting prompt are under
`.agents/docs/`; no original plan/specification/history record was deleted or
rewritten. The initial eight design documents plus the later TURN_TIMELINE
contract and all retained TODO history remain canonical. Earlier comprehensive
handoffs are the detailed historical volumes, and their active-state
instructions are superseded by §0/§10 here.

Document completeness is a navigable record, not a duplicate multi-megabyte
evidence dump: the exact retained historical maps, complete Git ledger and
open/checkpoint concordance are included; the underlying original specs and
tests remain at their exact paths. Prior historical hashes/results retain their
original scope. Appendix D identifies the actual uncommitted implementation
bytes for recovery, not a promise of unchanged state after this handoff.

The following historical Appendices A–B are reproduced from the November 30
comprehensive volume (same repository-relative link context). Its references
to earlier section numbers, checkpoint counts, or dated "current" state belong
to that historical volume. All 143 archived paths were checked against the
actual retained set during this recovery; full earlier volumes remain intact.

## Appendix A. Historical reading map

### A.1 Original architecture and early plans

| Material | Exact retained record |
|---|---|
| Original broad handoff | [HANDOFF.md](HANDOFF.md), with relocation rule below |
| October comprehensive synthesis | [AW-COMPREHENSIVE-HANDOFF-2026-10-19.md](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md) |
| Runtime algebra | [RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md](RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md) |
| Hooks/trust/policy | [RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md](RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md) |
| Four-primitives master plan | [AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md](../plans/archive/history/AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md) |
| Accepted rebuilt-history record | [accepted-history/TODO.md](../plans/archive/history/accepted-history/TODO.md) |
| Live domain/architecture | [ARCHITECTURE](ARCHITECTURE.md), [DOMAIN-MODEL](DOMAIN-MODEL.md), [STATE](STATE.md), [SOURCES](SOURCES.md) |
| Context/provenance | [CONTEXT-FLOW](CONTEXT-FLOW.md), [CONTEXT-FLOW-IMPLEMENTATION](CONTEXT-FLOW-IMPLEMENTATION.md) |
| Surface/SDK/CLI | [SDK](SDK.md), [CLI](CLI.md), [SURFACES](SURFACES.md), [TOOLS](TOOLS.md), [UI-EXTENSIONS](UI-EXTENSIONS.md) |

### A.2 Tool/runtime convergence before DL-200

| Era | Records |
|---|---|
| DL-150/shared tools | [dotlink-tool-port README](../plans/dotlink-tool-port/README.md), its dated design and continuation records and [DL150 live reference](../plans/dotlink-tool-port/reference/DL150-LIVE-CA89F959-README.md) |
| November 10 operations | [operations/Agents/Jobs/transcript](../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/README.md), [job control/wake](../plans/ai-native-job-control-wake-2026-11-10/README.md) |
| November 11–14 unified runtime | [unified Jobs/Agent plan](../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/README.md), [November 14 final handoff](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md) |
| November 15 tools/output | [November 15 comprehensive](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [output/grep plan](../plans/ai-native-tool-output-grep-2026-11-15/README.md), [toolset builder](../plans/ai-native-toolset-builder-2026-11-15/README.md) |
| November 17 tools convergence | [November 17 comprehensive](AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md) |
| November 18–19 release/0.17 | [November 18 comprehensive](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-18.md), [November 19 comprehensive](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md) |
| Shared runtime/stop plans | [017 shared convergence](../plans/017-shared-runtime-convergence-2026-11-18/README.md), [017 stop provenance](../plans/017-stop-provenance-2026-11-18/README.md), [pre-017 convergence](../plans/pre-017-shared-convergence-2026-11-18/README.md) |
| November 20 convergence | [AW/dotlink comprehensive](AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md) |

Historical UX-related archives are provenance; the separately owned live `.agents/plans/ux/**` subtree remains excluded.

### A.3 Complete DL-200 comprehensive chain

- [November 20 DL-200](AW-DL200-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md)
- [R1–R5 resolved design checklist](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md)
- [November 21 R6](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-21.md)
- [November 22 R6](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md)
- [November 23 Phase 1](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md)
- [November 24 Phase 3](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md)
- [November 24 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md)
- [November 25](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md)
- [November 25 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25-LATE.md)
- [November 26](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md)
- [November 27](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27.md)
- [November 27 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md)
- Three bridge implementations in §4.3, then all 50 live-harness checkpoints in §5.

### A.4 Relocated historical files and completeness limits

`HANDOFF.md` has 146 obsolete local links. This audit resolved the historical content rather than assuming it was gone:

- **143 Markdown records** moved from former flat `.agents/plans/<name>.md` locations to `.agents/plans/archive/history/<name>.md` at `db9afda`. All are present and indexed in Appendix B.
- `TODO-SPEC.md` and `START_HERE.md` were superseded by consolidated instructions/plan layout at `874bf0099d00e29ab743fcdcea52d8481ed85cdd`. Their exact prior objects remain reachable in that commit's parent.
- `crates/aw-tools/src/process.rs` was replaced during shared tool-runtime convergence at `75f6f00c663e2e73ae5ed2228ae83e99b8af0cea`; its exact prior object remains reachable in that commit's parent.
- The archived `DOCUMENT-INDEX.md` itself retains stale relative links. Use this handoff's exact current paths.
- Historical instructions remain historical; current AGENTS/plan/source rules govern work.
- Records mention an off-repository pre-rewrite bundle, but no concrete locator was found in the inspected repository. This handoff does not claim that arbitrary pre-rewrite commit hashes, removed evidence trees or verbatim conversations were recovered.

The retained archive, cumulative handoffs, current plan and actual Git objects provide the documented continuity. No existing historical file was deleted or rewritten for this handoff.

### A.5 Exact superseded-file objects and early completeness

The retained history audit confirms these original objects exist:

```text
874bf0099d00e29ab743fcdcea52d8481ed85cdd^:.agents/plans/TODO-SPEC.md
874bf0099d00e29ab743fcdcea52d8481ed85cdd^:.agents/plans/START_HERE.md
75f6f00c663e2e73ae5ed2228ae83e99b8af0cea^:crates/aw-tools/src/process.rs
```

These are Git object locators, not live files to recreate. The 143 relocated plan
records account for the other old HANDOFF references. Standalone phases 0, 1, 3–10
and 29 files were not retained; §4.5 gives their surviving design context.

The November 29 complete handoff itself remains retained at
[its original path](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md).
Its dated recovery/body, 30-test record, exact old scope, schema/accessor issues
and later continuation narrative remain historical evidence. This current
document supersedes old active-state instructions, not their original history.

## Appendix B. All 143 retained original-plan records

The following list is retained and revalidated against the actual `.agents/plans/archive/history/` files at this checkpoint. It covers 60 numbered-phase records, 47 AW-P6 runtime/recovery records, 24 portable/parity/CLI records, seven post-phase reviews and five other historical records. It is a navigation index, not a new acceptance ledger.


### Numbered phases (60)

- [PHASE-2-VALIDATION.md](../plans/archive/history/PHASE-2-VALIDATION.md)
- [PHASE11-HARDENING.md](../plans/archive/history/PHASE11-HARDENING.md)
- [PHASE12-DURABLE-SESSIONS.md](../plans/archive/history/PHASE12-DURABLE-SESSIONS.md)
- [PHASE13-DOMAINS-WORKSPACES.md](../plans/archive/history/PHASE13-DOMAINS-WORKSPACES.md)
- [PHASE14-AWNODE-QUIC-PAIRING.md](../plans/archive/history/PHASE14-AWNODE-QUIC-PAIRING.md)
- [PHASE15-DIRECT-REACHABILITY.md](../plans/archive/history/PHASE15-DIRECT-REACHABILITY.md)
- [PHASE16-ROUTE-FALLBACKS.md](../plans/archive/history/PHASE16-ROUTE-FALLBACKS.md)
- [PHASE17-MACHINELINK.md](../plans/archive/history/PHASE17-MACHINELINK.md)
- [PHASE18-REMOTE-READ-SERVICES.md](../plans/archive/history/PHASE18-REMOTE-READ-SERVICES.md)
- [PHASE19-23-CONTINUATION-STATUS.md](../plans/archive/history/PHASE19-23-CONTINUATION-STATUS.md)
- [PHASE19-PEER-REMOTE-SESSIONS.md](../plans/archive/history/PHASE19-PEER-REMOTE-SESSIONS.md)
- [PHASE20-FLEET-FANOUT.md](../plans/archive/history/PHASE20-FLEET-FANOUT.md)
- [PHASE21-RELAY-SERVICE.md](../plans/archive/history/PHASE21-RELAY-SERVICE.md)
- [PHASE22-FEDERATION-LEASES.md](../plans/archive/history/PHASE22-FEDERATION-LEASES.md)
- [PHASE23-SEMANTIC-SYNC.md](../plans/archive/history/PHASE23-SEMANTIC-SYNC.md)
- [PHASE24-REMOTE-ORCHESTRATION.md](../plans/archive/history/PHASE24-REMOTE-ORCHESTRATION.md)
- [PHASE25-SEMANTIC-MATERIALIZATION.md](../plans/archive/history/PHASE25-SEMANTIC-MATERIALIZATION.md)
- [PHASE26-DOMAIN-AUTHORITY-HA.md](../plans/archive/history/PHASE26-DOMAIN-AUTHORITY-HA.md)
- [PHASE27-AUTHORITY-FAILOVER-COORDINATION.md](../plans/archive/history/PHASE27-AUTHORITY-FAILOVER-COORDINATION.md)
- [PHASE28-WORKSPACE-WRITER-EPOCHS.md](../plans/archive/history/PHASE28-WORKSPACE-WRITER-EPOCHS.md)
- [PHASE30-FRESH-REVIEW.md](../plans/archive/history/PHASE30-FRESH-REVIEW.md)
- [PHASE30-IDENTITY-CONTINUITY.md](../plans/archive/history/PHASE30-IDENTITY-CONTINUITY.md)
- [PHASE31-AUTH-SECRET-STORE.md](../plans/archive/history/PHASE31-AUTH-SECRET-STORE.md)
- [PHASE32-OIDC-OAUTH.md](../plans/archive/history/PHASE32-OIDC-OAUTH.md)
- [PHASE33-MATERIALIZED-CONTEXT.md](../plans/archive/history/PHASE33-MATERIALIZED-CONTEXT.md)
- [PHASE34-SQLITE-COORDINATION.md](../plans/archive/history/PHASE34-SQLITE-COORDINATION.md)
- [PHASE35-TRUSTED-LOCAL-DIRECT.md](../plans/archive/history/PHASE35-TRUSTED-LOCAL-DIRECT.md)
- [PHASE36-CLI-ARCHITECTURE.md](../plans/archive/history/PHASE36-CLI-ARCHITECTURE.md)
- [PHASE37-CLOSEOUT-AUDIT-AND-RELEASE.md](../plans/archive/history/PHASE37-CLOSEOUT-AUDIT-AND-RELEASE.md)
- [PHASE37-DESIGN-ADAPTATION.md](../plans/archive/history/PHASE37-DESIGN-ADAPTATION.md)
- [PHASE37-FIRST-RUN-ONBOARDING.md](../plans/archive/history/PHASE37-FIRST-RUN-ONBOARDING.md)
- [PHASE38-SHARED-DRAFTS.md](../plans/archive/history/PHASE38-SHARED-DRAFTS.md)
- [PHASE39-BOUNDED-PIPELINES.md](../plans/archive/history/PHASE39-BOUNDED-PIPELINES.md)
- [PHASE40-ROUTING-AFFINITY.md](../plans/archive/history/PHASE40-ROUTING-AFFINITY.md)
- [PHASE41-SUBAGENT-SESSIONS.md](../plans/archive/history/PHASE41-SUBAGENT-SESSIONS.md)
- [PHASE42-ISOLATED-SUBAGENT-WORKTREES.md](../plans/archive/history/PHASE42-ISOLATED-SUBAGENT-WORKTREES.md)
- [PHASE43-DELEGATION-BUDGETS.md](../plans/archive/history/PHASE43-DELEGATION-BUDGETS.md)
- [PHASE44-RECURSIVE-SUBAGENTS.md](../plans/archive/history/PHASE44-RECURSIVE-SUBAGENTS.md)
- [PHASE45-CHILD-ROUTING.md](../plans/archive/history/PHASE45-CHILD-ROUTING.md)
- [PHASE46-MULTI-MODEL-TEAMS.md](../plans/archive/history/PHASE46-MULTI-MODEL-TEAMS.md)
- [PHASE47-INTERACTION-POLISH.md](../plans/archive/history/PHASE47-INTERACTION-POLISH.md)
- [PHASE48-AGENT-REACTIVATION.md](../plans/archive/history/PHASE48-AGENT-REACTIVATION.md)
- [PHASE49-GENERATIVE-PLANNER.md](../plans/archive/history/PHASE49-GENERATIVE-PLANNER.md)
- [PHASE50-GUARDIAN-REVIEW.md](../plans/archive/history/PHASE50-GUARDIAN-REVIEW.md)
- [PHASE51-NATIVE-AGENT-UX.md](../plans/archive/history/PHASE51-NATIVE-AGENT-UX.md)
- [PHASE52-NATIVE-MARKDOWN.md](../plans/archive/history/PHASE52-NATIVE-MARKDOWN.md)
- [PHASE53-NATIVE-CODE-HIGHLIGHTING.md](../plans/archive/history/PHASE53-NATIVE-CODE-HIGHLIGHTING.md)
- [PHASE54-AGENT-PRESENTATION-MODES.md](../plans/archive/history/PHASE54-AGENT-PRESENTATION-MODES.md)
- [PHASE55-TERMINAL-LIFECYCLE-AND-MINIMAL-CHROME.md](../plans/archive/history/PHASE55-TERMINAL-LIFECYCLE-AND-MINIMAL-CHROME.md)
- [PHASE56-ASYNC-UI-AND-SCROLLING.md](../plans/archive/history/PHASE56-ASYNC-UI-AND-SCROLLING.md)
- [PHASE57-NATURAL-FLOW-AND-SCROLLBACK-EXIT.md](../plans/archive/history/PHASE57-NATURAL-FLOW-AND-SCROLLBACK-EXIT.md)
- [PHASE58-SCROLLBACK-SATURATION.md](../plans/archive/history/PHASE58-SCROLLBACK-SATURATION.md)
- [PHASE59-LOADED-RESOURCE-PROVENANCE.md](../plans/archive/history/PHASE59-LOADED-RESOURCE-PROVENANCE.md)
- [PHASE60-EXPLICIT-SKILL-LOADER.md](../plans/archive/history/PHASE60-EXPLICIT-SKILL-LOADER.md)
- [PHASE61-PERSISTENT-SKILL-REGISTRY.md](../plans/archive/history/PHASE61-PERSISTENT-SKILL-REGISTRY.md)
- [PHASE62-SOLID-AGENT-PARITY.md](../plans/archive/history/PHASE62-SOLID-AGENT-PARITY.md)
- [PHASE63-RICH-MARKDOWN-MEDIA.md](../plans/archive/history/PHASE63-RICH-MARKDOWN-MEDIA.md)
- [PHASE66-PORTABLE-SKILL-BUNDLES.md](../plans/archive/history/PHASE66-PORTABLE-SKILL-BUNDLES.md)
- [PHASE67-GOVERNED-PIPELINE-SCHEDULES.md](../plans/archive/history/PHASE67-GOVERNED-PIPELINE-SCHEDULES.md)
- [PHASE68-RELEASE-HARDENING.md](../plans/archive/history/PHASE68-RELEASE-HARDENING.md)

### AW-P6 runtime and recovery (47)

- [AW-P6-10-CORRECTNESS-AND-RELEASE-REVIEW-2026-10-12.md](../plans/archive/history/AW-P6-10-CORRECTNESS-AND-RELEASE-REVIEW-2026-10-12.md)
- [AW-P6-10B-PROCESS-ACTOR-GENERATION-FENCE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10B-PROCESS-ACTOR-GENERATION-FENCE-AS-BUILT-2026-10-12.md)
- [AW-P6-10C-CANONICAL-MODEL-INTENT-IDENTITY-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10C-CANONICAL-MODEL-INTENT-IDENTITY-AS-BUILT-2026-10-12.md)
- [AW-P6-10D-ORIGINAL-MODEL-QUEUE-TOOL-RECEIPT-PROVENANCE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10D-ORIGINAL-MODEL-QUEUE-TOOL-RECEIPT-PROVENANCE-AS-BUILT-2026-10-12.md)
- [AW-P6-10E-ORIGINAL-TOOL-SOURCE-AND-RECOVERY-EVIDENCE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10E-ORIGINAL-TOOL-SOURCE-AND-RECOVERY-EVIDENCE-AS-BUILT-2026-10-12.md)
- [AW-P6-10F-WRITER-EPOCH-TOOL-INTENT-AND-REVOCATION-RACES-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10F-WRITER-EPOCH-TOOL-INTENT-AND-REVOCATION-RACES-AS-BUILT-2026-10-12.md)
- [AW-P6-10G-TERMINAL-PROVIDER-TOOL-RECEIPTS-AND-RESTART-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10G-TERMINAL-PROVIDER-TOOL-RECEIPTS-AND-RESTART-AS-BUILT-2026-10-12.md)
- [AW-P6-10H-MULTI-INVOCATION-RECEIPT-ORDERING-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10H-MULTI-INVOCATION-RECEIPT-ORDERING-AS-BUILT-2026-10-12.md)
- [AW-P6-10I-IMMUTABLE-FINAL-TURN-RECEIPT-COHERENCE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10I-IMMUTABLE-FINAL-TURN-RECEIPT-COHERENCE-AS-BUILT-2026-10-12.md)
- [AW-P6-10J-FINAL-TURN-CONTEXT-AND-TOOL-PROJECTION-FENCE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10J-FINAL-TURN-CONTEXT-AND-TOOL-PROJECTION-FENCE-AS-BUILT-2026-10-12.md)
- [AW-P6-10K-PRIVATE-BACKUP-CUSTODY-AND-TOOL-OUTPUT-PRIVACY-REVIEW-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-10K-PRIVATE-BACKUP-CUSTODY-AND-TOOL-OUTPUT-PRIVACY-REVIEW-AS-BUILT-2026-10-12.md)
- [AW-P6-10L-PORTABLE-EXPORT-AND-SECRETSTORE-RESTORE-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10L-PORTABLE-EXPORT-AND-SECRETSTORE-RESTORE-AS-BUILT-2026-10-13.md)
- [AW-P6-10M-OPERATOR-COMPOSITE-BACKUP-DESIGN-AND-NATIVE-EVIDENCE-2026-10-13.md](../plans/archive/history/AW-P6-10M-OPERATOR-COMPOSITE-BACKUP-DESIGN-AND-NATIVE-EVIDENCE-2026-10-13.md)
- [AW-P6-10N-ORIGINAL-SECRETSTORE-MUTATION-FENCE-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10N-ORIGINAL-SECRETSTORE-MUTATION-FENCE-AS-BUILT-2026-10-13.md)
- [AW-P6-10O-ORIGINAL-ACTIVE-ENCRYPTED-CUSTODY-INVENTORY-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10O-ORIGINAL-ACTIVE-ENCRYPTED-CUSTODY-INVENTORY-AS-BUILT-2026-10-13.md)
- [AW-P6-10P-INTERNAL-COMPOSITE-STAGING-AND-SNAPSHOT-CAPTURE-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10P-INTERNAL-COMPOSITE-STAGING-AND-SNAPSHOT-CAPTURE-AS-BUILT-2026-10-13.md)
- [AW-P6-10Q-STANDALONE-VERIFIED-ENCRYPTED-STAGING-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10Q-STANDALONE-VERIFIED-ENCRYPTED-STAGING-AS-BUILT-2026-10-13.md)
- [AW-P6-10R-OPERATOR-ATOMIC-PUBLICATION-V1-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10R-OPERATOR-ATOMIC-PUBLICATION-V1-AS-BUILT-2026-10-13.md)
- [AW-P6-10S-QUARANTINED-OFFLINE-COMPOSITE-COLD-RESTORE-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10S-QUARANTINED-OFFLINE-COMPOSITE-COLD-RESTORE-AS-BUILT-2026-10-13.md)
- [AW-P6-10T-DUAL-QUARANTINE-INSPECTION-AND-NONACTIVATING-OWNER-REVIEW-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10T-DUAL-QUARANTINE-INSPECTION-AND-NONACTIVATING-OWNER-REVIEW-AS-BUILT-2026-10-13.md)
- [AW-P6-10U-SIGNED-DEVICE-CONSENT-PREACTIVATION-AS-BUILT-2026-10-13.md](../plans/archive/history/AW-P6-10U-SIGNED-DEVICE-CONSENT-PREACTIVATION-AS-BUILT-2026-10-13.md)
- [AW-P6-10V-ACTIVATION-DRY-RUN-AND-TRANSACTIONAL-EFFECT-FENCE-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10V-ACTIVATION-DRY-RUN-AND-TRANSACTIONAL-EFFECT-FENCE-AS-BUILT-2026-10-14.md)
- [AW-P6-10W-POST-W7-FRESH-CORRECTNESS-REVIEW-2026-10-15.md](../plans/archive/history/AW-P6-10W-POST-W7-FRESH-CORRECTNESS-REVIEW-2026-10-15.md)
- [AW-P6-10W1-NONEXECUTING-EFFECT-RECONCILIATION-PREPARE-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W1-NONEXECUTING-EFFECT-RECONCILIATION-PREPARE-AS-BUILT-2026-10-14.md)
- [AW-P6-10W2-EXACT-PROVIDER-RUN-EVIDENCE-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W2-EXACT-PROVIDER-RUN-EVIDENCE-AS-BUILT-2026-10-14.md)
- [AW-P6-10W3-EXACT-TOOL-QUEUE-ACTOR-EVIDENCE-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W3-EXACT-TOOL-QUEUE-ACTOR-EVIDENCE-AS-BUILT-2026-10-14.md)
- [AW-P6-10W4-EXACT-RECOVERY-AND-LEASE-EVIDENCE-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W4-EXACT-RECOVERY-AND-LEASE-EVIDENCE-AS-BUILT-2026-10-14.md)
- [AW-P6-10W5-SINGLE-SNAPSHOT-COLD-RECONCILIATION-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W5-SINGLE-SNAPSHOT-COLD-RECONCILIATION-AS-BUILT-2026-10-14.md)
- [AW-P6-10W6-COHERENT-ORIGINAL-RISK-AND-EFFECT-SNAPSHOT-AS-BUILT-2026-10-14.md](../plans/archive/history/AW-P6-10W6-COHERENT-ORIGINAL-RISK-AND-EFFECT-SNAPSHOT-AS-BUILT-2026-10-14.md)
- [AW-P6-10W7-PINNED-COLD-FILES-AND-ORIGINAL-SOURCE-PROVENANCE-AS-BUILT-2026-10-15.md](../plans/archive/history/AW-P6-10W7-PINNED-COLD-FILES-AND-ORIGINAL-SOURCE-PROVENANCE-AS-BUILT-2026-10-15.md)
- [AW-P6-10W8-ORIGINAL-OWNER-EXACT-EFFECT-NONEXECUTING-REVIEW-AS-BUILT-2026-10-15.md](../plans/archive/history/AW-P6-10W8-ORIGINAL-OWNER-EXACT-EFFECT-NONEXECUTING-REVIEW-AS-BUILT-2026-10-15.md)
- [AW-P6-10W8A-POSTCOMMIT-UNCERTAINTY-AND-ATOMIC-INDEX-RECOVERY-AS-BUILT-2026-10-15.md](../plans/archive/history/AW-P6-10W8A-POSTCOMMIT-UNCERTAINTY-AND-ATOMIC-INDEX-RECOVERY-AS-BUILT-2026-10-15.md)
- [AW-P6-10W9-FRESH-HUMAN-AND-CROSS-CLONE-AUTHORITY-PREREQUISITES-2026-10-15.md](../plans/archive/history/AW-P6-10W9-FRESH-HUMAN-AND-CROSS-CLONE-AUTHORITY-PREREQUISITES-2026-10-15.md)
- [AW-P6-8A-EXTENSION-SETTINGS-AND-PROMPTS-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-8A-EXTENSION-SETTINGS-AND-PROMPTS-AS-BUILT-2026-10-11.md)
- [AW-P6-8B-ENCRYPTED-SECRETS-AND-STATUS-EVENTS-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-8B-ENCRYPTED-SECRETS-AND-STATUS-EVENTS-AS-BUILT-2026-10-11.md)
- [AW-P6-8C-MEDIA-APPROVALS-AND-EVENT-PRESENTATION-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-8C-MEDIA-APPROVALS-AND-EVENT-PRESENTATION-AS-BUILT-2026-10-11.md)
- [AW-P6-9B2-DURABLE-INPUT-QUEUE-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-9B2-DURABLE-INPUT-QUEUE-AS-BUILT-2026-10-11.md)
- [AW-P6-9B2B-OBSERVATIONAL-NOTIFY-AND-CUSTODY-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-9B2B-OBSERVATIONAL-NOTIFY-AND-CUSTODY-AS-BUILT-2026-10-11.md)
- [AW-P6-9C1-AUTHENTICATED-LOCAL-ACTOR-RPC-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-9C1-AUTHENTICATED-LOCAL-ACTOR-RPC-AS-BUILT-2026-10-11.md)
- [AW-P6-9C2-REMOTE-ACTOR-AND-LIVE-CONTROL-AS-BUILT-2026-10-11.md](../plans/archive/history/AW-P6-9C2-REMOTE-ACTOR-AND-LIVE-CONTROL-AS-BUILT-2026-10-11.md)
- [AW-P6-9D1-MODEL-VISIBLE-READ-ONLY-MANAGEMENT-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D1-MODEL-VISIBLE-READ-ONLY-MANAGEMENT-AS-BUILT-2026-10-12.md)
- [AW-P6-9D2A-MODEL-ORIGIN-ENCRYPTED-QUEUE-ENQUEUE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D2A-MODEL-ORIGIN-ENCRYPTED-QUEUE-ENQUEUE-AS-BUILT-2026-10-12.md)
- [AW-P6-9D2B1-MODEL-QUEUE-UPDATE-DELETE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D2B1-MODEL-QUEUE-UPDATE-DELETE-AS-BUILT-2026-10-12.md)
- [AW-P6-9D2B2A-MODEL-PROCESS-STDIN-CLOSE-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D2B2A-MODEL-PROCESS-STDIN-CLOSE-AS-BUILT-2026-10-12.md)
- [AW-P6-9D2B2B1-PROCESS-TERMINATION-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D2B2B1-PROCESS-TERMINATION-AS-BUILT-2026-10-12.md)
- [AW-P6-9D2B2B2-FUTURE-AGENT-ADMISSION-HOLD-AS-BUILT-2026-10-12.md](../plans/archive/history/AW-P6-9D2B2B2-FUTURE-AGENT-ADMISSION-HOLD-AS-BUILT-2026-10-12.md)
- [AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md](../plans/archive/history/AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md)

### Portable, parity and CLI (24)

- [AGENTC-MINIMAL-RUST-PARITY-2026-10-08.md](../plans/archive/history/AGENTC-MINIMAL-RUST-PARITY-2026-10-08.md)
- [AGENTC-PARITY-E4-NATIVE-LIBC-FREE-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-E4-NATIVE-LIBC-FREE-2026-10-10.md)
- [AGENTC-PARITY-E5-C-ABI-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-E5-C-ABI-2026-10-10.md)
- [AGENTC-PARITY-IMPLEMENTATION-PHASES-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-IMPLEMENTATION-PHASES-2026-10-09.md)
- [AGENTC-PARITY-R1-KERNEL-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R1-KERNEL-2026-10-09.md)
- [AGENTC-PARITY-R10-COMPACTION-RETRY-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R10-COMPACTION-RETRY-2026-10-10.md)
- [AGENTC-PARITY-R11-PROJECT-RESOURCES-UX-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R11-PROJECT-RESOURCES-UX-2026-10-10.md)
- [AGENTC-PARITY-R12-HEADLESS-RPC-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R12-HEADLESS-RPC-2026-10-10.md)
- [AGENTC-PARITY-R13-CERTIFICATION-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R13-CERTIFICATION-2026-10-10.md)
- [AGENTC-PARITY-R2-SEARCH-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R2-SEARCH-2026-10-09.md)
- [AGENTC-PARITY-R3A-ANTHROPIC-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R3A-ANTHROPIC-2026-10-09.md)
- [AGENTC-PARITY-R3B-GEMINI-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R3B-GEMINI-2026-10-09.md)
- [AGENTC-PARITY-R4-MODEL-CATALOG-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R4-MODEL-CATALOG-2026-10-09.md)
- [AGENTC-PARITY-R5A-MCP-TOOLS-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R5A-MCP-TOOLS-2026-10-09.md)
- [AGENTC-PARITY-R5B-LEGACY-SSE-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R5B-LEGACY-SSE-2026-10-09.md)
- [AGENTC-PARITY-R6-MCP-RESOURCES-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R6-MCP-RESOURCES-2026-10-09.md)
- [AGENTC-PARITY-R7-EXTENSIONS-2026-10-09.md](../plans/archive/history/AGENTC-PARITY-R7-EXTENSIONS-2026-10-09.md)
- [AGENTC-PARITY-R8-EMBEDDED-AGENT-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R8-EMBEDDED-AGENT-2026-10-10.md)
- [AGENTC-PARITY-R9-MODEL-DIRECTED-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R9-MODEL-DIRECTED-2026-10-10.md)
- [AGENTC-PARITY-R9-PARALLEL-TOOLS-2026-10-10.md](../plans/archive/history/AGENTC-PARITY-R9-PARALLEL-TOOLS-2026-10-10.md)
- [AGENTC-RUST-NATIVE-PARITY-MASTER-PLAN-2026-10-09.md](../plans/archive/history/AGENTC-RUST-NATIVE-PARITY-MASTER-PLAN-2026-10-09.md)
- [AW-CLI-TAXONOMY-R14-2026-10-10.md](../plans/archive/history/AW-CLI-TAXONOMY-R14-2026-10-10.md)
- [AW-EMBEDDED-NOSTD-LIBC-FREE-ARCHITECTURE-2026-10-09.md](../plans/archive/history/AW-EMBEDDED-NOSTD-LIBC-FREE-ARCHITECTURE-2026-10-09.md)
- [R14-5-CANONICAL-ONLY-R13-CLOSEOUT-2026-10-10.md](../plans/archive/history/R14-5-CANONICAL-ONLY-R13-CLOSEOUT-2026-10-10.md)

### Post-phase reviews (7)

- [POST-PHASE58-FRESH-REVIEW-HARDENING-2026-10-07.md](../plans/archive/history/POST-PHASE58-FRESH-REVIEW-HARDENING-2026-10-07.md)
- [POST-PHASE58-REVIEW-2026-10-06.md](../plans/archive/history/POST-PHASE58-REVIEW-2026-10-06.md)
- [POST-PHASE58-UX-COMMAND-HARDENING-2026-10-07.md](../plans/archive/history/POST-PHASE58-UX-COMMAND-HARDENING-2026-10-07.md)
- [POST-PHASE58-UX-HARDENING-2026-10-06.md](../plans/archive/history/POST-PHASE58-UX-HARDENING-2026-10-06.md)
- [POST-PHASE58-WORKSPACE-DECOMPOSITION-2026-10-07.md](../plans/archive/history/POST-PHASE58-WORKSPACE-DECOMPOSITION-2026-10-07.md)
- [POST-PHASE59-UX-HARDENING-2026-10-08.md](../plans/archive/history/POST-PHASE59-UX-HARDENING-2026-10-08.md)
- [POST-PHASE68-FRESH-REVIEW-HARDENING-2026-10-08.md](../plans/archive/history/POST-PHASE68-FRESH-REVIEW-HARDENING-2026-10-08.md)

### Other retained records (5)

- [AW-UX-V1.5-HERDR-MINIMAL-VISUAL-LANGUAGE-2026-10-15.md](../plans/archive/history/AW-UX-V1.5-HERDR-MINIMAL-VISUAL-LANGUAGE-2026-10-15.md)
- [CURRENT-AW-DECISIONS-AND-PENDING-2026-10-11.md](../plans/archive/history/CURRENT-AW-DECISIONS-AND-PENDING-2026-10-11.md)
- [DOCUMENT-INDEX.md](../plans/archive/history/DOCUMENT-INDEX.md)
- [ROADMAP.md](../plans/archive/history/ROADMAP.md)
- [accepted-history/TODO.md](../plans/archive/history/accepted-history/TODO.md)

## Appendix C. Exact 78-commit live-harness ledger

Ordered from the design commit (base a47492f45813f1e85f85e706e7f33292f0c3e6f0) to the recovered HEAD.
This is a Git navigation ledger, including documentation commits, not a new test acceptance claim.

| # | Commit | Parent | Author date | Subject |
|---:|---|---|---|---|
| 1 | `746101e2f60f14146d86f641b453b1baae848713` | `a47492f45813f1e85f85e706e7f33292f0c3e6f0` | 2026-11-28T08:26:37Z | docs: design live programmable harness and refresh README |
| 2 | `22bdf9d05df480a1c9fdc9562d5f3890ce18e9ad` | `746101e2f60f14146d86f641b453b1baae848713` | 2026-11-28T09:16:11Z | feat(host): expose native Agent state service |
| 3 | `8c198bebff543394724c4098c9330af506de7505` | `22bdf9d05df480a1c9fdc9562d5f3890ce18e9ad` | 2026-11-28T09:38:42Z | feat(host): share staged input execution with native service |
| 4 | `1d43b82fa9c7bba54600600cc46dc973ff45fed4` | `8c198bebff543394724c4098c9330af506de7505` | 2026-11-28T09:58:01Z | feat(host): share Agent creation and close with native service |
| 5 | `d3bad0f1b3b3a2fcca03b30e64f52f3f43842767` | `1d43b82fa9c7bba54600600cc46dc973ff45fed4` | 2026-11-28T10:25:38Z | feat(host): add direct submission and exact Turn cancellation |
| 6 | `d161f14b2cf9d719c88d25999e6ab90c35e5cb3a` | `d3bad0f1b3b3a2fcca03b30e64f52f3f43842767` | 2026-11-28T11:08:24Z | feat(control): add shared contracts and typed stdio client |
| 7 | `7c0db3c78385a449d9dd33d9775f2bf6a887eedd` | `d161f14b2cf9d719c88d25999e6ab90c35e5cb3a` | 2026-11-28T11:30:25Z | feat(control): add read-only original operation lookup |
| 8 | `aa5c4f8ec6d0de086a86186d3198da9ac133ef66` | `7c0db3c78385a449d9dd33d9775f2bf6a887eedd` | 2026-11-28T12:02:52Z | feat(control): expose authoritative Turn result observation |
| 9 | `38172bcd0be10b471041723331b77c30d2760cbc` | `aa5c4f8ec6d0de086a86186d3198da9ac133ef66` | 2026-11-28T12:17:39Z | feat(control): expose Agent state and access management |
| 10 | `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69` | `38172bcd0be10b471041723331b77c30d2760cbc` | 2026-11-28T12:37:47Z | feat(control): add keyed Agent creation and recovery |
| 11 | `403e477cc432d29ba18506658165f8dfc7bbfcb5` | `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69` | 2026-11-28T13:11:22Z | feat(mcp): serve the shared AW control surface |
| 12 | `b26a96c99b0c958c01e6a4228fe7f97d6ed44a42` | `403e477cc432d29ba18506658165f8dfc7bbfcb5` | 2026-11-28T13:44:17Z | feat(host): drive the bound Agent queue with joined shutdown |
| 13 | `36aba2cdcea41f7e456bb5dc930de7133871e67b` | `b26a96c99b0c958c01e6a4228fe7f97d6ed44a42` | 2026-11-28T14:14:25Z | feat(observation): expose repeatable Agent and Turn snapshots |
| 14 | `c60ab272b14cdb7d753d5cd39804c7cdb08306f4` | `36aba2cdcea41f7e456bb5dc930de7133871e67b` | 2026-11-28T14:32:53Z | feat(control): expose original Agent close across SDK and MCP |
| 15 | `e046cf42890fdf5196d2818831d22541d321880d` | `c60ab272b14cdb7d753d5cd39804c7cdb08306f4` | 2026-11-28T15:20:36Z | feat(inputs): expose bounded staged Inputs across SDK and MCP |
| 16 | `d08cdb3babd5182952d02811849dfef904f57bdf` | `e046cf42890fdf5196d2818831d22541d321880d` | 2026-11-28T15:43:00Z | feat(harness): normalize composition and retain frozen native bindings |
| 17 | `45920cc6f222e2c159754ef0cc630504871f606d` | `d08cdb3babd5182952d02811849dfef904f57bdf` | 2026-11-28T16:14:48Z | feat(harness): persist private candidates across native SDK and MCP |
| 18 | `bc7a28a8b40b6edfe974d6737d59b43ff3ea9324` | `45920cc6f222e2c159754ef0cc630504871f606d` | 2026-11-28T16:41:30Z | feat(harness): adopt frozen native composition at original Turn admission |
| 19 | `a377bb36ee1cf3cc8f0398a1e4d375cb509dc711` | `bc7a28a8b40b6edfe974d6737d59b43ff3ea9324` | 2026-11-28T17:29:49Z | feat(harness): retain original pipeline and retry constraints |
| 20 | `da2c48060a1dbef682e422c5e9559d490779b6e2` | `a377bb36ee1cf3cc8f0398a1e4d375cb509dc711` | 2026-11-28T18:04:58Z | feat(harness): retain routing and paid-decision source authority |
| 21 | `3df3c2bd587f9914e65d98972e7ef1a55287d1ce` | `da2c48060a1dbef682e422c5e9559d490779b6e2` | 2026-11-28T18:35:43Z | feat(harness): activate compatible native revisions with binding CAS |
| 22 | `3bbf77029fe6c257769e71ac54270caff8171e7e` | `3df3c2bd587f9914e65d98972e7ef1a55287d1ce` | 2026-11-28T18:55:02Z | feat(harness): expose native activation through the original driver |
| 23 | `10f7c9828913659e83f70bb335111b30e8be832d` | `3bbf77029fe6c257769e71ac54270caff8171e7e` | 2026-11-28T19:20:43Z | feat(extensions): publish typed native definitions atomically |
| 24 | `bcb1dc1e346a43ecbe274c8ab932052db2ac5abe` | `10f7c9828913659e83f70bb335111b30e8be832d` | 2026-11-28T19:33:53Z | feat(harness): prepare native components from coherent snapshots |
| 25 | `484c75ccfd0423397211f28f6edbddc17f3053f8` | `bcb1dc1e346a43ecbe274c8ab932052db2ac5abe` | 2026-11-28T19:56:07Z | feat(hooks): register exact native revisions for harness composition |
| 26 | `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` | `484c75ccfd0423397211f28f6edbddc17f3053f8` | 2026-11-29T04:12:25Z | feat(harness): activate ordered native hooks and capture routing admission |
| 27 | `fa43de26c3f57bad5912e1d1059cd4555182ad02` | `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` | 2026-11-29T04:33:35Z | feat(harness): capture exact planner hook admission |
| 28 | `dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9` | `fa43de26c3f57bad5912e1d1059cd4555182ad02` | 2026-11-29T09:46:41Z | feat(harness): retain auxiliary admission and hook custody |
| 29 | `044d82d575064e0e5b6a45b24578a2cf0a6a69f7` | `dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9` | 2026-11-29T10:08:08Z | fix(lifecycle): refuse close with retained hook custody |
| 30 | `f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c` | `044d82d575064e0e5b6a45b24578a2cf0a6a69f7` | 2026-11-29T10:34:25Z | feat(harness): resolve checked native state owners |
| 31 | `c36009d031015c3aa643f92ebe0982fe274a0149` | `f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c` | 2026-11-29T10:57:14Z | feat(harness): inherit selected auxiliary prompt hooks |
| 32 | `d0b1fd5a25843b7bf2970bdd6652c7adb06f912e` | `c36009d031015c3aa643f92ebe0982fe274a0149` | 2026-11-29T11:28:33Z | feat(harness): add typed native instruction programs |
| 33 | `ac016eb867112b4249c229fafc6a59b581e552b6` | `d0b1fd5a25843b7bf2970bdd6652c7adb06f912e` | 2026-11-29T12:00:11Z | feat(context): bind pending blocks to original turn admission |
| 34 | `dc7dce8db1887997fd617de75c443ce0fdb3124f` | `ac016eb867112b4249c229fafc6a59b581e552b6` | 2026-11-29T12:22:29Z | feat(context): preserve original prompt projection order |
| 35 | `5ee840e123c73789c845aba665c86ca2ce4c80ba` | `dc7dce8db1887997fd617de75c443ce0fdb3124f` | 2026-11-29T12:49:03Z | feat(context): execute native pending context ordering |
| 36 | `51ce053729da8b50e1f6f09a9dd0e90f88f7df95` | `5ee840e123c73789c845aba665c86ca2ce4c80ba` | 2026-11-29T13:07:06Z | feat(context): admit explicit context selection and discard |
| 37 | `1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c` | `51ce053729da8b50e1f6f09a9dd0e90f88f7df95` | 2026-11-29T13:44:56Z | feat(context): preserve exact native context prefixes |
| 38 | `ba2caacaf780c252dd297707d017601aacafbe85` | `1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c` | 2026-11-29T14:56:45Z | feat(harness): activate checked native context selections |
| 39 | `bfcb44277c048c33077f0996fe457eb2cdfead7d` | `ba2caacaf780c252dd297707d017601aacafbe85` | 2026-11-29T15:34:26Z | fix(context): retain admitted selection across authority segments |
| 40 | `8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637` | `bfcb44277c048c33077f0996fe457eb2cdfead7d` | 2026-11-29T16:03:31Z | feat(harness): activate native loop scheduling strategies |
| 41 | `d3cc03a42a24c44316e7c0451acb62d376182cb5` | `8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637` | 2026-11-29T16:30:22Z | feat(harness): activate checked native toolset selections |
| 42 | `d9ee39dd8ce0b320247452573a79fc2403fa9b2d` | `d3cc03a42a24c44316e7c0451acb62d376182cb5` | 2026-11-29T17:27:38Z | feat(harness): activate same-account native route selections |
| 43 | `09e28578038ca82dde1eab6493f304fdb2388fdb` | `d9ee39dd8ce0b320247452573a79fc2403fa9b2d` | 2026-11-29T18:08:33Z | feat(harness): retain typed tool declaration evidence |
| 44 | `e5c25ddee14d43f6e86a03859944221e30165495` | `09e28578038ca82dde1eab6493f304fdb2388fdb` | 2026-11-29T18:41:47Z | feat(harness): expose scoped native tool inspection |
| 45 | `08970703e95431b8c262431ffa5d11589de02976` | `e5c25ddee14d43f6e86a03859944221e30165495` | 2026-11-29T19:11:26Z | feat(harness): expose scoped tools to instruction programs |
| 46 | `cf510a25f01dc11dc2587a932a051582eb5b7e4e` | `08970703e95431b8c262431ffa5d11589de02976` | 2026-11-29T19:39:00Z | feat(harness): restrict native prompt tool visibility |
| 47 | `9477781d702d843212f96758ccfbcc6ca8508109` | `cf510a25f01dc11dc2587a932a051582eb5b7e4e` | 2026-11-29T20:12:27Z | feat(harness): inspect tools in native tool callbacks |
| 48 | `3486a5affa91b9c6a8b657d1aee9619b68c76faf` | `9477781d702d843212f96758ccfbcc6ca8508109` | 2026-11-29T20:42:29Z | feat(harness): expose scoped tools to context programs |
| 49 | `90c3ff9d23487b6e24e41f96de637799d7bf969b` | `3486a5affa91b9c6a8b657d1aee9619b68c76faf` | 2026-11-30T00:36:00Z | fix(jobs): retain exact payload read lifetime |
| 50 | `9db1145abcce328c48c7ade1f1046509d3d39a13` | `90c3ff9d23487b6e24e41f96de637799d7bf969b` | 2026-11-30T01:56:43Z | feat(jobs): expose typed finite reads through the original owner |
| 51 | `e434b0fc76889a5681f6aa24311e670e3e1f5d79` | `9db1145abcce328c48c7ade1f1046509d3d39a13` | 2026-11-30T03:21:05Z | feat(jobs): expose typed finite output acknowledgment |
| 52 | `60a28403b798a2e40e42decefbbf1098bb649b8a` | `e434b0fc76889a5681f6aa24311e670e3e1f5d79` | 2026-11-30T03:45:11Z | feat(jobs): expose typed finite status through the original owner |
| 53 | `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f` | `60a28403b798a2e40e42decefbbf1098bb649b8a` | 2026-11-30T04:20:37Z | feat(jobs): expose typed finite cancellation through the original owner |
| 54 | `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b` | `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f` | 2026-11-30T04:53:05Z | feat(jobs): expose typed finite input through the original owner |
| 55 | `99047726b5d48bb209a5922ec57512357d93e86a` | `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b` | 2026-11-30T08:30:32Z | feat(jobs): expose typed unified job listing through original owners |
| 56 | `75a33c9ca36f43d8b4fc213521273460e3724ccb` | `99047726b5d48bb209a5922ec57512357d93e86a` | 2026-11-30T15:31:25Z | feat(core): retain Actor evidence for peer reads |
| 57 | `3037cd91bebde294150f4fe4e6389da7c4ee9ed4` | `75a33c9ca36f43d8b4fc213521273460e3724ccb` | 2026-11-30T15:31:32Z | feat(jobs): define typed work listing metadata |
| 58 | `0708a9caac697d30396eb013f146a9c6c1cdab23` | `3037cd91bebde294150f4fe4e6389da7c4ee9ed4` | 2026-11-30T15:34:12Z | feat(store): page work trees at one publication cut |
| 59 | `c8525f5ef678c16b284766a2cc557a8a437a6000` | `0708a9caac697d30396eb013f146a9c6c1cdab23` | 2026-11-30T15:36:09Z | feat(jobs): fence typed finite subscriptions |
| 60 | `5d7b249d28935c31c73cc3d7b995767f2fb91c9e` | `c8525f5ef678c16b284766a2cc557a8a437a6000` | 2026-11-30T15:36:44Z | feat(jobs): traverse visible work on original hosts |
| 61 | `b375ea9ad4c166f9192d2a0a4426888509f7adfa` | `5d7b249d28935c31c73cc3d7b995767f2fb91c9e` | 2026-11-30T15:36:50Z | feat(cli): route work trees through live owners |
| 62 | `f9afafdba1817b42e4054e655cfb8b40946086ef` | `b375ea9ad4c166f9192d2a0a4426888509f7adfa` | 2026-11-30T15:39:47Z | docs(harness): record signed Jobs checkpoints |
| 63 | `bb1006fd4ecc493bd766e4a1e7cc45591dc2d882` | `f9afafdba1817b42e4054e655cfb8b40946086ef` | 2026-12-01T08:12:48Z | feat(store): identify committed Turn facts |
| 64 | `507e0806aa59535f675c9ca56925f33c52fc6030` | `bb1006fd4ecc493bd766e4a1e7cc45591dc2d882` | 2026-12-01T08:13:24Z | fix(jobs): fence child pages through disclosure |
| 65 | `8bcdcd90bf8a434962c0bd42d9947696610d89ef` | `507e0806aa59535f675c9ca56925f33c52fc6030` | 2026-12-01T08:13:24Z | feat(store): page Turn timelines at a fixed cut |
| 66 | `45913c6d1ea873e9c6b63117f56dd907744af861` | `8bcdcd90bf8a434962c0bd42d9947696610d89ef` | 2026-12-01T08:13:24Z | feat(jobs): expose native and wire Turn timelines |
| 67 | `26dbb00ad3d099a92e93b46c35a92867348aa986` | `45913c6d1ea873e9c6b63117f56dd907744af861` | 2026-12-01T08:20:34Z | docs(jobs): record Turn listing checkpoint |
| 68 | `941adafdf53e8be8e7846fa28ed2657d3a1ea248` | `26dbb00ad3d099a92e93b46c35a92867348aa986` | 2026-12-01T10:42:06Z | perf(jobs): read status from exact branch metadata |
| 69 | `5e955d31f2af53accf6036a3d64e2f03db9488c0` | `941adafdf53e8be8e7846fa28ed2657d3a1ea248` | 2026-12-01T10:42:29Z | fix(jobs): scope queued status to the target Turn |
| 70 | `906ab3b1a975b6dc5ddcee6f096a7a7c4d103d88` | `5e955d31f2af53accf6036a3d64e2f03db9488c0` | 2026-12-01T10:42:29Z | fix(store): read live Job positions in one snapshot |
| 71 | `ca2ed9f26b7f73cde660f0b6869268166c7797f2` | `906ab3b1a975b6dc5ddcee6f096a7a7c4d103d88` | 2026-12-01T10:42:29Z | fix(jobs): verify foreign roots on their owner |
| 72 | `d8b2ab03a7ebfe55f2ef9a7dad03104692343a05` | `ca2ed9f26b7f73cde660f0b6869268166c7797f2` | 2026-12-01T10:50:03Z | docs(jobs): record signed status and paging fixes |
| 73 | `6c92c4e5f3c4496f353b85f5fef9aa96030aa250` | `d8b2ab03a7ebfe55f2ef9a7dad03104692343a05` | 2026-12-01T10:59:07Z | fix(jobs): reserve revision slots only for waits |
| 74 | `3226520b79f82f919aa291d9803c6d3c04dd3d39` | `6c92c4e5f3c4496f353b85f5fef9aa96030aa250` | 2026-12-02T10:19:50Z | fix(jobs): observe settled Turns during active prompts |
| 75 | `9052eebbf19fac9130c5cbd7301076868b5fbe1f` | `3226520b79f82f919aa291d9803c6d3c04dd3d39` | 2026-12-02T11:29:29Z | fix(core): expire native callbacks at their causal boundary |
| 76 | `468c3f0271d115106d5ab7888fa5b9ed17a199ca` | `9052eebbf19fac9130c5cbd7301076868b5fbe1f` | 2026-12-02T12:21:34Z | feat(core): establish authored Tool admission |
| 77 | `42cda6b90eace23f63f5fc674a9c0c3f79312774` | `468c3f0271d115106d5ab7888fa5b9ed17a199ca` | 2026-12-02T13:06:24Z | feat(journal): retain authored Tool origin in durable receipts |
| 78 | `2075a072539202a043e0a3aec51b8b2a4b66b4e6` | `42cda6b90eace23f63f5fc674a9c0c3f79312774` | 2026-12-02T14:15:52Z | feat(core): expose scoped native authored Read calls |

## Appendix D. Recovered implementation scope and identities

At the recovered checkpoint, the following 13 owned tracked paths differ from HEAD.
Hashes are SHA-256 of actual working files; exact path scope, not an exhaustive evidence framework.

| Path | Current SHA-256 |
|---|---|
| `src/headless.rs` | `9a537ec78880423d647543efce0aae726484728da16999c93a4c42bbf93536a7` |
| `src/presentation.rs` | `f0e9c67057a64139c4e83900dd7c8a0ce230cf05866401cbd28fc971ef0b63c2` |
| `src/tui/agent_chrome.rs` | `2fbce65398662df2daf30e3f2bae57b648ad360fe9a63be4a60429a72ec2df43` |
| `src/tui/inline.rs` | `ad258dbcb2ef80af3140dc840abd17c6a60c210fce8de2a4c26e2065c7e7fbaf` |
| `src/web.rs` | `85cb8223633eb55e627b6c4a81d4dccefffbc206eccf1cc01766de905f9197a5` |
| `src/workspace/owner.rs` | `b8db08b9770d9fb7fb011cb864da3168cae5171592e83e00d0fb064b2aa9ffb1` |
| `tests/web_model.test.mjs` | `7fcba76c7ea388da0099512bbe612a15e4b06fa8fb2b220643a094d4f11b599e` |
| `web/app.js` | `9e0c72a22fb3a762a0bb4b5332467fc9c11c26cb958cea11fb882ed839a3157d` |
| `web/dist/app.js` | `78424ce408ce8ab42487d987e0653708785c18160a5787d12f6efc3a720590ba` |
| `web/model.js` | `606c68f6f37e6db8b6e2a2dd13a4f1d75101307ce2d54cf0fe43dcb364c311b7` |
| `web/src/main.jsx` | `ad5e4d1035e259b256ab55f6079ccb3b51df7d35b60b764cec10db6653d89865` |
| `web/workspace-sidebars.js` | `e04ad7af8d1d423281c018ef2136056834c65b9f8d65400c9d7743b81d80faeb` |
| `web/workspace.js` | `b49a2a259bd263dac94389eb093a0940828d9e2545bbfc0f5079da5d2d7a60d7` |

Four additional documentation paths to include only with explicit authorization:

- `.agents/plans/live-programmable-harness-2026-11-28/TODO.md`
- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md`
- `.agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-03.md`

Total owned recovery scope: 17 paths (13 tracked implementation, two modified docs, two new docs).
All unstaged; no new commit or push. Do not include unrelated work.

## Appendix E. Live checklist and chronological concordance

Source: [live TODO](../plans/live-programmable-harness-2026-11-28/TODO.md).
Line numbers describe this snapshot only; reread the live file after edits.
All earlier committed groups and detailed checkpoint paragraphs are retained there.

### E.1 Chronological section navigation

| TODO line | Section |
|---:|---|
| 14 | Committed |
| 491 | Uncommitted |
| 587 | Tests and verification |
| 6085 | 2026-11-30 checkpoint — typed finite Through-ACK |
| 6228 | 2026-11-30 checkpoint — comprehensive handoff consolidation |
| 6283 | 2026-11-30 checkpoint — typed finite Finish |
| 6458 | 2026-11-30 checkpoint — signed ACK/Finish and typed finite Get |
| 6660 | 2026-11-30 checkpoint — signed Get and typed finite Cancel |
| 6865 | Signed Cancel and typed Send checkpoint — 2026-11-30 |
| 7042 | Signed Send and typed List checkpoint — 2026-11-30 |
| 7232 | Signed List and typed finite Subscribe |
| 7257 | Durable root pagination |
| 7269 | In-memory root pagination |
| 7278 | Explicit finite Job children |
| 7289 | Direct finite Jobs of a Turn |
| 7303 | Direct children of the current Agent |
| 7318 | Direct children of another live Agent |
| 7336 | Direct children of a foreign finite Job |
| 7354 | Direct children of a foreign Turn |
| 7371 | Finite-root tree listing |
| 7387 | Turn-root tree listing |
| 7404 | Agent-root tree listing |
| 7426 | Direct-child disclosure authority |
| 7445 | Turn timeline evidence |
| 7461 | Committed Turn fact lookup |
| 7479 | Fresh-cut Turn timeline order |
| 7498 | Fixed-cut Turn reference pages |
| 7516 | Single-snapshot Turn metadata |
| 7535 | Final Store Turn page disclosure |
| 7553 | Native and wire Turn timeline listing |
| 7571 | Cumulative Jobs List review |
| 7584 | Child page release fixes |
| 7600 | Signed Jobs listing checkpoint |
| 7613 | Live Store position compatibility |
| 7623 | Idle Agent status without history projection |
| 7636 | Mixed-root foreign finite Job review |
| 7652 | Exact branch activity for Agent and Turn status |
| 7659 | Exact queue attribution in Jobs status |
| 7666 | Signed Jobs status and mixed-root checkpoint |
| 7672 | Revision-wait capacity in jobs_get |
| 7680 | Settled Turn Get during an active prompt |
| 7690 | Causal cancellation and native callback expiry — 2026-12-02 |
| 7701 | Authored Tool admission foundation — 2026-12-02 |
| 7712 | Authored Tool origin in durable receipts and history — 2026-12-02 |
| 7723 | Native singleton authored Read port — 2026-12-02 |
| 7734 | Authored Tool observation and display — 2026-12-03 recovery checkpoint |

### E.2 All currently unchecked live-plan checklist items

**47 unchecked/active/blocked lines** in the live TODO at this checkpoint.
These are copied verbatim (with original line numbers) for navigation; broad gates remain open. The original live TODO, not this snapshot, owns their state.


**Uncommitted / Typed finite Through-ACK and Finish**

- [ ] Complete generic Tool invocation, callback lifetime, causal limits and wider roles; independent auxiliary selection, admitted overlap, retirement and HP-1–3 remain open. (TODO L503)

**Uncommitted / Plan and coordination**

- [ ] Reconcile implementation ownership and accepted work with the coordinator's DL-200 queue. (TODO L507)

**Uncommitted / HP-1 — Host and public contracts**

- [ ] Establish all declared public facet request/result/schema contracts, canonical references and capability/version rules. (TODO L513)
- [ ] Implement shared CallContext, original mutation/receipt/error semantics, budgets, cancellation and owner-local observation. (TODO L514)
- [ ] Extract a real create/send/inspect/cancel path and baseline typed embedded/attached operations through existing owners. (TODO L515)
- [ ] Adapt the existing caller and protocol compatibility edges without duplicate admission/runtime ownership; preserve feature cuts. (TODO L516)

**Uncommitted / HP-2 — Composition and component contracts**

- [ ] Implement normalized immutable composition, exact references, metadata prepare/get/fork/diff and native/wire preparation. (TODO L520)
- [ ] Establish typed registration/host-port contracts for every planned component family using existing R6 roles and original owners. (TODO L521)
- [ ] Define state, provenance, budget, lifecycle and version behavior, including evaluation/report/promotion and optional inference boundaries. (TODO L522)
- [ ] Add minimal composition/binding/receipt persistence with honest legacy provenance; component-specific engine tables come with their implementations. (TODO L523)
- [ ] Run the default and one independently authored native revision on new instances against the frozen installed set. (TODO L524)

**Uncommitted / HP-3 — Live runtime and integrated foundation**

- [ ] Complete atomic registry publication, expected-binding CAS and next-eligible-admission pinning. (TODO L528)
- [ ] Preserve tool/hook/continuation custody, current revocation, compatible state, retirement and original-owner recovery. (TODO L529)
- [ ] Deliver the real common path through embedded Rust, attached Rust and minimal MCP: discover/create/send/observe/cancel/prepare/inspect/activate. (TODO L530)
- [ ] Prove independent public component authoring without root-private imports, and accurate absence of optional engines. (TODO L531)
- [ ] Close the foundation gate using compiled declared contracts plus V1/V2/V7 and the existing native composition scenario. (TODO L532)

**Uncommitted / HP-4 — Client and transport expansion**

- [ ] Improve attached/native client ergonomics and expand qualified export profiles over established operations. (TODO L544)
- [ ] Add selected transport/authentication/Tasks capabilities with the same receipt, observation and cancellation behavior. (TODO L545)
- [ ] Ship examples for each supported expansion; keep lightweight clients and kernel dependency cuts intact. (TODO L546)

**Uncommitted / HP-5 — Richer context and strategy implementations**

- [ ] Implement useful projections and context recipes through established provenance, ordering and budget contracts. (TODO L550)
- [ ] Add bounded plan/work/review and delegation using existing loop/pipeline/controller/routing interfaces. (TODO L551)
- [ ] Demonstrate compatible state coexistence and original cancellation; add a deeper round policy only for a concrete unmet consumer. (TODO L552)

**Uncommitted / HP-6 — Dynamic Process runtime and TS/JS authoring**

- [ ] Implement the established successor ABI/ctx contracts and existing ABI-2 compatibility in the original Process owner. (TODO L556)
- [ ] Adapt the sealed dynamic subset into the existing atomic registry with configured reload/withdraw and native-only exclusions. (TODO L557)
- [ ] Qualify bounded calls, poison, drain and recovery using a real process; ship the TS/JS example and SDK. (TODO L558)

**Uncommitted / HP-7 — Experiment implementation**

- [ ] Implement comparison/scoring/report operations over foundation-defined contracts and original Agents/Jobs/pipelines. (TODO L564)
- [ ] Isolate mutable trial state, share budgets and preserve full coverage plus honest incomplete usage. (TODO L565)
- [ ] Add bounded experiment projections and minimal component-owned storage; recover/cancel through original execution custody. (TODO L566)

**Uncommitted / HP-8 — Bounded improvement**

- [ ] Implement an ordinary controller with explicit edit space, stopping rules and total budget using HP-7. (TODO L570)
- [ ] Apply independent evaluator/case-set/promotion policy through the foundation's activation validation boundary. (TODO L571)
- [ ] Keep expensive validation outside the lock; recheck current fences at commit and support compatible future rollback. (TODO L572)

**Uncommitted / HP-9 — Richer inference integration**

- [ ] Implement optional capability/exact-revision/continuation support over the foundation's Provider and reference contracts. (TODO L576)
- [ ] Preserve actual target identity, uncertainty, usage and original receipt custody. (TODO L577)
- [ ] Demonstrate staged AW/inference composition; qualify a live ZeroGravity endpoint only when available and authorized. (TODO L578)

**Uncommitted / HP-10 — Incremental migration and delivery**

- [ ] Migrate remaining callers and legacy data incrementally; preserve the working foundation default and normal startup. (TODO L582)
- [ ] Apply actual component migrations/adapters through their existing owners and shared compatibility rules. (TODO L583)
- [ ] Ship public examples/docs and qualify each declared product subset without waiting for all optional components. (TODO L584)
- [ ] Remove proven duplicate paths and record actual implementation results/commits; publication is separately authorized. (TODO L585)

**Tests and verification**

- [ ] **V1 Shared operations:** embedded/attached/MCP reach the same Agent/Job, receipt and cancellation semantics. (TODO L595)
- [ ] **V2 Live revision lifecycle:** R1/R2, stale CAS, exact custody, revocation and restart/unavailable dependency. (TODO L596)
- [ ] **V3 Composition and state:** public native component, provenance, bounded work, shared budget and isolated state. (TODO L597)
- [ ] **V4 Extensions:** scoped nested calls, bounded framing, forbidden re-entry, poison/reload and unknown effects. (TODO L598)
- [ ] **V5 Evaluation/promotion:** comparable cases, independent scorer, truthful coverage/usage, fresh policy/CAS and future rollback. (TODO L599)
- [ ] **V6 Inference:** ordinary provider and optional revisions, factual cancellation/usage/unknown outcomes and staged integration. (TODO L600)
- [ ] **V7 Product/efficiency:** compiled declared contracts, feature cuts, ordinary startup, public examples and targeted hot-path checks. (TODO L601)

**Agent-root tree listing**

- [ ] `scope=turns`: prove local admission order and actual inherited membership/disclosure. Native `llm.attempt_admitted` facts are useful but not complete coverage of old runs or imports. Never enumerate `1..next_turn` or equate timestamps, Agent revisions or a private node digest with public timeline identities. (TODO L7424)

**Authored Tool observation and display — 2026-12-03 recovery checkpoint**

- [ ] Before wider authored-call exposure, review the separate redacted Jobs `tool_calls` history projection in src/agent_jobs.rs and any consumer-specific disclosure contracts; it still emits flat id/name/status/provenance. Carry only authorized causal metadata; do not copy raw arguments or unrestricted source/output. Typed HTTP snapshots and headless events already retain their supported origin. Qualify opt-in host/public consumers; do not register default or broaden authority until their gates pass. (TODO L7743)
