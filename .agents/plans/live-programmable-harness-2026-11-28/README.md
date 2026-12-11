# AW — live programmable harness

Author: Prasanna Venkateswaran Loganathar
Co-authors: ChatGPT GPT-6 Astra Pro
Owner: @chatgpt-aw-harness-design (plan coordination)
Date: 2026-11-28 (Asia/Singapore)
Base: `a47492f45813f1e85f85e706e7f33292f0c3e6f0`
Status: **HP-1 in progress: native Agent operations use their original owners; shared control-v2, attached Rust and an optional MCP tools adapter cover keyed Agent creation, revision-checked close, state/access management, staged Inputs, direct send, exact-Turn observation/cancel and original-operation lookup. The MCP CLI drives its existing root Agent with bounded wake hints and joined shutdown. Repeatable Agent/Turn snapshots and bounded watches share the original Store across native, attached and MCP surfaces. Normalized composition and frozen native preparation now provide exact dependency metadata, semantic diffs and retained concrete bindings. Durable private candidates now support prepare/get/fork/diff through native, shared control, attached Rust and MCP. Initial frozen native adoption now applies instructions/limits to the original Agent and records exact admitted-Turn identity. Binding reads span native, attached Rust and MCP. Original pipeline and retry admissions retain their own harness constraints before Prompt projection and final Turn admission. Routing carries those constraints into the working Turn; planners and child routing revalidate original source authority. Keyed native activation now changes instructions/limits over the same installed components with exact restart restoration. Configured shared Control, attached Rust and MCP now activate compatible candidates through the original adopted Agent driver. EventType, EventHandler, Hook and View definitions now share atomic native extension publication with coherent snapshots and exact local handles. Checked preparation resolves declared graph references and retains original snapshot/native custody. Hooks record stable implementation revisions. Signed checkpoint `f33c8c2` adds schema-2 ordered native Hook selection and replacement of the original Agent's Turn suffix through exact snapshot preparation and existing activation CAS. The preserved slice's feature warning, strict cuts, adapter/Store and dependency checks are resolved. An optional trusted native preparation resolver on the original adopted Agent driver now enables changed selections through configured shared Control, attached Rust and MCP; unchanged composition retains installed handles without resolving. Schema-1 bytes and hashes remain compatible. Routing now captures the adopted Agent's exact Hook chain and owner scope, validates that selection through its original journal, and records private admission evidence with the original paid attempt. Signed planner checkpoint `fa43de2` adds exact Hook admission against the original parent Turn, preserving existing paid-operation custody and private factual inspection. Signed checkpoint `dfa016a` includes Reviewer, Summary, side/title and original Hook custody. Its reviewer slice uses the same native scope under original policy/joined-evidence checks and keeps unsettled reviews in the existing harness quiescence boundary, including after the parent Turn finishes. Summary now binds managed Hooks to the immutable plan's target Agent and starts original ContextFlow custody before Hooks; private admission and indexed target quiescence retain original source, application and settlement owners. Side/title now captures exact native Step admission and the original Agent context validator, retaining custody through original auxiliary start/terminal facts and Process recovery; schema 68 adds only indexes. Original Runtime Hook reservations now retain exact Turn/deadline custody through receiver verification and abandonment; a fenced per-Actor HookCustody read exposes original continuation blockers without granting release. Native tests cover parked R1 preparation, one-shot resume and retained idle closures without weakening activation quiescence. Signed checkpoint `044d82d` connects the live close owner to those original custody facts and refuses terminal close while reservations remain, preserving Closing, original cleanup and revision-checked retry. Signed checkpoint `f1ad21c` adds checked native State declarations to the original registry and snapshot preparation, retaining exact application owner Arcs with independent interface/schema versions and expected semantic/scope contracts. Signed checkpoint `c36009d` runs selected native side/title Prompt Hooks after original auxiliary intent, preserving fixed Prompt execution once, the immutable admitted input anchor and original authority/settlement. Signed checkpoint `d0b1fd5` adds typed native InstructionProgram/InstructionProjection authoring through the existing Prompt Hook adapter. Signed checkpoint `ac016eb` binds pending-context captures to original admission; signed `dc7dce8` preserves durable order, repetitions and empty evidence through ContextFlow, archive and replication (Store schema 69). Signed checkpoint `5ee840e` adds native ContextProgram ordering; signed `51ce053` adds explicit selected/discarded partitions under original full-set authority and admission. Signed checkpoint `1a6063b` adds exact bounded UTF-8 prefixes with per-occurrence evidence through Store schema 70, archive v4 and replica v5, retaining legacy full-text representations. Signed checkpoint `ba2caac` registers native Context implementations through the original ExtensionRegistry, retains checked snapshot selections, and replaces selected Context roots through the original Agent and adopted driver. Unchanged handles and component dependencies remain exact; original CAS/replay, current authority and self-MCP busy refusal remain. Signed checkpoint `bfcb442` retains exact admitted Context across original unfrozen authority-segment rebuilds, with explicit Store Pending/Admitted scope and current source checks. Signed checkpoint `8e8afc4` adds checked native original-loop scheduling Strategy through existing ToolParallelism lifecycles and the adopted driver. Signed checkpoint `d3cc03a` captures checked native Toolset selections from the original ToolRegistry, stages original-owner/registration proof before CAS, and fences undeclared provider batches before Tool validation/Hooks/intents/effects. Signed checkpoint `d9ee39d` selects an already-authorized model on the same original account/provider through checked native Route preparation, aligning effective Agent identity and next-Turn driver selection without new grants. Signed checkpoint `09e2857` records bounded typed Tool declaration evidence through original invocation admission, settlement and recovery, retaining legacy unknown and explicit empty under Store71/conditional JSONL2/archive5/portable AW2/replica6. Signed checkpoint `e5c25dd` exposes scoped read-only native Tool inspection during original Prompt callbacks, using exact host-captured registrations and current ToolPolicy/Envelope authority. Signed checkpoint `0897070` forwards explicit optional scopes through typed InstructionProgram/InstructionHook. Signed checkpoint `cf510a2` adds separately host-authorized native Prompt visibility restriction, preserving original grants and final declaration evidence with preparation-local monotone composition. Signed checkpoint `9477781` supplies scoped read-only metadata at original ToolCall/ToolResult callbacks, bound to actual originating invocation declarations and current authority. Signed checkpoint `3486a5a` adds explicit optional ContextProgram Tool inspection over original captured ContextBlocks, with owner checks at configuration, selected/retained preparation and each callback. Its view is prospective before Prompt Hooks; mutation remains Prompt-only and original ContextFlow admission/evidence remains authoritative. Signed checkpoint `90c3ff9` retains original runtime generation/host, exact peer grant and cancellation through canonical finite reads and Process tails, preserving original producer proof, budgets, delivery credit and post-close inspection. Signed checkpoint `9db1145` shares configured finite-read validation, rendering, waits and original delivery credit between JobsTool and a public native API qualified through actual Agent admission. Signed typed Through-ACK and Finish share the original Job owner with namespace/cancellation and exact Control commit fencing. Finish explicitly releases unread known-terminal output, preserves all-target validation and factual partial-cleanup/projection outcomes, and refuses in-flight journal transitions. Twenty-three focused tests and strict affected-library/build checks pass; dependency-tree qualification is retained from unchanged manifests. Generic invocation and public callback lifetime remain open. Unchanged dependencies/custody, participant Input captures and current authority remain original. Broader Route/Tool facets and pipeline/controller Strategy remain open. Broader source selection and new mid-Turn Context admission remain open. Concrete State values/CAS/migration, independent policy-guardian/delegated selection, overlapping admitted old/new execution and generalized component state/retirement remain pending. HP-1–3 foundation exit remains open; see [TODO](TODO.md) for delivered scope and checks.** Signed checkpoint `e434b0f` includes typed Through-ACK and Finish. The signed typed Get slice shares original status/tail projection, captures exact status/payload lifetimes across waits, conjoins original Actor authority for tail delivery and composes through admitted native Finish. Twenty focused tests plus strict adapter/default-minimal CLI checks pass; producer proof remains preflight and broader foundation gates remain open. Signed checkpoint `60a2840` includes typed finite Get. The signed typed Cancel slice captures original Control and namespace before routing/preparation, retains existing replay, fences original cancellation intent/runner selection and preserves factual post-effect outcomes. Twenty-six focused tests and strict adapter/default-minimal CLI checks pass; broader foundation gates remain open. Signed checkpoint `5abaf42` includes typed finite Cancel. Signed checkpoint `05ac5f3` includes typed finite Send, which shares original Process stdin and replay, captures exact independent jobs_send/process.input and namespace through queue handoff, and preserves factual versus uncertain outcomes. Queue reservation is inert; OS writes remain asynchronous. See the latest checkpoint for executed qualification and open gates. Typed unified Jobs List now shares original finite/Agent exposure owners, exact independent Read lifetime and consumed-root byte-budget pagination. Seventeen focused tests and strict adapter/default-minimal CLI pass; broader query/snapshot contracts remain open.

