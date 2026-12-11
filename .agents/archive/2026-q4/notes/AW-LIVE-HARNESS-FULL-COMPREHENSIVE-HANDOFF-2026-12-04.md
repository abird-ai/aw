# AW comprehensive handoff — 2026-12-04

**Published implementation checkpoint:** `d906d5db3f55e31f8a75786b9e1e63e7e7100392` on `origin/main`. The approved fast-forward was `8c9434c..d906d5d` (76 commits); the remote tip was verified after the push. This was a source push, not a release, deployment or approval for another push. The checkout had unrelated staged/unstaged work; it was not part of the push. Do not assume a clean index.

**Resume decision:** keep working on the live-programmability foundations (HP‑1–3). One frozen installation now resolves multiple exact revisions through the original driver. The next proposed slice is independent selection for the **policy-admission guardian**, not another revision registry. The full foundation, optional engines, and external gates are **not** complete.

**How to use this file:** read the next three sections, then [what to do next](#what-to-do-next). Use the [plan map](#plan-map-and-unfinished-work) before choosing a different task. The [commit index](#complete-commit-index) records every retained commit, including docs, fixture fixes and intermediate decisions. Read an earlier volume or individual commit when its boundary is relevant; do not spend a turn replaying the entire history. The [starting prompt](#starting-prompt) is ready to copy. No prior chat, private transcript, build log or temporary file is required.

## Read first

1. [AGENTS.md](../../../../AGENTS.md), then the [plan rules](../../../plans/README.md) and [coordination queue](../../../plans/TODO.md). The queue assigns ownership; it is not a current product capability matrix. The live-harness plan supplies portions of DL‑200, not a new numbered global phase. Do not silently reconcile other owners’ plans.
2. [Harness brief](../../../plans/live-programmable-harness-2026-11-28/README.md) → [design and decisions](../../../plans/live-programmable-harness-2026-11-28/DESIGN.md) → [dependency/milestone map](../../../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md). Read the [foundation contracts](../../../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md), [API/protocol spec](../../../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md) and [live TODO](../../../plans/live-programmable-harness-2026-11-28/TODO.md) for the selected boundary. In the TODO start at **Uncommitted** and **Tests and verification**, not its last line. Recent results are grouped under V1/V2/V3/V7, above much older chronology.
3. Read the relevant original owner and its existing consumer test. Live source, reachable commits and executed results outrank old handoff prose. In particular, earlier volumes saying “local only”, “recover the uncommitted files”, “implement typed Read next”, or “the driver cannot activate” do **not** describe this checkpoint. Never use stale recovery or index-repair recipes on this checkout.
4. Work in the existing `/home/pvl/spaces/abird/src/aw` `main` checkout on L5; the project’s remote authoring convention is `dotlink---l5` only, not A1/X2. Do not list, read, alter, stage or inspect staging for `.agents/plans/ux/`. Inspect only the relevant named paths. Preserve unrelated working files **and** index entries even if their bytes differ from HEAD. No broad `git add`, reset, stash or checkout over them. Recheck `git rev-parse HEAD` before work; sign only owned changes with the expected parent. No force-push, tag, deploy, release or future push without fresh explicit human authorization for that set.

## What is being built, and why

AW is the **harness you can program live**: a human, Rust client, or authorized Agent via MCP can inspect and revise how an Agent works between Turns. A running operation retains the behavior it actually admitted; it does not gain permanent access to the data or payer it used at admission. AW owns behavior, coordination, context, tools and the agent environment. ZeroGravity owns inference execution; dotlink is a consumer/peer for shared tool and Process connectivity. Neither is a substitute AW runtime. The product [README](../../../../README.md) is the intended experience; illustrative fluent APIs are not proof of shipping capabilities.

| Design decision | Consequence for new work |
|---|---|
| One execution owner | One Agent, TurnMachine, ToolRegistry, ToolPolicy and immutable TurnJournal. Runtime, Actor, Message and Envelope are the four primitives; Hooks use `Next`/`Defer`. A Turn is an admitted user cycle, potentially with several paid invocations. A Job, a Process and a PTY have distinct original owners. Don’t start a second scheduler, journal or replay ledger. |
| Separate identity from authority | Domain → Workspace → Session remains the broader user/storage model. Agent refs are public collaboration/ACL/history scopes. Actor, principal, source, execution site/effect, account, payer, credential custodian, inference executor and writer epoch are distinct. A candidate digest, a registration, an old disclosure or possession of a handle is not a grant. Revalidate at actual disclosure, dispatch and publication. |
| Immutable evidence; honest recovery | Journal intent before model/Tool effects. Preserve the factual paid result and usage even if attachment fails or delivery is revoked. Replay looks up original custody; unknown, interrupted, cancelled and never-started are different. A missing fact is not permission to execute again. Keep provider-private reasoning and credentials private. |
| Small revision lifecycle | Edit a local draft → normalize/prepare an immutable private candidate → inspect/fork/diff → resolve native dependencies without effects → activate with an expected-binding compare-and-set → pin at the next eligible admission. No persistent draft manager. A rollback changes future behavior; it does not undo effects or migrate State. Workflow/retry constraints and original operation custody still apply. |
| Exact references | Role, owner, ID, implementation revision and contract version identify a pin. Data schema, account grant revision, registry publication generation, Store position and Agent binding generation are not substitutes. Prepare can say *unavailable*; never resolve “latest”, silently fall back to another model, or advertise an absent engine as running. |
| Share code, not permissions | One native operation supplies embedded Rust, attached Rust and explicitly enabled MCP where implemented. No implicit listener/model/Tool grant. Preserve minimal/stateless and `no_std`/`alloc` cuts. Borrow typed inputs, move owned values, share immutable handles, keep serialization at real boundaries. Optimize an evident hot path if the simpler design permits it; no per-token graph scans or duplicate validators for convenience. |
| Recovery and disclosure keep their owners | Store service has the exclusive `owner.lock`; trusted direct access is explicit. Never remove locks, copy raw WAL, bypass quarantine, or activate old Queue effects as recovery. Source View is not provider release, declassification or export permission. Physical descendant containment is not proved by leader exit, logical cancellation or an idle Agent. |

Start with the [architecture](../../../docs/ARCHITECTURE.md), [domain model](../../../docs/DOMAIN-MODEL.md), [four primitives](../../../docs/RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [Hooks/trust](../../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), [context provenance](../../../docs/CONTEXT-FLOW.md), [local owner](../../../docs/LOCAL-OWNER.md), [State](../../../docs/STATE.md), [sources](../../../docs/SOURCES.md) and [credential placement](../../../docs/CREDENTIAL-PLACEMENT.md). The original storage tradeoffs are in [database architecture](../../../docs/DATABASE-ARCHITECTURE.md) and refinements [V2.1](../../../docs/DATABASE-DESIGN-REFINEMENT-V2.1.md) / [V2.2](../../../docs/DATABASE-DESIGN-REFINEMENT-V2.2.md); [retry/recovery](../../../docs/LLM-RETRY-RECOVERY.md), [local protocol](../../../docs/LOCAL-PROTOCOL.md), [device protocol](../../../docs/DEVICE-PROTOCOL.md), [team protocol](../../../docs/TEAM-PROTOCOL.md) and [fleets](../../../docs/FLEETS.md) cover the independent boundaries.

## How the design reached this checkpoint

| Era | Work delivered or deliberately deferred | Where the original detail lives |
|---|---|---|
| Rebuilt beginning → accepted `47ee8a0` | Typed Agent/Tool loop and storage; Workspace/Git/PTY/web surfaces; authenticated local, team and device execution; bounded context; Domain/Fleet identity, QUIC routes, semantic sync/failover and writer epochs; encrypted auth, materialized context, CLI, collaboration, pipelines, planner/guardian, bounded delegation, presentation and skill bundles. Phases 64/65 (indexing/LSP) parked; phase numbering stops at 68. R/E tracks explored provider/MCP/portable parity, `no_std`/WASM/libc-free and C ABI. AW‑P6 tightened authority, encrypted Input, receipts, backup, quarantine and nonexecuting reconciliation. Acceptance applies to verified work, not every proposed gate. | [Original roadmap](../docs/ROADMAP.md), [P6 master](../plans/AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md), [accepted record](../plans/phases-0-68-source-checkpoint-2026-10-18.md), [October synthesis](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md). |
| October → Nov 14 | Workspace Views project existing owners without retargeting the active Agent. DL‑150 shared filesystem tools retained exact roots/site/effects. Graph execution, stable Job refs, retained streams and ACK, typed control/wakes and Agent history/Jobs converged. Agent is the continuing envelope; a finite Job’s output remains with its producer. | [Workspace record](WORKSPACE-VIEWS-UX-COMPREHENSIVE-HANDOFF-2026-11-14.md), [DL‑150](../../../plans/dotlink-tool-port/README.md), [operations/transcript](../../../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/README.md), [Job control/wake](../../../plans/ai-native-job-control-wake-2026-11-10/README.md), [unified Jobs design](../../../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/DESIGN.md), [Nov 14 closeout](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md). |
| Nov 15–20 | Shared Job page/output/grep semantics, configurable toolset factory, receipt metadata and stop provenance; AW–dotlink convergence on one Process/Job/Task ownership model. Physical Sandbox/mount/config-v13 work deliberately separated. | [Nov 15 synthesis](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [tools checkpoint](../../../docs/AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md), [0.17 convergence](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md), [Nov 20 bridge](../../../docs/AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md). |
| DL‑200 R1–R6 → Nov 27 | Sealed Agent/Jobs/Events vocabulary. Owner/Fact/Operation/Projection/Cursor/Scope are responsibilities, **not** six managers. Phase 0/0B shared Process/Occupancy, replay and disclosure; Phase 1 Agent identity/ACL/history/Inputs; Phase 2 source-first Events, handlers and same-Store delivery; Phase 3 source/checkpoint/construction, logical Sandbox, Vault, protected inheritance and conservative maintenance. `d511720` qualified same-native-type SourceDriver compatibility, `bf6792a` source-free participant admission, `a47492f` protected inherited context. This does not close physical authority, cross-type replacement or broader disclosure. | [R1–R5 decisions](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md), [sealed spec](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md) §§30–32, [implementation](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/IMPLEMENTATION.md), [Phase 1](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md), [cumulative Phase 3 record](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md). |
| Nov 28–29, `746101e` onward | Foundation plan and original-owner Service extraction. Agents/Inputs/send/exact cancel, receipt lookup, results and observations → control-v2, attached stdio Rust and explicit MCP. Bound root Queue driver has joined shutdown. Normalized definitions, private candidate custody, exact Turn/pipeline/retry/routing attribution, then native activation through the original driver. Staged root publication; ordered Hooks and typed Context/Strategy/Toolset/Route selection; auxiliary admission and continuation custody. | [Nov 29 recovery and design](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md), [Nov 30 synthesis](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md), [foundation as built](../../../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md). |
| Nov 30–Dec 2, through `2075a07` | Native finite reads, ACK/Finish/Get/Cancel/Send, List and subscription retained original authorization, output credit and replay. Hierarchical Jobs roots/pages recheck ancestors and original host; Turn timelines use a fixed publication cut and proven membership, not timestamps or enumeration. Exact branch/Turn status, cancellation, callback expiry, authored Tool admission and durable origin; first borrowed native Read port. | [Turn timeline spec](../../../plans/live-programmable-harness-2026-11-28/TURN_TIMELINE.md), [Dec 3 comprehensive volume](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md) §§4–9 and Appendices C–E. |

**Surviving history, not invented evidence.** The [historical reading map](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md#appendix-a-historical-reading-map) and [original-plan catalog](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md#appendix-b-all-143-retained-original-plan-records) link all **143** retained Markdown records (142 standalone, one nested): 60 numbered-phase, 47 AW‑P6, 24 portable/parity/CLI, 7 post-phase and 5 other records. Appendix A also indexes the individual DL‑200 daily volumes and superseded file objects. Early [HANDOFF.md](HANDOFF.md) has pre-relocation links; use Appendix B, not the obsolete paths. No standalone records were retained for phases 0, 1, 3–10 or 29; their surviving design is in the October synthesis/roadmap and, for 29, the [semantic handoff notes](PHASE19-23-CONTINUATION-STATUS.md). No located pre-rewrite bundle or verbatim chat is implied. The chronology below covers **reachable rebuilt history**, not material that was never retained.

## What changed since the December 3 comprehensive volume

The old volume describes a recovery based on `2075a07`. The following 98 commits are now on published `main`; they are not a patch to reapply. These are the behavioral boundaries, not 98 separate verification gates. Exact commits, including intervening fixes, are in the index.

| Commit landmarks (in landing order) | Result and limit |
|---|---|
| `59063c4`, `7f2be5e` | Authored Read origins reach supported headless/terminal/browser and persisted receipt projections. Typed Read siblings share original budgets, cancellation, and one open child; causal receipt precedes parent. No fabricated provider proposal, recursion, generic Tool execution or default grant. |
| `9742228`–`463090b` | Original side/title purpose, one causal window and caller/owner cancellation. Recheck disclosure at each interested Hook, provider dispatch and result release; classifier follows the same rule. Native/local passthrough dispatch respects cancellation. Route replay and fresh intent reuse the original request hash. No new provider call is needed to recover a fact. |
| `cc229e3`–`2a7e2df` | Participant stop is not a payer override. Child budget journal forwards the real context/segment. Host-defined offers separate self-pay, sponsor-pay and Domain policy. Same-Domain self-pay binds the actual child Input; peer sponsorship needs both leases, the destination Input and a named issuer that reserves each attempt. One explicitly narrowed terminal onward grant is supported; no unlimited redelegation, monetary backend or default sponsor. Unknown spend stays held. See [fork funding design](../../../plans/live-programmable-harness-2026-11-28/DESIGN.md#96-who-pays-for-a-fork). |
| `e82405c`–`044269d` | Smaller driver wake commands; private fixture roots. Summary, Planner and Reviewer recheck access between callbacks. Hook-free auxiliary replies also recheck before disclosure. A revoked guardian reply can leave paid usage and no decision; do not replay it on regrant. Distinguish this from selecting an independently authored guardian. |
| `ec9d605`–`28d336f` | Native/wire finite reads share exact-fit rendering and raw continuation/ACK semantics. Typed Jobs history returns bounded messages or redacted Tool calls; pages keep whole rows with a usable cursor. Latest result is not a history page; byte/Base64 options are not silently applied to Agent history. Combined authorized history/provenance snapshot, borrowed restore validation, fixed-size scoped cursors. |
| `6fc77fa`–`9f2914d` | Exact-Turn cancel/replay works across shared clients. MCP result fitting counts encoded bytes without misclassifying escaping as metadata. A journal-only reload cannot start the native driver or claim a bound Input. Turn ID/current binding reads avoid history copies and redundant selection; migration fixtures corrected. |
| `f0f2f5d`–`2ef98cd` | Side/title and Summary can finish on the R1 they admitted after eligible R2 publication. Fresh Prompt ≠ admitted Run. A qualified ordinary Turn and then a local dispatching queued first attempt can span publication under original Process, writer and claim fences. Parked, fixed, unresolved, workflow and other unsupported cases remain blocked. An **idle** original driver can catch up to an already published immediate successor, including changed components with exact preparation. Publication is not installation during active execution. Store migrations run from the recorded predecessor. |
| `adeac43`–`4eabdc8` | Retire withdrawn definitions only after parks, captures and handles release. Resolved native custody can split independent Hooks/roots from fixed dependencies; opaque bundles remain conservative. Declared State drains relevant admitted work. Staged activation checks original Store incarnation/writer epoch through native resolution and final CAS. |
| `154ea3f`–`396c8f1` | Draft repinning updates all exact occurrences without partial edits. Tool Hooks and actual dispatch recheck admitted Turn and source/provider access. One Store snapshot covers current disclosure. Read waves classify lazily; State CAS requires the publisher’s own snapshot; grant evidence cannot cross native issuers even when names match. |
| `cc3834a`–`25e200d` | Scoped native Write uses the journaled Tool and exact actor/issuer grant. An installed Toolset must directly depend on the checked writable State. Shared-service State or a distinct Agent/journal-bound allocation; binding changes require fresh enrollment. Preserve factual/interrupted writes without replay. Cold reallocation under the same digest is **not recovery**; keep Input pending. Driver moves prepared handles instead of copying the graph. |
| `9ef156a`–`8e45068` | Source/Sandbox/Vault native leaves publish through the existing atomic root; pin driver implementation/interface independently from stored artifact schemas. `harnesses.list` returns private revision/digest metadata and `harnesses.for_turn` returns the historical admission, not today’s binding. Encode candidates once. Restore fences protect native receiver, loaded context and the adoption transaction. Events/handlers/Views require an implementation pin for checked preparation. |
| `3f3c685`, `f367c5f`, `1cb0640` | Reuse immutable native Tool entries and cached schemas across selections. Direct Toolset→Tool and Route→Provider dependencies must match the actual selected registration. A schema/name is not a Tool pin; an account grant/model alias is not an adapter pin. A perfect pin still grants no execution or spending permission. |
| `661fec4`, `d906d5d` | A checked installation inventory (`from_snapshot` / `from_resolved`) may contain multiple revisions of one logical component. Each **candidate** still has one pin per `(role, owner, id)`; exact pins have one dependency manifest, with all edges resolved and cycles rejected. The opaque constructor retains single-pin semantics. The frozen installation itself implements `HarnessResolver`; no caller switch on revision names. A missing pin returns `Unavailable`, not another revision. Captures keep the old Strategy alive only as needed; fixed dependencies still retain their handles. No new wire format, Store migration or per-Turn registry. |

## Follow one live revision through the system

Suppose R1 is selected and a user wants R2 to change the Context and scheduling Strategy but keep the Route. The distinction between these steps matters more than the names of the adapters:

1. **Author.** `harnesses.fork` yields a local value. `repin_component` updates roots, selected Hooks and dependency edges together; it does not mutate a registration or publish. Normalize the bounded exact graph. Instruction and Hook order are semantic; component sets/maps have canonical order. Definition schema 1 retains its bytes; schema 2 carries an explicit ordered Hook list (empty is meaningful).
2. **Keep metadata separate from code.** `harnesses.prepare` stores the immutable private definition under the caller’s authority. `get`, `diff` and metadata-only `list` do not load code or execute it. On the trusted host, `FrozenComponents::prepare` resolves a candidate against an inventory of concrete registrations. The two operations named *prepare* are not interchangeable. A matching name or schema is not an implementation. An absent registration means no runnable preparation, even when `harnesses.get` succeeds.
3. **Activate.** The original driver resolves changed components outside its admission lock, then the original Store/Agent owners check current caller, receiver incarnation, writer, lifecycle, expected binding and relevant work. A keyed replay returns the old publication receipt; it does not reinstall it. Fixed host Hooks stay first, followed by the selected suffix. An unchanged Route retains the authorized account/adapter, not an inferred payer. Do not replace components because an unrelated candidate is merely present in the inventory.
4. **Execute.** The Queue claim and Turn admission check the actual installed binding; a journal-only reload cannot consume the Input. The original Turn records the pin before effects. Context projections select/discard/order or prefix authorized blocks without rewriting history; prospective Tool inspection or narrowing model-visible declarations cannot authorize a Tool. The Turn’s scheduled work, grants and limits remain enforced at the original dispatch. Authored Read children use the borrowed port, one outstanding child and shared causal budget; they settle before the parent, without inventing an Assistant Tool call. An admitted State Write has its own, narrower, issuer-checked port.
5. **Observe or recover.** `harnesses.binding` reports the current selection, `harnesses.for_turn` the historical authorized association. Recover a lost mutation reply by the original operation key; observe a Turn separately from its Queue or Control receipt. Closing an Agent, cancelling a Turn and ACKing a finite read are three different operations. After restore use a fresh Store/receiver and an exact available installation; an identical graph is not a restored mutable State value. Leave unready work pending rather than running a substitute.

The same division applies to the control surface: `system.describe` advertises actual configured methods; `agents.send` acceptance need not yet have a Turn ID, and `jobs.cancel` acknowledgement is not terminal settlement. `observations.read/watch` uses scoped snapshots and bounded waits, not a second Event bus. The minimal MCP adapter is explicitly started (`aw mcp serve --stdio --mcp-profile authoring`); its capabilities do not imply a listener or a right to execute. Native finite Finish/Subscribe are supported owner operations, not additional model-facing Jobs verbs.

## Implementation map and compatibility

| If changing… | Start with the existing owner and consumer |
|---|---|
| Public metadata, preparation and live driver | [wire definitions/normalization](../../../../crates/aw-control/src/wire/harness.rs), [candidate contracts](../../../../crates/aw-control/src/wire/candidates.rs), [frozen native resolution](../../../../crates/aw-host/src/harness.rs), [Service activation](../../../../crates/aw-host/src/service/harnesses.rs), [Store binding](../../../../crates/aw-store/src/harness_binding.rs), [driver](../../../../src/agent_lifecycle/driver.rs). Public examples: [SDK](../../../docs/SDK.md). |
| Publication and original Turn | [ExtensionRegistry](../../../../crates/aw-agent-core/src/extension_registry.rs), [publication](../../../../crates/aw-agent-core/src/publication.rs), [Agent installation](../../../../crates/aw-agent-core/src/harness.rs), [Agent](../../../../crates/aw-agent-core/src/agent.rs), [journal](../../../../crates/aw-agent-core/src/journal.rs), [Store journal](../../../../crates/aw-store/src/journal.rs). |
| Auxiliary operations, participants and funding | [auxiliary executor](../../../../crates/aw-agent-core/src/auxiliary.rs), [original side/title Store owner](../../../../crates/aw-store/src/auxiliary.rs), [policy guardian caller](../../../../src/policy_runtime.rs), [policy-admission Store journal](../../../../crates/aw-store/src/policy_admission.rs), [subagents](../../../../src/subagents.rs), [sponsored fork owner](../../../../crates/aw-store/src/resources/sponsored_fork.rs). Review/planner/routing/Summary each have a different admission. |
| Jobs, authored callbacks and State | [Jobs router](../../../../src/agent_jobs.rs), [Actor/Input owner](../../../../src/actor_owner.rs), [authored Read](../../../../crates/aw-agent-core/src/agent/authored_read.rs), [native Write](../../../../crates/aw-agent-core/src/agent/native_write.rs), [native State](../../../../crates/aw-agent-core/src/state_registry.rs). Keep the six model-facing verbs `jobs_list/get/read/send/ack/cancel`; history observation creates no stream credit. |
| Shared clients and activation evidence | [typed Host Control](../../../../crates/aw-host/src/service/control.rs), [attached Rust](../../../../crates/aw-client), [MCP server](../../../../crates/aw-mcp), [cross-client cancellation](../../../../tests/host_control.rs), [driver integration](../../../../src/agent_lifecycle/driver_tests.rs), [public composition](../../../../crates/aw-host/tests/harness.rs), [SQLite activation/State](../../../../crates/aw-host/tests/harness_admission.rs). |

At this checkpoint: product **0.15.0**, [Store schema **71**](../../../../crates/aw-store/src/lib.rs), harness definitions 1 and 2 (explicit ordered Hooks in 2), shared Control v2. Do not “fix” the live implementation back to historical v33 guidance. Ordinary legacy [JSONL](../../../../crates/aw-store-jsonl/src/lib.rs) remains readable; declaration evidence uses v2 and authored origin needs v3. Conditional authored [portable AW](../../../../crates/aw-session-format/src/lib.rs) v3, [archive](../../../../crates/aw-store/src/archive.rs) v6, [signed replica](../../../../crates/aw-store/src/workspace_replica.rs) v7. Old shapes/digests stay intact; incompatible export must refuse rather than lose provenance. Existing Process Extension ABI 2 is distinct from *planned* ABI 3. Do not bump anything merely to match a design example. The [pinned toolchain](../../../../rust-toolchain.toml) is 1.98.1; recent focused local runs used Cargo/Rust 1.95.0, not a pinned-toolchain release qualification.

## What to do next

**Decision to make:** what gives a policy-admission guardian the right to run a particular auxiliary behavior? The caller already supplies an authorized **provider**; that does not select or authorize native Hooks. The selected harness of a parent Turn, the Reviewer’s Guardian Hook chain, and a policy guardian’s own paid operation are three different things.

1. Trace `run_admission_guardian` in `src/policy_runtime.rs`. It recovers the original claim before considering fresh work, enforces the route envelope and original provider/payer/site, constructs `PolicyGuardianJournal`, and calls `AuxiliaryExecutor::default()`. Today that path is fixed/hook-free. Compare `Agent::auxiliary_executor` and the native side/title path; reuse their causal-window and disclosure checks, **not** their Agent/Session authority by analogy.
2. Inspect `AuxiliaryJournal` in `crates/aw-agent-core/src/auxiliary.rs` and `PolicyGuardianJournal::{authorize_current,…}` plus its `AuxiliaryJournal` implementation in `crates/aw-store/src/policy_admission.rs`. Identify the principal/target, exact candidate, native installation, claim and current authority at **begin, callback delivery and result release**. Validate the smallest explicit opt-in against this original owner. If authority cannot be established, refuse before new paid work; keep the fixed default. Do not infer permission from a parent grant or substitute an available revision.
3. Extend an existing guardian scenario, not a second test framework: establish one positive selection, one meaningful refusal/revocation, and the existing paid-reply/replay behavior. Cancellation, invalid JSON, unknown outcome and lost attachment must not create a second paid attempt or Tool dispatch. Bounded output, policy validation and the recorded decision remain with their current owners. No broader delegated selection, transport method or schema migration is implied; if a new shared contract is genuinely required, reconcile it first.
4. Read the [live TODO](../../../plans/live-programmable-harness-2026-11-28/TODO.md) before marking anything done. Use a short signed, owned checkpoint for qualified implementation when authorized. Leave larger gates open. After this slice, address remaining HP‑1–3 items by original owner and actual dependency, not by ticking HP‑4 prematurely.

Focused entry points for that **next** slice (examples to run after a change, not claims of tests rerun to write this handoff):

```sh
cargo test --locked --offline -p aw-cli --all-features --lib policy_runtime::tests::
cargo test --locked --offline -p aw-store --all-features --lib auxiliary::tests::
cargo test --locked --offline -p aw-agent-core --all-features --test auxiliary
```

Set `AW_BASH` and `AW_GIT` to trusted installed absolute paths for fixtures that require them. Check the actual number of tests run (a filter can match zero). Run relevant strict Clippy and feature cuts, not a workspace rebuild for each helper. This is a **suggested next implementation**, not an approval for a paid provider call or a new default guardian.

## Plan map and unfinished work

The [live checklist](../../../plans/live-programmable-harness-2026-11-28/TODO.md#uncommitted) owns the individual work items and their original results. The [implementation matrix](../../../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md) owns the dependencies. Here is what remains and where to decide it:

| Phase | Unfinished contract / delivery decision |
|---|---|
| **HP‑1 — public operations** | Complete typed values, bounded schemas, caller scope/version/capability, receipt/recovery, budgets and cancellation for every declared family. Keep the native/attached/MCP path behind real owners. Agents, staged Inputs, exact-Turn cancel/observe, operation lookup and candidate operations work in documented configurations; they do not mean every Jobs/Event/Environment method is available on every transport. |
| **HP‑2 — composition** | Finish declared role ports, scoped calls/effects, provenance, limits, state allocation scopes/compatibility, migration and optional evaluation/promotion/inference contracts. Process-local Agent/shared State and exact CAS work; durable cold values, general Run/revision allocation and migration do not. Complete default/custom public-native proof without root-private imports. |
| **HP‑3 — live integration** | Finish independent auxiliary/delegated selection, admission/continuation custody, coexistence/retirement and recovery for the remaining roles. Do not relax State drain or treat general parked work as swappable because a qualified stateless Turn can overlap. Complete integrated default/custom discover/create/send/observe/cancel/prepare/inspect/activate across embedded Rust, attached Rust and minimal MCP, with honest unavailable dependencies. |
| **HP‑4/5/6 — authoring** | [Authoring spec](../../../plans/live-programmable-harness-2026-11-28/AUTHORING.md): improve client ergonomics/profiles, transports/auth/Tasks; add bounded context/strategy/routing/controller recipes; implement Process Extension scoped protocol, ABI compatibility, poison/drain/reload, native-only exclusions and a real TS/JS consumer. These are independent lanes after the foundation. |
| **HP‑7/8 — learning** | [Learning/delivery spec](../../../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md): exact comparable baseline/candidate/cases, isolated mutable trial State, shared budget, trustworthy coverage/usage, independent evaluator and immutable reports. HP‑8 needs HP‑7: bounded controller, explicit edit space/stops, independent promotion policy, fresh binding CAS. Never let a candidate choose its own judge or mint release authority. |
| **HP‑9/10 — inference and delivery** | HP‑9 adds optional provider capability/exact-or-alias target, continuation and factual usage over the same Provider; no hidden fallback or AW-owned inference scheduler. A real ZeroGravity or matched-vLLM run requires a selected endpoint/model and authorization. HP‑10 migrates and qualifies each real shipping subset with public examples; remove duplicates after consumers actually move, not before. No all-engine release barrier. |

The declared public inventory is **System, Agents, Inputs, Jobs, Harnesses, Extensions, Observations, Events, Context, Environment (Sandbox/checkpoints), Experiments, Operations, Inference**. The component contract groups are instructions/context; strategies/actions; routing/inference; Tools/Hooks/resources; Events/observation; State/settings; Views/semantic UI; evaluation; promotion; dynamic extension bridge; environment/source access. See [API_AND_PROTOCOLS](../../../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md) §§2–11 for exact fields, port lifetimes, error/effect states, method inventory, MCP profiles and versioning. **Declared**, **implemented**, **advertised for this caller**, and **ready in this installation** are not synonyms.

**Acceptance:** M1 = V1/V2/V7 plus the native composition part of V3. V1 exact-Turn cross-client behavior was exercised (`6fc77fa`); it is not whole-product parity. V2 lifecycle, V3 composition/State, V4 extensions, V5 evaluation/promotion, V6 inference and V7 product/efficiency still have open gates. M2 adds independently richer clients/authoring; M3 measured comparison/improvement; M4 optional inference and incremental delivery. Use the [tests and verification section](../../../plans/live-programmable-harness-2026-11-28/TODO.md#tests-and-verification). One old unchecked `scope=turns` line in the Agent-root chronology predates `bb1006f` → `45913c6`; consult the **Native and wire Turn timeline listing** section before treating it as an unimplemented feature.

**Independent queues — not closed or promoted by this handoff:**

- [DL‑200 phase queue](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md): reviewed physical Process containment/ClosedDescendants proof; ambient first-source transition, cross-type/changed-code SourceDriver upgrade, dependency-bearing removal and unresolved attribution; source-bearing participant/disclosure and provider release; broader Sandbox/Process policies, Vault projections and cross-Domain/Project restore. Phases 4–7 retain final Jobs acceptance, remaining registration families/dynamic ABI, compatibility contraction and grouped cross-repo/native qualification. Source registration is not permission to run it. Start from the [parent README](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/README.md) and sealed spec, not the early phase label on the shared queue.
- [Pre‑0.17 convergence](../../../plans/pre-017-shared-convergence-2026-11-18/README.md), [shared runtime](../../../plans/017-shared-runtime-convergence-2026-11-18/TODO.md), [closed stop provenance](../plans/017-stop-provenance-2026-11-18/TODO.md), [output/grep](../../../plans/ai-native-tool-output-grep-2026-11-15/README.md), [toolset builder](../../../plans/ai-native-toolset-builder-2026-11-15/README.md) and [dotlink port](../../../plans/dotlink-tool-port/README.md) keep their own cross-product pins, compatibility and consumer qualification. The [Sandbox/mount plan](../../../plans/017-sandbox-mount-convergence-2026-11-18/README.md) stays frozen until explicitly promoted; do not launch physical/privileged probes to close it incidentally.
- [Workspace Views](../../../plans/workspace-views/TODO.md) and the [Nov 15 product handoff](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md) distinguish accepted browser/remote target slices from crash/partition guarantees, remote PTY custody, platform-specific execution and broader UX. Check newer commits before acting on old “next” notes. No access to the reserved plan is required.
- [Restored-State authority](../../../plans/restored-state-authority/TODO.md): original provider accounting, OS/Tool and Queue facts, fresh independently verified human consent, durable single-winner coordination across clones, crash/revocation proofs. Design-only beyond qualified nonexecuting inspection. Do not confuse this with native harness binding catch-up. [Embedded platforms](../../../plans/embedded-platforms/TODO.md): supported kernel/portable proofs are separate from real E6 board selection, memory/clock/transport and physical boot. E6 and indexing/LSP 64/65 remain parked.
- [Release readiness](../../../plans/release-readiness/TODO.md#uncommitted): native Linux ARM64, macOS ARM64 and Windows x86_64/ARM64 execution; version/distribution approval; Developer ID/Authenticode and notarization; authorized live billing and independent security review. Linux x86_64 and cross-assembly do not certify other hosts. No new version, published package, security-parity or v1.5-completion claim. [Handoff process](../plans/handoff-process/TODO.md) and the [shared queue](../../../plans/TODO.md) retain closed-plan provenance.

## Verification at the published tip

- `661fec4`: the existing Host/SQLite test first reproduced `duplicate or conflicting logical component binding` when one inventory offered two revisions of the same Strategy. After the change it activated parallel then serial scheduling; old captures delayed retirement, and the unchanged Context did not keep the superseded Strategy alive afterward. Candidate uniqueness, graph bounds, exact dependencies and canonical digests stayed intact.
- `d906d5d`: the actual original Queue driver with attached Rust and MCP used an inventory containing both revisions of the same Hook. Attached activation selected R2; a genuinely absent pin returned `unavailable` without changing the binding. Existing busy/parked refusal, stale and wrong preparation, historical replay and shutdown behavior remained in the same scenario.
- **37 distinct focused tests** across the two checkpoints: all-features `aw-control` lib (16), `aw-host` lib (16), Host `harness` + `harness_admission` (4), CLI `--all-features --lib agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact` (1). Repeated runs are not extra tests. Strict affected Clippy, minimal Control/Host and service-without-harness checks, formatting and scope checks passed. Both tip commits’ signatures verified. These results come from the implementation turns, **not** a new workspace run to write this file.
- No workspace-wide, release, cross-platform, physical containment, live provider or throughput qualification from these runs. Earlier measured/failed/ignored scenarios retain *their* context and toolchain; see the phase TODOs, not a pooled pass count. For example, the Dec 3 recovery’s web run skipped an unrelated sidebar-width assertion and had an ignored test. These native checks did not rerun or certify that web gate. The last push used the installed GitHub CLI helper for that invocation because the configured helper pointed at a removed Nix path; no permanent credential/config change was made. Do not treat that one-time push as authority to publish future changes.

## Starting prompt

```text
Continue AW in /home/pvl/spaces/abird/src/aw on the existing L5 main checkout.
Read AGENTS.md and .agents/plans/README.md, then
.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-04.md.
Start at “Read first” and “What to do next”. Published baseline: d906d5d;
verify current HEAD, the live harness TODO and named source paths before edits.
Stay on HP-1–3. Start with independent policy-guardian harness selection through
its original claim, journal and current authority; do not inherit the parent’s
authority, replay paid work or create another registry. Use the existing real
scenario and focused feature checks. Favor simple, reusable, efficient Rust.
Preserve unrelated work and staging; never inspect .agents/plans/ux/.
Report the exact scope, tests and remaining gates. Do not push, tag or deploy.
```

## Complete commit index

One row per reachable commit from rebuilt root `5618a81` through the published tip, in parent order. The subject is the author’s historical description, **not** present-day acceptance. Design refinements, qualification-only work, rejected shortcuts and later corrections are kept in sequence. Search a SHA or subject; use `git show -s --format=fuller <sha>` for the full message and `git show <sha> -- <specific-owned-path>` for implementation detail. The underlying plans carry the finer-grained checklist and test results that may span one commit.

Coverage: 803 commits total; 627 through the design base `a47492f`, then 78 through `2075a07` and 98 through `d906d5d`. The last push’s 76 are a **subset** of those 98. Reproduce independently: `git log --first-parent --reverse --format='%h %as %s' d906d5d`.

<details>
<summary>1–261 · Rebuilt design, phases, source and accepted tests (261 commits)</summary>

```text
5618a81 2026-09-27 docs(design): plan index, checklist model and working agreement
ed68bcc 2026-09-27 chore(scaffold): toolchain, CI and aw-agent-kernel workspace kernel
e98704c 2026-09-27 docs(design): ARCHITECTURE.md
9604ec5 2026-09-27 docs(design): ARCHIVE-WORKFLOW.md
5c6cffb 2026-09-27 docs(design): AWNET.md
4913f39 2026-09-27 docs(design): BROWSER-WORKSPACE.md
6557f03 2026-09-27 docs(design): BUILD-STATUS.md
c6f5be4 2026-09-27 docs(design): CLI.md
5b1a7a6 2026-09-27 docs(design): CONTEXT-FLOW-IMPLEMENTATION.md
febbde0 2026-09-28 docs(design): CONTEXT-FLOW.md
7adb307 2026-09-28 docs(design): CREDENTIAL-PLACEMENT.md
273ffee 2026-09-28 docs(design): DATABASE-ADAPTATION-MATRIX.md
e7e5647 2026-09-28 docs(design): DATABASE-ARCHITECTURE.md
fc877fa 2026-09-28 docs(design): DATABASE-DESIGN-REFINEMENT-V2.1.md
a5c2c32 2026-09-28 docs(design): DATABASE-DESIGN-REFINEMENT-V2.2.md
5c6d5da 2026-09-28 docs(design): DEVICE-INFERENCE.md
ed040f1 2026-09-28 docs(design): DEVICE-PROTOCOL.md
0249f61 2026-09-28 docs(design): DOMAIN-MODEL.md
e4dc2c7 2026-09-28 docs(design): FLEET-ADAPTATION-MATRIX.md
ffa7918 2026-09-28 docs(design): FLEETS.md
7a4f845 2026-09-28 docs(design): GIT-WORKFLOW.md
52d6339 2026-09-28 docs(design): GIT.md
5f47264 2026-09-29 docs(design): LLM-RETRY-RECOVERY.md
b1ebf47 2026-09-29 docs(design): LOCAL-OWNER.md
79edd88 2026-09-29 docs(design): LOCAL-PROTOCOL.md
2b04850 2026-09-29 docs(design): PI-CONTEXT-PARITY.md
36d427d 2026-09-29 docs(design): RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md
5c19577 2026-09-29 docs(design): RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md
21f4994 2026-09-29 docs(design): SDK.md
ab01af8 2026-09-29 docs(design): SOURCES.md
abb9983 2026-09-29 docs(design): STATE.md
46effaa 2026-09-29 docs(design): SURFACES.md
d4ea007 2026-09-29 docs(design): TEAM-IDENTITY.md
9689fe0 2026-09-29 docs(design): TEAM-PROTOCOL.md
852e9c9 2026-09-29 docs(design): TERMINALS.md
0b7888d 2026-09-29 docs(design): TOOLS.md
e4d596c 2026-09-30 docs(design): UI-EXTENSIONS.md
8aa2a1b 2026-09-30 docs(design): WEB-PROTOCOL.md
806d9db 2026-09-30 docs(design): WORKSPACE.md
ac24287 2026-09-30 docs(plan): AGENTC-MINIMAL-RUST-PARITY-2026-10-08.md
7e1c3e1 2026-09-30 docs(plan): AGENTC-PARITY-E4-NATIVE-LIBC-FREE-2026-10-10.md
eb222d2 2026-09-30 docs(plan): AGENTC-PARITY-E5-C-ABI-2026-10-10.md
5f2b560 2026-09-30 docs(plan): AGENTC-PARITY-IMPLEMENTATION-PHASES-2026-10-09.md
c4fb934 2026-09-30 docs(plan): AGENTC-PARITY-R1-KERNEL-2026-10-09.md
2f07dca 2026-09-30 docs(plan): AGENTC-PARITY-R10-COMPACTION-RETRY-2026-10-10.md
2d271e7 2026-09-30 docs(plan): AGENTC-PARITY-R11-PROJECT-RESOURCES-UX-2026-10-10.md
2376a7b 2026-09-30 docs(plan): AGENTC-PARITY-R12-HEADLESS-RPC-2026-10-10.md
5138005 2026-09-30 docs(plan): AGENTC-PARITY-R13-CERTIFICATION-2026-10-10.md
def06e8 2026-09-30 docs(plan): AGENTC-PARITY-R2-SEARCH-2026-10-09.md
1ee38a4 2026-10-01 docs(plan): AGENTC-PARITY-R3A-ANTHROPIC-2026-10-09.md
d233d83 2026-10-01 docs(plan): AGENTC-PARITY-R3B-GEMINI-2026-10-09.md
e2ed75e 2026-10-01 docs(plan): AGENTC-PARITY-R4-MODEL-CATALOG-2026-10-09.md
204dc90 2026-10-01 docs(plan): AGENTC-PARITY-R5A-MCP-TOOLS-2026-10-09.md
cf84488 2026-10-01 docs(plan): AGENTC-PARITY-R5B-LEGACY-SSE-2026-10-09.md
291cbcd 2026-10-01 docs(plan): AGENTC-PARITY-R6-MCP-RESOURCES-2026-10-09.md
126528c 2026-10-01 docs(plan): AGENTC-PARITY-R7-EXTENSIONS-2026-10-09.md
aa00a6a 2026-10-01 docs(plan): AGENTC-PARITY-R8-EMBEDDED-AGENT-2026-10-10.md
9e60ecf 2026-10-01 docs(plan): AGENTC-PARITY-R9-MODEL-DIRECTED-2026-10-10.md
b79e623 2026-10-01 docs(plan): AGENTC-PARITY-R9-PARALLEL-TOOLS-2026-10-10.md
95d7ebb 2026-10-01 docs(plan): AGENTC-RUST-NATIVE-PARITY-MASTER-PLAN-2026-10-09.md
7e44169 2026-10-01 docs(plan): AW-CLI-TAXONOMY-R14-2026-10-10.md
29fbfcc 2026-10-01 docs(plan): AW-EMBEDDED-NOSTD-LIBC-FREE-ARCHITECTURE-2026-10-09.md
f37dab4 2026-10-01 docs(plan): AW-P6-10-CORRECTNESS-AND-RELEASE-REVIEW-2026-10-12.md
1367bf6 2026-10-02 docs(plan): AW-P6-10B-PROCESS-ACTOR-GENERATION-FENCE-AS-BUILT-2026-10-12.md
b204797 2026-10-02 docs(plan): AW-P6-10C-CANONICAL-MODEL-INTENT-IDENTITY-AS-BUILT-2026-10-12.md
14a5142 2026-10-02 docs(plan): AW-P6-10D-ORIGINAL-MODEL-QUEUE-TOOL-RECEIPT-PROVENANCE-AS-BUILT-2026-10-12.md
05d01de 2026-10-02 docs(plan): AW-P6-10E-ORIGINAL-TOOL-SOURCE-AND-RECOVERY-EVIDENCE-AS-BUILT-2026-10-12.md
2bd9920 2026-10-02 docs(plan): AW-P6-10F-WRITER-EPOCH-TOOL-INTENT-AND-REVOCATION-RACES-AS-BUILT-2026-10-12.md
e52f926 2026-10-02 docs(plan): AW-P6-10G-TERMINAL-PROVIDER-TOOL-RECEIPTS-AND-RESTART-AS-BUILT-2026-10-12.md
c094a9f 2026-10-02 docs(plan): AW-P6-10H-MULTI-INVOCATION-RECEIPT-ORDERING-AS-BUILT-2026-10-12.md
6df647e 2026-10-02 docs(plan): AW-P6-10I-IMMUTABLE-FINAL-TURN-RECEIPT-COHERENCE-AS-BUILT-2026-10-12.md
5ebabbc 2026-10-02 docs(plan): AW-P6-10J-FINAL-TURN-CONTEXT-AND-TOOL-PROJECTION-FENCE-AS-BUILT-2026-10-12.md
9f119cc 2026-10-02 docs(plan): AW-P6-10K-PRIVATE-BACKUP-CUSTODY-AND-TOOL-OUTPUT-PRIVACY-REVIEW-AS-BUILT-2026-10-12.md
25e3353 2026-10-02 docs(plan): AW-P6-10L-PORTABLE-EXPORT-AND-SECRETSTORE-RESTORE-AS-BUILT-2026-10-13.md
355c101 2026-10-02 docs(plan): AW-P6-10M-OPERATOR-COMPOSITE-BACKUP-DESIGN-AND-NATIVE-EVIDENCE-2026-10-13.md
cc3edf1 2026-10-02 docs(plan): AW-P6-10N-ORIGINAL-SECRETSTORE-MUTATION-FENCE-AS-BUILT-2026-10-13.md
e9801b9 2026-10-03 docs(plan): AW-P6-10O-ORIGINAL-ACTIVE-ENCRYPTED-CUSTODY-INVENTORY-AS-BUILT-2026-10-13.md
820f605 2026-10-03 docs(plan): AW-P6-10P-INTERNAL-COMPOSITE-STAGING-AND-SNAPSHOT-CAPTURE-AS-BUILT-2026-10-13.md
bcb0172 2026-10-03 docs(plan): AW-P6-10Q-STANDALONE-VERIFIED-ENCRYPTED-STAGING-AS-BUILT-2026-10-13.md
c49d156 2026-10-03 docs(plan): AW-P6-10R-OPERATOR-ATOMIC-PUBLICATION-V1-AS-BUILT-2026-10-13.md
96c80df 2026-10-03 docs(plan): AW-P6-10S-QUARANTINED-OFFLINE-COMPOSITE-COLD-RESTORE-AS-BUILT-2026-10-13.md
7e96d08 2026-10-03 docs(plan): AW-P6-10T-DUAL-QUARANTINE-INSPECTION-AND-NONACTIVATING-OWNER-REVIEW-AS-BUILT-2026-10-13.md
c8ead32 2026-10-03 docs(plan): AW-P6-10U-SIGNED-DEVICE-CONSENT-PREACTIVATION-AS-BUILT-2026-10-13.md
0069381 2026-10-03 docs(plan): AW-P6-10V-ACTIVATION-DRY-RUN-AND-TRANSACTIONAL-EFFECT-FENCE-AS-BUILT-2026-10-14.md
0507922 2026-10-03 docs(plan): AW-P6-10W-POST-W7-FRESH-CORRECTNESS-REVIEW-2026-10-15.md
913f721 2026-10-03 docs(plan): AW-P6-10W1-NONEXECUTING-EFFECT-RECONCILIATION-PREPARE-AS-BUILT-2026-10-14.md
01a90d8 2026-10-03 docs(plan): AW-P6-10W2-EXACT-PROVIDER-RUN-EVIDENCE-AS-BUILT-2026-10-14.md
3fbaae2 2026-10-03 docs(plan): AW-P6-10W3-EXACT-TOOL-QUEUE-ACTOR-EVIDENCE-AS-BUILT-2026-10-14.md
77b2f81 2026-10-03 docs(plan): AW-P6-10W4-EXACT-RECOVERY-AND-LEASE-EVIDENCE-AS-BUILT-2026-10-14.md
a3a0c34 2026-10-04 docs(plan): AW-P6-10W5-SINGLE-SNAPSHOT-COLD-RECONCILIATION-AS-BUILT-2026-10-14.md
0e8f0b3 2026-10-04 docs(plan): AW-P6-10W6-COHERENT-ORIGINAL-RISK-AND-EFFECT-SNAPSHOT-AS-BUILT-2026-10-14.md
cec768a 2026-10-04 docs(plan): AW-P6-10W7-PINNED-COLD-FILES-AND-ORIGINAL-SOURCE-PROVENANCE-AS-BUILT-2026-10-15.md
4f9d9d4 2026-10-04 docs(plan): AW-P6-10W8-ORIGINAL-OWNER-EXACT-EFFECT-NONEXECUTING-REVIEW-AS-BUILT-2026-10-15.md
a2b13fa 2026-10-04 docs(plan): AW-P6-10W8A-POSTCOMMIT-UNCERTAINTY-AND-ATOMIC-INDEX-RECOVERY-AS-BUILT-2026-10-15.md
d098870 2026-10-04 docs(plan): AW-P6-10W9-FRESH-HUMAN-AND-CROSS-CLONE-AUTHORITY-PREREQUISITES-2026-10-15.md
739ba70 2026-10-04 docs(plan): AW-P6-8A-EXTENSION-SETTINGS-AND-PROMPTS-AS-BUILT-2026-10-11.md
9fe1c3f 2026-10-04 docs(plan): AW-P6-8B-ENCRYPTED-SECRETS-AND-STATUS-EVENTS-AS-BUILT-2026-10-11.md
f1c1f25 2026-10-04 docs(plan): AW-P6-8C-MEDIA-APPROVALS-AND-EVENT-PRESENTATION-AS-BUILT-2026-10-11.md
70f0cfc 2026-10-04 docs(plan): AW-P6-9B2-DURABLE-INPUT-QUEUE-AS-BUILT-2026-10-11.md
e1ab514 2026-10-04 docs(plan): AW-P6-9B2B-OBSERVATIONAL-NOTIFY-AND-CUSTODY-AS-BUILT-2026-10-11.md
2675703 2026-10-04 docs(plan): AW-P6-9C1-AUTHENTICATED-LOCAL-ACTOR-RPC-AS-BUILT-2026-10-11.md
abf362d 2026-10-04 docs(plan): AW-P6-9C2-REMOTE-ACTOR-AND-LIVE-CONTROL-AS-BUILT-2026-10-11.md
7652601 2026-10-04 docs(plan): AW-P6-9D1-MODEL-VISIBLE-READ-ONLY-MANAGEMENT-AS-BUILT-2026-10-12.md
83043ed 2026-10-05 docs(plan): AW-P6-9D2A-MODEL-ORIGIN-ENCRYPTED-QUEUE-ENQUEUE-AS-BUILT-2026-10-12.md
e954bc5 2026-10-05 docs(plan): AW-P6-9D2B1-MODEL-QUEUE-UPDATE-DELETE-AS-BUILT-2026-10-12.md
352d5fd 2026-10-05 docs(plan): AW-P6-9D2B2A-MODEL-PROCESS-STDIN-CLOSE-AS-BUILT-2026-10-12.md
3df4a68 2026-10-05 docs(plan): AW-P6-9D2B2B1-PROCESS-TERMINATION-AS-BUILT-2026-10-12.md
10b0329 2026-10-05 docs(plan): AW-P6-9D2B2B2-FUTURE-AGENT-ADMISSION-HOLD-AS-BUILT-2026-10-12.md
3371e42 2026-10-05 docs(plan): AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md
70d5d69 2026-10-05 docs(plan): AW-UX-V1.5-HERDR-MINIMAL-VISUAL-LANGUAGE-2026-10-15.md
fcee884 2026-10-05 docs(plan): CURRENT-AW-DECISIONS-AND-PENDING-2026-10-11.md
fee894b 2026-10-05 docs(plan): PHASE-2-VALIDATION.md
94098da 2026-10-05 docs(plan): PHASE11-HARDENING.md
58f7e95 2026-10-05 docs(plan): PHASE12-DURABLE-SESSIONS.md
9976e9c 2026-10-05 docs(plan): PHASE13-DOMAINS-WORKSPACES.md
4da6ed0 2026-10-05 docs(plan): PHASE14-AWNODE-QUIC-PAIRING.md
2033b26 2026-10-06 docs(plan): PHASE15-DIRECT-REACHABILITY.md
24ff6c3 2026-10-06 docs(plan): PHASE16-ROUTE-FALLBACKS.md
5f5cc97 2026-10-06 docs(plan): PHASE17-MACHINELINK.md
5834e03 2026-10-06 docs(plan): PHASE18-REMOTE-READ-SERVICES.md
e055ce3 2026-10-06 docs(plan): PHASE19-23-CONTINUATION-STATUS.md
109f58b 2026-10-06 docs(plan): PHASE19-PEER-REMOTE-SESSIONS.md
b79eb01 2026-10-06 docs(plan): PHASE20-FLEET-FANOUT.md
0cf9738 2026-10-06 docs(plan): PHASE21-RELAY-SERVICE.md
2f4ac61 2026-10-06 docs(plan): PHASE22-FEDERATION-LEASES.md
f65ed19 2026-10-06 docs(plan): PHASE23-SEMANTIC-SYNC.md
04b7533 2026-10-06 docs(plan): PHASE24-REMOTE-ORCHESTRATION.md
ead21a5 2026-10-06 docs(plan): PHASE25-SEMANTIC-MATERIALIZATION.md
798111b 2026-10-06 docs(plan): PHASE26-DOMAIN-AUTHORITY-HA.md
420fd96 2026-10-06 docs(plan): PHASE27-AUTHORITY-FAILOVER-COORDINATION.md
3120501 2026-10-07 docs(plan): PHASE28-WORKSPACE-WRITER-EPOCHS.md
ac74d3c 2026-10-07 docs(plan): PHASE30-FRESH-REVIEW.md
9d7578e 2026-10-07 docs(plan): PHASE30-IDENTITY-CONTINUITY.md
5524459 2026-10-07 docs(plan): PHASE31-AUTH-SECRET-STORE.md
210068f 2026-10-07 docs(plan): PHASE32-OIDC-OAUTH.md
98185eb 2026-10-07 docs(plan): PHASE33-MATERIALIZED-CONTEXT.md
1617408 2026-10-07 docs(plan): PHASE34-SQLITE-COORDINATION.md
228914a 2026-10-07 docs(plan): PHASE35-TRUSTED-LOCAL-DIRECT.md
99e11d1 2026-10-07 docs(plan): PHASE36-CLI-ARCHITECTURE.md
0672bf0 2026-10-07 docs(plan): PHASE37-CLOSEOUT-AUDIT-AND-RELEASE.md
4942022 2026-10-07 docs(plan): PHASE37-DESIGN-ADAPTATION.md
e4d2a2f 2026-10-07 docs(plan): PHASE37-FIRST-RUN-ONBOARDING.md
03e7b68 2026-10-07 docs(plan): PHASE38-SHARED-DRAFTS.md
bfca320 2026-10-08 docs(plan): PHASE39-BOUNDED-PIPELINES.md
65d9d79 2026-10-08 docs(plan): PHASE40-ROUTING-AFFINITY.md
594c683 2026-10-08 docs(plan): PHASE41-SUBAGENT-SESSIONS.md
6666fac 2026-10-08 docs(plan): PHASE42-ISOLATED-SUBAGENT-WORKTREES.md
7bf4e58 2026-10-08 docs(plan): PHASE43-DELEGATION-BUDGETS.md
48e6e7a 2026-10-08 docs(plan): PHASE44-RECURSIVE-SUBAGENTS.md
b73a482 2026-10-08 docs(plan): PHASE45-CHILD-ROUTING.md
fdbf427 2026-10-08 docs(plan): PHASE46-MULTI-MODEL-TEAMS.md
4fc8884 2026-10-08 docs(plan): PHASE47-INTERACTION-POLISH.md
ea10e9a 2026-10-08 docs(plan): PHASE48-AGENT-REACTIVATION.md
3bb8e2a 2026-10-08 docs(plan): PHASE49-GENERATIVE-PLANNER.md
3bb9e59 2026-10-08 docs(plan): PHASE50-GUARDIAN-REVIEW.md
e4561e5 2026-10-08 docs(plan): PHASE51-NATIVE-AGENT-UX.md
fbbf174 2026-10-09 docs(plan): PHASE52-NATIVE-MARKDOWN.md
fab1b1c 2026-10-09 docs(plan): PHASE53-NATIVE-CODE-HIGHLIGHTING.md
81e6122 2026-10-09 docs(plan): PHASE54-AGENT-PRESENTATION-MODES.md
2992959 2026-10-09 docs(plan): PHASE55-TERMINAL-LIFECYCLE-AND-MINIMAL-CHROME.md
e78a842 2026-10-09 docs(plan): PHASE56-ASYNC-UI-AND-SCROLLING.md
970e52f 2026-10-09 docs(plan): PHASE57-NATURAL-FLOW-AND-SCROLLBACK-EXIT.md
6cc5bc2 2026-10-09 docs(plan): PHASE58-SCROLLBACK-SATURATION.md
ee37e90 2026-10-09 docs(plan): PHASE59-LOADED-RESOURCE-PROVENANCE.md
19c29b1 2026-10-09 docs(plan): PHASE60-EXPLICIT-SKILL-LOADER.md
cfb9ab3 2026-10-09 docs(plan): PHASE61-PERSISTENT-SKILL-REGISTRY.md
c8a9ffb 2026-10-09 docs(plan): PHASE62-SOLID-AGENT-PARITY.md
5d52cd6 2026-10-09 docs(plan): PHASE63-RICH-MARKDOWN-MEDIA.md
0f47b9c 2026-10-09 docs(plan): PHASE66-PORTABLE-SKILL-BUNDLES.md
635bff2 2026-10-09 docs(plan): PHASE67-GOVERNED-PIPELINE-SCHEDULES.md
fb36418 2026-10-10 docs(plan): PHASE68-RELEASE-HARDENING.md
d6b0606 2026-10-10 docs(plan): POST-PHASE58-FRESH-REVIEW-HARDENING-2026-10-07.md
7d217fc 2026-10-10 docs(plan): POST-PHASE58-REVIEW-2026-10-06.md
2dc5567 2026-10-10 docs(plan): POST-PHASE58-UX-COMMAND-HARDENING-2026-10-07.md
5018dcf 2026-10-10 docs(plan): POST-PHASE58-UX-HARDENING-2026-10-06.md
58b27f7 2026-10-10 docs(plan): POST-PHASE58-WORKSPACE-DECOMPOSITION-2026-10-07.md
0c925e8 2026-10-10 docs(plan): POST-PHASE59-UX-HARDENING-2026-10-08.md
1d82e95 2026-10-10 docs(plan): POST-PHASE68-FRESH-REVIEW-HARDENING-2026-10-08.md
f676d71 2026-10-10 docs(plan): R14-5-CANONICAL-ONLY-R13-CLOSEOUT-2026-10-10.md
9e28087 2026-10-10 docs(ux): reserved UX convergence staging (owner-maintained)
2975382 2026-10-10 feat(data): shared example profiles, contexts and layout fixtures
23783c2 2026-10-10 feat(aw-routing)
02bdfa3 2026-10-10 feat(aw-pipeline)
e4383ed 2026-10-11 feat(aw-process-extension-rust-example-data): fixtures and migrations
b197918 2026-10-11 feat(aw-process-extension-rust-example)
72a727b 2026-10-11 feat(aw-editor)
3b8394e 2026-10-11 feat(aw-ui-extension)
4784d6b 2026-10-11 feat(aw-collab)
e72d60d 2026-10-11 test(aw-collab): crate integration tests
9745df9 2026-10-11 feat(aw-platform)
610bca8 2026-10-11 feat(aw-platform-unix)
b10e267 2026-10-11 feat(aw-platform-win)
3a97e6f 2026-10-11 feat(aw-rpc-client-example-data): fixtures and migrations
cd43a73 2026-10-11 feat(aw-rpc-client-example)
ec77d85 2026-10-11 feat(aw-identity-data): fixtures and migrations
59b5d65 2026-10-11 feat(aw-identity)
7d02d1a 2026-10-11 feat(aw-kernel-embed-example)
0a789c7 2026-10-12 feat(aw-embedded)
fa793f5 2026-10-12 feat(aw-workspace-data): fixtures and migrations
6b410f6 2026-10-12 feat(aw-workspace)
9418df4 2026-10-12 test(aw-workspace): crate integration tests
6ed763b 2026-10-12 feat(aw-client-data): fixtures and migrations
ec83eb9 2026-10-12 feat(aw-client)
c50d134 2026-10-12 test(aw-client): crate integration tests
af41417 2026-10-12 feat(aw-terminal)
53950cb 2026-10-12 test(aw-terminal): crate integration tests
9c3ffc0 2026-10-12 feat(aw-git-data): fixtures and migrations
bc008b1 2026-10-12 feat(aw-git)
468de1b 2026-10-12 test(aw-git): crate integration tests
f923482 2026-10-12 feat(aw-identity-example)
ecc0bc1 2026-10-13 feat(aw-embedded-example-data): fixtures and migrations
7b15faa 2026-10-13 feat(aw-embedded-example)
2812691 2026-10-13 feat(aw-embedded-ffi-data): fixtures and migrations
560ccb3 2026-10-13 feat(aw-embedded-ffi)
8ee48f8 2026-10-13 feat(aw-layout-example)
eae0f3a 2026-10-13 feat(aw-owner-client-example-data): fixtures and migrations
1da3ea7 2026-10-13 feat(aw-owner-client-example)
1322402 2026-10-13 feat(aw-terminal-example)
38ee6ff 2026-10-13 feat(aw-review-example)
c839d5d 2026-10-13 feat(aw-agent-core-data): fixtures and migrations
eb2f18f 2026-10-13 feat(aw-agent-core)
445ef88 2026-10-13 test(aw-agent-core): crate integration tests
a759474 2026-10-13 feat(aw-embedded-ffi-staticlib-example-data): fixtures and migrations
b188fe4 2026-10-13 feat(aw-embedded-ffi-staticlib-example)
1fe2486 2026-10-14 feat(aw-mcp)
6025f27 2026-10-14 feat(aw-extensions)
219d23b 2026-10-14 feat(aw-store-api)
436d2b8 2026-10-14 feat(aw-inference-data): fixtures and migrations
de894f2 2026-10-14 feat(aw-inference)
5adc0fc 2026-10-14 feat(aw-tools-data): fixtures and migrations
b46bf6d 2026-10-14 feat(aw-tools)
5e20ed8 2026-10-14 feat(aw-providers-data): fixtures and migrations
f16bf6a 2026-10-14 feat(aw-providers)
e82d2b0 2026-10-14 feat(aw-example-extension-data): fixtures and migrations
d07bfd9 2026-10-14 feat(aw-example-extension)
e0d4f6f 2026-10-14 feat(aw-account-example-data): fixtures and migrations
df0f8aa 2026-10-14 feat(aw-account-example)
b585a2c 2026-10-15 feat(aw-store-jsonl)
c7ab4c9 2026-10-15 test(aw-store-jsonl): crate integration tests
a8c21cd 2026-10-15 feat(aw-session-format)
8b3be07 2026-10-15 feat(aw-store-data): fixtures and migrations
05d5310 2026-10-15 feat(aw-store)
b65889f 2026-10-15 test(aw-store): crate integration tests
10fdde9 2026-10-15 feat(aw-inference-example)
f633b55 2026-10-15 feat(aw-surfaces)
6fa93e9 2026-10-15 feat(aw-sdk-example-data): fixtures and migrations
30175f6 2026-10-15 feat(aw-sdk-example)
681360f 2026-10-15 feat(aw-context-example)
d7c210a 2026-10-15 feat(aw-state-example)
dc98e89 2026-10-15 feat(aw-surfaces-example)
78d6084 2026-10-16 feat(examples): non-workspace native consumers
7f652a2 2026-10-16 feat(web): browser workspace assets and embedded bundles
d4ec64e 2026-10-16 feat(app): one aw CLI binary over the workspace
c71fa94 2026-10-16 test(workspace): shared_draft_yjs_v1.json
68bfd13 2026-10-16 test(workspace): http_providers.rs
adc0593 2026-10-16 test(workspace): web_agent_parity.test.mjs
7540c9e 2026-10-16 test(workspace): web_context_flow.test.mjs
2bfc50f 2026-10-16 test(workspace): web_model.test.mjs
4ddcb1c 2026-10-16 test(workspace): web_multiplayer.test.mjs
255e5bc 2026-10-16 test(workspace): web_rich_markdown.test.mjs
47ee8a0 2026-10-16 test(workspace): web_workspace.test.mjs
```

</details>

<details>
<summary>262–415 · Ownership, surfaces, shared tools and unified Jobs (154 commits)</summary>

```text
43ca8ba 2026-10-16 docs(plans): repoint accepted provenance to the rebuilt checkpoint
119374e 2026-10-16 docs: update license attribution and README layout
aecebbc 2026-10-17 ci: add single-gate and product build workflow
7fc9c82 2026-10-17 docs(agents): document plan layout and TODO spec
1fcc2f6 2026-10-17 docs(contributing): align guide and AI disclosure
5a8e90a 2026-10-17 docs(agents): gate pushes and destructive actions
4203780 2026-10-17 refactor(paths): namespace user files under abird/aw
1c2ec6e 2026-10-17 feat(workspace): add read-only Agent views
1effd14 2026-10-17 refactor(paths): drop the legacy aw XDG fallback
9fbb8a3 2026-10-17 fix(store): release completed vault init locks
2809fa5 2026-10-17 fix(workspace): settle asynchronous find status
3b0dbb5 2026-10-17 fix(workspace): preserve Find lifetimes
8d905c4 2026-10-17 docs(plans): record native view checkpoint
6b96f01 2026-10-17 fix(windows): pin scoped directory bindings
3851dbf 2026-10-17 feat(workspace): add scoped Files containers
635910c 2026-10-17 docs(plans): record scoped Files checkpoint
491f366 2026-10-17 fix(git): reject replaced repositories
b33a418 2026-10-17 feat(workspace): add scoped Git containers
12e16c4 2026-10-17 docs(plans): record scoped Git checkpoint
a0ffa3e 2026-10-17 feat(web): add read-only Agent views
68629d8 2026-10-17 fix(web): bind drafts to their target
94697a7 2026-10-17 fix(web): make draft consent reachable
49c7419 2026-10-17 docs(web): close Agent view checkpoint
57a6059 2026-10-17 feat(web): add scoped Files and Git views
0159f0b 2026-10-17 fix(web): constrain merged diff editors
04bb9e0 2026-10-17 docs(web): close scoped view checkpoint
c01cb60 2026-10-17 docs: add comprehensive agent handoff
a20a4bd 2026-10-17 docs(plans): close onboarding handoff
45017fc 2026-10-17 perf(publication): measure shared read snapshots and record UX acceptance
2c07425 2026-10-17 fix(web): fence stale shared-draft presence and measure authenticated HTTP
e06ffa7 2026-10-17 feat(web): preserve exact document identity when reparenting view tabs
6e942d8 2026-10-17 docs(workspace): record HTTP gates and bounded docking handoff
7de8658 2026-10-17 feat(web): add owner-fenced File docking across browser windows
d2df368 2026-10-17 docs(workspace): record verified File-only cross-window docking
00559eb 2026-10-17 feat(web): dock exact immutable Git Reviews across browser windows
93d7386 2026-10-17 docs(workspace): record immutable Review docking and remaining ownership gates
41e66c4 2026-10-17 feat(web): preserve bounded editor presentation during document docking
8dd6c1b 2026-10-17 docs(workspace): verify bounded cross-window editor presentation
8e6f2a7 2026-10-18 docs(agents): make root AGENTS.md canonical
764e2e9 2026-10-18 chore(gitignore): share one canonical ignore block
e558919 2026-10-18 fix(web): require fresh receiver proof before cross-window release
c6a1ce4 2026-10-18 docs(workspace): verify receiver-confirmed browser docking lifecycle
0efea35 2026-10-18 feat(web): pair independent browser profiles under one owner
761280d 2026-10-18 docs(workspace): verify same-owner multi-profile browser handoffs
2bd6749 2026-10-18 feat(ux): converge native and browser semantic presentation and focus
537dbef 2026-10-18 docs(ux): record verified native/browser convergence scope
874bf00 2026-10-18 docs(agents): unify shared conventions and plan model
db9afda 2026-10-18 docs(plans): migrate historical plans to the unified model
c76b3f7 2026-10-18 docs(agents): strengthen ownership, commit scope and terse writing
c98987a 2026-10-18 feat(workspace): fence native PTY docking across terminals
580d923 2026-10-18 docs(workspace): verify original-PTY second-terminal docking
7dc1488 2026-10-18 docs(agents): add terse-output guidance
bd87e5d 2026-10-18 feat(workspace): retain persistent Unix PTY in explicit broker
3e71d9b 2026-10-18 docs(workspace): verify explicit persistent Unix PTY broker
2feaa78 2026-10-18 feat(unix): verify bounded live PTY master FD escrow
a1100a9 2026-10-18 feat(unix): escrow original PTY master and pidfd atomically
1176536 2026-10-18 docs(workspace): record live PTY migration kernel gates
635e1ec 2026-10-19 feat(terminal): add reversible Linux PTY reader quiescence
dec6dfa 2026-10-19 docs(workspace): verify reversible original PTY reader gate
207c552 2026-10-19 feat(terminal): checkpoint paused PTY and stage bounded kernel escrow
eb1e1a0 2026-10-19 feat(unix): signal exact pidfd process identity for PTY adoption
4fc27e9 2026-10-19 docs(aw): hand off complete history and live PTY migration frontier
62f3735 2026-10-19 feat(unix): observe and reap exact pidfd exits
d32f0bf 2026-10-19 docs(workspace): record pidfd lifecycle gates
7ced795 2026-10-19 feat(terminal): release paused source custody
2b8d769 2026-10-19 test(pty): isolate synthetic terminal fixtures
3dcb3cb 2026-10-19 docs(workspace): verify guarded source release
9f1cc28 2026-10-19 feat(terminal): adopt released PTY custody
11999aa 2026-10-19 fix(terminal): retire readers on shell teardown
a0c64c9 2026-10-19 chore(workspace): pass strict native lint gate
c51c681 2026-10-19 chore(workspace): lint native test targets strictly
9d82f1a 2026-10-19 feat(workspace): migrate original PTY custody
e28fc6d 2026-10-19 docs(workspace): reconcile Linux custody acceptance
65f04ca 2026-10-19 test(terminal): verify different-UID refusal
e572434 2026-10-19 docs(terminal): close Linux UID admission gate
e2281d6 2026-10-19 fix(release): preserve existing artifact output
37fbf78 2026-10-19 docs(release): record native package acceptance
78db9ff 2026-10-19 fix(terminal): handle musl ancillary lengths
b3d970b 2026-10-19 chore(platform): keep libc magic casts portable
769e9ef 2026-10-19 docs(release): record portable Linux acceptance
1502a0e 2026-10-19 docs(release): review CLI upgrade boundaries
9855dd0 2026-10-19 docs(release): verify five-target assembly
47e5d19 2026-10-19 ci(release): add native asset gate
53206b2 2026-10-19 docs(release): record native gate verification
7ce39d9 2026-10-26 feat(tools): port dotlink filesystem tools under AW authority
b1264c9 2026-10-26 chore(tools): record verification and prune stale Windows helpers
3420e6c 2026-10-26 fix(tools): align dotlink hardening under AW execution authority
71c1ad0 2026-10-26 fix(tools): make scoped publication and model results robust
11bea90 2026-10-30 docs(terminal): record bounded checkpoint and staged escrow
e337f0d 2026-10-31 feat(tools): consolidate AI-native filesystem core and secure backends
6f7845d 2026-10-31 docs(tools): record sealed DL-150 parity and next-agent handoff
75f6f00 2026-11-01 feat(tools): converge shared tool runtime
c0d8ee3 2026-11-02 fix(tools): reserve complete shell graph output
f0584bc 2026-11-02 docs(tools): record reviewed shared pin
8ea1b55 2026-11-02 build(tools): align shared libc dependency
656ce69 2026-11-02 build(tools): loosen reusable dependency bounds
12207a6 2026-11-02 docs(tools): record reviewed shared consumer pin
3cb3cea 2026-11-02 feat(tools): share canonical patch and binary execution
3409cd7 2026-11-02 docs(tools): record shared execution pin
bbd60b0 2026-11-03 fix(tools): harden shared runtime admission
5b6e098 2026-11-03 fix(tools): harden shared scheduler namespaces
2b6a2d1 2026-11-03 fix(tools): unify canonical request validation
8178e56 2026-11-03 fix(tools): decouple direct config from job limits
105cff2 2026-11-03 feat(tools): share canonical direct filesystem execution
0b27885 2026-11-04 fix(tools): harden shared runtime policy and recovery
a189402 2026-11-04 fix(tools): split mutation read and write ceilings
1c57075 2026-11-04 fix(tools): seal graph and grant-root semantics
05141b9 2026-11-04 refactor(tools): separate direct result ceilings
d0adcfc 2026-11-04 refactor(tools): make media ceiling host-selected
53afc4d 2026-11-04 fix(tools): align shared binary and base-root limits
59a34b7 2026-11-04 feat(tools): expose canonical request path intent
82e1f5d 2026-11-05 fix(tools): share canonical read projection
c312efe 2026-11-05 docs(tools): record fresh convergence review
5280bf0 2026-11-05 fix(tools): fence cross-process stage recovery
2ddc4b4 2026-11-05 fix(tools): share graph result semantics
593d14a 2026-11-05 fix(tools): preserve graph commit outcomes
f3fc6e2 2026-11-05 fix(tools): separate hidden and exposed job capacity
d837e91 2026-11-05 fix(tools): publish failed output quiescence
a1ec219 2026-11-05 fix(tools): compact retained output by owner
e8a50a6 2026-11-05 fix(tools): bound retained file output
59bdc3a 2026-11-05 feat(tools): attach process output atomically
ec9359d 2026-11-05 fix(tools): preserve output owner acknowledgements
f9abb96 2026-11-06 fix(tools): bound binary inputs and grep paging
630f807 2026-11-06 fix(tools): seal shared job admission and projection
fd20330 2026-11-06 feat(tools): reserve optimistic job exposure
25a87a7 2026-11-06 feat(tools): expose output owner state
4d1215e 2026-11-07 fix(tools): separate global and local execution policy
2fe8fd8 2026-11-07 fix(tools): preserve exact read data projection
ac97e7e 2026-11-07 refactor(tools): share native graph footprints
ee5e991 2026-11-08 fix(tools): align job capacity with exposed graph surface
b28bb7a 2026-11-08 fix(tools): scope runtime limits to enabled surfaces
f9a12cc 2026-11-08 refactor(agent): unify tool parallelism updates
a8a8b5d 2026-11-09 fix(tools): stabilize final integration review
55d93db 2026-11-09 fix(tools): preserve unknown cancellation outcomes
d749fa6 2026-11-09 docs(tools): record final shared pin review
4a23e92 2026-11-09 fix(tools): revalidate graph topology before effects
ae3e826 2026-11-11 docs: finalize AI-native jobs and agent runtime plans
4df93e2 2026-11-12 Establish reusable policy, session, and host crate foundations
e88c0c9 2026-11-12 Harden shared Graph Job transitions and unlaunched output settlement
4c5f5d4 2026-11-12 Brand aw as graph-native agent runtime and embeddable tools core
53243b5 2026-11-12 Document unified policy, sessions, and layered runtime design
bc5cc6f 2026-11-12 Illustrate graph-native runtime with theme-aware SVG and Mermaid
3c27d20 2026-11-12 docs: prepare checkpointed unified runtime implementation
ebcdf9a 2026-11-12 Keep graph-native README diagrams in Mermaid only
04ef81d 2026-11-12 Clarify graph execution and embeddable tools in README
be172b6 2026-11-12 Simplify README roadmap to engineering TODO checklist
406bfa5 2026-11-12 Resolve unified Graph, replay, authority, and integration design
890e9a3 2026-11-13 Resolve shared Job, replay, wake, and Graph ownership design
9e9ab04 2026-11-13 Implement unified Jobs and Agent runtime checkpoint
7800c8b 2026-11-13 Refresh unified runtime cross-repo handoff
0a6c6a0 2026-11-14 Complete unified Jobs and Agent runtime
88cd965 2026-11-14 Record finalized unified runtime pins
c9aaf0e 2026-11-14 Complete delegated browser authority and surface lifecycle
aaab161 2026-11-14 Complete workspace views UX and remote trust
```

</details>

<details>
<summary>416–441 · Workspace targets, shared runtime convergence and DL-200 design (26 commits)</summary>

```text
62b8da6 2026-11-15 Complete remote Workspace target integration
0d2b4e3 2026-11-15 Build configurable toolset and harden shared Job control
7d09d5f 2026-11-15 Advance workspace views, remote resources and handoff
be6d48d 2026-11-17 Harden shared Job output and journal uncertainty
403eb84 2026-11-17 Record signed shared runtime checkpoint
26a8c78 2026-11-17 Preserve strict output ACK replay across compaction
8df00be 2026-11-17 Record strict ACK replay checkpoint
a05d5c8 2026-11-17 Record dotlink D1 shared output adoption
beef1bc 2026-11-17 Harden Job writer quiescence
7e6fe20 2026-11-17 Align shared Job list metadata
d6009de 2026-11-17 Preserve typed MCP media results
30dc55a 2026-11-17 Record typed MCP media checkpoint
723ec24 2026-11-17 Add scoped receipt metadata and Job page profiles
792f0b3 2026-11-18 Allow scoped extended Agent tool results
796225e 2026-11-18 Separate process signal identity from lifecycle
63f4056 2026-11-18 Plan shared-first 0.17 runtime convergence
021b8ce 2026-11-18 Add shared process stop evidence types
eb325b3 2026-11-19 Complete shared 0.17 runtime convergence
61ed065 2026-11-19 Record shared 0.17 convergence handoff
7c7de6c 2026-11-19 Fix shared 0.17 projection boundaries
05dd2ff 2026-11-19 Record fresh 0.17 convergence handoff
1a5d0f6 2026-11-19 Relax shared MCP protocol dependency ranges
4234447 2026-11-19 Record final shared 0.17 implementation pin
b8a46a9 2026-11-20 Complete v36 runtime admission and process semantics
f035a00 2026-11-20 Record published dotlink repin and issuer trust
132bfd7 2026-11-20 Seal DL-200 architecture and implementation plan
```

</details>

<details>
<summary>442–504 · R6, Process, Agent and Event foundations (63 commits)</summary>

```text
7c3800c 2026-11-21 Seal DL-200 R6 architecture
c7cc948 2026-11-21 Checkpoint DL-200 Phase 0 owner hardening
3191e62 2026-11-21 Sync DL-200 R6 handoff checkpoints
307c7f5 2026-11-21 Extract shared Process runtime
320c27d 2026-11-21 Relax shared Process dependency constraints
22b5562 2026-11-21 Expose shared Process semantic stop
46e1125 2026-11-21 Bound Process output drain globally
a3ba87c 2026-11-21 Preempt interactive Process input at deadline
7c16708 2026-11-21 Flush captured output at drain bound
59d67ba 2026-11-21 Qualify bounded Process drain flush
0d2dc10 2026-11-21 Record cross-repo Process convergence
20a63a4 2026-11-21 Complete DL-200 R6 Process and replay correction
9784619 2026-11-21 Start DL-200 Phase 1 store-scope foundation
d9f53db 2026-11-21 Wire Agent owner seam
77fced2 2026-11-21 Make Agent recovery exact
b7059fb 2026-11-21 Mark accepted Agent input
0e82f73 2026-11-21 Activate Agent owner state
10aa467 2026-11-21 Add Domain principal groups
bcca6dd 2026-11-21 Add group Agent access
706f6f1 2026-11-21 Add immutable history owner
a5aa8fd 2026-11-21 Add full Agent access
0db1144 2026-11-21 Fork Agent history
0f3f3eb 2026-11-21 Wire Agent from refs
05d8a74 2026-11-22 Refresh DL-200 handoff
15968db 2026-11-22 Add host Agent state shell
6bc8f6f 2026-11-22 Preempt active Agent close
e0a9562 2026-11-22 Retire Agent wake recipients
91e79c4 2026-11-22 Close Agent finite work
c9501e5 2026-11-22 Compose stable Agent close
6bc8c97 2026-11-22 Retain root Agent Job runtime
0af6a63 2026-11-22 Add root Agent close seams
086ed74 2026-11-22 Compose root Agent close
ed0332f 2026-11-22 Activate host-created Agents
53f1201 2026-11-22 Publish initial Agent task
0c695a6 2026-11-22 Expose host Agent create
7833941 2026-11-22 Own logical Sandboxes
9633dfb 2026-11-22 Expose Sandbox reads and close
1d4988b 2026-11-22 Route non-current Agent close
426d1f8 2026-11-22 Authorize cross-Project Agent create
c6718fc 2026-11-22 Own staged Agent input plans
e546a75 2026-11-22 Send staged Agent inputs atomically
503706d 2026-11-22 Expose staged Agent input host API
838ea82 2026-11-23 Project immutable Turn provenance
90a1b86 2026-11-23 Project finite Job provenance
03d1224 2026-11-23 Rebuild Agent exposure from owner state
53cb41f 2026-11-23 Refresh Phase 1 comprehensive handoff
22df683 2026-11-23 Clarify handoff implementation boundary
7f4724f 2026-11-23 Expose Agent state RPCs
14b5387 2026-11-23 Start Event projection foundation
7e54a9d 2026-11-23 Add private Event scan
9958b7e 2026-11-23 Own source Event revisions
57d3940 2026-11-23 Add exact Agent Event reads
b2a63f2 2026-11-23 Scope Event cursor cleanup
639cebd 2026-11-23 Wake exact Agent Event reads
1c777dc 2026-11-23 Broaden Event reads to exact Projects
06a2164 2026-11-23 Own durable Event subscriptions
016b806 2026-11-23 Deliver typed Event inputs
bd18dcd 2026-11-23 Propagate Event disclosure and causality
5a04732 2026-11-23 Publish typed custom Events
a054914 2026-11-23 Expose model Event tools
53490a6 2026-11-24 Own durable EventHandler receipts
8fc2909 2026-11-24 Prove same-store Event universes
e0c6bb3 2026-11-24 Cut over Event delivery ownership
```

</details>

<details>
<summary>505–627 · Sources, snapshots, construction, protection and compatibility (123 commits)</summary>

```text
184ea6b 2026-11-24 Establish SourceDriver recovery contracts
8aa536f 2026-11-24 Refresh Phase 3 comprehensive handoff
f4e0491 2026-11-24 Persist Sandbox source bindings
2ef25d3 2026-11-24 Add Git SourceDriver clean capture
fa251cc 2026-11-24 Capture exact dirty Git source trees
2f28971 2026-11-24 Restore exact Git source trees
1507344 2026-11-24 Persist immutable checkpoint source sets
e405210 2026-11-24 Persist prepared source recovery custody
a720c06 2026-11-24 Fence complete source mutation sets
82015a4 2026-11-24 Bind checkpoint capture to prepared custody
21442aa 2026-11-24 Recover exact prepared source captures
b3e689a 2026-11-24 Publish prepared checkpoints under live source fences
c0aa38e 2026-11-24 Prepare exact non-destructive checkpoint restores
f29fa6c 2026-11-24 Publish fresh restored Agents with held source admission
718f798 2026-11-24 Bind independent Sandbox grants to exact source authority
c6d6740 2026-11-24 Fence source effects through typed Sandbox realization
81c5256 2026-11-24 Compose source authority with the original Process launch
ad19dcd 2026-11-24 Link source effect custody to original tool journals
eb1e6ff 2026-11-24 Route native source tools through pinned capabilities and original receipts
f9b9761 2026-11-24 Verify Git materializations and configure root-free native source tools
5fb3627 2026-11-24 Compose live native source approval into Actor host activation
6d93329 2026-11-24 Publish quiescent source binding changes under complete layout fences
cfa0517 2026-11-24 Retire checkpoints and reconcile exact retained anchors
e3a6348 2026-11-24 Close source-bearing Sandboxes without releasing retained layouts
3bbe8c5 2026-11-24 Reconcile closed Sandbox materializations and release retained layouts
5f77c63 2026-11-24 Release exact managed Git restores using original applied provenance
cce7363 2026-11-24 Restore exact checkpoint history into fresh destination baselines
75bda20 2026-11-24 Reconcile unpublished checkpoint capture and restore candidates
0dab4cc 2026-11-24 Share initial history ACL construction with checkpoint restoration
85028a4 2026-11-24 Share initial task custody with captured-source checkpoint restore
0bf9bf6 2026-11-24 Restore baseline initial tasks through existing encrypted custody
c5104db 2026-11-24 Refresh comprehensive Phase 3 continuation handoff
123d1e7 2026-11-24 Compose fenced Git checkpoint restore
188fb94 2026-11-24 Compose fenced Git Sandbox retirement
e1fb670 2026-11-24 Restore versioned baselines through Prepared custody
ec3a45b 2026-11-24 Compose fenced Git checkpoint capture and retirement
eaf4b47 2026-11-24 Own Agent Vault grants and fenced signing broker
cdb197a 2026-11-24 Fence Process launch and project scoped Vault proof
63417f3 2026-11-24 Recover interrupted source custody through original Turn
bf8a536 2026-11-24 Retain source custody through native worker settlement
a9b0eaf 2026-11-24 Fence ordinary Process launch and retain finite worker settlement
faa6436 2026-11-25 Recover marked Git private-index scratch custody
11ad45f 2026-11-25 Recover exact-subset unpublished Git materializations
8e3688c 2026-11-25 Verify source-free layout before final source detachment
35d1d3f 2026-11-25 Compose named multi-source native realization
9ce306e 2026-11-25 Recover durable native artifacts through original source custody
8efc5dc 2026-11-25 Provision native approvals from exact Store source bindings
4ddeed8 2026-11-25 Share finite source Process settlement with Vault projection
a446b86 2026-11-25 Own standalone Sandbox construction in Project-scoped receipts
950965b 2026-11-25 Derive isolated Sandboxes through original source custody
17fdc07 2026-11-25 Release managed Sandbox sources through original materialization custody
04d058d 2026-11-25 Attach versioned Sandbox sources with exact materialization provenance
3181bd0 2026-11-25 Replace managed Sandbox sources through one Prepared materialization
2541805 2026-11-25 Reserve empty Sandbox layouts through first-source attachment
f3a7535 2026-11-25 Reconcile exact partial Sandbox replacements through original custody
2b4fac3 2026-11-25 Enforce trusted minimum Process containment before launch
cf0b131 2026-11-25 Refresh comprehensive DL-200 Phase 3 continuation handoff
def7bba 2026-11-25 Enforce trusted containment for local shell Jobs
e2f3e66 2026-11-25 Install Git SourceDriver at production Store startup
80f1ca0 2026-11-25 Load persistent signing Vault provider configuration
9566d10 2026-11-25 Bind SourceDriver handles and preflight complete Git artifact state
9121572 2026-11-25 Configure trusted native shell containment at startup
3d2fd31 2026-11-25 Enforce single-link file policy for source-native capabilities
44d92bc 2026-11-25 Provision Git native source approval from trusted host configuration
1518684 2026-11-25 Expose redacted source and checkpoint metadata through authenticated stdio
077ac07 2026-11-25 Expose replay-safe history checkpoint creation through trusted stdio
ffa8fc9 2026-11-25 Expose replay-safe empty-baseline checkpoint restore through trusted stdio
94838c0 2026-11-25 Refresh comprehensive DL-200 Phase 3 handoff through empty-baseline restore
78a4c54 2026-11-25 Expose replay-safe logical checkpoint retirement through trusted stdio
0e68089 2026-11-25 Activate configured signing Vault through trusted stdio
0c9eab3 2026-11-25 Reconcile retired Git checkpoint retention through trusted offline maintenance
c99ff54 2026-11-25 Capture configured Git checkpoints through trusted offline host
5cfc6f6 2026-11-25 Restore captured Git checkpoints through trusted offline host
2291ac3 2026-11-25 Reconcile original unpublished Git checkpoint operations
29e4d4d 2026-11-25 Reconcile closed Git Sandbox retention through trusted offline host
7f9a2f6 2026-11-25 Dispatch explicitly selected signing broker through trusted stdio host
bcd1832 2026-11-25 Disclose Vault entry refs only under exact live provider metadata authority
8e0c950 2026-11-25 Disclose exact source identities under independent host metadata approval
bab8987 2026-11-25 Derive standalone Git Sandboxes through exact offline host approval
8532f5e 2026-11-25 Create standalone Git Sandboxes from exact approved retained baselines
6974a4b 2026-11-26 Attach retained Git versions through exact offline Sandbox authority
0110a2c 2026-11-26 Replace managed Git sources through exact offline Sandbox authority
6cdfd88 2026-11-26 Release managed Git sources through exact offline Sandbox authority
b8564e3 2026-11-26 Expose approved Git Sandbox source mutations through the original stdio host
fdcdb54 2026-11-26 Complete EventInput causal binding through original journal adapters
7b92686 2026-11-26 Normalize Rust source formatting
e34da44 2026-11-26 Admit original native source Actors under live approval
1215c2e 2026-11-26 Reconcile Agent queue revision and local history disclosure
c963f43 2026-11-26 Activate approved native Git source Agents through stdio
3e4132b 2026-11-26 Withdraw live native source authority and cancel the original Turn cooperatively
7b5dae5 2026-11-26 Recover pre-tool source Runs and exact native artifact custody
a747e78 2026-11-26 Reconcile original native Turns from complete source release evidence
7ea0980 2026-11-26 Reconcile Phase 3 comprehensive handoff after native Run recovery
15f4f16 2026-11-26 Prove native no-start from original claim-gated routes
a101dc5 2026-11-26 Recover original native artifacts in approved linked Git worktrees
a58e39e 2026-11-26 Bind source Process custody to actual receipts and held recovery proof
8bcdb13 2026-11-26 Connect registered source Process drivers to the original foreground Job runtime
3eb2da2 2026-11-26 Reconcile original foreground source Process Runs from exact custody evidence
b41d150 2026-11-26 Compose fixed native and foreground Process source routes in one Agent
d10ab7b 2026-11-26 Bind foreground native Graph nodes to exact source custody
148b127 2026-11-26 Recover exact native Graph artifacts and bound compact Job status
0f9807f 2026-11-26 Bind registered foreground Process Graph nodes to original source custody
34ebeb2 2026-11-26 Project provider-selected signing proofs through original Process Graph runtime
7be6b9e 2026-11-26 Project anonymous Vault file and socket proof capabilities through original Process owner
5941d9f 2026-11-26 Bind protected source and Vault disclosure to original effect custody
92aefcb 2026-11-26 Bind live Vault signing broker to original Process lifetime and authority
435bd7d 2026-11-26 Dispatch approved source construction through original host RPC owners
05e5523 2026-11-26 Reconcile approved physical retention through original host owners
3c67319 2026-11-26 Guard quiescent source and Vault registry maintenance with original custody
e56cd92 2026-11-26 Refresh comprehensive DL-200 Phase 3 handoff and continuation prompt
5d879ab 2026-11-26 DL-200 R6: replace managed sources for a held isolated Agent
d027435 2026-11-27 DL-200 R6: attach and release managed sources for held Agents
26e1d8e 2026-11-27 DL-200 R6: preserve held source authority across final release
1f5ff72 2026-11-27 DL-200 R6: qualify actual source construction and maintenance stdio
9333986 2026-11-27 DL-200 R6: admit initial tasks for configured captured restore
1135f25 2026-11-27 DL-200 R6: authorize exact cross-Project captured restore
386d877 2026-11-27 DL-200 R6: recover configured empty-baseline initial tasks
ff12f14 2026-11-27 DL-200 R6: compose typed protected Views over authorized snapshots
38c4775 2026-11-27 DL-200 R6: preserve protected manual context disclosure manifests
06d3d99 2026-11-27 Refresh cumulative DL-200 Phase 3 v62 handoff and continuation prompt
d511720 2026-11-27 DL-200 R6: validate retained SourceDriver semantics before replacement
bf6792a 2026-11-27 DL-200 R6: fence participant dispatch with exact Agent access generation
a47492f 2026-11-27 DL-200 R6: retain protected inherited context selection provenance
```

</details>

<details>
<summary>628–675 · Live harness: native operations, contracts, activation and component roles (48 commits)</summary>

```text
746101e 2026-11-28 docs: design live programmable harness and refresh README
22bdf9d 2026-11-28 feat(host): expose native Agent state service
8c198be 2026-11-28 feat(host): share staged input execution with native service
1d43b82 2026-11-28 feat(host): share Agent creation and close with native service
d3bad0f 2026-11-28 feat(host): add direct submission and exact Turn cancellation
d161f14 2026-11-28 feat(control): add shared contracts and typed stdio client
7c0db3c 2026-11-28 feat(control): add read-only original operation lookup
aa5c4f8 2026-11-28 feat(control): expose authoritative Turn result observation
38172bc 2026-11-28 feat(control): expose Agent state and access management
c5c0d8e 2026-11-28 feat(control): add keyed Agent creation and recovery
403e477 2026-11-28 feat(mcp): serve the shared AW control surface
b26a96c 2026-11-28 feat(host): drive the bound Agent queue with joined shutdown
36aba2c 2026-11-28 feat(observation): expose repeatable Agent and Turn snapshots
c60ab27 2026-11-28 feat(control): expose original Agent close across SDK and MCP
e046cf4 2026-11-28 feat(inputs): expose bounded staged Inputs across SDK and MCP
d08cdb3 2026-11-28 feat(harness): normalize composition and retain frozen native bindings
45920cc 2026-11-28 feat(harness): persist private candidates across native SDK and MCP
bc7a28a 2026-11-28 feat(harness): adopt frozen native composition at original Turn admission
a377bb3 2026-11-28 feat(harness): retain original pipeline and retry constraints
da2c480 2026-11-28 feat(harness): retain routing and paid-decision source authority
3df3c2b 2026-11-28 feat(harness): activate compatible native revisions with binding CAS
3bbf770 2026-11-28 feat(harness): expose native activation through the original driver
10f7c98 2026-11-28 feat(extensions): publish typed native definitions atomically
bcb1dc1 2026-11-28 feat(harness): prepare native components from coherent snapshots
484c75c 2026-11-28 feat(hooks): register exact native revisions for harness composition
f33c8c2 2026-11-29 feat(harness): activate ordered native hooks and capture routing admission
fa43de2 2026-11-29 feat(harness): capture exact planner hook admission
dfa016a 2026-11-29 feat(harness): retain auxiliary admission and hook custody
044d82d 2026-11-29 fix(lifecycle): refuse close with retained hook custody
f1ad21c 2026-11-29 feat(harness): resolve checked native state owners
c36009d 2026-11-29 feat(harness): inherit selected auxiliary prompt hooks
d0b1fd5 2026-11-29 feat(harness): add typed native instruction programs
ac016eb 2026-11-29 feat(context): bind pending blocks to original turn admission
dc7dce8 2026-11-29 feat(context): preserve original prompt projection order
5ee840e 2026-11-29 feat(context): execute native pending context ordering
51ce053 2026-11-29 feat(context): admit explicit context selection and discard
1a6063b 2026-11-29 feat(context): preserve exact native context prefixes
ba2caac 2026-11-29 feat(harness): activate checked native context selections
bfcb442 2026-11-29 fix(context): retain admitted selection across authority segments
8e8afc4 2026-11-29 feat(harness): activate native loop scheduling strategies
d3cc03a 2026-11-29 feat(harness): activate checked native toolset selections
d9ee39d 2026-11-29 feat(harness): activate same-account native route selections
09e2857 2026-11-29 feat(harness): retain typed tool declaration evidence
e5c25dd 2026-11-29 feat(harness): expose scoped native tool inspection
0897070 2026-11-29 feat(harness): expose scoped tools to instruction programs
cf510a2 2026-11-29 feat(harness): restrict native prompt tool visibility
9477781 2026-11-29 feat(harness): inspect tools in native tool callbacks
3486a5a 2026-11-29 feat(harness): expose scoped tools to context programs
```

</details>

<details>
<summary>676–705 · Jobs, timelines, callback lifetime and first authored Read (30 commits)</summary>

```text
90c3ff9 2026-11-30 fix(jobs): retain exact payload read lifetime
9db1145 2026-11-30 feat(jobs): expose typed finite reads through the original owner
e434b0f 2026-11-30 feat(jobs): expose typed finite output acknowledgment
60a2840 2026-11-30 feat(jobs): expose typed finite status through the original owner
5abaf42 2026-11-30 feat(jobs): expose typed finite cancellation through the original owner
05ac5f3 2026-11-30 feat(jobs): expose typed finite input through the original owner
9904772 2026-11-30 feat(jobs): expose typed unified job listing through original owners
75a33c9 2026-11-30 feat(core): retain Actor evidence for peer reads
3037cd9 2026-11-30 feat(jobs): define typed work listing metadata
0708a9c 2026-11-30 feat(store): page work trees at one publication cut
c8525f5 2026-11-30 feat(jobs): fence typed finite subscriptions
5d7b249 2026-11-30 feat(jobs): traverse visible work on original hosts
b375ea9 2026-11-30 feat(cli): route work trees through live owners
f9afafd 2026-11-30 docs(harness): record signed Jobs checkpoints
bb1006f 2026-12-01 feat(store): identify committed Turn facts
507e080 2026-12-01 fix(jobs): fence child pages through disclosure
8bcdcd9 2026-12-01 feat(store): page Turn timelines at a fixed cut
45913c6 2026-12-01 feat(jobs): expose native and wire Turn timelines
26dbb00 2026-12-01 docs(jobs): record Turn listing checkpoint
941adaf 2026-12-01 perf(jobs): read status from exact branch metadata
5e955d3 2026-12-01 fix(jobs): scope queued status to the target Turn
906ab3b 2026-12-01 fix(store): read live Job positions in one snapshot
ca2ed9f 2026-12-01 fix(jobs): verify foreign roots on their owner
d8b2ab0 2026-12-01 docs(jobs): record signed status and paging fixes
6c92c4e 2026-12-01 fix(jobs): reserve revision slots only for waits
3226520 2026-12-02 fix(jobs): observe settled Turns during active prompts
9052eeb 2026-12-02 fix(core): expire native callbacks at their causal boundary
468c3f0 2026-12-02 feat(core): establish authored Tool admission
42cda6b 2026-12-02 feat(journal): retain authored Tool origin in durable receipts
2075a07 2026-12-02 feat(core): expose scoped native authored Read calls
```

</details>

<details>
<summary>706–727 · Authored siblings, causal auxiliary operations and fork-funding design (22 commits)</summary>

```text
59063c4 2026-12-02 feat(ui): show authored Tool receipt origins
7f2be5e 2026-12-02 feat(tools): admit bounded typed Read siblings
1504c2f 2026-12-02 docs(harness): record signed authored Read scope
9742228 2026-12-02 feat(hooks): expose admitted auxiliary purpose
01e19d9 2026-12-02 fix(core): cancel captured auxiliary work with its owner
d9ddbae 2026-12-02 docs(harness): record auxiliary admission boundaries
e66de07 2026-12-02 fix(hooks): recheck auxiliary access per callback
65680d5 2026-12-03 fix(core): honor caller cancellation between hooks
a5fc7ca 2026-12-03 feat(core): run auxiliary prompts in one causal window
414e127 2026-12-03 fix(routing): fence each classifier delivery
9e32e82 2026-12-03 fix(host): check cancellation at native dispatch
41735a3 2026-12-03 fix(tools): fence local passthrough dispatch
463090b 2026-12-03 perf(policy): hash each routed request once
cc229e3 2026-12-03 fix(host): decouple participant stop from payer
c2a2103 2026-12-03 fix(host): preserve child context authority
fd2b59b 2026-12-03 perf(host): move unmetered child journal entries
237e023 2026-12-03 docs(harness): define per-fork funding policy
b280179 2026-12-03 docs(harness): scope fork funding by Domain
3c0e24c 2026-12-03 feat(policy): compose host-defined offers and limits
a46c080 2026-12-03 feat(host): bind self-pay to the child input
35df37e 2026-12-03 feat(store): check both sponsored fork leases
8c9434c 2026-12-03 fix(host): honor cancellation in child decisions
```

</details>

<details>
<summary>728–748 · Sponsorship, callback authority and history pages (21 commits)</summary>

```text
3c6e8fe 2026-12-03 feat(store): bind sponsor offer to peer child input
950b78b 2026-12-03 feat(store): reserve sponsored child attempts
2a7e2df 2026-12-03 feat(store): bind terminal onward sponsorship
e82405c 2026-12-03 perf(cli): keep driver wake commands small
2402078 2026-12-03 test(cli): create private fixture directories
0066a81 2026-12-03 fix(core): recheck access before each summary hook
e8d97cf 2026-12-03 fix(core): recheck access before each planner hook
10d6f52 2026-12-03 fix(core): recheck access before each review hook
044269d 2026-12-03 fix(core): gate hook-free auxiliary replies
f9870d3 2026-12-03 test(store): clear strict Clippy warnings
ec9d605 2026-12-03 fix(tools): share exact-fit Job output pages
80a1bae 2026-12-03 feat(tools): type native Jobs history reads
f671d7a 2026-12-03 fix(cli): fit history pages with resumable cursors
8f1d498 2026-12-03 fix(cli): separate latest results from history pages
174701c 2026-12-03 fix(tools): reject byte options on Agent history
8f61348 2026-12-03 perf(cli): resolve Job parents only for ^ refs
6d67464 2026-12-03 perf(cli): render Agent history rows on demand
d83c44d 2026-12-03 test(store): use v2 evidence in archive fixture
73f8a58 2026-12-03 perf(core): avoid cloning history for validation
10b84e3 2026-12-03 perf(store): read history and provenance together
28d336f 2026-12-03 fix(jobs): keep history cursors fixed size
```

</details>

<details>
<summary>749–767 · Cross-client results, admission fences and eligible revision overlap (19 commits)</summary>

```text
6fc77fa 2026-12-03 test(control): verify cross-client Turn cancellation
0fe195e 2026-12-03 fix(mcp): exclude JSON escaping from metadata size
544b589 2026-12-03 fix(store): fence Queue claims by native harness
02650e3 2026-12-03 perf(core): read Turn IDs without cloning history
97db11d 2026-12-03 fix(driver): verify native harness before startup
da66c63 2026-12-03 test(store): restore predecessor fixture schemas
9f2914d 2026-12-03 perf(store): read the selected harness once
f0f2f5d 2026-12-03 fix(store): pin the admitted auxiliary source
a71cc57 2026-12-03 perf(store): share native callback scope checks
20ab4fc 2026-12-04 feat(store): let pinned side calls span activation
aa98f51 2026-12-04 feat(store): let pinned summaries span activation
ba29731 2026-12-04 fix(core): recheck context before Prompt hooks
9f6d9d1 2026-12-04 perf(store): reuse authorized pending context
8573a44 2026-12-04 fix(store): bind harness checks to admitted Turns
f4b073f 2026-12-04 feat(store): let pinned Turns span activation
f1e6668 2026-12-04 refactor(store): migrate from the recorded version
e227e73 2026-12-04 feat(driver): install a published harness binding
1bacb15 2026-12-04 feat(store): publish across a live queued Turn
2ef98cd 2026-12-04 feat(driver): install prepared native successors
```

</details>

<details>
<summary>768–788 · Component retirement, original-driver custody, native State writes (21 commits)</summary>

```text
adeac43 2026-12-04 fix(core): release withdrawn native definitions
23dcdb8 2026-12-04 feat(core): stage Hook custody apart from the base
7b0357c 2026-12-04 perf(host): share frozen installation custody
28e0709 2026-12-04 feat(host): release independent native Hooks
af92ad9 2026-12-04 fix(store): drain admitted work for declared State
35ff762 2026-12-04 fix(store): fence staged harness publication
0e66ff5 2026-12-04 fix(driver): retain activation across resolution
4eabdc8 2026-12-04 fix(host): release replaced native root selections
154ea3f 2026-12-04 feat(control): repin components in harness drafts
056da2f 2026-12-04 fix(core): recheck access at each Tool Hook
3bb2393 2026-12-04 perf(store): check Turn access in one snapshot
14afbab 2026-12-04 fix(core): recheck Turn access at Tool dispatch
61c85cd 2026-12-04 perf(kernel): classify read waves lazily
531b8a5 2026-12-04 feat(core): bind writes to exact State snapshots
c0e256c 2026-12-04 fix(host): pin Tool grant evidence to its issuer
396c8f1 2026-12-04 test(host): create private source fixture roots
cc3834a 2026-12-04 feat(core): scope State writes to admitted Tools
6327061 2026-12-04 feat(host): bind writes to selected harness State
8c8dc1f 2026-12-04 feat(core): isolate native State per Agent
6d0b643 2026-12-04 perf(host): move prepared revisions to the driver
25e200d 2026-12-04 fix(store): hold cold receivers with native State
```

</details>

<details>
<summary>789–803 · Atomic driver leaves, candidate discovery, restore fences and exact inventories (15 commits)</summary>

```text
9ef156a 2026-12-04 feat(core): publish native drivers atomically
9d19ab8 2026-12-04 feat(core): version native driver registrations
f1b06bb 2026-12-04 feat(host): prepare exact native drivers
f947f98 2026-12-04 feat(control): list private harness candidates
59a5401 2026-12-04 feat(control): inspect the harness used by a Turn
042d644 2026-12-04 perf(store): encode harness candidates once
0f16a14 2026-12-04 fix(store): fence native receivers across restore
ac803bd 2026-12-04 fix(store): fence loaded context across restore
1487ea8 2026-12-04 feat(host): pin native Event and View revisions
8e45068 2026-12-04 fix(store): fence native adoption across restore
3f3c685 2026-12-04 perf(core): share immutable Tool registrations
f367c5f 2026-12-04 feat(host): verify native Toolset dependency pins
1cb0640 2026-12-04 feat(host): pin native Route provider adapters
661fec4 2026-12-04 feat(host): resolve coexisting native revisions
d906d5d 2026-12-04 feat(host): resolve driver candidates from inventory
```

</details>
