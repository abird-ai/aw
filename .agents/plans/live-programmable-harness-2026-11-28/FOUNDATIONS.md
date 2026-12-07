# Foundations — shared contracts, composition and integrated live runtime

Date: 2026-11-28 · Base: `a47492f45813f1e85f85e706e7f33292f0c3e6f0`
Status: **HP‑1–3 and the M1 technical exit qualified on signed `0ea8293`** for the supported profiles below. Earlier progress notes describe their own checkpoints. The separately staged plan queue has not been rewritten.
Scope: HP-1–HP-3 are identifiers local to this plan, not new global AW/DL-200 phases.
Parent: [README](README.md) · [Design](DESIGN.md) · [Queue](TODO.md)
Contracts: [API and protocols](API_AND_PROTOCOLS.md) · Later work: [Authoring](AUTHORING.md)

## 0. Implementation invariants and ownership

- One original Agent/TurnMachine/TurnJournal, Actor Input owner, Store, JobManager,
  Process lifetime and output/ACK owner. A Service composes them.
- Preserve accepted history, exact authority generations, paid receipts and unknown
  effects. A behavior revision never restores a revoked permission.
- Preserve `no_std/alloc`, stateless, JSONL minimal and durable feature boundaries.
  A durable harness feature may be unavailable in a smaller host; report that limitation.
- Use L5 only; leave ZeroGravity, reserved UX and frozen physical Sandbox outside
  these changes. SourceDriver/Vault replacement retains its reviewed boundary.
- Existing R6 work remains authoritative. Reconcile overlap with its owner before
  implementation; do not create parallel registry, State or dynamic-host efforts.
- Implement coherent slices below as useful deliverables, not tiny ceremonial
  checkpoints. Verify behavior at existing owner boundaries; no evidence dumps
  or separate report artifact for every helper or accessor.
- All new type/method/schema names below are proposed. No schema version number
  is reserved; determine the actual migration parent at implementation HEAD.

| Existing owner/path | Extraction or extension |
|---|---|
| `src/main_full.rs::Host` | Move domain composition; retain settings presentation, CLI parsing and renderer state |
| `src/actor_owner.rs::Service` | Reuse Input admission, writer/ACL fences, cancellation and original run settlement |
| `src/agent_lifecycle.rs`, `src/agent_jobs.rs` | Reuse create/close/activation, exact Router and Job ownership |
| `src/headless.rs` | Decode/encode typed operations; remove extracted business logic |
| `crates/aw-host` | Public `service::Service`, domain facets and trusted composition |
| `crates/aw-client` | Typed attached operations; existing owner IPC and uncertainty rules |
| `aw-agent-core/{agent,registry,publication,hooks,runtime}.rs` | Resolve/retain behavior and install at original admission boundaries |
| `aw-store/{pipelines,routing}.rs` and current Store APIs | Retain component revisions, authority, effects and recovery owners |
| `src/context_flow.rs`, Store context/history APIs | Canonical authorized context projections; no history edits |
| `aw-tools-adapter::JobRuntime`, `aw-process` | Existing finite work and physical execution; no new scheduler |

### Qualified slices after `d906d5d`

| Original owner | Executed path | Still open |
|---|---|---|
| Policy admission (`6ec8009`, `622c236`, `0f12372`) | SQLite guardian: fixed default, independent Steps, public Prompt and one explicitly released shared-State projection. Wrong binding/input refuses before payment; withdrawal during a reply keeps usage without a decision or retry. | No general State read/write port, migration or recovery. `Narrow` with released State is unsupported. |
| Agent and Queue (`f1f9657`, `4e8fd7f`) | Embedded Rust publishes a fresh Agent, binds its actual receiver and drives Turn 1. Two separately journaled fresh Agents execute the default and custom definitions from one checked inventory with their own accounts and Toolsets. | Embedded slice only. The later `c973504` shared creation path is below; no concurrent child execution claim. |
| Original driver (`c810e51`) | MCP prepares R2 while R1 is parked; attached Rust activates it. Historical attribution stays R1. Stdio reconnect/exact cancellation runs separately. | Broader overlap, retirement and restoration; not full V2/V7. |
| Logical Sandbox (`5889fce`) | Opt-in Host Control, attached Rust and MCP page redacted metadata under origin View **and** current Project authority. Foreign Project/cursor refuses. | No source access, physical containment, or blanket HP-1 capability coverage. |
| Participant funding (`28f62ba`) | Self-pay plus a dispatching child Input does not grant the parent’s pin or pay for a Turn that did not start. Four Store subagent regressions passed on the signed source plus this test. | Positive owner-paid delegated selection is not in `main`. It must bind the fresh receiver to the exact allocation before the original child Input and recheck funding at dispatch. |