## Goal

Make AW a live programmable agent harness and environment. A developer, user or
authorized agent can inspect, compose, revise, evaluate and activate behavior
through the same reusable native operations.

- **ZeroGravity:** live programmable inference.
- **AW:** live programmable harness, coordination and agentic environment.
- **Products above:** autonomous applications composed from those independent layers.

The user switched this work fully to AW; ZeroGravity is separately owned. This
planning change is confined to this directory and authored through L5. The reserved
UX plan and frozen physical Sandbox implementation remain outside this work.

## Start here

**Current takeover (10 December 2026):** [full comprehensive handoff](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md) · [history and original design catalog](../../docs/AW-HISTORY-THROUGH-2026-12-10.md) · [copy-ready next-agent prompt](../../docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md). The signed M1 exit at `0ea8293` qualifies its supported profiles. The four later implementation checkpoints after `9f37b92` are now signed and committed through `d8a4cde`, including pinned worker, reviewed draft publication fixture, hard owner-loss and unstarted native text recovery. The handoff and these implementations were published through `abf9d71`. **Owner priority refresh: the remaining live harness is paused until Workspace views and DL-200 follow the completed Toolset/shared-runtime closeouts.** See the [current execution order](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#10-current-implementation-order--workspace-views-first). The unanswered required-question continuation is retained as the next independent coding gate when resumed. Use the live [CODEX_PARITY](CODEX_PARITY.md), [FOUNDATIONS](FOUNDATIONS.md) and [TODO](TODO.md) for exact scoped status. The long status in the original header is historical, not a new instruction to finish HP-1.

Earlier design/recovery record:

Current checkpoint, original design and full available historical context:
[November 30 comprehensive handoff](../../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md).
Copy-ready continuation: [November 30 next-agent prompt](../../archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md).
The [November 29 comprehensive handoff](../../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md)
is preserved unchanged as the detailed earlier recovery record.

Read [IMPLEMENTATION.md](IMPLEMENTATION.md) for the phase map, dependencies,
milestones, Rust engineering rules and focused verification strategy.
Read [API_AND_PROTOCOLS.md](API_AND_PROTOCOLS.md) for canonical proposed public
contracts. Target APIs remain design unless explicitly recorded as implemented in
[FOUNDATIONS](FOUNDATIONS.md) and [TODO](TODO.md).

| File | Contents |
|---|---|
| [DESIGN.md](DESIGN.md) | Product boundary, architecture, current source evidence and design rationale |
| [IMPLEMENTATION.md](IMPLEMENTATION.md) | Implementation order, cross-plan mapping, milestones and qualification |
| [FOUNDATIONS.md](FOUNDATIONS.md) | HP-1 public contracts/host; HP-2 composition/component interfaces; HP-3 integrated runtime and SDK/MCP foundation |
| [API_AND_PROTOCOLS.md](API_AND_PROTOCOLS.md) | Native contracts, methods, receipts/errors, AW control v2, MCP and Process Extension ABI 3 |
| [AUTHORING.md](AUTHORING.md) | HP-4 client/transport expansion; HP-5 richer context/strategies; HP-6 TS/JS extensions |
| [LEARNING_AND_DELIVERY.md](LEARNING_AND_DELIVERY.md) | HP-7 experiments; HP-8 improvement; HP-9 inference integration; HP-10 migration/delivery |
| [TODO.md](TODO.md) | One phase checklist and seven focused verification scenarios |

## Foundation first

The first three phases establish the whole shared boundary for the declared design.
They include all planned public operation/data contracts, component/host-port and
state/lifecycle interfaces, protocol/version rules, and a working baseline through
embedded Rust, attached Rust and a minimal MCP profile.

A default/custom native harness must work end to end through those public interfaces
before the foundation is complete. Later components consume the established contracts:
HP-4 clients/transports, HP-5 behaviors, HP-6 dynamic authoring, HP-7 experiments and
HP-9 richer providers can evolve independently. HP-8 improvement depends on HP-7.

Known optional APIs have compiled contracts and honest capability discovery; their
engines and algorithms can arrive later. No placeholder service or unsupported
implementation is advertised as working. Component versions and migrations stay
local unless their actual shared contract changes.

## Core decisions

1. Establish the full declared public contracts and a typed host Service from the
   current application composition, keeping the original Agent, TurnMachine,
   journals, Store, Input, Job and Process owners.
2. Represent a harness as immutable composition over existing context, pipeline,
   routing and registration references. Keep native prepared handles distinct
   from portable revision and preparation references.
3. Complete the planned atomic ExtensionRegistry root using the current leaf
   owners and publication primitive. Resolve once and retain exact custody.
4. Activate a desired binding through expected-binding CAS. The next eligible
   admitted Turn captures its exact revision; admitted pipeline/controller pins
   retain precedence. Permission revocation remains current.
5. Deliver the common embedded/attached Rust and explicitly started MCP path in
   the foundation; later client expansion uses those same semantic operations.
6. Use ordinary bounded Agents/Jobs/pipelines for comparisons and improvement.
   Promotion uses the same activation path, with independently configured policy.

The initial candidate lifecycle is deliberately small: edit a local definition,
prepare an immutable revision, inspect/diff it, then activate. There is no
separate persistent draft lifecycle. Execution and unknown-outcome recovery stay
with existing owners rather than a new general ledger.

Same-name tool rebinding waits for affected Turns, Jobs and continuations unless
distinct live registration identities have been implemented under the original
authority. Driver/Vault/physical-environment maintenance preserves its existing
quiescent compatibility boundary.

## Engineering priorities

Keep primitives simple, reusable and composable across Rust libraries. Native
calls use typed values and borrowed data; wire serialization stays at adapters.
Prefer concrete functions/enums/generics for fixed behavior and dynamic dispatch
only at actual runtime-selected extension/provider boundaries.

Prepare immutable composition outside hot execution paths. Reuse existing
publication handles, indexes, queues and bounded pages. Avoid per-token harness
metadata, global scans, duplicate validation engines and speculative caches.
Choose a clean high-performance implementation when available; otherwise keep
the design simple and optimize measured hot areas.

Verification concentrates on seven coherent scenarios in IMPLEMENTATION.md.
Reuse existing owner tests; add tests for concrete changed failure boundaries,
not a fixture/check/evidence artifact per field or accessor.

## Integration and status

HP-1 through HP-10 are local work packages, not additional global AW phases.
The plan maps into DL-200 Phases 4–6 and their existing foundations/qualification;
the coordinator's queue and ownership remain authoritative.

The design-source audit used Base and Store schema 62. Current implementation
retains product version 0.15.0 and uses Store schema 71. Evidence-bearing exports
use conditional archive v5, replica v6, JSONL v2 and portable AW v2; legacy absence
retains the prior formats. Some overview prose still
says v33; source remains authoritative, and a future migration must check its
actual parent. Canonical Agent-facing adaptation of existing Session-oriented
routing/pipeline internals is explicit.

Implementation now advances through the native and attached checkpoints recorded
in [TODO](TODO.md), including focused runtime checks. This plan's original Base
remains the design baseline; each checkpoint records its implementation baseline.
The complete foundation, broader MCP coverage, general portable component
realization, overlapping admitted old/new execution and physical-containment
qualification remain open. Supported native Hook, Context, original-loop Strategy,
Toolset and same-account Route replacement through the configured original driver
is implemented; exact limits and the delivered MCP subset are recorded in the
checkpoints.
