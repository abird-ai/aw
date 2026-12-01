# AW live programmable harness — full comprehensive handoff

- Date: **2026-11-30, Asia/Singapore**
- Author: Prasanna Venkateswaran Loganathar
- Co-author: ChatGPT GPT-6 Astra Pro
- Repository: `/home/pvl/spaces/abird/src/aw`
- Branch: `main`
- Signed implementation tip: **`45913c6d1ea873e9c6b63117f56dd907744af861`**, built on the signed tree checkpoint `f9afafd`.
- Committed: finite Subscribe, cut-bound pagination, direct children, Agent, Turn and finite Job trees, and native/wire Turn timeline listing.

**Latest executable checkpoint:** [Signed Jobs listing checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md#signed-jobs-listing-checkpoint). Four implementation commits on local `main` contain the Turn timeline and all child-page review fixes. The earlier checkpoints below retain their historical scope.

**Prior timeline checkpoint:** [Native and wire Turn timeline listing](../plans/live-programmable-harness-2026-11-28/TODO.md#native-and-wire-turn-timeline-listing) (working tree on signed `f9afafd`). The original Jobs observer and registered router use the Store prepare/finish pair; real marker rewinds and empty/no-fit boundaries retain the exact caller, target and disclosure evidence. Agent timelines expose destination coordinates and only authorized original attribution, never answers or delivery credit. Earlier checkpoints below are dated.

This is the current comprehensive orientation, design synthesis and continuation
record. It carries the initial AW architecture, retained numbered-phase and
portable-runtime history, DL-150/DL-200 convergence, all 50 live-harness checkpoints,
their decisions and qualification limits, the exact preserved source slice, and
the remaining work. The complete underlying specifications and dated evidence
remain in their original owners; their exact paths are indexed below.

**Live source, actual tests and Git outrank dated prose.** This document separates
current facts, historical evidence and target contracts. A listed API, completed
subpath or passing focused test does not close its broader foundation gate.

## Contents

- [0. Current state and reading contract](#0-current-state-and-reading-contract)
- [1. Operating instructions and ownership](#1-operating-instructions-and-ownership)
- [2. Product intent and original architectural decisions](#2-product-intent-and-original-architectural-decisions)
- [3. Complete live-harness design](#3-complete-live-harness-design)
- [4. Beginning-to-current history and DL-200 continuity](#4-beginning-to-current-history-and-dl-200-continuity)
- [5. Every live-harness checkpoint](#5-every-live-harness-checkpoint)
- [6. Executable surfaces and precise limits](#6-executable-surfaces-and-precise-limits)
- [7. Versions, storage and compatibility](#7-versions-storage-and-compatibility)
- [8. Preserved uncommitted Through-ACK](#8-preserved-uncommitted-through-ack)
- [9. Validation and qualification limits](#9-validation-and-qualification-limits)
- [10. Next executable boundary: typed Finish](#10-next-executable-boundary-typed-finish)
- [11. Source map](#11-source-map)
- [12. Open work and acceptance gates](#12-open-work-and-acceptance-gates)
- [13. Recovery rules and corrected incidents](#13-recovery-rules-and-corrected-incidents)
- [14. Documentation checkpoint](#14-documentation-checkpoint)
- [15. Typed Finish continuation](#15-typed-finish-continuation)
- [16. Signed ACK/Finish and typed Get continuation](#16-signed-ackfinish-and-typed-get-continuation)
- [17. Signed Get and typed Cancel continuation](#17-signed-get-and-typed-cancel-continuation)
- [18. Signed Cancel and typed Send continuation](#18-signed-cancel-and-typed-send-continuation)
- [19. Signed Send and typed List continuation](#19-signed-send-and-typed-list-continuation)
- [Appendix A. Historical reading map](#appendix-a-historical-reading-map)
- [Appendix B. All 143 retained original-plan records](#appendix-b-all-143-retained-original-plan-records)
- [Appendix C. Exact 50-commit ledger](#appendix-c-exact-50-commit-ledger)
- [Appendix D. Preserved source identities and owned scope](#appendix-d-preserved-source-identities-and-owned-scope)

## 0. Current state and reading contract

### 0.1 Resume here

The typed finite-read operation is signed in `9db1145`, exact parent
`90c3ff9d23487b6e24e41f96de637799d7bf969b`, author time
**2026-11-30 09:56:43 +08:00**. That commit selected exactly eleven previously
validated paths; the exact tree, configured SSH signature and expected-parent
publication were verified in its implementation turn.

The next Through-ACK operation is complete at its focused checkpoint but remains
**uncommitted**. It uses original Control admission, exact `jobs_ack` authority,
the retained runtime namespace, original JobManager delivery proof/replay, and
factual post-ACK outcome handling. Its **13 distinct tests** and strict checks
passed in the preceding implementation turn. This documentation turn matched
all fourteen entry hashes and independently reviewed source/plan/Git continuity;
it did **not** rerun those runtime tests or change Rust.

Do not return to the old ordered-Hook accessor warning, empty-suffix rollback,
resolver implementation, auxiliary admission work already recorded as delivered,
or the corrected native ACK/reconciliation fixtures. Their historical records
remain; current progress is summarized in §§5–9.

### 0.2 Exact repository snapshot

| Item | Current fact |
|---|---|
| Branch / HEAD | `main` / `9db1145abcce328c48c7ade1f1046509d3d39a13` |
| Design source baseline | `a47492f45813f1e85f85e706e7f33292f0c3e6f0` |
| Design commit | `746101e2f60f14146d86f641b453b1baae848713` |
| Recorded `origin/main` | `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` |
| Local comparison | **24 ahead / 0 behind**, against that recorded ref; no remote freshness claim |
| Handoff entry | 14 owned uncommitted paths: 7 Rust + 7 docs; 12 tracked modifications, 2 new Rust files |
| After this documentation checkpoint | 16 owned uncommitted paths: 7 Rust + 9 docs; 12 tracked modifications, 4 new files |
| Owned index | Empty; unrelated staging remains opaque |
| Current code qualification | 13 distinct focused tests; strict affected libraries, feature/build/dependency cuts |
| Runtime test toolchain | Rust/Cargo 1.95.0 |
| Repository pin | Rust 1.98.1; not qualified by those results |
| Product / Store | 0.15.0 / schema 71 |
| Evidence-bearing formats | Conditional archive 5, replica 6, JSONL 2, portable AW 2; legacy absence retains prior formats |
| Harness definition | Schema 2 ordered Hooks; schema-1 identity compatibility preserved |
| Remaining owned jobs | No live owned work; the seven previous jobs are terminal and were fully read/ACKed |

Only scoped owned paths were inspected. The table is not a claim that the entire
shared worktree or global index is clean. Re-read the permitted scope before
another edit or commit.

### 0.3 Required reading order

Read relative to AW:

1. `AGENTS.md`.
2. [Plan index](../plans/README.md), then **only the active DL-200 ownership line**
   in `.agents/plans/TODO.md`.
3. This handoff, **§§0–15 first**, then Appendices A–D. The appendices retain the
   complete historical reading map, 143-file archive inventory, exact Git ledger
   and current source identities.
4. [Live-plan README](../plans/live-programmable-harness-2026-11-28/README.md).
5. Its [DESIGN](../plans/live-programmable-harness-2026-11-28/DESIGN.md),
   [IMPLEMENTATION](../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md),
   [FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md),
   [API_AND_PROTOCOLS](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md)
   and [TODO](../plans/live-programmable-harness-2026-11-28/TODO.md), including every
   relevant dated checkpoint and the current uncommitted section.
6. [AUTHORING](../plans/live-programmable-harness-2026-11-28/AUTHORING.md) and
   [LEARNING_AND_DELIVERY](../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md)
   for the complete shared contracts and independent later components.
7. Relevant DL-200 [README](../plans/dl200-unified-jobs-agent-events-2026-11-20/README.md),
   [SPEC](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md),
   [IMPLEMENTATION](../plans/dl200-unified-jobs-agent-events-2026-11-20/IMPLEMENTATION.md)
   and [TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md).
8. Actual affected source/tests, exact scoped worktree/index state and owned
   jobs. Use §§10–11 and Appendix D; change behavior only after reading its owner.

For earlier design detail, follow Appendix A into the original architecture,
accepted-history, cumulative DL-200 and relocated plan records. The
[November 29 comprehensive handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md)
is retained unchanged in this turn. Its original §§0–11 describe the
`484c75c` recovery snapshot; its later continuation block records subsequent
work. Its old “next” instructions are historical where superseded here.

Copy-ready continuation:
[AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md](AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md).

## 1. Operating instructions and ownership

### 1.1 Environment and protected work

- **dotlink---l5 only** for source authoring, repository reads/writes, Git and
  validation. Work in `/home/pvl/spaces/abird/src/aw`, existing `main`.
- No new branch or worktree; do not switch authoring to A1/X2 or recreate the
  historical `dotlink-017-mounts` checkout.
- Never list, read, write, stage, reset, stash or commit
  **`.agents/plans/ux/**`**, or inspect its staged entries.
- Preserve unrelated files and staging as opaque. Use explicit positive owned
  path lists for status, diff, index inspection and commits.
- Physical Sandbox mounts/config-v13/release behavior remain frozen. Logical
  source integration does not authorize changing physical containment.
- A user turn should be about 30 minutes, ending at a coherent checkpoint.
  Reserve time to read retained output, record exact state and hand back.
- Do not reissue a mutation after a bridge response returns a durable job handle.
  Inspect that job. Read both owned streams completely before ACK. The bridge's
  job list spans clients; never cancel or ACK another task's output.

### 1.2 Git and coordination

- Commits require a current user request and configured signing. A documentation
  handoff request does not itself request a commit.
- Verify expected parent, exact owned tree and signature. Preserve unrelated
  staging; never use an unscoped add/reset/stash to manufacture a clean tree.
- A request to commit is not permission to push. Push, tag, release, publish,
  deploy and history rewrite require their own explicit authorization.
- If using a temporary index, populate it and create the tree within one
  connector call; carry verified object IDs, not assumed temporary state.
- The root DL-200 queue line is owned by `@pvl`; only its coordinator reconciles
  it. The live-harness plan names `@chatgpt-aw-harness-design` for plan
  coordination. Ownership reconciliation remains an open queue item.
- AW numbered phases stop at 68. HP-1–10 are local packages, not Phase69 or new
  DL-200 phases. Broad unchecked gates remain unchecked despite delivered subsets.

### 1.3 Engineering and reporting

Keep Rust simple, elegant, composable and reusable. Prefer small typed values,
borrowed inputs and ordinary functions/enums/generics; dynamic dispatch belongs
at actual runtime-selected boundaries. Prepare immutable composition outside hot
execution paths, retain exact handles, and reuse original queues, indexes and
bounded pages.

Do not create another Agent, journal, Store, scheduler, authority service,
Process lifetime, Job executor or global effect ledger. Avoid speculative caches,
per-token harness metadata, universal bags of fields and test/evidence frameworks
per accessor. Test concrete failure boundaries and real public consumers.

Report actual behavior, exact paths, prior/current validation distinction,
warnings/failures, unqualified gates, HEAD/index state and any authorized Git
action separately. Correct fixtures to reflect original semantics; never weaken
authority, recovery or limits merely to make a demonstration pass.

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

## 5. Every live-harness checkpoint

There are **50 exact first-parent commits** from design commit 746101e through
signed typed read 9db1145. The first 25 were present at the original ordered-Hook
recovery; f33c8c2 and 24 later commits extend that chain. Appendix C gives every
full hash, Singapore author timestamp and subject, checked against Git.

These are historical per-checkpoint results, not reruns during this documentation
turn. Counts reuse suites; **do not sum them into a distinct global test total**.
The owning live-plan TODO retains exact commands, initial failures, corrections
and qualification limits for each row.

### 5.1 Initial design and original 25 checkpoints

| # | Commit | Delivered behavior / decision | Recorded checks |
|---:|---|---|---|
| 1 | `746101e` | Complete live-harness design, HP-1–10 and full foundation-first boundary; mature README, two architecture SVGs, CLI/SDK/MCP examples, graph-native AI-native tools and first live-programming FAQ | Documentation only: 136 local links, eight JSON examples, four Rust/seven shell syntax excerpts, two SVGs parsed/rendered/reviewed |
| 2 | `22bdf9d` | Opt-in `aw-host/service`, borrowed trusted CallContext, original Store-backed Agent list/get/edit/admission/access operations; legacy stdio delegates with existing projections | Five runtime tests; default host/minimal CLI cuts |
| 3 | `8c198be` | Native staged Input list/add/edit/delete/send through concrete original-owner ports; receipts, uncertainty and rollback retain original custody | Three tests; durable CLI compilation, strict host Clippy |
| 4 | `1d43b82` | Native creation and close through original activation/lifecycle owners; failure/replay/current revocation and actual cancellation | Two lifecycle scenarios; durable CLI/strict host checks; separate finite-Job cancellation not claimed |
| 5 | `d3bad0f` | Direct text send and exact-Turn cancel with keyed replay, transactional authority, stale-target and unresolved-control behavior | Eight focused tests |
| 6 | `d161f14` | Pure shared identities and initial control-v2 contract; typed dispatcher and attached stdio Rust client over original owners | 22 distinct tests |
| 7 | `7c0db3c` | Authorized original-operation lookup without a live execution route; preserve unresolved/uncertain receipt state | 16 |
| 8 | `aa5c4f8` | Exact authoritative Turn status, attachment, provider uncertainty and bounded retained result through native Jobs/shared/attached surfaces | 16 |
| 9 | `38172bc` | Shared enumeration, title/admission/access CAS and SDK operations; current origin/target authority; user-authorized correction of prior local commit/index incident | 17 |
| 10 | `c5c0d8e` | Canonical keyed Agent creation, shared/SDK replay and original construction/publication custody | 19 |
| 11 | `403e477` | Optional MCP tools adapter over bound Control; explicit `aw mcp serve --stdio --mcp-profile authoring`; modern/legacy MCP client paths | Ten control + three MCP tests, both-protocol lifecycle, parser and actual CLI JSON/EOF checks; no invented aggregate |
| 12 | `b26a96c` | Original root Agent Queue driver, bounded coalesced wake hints, exact-owner attach/withdraw and joined shutdown; reuse host Tokio runtime | Three existing runtime scenarios and actual CLI subprocess; exactly two deterministic local provider calls |
| 13 | `36aba2c` | Repeatable Store Agent/Turn snapshots, immutable equality cursors and bounded async watch through native/control/SDK/MCP | 21 |
| 14 | `c60ab27` | Revision-checked shared close through original bound lifecycle; entered mutation survives response loss; origin/target checks and shutdown drain | 23 |
| 15 | `e046cf4` | Bounded Input metadata/text reads and keyed add/edit/delete/send across all current adapters; scoped locators and original receipt recovery | 25 |
| 16 | `d08cdb3` | Bounded normalized composition, exact component metadata, canonical identity, Budget validation, semantic diff and frozen native custody | 21 |
| 17 | `45920cc` | Durable encrypted private candidates, metadata prepare/get/fork/diff, current creator/Project/origin authority and original keyed receipts | 25; Store 62 → 63 |
| 18 | `bc7a28a` | Exact initial native adoption, real instructions/limits, admitted-Turn association, binding reads and inert restart until exact restoration | 50; Store 63 → 64 |
| 19 | `a377bb3` | Original pipeline/retry constraints retain exact or explicitly unbound selection across steps/forks before projection and final admission | 38; Store 64 → 65 |
| 20 | `da2c480` | Routing carries retained selection into working admission; planners/child routing recheck original paid-decision source authority | 17; Store 65 → 66; initial zero-test library filter excluded |
| 21 | `3df3c2b` | Keyed expected-binding native activation over unchanged components; original work guards, historical replay, rollback and exact generation restoration | 30 |
| 22 | `3bbf770` | Configured shared/attached/MCP activation through original adopted Agent driver; conditional capability, admission mutex, bounded commands, busy refusal and replay after withdrawal | 45 |
| 23 | `10f7c98` | Atomic native ExtensionRegistry root for EventType/EventHandler/View; exact private handles, staged failure poisoning, coherent snapshots and original retirement fences | Eight |
| 24 | `bcb1dc1` | Checked snapshot-backed native preparation; exact declarations, role/schema/membership and complete coverage; retained coherent snapshot plus concrete bundle | Two extended existing integration scenarios |
| 25 | `484c75c` | HookRegistry/reader/typed keys/descriptors, immutable exact implementation revisions, same atomic root, checked resolution and actual registered Prompt Hook execution | 17: one registry + two harness scenarios + 14 SDK tests |

### 5.2 Ordered replacement through typed native read

| # | Commit | Delivered behavior / decision | Recorded checks |
|---:|---|---|---|
| 26 | `f33c8c2` | Ordered schema-2 native Hook replacement, trusted original-driver preparation resolver for shared/attached/MCP, exact routing admission; fixed prefix and unchanged dependency custody retained | Recovered 30-test slice plus focused strict feature/adapter/Store/dependency checks; exact dated TODO |
| 27 | `fa43de2` | Exact planner Hook scope bound to original parent Turn and original paid-admission evidence | Exact dated planner checkpoint |
| 28 | `dfa016a` | Reviewer, Summary and side/title exact admission plus original Hook continuation custody; Summary and auxiliary indexes in Store 67/68 | 44-test continuation checkpoint; earlier component checks retained |
| 29 | `044d82d` | Original close refuses retained Hook custody, preserves Closing/live route and current-revision retry | 5 focused tests and strict host/CLI checks |
| 30 | `f1ad21c` | Checked native State declarations retain original owner Arcs with separate interface/schema and expected semantic/scope contracts | 5 focused scenarios and feature/dependency checks |
| 31 | `c36009d` | Selected side/title Prompt suffix runs after original auxiliary intent; fixed Prompt once and immutable admitted input | 9 focused tests |
| 32 | `d0b1fd5` | Typed InstructionProgram/Input/Projection through existing Prompt Hook adapter; bounded projections preserve accepted history | 6 focused tests |
| 33 | `ac016eb` | Original pending-context capture binds exact ordered attachments, Store generation/caller/target and full-set authority through admission; BudgetJournal forwards ports | 39 focused core/Store/JSONL/native/child tests |
| 34 | `dc7dce8` | Durable prompt Context order, repetitions and explicit empty; Store 69, archive 3 and replica 4 preserve exact evidence without backfill | 51 focused tests |
| 35 | `5ee840e` | Native ContextProgram orders original authorized captured blocks; original Store capture/consume and native activation remain | 45 distinct tests |
| 36 | `51ce053` | Complete selected/discarded Context partition with original full-set authority, atomic consumption/discard and rollback | 41 distinct tests |
| 37 | `1a6063b` | Exact bounded UTF-8 prefixes and per-occurrence evidence; Store 70, archive 4, replica 5; legacy full data retained | 57 distinct tests |
| 38 | `ba2caac` | Checked native Context registrations, snapshot selection and original Agent/driver replacement; exact unchanged dependencies/handles, replay/restart/current authority | 46 distinct tests |
| 39 | `bfcb442` | Retain exact admitted Context through later authority segments; explicit Pending/Admitted Store scope and current source authority | 38 distinct tests |
| 40 | `8e8afc4` | Native LoopStrategy selects original ToolParallelism through original lifecycle/driver, with exact custody and pre-CAS validation | 27 distinct tests |
| 41 | `d3cc03a` | Checked Toolset capture from original ToolRegistry; original registration proof and complete undeclared-batch refusal before effects | 39 distinct tests |
| 42 | `d9ee39d` | Checked Route changes model on the same original authorized account/provider; aligns effective identity and next-Turn driver selection | 33 distinct tests |
| 43 | `09e2857` | Typed per-invocation Tool declaration evidence through admission/journals/recovery; Store 71, conditional archive 5/replica 6/JSONL 2/portable AW 2 | 63 distinct tests |
| 44 | `e5c25dd` | Scoped native Prompt Tool inspection with original owner/registration proof and live ToolPolicy/Envelope rereads | 13 distinct tests |
| 45 | `0897070` | Explicit optional borrowed Tool inspection forwarded to typed instruction programs | 9 distinct tests |
| 46 | `cf510a2` | Separately host-authorized monotone Prompt Tool visibility restriction before final declarations/evidence | 17 distinct tests |
| 47 | `9477781` | Read-only ToolCall/ToolResult inspection bound to actual originating invocation declarations; Prompt-only mutation | 19 distinct tests |
| 48 | `3486a5a` | Read-only ContextProgram Tool metadata under original scope/capture/admission; prospective view before Prompt masks | 12 distinct tests |
| 49 | `90c3ff9` | Original finite Job payload-read lifetime retains exact namespace/peer/producer/cancellation through waits/projection and delivery credit | 12 distinct tests |
| 50 | `9db1145` | Public typed finite read shares configured bounds, original rendering/waits, full result budget and native delivery credit with JobsTool | 16 distinct tests |

### 5.3 Current uncommitted continuation

Typed Through-ACK is the next validated source slice after row 50. Its seven Rust
paths and seven implementation-turn docs were preserved; this handoff adds two
new documents and updates navigation without changing that code. It has no
implementation commit yet. See §§8–10 and Appendix D.

The existing November 29 comprehensive continuation block and all dated plan TODO
entries retain the fuller narrative behind these rows. No old record was deleted.

## 6. Executable surfaces and precise limits

### 6.1 Shared control and native operation boundaries

The actual `aw_control::Method` enum still contains **27 methods**: 24 persistent
baseline methods plus conditional create, close and activation. In-memory hosts
omit the five durable candidate/binding methods. Advertisement follows the
actual configured capability.

| Family | Implemented shared methods / scope |
|---|---|
| Discovery | `system.describe` |
| Agent lifecycle/state | `agents.list/get/create/edit/admission/close/access.list/access.set/send` |
| Exact Turn Jobs | `jobs.get/cancel`; this is not the entire finite Jobs/output/ACK facet |
| Operations | `operations.get`, original keyed receipt and uncertainty |
| Observations | `observations.read/watch`, repeatable authorized snapshots and bounded waits |
| Staged Inputs | `inputs.list/read/add/edit/delete/send` |
| Harness metadata/binding | `harnesses.prepare/get/fork/diff/binding` |
| Activation | Conditional `harnesses.activate` through the original adopted Agent driver |

Embedded Service, control-v2 stdio, attached Rust and the explicit MCP adapter
share those operations. New typed finite read/Through-ACK live in
`aw-tools-adapter`; they do not add wire methods or complete all shared Jobs
facets. Legacy IPC/web paths are not automatically migrated by control-v2.

Trusted native preparation resolution is implemented on the original adopted
driver. Configured shared Control, attached Rust and MCP can activate supported
changed selections through that resolver and original activation/admission path.
Preparation runs outside the short commit fence; unchanged handles/dependencies
remain exact. An unadopted ordinary CLI Agent does not advertise that capability.
Self-MCP activation refuses active-Turn contention instead of waiting on itself.

Borrowed CallContext/ToolContext comes from the trusted host/original invocation;
wire input cannot mint authority. Entered mutations preserve original custody
across response loss. Keyed create preserves published facts even if activation
fails. Exact Turn cancellation, lifecycle close, output ACK and Finish are
different operations.

### 6.2 Current component implementation versus open contract

| Area | Delivered boundary | Still open |
|---|---|---|
| Harness lifecycle | Normalization, immutable private candidates, metadata prepare/get/fork/diff, snapshot-backed native preparation, adoption, keyed CAS activation, exact restart and original-driver resolution | General portable realization, complete facade/readiness contracts and independently overlapping retained closures |
| Hooks/auxiliary work | Ordered schema-2 Hooks, fixed host prefix, exact routing/planner/reviewer/Summary/side/title admission, original continuation custody, custody inspection and close refusal | Independent guardian/delegated selection; generalized continuation/state retirement and admitted overlap |
| Instructions/Context | Typed instruction projection; original pending capture; durable order/repeats/empty; selected/discarded partitions; exact bounded UTF-8 prefixes; checked native Context replacement; admitted selection retained across authority segments | Arbitrary new source lookup/editing/ranges, paid compression, new mid-Turn admission/reselection and broader independent auxiliary selection |
| Strategy | Registered native LoopStrategy selects original ToolParallelism scheduling/resource behavior | Pipeline/controller Strategy and deeper round policy for a concrete consumer |
| Toolset/declarations | Exact original ToolRegistry registration capture, checked native selection, whole undeclared-batch refusal before effects, per-invocation typed declaration evidence | General dynamic registration/replacement, wider facets, request-cache integration and retirement |
| Tool inspection/visibility | Scoped Prompt, typed instruction, ToolCall/ToolResult and ContextProgram metadata; separately authorized Prompt restriction | Generic invocation, wider role ports, callback-completion expiry and full root causal limits |
| Route | Already-authorized model selection on the same original account/provider | Cross-account/payer/executor changes, aliases, classifier policy and participant Route replacement |
| State | NativeStateKey declarations and exact application-owner Arc retention with interface/schema/semantic/scope contracts | Value operations, sequence/CAS, concrete migration, overlapping writers and retirement |
| Finite read | Signed original lifetime and public typed read | Broader Job facets and generic invocation ports |
| Through-ACK | Validated uncommitted typed/native-wire operation under original proof/owner/commit, with factual cleanup/projection errors | Typed Finish next |
| Dynamic extensions | Existing ABI-2 baseline and original Process owner | ABI-3 scoped full-duplex runtime, TS/JS SDK and wider poison/reload/expiry qualification |
| Learning/inference | Detailed shared contract, algorithm and phase design | Experiment execution/reports, improvement/promotion and richer inference implementations |

The atomic ExtensionRegistry has seven typed families: EventType, EventHandler,
View, Hook, State, ContextProgram and LoopStrategy. They share original staged
publication, coherent snapshots and private registration identities. Rejected
contributions poison a stage even if caught; unrelated publication does not
revoke a valid registration-local handle. Publication is neither activation,
authority nor dependency readiness.

Toolset capture belongs to the original ToolRegistry/ToolBindingAuthority.
Do not invent a separate ToolsetRegistry or ToolsetSpec DTO. Route uses original
ProviderAccounts; there is no ModelPool type. The unrelated awnet RouteSelection
is not this harness Route.

### 6.3 Admission, projection and retained facts

- Fixed host Hooks execute first, followed by the selected managed suffix.
  Schema-2 order is identity-bearing; schema-1 bytes/hashes remain compatible.
- Original auxiliary intent, current source/Actor authority and settlement stay
  with each routing/planner/reviewer/Summary/side/title owner. Existing exact
  auxiliary admission is delivered; independent policy-guardian/delegated
  selection remains a separate gate.
- Native Context operates on original authorized pending captures. Reordering,
  selected/discarded partitions and prefixes preserve full-set reauthorization,
  per-occurrence provenance and original atomic consumption/discard.
- Later authority segments retain the already admitted Context selection; they
  do not silently rerun preparation or consume new pending input.
- Tool declarations retain actual invocation association. Legacy absence is
  distinct from explicit empty. Evidence is not proof of model wire delivery,
  Tool dispatch, billing or permissions.
- Prompt visibility is a separately host-authorized monotone restriction. It
  does not grant Tools. ToolCall/ToolResult inspection uses actual originating
  declarations; Context inspection is prospective before Prompt masks.
- Scoped inspection does not supply generic `ctx.tools.call`, callback expiry,
  nested execution admission or complete causal limits.
- Typed State declarations retain original owners; they are not a new mutable
  State value engine. No real mutable extension-value consumer was found in the
  recorded audits; do not manufacture one to close a checklist.

### 6.4 Complete target facet inventory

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

### 6.5 Later designs that must not disappear from the handoff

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

### 7.1 Actual evolution

| Store cut | Original owner data added |
|---|---|
| 63 | Durable private harness candidates |
| 64 | Exact Agent bindings and Turn associations |
| 65 | Retained pipeline/retry harness constraints |
| 66 | Routing harness constraints |
| 67 | Summary target admission/ContextFlow indexes |
| 68 | Side/title auxiliary admission/Process recovery indexes |
| 69 | Exact ordered per-prompt ContextFlow evidence, including repeats and empty |
| 70 | Exact per-occurrence bounded Context prefixes |
| 71 | Per-invocation typed Tool declaration evidence |

Product version remains **0.15.0**. The actual Store constant is **71**.
Evidence-bearing serialization uses conditional archive v5, replica v6, JSONL v2
and portable AW v2; legacy absence retains its earlier representation.
Schema-69 ordering used archive v3/replica v4; schema-70 prefixes used archive
v4/replica v5. Reader gates preserve exact evidence and reject unsupported new
formats rather than fabricating old evidence.

Historical design prose used Store 62; AGENTS still contains an old schema-33/
JSONL-v1 overview. Those dated numbers are not instructions to migrate backwards.
Check actual source and migration parent before any future authorized schema work.

### 7.2 Definitions and evidence

Harness definition schema 2 adds ordered selected Hooks; it is separate from
Store schema. Schema 1 requires absent `hooks`; explicit empty or null is not
legacy absence. Schema 2 requires an explicit list, including an allowed empty
suffix. Fixed Hooks remain. Exact declared references, role and duplicate/size
validation still apply.

Normalized component/dependency sets are canonical; Hook invocation order stays
literal. Digest domains remain `aw.harness.definition.v1\0` and
`aw.harness.definition.v2\0`. The preserved schema-1 fixture is
`be5a6cde60c2727621c7ad7cbc58493938c902e90ef92952ed7ddad1037f7352`.

Compatibility preserves complete dependencies for unchanged components. Selected
Hook rows may enter/leave the managed union; that does not permit an unchanged
Context or other root to silently change its dependency meaning. Later supported
Context/Strategy/Toolset/Route selection uses checked original owners and the same
admission/CAS/replay rules.

Context evidence distinguishes missing legacy evidence, explicit empty,
ordered/repeated occurrences, selected/discarded inputs and exact prefixes.
Tool evidence likewise distinguishes absence and empty, retaining actual
invocation identity through admission, settlement and recovery. No backfill
invents facts absent from older records.

### 7.3 Publication and recovery

Registry generation, registration identity, implementation revision, interface
version, State schema, harness binding generation, Store position, ACL/source
generation and request/operation identity are separate. No universal clock or
automatic “latest” substitution.

A desired binding is durable selection; usability is a projection of exact
resolution/admission. If exact implementations cannot be restored, hold/refuse.
Original replay returns original facts without rewinding current installed
behavior. A component rollback does not roll back history, paid calls, external
effects or migrated state.

The current finite-read/Through-ACK work adds **no manifest, dependency, Store
migration, wire method or Process ABI change**.

## 8. Preserved uncommitted Through-ACK

### 8.1 Exact scope and public path

The seven preserved Rust files are:

| Path | Current change |
|---|---|
| `crates/aw-tools/src/filesystem/job_manager.rs` | Explicit committed-ACK cleanup outcome and focused regression |
| `crates/aw-tools-adapter/src/finite_job_ack.rs` | New public typed Through-ACK semantic leaf and shared provenance helpers |
| `crates/aw-tools-adapter/src/job_runtime.rs` | Original namespace/exact Control commit fence |
| `crates/aw-tools-adapter/src/job_tools.rs` | Three focused lifetime/outcome regressions |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | Existing wire Through-ACK delegates to the shared leaf |
| `crates/aw-tools-adapter/src/lib.rs` | Public module export |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | Actual admitted external native Control consumer |

The new request is `FiniteJobAckThrough<'a> { reference, view, through }`;
`view` uses existing OutputStream and `new(reference, through)` chooses its
natural stream. Synchronous
`JobRuntime::ack_finite_through(&ToolContext, FiniteJobAckThrough)` returns the
existing ToolOutput. Native code does not build a JSON request.

The public entry requires original factual `ToolEffect::Control`, validates
bounded reference/result budget and uses the original host. JobsTool retains
its pre-router host and delegates only the offset-present branch. A Graph-root
synthetic result cannot be acknowledged by byte offset; select exact node output.
Omitted-offset Finish remains unchanged.

### 8.2 Original control fence

The runtime captures its existing generation/host and exact permitted jobs_ack
binding before Actor/producer callbacks. That peer grant is independent of
jobs_read and the wrapper's own grant.

The commit order is:

1. Original ToolBindingAuthority revalidates and serializes the exact binding.
2. Original Actor `with_peer_tool_commit` supplies the current Envelope fence.
3. Try the original runtime state lock; **do not wait** under authority.
4. Recheck exact generation, host Arc, scope and original execution owner.
5. Check invocation and causal cancellation immediately before manager entry.
6. Hold the runtime state guard through the original JobManager mutation.

The nonblocking state acquisition avoids inversion with existing Graph admission,
which can hold runtime state while checking authority. Contention is a proven
pre-effect Conflict. Proven namespace/cancellation refusal retains its original
error even if a faulty host gate subsequently fails.

Producer proof remains the original **preflight**, not a newly atomic producer
grant conjunction. No broader atomic producer-fencing claim belongs to this slice.
Closing does not erase retained output or independently disallow its inspection/
acknowledgment under current authority.

### 8.3 Delivery, replay and factual outcomes

JobManager remains the sole owner of exact OutputOwner, contiguous delivered
prefix, explicit zero-byte delivery, monotonic acknowledgment, idempotent replay
and journal/transition fences. Reading never ACKs. Revoking jobs_read does not
erase delivered proof or revoke the independent Control right to acknowledge it.

`acknowledge_delivered_output` originally updated the logical owner watermark
before `maybe_release`. Physical cleanup could then fail. The new
`Error::OutputAckCommitted(OutputAck)` records that factual commitment rather
than allowing the adapter to misreport a proven no-effect denial.

| Outcome | Current response meaning |
|---|---|
| Invalid owner/proof/offset | Refusal before logical ACK |
| Manager transition busy | Conflict before effect |
| Journal effect unknown | Conflict; reconcile original effect |
| Logical ACK succeeds, cleanup fails | Transport explicitly says ACK committed and cleanup failed |
| ACK succeeds, receipt/provenance/whole-result budget fails | Transport explicitly says ACK committed and receipt unavailable |
| Faulty Actor gate fails after manager entry | Transport preserves uncertainty; inspect original owner |
| Exact unchanged ACK replay | Original manager's unchanged receipt; no second replay ledger |

The Send/Cancel/Subscribe replay ledger is not the ACK owner. Do not add a new
ledger for typed extraction or automatically retry an uncertain/committed error.

### 8.4 Relationship to the signed finite read

`90c3ff9` introduced internal JobPayloadRead retaining original namespace,
exact jobs_read binding, producer proof and cancellation through waits/projection.
`9db1145` exposes FiniteJobRead/JobReadEncoding plus existing
OutputPosition/OutputStream through `JobRuntime::read_finite`.

The signed operation shares reference/profile/page/wait/Tail/Graph rules,
original rendering/waits, whole-output budget and final delivery credit with
JobsTool. Success means bytes delivered to that native caller; it is not later
model-disclosure proof. Signed finite-read source and its native test are
unchanged by Through-ACK and this documentation turn.

### 8.5 Real native consumer and corrected fixtures

The external native test uses public APIs and actual `Agent::prompt` dispatch.
A source-bearing ToolStarted is acknowledged before the custom Control Tool
enters. The 512-byte registered ceiling bounds the read and credited raw prefix.

It verifies no automatic ACK, refusal for a Read-effect context, refusal beyond
delivered proof, partial ACK, unchanged replay, ACK with jobs_read revoked,
independent jobs_ack refusal and fresh-grant recovery. It inspects original
manager state without replacing the mutation owner.

Interrupted Control conservatively triggers the Agent's original reconciliation
requirement. The final fixture first proves the watermark did not move, then
calls journaled `Agent::acknowledge_reconciliation(note)`, verifies the note,
and resumes with fresh jobs_ack authority. The original gate was not relaxed.

The initial projection-failure fixture incorrectly used a one-byte budget,
which correctly refused before mutation. Its corrected valid 512-byte budget
cannot fit mandatory provenance from bounded original Agent handles. It proves
the logical ACK advanced, then uses a sufficient 4096-byte budget for replay.
No production limit changed.

## 9. Validation and qualification limits

### 9.1 What was executed, and when

The preceding implementation checkpoint executed **13 distinct tests**, all
passing after the documented fixture corrections. This documentation turn
revalidated exact source hashes, Git/metadata and documentation continuity;
**runtime tests were not rerun** because Rust is unchanged.

| Group | Distinct tests |
|---|---:|
| Original manager: cleanup after ACK, delivered-prefix proof, journal uncertainty | 3 |
| New adapter: namespace/cancellation, exact regrant, post-ACK factual outcomes | 3 |
| Existing Control policy/revocation/Actor uncertainty regressions | 3 |
| Legacy start/list/get/output/ACK/cancel/restart | 1 |
| Existing skipped-node Finish while sibling runs | 1 |
| Public native ACK and signed finite-read consumers | 2 |
| Total for this source checkpoint | **13** |

Exact focused tests:

- `filesystem::job_manager::tests::delivered_ack_cleanup_failure_preserves_committed_owner_watermark`
- `filesystem::job_manager::tests::tail_peek_cannot_ack_unread_prefix_and_forward_paging_recovers`
- `filesystem::job_manager::tests::journal_unknown_fences_both_output_ack_paths_before_release`
- `job_tools::tests::finite_ack_commit_rejects_cancelled_and_replaced_scopes`
- `job_tools::tests::finite_ack_keeps_exact_peer_grant_across_preflight_regrant`
- `job_tools::tests::finite_ack_post_commit_failures_preserve_factual_watermark`
- `job_tools::tests::job_control_commit_orders_exact_policy_revocation_and_rejects_stale_grant`
- `job_tools::tests::control_gate_failing_after_effect_reports_uncertain_not_denied`
- `job_tools::tests::live_envelope_independently_gates_finite_read_and_ack`
- `job_tools::tests::job_controls_cover_start_list_get_output_ack_cancel_and_restart`
- `job_tools::tests::skipped_node_read_does_not_wait_for_sibling`
- `admitted_native_ack_uses_original_credit_and_independent_control_authority`
- `admitted_native_reader_uses_original_job_authority_budget_and_credit`

The exact implementation-turn commands/results and initial failures are retained
in the latest dated [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md).
Do not add historical counts across revisions; those suites overlap.

### 9.2 Executed command shapes

These are the previous source checkpoint's command families, not a request to
rerun all of them for documentation:

```sh
cargo test -p aw-tools --no-default-features --features rw,async,durable,batch --lib --locked --offline <exact-manager-test> -- --exact --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_ack_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline <exact-existing-test> -- --exact --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-tools --no-default-features --features rw,async,durable,batch --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-tools --no-default-features --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

The placeholders mean substitute a listed exact name; they are not literal shell
arguments. On this NixOS host shell fixtures use `AW_BASH` set to the installed
executable returned by `shutil.which("bash")`. Do not weaken fixtures or hardcode
a nonexistent `/bin/bash`. The observed implementation-turn executable was
`/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash`;
resolve it again if the environment changes.

Formatting uses edition 2021 and explicit owned roots, with
`--config skip_children=true` to prevent recursive formatting of unrelated
modules. The initial recursive invocation introduced no extra tracked adapter
source diffs; subsequent formatting was scoped.

### 9.3 Features and dependency cuts

Strict adapter and aw-tools Clippy passed with warnings denied. Minimal aw-tools,
default/minimal CLI and kernel alloc passed. Minimal CLI retains only existing
`configured_agent_options` and `local_provider_account` dead-code warnings.

| Cut | Unique package names | Required absences verified |
|---|---:|---|
| aw-host, no defaults + harness | 94 | aw-store, rusqlite, libsqlite3-sys |
| aw-cli, no defaults + minimal | 249 | aw-store, rusqlite, libsqlite3-sys |
| aw-agent-kernel, no defaults + alloc | 1 | Above plus tokio, aw-agent-core |

Counts derive from normal-edge `cargo tree` with locked/offline resolution.
They are narrow dependency checks, not performance evidence or an installed
engine claim.

### 9.4 Owned job custody

The implementation turn fully consumed stdout/stderr and ACKed these seven jobs:

- `3febe062-5cb6-433d-b3fa-4b8eb064683b` — signed typed-read commit.
- `57943549-2fdb-4940-ba0f-fb1952b7a6fd` — three manager tests.
- `f685141b-5f5c-491a-a34b-1079304eb61f` — first native ACK fixture failure; native read passed.
- `fdb78e00-1617-444f-b373-7772259a42c0` — initial projection fixture failure; other Control tests passed.
- `e7a9de45-9e1f-48b8-a5f4-16efa7e9ba9b` — corrected native ACK passed.
- `b53700bc-5049-445b-948d-0508c0fa50bc` — corrected adapter tests and strict/build checks passed.
- `b8c6b608-f597-409c-996e-4a1c7ba4e0dd` — unchanged Finish regression passed.

The handoff-turn job inventory found all seven terminal. No new runtime test job
was launched. Do not reread or ACK unrelated bridge jobs.

### 9.5 Explicit limits

Installed Rust/Cargo **1.95.0** was used. Pinned Rust 1.98.1, pinned Nix,
whole workspace, Windows/native embedded/platform matrix, physical descendant
containment and broad throughput/latency qualification remain untested by this
slice. No fresh broad Store-suite pass is claimed.

The historical broad Store run at `5941d9f9` recorded 272/277 passing:
Agent-state, principal-group migration, remote-start migration and two remote-view
tests failed then. The Agent-state fixture was subsequently corrected in
`38172bc` and its named test passed again in `c60ab27`. The remaining four
are historical observations, not freshly reproduced current failures:

- `principal_groups::tests::v38_to_v39_backfills_domain_user_principals_without_changing_handles`
- `remote_start::tests::v35_open_migrates_legacy_remote_start_and_agent_exposure_indexes`
- `remote_view::tests::remote_view_grant_is_reconnectable_only_for_exact_read_identity`
- `remote_view::tests::remote_view_v34_to_v35_migration_preserves_store_identity`

Revisit them only when a concrete broader gate requires it. Focused passes do not
close HP-1–3 or V1–V7.

## 10. Next executable boundary: typed Finish

First revalidate the preserved source hashes, scoped diff and owned jobs.
If they match this checkpoint, retain its 13-test qualification; do not repeat
speculative fixes. Commit only if the receiving user requests a commit.

Then qualify and extract **typed Finish** through the original owner:

| Entry point | What to inspect |
|---|---|
| `JobsKind::Ack` in `jobs_tools.rs` | Omitted-offset branch and existing wire validation/receipt/provenance |
| `JobRuntime::with_control_commit` | Current Finish authority fence |
| `JobRuntime::with_finite_ack_commit` | Reusable namespace/cancellation/Control behavior where semantics match |
| `JobManager::finish_output_for_owner` | All-target validation, logical completion, physical cleanup and replay |

**Finish is an explicit Control release of unread retained output.** It is not
a loop of Through-ACK calls and must not acquire delivered-prefix requirements
that belong to Through-ACK.

Preserve these existing semantics:

1. Root Finish covers streams in the same Job, not independent child Jobs.
2. Exposure, journal certainty and known-terminal target state are validated.
3. Stable node/stream handles are collected and locked in order.
4. Every writer-finished condition and exact owner lease is validated before
   any logical acknowledgment.
5. All logical watermarks advance before physical cleanup.
6. Empty settled Skip with omitted view is an idempotent unchanged/released
   result; an explicitly nonexistent stream refuses.
7. Owner replay, current authority and original reconciliation remain original.

The next concrete gaps are known: Finish still uses the old helper without the
new namespace/cancellation commit fence, and physical cleanup can fail after
logical completion—potentially after some streams released. Its current broad
adapter denial and later Limit/Protocol projection errors must not imply proven
no effect. Preserve logical facts and uncertainty without a new ledger, generic
manager or widened grant.

Use focused original tests where affected:

- `terminal_graph_with_unknown_node_preserves_known_results_and_blocks_root_finish`
- `terminal_skipped_node_without_stream_has_idempotent_noop_finish`
- `fully_settled_heterogeneous_graph_remains_mixed_and_allows_explicit_finish`
- `process_tail_is_aggregate_and_quick_finish_waits_for_settlement_and_every_owner`
- `journal_unknown_fences_both_output_ack_paths_before_release`
- Adapter `skipped_node_read_does_not_wait_for_sibling`

Qualify one real public native Control consumer through original Agent admission,
the meaningful pre-effect refusals, post-logical cleanup/projection facts and
replay. Broaden tests only for a concrete remaining risk. Do not weaken journaled
reconciliation or claim callback expiry/generic nested invocation from this API.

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

## 12. Open work and acceptance gates

### 12.1 Current executable order

1. Preserve/revalidate the current Through-ACK checkpoint; commit only on request.
2. Implement the separate typed Finish boundary in §10.
3. Continue useful typed native operation/host-port consumers through original
   owners, without implying generic invocation or callback expiry already exists.
4. Complete the remaining declared foundation contracts and integrated exit.
   Select concrete consumers instead of manufacturing fake State/request-cache
   users or adding broad abstractions solely to close checkboxes.
5. Reconcile accepted work with the coordinator's DL-200 queue; do not edit its
   ownership/completion state unilaterally.

This is the next executable boundary, not permission to skip any unfinished
qualification in a subsequently changed source snapshot.

### 12.2 Foundation gaps retained explicitly

| Gate | Work still required |
|---|---|
| Full shared contract coverage | Every declared facet/reference/request/result/bounded schema/capability/version and owner mapping |
| Native invocation ports | Generic `ctx.tools.call`, complete registered/callable/visible facets, wider roles, original nested admission |
| Invocation lifetime | Callback-completion expiry, root causal budgets/deadlines/cancellation and safe Process-facing scopes |
| Context | Broader sources/transforms, paid compression, new mid-Turn admission/reselection and independent auxiliary selection |
| Strategy/Route | Pipeline/controller Strategy; broader account/payer/executor/classifier/participant Route semantics |
| State | Real value consumer, typed reads/writes/sequence/CAS, recovery/migration, isolated generations and old-writer compatibility |
| Coexistence/retirement | Independently admitted old/new closures, continuations, same-name Tool identity and generalized component/State retirement |
| Auxiliary work | Independent policy-guardian/delegated selection beyond the delivered exact original admissions |
| Registry/lifecycle | Remaining families/ports and complete lifecycle supervision without weakening SourceDriver/Vault maintenance |
| Client/API migration | Full bound facade, additional qualified transports/profiles/auth/Tasks and incremental legacy caller migration |
| Dynamic/learning/inference | ABI 3 and TS/JS runtime, experiments/reports, bounded improvement/promotion, richer optional inference implementations |
| Foundation exit | V1/V2/V7 plus native composition from V3, independent public authoring, truthful optional absence, ordinary startup and dependency cuts |

An unchecked aggregate item does not mean every subpath is absent. For example,
native create/send/inspect/cancel and configured activation already execute;
the incomplete gate is their complete shared-contract/integrated-foundation scope.

### 12.3 Seven integrated verification scenarios

| Gate | Required property |
|---|---|
| V1 Shared operations | Embedded/attached/MCP consumers use the same original Agent/Job/receipt/cancellation owners |
| V2 Live revision lifecycle | Retained R1, next eligible R2, stale CAS, exact custody, revocation, restart and unavailable dependencies |
| V3 Composition and State | Public native component, authorized provenance, bounded delegated work, shared budgets and isolated mutable state |
| V4 Dynamic extensions | Scoped calls, frame/deadline bounds, forbidden re-entry, poison/reload/drain and unknown effects |
| V5 Evaluation/promotion | Comparable cases/baseline, independent scorer, honest denominators/usage, current policy/CAS and compatible future rollback |
| V6 Inference | Ordinary provider compatibility, optional exact identity/capabilities, cancellation/usage/unknowns and staged integration |
| V7 Product/efficiency | Compiled declared contracts, dependency cuts, ordinary startup, usable public examples and targeted efficiency |

M1 requires the executable common substrate **and** complete declared boundaries.
V4–V6 qualify optional implementations when delivered. Do not mark HP-1–3 or the
entire V1–V7 matrix complete from the focused current tests.

### 12.4 Independent historical gates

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

## 13. Recovery rules and corrected incidents

### 13.1 Ordered-Hook recovery is historical, resolved work

At `484c75c`, sixteen Rust paths held ordered schema-2 Hook replacement and
thirty focused recovery tests passed. The earlier empty-suffix rollback conflict
did not reproduce. Original union-of-selected-Hook compatibility preserved exact
unchanged dependencies and passed R1 → revised/reordered R2 → empty suffix →
rollback → historical replay → exact restart.

The unused `PreparedHarness::ordered_hooks` accessor feature boundary and
remaining strict adapter/Store/dependency checks were completed with the trusted
original-driver resolver and routing admission in `f33c8c2`. Do not repeat a
speculative fix or weaken CAS/admission/dependency checks. The missing old
intermediate failing source/log does not license inventing its cause.

### 13.2 Git incident and exact-path discipline

An earlier temporary index did not survive across connector calls, causing an
empty-tree commit `39190abd…`. The user explicitly authorized its expected-old-ref
correction to signed `aa5c4f8…`; the plan records restoration of seventeen owned
index entries while preserving files and unrelated staging.

That historical authorization does not authorize another rewrite. Populate a
temporary index and create its tree within one connector call; verify the exact
path set, expected parent and signature. Carry only verified object IDs across
calls, then advance only owned real-index entries. Never disable signing.

### 13.3 Read and ACK fixture lessons

Signed finite-read qualification corrected two fixture assumptions: revoked
execution creates original Interrupted/no-output/failed-Turn facts, and AW
configuration may narrow its built-in wait ceiling but not widen it. The final
2,000 ms read profile rejects 2,001 ms; no runtime limit changed.

Through-ACK qualification corrected the original interrupted-Control
reconciliation requirement and an invalid one-byte budget (§8.5). Preserve
those original semantics when testing Finish. Explicit observed no-effect
inspection does not authorize silently clearing the journaled recovery gate.

### 13.4 Historical evidence is not current failure or universal success

Retain exact failed-run/corrected-run records in TODO. Do not conceal fixture
corrections, count zero-test filters as passes, sum overlapping suites, call a
partial run a workspace pass, or turn a historical broad-suite failure into a
freshly reproduced defect. Missing evidence remains missing.

## 14. Documentation checkpoint

This turn fulfills a comprehensive handoff request. It adds the November 30
comprehensive document and next-agent prompt, updates CURRENT_HANDOFF and the
live-plan navigation/TODO, and places a forwarding note in the November 29 prompt.
It changes **documentation only**. The old comprehensive document, its historical
map and all seven preserved Rust files remain byte-for-byte unchanged from entry.

Continuity checks:

- All fourteen entry hashes match the preceding Through-ACK checkpoint.
- Current HEAD/branch/upstream comparison and empty owned index match.
- The fifty-row first-parent ledger matches every full hash, order, Singapore
  author timestamp and subject. All fifty commit objects have SSH signature
  headers; this is not a fresh cryptographic verification of every signature.
- The previous comprehensive document's 218 local links / 201 unique targets
  resolve. Its archive inventory exactly covers all 143 retained Markdown files.
- The three historical replacement Git objects in Appendix A exist.
- Final documentation validation passed across all six changed documents:
  **307 Markdown links**, including **255** in this comprehensive handoff,
  resolve with valid internal/cross-file anchors. Markdown fences, final
  newlines and new-file whitespace pass; exact source identities, the declared
  sixteen-path scope, empty owned index and scoped Git whitespace pass.
- Source runtime tests are carried forward from the unchanged thirteen-test
  checkpoint; this documentation turn does not claim a rerun.

The final owned scope is sixteen paths: the seven preserved Rust files and nine
documentation files in Appendix D. Twelve are tracked modifications; four are
new files. Owned index remains empty; no commit/fetch/push/tag/release/deploy or
history rewrite occurred. Reserved UX/staging, unrelated work and the frozen
physical Sandbox remain untouched.

The retained source/specification network is the complete available project
record, not a claim to recovered verbatim conversations or unavailable
pre-rewrite material. Preserve the explicit completeness limits in Appendix A.

## 15. Typed Finish continuation

This historical Finish implementation checkpoint superseded its entry snapshot's
next-step and source-hash statements without discarding their evidence. Entry
revalidation matched all seven Rust hashes in Appendix D, the sixteen-path owned
scope and empty owned index. HEAD and recorded origin/main remain unchanged.

### 15.1 Implemented boundary

- Public FiniteJobFinish and JobRuntime::finish_finite use the original admitted
  Control context and independent exact jobs_ack authority. Native callers pass
  typed borrowed values; the wire omitted-offset branch delegates with its
  original pre-router host. No new wire method or ledger.
- Finish releases unread known-terminal output. It never acquires Through-ACK's
  delivery-proof requirement. The original owner retains same-Job scope, stable
  stream locking, every target's known-terminal/writer/owner validation and
  empty-Skip replay; explicit nonexistent streams still refuse.
- Both modes reuse with_finite_ack_commit: original exact grant/Actor gate,
  nonblocking runtime state, generation/host/scope/execution owner and invocation/
  causal cancellation through manager entry. The old with_control_commit is
  removed; its original policy/fault-gate tests now use the production helper.
- Finish additionally refuses an in-flight original journal transition, including
  a sibling transition while the selected node is terminal. Unknown remains held.
- All logical watermarks precede physical cleanup. OutputAckCommitted now also
  records Finish cleanup failure, including partial physical release. Later
  receipt/provenance/complete-result errors report committed Finish; faulty
  post-entry gates retain uncertainty. Original owner replay remains authoritative.
- Producer proof remains preflight. No broader atomic producer-authority fence,
  generic invocation, callback expiry or root causal-limit completion is claimed.

### 15.2 Qualification and exact state

**23 distinct focused tests passed:** nine manager tests, eleven adapter library
regressions and three public native consumers. Seven are new Finish scenarios.
The native Finish test uses actual Agent admission/ToolStarted, unread retained
output without jobs_read, independent jobs_ack refusal, original journaled
reconciliation after inspection, fresh grant, bounded provenance and replay.

The first adapter run passed the new scenarios but found an old direct fixture
using Unknown rather than the admitted Control effect and expecting the wrapper's
old flattened denial. The fixture now uses Control and the original Actor-gate
error; the direct skipped-node fixture was likewise corrected. Production
permission, reconciliation and result-limit rules were not weakened.

Strict adapter and aw-tools Clippy passed. Minimal aw-tools, default/minimal CLI
and kernel alloc checks passed on Rust/Cargo 1.95.0; minimal CLI retains only the
two existing dead-code warnings. Prior dependency-tree cuts 94/249/1 are retained
evidence, not reruns. Manifests/lock/toolchain and signed finite-read source/test
match HEAD. Pinned 1.98.1 and wider workspace/platform/performance gates remain open.

The exact commands, all seven final source hashes and three fully consumed/ACKed
jobs are in the latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md).
No owned jobs remain live or unacknowledged. Scope stays exactly Appendix D.2's
sixteen paths: seven Rust plus nine docs, twelve tracked modifications and four
new files; owned index remains empty. This turn changes six Rust files and seven
docs within that existing scope. The November 29 comprehensive/prompt and lib.rs
remain unchanged from entry.

Main remains `9db1145abcce328c48c7ade1f1046509d3d39a13`, parent
`90c3ff9d23487b6e24e41f96de637799d7bf969b`, **24 ahead / 0 behind** recorded
origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No commit, fetch,
push, tag, publication, deployment, history rewrite, new branch or worktree.
Reserved UX/staging, unrelated work and the physical Sandbox remain untouched.

### 15.3 Continue from here

Revalidate this checkpoint's exact scope, then select the next concrete original-
owner operation or actual native host-port consumer from the foundation queue.
The plan prescribes no mandatory next leaf after Finish. Do not repeat Finish,
Through-ACK or the resolved ordered-Hook/accessor/rollback/resolver work.

Generic invocation, Hook/Context execution ports, callback-completion expiry,
root causal limits, broader Route/Strategy/State, independent auxiliary selection,
admitted old/new overlap, continuation/State retirement and full HP-1–3/V1–V7
remain open. DL-200 SPEC §27.5's delivered-only shorthand is historical relative
to the explicit unread Finish contract. Coordinator reconciliation remains open;
its root queue and plan were not modified.

## 16. Signed ACK/Finish and typed Get continuation

This historical Get checkpoint superseded sections 0–15. Appendices A–D retain
their dated entry/historical evidence; this section and the latest live-plan TODO
govern current source identities and continuation.

### 16.1 User-authorized signed commit

The exact sixteen-path Through-ACK/Finish checkpoint was revalidated and signed
as `e434b0fc76889a5681f6aa24311e670e3e1f5d79`,
`feat(jobs): expose typed finite output acknowledgment`, at
**2026-11-30 11:21:05 +08:00**. Exact parent:
`9db1145abcce328c48c7ade1f1046509d3d39a13`; tree:
`3b71160ab75c4305d2f16e95491377682b960308`.

Configured SSH signing succeeded. The configured allowed-signers file was absent,
so verification used a temporary file containing the existing configured signing
public key and principal; Git configuration was unchanged. Signature, exact parent,
exact tree and exact sixteen-path set were verified before atomic main publication.
Only those real index entries were advanced; unrelated staging stayed opaque.
The original fifty-commit ledger remains unchanged; this is its next signed
continuation, not a rewritten historical entry.

### 16.2 Implemented native Get boundary

- Public FiniteJobGet/JobRuntime::get_finite share finite status rendering, original
  node/root settlement waits and bounded optional Process tails with JobsTool.
  Agent/Turn routing stays at the wire edge, retaining the original captured host.
- Exact jobs_get Read authority, original generation/host/scope/execution owner and
  both cancellation sources are retained across waits and projection. Regrant and
  A→B→A cannot revive an old observation. Cancelling Get does not cancel the Job.
- Metadata does not require jobs_read or producer payload authority; closing
  inspection remains available. An admitted Control consumer can compose Get.
- Optional tails retain original jobs_read before waiting. Default denial stays
  metadata plus tail=denied; explicit unauthorized tails refuse. Tails neither
  certify a delivered prefix nor acknowledge any bytes.
- Final combined status/tail Actor authority follows payload callbacks; subsequent
  exact binding/scope checks are callback-free. Custom gates must support the
  conjunction for tails; metadata-only reads retain ordinary Read gating. The
  default tail can fall back to metadata if conjunction is unsupported.
- Producer proof stays preflight. No broad atomic producer-authority or delivery
  fence is claimed. Original journal uncertainty, same-node waits, profile limits,
  provenance, tail markers and complete-result budgets remain.
- The admitted native Finish consumer now waits through typed Get with tail=0,
  proves zero delivery credit, and retains original journaled reconciliation after
  independent Get or ACK denial. Signed ACK/Finish manager semantics are unchanged.

### 16.3 Executed qualification and exact scope

**20 distinct focused tests passed:** seven new status lifetime/Get cases, three
preserved payload-lifetime cases, seven existing wait/tail/catalog/journal/Control
regressions, and three public native read/ACK/Finish consumers. The custom-gate case
was rerun after adding metadata/default-tail/explicit-tail compatibility coverage.
Strict adapter Clippy and default/minimal CLI checks passed on Rust/Cargo 1.95.0.
Minimal CLI retains only configured_agent_options/local_provider_account warnings.

The first test launch omitted the fixture-required AW_BASH; rerunning with its
existing installed path passed. The first budget fixture used a ceiling below the
original 512-byte minimum; it now uses long original provenance and valid 512/4096
ceilings. Review also caught and closed the cross-callback Actor Envelope gap
before qualification. Production limits and original authority were not relaxed.

Prior aw-tools Clippy, minimal aw-tools, kernel alloc and dependency cuts 94/249/1
are retained evidence, not rerun here. Manifests/lock/toolchain, manager and typed
ACK/read production source match signed HEAD. Pinned 1.98.1 and broader platform/
workspace/performance gates remain unqualified.

Current HEAD remains e434b0f on main, **25 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. The new uncommitted scope is
**13 paths: six Rust plus seven docs; twelve tracked modifications and one new
Rust file; owned index empty**. The latest TODO lists all paths, six source hashes,
commands and six terminal, fully consumed/ACKed durable jobs. No fetch, push,
second commit, tag, deployment, history rewrite, new branch or worktree occurred.
Reserved UX/staging, unrelated work and the frozen physical Sandbox remain opaque.

### 16.4 Next boundary

Revalidate the latest TODO's exact thirteen-path scope and source hashes. Typed
Get is the current qualified uncommitted slice. Preserve signed Through-ACK and
Finish, original reconciliation, fixed Hooks first, exact unchanged dependencies,
original CAS/replay/current authority and prompt self-MCP busy refusal.

Choose the next concrete original-owner operation or actual native host consumer
from the foundation queue. Typed Cancel needs a separate audit of original replay,
target resolution, runner cancellation and factual unknown outcomes; no Cancel
extraction or generic invocation is implemented by this checkpoint.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Commit only on a current user request, with configured signing and exact owned
scope. This continuation record is not a new commit or push authorization.

## 17. Signed Get and typed Cancel continuation

This is the latest executable checkpoint. Earlier sections and Appendices A–D
retain their historical evidence; §17 and the latest live-plan TODO govern current
source identities, qualification and continuation.

### 17.1 User-authorized commit

The exact thirteen-path typed Get checkpoint and all six source hashes matched.
It was signed and verified as
`60a28403b798a2e40e42decefbbf1098bb649b8a`,
`feat(jobs): expose typed finite status through the original owner`,
at **2026-11-30 11:45:11 +08:00**.

Exact parent: `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.
Exact tree: `e7804f9936db996f022d18f34c063f25f22d337b`.
Configured SSH signing was preserved. Verification used a temporary file with the
existing configured public key/principal; Git configuration stayed unchanged.
Exact tree/parent/path verification preceded atomic main publication. Only the
thirteen owned index entries advanced; other staging remained opaque.

### 17.2 Implemented native Cancel boundary

- Borrowed FiniteJobCancel and JobRuntime::cancel_finite share original finite
  cancellation with the model branch. Agent/Turn routing stays at its existing edge.
- Original Pending/Ready/Unknown replay and claim-before-resolution order remain.
  Wire fingerprints retain literal references and omitted-versus-null revisions;
  native None means omitted rev. Moved private helpers reuse the same owner.
- Original exact jobs_cancel Control and namespace/host/generation/execution owner
  are captured before Actor/router callbacks and async control-queue preparation.
  Both invocation and causal cancellation refuse queued effects.
- Authority/Actor commit uses nonblocking original runtime and transition guards
  to avoid lock inversion. Original revision validation/reservation and manager
  intent remain; the original selected runner token signals after successful intent.
- Cancel requires no payload/producer grant, never grants output delivery credit
  and never ACKs/releases output. Intent does not assert terminal settlement.
- Post-reservation failures are uncertain. Known committed intent followed by
  snapshot/projection failure retains a factual compact Ready receipt; such static
  facts remain replayable after Job-row expiry under current original Control.
  Ordinary receipts still reauthorize the stored target. Faulty post-entry gates
  retain Unknown; original Interrupted Control reconciliation remains.
- Signed Through-ACK/Finish/Get/Read behavior and original owners remain. No
  manager, dependency, schema, ABI or generic invocation mechanism is added.

### 17.3 Qualification, corrections and scope

**26 distinct focused tests passed:** eight new Cancel library tests, ten retained
Get/status/payload-lifetime tests, four original cancellation/control-replay tests,
and four admitted public native consumers. Nine tests are new including the
admitted native Cancel scenario. Strict adapter Clippy and default/minimal CLI
checks pass; minimal retains its two existing dead-code warnings.

The first native fixture timed out because it emitted only eight bytes while
keeping stdout open. Original Process capture flushes its short tail at EOF; the
fixture now closes stdout after printing while keeping the Process running.
The deadline and production buffering were unchanged. Review also closed and
tested exact grant retention across router fallback and factual Ready replay
after row expiry. No production limit or authority rule was relaxed.

Prior aw-tools Clippy, minimal aw-tools, kernel alloc and dependency cuts 94/249/1
remain retained evidence. Manifests/lock/toolchain, original manager, and signed
typed ACK/Get/Read production modules are unchanged. Rust/Cargo 1.95.0; pinned 1.98.1
and wider workspace/platform/performance remain unqualified.

Main remains 60a2840, **26 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. Current uncommitted scope:
**15 paths: eight Rust + seven docs, thirteen tracked modifications and two new
Rust modules, empty owned index**. Latest TODO records all paths, eight source
hashes, commands and six terminal, fully consumed/ACKed durable jobs.
No fetch/push, second commit, branch/worktree or history rewrite. Reserved UX,
unrelated staging/work and the frozen physical Sandbox remain untouched.

### 17.4 Next boundary

Revalidate the exact latest scope/hashes. Typed Cancel is the current qualified
uncommitted slice; preserve its exact captured scope, replay and factual outcomes.
Then select another concrete original-owner operation or actual native consumer.
Finite Send is a candidate only after auditing JobsKind::Send and
JobHost::send_process_input: retain original control replay, optional revision,
Process stdin ownership, partial/uncertain write outcomes and current independent
Control authority. Do not assume the Cancel fence makes async stdin writes atomic.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Fixed Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and self-MCP busy refusal remain. A new commit still needs a current
user request; this record supplies no push/deploy authorization.


## 18. Signed Cancel and typed Send continuation

This is the retained Send implementation checkpoint. Its dated evidence remains;
§19 and the latest live-plan TODO govern current work.

### 18.1 User-authorized commit

The prior fifteen-path Cancel checkpoint and all eight source hashes matched.
The user-authorized commit is `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`,
`feat(jobs): expose typed finite cancellation through the original owner`,
at **2026-11-30 12:20:37 +08:00**.

Exact parent: `60a28403b798a2e40e42decefbbf1098bb649b8a`.
Exact tree: `2db2ce222aa5b5c460c56a4a344927e32a85c900`.
Configured SSH signing was preserved. Signature verification used the existing
configured public key/principal in a temporary allowed-signers file; Git config
was unchanged. Exact tree/parent/path and source checks preceded atomic main
publication. Only the fifteen owned real-index entries advanced. Unrelated
staging remained opaque. No fetch or push occurred.

### 18.2 Implemented boundary

- Public borrowed FiniteJobSend/FiniteJobInput and JobRuntime::send_finite share
  finite Text/EOF with JobsKind::Send. Process roots map to node 1; explicit
  interactive nodes retain their owner. Graph roots refuse before mode validation.
  Text is bounded to 64 KiB; empty text is distinct from EOF. Native mode is Auto.
- Original control replay retains Pending/Ready/Unknown, literal request identity
  and canonical target. Lookup precedes resolution/admission. Native input/ref/rev
  serialization matches the existing wire hash; raw null/omitted/mode distinctions
  remain at the wire edge. Agent routing remains at its original owner.
- Exact jobs_send Control, independent process.input capability and original
  namespace/generation/host/owner/cancellation are captured before router callbacks
  and async waits. One original authority publication guard checks both grants
  plus the original node Tool; original Actor and nonblocking state/transition/
  input-registry guards fence revision reservation and same-endpoint handoff.
- Original Process queue reservation is inert and cancellable before commit.
  Its synchronous permit sends the original command/reply; the original Process
  alone writes stdin or closes it. No authority/runtime guard crosses an await.
  The original async control queue remains held during the response wait.
- Handoff is fenced; OS writes can partially complete. Producer runtime proof
  remains preflight, and no broader atomic shell-runtime fence is claimed.
  Post-handoff errors/interruption, including InputClosed, remain Transport/Unknown.
  An available factual Process reply wins over subsequent queue-owner closure;
  an Actor gate error after handoff cannot discard that reply.
- Successful input plus later status/provenance/budget failure stores factual
  committed Ready output. Static completion survives row expiry under current
  original scope/authority. Interrupted Control still needs original journaled
  host reconciliation. No input ledger, output read grant, delivery credit, ACK
  or output release is introduced.

### 18.3 Executed qualification and corrections

**25 distinct focused tests passed (12 new):** four original-queue preparation/
owner-loss tests; two mixed Tool/capability authority tests; four grouped Send
tests; one adapter error-boundary test; eight preserved Cancel tests; the original
stdin-boundary test; and five admitted native consumers across finite_job_ack and
finite_job_read. The latter includes the new admitted native Text/replay/EOF
consumer with jobs_read/jobs_ack absent. Grouped Send cases cover exact regrant,
queued invocation/causal cancellation, Pending replay, revision and UTF-8 bounds,
native/wire identity, Process node/Graph root behavior, factual projection and
Actor-gate failures, and post-handoff cancellation/Unknown with exactly one write.

Strict Clippy passed for aw-agent-core, aw-process and aw-tools-adapter libraries
with no default features and -D warnings. Default and minimal CLI checks passed;
minimal retains only configured_agent_options/local_provider_account warnings.
Rust/Cargo 1.95.0 were re-read. Pinned 1.98.1 remains unqualified.

The initial Process test exposed a real receiver-loss hang: an owned permit could
outlive the receiver, while another sender retained an undeliverable reply. The
receipt now observes the original sender's closed signal and prioritizes an
already available owner response. The cancelled initial job was consumed/ACKed;
all four Process tests then passed. An unused extraction import was removed.
Review also corrected discarded factual replies after Actor gate return failure
and restored Graph/kind validation before finite mode refusal. Final focused and
strict checks passed after those corrections; no authority or output limit relaxed.

Prior strict aw-tools/minimal aw-tools/kernel alloc and dependency cuts 94/249/1
remain retained evidence, not reruns. Manifests, lock/toolchain, original manager
and signed finite Read/Through-ACK/Finish/Get/Cancel modules remain unchanged.
Broader workspace/platform/performance and pinned-toolchain qualification stay open.

### 18.4 Exact Git state, scope and continuation

HEAD is `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f` on main, **27 ahead / 0 behind**
recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
Typed Send is qualified and uncommitted: **17 paths, ten Rust + seven docs;
sixteen tracked modifications, one new Rust module, empty owned index**.
All six owned durable jobs are terminal, fully consumed and ACKed. No owned job
remains live. Exact source identities and job IDs are in the latest plan TODO.
No fetch/push, second commit, tag/release/deployment, new branch/worktree or history
rewrite. Unrelated work/staging stays opaque; reserved UX and physical Sandbox
remain untouched. Historical Appendices A–D and November 29 handoffs are preserved.

Revalidate this exact Send slice before the next commit or continuation. Preserve
its queue handoff/response distinction, exact captured grants/namespace, original
replay and factual versus uncertain outcomes. Preserve all signed finite operations
and original reconciliation. Select the next concrete original-owner operation or
actual native consumer from the foundation queue; Send is not a generic execution port.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and active-Turn self-MCP busy refusal remain. Commit only on a current
user request with configured signing, expected parent and exact owned paths.


## 19. Signed Send and typed List continuation

This is the current executable checkpoint. Sections 0–18 and Appendices A–D
retain their dated history; §19 and the latest live-plan TODO govern current work.

### 19.1 User-authorized commit

The prior seventeen-path Send checkpoint and all ten source hashes matched.
The user-authorized commit is `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b`,
`feat(jobs): expose typed finite input through the original owner`,
at **2026-11-30 12:53:05 +08:00** (Git records 04:53:05Z).

Exact parent: `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`.
Exact tree: `7e88527b7b059f5445fdd66edc52ad7d68f82f78`.
Configured SSH signing was preserved. The existing configured public key/principal
verified the signature through a temporary allowed-signers file without changing
Git configuration. Exact parent/tree/path and unchanged source checks preceded
atomic main publication. Only the seventeen owned real-index entries advanced;
unrelated staging remained opaque. No fetch or push occurred.

### 19.2 Implemented boundary

- Public borrowed `JobsList<'a> { cursor, limit }` and
  `JobRuntime::list_jobs(&ToolContext, request)` share unified exposed-root listing
  with JobsKind::List. The wire edge passes its already captured original host.
  Defaults remain min(20, configured ceiling); cursors remain opaque and bounded.
- `JobListRead` captures independent exact jobs_list Read, original generation,
  host, namespace and execution owner before router callbacks. It checks the
  original Actor gate and exact binding before and after each awaited list/get,
  observes invocation and causal cancellation promptly, and checks before output.
  Metadata needs no jobs_get/jobs_read/jobs_ack or producer payload grant.
- One retained original AgentJobRouter supplies mixed Store ordering and each
  Agent's current owner projection/ACL checks. The finite fallback retains the
  original ExposureIndex, cursor encoding/MAC and ownership. No second index,
  ledger, scheduler, all-owner atomic snapshot or new authority owner is added.
- Each original root now carries its own continuation position. Whole content
  bytes include provenance and continuation; a non-fitting row stays ahead of the
  returned cursor, including on the final fetched page. With no consumed position,
  an oversized first live row yields Limit. Known expired/unexposed roots advance; inaccessible mixed
  references retain their original non-disclosing skip behavior. Unexpected
  manager failures remain errors through the narrow listing lookup.
- A finite row's later provenance Limit stops before that row while retaining
  fitting earlier rows. A failed projection rechecks the original manager so
  retention between status/provenance reads consumes only known missing output.
  Legacy JobHost::list_jobs and the general reference resolver are unchanged.
- Listing grants no payload bytes, delivered-prefix credit, ACK, release or
  Process effect. Signed Read/Through-ACK/Finish/Get/Cancel/Send and original
  Interrupted Control reconciliation remain intact.

### 19.3 Executed qualification and corrections

**17 distinct focused tests passed (eight new):** five grouped typed List tests;
one host cursor/retirement/reference test; three original exposure-index tests;
one original limit/schema test; five admitted native consumers in finite_job_ack;
one admitted native read consumer; and one new real Store-backed mixed consumer.

The 512-byte adapter consumer proves exact jobs_list-only authority, complete
newest-first pages and untouched payload/credit/ACK. The durable consumer uses
the actual SessionStore, AW Router, Agent and Store journal; its 1024-byte bound
accommodates original canonical identity and cursor size. It observes Agent B,
finite Job, Agent A in original publication order, including idle/running current
Agent status, and restores the successful native Read from the original journal.
Grouped tests cover exact grant revoke/regrant, namespace A→B→A, parked router
list/get, both cancellation sources, final-page truncation, unavailable roots,
oversized first/later rows and native/wire parity.

Strict adapter library Clippy with -D warnings and default/minimal CLI checks
passed. Minimal retains only configured_agent_options/local_provider_account
warnings. Rust/Cargo 1.95.0 were re-read; pinned 1.98.1 remains unqualified.

The initial adapter consumer incorrectly expected a denial error receipt. An
entered Read returning Err is recorded by the original Agent as Interrupted with
no output, unlike a known Control refusal receipt. Its fixture now exposes roots
in a completed prior Turn and derives expected refs from original AuditJournal
receipts, preserving failed-Turn context rules and no Read reconciliation.
Extraction-only unused import/budget warnings were removed. Review closed the
later-row Limit and status/provenance retirement gaps, preserved unexpected owner
errors, and retained the wire edge's original host. Final qualification passed
after these corrections; no output ceiling or authority requirement was relaxed.

Prior Send-specific queue/core/Process tests, strict aw-tools/minimal aw-tools,
kernel alloc and dependency cuts 94/249/1 remain retained evidence, not reruns.
Manifests, lock/toolchain, original manager, core/Process and signed finite operation
modules are unchanged. Wider workspace/platform/performance qualification remains
open.

### 19.4 Exact Git state, scope and continuation

HEAD is `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b` on main, **28 ahead / 0 behind**
recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
Typed List is qualified and uncommitted: **16 paths, nine Rust + seven docs;
fourteen tracked modifications, two new files, empty owned index**.
All five owned durable jobs are terminal, fully consumed and ACKed. No owned job
remains live. Exact source identities and job IDs are in the latest plan TODO.
No second commit, fetch/push, tag/release/deployment, new branch/worktree or history
rewrite. Unrelated work/staging stays opaque; reserved UX and physical Sandbox
remain untouched. Historical Appendices A–D and November 29 handoffs are preserved.

First revalidate this exact List slice. Its delivered contract is exposed roots
with cursor/limit. DL-200 ref/scope=children|tree|turns selection, publication
high-water snapshots, Store restore fencing and full tuple/ancestor migration
remain open; no atomic multi-owner or final combined ACL snapshot is claimed.

The next bounded candidate is typed finite Subscribe through the original
JobHost::subscribe_finite/SourceEventBook owner. Qualify original canonical rules,
host-minted recipient, exact jobs_subscribe Control and namespace/cancellation
through commit, producer preflight and existing replay before extracting it.
The source audit identified a pre-recipient denial replay case requiring a test:
the Ready branch expects recipient fields even when an earlier denial had none.
Wake-recipient minting persists original Store admission; claim-before-mint and
admitted Control order therefore matter. Preserve canonical event-order/Auto/rev
replay normalization and the original stored recipient, source-book generation,
terminal checkpoint and later receiver ACL/Input admission. Qualify lock order:
the existing blocking subscribe method calls producer authority while holding
transition custody, so do not wrap it blindly in new authority/runtime guards.
Use original preflight plus compatible nonblocking commit composition; preserve
factual installed/cleared generation after later projection failure. Do not claim
an atomic Store/JobHost transaction or broader producer fence. Keep this separate
from generic events_subscribe, event registries and dispatch ports.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and active-Turn self-MCP busy refusal remain. Commit only on a current
user request with configured signing, expected parent and exact owned paths.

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

## Appendix C. Exact 50-commit ledger

All fifty rows below match the actual first-parent sequence from the design base
a47492f exclusive through current HEAD 9db1145 inclusive. Full hashes, subjects,
order and author timestamps were checked; times are Asia/Singapore.
Every commit object has an SSH signature header. This metadata audit does not
claim a fresh cryptographic verification of every historical signature. The
latest exact signature verification is recorded in its implementation checkpoint.

| Commit | Author time, Singapore | Subject |
|---|---|---|
| `746101e2f60f14146d86f641b453b1baae848713` | 2026-11-28 16:26:37 +08:00 | docs: design live programmable harness and refresh README |
| `22bdf9d05df480a1c9fdc9562d5f3890ce18e9ad` | 2026-11-28 17:16:11 +08:00 | feat(host): expose native Agent state service |
| `8c198bebff543394724c4098c9330af506de7505` | 2026-11-28 17:38:42 +08:00 | feat(host): share staged input execution with native service |
| `1d43b82fa9c7bba54600600cc46dc973ff45fed4` | 2026-11-28 17:58:01 +08:00 | feat(host): share Agent creation and close with native service |
| `d3bad0f1b3b3a2fcca03b30e64f52f3f43842767` | 2026-11-28 18:25:38 +08:00 | feat(host): add direct submission and exact Turn cancellation |
| `d161f14b2cf9d719c88d25999e6ab90c35e5cb3a` | 2026-11-28 19:08:24 +08:00 | feat(control): add shared contracts and typed stdio client |
| `7c0db3c78385a449d9dd33d9775f2bf6a887eedd` | 2026-11-28 19:30:25 +08:00 | feat(control): add read-only original operation lookup |
| `aa5c4f8ec6d0de086a86186d3198da9ac133ef66` | 2026-11-28 20:02:52 +08:00 | feat(control): expose authoritative Turn result observation |
| `38172bcd0be10b471041723331b77c30d2760cbc` | 2026-11-28 20:17:39 +08:00 | feat(control): expose Agent state and access management |
| `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69` | 2026-11-28 20:37:47 +08:00 | feat(control): add keyed Agent creation and recovery |
| `403e477cc432d29ba18506658165f8dfc7bbfcb5` | 2026-11-28 21:11:22 +08:00 | feat(mcp): serve the shared AW control surface |
| `b26a96c99b0c958c01e6a4228fe7f97d6ed44a42` | 2026-11-28 21:44:17 +08:00 | feat(host): drive the bound Agent queue with joined shutdown |
| `36aba2cdcea41f7e456bb5dc930de7133871e67b` | 2026-11-28 22:14:25 +08:00 | feat(observation): expose repeatable Agent and Turn snapshots |
| `c60ab272b14cdb7d753d5cd39804c7cdb08306f4` | 2026-11-28 22:32:53 +08:00 | feat(control): expose original Agent close across SDK and MCP |
| `e046cf42890fdf5196d2818831d22541d321880d` | 2026-11-28 23:20:36 +08:00 | feat(inputs): expose bounded staged Inputs across SDK and MCP |
| `d08cdb3babd5182952d02811849dfef904f57bdf` | 2026-11-28 23:43:00 +08:00 | feat(harness): normalize composition and retain frozen native bindings |
| `45920cc6f222e2c159754ef0cc630504871f606d` | 2026-11-29 00:14:48 +08:00 | feat(harness): persist private candidates across native SDK and MCP |
| `bc7a28a8b40b6edfe974d6737d59b43ff3ea9324` | 2026-11-29 00:41:30 +08:00 | feat(harness): adopt frozen native composition at original Turn admission |
| `a377bb36ee1cf3cc8f0398a1e4d375cb509dc711` | 2026-11-29 01:29:49 +08:00 | feat(harness): retain original pipeline and retry constraints |
| `da2c48060a1dbef682e422c5e9559d490779b6e2` | 2026-11-29 02:04:58 +08:00 | feat(harness): retain routing and paid-decision source authority |
| `3df3c2bd587f9914e65d98972e7ef1a55287d1ce` | 2026-11-29 02:35:43 +08:00 | feat(harness): activate compatible native revisions with binding CAS |
| `3bbf77029fe6c257769e71ac54270caff8171e7e` | 2026-11-29 02:55:02 +08:00 | feat(harness): expose native activation through the original driver |
| `10f7c9828913659e83f70bb335111b30e8be832d` | 2026-11-29 03:20:43 +08:00 | feat(extensions): publish typed native definitions atomically |
| `bcb1dc1e346a43ecbe274c8ab932052db2ac5abe` | 2026-11-29 03:33:53 +08:00 | feat(harness): prepare native components from coherent snapshots |
| `484c75ccfd0423397211f28f6edbddc17f3053f8` | 2026-11-29 03:56:07 +08:00 | feat(hooks): register exact native revisions for harness composition |
| `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` | 2026-11-29 12:12:25 +08:00 | feat(harness): activate ordered native hooks and capture routing admission |
| `fa43de26c3f57bad5912e1d1059cd4555182ad02` | 2026-11-29 12:33:35 +08:00 | feat(harness): capture exact planner hook admission |
| `dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9` | 2026-11-29 17:46:41 +08:00 | feat(harness): retain auxiliary admission and hook custody |
| `044d82d575064e0e5b6a45b24578a2cf0a6a69f7` | 2026-11-29 18:08:08 +08:00 | fix(lifecycle): refuse close with retained hook custody |
| `f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c` | 2026-11-29 18:34:25 +08:00 | feat(harness): resolve checked native state owners |
| `c36009d031015c3aa643f92ebe0982fe274a0149` | 2026-11-29 18:57:14 +08:00 | feat(harness): inherit selected auxiliary prompt hooks |
| `d0b1fd5a25843b7bf2970bdd6652c7adb06f912e` | 2026-11-29 19:28:33 +08:00 | feat(harness): add typed native instruction programs |
| `ac016eb867112b4249c229fafc6a59b581e552b6` | 2026-11-29 20:00:11 +08:00 | feat(context): bind pending blocks to original turn admission |
| `dc7dce8db1887997fd617de75c443ce0fdb3124f` | 2026-11-29 20:22:29 +08:00 | feat(context): preserve original prompt projection order |
| `5ee840e123c73789c845aba665c86ca2ce4c80ba` | 2026-11-29 20:49:03 +08:00 | feat(context): execute native pending context ordering |
| `51ce053729da8b50e1f6f09a9dd0e90f88f7df95` | 2026-11-29 21:07:06 +08:00 | feat(context): admit explicit context selection and discard |
| `1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c` | 2026-11-29 21:44:56 +08:00 | feat(context): preserve exact native context prefixes |
| `ba2caacaf780c252dd297707d017601aacafbe85` | 2026-11-29 22:56:45 +08:00 | feat(harness): activate checked native context selections |
| `bfcb44277c048c33077f0996fe457eb2cdfead7d` | 2026-11-29 23:34:26 +08:00 | fix(context): retain admitted selection across authority segments |
| `8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637` | 2026-11-30 00:03:31 +08:00 | feat(harness): activate native loop scheduling strategies |
| `d3cc03a42a24c44316e7c0451acb62d376182cb5` | 2026-11-30 00:30:22 +08:00 | feat(harness): activate checked native toolset selections |
| `d9ee39dd8ce0b320247452573a79fc2403fa9b2d` | 2026-11-30 01:27:38 +08:00 | feat(harness): activate same-account native route selections |
| `09e28578038ca82dde1eab6493f304fdb2388fdb` | 2026-11-30 02:08:33 +08:00 | feat(harness): retain typed tool declaration evidence |
| `e5c25ddee14d43f6e86a03859944221e30165495` | 2026-11-30 02:41:47 +08:00 | feat(harness): expose scoped native tool inspection |
| `08970703e95431b8c262431ffa5d11589de02976` | 2026-11-30 03:11:26 +08:00 | feat(harness): expose scoped tools to instruction programs |
| `cf510a25f01dc11dc2587a932a051582eb5b7e4e` | 2026-11-30 03:39:00 +08:00 | feat(harness): restrict native prompt tool visibility |
| `9477781d702d843212f96758ccfbcc6ca8508109` | 2026-11-30 04:12:27 +08:00 | feat(harness): inspect tools in native tool callbacks |
| `3486a5affa91b9c6a8b657d1aee9619b68c76faf` | 2026-11-30 04:42:29 +08:00 | feat(harness): expose scoped tools to context programs |
| `90c3ff9d23487b6e24e41f96de637799d7bf969b` | 2026-11-30 08:36:00 +08:00 | fix(jobs): retain exact payload read lifetime |
| `9db1145abcce328c48c7ade1f1046509d3d39a13` | 2026-11-30 09:56:43 +08:00 | feat(jobs): expose typed finite reads through the original owner |

## Appendix D. Preserved source identities and owned scope

### D.1 Source SHA-256 at this handoff

These seven hashes match the executed thirteen-test source checkpoint and were
rechecked during the documentation turn. They identify the preserved files;
they do not substitute for tests after later semantic changes.

| Path, relative to AW | SHA-256 |
|---|---|
| `crates/aw-tools/src/filesystem/job_manager.rs` | `3425dfb3bd64dbb191c76aba6af761d4c59a2b4c87b2957dd8c3e2103eb74103` |
| `crates/aw-tools-adapter/src/finite_job_ack.rs` | `06862f2cee1b0c382ea1a728d5552a948225eaf9c2b973c84e02471e51b0d349` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `286f2364b0fd50ab390d46f6b388103a2a0f1ef4a0fee20472f96f8ad369c862` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `49c060370eca4cbf9fe1501208f6cfce19e81afc5b269e912b76bbd91d5f9391` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `c322043eaaed61f18347ca4bef9ac868968f73959cecad27be3421b947d0a8d5` |
| `crates/aw-tools-adapter/src/lib.rs` | `75353ec033600c54469e07181cde7ff0832b9108474fcd2422b36f8035a1bb6b` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `c62f5e669a0771ccf5e15973003ba20e14e85f186258042f8a47238bd26de36e` |

### D.2 Exact future owned commit scope

No commit is requested by this handoff. If a later user requests one, revalidate
HEAD, file hashes, scoped diff and index first; use exact owned paths and configured
signing. Do not include unrelated work merely because it shares the checkout.

```text
crates/aw-tools/src/filesystem/job_manager.rs
crates/aw-tools-adapter/src/finite_job_ack.rs
crates/aw-tools-adapter/src/job_runtime.rs
crates/aw-tools-adapter/src/job_tools.rs
crates/aw-tools-adapter/src/jobs_tools.rs
crates/aw-tools-adapter/src/lib.rs
crates/aw-tools-adapter/tests/finite_job_ack.rs
.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md
.agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-29.md
.agents/docs/CURRENT_HANDOFF.md
.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md
.agents/plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md
.agents/plans/live-programmable-harness-2026-11-28/README.md
.agents/plans/live-programmable-harness-2026-11-28/TODO.md
.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md
.agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md
```

This is sixteen paths: seven Rust and nine documentation files. The new files are
finite_job_ack.rs, tests/finite_job_ack.rs, and the two November 30 handoff files.
The other twelve are tracked modifications; all owned index entries are empty.

### D.3 Historical preservation proof

The November 29 comprehensive file remains unchanged from this turn's entry:

- SHA-256: `092d1f36c22965fac93be3294b53d0e6b132e6dee57ae5e1b0de0cca768aa26f`.
- Its original §12-through-Appendix-A block remains **25,616 bytes** with SHA-256
  `959a35e3be0d4e8e834a96f80b684a0bc7eaba3aaf114f2544889ae5dc712cc8`.

Appendices A/B above carry the same complete historical navigation/inventory with
current local section labels. The original dated reconciliation is still present
in the unchanged older file. No history was silently replaced or discarded.