Focused checks: CLI `policy_runtime::tests::`, `host_execution`, `host_control` and original root driver; Host `harness` and `harness_admission`; Core `auxiliary` integration and publication tests; SQLite auxiliary, Project-authority and Sandbox restart tests. A separate product-source export of `5889fce` passed all nine policy, native admission, `host_control` and `host_execution` tests without unrelated worktree changes. Local providers, not paid network inference. These checkpoints did not by themselves close HP‑1–3/M1. Owner-paid delegated first binding/funding is separate from ordinary selected creation: [M1](IMPLEMENTATION.md#m1--complete-programmable-foundation) requires one native composition scenario from V3, not all delegated funding modes.

### Signed foundation work after `260b319`

| Commit | Verified behavior | Boundary |
|---|---|---|
| `560b253` | Public Process ABI‑3: checked manifest, host/child JSONL envelopes, method-correlated replies and 18 scoped port operations. An independent Draft 2020‑12 validator accepted real host and child frames. | Data only. The process host executes ABI 2 and refuses explicit ABI 3 before probing. A declaration or callback match is not a grant. |
| `f73e819`, `e3e81e7` | Warm replacement refuses an unrelated publisher and continues the original SQLite scenario’s counter from 42 to 43. A cold reopen with identical pins but lost State explicitly refused `bind_native`: no new installation, Turn, or provider call. The original Turn and its 14 input/6 output tokens survived. The stateless exact-recovery scenario also passed. | Exact-or-unavailable, not arbitrary State reconstruction or migration. Four native `harness_admission` cases and strict Clippy passed on the cold-refusal test slice. |
| `0f2244b` | Actions, Resources and ordinary Settings resolve through root publication. The admitted native Action reached the original Service edit; the same retained handle was denied after withdrawal of permission. | Semantic UI selects presentation, not invocation. Headless Core does not enable the optional UI dependency. |
| `f490f72` | Fourteen typed data contracts for Context, Events, configured Extensions and logical environments, reusing the original DL‑200 subject parser. Exact exported slice: `aw-control` all features 33 passed, minimal 11, strict Clippy passed. | No new Control/MCP advertisement, process discovery, paid context operation or checkpoint restore. |
| `69110dd` | A native evaluator scored the released answer of one journaled Turn. The report retained unknown usage; the policy check could not activate an Agent. Provider facts came from the existing selection; revocation withheld the projection. | No experiment runner, evidence-required activation, remote probe, provider pin at dispatch or paid scorer. |
| `a9103a1`, `df52dd5`, `757c778`, `b86091e` | The schema catalog covers all 13 §7 families: 30 understood Control methods plus 25 data-only declarations. Stdio preserves the ID and returns `unsupported/not_started` for an unimplemented method. Original JobsTools share six parsers; four portable profiles map into native arguments, preserving exact decimal counters. A finite read projection did not grant ACK credit. | The bound host advertises **only** its supported subset. Structured Jobs declarations do not add attached or MCP dispatch; `jobs.get/cancel` remain exact-Turn methods. |
| `c973504` | The original Agent `INSERT` initializes the desired revision; task publication shares its transaction. MCP drove the explicitly selected child and attached Rust drove the trusted-default child. Both first Turns retained their actual journal pins. An unavailable installation left the original Input pending with no Turn or provider call. | Child workers install the CLI’s fixed Context/Strategy/Route/Toolset profile and selected instructions/limits. This does not give children independent dynamic activation, delegated funding, or implicit Tools. |
| `9801d8b` | Opt-in `aw-host/pipeline-strategy` distinguishes an original loop, typed Action and exact Store pipeline revision. A registered Action advanced one pre-admitted run. A started external attempt remained unknown with the original ID after the deadline. | No admission, scheduler or new Agent loop; default and harness-only builds omit Store and pipelines. Two native Strategy tests and strict Clippy passed. |
| `eb1089b` | Legacy creator and activator ports default to no initial-selection support. The incompatible creator received zero calls, with no new row or receipt. A refused later call did not erase the original publication. | Accurate pre-entry refusal, not a readiness guarantee for opted-in ports. On the exact slice: original `host_control` (2), `host_execution` (1), lifecycle (3), strict integration Clippy passed. |
| `7721690` | A trusted `ScopedCall` borrows an absolute deadline, cancellation signal and admission callback. Native/attached/MCP consumers charge once per call, detach an interrupted watch and refuse a fresh mutation without a receipt. The original owner settles entered work. | Neither this window nor a port declaration grants access. Listing after loss of origin View is a denial, not an empty page. |
| `6760f48`, `70e250d` | The attached client reads one original keyed receipt. An applied creation whose initial worker could not be installed had **no execution ref**. Native, attached Rust and MCP returned the same completed child Turn, attachment, uncertainty and answer; the existing cancellation case remains distinct. | 12 declared keyed method schemas use `OperationReceipt<T>`; all 30 implemented v2 result shapes remain unchanged. Missing lookup is not NotStarted or Compacted. |

Combined export, `--locked --offline`: **15/15** across seven complete Host/CLI integration targets, **48** Control all-features tests, **8** client Control tests, strict affected Clippy. Independent Draft 2020‑12 consumer compiled all 55 schema pairs and checked absolute versus contextual receipt refs. CLI stateless (`--no-default-features`), JSONL `minimal`, bare Host and harness-only Host checks passed. Kernel and Control no-default normal dependency trees are empty. The narrow CLI builds retain the existing dead-code warnings for `configured_agent_options` and `local_provider_account`; no warning-free CLI-minimal claim.

**Interrupted activation (`acb6903`):** a process exited after journaling one R1 invocation intent and committing R2, before finishing R1 or installing R2. A new Store incarnation kept the R1 Turn pin, R2 desired binding and the original keyed receipt. R1 was interrupted with dispatch and tokens unknown. Unbound/stale fallback refused; no Turn 2 or automatic retry. This is a Store interruption test, not a paid provider call.

The [public Route example](../../../examples/sdk-host/README.md) (`b3645f9`) runs one original `Agent` on local `echo` then `review`; the journal reports Turn bindings 1 and 2. A separate Rust consumer reproduced it. No-argument CLI startup reached `/quit` with fresh HOME/XDG, no network or child execution and no SQLite file. Core-only and embedded-alloc wasm cuts and CLI stateless/minimal cuts passed. Local debug/tmpfs timing (3 Stores, 16/48 retained Turns): the selected path added **7.91–8.56 ms** to prompt → `Started`; historical pin lookup added **0.14–0.18 ms**. Not a release or disk-backed benchmark.

**Activation and Hook width (`9f823ec`):** three fresh debug/tmpfs Stores on `eb1089b`: median admission 17.71 ms (four roots), 37.56 ms (+4 interested Prompt Hooks), 99.53 ms (+16 Prompt Hooks), 17.82 ms (+16 uninterested Tool Hooks). Equal-width controls isolate interested delivery, not a particular query, lock or allocation. Store preflight was 3.16–3.21 ms, commit including rechecks/receipt 3.82–3.90 ms; neither is a bare SQL CAS. On the combined `70e250d` source plus probe: 16.83 / 36.92 / 96.17 / 16.92 ms respectively. No checks were bypassed. On 15 alternating fresh HOME/XDG pairs, default debug startup `a47492f` → `eb1089b` was 24.13 → 25.00 ms to ready and 41.51 → 43.37 ms through `/quit`; paired ranges crossed zero. These whole-build numbers do not attribute a feature regression.

Exact catalog slice, locked/offline: `aw-control --all-features` **42 passed**, default library **11**; wire-only check and strict all-target Clippy passed. Four real stdio protocol regressions passed. Original Jobs adapter checks: **19** Jobs-filtered, **3** finite-read/payload integrations with explicit `AW_BASH`/`AW_GIT`, plus **4** public argument/projection tests. No change to Store schema or process execution ABI.

Original selected-create verification on the integrated source: `host_control` (2), `host_execution` (1), Store `agent_host::tests::` (3) and native `harness_admission` (3) passed. The real root-driver parked-Turn regression, exact native Hook retirement, quiescent vault withdrawal and all 14 Core `journal` tests passed. Retained snapshots/handles block Hook removal; failed Tool intent never enters the effect; a hidden provider continuation is refused on restore. `agents.create` is **not** the delegated allocation constructor: the isolated owner-paid patch is not in `main`. Before scoped calls it applied to the working files, but not the staged `harness_binding.rs:1022`. At `9f823ec` both checks additionally require a Host `service/harnesses.rs` rebase; the index still has the original Store conflict. No delegated-positive case is claimed.

**Later implementation.** `506e78f` integrated selected first revisions into the model’s funded `agent` constructor. It binds the revision at the child’s original allocation under the parent Turn. The later [native CLI workflow](../../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child) exercises that constructor and reads the admitted revision and metered result after exit. The stock socket’s `agents.create` has separate creation and child Turn authorities.

### M1 decision — signed `0ea8293`

| Gate | Evidence and limits |
|---|---|
| HP‑1 — common contract and ownership | 55 bounded request/result pairs across 13 families; discovery advertises only configured methods. `7721690` shares the original request window; `6760f48` projects the original keyed fact. Stdio, native and MCP use the same Agent/Queue/Job/Store owners. A cancellation receipt does not imply a settled Turn. |
| HP‑2 — public composition | `b3645f9` and `9801d8b` exercise exact native roles; the external example authors a Context program and switches the actual Route. `0ea8293` joins one keyed publication to current native readiness. Its portable receipt identifies the exact candidate and missing pins; only the native result can hold executable handles. Same key + a different inventory changes readiness, not publication. Existing v2 metadata results are unchanged. |
| HP‑3 — common runtime | Configured embedded, attached and minimal MCP surfaces discover/create/send/observe/cancel/prepare/inspect/activate. `c973504`, `eb1089b` and `70e250d` qualify first Turns, legacy refusal and retained successful results. Original-driver activation, Store CAS/replay, Tool/Hook custody, revocation and explicit recovery are exercised at the owning layers. `e3e81e7` refuses lost State; `acb6903` preserves committed R2 and an interrupted R1 without replay. |
| M1 — V1/V2/V7 plus native V3 | Final exported product sources matched all 881 signed blobs. Seventeen tests across `host_control`, `host_execution`, `host_inputs`, `harness_admission`, `service`, `native_strategy`, `optional_components`, plus the separate interrupted-activation process test passed (`--locked --offline --all-features`). Final Control all-features (48), client Control (8), stateless and JSONL-minimal CLI, service-only/harness-only Host, strict affected Clippy and the public example passed. Outside the workspace the consumer returned `echo` on Turn 1/binding 1, `review` on Turn 2/binding 2, without `aw-cli`, provider adapters or MCP. See `9f823ec` above for actual optional timing and startup/cut checks. |

**Scope:** not full HP‑4–9 engines, live inference, general concurrent State migration, arbitrary child activation, owner-paid delegated selection, physical Sandbox qualification, or release. The full harness plan remains open. Its `TODO.md` has other staged and unstaged changes; reconcile the foundation checkboxes separately rather than overwriting that index.

### Foundation coverage and independent implementation

HP-1–3 establish the shared substrate for the whole declared product. This includes
the public API families, component integration points and protocol semantics now
known from HP-4–9. Their contracts cannot be postponed until the first component
happens to need them.

Distinguish three outcomes:

| Outcome | Required by foundation exit |
|---|---|
| Shared contract | Compiling native values/signatures, bounded wire schemas, owner/capability mapping and compatibility rules for every already-planned family |
| Common runtime | Working registration, preparation, activation, current authority, receipt/recovery and observation paths through existing owners |
| Consumer proof | Real default/custom composition through embedded Rust, attached Rust and minimal MCP; independent component consumer through public boundaries |

Later phases implement richer clients, context/strategies, dynamic execution,
experiments, improvement and inference adapters. A schema alone is not an
implemented capability. Advertise only executable supported operations; a known
but unimplemented family is refused before effects and does not start a service.
Use the existing dispatch/capability path rather than an empty manager per family.

The contract set covers declared work, not hypothetical future plug-ins. Do not add
a universal component trait, arbitrary JSON execution interface or `Any` service
locator. Reuse existing typed owner contracts; add a narrow missing interface only
where one of the planned consumers needs it. Private algorithms, layouts and
component schemas remain independently evolvable under the compatibility rules.

### Implementation style and performance

- Prefer concrete structs/enums and borrowed typed inputs; use generics where
  useful for ordinary reusable Rust code. Runtime dispatch belongs at actual
  provider/plugin/transport substitution boundaries, not every internal method.
- Reuse semantic validation and owner checks across SDK/transports. Avoid
  parallel validators, generic meta-frameworks, per-feature managers and new
  proof-wrapper types when existing domain types and guards already express it.
- Resolve names, normalize/hash definitions and prepare dependency closures once
  outside the execution loop. Retain immutable handles; do not clone/serialize a
  whole harness, hash definitions or query Store on every token/tool event.
- Current live authority checks remain at their existing effect boundaries.
  Do not cache away revocation or add a new global lock to simplify composition.
- Prefer the clean simple implementation; optimize a measured or evident hot
  path when it remains maintainable. Reuse focused existing tests and a handful
  of end-to-end scenarios below; no fixture matrix for its own sake.

## HP-1 — Host and public contracts

### Initial implementation — Agent state

Implementation baseline: `746101e2f60f14146d86f641b453b1baae848713`.
The first extraction is available under the opt-in `aw-host/service` feature:

- `Service::from_store(SessionStore)` shares the original Store.
- `CallContext::from_trusted_host(&caller, current_agent_ref, current_project_ref)`
  borrows trusted host identity and scope, validates their structural agreement,
  and cannot be deserialized from a request.
- `Service::agents()` returns a borrowed facet with `list`, `get`, `edit`,
  `admission`, `access_list` and `access_set`. Methods accept a context and
  existing typed Store values; current authorization and revisions remain in Store.
- The six existing `agent_*` stdio state methods now delegate to that same facet.
  JSON decoding and explicit public projections remain in the adapter. Borrowed
  reference selectors reach the shared validator without adapter canonicalization.
- Root `durable` enables this feature. Default `aw-host` remains Store-free;
  no new runtime dependency, listener, scheduler or lifecycle owner was introduced.

This is a native state-service extraction, not delivery of the complete target
control contract. It retains existing Store CAS and optional admission-revision
semantics; operation-key receipts, budgets and owner-local observation remain open.
At that checkpoint, creation, Input send/cancel and close remained in the original
lifecycle/Input composition. The extractions below now share staged Send,
create/activation, close, direct text submission and exact Turn cancellation
through those owners.
The later control-v2 slice below adds attached Rust for describe/get/send/cancel.
These initial native extractions did not add an MCP server.

The public-consumer scenario and real stdio integration check are recorded in
[TODO](TODO.md). HP-1 and all foundation exit gates below remain open.

### Staged Inputs — original runtime composition

Baseline: `22bdf9d05df480a1c9fdc9562d5f3890ce18e9ad`.

- `Service::inputs(&runtime)` returns borrowed `Inputs<'_, R>` with the existing
  typed `list/add/edit/delete/send` operations and original request identities.
- `InputRuntime` resolves one concrete associated `InputOwner` and wakes the
  existing worker. The owner exposes its borrowed principal/site/epoch binding,
  stages a control and withdraws that exact segment. These are trusted host
  integration contracts; no wire request can provide runtime authority.
- The original Router and Actor service implement those contracts. The legacy
  `HostAgentInputs` delegates through the native facade, preserving its denied
  reference errors and the current stdio response projection.
- Send preserves Store prepare/replay → authorized owner resolution → runtime
  binding → live staging → durable publication → best-effort wake. Publication
  failure withdraws through the same retained owner; uncertain withdrawal keeps
  the original unknown receipt and refuses blind replay.
- The facet and ports use concrete generic dispatch and borrowed handles. No new
  runtime dependency, schema, registry, queue or scheduler is introduced.

Staged `inputs.send` and direct `agents.send(text)` remain distinct operations.
The direct path below admits text through the original queue and preserves drafts.
The low-level native API takes its runtime route explicitly; the planned bound
SDK uses the host's configured route. This keeps the Store service independent
of the application-specific Router while allowing native static dispatch.

### Agent creation and close — original lifecycle composition

Baseline: `8c198bebff543394724c4098c9330af506de7505`.

- `Agents::create(context, request_id, request, config, activation)` uses the
  existing creation DTO and Store. Borrowed `AgentCreateConfig` carries trusted
  execution binding/site; `AgentActivator` retains the original activation route.
  The service checks the canonical stable-user principal before publication.
- Current Agent View and the authoritative default Sandbox are resolved for each
  create call. This deliberately tightens the old cached creator: retaining it
  cannot permit fresh task-less creation after current-Agent access is revoked.
  Destination, source/history, Sandbox and initial-task checks stay in Store.
- Task-bearing creation retains the original prepared receipt. An activation
  failure leaves its published Agent intact; same-key retry can activate that
  Agent without dispatching a second initial task. A request ID does **not** make
  task-less creation idempotent. Canonical control-v2 mutation identity is pending.
- `Agents::close(context, reference, expected_rev, runtime)` uses
  `AgentCloseRuntime`, bound to the exact caller and current Agent. Current close
  awaits the original `RootAgentClose`; routed close preserves Store preflight,
  close admission and the original controller signal. An already-closed Agent
  needs no surviving routed controller; signal failure re-observes factual state.
- Root `HostAgentCreator` and `HostAgentClose` delegate to the native facet.
  Provider/worker activation, pending Input retirement, Turn cancellation,
  finite-Job quiescence and terminal settlement remain in their existing owners.
  Current close returns the settled result; routed close can return `Closing`.
- These are generic borrowed integration ports, with no boxed future, new
  manager, dependency, registry, scheduler or lifecycle receipt ledger.

Verification extends the existing two real lifecycle scenarios. It covers
post-publication activation failure and replay, authorized cross-Project creation,
native/legacy interoperability, parent-access revocation, routed child close and
current-Agent close cancelling a running Turn. Finite-Job close composition remains
in its original implementation; this slice does not separately qualify cancellation
of an actively running finite Job.

### Direct submission and exact Turn cancellation — original custody

Baseline: `1d43b82fa9c7bba54600600cc46dc973ff45fed4`.

- `Agents::send(context, key, agent_ref, text, expected_rev, runtime)` admits text
  through the existing encrypted ActorQueue and host-minted message sequence.
  It preserves staged drafts and returns the original reduced `ActorQueueView`.
  Pending acceptance has no Turn identity; worker wake failure preserves acceptance.
- `Service::jobs().cancel(context, key, turn_ref, expected_rev, runtime)` accepts
  exactly one canonical Agent Turn. `AgentCancelReceipt` contains the original
  request ID, Turn ID and Control state. Applied acknowledges the control;
  terminal Turn/external-effect settlement remains a separate observation.
- `AgentExecutionOwner` extends the existing concrete Input owner capability.
  Both facets reuse `InputRuntime` routing. Prepared tokens retain their original
  Store instance and private execution intent; another Store cannot accept them.
  The original model ToolContext/grant/delegation paths retain their own checks.
- The operation namespace is authenticated stable caller + host-bound current
  Agent Session/branch + key. Method, canonical target, original text and revision
  precondition form a separate immutable fingerprint. Changed semantics conflict
  across destination Sessions and between send/cancel; a new connection cannot
  silently retarget the original intent.
- One immutable origin locator is written in existing audit storage in the same
  transaction as the original Pending queue or Prepared Control fact. It points
  to custody and has no outcome state. Queue/Control remain the only outcome
  owners; existing request namespaces are unchanged and no schema migration is added.
- Preflight validates current visibility before runtime lookup. Fresh acceptance
  rechecks Submit/Control and CAS in the original mutation transaction. Factual
  replay requires current View and resolves before live routing or writer gates.
  Lookup errors remain errors; missing custody cannot authorize replacement work.
- Original owner state locks cover fresh submission and exact cancellation.
  Binding/uncertainty checks precede new effects. Cancellation compares the
  requested Turn with both retained Input and actual controller claim under that
  lock; only a freshly Prepared Control is delivered. Model and close adapters
  now use this same exact-target helper.
- Concurrent prepared calls recover original custody. Prepared, Unknown and
  Inspected controls block redelivery. Existing transitions preserve poisoning
  after uncertain Runtime delivery or failure to record its outcome.

Origin lookup uses the existing Session audit index. It scans within that Session;
there is no constant-time operation-key index. New origin records are capped at
8192 per origin Session, with the cap checked again at publication. Existing
replay remains available at capacity. No key eviction or automatic receipt
compaction is introduced. Queue/Control keep their existing independent limits.

The native create/send/inspect/cancel path is available. The following transport
slice adds shared bounded contracts and attached Rust for four operations;
owner-local observation, remaining contract families, MCP and live harness
composition/activation still need implementation. HP-1 remains open.

### Shared control contracts and attached stdio — one original owner

Baseline: `d3bad0f1b3b3a2fcca03b30e64f52f3f43842767`.

- `aw-control` owns the unchanged ExecutionRef parser and optional `wire` DTOs.
  `aw-tools` preserves its existing parser import through a re-export. Pure
  identities acquire no serde/runtime/Store dependency.
- Four typed calls establish strict v2 framing: describe/get/direct send/exact-Turn
  cancel. Checked references and decimal u64 values are shared by host and client.
  Request IDs correlate transport replies; explicit operation keys retain the
  original caller + origin Session/branch namespace across connections.
- `aw_host::Control<R>` retains trusted caller/origin and the actual existing
  runtime route. It projects native results and redacted errors; it never owns
  queue, execution, cancellation or replay state.
- The production durable stdio Host binds that port to its original Router.
  The existing reader/ordered output lane supports live control with no listener
  or worker added. Its v1 hello advertises the actual capability; raw v2 frames
  share the original connection ID budget. Stateless/JSONL hosts expose no port.
- `aw_client::StdioClient` consumes trusted supplied pipes, negotiates describe,
  pins the origin and exposes typed operations. It permits one in-flight call
  and drops both pipes on interruption, timeout or invalid replies. It does not
  restart work, mint retry keys or auto-reconnect.
- The existing Unix IPC v1/web runner is a separate compatibility route and is
  not migrated here. The root queue still uses its original driving policy;
  child workers retain their existing wake route. A response describes original
  acceptance/control custody, never an invented completion state.

See [API_AND_PROTOCOLS](API_AND_PROTOCOLS.md#implemented-shared-control-and-attached-stdio-subset)
for exact schema and API details. The lookup slice below adds factual recovery
by key; generic operation receipts/references, create over v2, MCP and
composition/activation remain part of the open foundation gate.

### Original-operation lookup — read-only recovery

Baseline: `d161f14b2cf9d719c88d25999e6ab90c35e5cb3a`.

- Native `Service::operations().get(context, key)` borrows the Store; attached
  `StdioClient::operation(&key)` maps to the shared `operations.get` contract.
- Original caller + bound origin Session/branch + key selects existing custody.
  Current origin and target View are checked in the same read transaction.
  No live route, execution owner or retained runtime is required.
- Existing Queue/Control receipts are returned with their canonical target.
  Prepared/Unknown/Inspected controls are observable without redelivery;
  mutation replay preserves its independent unresolved-state refusal.
- Missing means no locator at that snapshot, never proof of no effects.
  Missing/malformed/duplicate custody behind a retained locator stays an error.
  The wire result requires an explicit operation/null and echoes its lookup key.
- Identity, locator and factual receipt helpers are reused with send/cancel.
  There is no schema migration, second ledger, inferred completion state or
  automatic polling. Existing bounded Session audit scans remain the lookup path.

The existing real reply-loss and exact-cancellation scenarios also exercise
observation with the live Router route removed and unresolved controls retained.
The exact Turn/result slice below adds original journal observation. Read/watch
cursors and generic operation references remain open.

### Exact Turn/result observation — original journal facts

Baseline: `7c0db3c78385a449d9dd33d9775f2bf6a887eedd`.

- Native `Service::jobs().get(context, canonical_turn_ref)` borrows the original
  Store. Shared `jobs.get` and attached `StdioClient::job(&turn_ref)` use that
  same observation without a live runtime route or operation key.
- One read transaction checks current origin and target View plus the original
  context disclosure gates. It selects the exact local run, never a latest run,
  inherited history entry or inferred result from a Queue/Control receipt.
- Original run status, attachment and recorded unknown provider dispatch remain
  independent. A completed result can survive an attachment conflict; cancelled
  or attached does not imply that provider effects are known.
- A retained final result exposes its public answer and original reconciliation
  flag. The answer is at most 64 KiB of UTF-8, with explicit truncation. SQL
  extracts the bounded fields without deserializing the private Turn context,
  prompt, provider error or tool receipts into the public observation.
- An explicit null observation means no exact run at this authorized read
  snapshot. A null result means no retained final result. Neither establishes
  that an earlier request had no effect or permits automatic resubmission.
- The read uses existing run/attempt uniqueness, nodes and source authorization;
  it adds no schema, dependency, executor, recovery ledger, watcher or polling.

Existing real provider cancellation, paid-result attachment-conflict and source
revocation scenarios cover native and attached projections. Full event/watch
cursors, finite-Job observation, create control contracts, MCP and live
composition/activation remain open. The next slice adds shared Agent state calls.

### Shared Agent state — explicit CAS and current authority

Baseline: `aa5c4f8ec6d0de086a86186d3198da9ac133ef66` (signed exact
Turn-observation checkpoint).

- Shared `agents.list/edit/admission/access.list/access.set` and attached Rust
  complete the six-operation native Agent state facet alongside `agents.get`.
- State writes require expected revision and deliberately forbid operation keys.
  They return current post-commit views, not fabricated keyed receipts. A lost
  response requires current-state inspection and explicit intent for another CAS.
- Host-bound native reads now check origin View and target authority in one
  snapshot; writes check origin and target inside the same original transaction.
  Legacy Store APIs reuse extracted title/ACL helpers and preserve their rules.
- Bounded Agent pages and ACL views use checked Project/Agent/principal refs,
  original visibility, required-null continuations/revocations and decimal
  revisions. Internal authority generations and backing IDs remain private.
- Original admission checks control reopening; holding future admission preserves
  already-active work. Revoking the caller can commit before its result read fails.
- The current dispatcher and SDK remain the transport boundary. No ledger,
  runtime, listener, schema or dependency is added.

### Canonical Agent creation — original publication and activation

Baseline: `38172bcd0be10b471041723331b77c30d2760cbc`.

- Native `Agents::create_keyed` and shared `agents.create` use the same original
  constructor and trusted activator. Attached Rust consumes the shared DTOs.
- Caller/origin/key identity spans create/send/cancel. Task preparation records
  its locator before external custody; task-less publication commits its locator
  with the original `agent.created` fact. No schema or outcome ledger is added.
- Current stable caller and origin View are checked in original preparation and
  publication transactions. Published replay and lookup also require target View;
  original history-source, destination and Sandbox guards remain authoritative.
- Native receipts are a method enum. Creation has an optional published target,
  allowing Prepared/Rejected/Unknown observation without a fabricated Agent.
  Missing task custody never falls back to task-less publication lookup.
- Applied means durable publication. A subsequent activation failure is still
  observable; explicit same-key retry reuses that Agent and the original worker.
- `Control::with_creator` checks the trusted caller/origin binding and advertises
  creation only when present. The production adapter shares the original
  provider-selection factory with legacy creation and resolves it per call.
- Concrete native creation remains generic over `AgentActivator`; dynamic
  dispatch is confined to the optional host capability boundary. Existing identity,
  capacity, constructor, receipt, reference and permission helpers are reused.

The minimal MCP adapter below consumes this shared boundary. Read/watch cursors,
remaining public families and live composition/activation still belong to HP-1–3.

### Minimal MCP — one adapter over the original Control

Baseline: signed `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69`.

- `aw-control/schema` derives input schemas from the existing typed wire DTOs.
  Pure identities and wire-only users retain their current dependency cuts.
  Checked decoding remains authoritative for byte, numeric and cross-field rules.
- Optional `aw-mcp/server` exposes `ControlServer::new`, generic async `serve`
  and `serve_stdio`. The official pinned MCP SDK owns protocol lifecycle and
  framing; the adapter owns only bounded transport and method projection.
- Twelve fixed tool names map to existing methods. The trusted creator binding
  controls creation discovery. Every invocation re-enters the original Control,
  so catalog visibility cannot grant authority or bypass current access checks.
- Caller-supplied keys retain original create/send/cancel custody. Transport IDs
  correlate responses only; operation lookup keeps its key in the typed params.
  Complete structured facts and original effect states survive MCP projection.
- The explicit durable CLI subcommand reuses configured provider/target selection
  and the existing Host. It starts no second Agent, scheduler or outcome ledger.
  Native dispatch concurrency and outstanding transport requests are bounded.
- A real client exercises discovery, keyed creation, recovery and original child
  task execution under both supported protocol versions. Catalog validation uses
  the existing AW MCP client's schema admission, not a second validator.

At this MCP checkpoint, root Queue submission could remain Pending without a
wake driver. The following slice closes that CLI execution gap.

### Original root Agent driver — shared Queue execution and bounded shutdown

Baseline: signed `403e477cc432d29ba18506658165f8dfc7bbfcb5`.

- `HostAgentClose::start_driver(Agent, ProviderSelection)` moves the existing
  journaled Agent into `BoundAgentDriver`. Its original Actor owner, Runtime,
  provider selection, registry and Store remain authoritative.
- Host-created Agents reuse the same worker body and retain their initial-task
  wake. Root startup installs a wake capability without starting retained work.
  Fresh send or explicit native Router wake drives the Queue; same-key replay
  and operation lookup remain observations and never signal execution.
- A capacity-one channel coalesces wake hints. One hint drains eligible Pending
  inputs through original claim/ACK and Turn settlement. The original Service
  serializes enqueue with claim/ACK, retaining poisoned-state and writer checks.
- Shutdown acknowledgement and Queue claim share a short admission guard.
  `shutdown(self)` stops new claims, finishes the admitted Turn, conditionally
  withdraws the exact owner and joins. Pending inputs and durable Agent state
  survive. Drop only requests stop; it neither blocks nor cancels a Turn.
- CLI serving reuses its existing Tokio runtime and keeps it polling while a
  blocking task joins the driver. Attached MCP/extension transports remain live
  until the current Turn settles. Explicit Agent close keeps its separate
  original cancellation and durable lifecycle path.
- Router attachment accepts only the exact already-registered owner with no
  driver. Withdrawal cannot remove a replacement owner. No new Store schema,
  operation ledger, grant, provider or domain executor is introduced.

The generic MCP adapter leaves driver lifetime to its embedding host. CLI shutdown
joins its root driver; host-created children retain their existing detached worker
ownership. Unified child supervision, read/watch cursors, remaining contract
families and live composition/activation remain foundation work.

### Repeatable observations — original Store snapshots and bounded waits

Baseline: signed `b26a96c99b0c958c01e6a4228fe7f97d6ed44a42`.

- `Service::observations()` borrows the original Store. Canonical Agent roots
  and exact Turns reuse their existing projection and authorization owners.
- Immutable equality cursors bind Store identity/restore generation, trusted
  caller/origin, target, access generations and context source disclosure. They
  retain no server-side progress. Current authorization precedes comparison.
- `read` establishes a baseline or returns the current difference;
  `watch` waits up to 30 seconds and performs a final durable read. Results
  distinguish snapshot, unchanged and stale scope. Intermediate states can
  coalesce; no ordered stream or Event subscription is synthesized.
- The existing Store wake channel is an accelerator only. Registration precedes
  the first read, and no transaction survives an await. A dropped wait changes
  no execution, queue, cursor position or durable subscription.
- Shared request/result types, schemas and target/cursor correlation serve native
  Control, attached Rust and MCP. Native async dispatch is additive; synchronous
  reads and mutations keep their existing path.
- MCP bounds concurrent waits separately, leaving room for control requests.
  Ordered stdio uses a lazily reused reader runtime for waits; cancellation on a
  separate connection remains available. SDK deadlines include the requested wait.
- The existing Event reader retains its consuming cursor semantics. It is not
  relabeled as this repeatable observation contract. Finite Jobs, Event pages,
  broad selectors and the other public families remain foundation work.

### Shared Agent close — original lifecycle and transport lifetime

Baseline: signed `36aba2cdcea41f7e456bb5dc930de7133871e67b`.

- `agents.close` / `StdioClient::agents_close` / `aw_agents_close` share one
  closed request and AgentView result. Required positive revision; no operation
  key. Success reports Closing or Closed for the requested Agent.
- `Control::with_closer` binds the existing generic `AgentCloseRuntime`.
  Caller/origin must match; discovery advertises only actual host support.
  The CLI supplies its existing root/routed lifecycle capability.
- Store scoped preflight/admission reuse original target Control/CAS and add
  current origin View. Final disclosure rechecks origin and target. No new
  lifecycle state, schema, cancellation owner or outcome ledger.
- Current close composes original Turn/finite-work settlement and pending Input
  retirement. Routed close can return Closing. Existing observation hints
  signal both durable admission and terminal settlement.
- MCP retains an entered close future and its ordinary dispatch permit through
  request cancellation/disconnect; normal shutdown drains it. Ordered headless
  stdio reuses its existing reader runtime. Direct async embeddings own the
  lifetime of entered mutation futures.
- The next shared Input family needs canonical caller/origin/key locators over
  original receipts, admission fences and bounded public plan/payload views.
  Native full plans can exceed transport budgets; direct serialization is not
  an adequate public contract.

### Shared staged Inputs — bounded views and original mutation custody

Baseline: signed `c60ab272b14cdb7d753d5cd39804c7cdb08306f4`.

- Six shared methods and attached SDK/MCP adapters cover list/read/add/edit/
  delete/send. The native facade retains full legacy snapshots and adds compact
  `plan/read` plus keyed mutations.
- Metadata lists contain at most 256 ordered IDs/intents and never decrypt
  bodies. Exact-revision UTF-8 text reads return at most 16 KiB; the original
  payload remains bounded at 64 KiB and verified against its digest.
- All writes require an Input-plan revision and shared caller/origin/key
  identity. The common host-operation locator commits alongside the original
  mutation receipt. Operation lookup projects original custody, not current
  plan contents.
- Compact immutable receipts preserve Applied replay after later edits or
  payload removal. Prepared/Unknown/Rejected remain inspectable and cannot
  silently redeliver controls. Send replay bypasses live lookup/wake.
- Native and shared Send use one generic publication/withdrawal path. Prepared
  handoffs pin Store/current caller; origin, target, plan and runtime/writer
  authority are rechecked at original acceptance.
- Original mutation engines select legacy snapshots or compact receipts through
  a private generic projection. Shared native wrappers validate bounds before
  fingerprint allocation and reuse the computed fingerprint.
- This completes the staged Input adapter family. Remaining public families,
  normalized composition, component bindings and next-admission activation still
  belong to the HP-1–3 foundation exit.

### Entry and exit

Entry: owner map and source baseline revalidated; extraction paths claimed.
Exit: the complete currently planned public contract set is expressed through shared
typed requests/results, bounded schemas and documented owner mapping. An independent
Rust host and attached client can create/inspect/send/cancel through the same
original owners. Other planned families have usable contract types and explicit
capability behavior; their future algorithms need not exist yet. The shipped host
delegates the implemented slice to Service without a second compatibility path.

### HP-1A — Complete shared contract set

1. Add `aw_host::service::Service` around owned/shared handles to existing
   authorities. Retain the exact `JobRuntime` returned by
   `LocalHost::configure_with_runtime`; do not rediscover or construct another.
2. Establish every already-planned public family from API_AND_PROTOCOLS.md:
   discovery, Agents, Inputs, Jobs, harnesses, extensions, observation, Events,
   context, qualified environments, experiments, operation lookup and optional
   inference. Keep their native/wire representations, mutation identity, authority
   owner and compatibility behavior consistent. Implement the baseline owners
   first; later engines need no empty manager, background service or success stub.
3. Introduce `CallContext` for authenticated invocation. Its constructor belongs
   to the trusted embedding/transport adapter; it is not deserializable.
   Caller, Project scope, executor authority and idempotency namespace come from
   the host. Wire parameters cannot mint them.
4. Preserve existing `aw_policy::OperationContext` as its policy query descriptor.
   It is not the authenticated `CallContext`; do not change its public meaning.
5. Define typed requests/results, `CapabilitySet`, `ExecutionRef` and
   `OperationReceipt<T>` using [API_AND_PROTOCOLS](API_AND_PROTOCOLS.md).
   Include owner-local observation, cancellation, deadlines/causal-budget context,
   bounded pagination, receipt projection and refusal/conflict/unavailable/unknown
   semantics now. Later components reuse these contracts instead of adding another
   envelope, error model, retry namespace or execution owner.
6. Share pure contract types only when two real consumers require them.
   The shared `aw-control` crate now keeps `aw-client`
   independent of `aw-host` and the Agent/Store implementation. It contains
   data/validation/schema types, never authentication, executor or storage code.

Dependency direction: clients/transport adapters → contracts; aw-host → contracts
and original implementation crates; original core/kernel never → Service.
No HTTP/MCP/SQLite/TS dependencies enter the portable kernel. Keep the lower
`AgentBuilder` API usable without the full host Service. Re-export the embedding
Service and shared request types from `aw_host`; re-export the same pure request
types with Client from `aw_client`. SDK examples do not depend on the CLI root
library, and these conveniences do not enable unrelated product features.

### HP-1B — One end-to-end Agent path

- Extract exact current-Project Agent lookup/create from existing lifecycle
  composition, preserving canonical Agent identity and existing immutable
  Agent→Sandbox binding. Trusted execution configuration is supplied separately
  from caller fields.
- Submit text through the existing Input owner; acceptance means accepted/queued,
  not successful inference. Return the original Input/execution references.
- Observe through current authorized projections; cancellation reaches the
  original active Turn token/control owner. Closing composes existing finite-Job
  quiescence and Store lifecycle settlement; it is not synonymous with cancel.
- Keep blocking database sections bounded. Do not hold Store transactions,
  publication guards or per-Agent admission locks across network/model awaits.
- Use provider selections authorized for the caller. Do not expose trusted
  `Agent::set_model` as a remote grant mutation: its local convenience semantics
  can extend a default account's allowed-model set.

### HP-1C — Cut over adapters and lifecycle composition

| Surface | Required adapter behavior |
|---|---|
| Embedded Rust | Explicit Service construction; no listener, model call or resource scan merely on import |
| Existing local owner IPC | Preserve peer/instance checks; map typed requests to Service |
| Existing aw.rpc stdio | Translate legacy method names/JSON at the edge; preserve existing wire compatibility |
| CLI/full host | Call Service for extracted behavior; keep unrelated domains unchanged until their slice |
| Minimal/stateless | Expose supported operations; never initialize durable services to imitate parity |

A wire request ID correlates a connection response. An explicit semantic
`operation_key` identifies a mutation in a host-bound caller/scope namespace.
The same key and canonical input finds the original receipt; different input
conflicts. A disconnect never causes an automatic new effectful request.
Read-only status lookup uses the original owner; no global retry ledger.

### HP-1D — Establish adapters and protocol contracts early

- Put shared native/wire DTOs and semantic validation in the actual common module
  or dependency-light crate. Compile these contracts for the declared optional
  families without loading their runtime implementations.
- Establish the control-v2 envelope, method/result mapping, bounded limits,
  operation-key semantics, capability discovery and version/legacy adapters.
  The baseline attached path is real here; harness methods become executable
  as HP-2/3 provide their owners.
- Establish MCP tool/resource/observation mappings and selected-version rules
  against the same values. HP-3 delivers the minimal live adapter; HP-4 expands
  profiles, client ergonomics and optional transports/Tasks.
- Establish Process Extension ABI-3 request/result, scoped invocation, deadline,
  cancellation, poison and compatibility contracts. Existing ABI-2 behavior is
  retained; expanded dynamic execution and its author SDK remain HP-6.
- Define how optional evaluator, promotion-policy and inference capability
  requests reuse the same caller, budget, receipt and observation semantics.
  HP-7–9 implement these domain behaviors; they do not design their host identity
  or transport model for the first time.
- Keep a single source of canonical names/schemas. Reuse normal type/schema
  generation where helpful, with ordinary explicit method matching; no new
  protocol-description language or code-generation framework.

### HP-1 verification

- One embedded/attached parity scenario: create/send/observe/cancel/close refer
  to the same Agent, original receipts and retained JobRuntime; legacy adapters
  preserve their wire behavior.
- One lost-reply/admission-race scenario: lookup preserves the original outcome,
  changed-input key reuse conflicts, and current access revocation prevents a
  new effect. Reuse the existing Input/authority test seams.
- Run relevant existing lifecycle tests and changed-package checks. Inspect
  feature dependencies for accidental Store/network/UI inclusion.
- DTO round trips may support these tests; they do not replace owner behavior.

## HP-2 — Composition and component contracts

### Implemented normalized definitions and frozen native preparation

Baseline: signed `e046cf42890fdf5196d2818831d22541d321880d`.

- Pure `aw-control/wire` values define exact component refs, four checked root
  slots, ordered instructions, typed settings, original Budget ceilings and a
  bounded complete dependency graph. Schema-1 normalization preserves sequence
  semantics and rejects ambiguous pins, undeclared edges, cycles and oversized
  encodings. `NormalizedHarness` is immutable; semantic diff is read-only.
- New `aw-host/harness` is independent of Store/service. A trusted
  `FrozenComponents<T>` retains the application's concrete original-owner
  handles. It shares graph validation, hashes canonical metadata once and
  resolves only exact installed descriptors without invoking anything.
- `HarnessResolution<T>` retains metadata even when exact code is missing.
  Ready results additionally retain `PreparedHarness<T>`. Equal reference
  metadata with a different dependency manifest is refused; missing code never
  selects another revision. The bundle needs no serde/Clone/Any contract.
- Existing invocation authorization and retirement remain authoritative. The
  original View registry consumer exercises native/default/custom metadata,
  no-execution preparation, wrong-registry rejection and retained implementation
  custody. This does not establish first Turn admission or historical provenance.
- The only added dependency is the existing portable kernel behind control's
  `wire` feature, to reuse `Budget::valid`. Default control remains dependency
  free; default host and the new harness feature remain Store-free.
- This normalized composition slice is committed as signed `d08cdb3`. Subsequent
  slices below add durable metadata, binding CAS and atomic root publication.
  Full HP-1 and HP-2 exit conditions remain unchecked.

### Implemented preparation from coherent native snapshots

- `FrozenComponents::from_snapshot` validates the existing complete graph, then
  supplies one `SnapshotResolver` over an owned `ExtensionRegistrySnapshot`.
  Typed Event, EventHandler, Hook, Context, View and State methods check declared
  references, exact registration membership, owner/ID and component contract. Every
  declared binding in those six roles must resolve; caught resolution failures also
  reject construction.
- Checked Event, EventHandler and View bindings require a registered implementation
  revision as well as the schema. See [SDK](../../docs/SDK.md#pin-a-native-event-handler-or-view).
  Hooks, Contexts, Strategies, States and drivers also match registered revisions.
  State requires the expected owner contract independently of the interface version.
  Component dependencies remain trusted-host assertions. Root/leaf publication counters
  are not portable code identities, and arbitrary concrete `T` is not introspected.
  Other families retain the original `FrozenComponents::new` attestation boundary.
- The existing `Frozen<T>` retains the snapshot beside the concrete bundle;
  `PreparedHarness<T>` and original Agent installation inherit that same custody.
  No new registry, runtime owner, serialization or per-invocation lookup is added.
  Later publication cannot retarget a preparation, and retained snapshots keep
  the original conservative View withdrawal fence.
- The public composition scenario exercises actual typed native values; the
  existing journaled Agent scenario carries snapshot custody through adoption,
  activation, rollback and exact restoration. This does not make optional Views
  part of the fixed Agent loop or implement executable component replacement.

### Implemented checked native State declarations (`f1ad21c`)

- `StateContract` declares logical owner/namespace/key, allocation/sharing scope,
  stored-value schema and semantic contract. `StateDescriptor::contract_version`
  separately describes the native binding interface. Scope and exact contract
  equality do not establish instance isolation or safe concurrent writers.
- `NativeStateKey<T>` identifies an original application owner handle, preserving
  the future DL-200 `StateKey<Value>` / `StateSnapshot<Value>` contract. State joins
  the existing atomic ExtensionRegistry root, typed snapshots and native custody.
  `NativeDefinition::from_arc` retains the caller's exact Arc and preexisting Weak
  custody; registration and lookup invoke no owner methods or value operations.
- SnapshotResolver requires every declared State, exact registration/type/revision
  and the host's expected contract. Caught errors poison the whole preparation.
  The frozen bundle retains the original owner alongside original snapshot custody.
- Mixed atomic publication, rejected-stage/foreign identities, old snapshots,
  semantic mismatch despite equal schema, exact Arc retention and conservative
  withdrawal are qualified in two public/core scenarios. Existing Hook/extension
  registry and native activation/recovery scenarios also remain green.
- Existing non-Hook references and complete dependencies stay exact across Hook
  replacement. No live State replacement, new wire/schema, Store, authority or
  retirement owner is introduced. Logical users, nested aliases and checkpoints
  retain their original owners; registered-handle withdrawal cannot certify them.
- A concrete scoped value owner, expected-sequence CAS, current authorization,
  recovery/migration and admitted old/new writer compatibility remain open. Do not
  infer these from native declarations or reuse presentation settings as that owner.

### Implemented durable private candidates

- Schema 63 adds immutable owner/Project/origin-scoped metadata using the original
  leased migration path. Canonical definitions use at most two encrypted 64 KiB
  blobs in existing vault custody. Reads verify lengths, canonical bytes and the
  shared digest, and never create replacement key material.
- `Service::harnesses()` and the four shared prepare/get/fork/diff methods provide
  the same native, attached Rust and MCP authoring path. Prepare alone mutates;
  fork returns a local value. Persistent hosts advertise these capabilities;
  in-memory hosts omit them.
- Candidate publication and its compact receipt use the original operation key,
  immutable audit and common locator transaction. Same-key recovery needs no live
  runtime or decrypted payload. Identical content deduplicates only within the
  stable owner's original Agent scope. No additional outcome ledger is created.
- Every access checks creator privacy, verified Project, current membership and
  principal state, plus View on the bound and original Agents. Fresh writes also
  require Contribute and the original workspace writer. Current revocation wins.
- Reopen restores inert metadata. Stored definitions do not imply installed code,
  resolved native handles, first Turn provenance or a selected Agent binding.
  The existing `FrozenComponents<T>` keeps its concrete generic handle custody.
- SHA-256 moves to the shared normalizer; Store depends on the same wire model
  instead of duplicating definitions or diff semantics. Default control remains
  dependency-free; default host and host+harness remain Store-free.

### Implemented initial native adoption and admission

- Signed `bc7a28a` records initial adoption. Schema 64 added initial Agent
  binding and immutable exact associations with original admitted runs;
  historical absence was not backfilled.
- Native `Harnesses::bind_native` compares exact prepared/durable metadata and
  the Agent/caller/journal scope. A borrowed validated installation keeps the
  original Agent exclusive while Store publishes, then applies instructions and
  loop/output ceilings together. Settings and root replacement remain unsupported.
- Native handles remain retained; provider selection and tool/hook registration
  stay frozen. Current grants and revocation retain their original owners.
  Hosted child/depth caps use the original Envelope; direct execution has an
  explicit restricted profile.
- The original journal checks exact binding before Prompt projection and again
  in the original admission transaction. Retry retains its original harness;
  missing native preparation refuses before execution, including after reopen.
  The unchanged TurnStart keeps legacy/JSONL framing; unsupported journals refuse
  the new exact-admission port.
- Initial selection requires idle original owners and no prior Agent Turn.
  Exact current-binding restoration is idempotent; compatible keyed replacement
  is recorded under HP-3 below. Native, SDK and MCP binding reads expose exact
  selection or explicit absence without claiming readiness.
- Shared compatible activation and atomic root publication are recorded under
  HP-3. Broader controller integration and typed component replacement remain
  foundation work.

### Implemented pipeline and retry constraints

- Schema 65 preserves exact associations and distinguishes new explicitly
  unbound runs from older runs without a capture. Historical absence remains
  absent; neither state borrows a newer Agent default.
- An original pipeline admission with a known target captures its harness in
  the same transaction. A new untargeted pipeline captures at its first exact
  Agent target. Later steps retain that target and selection. Legacy pipelines
  remain legacy; request replay never recaptures a default.
- Original Agent-step target and native-run associations are written once.
  Dispatch binds only the original run/attempt IDs; the Store resolves current
  owner authority, target, input and selection. Final admission associates the
  native run transactionally, and settlement checks that original association.
- Retry uses the first original run's constraint, including across a fork at
  the original head. Preflight checks original input/destination and persisted
  retry permission before Prompt hooks; final admission repeats the checks.
  Missing exact native custody refuses rather than resolving a different default.
- Scoped transient bindings clear on every return/drop and identify the actual
  binding instance, so dropping an old guard cannot clear a later binding.
  Active original-run validation retains its admitted selection while candidate
  access and revocation stay current. No runtime, controller or effect owner is
  replaced. Routing/planner source integration is recorded below; compatible
  native activation is recorded under HP-3.

### Implemented routing and paid-decision source authority

- Schema 66 associates source harness constraints with original routing
  operations. Historical absence stays absent. No provider/route receipt or
  execution owner is replaced.
- Full-input SessionHandle route admission resolves an active original run,
  pending pipeline receipt, or current default in that order. Same-context
  retries reuse their original route. The working journal requires route and
  workflow constraints to agree and verifies canonical input evidence before
  Prompt and final admission.
- Classifiers and planners retain their own fixed tool-free protocols. Their
  source harness establishes provenance and current candidate access, without
  claiming they execute its instructions or limits. Planner source identity
  comes directly from its existing parent Session/branch/Turn tuple.
- Child routing checks its original reserved allocation and active parent before
  hooks, budget reservation, provider invocation and consumption. Current
  revocation stops further disclosure/spend; factual settlement still retains
  known usage. Independently running child model lifetimes are unchanged.
- Child journals forward the original harness gates. A child has its own native
  composition; it never inherits a parent execution pin by relabelling.
- Frozen routing resolves the actual retained provider selection without
  registration or fallback. Distinct native targets remain unavailable under
  initial fixed composition. Child routing preserves an account already used
  by its parent instead of replacing its registration.
- Scoped route guards reuse the existing operation-binding primitive, including
  cancellation-safe capture before the blocking admission worker. Shared driver
  activation and atomic native publication are recorded under HP-3; executable
  component replacement remains open.

### Entry and exit

Entry: HP-1 operation context/identity contract and reusable owner access exist.
Exit: typed composition and extension boundaries cover the already-planned
component families, including their configuration, state, effect and lifetime
contracts. One default harness and an independently authored variant can be
prepared, inspected and durably selected for new work; exact composition is
recoverable without copying existing pipeline/routing definitions. Later phases
supply implementations behind these boundaries rather than inventing their
host integration, identity or state model.
HP-2 may create new Agents with an exact revision against a static, already
installed registration set frozen for that instance's lifetime. Online changes
to that set and switching a running Agent remain HP-3 until atomic composition,
admission and implementation-lifetime gates pass.

### HP-2A — Typed composition and references

```rust
// Implemented authoring shape; ComponentRef roles validate the four root slots.
struct HarnessDefinition {
    definition_schema: u32,
    name: String,
    instructions: Vec<String>,
    context: ComponentRef,
    strategy: ComponentRef,
    route: ComponentRef,
    toolset: ComponentRef,
    limits: HarnessLimits,
    settings: BTreeMap<String, HarnessSetting>,
    components: Vec<ComponentBinding>,
    hooks: Option<Vec<ComponentRef>>, // absent in schema 1; explicit ordered array in schema 2
}
// Durable revision refs, initial binding and keyed expected-binding CAS are implemented.
struct HarnessRevisionRef(RevisionId); // opaque outside its issuing owner
// Digest and provenance belong to authorized revision metadata, not wire ref shape.
struct HarnessBinding {
    agent: AgentRef,
    desired_revision: HarnessRevisionRef,
    binding_revision: BindingRevision,
}
```

- Distinguish logical definition identity/name from immutable revision identity.
  Normalize bounded typed fields and explicit composition order before hashing.
- Reject unknown required contracts, duplicate slots, cycles, missing references,
  ambiguous replacement and incompatible source/effect assumptions.
- Exact component references include their owner namespace, registration/revision
  identity and schema/implementation contract. A root publication generation
  provides snapshot coherence; it is not every component's version.
- Reuse pipeline/routing immutable records through references. Initial strategy
  variants are default loop, existing workflow, registered controller/action.
  Inner round-policy replacement is a later narrow port, not a generic callback
  that acquires `&mut Agent`.
- ContextProgram initially selects registered projections/compaction and owned
  instruction contributions. Prompt hooks remain bounded system-prefix edits;
  they cannot reorder or replace accepted messages.
- Installation, binding and grants remain separate. Importing a shared definition
  cannot install executable code, choose credentials, widen tool grants or alter
  an environment merely because its metadata asks for those capabilities.
- Persist owner/provenance and necessary disclosure references. A definition that
  embeds private instructions needs the same scoped read/export discipline as
  other protected content; a digest is not permission to retrieve it.

### HP-2B — Prepare, explain and realize

`harnesses.prepare` validates bounded data against one coherent registry snapshot
(or the frozen installed set before HP-3) and records the immutable candidate
using its semantic operation key. It is a
metadata mutation; executable realization remains a separate operation.
Resolve names to exact refs; report composition, effect requirements, inherited
constraints, unsupported capabilities and selected implementations.

Separate two operations:

1. **Metadata preparation:** no executable discovery, external process launch,
   network probing, paid inference or source mutation.
2. **Explicit realization when needed:** existing Process/source/operation owner
   performs admitted effects and records its own receipt; the preparation links
   that evidence. A failed realization leaves the active binding unchanged.

The native receipt contains `Preparation`: its `PreparationSummary` and an
optional `PreparedHarness` retaining the resolved immutable closure and handles.
A valid-but-unavailable candidate still has its factual summary. Wire projection
returns that same receipt identity with `PreparationSummary`, including any
optional `PreparationRef`; pointers, native trait objects and authority do not
serialize. There is one prepare operation, not a mandatory second lifecycle.
Preparation scope, expiration and caller access are checked when subsequently
used. PreparationRef is only an optional acceleration hint. Expiry permits
effect-free resolution of the same exact immutable revision from installed
components; missing code or necessary startup returns unavailable. Neither expiry
nor a prior successful preparation permits fallback or bypasses admission checks.

### HP-2C — Minimal Store representation

Conceptual records, to refine against current Store transactions before coding:

| Record | Required content/relationship |
|---|---|
| Harness identity | Scoped owner, logical ID/name and lifecycle metadata |
| Harness revision | Immutable normalized composition/digest, format version, exact component refs and provenance |
| Agent harness binding | Canonical Agent FK, desired revision FK, monotonic BindingRevision |
| Execution association | Exact admitted revision on the existing Turn/run receipt or owner-local FK association |
| Preparation metadata, only if recovery needs it | Reproducible exact dependencies and linked realization receipts; never native handles |

Use unique identity/digest and foreign-key constraints where appropriate. Existing
pipeline/routing rows remain authoritative. Do not introduce a universal component
revision table, a second operation log or a second run state machine.
The execution association is written with its original admission/intent; an
eventual observer backfill cannot establish what executed.

Canonical Agent scope is the public boundary. Existing Session-oriented
pipeline/routing records are resolved through verified Agent→Session/branch
ownership; possession of a backing Session ID is not authority over every Agent.
A pipeline/controller receipt pins its exact composition for all admitted work.
Templates influence future creation; editing a template does not retarget Agents.

### HP-2D — Migration and default adoption

1. Read actual schema at implementation HEAD and design one additive migration
   under the existing exclusive owner/migration path.
2. Create/validate new records and constraints atomically; bump schema only after
   completeness checks. Do not delete owner locks or bypass restore quarantine.
3. Existing Agents without a harness binding keep their existing behavior.
   Represent that absence explicitly; do not fabricate exact historical revisions.
4. Capture a default composition from the current trusted host configuration on
   explicit adoption/new creation. Unsupported ambient configuration is reported,
   not silently converted to a misleading reproducible definition.
5. Keep historical execution receipts unchanged. Record harness identity on new
   admissions only; compatibility readers distinguish legacy unknown from exact.
6. Restart loads definitions inertly. Resolve availability and current authority
   before admitting model/tool work; no automatic package execution at Store open.
7. Older binaries obey normal schema compatibility refusal. JSONL does not gain a
   silent new record format; capability-gate unsupported durable harness control.

### HP-2E — Complete the known component boundaries

Use existing typed leaves and host ports, including R6 Action/View/EventHandler
and StateKey<T>/SettingKey<T>/EventKey<T> where applicable. Define the missing
integration shape before independent component implementation begins. These are
contract groups, not a required trait/crate/registry per row; canonical signatures
and portable representations remain in API_AND_PROTOCOLS.md.

| Component group | Foundation establishes | Later implementation can vary |
|---|---|---|
| Instructions/context | Ordered contributions, authorized input views, bounded projection/output, disclosure/provenance and separately admitted paid work | Selection, summarization recipes and context heuristics |
| Strategies/actions | Original loop/pipeline/controller references, scoped calls to original work owners, bounded stop/delegate/join and cancellation | Planning, review, repair and specialist orchestration |
| Routing/inference | Existing Provider/executor selection, exact-or-alias provenance, optional capability resolution and invocation receipt association | Selection algorithms and richer provider/ZeroGravity adapters |
| Tools/hooks/resources | Existing typed signatures, schema/implementation identity, allowed stages, effect and continuation ownership | New useful implementations within those contracts |
| Events/observation | Existing owner-local order, bounded projections/cursors, subscription versus watch and current disclosure checks | Derived views and component-specific signals |
| State/settings | Logical owner/key/scope, schema and semantic compatibility, authorized read/write/CAS and explicit migration boundary | Component state representation and algorithms |
| Views/semantic UI | Registered typed projection/action contracts, bounded data and explicit owner-authorized actions | Presentation content and interactions |
| Evaluation | Exact candidate/baseline/case/evaluator refs, authorized scorer inputs, typed measurements, coverage and immutable report relationships | Scorers, case sets and comparison algorithms |
| Promotion | Activation evidence reference, policy ownership, permitted edit/authority boundary and short commit-time fences | User policies and ordinary improvement controllers |
| Dynamic extension bridge | Selected manifest-to-leaf mapping, scoped typed ctx ports, invocation lifetime/budgets and native-only exclusions | Process SDK/runtime conveniences and additional admitted dynamic families |
| Environment/source access | Existing qualified source/checkpoint/driver handles, effect receipts, disclosure and maintenance constraints | Separately qualified providers; no foundation expansion of physical containment |

For each actual typed interface, establish its input/output meaning, lifetime,
allowed effects, current-authority boundary, cancellation and state ownership.
Keep optional requirements discoverable and versioned with their component.
Native interfaces use existing concrete types, borrowing and retained handles;
portable definitions reference exact implementations rather than serializing code.

The root composes the selected contribution families atomically. An absent optional
family contributes no running service or hook to the default path. Foundation
tests exercise one real native context/strategy variation through this composition;
they do not demand a runtime implementation of every future scorer, provider or
UI contributor. The existing native-only registration exclusions remain intact.

Persist only metadata needed for executable foundation behavior. Experiment
dispatch/report storage and other later domain migrations remain local to their
implementation phase; establishing their shared IDs/schema does not preallocate
tables or reserve migration numbers.

### HP-2 verification

- One authoring/adoption scenario covers default + independent variant,
  normalized revision identity, invalid references, no-execution preparation and exact
  first-execution association; it also denies cross-Agent backing-ID access.
- One populated migration/restart scenario preserves legacy Agents/history,
  restores exact definitions inertly, and reports unavailable dependencies
  without substituting newer code or replaying effects.
- Reuse existing disclosure checks for protected definition read/export and
  existing intent tests to verify the association precedes effects.
- Keep canonicalization/schema unit tests only where they guard real ambiguity
  or compatibility; do not generate a parallel checklist of every field.

## HP-3 — Live runtime and integrated foundation

### Implemented native activation over the installed composition

- Canonical activation request/receipt uses an explicit next-Turn boundary and
  positive expected binding; original operation lookup recovers the receipt.
- Keyed Store preparation and commit reuse the original binding, audit and
  operation locator. Current authority, lifecycle, writer and expected binding
  are checked at commit; no new activation table or revision clock.
- An exclusive native guard stages instructions/limits, then installs only a
  newly committed result. Historical and concurrent replay never reinstall.
- Exact component roots and nonselected bindings/dependencies must match.
  Explicit native preparation may replace the selected Hook suffix as described
  below; installed-only activation requires unchanged schema/order/graph. The
  actual original provider selection and native custody remain retained.
- Actual outstanding execution/workflow/retry custody blocks replacement.
  Pending unclaimed Inputs select at admission; settled historical delegation
  metadata is not a permanent blocker.
- Rollback is a normal new keyed activation. Reopen restores the exact current
  binding generation; missing preparation refuses effects. Original Turn
  associations remain immutable.
- Shared Control, attached Rust and MCP execute activation when bound to an
  optional caller/origin-matched native installer. The original driver exposes
  that capability only for its already-adopted Agent; default unadopted hosts
  omit it from discovery. Receipt recovery uses existing operations.get.
- Driver commands use the original Queue admission fence and execute before the
  next claim. Active work is rejected before waiting, so a self-MCP activation
  cannot wait on its own Turn. Response loss does not cancel entered work;
  shutdown/close reject remaining waiters without creating a new runtime owner.
- Installed activation reuses retained concrete custody without a redundant
  preparation argument. Atomic EventType/EventHandler/Hook/View publication and
  native selected-Hook replacement are covered below; other component replacement
  and overlapping older native closures remain open.

### Entry and exit

Entry: HP-2 definitions and bindings exist; required R6 leaf registry contracts
and ownership are reconciled. Scope atomic-root work with the R6 registry owner.
Exit: the common foundation is executable through embedded Rust, attached Rust
and a minimal explicitly started MCP server. R1 finishes coherently while a
committed R2 becomes the next eligible Turn's behavior; current revocation still
wins; restart retains exact intent and unavailable implementations are explicit.
The shared contracts and integration points for later components are usable from
public libraries without root-private access or changes to core ownership.

### Implemented atomic native extension publication

- `ExtensionRegistry` composes EventType, EventHandler, Hook and View leaves
  over one concrete immutable snapshot and the original
  `StagedRegistry`/`Publisher`. No descriptor-only shadow registry.
- Extension-scoped typed registration stages every contribution privately and
  CAS-publishes one complete successor. Failure or a competing publication
  exposes none of the tentative entries.
- Existing leaf APIs share that owner; standalone constructors create a private
  root. Leaf revisions remain independent of aggregate publication generation.
  Exact registration tokens reject foreign and abandoned-stage handles.
- An owned root snapshot resolves all four native families from one generation.
  Ordinary leaf readers remain registered readers over the same publication;
  independent calls may straddle a publication and are not a transaction.
- Original native invocation and Store activation/delivery/ACK remain separate.
  Views still consume an already-authorized host projection, with opt-in codecs.
- This root is additive. Hook and View withdrawal keep original owner/reader and native
  Arc/Weak quiescence guards; a shared root additionally requires sibling
  facades and coherent snapshots to release custody. SourceDriver, SandboxDriver
  and VaultProvider remain with their existing maintenance owners.

### Implemented registered native Hook revisions

Committed and signed as `484c75ccfd0423397211f28f6edbddc17f3053f8`.

- `HookRegistry` publishes definitions of the existing `Extension` hook trait.
  The original Agent still owns ordered selection, dispatch, validation, timeout,
  cancellation and continuations. Registration/lookup invokes no Hook callback.
- Stable implementation tokens are recorded with each exact native definition;
  same-ID R1/R2 coexist without an alias or in-place replacement. Private tokens
  and native types remain exact, independent of root/leaf publication revisions.
- `SnapshotResolver::hook` checks the complete declared reference against that
  registered revision. The host explicitly attaches the resolved Arc through
  `AgentBuilder::shared_extension` before adopting the same prepared custody.
  A normalized component set is not an ordered runtime chain.
- The original journaled Agent scenario executes a registered native Prompt hook
  and observes its bounded prefix in the provider request. User/history evidence,
  current provider revocation and original publication provenance stay intact.
  Publishing R2 does not retarget the installed R1, including after compatible
  activation and exact restore. That committed slice did not replace the chain.
- This supplies native context variation through the existing supported seam.
  Broader ContextProgram recipes and Strategy dispatch retain their separate
  original-owner integration work.

### Implemented ordered native Hook selection and driver resolution

The November 29 recovery's 30 focused tests remain passing. The continuation
completed the harness-only accessor gate, adapter/Store regressions, strict feature
cuts and dependency checks. Exact current validation is recorded in [TODO](TODO.md).

- Schema 1 retains its original canonical bytes/hash and absent `hooks`. Schema 2
  requires an explicit ordered array of at most 32 unique exact declared Hook
  references, including empty; null and missing selection are rejected. Its
  distinct digest domain and semantic diff cover version and order changes.
- Checked snapshot preparation resolves exact native Hooks and projects the
  portable sequence. Metadata-only Hook declarations cannot authorize execution.
  The existing core `prepare_frozen_harness_with_hooks` and
  `prepare_frozen_harness_replacement_with_hooks` guards take selected
  `Vec<Arc<dyn Extension>>` plus custody as `Arc<dyn Send + Sync>`.
- The original Agent retains a fixed host prefix and a replaceable Turn suffix,
  with at most 32 hooks in total. Routing, planning and review can capture this
  chain under their scoped admission below; other auxiliary factories remain fixed.
  Original provider/tool/native custody remains retained alongside current
  selected custody; this adds no immediate-retirement guarantee.
- Explicit native activation can change selected Hook bindings while preserving
  all nonselected bindings/dependencies and four roots. Original Store CAS,
  authority, quiescence and replay remain authoritative; settings are unsupported.
  Native preparation permits schema 1 → 2; schema 2 → 1 is refused.
- `activate_installed` keeps unchanged schema, ordered selection and graph.
  An optional `HarnessResolver` on the original adopted driver resolves changed
  selections into opaque `NativeHarnessPreparation` values constructed only from
  checked `PreparedHarness<T>`. Configured Control/attached Rust/MCP share this
  native path; wire requests still carry only existing exact references.
- Authorized candidate resolution runs outside admission. The original Store,
  driver and native installation recheck authority, CAS, lifecycle and busy state;
  replay and unchanged composition skip resolution. Self-MCP activation during an
  active Turn refuses before enqueue. Missing native resources return Unavailable
  with the existing conservative effect state.
- Old Hook chains and native preparations remain retained until the activation
  admission guard is released. Ordinary Turns allocate no retention buffers or
  clone Hook chains. This is lifetime safety, not a new retirement owner or a
  promise of immediate release. Routing, planner, reviewer and Summary admission
  are below; remaining auxiliary selection, overlapping closures and state retirement
  stay open. This checkpoint retained schema 66; Summary's indexes advance it to 67.
  HP-1–3 exit remains open.

### Implemented exact routing Hook admission

- An adopted `Agent::routing_executor()` captures the effective fixed-prefix plus
  selected chain, original/current custody, and read-only `HarnessExecutionScope`
  pairing the original `AgentExecutionBinding` with its exact harness pin. It
  requires the original binding; unbound factories and `RoutingExecutor::new`
  retain explicit fixed-host behavior. A captured executor never retargets itself.
- `RoutingJournal::authorize_with_harness` and `begin_with_harness` opt into this
  exact scope. Unsupported journals reject scoped execution. The Store checks
  canonical Agent, Session/branch, original operation constraint and current
  candidate authority before Hooks and inside paid-attempt admission. Existing
  provider/source checks remain around every awaited Hook and provider entry.
- The classifier keeps its own messages, candidate bounds, provider selection,
  output budget and settlement. Only its existing Routing Before/After Step Hook
  chain is selected; no working instructions, tools or grants are inherited.
  Auxiliary Defer still has no continuation port and remains refused.
- Original routing begin records an immutable local admission fact with the same
  attempt/lease/state transaction. `routing_harness_admission` reads that fact
  through current operation/Session/private-candidate authority: absent means
  uncaptured, explicit fixed has no harness, and managed execution returns its
  exact retained binding. Generic event pages and semantic sync omit this private
  fact. The existing source constraint is not backfilled as execution evidence.
- Delegation routing forwards the scope through its existing budget journal.
  Outstanding routing still blocks activation, and failed output release retains
  known paid metadata. This qualifies one auxiliary owner, not overlapping old/new
  closures, general auxiliary inheritance or full retirement. No migration.

### Implemented exact planner Hook admission

- An adopted `Agent::planner_executor()` captures fixed-prefix plus selected Hooks,
  original Agent scope and native custody. One private capture value is shared
  with routing; each original executor keeps its own protocol and Hook chain.
- Scoped PlannerJournal ports carry that same evidence at all existing fences
  and paid begin. Unsupported journals reject managed admission. Store validates
  canonical parent Agent and exact original active run constraint, retaining
  original actor/root/deadline/strategy/source/provider checks. A later desired
  binding cannot replace the parent Turn's captured selection.
- The original begin transaction reserves its existing model budget, starts the
  same operation and records a local `planner.started` fact with the original
  parent run and model ordinal. No second attempt, schema or execution owner.
- `planner_harness_admission` distinguishes uncaptured, explicit fixed-host and
  exact native admission. Current original-owner/Session/candidate authority and
  original run identity protect inspection after parent completion. Generic
  event pages and semantic export omit the private fact.
- Planner messages, allowed roles, provider, tool-free bounds, cancellation,
  auxiliary Defer rules and known paid settlement retain their original owners.
  Active-parent and outstanding-planner activation blockers remain unchanged.
- This extends the existing native SDK/Store path; it introduces no CLI workflow
  or shared/MCP method. Reviewer, Summary and side/title admission are below.
  Overlapping closures and continuation/state retirement remain open.
  Validation is in TODO.

### Implemented exact reviewer Hook admission (`dfa016a`)

- The adopted parent Agent's reviewer factory reuses the exact native capture
  value and ordered fixed-prefix plus selected chain. Scoped ReviewJournal ports
  reach all original fences and paid begin; unsupported journals fail closed.
- Original parent Agent/run identity is checked alongside existing guardian
  policy, objective, joined team/planner evidence, root/deadline and provider
  authority. Neither a reviewed child nor latest desired selection substitutes.
- Original paid begin adds a private local `review.started` fact with retained
  parent run and model ordinal. `review_harness_admission` checks original owner,
  current Session/candidate access and exact historical coordinates; no generic
  event/sync disclosure, policy/evidence copy, migration or new execution ledger.
- Parent completion alone cannot release outstanding native review custody.
  Original adoption/activation queries now include review operations in
  `admitted`, `started` and `unknown`. Settled verdict/human states do not alone
  block activation; existing parent/root/workflow blockers still apply.
- Guardian messages, provider, tool-free bounds, cancellation/Defer, factual paid
  settlement, explicit human decisions and release receipts are unchanged. This
  is native SDK/Store review, not the separate PolicyGuardianJournal path.
- Summary/ContextFlow and side/title Step admission are below. General overlap,
  continuation/state retirement and full HP-1–3/V1–V7 remain open. Validation and limits are recorded in TODO.

### Implemented exact Summary Hook admission (`dfa016a`)

- The adopted Agent's Summary factory reuses native scope/custody capture and the
  fixed-prefix plus selected Hook chain. Unsupported journals fail closed.
- Scope is the immutable plan's target canonical Agent/Session/branch, not an
  evidence source or invented parent run. Execution checks current target
  selection; private history authorizes the retained selection. Existing
  source/account/release/disclosure checks remain authoritative.
- Managed execution commits original ContextFlow intent before its first Hook.
  Begin and finish are not raced with cancellation; bounded initial/Before gates
  still cancel or time out. Post-intent refusal settles empty output through the
  original journal without fabricated provider metadata. Fixed execution keeps
  its late begin. Intent accounting may record an unknown-usage attempt even
  when the provider was never invoked.
- Original paid/invocation allocation adds one private local admission fact.
  Native inspection distinguishes missing, fixed and exact selection. Final
  artifact publication requires original admission and current plan/candidate
  authority inside the existing transaction, retaining factual paid settlement.
- Both original harness predicates block target `started` ContextFlow work even
  without a parent Turn. Schema 67 adds two indexes to the original plan/operation
  tables. Original process recovery fences `interrupted` work; unknown usage/no
  replay remain, and physical closure retirement is not inferred.
- Generation keeps immutable evidence while destination history may advance.
  Application still owns target CAS; no fake Turn, writer lock during inference,
  new ledger, ContextProgram implementation or Control/MCP method is introduced.
- Side/title Step admission is below. Older-closure overlap, continuation/state
  retirement and full HP-1–3/V1–V7 remain open. Actual checks and limits are in TODO.

### Implemented exact side/title Step admission (`dfa016a`)

- The original Agent factory captures fixed-prefix plus selected Hooks, native
  scope/custody and its read-only original TurnJournal context validator. The CLI
  uses this factory; explicit empty Default keeps policy-guardian/delegated paths
  independent. Fixed auxiliary Prompt preparation stays unchanged.
- Side/Title Before and After use immutable Step events after original durable
  auxiliary begin. Input digest and complete candidate are the respective evidence.
  Original source/head/account, provider and exact current target/pin fences surround
  awaits. Cancellation/refusal settles through the original owner with factual
  paid metadata retained; no conversation Turn or title publication is introduced.
- Versioned original start/terminal facts retain canonical target, stable actor,
  input/provider identity, native pin and Process incarnation. Native facts are
  private; the authorized admission getter exposes original settlement metadata.
  It does not add auxiliary accounting to Session usage aggregates.
- Both existing adoption/activation predicates include unmatched original target
  starts. Schema 68 adds two indexes, with no table or competing operation owner.
  One-shot handle settlement prevents overwrite/replay. Original Process recovery
  marks dead/fenced work interrupted with unknown usage; direct mode refuses legacy
  unowned intent until authoritative recovery. Physical callback retirement is
  not inferred, and a fresh journal remains a distinct explicit attempt.
- Selected auxiliary Prompt inheritance is qualified below. Independent policy-
  guardian/delegated selection, general overlap, continuation/state retirement and
  full HP-1–3/V1–V7 remain open. Actual checks and limits are in TODO.

### Implemented selected native auxiliary Prompt inheritance (`c36009d`)

- Original Agent capture retains the selected suffix position in its existing Hook
  vector. Fixed Prompt Hooks stay in `auxiliary_messages` and run once; selected
  Prompt Hooks run after original auxiliary intent and invocation proof. The full
  fixed-plus-selected chain remains authoritative for Side/Title Steps.
- Nonempty native selection requires public context ending in the original User
  message, used verbatim. The existing Prompt contract bounds system-prefix additions
  and preserves accepted context; private continuation is refused before callbacks.
- Provider/source/context/native checks repeat after projection. Existing post-begin
  cancellation, timeout, refusal and factual settlement own every outcome. Empty
  selection and independent defaults skip projection and message cloning.
- Original input/digest/Before evidence stay immutable. The digest includes request
  kind/limits/timeout and is not the final provider-byte hash; projected messages
  remain invocation-local. No new input field, Store fact/schema or execution owner.
- Nine focused tests pass across core auxiliary, expanded native Store/fixed
  compatibility and retained native activation/recovery. Strict core/affected-library
  cuts and default/minimal CLI pass; exact commands and limits are in TODO.
- This qualifies a narrower existing Prompt seam, not general View disclosure,
  ContextProgram, independent guardian/delegated selection or older-writer overlap.

### Implemented typed native instruction projection (`d0b1fd5`)

- `InstructionProgram` receives only the original prompt and existing immutable
  HookContext provenance. Its ordered `InstructionProjection` contains owner-authored
  strings, with no accepted-history, source, View or replacement-message input.
- `InstructionHook<P>` adapts that typed program to the original Prompt-only
  Extension path. Register and resolve its exact existing HookKey; registration,
  snapshot preparation and native adoption do not evaluate the program.
- Existing instruction/message/byte ceilings reject oversize output and joined
  context before prefix-message allocation. There is no hidden truncation. The
  original prompt and accepted tail move unchanged; empty output keeps the same
  message vector. Other stages skip the program.
- Original Hook dispatch retains deadline, cancellation, panic handling and final
  authoritative-event validation. Agent/journal context authorization and native
  admission remain their original owners; trusted native code is not effect-free
  or isolated merely because its typed output is narrow.
- Five core tests and the real independently authored native R1/R2 scenario qualify
  bounded output, unchanged history, inert preparation, fixed/selected order and
  original activation/recovery. Exact commands and feature checks are in TODO.
- This is the owned-instruction subset. General ContextProgram/ContextProjection,
  source selectors, registered compaction, originating disclosure and Context-role
  activation remain open. It neither admits View output nor changes State owners.

### Implemented exact pending-context admission (`ac016eb`)

- `PreparedContextBlocks` retains the original ordered blocks and optional
  fixed-size `PendingContextCapture`. Explicit empty capture differs from legacy
  absence. These native comparison types add no serialized TurnStart field.
- The Agent carries its initial capture across awaited Prompt work into
  `TurnJournal::begin_with_context`, composing the optional native harness pin.
  Unsupported explicit captures fail closed before either legacy admission path.
  `BudgetJournal` forwards preparation and admission under its original owner.
- Store obtains blocks and capture in one authorized transaction. The fingerprint
  binds Store identity/restore generation, principal/current user mapping, exact
  Session/branch/head/revision and the complete ordered block data.
- Original begin reauthorizes, compares before prompt insertion, then consumes
  that same fresh set. Empty-to-nonempty changes are caught without relying on
  branch revision. Capture mismatch creates no Run/provider call or consumption;
  deliberate fresh preparation/retry remains available.
- Existing source, release, audience/model-account, writer, branch and harness
  checks remain authoritative. A matching fingerprint does not retain permission.
  Legacy uncaptured begin still reauthorizes without computing a capture hash.
- The existing real ContextFlow fixture exercises add/discard/empty-set mutation
  during Prompt, exact retry/once-only consumption and awaited source revocation.
  Complete current validation and practical limits are in the newest TODO.
- Subset disposition, selected order/truncation, general ContextProgram execution
  and later authority-segment projection semantics remain open. Current all-block
  behavior and original artifact/dependency/derivation owners are preserved.

### Implemented durable original prompt-context order (`dc7dce8`)

- Store schema 69 adds immutable, bounded `context_prompt_projections` beneath
  original ContextFlow. Admission records the exact ordered artifact IDs after
  its existing links/consumption, including repetitions and an explicit empty
  vector. Original membership still owns dependencies and release provenance.
- Recorded order must have the same distinct artifact set as original membership;
  repeated identical recording succeeds and replacement refuses. Existing readers
  use exact order when present. Migration leaves legacy absence unknown, retaining
  its original sorted membership without inventing execution evidence.
- Archive v3 adds a separate PromptProjection record. Original membership stays
  unique, while projection order/repeats/empty survive explicit ID remapping.
  Imported history stays unverified and requires original reconciliation; it
  creates no invocation, billing or permission. Legacy v1/v2 remain supported.
- Workspace replica v4 carries exact records under its original snapshot digest,
  signed transcript and writer/authority transaction. Existing prompt evidence
  must match, including Some/None; no downgrade or legacy retrofit. Missing new
  records retain v3 serialization, hash and signature semantics. Older readers
  refuse versions carrying required evidence.
- Original prompt payloads, HistoryBase, current disclosure and source owners
  remain. This is full-set evidence, not programmable omission/rebase, arbitrary
  selection/truncation, Context-role activation or a new execution ledger.

### Implemented native Context ordering (`5ee840e`)

- Public core `ContextProgram` receives borrowed original prompt, current
  InvocationIdentity and authorized pending ContextBlocks. Its bounded private
  `ContextProjection` selects every attachment node ID exactly once, at most
  eight. Repeated artifacts retain distinct attachment identities. It cannot
  replace text, sources, accepted history or introduce/omit blocks.
- AgentBuilder fixes the native program for the Agent lifetime, without executing
  it. Initial preparation requires explicit owner capture, including empty, and
  validates input before awaiting the program under original deadline/cancellation.
  Callback panics refuse. Later authority-segment rebuilds skip the program.
- Shared permutation validation finishes before moving any blocks; Agent and Store
  reuse it. Original Prompt order, combined budgets and final current-authority
  checks remain. The initial projection and original capture enter one admission.
- `begin_with_context_projection` defaults to refusing explicit projections and
  delegates absent ones to existing admission. Store requires capture, reauthorizes
  and compares original pending order, then permutes that fresh vector before
  prompt insertion/consumption. BudgetJournal forwards the complete contract.
- Fixed program custody survives fresh execution identity with other fixed host
  configuration; journal, conversation and source authority do not. Native code
  is trusted, not an effect-free sandbox. This native pending-order port adds no
  registry, migration, wire method or live Context-role replacement. Omission,
  truncation, broader source selection and later segment semantics remain open.

### Implemented explicit native Context selection/discard (`51ce053`)

- `with_discarded(selected, discarded)` explicitly partitions every captured
  attachment once. Selected order is retained; omission without disposition,
  overlap, duplicate/unknown IDs and over-bound proposals refuse before mutation.
  Existing complete-order construction/reorder retain their narrower behavior.
- Shared `apply` moves original blocks into selected/discarded vectors. Agent
  preparation projects selected input while retaining the original full capture
  and proposal. No text, provenance or accepted history is rewritten.
- Original Store admission reauthorizes the full set, including omitted sources,
  and compares its original capture before partitioning. Selected blocks alone
  become prompt dependencies, membership and exact ordered evidence.
- Explicit omissions reuse original pending `discarded` state plus original
  `context.prompt_discard` audit facts inside that same transaction. A later
  admission failure rolls back consumption, discard and audit together; no stale
  omitted rows are silently rebased or carried forward.
- That checkpoint's schema 69/archive v3/replica v4 expressed selected full
  artifacts. Truncation still required exact per-occurrence content evidence
  through those owners before shortening provider text. Live Context-role
  replacement, broader source selection and later-segment semantics remain open.

### Implemented exact native Context prefixes (`1a6063b`)

- `ContextPrefix` defines a positive bounded exact UTF-8 byte prefix; no clamping,
  rounding or blank output. `with_prefix` targets one selected attachment occurrence.
  Full partition and all bounds validate before any block movement/truncation.
  Identity, full source evidence and discarded originals stay unchanged.
- Native full-length requests are no-ops; actual shortened content is represented
  canonically per occurrence. Original Agent/capture/current-authority/Store
  admission owners remain, including full-set validation before selection.
- Normal schema 70 evolution adds nullable prefix bounds to the existing immutable
  projection row. No legacy backfill; full rows retain original bytes. Readback
  uses exact prefix text with original sources and optional explicit byte metadata.
- Archive v4 and replica v5 carry actual prefixes through original validation,
  remapping, signing and collision checks. Full-text representations retain
  existing archive v1–v3 and replica v3/v4 serialization and signing domains.
- ContextBlock/HistoryState/JSONL and shared Control/MCP wire contracts are unchanged.
  This is fixed native pending-prefix execution; arbitrary edits/ranges, new source
  lookup, paid compression, live Context-role replacement and later-segment
  semantics remain open.

### Implemented checked native Context selection (`ba2caac`)

- Native `ContextProgramKey<P>` / descriptor / registry facade publish inert
  definitions under the original ExtensionRegistry root. Exact private registration
  identity, independent contract version and stable implementation token reuse
  original staged publication, snapshot and conservative withdrawal mechanics.
- `SnapshotResolver::context` checks every declared Context role and retains its
  exact native allocation. Checked preparation selects the existing definition's
  Context root; legacy trusted fixed bundles remain supported but cannot replace
  a Context from metadata alone.
- Original Agent installation stages the selected program before binding CAS.
  Managed Context takes precedence over fixed fallback; full captured input,
  source/current authority, bounded projection and ContextFlow admission remain.
  Dropped preparation is inert; fresh Agent identities retain only fixed config.
- Native activation permits changed selected Context/Hook implementations while
  preserving strategy/route/toolset and every unchanged reference's complete
  dependencies. Unchanged Context/Hook selections retain original handles/custody.
- The adopted driver's resolution shortcut includes Context-root equality, so
  selecting another already-installed root resolves correctly. Replay, current
  authority and quiescent CAS remain original. Self-MCP busy refusal precedes
  resolution/enqueue; captured Context custody and retired native handles release
  through the existing out-of-lock lifetime boundary.
- No Store/wire schema, method, runtime owner or dependency change. Broader source
  selection, later segments, State values/CAS/migration, independent auxiliary
  selection, admitted overlap and generalized retirement remain open.

### Implemented admitted Context retention across authority segments (`bfcb442`)

- Original Agent retains initial selected blocks locally through the active Turn.
  Later provider-authority rebuilds preserve exact wrappers/IDs/order/repeats/prefixes
  without preparing pending attachments or running ContextProgram again. Prompt
  Hooks rebuild under current identity; pre/post authority checks stay original.
- Store privately distinguishes Pending from Admitted context. Pending and auxiliary
  projection keep all pending-source/account checks. Admitted journal/model/segment
  and same-Turn Control checks prove the exact active Run/prompt, then authorize its
  selected dependency closure. Control preflight before a durable Run stays Pending.
  Source/release/disclosure/account/review stay current. The active-Run harness
  lookup accepts existing Session-and-Agent Control on append/Submit denial only;
  original Run, pin and subsequent segment checks remain. Initial admission is unchanged.
- Separate pending attachments retain original target CAS and remain untouched.
  This does not add Context to an active Turn, silently rebase pending rows or allow
  frozen managed provider-identity changes. No public API, schema or owner changes.
- State investigation still found no existing mutable extension-value consumer.
  Follow the plan's existing gate: select a real consumer before value/CAS/recovery
  code; preserve distinct Agent/configuration/history/presentation owners.

### Implemented native original-loop scheduling Strategy (`8e8afc4`)

- Concrete `LoopStrategy` contains validated existing ToolParallelism only. Its
  exact typed key/descriptor/facade/reader compose under the original atomic
  ExtensionRegistry and NativeDefinition/StagedRegistry custody; no new loop,
  arbitrary Strategy callback, budget owner or execution ledger is introduced.
- Checked snapshot preparation resolves every declared Strategy and retains the
  selected root's exact allocation. Foreign/abandoned keys, wrong revisions and
  swallowed lookup errors refuse. Original native withdrawal fences remain.
- Staged installation validates all original ToolPolicyLifecycle listeners before
  Store binding CAS. Rejection/drop is inert; accepted installation uses the existing
  non-failing local apply phase. Unchanged Strategy retains its actual Arc/custody.
  Original captures and out-of-lock retirement guards include Strategy.
- Changed selected Strategy/Context/Hooks use the existing native activation path.
  Every unchanged component's full dependencies remain exact; route/toolset stay
  installed. Replay, current authority, drain/quiescence and CAS remain original.
  Driver root comparison includes Strategy, preserving native/shared/attached/MCP
  behavior and self-MCP refusal before resolver or enqueue.
- Fresh execution removes managed selection/pin/custody while retaining its current
  ToolPolicy resource snapshot and shared host lifecycles. This is distinct from
  Context's fixed-builder fallback; it does not restore pre-adoption scheduling.
- Actual original-loop read waves prove changed scheduling while original grants,
  intents, receipt order and revocation remain authoritative. Native tests qualify
  rejected/drop preparation, unchanged dependencies, replay, rollback and restart.
  No Store/wire/dependency change; pipeline/controller Strategy stays open.

### Implemented checked native Toolset selection (`d3cc03a`)

- ToolBindingAuthority captures at most 32 canonical cached registrations with
  private per-registration identity and weak original-owner proof. Empty is explicit;
  duplicate/unknown names refuse. No actor grants, Tool callbacks or second catalog.
- SnapshotResolver maps exact declared Toolset refs to these original-owner captures.
  Ref metadata remains trusted host attestation; wrong role, expired owner and
  conflicting repeated captures fail the whole preparation. No fictional registry
  key or separate ToolsetSpec DTO is introduced.
- with_toolset validates original Agent authority and exact local/current entries
  before Store CAS. Rejected/drop preparation is inert. Unchanged refs retain actual
  Arc/custody and complete dependencies; captures/out-of-lock retention include
  Toolset. Restart recaptures from its new actual Agent owner, never old evidence.
- Provider declarations intersect selection with current availability/grants/Envelope.
  A batch with any undeclared name reaches the original complete denial/receipt path
  before all Tool validation, ToolCall Hooks, intents and effects. Visibility does
  not revoke authority or retire registration; original invocation gates remain.
- Existing native/shared/attached/MCP activation supports changed Toolset roots and
  the driver's shortcut compares that root. CAS/replay, quiescence, fixed host
  Hooks and self-MCP busy refusal remain original; the Route extension follows below.
- The real same-Agent A→B test proves mixed undeclared-batch refusal, unchanged
  callable grants and later revocation. Native host tests prove nonempty→empty,
  callback-free preparation, foreign-owner rejection, rollback/replay and exact
  restart with a fresh owner capture. The only manifest addition is existing
  serde_json as an aw-host dev-dependency; no normal graph, lock, Store/wire change.
- The following Route boundary extends activation to a model already authorized by
  the same original account/provider. Cross-account and classifier-policy selection
  remain open.
- Extension-scoped Tool facets, exact durable declaration/schema evidence and request-cache
  integration, dynamic registration/replacement, independent auxiliary selection,
  admitted overlap and generalized retirement remain open.

### Implemented same-account native Route selection (`d9ee39d`)

- ProviderSelection proves the original pool/provider allocations and full identity
  except model; one current snapshot revalidates both original and candidate leases.
  Equal metadata from a foreign pool, account replacement/revocation and changed
  actor/payer/custody/version/executor/grant identity refuse. No provider calls/grants.
- SnapshotResolver requires every declared Route and retains its exact selection.
  Ref metadata is trusted host attestation; missing/wrong-role/conflicting lookups
  fail complete construction. No separate Route registry or ModelPool is introduced.
- with_route checks the model-only change and existing AgentOptions before Store
  CAS. Rejected/drop preparation remains inert; install updates the original Agent.
  Unchanged refs retain actual selection/custody/dependencies. Execution captures
  and out-of-lock retention preserve Route custody; fresh identity drops its evidence.
- Effective default identity/prompt/step-gated prompt use the installed Route.
  The original driver resolves it after activation commands and before Queue claim,
  eliminating startup-selection drift. Explicit participant captures remain exact.
- Existing native/shared/attached/MCP activation supports Route-root changes,
  including identical component graphs. Replay stays observational; restoration
  recaptures from the restored Agent's actual account pool. Fixed host Hooks,
  original queue/routing-receipt quiescence and self-MCP busy refusal remain.
- Original provider/journal identity and paid routing/current-source authority
  retain their owners. No production Store/schema/wire/manifest/lockfile/dependency change.
  Cross-account/payer/executor replacement, aliases, classifier policy,
  participant Route replacement, admitted overlap and HP-1–3 exit remain open.

### Implemented per-invocation typed Tool declaration evidence (`09e2857`)

- The original Agent hashes its actual ordered typed ToolSpec vector once during
  projection preparation, with canonical object keys, significant list/array order,
  host-descriptive effect and original 32/128 KiB limits. Authority-segment rebuilds
  replace the vector and evidence together; no Tool callback or registry rescan is
  needed to record each attempt.
- Optional version/count/SHA-256 evidence follows original admission, invocation
  start and terminal records. Admission identity v2 binds it. None remains legacy
  unknown with unchanged serialization; an explicit empty declaration has a stable
  digest. Restored history validates present evidence.
- Store compares exact ordinal/identity/evidence before original factual settlement
  and preserves it through interrupted_unknown recovery. Original actor-queue reply
  witnessing and BudgetJournal forwarding retain their owners. Current authority,
  Tool grants and paid outcome/usage semantics are unchanged.
- Store epoch71 is a reader-contract migration with no new storage or legacy
  payload rewrite. Evidence requires conditional JSONL2, archive5, portable AW2 and
  replica6; absent evidence retains historical formats/bytes. JSONL appends a
  version marker under its original gate before first evidence and validates
  pending/start/finish associations on reload. Replica signatures retain original
  raw payloads and hashes. Downgraded versions refuse even with valid integrity data.
- Evidence describes typed preparation, including host effect, rather than exact
  provider wire bytes or successful dispatch. It creates no authority, Tool
  registration identity, generic ledger or request cache. Broader Tool facets,
  dynamic registration, auxiliary selection, admitted overlap and HP-1–3 remain open.

### Implemented scoped native Prompt Tool inspection (`e5c25dd`)

- HookContext has an optional borrowed NativeToolInspection, supplied during
  original Agent Prompt preparation and the Tool callbacks described below. Extension keeps one on_hook callback and
  defaults tool_scope to None; trusted host capture selects the exact metadata
  subset from the original ToolBindingAuthority.
- Registered/callable/visible reads distinguish scoped cached schemas, current
  ToolPolicy/Envelope authority and prospective model declaration. Original
  allows_bound runs for each callable/visible read; final preparation repeats authority
  after awaited Hooks. Inspection neither changes selection nor grants execution.
- Original owner/registration proof runs at builder/registration/preparation before
  publication and again before callback entry. Public context identity cannot
  retarget the private view. Native scopes preserve original ToolSelection custody
  without a new registry/token owner; no port can escape as a static capability.
- Generic/direct/auxiliary/Step/observation dispatch exposes None. Fixed and
  selected Hooks retain original order; only explicitly scoped implementations
  receive metadata. InstructionHook retains absent scope by default; typed opt-in
  is described below.
- External HookContext literals add tools:None. Store/wire/Process ABI2 remain
  unchanged. Fresh execution shares original authority; a newly restored Agent
  owner needs new captures. Full role ports, set_visible/call, dynamic callbacks,
  independent auxiliary selection, overlap, retirement and HP-1–3 remain open.

### Implemented typed instruction Tool inspection (`0897070`)

- InstructionProgram optionally declares an exact original ToolSelection;
  InstructionHook forwards it through the existing Extension scope contract.
  Default programs stay unscoped. Existing InstructionInput::context supplies the
  borrowed view without a second input API, callback or scope owner.
- Original native preflight and callback checks reject foreign captures before
  projection. Generic/auxiliary dispatch stays tool-free. Scope getters may run
  during preparation; authored project evaluation does not.
- Real provider guidance changes across A→B→revoked-empty, retaining two original
  model rounds, exact accepted history/input, declaration evidence and execution
  gates. Native R1/R2/empty/rollback/restart qualifies an independent consumer.
- Six instruction tests plus Toolset, native activation and original-driver
  scenarios pass; strict feature/dependency checks are recorded in TODO.
  General visibility replacement/call, wider roles, auxiliary selection, overlap,
  retirement and HP-1–3 remain open.

### Implemented native Prompt Tool visibility restriction (`cf510a2`)

- ToolBindingAuthority explicitly mints a distinct ToolVisibilityScope; metadata
  captures cannot construct it. Original preflight and callback checks retain
  exact owner/registrations. Only original Prompt supplies the borrowed port.
- restrict_visible validates the full bounded request before atomic intersection:
  explicit scope, selected Toolset, current callability and no earlier exclusion.
  Omitted scoped names hide; outside-scope registrations remain unchanged.
  Requests cannot restore earlier restrictions, including concurrent calls.
- A fresh preparation-local AtomicU32 reuses the original 32-Tool registry bound.
  Inspection visible reads it; registered/callable and grants stay unchanged.
  Original final authority checks produce declarations and evidence together.
- InstructionHook clears mutation even on trusted direct calls. Generic,
  auxiliary and other-stage paths stay absent. External context literals add
  tool_visibility:None; no Store/wire/Process ABI or dependency change.
- Actual four-Turn declaration/effect checks and independently stale restart scope
  checks pass within 17 distinct focused tests. Exact strict cuts/results are in
  TODO. General replacement, Tool invocation, wider roles, auxiliary selection,
  admitted overlap, retirement and HP-1–3 remain open.

### Implemented scoped native Tool callback inspection (`9477781`)

- Original ToolCall and serial/parallel ToolResult callbacks reuse optional
  NativeToolInspection. A private borrowed declaration enum distinguishes Prompt
  selection/mask from actual originating invocation specs; no public DTO or owner
  is added. Explicit empty remains empty.
- visible intersects those declarations, explicit scope and current allows_bound;
  registered/callable retain their independent semantics. Original segment
  reprojection supplies later specs before later model work.
- The dispatcher validates actual event kind. Tool callbacks never probe the
  Prompt mutation getter and receive no mutation port; unsupported dispatch
  remains absent. Exact owner/registration and original callback custody remain.
- Companion-policy refusal is proved before any intent/effect. Serial and real
  two-read-wave redaction retain original receipts, result budgets and live
  publication authority. Every parallel receipt precedes result projection.
- Nineteen distinct focused tests and strict feature/dependency cuts pass as
  recorded in TODO. Tool invocation, general replacement, wider roles, independent
  auxiliary selection, admitted overlap, retirement and HP-1–3 remain open.

### Implemented scoped ContextProgram Tool inspection (`3486a5a`)

- ContextProgram optionally declares its original ToolSelection; existing
  ContextInput supplies only a borrowed read-only view. Default absence remains.
- Fixed builder/fresh execution, selected with_context_program and retained
  replacement validate exact scope before publication. Selected staging is
  fallible; original host paths propagate its Result before binding CAS.
  An invalid current getter also refuses replacement until restored.
- Existing project dispatch repeats the panic-caught scope check. It borrows
  original prospective Toolset/current authority before Prompt masks. Generic
  dispatch clears the port without a getter probe; no mutation/call is added.
- Real captured guidance changes under metadata while original selected/discarded/
  prefix evidence, full-set admission and current source authority remain.
  Later segments reuse admitted Context; no source lookup or new state is added.
- Twelve distinct tests, strict feature/dependency checks and five-file formatting
  pass as recorded in TODO. Native call, broader roles, independent auxiliary
  selection, admitted overlap, retirement and HP-1–3 remain open.

### Implemented finite Job payload-read lifetime (`90c3ff9`)

- Internal JobPayloadRead borrows original runtime/ToolContext and retains exact
  existing host/generation, Job ID and jobs_read binding; no new owner or ledger.
- Checks original scope/owner/cancellation, peer grant, live Actor and producer
  proofs before disclosure. Rechecks exact peer binding after callbacks and
  scope/cancellation again; same-name regrant or A→B→A cannot reopen a held read.
- Canonical finite jobs_read retains the capture across awaits and complete
  output validation before original delivery credit. Process status tails share
  the fence and never create credit; budgets and ACK/Finish owners remain.
- Closing still permits retained-result inspection. Cancelled ready reads refuse
  without cancelling the retained Job or original parent token.
- This is an internal foundation, not generic Tool invocation or a Hook port.
  Final authority checks and credit remain separate. Public callback lifetime,
  root causal limits, typed finite-read extraction and ABI3 remain open.

### Implemented typed finite Job read operation (`9db1145`)

- Public FiniteJobRead/JobReadEncoding and reused OutputPosition/OutputStream feed
  JobRuntime::read_finite under original ToolContext; result is existing ToolOutput.
- One semantic leaf owns configured bounds, original rendering/waits and complete
  result validation. JobsTool delegates after Agent-history routing, retaining its
  original pre-router host; native entry captures its own original host.
- Existing JobPayloadRead and original delivery credit remain; success certifies
  bytes returned to the native caller, never an implicit ACK or later model reply.
- An external public consumer runs through actual Agent admission/ToolStarted,
  registered 512-byte ceiling, invalid typed bounds and independent peer authority.
  Original failure facts and fresh-grant recovery remain.
- Sixteen focused tests and strict feature/dependency checks passed at signed
  checkpoint 9db1145. Through-ACK continues below; Finish is separate. Generic
  Tool invocation, callback expiry, causal limits and HP-1–3 remain open.

### Implemented typed finite Through-ACK (`e434b0f`)

- Public FiniteJobAckThrough and JobRuntime::ack_finite_through share the original
  finite jobs_ack offset-present operation. Native callers supply their original
  Control context; JobsTool retains its pre-router host.
- Exact jobs_ack authority stays independent of jobs_read and the outer wrapper
  grant. Original producer proof remains preflight; no broader atomic producer
  authority claim is introduced.
- Original authority/Actor commit now fences captured runtime generation/host,
  scope/owner and invocation/causal cancellation. A nonblocking runtime guard
  avoids lock inversion and stays held through the original manager mutation.
- Original delivered-prefix proof, exact OutputOwner, monotonic ACK and replay
  remain. No owner, ledger, schema, wire method or dependency is added.
- Logical ACK followed by physical cleanup failure retains an explicit committed
  manager outcome. Later receipt/provenance/budget failure reports commitment;
  post-entry Actor-gate failure preserves uncertainty.
- Focused qualification and exact native admission are recorded in TODO. Finish
  continues below. Generic invocation, callback expiry, causal limits and full
  HP-1–3 remain open.

### Implemented typed finite Finish (`e434b0f`)

- FiniteJobFinish and JobRuntime::finish_finite expose explicit unread-output
  release through the original JobManager. The wire omitted-offset branch shares
  the operation; Through-ACK retains its independent delivered-prefix rules.
- Finish reuses the exact namespace/owner/cancellation/Control commit fence.
  The obsolete unfenced helper is removed; its policy/uncertainty tests exercise
  the current helper with a real retained Job. Producer proof remains preflight.
- Original same-Job targeting, all-target known-terminal/writer/owner validation,
  stable stream locks, empty-Skip replay and explicit missing-stream refusal stay.
  An in-flight sibling journal transition now refuses before logical completion.
- All logical watermarks commit before cleanup. Existing OutputAckCommitted
  carries Finish cleanup failure even after partial physical release; later
  receipt/provenance/result-budget failure reports committed completion.
- A real admitted public Control consumer proves unread release without jobs_read,
  independent jobs_ack revocation, journaled reconciliation, regrant and replay.
  Focused commands, corrections and remaining qualification are in TODO.

### Implemented typed finite Job status (`60a2840`)

- FiniteJobGet/JobRuntime::get_finite share the original finite Get projection and
  settle-or-deadline wait with JobsTool, retaining its original pre-router host.
- Metadata captures the independent exact jobs_get Read grant and original
  namespace/host/generation/execution owner across the wait. Original invocation
  and causal cancellation end observation without cancelling the producer.
- Metadata remains independent of jobs_read and producer grants, including after
  close. Optional tails retain their original payload grant before waiting,
  preserve default denial/explicit refusal and never create delivery credit.
- Original Actor authority conjoins status and disclosed tail after callbacks.
  Callback-free binding/scope checks follow; producer proof stays preflight.
  Allow-only custom gates retain metadata access; tail disclosure needs their
  explicit conjunction support. No broader atomic producer fence is claimed.
- Whole-output validation includes provenance even with tail=0. The actual native
  Finish consumer composes this public status operation from admitted Control.
- Twenty focused tests and strict adapter/default-minimal CLI checks pass;
  unchanged aw-tools/kernel/dependency cuts remain retained evidence. Exact
  commands, source hashes, fixture corrections and current scope are in TODO.
- Through-ACK and Finish are signed in e434b0f. Generic invocation, callback
  expiry, root causal limits and full HP-1–3/V1–V7 remain open.

### Implemented typed finite Job cancellation (`5abaf42`)

- FiniteJobCancel/JobRuntime::cancel_finite expose original revision-checked finite
  cancellation under borrowed Control context and independent jobs_cancel.
  Payload/producer grants are unnecessary; output retention and credit stay intact.
- Original Pending/Ready/Unknown replay, claim-before-resolution order, literal
  request identity, wire null/omitted rev distinction and canonical targets remain.
  Shared private projection helpers add no ledger; Agent routing stays at the edge.
- Exact grant/namespace/host/generation/owner are captured before routing callbacks
  and async original host queue preparation. Invocation and causal cancellation
  refuse before effect; nonblocking original state/transition guards avoid lock
  inversion under authority/Actor commit.
- The original manager reserves revision and records intent; its original runner
  token signals after success. Intent does not claim Process terminality or release.
- Post-reservation ambiguity retains Unknown. Known intent plus later projection/
  snapshot failure retains factual Ready output, including after row expiry under
  current original Control authority. Interrupted Control reconciliation stays original.
- Twenty-six focused tests, strict adapter Clippy and default/minimal CLI pass.
  The native fixture now closes stdout before cancelling its still-running Process
  so the original short-output buffer flushes at EOF; production buffering is unchanged.
- Get is signed in 60a2840; ACK/Finish remain signed in e434b0f. Broader native ports,
  callback expiry, causal limits, selection/State/retirement and HP-1–3 remain open.

### Implemented typed finite Process input (`05ac5f3`)

- FiniteJobSend/FiniteJobInput/JobRuntime::send_finite share the original finite
  Text/EOF owner with jobs_send. Process root/node targeting, bounded bytes,
  optional revision and original request/canonical replay identity remain.
- Exact jobs_send and independent process.input snapshots retain original scope,
  host, generation, owner and cancellation before routing and queue waits.
  One original authority guard fences those grants plus the selected node Tool;
  nonblocking original state/transition/registry locks retain the same endpoint.
- The existing Process queue now separates inert capacity reservation from
  synchronous command submission and async original-owner completion. No second
  queue or ledger is added; no synchronous authority/runtime guard crosses await.
- Handoff is fenced; OS writes may partially complete. Post-handoff failures and
  interruption remain uncertain, never a known no-effect InputClosed denial.
  Factual replies win over later owner closure or post-commit Actor-gate errors.
- Successful input plus later receipt/status failure retains committed Ready replay.
  Send grants no output read, delivery credit, ACK or release. The admitted native
  consumer proves text/replay/EOF without jobs_read/jobs_ack authority.
- Original producer runtime proof remains preflight. The latest TODO records
  executed qualification and corrected queue-owner-loss behavior. Signed Cancel
  is 5abaf42; signed Read/Get/Through-ACK/Finish remain unchanged. Generic ports,
  callback expiry, causal limits, broader selection/State/retirement and HP-1–3
  remain open.

### Implemented typed unified Job listing (uncommitted)

- JobsList/JobRuntime::list_jobs share the existing jobs_list cursor/limit contract:
  exposed roots newest first, bounded opaque cursors and configured page ceiling.
  The original durable Store/router owns mixed order; the existing ExposureIndex
  and JobManager own the standalone finite path. No second list or lifecycle owner.
- JobListRead retains independent exact jobs_list Read authority and original
  namespace/generation/host/execution owner before router callbacks. ToolPolicy,
  Actor authority and scope are rechecked around every awaited observation and
  before disclosure; invocation and causal cancellation stop the read. Original
  authority/runtime guards never cross awaits, and old grants/cursors cannot
  revive through regrant.
- Current Agent status/ACL projection stays with the captured original router;
  finite status/provenance stays with its original Job owner. No jobs_get or
  payload/producer grant is inferred or required. Listing adds no output read,
  delivered-prefix credit, ACK, release or cancellation.
- Shared byte-budget projection advances only after consumed roots. It reserves
  continuation bytes, retains an unrendered live row ahead of the cursor, and
  advances across known absent finite owners. An oversized first live row with
  no consumed position returns Limit; unexpected owner/projection faults stay
  errors. This fixes finite fallback paging that could skip budget-trimmed rows.
- Listing preserves current per-owner access, not an atomic multi-owner snapshot
  or atomic ACL publication boundary. Target ref/query scope/tree selection,
  publication high-water snapshots, restore semantics and ancestor migration
  remain open.
- The latest [TODO checkpoint](TODO.md) owns executed validation versus retained
  evidence, native finite/mixed consumers, corrected fixture assumptions and
  exact scope. No uncompleted qualification is implied here. Process input is
  signed in 05ac5f3; all earlier signed finite operations remain preserved.
  Generic ports, callback expiry, root causal limits, broader selection/State/
  retirement and full HP-1–3/V1–V7 remain open.

### Implemented original Hook reservation custody (`dfa016a`)

- Resolving an Agent Hook consumes only its one-shot sender. Its original Runtime
  reservation retains exact token, writer epoch, Turn and deadline until the
  existing receiver guard abandons it. Final verification requires that original
  record and active Turn; another Turn, expiration or cancellation cannot validate
  a ready old response. Duplicate resolution and forged abandonment fail closed.
- Actor release also requires all of its Hook reservations to be abandoned.
  Expiration or terminal Actor state alone does not prove receiver release. This
  reuses original Runtime/guard ownership and adds no ledger or lifetime manager.
- Read-only `HookCustody` projects exact per-Actor deferred messages, unresolved
  Agent Hook reservations and resolved-but-unabandoned reservations from existing
  Runtime maps. The original controller checks its writer fence; Runtime checks
  owner/generation/Session/epoch. Terminal retained custody stays inspectable.
  Unresolved includes running callbacks, and resolved does not prove consumption.
  Inspection neither expires nor releases anything; zero counts are not proof of
  complete native/state retirement. No serialized/wire contract is introduced.
- Trusted `actor_owner::Service::resolve_hook` checks the original current writer
  and Runtime binding before forwarding to its original controller. No controller,
  wire operation or model authority is exposed. Final receiver verification retains
  the existing current-writer fence.
- The native driver scenario parks R1 before any Store Run or provider call,
  publishes/prepares R2 independently, and proves original Input/Queue custody
  blocks activation. Self-MCP refuses without waiting or resolving. Authentic
  one-shot resume admits R1; a subsequent original Turn uses activated R2.
- Idle old executors retain native allocations after replacement/rollback, but
  stale binding generations fail admission. Native allocations become collectible
  after their last capture is dropped. Registry root/snapshot/Arc/Weak withdrawal,
  shared-message HookPipeline version invalidation and all quiescence rules remain.
- This qualifies in-process native custody, not overlapping admitted old/new work
  or general state/checkpoint retirement. The supported driver already holds the
  original Agent through dispatch; the retained-record change strengthens final
  verification rather than demonstrating a supported driver Turn-substitution
  exploit. Typed state compatibility and full HP-1–3/V1–V7 remain open.

### Implemented original close custody diagnostics (`044d82d`)

- The live `actor_owner::Service` forwards HookCustody through its original
  controller's current durable writer and exact Runtime binding checks. Terminal
  retained Actors stay inspectable; no Running/Waiting-only RPC gate is reused.
- Final idle `wait_turn_quiescent` preserves original uncertain/claiming/busy Input
  and Store Run checks, then refuses residual original Hook custody. It neither
  consumes nor waits on those records through the unrelated Turn notifier.
- Root close still requests original Turn and finite Job cancellation. A Hook
  refusal preserves durable Closing/Held and the same live route. Original one-shot
  cleanup and an explicit current-revision retry reach Closed; stale CAS remains
  refused and terminal replay remains idempotent.
- Native unresolved/resolved reservations, actual shared-message Defer and zero-count
  independent blockers are qualified. Five distinct tests and strict default/durable
  library cuts pass. No new protocol, schema or release owner; zero counts are not
  native/state retirement evidence. Exact commands and limits are in TODO.

### HP-3A — Complete the ExtensionRegistry root

- Complete the planned extension-scoped staging over existing typed leaves.
  Build/validate a full successor before publishing any member.
- Reuse `registry::StagedRegistry` and `publication::Publisher`; do not add
  another revision clock or generic manager.
- A failed multi-leaf registration publishes nothing. CAS against the root used
  to prepare prevents mixed-generation validation/publication.
- Registration-local identities and native implementation handles survive
  unrelated root publication. Changed dependencies invalidate affected prepared
  closures; broad root-generation equality is not an authorization predicate.
- Preserve exact implementation custody through outstanding work/recovery.
  Native declarations stay trusted code. The dynamic manifest's typed mapping,
  bounds and publication/lifetime contract are established in HP-2; the expanded
  process execution and TS/JS implementation remains HP-6.

### HP-3B — Activation and admission linearization

Activation changes `HarnessBinding.desired_revision` using mandatory expected
`BindingRevision`, stable operation key, authorized canonical Agent and exact
candidate revision/preparation. It does not mutate the current Turn.

1. Resolve candidate handles and validate compatibility outside Store transactions.
2. Enter the existing per-Agent admission/writer serialization boundary.
3. Recheck current caller permission, Agent lifecycle, expected binding and
   required dependency custody; commit binding CAS plus original operation result.
4. Release the boundary. Return committed desired revision and binding revision;
   readiness is an explicitly reconstructible observation, not another owner.

At actual Turn admission:

1. Resolve the run's explicit pinned constraint, otherwise the current Agent
   binding. Ordinary queued Inputs choose here; pinned Inputs must match or fail.
2. Prepare the exact immutable closure before entering the short final boundary.
3. In the original admission transaction, recheck binding/run constraint and
   existing writer/ACL/source conditions, and associate the exact harness with
   the original admitted Turn/intent. Refuse stale preparation.
4. Install that exact closure under the original Agent owner before any effect.
   A proposed internal `Agent::install_prepared_harness` may exchange validated
   options/extensions/tool snapshots; preserve Agent, conversation, journal,
   execution identity and the same ToolBindingAuthority producer.
5. Run the original loop. No provider/tool effect starts before installation and
   original durable intent both succeed. Failure settles or holds the original
   admitted work according to factual effect evidence; never silently requeue.

No transaction spans SQLite, remote services, Process startup and runtime memory.
After a committed binding, runtime memory is reconstructed from that binding.
No invocation may pair a new binding with old handles. No silent fallback to R1.
An admitted pipeline/controller constraint takes precedence over mutable defaults.

### HP-3C — Tool and continuation boundaries

- Initial same-name tool replacement waits for the affected Agent's Turn and
  dependent Job/continuation custody to quiesce. Idle prompt UI alone is not proof.
- Stage a complete registry/schema successor and republish through the existing
  ToolBindingAuthority. Never rewrite a schema after the model has observed it
  while dispatching its call to a different implementation.
- Continue current authority/source/account checks before their effects/commits.
  A retained old code revision cannot retain a revoked grant.
- Current Runtime Defer pins the shared HookPipeline version; a registry change
  invalidates its one-shot continuation. Preserve that behavior initially.
- Either drain affected deferred work before shared-chain mutation, or implement
  retained per-revision chains with explicit continuation custody and tests.
  Do not claim old continuations survive until the latter contract exists.

### HP-3D — State compatibility, retirement and recovery

State declares owner/namespace, schema and semantic contract plus sharing scope:
per Agent, per run/revision, or an explicitly named shared service.
Concurrent revisions may share state only under a compatible read/write contract;
schema shape alone is insufficient. Otherwise drain or use isolated state.
Experiments receive isolated state unless shared-state effects are explicitly
part of the admitted comparison. State CAS remains with its existing owner.

State migration is separately admitted and journaled by its owner. Binding
rollback selects earlier behavior for future work; it does not undo a migration.
Retirement reports exact blockers: active Turns/Jobs, continuations, retained
state/recovery/checkpoints, or implementation users. Release only when the
respective original owner proves dependencies gone; no time-only forced unload.

SourceDriver/Vault maintenance stays exclusive and semantic: retained binding,
anchor/materialization/recovery checks, no live users, currently compatible
replacement of the same concrete native type. Harness activation cannot widen
this into general concurrent source replacement or rebind an Agent's Sandbox.

| Failure point | Required outcome |
|---|---|
| Validation/realization failure | Prior binding remains selected; factual realization receipt retained |
| Stale binding CAS | Conflict; no partial activation |
| Binding committed; reply lost | Lookup original operation/binding; do not create another mutation |
| Binding committed; process exits | Load exact desired ref; hold if implementation unavailable |
| Turn admitted; installation fails | Original run settles/holds before effect according to evidence |
| Extension/process disappears after dispatch | Preserve factual result or Unknown; original recovery owner |
| Revocation after behavior pin | Existing required authority fence refuses/stops further effects |
| Previous revision selected again | New future binding revision; history/effects remain unchanged |

### HP-3E — Integrate public consumers before releasing the foundation

Move the baseline SDK/MCP implementation into this phase. Using public crates,
demonstrate the same create/send/inspect/cancel, prepare/diff/binding/activate and
original-operation lookup path through:

1. Embedded Rust with typed handles and a borrowed host-minted CallContext.
2. Attached Rust over the explicit local control adapter.
3. A minimal explicitly started MCP server with discovery, the supported baseline
   operations and a small harness-authoring profile.

The adapters use the same domain validation and owners. Thin transport-specific
framing/authentication code is expected; duplicated activation, state, scheduling
or retry logic is not. No new listener starts during ordinary embedded/product
construction.

Exercise an independently authored native component from a public consumer,
rather than importing root-private modules. It must compose with the default
harness, use the declared state/context/owner boundaries and participate in the
same next-admission activation. This demonstrates that later component authors
can work without another core extraction.

Known optional-family contracts and ABI mapping must compile and validate their
declared shapes at this point. Runtime discovery exposes only installed,
implemented support. The minimal MCP surface need not implement remote HTTP
authentication, every export profile or optional Tasks execution; those expand in
HP-4. HP-6 still owns expanded process execution and the TS/JS authoring SDK.

### HP-3 verification

- **Live activation:** R1 settles coherently, R2 serves the next eligible Turn,
  queued Inputs follow the documented boundary, pinned runs retain their pin,
  and concurrent CAS/close/revocation obey the original authority owner.
- **Interrupted activation:** lose replies/crash at binding commit and Turn intent;
  reconstruct exact identities or hold, with no duplicate effects or fallback.
- **Registry/state lifetime:** one composed fixture covers partial publication
  refusal, unaffected handles, a parked Defer, old writers and retained recovery
  dependencies. Exercise real replacement/retirement behavior.
- **Minimality/performance:** relevant existing feature builds remain clean;
  inspect the changed admission/hook hot path for new per-token work. Benchmark
  only a concrete performance uncertainty, using an existing workload if possible.
- Use existing authority/journal/Job/Process seams and ordinary readable assertions.
  Add targeted regressions for uncovered risks, not a combinatorial fixture matrix.
- These checks supply V1/V2/V7 plus the existing native composition scenario;
  they are not a new verification matrix. Component-specific runtime checks
  remain with the implementation that introduces the corresponding behavior.

### Foundation exit gate and subsequent independence

HP-1–3 finish together when all of the following are true:

1. Every already-planned public family has a shared compiled contract, bounded
   schema, original owner/authority mapping and capability/version behavior.
   Existing names and semantics are reusable by a later component without
   redesigning request identity, receipts or cancellation.
2. The actual default/custom harness works through public embedded Rust, attached
   Rust and minimal MCP, including preparation, next-admission activation,
   observation and original-owner cancellation.
3. One independently authored native component composes through public typed
   ports. State/provenance/dependency lifetime and exact implementation custody
   participate in the same activation and recovery rules.
4. The integrated V1/V2/V7 checks and native composition scenario pass at the
   changed boundaries. Absent future capabilities refuse clearly, while ordinary
   startup and portable feature cuts remain intact.

After this gate, HP-4/5/6/7/9 can evolve independently against the established
foundation. HP-8 needs HP-7 comparison/report behavior; a component selecting
another optional capability declares that concrete dependency. HP-10 qualifies
the chosen shipping set incrementally rather than blocking every lane on all
future features.

Independent evolution permits additive capabilities, component-private schemas
and deliberate versioned changes. It does not promise a permanent Rust ABI.
A new requirement that changes shared ownership or protocol meaning is handled
as an explicit compatibility change, not silently embedded in one component.
